//! The calls into the OS that differ between Unix and Windows outside `platform/` (D-066): signals
//! and processes, how a child starts, the daemon's socket, file modes and links, the account's
//! home, login shell and environment, curl, and the elevated step's checks. Each has a Unix side and
//! a Windows side.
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

/// Windows: sets the named event `name` in this session, as a database's own stop asks (MySQL's
/// `mysqld<pid>_shutdown`, MariaDB's `MySQLShutdown<pid>`), without starting a process. Elsewhere it is not supported.
pub fn set_named_event(name: &str) -> io::Result<()> {
    #[cfg(windows)]
    return win32::set_named_event(name);
    #[cfg(not(windows))]
    Err(io::Error::new(io::ErrorKind::Unsupported, format!("no named event {name} here")))
}

/// Windows: writes `byte` to the named pipe `name` and reads its one-byte answer, as `pg_ctl`
/// signals PostgreSQL through `\\.\pipe\pgsignal_<pid>`, without starting a process. Elsewhere it
/// is not supported.
pub fn call_pipe(name: &str, byte: u8) -> io::Result<()> {
    #[cfg(windows)]
    return win32::call_pipe(name, byte);
    #[cfg(not(windows))]
    Err(io::Error::new(io::ErrorKind::Unsupported, format!("no pipe {name} {byte} here")))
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
pub fn service_child(cmd: &mut Command, _console: bool) {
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

/// With `console`, a console without a window, which the processes the service starts inherit
/// (`Spec::console`: PostgreSQL's backends, nginx's worker, MySQL's server under its monitor);
/// without, no console, and so no `conhost.exe` (about 1.5 MB) of its own (W1). With no console, a
/// console program the service starts gets a console window of its own: on the VPS a PostgreSQL
/// after a login opened hundreds, its backends hung and the desktop crashed (phase-17.md). It joins
/// the daemon's job, as every child does (`contain_children`).
#[cfg(windows)]
pub fn service_child(cmd: &mut Command, console: bool) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(if console { CREATE_NO_WINDOW } else { DETACHED_PROCESS });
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

/// D-068: the daemon, started by the task's launcher outside Task Scheduler's job, which Task
/// Scheduler ends the moment Windows starts to shut down, before any service hears of it (the VPS,
/// 2026-12-19). With no console, as the task's own process had none.
#[cfg(windows)]
pub fn daemon_child(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(CREATE_BREAKAWAY_FROM_JOB | DETACHED_PROCESS);
}

#[cfg(windows)]
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;
#[cfg(windows)]
const CREATE_SUSPENDED: u32 = 0x0000_0004;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A short-lived tool whose output the daemon reads through pipes, such as `mysqladmin`. Unix needs
/// nothing.
#[cfg(unix)]
pub fn no_console(_cmd: &mut Command) {}

/// A console without a window, so neither the tool nor what it starts opens one when the daemon has
/// no console (W3b's database tools, initdb's own postgres included; W3c's web server checks).
#[cfg(windows)]
pub fn no_console(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(CREATE_NO_WINDOW);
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
    Ok(environment_of(&out.stdout))
}

/// What `env -0` printed.
#[cfg(unix)]
fn environment_of(output: &[u8]) -> Vec<(OsString, OsString)> {
    output
        .split(|b| *b == 0)
        .filter_map(|kv| {
            let eq = kv.iter().position(|b| *b == b'=')?;
            Some((os_string_from_bytes(kv[..eq].to_vec()), os_string_from_bytes(kv[eq + 1..].to_vec())))
        })
        .collect()
}

/// The environment of a new terminal, through `$SHELL -l -i -c 'env -0'` (D-072). nvm and Volta are
/// on PATH only in an interactive shell, since they write to .zshrc and .bashrc. That takes 0.2 to
/// 0.6 s, or as long as the user's own startup files do, so it is read only when asked for. Ten
/// seconds at most.
///
/// - **Clean:** the shell starts from nothing of this process's PATH, as a terminal does.
/// - **In a session of its own,** so that it never reaches for the terminal `devid` runs in.
/// - **Through a file in `run`,** which is made for this and deleted: what the startup files print,
///   or leave running in the background, does not matter then.
#[cfg(unix)]
pub fn terminal_environment(shell: &str, home: &Path, run: &Path) -> Result<Vec<(OsString, OsString)>, String> {
    use std::{
        process::Stdio,
        sync::atomic::{AtomicU32, Ordering},
        time::{Duration, Instant},
    };
    static READS: AtomicU32 = AtomicU32::new(0);
    const PATH: &str = if cfg!(target_os = "macos") {
        "/usr/bin:/bin:/usr/sbin:/sbin"
    } else {
        "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"
    };
    let shell = if shell.is_empty() { "/bin/sh" } else { shell };
    let dir = run.join(format!("terminal-{}-{}", std::process::id(), READS.fetch_add(1, Ordering::Relaxed)));
    fs::create_dir_all(&dir).and_then(|()| set_mode(&dir, 0o700)).map_err(|e| format!("{}: {e}", dir.display()))?;
    let file = dir.join("env");
    let mut cmd = Command::new(shell);
    cmd.args(["-l", "-i", "-c", "env -0 > \"$DEVID_TERMINAL_ENV\""])
        .env_clear()
        .envs(
            ["USER", "LOGNAME", "LANG", "TMPDIR", "XDG_RUNTIME_DIR"]
                .iter()
                .filter_map(|k| std::env::var_os(k).map(|v| (k, v))),
        )
        .env("HOME", home)
        .env("SHELL", shell)
        .env("PATH", PATH)
        .env("TERM", "xterm-256color")
        .env("DEVID_TERMINAL_ENV", &file)
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command_child(&mut cmd);
    let mut read = || {
        let mut child = cmd.spawn().map_err(|e| format!("{shell}: {e}"))?;
        let deadline = Instant::now() + Duration::from_secs(10);
        while child.try_wait().map_err(|e| e.to_string())?.is_none() {
            if Instant::now() > deadline {
                signal_group(child.id() as i32, SIGKILL);
                let _ = child.wait();
                return Err(format!("{shell} -l -i took longer than 10 s"));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        fs::read(&file).map_err(|_| format!("{shell} -l -i did not get to a command"))
    };
    let output = read();
    let _ = fs::remove_dir_all(&dir);
    Ok(environment_of(&output?).into_iter().filter(|(k, _)| k != "DEVID_TERMINAL_ENV").collect())
}

/// Windows has no startup files that a new terminal reads before its PATH: what the computer's and
/// the user's settings say is what it gets.
#[cfg(windows)]
pub fn terminal_environment(_shell: &str, _home: &Path, _run: &Path) -> Result<Vec<(OsString, OsString)>, String> {
    login_environment()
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

/// Windows cannot replace a running process, so the shim runs beside the program and exits with
/// its code.
#[cfg(windows)]
pub fn exec(cmd: &mut Command) -> io::Error {
    match win32::run_in_place(cmd) {
        Ok(code) => std::process::exit(code),
        Err(e) => e,
    }
}

/// Runs `cmd` for a shim that has something to do after it, and returns its exit code. Ctrl+C goes to
/// both in the terminal's group, and is the program's to handle.
#[cfg(unix)]
pub fn run_in_place(cmd: &mut Command) -> io::Result<i32> {
    let mut program = cmd.spawn()?;
    // SAFETY: SIG_IGN is a valid disposition; set after the spawn, so the program has its own.
    unsafe {
        libc::signal(libc::SIGINT, libc::SIG_IGN);
        libc::signal(libc::SIGQUIT, libc::SIG_IGN);
    }
    let status = program.wait()?;
    let signal = std::os::unix::process::ExitStatusExt::signal(&status);
    Ok(status.code().unwrap_or(128 + signal.unwrap_or(0)))
}

#[cfg(windows)]
pub fn run_in_place(cmd: &mut Command) -> io::Result<i32> {
    win32::run_in_place(cmd)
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

/// Ctrl+C, Ctrl+Break, the console closing, log-off and shutdown from a console, and the session's
/// end through a hidden window, which is how the logon task's daemon, with no console, hears of it.
#[cfg(windows)]
pub fn block_stop_signals() {
    win32::catch_stop_events();
}

/// D-068: `devid daemon shutdown-service`, run by Windows' service manager only.
#[cfg(windows)]
pub fn run_shutdown_service() -> io::Result<()> {
    win32::preshutdown::run_service()
}

/// The preshutdown service exists only on Windows.
#[cfg(unix)]
pub fn run_shutdown_service() -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "the shutdown service is Windows' (D-068)"))
}

/// Whether Devid's preshutdown service is installed, and then whether it runs (D-068).
#[cfg(windows)]
pub fn shutdown_service_running() -> Option<bool> {
    win32::preshutdown::service_running()
}

/// The daemon has stopped its services. On Windows, a session that is ending waits for this, so
/// the databases shut down before the system ends the daemon; elsewhere nothing waits.
pub fn stopped() {
    #[cfg(windows)]
    win32::stopped();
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

/// Whether this process may make the elevated step's changes: on Windows, an elevated token (D-066).
#[cfg(windows)]
pub fn is_root() -> bool {
    win32::is_elevated()
}

/// Whether this user's setup can make the daemon's boot task (D-068): an elevated process, or an
/// administrator whose UAC prompt elevates the same account. Task Scheduler registers an S4U task
/// for no one else (the VPS checks, 2026-12-19).
#[cfg(windows)]
pub fn boot_task_possible() -> bool {
    win32::is_elevated() || win32::is_filtered_admin()
}

#[cfg(unix)]
pub fn boot_task_possible() -> bool {
    false
}

/// Runs `program args` as an administrator after UAC's prompt (D-066), as `sudo` runs the root step
/// elsewhere, and waits for it: its exit code. The elevated process has no console of this one's,
/// so it reports through a pipe at `report` (`report_to`), and `print` gets each line as it comes.
#[cfg(windows)]
pub fn run_elevated(program: &Path, args: &[OsString], report: &Path, mut print: impl FnMut(&str)) -> io::Result<u32> {
    use io::BufRead;
    let listener = win32::Listener::bind_for_admins(report)?;
    let (file, parameters) = (nul_terminated(program.as_os_str()), quoted_words(args.iter().map(|a| a.as_os_str())));
    let report_path = report.to_path_buf();
    let elevated = std::thread::spawn(move || {
        let parameters: Vec<u16> = parameters.into_iter().chain(Some(0)).collect();
        let code = win32::run_as_admin(&file, &parameters);
        // Whether or not it reported, a connection of this side's own ends the wait below.
        let _ = Stream::connect(&report_path);
        code
    });
    if let Ok(stream) = listener.accept() {
        for line in io::BufReader::new(stream).lines() {
            match line {
                Ok(line) => print(&line),
                Err(_) => break,
            }
        }
    }
    drop(listener);
    let _ = fs::remove_file(report);
    elevated.join().map_err(|_| io::Error::other("the elevated step's thread panicked"))?
}

/// Where the elevated step reports: the pipe at `report` that `run_elevated` holds, or standard
/// output when it runs in this process's own console.
pub fn report_to(report: Option<&Path>) -> io::Result<Box<dyn io::Write>> {
    match report {
        Some(path) => Ok(Box::new(Stream::connect(path)?)),
        None => Ok(Box::new(io::stdout())),
    }
}

/// Whether the machine's Root store holds the certificate `der` (D-066). Elsewhere the platform
/// asks its own tools.
#[cfg(windows)]
pub fn in_machine_root(der: &[u8]) -> io::Result<bool> {
    win32::machine_root_has(der)
}

#[cfg(unix)]
pub fn in_machine_root(_der: &[u8]) -> io::Result<bool> {
    Err(io::ErrorKind::Unsupported.into())
}

/// The processes listening on TCP port `port` (`udp`: with a UDP socket on it) and each one's
/// program, where this user may read it: what holds a port that Devid needs on Windows (D-066).
/// Elsewhere `ports::holder` asks lsof.
#[cfg(windows)]
pub fn port_holders(port: u16, udp: bool) -> Vec<(u32, Option<PathBuf>)> {
    use std::os::windows::ffi::OsStringExt;
    let mut pids: Vec<u32> = if udp {
        win32::udp_owners(port).unwrap_or_default()
    } else {
        win32::tcp_table()
            .map(|t| t.iter().filter(|e| e.listening && e.local_port == port).map(|e| e.pid).collect())
            .unwrap_or_default()
    };
    pids.sort_unstable();
    pids.dedup();
    pids.into_iter()
        .map(|pid| (pid, win32::program_path(pid).map(|p| PathBuf::from(OsString::from_wide(&p)))))
        .collect()
}

/// An NRPT rule (D-066): the namespaces it covers, its DNS servers and its comment.
#[cfg(windows)]
pub use win32::NrptRule;

/// The machine's local NRPT rules, which `Add-DnsClientNrptRule` writes, and those of a domain's
/// Group Policy, which replace them once there are any.
#[cfg(windows)]
pub fn nrpt_rules() -> io::Result<(Vec<NrptRule>, Vec<NrptRule>)> {
    Ok((win32::nrpt_rules(win32::LOCAL_NRPT)?, win32::nrpt_rules(win32::POLICY_NRPT)?))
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

/// A value of the user's environment in the registry, as stored (Windows, D-066): where PATH lives
/// there, where Unix keeps it in startup files.
#[cfg(windows)]
pub fn user_environment_value(name: &str) -> io::Result<Option<OsString>> {
    use std::os::windows::ffi::OsStringExt;
    Ok(win32::user_environment_value(name)?.map(|v| OsString::from_wide(&v)))
}

#[cfg(unix)]
pub fn user_environment_value(_name: &str) -> io::Result<Option<OsString>> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Deletes a value of the user's environment in the registry (tests use values of their own).
#[cfg(windows)]
pub fn remove_user_environment_value(name: &str) -> io::Result<()> {
    win32::remove_user_environment_value(name)
}

/// Writes a value of the user's environment in the registry and tells running programs.
#[cfg(windows)]
pub fn set_user_environment_value(name: &str, value: &std::ffi::OsStr) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    win32::set_user_environment_value(name, &value.encode_wide().collect::<Vec<u16>>())
}

#[cfg(unix)]
pub fn set_user_environment_value(_name: &str, _value: &std::ffi::OsStr) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Windows: a string value under `HKEY_CURRENT_USER\<subkey>`, as stored; None if there is none.
#[cfg(windows)]
pub fn user_registry_string(subkey: &str, name: &str) -> io::Result<Option<OsString>> {
    use std::os::windows::ffi::OsStringExt;
    Ok(win32::user_string(subkey, name)?.map(|v| OsString::from_wide(&v)))
}

/// Windows: a binary value under `HKEY_CURRENT_USER\<subkey>`; None if there is none.
#[cfg(windows)]
pub fn user_registry_bytes(subkey: &str, name: &str) -> io::Result<Option<Vec<u8>>> {
    win32::user_binary(subkey, name)
}

/// Windows: writes a string value under `HKEY_CURRENT_USER\<subkey>`, making the key if needed.
#[cfg(windows)]
pub fn set_user_registry_string(subkey: &str, name: &str, value: &std::ffi::OsStr) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    win32::set_user_string(subkey, name, &value.encode_wide().collect::<Vec<u16>>())
}

/// Windows: deletes a value under `HKEY_CURRENT_USER\<subkey>`, if it is there.
#[cfg(windows)]
pub fn remove_user_registry_value(subkey: &str, name: &str) -> io::Result<()> {
    win32::remove_user_value(subkey, name)
}

/// Ends every process of this user that runs the program file `program`, at once, as `devid
/// uninstall` quits the desktop app before deleting it: macOS's `pkill -f`, Windows' process list
/// with each one's image path (`runs_program`).
#[cfg(unix)]
pub fn end_program(program: &Path) {
    let _ = Command::new("/usr/bin/pkill").arg("-f").arg(program).output();
}

#[cfg(windows)]
pub fn end_program(program: &Path) {
    let me = std::process::id();
    for pid in win32::process_ids().unwrap_or_default() {
        if pid != me && runs_program(pid as i32, program) == Some(true) {
            win32::terminate(pid);
        }
    }
}

/// The system's trusted roots in DER, for the CA bundle PHP reads (D-008). Windows keeps them in its
/// Root store, not in a file; Unix has a bundle file (`ca::write_cacert`).
#[cfg(windows)]
pub fn root_certificates() -> io::Result<Vec<Vec<u8>>> {
    win32::root_certificates()
}

#[cfg(unix)]
pub fn root_certificates() -> io::Result<Vec<Vec<u8>>> {
    Err(io::ErrorKind::Unsupported.into())
}

/// A PHP version's FastCGI port on Windows, which its pool holds (`phpcgi`, D-066): php-cgi gets the
/// listening socket as its standard input and accepts on it.
#[cfg(windows)]
pub struct FastCgiPort(std::net::TcpListener);

#[cfg(windows)]
pub use win32::Process;

#[cfg(windows)]
impl FastCgiPort {
    pub fn bind(port: u16) -> io::Result<Self> {
        std::net::TcpListener::bind(("127.0.0.1", port)).map(Self)
    }

    pub fn port(&self) -> io::Result<u16> {
        Ok(self.0.local_addr()?.port())
    }

    fn socket(&self) -> usize {
        use std::os::windows::io::AsRawSocket;
        self.0.as_raw_socket() as usize
    }

    /// Whether a connection waits to be accepted, waiting up to `timeout` for one.
    pub fn connection_waits(&self, timeout: std::time::Duration) -> io::Result<bool> {
        win32::connection_waits(self.socket(), timeout)
    }

    /// Starts `program args` on this port, with `env` as its whole environment and no console.
    pub fn start(&self, program: &Path, args: &[OsString], env: &[(OsString, OsString)]) -> io::Result<Process> {
        win32::start_on_socket(
            &nul_terminated(program.as_os_str()),
            command_line(program, args),
            &environment_block(env),
            self.socket(),
        )
    }
}

/// Starts a service (`supervisor::Spec::restricted`) as `program args`, with `env` over the daemon's
/// environment, no standard input, `output` as its standard output and error, and no console, with
/// a restricted token: without an administrator's rights, as pg_ctl starts PostgreSQL. It joins the
/// daemon's job, as every child does.
#[cfg(windows)]
pub fn start_restricted(
    program: &Path,
    args: &[OsString],
    env: &[(String, OsString)],
    output: &fs::File,
) -> io::Result<Process> {
    use std::os::windows::io::AsRawHandle;
    let mut vars: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    for (name, value) in env {
        vars.retain(|(k, _)| !k.eq_ignore_ascii_case(name));
        vars.push((name.into(), value.clone()));
    }
    let input = fs::File::open("NUL")?;
    win32::start_restricted(
        &nul_terminated(program.as_os_str()),
        command_line(program, args),
        &environment_block(&vars),
        input.as_raw_handle(),
        output.as_raw_handle(),
    )
}

/// Starts `program args` as a background process of this user that outlives this one and whatever
/// started it (`win32::start_alone`), the way Task Scheduler starts the daemon's task: with the
/// environment a new process of this user gets rather than this terminal's, and in System32, so that
/// it holds no folder of the user's.
#[cfg(windows)]
pub fn start_alone(program: &Path, args: &[OsString]) -> io::Result<Process> {
    let env = login_environment().unwrap_or_else(|_| std::env::vars_os().collect());
    win32::start_alone(
        &nul_terminated(program.as_os_str()),
        command_line(program, args),
        &environment_block(&env),
        &nul_terminated(system32("").as_os_str()),
    )
}

/// Whether a process in the job of user command `pgid` has an established TCP connection on its
/// local port `port`: on-demand's open-connection check (D-054) on Windows, from the TCP table and
/// the command's job, as libproc and `/proc` serve it elsewhere.
#[cfg(windows)]
pub fn group_established(pgid: i32, port: u16) -> bool {
    let pids = win32::group_processes(pgid as u32);
    !pids.is_empty()
        && win32::tcp_table()
            .is_ok_and(|table| table.iter().any(|e| e.established && e.local_port == port && pids.contains(&e.pid)))
}

/// How many connections to 127.0.0.1:`port` are established, accepted or waiting to be.
#[cfg(windows)]
pub fn established_on(port: u16) -> io::Result<usize> {
    Ok(win32::tcp_table()?.iter().filter(|e| e.established && e.local_port == port).count())
}

#[cfg(windows)]
fn nul_terminated(text: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    text.encode_wide().chain(Some(0)).collect()
}

/// `program` and `args` as one command line that the C runtime splits back into the same words,
/// ending with a NUL.
#[cfg(windows)]
fn command_line(program: &Path, args: &[OsString]) -> Vec<u16> {
    let mut line = quoted_words(std::iter::once(program.as_os_str()).chain(args.iter().map(|a| a.as_os_str())));
    line.push(0);
    line
}

/// `words` joined by spaces, each quoted where the C runtime needs it to split them back, with no
/// NUL at the end.
#[cfg(windows)]
fn quoted_words<'a>(words: impl Iterator<Item = &'a std::ffi::OsStr>) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    let (space, tab, quote, backslash) = (u16::from(b' '), u16::from(b'\t'), u16::from(b'"'), u16::from(b'\\'));
    let mut line = Vec::new();
    for (i, word) in words.enumerate() {
        if i > 0 {
            line.push(space);
        }
        let units: Vec<u16> = word.encode_wide().collect();
        if !units.is_empty() && !units.iter().any(|u| [space, tab, quote].contains(u)) {
            line.extend(units);
            continue;
        }
        line.push(quote);
        let mut backslashes = 0;
        for unit in units {
            if unit == backslash {
                backslashes += 1;
            } else {
                if unit == quote {
                    line.extend(std::iter::repeat_n(backslash, backslashes + 1));
                }
                backslashes = 0;
            }
            line.push(unit);
        }
        line.extend(std::iter::repeat_n(backslash, backslashes));
        line.push(quote);
    }
    line
}

/// An environment block for CreateProcess: `NAME=value` strings sorted by name, as Windows keeps
/// them, each ending with a NUL, and one more NUL.
#[cfg(windows)]
fn environment_block(env: &[(OsString, OsString)]) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    let mut sorted: Vec<&(OsString, OsString)> = env.iter().collect();
    sorted.sort_by_key(|(name, _)| name.to_string_lossy().to_uppercase());
    let mut block = Vec::new();
    for (name, value) in sorted {
        block.extend(name.encode_wide());
        block.push(u16::from(b'='));
        block.extend(value.encode_wide());
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    block
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::{
        process::Stdio,
        thread::sleep,
        time::{Duration, Instant},
    };

    /// `run_elevated` for real on CI's runner, where an administrator's `runas` shows no prompt: the
    /// elevated program, PowerShell here, connects to the report pipe, its lines come through in
    /// order, and its exit code comes back. Never elsewhere: on a PC it would ask through UAC.
    #[test]
    fn the_elevated_step_reports_through_its_pipe() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() || !is_root() {
            eprintln!("skipped: only on CI's runner, as an administrator");
            return;
        }
        let report = std::env::temp_dir().join(format!("devid-report-{}.sock", std::process::id()));
        let pipe = win32::pipe_name(&report).trim_start_matches(r"\\.\pipe\").to_string();
        let script = format!(
            "$p = New-Object IO.Pipes.NamedPipeClientStream('.', '{pipe}', [IO.Pipes.PipeDirection]::Out); \
             $p.Connect(10000); $w = New-Object IO.StreamWriter($p); \
             $w.WriteLine('  step one'); $w.WriteLine('helper install done'); $w.Flush(); $p.Dispose(); exit 3"
        );
        let powershell = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let args: Vec<OsString> =
            ["-NoProfile", "-NonInteractive", "-Command", script.as_str()].map(OsString::from).to_vec();
        let mut lines = Vec::new();
        let code = run_elevated(&powershell, &args, &report, |line| lines.push(line.to_string())).unwrap();
        assert_eq!(code, 3);
        assert_eq!(lines, ["  step one", "helper install done"]);
        assert!(!report.exists(), "the pipe's marker goes");

        // A program that never reports ends the wait too.
        let quiet: Vec<OsString> = ["-NoProfile", "-Command", "exit 0"].map(OsString::from).to_vec();
        let mut none = Vec::new();
        assert_eq!(run_elevated(&powershell, &quiet, &report, |line| none.push(line.to_string())).unwrap(), 0);
        assert!(none.is_empty());
    }

    /// A connection that waits is seen without being accepted, and counts as established on its
    /// port in the TCP table: how the PHP pool knows to start php-cgi and that php-cgi is busy.
    #[test]
    fn a_waiting_connection_is_seen_and_counted() {
        let fcgi = FastCgiPort::bind(0).unwrap();
        let port = fcgi.port().unwrap();
        assert!(!fcgi.connection_waits(Duration::ZERO).unwrap());
        assert_eq!(established_on(port).unwrap(), 0);
        let _client = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        assert!(fcgi.connection_waits(Duration::from_secs(2)).unwrap());
        wait_until("the connection in the TCP table", || established_on(port).unwrap() == 1);
    }

    /// CreateProcess takes the listening socket as the only handle to inherit.
    #[test]
    fn a_program_starts_on_the_port() {
        let fcgi = FastCgiPort::bind(0).unwrap();
        let env: Vec<(OsString, OsString)> = std::env::vars_os().collect();
        let args: Vec<OsString> = ["/d", "/c", "exit 3"].map(OsString::from).to_vec();
        let process = fcgi.start(&system32("cmd.exe"), &args, &env).unwrap();
        wait_until("cmd's exit", || process.exit_code().is_some());
        assert_eq!(process.exit_code(), Some(3));
    }

    /// A word with a space or a quote is quoted, with the backslashes before a quote doubled.
    #[test]
    fn a_command_line_splits_back_into_its_words() {
        let line = command_line(Path::new(r"C:\PHP 8.5\php-cgi.exe"), &["-c".into(), r#"a "b"\"#.into(), "".into()]);
        assert_eq!(String::from_utf16_lossy(&line[..line.len() - 1]), r#""C:\PHP 8.5\php-cgi.exe" -c "a \"b\"\\" """#);
        let block = environment_block(&[("b".into(), "2".into()), ("A".into(), "1".into())]);
        assert_eq!(String::from_utf16_lossy(&block), "A=1\0b=2\0\0");
    }

    /// Both families' tables name the process that holds each connection.
    #[test]
    fn the_tcp_table_holds_ipv4_and_ipv6() {
        for host in ["127.0.0.1", "::1"] {
            let listener = std::net::TcpListener::bind((host, 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            let _client = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let _server = listener.accept().unwrap();
            let me = std::process::id();
            let table = win32::tcp_table().unwrap();
            assert!(table.iter().any(|e| e.established && e.local_port == port && e.pid == me), "{host}");
        }
    }

    /// On-demand's open-connection check (D-054): a connection that a command's dev server holds
    /// on its port is seen through the TCP table and the command's job, and gone once it closes.
    #[test]
    fn a_dev_servers_open_connection_is_seen() {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let script = format!(
            "$l=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,{port});$l.Start();\
             $c=$l.AcceptTcpClient();Start-Sleep -Seconds 60"
        );
        let mut cmd = Command::new(system32(r"WindowsPowerShell\v1.0\powershell.exe"));
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        command_child(&mut cmd);
        let mut child = cmd.spawn().unwrap();
        let _group = command_started(&mut child).unwrap();
        let pgid = child.id() as i32;
        assert!(!group_established(pgid, port), "nothing is connected yet");
        let mut conn = None;
        wait_until("the dev server's port", || {
            conn = std::net::TcpStream::connect(("127.0.0.1", port)).ok();
            conn.is_some()
        });
        wait_until("the connection in the TCP table", || group_established(pgid, port));
        drop(conn);
        wait_until("the connection closed", || !group_established(pgid, port));
        signal_group(pgid, SIGKILL);
    }

    #[test]
    fn the_root_store_has_certificates() {
        assert!(!root_certificates().unwrap().is_empty());
    }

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
