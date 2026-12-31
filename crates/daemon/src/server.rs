//! The daemon process: a blocking unix socket server, one thread per connection.

use crate::{
    ca,
    commands::{self, Commands},
    config::{App, AppCommand, Config},
    db::{self, Engine},
    dns, install, logs, mail, newproject, nginx, node,
    ondemand::{self, OnDemand},
    paths::Paths,
    php, phpext, ports,
    protocol::Request,
    releases,
    sites::{self, Mode, Site},
    supervisor::{ProcState, Spec, Supervisor},
    sys::{self, Listener, Stream},
    timing, valkey, valkey_view, webserver,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, SystemTime},
};

mod nodes;

struct State {
    /// "listening on …" or the bind error, shown by `devid status`.
    dns: String,
    paths: Paths,
    config: Mutex<Config>,
    supervisor: Supervisor,
    started: Instant,
    stopping: AtomicBool,
    /// Services the owner stopped on purpose; `apply` leaves them stopped. Not persisted: a
    /// daemon restart (e.g. login) brings everything back, unless `autostart` is off (D-031).
    paused: Mutex<BTreeSet<String>>,
    /// The last update check (D-028): when, a newer devid, and the changes `update` would make.
    updates: Mutex<Value>,
    /// One update check or update at a time: they share the downloaded manifest.
    update_lock: Mutex<()>,
    /// The running catalog install, for `PhpExtProgress`; one at a time.
    ext_job: Mutex<Option<ExtJob>>,
    /// The last `update` that installed, for `UpdateProgress`: running, or how it ended.
    update_job: Mutex<Option<UpdateJob>>,
    /// Local ports (D-037) in the web server's last applied config: while a Devid web server runs,
    /// those are its own, not taken by another program.
    own_ports: Mutex<BTreeSet<u16>>,
    /// Sites whose local port another program holds: site name -> that program ("php (pid 38571)").
    busy_ports: Mutex<BTreeMap<String, String>>,
    /// The owner's commands (D-036) started from Devid.
    commands: Arc<Commands>,
    /// D-054: wake-ups and the idle check of on-demand commands.
    on_demand: OnDemand,
    /// The last check that port 80 reaches the web server (D-047): when, and the answer.
    redirect_check: Mutex<Option<(Instant, bool)>>,
    /// Mailpit's archive while the first `mail on` downloads it, and its size (D-049), for the
    /// app's progress bar.
    mail_download: Mutex<Option<(PathBuf, u64)>>,
    /// D-061: the database archive being downloaded (engine, archive, size), for progress.
    db_download: Mutex<Option<(String, PathBuf, u64)>>,
    /// D-072: the same for Node.js, Bun, pnpm or Corepack.
    node_download: Mutex<Option<(String, PathBuf, u64)>>,
    /// D-063: the running (or the last) `devid new`, for `NewProjectProgress`; one at a time.
    new_job: Mutex<Option<newproject::Job>>,
}

/// Progress of a `PhpExtInstall`. Downloads count for 0–90 % by bytes (the archive's size on disk
/// while it arrives), then each finished extension and the final restart share the last 10 %.
struct ExtJob {
    version: String,
    total: usize,
    index: usize,
    name: String,
    phase: &'static str,
    done_bytes: u64,
    total_bytes: u64,
    current: Option<(std::path::PathBuf, u64)>,
    finished: usize,
}

/// The bytes of the archive being downloaded: its size on disk while it arrives, all of it after.
fn arrived(current: &Option<(std::path::PathBuf, u64)>, downloading: bool) -> u64 {
    match current {
        Some((path, size)) if downloading => std::fs::metadata(path).map_or(0, |m| m.len()).min(*size),
        Some((_, size)) => *size,
        None => 0,
    }
}

/// Downloads count for 0–90 % by bytes, then the finished steps share the last 10 %, out of
/// `steps + 1`, so the end is never shown before the reply.
fn job_percent(done_bytes: u64, current: u64, total_bytes: u64, finished: usize, steps: usize) -> u64 {
    let bytes = (90 * (done_bytes + current)).checked_div(total_bytes).unwrap_or(0);
    (bytes + 10 * finished as u64 / (steps as u64 + 1)).min(99)
}

impl ExtJob {
    fn percent(&self) -> u64 {
        let current = arrived(&self.current, self.phase == "downloading");
        job_percent(self.done_bytes, current, self.total_bytes, self.finished, self.total)
    }

    fn json(&self) -> Value {
        json!({"version": self.version, "index": self.index, "total": self.total, "name": self.name,
               "phase": self.phase, "percent": self.percent()})
    }
}

/// Progress of an `update` that installs: what it found, in the order it installs them (`items`,
/// each with its download `size`), the one it is on and its phase, counted like `ExtJob`. It stays
/// after the update ends, as `done` or `failed` with the error, until the next one starts.
struct UpdateJob {
    items: Vec<Value>,
    index: usize,
    phase: &'static str,
    current: Option<(std::path::PathBuf, u64)>,
    done_bytes: u64,
    total_bytes: u64,
    finished: usize,
    state: &'static str,
    error: Option<String>,
}

impl UpdateJob {
    fn json(&self) -> Value {
        let downloading = self.phase == "downloading" && self.state == "running";
        let got = arrived(&self.current, downloading);
        let size = self.current.as_ref().map_or(0, |c| c.1);
        // A complete archive is being checked (sha256) and unpacked.
        let phase = if downloading && size > 0 && got >= size { "checking" } else { self.phase };
        let percent = match self.state {
            "done" => 100,
            _ => job_percent(self.done_bytes, got, self.total_bytes, self.finished, self.items.len()),
        };
        json!({"state": self.state, "error": self.error, "items": self.items, "index": self.index, "phase": phase,
               "got": got, "size": size, "done_bytes": self.done_bytes, "total_bytes": self.total_bytes,
               "percent": percent})
    }
}

fn php_service(version: &str) -> String {
    format!("php-{version}")
}

impl State {
    /// Every service Devid would run now: php-fpm for the default and site versions (if installed)
    /// and the active web server (if installed). Stop/start accept only these names.
    fn services(&self) -> BTreeSet<String> {
        let config = self.config.lock().unwrap();
        let installed = php::installed(&self.paths);
        let mut out: BTreeSet<String> = sites::resolve(&config)
            .iter()
            .filter(|s| s.mode == Mode::Php)
            .map(|s| s.php.clone())
            .chain([config.default_php.clone()])
            .filter(|v| installed.contains(v))
            .map(|v| php_service(&v))
            .collect();
        if webserver::installed(&self.paths, &config.server) {
            out.insert(config.server.clone());
        }
        if config.mail.enabled && mail::installed(&self.paths) {
            out.insert(mail::SERVICE.into());
        }
        for (engine, d) in databases(&config) {
            if d.enabled && db::installed(&self.paths, engine, &d.series) {
                out.insert(engine.service().into());
            }
        }
        out
    }

    /// Restart PHP `version` on a spec made now. Its environment names what its extensions need
    /// (`php::env`: the folders of their DLLs, ldap's certificates), so with the spec it ran with, one
    /// that just came would not work in the sites until something else changed.
    fn restart_php(&self, version: &str) {
        self.supervisor.restart_on(&php_service(version), |_| php::spec(&self.paths, version));
    }

    /// Bring every service in line with `config`: php-fpm for the default version and every
    /// version a site uses (if installed), and nginx with a freshly rendered config.
    /// Fails without changing anything if nginx rejects the new config.
    fn apply(&self, config: &Config) -> Result<(), String> {
        let mut sites = sites::resolve(config);
        let stage = Instant::now();
        // D-037: a local port another program listens on is left out of the web server's config,
        // so it can never stop the web server and every other site with it. Ports the running server
        // already holds are its own.
        let states = self.supervisor.state();
        let serving = webserver::SERVERS.iter().any(|s| self.supervisor.spawned(s));
        let own = if serving { self.own_ports.lock().unwrap().clone() } else { BTreeSet::new() };
        let mut busy = BTreeMap::new();
        for site in &mut sites {
            if let Some(p) = site.port
                && !own.contains(&p)
                && ports::in_use(p)
            {
                busy.insert(site.name.clone(), ports::holder(p).unwrap_or_else(|| "another program".into()));
                site.port = None;
            }
        }
        timing::took("sites and their ports", stage);
        let installed = php::installed(&self.paths);
        // Static and proxy sites need no php-fpm (D-035).
        let versions: BTreeSet<&str> = sites
            .iter()
            .filter(|s| s.mode == Mode::Php)
            .map(|s| s.php.as_str())
            .chain([config.default_php.as_str()])
            .collect();
        let mut wanted: BTreeMap<String, Spec> = versions
            .into_iter()
            .filter(|v| installed.iter().any(|i| i == v))
            .map(|v| (php_service(v), php::spec(&self.paths, v)))
            .collect();

        // Every site gets a certificate from the Devid CA (issued once, renewed before expiry, and
        // reissued once with its subdomains, D-065). A web server only reads it at a reload.
        let stage = Instant::now();
        let mut reissued = false;
        for site in &sites {
            reissued |= ca::ensure_site_cert(&self.paths, &site.host)
                .map_err(|e| format!("certificate for {}: {e}", site.host))?;
        }
        timing::took("site certificates", stage);

        // Only the active server is wanted, so switching servers stops the old one (D-005).
        let server = config.server.as_str();
        let mut reload = None;
        if webserver::installed(&self.paths, server) {
            let stage = Instant::now();
            let changed = webserver::write_config(&self.paths, server, config, &sites).map_err(|e| e.to_string())?;
            timing::took(&format!("{server}'s config, checked"), stage);
            // Reload only a server that already runs, ready or not; a fresh one reads the new
            // config anyway.
            if (changed || reissued) && self.supervisor.spawned(server) {
                reload = Some(webserver::reload(&self.paths, server));
            }
            let redirected = webserver::standard_ports(config, &self.paths);
            wanted.insert(server.into(), webserver::spec(&self.paths, server, config.http_port, redirected));
        }
        // Mail (D-049): Mailpit while it is on, and PHP's mail() into it.
        let mail_on = config.mail.enabled && mail::installed(&self.paths);
        let ini_changed = mail::sync_php(&self.paths, (mail_on && config.mail.php_mail).then_some(config.mail.port))
            .map_err(|e| format!("PHP's mail() setting: {e}"))?;
        if mail_on {
            fs::create_dir_all(mail::data(&self.paths)).map_err(|e| e.to_string())?;
            wanted.insert(mail::SERVICE.into(), mail::spec(&self.paths, &config.mail));
        }
        // D-061: the databases that are on, installed, set up and given a port.
        for (engine, d) in databases(config) {
            if d.enabled
                && d.port != 0
                && db::installed(&self.paths, engine, &d.series)
                && db::initialized(&self.paths, engine, &d.series)
            {
                db::prepare(&self.paths, engine, &d).map_err(|e| format!("{}: {e}", engine.label()))?;
                wanted.insert(engine.service().into(), db::spec(&self.paths, engine, &d.series, d.port));
            }
        }
        {
            let paused = self.paused.lock().unwrap();
            wanted.retain(|name, _| !paused.contains(name));
        }
        let stage = Instant::now();
        self.supervisor.reconcile(&wanted);
        timing::took("reconcile", stage);
        // php-fpm reads conf.d only when it starts, so one that already ran restarts.
        for name in ini_changed.iter().map(|v| php_service(v)) {
            if wanted.contains_key(&name) && matches!(states.get(&name), Some(ProcState::Running(_))) {
                self.supervisor.restart(&name);
            }
        }
        // A just-started php-fpm needs a moment to create its socket, and Windows' PHP pool its
        // port; reloading nginx or replying before that gives the first request a 502.
        let stage = Instant::now();
        let deadline = stage + std::time::Duration::from_secs(5);
        for name in wanted.keys().filter_map(|n| n.strip_prefix("php-")) {
            let sock = php::socket(&self.paths, name);
            while !sock.exists() && Instant::now() < deadline {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
        timing::took("PHP's socket or port", stage);
        match reload {
            Some(webserver::Reload::Signal(sig)) => {
                self.supervisor.signal(server, sig);
            }
            Some(webserver::Reload::Restart) => self.supervisor.restart(server),
            Some(webserver::Reload::Command(program, args)) => {
                if let Err(e) = webserver::run_reload(&program, &args) {
                    eprintln!("devid: {server} did not reload: {e}");
                }
            }
            None => {}
        }
        *self.own_ports.lock().unwrap() = sites.iter().filter_map(|s| s.port).collect();
        *self.busy_ports.lock().unwrap() = busy;
        Ok(())
    }

    /// Change the config, apply it, and save it only if applying worked.
    fn mutate(&self, change: impl FnOnce(&mut Config, &[Site]) -> Result<Value, String>) -> Result<Value, String> {
        let mut current = self.config.lock().unwrap();
        let mut next = current.clone();
        let reply = change(&mut next, &sites::resolve(&current))?;
        log_moved(sites::spread_ports(&current, &mut next, ports::in_use));
        // D-054: a site that stopped being a proxy site, or lost its on-demand command, is no
        // longer on demand. One whose folder is away stays so.
        for site in sites::drop_stale_on_demand(&mut next) {
            eprintln!("devid: {site} is no longer on demand: it is not a proxy site, or its command is gone");
        }
        if let Err(e) = self.apply(&next) {
            // Put services back in line with the config that stays in force.
            let _ = self.apply(&current);
            return Err(e);
        }
        next.save(&self.paths.config()).map_err(|e| e.to_string())?;
        *current = next;
        Ok(reply)
    }
}

/// The sites with on-demand on (D-054); nginx, Caddy and Apache all wake them.
fn on_demand_sites(config: &Config) -> Vec<Site> {
    sites::resolve(config).into_iter().filter(|s| s.on_demand.is_some()).collect()
}

/// D-054: once a site is on demand, listen for wake-ups; while an on-demand command runs, check
/// for idle ones. Called when the daemon starts and after anything that can turn either on. A site
/// whose folder is away counts too: nothing calls this when the folder comes back.
fn sync_on_demand(state: &Arc<State>) {
    let config = state.config.lock().unwrap().clone();
    if !config.apps.values().any(|a| a.on_demand.is_some()) {
        return;
    }
    listen_wake(state);
    if on_demand_running(state, &on_demand_sites(&config)) {
        watch_idle(state);
    }
}

fn on_demand_running(state: &State, sites: &[Site]) -> bool {
    sites.iter().any(|s| s.on_demand.as_ref().is_some_and(|c| state.commands.running_group(&s.name, c).is_some()))
}

/// Serves the CA's CRL on 127.0.0.1 (`ca::crl_port`), which each Windows leaf names (D-066):
/// Windows' revocation check fetches it before it trusts a site, and keeps it for a week. One thread
/// waits in `accept` and answers each request in turn.
#[cfg(windows)]
fn listen_crl(paths: &Paths) {
    let listener = match std::net::TcpListener::bind(("127.0.0.1", ca::crl_port())) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("devid: could not serve the CRL on 127.0.0.1:{}: {e}; curl.exe may refuse sites", ca::crl_port());
            return;
        }
    };
    let paths = paths.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(ondemand::READ_TIMEOUT));
            ca::serve_crl(stream, &paths);
        }
    });
}

/// Bind the wake endpoint and serve it, once; it stays until the daemon stops. A thread blocked in
/// `accept` costs nothing while no request needs it. On Unix it is `run/wake.sock`. On Windows it is
/// a port on 127.0.0.1 (`ondemand::wake_port`, D-066), whose address goes in that file instead, as
/// the sign that it listens.
fn listen_wake(state: &Arc<State>) {
    let mut listening = state.on_demand.listening.lock().unwrap();
    if *listening {
        return;
    }
    let path = state.paths.wake_socket();
    // A crashed daemon's socket; the main socket already proved no other daemon runs.
    let _ = fs::remove_file(&path);
    #[cfg(unix)]
    let (bound, place) = (
        Listener::bind(&path).inspect(|_| {
            // Only the owner (and the web server, which runs as the owner) may wake a site.
            let _ = sys::set_mode(&path, 0o600);
        }),
        path.display().to_string(),
    );
    #[cfg(windows)]
    let (bound, place) = {
        let place = format!("127.0.0.1:{}", ondemand::wake_port());
        let bound =
            std::net::TcpListener::bind(place.as_str()).and_then(|l| fs::write(&path, format!("{place}\n")).map(|_| l));
        (bound, place)
    };
    let listener = match bound {
        Ok(l) => l,
        Err(e) => {
            eprintln!("devid: could not listen on {place}: {e}; on-demand sites cannot wake");
            return;
        }
    };
    *listening = true;
    let state = Arc::clone(state);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            match stream {
                Ok(stream) => {
                    let state = Arc::clone(&state);
                    std::thread::spawn(move || {
                        let _ = stream.set_read_timeout(Some(ondemand::READ_TIMEOUT));
                        serve_wake(stream, &state)
                    });
                }
                Err(e) => eprintln!("devid: wake accept failed: {e}"),
            }
        }
    });
}

