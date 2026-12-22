//! shell_run: PowerShell on Windows, bash (or sh) elsewhere, under the command guard
//! (`nasaq_platform::process`): the command and everything it starts are stopped together when it
//! times out, when the request is stopped (this future is dropped), and when it finishes. On Linux
//! the write guard keeps its writes inside the workspace, the temp folder and tool caches.

use std::process::Stdio;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use futures_util::future::BoxFuture;
use nasaq_domain::{Capability, Subject, ToolSpec, Value};
use nasaq_platform::process::{self, GuardedChild, WriteGuard, WriteGuardStatus};
use nasaq_platform::shell::Shell;
use serde_json::json;
use tokio::io::{AsyncRead, AsyncReadExt};

use crate::{Tool, ToolContext, ToolOutput, arg_str, truncate_middle};

const DEFAULT_TIMEOUT: u64 = 120;
const MAX_TIMEOUT: u64 = 600;
const MAX_OUTPUT_CHARS: usize = 30_000;

/// `shell_run`. In the container tier its commands run in the brick's container
/// ([`crate::sandbox`]); `inside` names that container for the model.
#[derive(Default)]
pub struct Run {
    inside: Option<String>,
}

/// `shell_run` for a builder on the container tier: its description says commands run with `sh` in
/// the brick's Linux container (`what`, such as the image).
pub fn container_shell(what: &str) -> Box<dyn Tool> {
    Box::new(Run { inside: Some(what.to_string()) })
}

/// The name of the shell commands run in: `PowerShell`, `bash` or `sh`.
pub fn shell_name() -> &'static str {
    Shell::detect().name()
}

/// Everything a pipe delivers until it closes.
async fn read_all(pipe: Option<impl AsyncRead + Unpin>) -> Vec<u8> {
    let mut buf = Vec::new();
    if let Some(mut p) = pipe {
        let _ = p.read_to_end(&mut buf).await;
    }
    buf
}

