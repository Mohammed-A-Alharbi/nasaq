//! Local sockets for talking to a NASAQ daemon on the same machine, for the current user only.
//!
//! | OS | Endpoint | Who may connect |
//! |---|---|---|
//! | Windows | named pipe `\\.\pipe\nasaq-<user>-<service>` | the default pipe DACL: the creating user, SYSTEM and administrators get full access; other users can only open it read-only, so they can't send requests |
//! | Linux | `$XDG_RUNTIME_DIR/nasaq/<service>.sock`, else `<temp>/nasaq-<uid>/<service>.sock` | the folder is `0700` and the socket `0600` |
//!
//! A socket file left behind by a daemon that crashed is removed by [`listen`]; a live one makes
//! it fail with [`PlatformError::InUse`].

use std::io;
use std::path::{Path, PathBuf};

use futures_util::Stream;
use interprocess::local_socket::tokio::prelude::*;
use interprocess::local_socket::{GenericFilePath, ListenerOptions};

use crate::PlatformError;

/// One connection between a client and the daemon; read and write it with tokio's I/O traits.
pub type Connection = interprocess::local_socket::tokio::Stream;

/// The service name of the NASAQ daemon.
pub const DAEMON: &str = "nasaqd";

/// Where a local service listens for the current user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    path: PathBuf,
}

impl Endpoint {
    /// The endpoint of the NASAQ daemon ([`DAEMON`]) for the current user.
    pub fn daemon() -> Result<Self, PlatformError> {
        Self::named(DAEMON)
    }

    /// The endpoint of local service `service` for the current user. Characters other than ASCII
    /// letters, digits, `.`, `_` and `-` are replaced with `_`.
    pub fn named(service: &str) -> Result<Self, PlatformError> {
        let service = sanitize(service);
        #[cfg(windows)]
        {
            let user = std::env::var("USERNAME").map(|u| sanitize(&u)).unwrap_or_else(|_| "user".into());
            Ok(Self { path: PathBuf::from(format!(r"\\.\pipe\nasaq-{user}-{service}")) })
        }
        #[cfg(unix)]
        {
            Ok(Self { path: unix::socket_dir()?.join(format!("{service}.sock")) })
        }
    }

    /// The pipe name (Windows) or socket file (Unix).
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Replace anything that isn't safe in a pipe or file name.
fn sanitize(s: &str) -> String {
    let out: String =
        s.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '_' }).collect();
    if out.is_empty() { "_".into() } else { out }
}

/// A listening endpoint. Dropping it stops listening (and removes the socket file on Unix).
pub struct Listener {
    inner: interprocess::local_socket::tokio::Listener,
}

impl std::fmt::Debug for Listener {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Listener").finish_non_exhaustive()
    }
}

impl Listener {
    /// Wait for the next client.
    pub async fn accept(&self) -> io::Result<Connection> {
        self.inner.accept().await
    }

    /// Clients as they connect, as an async stream.
    pub fn incoming(&self) -> impl Stream<Item = io::Result<Connection>> + '_ {
        futures_util::stream::unfold(self, |l| async move { Some((l.accept().await, l)) })
    }
}

/// Start listening on `endpoint`.
pub async fn listen(endpoint: &Endpoint) -> Result<Listener, PlatformError> {
    #[cfg(unix)]
    unix::clear_stale(endpoint).await?;
    let name =
        endpoint.path.as_os_str().to_fs_name::<GenericFilePath>().map_err(|e| PlatformError::io(&endpoint.path, e))?;
    let opts = ListenerOptions::new().name(name);
    #[cfg(unix)]
    let opts = {
        use interprocess::os::unix::local_socket::ListenerOptionsExt;
        opts.mode(0o600)
    };
    match opts.create_tokio() {
        Ok(inner) => Ok(Listener { inner }),
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
            Err(PlatformError::InUse(endpoint.path.display().to_string()))
        }
        Err(e) => Err(PlatformError::io(&endpoint.path, e)),
    }
}

/// Connect to the service listening on `endpoint`.
pub async fn connect(endpoint: &Endpoint) -> io::Result<Connection> {
    let name = endpoint.path.as_os_str().to_fs_name::<GenericFilePath>()?;
    Connection::connect(name).await
}

#[cfg(unix)]
mod unix {
    //! The per-user socket folder, and stale socket files.

    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    use std::path::PathBuf;

