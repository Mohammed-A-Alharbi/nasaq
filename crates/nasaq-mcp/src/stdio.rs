//! The stdio transport: the server is a child process; one JSON-RPC message per line on its stdin
//! and stdout; stderr is kept (the last part) for diagnostics.
//!
//! The child is started with `nasaq_platform::process::spawn`, so the server and everything it
//! starts are stopped together when the client is closed or dropped.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nasaq_platform::process::{self, ProcessTree};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::task::JoinHandle;

use crate::McpError;
use crate::jsonrpc::{self, Incoming, Outcome};

/// The largest message NASAQ reads from a server.
pub(crate) const MAX_MESSAGE: usize = 32 * 1024 * 1024;
/// How much of the server's stderr is kept.
const STDERR_KEEP: usize = 16 * 1024;
/// How much of the kept stderr goes into an error message.
const STDERR_IN_ERROR: usize = 2000;
/// How long `close` waits for the server to exit after its stdin is closed.
const EXIT_GRACE: Duration = Duration::from_secs(2);

/// A running stdio server.
pub(crate) struct StdioTransport {
    child: Child,
    /// Kills the server and its children when dropped.
    tree: ProcessTree,
    stdin: Option<ChildStdin>,
    stdout: ChildStdout,
    /// Bytes read from stdout that don't yet make a whole line.
    pending: Vec<u8>,
    chunk: Vec<u8>,
    stderr: Arc<Mutex<Vec<u8>>>,
    stderr_task: Option<JoinHandle<()>>,
}

impl StdioTransport {
    /// Start the server.
    pub(crate) fn spawn(
        command: &str,
        args: &[String],
        env: &BTreeMap<String, String>,
        cwd: Option<&Path>,
    ) -> Result<Self, McpError> {
        if command.trim().is_empty() {
            return Err(McpError::Start("the server definition has no command".into()));
        }
        let path = env.iter().find(|(k, _)| k.eq_ignore_ascii_case("PATH")).map(|(_, v)| OsString::from(v));
        let program = resolve_program(command, path.or_else(|| std::env::var_os("PATH")));
        let mut cmd = Command::new(&program);
        cmd.args(args).envs(env).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        let mut guarded =
            process::spawn(&mut cmd, None).map_err(|e| McpError::Start(format!("`{command}` didn't start: {e}")))?;
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (guarded.child.stdin.take(), guarded.child.stdout.take(), guarded.child.stderr.take())
        else {
            return Err(McpError::Start(format!("`{command}` started without its standard streams")));
        };
        let kept = Arc::new(Mutex::new(Vec::new()));
        let stderr_task = tokio::spawn(keep_stderr(stderr, kept.clone()));
        Ok(Self {
            child: guarded.child,
            tree: guarded.tree,
            stdin: Some(stdin),
            stdout,
            pending: Vec::new(),
            chunk: vec![0; 64 * 1024],
            stderr: kept,
            stderr_task: Some(stderr_task),
        })
    }

    /// Send one message.
    pub(crate) async fn send(&mut self, msg: &Value) -> Result<(), McpError> {
        let mut line = serde_json::to_vec(msg).map_err(|e| McpError::Invalid(format!("encoding a message: {e}")))?;
        line.push(b'\n');
        let Some(stdin) = self.stdin.as_mut() else {
            return Err(McpError::Closed("the connection was already closed".into()));
        };
        let written = async {
            stdin.write_all(&line).await?;
            stdin.flush().await
        }
        .await;
        match written {
            Ok(()) => Ok(()),
            Err(e) => Err(self.closed(&format!("writing to it failed ({e})")).await),
        }
    }

    /// Send request `msg` (with id `id`) and wait for its answer, answering the server's own
    /// requests meanwhile. On timeout the request is cancelled.
    pub(crate) async fn request(
        &mut self,
        id: u64,
        msg: &Value,
        timeout: Duration,
        action: &str,
    ) -> Result<Outcome, McpError> {
        let exchange = async {
            self.send(msg).await?;
            self.read_response(id).await
        };
        match tokio::time::timeout(timeout, exchange).await {
            Ok(r) => r,
            Err(_) => {
                let cancel = jsonrpc::notification(
                    "notifications/cancelled",
                    Some(serde_json::json!({ "requestId": id, "reason": "timed out" })),
                );
                let _ = tokio::time::timeout(Duration::from_secs(1), self.send(&cancel)).await;
                Err(McpError::Timeout { action: action.to_string(), after: timeout })
            }
        }
    }

    async fn read_response(&mut self, id: u64) -> Result<Outcome, McpError> {
        loop {
            let line = match self.next_line().await {
                Ok(Some(line)) => line,
                Ok(None) => return Err(self.closed("it closed its output").await),
                Err(e) => return Err(self.closed(&e).await),
            };
            if line.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            // A line that isn't JSON breaks the spec; skip it rather than fail (some servers print
            // a banner).
            let Ok(value) = serde_json::from_slice::<Value>(&line) else { continue };
            for msg in jsonrpc::messages(value) {
                match jsonrpc::classify(msg) {
                    Some(Incoming::Response { id: rid, outcome }) if jsonrpc::id_matches(&rid, id) => {
                        return Ok(outcome);
                    }
                    Some(Incoming::Request { id: rid, method }) => self.send(&jsonrpc::reply_to(rid, &method)).await?,
                    // Late answers to cancelled requests, notifications, and noise.
                    _ => {}
                }
            }
        }
    }

