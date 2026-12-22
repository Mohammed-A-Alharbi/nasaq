//! The shell that runs commands: PowerShell on Windows, bash (or sh) elsewhere; and the POSIX
//! shell that runs plan checks the same way on every OS (Git's bash on Windows).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Which kind of shell [`Shell`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind {
    /// Windows PowerShell (`powershell.exe`).
    PowerShell,
    /// GNU bash.
    Bash,
    /// A POSIX `sh`, when bash isn't installed.
    Sh,
}

/// A shell found on this machine, and how to hand it a command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shell {
    kind: ShellKind,
    program: PathBuf,
}

impl Shell {
    /// The shell NASAQ uses on this OS.
    pub fn detect() -> Self {
        if cfg!(windows) {
            Self { kind: ShellKind::PowerShell, program: PathBuf::from("powershell.exe") }
        } else if Path::new("/bin/bash").exists() {
            Self { kind: ShellKind::Bash, program: PathBuf::from("/bin/bash") }
        } else {
            Self { kind: ShellKind::Sh, program: PathBuf::from("/bin/sh") }
        }
    }

    /// A POSIX shell that runs the same command line on every OS: bash (or sh) on Linux, and on
    /// Windows the bash that ships with Git for Windows (never WSL's `bash.exe`). `None` when
    /// Windows has no Git bash.
    pub fn posix() -> Option<Self> {
        static FOUND: OnceLock<Option<Shell>> = OnceLock::new();
        FOUND
            .get_or_init(|| {
                if !cfg!(windows) {
                    return Some(Self::detect());
                }
                git_bash().map(|program| Self { kind: ShellKind::Bash, program })
            })
            .clone()
    }

    /// Which kind of shell this is.
    pub fn kind(&self) -> ShellKind {
        self.kind
    }

    /// The program to start.
    pub fn program(&self) -> &Path {
        &self.program
    }

    /// The name to show people and models: `PowerShell`, `bash` or `sh`.
    pub fn name(&self) -> &'static str {
        match self.kind {
            ShellKind::PowerShell => "PowerShell",
            ShellKind::Bash => "bash",
            ShellKind::Sh => "sh",
        }
    }

    /// The arguments that run `script` non-interactively.
    ///
    /// PowerShell gets UTF-8 output and a real exit code for both native commands and cmdlets.
    /// Windows PowerShell 5.1 turns a native program's stderr into errors when it's redirected
    /// (`2>&1`), which sets `$?` false; that alone doesn't make a run fail when the program's own
    /// exit code was 0 and no cmdlet failed.
    pub fn args(&self, script: &str) -> Vec<String> {
        match self.kind {
            ShellKind::PowerShell => {
                let wrapped = format!(
                    "[Console]::OutputEncoding=[Text.Encoding]::UTF8; $OutputEncoding=[Text.Encoding]::UTF8\n\
                     {script}\n\
                     $__nasaq_ok = $?; $__nasaq_code = $LASTEXITCODE\n\
                     $__nasaq_failed = @($Error | Where-Object {{ $_.FullyQualifiedErrorId -notlike 'NativeCommandError*' }}).Count -gt 0\n\
                     if ($__nasaq_code) {{ exit $__nasaq_code }} elseif (-not $__nasaq_ok -and ($null -eq $__nasaq_code -or $__nasaq_failed)) {{ exit 1 }}"
                );
                ["-NoLogo", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command"]
                    .into_iter()
                    .map(String::from)
                    .chain([wrapped])
                    .collect()
            }
            ShellKind::Bash | ShellKind::Sh => vec!["-c".into(), script.into()],
        }
    }

    /// A command that runs `script`, with no console window on Windows.
    pub fn command(&self, script: &str) -> tokio::process::Command {
        let mut c = tokio::process::Command::new(&self.program);
        c.args(self.args(script));
        #[cfg(windows)]
        c.creation_flags(crate::process::CREATE_NO_WINDOW);
        c
    }
}