impl Tool for Run {
    fn spec(&self) -> ToolSpec {
        if let Some(what) = &self.inside {
            return ToolSpec {
                name: "shell_run".into(),
                description: format!(
                    "Run an sh command in this brick's Linux container ({what}) and return its output and exit \
                     code. The workspace is /workspace there, the only project folder inside; other paths are \
                     the container's own and are thrown away after each command. Git isn't available inside: \
                     NASAQ commits your work. Use it for builds, tests and other CLI tools; use the fs_* and \
                     search_* tools for reading, searching and editing files. Commands are non-interactive and \
                     stopped at the timeout."
                ),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "command": { "type": "string", "description": "The sh command line" },
                        "cwd": { "type": "string", "description": "Working folder, relative to the workspace root" },
                        "timeout_secs": { "type": "integer", "minimum": 1, "maximum": MAX_TIMEOUT,
                                          "description": format!("Default {DEFAULT_TIMEOUT}") }
                    },
                    "required": ["command"]
                }),
            };
        }
        let shell = shell_name();
        let guard = if process::write_guard_support() == WriteGuardStatus::Enforced {
            " Writes outside the workspace, the temp folder and per-user tool caches are refused \
             unless the user turned the command guard off."
        } else {
            ""
        };
        ToolSpec {
            name: "shell_run".into(),
            description: format!(
                "Run a {shell} command in the workspace and return its output and exit code. \
                 Use it for builds, tests, git and other CLI tools; use the fs_* and search_* tools \
                 for reading, searching and editing files. Commands are non-interactive; \
                 long-running servers will be stopped at the timeout, and anything a command \
                 leaves running is stopped when it finishes.{guard}"
            ),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string", "description": format!("The {shell} command line") },
                    "cwd": { "type": "string", "description": "Working folder, relative to the workspace root" },
                    "timeout_secs": { "type": "integer", "minimum": 1, "maximum": MAX_TIMEOUT,
                                      "description": format!("Default {DEFAULT_TIMEOUT}") }
                },
                "required": ["command"]
            }),
        }
    }
    fn capability(&self) -> Capability {
        Capability::Execute
    }
    fn subject(&self, args: &Value, _ctx: &ToolContext) -> Subject {
        match args.get("command").and_then(Value::as_str) {
            Some(c) => Subject::Command(c.to_string()),
            None => Subject::None,
        }
    }
    /// The command guard (`nasaq_policy::guard`): deletes and writes outside the workspace,
    /// secrets, approval records, NASAQ itself, publishing and production actions ask; a plain
    /// push a person's allow rule names runs.
    fn must_ask(&self, args: &Value, ctx: &ToolContext) -> Option<String> {
        let command = args.get("command").and_then(Value::as_str)?;
        let cwd = args
            .get("cwd")
            .and_then(Value::as_str)
            .and_then(|c| ctx.resolve(c).ok())
            .unwrap_or_else(|| ctx.root().to_path_buf());
        nasaq_policy::guard::command_must_ask_allowing(command, ctx.root(), &cwd, &ctx.push_rules)
    }
    fn execute<'a>(&'a self, args: Value, ctx: &'a ToolContext) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async move {
            let script = match arg_str(&args, "command") {
                Ok(s) => s,
                Err(o) => return o,
            };
            let cwd = match args.get("cwd").and_then(Value::as_str) {
                Some(c) => match ctx.resolve(c) {
                    Ok(p) if p.is_dir() => p,
                    Ok(_) => return ToolOutput::err("cwd is not a folder"),
                    Err(e) => return ToolOutput::err(e),
                },
                None => ctx.root().to_path_buf(),
            };
            let timeout = args["timeout_secs"].as_u64().unwrap_or(DEFAULT_TIMEOUT).clamp(1, MAX_TIMEOUT);
            if let Some(sb) = ctx.sandbox() {
                return in_container(sb, script, &cwd, timeout, ctx).await;
            }

            let shell = Shell::detect();
            let mut cmd = shell.command(script);
            cmd.current_dir(&cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
            if ctx.clean_env {
                // A builder's commands get no secrets from NASAQ's own environment (ADR 0027).
                for (k, _) in std::env::vars_os() {
                    if crate::secrets::secret_var(&k.to_string_lossy()) {
                        cmd.env_remove(&k);
                    }
                }
            }
            let guard = ctx.write_guard().then(|| WriteGuard::for_project(ctx.root()));
            let GuardedChild { mut child, tree, write_guard } = match process::spawn(&mut cmd, guard.as_ref()) {
                Ok(g) => g,
                Err(e) => return ToolOutput::err(format!("could not start {}: {e}", shell.name())),
            };
            let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
            let started = Instant::now();
            let run = async {
                tokio::join!(
                    async {
                        let status = child.wait().await;
                        // Stop whatever it left running, so its pipes close too.
                        tree.kill();
                        status
                    },
                    read_all(stdout),
                    read_all(stderr),
                )
            };
            let (status, stdout, stderr) = match tokio::time::timeout(Duration::from_secs(timeout), run).await {
                Ok((Ok(status), out, err)) => (status, out, err),
                Ok((Err(e), _, _)) => return ToolOutput::err(format!("command failed to run: {e}")),
                Err(_) => {
                    tree.kill();
                    return ToolOutput::err(format!(
                        "timed out after {timeout}s and was stopped, with everything it started. For servers \
                         or watchers, run them outside NASAQ for now; for slow builds, raise timeout_secs."
                    ));
                }
            };
            let secs = started.elapsed().as_secs_f32();
            let stdout = String::from_utf8_lossy(&stdout);
            let stderr = String::from_utf8_lossy(&stderr);
            let code = status.code();

            let mut body = String::new();
            if let WriteGuardStatus::Unavailable(why) = &write_guard
                && !ctx.guard_note_shown.swap(true, Ordering::Relaxed)
            {
                body.push_str(&format!("[note: the write guard is unavailable ({why}); commands run without it]\n"));
            }
            if !stdout.trim().is_empty() {
                body.push_str(stdout.trim_end());
                body.push('\n');
            }
            if !stderr.trim().is_empty() {
                body.push_str("[stderr]\n");
                body.push_str(stderr.trim_end());
                body.push('\n');
            }
            if body.is_empty() {
                body.push_str("(no output)\n");
            }
            let mut body = truncate_middle(&body, MAX_OUTPUT_CHARS);
            // Files the command printed in full (`cat`, `Get-Content`, `type`…) count as read, so
            // changing them next doesn't need a separate fs_read.
            for path in printed_files(script, &cwd, &body) {
                if let Ok(real) = ctx.resolve(&path.to_string_lossy()) {
                    ctx.mark_seen(&real);
                }
            }
            let code_str = code.map_or("killed".to_string(), |c| c.to_string());
            body.push_str(&format!("[exit code {code_str}, {secs:.1}s]"));
            ToolOutput { content: body, is_error: code != Some(0), images: Vec::new() }
        })
    }
}

