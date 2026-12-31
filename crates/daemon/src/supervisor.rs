//! Keeps child services (php-fpm masters, the web server, Mailpit, databases) alive, restarting them
//! if they die.

use crate::sys::{self, Signal};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs, io,
    path::PathBuf,
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

/// Give up after this many unexpected exits within `CRASH_WINDOW`.
const MAX_CRASHES: usize = 5;
const CRASH_WINDOW: Duration = Duration::from_secs(60);

/// How long php-fpm, the web servers and Mailpit get to stop before SIGKILL.
pub const STOP_TIMEOUT: Duration = Duration::from_secs(10);

/// How to run one service in the foreground.
#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub env: Vec<(String, OsString)>,
    /// Written by the service itself, or by the supervisor when `write_pid` is set; used to find an
    /// orphan left by a dead daemon. Only its first line is read (PostgreSQL's postmaster.pid has more).
    pub pid_file: PathBuf,
    /// The service writes no pid file of its own (Mailpit), so the supervisor writes the child's pid.
    pub write_pid: bool,
    /// Part of the program's path that must match before an orphan is signalled (pids get reused).
    /// macOS's `ps -o comm=` shows the whole path; on Linux the orphan check compares the
    /// executable's path itself, since `comm` there is only the program's name.
    pub comm: &'static str,
    /// Graceful stop: SIGQUIT for php-fpm and nginx, SIGTERM for Caddy, Apache, Mailpit, MySQL, Valkey
    /// and MongoDB (SIGQUIT makes Caddy quit abruptly and is not handled by Apache), SIGINT for
    /// PostgreSQL (its fast shutdown).
    pub stop_signal: Signal,
    /// How the service stops on Windows, which has no signals (D-066). None ends it at once, which
    /// suits a service with nothing to flush (Caddy, Mailpit). Unix sends `stop_signal` instead.
    pub stop_command: Option<StopCommand>,
    /// How long a stop may take before SIGKILL: `STOP_TIMEOUT`, or longer for a database to flush
    /// (D-061).
    pub stop_timeout: Duration,
    /// A file for what the service prints; None leaves it in the daemon's log (the services before
    /// the databases write logs of their own).
    pub log: Option<PathBuf>,
    /// The service counts as starting until this port on 127.0.0.1 answers: a database's (D-061),
    /// or the web server's HTTP port, which nginx on Windows can take 15 to 25 s to open after a
    /// login (Phase 17).
    pub ready_port: Option<u16>,
    /// A port that a redirect forwards to `ready_port` (pf's or nftables' 80); an answer there
    /// counts too. On macOS new direct connections to pf's redirect target can hang while port 80
    /// answers (seen 2026-11-09 and again on 2026-12-17), and with pf off on loopback (D-047) the
    /// target answers instead.
    pub ready_redirect: Option<u16>,
    /// A file the service creates once it takes connections (a database's socket), so another
    /// program on `ready_port` never counts as this service. Removed before each start, so a file
    /// left by a crash does not count either.
    pub ready_file: Option<PathBuf>,
    /// PostgreSQL listens on its port and makes its socket while it still starts up, and until then
    /// turns every connection away ("the database system is starting up"). With this set, the
    /// service also counts as starting until `pid_file` names the child and says `ready` on its
    /// eighth line, which is what `pg_ctl -w` waits for.
    pub ready_in_pid_file: bool,
    /// MariaDB listens on its port before it serves connections, and a stop signal in between can
    /// leave it running for good: it then waits for a thread that has ended already (Phase 20, K1).
    /// With this set, the service counts as starting until `ready_port` greets a connection
    /// (`ports::greets`), and a stop asks it only from then on.
    pub ready_greeting: bool,
    /// Valkey listens before it has read its saved data, and ends if it cannot read it. With this set,
    /// the service counts as starting until it answers a command on `ready_port` (`valkey::answers`).
    pub ready_pong: bool,
    /// Valkey's data folder: the files of saves that a kill cut off are deleted before each start
    /// (`valkey::remove_cut_off_saves`).
    pub cut_off_saves: Option<PathBuf>,
    /// Windows: start it with a restricted token, as pg_ctl starts PostgreSQL, which refuses to run
    /// with an administrator's token (`sys::start_restricted`). A daemon started from an elevated
    /// terminal, or with UAC off as on CI's runner, has one. Unix starts every service alike.
    pub restricted: bool,
    /// Windows: the service starts processes of its own (PostgreSQL's backends, MySQL's server
    /// under its monitor, nginx's worker), so it gets a console without a window, which they share;
    /// without one, each of them would open a console window of its own (on the VM, 2026-12-18).
    /// The others start with no console, which spares them a `conhost.exe` (W1: 6.9 MB). A
    /// restricted service always gets one. Unix ignores it.
    pub console: bool,
}

impl Spec {
    /// Whether the service counts as starting until it shows that it takes connections.
    fn waits(&self) -> bool {
        self.ready_port.is_some() || self.ready_file.is_some() || self.ready_in_pid_file
    }
}