/// Git for Windows' bash: `<git>/bin/bash.exe`, found from `git --exec-path`
/// (`<git>/<mingw64|ucrt64|clangarm64>/libexec/git-core`) or the usual install folders.
fn git_bash() -> Option<PathBuf> {
    let mut cmd = std::process::Command::new("git");
    cmd.arg("--exec-path").stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        cmd.creation_flags(crate::process::CREATE_NO_WINDOW);
    }
    let mut candidates = Vec::new();
    if let Ok(out) = cmd.output()
        && out.status.success()
    {
        let exec = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
        if let Some(root) = exec.ancestors().nth(3) {
            candidates.push(root.join("bin").join("bash.exe"));
            candidates.push(root.join("usr").join("bin").join("bash.exe"));
        }
    }
    for var in ["ProgramFiles", "ProgramW6432", "LOCALAPPDATA"] {
        if let Some(base) = std::env::var_os(var) {
            let base = PathBuf::from(base);
            candidates.push(base.join("Git").join("bin").join("bash.exe"));
            candidates.push(base.join("Programs").join("Git").join("bin").join("bash.exe"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// The folders a project's virtual environment puts its programs in, under `dir` (`.venv/bin`,
/// or `.venv/Scripts` on Windows; also `venv` and `env`), the ones that exist.
pub fn venv_bins(dir: &Path) -> Vec<PathBuf> {
    let bin = if cfg!(windows) { "Scripts" } else { "bin" };
    [".venv", "venv", "env"]
        .iter()
        .map(|v| dir.join(v).join(bin))
        .filter(|p| p.join(if cfg!(windows) { "python.exe" } else { "python" }).is_file())
        .collect()
}

/// Writes an executable POSIX shell script at `path` (LF line ends; mode 755 on Unix).
pub fn write_script(path: &Path, text: &str) -> std::io::Result<()> {
    std::fs::write(path, text.replace("\r\n", "\n"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_posix_shell_runs_plan_checks_where_git_is_installed() {
        // CI and dev machines have Git, so Windows finds Git's bash and Linux uses its own.
        let s = Shell::posix().expect("a POSIX shell");
        assert_ne!(s.kind(), ShellKind::PowerShell);
        assert!(!s.program().to_string_lossy().to_lowercase().contains("system32"), "never WSL's bash");
        let out = std::process::Command::new(s.program())
            .args(s.args("x=$((1+2)); test \"$x\" = 3 && ! false && echo ok | grep -q ok"))
            .output()
            .expect("run");
        assert!(out.status.success(), "{out:?}");
    }

    #[test]
    fn detects_the_os_shell() {
        let s = Shell::detect();
        if cfg!(windows) {
            assert_eq!(s.kind(), ShellKind::PowerShell);
            assert_eq!(s.args("echo hi")[5], "-Command");
        } else {
            assert_eq!(s.args("echo hi"), ["-c", "echo hi"]);
        }
    }

    #[tokio::test]
    async fn exit_codes_are_the_programs_own() {
        let sh = Shell::detect();
        let code = |script: &'static str| {
            let sh = sh.clone();
            async move { sh.command(script).output().await.unwrap().status.code() }
        };
        // A program that writes to stderr and succeeds, with stderr redirected (PowerShell 5.1
        // makes those lines errors), still succeeds.
        let ok =
            if cfg!(windows) { "cmd /c \"echo warn 1>&2\" 2>&1 | Select-Object -Last 1" } else { "echo warn 1>&2" };
        assert_eq!(code(ok).await, Some(0));
        let fail = if cfg!(windows) { "cmd /c exit 3" } else { "exit 3" };
        assert_eq!(code(fail).await, Some(3));
        if cfg!(windows) {
            assert_eq!(code("Get-Item C:\\no\\such\\file").await, Some(1), "a failing cmdlet still fails");
            assert_eq!(code("cmd /c exit 0; Get-Item C:\\no\\such\\file").await, Some(1));
        }
    }

    #[tokio::test]
    async fn runs_a_command() {
        let out = Shell::detect().command("echo hello").output().await.unwrap();
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains("hello"));
    }
}