/// One wake request from the web server: start the site's on-demand command and answer when its
/// dev server accepts (see `ondemand::wake`).
fn serve_wake(mut stream: impl Read + Write, state: &Arc<State>) {
    let Ok(Some(req)) = ondemand::read_request(&mut stream) else { return };
    let config = state.config.lock().unwrap().clone();
    let found = on_demand_sites(&config).into_iter().find(|s| s.name == req.site).and_then(|s| {
        let name = s.on_demand.clone()?;
        let command = config.apps.get(&s.name)?.commands.iter().find(|c| c.name == name)?.clone();
        Some((s, command))
    });
    let reply = match found {
        Some((site, command)) => {
            ondemand::wake(&state.on_demand, &state.commands, &state.paths, &site, &command, &req, || watch_idle(state))
        }
        None => ondemand::Reply::not_on_demand(&req.site),
    };
    let _ = stream.write_all(&reply.bytes(req.head));
}

/// Run the idle check every `ondemand::IDLE_CHECK` while an on-demand command runs; the thread
/// ends when none does, so a daemon without one has no timer.
fn watch_idle(state: &Arc<State>) {
    let mut watching = state.on_demand.watching.lock().unwrap();
    if *watching {
        return;
    }
    *watching = true;
    let state = Arc::clone(state);
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(ondemand::IDLE_CHECK);
            let config = state.config.lock().unwrap().clone();
            let sites = on_demand_sites(&config);
            if ondemand::tick(&state.on_demand, &state.commands, &state.paths, &sites, SystemTime::now()) {
                continue;
            }
            let mut watching = state.on_demand.watching.lock().unwrap();
            // A wake-up may have started one since the check; it calls watch_idle after the
            // start, which waits for this lock.
            if !on_demand_running(&state, &sites) {
                *watching = false;
                return;
            }
        }
    });
}

/// D-054: a site's on-demand state for `sites`: null, or {command, idle_stop, state, idle_for}.
/// `state` is sleeping, starting, running or failed (it exited by itself; the next request starts
/// it again).
fn on_demand_state(state: &State, site: &Site) -> Value {
    let Some(command) = &site.on_demand else { return Value::Null };
    let run = state.commands.state(&site.name, command);
    let mut idle_for = Value::Null;
    let now = match run["state"].as_str() {
        Some("running") => {
            let since = run["since"].as_u64().unwrap_or(0);
            let last = state.on_demand.last_use(&state.paths, &site.name, since);
            idle_for = SystemTime::now().duration_since(last).unwrap_or_default().as_secs().into();
            if ondemand::answers(&state.paths, site) { "running" } else { "starting" }
        }
        Some("exited") => "failed",
        _ => "sleeping",
    };
    json!({"command": command, "idle_stop": site.idle_stop, "state": now, "idle_for": idle_for})
}

/// D-042: say in the daemon's log which new sites got their own dev server port.
fn log_moved(moved: Vec<(String, u16)>) {
    for (site, port) in moved {
        eprintln!("devid: {site} forwards to port {port}, because another site uses its type's default port");
    }
}

/// Wait for a stop signal, then stop the daemon the same way a `stop` request does.
fn spawn_signal_thread(state: Arc<State>) {
    std::thread::spawn(move || {
        if let Some(sig) = sys::wait_stop_signal() {
            crate::timing::stop_begins();
            eprintln!("devid: received signal {sig}; stopping");
            state.stopping.store(true, Ordering::SeqCst);
            let _ = Stream::connect(state.paths.socket());
        }
    });
}

/// Run the daemon until a `stop` request or a stop signal arrives.
pub fn run(paths: Paths) -> io::Result<()> {
    // On Windows a daemon started without a console (the logon task, the app) prints to its log.
    let _ = sys::print_to_log_without_console(&paths.log_dir().join("daemon.log"));
    timing::begin();
    // Before any other thread exists, so that only the signal thread gets them.
    sys::block_stop_signals();
    if let Err(e) = sys::contain_children() {
        eprintln!("devid: services may outlive the daemon: {e}");
    }
    let stage = Instant::now();
    let mut config = Config::load_or_create(&paths.config())?;
    // D-042: projects added while the daemon was stopped.
    let moved = sites::spread_ports(&config.clone(), &mut config, ports::in_use);
    if !moved.is_empty() {
        config.save(&paths.config())?;
        log_moved(moved);
    }
    timing::took("config and ports", stage);
    let stage = Instant::now();
    fs::create_dir_all(paths.run_dir())?;
    let listener = bind(&paths)?;
    db::remove_run_files(&paths);
    ondemand::forget_boots(&paths);
    timing::took("socket", stage);
    let stage = Instant::now();
    if ca::ensure_ca(&paths, &config.tld)? {
        eprintln!("devid: created the Devid CA at {}", ca::ca_cert(&paths).display());
    }
    ca::write_cacert(&paths)?;
    timing::took("CA", stage);

    let stage = Instant::now();
    let dns = match dns::spawn(config.dns_port, config.tld.clone()) {
        Ok(()) => format!("listening on 127.0.0.1:{}", config.dns_port),
        Err(e) => {
            eprintln!("devid: DNS on 127.0.0.1:{} failed: {e}", config.dns_port);
            format!("failed: {e}")
        }
    };
    timing::took("DNS", stage);
    #[cfg(windows)]
    {
        let stage = Instant::now();
        listen_crl(&paths);
        timing::took("CRL", stage);
    }
    let commands = Arc::new(Commands::new(paths.clone()));
    let state = Arc::new(State {
        dns,
        supervisor: Supervisor::new(),
        paths,
        config: Mutex::new(config.clone()),
        started: Instant::now(),
        stopping: AtomicBool::new(false),
        paused: Mutex::new(BTreeSet::new()),
        ext_job: Mutex::new(None),
        update_job: Mutex::new(None),
        new_job: Mutex::new(None),
        updates: Mutex::new(Value::Null),
        update_lock: Mutex::new(()),
        own_ports: Mutex::new(BTreeSet::new()),
        busy_ports: Mutex::new(BTreeMap::new()),
        commands,
        on_demand: OnDemand::default(),
        redirect_check: Mutex::new(None),
        mail_download: Mutex::new(None),
        db_download: Mutex::new(None),
        node_download: Mutex::new(None),
    });
    // D-036: commands a crashed daemon left running are stopped. Found before any request can
    // start a new one; stopped in the background, as that may take 10 s.
    let leftovers = state.commands.leftovers();
    if !leftovers.is_empty() {
        eprintln!("devid: stopping {} command(s) a previous daemon left running", leftovers.len());
        std::thread::spawn(move || commands::stop_groups(&leftovers));
    }
    spawn_signal_thread(Arc::clone(&state));
    spawn_update_checks(Arc::clone(&state));
    if !config.autostart {
        // D-031: nginx and php-fpm wait for `start all`; the daemon and DNS run as usual.
        *state.paused.lock().unwrap() = state.services();
    }
    let stage = Instant::now();
    if let Err(e) = state.apply(&config) {
        // Keep the daemon reachable so `devid status` can show the problem.
        eprintln!("devid: {e}");
    }
    timing::took("services", stage);
    // D-040: the commands a Devid-made restart (an update) interrupted run again; off the main
    // thread, since reading the login shell's environment can take a few seconds.
    let resuming = Arc::clone(&state);
    std::thread::spawn(move || resume_commands(&resuming));
    // D-054: sites on demand can wake from now on.
    sync_on_demand(&state);
    timing::mark("the daemon answers");

    for stream in listener.incoming() {
        if state.stopping.load(Ordering::SeqCst) {
            break;
        }
        match stream {
            Ok(stream) => {
                let state = Arc::clone(&state);
                std::thread::spawn(move || {
                    if let Err(e) = handle(stream, &state) {
                        eprintln!("devid: connection error: {e}");
                    }
                });
            }
            Err(e) => eprintln!("devid: accept failed: {e}"),
        }
    }
    timing::stop_begins();
    timing::stop_mark("the daemon no longer answers");
    // Together: a command may take seconds to end on Unix, and the databases need the time too.
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let since = Instant::now();
            state.commands.stop_all();
            timing::stop_took("site commands stopped", since);
        });
        state.supervisor.stop_all();
    });
    let _ = fs::remove_file(state.paths.socket());
    let _ = fs::remove_file(state.paths.wake_socket());
    timing::stop_mark("stopped");
    sys::stopped();
    Ok(())
}

/// Bind the socket, refusing to start twice and cleaning up a stale socket file.
fn bind(paths: &Paths) -> io::Result<Listener> {
    let sock = paths.socket();
    // macOS limits unix socket paths to 104 bytes (sun_path); say so instead of "SUN_LEN". Windows'
    // pipe takes its name from a hash of the path.
    if cfg!(unix) && sock.as_os_str().len() >= 104 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("socket path {} is too long for a unix socket; use a shorter DEVID_HOME", sock.display()),
        ));
    }
    if sock.exists() {
        if Stream::connect(&sock).is_ok() {
            return Err(io::Error::new(io::ErrorKind::AddrInUse, "devid daemon is already running"));
        }
        fs::remove_file(&sock)?;
    }
    let listener = Listener::bind(&sock)?;
    // Only the owner may talk to the daemon.
    sys::set_mode(&sock, 0o600)?;
    Ok(listener)
}

fn handle(stream: Stream, state: &Arc<State>) -> io::Result<()> {
    let mut writer = stream.try_clone()?;
    for line in BufReader::new(stream).lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Request>(&line) {
            Ok(req) => dispatch(req, state).unwrap_or_else(|e| json!({"ok": false, "error": e})),
            Err(e) => json!({"ok": false, "error": format!("bad request: {e}")}),
        };
        serde_json::to_writer(&mut writer, &reply)?;
        writer.write_all(b"\n")?;
        if state.stopping.load(Ordering::SeqCst) {
            // Reply sent; now wake the accept loop so it sees the flag and shuts down.
            let _ = Stream::connect(state.paths.socket());
            break;
        }
    }
    Ok(())
}

/// A link's site name: the one given, or the folder's name made valid.
fn link_name(name: Option<String>, path: &Path) -> Result<String, String> {
    let folder = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match name {
        Some(n) if sites::valid_name(&n) => Ok(n),
        Some(n) => Err(format!("{n:?} is not a valid site name (a-z, 0-9, -)")),
        None => {
            sites::name_from_folder(&folder).ok_or(format!("cannot derive a site name from {folder:?}; pass a name"))
        }
    }
}

fn existing_dir(path: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(path);
    if !path.is_absolute() {
        return Err(format!("{} is not an absolute path", path.display()));
    }
    if !path.is_dir() {
        return Err(format!("{} is not a folder", path.display()));
    }
    Ok(path)
}

/// The site named `name`, or else the one containing `cwd`.
/// Whether `site` may use local port `port` (D-037). A program already listening there is not an
/// error: `apply` leaves the port out until it is free.
fn check_port(config: &Config, sites: &[Site], site: &str, port: u16) -> Result<(), String> {
    if port < 1024 {
        return Err(format!("{port} needs root; use a port from 1024 up"));
    }
    if [config.http_port, config.https_port, config.dns_port].contains(&port) {
        return Err(format!("{port} is one of Devid's own ports"));
    }
    if let Some(other) = sites.iter().find(|s| s.name != site && s.port == Some(port)) {
        return Err(format!("{}.{} already uses port {port}", other.name, config.tld));
    }
    if let Some(dev) = sites.iter().find(|s| s.mode == Mode::Proxy && s.upstream == port) {
        return Err(match dev.name == site {
            true => format!("{port} is this site's own dev server port; pick another"),
            false => format!("{port} is the dev server port of {}.{}", dev.name, config.tld),
        });
    }
    Ok(())
}

fn pick_site(sites: &[Site], name: Option<String>, cwd: &str) -> Result<String, String> {
    match name {
        Some(name) => {
            sites.iter().find(|s| s.name == name).map(|s| s.name.clone()).ok_or(format!("no site named {name}"))
        }
        None => sites::find_by_dir(sites, Path::new(cwd))
            .map(|s| s.name.clone())
            .ok_or(format!("{cwd} is not inside a site; pass --site <name>")),
    }
}