/// A service's own stop on Windows (D-066), where Unix sends its stop signal.
#[derive(Debug, Clone, PartialEq)]
pub enum StopCommand {
    /// A program that asks the service to stop, and its arguments.
    Program(PathBuf, Vec<OsString>),
    /// The service's own named event, its pid appended, which a program would set: nginx's
    /// `Global\ngx_quit_<pid>`, which `nginx -s quit` sets. A program started at the end of a
    /// session may never run, and nginx then waited out `STOP_TIMEOUT` (on the VM, 2026-12-18). The
    /// program runs if the event cannot be set.
    Event(&'static str, PathBuf, Vec<OsString>),
    /// A database's own shutdown (`db::Admin::shutdown`): `mysqladmin shutdown`, `pg_ctl stop`
    /// in fast mode, Valkey's `SHUTDOWN`, and MongoDB's `shutdown` command, since `mongod --shutdown` is
    /// Linux-only.
    Database { home: PathBuf, engine: crate::db::Engine, series: String, port: u16 },
}

struct Slot {
    spec: Spec,
    stop: AtomicBool,
    pid: AtomicU32,
    ready: AtomicBool,
    failed: AtomicBool,
    handle: Mutex<Option<JoinHandle<()>>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ProcState {
    Running(u32),
    Starting,
    Failed,
}

#[derive(Default)]
pub struct Supervisor {
    slots: Mutex<BTreeMap<String, Arc<Slot>>>,
    /// One reconcile or restart at a time. Services stop outside `slots`, so `state` and `signal`
    /// never wait for a slow stop (D-061: a database may take seconds to flush).
    changes: Mutex<()>,
}

impl Supervisor {
    pub fn new() -> Self {
        Self::default()
    }

    /// Make the running set match `wanted`: start new services, stop unwanted ones, and restart
    /// ones whose spec changed or that had failed (e.g. after a reinstall).
    pub fn reconcile(&self, wanted: &BTreeMap<String, Spec>) {
        let _changing = self.changes.lock().unwrap();
        let outdated: Vec<Arc<Slot>> = {
            let mut slots = self.slots.lock().unwrap();
            let names: Vec<String> = slots
                .iter()
                .filter(|(name, slot)| {
                    wanted.get(*name).is_none_or(|spec| *spec != slot.spec) || slot.failed.load(Ordering::SeqCst)
                })
                .map(|(name, _)| name.clone())
                .collect();
            names.iter().filter_map(|name| slots.remove(name)).collect()
        };
        stop_slots(outdated);
        let mut slots = self.slots.lock().unwrap();
        for (name, spec) in wanted {
            if !slots.contains_key(name) {
                slots.insert(name.clone(), spawn(name.clone(), spec.clone()));
            }
        }
    }

    /// Restart one service on its current spec (e.g. new binaries after a reinstall).
    pub fn restart(&self, name: &str) {
        self.restart_on(name, Spec::clone);
    }

    /// Restart one service on the spec that `next` makes of its current one, once it has stopped.
    pub fn restart_on(&self, name: &str, next: impl FnOnce(&Spec) -> Spec) {
        let _changing = self.changes.lock().unwrap();
        let Some(slot) = self.slots.lock().unwrap().remove(name) else { return };
        stop_slot(&slot);
        let spec = next(&slot.spec);
        self.slots.lock().unwrap().insert(name.to_string(), spawn(name.to_string(), spec));
    }

    /// Runs `put`, which puts new binaries for `name` in place, and restarts the service on them if
    /// it runs. Windows can neither replace nor rename a running program's file or a folder it runs
    /// from (D-066), so there the service stops first and starts again once `put` is done, whether
    /// it worked or not. On Unix it keeps running until `put` has worked.
    pub fn replace<T, E>(&self, name: &str, put: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
        self.replace_on(name, Spec::clone, put)
    }

    /// `replace`, for a `put` that also changes the service's spec: it starts again on the one that
    /// `next` makes once `put` is done.
    pub fn replace_on<T, E>(
        &self,
        name: &str,
        next: impl FnOnce(&Spec) -> Spec,
        put: impl FnOnce() -> Result<T, E>,
    ) -> Result<T, E> {
        let _changing = self.changes.lock().unwrap();
        let take = || {
            let slot = self.slots.lock().unwrap().remove(name);
            if let Some(slot) = &slot {
                stop_slot(slot);
            }
            slot
        };
        let stopped = if cfg!(windows) { take() } else { None };
        let result = put();
        let stopped = match stopped {
            None if result.is_ok() => take(),
            None => None,
            stopped => stopped,
        };
        if let Some(slot) = stopped {
            let spec = next(&slot.spec);
            self.slots.lock().unwrap().insert(name.to_string(), spawn(name.to_string(), spec));
        }
        result
    }

    /// Send a signal to a running service, e.g. SIGHUP for an nginx config reload.
    /// Returns false if it is not running.
    pub fn signal(&self, name: &str, sig: Signal) -> bool {
        let slots = self.slots.lock().unwrap();
        match slots.get(name).map(|s| s.pid.load(Ordering::SeqCst)) {
            Some(pid) if pid != 0 => {
                sys::signal(pid as i32, sig);
                true
            }
            _ => false,
        }
    }