/// `script` in the brick's container (the container tier, ADR 0028), with the host's output format.
async fn in_container(
    sb: &crate::sandbox::Sandbox,
    script: &str,
    cwd: &std::path::Path,
    timeout: u64,
    ctx: &ToolContext,
) -> ToolOutput {
    let rel = ctx.display(cwd);
    let rel = if rel == "." { String::new() } else { rel };
    let started = Instant::now();
    let out = sb.exec(script, &rel, Duration::from_secs(timeout)).await;
    if let Some(e) = &out.error {
        return ToolOutput::err(format!("the command couldn't run in the container: {e}"));
    }
    if out.timed_out {
        return ToolOutput::err(format!(
            "timed out after {timeout}s; the container was removed with everything in it. For slow builds, \
             raise timeout_secs."
        ));
    }
    let mut body = String::new();
    if !out.stdout.trim().is_empty() {
        body.push_str(out.stdout.trim_end());
        body.push('\n');
    }
    if !out.stderr.trim().is_empty() {
        body.push_str("[stderr]\n");
        body.push_str(out.stderr.trim_end());
        body.push('\n');
    }
    if body.is_empty() {
        body.push_str("(no output)\n");
    }
    let mut body = truncate_middle(&body, MAX_OUTPUT_CHARS);
    for path in printed_files(script, cwd, &body) {
        if let Ok(real) = ctx.resolve(&path.to_string_lossy()) {
            ctx.mark_seen(&real);
        }
    }
    let code_str = out.code.map_or("killed".to_string(), |c| c.to_string());
    body.push_str(&format!("[exit code {code_str}, {:.1}s, in the container]", started.elapsed().as_secs_f32()));
    ToolOutput { content: body, is_error: out.code != Some(0), images: Vec::new() }
}

/// Most bytes a file may have to count as read from shell output.
const PRINTED_MAX: u64 = 64 * 1024;

