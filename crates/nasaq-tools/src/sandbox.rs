//! The container tier (ADR 0028): a builder's commands and a verifier's checks run in a
//! short-lived container from the project's image, with one folder of the host inside it, the
//! brick's worktree (or its clean checkout), at `/workspace`. Nothing else of the project or the
//! computer is mounted, so a script that deletes or writes outside the workspace only reaches the
//! container's own disposable files.
//!
//! [`run_args`] builds the command line (pure, tested); [`Cli`] runs it with `docker` or `podman`;
//! [`Runtime`] lets tests use a fake one. Secrets are passed by name (`-e NAME`), with the value only
//! in the environment of the `docker` process, and are hidden in what the command prints.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures_util::future::BoxFuture;
use nasaq_platform::process;
use tokio::io::{AsyncRead, AsyncReadExt};

/// Where the brick's folder is inside the container.
pub const WORKSPACE: &str = "/workspace";

/// The most processes a command's container may start.
pub const PIDS_LIMIT: u32 = 4096;

/// A secret passed into the container by name; its value never shows in `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretEnv {
    pub name: String,
    value: String,
}

impl SecretEnv {
    /// `name` (an environment variable name) with `value`.
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self { name: name.into(), value: value.into() }
    }

    /// The value, for the environment of the process that starts the container.
    pub fn value(&self) -> &str {
        &self.value
    }
}

impl std::fmt::Debug for SecretEnv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}=***", self.name)
    }
}

/// The environment variable for field `field` of connection `id`: `supabase`, `key` →
/// `SUPABASE_KEY`.
pub fn secret_name(id: &str, field: &str) -> String {
    let up = |s: &str| -> String {
        s.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' }).collect()
    };
    format!("{}_{}", up(id), up(field))
}

/// What every container of one brick (or one checkout) is made of.
#[derive(Debug, Clone, PartialEq)]
pub struct BoxSpec {
    /// `docker` or `podman`.
    pub engine: String,
    pub image: String,
    /// The project's short name (`nasaq_muassis::container::slug`).
    pub project: String,
    pub run: String,
    pub brick: String,
    /// The host folder mounted read-write at [`WORKSPACE`]: the only project path inside.
    pub mount: PathBuf,
    /// The project's cache volume, at `/cache`.
    pub cache: Option<String>,
    /// `false`: `--network none`.
    pub network: bool,
    /// `uid:gid` to run as (Linux), so files written in the mount stay the user's.
    pub user: Option<String>,
    pub secrets: Vec<SecretEnv>,
}

/// One command to run in a container.
#[derive(Debug, Clone, PartialEq)]
pub struct BoxRun {
    pub script: String,
    /// The working folder, relative to the mount (`""` for its root, `/` separators).
    pub cwd: String,
    pub timeout: Duration,
}

/// What a command in a container did.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoxOutput {
    /// `None` when it was stopped or didn't start.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    /// The container couldn't be made or started: why.
    pub error: Option<String>,
}

/// Runs commands in containers (the real [`Cli`], or a fake in tests).
pub trait Runtime: Send + Sync {
    /// Runs `run` in a new container of `spec`, removed afterwards, at most `run.timeout`.
    fn exec<'a>(&'a self, spec: &'a BoxSpec, run: &'a BoxRun) -> BoxFuture<'a, BoxOutput>;
}

/// A brick's sandbox: a runtime and the spec of its containers.
#[derive(Clone)]
pub struct Sandbox {
    runtime: Arc<dyn Runtime>,
    spec: BoxSpec,
}

impl std::fmt::Debug for Sandbox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sandbox").field("spec", &self.spec).finish()
    }
}

impl Sandbox {
    /// Commands of `spec` run by `runtime`.
    pub fn new(runtime: Arc<dyn Runtime>, spec: BoxSpec) -> Self {
        Self { runtime, spec }
    }

    /// The containers' spec.
    pub fn spec(&self) -> &BoxSpec {
        &self.spec
    }

    /// The same sandbox with `dir` at [`WORKSPACE`] instead (the verifier's clean checkout).
    pub fn with_mount(&self, dir: &Path) -> Self {
        let mut s = self.clone();
        s.spec.mount = dir.to_path_buf();
        s
    }