    pub fn state(&self) -> BTreeMap<String, ProcState> {
        let slots = self.slots.lock().unwrap();
        slots
            .iter()
            .map(|(name, s)| {
                let ready = !s.spec.waits() || s.ready.load(Ordering::SeqCst);
                let state = if s.failed.load(Ordering::SeqCst) {
                    ProcState::Failed
                } else {
                    match s.pid.load(Ordering::SeqCst) {
                        0 => ProcState::Starting,
                        _ if !ready => ProcState::Starting,
                        pid => ProcState::Running(pid),
                    }
                };
                (name.clone(), state)
            })
            .collect()
    }

    /// Whether `name` has a process, ready or not. A web server that still starts may already
    /// have read its config and hold its ports, so a config change reloads it and its ports count
    /// as its own.
    pub fn spawned(&self, name: &str) -> bool {
        let slots = self.slots.lock().unwrap();
        slots.get(name).is_some_and(|s| !s.failed.load(Ordering::SeqCst) && s.pid.load(Ordering::SeqCst) != 0)
    }

    /// Every service, as the daemon stops: all at once, each with a line in the log for how long
    /// it took (`timing::stop_took`).
    pub fn stop_all(&self) {
        let _changing = self.changes.lock().unwrap();
        let slots = std::mem::take(&mut *self.slots.lock().unwrap());
        thread::scope(|scope| {
            for (name, slot) in &slots {
                scope.spawn(move || {
                    let since = Instant::now();
                    stop_slot(slot);
                    crate::timing::stop_took(&format!("{name} stopped"), since);
                });
            }
        });
    }
}

fn spawn(name: String, spec: Spec) -> Arc<Slot> {
    let slot = Arc::new(Slot {
        spec,
        stop: AtomicBool::new(false),
        pid: AtomicU32::new(0),
        ready: AtomicBool::new(false),
        failed: AtomicBool::new(false),
        handle: Mutex::new(None),
    });
    let s = Arc::clone(&slot);
    let handle = thread::spawn(move || watch(&name, &s));
    *slot.handle.lock().unwrap() = Some(handle);
    slot
}

fn watch(name: &str, slot: &Slot) {
    let mut crashes: Vec<Instant> = Vec::new();
    while !slot.stop.load(Ordering::SeqCst) {
        kill_orphan(&slot.spec);
        if let Some(file) = &slot.spec.ready_file {
            let _ = fs::remove_file(file);
        }
        if let Some(data) = &slot.spec.cut_off_saves {
            crate::valkey::remove_cut_off_saves(data);
        }
        let spawning = Instant::now();
        let mut child = match start(&slot.spec) {
            Ok(child) => child,
            Err(e) => {
                eprintln!("devid: {name} failed to start: {e}");
                slot.failed.store(true, Ordering::SeqCst);
                return;
            }
        };
        crate::timing::took(&format!("{name} spawned"), spawning);
        slot.pid.store(child.id(), Ordering::SeqCst);
        if slot.spec.write_pid {
            let _ = fs::write(&slot.spec.pid_file, child.id().to_string());
        }
        let status = match slot.spec.waits() {
            true => wait_ready(name, spawning, slot, &mut child),
            false => child.wait(),
        };
        slot.pid.store(0, Ordering::SeqCst);
        slot.ready.store(false, Ordering::SeqCst);
        if slot.stop.load(Ordering::SeqCst) {
            return;
        }

        eprintln!("devid: {name} exited unexpectedly ({status:?}); restarting");
        let now = Instant::now();
        crashes.retain(|t| now.duration_since(*t) < CRASH_WINDOW);
        crashes.push(now);
        if crashes.len() >= MAX_CRASHES {
            eprintln!("devid: {name} crashed {MAX_CRASHES} times in {CRASH_WINDOW:?}; giving up");
            slot.failed.store(true, Ordering::SeqCst);
            return;
        }
        thread::sleep(Duration::from_millis(500 * crashes.len() as u64));
    }
}

/// Mark the service ready once its port answers, its ready file exists and its pid file says ready
/// (each when the spec asks for it), unless it exits or is stopped first; then wait for it to exit.
fn wait_ready(name: &str, spawned: Instant, slot: &Slot, child: &mut Running) -> io::Result<ExitStatus> {
    let spec = &slot.spec;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if slot.stop.load(Ordering::SeqCst) && !spec.ready_greeting {
            break;
        }
        // The port last: each connection costs PostgreSQL a backend, which on Windows is a new
        // process with a console of its own. While it started up (19 s on the VM) a check of the
        // port every 100 ms left about 70 of them waiting at once (2026-12-18).
        if spec.ready_file.as_ref().is_none_or(|f| f.exists())
            && (!spec.ready_in_pid_file || fs::read_to_string(&spec.pid_file).is_ok_and(|t| says_ready(&t, child.id())))
            && spec.ready_port.is_none_or(|port| match (spec.ready_greeting, spec.ready_pong) {
                (true, _) => crate::ports::greets(port),
                (_, true) => crate::valkey::answers(port),
                _ => spec.ready_redirect.is_some_and(crate::ports::in_use) || crate::ports::in_use(port),
            })
        {
            slot.ready.store(true, Ordering::SeqCst);
            crate::timing::took(&format!("{name} ready"), spawned);
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    child.wait()
}

/// A started service: std's child, or on Windows one started with a restricted token.
enum Running {
    Child(Child),
    #[cfg(windows)]
    Restricted(sys::Process),
}

impl Running {
    fn id(&self) -> u32 {
        match self {
            Self::Child(child) => child.id(),
            #[cfg(windows)]
            Self::Restricted(process) => process.pid,
        }
    }

    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        match self {
            Self::Child(child) => child.try_wait(),
            #[cfg(windows)]
            Self::Restricted(process) => Ok(process.exit_code().map(exit_status)),
        }
    }

    fn wait(&mut self) -> io::Result<ExitStatus> {
        match self {
            Self::Child(child) => child.wait(),
            #[cfg(windows)]
            Self::Restricted(process) => Ok(exit_status(process.wait())),
        }
    }
}

#[cfg(windows)]
fn exit_status(code: u32) -> ExitStatus {
    std::os::windows::process::ExitStatusExt::from_raw(code)
}

fn start(spec: &Spec) -> io::Result<Running> {
    let log = match &spec.log {
        Some(log) => {
            if let Some(dir) = log.parent() {
                fs::create_dir_all(dir)?;
            }
            Some(fs::OpenOptions::new().create(true).append(true).open(log)?)
        }
        None => None,
    };
    #[cfg(windows)]
    {
        if spec.restricted {
            let output = match log {
                Some(file) => file,
                None => fs::OpenOptions::new().write(true).open("NUL")?,
            };
            return sys::start_restricted(&spec.program, &spec.args, &spec.env, &output).map(Running::Restricted);
        }
    }
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args).stdin(Stdio::null());
    for (key, value) in &spec.env {
        cmd.env(key, value);
    }
    if let Some(file) = log {
        cmd.stdout(file.try_clone()?).stderr(file);
    }
    sys::service_child(&mut cmd, spec.console);
    cmd.spawn().map(Running::Child)
}

/// The pid on a pid file's first line.
fn first_pid(text: &str) -> Option<i32> {
    text.lines().next()?.trim().parse().ok()
}

/// Whether PostgreSQL's postmaster.pid says that `pid` takes connections: its first line is the
/// postmaster's pid, and its eighth is `starting`, `ready`, `standby` or `stopping`.
fn says_ready(text: &str, pid: u32) -> bool {
    first_pid(text) == Some(pid as i32) && text.lines().nth(7).is_some_and(|s| s.trim() == "ready")
}

/// Whether `pid` runs `spec`'s program. On Linux and Windows the executable's path says so
/// (`sys::runs_program`); `ps -o comm=` on Linux is only the name, which DBngin's or the system's
/// server would share. On macOS `comm` is the whole path.
fn runs_program(pid: i32, spec: &Spec) -> bool {
    if let Some(runs) = sys::runs_program(pid, &spec.program) {
        return runs;
    }
    Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "comm="])
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(spec.comm))
}

