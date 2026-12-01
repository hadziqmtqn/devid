//! The calls into the OS that differ between Unix and Windows outside `platform/` (D-066): signals
//! and processes, how a child starts, the daemon's socket, file modes and links, the account's
//! home and login shell, and curl. Each has a Unix side and a Windows side.
//!
//! Phase 17 brings Windows in steps (docs/roadmap/phase-17.md). From W3a the Windows side builds,
//! but what needs Windows' own API is still missing there: process control and the named pipe come
//! in W3b. Until then `Listener` and `Stream` answer `Unsupported` on Windows, so no daemon runs
//! there.

use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
};

/// A stop or reload signal, by its POSIX number.
#[cfg(unix)]
pub type Signal = libc::c_int;
#[cfg(unix)]
pub use libc::{SIGHUP, SIGINT, SIGKILL, SIGQUIT, SIGTERM, SIGUSR1};

/// Windows has no signals. The numbers only say which stop or reload a caller means; from W3b each
/// server stops with its own command.
#[cfg(windows)]
pub type Signal = i32;
#[cfg(windows)]
pub const SIGHUP: Signal = 1;
#[cfg(windows)]
pub const SIGINT: Signal = 2;
#[cfg(windows)]
pub const SIGQUIT: Signal = 3;
#[cfg(windows)]
pub const SIGKILL: Signal = 9;
#[cfg(windows)]
pub const SIGUSR1: Signal = 10;
#[cfg(windows)]
pub const SIGTERM: Signal = 15;

/// Sends `sig` to process `pid`.
#[cfg(unix)]
pub fn signal(pid: i32, sig: Signal) {
    // SAFETY: kill(2) has no memory-safety preconditions.
    unsafe {
        libc::kill(pid, sig);
    }
}

/// W3b.
#[cfg(windows)]
pub fn signal(_pid: i32, _sig: Signal) {}

/// Whether process `pid` exists.
#[cfg(unix)]
pub fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only checks that the process exists.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// W3b.
#[cfg(windows)]
pub fn alive(_pid: i32) -> bool {
    false
}

/// Sends `sig` to every process of group `pgid`.
#[cfg(unix)]
pub fn signal_group(pgid: i32, sig: Signal) {
    // SAFETY: killpg(2) has no memory-safety preconditions.
    unsafe {
        libc::killpg(pgid, sig);
    }
}

/// W3b: a job object holds each command's processes.
#[cfg(windows)]
pub fn signal_group(_pgid: i32, _sig: Signal) {}

/// Whether group `pgid` still has a process this one may signal.
#[cfg(unix)]
pub fn group_alive(pgid: i32) -> bool {
    // SAFETY: kill(2) with signal 0 only checks that the group has a process we may signal.
    unsafe { libc::kill(-pgid, 0) == 0 }
}

/// W3b.
#[cfg(windows)]
pub fn group_alive(_pgid: i32) -> bool {
    false
}

/// The signal that ended a process, if one did.
#[cfg(unix)]
pub fn exit_signal(status: &ExitStatus) -> Option<i32> {
    std::os::unix::process::ExitStatusExt::signal(status)
}

/// A Windows process always ends with an exit code.
#[cfg(windows)]
pub fn exit_signal(_status: &ExitStatus) -> Option<i32> {
    None
}

/// Prepares a long-lived service (php-fpm, a web server, a database) to start. On Unix it gets the
/// stop signals the daemon blocks, and none of the daemon's file descriptors.
#[cfg(unix)]
pub fn service_child(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    // The daemon blocks its stop signals (server.rs) and children inherit the mask; without this
    // nginx would never see SIGHUP (reload) and php-fpm/nginx would ignore launchd's SIGTERM.
    // SAFETY: runs between fork and exec; sigemptyset/pthread_sigmask are async-signal-safe.
    unsafe {
        cmd.pre_exec(|| {
            unblock_signals();
            Ok(())
        });
    }
    keep_no_fds(cmd);
}

/// No console window, and so no `conhost.exe` of its own (W1); the job object follows in W3b.
#[cfg(windows)]
pub fn service_child(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(DETACHED_PROCESS);
}

/// Prepares a user command (D-036) to start in a session and process group of its own, so a stop
/// reaches npm, node, cargo and the app, and with Ctrl+C's SIGINT unblocked.
#[cfg(unix)]
pub fn command_child(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    // SAFETY: runs between fork and exec; setsid, sigemptyset and pthread_sigmask are
    // async-signal-safe.
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(io::Error::last_os_error());
            }
            unblock_signals();
            Ok(())
        });
    }
    keep_no_fds(cmd);
}

/// A process group of its own and no console window; W3b puts it in a job object.
#[cfg(windows)]
pub fn command_child(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
}

#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

/// Clears the signal mask the child inherited. Only for `pre_exec`.
#[cfg(unix)]
unsafe fn unblock_signals() {
    // SAFETY: the caller runs between fork and exec, where both calls are async-signal-safe, on a
    // set this function owns.
    unsafe {
        let mut empty: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut empty);
        libc::pthread_sigmask(libc::SIG_SETMASK, &empty, std::ptr::null_mut());
    }
}

