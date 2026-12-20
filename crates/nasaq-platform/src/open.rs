//! Opening a file or folder the way the user's desktop does: the default app for a file, the file
//! manager for a folder, or the file manager with the file selected (`reveal`).

use std::path::Path;
use std::process::{Command, Stdio};

use crate::PlatformError;

/// Opens `path` with the system's default app, or shows it in the file manager when `reveal`.
/// Returns once the opener has been started; it doesn't wait for the app.
pub fn open_path(path: &Path, reveal: bool) -> Result<(), PlatformError> {
    if !path.exists() {
        return Err(PlatformError::Io {
            path: path.to_path_buf(),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "doesn't exist"),
        });
    }
    let mut cmd = opener(path, reveal);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    cmd.spawn().map(|_| ()).map_err(|source| PlatformError::Os { what: "starting the opener", source })
}

#[cfg(windows)]
fn opener(path: &Path, reveal: bool) -> Command {
    let mut c = Command::new("explorer.exe");
    if reveal {
        let mut arg = std::ffi::OsString::from("/select,");
        arg.push(path.as_os_str());
        c.arg(arg);
    } else {
        c.arg(path);
    }
    c
}

#[cfg(not(windows))]
fn opener(path: &Path, reveal: bool) -> Command {
    // Linux desktops have no common "select this file" call: reveal opens the containing folder.
    let target = if reveal { path.parent().unwrap_or(path) } else { path };
    let mut c = Command::new("xdg-open");
    c.arg(target);
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_path_is_refused_before_anything_starts() {
        let err = open_path(Path::new("definitely/not/here.txt"), false).unwrap_err();
        assert!(err.to_string().contains("doesn't exist"), "{err}");
    }
}