fn dispatch(req: Request, state: &Arc<State>) -> Result<Value, String> {
    match req {
        Request::Status => {
            let config = state.config.lock().unwrap().clone();
            Ok(json!({
                "ok": true,
                "version": crate::VERSION,
                "pid": std::process::id(),
                "uptime_secs": state.started.elapsed().as_secs(),
                "home": state.paths.home.display().to_string(),
                "server": config.server,
                "server_status": service_status(state, &config.server, webserver::installed(&state.paths, &config.server)),
                "http_port": config.http_port,
                "https_port": config.https_port,
                "dns_port": config.dns_port,
                "dns": state.dns,
                "tld": config.tld,
                "standard_ports": webserver::standard_ports(&config, &state.paths),
                "standard_ports_ok": standard_ports_ok(state, &config),
                "ca": ca::ca_cert(&state.paths).display().to_string(),
                "sites": sites::resolve(&config).len(),
                "default_php": config.default_php,
                "paused": state.paused.lock().unwrap().iter().collect::<Vec<_>>(),
                "php": php_list(state),
                "autostart": config.autostart,
                "login_item": install::app_agent_program(),
                "terminal": terminal_status(&state.paths),
                "update_check_minutes": config.update_check_minutes,
                "updates": *state.updates.lock().unwrap(),
                "commands_running": state.commands.running().iter().filter(|(_, n)| n != commands::SHARE).count(),
                // D-054: on-demand sites whose command waits for a request.
                "sleeping": on_demand_sites(&config).iter()
                    .filter(|s| s.on_demand.as_ref().is_some_and(|c| state.commands.running_group(&s.name, c).is_none()))
                    .map(|s| s.name.clone())
                    .collect::<Vec<_>>(),
                "running_commands": state.commands.running().into_iter()
                    .filter(|(_, n)| n != commands::SHARE)
                    .map(|(site, name)| json!({"site": site, "name": name}))
                    .collect::<Vec<_>>(),
                "shares": state.commands.running().into_iter()
                    .filter(|(_, n)| n == commands::SHARE)
                    .map(|(site, _)| json!({"site": site, "url": share_state(state, &site)["url"]}))
                    .collect::<Vec<_>>(),
                "mail": mail_status(state, &config),
                "databases": db_status(state, &config, false),
                "node": nodes::status(state, &config),
            }))
        }
        Request::Stop => {
            // handle() wakes the accept loop only after this reply is written; waking it here let
            // the daemon exit before replying, so `devid daemon stop` sometimes reported failure.
            state.stopping.store(true, Ordering::SeqCst);
            Ok(json!({"ok": true}))
        }
        Request::PhpList => Ok(json!({"ok": true, "php": php_list(state)})),
        Request::PhpInstall { version, from } => {
            let installed = install_php(state, &version, from, None, &|| {})?;
            Ok(json!({"ok": true, "installed": version, "version": installed}))
        }
        Request::PhpExt { version, ext, enabled } => {
            php::check_supported(&version).map_err(|e| e.to_string())?;
            if !php::installed(&state.paths).contains(&version) {
                return Err(format!("PHP {version} is not installed"));
            }
            php::set_extension(&state.paths, &version, &ext, enabled).map_err(|e| e.to_string())?;
            state.restart_php(&version);
            Ok(json!({"ok": true, "version": version, "ext": ext, "enabled": enabled}))
        }
        Request::PhpExtCatalog { version } => {
            php::check_supported(&version).map_err(|e| e.to_string())?;
            let manifest = releases::fetch_manifest(&state.paths).map_err(|e| e.to_string())?;
            let installed = phpext::installed(&state.paths, &version);
            let list: Vec<Value> = phpext::catalog(&manifest, &version)
                .into_iter()
                .map(|e| {
                    let have = installed.iter().find(|i| i.name == e.name).map(|i| i.version.clone());
                    json!({"name": e.name, "version": e.version, "license": e.license, "size": e.size, "installed": have})
                })
                .collect();
            Ok(json!({"ok": true, "version": version, "release": manifest["tag"], "extensions": list}))
        }
        Request::PhpExtInstall { version, names } => install_extensions(state, &version, &names),
        Request::PhpExtProgress => {
            let job = state.ext_job.lock().unwrap();
            Ok(json!({"ok": true, "progress": job.as_ref().map(ExtJob::json)}))
        }
        Request::PhpExtRemove { version, name } => {
            windows_stops(state, &version, || phpext::remove(&state.paths, &version, &name))?;
            if !cfg!(windows) {
                state.restart_php(&version);
            }
            Ok(json!({"ok": true, "version": version, "name": name}))
        }
        Request::PhpExtList { version } => {
            php::check_supported(&version).map_err(|e| e.to_string())?;
            if !php::installed(&state.paths).contains(&version) {
                return Err(format!("PHP {version} is not installed"));
            }
            let bin = php::cli_bin(&state.paths, &version);
            let out = crate::webserver::probe(&bin, &["-n", "-m"]).map_err(|e| e.to_string())?;
            let listed = phpext::module_names(&String::from_utf8_lossy(&out.stdout));
            let bundled = php::bundled(&state.paths, &version, listed);
            let shipped: serde_json::Map<String, Value> = php::EXTENSIONS
                .iter()
                .map(|e| (e.to_string(), json!(php::extension_enabled(&state.paths, &version, e))))
                .collect();
            let catalog: Vec<Value> = phpext::installed(&state.paths, &version)
                .into_iter()
                .map(|i| json!({"name": i.name, "version": i.version}))
                .collect();
            Ok(json!({"ok": true, "version": version, "bundled": bundled, "shipped": shipped, "catalog": catalog}))
        }
        Request::Restart { service } => {
            if !state.supervisor.state().contains_key(&service) {
                let running: Vec<String> = state.supervisor.state().into_keys().collect();
                return Err(format!("{service} is not running (running: {})", running.join(", ")));
            }
            match service.strip_prefix("php-") {
                Some(version) => state.restart_php(version),
                None => state.supervisor.restart(&service),
            }
            Ok(json!({"ok": true, "restarted": service}))
        }
        Request::ServiceStop { service } | Request::ServiceStart { service }
            if !state.services().contains(&service) =>
        {
            Err(format!(
                "unknown service {service:?}; services: {}",
                state.services().into_iter().collect::<Vec<_>>().join(", ")
            ))
        }
        Request::ServiceStop { service } => {
            state.paused.lock().unwrap().insert(service.clone());
            let config = state.config.lock().unwrap();
            state.apply(&config)?;
            Ok(json!({"ok": true, "stopped": service}))
        }
        Request::ServiceStart { service } => {
            state.paused.lock().unwrap().remove(&service);
            let config = state.config.lock().unwrap();
            state.apply(&config)?;
            Ok(json!({"ok": true, "started": service}))
        }
        Request::StopAll => {
            *state.paused.lock().unwrap() = state.services();
            let config = state.config.lock().unwrap();
            state.apply(&config)?;
            Ok(json!({"ok": true}))
        }
        Request::StartAll => {
            state.paused.lock().unwrap().clear();
            let config = state.config.lock().unwrap();
            state.apply(&config)?;
            Ok(json!({"ok": true}))
        }
        Request::MailSet { enabled, port, keep, php_mail, notify } => {
            if let Some(k) = keep
                && !(1..=100_000).contains(&k)
            {
                return Err(format!("keep {k}: use 1 to 100000 messages"));
            }
            if enabled == Some(true) {
                // The first time, Mailpit is downloaded: outside the config lock, as that takes a while.
                if !mail::installed(&state.paths) {
                    install_mail(state, None, &|| {})?;
                }
                // Turning Mail on means running it, even after `devid stop mail`.
                state.paused.lock().unwrap().remove(mail::SERVICE);
            }
            let running = matches!(state.supervisor.state().get(mail::SERVICE), Some(ProcState::Running(_)));
            state.mutate(|c, sites| {
                let was = c.mail.clone();
                let m = &mut c.mail;
                m.enabled = enabled.unwrap_or(m.enabled);
                m.port = port.unwrap_or(m.port);
                m.keep = keep.unwrap_or(m.keep);
                m.php_mail = php_mail.unwrap_or(m.php_mail);
                m.notify = notify.unwrap_or(m.notify);
                let m = c.mail.clone();
                if m.enabled && (m.port != was.port || !was.enabled) {
                    mail::check_port(m.port, &mail_taken(c, sites))?;
                    // The ports this Mailpit holds now are its own; another program's are not free.
                    let own = if running { vec![was.port, mail::inbox_port(&was)] } else { Vec::new() };
                    for p in [m.port, mail::inbox_port(&m)] {
                        if !own.contains(&p) && ports::in_use(p) {
                            let who = ports::holder(p).unwrap_or_else(|| "another program".into());
                            return Err(format!("port {p} is in use by {who}"));
                        }
                    }
                }
                Ok(json!({"ok": true, "mail": {"enabled": m.enabled, "port": m.port, "inbox_url": mail::inbox_url(&m),
                          "keep": m.keep, "php_mail": m.php_mail, "notify": m.notify}}))
            })
        }
        Request::MailTest
        | Request::MailClear
        | Request::MailList { .. }
        | Request::MailMessage { .. }
        | Request::MailHeaders { .. }
        | Request::MailRaw { .. }
        | Request::MailRead { .. }
        | Request::MailDelete { .. }
        | Request::MailSave { .. } => {
            let config = state.config.lock().unwrap().clone();
            if !wait_running(state, mail::SERVICE) {
                return Err(match config.mail.enabled {
                    true => "Mail is not running; `devid start mail` starts it".into(),
                    false => "Mail is off; `devid mail on` turns it on".into(),
                });
            }
            mail_request(req, &config.mail)
        }
        Request::DbList { available } => {
            let config = state.config.lock().unwrap().clone();
            let mut reply = json!({"ok": true, "databases": db_status(state, &config, true)});
            if available {
                let manifest = releases::fetch_db_manifest(&state.paths).map_err(|e| e.to_string())?;
                reply["available"] = db::ENGINES
                    .iter()
                    .map(|e| (e.name().to_string(), json!(releases::db_series(&manifest, e.name()))))
                    .collect::<serde_json::Map<_, _>>()
                    .into();
                // What a first start downloads.
                reply["builds"] = db::ENGINES
                    .iter()
                    .filter_map(|e| {
                        let build = releases::db_artifact(&manifest, e.name(), Some(e.default_series()))?;
                        Some((e.name().to_string(), json!({"version": build.version, "size": build.size})))
                    })
                    .collect::<serde_json::Map<_, _>>()
                    .into();
                reply["release"] = manifest["tag"].clone();
            }
            Ok(reply)
        }
        Request::DbInstall { engine, series } => {
            let engine = parse_engine(&engine)?;
            let series = series.unwrap_or_else(|| db_series_in_use(state, engine));
            let version = install_db(state, engine, &series, None, &|| {})?;
            Ok(json!({"ok": true, "engine": engine.name(), "series": series, "version": version}))
        }
        Request::DbStart { engine, series } => db_start(state, parse_engine(&engine)?, series),
        Request::DbStop { engine } => {
            let engine = parse_engine(&engine)?;
            state.mutate(|c, _| match c.databases.get_mut(engine.name()) {
                Some(d) if d.enabled => {
                    d.enabled = false;
                    Ok(json!({"ok": true, "engine": engine.name(), "series": d.series}))
                }
                _ => Err(format!("{} is not on; `devid db start {}` starts it", engine.label(), engine.name())),
            })
        }
        Request::DbUserAdd { engine, name, database, password, no_database, create_databases } => {
            let engine = engine_with_accounts(&engine)?;
            db::check_name("account", &name)?;
            if ["root", "postgres", "devid", "admin"].contains(&name.as_str()) {
                return Err(format!("{name} is one of the server's own accounts; pick another name"));
            }
            let database = match (no_database, database) {
                (true, _) if engine == Engine::Mongodb => {
                    return Err("a MongoDB account lives in a database; leave out --no-database".into());
                }
                (true, _) => None,
                (false, Some(db)) => {
                    db::check_name("database", &db)?;
                    Some(db)
                }
                (false, None) => Some(name.clone()),
            };
            let password = chosen_password(password)?;
            let (series, port) = db_running(state, engine)?;
            let admin = db::Admin::new(&state.paths, engine, &series, port);
            if admin.users().map_err(|e| e.to_string())?.contains(&name) {
                return Err(format!(
                    "{} has an account {name} already; `devid db user password {} {name}` gives it a new password",
                    engine.label(),
                    engine.name()
                ));
            }
            admin.add_user(&name, database.as_deref(), &password, create_databases).map_err(|e| e.to_string())?;
            Ok(json!({"ok": true, "engine": engine.name(), "name": name, "database": database, "password": password,
                      "create_databases": create_databases,
                      "env": db::env_lines(engine, port, &name, &password, database.as_deref())}))
        }
        Request::DbUserCreateDatabases { engine, name, on } => {
            let engine = engine_with_accounts(&engine)?;
            db::check_name("account", &name)?;
            if ["root", "postgres", "devid"].contains(&name.as_str()) {
                return Err(format!("{name} is one of the server's own accounts, which can make databases already"));
            }
            let (series, port) = db_running(state, engine)?;
            let admin = db::Admin::new(&state.paths, engine, &series, port);
            has_account(&admin, engine, &name)?;
            admin.allow_create(&name, on).map_err(|e| e.to_string())?;
            Ok(json!({"ok": true, "engine": engine.name(), "name": name, "create_databases": on}))
        }
        Request::DbUserPassword { engine, name, password } => {
            let engine = engine_with_accounts(&engine)?;
            db::check_name("account", &name)?;
            if name == "devid" {
                return Err("devid is Devid's own account, which Devid looks after".into());
            }
            if engine == Engine::Postgresql && name == "postgres" {
                return Err(
                    "postgres needs no password from this computer (D-061); `devid db user add postgresql <name>` \
                            makes an account that has one"
                        .into(),
                );
            }
            let password = chosen_password(password)?;
            let (series, port) = db_running(state, engine)?;
            let admin = db::Admin::new(&state.paths, engine, &series, port);
            has_account(&admin, engine, &name)?;
            admin.set_password(&name, &password).map_err(|e| e.to_string())?;
            Ok(json!({"ok": true, "engine": engine.name(), "name": name, "password": password,
                      "env": db_env(state, engine, &series, port, &name)?}))
        }
        Request::DbUserList { engine } => {
            let engine = engine_with_accounts(&engine)?;
            let (series, port) = db_running(state, engine)?;
            let admin = db::Admin::new(&state.paths, engine, &series, port);
            let users = admin.users().map_err(|e| e.to_string())?;
            let accounts = db::read_accounts(&state.paths, engine, &series).unwrap_or_default();
            let main = db::main_account(engine);
            let list: Vec<Value> = users
                .iter()
                .map(|u| {
                    let known = accounts.users.get(u);
                    // "kept": Devid set it and keeps it; "none": the main account, trusted from this
                    // computer; "unknown": made outside Devid.
                    let password = match known {
                        Some(_) => "kept",
                        None if u == main && engine != Engine::Mongodb => "none",
                        None => "unknown",
                    };
                    // D-065: whether it was let make databases; the main account has every right anyway.
                    let create = u != main && admin.can_create(u).unwrap_or(false);
                    json!({"name": u, "database": known.and_then(|a| a.database.clone()), "main": u == main,
                           "password": password, "create_databases": create})
                })
                .collect();
            Ok(json!({"ok": true, "engine": engine.name(), "series": series, "port": port, "users": list}))
        }
        Request::DbUserRemove { engine, name } => {
            let engine = engine_with_accounts(&engine)?;
            db::check_name("account", &name)?;
            if ["root", "postgres", "devid"].contains(&name.as_str()) {
                return Err(format!("{name} is one of the server's own accounts; it stays"));
            }
            let (series, port) = db_running(state, engine)?;
            let admin = db::Admin::new(&state.paths, engine, &series, port);
            has_account(&admin, engine, &name)?;
            admin.remove_user(&name).map_err(|e| e.to_string())?;
            Ok(json!({"ok": true, "engine": engine.name(), "name": name}))
        }
        Request::DbEnv { engine, name } => {
            let engine = parse_engine(&engine)?;
            let d = state.config.lock().unwrap().databases.get(engine.name()).cloned().unwrap_or_default();
            if d.port == 0 || d.series.is_empty() {
                return Err(format!(
                    "{} has not run yet; `devid db start {}` starts it",
                    engine.label(),
                    engine.name()
                ));
            }
            if engine == Engine::Valkey {
                let name = name.ok_or("name the site: `devid db env valkey <site>`; its name keeps the apps apart")?;
                valkey::check_name(&name)?;
                return Ok(json!({"ok": true, "engine": engine.name(), "name": name, "password": "",
                                 "env": valkey::env_lines(d.port, &name)}));
            }
            let name = name.unwrap_or_else(|| db::main_account(engine).to_string());
            let env = db_env(state, engine, &d.series, d.port, &name)?;
            // "" for a main account that needs none from this computer (all but MongoDB's).
            let password = db::read_accounts(&state.paths, engine, &d.series)
                .and_then(|a| a.users.get(&name).map(|u| u.password.clone()))
                .unwrap_or_default();
            Ok(json!({"ok": true, "engine": engine.name(), "name": name, "env": env, "password": password}))
        }
        Request::DbCreate { engine, database } => {
            let engine = parse_engine(&engine)?;
            if engine == Engine::Valkey {
                return Err(valkey::NO_DATABASES.into());
            }
            db::check_name("database", &database)?;
            let (series, port) = db_running(state, engine)?;
            db::Admin::new(&state.paths, engine, &series, port)
                .create_database(&database)
                .map_err(|e| e.to_string())?;
            Ok(json!({"ok": true, "engine": engine.name(), "database": database}))
        }
        Request::DbPort { engine, port } => {
            let engine = parse_engine(&engine)?;
            let reply = state.mutate(|c, sites| {
                let taken = mail_taken(c, sites);
                if c.mail.enabled && [c.mail.port, mail::inbox_port(&c.mail)].contains(&port) {
                    return Err(format!("port {port} is Mail's"));
                }
                let d = c.databases.get_mut(engine.name()).filter(|d| d.port != 0).ok_or_else(|| {
                    format!("{} has not run yet; `devid db start {}` starts it", engine.label(), engine.name())
                })?;
                if d.port == port {
                    return Ok(json!({"ok": true, "engine": engine.name(), "port": port, "changed": false}));
                }
                if port < 1024 {
                    return Err(format!("{port}: use a port from 1024 up"));
                }
                if let Some((_, what)) = taken.iter().find(|(p, _)| *p == port) {
                    return Err(format!("port {port} is {what}"));
                }
                if ports::in_use(port) {
                    return Err(format!(
                        "port {port} is in use by {}",
                        ports::holder(port).unwrap_or_else(|| "another program".into())
                    ));
                }
                db::check_socket(&state.paths, engine, port)?;
                d.port = port;
                Ok(json!({"ok": true, "engine": engine.name(), "port": port, "changed": true, "enabled": d.enabled}))
            })?;
            if reply["enabled"] == true
                && !settled_running(
                    || state.supervisor.state().get(engine.service()).cloned(),
                    Duration::from_secs(120),
                )
            {
                return Err(db_failure(state, engine));
            }
            Ok(reply)
        }
        Request::DbMemory { engine, megabytes } => db_memory(state, parse_engine(&engine)?, megabytes),
        Request::ValkeyBrowse { text, kind, site, from } => {
            let kind = match kind {
                Some(k) => Some(valkey_view::Kind::parse(&k).ok_or_else(|| format!("unknown kind {k:?}"))?),
                None => None,
            };
            let search = valkey_view::Search { text: text.trim().to_string(), kind, site };
            let (_, port) = db_running(state, Engine::Valkey)?;
            let mut reply =
                valkey_view::browse(port, &site_names(state), &search, from.as_deref()).map_err(|e| e.to_string())?;
            let now = valkey::health(&state.paths, port).map_err(|e| e.to_string())?;
            let limit = db_memory(state, Engine::Valkey, None)?["memory"].take();
            reply["names"] = now.names.into();
            reply["memory"] = json!({"limit": limit, "used": now.used, "raise": now.raise});
            Ok(reply)
        }
        Request::ValkeyRead { db, id } => {
            let name = valkey_view::from_id(&id)?;
            let (_, port) = db_running(state, Engine::Valkey)?;
            valkey_view::read(port, &site_names(state), db, &name).map_err(|e| e.to_string())
        }
        Request::ValkeyDelete { db, id, job } => {
            let name = valkey_view::from_id(&id)?;
            let (_, port) = db_running(state, Engine::Valkey)?;
            let deleted =
                valkey_view::delete(port, &site_names(state), db, &name, job.as_deref()).map_err(|e| e.to_string())?;
            Ok(json!({"ok": true, "deleted": deleted}))
        }
        Request::DbRemove { engine, series, delete_data } => {
            let engine = parse_engine(&engine)?;
            let d = state.config.lock().unwrap().databases.get(engine.name()).cloned().unwrap_or_default();
            if d.enabled && d.series == series {
                return Err(format!(
                    "{} {series} is in use; `devid db stop {}` first, or move to another series with `devid db use`",
                    engine.label(),
                    engine.name()
                ));
            }
            if !db::installed_series(&state.paths, engine).contains(&series) {
                return Err(format!("{} {series} is not installed", engine.label()));
            }
            if d.series == series && state.supervisor.state().contains_key(engine.service()) {
                return Err(format!("{} {series} is still stopping; try again in a moment", engine.label()));
            }
            let dir = db::dir(&state.paths, engine, &series);
            fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let data = db::data(&state.paths, engine, &series);
            if delete_data && data.exists() {
                fs::remove_dir_all(&data).map_err(|e| format!("{}: {e}", data.display()))?;
            }
            if db::installed_series(&state.paths, engine).is_empty() {
                install::link_clients(&state.paths, engine, false);
            }
            Ok(json!({"ok": true, "engine": engine.name(), "series": series, "data": data.display().to_string(),
                      "data_kept": data.exists()}))
        }
        Request::Logs => Ok(json!({"ok": true, "logs": logs::list(&state.paths)})),
        Request::LogRead { name, offset } => {
            let (text, offset) = logs::read(&state.paths, &name, offset).map_err(|e| e.to_string())?;
            Ok(json!({"ok": true, "text": text, "offset": offset}))
        }
        Request::LogClear { name } => {
            logs::clear(&state.paths, &name).map_err(|e| e.to_string())?;
            Ok(json!({"ok": true}))
        }
        Request::PhpUse { version } => {
            php::check_supported(&version).map_err(|e| e.to_string())?;
            if !php::installed(&state.paths).contains(&version) {
                return Err(format!("PHP {version} is not installed; run `devid php install {version}`"));
            }
            state.mutate(|c, _| {
                c.default_php = version.clone();
                Ok(json!({"ok": true, "default_php": version}))
            })
        }
        Request::ServerInstall { server, from } => {
            webserver::check(&server)?;
            install_server(state, &server, from, None, &|| {})?;
            Ok(json!({"ok": true, "installed": server}))
        }
        Request::Update { check } => {
            let _one = state.update_lock.lock().unwrap();
            if !check {
                // The last update's end is not this one's: it starts with no progress.
                *state.update_job.lock().unwrap() = None;
            }
            let reply = find_updates(state, check)?;
            remember_updates(state, &reply, None);
            Ok(reply)
        }
        Request::NodeList => {
            let config = state.config.lock().unwrap().clone();
            let mut report = node::report(&state.paths, &config, &node::Look::terminal(&state.paths));
            report["ok"] = json!(true);
            Ok(report)
        }
        Request::NodeAvailable => nodes::available(state),
        Request::NodePlan { tool, series, range } => nodes::plan(state, &tool, series.as_deref(), range.as_deref()),
        Request::NodeInstall { tool, series } => {
            let series = match (tool.as_str(), series) {
                ("node", None) => nodes::plan(state, "node", None, None)?["series"].as_str().map(String::from),
                (_, series) => series,
            };
            nodes::install(state, &tool, &series.unwrap_or_default())
        }
        Request::NodeUse { tool, to, yes } => nodes::use_default(state, &tool, &to, yes),
        Request::NodeSite { series, site, cwd } => nodes::use_for_site(state, series.as_deref(), site, &cwd),
        Request::NodeRemove { tool, series, yes } => {
            nodes::remove(state, &tool, series.as_deref().unwrap_or_default(), yes)
        }
        Request::NewTemplates => {
            let paths = &state.paths;
            let (env, ..) = state.commands.env_for(None, &crate::paths::user_home());
            let runner = newproject::Runner::new(paths, "", env.clone(), paths.log_dir().join("new.log"));
            let node = runner.node(&crate::paths::user_home()).ok();
            // As the job itself does it: where the default one does not fit, another that is here.
            let picked = |range: &str| nodes::fitting(state, &env, range);
            let whose = |v| picked("*").filter(|p| p.version == v).map_or("", |p| p.by);
            let any = node.map(|v| (v, whose(v))).or_else(|| picked("*").map(|p| (p.version, p.by)));
            let kits = any
                .filter(|(v, _)| newproject::kit_node_ok(*v))
                .or_else(|| picked(newproject::KIT_RANGE).map(|p| (p.version, p.by)));
            let shown = |found: Option<((u32, u32, u32), &str)>| {
                found.map(|(v, by)| json!({"version": format!("{}.{}.{}", v.0, v.1, v.2), "by": by}))
            };
            let versions = (any.map(|(v, _)| v), kits.map(|(v, _)| v));
            Ok(json!({
                "ok": true,
                "templates": newproject::templates_json(
                    !php::installed(paths).is_empty(),
                    versions.0,
                    versions.1,
                    &db_series_in_use(state, Engine::Mysql),
                ),
                "node": shown(any),
                "kits_node": shown(kits),
                // The package managers that need no install first.
                "pms": newproject::Pm::ALL.map(|pm| pm.name()).into_iter().filter(|n| runner.find(n).is_some())
                    .collect::<Vec<_>>(),
            }))
        }
        Request::NewProject { template, name, path, php, db, kit, multisite, pm, valkey } => {
            let choices = Choices {
                db: db.as_deref(),
                kit: kit.as_deref(),
                multisite: multisite.as_deref(),
                pm: pm.as_deref(),
                valkey,
            };
            let reply = new_project(state, &template, &name, path, php, choices);
            // D-054: a Node.js project is on demand, and may be the first site that is, so the
            // daemon must listen for its first visit now.
            if reply.is_ok() {
                sync_on_demand(state);
            }
            reply
        }
        Request::NewProjectProgress => {
            let job = state.new_job.lock().unwrap();
            Ok(json!({"ok": true, "progress": job.as_ref().map(newproject::Job::json)}))
        }
        Request::UpdateProgress => {
            let job = state.update_job.lock().unwrap();
            Ok(json!({"ok": true, "progress": job.as_ref().map(UpdateJob::json)}))
        }
        Request::Autostart { enabled } => state.mutate(|c, _| {
            c.autostart = enabled;
            Ok(json!({"ok": true, "autostart": enabled}))
        }),
        Request::LoginItem { enabled, app } => {
            let app = install::set_app_agent(&state.paths, enabled, app.as_deref())?;
            Ok(json!({"ok": true, "login_item": app}))
        }
        Request::ShellPath { enabled } => {
            let changed = install::set_on_path(&state.paths, enabled).map_err(|e| e.to_string())?;
            let changed: Vec<String> = changed.iter().map(|p| p.display().to_string()).collect();
            Ok(json!({"ok": true, "changed": changed, "terminal": terminal_status(&state.paths)}))
        }
        Request::ServerUse { server } => {
            webserver::check(&server)?;
            if !webserver::installed(&state.paths, &server) {
                return Err(format!("{server} is not installed; run `devid server install {server}`"));
            }
            state.mutate(|c, _| {
                c.server = server.clone();
                Ok(json!({"ok": true, "server": server}))
            })
        }
        Request::ServerList => {
            let config = state.config.lock().unwrap().clone();
            // Only the servers this system can run: no Apache on Linux (D-057).
            let list: Vec<Value> = webserver::SERVERS
                .iter()
                .filter(|s| crate::platform::unavailable_server(s).is_none())
                .map(|s| {
                    let installed = webserver::installed(&state.paths, s);
                    let config_file = match *s {
                        "nginx" => nginx::conf(&state.paths),
                        "caddy" => crate::caddy::conf(&state.paths),
                        _ => crate::apache::conf(&state.paths),
                    };
                    json!({"server": s, "installed": installed, "active": *s == config.server,
                           "status": if *s == config.server { service_status(state, s, installed) } else if installed { "stopped" } else { "not installed" },
                           "paused": state.paused.lock().unwrap().contains(*s),
                           "version": webserver::installed_version(&state.paths, s),
                           "config": config_file.display().to_string()})
                })
                .collect();
            Ok(json!({"ok": true, "servers": list}))
        }
        Request::Sites => {
            let config = state.config.lock().unwrap().clone();
            let installed = php::installed(&state.paths);
            let busy = state.busy_ports.lock().unwrap().clone();
            let list: Vec<Value> = sites::resolve(&config)
                .into_iter()
                .map(|s| {
                    let saved = config.apps.get(&s.name).map(|a| a.commands.as_slice()).unwrap_or_default();
                    let commands: Vec<Value> = saved
                        .iter()
                        .map(|c| {
                            let mut v = state.commands.state(&s.name, &c.name);
                            v["name"] = c.name.clone().into();
                            v["run"] = c.run.clone().into();
                            v["log"] = commands::log_name(&s.name, &c.name).into();
                            v
                        })
                        .collect();
                    let suggestions: Vec<Value> = sites::suggest_commands(&s.path, s.preset)
                        .into_iter()
                        .filter(|(name, run)| !saved.iter().any(|c| c.name == *name || c.run == *run))
                        .map(|(name, run)| json!({"name": name, "run": run}))
                        .collect();
                    json!({
                        "name": s.name,
                        "url": webserver::site_url(&config, &state.paths, &s.host),
                        "http_url": format!("http://{}:{}", s.host, config.http_port),
                        // D-065: one level of subdomains reaches the site too.
                        "subdomains": webserver::site_url(&config, &state.paths, &format!("*.{}", s.host)),
                        "wp_network": s.wp_subdir.then_some("subdir"),
                        "path": s.path.display().to_string(),
                        "docroot": s.docroot.display().to_string(),
                        "php": s.php,
                        "php_installed": installed.contains(&s.php),
                        "isolated": s.isolated,
                        "linked": s.linked,
                        "preset": s.preset,
                        "preset_label": sites::find_preset(s.preset).map_or(s.preset, |p| p.label),
                        "detected": s.detected,
                        "mode": s.mode,
                        "upstream": s.upstream,
                        "spa": s.spa,
                        "pass_host": s.pass_host,
                        "app": config.apps.get(&s.name),
                        "port": s.port,
                        "port_busy": busy.get(&s.name),
                        "commands": commands,
                        "suggestions": suggestions,
                        "share": share_state(state, &s.name),
                        "on_demand": on_demand_state(state, &s),
                        "vite": sites::vite_tls(&s),
                        // D-072: the site's own Node.js series; `NodeList` says what each site gets.
                        "node": config.node.sites.get(&s.name),
                    })
                })
                .collect();
            let ignored: Vec<Value> =
                config.ignored.iter().map(|p| json!({"name": sites::ignored_name(p), "path": p})).collect();
            Ok(json!({"ok": true, "sites": list, "parked": config.parked, "ignored": ignored}))
        }
        Request::Link { name, path } => {
            let path = existing_dir(&path)?;
            let name = link_name(name, &path)?;
            state.mutate(|c, _| {
                c.links.insert(name.clone(), path.display().to_string());
                Ok(json!({"ok": true, "site": name}))
            })
        }
        Request::LinkPreview { name, path } => {
            let path = existing_dir(&path)?;
            let name = link_name(name, &path)?;
            let current = state.config.lock().unwrap().clone();
            let taken = sites::resolve(&current).into_iter().find(|s| s.name == name).map(|s| s.path);
            let mut next = current.clone();
            next.links.insert(name.clone(), path.display().to_string());
            sites::spread_ports(&current, &mut next, ports::in_use);
            let s =
                sites::resolve(&next).into_iter().find(|s| s.name == name).ok_or(format!("{name} did not resolve"))?;
            Ok(json!({
                "ok": true,
                "site": name,
                "host": s.host,
                "preset": s.preset,
                "preset_label": sites::find_preset(s.preset).map_or(s.preset, |p| p.label),
                "detected": s.detected,
                "mode": s.mode,
                "upstream": s.upstream,
                "php": s.php,
                "taken": taken,
            }))
        }
        Request::Unlink { name } => state.mutate(|c, _| {
            c.links.remove(&name).ok_or(format!("{name} is not a linked site"))?;
            Ok(json!({"ok": true}))
        }),
        Request::Park { path } => {
            let path = existing_dir(&path)?.display().to_string();
            state.mutate(|c, _| {
                if !c.parked.contains(&path) {
                    c.parked.push(path.clone());
                }
                Ok(json!({"ok": true, "parked": path}))
            })
        }
        Request::Unpark { path } => state.mutate(|c, _| {
            let before = c.parked.len();
            c.parked.retain(|p| *p != path);
            if c.parked.len() == before {
                return Err(format!("{path} is not parked"));
            }
            Ok(json!({"ok": true}))
        }),
        Request::Ignore { site } => state.mutate(|c, sites| {
            let s = sites.iter().find(|s| s.name == site).ok_or(format!("no site named {site}"))?;
            if s.linked {
                return Err(format!("{site} is linked; use `devid unlink {site}`"));
            }
            let path = s.path.display().to_string();
            let parked = c.parked.iter().find(|p| s.path.starts_with(p)).cloned().unwrap_or_default();
            c.ignored.push(path.clone());
            Ok(json!({"ok": true, "site": site, "path": path, "parked": parked}))
        }),
        Request::Unignore { site } => state.mutate(|c, _| {
            let before = c.ignored.len();
            c.ignored.retain(|p| sites::ignored_name(p) != site && *p != site);
            if c.ignored.len() == before {
                return Err(format!("{site} is not an ignored site"));
            }
            Ok(json!({"ok": true, "site": site}))
        }),
        Request::Isolate { version, site, cwd } => {
            php::check_supported(&version).map_err(|e| e.to_string())?;
            if !php::installed(&state.paths).contains(&version) {
                return Err(format!("PHP {version} is not installed; run `devid php install {version}`"));
            }
            state.mutate(|c, sites| {
                let name = pick_site(sites, site, &cwd)?;
                c.isolated.insert(name.clone(), version.clone());
                Ok(json!({"ok": true, "site": name, "php": version}))
            })
        }
        Request::Unisolate { site, cwd } => state.mutate(|c, sites| {
            let name = pick_site(sites, site, &cwd)?;
            c.isolated.remove(&name);
            Ok(json!({"ok": true, "site": name}))
        }),
        Request::AppSet { site, cwd, preset, mode, root, upstream, spa, pass_host, on_demand, idle_stop } => {
            let reply = state.mutate(|c, sites| {
            let name = pick_site(sites, site, &cwd)?;
            if let Some(m) = idle_stop
                && m > 24 * 60
            {
                return Err(format!("{m} minutes: stop after 1 to 1440 idle minutes, or 0 for never"));
            }
            let detected = sites.iter().find(|s| s.name == name).and_then(|s| s.detected);
            if let Some(p) = &preset {
                sites::find_preset(p).ok_or(format!(
                    "unknown preset {p:?}; choose one of {}",
                    sites::PRESETS.map(|p| p.key).join(", ")
                ))?;
            }
            if let Some(m) = &mode {
                Mode::parse(m).ok_or(format!("unknown mode {m:?}; choose one of {}", Mode::NAMES.join(", ")))?;
            }
            if let Some(r) = &root
                && !sites::safe_root(r)
            {
                return Err(format!("{r:?} must be a folder inside the project, like public or dist"));
            }
            if let Some(u) = upstream
                && (u == 0 || u == c.http_port || u == c.https_port)
            {
                return Err(format!("{u} cannot be a dev server's port (0, or Devid's own web server port)"));
            }
            let app = c.apps.entry(name.clone()).or_default();
            if let Some(p) = preset {
                // The old mode, root and upstream belonged to the previous type.
                if mode.is_none() {
                    (app.mode, app.root, app.upstream) = (None, None, None);
                }
                // Choosing what detection found is the same as following detection.
                app.preset = (Some(p.as_str()) != detected).then_some(p);
            }
            app.mode = mode.or(app.mode.take());
            app.root = root.or(app.root.take());
            app.upstream = upstream.or(app.upstream);
            app.spa = spa.or(app.spa);
            app.pass_host = pass_host.or(app.pass_host);
            // D-054: "" turns on-demand off, with its idle time.
            match on_demand.as_deref() {
                Some("") => (app.on_demand, app.idle_stop) = (None, None),
                Some(command) => app.on_demand = Some(command.to_string()),
                None => {}
            }
            if idle_stop.is_some() {
                if app.on_demand.is_none() {
                    return Err(format!("{name} is not on demand; turn it on with `devid cmd on-demand {name} <command>`"));
                }
                app.idle_stop = idle_stop;
            }
            if app.is_empty() {
                c.apps.remove(&name);
            }
            let resolved = sites::resolve(c).into_iter().find(|s| s.name == name);
            if let Some(command) = on_demand.as_deref().filter(|n| !n.is_empty())
                && resolved.as_ref().is_none_or(|s| s.on_demand.is_none())
            {
                return Err(match resolved {
                    Some(s) if s.mode != Mode::Proxy => format!(
                        "on demand needs a proxy site, one a dev server answers for; {name} is not \
                         (`devid app set {name} --mode proxy --upstream <port>` makes it one)"
                    ),
                    _ => format!("{name} has no command named {command}; add it with `devid cmd add {name} {command} -- <command line>`"),
                });
            }
            Ok(json!({
                "ok": true,
                "site": name,
                "app": c.apps.get(&name),
                "on_demand": resolved.as_ref().and_then(|s| s.on_demand.clone()),
                "idle_stop": resolved.as_ref().map(|s| s.idle_stop),
            }))
            })?;
            sync_on_demand(state);
            Ok(reply)
        }
        Request::AppReset { site, cwd } => state.mutate(|c, sites| {
            let name = pick_site(sites, site, &cwd)?;
            // The type goes back to detection; the local port, the commands and on-demand stay
            // (on-demand goes too if the detected type is not a proxy site).
            if let Some(app) = c.apps.get_mut(&name) {
                *app = App {
                    port: app.port,
                    commands: std::mem::take(&mut app.commands),
                    on_demand: app.on_demand.take(),
                    idle_stop: app.idle_stop,
                    ..App::default()
                };
                if app.is_empty() {
                    c.apps.remove(&name);
                }
            }
            Ok(json!({"ok": true, "site": name}))
        }),
        Request::AppPort { site, cwd, port } => state.mutate(|c, sites| {
            let name = pick_site(sites, site, &cwd)?;
            let current = sites.iter().find(|s| s.name == name).and_then(|s| s.port);
            let port = match port {
                Some(0) => None,
                Some(p) => {
                    check_port(c, sites, &name, p)?;
                    Some(p)
                }
                None => match current {
                    Some(p) => Some(p),
                    None => Some(
                        ports::first_free(|p| check_port(c, sites, &name, p).is_err())
                            .ok_or("no free port from 8000 to 8999; pass one")?,
                    ),
                },
            };
            let app = c.apps.entry(name.clone()).or_default();
            app.port = port;
            if app.is_empty() {
                c.apps.remove(&name);
            }
            Ok(json!({"ok": true, "site": name, "port": port}))
        }),
        Request::CommandAdd { site, cwd, name, run } => {
            let run = run.trim().to_string();
            if !commands::valid_name(&name) {
                return Err(format!("{name:?} is not a command name (letters, digits, - _ . :; up to 40)"));
            }
            if run.is_empty() {
                return Err("the command line is empty".into());
            }
            state.mutate(|c, sites| {
                let site = pick_site(sites, site, &cwd)?;
                let app = c.apps.entry(site.clone()).or_default();
                match app.commands.iter_mut().find(|x| x.name == name) {
                    Some(saved) => saved.run = run,
                    None => app.commands.push(AppCommand { name: name.clone(), run }),
                }
                Ok(json!({"ok": true, "site": site, "name": name}))
            })
        }
        Request::CommandRemove { site, cwd, name } => {
            let (site, _, saved) = site_commands(state, site, &cwd)?;
            if !saved.iter().any(|c| c.name == name) {
                return Err(format!("{site} has no command named {name}"));
            }
            state.commands.stop(&site, Some(&name));
            state.mutate(|c, _| {
                if let Some(app) = c.apps.get_mut(&site) {
                    app.commands.retain(|x| x.name != name);
                    if app.is_empty() {
                        c.apps.remove(&site);
                    }
                }
                Ok(json!({"ok": true, "site": site}))
            })
        }
        Request::CommandStart { site, cwd, name } => {
            let (site, dir, saved) = site_commands(state, site, &cwd)?;
            let add = |n: &str| format!("add it with `devid cmd add {site} {n} -- <command>`");
            let chosen: Vec<AppCommand> = match &name {
                Some(n) => vec![
                    saved
                        .iter()
                        .find(|c| c.name == *n)
                        .cloned()
                        .ok_or(format!("{site} has no command named {n}; {}", add(n)))?,
                ],
                None if saved.is_empty() => return Err(format!("{site} has no commands; {}", add("<name>"))),
                None => saved,
            };
            let warning = port_warning(state, &site);
            let config = state.config.lock().unwrap().clone();
            let resolved = sites::resolve(&config).into_iter().find(|s| s.name == site);
            let vars = resolved.as_ref().map(|s| commands::site_vars(&state.paths, s)).unwrap_or_default();
            let start = |c: &AppCommand| match &resolved {
                Some(s) if s.on_demand.as_ref() == Some(&c.name) => {
                    ondemand::start(&state.commands, &state.paths, s, c, None)
                }
                _ => state.commands.start(&site, &c.name, &c.run, &dir, &vars, None),
            };
            let results: Vec<Value> = chosen
                .iter()
                .map(|c| match start(c) {
                    Ok(pid) => {
                        json!({"name": c.name, "ok": true, "pid": pid, "log": commands::log_name(&site, &c.name)})
                    }
                    Err(e) => json!({"name": c.name, "ok": false, "error": e}),
                })
                .collect();
            if let [one] = results.as_slice()
                && name.is_some()
                && one["ok"] == false
            {
                return Err(one["error"].as_str().unwrap_or("could not start it").to_string());
            }
            // D-054: a started on-demand command stops again once idle.
            sync_on_demand(state);
            Ok(json!({"ok": true, "site": site, "results": results, "warning": warning}))
        }
        Request::CommandStop { site, cwd, name } => {
            // A site that was ignored or unlinked meanwhile can still have commands running.
            let site = match site_commands(state, site.clone(), &cwd) {
                Ok((site, ..)) => site,
                Err(e) => match site {
                    Some(s) if state.commands.has_runs(&s) => s,
                    _ => return Err(e),
                },
            };
            let stopped = state.commands.stop(&site, name.as_deref());
            // D-054: a stopped on-demand command sleeps; the next request starts it again.
            let config = state.config.lock().unwrap().clone();
            let on_demand = on_demand_sites(&config).into_iter().find(|s| s.name == site).and_then(|s| s.on_demand);
            let sleeping: Vec<&String> = stopped.iter().filter(|n| on_demand.as_ref() == Some(*n)).collect();
            Ok(json!({"ok": true, "site": site, "stopped": stopped, "sleeping": sleeping}))
        }
        Request::ShareStart { site, cwd } => {
            let (site, dir, _) = site_commands(state, site, &cwd)?;
            let bin = cloudflared().ok_or_else(|| {
                format!(
                    "cloudflared is not in {}, ~/.local/bin, ~/bin or the daemon's PATH. Get it from \
                     https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/downloads/ \
                     and put it in one of those folders (Devid uses an existing one and does not download it).",
                    crate::platform::CLOUDFLARED_DIRS.join(", ")
                )
            })?;
            let config = state.config.lock().unwrap().clone();
            if !wait_running(state, &config.server) {
                return Err(format!("{} is not running; start it first (`devid start all`)", config.server));
            }
            // Plain HTTP to the web server with the site's Host; cloudflared serves it over HTTPS.
            let local = sites::resolve(&config).into_iter().find(|s| s.name == site).and_then(|s| s.port);
            let local = local.filter(|_| !state.busy_ports.lock().unwrap().contains_key(&site));
            let run = format!(
                "{} tunnel --no-autoupdate --url http://127.0.0.1:{} --http-host-header {site}.{}",
                sys::shell_program(&bin),
                share_origin(local, webserver::standard_ports(&config, &state.paths), config.http_port),
                config.tld
            );
            state.commands.start(&site, commands::SHARE, &run, &dir, &[], None)?;
            // The URL shows in cloudflared's log a few seconds after it starts.
            let deadline = Instant::now() + std::time::Duration::from_secs(30);
            loop {
                let share = share_state(state, &site);
                match share["state"].as_str() {
                    Some("running") => {
                        return Ok(json!({"ok": true, "site": site, "url": share["url"], "log": share["log"]}));
                    }
                    Some("exited") => {
                        let log =
                            fs::read_to_string(state.paths.log_dir().join(commands::log_name(&site, commands::SHARE)))
                                .unwrap_or_default();
                        let tail: Vec<&str> = log.lines().rev().take(3).collect();
                        let tail: Vec<&str> = tail.into_iter().rev().collect();
                        return Err(format!("cloudflared stopped: {}", tail.join(" | ")));
                    }
                    _ if Instant::now() > deadline => {
                        return Ok(json!({"ok": true, "site": site, "url": null, "log": share["log"]}));
                    }
                    _ => std::thread::sleep(std::time::Duration::from_millis(250)),
                }
            }
        }
        Request::RememberRunning => {
            let running: Vec<Value> = state
                .commands
                .running()
                .into_iter()
                .filter(|(_, n)| n != commands::SHARE)
                .map(|(site, name)| json!({"site": site, "name": name}))
                .collect();
            let note = json!({"at": now_secs(), "commands": running});
            let path = resume_file(&state.paths);
            let tmp = path.with_extension("json.tmp");
            fs::write(&tmp, note.to_string()).and_then(|_| fs::rename(&tmp, &path)).map_err(|e| e.to_string())?;
            Ok(json!({"ok": true, "remembered": running}))
        }
        Request::ShareStop { site, cwd } => {
            let site = match site_commands(state, site.clone(), &cwd) {
                Ok((site, ..)) => site,
                Err(e) => match site {
                    Some(s) if state.commands.has_runs(&s) => s,
                    _ => return Err(e),
                },
            };
            let stopped = !state.commands.stop(&site, Some(commands::SHARE)).is_empty();
            Ok(json!({"ok": true, "site": site, "stopped": stopped}))
        }
    }
}

