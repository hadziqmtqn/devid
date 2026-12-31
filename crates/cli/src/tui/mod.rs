//! `devid` with no arguments: the TUI (Phase 4, D-012). It only renders daemon state and sends
//! daemon requests; it runs only while open and polls `status` every 2 s.

mod app;
mod ui;

use crate::{
    nodes::{self, Outcome},
    request,
};
/// Sizes as the TUI shows them, for `devid mail show` too.
pub(crate) use app::human_size;
use app::{Action, App, Effect};
use devid_daemon::{paths::Paths, platform, protocol::Request};
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use std::time::{Duration, Instant};

const REFRESH: Duration = Duration::from_secs(2);

fn refresh(app: &mut App, paths: &Paths) {
    match request(paths, &Request::Status) {
        Ok(status) => {
            let sites = request(paths, &Request::Sites).unwrap_or_default();
            app.sites = sites["sites"].as_array().cloned().unwrap_or_default();
            app.parked = sites["parked"]
                .as_array()
                .map(|l| l.iter().filter_map(|p| p.as_str().map(String::from)).collect())
                .unwrap_or_default();
            app.ignored = sites["ignored"]
                .as_array()
                .map(|l| l.iter().filter_map(|i| i["name"].as_str().map(String::from)).collect())
                .unwrap_or_default();
            app.servers = request(paths, &Request::ServerList)
                .ok()
                .and_then(|v| v["servers"].as_array().cloned())
                .unwrap_or_default();
            app.logs =
                request(paths, &Request::Logs).ok().and_then(|v| v["logs"].as_array().cloned()).unwrap_or_default();
            app.log_text = match app.selected_log() {
                Some(name) => request(paths, &Request::LogRead { name, offset: None })
                    .map(|v| v["text"].as_str().unwrap_or_default().to_string())
                    .unwrap_or_else(|e| format!("({e})")),
                None => String::new(),
            };
            app.status = Ok(status);
        }
        Err(e) => {
            app.status = Err(e);
            app.sites.clear();
            app.parked.clear();
        }
    }
}

/// Fetch a PHP version's catalog (from the release manifest) and extension list, and show them.
/// Only when the view opens, never on the 2 s refresh: the catalog needs the network.
fn load_extensions(app: &mut App, paths: &Paths, version: &str) {
    let catalog = request(paths, &Request::PhpExtCatalog { version: version.to_string() });
    let list = request(paths, &Request::PhpExtList { version: version.to_string() });
    match (catalog, list) {
        (Ok(c), Ok(l)) => app.open_extensions(version, &c, &l),
        (Err(e), _) | (_, Err(e)) => app.message = Some((format!("extensions: {e}"), true)),
    }
}

/// Fetch an engine's accounts and show them (D-061). Only when the view opens, never on the 2 s
/// refresh: listing them runs the engine's client.
fn load_accounts(app: &mut App, paths: &Paths, engine: &str) {
    match request(paths, &Request::DbUserList { engine: engine.to_string() }) {
        Ok(v) => app.open_accounts(&v),
        Err(e) => app.message = Some((format!("accounts: {e}"), true)),
    }
}

/// Put text on the clipboard with the first tool that is there and works (pbcopy; wl-copy, xclip
/// or xsel).
fn copy(text: &str) -> bool {
    use std::process::{Command, Stdio};
    platform::COPY_COMMANDS.iter().any(|argv| {
        let Ok(mut child) = Command::new(argv[0]).args(&argv[1..]).stdin(Stdio::piped()).spawn() else {
            return false;
        };
        let wrote = std::io::Write::write_all(child.stdin.as_mut().expect("piped stdin"), text.as_bytes());
        drop(child.stdin.take());
        wrote.is_ok() && child.wait().is_ok_and(|s| s.success())
    })
}

/// Opens a terminal in `path` without waiting for it: macOS's `open` returns at once, but most Linux
/// terminals run until their window closes, and the TUI would wait with them. A failure within half a
/// second is reported; after that a thread reaps the terminal when it closes.
fn open_terminal(path: &str) -> (String, bool) {
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    let spawned = platform::terminal_command(path)
        .and_then(|mut cmd| cmd.stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string()));
    let mut child = match spawned {
        Ok(child) => child,
        Err(e) => return (e, true),
    };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if !status.success() => return (format!("failed ({status})"), true),
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() > Duration::from_millis(500) => {
                std::thread::spawn(move || child.wait());
                break;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return (e.to_string(), true),
        }
    }
    (format!("opened a terminal in {path}"), false)
}