/// Makes a long-lived child drop all of the daemon's file descriptors at exec. On macOS, std
/// marks a new pipe or socket close-on-exec only after creating it, so a child forked by another
/// thread in between inherits it. If that is another spawn's exec-status pipe, that spawn() blocks
/// for as long as the child lives: php-fpm 8.4 ran for days while its slot said "starting".
#[cfg(unix)]
fn keep_no_fds(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    // Read before fork. launchd gives the daemon 256; a shell may allow 60,000, and sweeping
    // that many would cost about 45 ms per child.
    // shortcut: fds above 4096 stay inheritable; fine while the daemon holds a few dozen.
    // SAFETY: getdtablesize has no preconditions.
    let limit = unsafe { libc::getdtablesize() }.min(4096);
    // SAFETY: runs between fork and exec, where fcntl is async-signal-safe; it only sets a flag
    // on fds this process holds.
    unsafe {
        cmd.pre_exec(move || {
            for fd in 3..limit {
                libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
            }
            Ok(())
        });
    }
}

/// Sets the name a program sees as its argv[0], such as the shim's name for PHP_BINARY.
#[cfg(unix)]
pub fn set_arg0(cmd: &mut Command, name: &str) {
    std::os::unix::process::CommandExt::arg0(cmd, name);
}

/// PHP on Windows takes PHP_BINARY from its own path, not from argv[0]; W3c decides how its
/// children come back through the shim.
#[cfg(windows)]
pub fn set_arg0(_cmd: &mut Command, _name: &str) {}

/// Runs `cmd` in place of this process (a shim), and returns only if it could not start.
#[cfg(unix)]
pub fn exec(cmd: &mut Command) -> io::Error {
    std::os::unix::process::CommandExt::exec(cmd)
}

/// Windows cannot replace a running process, so the shim waits for the program and exits with
/// its code.
#[cfg(windows)]
pub fn exec(cmd: &mut Command) -> io::Error {
    match cmd.status() {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(e) => e,
    }
}

/// SIGTERM (the login service stopping the daemon), SIGINT (Ctrl+C) and SIGHUP all mean "shut
/// down cleanly".
#[cfg(unix)]
const STOP_SIGNALS: [Signal; 3] = [SIGTERM, SIGINT, SIGHUP];

#[cfg(unix)]
fn stop_signal_set() -> libc::sigset_t {
    // SAFETY: sigemptyset/sigaddset only write to the set we own.
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        for sig in STOP_SIGNALS {
            libc::sigaddset(&mut set, sig);
        }
        set
    }
}

/// Blocks the stop signals in this thread before any other thread exists, so every thread inherits
/// the mask and only `wait_stop_signal` receives them. Child processes would inherit it too;
/// `service_child` and `command_child` clear it before exec.
#[cfg(unix)]
pub fn block_stop_signals() {
    let set = stop_signal_set();
    // SAFETY: valid set; a null old-set pointer is allowed.
    unsafe {
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
    }
}

/// W3b: the logon task stops the daemon.
#[cfg(windows)]
pub fn block_stop_signals() {}

/// Waits for a stop signal and returns it; None if waiting failed.
#[cfg(unix)]
pub fn wait_stop_signal() -> Option<Signal> {
    let set = stop_signal_set();
    let mut sig: Signal = 0;
    // SAFETY: valid set and out pointer.
    (unsafe { libc::sigwait(&set, &mut sig) } == 0).then_some(sig)
}

/// W3b.
#[cfg(windows)]
pub fn wait_stop_signal() -> Option<Signal> {
    None
}

/// The daemon's API (D-012) and the wake socket (D-054): Unix sockets on macOS and Linux.
#[cfg(unix)]
pub use std::os::unix::net::{UnixListener as Listener, UnixStream as Stream};

#[cfg(windows)]
pub use pipe::{Listener, Stream};

/// W3b: a named pipe that only the user can open, in place of the daemon's socket (D-066). Until
/// then both ends answer `Unsupported`.
#[cfg(windows)]
mod pipe {
    use std::{io, path::Path, time::Duration};

    fn not_yet() -> io::Error {
        io::Error::new(io::ErrorKind::Unsupported, "Devid's daemon does not run on Windows yet (Phase 17)")
    }

    pub struct Listener(());

    pub struct Stream(());

    impl Listener {
        pub fn bind(_path: impl AsRef<Path>) -> io::Result<Self> {
            Err(not_yet())
        }

        pub fn incoming(&self) -> std::iter::Empty<io::Result<Stream>> {
            std::iter::empty()
        }
    }

    impl Stream {
        pub fn connect(_path: impl AsRef<Path>) -> io::Result<Self> {
            Err(not_yet())
        }

        pub fn try_clone(&self) -> io::Result<Self> {
            Err(not_yet())
        }

        pub fn set_read_timeout(&self, _timeout: Option<Duration>) -> io::Result<()> {
            Err(not_yet())
        }
    }