/// Where `RememberRunning` notes the commands to start again (D-040).
fn resume_file(paths: &Paths) -> PathBuf {
    paths.run_dir().join("resume.json")
}

/// A note older than this is not followed: it was not this restart's.
const RESUME_WITHIN_SECS: u64 = 600;

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// D-040: start again the commands `RememberRunning` noted just before this daemon's start (an
/// update or `devid setup`). The note is used once; an old one, a removed command or a site that
/// is gone is skipped. Never at login or after a crash: nothing writes the note then.
fn resume_commands(state: &State) {
    let path = resume_file(&state.paths);
    let Ok(text) = fs::read_to_string(&path) else { return };
    let note: Value = serde_json::from_str(&text).unwrap_or_default();
    if now_secs().saturating_sub(note["at"].as_u64().unwrap_or(0)) <= RESUME_WITHIN_SECS {
        start_noted(state, &note);
    }
    // Removed last: once it is gone, this restart's resume is done.
    let _ = fs::remove_file(&path);
}

fn start_noted(state: &State, note: &Value) {
    let config = state.config.lock().unwrap().clone();
    let sites = sites::resolve(&config);
    let on_demand = on_demand_sites(&config);
    for c in note["commands"].as_array().into_iter().flatten() {
        let (site, name) = (c["site"].as_str().unwrap_or_default(), c["name"].as_str().unwrap_or_default());
        // D-054: the next request starts an on-demand command.
        if on_demand.iter().any(|s| s.name == site && s.on_demand.as_deref() == Some(name)) {
            continue;
        }
        let saved = config.apps.get(site).and_then(|a| a.commands.iter().find(|x| x.name == name));
        if let (Some(saved), Some(s)) = (saved, sites.iter().find(|s| s.name == site)) {
            match state.commands.start(
                site,
                name,
                &saved.run,
                &s.path,
                &commands::site_vars(&state.paths, s),
                Some("started again after Devid restarted for an update"),
            ) {
                Ok(_) => eprintln!("devid: started {site} · {name} again after the restart"),
                Err(e) => eprintln!("devid: could not start {site} · {name} again: {e}"),
            }
        }
    }
}

