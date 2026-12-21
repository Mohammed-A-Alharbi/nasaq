//! Where NASAQ keeps its files for the current user.
//!
//! These paths must stay stable: users already have data in them.
//!
//! | Function | Windows | Linux | Override |
//! |---|---|---|---|
//! | [`data_dir`] | `%LOCALAPPDATA%\nasaq` | `~/.local/share/nasaq` | `NASAQ_DATA` |
//! | [`config_file`] | `%APPDATA%\nasaq\config.json` | `~/.config/nasaq/config.json` | `NASAQ_CONFIG` |
//! | [`runtimes_dir`] | `%LOCALAPPDATA%\nasaq\runtimes` | `~/.local/share/nasaq/runtimes` | `NASAQ_DATA` |
//! | [`default_projects_dir`] | `%USERPROFILE%\NasaqProjects` | `~/NasaqProjects` | |

use std::path::PathBuf;

use crate::PlatformError;

/// The user's home folder.
pub fn home_dir() -> Result<PathBuf, PlatformError> {
    dirs::home_dir().ok_or(PlatformError::NoFolder("home"))
}

/// NASAQ's data folder: `NASAQ_DATA`, else `<local data dir>/nasaq`.
pub fn data_dir() -> Result<PathBuf, PlatformError> {
    match std::env::var_os("NASAQ_DATA") {
        Some(d) => Ok(PathBuf::from(d)),
        None => Ok(dirs::data_local_dir().ok_or(PlatformError::NoFolder("user data"))?.join("nasaq")),
    }
}

/// The user configuration file: `NASAQ_CONFIG`, else `<config dir>/nasaq/config.json`.
pub fn config_file() -> Result<PathBuf, PlatformError> {
    match std::env::var_os("NASAQ_CONFIG") {
        Some(p) => Ok(PathBuf::from(p)),
        None => Ok(dirs::config_dir().ok_or(PlatformError::NoFolder("user config"))?.join("nasaq").join("config.json")),
    }
}

/// Managed runtimes (Node builds NASAQ downloads): `<data dir>/runtimes`. Per user; nothing here
/// needs admin rights or changes the system `PATH`.
pub fn runtimes_dir() -> Result<PathBuf, PlatformError> {
    Ok(data_dir()?.join("runtimes"))
}

/// Where new projects go by default: `<home>/NasaqProjects`.
pub fn default_projects_dir() -> Result<PathBuf, PlatformError> {
    Ok(home_dir()?.join("NasaqProjects"))
}

/// Whether file names on this OS's usual file systems ignore case (Windows: yes; Linux: no).
pub fn case_insensitive() -> bool {
    cfg!(windows)
}

/// The folder for temporary files.
pub fn temp_dir() -> PathBuf {
    std::env::temp_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_paths_keep_their_shape() {
        if std::env::var_os("NASAQ_DATA").is_none() {
            let d = data_dir().unwrap();
            assert_eq!(d, dirs::data_local_dir().unwrap().join("nasaq"));
        }
        if std::env::var_os("NASAQ_CONFIG").is_none() {
            let c = config_file().unwrap();
            assert!(c.ends_with(std::path::Path::new("nasaq").join("config.json")));
        }
        assert_eq!(default_projects_dir().unwrap(), dirs::home_dir().unwrap().join("NasaqProjects"));
    }
}