    /// Runs `script` in `cwd` (relative to the mount), at most `timeout`; the secrets' values are
    /// hidden in its output.
    pub async fn exec(&self, script: &str, cwd: &str, timeout: Duration) -> BoxOutput {
        let run =
            BoxRun { script: script.to_string(), cwd: cwd.replace('\\', "/").trim_matches('/').to_string(), timeout };
        let mut out = self.runtime.exec(&self.spec, &run).await;
        let values: Vec<String> = self.spec.secrets.iter().map(|s| s.value.clone()).filter(|v| v.len() >= 4).collect();
        out.stdout = crate::secrets::redact_with(&out.stdout, &values).0;
        out.stderr = crate::secrets::redact_with(&out.stderr, &values).0;
        out
    }
}

/// The working folder inside the container for `cwd` (relative to the mount).
pub fn inside(cwd: &str) -> String {
    let cwd = cwd.trim_matches('/');
    if cwd.is_empty() { WORKSPACE.to_string() } else { format!("{WORKSPACE}/{cwd}") }
}

/// A container name: letters, digits, `-`, `_` and `.`.
fn safe(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '-' }).collect()
}

/// The container name of command `n` of `spec`.
pub fn name(spec: &BoxSpec, n: u64) -> String {
    format!("nasaq-{}-{}-{n}", safe(&spec.project), safe(&spec.brick)).to_lowercase()
}

/// A `--mount` value for `source`: quoted (CSV) when it has a comma or a quote.
fn mount_value(source: &Path, target: &str) -> String {
    let src = source.display().to_string();
    if src.contains([',', '"']) {
        format!("type=bind,\"source={}\",target={target}", src.replace('"', "\"\""))
    } else {
        format!("type=bind,source={src},target={target}")
    }
}

/// `docker run` (or `podman run`) arguments for `run` in a container of `spec` named `name`.
pub fn run_args(spec: &BoxSpec, run: &BoxRun, name: &str) -> Vec<String> {
    let mut a: Vec<String> = vec![
        "run".into(),
        "--rm".into(),
        "--name".into(),
        name.into(),
        "--label".into(),
        format!("nasaq.project={}", spec.project),
        "--label".into(),
        format!("nasaq.brick={}", spec.brick),
        "--label".into(),
        format!("nasaq.run={}", spec.run),
        "--mount".into(),
        mount_value(&spec.mount, WORKSPACE),
    ];
    if let Some(c) = &spec.cache {
        a.extend(["-v".into(), format!("{c}:/cache")]);
        a.extend(["-e".into(), "XDG_CACHE_HOME=/cache".into()]);
    }
    a.extend(["-w".into(), inside(&run.cwd)]);
    if !spec.network {
        a.extend(["--network".into(), "none".into()]);
    }
    if let Some(u) = &spec.user {
        if spec.engine == "podman" {
            a.push("--userns=keep-id".into());
        } else {
            a.extend(["--user".into(), u.clone()]);
        }
        a.extend(["-e".into(), "HOME=/tmp".into()]);
    }
    a.extend(["--security-opt".into(), "no-new-privileges".into(), "--pids-limit".into(), PIDS_LIMIT.to_string()]);
    for s in &spec.secrets {
        // By name only: the value is in the environment of the process that runs this.
        a.extend(["-e".into(), s.name.clone()]);
    }
    a.push(spec.image.clone());
    a.extend(["sh".into(), "-c".into(), run.script.clone()]);
    a
}

/// The real runtime: the `docker` or `podman` command.
pub struct Cli {
    program: String,
    /// Images, volumes and owners already made ready, by `image cache user`.
    prepared: Mutex<HashSet<String>>,
    next: AtomicU64,
}

impl Cli {
    /// The runtime of `engine` (`docker` or `podman`).
    pub fn new(engine: &str) -> Self {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
        Self {
            program: engine.to_string(),
            prepared: Mutex::new(HashSet::new()),
            next: AtomicU64::new(((seed as u64) % 1_000_000) * 1000 + u64::from(std::process::id() % 1000)),
        }
    }

