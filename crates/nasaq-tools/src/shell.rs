//! shell_run: PowerShell on Windows, bash (or sh) elsewhere.
//!
//! Sandboxing (Job Objects, restricted profile) wraps this in a later step;
//! today it runs as the user, gated by the policy engine.

use std::process::Stdio;
use std::time::{Duration, Instant};

use futures_util::future::BoxFuture;
use nasaq_domain::{Capability, Subject, ToolSpec, Value};
use serde_json::json;

use crate::{Tool, ToolContext, ToolOutput, arg_str, truncate_middle};

const DEFAULT_TIMEOUT: u64 = 120;
const MAX_TIMEOUT: u64 = 600;
const MAX_OUTPUT_CHARS: usize = 30_000;

pub struct Run;

pub fn shell_name() -> &'static str {
    if cfg!(windows) { "PowerShell" } else { "bash" }
}

fn command_for(script: &str) -> tokio::process::Command {
    #[cfg(windows)]
    {
        // UTF-8 output, and a real exit code for both native commands and cmdlets.
        let wrapped = format!(
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; $OutputEncoding=[Text.Encoding]::UTF8\n\
             {script}\n\
             $__nasaq_ok = $?; $__nasaq_code = $LASTEXITCODE\n\
             if ($__nasaq_code) {{ exit $__nasaq_code }} elseif (-not $__nasaq_ok) {{ exit 1 }}"
        );
        let mut c = tokio::process::Command::new("powershell.exe");
        c.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &wrapped]);
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
        c
    }
    #[cfg(not(windows))]
    {
        let sh = if std::path::Path::new("/bin/bash").exists() { "/bin/bash" } else { "/bin/sh" };
        let mut c = tokio::process::Command::new(sh);
        c.args(["-c", script]);
        c
    }
}

impl Tool for Run {
    fn spec(&self) -> ToolSpec {
        let shell = shell_name();
        ToolSpec {
            name: "shell_run".into(),
            description: format!(
                "Run a {shell} command in the workspace and return its output and exit code. \
                 Use it for builds, tests, git and other CLI tools; use the fs_* and search_* tools \
                 for reading, searching and editing files. Commands are non-interactive; \
                 long-running servers will be stopped at the timeout."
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

            let mut cmd = command_for(script);
            cmd.current_dir(&cwd)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);
            let child = match cmd.spawn() {
                Ok(c) => c,
                Err(e) => return ToolOutput::err(format!("could not start {}: {e}", shell_name())),
            };
            let started = Instant::now();
            let output = match tokio::time::timeout(Duration::from_secs(timeout), child.wait_with_output()).await {
                Ok(Ok(o)) => o,
                Ok(Err(e)) => return ToolOutput::err(format!("command failed to run: {e}")),
                Err(_) => {
                    return ToolOutput::err(format!(
                        "timed out after {timeout}s and was stopped. For servers or watchers, run them \
                         outside NASAQ for now; for slow builds, raise timeout_secs."
                    ));
                }
            };
            let secs = started.elapsed().as_secs_f32();
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let code = output.status.code();

            let mut body = String::new();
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
            let code_str = code.map_or("killed".to_string(), |c| c.to_string());
            body.push_str(&format!("[exit code {code_str}, {secs:.1}s]"));
            ToolOutput { content: body, is_error: code != Some(0) }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn runs_and_reports_exit_code() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ToolContext::new(dir.path()).unwrap();
        let out = Run.execute(json!({"command": "echo hello"}), &ctx).await;
        assert!(!out.is_error, "{}", out.content);
        assert!(out.content.contains("hello"));
        assert!(out.content.contains("[exit code 0"));

        let out = Run.execute(json!({"command": "exit 3"}), &ctx).await;
        assert!(out.is_error);
        assert!(out.content.contains("[exit code 3"), "{}", out.content);
    }

    #[tokio::test]
    async fn times_out() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ToolContext::new(dir.path()).unwrap();
        let cmd = if cfg!(windows) { "Start-Sleep -Seconds 5" } else { "sleep 5" };
        let out = Run.execute(json!({"command": cmd, "timeout_secs": 1}), &ctx).await;
        assert!(out.is_error && out.content.contains("timed out"));
    }
}