    /// The next line from stdout, without its newline; `None` at end of stream. Cancel-safe: a
    /// partly read line stays in `pending`.
    async fn next_line(&mut self) -> Result<Option<Vec<u8>>, String> {
        loop {
            if let Some(pos) = self.pending.iter().position(|b| *b == b'\n') {
                let mut line: Vec<u8> = self.pending.drain(..=pos).collect();
                line.pop();
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                return Ok(Some(line));
            }
            if self.pending.len() > MAX_MESSAGE {
                return Err(format!("it sent a message over {} MiB", MAX_MESSAGE / (1024 * 1024)));
            }
            let n = self.stdout.read(&mut self.chunk).await.map_err(|e| format!("reading its output failed ({e})"))?;
            if n == 0 {
                return Ok(None);
            }
            self.pending.extend_from_slice(&self.chunk[..n]);
        }
    }

    /// The error for a server that has gone away: why, its exit code, and the end of its stderr.
    async fn closed(&mut self, why: &str) -> McpError {
        let status = tokio::time::timeout(Duration::from_millis(500), self.child.wait()).await;
        if let Some(task) = self.stderr_task.take() {
            let _ = tokio::time::timeout(Duration::from_millis(500), task).await;
        }
        let how = match status {
            Ok(Ok(s)) => match s.code() {
                Some(code) => format!("exit code {code}"),
                None => "ended by a signal".to_string(),
            },
            _ => "still running".to_string(),
        };
        let tail = self.stderr_tail();
        let tail = tail_for_error(&tail);
        if tail.is_empty() {
            McpError::Closed(format!("{why} ({how})"))
        } else {
            McpError::Closed(format!("{why} ({how}); it said: {tail}"))
        }
    }

    /// The last part of what the server wrote to stderr.
    pub(crate) fn stderr_tail(&self) -> String {
        match self.stderr.lock() {
            Ok(kept) => String::from_utf8_lossy(&kept).into_owned(),
            Err(poisoned) => String::from_utf8_lossy(&poisoned.into_inner()).into_owned(),
        }
    }

    /// Stop the server: close its stdin, give it a moment to exit, then stop its whole tree.
    pub(crate) async fn close(mut self) {
        drop(self.stdin.take());
        let _ = tokio::time::timeout(EXIT_GRACE, self.child.wait()).await;
        self.tree.kill();
        let _ = tokio::time::timeout(EXIT_GRACE, self.child.wait()).await;
    }
}

/// Keep the last [`STDERR_KEEP`] bytes of the server's stderr.
async fn keep_stderr(mut stderr: tokio::process::ChildStderr, kept: Arc<Mutex<Vec<u8>>>) {
    let mut buf = vec![0u8; 8192];
    loop {
        let n = match stderr.read(&mut buf).await {
            Ok(0) | Err(_) => return,
            Ok(n) => n,
        };
        let mut k = match kept.lock() {
            Ok(k) => k,
            Err(poisoned) => poisoned.into_inner(),
        };
        k.extend_from_slice(&buf[..n]);
        if k.len() > STDERR_KEEP {
            let cut = k.len() - STDERR_KEEP;
            k.drain(..cut);
        }
    }
}

/// The end of the stderr text, trimmed and short enough for an error message.
fn tail_for_error(tail: &str) -> String {
    let t = tail.trim();
    let count = t.chars().count();
    if count <= STDERR_IN_ERROR {
        t.to_string()
    } else {
        format!("…{}", t.chars().skip(count - STDERR_IN_ERROR).collect::<String>())
    }
}

/// The program to start for `command`. A bare name is looked up in `path` with each `PATHEXT`
/// extension where the system has `PATHEXT` (Windows: `npx` is `npx.cmd`); elsewhere, and when
/// nothing is found, the name is passed on as it is and the OS looks it up.
fn resolve_program(command: &str, path: Option<OsString>) -> PathBuf {
    let given = PathBuf::from(command);
    if given.components().count() != 1 || given.is_absolute() {
        return given;
    }
    let (Some(exts), Some(path)) = (std::env::var_os("PATHEXT"), path) else { return given };
    let exts = exts.to_string_lossy().to_ascii_lowercase();
    let mut names: Vec<String> = Vec::new();
    if given.extension().is_some() {
        names.push(command.to_string());
    }
    names.extend(exts.split(';').filter(|e| !e.is_empty()).map(|e| format!("{command}{e}")));
    for dir in std::env::split_paths(&path) {
        for name in &names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    given
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_used_as_given() {
        assert_eq!(resolve_program("./server", None), PathBuf::from("./server"));
        let abs = std::env::temp_dir().join("server");
        assert_eq!(resolve_program(abs.to_str().unwrap_or_default(), None), abs);
    }

    #[test]
    fn long_stderr_is_cut_from_the_start() {
        let long = "x".repeat(STDERR_IN_ERROR + 50) + "END";
        let t = tail_for_error(&long);
        assert!(t.starts_with('…') && t.ends_with("END"));
        assert_eq!(t.chars().count(), STDERR_IN_ERROR + 1);
    }
}