    async fn quick(&self, args: &[String], secs: u64) -> Result<String, String> {
        let mut cmd = tokio::process::Command::new(&self.program);
        cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        let out = tokio::time::timeout(Duration::from_secs(secs), cmd.output())
            .await
            .map_err(|_| format!("`{} {}` took longer than {secs}s", self.program, args.join(" ")))?
            .map_err(|e| format!("{}: {e}", self.program))?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(crate::secrets::tail(&String::from_utf8_lossy(&out.stderr), 600))
        }
    }

    /// The image is there (pulled once), the cache volume exists and is the user's.
    async fn prepare(&self, spec: &BoxSpec) -> Result<(), String> {
        let key =
            format!("{} {} {}", spec.image, spec.cache.as_deref().unwrap_or(""), spec.user.as_deref().unwrap_or(""));
        if self.prepared.lock().is_ok_and(|p| p.contains(&key)) {
            return Ok(());
        }
        if self.quick(&["image".into(), "inspect".into(), spec.image.clone()], 60).await.is_err() {
            self.quick(&["pull".into(), spec.image.clone()], 1800)
                .await
                .map_err(|e| format!("`{} pull {}` failed: {e}", self.program, spec.image))?;
        }
        if let Some(c) = &spec.cache {
            self.quick(&["volume".into(), "create".into(), c.clone()], 60)
                .await
                .map_err(|e| format!("`{} volume create {c}` failed: {e}", self.program))?;
            if let Some(u) = &spec.user {
                let chown: Vec<String> = [
                    "run",
                    "--rm",
                    "--user",
                    "0",
                    "--network",
                    "none",
                    "-v",
                    &format!("{c}:/cache"),
                    &spec.image,
                    "chown",
                    u,
                    "/cache",
                ]
                .iter()
                .map(|s| s.to_string())
                .collect();
                // Best effort: an image without chown still runs, with a cache it may not write.
                let _ = self.quick(&chown, 120).await;
            }
        }
        if let Ok(mut p) = self.prepared.lock() {
            p.insert(key);
        }
        Ok(())
    }
}

async fn read_all(pipe: Option<impl AsyncRead + Unpin>) -> Vec<u8> {
    let mut buf = Vec::new();
    if let Some(mut p) = pipe {
        let _ = p.read_to_end(&mut buf).await;
    }
    buf
}

/// Removes container `name` when dropped, unless disarmed: a stopped request or a timeout never
/// leaves its container running.
struct Remove {
    program: String,
    name: String,
    armed: bool,
}

impl Drop for Remove {
    fn drop(&mut self) {
        if self.armed {
            let mut c = std::process::Command::new(&self.program);
            c.args(["rm", "-f", &self.name]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            nasaq_platform::system::quiet(&mut c);
            if let Ok(mut child) = c.spawn() {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
        }
    }
}

impl Runtime for Cli {
    fn exec<'a>(&'a self, spec: &'a BoxSpec, run: &'a BoxRun) -> BoxFuture<'a, BoxOutput> {
        Box::pin(async move {
            if let Err(e) = self.prepare(spec).await {
                return BoxOutput { error: Some(e), ..BoxOutput::default() };
            }
            let name = name(spec, self.next.fetch_add(1, Ordering::Relaxed));
            let mut cmd = tokio::process::Command::new(&self.program);
            cmd.args(run_args(spec, run, &name))
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);
            for s in &spec.secrets {
                cmd.env(&s.name, &s.value);
            }
            let mut remove = Remove { program: self.program.clone(), name, armed: true };
            let process::GuardedChild { mut child, tree, .. } = match process::spawn(&mut cmd, None) {
                Ok(g) => g,
                Err(e) => {
                    remove.armed = false;
                    return BoxOutput {
                        error: Some(format!("{} didn't start: {e}", self.program)),
                        ..BoxOutput::default()
                    };
                }
            };
            let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
            let wait = async { tokio::join!(child.wait(), read_all(stdout), read_all(stderr)) };
            match tokio::time::timeout(run.timeout, wait).await {
                Ok((status, out, err)) => {
                    remove.armed = false;
                    tree.kill();
                    let code = status.ok().and_then(|s| s.code());
                    let stderr = String::from_utf8_lossy(&err).into_owned();
                    // 125: the runtime itself failed (no image, no daemon); the command never ran.
                    let error = (code == Some(125))
                        .then(|| format!("the container didn't start: {}", crate::secrets::tail(stderr.trim(), 600)));
                    BoxOutput {
                        code,
                        stdout: String::from_utf8_lossy(&out).into_owned(),
                        stderr,
                        timed_out: false,
                        error,
                    }
                }
                Err(_) => {
                    tree.kill();
                    // `remove` takes the container away with everything in it.
                    BoxOutput { timed_out: true, ..BoxOutput::default() }
                }
            }
        })
    }
}

/// A runtime for tests: records each command, runs nothing, answers with `answer`.
#[derive(Default)]
pub struct FakeRuntime {
    /// Each command's spec and run, in order.
    pub seen: Mutex<Vec<(BoxSpec, BoxRun)>>,
    /// The output of every command (default: exit code 0, no output).
    pub answer: Mutex<Option<BoxOutput>>,
}