    use super::Endpoint;
    use crate::PlatformError;

    /// `$XDG_RUNTIME_DIR/nasaq`, else `<temp>/nasaq-<uid>`, created `0700` and checked to be ours.
    pub(super) fn socket_dir() -> Result<PathBuf, PlatformError> {
        // SAFETY: getuid has no failure mode and no side effects.
        let uid = unsafe { libc::getuid() };
        let dir = match std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()) {
            Some(run) => PathBuf::from(run).join("nasaq"),
            None => crate::paths::temp_dir().join(format!("nasaq-{uid}")),
        };
        match std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir) {
            Ok(()) => {}
            Err(e) => return Err(PlatformError::io(&dir, e)),
        }
        // The temp folder is shared: refuse a folder someone else made or opened up.
        let meta = std::fs::symlink_metadata(&dir).map_err(|e| PlatformError::io(&dir, e))?;
        if !meta.is_dir() || meta.uid() != uid {
            return Err(PlatformError::io(&dir, std::io::Error::other("not a folder owned by this user")));
        }
        if meta.permissions().mode() & 0o077 != 0 {
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
                .map_err(|e| PlatformError::io(&dir, e))?;
        }
        Ok(dir)
    }

    /// Remove a socket file nobody listens on any more; fail if someone does.
    pub(super) async fn clear_stale(endpoint: &Endpoint) -> Result<(), PlatformError> {
        let path = endpoint.path();
        if std::fs::symlink_metadata(path).is_err() {
            return Ok(());
        }
        if super::connect(endpoint).await.is_ok() {
            return Err(PlatformError::InUse(path.display().to_string()));
        }
        std::fs::remove_file(path).map_err(|e| PlatformError::io(path, e))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    use super::*;

    fn test_endpoint() -> Endpoint {
        static N: AtomicU32 = AtomicU32::new(0);
        Endpoint::named(&format!("test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst))).unwrap()
    }

    #[test]
    fn daemon_endpoint_is_per_user() {
        let ep = Endpoint::daemon().unwrap();
        let s = ep.path().to_string_lossy().into_owned();
        if cfg!(windows) {
            assert!(s.starts_with(r"\\.\pipe\nasaq-") && s.ends_with("-nasaqd"), "{s}");
        } else {
            assert!(s.ends_with("nasaqd.sock"), "{s}");
        }
        assert_eq!(sanitize("a b/c"), "a_b_c");
    }

    #[tokio::test]
    async fn echoes_a_line() {
        let ep = test_endpoint();
        let listener = listen(&ep).await.unwrap();
        let server = tokio::spawn(async move {
            let conn = listener.accept().await.unwrap();
            let (r, mut w) = tokio::io::split(conn);
            let mut line = String::new();
            BufReader::new(r).read_line(&mut line).await.unwrap();
            w.write_all(line.as_bytes()).await.unwrap();
            w.flush().await.unwrap();
        });
        let conn = connect(&ep).await.unwrap();
        let (r, mut w) = tokio::io::split(conn);
        w.write_all(b"hello nasaqd\n").await.unwrap();
        w.flush().await.unwrap();
        let mut back = String::new();
        BufReader::new(r).read_line(&mut back).await.unwrap();
        assert_eq!(back, "hello nasaqd\n");
        server.await.unwrap();
    }

    #[tokio::test]
    async fn a_second_listener_is_refused() {
        let ep = test_endpoint();
        let _first = listen(&ep).await.unwrap();
        assert!(matches!(listen(&ep).await, Err(PlatformError::InUse(_)) | Err(PlatformError::Io { .. })));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn removes_a_stale_socket_and_keeps_it_private() {
        use std::os::unix::fs::PermissionsExt;
        let ep = test_endpoint();
        // A socket file with nobody listening, as a crashed daemon leaves it.
        drop(std::os::unix::net::UnixListener::bind(ep.path()).unwrap());
        assert!(ep.path().exists());
        let _l = listen(&ep).await.unwrap();
        let mode = std::fs::metadata(ep.path()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "socket mode {mode:o}");
        let dir_mode = std::fs::metadata(ep.path().parent().unwrap()).unwrap().permissions().mode();
        assert_eq!(dir_mode & 0o777, 0o700, "folder mode {dir_mode:o}");
    }
}
