//! What this computer is and what it has: the OS, finding a program on `PATH`, WSL on Windows,
//! and the name of the official Node build for this OS (Al-Muassis's detection, pipeline.md §8).
//!
//! Nothing here installs or changes anything; [`wsl`] only asks `wsl.exe` to list its
//! distributions, with a time limit.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The operating system, for people and for picking install commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OsInfo {
    /// `windows`, `linux` or `macos`.
    pub family: &'static str,
    /// The OS version as the OS reports it (`10.0.26300`, `Ubuntu 24.04.1 LTS`), or empty.
    pub version: String,
    /// `x86_64`, `aarch64`…
    pub arch: &'static str,
}

/// This computer's OS.
pub fn os_info() -> OsInfo {
    OsInfo { family: family(), version: os_version(), arch: std::env::consts::ARCH }
}

/// `windows`, `linux` or `macos` (or another `std::env::consts::OS` value).
pub fn family() -> &'static str {
    std::env::consts::OS
}

#[cfg(windows)]
fn os_version() -> String {
    // `ver` prints "Microsoft Windows [Version 10.0.26300.1234]".
    let mut cmd = Command::new("cmd");
    cmd.args(["/d", "/c", "ver"]);
    let text = output_text(&mut cmd, Duration::from_secs(5)).unwrap_or_default();
    text.split("Version ").nth(1).map(|v| v.trim().trim_end_matches(']').to_string()).unwrap_or_default()
}

#[cfg(target_os = "linux")]
fn os_version() -> String {
    let text = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    text.lines()
        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
        .map(|v| v.trim_matches('"').to_string())
        .unwrap_or_default()
}

#[cfg(not(any(windows, target_os = "linux")))]
fn os_version() -> String {
    String::new()
}

/// What a program file is called here: `node.exe` on Windows, `node` elsewhere.
pub fn exe_name(program: &str) -> String {
    if cfg!(windows) && Path::new(program).extension().is_none() {
        format!("{program}.exe")
    } else {
        program.to_string()
    }
}

/// The file names `program` may have here, in the order Windows tries them (`PATHEXT`).
fn candidates(program: &str) -> Vec<String> {
    if !cfg!(windows) || Path::new(program).extension().is_some() {
        return vec![program.to_string()];
    }
    let exts = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    exts.split(';').filter(|e| !e.is_empty()).map(|e| format!("{program}{}", e.to_ascii_lowercase())).collect()
}