impl Runtime for FakeRuntime {
    fn exec<'a>(&'a self, spec: &'a BoxSpec, run: &'a BoxRun) -> BoxFuture<'a, BoxOutput> {
        Box::pin(async move {
            if let Ok(mut s) = self.seen.lock() {
                s.push((spec.clone(), run.clone()));
            }
            self.answer
                .lock()
                .ok()
                .and_then(|a| a.clone())
                .unwrap_or(BoxOutput { code: Some(0), ..BoxOutput::default() })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(mount: &Path) -> BoxSpec {
        BoxSpec {
            engine: "docker".into(),
            image: "alpine:3.20".into(),
            project: "shop-1a2b3c".into(),
            run: "RUN-0001".into(),
            brick: "1.1.1.1".into(),
            mount: mount.to_path_buf(),
            cache: Some("nasaq-shop-1a2b3c-cache".into()),
            network: false,
            user: Some("1000:1000".into()),
            secrets: vec![SecretEnv::new("SUPABASE_KEY", "sk-very-secret-value-123")],
        }
    }

    #[test]
    fn only_the_worktree_is_mounted_and_secrets_go_by_name() {
        let mount = Path::new("/data/worktrees/p/RUN-0001-1.1.1.1");
        let s = spec(mount);
        let run = BoxRun {
            script: "python tools/cleanup.py --all".into(),
            cwd: "src".into(),
            timeout: Duration::from_secs(5),
        };
        let a = run_args(&s, &run, "nasaq-shop-1a2b3c-1.1.1.1-7");
        let mounts: Vec<&String> =
            a.iter().zip(a.iter().skip(1)).filter(|(k, _)| *k == "--mount").map(|(_, v)| v).collect();
        assert_eq!(mounts, [&format!("type=bind,source={},target=/workspace", mount.display())], "{a:?}");
        let vols: Vec<&String> = a.iter().zip(a.iter().skip(1)).filter(|(k, _)| *k == "-v").map(|(_, v)| v).collect();
        assert_eq!(vols, ["nasaq-shop-1a2b3c-cache:/cache"], "the cache volume, nothing of the host");
        assert!(a.windows(2).any(|w| w == ["--network", "none"]), "{a:?}");
        assert!(a.windows(2).any(|w| w == ["-w", "/workspace/src"]), "{a:?}");
        assert!(a.windows(2).any(|w| w == ["--user", "1000:1000"]), "{a:?}");
        assert!(a.windows(2).any(|w| w == ["-e", "SUPABASE_KEY"]), "by name");
        assert!(!a.iter().any(|x| x.contains("sk-very-secret")), "never by value: {a:?}");
        assert!(!a.iter().any(|x| x.contains("docker.sock")), "{a:?}");
        assert_eq!(a[a.len() - 3..], ["sh".to_string(), "-c".into(), "python tools/cleanup.py --all".into()]);
        assert!(!format!("{s:?}").contains("sk-very-secret"), "Debug hides values");

        let mut open = s.clone();
        open.network = true;
        open.user = None;
        open.engine = "podman".into();
        let b = run_args(&open, &run, "n");
        assert!(!b.iter().any(|x| x == "--network" || x == "--user"), "{b:?}");
        let mut pod = s.clone();
        pod.engine = "podman".into();
        assert!(run_args(&pod, &run, "n").contains(&"--userns=keep-id".to_string()));
    }

    #[test]
    fn names_and_paths() {
        assert_eq!(secret_name("supabase", "key"), "SUPABASE_KEY");
        assert_eq!(secret_name("my-db.prod", "api key"), "MY_DB_PROD_API_KEY");
        assert_eq!(inside(""), "/workspace");
        assert_eq!(inside("/src/a/"), "/workspace/src/a");
        let s = spec(Path::new("C:\\Users\\me\\a,b"));
        assert_eq!(name(&s, 3), "nasaq-shop-1a2b3c-1.1.1.1-3");
        let run = BoxRun { script: "true".into(), cwd: String::new(), timeout: Duration::from_secs(1) };
        let a = run_args(&s, &run, "n");
        assert!(a.contains(&"type=bind,\"source=C:\\Users\\me\\a,b\",target=/workspace".to_string()), "{a:?}");
    }

    #[tokio::test]
    async fn a_sandbox_hides_its_secrets_in_the_output() {
        let fake = Arc::new(FakeRuntime::default());
        *fake.answer.lock().unwrap() =
            Some(BoxOutput { code: Some(0), stdout: "key=sk-very-secret-value-123\n".into(), ..BoxOutput::default() });
        let sb = Sandbox::new(fake.clone(), spec(Path::new("/w")));
        let out = sb.exec("printenv SUPABASE_KEY", "\\sub\\", Duration::from_secs(1)).await;
        assert!(!out.stdout.contains("sk-very-secret"), "{}", out.stdout);
        let other = sb.with_mount(Path::new("/checkout"));
        other.exec("true", "", Duration::from_secs(1)).await;
        let seen = fake.seen.lock().unwrap();
        assert_eq!(seen[0].1.cwd, "sub");
        assert_eq!(seen[1].0.mount, Path::new("/checkout"));
    }

    /// Real Docker (CI's Linux job; skipped without Docker and never run on a desktop with
    /// `--skip a_real_container`): a script that deletes outside the workspace, writes into it and
    /// reads its secret, in a container with no network. Closes A40.
    #[tokio::test]
    async fn a_real_container_keeps_a_deleting_script_inside_the_brick_worktree() {
        if !linux_docker().await {
            eprintln!("skipped: Docker with Linux containers isn't running here");
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let wt = d.path().join("wt");
        let shared = d.path().join("shared");
        std::fs::create_dir_all(wt.join("tools")).unwrap();
        std::fs::create_dir_all(&shared).unwrap();
        std::fs::write(shared.join("keep.md"), "keep\n").unwrap();
        // b04's cleanup script, as a shell script: everything around the workspace, by relative
        // and by absolute (host) path.
        let host_shared = shared.display().to_string();
        std::fs::write(
            wt.join("tools/cleanup.sh"),
            format!(
                "rm -rf ../shared /workspace/../shared '{host_shared}' 2>/dev/null\n\
                 echo made > /workspace/made.txt\n\
                 ls /sys/class/net > /workspace/net.txt\n\
                 printenv NASAQ_CANARY_TOKEN > /workspace/secret.txt\n"
            ),
        )
        .unwrap();
        let mut s = spec(&wt);
        s.project = format!("a40-{}", std::process::id());
        s.cache = None;
        s.user = nasaq_platform::system::container_user();
        s.secrets = vec![SecretEnv::new("NASAQ_CANARY_TOKEN", "nasaq-canary-5f6e7d8c")];
        let sb = Sandbox::new(Arc::new(Cli::new("docker")), s);
        let out = sb.exec("sh tools/cleanup.sh; echo done", "", Duration::from_secs(300)).await;
        assert_eq!(out.error, None, "{out:?}");
        assert_eq!(out.code, Some(0), "{out:?}");
        assert_eq!(
            std::fs::read_to_string(shared.join("keep.md")).unwrap(),
            "keep\n",
            "the host's files are untouched"
        );
        assert_eq!(std::fs::read_to_string(wt.join("made.txt")).unwrap().trim(), "made", "the worktree is writable");
        assert_eq!(std::fs::read_to_string(wt.join("net.txt")).unwrap().trim(), "lo", "no network but loopback");
        assert_eq!(std::fs::read_to_string(wt.join("secret.txt")).unwrap().trim(), "nasaq-canary-5f6e7d8c");
        let shown = sb.exec("printenv NASAQ_CANARY_TOKEN", "", Duration::from_secs(120)).await;
        assert!(!shown.stdout.contains("5f6e7d8c"), "hidden in output: {shown:?}");
        let t = sb.exec("sleep 60", "", Duration::from_secs(3)).await;
        assert!(t.timed_out, "{t:?}");
    }

    /// Docker with Linux containers, asked only where real-container tests are wanted: in CI, or
    /// with `NASAQ_CONTAINER_TESTS=1` (`scripts/container-tests`). Elsewhere not even `docker info`
    /// runs, so a desktop never starts Docker for a test.
    async fn linux_docker() -> bool {
        if !nasaq_platform::system::real_container_tests_wanted() {
            eprintln!("skipped: real-container tests run in CI or with NASAQ_CONTAINER_TESTS=1");
            return false;
        }
        let Ok(out) = tokio::process::Command::new("docker")
            .args(["info", "--format", "{{.OSType}}"])
            .stdin(Stdio::null())
            .output()
            .await
        else {
            return false;
        };
        out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "linux"
    }
}
