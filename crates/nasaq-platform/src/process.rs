//! The command guard (owner decision A5): commands run on the host, inside a light OS layer.
//!
//! * **Process tree.** [`spawn`] starts a command so that it and everything it starts can be
//!   stopped together ([`ProcessTree::kill`], or dropping the [`ProcessTree`]). On Windows the
//!   child is created suspended, put in a Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, and
//!   only then resumed, so nothing it starts can escape the job. On Unix the child leads its own
//!   process group, and the group gets `SIGKILL`. A process that deliberately leaves the group
//!   (`setsid`, daemons) is not followed on Unix.
//! * **Write guard (Linux).** With a [`WriteGuard`], the command may write only below the folders
//!   it lists; reading stays unrestricted. It uses Landlock (Linux 5.19 or later). When the kernel
//!   can't, the command runs unguarded and [`GuardedChild::write_guard`] says why. Windows and
//!   other systems have no write guard ([`WriteGuardStatus::NotOnThisOs`]).
//!
//! `NASAQ_COMMAND_GUARD=off` turns the write guard off ([`write_guard_disabled_by_env`]); the
//! process tree is always kept, because that is what makes a timeout or a stop work.

use std::path::{Path, PathBuf};

use tokio::process::{Child, Command};

use crate::PlatformError;

/// The environment variable that turns the write guard off when set to `off`.
pub const GUARD_ENV: &str = "NASAQ_COMMAND_GUARD";

/// Folders under the home folder that ordinary builds write to (tool caches and settings).
pub const HOME_TOOL_DIRS: &[&str] = &[
    ".cache",
    ".npm",
    ".cargo",
    ".rustup",
    ".local",
    ".pub-cache",
    ".bun",
    ".deno",
    ".gradle",
    ".m2",
    ".nuget",
    ".config",
];

/// `CREATE_NO_WINDOW`: start a console program without opening a window.
#[cfg(windows)]
pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Whether `NASAQ_COMMAND_GUARD=off` asks for commands to run without the write guard.
pub fn write_guard_disabled_by_env() -> bool {
    std::env::var_os(GUARD_ENV).is_some_and(|v| v.eq_ignore_ascii_case("off"))
}

/// The folders a guarded command may write to. Reading is never restricted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WriteGuard {
    writable: Vec<PathBuf>,
}

impl WriteGuard {
    /// A guard that allows no writes at all (add folders with [`WriteGuard::allow`]).
    pub fn new() -> Self {
        Self::default()
    }

    /// The standard guard for a project: the project folder, the temp folder, `/dev`, and the
    /// per-user tool folders in [`HOME_TOOL_DIRS`]. Folders that don't exist are skipped.
    pub fn for_project(root: &Path) -> Self {
        let mut g = Self::new().allow(root).allow(crate::paths::temp_dir()).allow("/dev");
        if let Ok(home) = crate::paths::home_dir() {
            for dir in HOME_TOOL_DIRS {
                g = g.allow(home.join(dir));
            }
        }
        g
    }

    /// Also allow writing anywhere below `dir`.
    pub fn allow(mut self, dir: impl Into<PathBuf>) -> Self {
        self.writable.push(dir.into());
        self
    }

    /// The folders writes are allowed below.
    pub fn writable(&self) -> &[PathBuf] {
        &self.writable
    }
}

/// Whether a command ran with the write guard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteGuardStatus {
    /// No write guard was asked for.
    Off,
    /// Writes outside the allowed folders fail.
    Enforced,
    /// Asked for, but this Linux kernel can't enforce it; the reason is for people.
    Unavailable(String),
    /// This OS has no write guard (Windows, macOS); only the process tree is kept.
    NotOnThisOs,
}

