//! The calls into the OS that differ between Unix and Windows outside `platform/` (D-066): signals
//! and processes, how a child starts, the daemon's socket, file modes and links, the account's
//! home, login shell and environment, and curl. Each has a Unix side and a Windows side.
//!
//! Phase 17 brings Windows in steps (docs/roadmap/phase-17.md). From W3b the daemon runs there: its
//! API is a named pipe, a job object holds its children, each user command has a job of its own,
//! and a server gets its own stop command where Unix sends a signal (`win32`,
//! `supervisor::StopCommand`).

#[cfg(windows)]
mod win32;

use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus},
};

/// Whether this system stops processes with signals. Windows has none: a service there gets its own
/// stop command or is ended at once (`supervisor::StopCommand`), and a user command's job is ended.
pub const SIGNALS: bool = cfg!(unix);

/// A stop or reload signal, by its POSIX number.
#[cfg(unix)]
pub type Signal = libc::c_int;
#[cfg(unix)]
pub use libc::{SIGHUP, SIGINT, SIGKILL, SIGQUIT, SIGTERM, SIGUSR1};

/// Windows has no signals. The numbers only say which stop or reload a caller means.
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

/// Windows has no signals: a stop ends the process at once, since no Ctrl+C reaches a process
/// without a console. A server gets its own stop command first (`supervisor::StopCommand`). A
/// reload is not a signal there.
#[cfg(windows)]
pub fn signal(pid: i32, sig: Signal) {
    if pid > 0 && matches!(sig, SIGINT | SIGQUIT | SIGTERM | SIGKILL) {
        win32::terminate(pid as u32);
    }
}

/// Whether process `pid` exists.
#[cfg(unix)]
pub fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only checks that the process exists.
    unsafe { libc::kill(pid, 0) == 0 }
}

#[cfg(windows)]
pub fn alive(pid: i32) -> bool {
    pid > 0 && win32::alive(pid as u32)
}

/// Makes every child of this process end with it, even when it is killed. Unix needs nothing: the
/// daemon stops its children itself, and an orphan from a killed daemon is stopped at the next
/// start (`supervisor::kill_orphan`).
#[cfg(unix)]
pub fn contain_children() -> io::Result<()> {
    Ok(())
}

/// A job object that ends its processes when the daemon's handle to it closes (D-066).
#[cfg(windows)]
pub fn contain_children() -> io::Result<()> {
    win32::contain_children()
}

/// Sends `sig` to every process of group `pgid`.
#[cfg(unix)]
pub fn signal_group(pgid: i32, sig: Signal) {
    // SAFETY: killpg(2) has no memory-safety preconditions.
    unsafe {
        libc::killpg(pgid, sig);
    }
}

/// Ends every process of the user command whose first process is `pgid`, which its job holds
/// (`command_started`), at once: Ctrl+C reaches only the processes on the sender's console, and the
/// command has a console of its own.
#[cfg(windows)]
pub fn signal_group(pgid: i32, sig: Signal) {
    if pgid > 0 && matches!(sig, SIGINT | SIGQUIT | SIGTERM | SIGKILL) {
        win32::end_group(pgid as u32);
    }
}

/// Whether group `pgid` still has a process this one may signal.
#[cfg(unix)]
pub fn group_alive(pgid: i32) -> bool {
    // SAFETY: kill(2) with signal 0 only checks that the group has a process we may signal.
    unsafe { libc::kill(-pgid, 0) == 0 }
}