/// A site's Share (D-037): null, or its state ("starting" until cloudflared prints the URL,
/// "running", "exited"), URL and log name.
fn share_state(state: &State, site: &str) -> Value {
    let run = state.commands.state(site, commands::SHARE);
    let log = commands::log_name(site, commands::SHARE);
    match run["state"].as_str() {
        Some("running") => {
            let url = fs::read_to_string(state.paths.log_dir().join(&log)).ok().and_then(|t| commands::share_url(&t));
            json!({"state": if url.is_some() { "running" } else { "starting" }, "url": url, "log": log})
        }
        Some("exited") => json!({"state": "exited", "url": null, "log": log}),
        _ => Value::Null,
    }
}

/// The port cloudflared reaches a shared site on: the site's own local port when Devid serves it
/// there (D-037), else 80 when pf forwards it to the web server, else the web server's port. On the
/// owner's Mac (2026-11-09) new direct connections to pf's redirect targets (8088, 8443) hung in
/// the kernel while :80 and a local port answered, so the redirect target is the last choice.
fn share_origin(local_port: Option<u16>, standard_ports: bool, http_port: u16) -> u16 {
    local_port.unwrap_or(if standard_ports { 80 } else { http_port })
}

/// An existing cloudflared (D-037: Devid does not download it). `DEVID_CLOUDFLARED` overrides it
/// for tests.
fn cloudflared() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("DEVID_CLOUDFLARED").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(p)).filter(|p| p.is_file());
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let name = format!("cloudflared{}", std::env::consts::EXE_SUFFIX);
    cloudflared_dirs(&crate::paths::user_home(), &path).into_iter().map(|d| d.join(&name)).find(|p| p.is_file())
}

/// Where `cloudflared` is looked for, in order: where its installer puts it (Homebrew's folders, or
/// on Windows its MSI's); the user's own bin folders, for a bare binary such as the official macOS
/// download; then the daemon's PATH. Under launchd that PATH holds only the system folders, so a
/// cloudflared that a terminal finds in ~/.local/bin was missed before; on Windows a running daemon
/// does not see what an installer adds to PATH.
fn cloudflared_dirs(home: &Path, path: &std::ffi::OsStr) -> Vec<PathBuf> {
    let installers = crate::platform::CLOUDFLARED_DIRS.iter().map(PathBuf::from);
    installers.chain([home.join(".local/bin"), home.join("bin")]).chain(std::env::split_paths(path)).collect()
}

/// A proxy site's dev server port held by a program Devid did not start (none of the site's
/// commands runs): a dev server on that port would only fail with EADDRINUSE in its log, so the
/// start reply says so first. Owner's case, 2026-11-09: an `npm start` left from a closed Terminal.
fn port_warning(state: &State, site: &str) -> Option<String> {
    let config = state.config.lock().unwrap().clone();
    let s = sites::resolve(&config).into_iter().find(|s| s.name == site)?;
    let ours = state.commands.running().iter().any(|(x, n)| x == site && n != commands::SHARE);
    (s.mode == Mode::Proxy && !ours && ports::in_use(s.upstream)).then(|| {
        let who = ports::holder(s.upstream).unwrap_or_else(|| "another program".into());
        format!(
            "port {} is already in use by {who}, which Devid did not start; a dev server on that port cannot start until it stops",
            s.upstream
        )
    })
}

/// The site `site` (or the one containing `cwd`), its folder and its saved commands.
fn site_commands(state: &State, site: Option<String>, cwd: &str) -> Result<(String, PathBuf, Vec<AppCommand>), String> {
    let config = state.config.lock().unwrap();
    let sites = sites::resolve(&config);
    let name = pick_site(&sites, site, cwd)?;
    let dir = sites.iter().find(|s| s.name == name).map(|s| s.path.clone()).unwrap_or_default();
    Ok((name.clone(), dir, config.apps.get(&name).map(|a| a.commands.clone()).unwrap_or_default()))
}

fn service_status(state: &State, name: &str, installed: bool) -> &'static str {
    match state.supervisor.state().get(name) {
        Some(ProcState::Running(_)) => "running",
        Some(ProcState::Starting) => "starting",
        Some(ProcState::Failed) => "failed",
        None if installed => "stopped",
        None => "not installed",
    }
}

fn php_list(state: &State) -> Value {
    let default = state.config.lock().unwrap().default_php.clone();
    let procs = state.supervisor.state();
    let versions: Vec<Value> = php::installed(&state.paths)
        .into_iter()
        .map(|v| {
            let (status, pid) = match procs.get(&php_service(&v)) {
                Some(ProcState::Running(pid)) => ("running", Some(*pid)),
                Some(ProcState::Starting) => ("starting", None),
                Some(ProcState::Failed) => ("failed", None),
                None => ("stopped", None),
            };
            let extensions: serde_json::Map<String, Value> = php::EXTENSIONS
                .iter()
                .map(|e| (e.to_string(), json!(php::extension_enabled(&state.paths, &v, e))))
                .collect();
            json!({"version": v, "default": v == default, "status": status, "pid": pid,
                   // php-fpm's socket, or on Windows the PHP pool's port (D-066).
                   "socket": cfg!(unix).then(|| php::socket(&state.paths, &v).display().to_string()),
                   "port": cfg!(windows).then(|| php::port(&v)),
                   "extensions": extensions,
                   "ini": php::etc(&state.paths, &v).join("php.ini").display().to_string()})
        })
        .collect();
    json!(versions)
}

/// Whether ports 80/443 really reach the running web server through pf (D-047). Another app can
/// switch pf off on loopback (`skip on lo0`, set by macOS Internet Sharing when OrbStack, Docker or
/// UTM adds a VM network), and then every site stops answering. None when there is no redirect or
/// the server is not running. Cached for 15 s, since the app and the TUI poll status.
fn standard_ports_ok(state: &State, config: &Config) -> Option<bool> {
    let running = matches!(state.supervisor.state().get(&config.server), Some(ProcState::Running(_)));
    if !running || !webserver::standard_ports(config, &state.paths) {
        return None;
    }
    let mut last = state.redirect_check.lock().unwrap();
    if let Some((_, ok)) = last.filter(|(at, _)| at.elapsed() < std::time::Duration::from_secs(15)) {
        return Some(ok);
    }
    // A server that has just (re)started may not accept yet; look twice before saying no.
    let ok = webserver::answers_on(80) || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        webserver::answers_on(80)
    };
    *last = Some((Instant::now(), ok));
    Some(ok)
}

/// Install PHP `version` from `from` (a build folder) or else from the release manifest
/// (downloaded, SHA-256-verified, unpacked). Restarts that version if it runs. Returns the full version.
/// `on_downloaded` runs once the release's archive is checked and unpacked.
fn install_php(
    state: &State,
    version: &str,
    from: Option<String>,
    manifest: Option<&Value>,
    on_downloaded: &dyn Fn(),
) -> Result<String, String> {
    php::check_supported(version).map_err(|e| e.to_string())?;
    let downloaded = from.is_none();
    let dir = match from {
        Some(from) => std::path::PathBuf::from(from),
        None => {
            let fetched;
            let manifest = match manifest {
                Some(m) => m,
                None => {
                    fetched = releases::fetch_manifest(&state.paths).map_err(|e| e.to_string())?;
                    &fetched
                }
            };
            let artifact = releases::artifact(manifest, "php", Some(version))
                .ok_or(format!("the release has no PHP {version} for this computer"))?;
            let dir = releases::download(&state.paths, &artifact).map_err(|e| e.to_string())?;
            on_downloaded();
            dir
        }
    };
    // A running master restarts on the new binaries; otherwise apply starts it if wanted.
    let result = state
        .supervisor
        .replace(&php_service(version), || php::install(&state.paths, version, &dir))
        .map_err(|e| e.to_string());
    if downloaded {
        // The files are copied into ~/.devid/php/<ver>; the unpacked download (~130 MB) is not needed.
        let _ = std::fs::remove_dir_all(&dir);
    }
    result?;
    let config = state.config.lock().unwrap();
    state.apply(&config)?;
    Ok(php::full_version(&state.paths, version).unwrap_or_default())
}