/// What [`spawn`] would do with a write guard on this machine: [`WriteGuardStatus::Enforced`],
/// [`WriteGuardStatus::Unavailable`] or [`WriteGuardStatus::NotOnThisOs`].
pub fn write_guard_support() -> WriteGuardStatus {
    #[cfg(target_os = "linux")]
    {
        match landlock_guard::abi() {
            Ok(_) => WriteGuardStatus::Enforced,
            Err(reason) => WriteGuardStatus::Unavailable(reason),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        WriteGuardStatus::NotOnThisOs
    }
}

/// Whether the process with id `pid` is still running (a zombie counts as stopped).
pub fn is_running(pid: u32) -> bool {
    imp::alive(pid)
}

/// A command and everything it started, stopped together. Dropping it stops them too.
#[derive(Debug)]
pub struct ProcessTree {
    inner: imp::Tree,
}

impl ProcessTree {
    /// Stop the command and every process it started (that is still in the tree).
    pub fn kill(&self) {
        self.inner.kill();
    }
}

impl Drop for ProcessTree {
    fn drop(&mut self) {
        self.inner.kill();
    }
}

/// A command started by [`spawn`].
#[derive(Debug)]
pub struct GuardedChild {
    /// The command's own process; take its pipes and wait on it as usual.
    pub child: Child,
    /// The command with everything it starts; kill or drop it to stop them all.
    pub tree: ProcessTree,
    /// Whether the write guard applies to this command.
    pub write_guard: WriteGuardStatus,
}

/// Start `cmd` as a guarded command: in its own process tree, and below the write guard if one
/// is given and the OS supports it.
///
/// Use each `Command` once. On Windows this sets the creation flags (no console window, created
/// suspended until it is in the job), replacing any the caller set.
pub fn spawn(cmd: &mut Command, write_guard: Option<&WriteGuard>) -> Result<GuardedChild, PlatformError> {
    imp::prepare(cmd);
    let (status, _ruleset) = apply_write_guard(cmd, write_guard)?;
    let mut child = cmd.spawn().map_err(|e| PlatformError::os("starting the command", e))?;
    match imp::attach(&mut child) {
        Ok(inner) => Ok(GuardedChild { child, tree: ProcessTree { inner }, write_guard: status }),
        Err(e) => {
            // Never leave a (possibly suspended) child behind.
            let _ = child.start_kill();
            Err(e)
        }
    }
}

/// Install the write guard on `cmd`. Returns its status and anything that must stay open until the
/// command has been spawned.
#[cfg(target_os = "linux")]
fn apply_write_guard(
    cmd: &mut Command,
    guard: Option<&WriteGuard>,
) -> Result<(WriteGuardStatus, Option<std::os::fd::OwnedFd>), PlatformError> {
    let Some(guard) = guard else { return Ok((WriteGuardStatus::Off, None)) };
    if let Err(reason) = landlock_guard::abi() {
        return Ok((WriteGuardStatus::Unavailable(reason), None));
    }
    match landlock_guard::ruleset(guard.writable()) {
        Ok(Some(fd)) => {
            landlock_guard::install(cmd, &fd);
            Ok((WriteGuardStatus::Enforced, Some(fd)))
        }
        Ok(None) => Ok((WriteGuardStatus::Unavailable("this kernel has no Landlock".into()), None)),
        Err(reason) => Ok((WriteGuardStatus::Unavailable(reason), None)),
    }
}

/// Install the write guard on `cmd` (no write guard on this OS).
#[cfg(not(target_os = "linux"))]
fn apply_write_guard(_cmd: &mut Command, guard: Option<&WriteGuard>) -> Result<(WriteGuardStatus, ()), PlatformError> {
    Ok((if guard.is_some() { WriteGuardStatus::NotOnThisOs } else { WriteGuardStatus::Off }, ()))
}

#[cfg(target_os = "linux")]
mod landlock_guard {
    //! Landlock: the kernel refuses writes outside the allowed folders for the command and
    //! everything it starts.

    use std::os::fd::{AsRawFd, OwnedFd};
    use std::path::PathBuf;

    use landlock::{ABI, AccessFs, Ruleset, RulesetAttr, RulesetCreatedAttr, path_beneath_rules};
    use tokio::process::Command;

    /// `LANDLOCK_CREATE_RULESET_VERSION`: ask the kernel for its Landlock ABI version.
    const CREATE_RULESET_VERSION: libc::c_uint = 1;

    /// The kernel's Landlock ABI version, or why the write guard can't be used.
    ///
    /// ABI 1 is refused: it can't move or link files between folders, which breaks ordinary
    /// builds (cargo, npm) even inside the project.
    pub(super) fn abi() -> Result<i64, String> {
        // SAFETY: the version query takes no attribute pointer and has no side effects.
        let v = unsafe {
            libc::syscall(
                libc::SYS_landlock_create_ruleset,
                std::ptr::null::<libc::c_void>(),
                0usize,
                CREATE_RULESET_VERSION,
            )
        };
        if v < 0 {
            let err = std::io::Error::last_os_error();
            return Err(match err.raw_os_error() {
                Some(libc::ENOSYS) => "this kernel has no Landlock (Linux 5.19 or later is needed)".into(),
                Some(libc::EOPNOTSUPP) => "Landlock is turned off on this system (kernel boot option `lsm=`)".into(),
                _ => format!("Landlock isn't usable here: {err}"),
            });
        }
        if v < 2 {
            return Err("this kernel's Landlock is too old (Linux 5.19 or later is needed)".into());
        }
        Ok(v as i64)
    }

    /// A ruleset that handles writes and allows them below `writable`. `None` when the kernel
    /// can't create one.
    pub(super) fn ruleset(writable: &[PathBuf]) -> Result<Option<OwnedFd>, String> {
        let abi = ABI::V3;
        let write = AccessFs::from_write(abi);
        let created = Ruleset::default()
            .handle_access(write)
            .and_then(|r| r.create())
            .and_then(|r| r.add_rules(path_beneath_rules(writable, write)))
            .map_err(|e| format!("couldn't set up Landlock: {e}"))?;
        Ok(created.into())
    }

    /// Make `cmd` restrict itself to `ruleset` between fork and exec.
    pub(super) fn install(cmd: &mut Command, ruleset: &OwnedFd) {
        let fd = ruleset.as_raw_fd();
        // SAFETY: the closure runs in the child between fork and exec. It only makes two
        // async-signal-safe system calls and allocates nothing. `fd` stays open in the parent
        // until `spawn` returns, so the child inherits it (it is close-on-exec, which is fine:
        // it is used before exec).
        unsafe {
            cmd.pre_exec(move || {
                if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                if libc::syscall(libc::SYS_landlock_restrict_self, fd, 0) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
}

#[cfg(unix)]
mod imp {
    //! Unix: the command leads a new process group; stopping it signals the whole group.

    use std::sync::atomic::{AtomicBool, Ordering};

    use tokio::process::{Child, Command};

    use crate::PlatformError;

    #[derive(Debug)]
    pub(super) struct Tree {
        pgid: libc::pid_t,
        /// Set once the group has been killed; its id may be reused after that.
        killed: AtomicBool,
    }

    pub(super) fn prepare(cmd: &mut Command) {
        cmd.process_group(0);
    }

    pub(super) fn attach(child: &mut Child) -> Result<Tree, PlatformError> {
        let pid = child.id().ok_or_else(|| {
            PlatformError::os("finding the command's process", std::io::Error::other("it already exited"))
        })?;
        let pgid = libc::pid_t::try_from(pid)
            .map_err(|_| PlatformError::os("finding the command's process", std::io::Error::other("bad pid")))?;
        Ok(Tree { pgid, killed: AtomicBool::new(false) })
    }

    /// Whether process `pid` is still running. A killed process may stay a zombie until its
    /// parent or init reaps it; that counts as stopped.
    pub(super) fn alive(pid: u32) -> bool {
        #[cfg(target_os = "linux")]
        {
            match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
                Ok(stat) => stat.rsplit(')').next().is_some_and(|rest| !rest.trim_start().starts_with('Z')),
                Err(_) => false,
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let Ok(pid) = libc::pid_t::try_from(pid) else { return false };
            // SAFETY: signal 0 only checks that the process exists.
            unsafe { libc::kill(pid, 0) == 0 }
        }
    }

    impl Tree {
        pub(super) fn kill(&self) {
            if self.killed.swap(true, Ordering::SeqCst) {
                return;
            }
            // SAFETY: plain system call; a negative pid addresses the process group we created.
            // ESRCH (the group is already gone) is fine.
            unsafe {
                libc::kill(-self.pgid, libc::SIGKILL);
            }
        }
    }
}

#[cfg(windows)]
mod imp {
    //! Windows: the command runs in its own Job Object, so everything it starts is in the job
    //! too; stopping it terminates the job, and closing the job's handle does the same.

    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

    use tokio::process::{Child, Command};
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
        TerminateJobObject,
    };
    use windows_sys::Win32::System::Threading::{CREATE_SUSPENDED, OpenThread, ResumeThread, THREAD_SUSPEND_RESUME};

    use crate::PlatformError;

    #[derive(Debug)]
    pub(super) struct Tree {
        job: OwnedHandle,
    }

    pub(super) fn prepare(cmd: &mut Command) {
        // Created suspended, so it can't start anything before it is in the job.
        cmd.creation_flags(super::CREATE_NO_WINDOW | CREATE_SUSPENDED);
    }

    pub(super) fn attach(child: &mut Child) -> Result<Tree, PlatformError> {
        let last = std::io::Error::last_os_error;
        // SAFETY: no security attributes and no name; the returned handle is owned below.
        let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if raw.is_null() {
            return Err(PlatformError::os("creating a Job Object", last()));
        }
        // SAFETY: `raw` is a valid handle we own and nothing else closes.
        let job = unsafe { OwnedHandle::from_raw_handle(raw) };

        // SAFETY: an all-zero JOBOBJECT_EXTENDED_LIMIT_INFORMATION is valid (no limits).
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: the pointer and size describe `info`, which outlives the call.
        let ok = unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if ok == 0 {
            return Err(PlatformError::os("configuring the Job Object", last()));
        }

        let process = child.raw_handle().ok_or_else(|| {
            PlatformError::os("finding the command's process", std::io::Error::other("it already exited"))
        })?;
        // SAFETY: both handles are valid for the duration of the call.
        if unsafe { AssignProcessToJobObject(job.as_raw_handle(), process) } == 0 {
            return Err(PlatformError::os("putting the command in its Job Object", last()));
        }
        let pid = child.id().ok_or_else(|| {
            PlatformError::os("finding the command's process", std::io::Error::other("it already exited"))
        })?;
        resume_threads(pid)?;
        Ok(Tree { job })
    }

    /// Resume the (single, suspended) main thread of the newly created process `pid`.
    fn resume_threads(pid: u32) -> Result<(), PlatformError> {
        let last = std::io::Error::last_os_error;
        // SAFETY: plain snapshot of all threads; closed below.
        let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
        if snap == INVALID_HANDLE_VALUE {
            return Err(PlatformError::os("listing the command's threads", last()));
        }
        // SAFETY: `snap` is a valid handle we own.
        let snap = unsafe { OwnedHandle::from_raw_handle(snap) };
        // SAFETY: zeroed THREADENTRY32 with dwSize set is what Thread32First expects.
        let mut entry: THREADENTRY32 = unsafe { std::mem::zeroed() };
        entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        let mut resumed = 0;
        // SAFETY: `entry` is a valid, correctly sized out-parameter.
        let mut more = unsafe { Thread32First(snap.as_raw_handle(), &mut entry) } != 0;
        while more {
            if entry.th32OwnerProcessID == pid {
                // SAFETY: opening a thread by id; the handle is closed right after use.
                let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
                if !thread.is_null() {
                    // SAFETY: `thread` is a valid handle with THREAD_SUSPEND_RESUME access.
                    if unsafe { ResumeThread(thread) } != u32::MAX {
                        resumed += 1;
                    }
                    // SAFETY: closing the handle opened above.
                    unsafe { CloseHandle(thread) };
                }
            }
            // SAFETY: as for Thread32First.
            more = unsafe { Thread32Next(snap.as_raw_handle(), &mut entry) } != 0;
        }
        if resumed == 0 {
            return Err(PlatformError::os("starting the command's main thread", last()));
        }
        Ok(())
    }

    impl Tree {
        pub(super) fn kill(&self) {
            // SAFETY: `job` is a valid Job Object handle. Failure means the job is already empty.
            unsafe { TerminateJobObject(self.job.as_raw_handle(), 1) };
        }
    }

    /// Whether process `pid` is still running.
    pub(super) fn alive(pid: u32) -> bool {
        use windows_sys::Win32::System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        const STILL_ACTIVE: u32 = 259;
        // SAFETY: opening by id; closed below.
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if h.is_null() {
            return false;
        }
        let mut code = 0u32;
        // SAFETY: valid handle and out-parameter.
        let ok = unsafe { GetExitCodeProcess(h, &mut code) } != 0;
        // SAFETY: closing the handle opened above.
        unsafe { CloseHandle(h) };
        ok && code == STILL_ACTIVE
    }
}

#[cfg(test)]
mod tests {
    use std::process::Stdio;
    use std::time::Duration;

    use tokio::io::{AsyncBufReadExt, BufReader};

    use super::*;
    use crate::shell::Shell;

    /// A shell command that starts a long-sleeping grandchild, prints its pid, and waits.
    fn grandchild_script() -> &'static str {
        if cfg!(windows) {
            "$p = Start-Process -FilePath ping.exe -ArgumentList '-n','300','127.0.0.1' -PassThru -WindowStyle Hidden; \
             [Console]::Out.WriteLine($p.Id); [Console]::Out.Flush(); Start-Sleep -Seconds 300"
        } else {
            "sleep 300 & echo $!; wait"
        }
    }

    async fn gone_soon(pid: u32) -> bool {
        for _ in 0..100 {
            if !is_running(pid) {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        false
    }

    /// Start the grandchild script guarded and return it with the grandchild's pid.
    async fn start_tree() -> (GuardedChild, u32) {
        let mut cmd = Shell::detect().command(grandchild_script());
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
        let mut g = spawn(&mut cmd, None).expect("spawn");
        assert_eq!(g.write_guard, WriteGuardStatus::Off);
        let out = g.child.stdout.take().expect("stdout");
        let mut line = String::new();
        tokio::time::timeout(Duration::from_secs(30), BufReader::new(out).read_line(&mut line))
            .await
            .expect("grandchild pid in time")
            .expect("read pid");
        let pid: u32 = line.trim().parse().unwrap_or_else(|_| panic!("pid line: {line:?}"));
        assert!(is_running(pid), "grandchild should be running");
        (g, pid)
    }

    #[tokio::test]
    async fn kill_stops_the_grandchild() {
        let (mut g, pid) = start_tree().await;
        g.tree.kill();
        let status = tokio::time::timeout(Duration::from_secs(10), g.child.wait()).await.expect("exit").unwrap();
        assert!(!status.success());
        assert!(gone_soon(pid).await, "grandchild {pid} still running after kill");
    }

    #[tokio::test]
    async fn drop_stops_the_grandchild() {
        let (g, pid) = start_tree().await;
        drop(g);
        assert!(gone_soon(pid).await, "grandchild {pid} still running after drop");
    }

    #[test]
    fn project_guard_lists_the_expected_folders() {
        let root = Path::new("/work/app");
        let g = WriteGuard::for_project(root);
        assert_eq!(g.writable()[0], root);
        assert!(g.writable().contains(&crate::paths::temp_dir()));
        assert!(g.writable().contains(&PathBuf::from("/dev")));
        if let Ok(home) = crate::paths::home_dir() {
            assert!(g.writable().contains(&home.join(".cargo")));
        }
    }

    #[tokio::test]
    async fn write_guard_status_matches_the_os() {
        let dir = tempfile::tempdir().unwrap();
        let mut cmd = Shell::detect().command("echo hi");
        cmd.stdout(Stdio::null());
        let mut g = spawn(&mut cmd, Some(&WriteGuard::new().allow(dir.path()))).unwrap();
        g.child.wait().await.unwrap();
        assert_eq!(g.write_guard, write_guard_support());
        if cfg!(not(target_os = "linux")) {
            assert_eq!(g.write_guard, WriteGuardStatus::NotOnThisOs);
        }
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn write_guard_allows_only_listed_folders() {
        if let WriteGuardStatus::Unavailable(why) = write_guard_support() {
            eprintln!("skipping: {why}");
            return;
        }
        let allowed = tempfile::tempdir().unwrap();
        let denied = tempfile::tempdir().unwrap();
        let ok = allowed.path().join("ok.txt");
        let no = denied.path().join("no.txt");
        let script = format!("echo yes > '{}'; echo no > '{}'", ok.display(), no.display());
        let mut cmd = Shell::detect().command(&script);
        cmd.stdout(Stdio::null()).stderr(Stdio::null());
        let mut g = spawn(&mut cmd, Some(&WriteGuard::new().allow(allowed.path()))).unwrap();
        assert_eq!(g.write_guard, WriteGuardStatus::Enforced);
        let status = g.child.wait().await.unwrap();
        assert!(!status.success(), "the write outside the guard should fail");
        assert_eq!(std::fs::read_to_string(&ok).unwrap().trim(), "yes");
        assert!(!no.exists(), "wrote outside the allowed folders");
        // Reading stays unrestricted, even with no writable folder at all.
        let mut cmd = Shell::detect().command(&format!("cat '{}'", ok.display()));
        cmd.stdout(Stdio::piped());
        let g = spawn(&mut cmd, Some(&WriteGuard::new())).unwrap();
        let out = g.child.wait_with_output().await.unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "yes");
    }

    #[test]
    fn env_opt_out_reads_off() {
        // Only checks the parser shape; the variable itself is process-wide.
        if std::env::var_os(GUARD_ENV).is_none() {
            assert!(!write_guard_disabled_by_env());
        }
    }
}