/// The first file `program` names in `dirs` (with `PATHEXT` on Windows).
pub fn which_in(program: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let names = candidates(program);
    for dir in dirs {
        for n in &names {
            let p = dir.join(n);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Where `program` is on `PATH`, if it is. On Windows the Microsoft Store's stand-ins for Python
/// (`WindowsApps\python.exe`, which only opens the Store) are skipped.
pub fn which(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let dirs: Vec<PathBuf> = std::env::split_paths(&path)
        .filter(|d| !(cfg!(windows) && d.to_string_lossy().to_ascii_lowercase().ends_with("\\windowsapps")))
        .collect();
    which_in(program, &dirs)
}

/// Runs `cmd` without a console window and returns stdout and stderr as text, or `None` when it
/// didn't start, failed, or took longer than `timeout` (it is killed then).
pub fn output_text(cmd: &mut Command, timeout: Duration) -> Option<String> {
    quiet(cmd);
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    let mut out = child.stdout.take()?;
    let mut err = child.stderr.take()?;
    let reader = std::thread::spawn(move || {
        let mut a = Vec::new();
        let mut b = Vec::new();
        let _ = std::io::Read::read_to_end(&mut out, &mut a);
        let _ = std::io::Read::read_to_end(&mut err, &mut b);
        (a, b)
    });
    let end = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let (a, b) = reader.join().ok()?;
    status.success().then(|| format!("{}{}", decode(&a), decode(&b)))
}

/// Text from a program: UTF-16LE when it looks like it (`wsl.exe` writes that), else UTF-8.
fn decode(bytes: &[u8]) -> String {
    let utf16 = bytes.len() >= 2 && bytes.len().is_multiple_of(2) && bytes.iter().skip(1).step_by(2).all(|b| *b == 0);
    if utf16 {
        let units: Vec<u16> = bytes.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&units).replace('\0', "");
    }
    String::from_utf8_lossy(bytes).replace('\0', "")
}

/// Don't open a console window for `cmd` (Windows); nothing elsewhere.
pub fn quiet(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(crate::process::CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// The user and group ids a container's processes should run as so that the files they write in a
/// bind-mounted folder stay this user's (`uid:gid`); `None` where the runtime maps files itself
/// (Docker Desktop on Windows).
pub fn container_user() -> Option<String> {
    #[cfg(unix)]
    {
        // SAFETY: getuid and getgid have no preconditions and can't fail.
        let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
        Some(format!("{uid}:{gid}"))
    }
    #[cfg(not(unix))]
    {
        None
    }
}

/// Whether tests that start real containers may run here: in CI (`CI=true`) or when asked with
/// `NASAQ_CONTAINER_TESTS=1` (`scripts/container-tests`); never by default on a desktop, so a
/// test never starts Docker there (ADR 0028).
pub fn real_container_tests_wanted() -> bool {
    let on = |k: &str| {
        std::env::var(k).is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
    };
    on("NASAQ_CONTAINER_TESTS") || on("CI")
}

/// WSL on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Wsl {
    /// Only Windows has WSL.
    pub applicable: bool,
    /// `wsl.exe` answers with a list of distributions.
    pub available: bool,
    /// 2 when a distribution runs on WSL 2.
    pub version: Option<u8>,
    pub distros: Vec<String>,
}

/// Whether WSL is there (Windows only; `applicable: false` elsewhere). Asks `wsl.exe --list
/// --verbose`, which installs nothing.
pub fn wsl() -> Wsl {
    if !cfg!(windows) {
        return Wsl::default();
    }
    let Some(exe) = which("wsl") else { return Wsl { applicable: true, ..Wsl::default() } };
    let mut cmd = Command::new(exe);
    cmd.args(["--list", "--verbose"]);
    let Some(text) = output_text(&mut cmd, Duration::from_secs(10)) else {
        return Wsl { applicable: true, ..Wsl::default() };
    };
    parse_wsl_list(&text)
}

/// Reads `wsl --list --verbose`: a header, then `* NAME STATE VERSION` lines.
fn parse_wsl_list(text: &str) -> Wsl {
    let mut out = Wsl { applicable: true, available: true, ..Wsl::default() };
    for line in text.lines().skip(1) {
        let cols: Vec<&str> = line.trim_start_matches(['*', ' ']).split_whitespace().collect();
        if cols.len() < 3 {
            continue;
        }
        out.distros.push(cols[0].to_string());
        if let Ok(v) = cols[cols.len() - 1].parse::<u8>() {
            out.version = Some(out.version.map_or(v, |o| o.max(v)));
        }
    }
    out
}

/// How an official Node build is packed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Archive {
    Zip,
    TarXz,
    TarGz,
}

/// The official Node build for this OS: the file name in `https://nodejs.org/dist/v<version>/`,
/// how it is packed, and the folder inside it with the `node` program (relative to the top folder).
pub fn node_build(version: &str) -> Option<(String, Archive, &'static str)> {
    let v = version.trim_start_matches('v');
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        _ => return None,
    };
    match family() {
        "windows" => Some((format!("node-v{v}-win-{arch}.zip"), Archive::Zip, "")),
        "linux" => Some((format!("node-v{v}-linux-{arch}.tar.xz"), Archive::TarXz, "bin")),
        "macos" => Some((format!("node-v{v}-darwin-{arch}.tar.gz"), Archive::TarGz, "bin")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_os_is_named() {
        let os = os_info();
        assert!(["windows", "linux", "macos"].contains(&os.family) || !os.family.is_empty());
        assert!(!os.arch.is_empty());
    }

    #[test]
    fn programs_are_found_in_folders() {
        let d = tempfile::tempdir().unwrap();
        let name = exe_name("tool");
        std::fs::write(d.path().join(&name), "").unwrap();
        assert_eq!(which_in("tool", &[d.path().to_path_buf()]), Some(d.path().join(&name)));
        assert_eq!(which_in("nothing", &[d.path().to_path_buf()]), None);
    }

    #[test]
    fn wsl_lists_are_read_and_utf16_is_decoded() {
        let text =
            "  NAME      STATE           VERSION\n* Ubuntu    Running         2\n  Debian    Stopped         1\n";
        let w = parse_wsl_list(text);
        assert_eq!(
            (w.available, w.version, w.distros.clone()),
            (true, Some(2), vec!["Ubuntu".into(), "Debian".into()])
        );
        let utf16: Vec<u8> = "hi\n".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        assert_eq!(decode(&utf16), "hi\n");
        assert_eq!(decode(b"plain"), "plain");
        if !cfg!(windows) {
            assert!(!wsl().applicable);
        }
    }

    #[test]
    fn node_builds_are_named_for_this_os() {
        if let Some((file, _, _)) = node_build("22.11.0") {
            assert!(file.starts_with("node-v22.11.0-"), "{file}");
        }
    }

    #[test]
    fn a_program_that_hangs_is_stopped() {
        let mut cmd = if cfg!(windows) {
            let mut c = Command::new("powershell");
            c.args(["-NoProfile", "-Command", "Start-Sleep 5"]);
            c
        } else {
            let mut c = Command::new("sleep");
            c.arg("5");
            c
        };
        let start = Instant::now();
        assert_eq!(output_text(&mut cmd, Duration::from_millis(300)), None);
        assert!(start.elapsed() < Duration::from_secs(4));
    }
}