/// Install catalog extensions one after another, each verified and preflighted on its own, then
/// restart php-fpm once. One failing does not undo the others; the reply has a result per name.
fn install_extensions(state: &State, version: &str, names: &[String]) -> Result<Value, String> {
    if names.is_empty() {
        return Err("name at least one extension".into());
    }
    let manifest = releases::fetch_manifest(&state.paths).map_err(|e| e.to_string())?;
    let catalog = phpext::catalog(&manifest, version);
    let entry = |n: &str| catalog.iter().find(|e| e.name == n);
    {
        let mut job = state.ext_job.lock().unwrap();
        if job.is_some() {
            return Err("another extension install is running; wait for it to finish".into());
        }
        *job = Some(ExtJob {
            version: version.to_string(),
            total: names.len(),
            index: 0,
            name: String::new(),
            phase: "starting",
            done_bytes: 0,
            total_bytes: names.iter().filter_map(|n| entry(n)).map(|e| e.size).sum(),
            current: None,
            finished: 0,
        });
    }
    // Clears the job however this returns, so a failure never blocks the next install.
    struct Clear<'a>(&'a Mutex<Option<ExtJob>>);
    impl Drop for Clear<'_> {
        fn drop(&mut self) {
            *self.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
    }
    let _clear = Clear(&state.ext_job);
    let update = |f: &dyn Fn(&mut ExtJob)| {
        if let Some(job) = state.ext_job.lock().unwrap().as_mut() {
            f(job);
        }
    };
    let mut results = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let current = entry(name).map(|e| (releases::archive_path(&state.paths, &e.artifact), e.size));
        update(&|j| {
            j.index = i + 1;
            j.name = name.clone();
            j.phase = "downloading";
            j.current = current.clone();
        });
        let result = phpext::install(&state.paths, version, name, &manifest, &|| update(&|j| j.phase = "checking"));
        update(&|j| {
            j.done_bytes += j.current.take().map_or(0, |(_, size)| size);
            j.finished += 1;
        });
        results.push(match result {
            Ok(v) => json!({"name": name, "ok": true, "installed": v}),
            Err(e) => json!({"name": name, "ok": false, "error": e.to_string()}),
        });
    }
    let restarted = results.iter().any(|r| r["ok"] == true);
    if restarted {
        update(&|j| j.phase = "restarting");
        state.restart_php(version);
        names.iter().for_each(|name| phpext::delete_replaced(&state.paths, version, name));
    }
    Ok(json!({"ok": true, "version": version, "results": results, "restarted": restarted}))
}

/// Install a web server from `from` or else from the release manifest (Apache: the system httpd).
/// `on_downloaded` runs once the release's archive is checked and unpacked.
fn install_server(
    state: &State,
    server: &str,
    from: Option<String>,
    manifest: Option<&Value>,
    on_downloaded: &dyn Fn(),
) -> Result<(), String> {
    let downloaded = from.is_none() && server != "apache";
    let bin = match (from, server) {
        (Some(from), _) => Some(std::path::PathBuf::from(from)),
        (None, "apache") => None,
        (None, _) => {
            let fetched;
            let manifest = match manifest {
                Some(m) => m,
                None => {
                    fetched = releases::fetch_manifest(&state.paths).map_err(|e| e.to_string())?;
                    &fetched
                }
            };
            let artifact = releases::artifact(manifest, server, None)
                .ok_or(format!("the release has no {server} for this computer"))?;
            let dir = releases::download(&state.paths, &artifact).map_err(|e| e.to_string())?;
            on_downloaded();
            // The archive's `nginx` or `caddy`, `nginx.exe` or `caddy.exe` on Windows.
            Some(dir.join(format!("{server}{}", std::env::consts::EXE_SUFFIX)))
        }
    };
    // If it is the active server, it restarts on the new binary.
    let result = state
        .supervisor
        .replace(server, || webserver::install(&state.paths, server, bin.as_deref()))
        .map_err(|e| e.to_string());
    if let Some(unpacked) = bin.as_deref().filter(|_| downloaded).and_then(std::path::Path::parent) {
        let _ = std::fs::remove_dir_all(unpacked);
    }
    result?;
    let config = state.config.lock().unwrap();
    state.apply(&config)
}

/// Download Mailpit from the release (sha256 checked) and put it in place (D-049); a running Mailpit
/// restarts on the new binary.
fn install_mail(state: &State, manifest: Option<&Value>, on_downloaded: &dyn Fn()) -> Result<(), String> {
    let fetched;
    let manifest = match manifest {
        Some(m) => m,
        None => {
            fetched = releases::fetch_manifest(&state.paths).map_err(|e| e.to_string())?;
            &fetched
        }
    };
    let artifact = releases::artifact(manifest, "mailpit", None)
        .ok_or("Devid's release has no Mailpit for this computer yet; try again after the next runtime release")?;
    *state.mail_download.lock().unwrap() = Some((releases::archive_path(&state.paths, &artifact), artifact.size));
    let downloaded = releases::download(&state.paths, &artifact).map_err(|e| e.to_string());
    *state.mail_download.lock().unwrap() = None;
    let dir = downloaded?;
    on_downloaded();
    let new = dir.join(format!("mailpit{}", std::env::consts::EXE_SUFFIX));
    let result =
        state.supervisor.replace(mail::SERVICE, || mail::install(&state.paths, &new)).map_err(|e| e.to_string());
    let _ = fs::remove_dir_all(&dir);
    result.map(|_| ())
}

/// Mail requests that need a running Mailpit (D-049; the inbox, Phase 9 M6).
fn mail_request(req: Request, m: &crate::config::Mail) -> Result<Value, String> {
    let e = |what: &'static str| move |e: io::Error| format!("{what}: {e}");
    match req {
        Request::MailTest => {
            mail::send_test(m).map_err(e("test email"))?;
            Ok(json!({"ok": true, "to": "test@example.com", "inbox_url": mail::inbox_url(m)}))
        }
        Request::MailClear => mail::clear(m).map(|_| json!({"ok": true})).map_err(e("deleting the mail")),
        Request::MailList { query, unread, limit } => {
            let mut v =
                mail::list(m, &query, unread, limit.unwrap_or(200).clamp(1, 1000)).map_err(e("the mail list"))?;
            v["ok"] = json!(true);
            Ok(v)
        }
        Request::MailMessage { id } => {
            mail::message(m, &id).map(|v| json!({"ok": true, "message": v})).map_err(e("the message"))
        }
        Request::MailHeaders { id } => {
            mail::headers(m, &id).map(|v| json!({"ok": true, "headers": v})).map_err(e("the headers"))
        }
        Request::MailRaw { id } => {
            mail::raw(m, &id).map(|(raw, cut)| json!({"ok": true, "raw": raw, "cut": cut})).map_err(e("the source"))
        }
        Request::MailRead { ids, read } => {
            mail::mark_read(m, &ids, read).map(|_| json!({"ok": true})).map_err(e("marking the mail"))
        }
        Request::MailDelete { ids } => {
            mail::delete(m, &ids).map(|_| json!({"ok": true, "deleted": ids.len()})).map_err(e("deleting the mail"))
        }
        Request::MailSave { id, part } => {
            let dir = crate::paths::user_home().join("Downloads");
            let path = mail::save_part(m, &id, &part, &dir).map_err(e("saving the attachment"))?;
            Ok(json!({"ok": true, "path": path.display().to_string()}))
        }
        _ => unreachable!("only mail requests come here"),
    }
}

/// Whether `service` runs. The supervisor starts each service on its own thread, so a request right
/// after an install, `devid start` or `mail on` can find it still starting; wait for that, up to 5 s.
fn wait_running(state: &State, service: &str) -> bool {
    settled_running(|| state.supervisor.state().get(service).cloned(), Duration::from_secs(5))
}

/// Polls `state` until it is no longer starting or `limit` has passed; whether it then runs.
fn settled_running(state: impl Fn() -> Option<ProcState>, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    loop {
        match state() {
            Some(ProcState::Running(_)) => return true,
            Some(ProcState::Starting) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => return false,
        }
    }
}

/// Ports Mail may not take: Devid's own, and those sites use (local ports, dev servers).
fn mail_taken(config: &Config, sites: &[Site]) -> Vec<(u16, String)> {
    let mut taken = vec![
        (config.http_port, "Devid's HTTP port".to_string()),
        (config.https_port, "Devid's HTTPS port".to_string()),
        (config.dns_port, "Devid's DNS port".to_string()),
    ];
    for s in sites {
        if let Some(p) = s.port {
            taken.push((p, format!("the local port of {}.{}", s.name, config.tld)));
        }
        if s.mode == Mode::Proxy {
            taken.push((s.upstream, format!("the dev server port of {}.{}", s.name, config.tld)));
        }
    }
    for (engine, d) in databases(config) {
        if d.port != 0 {
            taken.push((d.port, format!("the port of Devid's {}", engine.label())));
        }
    }
    taken
}

/// The databases in config.toml (D-061), by engine; names Devid does not know are skipped.
fn databases(config: &Config) -> Vec<(Engine, crate::config::Database)> {
    config.databases.iter().filter_map(|(name, d)| Some((Engine::parse(name)?, d.clone()))).collect()
}

fn parse_engine(name: &str) -> Result<Engine, String> {
    Engine::parse(name)
        .ok_or_else(|| format!("unknown database {name:?}; Devid runs mysql, mariadb, postgresql, mongodb and valkey"))
}

/// An engine for a request about accounts, which Valkey has none of (D-073).
fn engine_with_accounts(name: &str) -> Result<Engine, String> {
    let engine = parse_engine(name)?;
    if engine.has_accounts() { Ok(engine) } else { Err(valkey::NO_ACCOUNTS.into()) }
}

/// The series Devid runs for `engine`, else the engine's default one.
fn db_series_in_use(state: &State, engine: Engine) -> String {
    let config = state.config.lock().unwrap();
    config
        .databases
        .get(engine.name())
        .map(|d| d.series.clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| engine.default_series().to_string())
}

/// Download a series' newest build from the database release (sha256 checked) and put it in place
/// (D-061); MongoDB brings mongosh along. The data stays, and a running server of that series
/// restarts on the new build. Returns the version.
fn install_db(
    state: &State,
    engine: Engine,
    series: &str,
    manifest: Option<&Value>,
    on_downloaded: &dyn Fn(),
) -> Result<String, String> {
    let fetched;
    let manifest = match manifest {
        Some(m) => m,
        None => {
            fetched = releases::fetch_db_manifest(&state.paths).map_err(|e| e.to_string())?;
            &fetched
        }
    };
    let build =
        releases::db_artifact(manifest, engine.name(), Some(series)).ok_or_else(|| {
            match releases::db_series(manifest, engine.name()) {
                offered if offered.is_empty() => {
                    format!("Devid's database release has no {} for this computer", engine.label())
                }
                offered => {
                    format!("{} {series} is not built for this computer; it has {}", engine.label(), offered.join(", "))
                }
            }
        })?;
    if engine == Engine::Mongodb && !db::mongosh(&state.paths).is_file() {
        install_mongosh(state, manifest, &|| {})?;
    }
    // A running server of the series restarts on the new build; another series' server stays.
    let in_use = state.config.lock().unwrap().databases.get(engine.name()).is_some_and(|d| d.series == series);
    fetch_db_build(state, engine.name(), &build, on_downloaded, |dir| {
        let put = || db::install(&state.paths, engine, series, dir, &build.version);
        if in_use { state.supervisor.replace(engine.service(), put) } else { put() }
    })?;
    // D-053: the engine's clients in ~/.devid/bin.
    install::link_clients(&state.paths, engine, true);
    Ok(build.version)
}

/// mongosh from the database release, which MongoDB needs for Devid's own accounts (D-061).
fn install_mongosh(state: &State, manifest: &Value, on_downloaded: &dyn Fn()) -> Result<(), String> {
    let build = releases::db_artifact(manifest, "mongosh", None)
        .ok_or("Devid's database release has no mongosh for this computer")?;
    fetch_db_build(state, "mongodb", &build, on_downloaded, |dir| {
        db::install_mongosh(&state.paths, dir, &build.version)
    })
}

/// Download one build of the database release (its progress in `db_download`), then put it in
/// place with `place`.
fn fetch_db_build(
    state: &State,
    engine: &str,
    build: &releases::Artifact,
    on_downloaded: &dyn Fn(),
    place: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<(), String> {
    *state.db_download.lock().unwrap() = Some((engine.into(), releases::archive_path(&state.paths, build), build.size));
    let downloaded = releases::download_db(&state.paths, build).map_err(|e| e.to_string());
    *state.db_download.lock().unwrap() = None;
    let dir = downloaded?;
    on_downloaded();
    let placed = place(&dir).map_err(|e| e.to_string());
    let _ = fs::remove_dir_all(&dir);
    placed
}

/// Ports a database may not take: Devid's own, Mail's, the sites' and the other databases'.
fn db_taken(config: &Config, sites: &[Site]) -> Vec<u16> {
    let mut taken: Vec<u16> = mail_taken(config, sites).into_iter().map(|(p, _)| p).collect();
    if config.mail.enabled {
        taken.extend([config.mail.port, mail::inbox_port(&config.mail)]);
    }
    taken
}

/// D-061: run `engine`'s server from now on. The series is installed and its data set up first
/// if needed, outside the config lock (MySQL's setup takes seconds); the first start picks its
/// port. Then it waits for the server to answer and gives Devid its own way in.
fn db_start(state: &State, engine: Engine, series: Option<String>) -> Result<Value, String> {
    let current = state.config.lock().unwrap().databases.get(engine.name()).cloned().unwrap_or_default();
    let series = series
        .or_else(|| Some(current.series.clone()).filter(|s| !s.is_empty()))
        .unwrap_or_else(|| engine.default_series().to_string());
    if !db::installed(&state.paths, engine, &series) {
        install_db(state, engine, &series, None, &|| {})?;
    }
    db::init(&state.paths, engine, &series).map_err(|e| format!("setting up {}'s data: {e}", engine.label()))?;
    let running = matches!(state.supervisor.state().get(engine.service()), Some(ProcState::Running(_)));
    state.paused.lock().unwrap().remove(engine.service());
    let reply = state.mutate(|c, sites| {
        let taken = db_taken(c, sites);
        let d = c.databases.entry(engine.name().into()).or_default();
        if d.port == 0 {
            d.port = db::pick_port(engine, &taken, ports::in_use)
                .ok_or_else(|| format!("no free port from {} on for {}", engine.usual_port(), engine.label()))?;
        } else if !running && ports::in_use(d.port) {
            let who = ports::holder(d.port).unwrap_or_else(|| "another program".into());
            return Err(format!("{}'s port {} is in use by {who}", engine.label(), d.port));
        }
        db::check_socket(&state.paths, engine, d.port)?;
        d.series = series.clone();
        d.enabled = true;
        Ok(json!({"ok": true, "engine": engine.name(), "series": d.series, "port": d.port}))
    })?;
    let port = reply["port"].as_u64().map_or(0, |p| p as u16);
    if !settled_running(|| state.supervisor.state().get(engine.service()).cloned(), Duration::from_secs(120)) {
        return Err(db_failure(state, engine));
    }
    db::bootstrap(&state.paths, engine, &series, port)
        .map_err(|e| format!("{} runs, but Devid could not set up its own account: {e}", engine.label()))?;
    let mut reply = reply;
    reply["version"] = json!(db::version(&state.paths, engine, &series));
    let sock = db::socket(&state.paths, engine, port);
    reply["socket"] = json!(db::socket_fits(&sock).then(|| sock.display().to_string()));
    Ok(reply)
}

/// D-073: Valkey's memory limit, or a new one. A running server takes it without a restart, and the
/// next start reads it from the settings file, which `mutate` has written by then.
fn db_memory(state: &State, engine: Engine, megabytes: Option<u32>) -> Result<Value, String> {
    if engine != Engine::Valkey {
        return Err(format!("only Valkey has a memory limit to change, not {}", engine.label()));
    }
    if let Some(mb) = megabytes.filter(|mb| !valkey::MEMORY_RANGE.contains(mb)) {
        let (min, max) = valkey::MEMORY_RANGE.into_inner();
        return Err(format!("{mb}: use a limit from {min} to {max} MB"));
    }
    let not_yet = || format!("Valkey has not run yet; `devid db start {}` starts it", engine.name());
    let limit = |d: &crate::config::Database| d.memory.unwrap_or(valkey::MEMORY_MB);
    let running = matches!(state.supervisor.state().get(engine.service()), Some(ProcState::Running(_)));
    let reply = match megabytes {
        Some(mb) => state.mutate(|c, _| {
            let d = c.databases.get_mut(engine.name()).filter(|d| d.port != 0).ok_or_else(not_yet)?;
            let changed = limit(d) != mb;
            d.memory = (mb != valkey::MEMORY_MB).then_some(mb);
            Ok(json!({"port": d.port, "memory": mb, "changed": changed}))
        })?,
        None => {
            let config = state.config.lock().unwrap();
            let d = config.databases.get(engine.name()).filter(|d| d.port != 0).ok_or_else(not_yet)?;
            json!({"port": d.port, "memory": limit(d), "changed": false})
        }
    };
    let port = reply["port"].as_u64().map_or(0, |p| p as u16);
    if running && let Some(mb) = megabytes {
        valkey::set_memory(port, mb).map_err(|e| {
            format!("the limit is saved, but Valkey did not take it: {e}; `devid restart valkey` restarts it with it")
        })?;
    }
    let used = if running { valkey::health(&state.paths, port).ok().map(|h| h.used) } else { None };
    Ok(json!({"ok": true, "engine": engine.name(), "memory": reply["memory"], "changed": reply["changed"],
              "running": running, "used": used}))
}

/// The names of the sites, which begin what each site keeps in Valkey (D-073).
fn site_names(state: &State) -> BTreeSet<String> {
    let config = state.config.lock().unwrap().clone();
    sites::resolve(&config).into_iter().map(|s| s.name).collect()
}

/// Why a database did not start: Valkey's damaged data, or the end of its log.
fn db_failure(state: &State, engine: Engine) -> String {
    let series = db_series_in_use(state, engine);
    if let Some(why) = (engine == Engine::Valkey).then(|| valkey::damaged(&state.paths, &series)).flatten() {
        return why;
    }
    let log = db::log(&state.paths, engine);
    let text = fs::read_to_string(&log).unwrap_or_default();
    let lines: Vec<&str> = text.lines().rev().take(6).collect();
    let tail: Vec<&str> = lines.into_iter().rev().collect();
    format!("{} did not start; the end of {}:\n{}", engine.label(), log.display(), tail.join("\n"))
}

/// The series and port of `engine`'s running server, for account and database requests (D-061).
fn db_running(state: &State, engine: Engine) -> Result<(String, u16), String> {
    let d = state.config.lock().unwrap().databases.get(engine.name()).cloned().unwrap_or_default();
    if !d.enabled || d.port == 0 {
        return Err(format!("{} is not on; `devid db start {}` starts it", engine.label(), engine.name()));
    }
    if !settled_running(|| state.supervisor.state().get(engine.service()).cloned(), Duration::from_secs(10)) {
        return Err(format!("{} is not running; `devid start {}` starts it", engine.label(), engine.service()));
    }
    Ok((d.series, d.port))
}

/// The databases and the progress of a `devid new` job (D-063).
struct JobHost<'a> {
    state: &'a State,
    /// The account the job made, so a failure can say it is there.
    account: Mutex<Option<(Engine, String)>>,
    /// The environment the job's tools get.
    env: commands::Env,
}