    impl io::Read for Stream {
        fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
            Err(not_yet())
        }
    }

    impl io::Write for Stream {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            Err(not_yet())
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(not_yet())
        }
    }
}

/// Sets a file's permission bits, such as 0o600 for a private key.
#[cfg(unix)]
pub fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

/// Files under `%USERPROFILE%` are the user's alone already, and Windows marks no file executable.
#[cfg(windows)]
pub fn set_mode(_path: &Path, _mode: u32) -> io::Result<()> {
    Ok(())
}

/// Opens a new file readable by its owner only (0o600).
#[cfg(unix)]
pub fn owner_only(options: &mut fs::OpenOptions) -> &mut fs::OpenOptions {
    std::os::unix::fs::OpenOptionsExt::mode(options, 0o600)
}

/// A new file under `%USERPROFILE%` inherits the folder's access list, the user's alone.
#[cfg(windows)]
pub fn owner_only(options: &mut fs::OpenOptions) -> &mut fs::OpenOptions {
    options
}

/// Makes `link` a symbolic link to the file `original`.
#[cfg(unix)]
pub fn symlink(original: impl AsRef<Path>, link: impl AsRef<Path>) -> io::Result<()> {
    std::os::unix::fs::symlink(original, link)
}

#[cfg(windows)]
pub fn symlink(original: impl AsRef<Path>, link: impl AsRef<Path>) -> io::Result<()> {
    std::os::windows::fs::symlink_file(original, link)
}

/// The account's home folder from the user database, for a process whose parent cleared HOME
/// (`php artisan serve` starts `php -S` without it).
#[cfg(unix)]
pub fn account_home() -> PathBuf {
    let mut buf = vec![0 as libc::c_char; 4096];
    // SAFETY: getpwuid_r fills `pw` with strings that point into `buf`, which outlives the read;
    // `out` is null when there is no record.
    let dir = unsafe {
        let mut pw: libc::passwd = std::mem::zeroed();
        let mut out: *mut libc::passwd = std::ptr::null_mut();
        let rc = libc::getpwuid_r(libc::getuid(), &mut pw, buf.as_mut_ptr(), buf.len(), &mut out);
        assert!(rc == 0 && !out.is_null(), "HOME is not set and the user has no passwd entry");
        std::ffi::CStr::from_ptr(pw.pw_dir).to_bytes().to_vec()
    };
    PathBuf::from(os_string_from_bytes(dir))
}

/// `%USERPROFILE%`.
#[cfg(windows)]
pub fn account_home() -> PathBuf {
    std::env::var_os("USERPROFILE").filter(|h| !h.is_empty()).map(PathBuf::from).expect("USERPROFILE is not set")
}

/// The account's login shell from the user database, if it names one.
#[cfg(unix)]
pub fn login_shell() -> Option<String> {
    let mut buf = vec![0 as libc::c_char; 4096];
    // SAFETY: getpwuid_r (thread-safe, the daemon has threads) fills `pw` with strings that point
    // into `buf`, which outlives the read; `found` is null when there is no record.
    unsafe {
        let mut pw: libc::passwd = std::mem::zeroed();
        let mut found: *mut libc::passwd = std::ptr::null_mut();
        let rc = libc::getpwuid_r(libc::getuid(), &mut pw, buf.as_mut_ptr(), buf.len(), &mut found);
        if rc != 0 || found.is_null() || pw.pw_shell.is_null() {
            None
        } else {
            Some(std::ffi::CStr::from_ptr(pw.pw_shell).to_string_lossy().into_owned())
        }
    }
}

/// Windows accounts have no login shell.
#[cfg(windows)]
pub fn login_shell() -> Option<String> {
    None
}

/// Whether this process runs as root, as the root step must.
#[cfg(unix)]
pub fn is_root() -> bool {
    // SAFETY: geteuid has no preconditions.
    unsafe { libc::geteuid() == 0 }
}

/// W3d: the elevated step checks for an elevated token.
#[cfg(windows)]
pub fn is_root() -> bool {
    false
}

/// The system's curl, by its full path so that no other curl on PATH stands in for it.
#[cfg(unix)]
pub fn curl() -> PathBuf {
    PathBuf::from("/usr/bin/curl")
}

/// Windows has had curl.exe in System32 since Windows 10 1803.
#[cfg(windows)]
pub fn curl() -> PathBuf {
    let root = std::env::var_os("SystemRoot").filter(|r| !r.is_empty()).unwrap_or_else(|| "C:\\Windows".into());
    PathBuf::from(root).join("System32").join("curl.exe")
}

/// An OS string from bytes a program printed, such as `env -0`'s output.
#[cfg(unix)]
pub fn os_string_from_bytes(bytes: Vec<u8>) -> OsString {
    std::os::unix::ffi::OsStringExt::from_vec(bytes)
}

#[cfg(windows)]
pub fn os_string_from_bytes(bytes: Vec<u8>) -> OsString {
    String::from_utf8_lossy(&bytes).into_owned().into()
}
