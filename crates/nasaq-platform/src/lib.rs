//! The operating-system layer (L0): where NASAQ keeps its files, which shell runs commands, how a
//! command and everything it starts are kept together and stopped, the local socket a NASAQ
//! daemon listens on, what this computer is and has ([`system`]), desktop notifications
//! ([`notify`]) and interface sounds ([`sound`]).
//!
//! This is the only crate allowed `cfg(windows)`, `cfg(unix)` and `cfg(target_os = …)`
//! (`layers.toml`, rule `platform-cfg`). Other crates call the functions here instead.

pub mod ipc;
pub mod notify;
pub mod open;
pub mod paths;
pub mod process;
pub mod shell;
pub mod sound;
pub mod system;

use std::path::PathBuf;

/// What can go wrong in the platform layer.
#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    /// The OS doesn't say where a standard folder is for this user.
    #[error("no {0} folder for this user")]
    NoFolder(&'static str),
    /// A file or folder operation failed.
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: std::io::Error },
    /// An OS call failed.
    #[error("{what}: {source}")]
    Os { what: &'static str, source: std::io::Error },
    /// Another process already listens on the endpoint.
    #[error("{0} is already in use by a running process")]
    InUse(String),
}

impl PlatformError {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io { path: path.into(), source }
    }

    pub(crate) fn os(what: &'static str, source: std::io::Error) -> Self {
        Self::Os { what, source }
    }
}