impl newproject::Host for JobHost<'_> {
    fn database(&self, engine: Engine) -> Result<(String, u16), String> {
        if let Ok(running) = db_running(self.state, engine) {
            return Ok(running);
        }
        db_start(self.state, engine, None)?;
        db_running(self.state, engine)
    }

    fn add_account(&self, engine: Engine, name: &str) -> Result<String, String> {
        let (series, port) = db_running(self.state, engine)?;
        let admin = db::Admin::new(&self.state.paths, engine, &series, port);
        if admin.users().map_err(|e| e.to_string())?.iter().any(|u| u == name) {
            return Err(format!(
                "{} has an account {name} already; pick another project name, or remove it with \
                 `devid db user remove {} {name}`",
                engine.label(),
                engine.name()
            ));
        }
        let password = db::password();
        admin.add_user(name, Some(name), &password, false).map_err(|e| e.to_string())?;
        *self.account.lock().unwrap() = Some((engine, name.to_string()));
        Ok(password)
    }

    fn step(&self, label: &str) {
        if let Some(job) = self.state.new_job.lock().unwrap().as_mut() {
            job.start(label);
        }
    }

    fn node_for(&self, range: &str) -> Option<node::Picked> {
        nodes::fitting(self.state, &self.env, range)
    }

    fn needs_node(&self, range: &str, found: Option<String>) {
        if let Some(job) = self.state.new_job.lock().unwrap().as_mut() {
            job.needs_node = Some(json!({"range": range, "found": found}));
        }
    }

    fn needs_tool(&self, pm: newproject::Pm, found: Option<(String, &'static str)>) {
        if let Some(job) = self.state.new_job.lock().unwrap().as_mut() {
            (job.needs_tool, job.tool_found) = (Some(pm.name()), found);
        }
    }

    fn devids_pnpm(&self) -> Option<PathBuf> {
        let tool = node::Tool::Pnpm;
        tool.installed(&self.state.paths).then(|| tool.dir(&self.state.paths))
    }
}

/// A template's options in `devid new`: `--db`, `--kit`, `--multisite` (D-065), `--pm` (D-072) and
/// `--valkey` (D-073).
struct Choices<'a> {
    db: Option<&'a str>,
    kit: Option<&'a str>,
    multisite: Option<&'a str>,
    pm: Option<&'a str>,
    valkey: bool,
}

/// `devid new` (D-063): check everything that can be checked first, run the template's steps,
/// then serve the folder (parked folders serve it already; elsewhere it is linked), pin its PHP
/// and save its commands.
fn new_project(
    state: &State,
    template: &str,
    name: &str,
    path: Option<String>,
    php_version: Option<String>,
    choices: Choices,
) -> Result<Value, String> {
    let t = newproject::find(template)?;
    newproject::check_name(name)?;
    let (kit, engine, sqlite) = newproject::choose(t, choices.kit, choices.db)?;
    let multisite = newproject::multisite(t, choices.multisite)?;
    let pm = newproject::package_manager(t, choices.pm)?;
    newproject::check_valkey(t, choices.valkey)?;
    let config = state.config.lock().unwrap().clone();
    if let Some(engine) = engine {
        t.check_series(engine, &db_series_in_use(state, engine))?;
    }
    if let Some(s) = sites::resolve(&config).into_iter().find(|s| s.name == name) {
        return Err(format!("a site named {name} exists already ({}); pick another name", s.path.display()));
    }
    let dir = match path {
        Some(p) => PathBuf::from(p),
        None => match config.parked.first() {
            Some(parked) => Path::new(parked).join(name),
            None => {
                return Err("no parked folder to put the project in; park one (`devid park ~/Sites`) or pass \
                            --path"
                    .into());
            }
        },
    };
    newproject::check_dir(&dir)?;
    let parent = dir.parent().ok_or("the project folder has no parent")?.to_path_buf();
    let parked = config.parked.iter().any(|p| Path::new(p) == parent);
    if parked && dir.file_name().is_some_and(|f| f != name) {
        return Err(format!(
            "a folder in the parked folder {} is served under its own name; name the folder {name}",
            parent.display()
        ));
    }
    if t.node.is_some() && php_version.is_some() {
        return Err(format!("{} uses no PHP; leave out --php", t.label));
    }
    let version = php_version.clone().unwrap_or_else(|| config.default_php.clone());
    if t.key != "static" && t.node.is_none() {
        php::check_supported(&version).map_err(|e| e.to_string())?;
        if !php::installed(&state.paths).contains(&version) {
            return Err(format!("PHP {version} is not installed; run `devid php install {version}`"));
        }
        if !install::composer_phar(&state.paths).is_file() {
            return Err("composer.phar is missing; `devid setup` downloads it".into());
        }
    }
    let host_name = format!("{name}.{}", config.tld);
    let url = webserver::site_url(&config, &state.paths, &host_name);
    let options = newproject::Options {
        template: t.key,
        name: name.to_string(),
        dir: dir.clone(),
        php: version.clone(),
        kit,
        db: engine,
        sqlite,
        host: host_name,
        url: url.clone(),
        mail: config.mail.enabled.then_some(config.mail.port),
        mail_port: config.mail.port,
        port: match t.node {
            Some(app) => Some(free_dev_port(&config, app.port)?),
            None => None,
        },
        multisite,
        pm,
        valkey: choices.valkey,
    };
    let log = state.paths.log_dir().join(format!("new-{name}.log"));
    {
        let mut job = state.new_job.lock().unwrap();
        if let Some(running) = job.as_ref().filter(|j| !j.done) {
            return Err(format!("Devid is making {} already; one project at a time", running.name));
        }
        fs::create_dir_all(state.paths.log_dir()).map_err(|e| e.to_string())?;
        fs::write(&log, "").map_err(|e| format!("{}: {e}", log.display()))?;
        *job = Some(newproject::Job::new(&options, log.clone()));
    }
    let (env, warnings, _) = state.commands.env_for(None, &parent);
    let host = JobHost { state, account: Mutex::new(None), env: env.clone() };
    let runner = newproject::Runner::new(&state.paths, &version, env.clone(), log.clone());
    for warning in &warnings {
        runner.note(warning);
    }
    let made = newproject::run(&options, &runner, &host).and_then(|made| {
        state.mutate(|c, _| {
            if !parked {
                c.links.insert(name.to_string(), dir.display().to_string());
            }
            if php_version.is_some() {
                c.isolated.insert(name.to_string(), version.clone());
            }
            for (cmd, run) in &made.commands {
                let app = c.apps.entry(name.to_string()).or_default();
                if !app.commands.iter().any(|x| x.name == *cmd) {
                    app.commands.push(AppCommand { name: cmd.clone(), run: run.clone() });
                }
            }
            // D-054: a Node.js site is served from its dev server, which its first visit starts.
            if let (Some(node), Some(port)) = (t.node, options.port) {
                let app = c.apps.entry(name.to_string()).or_default();
                app.preset = Some(node.preset.to_string());
                app.upstream = Some(port);
                app.on_demand = Some("dev".into());
            }
            // D-072: made on a Node.js that is not the default, which its commands need too.
            if let Some(series) = &made.node {
                c.node.sites.insert(name.to_string(), series.clone());
            }
            Ok(json!({}))
        })?;
        Ok(made)
    });
    let reply = made.map(|made| {
        let account = made.account.as_ref().map(|(engine, user, password)| {
            json!({"engine": engine.name(), "label": engine.label(), "name": user, "database": user,
                   "password": password})
        });
        json!({
            "ok": true,
            "template": t.key,
            "name": name,
            "path": dir.display().to_string(),
            "url": url,
            "php": if t.node.is_some() { Value::Null } else { json!(version) },
            "port": options.port,
            "linked": !parked,
            "account": account,
            // The port of the Valkey it uses for its cache, queue and sessions (D-073).
            "valkey": made.valkey,
            "admin": made.admin.as_ref().map(|(user, password)| json!({"user": user, "password": password})),
            "commands": made.commands.iter().map(|(n, r)| json!({"name": n, "run": r})).collect::<Vec<_>>(),
            // What its commands run on (D-072).
            "node": t.node.map(|_| {
                let config = state.config.lock().unwrap().node.clone();
                let look = node::Look::new(&state.paths, env.clone());
                node::choice_json(&node::choose(&state.paths, &config, Some(name), &dir, &look))
            }),
            "notes": made.notes,
            "log": log.display().to_string(),
        })
    });
    let reply = reply.map_err(|e| {
        let mut left = Vec::new();
        if dir.exists() {
            left.push(format!("the folder {} (remove it with `rm -rf {}`)", dir.display(), dir.display()));
        }
        if let Some((engine, user)) = host.account.lock().unwrap().as_ref() {
            left.push(format!(
                "the {} account {user} and its database (`devid db user remove {} {user}` removes the account)",
                engine.label(),
                engine.name()
            ));
        }
        match left.is_empty() {
            true => e,
            false => format!("{e}\n\nWhat was made stays: {}.", left.join("; ")),
        }
    });
    if let Some(job) = state.new_job.lock().unwrap().as_mut() {
        job.finish(&reply);
    }
    reply
}

/// A dev server port for a new Node.js site: its framework's usual port or the next one that no
/// program listens on and no site or Devid service uses.
fn free_dev_port(config: &Config, usual: u16) -> Result<u16, String> {
    let sites = sites::resolve(config);
    let mut taken: BTreeSet<u16> = [config.http_port, config.https_port, config.dns_port].into();
    taken.extend(sites.iter().filter_map(|s| s.dev_port()));
    taken.extend(sites.iter().filter_map(|s| s.port));
    if config.mail.enabled {
        taken.extend([config.mail.port, config.mail.port.saturating_add(1)]);
    }
    taken.extend(config.databases.values().map(|d| d.port).filter(|p| *p != 0));
    (usual..usual.saturating_add(100))
        .find(|p| !taken.contains(p) && !ports::in_use(*p))
        .ok_or_else(|| format!("no free port from {usual} for the dev server"))
}

/// Refuse an account the server does not have, before any SQL fails on it.
fn has_account(admin: &db::Admin, engine: Engine, name: &str) -> Result<(), String> {
    match admin.users().map_err(|e| e.to_string())?.iter().any(|u| u == name) {
        true => Ok(()),
        false => {
            Err(format!("{} has no account {name}; `devid db user list {}` lists them", engine.label(), engine.name()))
        }
    }
}

/// A password the user gave (checked), or a generated one.
fn chosen_password(password: Option<String>) -> Result<String, String> {
    match password {
        Some(p) => db::check_password(&p).map(|_| p),
        None => Ok(db::password()),
    }
}

/// The `.env` lines of `name`'s account, from the passwords Devid set (D-061). The main account has
/// none unless Devid gave it one, except on MongoDB.
fn db_env(state: &State, engine: Engine, series: &str, port: u16, name: &str) -> Result<Vec<String>, String> {
    let accounts = db::read_accounts(&state.paths, engine, series).unwrap_or_default();
    match accounts.users.get(name) {
        Some(a) => Ok(db::env_lines(engine, port, name, &a.password, a.database.as_deref())),
        None if name == db::main_account(engine) && engine != Engine::Mongodb => {
            Ok(db::env_lines(engine, port, name, "", None))
        }
        None => Err(format!(
            "Devid does not know {name}'s password; `devid db user password {} {name}` gives it a new one",
            engine.name()
        )),
    }
}

/// Each engine's server for `status` (D-061): the series in use, its port and state, and the
/// installed series. With `health`, also what a running Valkey holds and a warning (D-073); `status` runs
/// every few seconds while the app is open, so it does not ask for that.
fn db_status(state: &State, config: &Config, health: bool) -> Value {
    let procs = state.supervisor.state();
    let paused = state.paused.lock().unwrap().clone();
    let download = state.db_download.lock().unwrap().clone();
    let list: Vec<Value> = db::ENGINES
        .iter()
        .map(|&engine| {
            let d = config.databases.get(engine.name()).cloned().unwrap_or_default();
            let series = (!d.series.is_empty()).then_some(d.series.clone());
            let installed = series.as_ref().is_some_and(|s| db::installed(&state.paths, engine, s));
            let (status, pid) = match procs.get(engine.service()) {
                _ if !d.enabled => ("off", None),
                _ if !installed => ("not installed", None),
                Some(ProcState::Running(pid)) => ("running", Some(*pid)),
                Some(ProcState::Starting) => ("starting", None),
                Some(ProcState::Failed) => ("failed", None),
                None if paused.contains(engine.service()) => ("paused", None),
                None => ("stopped", None),
            };
            let error = (status == "failed").then(|| match ports::in_use(d.port) {
                true => format!(
                    "port {} is in use by {}",
                    d.port,
                    ports::holder(d.port).unwrap_or_else(|| "another program".into())
                ),
                false => series
                    .as_ref()
                    .filter(|_| engine == Engine::Valkey)
                    .and_then(|s| valkey::damaged(&state.paths, s))
                    .unwrap_or_else(|| {
                        format!("{} keeps stopping; see {}", engine.label(), db::log(&state.paths, engine).display())
                    }),
            });
            let now = (health && engine == Engine::Valkey && status == "running")
                .then(|| valkey::health(&state.paths, d.port).ok())
                .flatten();
            let sock = db::socket(&state.paths, engine, d.port);
            json!({
                "engine": engine.name(), "label": engine.label(), "series": series, "enabled": d.enabled,
                "port": (d.port != 0).then_some(d.port),
                "version": series.as_ref().and_then(|s| db::version(&state.paths, engine, s)),
                "state": status, "pid": pid, "error": error,
                "warning": now.as_ref().and_then(|h| h.warning.clone()),
                "memory": (engine == Engine::Valkey)
                    .then(|| json!({"limit": d.memory.unwrap_or(valkey::MEMORY_MB), "used": now.as_ref().map(|h| h.used),
                                    "raise": now.as_ref().and_then(|h| h.raise)})),
                "names": now.as_ref().map(|h| h.names),
                "socket": (d.port != 0 && db::socket_fits(&sock)).then(|| sock.display().to_string()),
                "installed": db::installed_series(&state.paths, engine),
                "data": series.as_ref().map(|s| db::data(&state.paths, engine, s).display().to_string()),
                "download": download.as_ref().filter(|(e, _, _)| e == engine.name())
                    .map(|(_, path, size)| json!({"got": arrived(&Some((path.clone(), *size)), true), "size": size})),
            })
        })
        .collect();
    json!(list)
}

/// Whether Devid's commands are on PATH for new terminals (D-053): `on` when every startup file of
/// the login shell has the PATH line; each file, and the commands in `~/.devid/bin`.
fn terminal_status(paths: &Paths) -> Value {
    let files: Vec<Value> = install::rc_files()
        .iter()
        .map(|rc| json!({"file": rc.display().to_string(), "has_line": install::rc_has_line(paths, rc)}))
        .collect();
    json!({
        "on": files.iter().all(|f| f["has_line"] == true),
        "files": files,
        "bin": install::bin_dir(paths).display().to_string(),
        "commands": install::commands().into_iter().chain(install::linked_clients(paths)).map(String::from)
            .chain(install::linked_node(paths)).collect::<Vec<_>>(),
    })
}