/// Whether the job of the user command whose first process is `pgid` still has a process.
#[cfg(windows)]
pub fn group_alive(pgid: i32) -> bool {
    pgid > 0 && win32::group_alive(pgid as u32)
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

/// No console, and so no `conhost.exe` of its own (W1). It joins the daemon's job, as every child
/// does (`contain_children`).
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

/// A console without a window, which the console programs the command starts inherit (npm's
/// `cmd.exe`, node), so none of them opens one; a child of a process without a console would get a
/// console window of its own. It starts suspended, so that `command_started` puts it in a job
/// before it runs anything.
#[cfg(windows)]
pub fn command_child(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
}

#[cfg(windows)]
const CREATE_SUSPENDED: u32 = 0x0000_0004;
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A short-lived tool whose output the daemon reads through pipes, such as `mysqladmin`. Unix needs
/// nothing.
#[cfg(unix)]
pub fn no_console(_cmd: &mut Command) {}

/// No console, so the tool opens no console window when the daemon has none (W3b's database tools;
/// W3c's web server checks).
#[cfg(windows)]
pub fn no_console(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(DETACHED_PROCESS);
}

/// A user command's processes, which a stop reaches together: on Unix its session's process group,
/// which needs nothing kept; on Windows its job, ended with whatever is left when this is dropped.
#[cfg(unix)]
pub struct Group;
#[cfg(windows)]
pub use win32::Group;

/// Takes a user command that `command_child` prepared, once spawned. On Unix its session already
/// holds what it starts.
#[cfg(unix)]
pub fn command_started(_child: &mut Child) -> io::Result<Group> {
    Ok(Group)
}

/// Puts the command, still suspended, in a job of its own and lets it run (D-066). If that fails,
/// the command is ended, never left suspended.
#[cfg(windows)]
pub fn command_started(child: &mut Child) -> io::Result<Group> {
    use std::os::windows::io::AsRawHandle;
    // SAFETY: the handle is the child's own, open while `child` lives.
    unsafe { win32::Group::adopt(child.as_raw_handle(), child.id()) }.inspect_err(|_| {
        let _ = child.kill();
        let _ = child.wait();
    })
}

/// A shell that runs the line `run` (D-036): the login shell from `env`'s `SHELL`, else zsh, as
/// `shell -c run`.
#[cfg(unix)]
pub fn shell_command(env: &[(OsString, OsString)], run: &str) -> Command {
    let shell = env.iter().find(|(k, _)| k == "SHELL").map_or_else(|| "/bin/zsh".into(), |(_, v)| v.clone());
    let mut cmd = Command::new(shell);
    cmd.arg("-c").arg(run);
    cmd
}

/// How a user command's line names `program` to run it in the shell's place: `exec 'program'`, so
/// that a stop reaches it directly (Share's cloudflared).
#[cfg(unix)]
pub fn shell_program(program: &Path) -> String {
    format!("exec '{}'", program.display())
}

/// cmd.exe has no `exec`; the command's job holds cmd.exe and the program, and a stop ends both.
#[cfg(windows)]
pub fn shell_program(program: &Path) -> String {
    format!("\"{}\"", program.display())
}

/// `cmd.exe /d /s /c "run"`, as npm runs a script: `/d` skips AutoRun commands, and `/s` takes the
/// line between the outer quotes as it is.
#[cfg(windows)]
pub fn shell_command(env: &[(OsString, OsString)], run: &str) -> Command {
    use std::os::windows::process::CommandExt;
    let comspec = env
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("ComSpec"))
        .map_or_else(|| system32("cmd.exe"), |(_, v)| PathBuf::from(v));
    let mut cmd = Command::new(comspec);
    cmd.raw_arg("/d /s /c").raw_arg(format!("\"{run}\""));
    cmd
}