/// Files named in `script` (plain paths or simple `*`/`?` globs, relative to `cwd`) whose whole
/// text appears in `output`: the model has seen every line of them.
fn printed_files(script: &str, cwd: &std::path::Path, output: &str) -> Vec<std::path::PathBuf> {
    let flat = output.replace("\r\n", "\n");
    let mut out = Vec::new();
    let words = script.split(|c: char| c.is_whitespace() || matches!(c, ';' | '|' | '&' | '(' | ')' | ','));
    for raw in words {
        let word = raw.trim_matches(|c| matches!(c, '"' | '\'' | '`'));
        if word.is_empty() || word.starts_with('-') || word.contains("://") || word.len() > 260 {
            continue;
        }
        let candidates: Vec<std::path::PathBuf> = if word.contains(['*', '?']) {
            let path = std::path::Path::new(word);
            let (dir, pattern) = match (path.parent(), path.file_name()) {
                (Some(d), Some(f)) => (cwd.join(d), f.to_string_lossy().to_string()),
                _ => continue,
            };
            let Ok(glob) = globset::Glob::new(&pattern) else { continue };
            let m = glob.compile_matcher();
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            rd.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.file_name().is_some_and(|n| m.is_match(n)))
                .collect()
        } else {
            vec![cwd.join(word)]
        };
        for path in candidates {
            let Ok(meta) = std::fs::metadata(&path) else { continue };
            if !meta.is_file() || meta.len() > PRINTED_MAX || out.contains(&path) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            let text = text.replace("\r\n", "\n");
            let body = text.trim_end_matches('\n');
            if !body.is_empty() && flat.contains(body) {
                out.push(path);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use nasaq_platform::shell::ShellKind;

    use super::*;

    #[tokio::test]
    async fn a_file_printed_by_a_command_can_be_overwritten_next() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("stub.py"), "\"\"\"Not written yet.\"\"\"\n").unwrap();
        let ctx = ToolContext::new(dir.path()).unwrap();
        let write = || crate::fs::Write.execute(json!({"path": "stub.py", "content": "x = 1\n"}), &ctx);
        // `cat` is Get-Content in PowerShell and itself in sh.
        let out = Run::default().execute(json!({ "command": "cat stub.py" }), &ctx).await;
        assert!(!out.is_error, "{}", out.content);
        let out = write().await;
        assert!(!out.is_error, "{}", out.content);
        assert_eq!(std::fs::read_to_string(dir.path().join("stub.py")).unwrap(), "x = 1\n");
    }

    #[test]
    fn files_printed_in_full_count_as_read() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("pm")).unwrap();
        std::fs::write(d.path().join("pm/a.py"), "\"\"\"A stub.\"\"\"\n").unwrap();
        std::fs::write(d.path().join("pm/b.py"), "line one\r\nline two\r\n").unwrap();
        std::fs::write(d.path().join("pm/c.py"), "never printed\n").unwrap();
        let output = "\"\"\"A stub.\"\"\"\nline one\nline two\n[exit code 0]";
        let mut got = printed_files("Get-Content pm/*.py; cat 'pm/c.py' -n", d.path(), output);
        got.sort();
        assert_eq!(got, vec![d.path().join("pm/a.py"), d.path().join("pm/b.py")]);
        // Part of a file isn't all of it.
        assert!(printed_files("head -1 pm/b.py", d.path(), "line one\n").is_empty());
    }

    #[tokio::test]
    async fn on_the_container_tier_commands_go_to_the_container_not_the_host() {
        use crate::sandbox::{BoxOutput, BoxSpec, FakeRuntime, Sandbox};
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        let fake = std::sync::Arc::new(FakeRuntime::default());
        *fake.answer.lock().unwrap() =
            Some(BoxOutput { code: Some(2), stdout: "inside\n".into(), ..BoxOutput::default() });
        let spec = BoxSpec {
            engine: "docker".into(),
            image: "alpine:3.20".into(),
            project: "p".into(),
            run: "RUN-0001".into(),
            brick: "1.1.1.1".into(),
            mount: dir.path().to_path_buf(),
            cache: None,
            network: false,
            user: None,
            secrets: Vec::new(),
        };
        let ctx = ToolContext::new(dir.path()).unwrap().with_sandbox(Sandbox::new(fake.clone(), spec));
        let out = Run::default()
            .execute(json!({ "command": "echo made > made.txt", "cwd": "src", "timeout_secs": 7 }), &ctx)
            .await;
        assert!(
            out.is_error && out.content.contains("inside") && out.content.contains("[exit code 2"),
            "{}",
            out.content
        );
        assert!(!dir.path().join("src/made.txt").exists(), "nothing ran on the host");
        let seen = fake.seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert_eq!((seen[0].1.cwd.as_str(), seen[0].1.timeout.as_secs()), ("src", 7));
        let spec = container_shell("alpine:3.20").spec();
        assert!(spec.description.contains("/workspace") && spec.description.contains("Git isn't available"));
    }

    #[tokio::test]
    async fn runs_and_reports_exit_code() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ToolContext::new(dir.path()).unwrap();
        let out = Run::default().execute(json!({"command": "echo hello"}), &ctx).await;
        assert!(!out.is_error, "{}", out.content);
        assert!(out.content.contains("hello"));
        assert!(out.content.contains("[exit code 0"));

        let out = Run::default().execute(json!({"command": "exit 3"}), &ctx).await;
        assert!(out.is_error);
        assert!(out.content.contains("[exit code 3"), "{}", out.content);
    }

    fn powershell() -> bool {
        Shell::detect().kind() == ShellKind::PowerShell
    }

    /// Starts a long-sleeping grandchild and writes its pid to `pid.txt`; `then` runs after.
    fn grandchild(then_wait: bool) -> String {
        if powershell() {
            let start = "$p = Start-Process -FilePath ping.exe -ArgumentList '-n','300','127.0.0.1' -PassThru \
                         -WindowStyle Hidden; Set-Content -Path pid.txt -Value $p.Id";
            if then_wait { format!("{start}; Start-Sleep -Seconds 300") } else { start.to_string() }
        } else {
            let start = "sleep 300 & echo $! > pid.txt";
            if then_wait { format!("{start}; wait") } else { start.to_string() }
        }
    }

    /// The pid in `pid.txt`, once it has been written.
    async fn read_pid(dir: &std::path::Path) -> u32 {
        loop {
            if let Ok(text) = std::fs::read_to_string(dir.join("pid.txt"))
                && let Ok(pid) = text.trim().parse()
            {
                return pid;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    async fn gone_soon(pid: u32) -> bool {
        for _ in 0..100 {
            if !process::is_running(pid) {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        false
    }

    #[tokio::test]
    async fn times_out() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ToolContext::new(dir.path()).unwrap();
        let cmd = if powershell() { "Start-Sleep -Seconds 5" } else { "sleep 5" };
        let out = Run::default().execute(json!({"command": cmd, "timeout_secs": 1}), &ctx).await;
        assert!(out.is_error && out.content.contains("timed out"));
    }

    #[tokio::test]
    async fn timeout_stops_the_whole_tree() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ToolContext::new(dir.path()).unwrap();
        let out = Run::default().execute(json!({"command": grandchild(true), "timeout_secs": 5}), &ctx).await;
        assert!(out.is_error && out.content.contains("timed out"), "{}", out.content);
        let pid = read_pid(dir.path()).await;
        assert!(gone_soon(pid).await, "grandchild {pid} survived the timeout");
    }

    #[tokio::test]
    async fn leftovers_stop_when_the_command_finishes() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ToolContext::new(dir.path()).unwrap();
        let started = Instant::now();
        let out = Run::default().execute(json!({"command": grandchild(false), "timeout_secs": 60}), &ctx).await;
        assert!(!out.is_error, "{}", out.content);
        assert!(started.elapsed() < Duration::from_secs(30), "waited for the background process");
        let pid = read_pid(dir.path()).await;
        assert!(gone_soon(pid).await, "grandchild {pid} outlived its command");
    }

    #[tokio::test]
    async fn stopping_the_request_stops_the_whole_tree() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ToolContext::new(dir.path()).unwrap();
        let tool = Run::default();
        let run = tool.execute(json!({"command": grandchild(true), "timeout_secs": 60}), &ctx);
        // The agent stops a running tool by dropping its future (Ctrl+C, or a stop from a front end).
        let pid = tokio::select! {
            out = run => panic!("finished early: {}", out.content),
            pid = read_pid(dir.path()) => pid,
        };
        assert!(gone_soon(pid).await, "grandchild {pid} survived the stop");
    }
}