/// Ask a service to stop: its stop signal, or on Windows its stop command (D-066), which runs on
/// its own so that a slow one never holds up the stop; with none, the service ends at once.
fn ask_to_stop(spec: &Spec, pid: i32) {
    if sys::SIGNALS {
        sys::signal(pid, spec.stop_signal);
        return;
    }
    match spec.stop_command.clone() {
        None => sys::signal(pid, sys::SIGKILL),
        Some(StopCommand::Event(prefix, program, args)) => {
            if sys::set_named_event(&format!("{prefix}{pid}")).is_err() {
                run_stop_program(program, args);
            }
        }
        Some(StopCommand::Program(program, args)) => run_stop_program(program, args),
        Some(StopCommand::Database { home, engine, series, port }) => {
            // Without a new process first: at a sign-out, mysqladmin and pg_ctl never reached
            // the databases before Windows ended them.
            if crate::db::Admin::signal_shutdown(engine, pid as u32).is_ok() {
                return;
            }
            thread::spawn(move || {
                let paths = crate::paths::Paths { home };
                if let Err(e) = crate::db::Admin::new(&paths, engine, &series, port).shutdown() {
                    eprintln!("devid: {engine:?}'s shutdown failed: {e}");
                }
            });
        }
    }
}

/// Runs a stop program, such as `nginx -s quit`, without waiting for it.
fn run_stop_program(program: PathBuf, args: Vec<OsString>) {
    let mut cmd = Command::new(&program);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    sys::service_child(&mut cmd, false);
    thread::spawn(move || match cmd.status() {
        Ok(status) if !status.success() => eprintln!("devid: {program:?}'s stop command ended with {status}"),
        Err(e) => eprintln!("devid: {program:?}'s stop command: {e}"),
        Ok(_) => {}
    });
}

/// A service left over from a daemon that died would hold its socket, port or data folder; stop it
/// first, by SIGKILL if it outlasts its stop timeout.
fn kill_orphan(spec: &Spec) {
    let Some(pid) = fs::read_to_string(&spec.pid_file).ok().and_then(|s| first_pid(&s)) else {
        return;
    };
    // A reused pid may name the daemon itself, whose program Windows' PHP pool shares (`php::spec`).
    if pid > 0 && pid != std::process::id() as i32 && sys::alive(pid) && runs_program(pid, spec) {
        if let Some(port) = spec.ready_port.filter(|_| spec.ready_greeting) {
            // It may still be starting. Not for long, though: it may also be on an earlier port.
            let deadline = Instant::now() + Duration::from_secs(5);
            while sys::alive(pid) && !crate::ports::greets(port) && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(100));
            }
        }
        ask_to_stop(spec, pid);
        let deadline = Instant::now() + spec.stop_timeout;
        while sys::alive(pid) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(50));
        }
        if sys::alive(pid) {
            eprintln!("devid: an earlier {} (pid {pid}) did not stop; killing it", spec.program.display());
            sys::signal(pid, sys::SIGKILL);
            let deadline = Instant::now() + Duration::from_secs(2);
            while sys::alive(pid) && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
    let _ = fs::remove_file(&spec.pid_file);
}