/// The login shell's environment: what a new Terminal tab gets from the login files, through
/// `$SHELL -l -c 'env -0'`, without the slow interactive part (A1: 5.9 s with the owner's
/// .zshrc). Ten seconds at most.
#[cfg(unix)]
pub fn login_environment() -> Result<Vec<(OsString, OsString)>, String> {
    use std::{process::Stdio, sync::mpsc, thread, time::Duration};
    let shell = PathBuf::from(std::env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into()));
    let child = Command::new(&shell)
        .args(["-l", "-c", "env -0"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{}: {e}", shell.display()))?;
    let pid = child.id() as i32;
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    let out = match rx.recv_timeout(Duration::from_secs(10)) {
        Ok(out) => out.map_err(|e| e.to_string())?,
        Err(_) => {
            signal(pid, SIGKILL);
            return Err(format!("{} -l took longer than 10 s", shell.display()));
        }
    };
    if !out.status.success() {
        return Err(format!("{} -l failed ({})", shell.display(), out.status));
    }
    Ok(out
        .stdout
        .split(|b| *b == 0)
        .filter_map(|kv| {
            let eq = kv.iter().position(|b| *b == b'=')?;
            Some((os_string_from_bytes(kv[..eq].to_vec()), os_string_from_bytes(kv[eq + 1..].to_vec())))
        })
        .collect())
}

/// Windows has no login shell: what a new process of this user gets from the system's and the
/// user's settings, read now, so that a variable set since logon is in it.
#[cfg(windows)]
pub fn login_environment() -> Result<Vec<(OsString, OsString)>, String> {
    use std::os::windows::ffi::OsStringExt;
    let vars = win32::user_environment().map_err(|e| format!("the user's environment: {e}"))?;
    Ok(vars.into_iter().map(|(k, v)| (OsString::from_wide(&k), OsString::from_wide(&v))).collect())
}

/// An environment variable's name as a key: as it is on Unix; in capitals on Windows, where `Path`
/// and `PATH` are one variable.
#[cfg(unix)]
pub fn env_name(name: OsString) -> OsString {
    name
}

#[cfg(windows)]
pub fn env_name(name: OsString) -> OsString {
    name.to_ascii_uppercase()
}

/// Whether process `pid` runs the program file `program`, where the system says: Linux's
/// `/proc/<pid>/exe` (an updated binary shows " (deleted)" after it). None on macOS, where `ps`
/// shows the path (`supervisor::runs_program`).
#[cfg(all(unix, not(target_os = "macos")))]
pub fn runs_program(pid: i32, program: &Path) -> Option<bool> {
    let exe = fs::read_link(format!("/proc/{pid}/exe")).ok()?;
    let exe = exe.to_string_lossy();
    let exe = Path::new(exe.strip_suffix(" (deleted)").unwrap_or(&exe));
    Some(exe == program || fs::canonicalize(program).is_ok_and(|p| p == exe))
}

#[cfg(target_os = "macos")]
pub fn runs_program(_pid: i32, _program: &Path) -> Option<bool> {
    None
}

/// The process's image name. Windows' paths ignore case, and a program named without `.exe` runs
/// with it.
#[cfg(windows)]
pub fn runs_program(pid: i32, program: &Path) -> Option<bool> {
    use std::os::windows::ffi::OsStringExt;
    let image = OsString::from_wide(&win32::program_path(u32::try_from(pid).ok()?)?);
    let program = match program.extension() {
        None => program.with_extension("exe"),
        Some(_) => program.to_path_buf(),
    };
    Some(image.eq_ignore_ascii_case(program.as_os_str()))
}

/// What the daemon prints goes to `log` when it has nowhere else to go. launchd and systemd send it
/// to the log file themselves.
#[cfg(unix)]
pub fn print_to_log_without_console(_log: &Path) -> io::Result<()> {
    Ok(())
}

/// Started by the logon task, the daemon has no console, and Task Scheduler cannot send its output
/// to a file as launchd and systemd do; without this, what it prints would be lost.
#[cfg(windows)]
pub fn print_to_log_without_console(log: &Path) -> io::Result<()> {
    use std::os::windows::io::IntoRawHandle;
    if win32::has_stderr() {
        return Ok(());
    }
    if let Some(dir) = log.parent() {
        fs::create_dir_all(dir)?;
    }
    let file = fs::OpenOptions::new().create(true).append(true).open(log)?;
    // SAFETY: the handle is the file's, given up here and never closed.
    unsafe { win32::print_to(file.into_raw_handle()) }
}

/// This user's SID, which the logon task names.
#[cfg(windows)]
pub fn user_sid() -> io::Result<String> {
    win32::user_sid()
}

/// Only Windows names a user by a SID.
#[cfg(unix)]
pub fn user_sid() -> io::Result<String> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "a SID names a Windows user"))
}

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

/// Ctrl+C, Ctrl+Break, the console closing, log-off and shutdown, from a console. Started by the
/// logon task, the daemon has none, and the system ends it with its job.
#[cfg(windows)]
pub fn block_stop_signals() {
    win32::catch_stop_events();
}

/// Waits for a stop signal and returns it; None if waiting failed.
#[cfg(unix)]
pub fn wait_stop_signal() -> Option<Signal> {
    let set = stop_signal_set();
    let mut sig: Signal = 0;
    // SAFETY: valid set and out pointer.
    (unsafe { libc::sigwait(&set, &mut sig) } == 0).then_some(sig)
}