/// Mail's settings and state for `status` (D-049). While Mailpit runs, the message and unread counts
/// and the newest message (D-050) come from Mailpit itself.
fn mail_status(state: &State, config: &Config) -> Value {
    let m = &config.mail;
    let installed = mail::installed(&state.paths);
    let paused = state.paused.lock().unwrap().contains(mail::SERVICE);
    let (status, pid) = match state.supervisor.state().get(mail::SERVICE) {
        _ if !m.enabled => ("off", None),
        _ if !installed => ("not installed", None),
        Some(ProcState::Running(pid)) => ("running", Some(*pid)),
        Some(ProcState::Starting) => ("starting", None),
        Some(ProcState::Failed) => ("failed", None),
        None if paused => ("paused", None),
        None => ("stopped", None),
    };
    let summary = if status == "running" { mail::summary(m) } else { None };
    // Why it failed: most often another program on one of its ports.
    let error = (status == "failed").then(|| {
        [m.port, mail::inbox_port(m)]
            .into_iter()
            .find(|p| ports::in_use(*p))
            .map(|p| format!("port {p} is in use by {}", ports::holder(p).unwrap_or_else(|| "another program".into())))
            .unwrap_or_else(|| format!("Mailpit keeps stopping; see {}", mail::log(&state.paths).display()))
    });
    let download = state.mail_download.lock().unwrap().clone();
    json!({
        "enabled": m.enabled, "installed": installed, "state": status, "pid": pid,
        "version": mail::version(&state.paths),
        "port": m.port, "inbox_port": mail::inbox_port(m), "inbox_url": mail::inbox_url(m),
        "keep": m.keep, "php_mail": m.php_mail, "notify": m.notify,
        "total": summary.as_ref().map(|s| s["total"].clone()),
        "unread": summary.as_ref().map(|s| s["unread"].clone()),
        "latest": summary.as_ref().and_then(mail::latest),
        "error": error,
        "download": download.map(|d| json!({"got": arrived(&Some(d.clone()), true), "size": d.1})),
    })
}

/// `update`: newer PHP, web servers and catalog extensions in the release; installs them unless
/// `check`. The periodic check (D-028) runs it with `check` on.
fn find_updates(state: &State, check: bool) -> Result<Value, String> {
    let manifest = releases::fetch_manifest(&state.paths).map_err(|e| e.to_string())?;
    let (mut plan, mut unknown) = plan_updates(state, &manifest);
    // D-061: the database release only once a database is installed.
    let any_db = db::ENGINES.iter().any(|&e| !db::installed_series(&state.paths, e).is_empty());
    let db_manifest = match any_db {
        true => match releases::fetch_db_manifest(&state.paths) {
            Ok(m) => {
                plan_db_updates(state, &m, &mut plan, &mut unknown);
                Some(m)
            }
            Err(e) => {
                unknown.push(format!("databases (Devid's database release: {e})"));
                None
            }
        },
        false => None,
    };
    // D-072: and Node.js's list only once Devid installed a Node.js, Bun or pnpm.
    let node_manifest = match node::any_installed(&state.paths) {
        true => match releases::fetch_node_manifest(&state.paths) {
            Ok(m) => {
                nodes::plan_updates(state, &m, &mut plan, &mut unknown);
                Some(m)
            }
            Err(e) => {
                unknown.push(format!("Node.js (Devid's list of versions: {e})"));
                None
            }
        },
        false => None,
    };
    let changes: Vec<Value> = plan.iter().map(|p| p.change.clone()).collect();
    if !check && !plan.is_empty() {
        apply_updates(state, &manifest, db_manifest.as_ref(), node_manifest.as_ref(), plan)?;
    }
    Ok(json!({"ok": true, "changes": changes, "unknown": unknown, "applied": !check, "release": manifest["tag"],
              "db_release": db_manifest.as_ref().map(|m| m["tag"].clone())}))
}

/// One change `update` makes: its line for the reply (with the download `size`), the archive it
/// downloads (path and size, for progress) and the install.
struct Planned {
    change: Value,
    download: Option<(std::path::PathBuf, u64)>,
    install: Install,
}

enum Install {
    Php(String),
    /// A catalog extension of a PHP version, reinstalled from the release.
    Ext(String, String),
    /// A catalog extension the release no longer has, after its PHP was updated.
    RemoveExt(String, String),
    Server(&'static str),
    Mail,
    /// A database series' newer build (D-061); its data stays.
    Db(Engine, String),
    Mongosh,
    /// A Node.js series, Bun, pnpm or Corepack (D-072).
    Node(node::Tool),
}

/// What is newer in the release, in the order `update` installs it: each PHP version, then its
/// catalog extensions whose archive changed (a new version, or a rebuild for a new PHP or OpenSSL);
/// one the release no longer offers stays, unless its PHP was updated: it was built for the old
/// PHP, so it is removed. Then nginx and Caddy. `unknown`: installed, version unreadable (e.g. the
/// probe timed out), never treated as older, which would offer and run a needless reinstall.
fn plan_updates(state: &State, manifest: &Value) -> (Vec<Planned>, Vec<String>) {
    let (mut plan, mut unknown) = (Vec::new(), Vec::new());
    let archive = |a: &releases::Artifact| Some((releases::archive_path(&state.paths, a), a.size));
    for version in php::installed(&state.paths) {
        let Some(a) = releases::artifact(manifest, "php", Some(&version)) else { continue };
        let Some(current) = php::full_version(&state.paths, &version) else {
            unknown.push(format!("php {version}"));
            continue;
        };
        let php_updated = releases::newer(&a.version, &current);
        if php_updated {
            plan.push(Planned {
                change: json!({"what": format!("php {version}"), "from": current, "to": a.version, "size": a.size}),
                download: archive(&a),
                install: Install::Php(version.clone()),
            });
        }
        let catalog = phpext::catalog(manifest, &version);
        for ext in phpext::installed(&state.paths, &version) {
            let what = format!("{} for php {version}", ext.name);
            match catalog.iter().find(|e| e.name == ext.name) {
                Some(e) if e.artifact.sha256 != ext.sha256 => {
                    let to =
                        if e.version == ext.version { format!("{} (new build)", e.version) } else { e.version.clone() };
                    plan.push(Planned {
                        change: json!({"what": what, "from": ext.version, "to": to, "size": e.size}),
                        download: Some((releases::archive_path(&state.paths, &e.artifact), e.size)),
                        install: Install::Ext(version.clone(), ext.name),
                    });
                }
                None if php_updated => plan.push(Planned {
                    change: json!({"what": what, "from": ext.version, "to": "removed (not in this release)", "size": 0}),
                    download: None,
                    install: Install::RemoveExt(version.clone(), ext.name),
                }),
                _ => {}
            }
        }
    }
    for server in ["nginx", "caddy"] {
        if !webserver::installed(&state.paths, server) {
            continue;
        }
        let Some(a) = releases::artifact(manifest, server, None) else { continue };
        let Some(current) = webserver::installed_version(&state.paths, server) else {
            unknown.push(server.to_string());
            continue;
        };
        if releases::newer(&a.version, &current) {
            plan.push(Planned {
                change: json!({"what": server, "from": current, "to": a.version, "size": a.size}),
                download: archive(&a),
                install: Install::Server(server),
            });
        }
    }
    // Mailpit (D-049), once Mail has installed it.
    if mail::installed(&state.paths)
        && let Some(a) = releases::artifact(manifest, "mailpit", None)
    {
        match mail::version(&state.paths) {
            None => unknown.push("mailpit".to_string()),
            Some(current) if releases::newer(&a.version, &current) => plan.push(Planned {
                change: json!({"what": "mailpit", "from": current, "to": a.version, "size": a.size}),
                download: archive(&a),
                install: Install::Mail,
            }),
            Some(_) => {}
        }
    }
    (plan, unknown)
}

/// Newer builds of the installed database series and of mongosh, in the database release (D-061).
/// A newer series (MySQL 9.7 after 8.4) is never offered: moving data across series is a dump and
/// restore.
fn plan_db_updates(state: &State, manifest: &Value, plan: &mut Vec<Planned>, unknown: &mut Vec<String>) {
    for engine in db::ENGINES {
        for series in db::installed_series(&state.paths, engine) {
            let Some(a) = releases::db_artifact(manifest, engine.name(), Some(&series)) else { continue };
            let what = format!("{} {series}", engine.name());
            match db::version(&state.paths, engine, &series) {
                None => unknown.push(what),
                Some(current) if releases::newer(&a.version, &current) => plan.push(Planned {
                    change: json!({"what": what, "from": current, "to": a.version, "size": a.size}),
                    download: Some((releases::archive_path(&state.paths, &a), a.size)),
                    install: Install::Db(engine, series),
                }),
                Some(_) => {}
            }
        }
    }
    if db::mongosh(&state.paths).is_file()
        && let Some(a) = releases::db_artifact(manifest, "mongosh", None)
    {
        match db::mongosh_version(&state.paths) {
            None => unknown.push("mongosh".into()),
            Some(current) if releases::newer(&a.version, &current) => plan.push(Planned {
                change: json!({"what": "mongosh", "from": current, "to": a.version, "size": a.size}),
                download: Some((releases::archive_path(&state.paths, &a), a.size)),
                install: Install::Mongosh,
            }),
            Some(_) => {}
        }
    }
}

/// Installs `plan` in order, one at a time, with its progress in `update_job`. php-fpm restarts
/// after a version's extensions change. The first failure stops it; what was installed stays.
fn apply_updates(
    state: &State,
    manifest: &Value,
    db_manifest: Option<&Value>,
    node_manifest: Option<&Value>,
    plan: Vec<Planned>,
) -> Result<(), String> {
    *state.update_job.lock().unwrap() = Some(UpdateJob {
        items: plan.iter().map(|p| p.change.clone()).collect(),
        index: 0,
        phase: "starting",
        current: None,
        done_bytes: 0,
        total_bytes: plan.iter().filter_map(|p| p.download.as_ref()).map(|d| d.1).sum(),
        finished: 0,
        state: "running",
        error: None,
    });
    let update = |f: &dyn Fn(&mut UpdateJob)| {
        if let Some(job) = state.update_job.lock().unwrap().as_mut() {
            f(job);
        }
    };
    let installing = || update(&|j| j.phase = "installing");
    let ext_version = |p: Option<&Planned>| match p.map(|p| &p.install) {
        Some(Install::Ext(v, _) | Install::RemoveExt(v, _)) => Some(v.clone()),
        _ => None,
    };
    let mut result = Ok(());
    for (i, p) in plan.iter().enumerate() {
        if let Some((path, _)) = &p.download {
            // A leftover archive from an earlier try would count as already downloaded.
            let _ = std::fs::remove_file(path);
        }
        update(&|j| {
            j.index = i;
            j.phase = if p.download.is_some() { "downloading" } else { "installing" };
            j.current = p.download.clone();
        });
        result = match &p.install {
            Install::Php(version) => install_php(state, version, None, Some(manifest), &installing).map(|_| ()),
            // Windows cannot replace or delete a DLL php-cgi has loaded, so each change stops PHP.
            Install::Ext(version, name) => windows_stops(state, version, || {
                phpext::install(&state.paths, version, name, manifest, &installing).map(|_| ())
            }),
            Install::RemoveExt(version, name) => {
                windows_stops(state, version, || phpext::remove(&state.paths, version, name))
            }
            Install::Server(server) => install_server(state, server, None, Some(manifest), &installing),
            Install::Mail => install_mail(state, Some(manifest), &installing),
            Install::Db(engine, series) => install_db(state, *engine, series, db_manifest, &installing).map(|_| ()),
            Install::Mongosh => match db_manifest {
                Some(m) => install_mongosh(state, m, &installing),
                None => Err("Devid's database release could not be read".into()),
            },
            Install::Node(tool) => match node_manifest {
                Some(m) => nodes::update(state, tool, m, &installing),
                None => Err("Devid's list of Node.js versions could not be read".into()),
            },
        };
        if result.is_ok()
            && !cfg!(windows)
            && let Some(version) = ext_version(Some(p)).filter(|v| ext_version(plan.get(i + 1)).as_ref() != Some(v))
        {
            update(&|j| j.phase = "restarting");
            state.restart_php(&version);
        }
        if result.is_err() {
            break;
        }
        update(&|j| {
            j.done_bytes += j.current.take().map_or(0, |(_, size)| size);
            j.finished += 1;
        });
    }
    let error = result.as_ref().err().cloned();
    update(&|j| {
        j.state = if error.is_some() { "failed" } else { "done" };
        j.error = error.clone();
    });
    result
}

/// Runs `change` on PHP `version`'s extensions, with its php-cgi stopped on Windows and started
/// again after it; on Unix php-fpm restarts once after a version's changes instead.
fn windows_stops(state: &State, version: &str, change: impl FnOnce() -> io::Result<()>) -> Result<(), String> {
    let result = match cfg!(windows) {
        true => state.supervisor.replace_on(&php_service(version), |_| php::spec(&state.paths, version), change),
        false => change(),
    };
    result.map_err(|e| e.to_string())
}

/// Keeps what an update check found, for `status` (D-028). After an update the changes are gone;
/// `devid` is the newer devid release, kept from the last check when this one did not look.
fn remember_updates(state: &State, reply: &Value, devid: Option<Option<String>>) {
    let mut cache = state.updates.lock().unwrap();
    let devid = devid.unwrap_or_else(|| cache["devid"].as_str().map(String::from));
    let changes = if reply["applied"] == true { json!([]) } else { reply["changes"].clone() };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    *cache = json!({"checked_at": now, "devid": devid, "changes": changes, "release": reply["release"]});
}

/// D-028: check for updates a few minutes after start, then every `update_check_minutes`.
fn spawn_update_checks(state: Arc<State>) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(180));
        loop {
            let minutes = state.config.lock().unwrap().update_check_minutes;
            if minutes == 0 {
                std::thread::sleep(std::time::Duration::from_secs(300)); // look at the setting again later
                continue;
            }
            check_updates(&state);
            std::thread::sleep(std::time::Duration::from_secs(u64::from(minutes) * 60));
        }
    });
}

fn check_updates(state: &State) {
    let _one = state.update_lock.lock().unwrap();
    let devid = releases::latest_devid(&state.paths).ok().filter(|l| releases::newer(l, crate::VERSION));
    match find_updates(state, true) {
        Ok(reply) => remember_updates(state, &reply, Some(devid)),
        Err(e) => eprintln!("devid: update check failed: {e}"),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn cloudflared_is_also_found_in_the_users_own_bin_folders() {
        use std::path::{Path, PathBuf};
        let path = std::env::join_paths(["/usr/bin", "/bin"]).unwrap();
        let dirs = super::cloudflared_dirs(Path::new("/Users/me"), &path);
        // Its installer's folders keep their place, the user's own come next, the daemon's PATH last.
        let installers = crate::platform::CLOUDFLARED_DIRS.iter().map(PathBuf::from);
        let rest = ["/Users/me/.local/bin", "/Users/me/bin", "/usr/bin", "/bin"].map(PathBuf::from);
        assert_eq!(dirs, installers.chain(rest).collect::<Vec<_>>());
    }

    #[test]
    fn a_starting_service_is_waited_for() {
        use super::{Duration, Instant, ProcState, settled_running};
        let seq = |states: Vec<Option<ProcState>>| {
            let left = std::cell::RefCell::new(states);
            move || {
                let mut l = left.borrow_mut();
                if l.len() > 1 { l.remove(0) } else { l[0].clone() }
            }
        };
        let long = Duration::from_secs(5);
        let starting = || Some(ProcState::Starting);
        assert!(settled_running(seq(vec![starting(), starting(), Some(ProcState::Running(7))]), long), "it started");
        assert!(!settled_running(seq(vec![starting(), Some(ProcState::Failed)]), long), "it failed");
        assert!(!settled_running(seq(vec![None]), long), "not a service");
        let start = Instant::now();
        assert!(!settled_running(seq(vec![starting()]), Duration::from_millis(200)), "still starting");
        assert!(start.elapsed() < Duration::from_secs(2), "the limit holds");
    }

    #[test]
    fn share_avoids_pfs_redirect_target() {
        assert_eq!(super::share_origin(Some(8000), true, 8088), 8000, "the site's own local port first");
        assert_eq!(super::share_origin(None, true, 8088), 80, "then :80 when pf forwards it");
        assert_eq!(super::share_origin(None, false, 8088), 8088, "the web server's port without pf");
    }

    #[test]
    fn update_progress_shows_the_check_and_ends_at_100() {
        let dir = std::env::temp_dir().join(format!("devid-updatejob-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("php.tar.gz");
        std::fs::write(&file, vec![0u8; 50]).unwrap();
        let mut job = super::UpdateJob {
            items: vec![serde_json::json!({"what": "php 8.4"}), serde_json::json!({"what": "nginx"})],
            index: 0,
            phase: "downloading",
            current: Some((file.clone(), 100)),
            done_bytes: 0,
            total_bytes: 200,
            finished: 0,
            state: "running",
            error: None,
        };
        assert_eq!(
            (job.json()["phase"].clone(), job.json()["got"].clone(), job.json()["percent"].clone()),
            ("downloading".into(), 50.into(), 22.into())
        );
        std::fs::write(&file, vec![0u8; 100]).unwrap();
        assert_eq!(job.json()["phase"], "checking", "a complete archive is being checked");
        job.state = "done";
        assert_eq!(job.json()["percent"], 100);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn extension_progress_counts_bytes_then_steps() {
        let dir = std::env::temp_dir().join(format!("devid-extjob-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("ext-b.tar.gz");
        std::fs::write(&file, vec![0u8; 300]).unwrap();
        // Two extensions of 100 and 900 bytes: the first is done, 300 bytes of the second arrived.
        let mut job = super::ExtJob {
            version: "8.4".into(),
            total: 2,
            index: 2,
            name: "b".into(),
            phase: "downloading",
            done_bytes: 100,
            total_bytes: 1000,
            current: Some((file.clone(), 900)),
            finished: 1,
        };
        assert_eq!(job.percent(), 36 + 3); // 90 % of 400/1000, plus 10 % of 1 in 3 steps
        job.phase = "checking";
        assert_eq!(job.percent(), 90 + 3);
        job.current = None;
        job.done_bytes = 1000;
        job.finished = 2;
        job.phase = "restarting";
        assert_eq!(job.percent(), 96);
        assert_eq!(job.json()["name"], "b");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