/// Stop several services at once (on daemon exit every service stops together, and a database's
/// flush does not hold up php-fpm).
fn stop_slots(slots: Vec<Arc<Slot>>) {
    let threads: Vec<_> = slots.into_iter().map(|slot| thread::spawn(move || stop_slot(&slot))).collect();
    for t in threads {
        let _ = t.join();
    }
}

/// Stop a service without ever hanging the daemon. Its stop signal lets it finish in-flight
/// requests, but php-fpm drops signals that arrive while it is still starting up, so repeat it
/// every second and fall back to SIGKILL after the spec's stop timeout. A stop command on Windows
/// repeats every 5 s, in case the service could not take it yet (a database still starting up).
/// MariaDB is asked only once it is ready (`Spec::ready_greeting`).
fn stop_slot(slot: &Slot) {
    let timeout = slot.spec.stop_timeout;
    let every = Duration::from_secs(if sys::SIGNALS { 1 } else { 5 });
    slot.stop.store(true, Ordering::SeqCst);
    let Some(handle) = slot.handle.lock().unwrap().take() else { return };
    let start = Instant::now();
    let mut last_quit: Option<Instant> = None;
    let name = slot.spec.program.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    while !handle.is_finished() {
        let pid = slot.pid.load(Ordering::SeqCst) as i32;
        if pid != 0 {
            if start.elapsed() >= timeout {
                eprintln!("devid: pid {pid} ignored its stop signal for {timeout:?}; killing it");
                sys::signal(pid, sys::SIGKILL);
            } else if last_quit.is_none_or(|t| t.elapsed() >= every)
                && (!slot.spec.ready_greeting || slot.ready.load(Ordering::SeqCst))
            {
                ask_to_stop(&slot.spec, pid);
                last_quit = Some(Instant::now());
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
    let _ = handle.join();
    if !sys::SIGNALS {
        // Windows: how each service ended when the daemon stopped (a sign-out has only 20 s).
        eprintln!("devid: {name} stopped in {:.2}s", start.elapsed().as_secs_f64());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    #[cfg(unix)]
    use std::{io::Read, os::fd::FromRawFd, sync::mpsc};

    /// A service that runs until it is stopped: the shell script `unix`, or on Windows `ping`, which
    /// prints its address and has no stop command, so a stop ends it at once.
    fn service(unix: &str) -> Spec {
        let (program, args): (PathBuf, Vec<OsString>) = match cfg!(windows) {
            true => ("ping".into(), ["-n", "30", "127.0.0.1"].map(OsString::from).to_vec()),
            false => ("/bin/sh".into(), vec!["-c".into(), unix.into()]),
        };
        Spec {
            program,
            args,
            env: Vec::new(),
            pid_file: PathBuf::new(),
            write_pid: false,
            comm: "sh",
            stop_signal: sys::SIGTERM,
            stop_command: None,
            stop_timeout: STOP_TIMEOUT,
            log: None,
            ready_port: None,
            ready_redirect: None,
            ready_file: None,
            ready_in_pid_file: false,
            ready_greeting: false,
            ready_pong: false,
            cut_off_saves: None,
            restricted: false,
            console: false,
        }
    }

    /// On CI's runner, whose processes are an administrator's: a restricted service is not one, as
    /// PostgreSQL needs, and any other service still is. `net session` needs an administrator.
    #[cfg(windows)]
    #[test]
    fn a_restricted_service_runs_without_an_administrators_rights() {
        if !sys::is_root() {
            eprintln!("skipped: only as an administrator");
            return;
        }
        let dir = temp_dir("restricted");
        let rights = |restricted: bool| {
            let log = dir.join(format!("{restricted}.log"));
            let spec = Spec {
                program: PathBuf::from(std::env::var_os("ComSpec").unwrap()),
                args: ["/d", "/s", "/c", "net session >nul 2>&1 && echo admin || echo user"]
                    .map(OsString::from)
                    .to_vec(),
                log: Some(log.clone()),
                restricted,
                ..service("")
            };
            let status = start(&spec).unwrap().wait().unwrap();
            assert!(status.success(), "{status:?}");
            fs::read_to_string(&log).unwrap().trim().to_string()
        };
        assert_eq!(rights(false), "admin");
        assert_eq!(rights(true), "user");
        let _ = fs::remove_dir_all(&dir);
    }

    fn wait_until(what: &str, mut cond: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !cond() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            thread::sleep(Duration::from_millis(20));
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("devid-supervisor-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A pipe that another thread has not yet marked close-on-exec must not stay open in a
    /// service. When it did, that thread's spawn() never returned, and php-fpm 8.4 ran for days
    /// while its slot still said "starting".
    #[cfg(unix)]
    #[test]
    fn a_service_keeps_none_of_the_daemons_fds() {
        let mut fds = [0; 2];
        // SAFETY: pipe(2) fills the array with two new fds, owned below.
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        // SAFETY: fds[0] is new and owned by nothing else.
        let mut read_end = unsafe { fs::File::from_raw_fd(fds[0]) };
        let mut spec = service("sleep 30");
        spec.program = "/bin/sleep".into();
        spec.args = vec!["30".into()];
        let mut child = start(&spec).unwrap();
        // SAFETY: fds[1] is ours and is not used again.
        unsafe { libc::close(fds[1]) };
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || tx.send(read_end.read_to_end(&mut Vec::new()).map_err(|e| e.to_string())));
        let eof = rx.recv_timeout(Duration::from_secs(5));
        sys::signal(child.id() as i32, sys::SIGKILL);
        let _ = child.wait();
        assert!(matches!(eof, Ok(Ok(0))), "the service kept the daemon's pipe open: {eof:?}");
    }

    /// New binaries go in place with the service stopped on Windows and running on Unix; either way
    /// it runs on them afterwards, and a failed install restarts it only on Windows, where it had
    /// stopped.
    #[test]
    fn a_service_restarts_on_the_binaries_put_in_place() {
        let sup = Supervisor::new();
        sup.reconcile(&BTreeMap::from([("web".to_string(), service("exec sleep 30"))]));
        let pid = || match sup.state().get("web") {
            Some(ProcState::Running(pid)) => Some(*pid),
            _ => None,
        };
        wait_until("running", || pid().is_some());
        let before = pid().unwrap();
        let during = sup.replace("web", || Ok::<_, ()>(sup.slots.lock().unwrap().contains_key("web")));
        assert_eq!(during, Ok(!cfg!(windows)), "stopped while the binaries change on Windows only");
        wait_until("running again", || pid().is_some_and(|p| p != before));

        let before = pid().unwrap();
        assert_eq!(sup.replace("web", || Err::<(), _>("bad archive")), Err("bad archive"));
        wait_until("running", || pid().is_some());
        assert_eq!(pid() != Some(before), cfg!(windows), "a failed install leaves it alone on Unix");
        assert_eq!(sup.replace("none", || Ok::<_, ()>(1)), Ok(1), "nothing to restart");
        assert!(!sup.state().contains_key("none"));
        sup.stop_all();
    }

    /// PHP's environment follows its extensions (`php::env`), so the spec it ran with is out of
    /// date once one came or went. Its next start takes the new one, and `reconcile` then finds
    /// nothing left to change.
    #[test]
    fn a_service_restarts_on_a_new_spec() {
        let sup = Supervisor::new();
        sup.reconcile(&BTreeMap::from([("php".to_string(), service("exec sleep 30"))]));
        let pid = || match sup.state().get("php") {
            Some(ProcState::Running(pid)) => Some(*pid),
            _ => None,
        };
        let with = |value: &str| Spec { env: vec![("EXT".into(), value.into())], ..service("exec sleep 30") };
        let env = || sup.slots.lock().unwrap()["php"].spec.env.clone();
        wait_until("running", || pid().is_some());

        let before = pid();
        sup.restart_on("php", |_| with("restart"));
        wait_until("running on the restart's spec", || pid().is_some_and(|p| Some(p) != before));
        assert_eq!(env(), with("restart").env);

        let before = pid();
        assert_eq!(sup.replace_on("php", |_| with("replace"), || Ok::<_, ()>(1)), Ok(1));
        wait_until("running on the replacement's spec", || pid().is_some_and(|p| Some(p) != before));
        assert_eq!(env(), with("replace").env);

        let before = pid();
        sup.reconcile(&BTreeMap::from([("php".to_string(), with("replace"))]));
        assert_eq!(pid(), before, "already on the wanted spec");
        sup.stop_all();
    }

    /// D-061: a database counts as starting until its port answers, and what it prints goes to its
    /// own log.
    #[test]
    fn ready_once_the_port_answers_and_output_goes_to_its_log() {
        let dir = temp_dir("ready");
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let mut spec = service("echo started; exec sleep 30");
        spec.ready_port = Some(port);
        spec.ready_file = Some(dir.join("db.sock"));
        spec.log = Some(dir.join("log/db.log"));
        fs::write(dir.join("db.sock"), "left by a crash").unwrap();
        let printed = if cfg!(windows) { "127.0.0.1" } else { "started" };
        let sup = Supervisor::new();
        sup.reconcile(&BTreeMap::from([("db".to_string(), spec)]));
        wait_until("the log", || fs::read_to_string(dir.join("log/db.log")).is_ok_and(|t| t.contains(printed)));
        assert_eq!(sup.state()["db"], ProcState::Starting, "no answer on the port yet");
        // The port answers (here the test listens, as the database would), but its socket is not
        // there yet: another program on the port does not count.
        let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
        thread::sleep(Duration::from_millis(300));
        assert_eq!(sup.state()["db"], ProcState::Starting, "the port alone is not enough");
        fs::write(dir.join("db.sock"), "").unwrap();
        wait_until("running", || matches!(sup.state()["db"], ProcState::Running(_)));
        sup.stop_all();
        drop(listener);
        assert!(sup.state().is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// The web server counts as starting until its HTTP port answers, or the port a redirect
    /// forwards to it (pf's 80 on macOS, where a direct connection to the target can hang); its
    /// process counts as spawned all along, so a config change reloads it meanwhile.
    #[test]
    fn a_web_server_is_ready_once_its_port_or_the_redirect_answers() {
        let free = || TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let (http, redirect) = (free(), free());
        let mut spec = service("exec sleep 30");
        spec.ready_port = Some(http);
        spec.ready_redirect = Some(redirect);
        let sup = Supervisor::new();
        sup.reconcile(&BTreeMap::from([("nginx".to_string(), spec)]));
        wait_until("spawned", || sup.spawned("nginx"));
        thread::sleep(Duration::from_millis(300));
        assert_eq!(sup.state()["nginx"], ProcState::Starting, "neither port answers yet");
        assert!(!sup.spawned("apache"), "not a service here");
        let listener = TcpListener::bind(("127.0.0.1", redirect)).unwrap();
        wait_until("running through the redirect", || matches!(sup.state()["nginx"], ProcState::Running(_)));
        sup.stop_all();
        drop(listener);
        assert!(!sup.spawned("nginx"));
    }

    /// PostgreSQL answers on its port while it still starts up and turns connections away; it
    /// counts as starting until its postmaster.pid names it and says `ready`.
    #[test]
    fn a_postgresql_server_counts_as_starting_until_its_pid_file_says_ready() {
        let dir = temp_dir("pg");
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut spec = service("exec sleep 30");
        spec.ready_port = Some(listener.local_addr().unwrap().port());
        spec.pid_file = dir.join("postmaster.pid");
        spec.ready_in_pid_file = true;
        let postmaster = |pid: &str, status: &str| {
            let text =
                format!("{pid}\n{}\n1700000000\n5432\n\n127.0.0.1\n  5432001    196608\n{status}\n", dir.display());
            fs::write(dir.join("postmaster.pid"), text).unwrap();
        };
        // Left by a crash: a pid no system gives out.
        postmaster("2147483646", "ready   ");
        let sup = Supervisor::new();
        sup.reconcile(&BTreeMap::from([("pg".to_string(), spec)]));
        let child = || sup.slots.lock().unwrap()["pg"].pid.load(Ordering::SeqCst);
        wait_until("the child's pid", || child() != 0);
        let pid = child().to_string();
        thread::sleep(Duration::from_millis(300));
        assert_eq!(sup.state()["pg"], ProcState::Starting, "another postmaster's pid file does not count");
        postmaster(&pid, "starting");
        thread::sleep(Duration::from_millis(300));
        assert_eq!(sup.state()["pg"], ProcState::Starting, "the port answers, but it still starts up");
        postmaster(&pid, "ready   ");
        wait_until("running", || matches!(sup.state()["pg"], ProcState::Running(_)));
        sup.stop_all();
        drop(listener);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// MariaDB listens on its port before it serves connections. It counts as starting until it
    /// greets one, and a stop that comes earlier waits for that before it asks.
    #[cfg(unix)]
    #[test]
    fn a_mariadb_server_is_ready_and_can_be_stopped_only_once_it_greets() {
        let dir = temp_dir("mariadb");
        let run = |name: &str, stop_early: bool| {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let asked = dir.join(name);
            let up = dir.join(format!("{name}-up"));
            let (told, ready) = (asked.display(), up.display());
            let mut spec =
                service(&format!("trap ': > \"{told}\"; exit 0' TERM; : > \"{ready}\"; while :; do sleep 0.05; done"));
            spec.ready_port = Some(listener.local_addr().unwrap().port());
            spec.ready_greeting = true;
            let sup = Arc::new(Supervisor::new());
            sup.reconcile(&BTreeMap::from([("mariadb".to_string(), spec)]));
            wait_until("its trap", || up.exists());
            thread::sleep(Duration::from_millis(300));
            assert_eq!(sup.state()["mariadb"], ProcState::Starting, "the port answers, but nobody serves it");
            let stopper = stop_early.then(|| {
                let sup = Arc::clone(&sup);
                thread::spawn(move || sup.stop_all())
            });
            thread::sleep(Duration::from_millis(300));
            assert!(!asked.exists(), "asked to stop before it could");
            // Now it serves: every connection gets a greeting.
            thread::spawn(move || {
                for conn in listener.incoming() {
                    let _ = io::Write::write_all(&mut conn.unwrap(), b"S");
                }
            });
            match stopper {
                Some(stopper) => stopper.join().unwrap(),
                None => {
                    wait_until("running", || matches!(sup.state()["mariadb"], ProcState::Running(_)));
                    sup.stop_all();
                }
            }
            assert!(asked.exists(), "it stopped on its stop signal");
        };
        run("late", false);
        run("early", true);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// D-073: Valkey accepts connections while it still reads its data, so it is running only once it
    /// answers a command; the files of a save that a kill cut off are gone before it starts.
    #[test]
    fn a_valkey_server_counts_as_starting_until_it_answers() {
        let dir = temp_dir("valkey");
        for name in ["temp-4242.rdb", "dump.rdb"] {
            fs::write(dir.join(name), "x").unwrap();
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut spec = service("exec sleep 30");
        spec.ready_port = Some(listener.local_addr().unwrap().port());
        spec.ready_pong = true;
        spec.cut_off_saves = Some(dir.clone());
        let loaded = Arc::new(AtomicBool::new(false));
        let told = Arc::clone(&loaded);
        thread::spawn(move || {
            for conn in listener.incoming() {
                let mut conn = conn.unwrap();
                let _ = io::Read::read(&mut conn, &mut [0; 64]);
                let answer: &[u8] = match told.load(Ordering::SeqCst) {
                    true => b"+PONG\r\n",
                    false => b"-LOADING Valkey is loading the dataset in memory\r\n",
                };
                let _ = io::Write::write_all(&mut conn, answer);
            }
        });
        let sup = Supervisor::new();
        sup.reconcile(&BTreeMap::from([("valkey".to_string(), spec)]));
        thread::sleep(Duration::from_millis(400));
        assert_eq!(sup.state()["valkey"], ProcState::Starting, "it still reads its data");
        assert!(!dir.join("temp-4242.rdb").exists() && dir.join("dump.rdb").exists());
        loaded.store(true, Ordering::SeqCst);
        wait_until("running", || matches!(sup.state()["valkey"], ProcState::Running(_)));
        sup.stop_all();
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A service that ignores how it is asked to stop is killed after its own stop timeout, and
    /// `state` answers while it stops. On Windows its stop command runs first.
    #[test]
    fn a_stop_ends_in_a_kill_after_the_specs_timeout_without_blocking_state() {
        let dir = temp_dir("stubborn");
        let deaf = dir.join("deaf");
        let mut spec = service(&format!("trap '' TERM; : > '{}'; while :; do sleep 0.1; done", deaf.display()));
        spec.stop_timeout = Duration::from_millis(1500);
        // ping ignores it, as the script ignores SIGTERM.
        let asked = dir.join("asked");
        let cmd = std::env::var_os("ComSpec").map_or_else(|| PathBuf::from("cmd.exe"), PathBuf::from);
        spec.stop_command =
            Some(StopCommand::Program(cmd, vec!["/d".into(), "/c".into(), "mkdir".into(), asked.clone().into()]));
        let sup = Arc::new(Supervisor::new());
        sup.reconcile(&BTreeMap::from([("stubborn".to_string(), spec)]));
        wait_until("running", || matches!(sup.state().get("stubborn"), Some(ProcState::Running(_))));
        wait_until("it to ignore SIGTERM", || cfg!(windows) || deaf.exists());
        let stopping = Arc::clone(&sup);
        let started = Instant::now();
        let stopper = thread::spawn(move || stopping.stop_all());
        thread::sleep(Duration::from_millis(300));
        let at = Instant::now();
        let _ = sup.state();
        assert!(at.elapsed() < Duration::from_millis(200), "state waited for the stop");
        stopper.join().unwrap();
        let took = started.elapsed();
        assert!(took >= Duration::from_millis(1400) && took < Duration::from_secs(5), "{took:?}");
        assert_eq!(asked.is_dir(), cfg!(windows), "the stop command runs on Windows only");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_orphan_check_reads_the_first_line() {
        assert_eq!(first_pid("4242\n/data\n1700000000\n"), Some(4242), "PostgreSQL's postmaster.pid");
        assert_eq!(first_pid(" 17 \n"), Some(17));
        assert_eq!(first_pid("not a pid"), None);
    }

    #[test]
    fn the_orphan_check_reads_the_program() {
        let (program, other, args) = match cfg!(windows) {
            true => {
                let system32 = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
                // Named without `.exe`, as Devid names the programs it runs.
                (system32.join("ping"), system32.join("cmd"), vec!["-n", "5", "127.0.0.1"])
            }
            false => (PathBuf::from("/bin/sleep"), PathBuf::from("/bin/cat"), vec!["5"]),
        };
        let mut child = Command::new(&program).args(args).stdout(Stdio::null()).spawn().unwrap();
        let mut spec = service("");
        spec.program = program;
        spec.comm = "sleep";
        assert!(runs_program(child.id() as i32, &spec), "our own child");
        spec.program = other;
        spec.comm = "/bin/cat";
        assert!(!runs_program(child.id() as i32, &spec), "another program's path");
        let _ = child.kill();
        let _ = child.wait();
    }

    /// The eighth line of postmaster.pid, with an empty fifth when PostgreSQL has no socket.
    #[test]
    fn postgresql_says_ready_on_the_eighth_line_of_its_pid_file() {
        let pg = |status: &str| format!("4242\n/data\n1700000000\n5433\n\n127.0.0.1\n  5433001    196608\n{status}\n");
        assert!(says_ready(&pg("ready   "), 4242));
        assert!(!says_ready(&pg("starting"), 4242), "still starting");
        assert!(!says_ready(&pg("stopping"), 4242));
        assert!(!says_ready(&pg("ready   "), 4343), "another postmaster's file");
        assert!(!says_ready("4242\n/data\n1700000000\n5433\n", 4242), "no state yet");
    }
}