/// A console event, named by the signal that means the same on Unix.
#[cfg(windows)]
pub fn wait_stop_signal() -> Option<Signal> {
    Some(match win32::wait_stop_event() {
        win32::CTRL_C_EVENT => SIGINT,
        win32::CTRL_CLOSE_EVENT => SIGHUP,
        _ => SIGTERM,
    })
}

/// The daemon's API (D-012) and the wake socket (D-054): Unix sockets on macOS and Linux, a named
/// pipe on Windows, which only the user can open (D-066).
#[cfg(unix)]
pub use std::os::unix::net::{UnixListener as Listener, UnixStream as Stream};

#[cfg(windows)]
pub use win32::{Listener, Stream};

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
    system32("curl.exe")
}

/// tar for unpacking a release, from PATH.
#[cfg(unix)]
pub fn tar() -> PathBuf {
    PathBuf::from("tar")
}

/// Windows' own bsdtar, in System32 since Windows 10 1803. A GNU tar earlier on PATH, as Git for
/// Windows carries, would read `C:` in a path as a remote host.
#[cfg(windows)]
pub fn tar() -> PathBuf {
    system32("tar.exe")
}

/// A program in Windows' System32 folder, by its full path, so that no other one on PATH stands in
/// for it.
#[cfg(windows)]
fn system32(name: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot").filter(|r| !r.is_empty()).unwrap_or_else(|| "C:\\Windows".into());
    PathBuf::from(root).join("System32").join(name)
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

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::{
        process::Stdio,
        thread::sleep,
        time::{Duration, Instant},
    };

    fn wait_until(what: &str, mut cond: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !cond() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            sleep(Duration::from_millis(50));
        }
    }

    /// A user command and what it starts share a job, which a stop ends together (D-066).
    #[test]
    fn a_user_command_and_what_it_starts_end_together() {
        let mut cmd = shell_command(&[], "ping -n 60 127.0.0.1 >nul");
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        command_child(&mut cmd);
        let mut child = cmd.spawn().unwrap();
        let group = command_started(&mut child).unwrap();
        let pgid = child.id() as i32;
        let mut pids = Vec::new();
        let is_ping = |pid: &u32| {
            win32::program_path(*pid)
                .is_some_and(|p| String::from_utf16_lossy(&p).to_ascii_lowercase().ends_with(r"\ping.exe"))
        };
        wait_until("ping in the command's job", || {
            pids = win32::group_processes(pgid as u32);
            pids.iter().any(is_ping)
        });
        assert!(group_alive(pgid));
        signal_group(pgid, SIGINT);
        wait_until("the job's end", || !group_alive(pgid));
        assert!(pids.iter().all(|&pid| !alive(pid as i32)), "every process of the job ended: {pids:?}");
        assert_eq!(child.wait().unwrap().code(), Some(1), "ended, not finished");
        drop(group);
        assert!(!group_alive(pgid), "forgotten once dropped");
    }

    /// The line reaches cmd as it is, quotes and spaces included.
    #[test]
    fn a_command_line_reaches_cmd_as_it_is() {
        let out = shell_command(&[], r#"echo "a  b"& echo %OS%"#).output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains(r#""a  b""#) && text.contains("Windows_NT"), "{text}");
    }

    #[test]
    fn the_login_environment_is_the_users() {
        let names: Vec<OsString> = login_environment().unwrap().into_iter().map(|(k, _)| env_name(k)).collect();
        for name in ["PATH", "USERPROFILE", "SYSTEMROOT", "COMSPEC"] {
            assert!(names.contains(&OsString::from(name)), "{name} in {names:?}");
        }
    }

    #[test]
    fn a_process_runs_its_program() {
        let me = std::env::current_exe().unwrap();
        let pid = std::process::id() as i32;
        assert_eq!(runs_program(pid, &me), Some(true));
        assert_eq!(runs_program(pid, &me.with_extension("")), Some(true), "named without .exe");
        assert_eq!(runs_program(pid, &system32("cmd.exe")), Some(false));
    }
}
