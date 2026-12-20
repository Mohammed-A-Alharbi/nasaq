//! The shell that runs commands: PowerShell on Windows, bash (or sh) elsewhere.

use std::path::{Path, PathBuf};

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

#[cfg(test)]
mod tests {
    use super::*;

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