/// Opens `url` in the default browser. Explorer exits with 1 after it opened one, so on Windows only
/// a failed start is a failure.
fn open_url(url: &str) -> (String, bool) {
    use std::process::{Command, Stdio};
    match Command::new(platform::OPEN_COMMAND).arg(url).stdout(Stdio::null()).stderr(Stdio::null()).status() {
        Ok(s) if !s.success() && !cfg!(windows) => (format!("failed ({s})"), true),
        Ok(_) => (format!("opened {url}"), false),
        Err(e) => (e.to_string(), true),
    }
}

/// Carry out an effect; the result becomes the message line.
fn perform(effect: Effect, paths: &Paths) -> (String, bool) {
    match effect {
        Effect::Daemon { request: req, done } => match request(paths, &req) {
            // A start that went through but will likely fail (a busy dev server port) says why.
            Ok(v) => match v["warning"].as_str() {
                Some(w) => (format!("{done}; {w}"), true),
                None => (done, false),
            },
            Err(e) => (e, true),
        },
        Effect::OpenUrl(url) => open_url(&url),
        Effect::OpenTerminal(path) => open_terminal(&path),
        Effect::Update { check } => match request(paths, &Request::Update { check }) {
            Ok(v) => {
                let changes: Vec<String> = v["changes"]
                    .as_array()
                    .map(|l| {
                        l.iter()
                            .map(|c| {
                                format!(
                                    "{} {}→{}",
                                    c["what"].as_str().unwrap_or("?"),
                                    c["from"].as_str().unwrap_or("?"),
                                    c["to"].as_str().unwrap_or("?")
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let unknown: Vec<&str> = v["unknown"]
                    .as_array()
                    .map(|l| l.iter().filter_map(serde_json::Value::as_str).collect())
                    .unwrap_or_default();
                let (text, failed) = match (changes.is_empty(), check) {
                    (true, _) if unknown.is_empty() => {
                        (format!("everything is up to date (release {})", v["release"].as_str().unwrap_or("?")), false)
                    }
                    (true, _) => ("no updates found".to_string(), true),
                    (false, true) => (format!("available: {} — press U to update", changes.join(", ")), false),
                    (false, false) => (format!("updated: {}", changes.join(", ")), false),
                };
                if unknown.is_empty() {
                    (text, failed)
                } else {
                    (format!("{text} · version unknown, skipped: {} (try again)", unknown.join(", ")), true)
                }
            }
            Err(e) => (e, true),
        },
        // Handled in the loop, which owns the terminal.
        Effect::EditThenRestart { .. }
        | Effect::View(_)
        | Effect::Doctor
        | Effect::LoadExtensions(_)
        | Effect::ExtInstall { .. }
        | Effect::LoadAccounts(_)
        | Effect::DbAccount(_)
        | Effect::Node { .. }
        | Effect::LoadNodeChoice(_)
        | Effect::NewProject(_) => ("internal: handled by the loop".into(), true),
        Effect::DbCopy { engine, name, password } => match request(paths, &Request::DbEnv { engine, name }) {
            Ok(v) => {
                let name = v["name"].as_str().unwrap_or("?");
                let (text, what) = match (password, v["password"].as_str().filter(|p| !p.is_empty())) {
                    (true, Some(p)) => (p.to_string(), format!("{name}'s password")),
                    (true, None) => return (format!("{name} needs no password from this computer"), false),
                    (false, _) => {
                        let lines: Vec<&str> =
                            v["env"].as_array().into_iter().flatten().filter_map(|l| l.as_str()).collect();
                        (format!("{}\n", lines.join("\n")), format!("{name}'s .env lines"))
                    }
                };
                match copy(&text) {
                    true => (format!("copied {what}"), false),
                    false => ("could not copy to the clipboard".into(), true),
                }
            }
            Err(e) => (e, true),
        },
        Effect::CopyQuiet { text, what } => match copy(&text) {
            true => (format!("copied {what}"), false),
            false => ("could not copy to the clipboard".into(), true),
        },
        Effect::CheckUpdates => {
            let current = devid_daemon::VERSION;
            let devid = match crate::setup::latest_devid(paths) {
                Ok(latest) if devid_daemon::releases::newer(&latest, current) => {
                    format!("devid {latest} available (D to update)")
                }
                Ok(_) => format!("devid {current} is the newest"),
                Err(e) => format!("devid: {e}"),
            };
            let (binaries, failed) = perform(Effect::Update { check: true }, paths);
            (format!("{devid} · {binaries}"), failed)
        }
        Effect::Share(site) => {
            match request(paths, &Request::ShareStart { site: Some(site.clone()), cwd: String::new() }) {
                Ok(v) => match v["url"].as_str() {
                    Some(url) => (format!("{site} is shared at {url} (copy it from the menu's line; h stops)"), false),
                    None => (
                        format!("cloudflared is still connecting for {site}; its link shows in the site's menu"),
                        false,
                    ),
                },
                Err(e) => (e, true),
            }
        }
        Effect::Copy(text) => match copy(&text) {
            true => (format!("copied {text}"), false),
            false => ("could not copy to the clipboard".into(), true),
        },
    }
}

/// Make the project the wizard describes. The job runs in the daemon; its steps show on the message
/// line until it ends. One that stops for want of a Node.js or a package manager offers Devid's
/// (D-072).
fn make_project(
    app: &mut App,
    paths: &Paths,
    terminal: &mut ratatui::DefaultTerminal,
    mut view: app::NewView,
) -> std::io::Result<()> {
    app.message = Some((format!("⏳ making {}…", view.name), false));
    terminal.draw(|frame| ui::draw(frame, app))?;
    let reply = crate::new_with_progress(paths, view.request(), |label| {
        app.message = Some((format!("⏳ {label}"), false));
        let _ = terminal.draw(|frame| ui::draw(frame, app));
    });
    match reply {
        Ok(v) => {
            app.message = None;
            app.open_new_done(&v);
        }
        Err(e) => {
            app.message = Some((e.lines().next().unwrap_or("failed").to_string(), true));
            view.error = Some(e);
            app.mode = match nodes::offer(paths, &view.name) {
                Ok(Some(o)) => {
                    let question = format!("{} {}", o.why, o.question);
                    app::Mode::ConfirmNode { question, change: o.change, wizard: Some(Box::new(view)) }
                }
                _ => app::Mode::NewProject(view),
            };
        }
    }
    Ok(())
}

/// Run the TUI. Returns `devid` arguments to run after the TUI closed (a handover), if any.
pub fn run(paths: &Paths) -> Result<Option<Vec<String>>, String> {
    let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    let mut app = App::new(no_color);
    // init() also installs a panic hook that restores the terminal.
    let mut terminal = ratatui::init();
    let result = (|| -> std::io::Result<Option<Vec<String>>> {
        let mut last: Option<Instant> = None;
        loop {
            let every = if app.follow && app.page == app::Page::Logs { Duration::from_secs(1) } else { REFRESH };
            if last.is_none_or(|t| t.elapsed() >= every) {
                refresh(&mut app, paths);
                last = Some(Instant::now());
            }
            terminal.draw(|frame| ui::draw(frame, &app))?;
            if app.page == app::Page::Node && app.node_stale && app.status.is_ok() {
                app.node = Some(request(paths, &Request::NodeList));
                app.node_stale = false;
                terminal.draw(|frame| ui::draw(frame, &app))?;
            }
            if event::poll(Duration::from_millis(250))?
                && let Event::Key(key) = event::read()?
                && key.kind == KeyEventKind::Press
            {
                match app.handle_key(key) {
                    Action::Quit => return Ok(None),
                    Action::Handover(args) => return Ok(Some(args)),
                    Action::Do(Effect::Doctor) => {
                        app.message = Some(match crate::setup::doctor_checks(paths) {
                            Ok(checks) => {
                                let problems = checks.iter().filter(|c| !c.ok).count();
                                app.checks = checks.into_iter().map(|c| (c.ok, c.what, c.fix)).collect();
                                match problems {
                                    0 => ("doctor: all good".to_string(), false),
                                    n => (format!("doctor: {n} problem(s), see below"), true),
                                }
                            }
                            Err(e) => (e, true),
                        });
                    }
                    Action::Refresh => last = None,
                    Action::Do(Effect::LoadExtensions(version)) => {
                        app.message = Some(("⏳ loading the catalog…".into(), false));
                        terminal.draw(|frame| ui::draw(frame, &app))?;
                        app.message = None;
                        load_extensions(&mut app, paths, &version);
                    }
                    Action::Do(Effect::ExtInstall { version, names }) => {
                        // The install runs in another thread; show its progress line until it replies.
                        let reply = crate::ext_install_with_progress(paths, &version, &names, |line| {
                            app.message = Some((format!("⏳ {line}"), false));
                            let _ = terminal.draw(|frame| ui::draw(frame, &app));
                        });
                        app.message = Some(match reply {
                            Ok(v) => crate::ext_install_summary(&v),
                            Err(e) => (e, true),
                        });
                        if let Some(v) = app.reopen.take() {
                            load_extensions(&mut app, paths, &v);
                        }
                        last = None;
                    }
                    Action::Do(Effect::NewProject(view)) => {
                        make_project(&mut app, paths, &mut terminal, *view)?;
                        last = None;
                    }
                    Action::Do(Effect::Node { change, sure, wizard }) => {
                        app.message = Some(("⏳ working…".into(), false));
                        terminal.draw(|frame| ui::draw(frame, &app))?;
                        let done = nodes::change(paths, &change, sure, |line| {
                            app.message = Some((format!("⏳ {line}"), false));
                            let _ = terminal.draw(|frame| ui::draw(frame, &app));
                        });
                        app.message = None;
                        app.node_stale = true;
                        match (done, wizard) {
                            (Ok(Outcome::Ask(question)), wizard) => {
                                app.mode = app::Mode::ConfirmNode { question, change, wizard };
                            }
                            (Ok(Outcome::Done(_)), Some(view)) => {
                                make_project(&mut app, paths, &mut terminal, *view)?;
                            }
                            (Ok(Outcome::Done(text)), None) => app.message = Some((text, false)),
                            (Err(e), wizard) => {
                                app.message = Some((e, true));
                                if let Some(view) = wizard {
                                    app.mode = app::Mode::NewProject(*view);
                                }
                            }
                        }
                        last = None;
                    }
                    Action::Do(Effect::LoadNodeChoice(site)) => {
                        app.message = Some(("⏳ looking for Node.js…".into(), false));
                        terminal.draw(|frame| ui::draw(frame, &app))?;
                        app.message = None;
                        match request(paths, &Request::NodeList) {
                            Ok(v) => app.open_node_choice(&site, &v),
                            Err(e) => app.message = Some((e, true)),
                        }
                    }
                    Action::Do(Effect::LoadAccounts(engine)) => {
                        app.message = Some(("⏳ loading the accounts…".into(), false));
                        terminal.draw(|frame| ui::draw(frame, &app))?;
                        app.message = None;
                        load_accounts(&mut app, paths, &engine);
                    }
                    Action::Do(Effect::DbAccount(req)) => {
                        app.message = Some(("⏳ working…".into(), false));
                        terminal.draw(|frame| ui::draw(frame, &app))?;
                        let (added, engine) = match &req {
                            Request::DbUserAdd { engine, .. } => (true, engine.clone()),
                            Request::DbUserPassword { engine, .. } => (false, engine.clone()),
                            _ => (false, String::new()),
                        };
                        match request(paths, &req) {
                            Ok(v) => {
                                app.message = None;
                                app.open_secret(&v, added);
                            }
                            Err(e) => {
                                load_accounts(&mut app, paths, &engine);
                                app.message = Some((e, true));
                            }
                        }
                        last = None;
                    }
                    Action::Do(Effect::View(path)) => {
                        ratatui::restore();
                        let _ = std::process::Command::new("sh")
                            .args(["-c", "${PAGER:-less} \"$1\"", "devid-view"])
                            .arg(&path)
                            .status();
                        terminal = ratatui::init();
                        last = None;
                    }
                    Action::Do(Effect::EditThenRestart { path, service }) => {
                        // Step aside for the editor, then come back and apply the change.
                        ratatui::restore();
                        let edited = std::process::Command::new("sh")
                            .args(["-c", "${VISUAL:-${EDITOR:-vi}} \"$1\"", "devid-edit"])
                            .arg(&path)
                            .status();
                        terminal = ratatui::init();
                        app.message = Some(match edited {
                            Ok(s) if s.success() => {
                                match request(paths, &Request::Restart { service: service.clone() }) {
                                    Ok(_) => (format!("saved {path}; {service} restarted"), false),
                                    Err(e) => (e, true),
                                }
                            }
                            Ok(s) => (format!("editor exited with {s}; nothing restarted"), true),
                            Err(e) => (format!("could not start the editor: {e}"), true),
                        });
                        last = None;
                    }
                    Action::Do(effect) => {
                        // Downloads take seconds; say so before blocking.
                        if matches!(
                            effect,
                            Effect::Daemon { .. } | Effect::Update { .. } | Effect::CheckUpdates | Effect::Share(_)
                        ) {
                            app.message = Some(("⏳ working…".into(), false));
                            terminal.draw(|frame| ui::draw(frame, &app))?;
                        }
                        app.message = Some(perform(effect, paths));
                        // An action from the Extensions or the Accounts view returns to it, with fresh data.
                        if let Some(v) = app.reopen.take() {
                            load_extensions(&mut app, paths, &v);
                        }
                        if let Some(engine) = app.reopen_accounts.take() {
                            load_accounts(&mut app, paths, &engine);
                        }
                        last = None; // show the change right away
                    }
                    Action::None => {}
                }
            }
        }
    })();
    ratatui::restore();
    result.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::app::{App, Focus, Page};
    use super::ui::draw;
    use devid_daemon::platform;
    use ratatui::{Terminal, backend::TestBackend, style::Color};
    use serde_json::{Value, json};

    fn status() -> Value {
        json!({
            "ok": true, "version": "0.1.0", "server": "nginx", "server_status": "running", "sites": 2,
            "default_php": "8.5", "http_port": 8088, "https_port": 8443, "dns_port": 53535,
            "dns": "listening on 127.0.0.1:53535", "tld": "test", "standard_ports": true,
            "home": "/Users/me/.devid", "ca": "/Users/me/.devid/ca/devid-ca.crt",
            "php": [
                {"version": "8.4", "status": "stopped", "pid": null, "default": false},
                {"version": "8.5", "status": "running", "pid": 123, "default": true}
            ]
        })
    }

    fn sites() -> Vec<Value> {
        vec![
            json!({"name": "erdbpro-saas", "url": "https://erdbpro-saas.test", "path": "/p/erdbpro-saas", "php": "8.5", "php_installed": true, "isolated": false}),
            json!({"name": "legacy", "url": "https://legacy.test", "path": "/p/legacy", "php": "8.3", "php_installed": false, "isolated": true}),
        ]
    }

    #[test]
    fn new_project_wizard_draws_its_fields() {
        let mut app = App::new(true);
        app.parked = vec!["/Users/me/Sites".into()];
        app.mode = super::app::Mode::NewProject(super::app::NewView { name: "shop".into(), ..Default::default() });
        let (text, _) = render(&app);
        for want in
            ["New project", "‹ Laravel ›", "shop", "‹ plain ›", "‹ sqlite ›", "[ Create ]", "/Users/me/Sites/shop"]
        {
            assert!(text.contains(want), "{want} in\n{text}");
        }
    }

    fn render(app: &App) -> (String, ratatui::buffer::Buffer) {
        let mut terminal = Terminal::new(TestBackend::new(100, 20)).unwrap();
        terminal.draw(|f| draw(f, app)).unwrap();
        let buf = terminal.backend().buffer().clone();
        let text = (0..buf.area.height)
            .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        (text, buf)
    }

    fn app(no_color: bool) -> App {
        let mut app = App::new(no_color);
        app.status = Ok(status());
        app.sites = sites();
        app
    }

    #[test]
    fn header_sidebar_and_sites() {
        let (text, _) = render(&app(false));
        assert!(text.contains("Devid") && text.contains("● running") && text.contains("nginx"));
        assert!(text.contains("PHP 8.5 default") && text.contains("2 sites"));
        for page in ["1 Sites", "2 PHP", "3 Node.js", "4 Server", "5 Mail", "6 Databases", "7 Logs", "8 Settings"] {
            assert!(text.contains(page), "sidebar shows {page}");
        }
        assert!(text.contains("https://erdbpro-saas.test"));
        assert!(text.contains("✗ PHP 8.3 not installed"), "missing PHP is marked with symbol + text");
        assert!(text.contains("q quit"), "footer lists keys");
    }

    /// D-054: an on-demand site says it sleeps, or that its command runs on demand.
    #[test]
    fn on_demand_sites() {
        let mut a = app(false);
        a.sites[0]["mode"] = json!("proxy");
        a.sites[0]["upstream"] = json!(4321);
        a.sites[0]["on_demand"] = json!({"command": "dev", "idle_stop": 10, "state": "sleeping"});
        assert!(render(&a).0.contains("proxy :4321 · sleeping"));
        a.sites[0]["commands"] = json!([{"name": "dev", "state": "running"}]);
        a.sites[0]["on_demand"]["state"] = json!("running");
        assert!(render(&a).0.contains("proxy :4321 · ● on demand"));
        a.sites[0]["commands"] = json!([{"name": "dev", "state": "running"}, {"name": "queue", "state": "running"}]);
        assert!(render(&a).0.contains("proxy :4321 · ● 2 running"));
    }

    /// D-056: the site menu of a Laravel site whose Vite stays on plain HTTP says what to fix.
    #[test]
    fn vite_note_in_the_site_menu() {
        use super::app::Mode;
        let mut a = app(false);
        a.focus = Focus::Page;
        a.mode = Mode::Menu { row: 0, items: App::site_menu(&a.sites[0]), index: 0 };
        assert!(!render(&a).0.contains("Vite"), "nothing for a site without the note");
        a.sites[0]["vite"] =
            json!({"tls": "app_url", "app_url": "http://localhost:8000", "want": "https://erdbpro-saas.test"});
        assert!(render(&a).0.contains("Vite (Safari): set APP_URL=https://erdbpro-saas.test in .env"));
        a.sites[0]["vite"] = json!({"tls": "devid"});
        assert!(!render(&a).0.contains("Vite"), "nothing when Devid gives Vite its certificate");
    }

    /// D-061: the Databases page, the Accounts view and a new password.
    #[test]
    fn databases_page() {
        use super::app::Mode;
        let mut a = app(false);
        a.page = Page::Databases;
        assert!(render(&a).0.contains("This daemon has no databases yet"), "a daemon older than databases");
        let mut st = status();
        st["databases"] = json!([
            {"engine": "mysql", "label": "MySQL", "series": "8.4", "version": "8.4.13", "enabled": true,
             "state": "running", "port": 3307, "socket": "/Users/me/.devid/run/mysql.sock", "installed": ["8.4"]},
            {"engine": "mariadb", "label": "MariaDB", "series": "11.8", "version": "11.8.10", "enabled": true,
             "state": "running", "port": 3308, "installed": ["11.8"]},
            {"engine": "postgresql", "label": "PostgreSQL", "series": null, "enabled": false, "state": "off",
             "port": null, "installed": []},
            {"engine": "mongodb", "label": "MongoDB", "series": "8.0", "enabled": true, "state": "failed",
             "port": 27017, "error": "port 27017 is in use by mongod", "installed": ["8.0"]},
            {"engine": "valkey", "label": "Valkey", "series": "9.1", "version": "9.1.5", "enabled": true,
             "state": "running", "port": 6380, "installed": ["9.1"], "memory": {"limit": 256, "used": null}},
        ]);
        a.status = Ok(st);
        a.focus = Focus::Page;
        let text = render(&a).0;
        let data = if cfg!(windows) { r".devid\data\mysql-8.4 (kept" } else { ".devid/data/mysql-8.4 (kept" };
        for want in [
            "8.4 (8.4.13)",
            "● running",
            "127.0.0.1:3307",
            "○ off",
            "✗ failed",
            "Main account: root",
            data,
            "enter actions",
        ] {
            assert!(text.contains(want), "{want:?} in\n{text}");
        }
        a.row = 3;
        assert!(render(&a).0.contains("Problem:      port 27017 is in use by mongod"));
        a.row = 2;
        assert!(render(&a).0.contains("PostgreSQL is off. Enter starts it"));
        a.row = 4;
        let text = render(&a).0;
        assert!(text.contains("127.0.0.1:6380") && text.contains("at most 256 MB; no password"), "{text}");
        assert!(!text.contains("Main account") && !text.contains("Another series"), "{text}");
        a.row = 1;
        let text = render(&a).0;
        assert!(text.contains("11.8 (11.8.10)") && text.contains("127.0.0.1:3308"), "{text}");

        a.open_accounts(&json!({"engine": "mysql", "series": "8.4", "users": [
            {"name": "root", "database": null, "main": true, "password": "none"},
            {"name": "shop", "database": "shop", "main": false, "password": "kept"}]}));
        let text = render(&a).0;
        assert!(text.contains("MySQL 8.4 · Accounts") && text.contains("none from this computer"));
        assert!(text.contains("kept by Devid") && text.contains("a add · p new password"));
        a.open_secret(
            &json!({"engine": "mysql", "name": "shop", "database": "shop", "password": "Pw1",
            "env": ["DB_CONNECTION=mysql", "DB_PASSWORD=Pw1"]}),
            true,
        );
        let text = render(&a).0;
        assert!(text.contains("New MySQL account shop, with the database shop") && text.contains("Password: Pw1"));
        assert!(text.contains("devid db env mysql shop"));
        assert!(matches!(a.mode, Mode::Secret(_)));
    }

    /// D-072: Devid's runtimes next to the user's own, and the sites with a version of their own.
    #[test]
    fn node_page() {
        use super::app::Mode;
        use crate::nodes::Change;
        let mut a = app(false);
        a.page = Page::Node;
        a.focus = Focus::Page;
        assert!(render(&a).0.contains("Looking for Node.js"), "the list takes a moment");
        a.node = Some(Ok(json!({
            "installed": [{"tool": "node", "version": "26.15.1", "default": false},
                          {"tool": "corepack", "version": "0.37.0", "default": false},
                          {"tool": "bun", "version": "1.5.0", "default": true}],
            "default": "own", "bun": "devid", "pnpm": "", "yarn": "",
            "own": [{"tool": "node", "version": "24.22.3", "by": "nvm", "on_path": true, "path": "/u/nvm/24/node"},
                    {"tool": "node", "version": "20.19.5", "by": "nvm", "path": "/u/nvm/20/node"}],
            "terminal": {"node": {"runs": "own", "text": "your own Node.js 24.22.3 (nvm)"}, "bun": {"runs": "devid", "text": "Devid's Bun 1.5.0"},
                         "pnpm": {"runs": "nothing"}, "yarn": {"runs": "nothing"}},
            "choices": [{"site": "legacy", "version": "24.22.3", "by": "nvm", "set": null,
                         "asked": {"file": ".nvmrc", "text": "22"}, "problem": "no Node.js 22 here"}],
        })));
        let text = render(&a).0;
        for want in [
            "Devid's",
            "Node.js 24  -                24.22.3 (nvm)",
            "26.15.1",
            "Corepack 0.37.0",
            "node in a new terminal: your own",
            ".nvmrc asks for 22",
            "! no Node.js 22 here",
            "enter actions (install",
        ] {
            assert!(text.contains(want), "{want:?} in\n{text}");
        }
        let rows = a.node_rows();
        let defaults: Vec<&str> = rows.iter().map(|r| r.default).collect();
        assert_eq!(defaults, ["", "yours", "", "Devid's", "", ""]);
        let keys = |a: &App, row: usize| a.node_menu(&a.node_rows()[row]).iter().map(|(k, _)| *k).collect::<String>();
        assert_eq!((keys(&a, 0), keys(&a, 2), keys(&a, 3)), ("i".into(), "dx".into(), "x".into()));
        assert_eq!(keys(&a, 5), "d", "Devid's Node.js needs its Corepack");

        let question = "There is no pnpm here. Install Devid's pnpm 12.31.0 (31 MB)?".to_string();
        let change = Change::Install { tool: "pnpm".into(), series: None };
        a.mode = Mode::ConfirmNode { question: question.clone(), change, wizard: None };
        assert!(render(&a).0.contains(&question));

        a.open_node_choice("legacy", a.node.clone().unwrap().as_ref().unwrap());
        let text = render(&a).0;
        for want in [
            "Node.js for legacy",
            "Its own files, else the default  ✓",
            "Node.js 20  ·  yours, 20.19.5 (nvm)",
            "Node.js 26  ·  Devid's 26.15.1",
        ] {
            assert!(text.contains(want), "{want:?} in\n{text}");
        }
    }

    #[test]
    fn mail_page() {
        let mut a = app(false);
        a.page = Page::Mail;
        assert!(render(&a).0.contains("This daemon has no Mail yet"), "a daemon older than Mail");
        let mut st = status();
        st["mail"] = json!({"enabled": false, "installed": false});
        a.status = Ok(st.clone());
        assert!(render(&a).0.contains("The first time, Devid downloads Mailpit"));
        st["mail"] = json!({"enabled": true, "installed": true, "state": "running", "pid": 77, "version": "1.33.1",
            "port": 2525, "inbox_url": "http://127.0.0.1:2526/", "total": 10, "unread": 3, "keep": 500, "php_mail": true});
        a.status = Ok(st);
        let text = render(&a).0;
        for want in [
            "running (Mailpit 1.33.1, pid 77)",
            "MAIL_PORT=2525",
            "http://127.0.0.1:2526/",
            "10, 3 unread",
            "goes to Mail",
            "m on/off",
        ] {
            assert!(text.contains(want), "{want} missing: {text}");
        }
    }

    #[test]
    fn other_pages_and_help() {
        let mut a = app(false);
        a.page = Page::Php;
        let (text, _) = render(&a);
        assert!(text.contains("PHP 8.5") && text.contains("● running") && text.contains("default"));
        assert!(text.contains("○ stopped"));
        a.page = Page::Server;
        a.servers = vec![
            json!({"server": "nginx", "installed": true, "active": true, "status": "running", "paused": false, "version": "1.30.6"}),
        ];
        let text = render(&a).0;
        assert!(text.contains("* nginx") && text.contains("1.30.6"), "{text}");
        // Windows has no redirect: its web server holds 80 and 443 itself.
        let redirects = platform::REDIRECT.is_some();
        assert_eq!(text.contains("80/443"), redirects, "a redirect is explained where there is one: {text}");
        assert!(!text.contains("✗ 80/443"), "no warning while the ports answer: {text}");
        // D-047: another app switched pf off on loopback; the header and the Server page say so.
        let mut st = status();
        st["standard_ports_ok"] = json!(false);
        a.status = Ok(st);
        let text = render(&a).0;
        let header = if redirects { "✗ 80/443 not redirected" } else { "✗ 80/443 do not answer" };
        assert!(text.contains(header), "{text}");
        assert!(text.contains("✗ 80/443 do not reach it"), "{text}");
        a.status = Ok(status());
        a.page = Page::Logs;
        a.logs = vec![json!({"name": "php85-fpm.log", "size": 42})];
        a.log_text = "line one\nNOTICE: ready to handle connections\nBuilding 1/2\rBuilding 2/2\rFinished\r\n".into();
        let text = render(&a).0;
        assert!(text.contains("php85-fpm.log") && text.contains("ready to handle connections"), "{text}");
        assert!(text.contains("Finished") && !text.contains("Building"), "a progress line shows its last draw: {text}");
        a.page = Page::Settings;
        let text = render(&a).0;
        assert!(text.contains("*.test") && text.contains("Press d to run the health check"));
        a.checks = vec![
            (true, "daemon answers".into(), String::new()),
            (false, "Valet is stopped".into(), "run `valet stop`".into()),
        ];
        let text = render(&a).0;
        assert!(text.contains("ok  daemon answers") && text.contains("✗   Valet is stopped"), "{text}");
        assert!(text.contains("fix: run `valet stop`"), "every problem shows its fix");
        a.show_help = true;
        assert!(render(&a).0.contains("press any key to close"));
    }

    #[test]
    fn daemon_down_screen() {
        let mut a = App::new(false);
        a.status = Err("daemon is not running".into());
        let (text, _) = render(&a);
        assert!(text.contains("✗ daemon not running"));
        assert!(text.contains("devid setup"), "the screen says how to fix it");
    }

    #[test]
    fn overlays_and_messages() {
        use super::app::{InputFor, Mode, PickFor};
        let mut a = app(false);
        a.focus = Focus::Page;
        a.mode = Mode::Menu { row: 0, items: App::site_menu(&a.sites[0]), index: 0 };
        let (text, _) = render(&a);
        assert!(text.contains("erdbpro-saas") && text.contains("o  Open in browser") && text.contains("c  Copy URL"));
        assert!(text.contains("y  App type") && text.contains("n  Add a command"), "Phase 8 site actions");
        a.mode = Mode::Input { purpose: InputFor::Command("legacy".into()), text: "dev npm run dev".into() };
        assert!(render(&a).0.contains("name command: dev npm run dev"));
        a.mode = Mode::Input { purpose: InputFor::Link, text: "~/code".into() };
        assert!(render(&a).0.contains("path: ~/code"));
        a.mode = Mode::Pick {
            purpose: PickFor::Isolate("legacy".into()),
            options: vec!["8.4".into(), "8.5".into()],
            index: 1,
        };
        assert!(render(&a).0.contains("PHP version for legacy"));
        a.mode = Mode::Confirm {
            question: "Unlink legacy?".into(),
            request: Box::new(devid_daemon::protocol::Request::Unlink { name: "legacy".into() }),
            done: String::new(),
        };
        assert!(render(&a).0.contains("y yes · n no"));
        a.mode = Mode::Normal;
        a.message = Some(("legacy now uses PHP 8.4".into(), false));
        assert!(render(&a).0.contains("✓ legacy now uses PHP 8.4"), "success replaces the key hints");
        a.message = Some(("PHP 8.3 is not installed".into(), true));
        assert!(render(&a).0.contains("✗ PHP 8.3 is not installed"));
        a.message = None;
        assert!(render(&a).0.contains("enter actions"), "Sites keys when the page has focus");
    }

    #[test]
    fn extensions_view_and_its_confirmation() {
        use super::app::Mode;
        use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let mut a = app(false);
        a.page = Page::Php;
        a.focus = Focus::Page;
        let catalog = json!({"release": "2026.11.04-6", "extensions": [
            {"name": "apcu", "version": "5.1.28", "license": "PHP-3.01", "size": 33_000, "installed": null},
            {"name": "imagick", "version": "3.8.1", "license": "PHP-3.01", "size": 9_500_000, "installed": "3.8.1"}
        ]});
        let list = json!({"bundled": ["Core", "gd", "intl"], "shipped": {"pcov": false, "xdebug": true}});
        a.open_extensions("8.5", &catalog, &list);
        a.handle_key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE));
        let (text, _) = render(&a);
        for want in [
            "PHP 8.5 · Extensions",
            "Catalog (release 2026.11.04-6)",
            "[x] apcu",
            "available  33 KB",
            "✓  imagick",
            "installed 3.8.1",
            "[ Install selected (1) ]",
            "xdebug on",
            "Core, gd, intl",
        ] {
            assert!(text.contains(want), "{want:?} missing from:\n{text}");
        }
        a.handle_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        a.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        assert!(matches!(a.mode, Mode::ConfirmExt { .. }));
        let (text, _) = render(&a);
        assert!(text.contains("Install apcu 5.1.28 for PHP 8.5?") && text.contains("y yes · n back"), "{text}");
    }

    #[test]
    fn no_color_means_no_color() {
        let mut a = app(true);
        a.focus = Focus::Page;
        let (_, buf) = render(&a);
        for cell in buf.content() {
            assert!(matches!(cell.fg, Color::Reset) && matches!(cell.bg, Color::Reset), "NO_COLOR leaves colors unset");
        }
        let (_, colored) = render(&app(false));
        assert!(colored.content().iter().any(|c| c.fg == Color::Green), "colors are used without NO_COLOR");
    }
}
