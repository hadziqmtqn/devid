//! The web view's whole API (D-023). It has two kinds of command:
//! - **Daemon:** one command that sends a daemon request, from an allowlist.
//! - **System actions** (`crate::os`, one side for each system): each one checks its target
//!   against the daemon's own data, so a page can open only Devid's sites, folders and files.
//!
//! Every command is async, so it runs off the main thread.

use crate::os;
use devid_daemon::{
    db::{self, Engine},
    install,
    paths::Paths,
    protocol::{Request, request},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Any daemon request the CLI and TUI send, except `stop` (the daemon itself) and `login_item`
/// (which names a program to run at login; `login_item` below sends it for this app only).
/// Installs always download from Devid's release; installing from a local archive (`from`)
/// stays a CLI option. After a change, the menu-bar icon shows the new state right away.
#[tauri::command]
pub async fn daemon(app: tauri::AppHandle, req: Request) -> Result<Value, String> {
    let read = is_read(&req);
    let req = match req {
        Request::Stop => return Err("stopping the daemon is not available in the app".into()),
        Request::LoginItem { .. } => return Err("use the app's login_item command".into()),
        Request::PhpInstall { version, .. } => Request::PhpInstall { version, from: None },
        Request::ServerInstall { server, .. } => Request::ServerInstall { server, from: None },
        req => req,
    };
    let paths = Paths::from_env();
    let reply = request(&paths, &req).map_err(|e| {
        too_old(e, || {
            let status = request(&paths, &Request::Status).unwrap_or_default();
            status["version"].as_str().unwrap_or("?").to_string()
        })
    });
    if let (Request::MailMessage { .. }, Ok(v)) = (&req, &reply) {
        crate::mailview::opened(v);
    }
    if !read {
        crate::watch::refresh(&app);
    }
    reply
}

fn is_read(req: &Request) -> bool {
    matches!(
        req,
        Request::Status
            | Request::Sites
            | Request::PhpList
            | Request::ServerList
            | Request::Logs
            | Request::LogRead { .. }
            | Request::PhpExtCatalog { .. }
            | Request::PhpExtList { .. }
            | Request::PhpExtProgress
            | Request::Update { check: true }
            | Request::MailList { .. }
            | Request::MailHeaders { .. }
            | Request::MailRaw { .. }
            | Request::DbList { .. }
            | Request::DbUserList { .. }
            | Request::DbEnv { .. }
            | Request::ValkeyBrowse { .. }
            | Request::ValkeyRead { .. }
            | Request::NodeList
            | Request::NodeAvailable
            | Request::NodePlan { .. }
            | Request::NewTemplates
            | Request::NewProjectProgress
    )
}

/// Opens this app's menu-bar icon at login, or stops doing so (D-031). The program is always
/// this app itself, never one the page names. On Linux, where the app has no icon, the page does not
/// offer it (D-069).
#[tauri::command]
pub async fn login_item(enabled: bool) -> Result<Value, String> {
    let app = std::env::current_exe().map_err(|e| e.to_string())?.display().to_string();
    request(&Paths::from_env(), &Request::LoginItem { enabled, app: Some(app) })
}

/// An older daemon rejects a request it does not know with a serde error; say what to do instead.
fn too_old(err: String, running: impl FnOnce() -> String) -> String {
    if !err.starts_with("bad request: unknown variant") {
        return err;
    }
    format!(
        "The running daemon is Devid {}, which does not know this action yet. Update it with `devid self-update` (this app is {}).",
        running(),
        env!("CARGO_PKG_VERSION")
    )
}

#[derive(Deserialize)]
#[serde(tag = "what", rename_all = "snake_case")]
pub enum Open {
    /// A site's URL, in the default browser; `path` adds a page of it, such as WordPress's
    /// `/wp-admin/` after `devid new` (D-063).
    Site {
        name: String,
        #[serde(default)]
        path: Option<String>,
    },
    /// A site, a parked folder or a removed site's folder, in a terminal.
    Terminal { path: String },
    /// A site or parked folder, the data folder, a server config or a log file, selected in the
    /// file manager (Finder, Explorer).
    Finder { path: String },
    /// A PHP version's php.ini, in the default text editor.
    PhpIni { version: String },
    /// The shell's startup file that has Devid's PATH line (D-053), in the default text editor: where
    /// the line comes before a version manager's, it has to move (D-072).
    StartupFile { path: String },
    /// Mailpit's own page (D-049), or one message there, in the default browser.
    Inbox { id: Option<String> },
}

/// The inbox of a running Mail as the daemon reports it, and only Mailpit's address on 127.0.0.1.
pub fn inbox_url(paths: &Paths) -> Result<String, String> {
    let status = request(paths, &Request::Status)?;
    let m = &status["mail"];
    if m["state"] != "running" {
        return Err(if m["enabled"] == true { "Mail is not running".into() } else { "Mail is off".into() });
    }
    m["inbox_url"]
        .as_str()
        .filter(|u| u.starts_with("http://127.0.0.1:"))
        .map(String::from)
        .ok_or_else(|| "the daemon gave no inbox address".into())
}

/// A page on a site, such as `/wp-admin/`: a path only, with no scheme, host, query or anything a
/// URL parser could read as another place.
fn site_page(path: &str) -> Result<(), String> {
    let ok = path.starts_with('/')
        && !path.starts_with("//")
        && !path.split('/').any(|part| part == "..")
        && path.bytes().all(|b| b.is_ascii_alphanumeric() || b"/-_.".contains(&b));
    if ok { Ok(()) } else { Err(format!("{path:?} is not a path on the site")) }
}

/// Opens something in the system's default program; returns the message to show, in the TUI's
/// wording.
#[tauri::command]
pub async fn open(target: Open) -> Result<String, String> {
    let paths = Paths::from_env();
    match target {
        Open::Site { name, path } => {
            let mut url = site_url(&paths, &name)?;
            if let Some(path) = path {
                site_page(&path)?;
                url = format!("{}{path}", url.trim_end_matches('/'));
            }
            os::open_url(&url)?;
            Ok(format!("Opened {url}"))
        }
        Open::Terminal { path } => {
            known(&paths, &path, false)?;
            let terminal = os::open_terminal(&path)?;
            Ok(format!("Opened {path} in {terminal}"))
        }
        Open::Finder { path } => {
            known(&paths, &path, true)?;
            os::reveal(&path)?;
            Ok(format!("Showed {path} in {}", os::FILE_MANAGER))
        }
        Open::PhpIni { version } => {
            let list = request(&paths, &Request::PhpList)?;
            let ini = items(&list["php"])
                .find(|p| p["version"] == version.as_str())
                .and_then(|p| p["ini"].as_str())
                .ok_or(format!("PHP {version} is not installed"))?
                .to_string();
            os::edit_file(&ini)?;
            Ok(format!("Opened {ini}"))
        }
        Open::StartupFile { path } => {
            let status = request(&paths, &Request::Status)?;
            if !items(&status["terminal"]["files"]).any(|f| f["file"] == path.as_str() && f["has_line"] == true) {
                return Err(format!("{path} has no line of Devid's"));
            }
            os::edit_file(&path)?;
            Ok(format!("Opened {path}"))
        }
        Open::Inbox { id } => {
            let mut url = inbox_url(&paths)?;
            if let Some(id) = id {
                if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
                    return Err(format!("{id:?} is not a message ID"));
                }
                url = format!("{url}view/{id}");
            }
            os::open_url(&url)?;
            Ok(format!("Opened {url} in the browser"))
        }
    }
}

/// Copies a site's URL, or with `share` its trycloudflare.com link (D-037), both as the daemon
/// reports them.
#[tauri::command]
pub async fn copy_url(name: String, share: Option<bool>) -> Result<String, String> {
    let paths = Paths::from_env();
    let url = match share {
        Some(true) => {
            let sites = request(&paths, &Request::Sites)?;
            items(&sites["sites"])
                .find(|s| s["name"] == name.as_str())
                .and_then(|s| s["share"]["url"].as_str())
                .map(String::from)
                .ok_or(format!("{name} is not shared"))?
        }
        _ => site_url(&paths, &name)?,
    };
    os::copy(&url).map(|_| format!("Copied {url}"))
}

/// Copies the `.env` lines a Laravel app needs to send to Mail (D-049), with the daemon's port.
#[tauri::command]
pub async fn copy_mail_env() -> Result<String, String> {
    let status = request(&Paths::from_env(), &Request::Status)?;
    let port = status["mail"]["port"].as_u64().ok_or("this daemon has no Mail; update Devid")?;
    os::copy(&format!("MAIL_MAILER=smtp\nMAIL_HOST=127.0.0.1\nMAIL_PORT={port}\n"))
        .map(|_| "Copied the .env lines".into())
}

/// Copies the full path of a log the daemon lists.
#[tauri::command]
pub async fn copy_log_path(name: String) -> Result<String, String> {
    let paths = Paths::from_env();
    let path = log_paths(&paths)?
        .into_iter()
        .find(|p| Path::new(p).file_name().is_some_and(|f| f == name.as_str()))
        .ok_or(format!("no log named {name}"))?;
    os::copy(&path).map(|_| format!("Copied {path}"))
}

/// Copies an account's `.env` lines, or with `password` its password alone, as `devid db env`
/// gives them (D-061): the main account's when `name` is None.
#[tauri::command]
pub async fn copy_db(engine: String, name: Option<String>, password: bool) -> Result<String, String> {
    let v = request(&Paths::from_env(), &Request::DbEnv { engine, name })?;
    let who = v["name"].as_str().unwrap_or("?").to_string();
    if password {
        let pw = v["password"]
            .as_str()
            .filter(|p| !p.is_empty())
            .ok_or(format!("{who} has no password from this computer"))?;
        return os::copy(pw).map(|_| format!("Copied {who}'s password"));
    }
    let lines: Vec<&str> = items(&v["env"]).filter_map(Value::as_str).collect();
    os::copy(&format!("{}\n", lines.join("\n"))).map(|_| format!("Copied {who}'s .env lines"))
}

/// Copies text that is on screen already and that Devid does not keep: WordPress's admin password
/// after `devid new` (D-063). `what` names it in the reply, never the text itself.
#[tauri::command]
pub async fn copy_text(text: String, what: String) -> Result<String, String> {
    os::copy(&text).map(|_| format!("Copied {what}"))
}

/// `~/Sites`, made if missing, for a first project when no folder is parked yet (D-063): the page
/// parks it next, as `devid new` offers in a terminal.
#[tauri::command]
pub async fn sites_folder() -> Result<String, String> {
    let dir = devid_daemon::paths::user_home().join("Sites");
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(devid_daemon::paths::canonical(&dir).unwrap_or(dir).display().to_string())
}

/// The active or chosen web server's generated config, read-only.
#[tauri::command]
pub async fn server_config(server: String) -> Result<Value, String> {
    let list = request(&Paths::from_env(), &Request::ServerList)?;
    let path = items(&list["servers"])
        .find(|s| s["server"] == server.as_str())
        .and_then(|s| s["config"].as_str())
        .ok_or(format!("unknown web server {server}"))?;
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    Ok(json!({"path": path, "text": text}))
}

/// The system's folder dialog. `None` when the user cancels.
#[tauri::command]
pub async fn choose_folder(window: tauri::WebviewWindow, purpose: String) -> Result<Option<String>, String> {
    // Fixed prompts. A new project's folder starts at the home folder, where project folders live
    // (Phase 15 N5).
    let (prompt, from_home) = match purpose.as_str() {
        "link" => ("Choose a folder to serve as a site", false),
        "park" => ("Choose a folder whose folders become sites", false),
        "new" => ("Choose the folder to make the project in", true),
        _ => return Err(format!("unknown folder purpose {purpose}")),
    };
    os::choose_folder(&window, prompt, from_home)
}

/// Runs `devid <args>` with the PATH a new terminal would have (doctor's checks, `claude` and
/// `codex` for `devid mcp`): through the login shell on macOS and Linux, from the registry on
/// Windows. An app opened from the Dock or a menu gets an older or shorter PATH instead.
fn devid_in_shell(args: &[&str], limit: Duration) -> Result<Output, String> {
    output(&mut os::devid_in_shell(&devid_bin(), args)?, limit)
}

/// `devid doctor`'s checks. They look at PATH as Terminal sees it, so they run in the user's
/// interactive login shell, as `devid doctor` would in Terminal.
#[tauri::command]
pub async fn doctor() -> Result<Value, String> {
    let out = devid_in_shell(&["doctor"], Duration::from_secs(30))?;
    let checks = doctor_checks(&out.stdout);
    if checks.is_empty() {
        return Err(first_line(&out.stderr, "`devid doctor` printed no checks"));
    }
    Ok(Value::Array(checks))
}

fn doctor_checks(text: &str) -> Vec<Value> {
    let mut checks: Vec<Value> = Vec::new();
    for line in text.lines() {
        if let Some(what) = line.strip_prefix("ok       ") {
            checks.push(json!({"ok": true, "what": what, "fix": ""}));
        } else if let Some(what) = line.strip_prefix("PROBLEM  ") {
            checks.push(json!({"ok": false, "what": what, "fix": ""}));
        } else if let (Some(fix), Some(last)) = (line.trim_start().strip_prefix("fix: "), checks.last_mut()) {
            last["fix"] = fix.into();
        }
    }
    checks
}

/// The AI Agents page (D-067): `devid mcp agents --json`, which lists each agent, whether its
/// command is on PATH and whether Devid was added to it, and the JSON for the other clients. The
/// page never reads an agent's own files.
#[tauri::command]
pub async fn mcp_agents() -> Result<Value, String> {
    let out = devid_in_shell(&["mcp", "agents", "--json"], Duration::from_secs(20))?;
    agents_list(&out.stdout).ok_or_else(|| first_line(&out.stderr, "`devid mcp agents` gave no list"))
}

/// The list in `devid mcp agents --json`'s output, past anything the shell's startup files print.
fn agents_list(stdout: &str) -> Option<Value> {
    let start = stdout.find("{\n  \"agents\"").or_else(|| stdout.find('{'))?;
    serde_json::from_str(&stdout[start..]).ok()
}

/// `devid mcp add claude|codex [--allow-changes]`, which runs the agent's own command. Adding again
/// replaces Devid's entry, so the page's Allow changes switch uses this too.
#[tauri::command]
pub async fn mcp_add(agent: String, allow_changes: bool) -> Result<Value, String> {
    let mut args = vec!["mcp", "add", mcp_agent(&agent)?];
    if allow_changes {
        args.push("--allow-changes");
    }
    Ok(mcp_reply(&devid_in_shell(&args, Duration::from_secs(60))?))
}

/// `devid mcp remove claude|codex`, with the agent's own command.
#[tauri::command]
pub async fn mcp_remove(agent: String) -> Result<Value, String> {
    Ok(mcp_reply(&devid_in_shell(&["mcp", "remove", mcp_agent(&agent)?], Duration::from_secs(60))?))
}

fn mcp_agent(agent: &str) -> Result<&str, String> {
    match agent {
        "claude" | "codex" => Ok(agent),
        _ => Err(format!("Devid adds itself to claude and codex, not {agent}")),
    }
}

/// What `devid mcp add|remove` printed: `$ claude mcp add …` is the command it ran, the indented
/// lines under it the agent's own output, and the last line what came of it.
fn mcp_reply(out: &Output) -> Value {
    let ran = out.stdout.lines().find_map(|l| l.strip_prefix("$ ")).unwrap_or_default();
    let said: Vec<&str> =
        out.stdout.lines().filter_map(|l| l.strip_prefix("  ")).map(str::trim).filter(|l| !l.is_empty()).collect();
    let last = out.stdout.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    let error = if out.ok { String::new() } else { first_line(&out.stderr, "`devid mcp` failed") };
    json!({"ok": out.ok, "ran": ran, "said": said, "result": last, "error": error})
}

/// `devid self-update --no-sudo` in the background, as an app updates itself: download, check,
/// install, restart the daemon and swap Devid.app; `relaunch` then opens the new version. A step
/// that needs sudo is not run; the error says so ("needs your password", or on Windows "needs an
/// administrator") and the page offers Terminal for it.
#[tauri::command]
pub async fn self_update() -> Result<Value, String> {
    // A step left by an update that was cut off must not show as this one's.
    let (step, headers) = devid_daemon::releases::self_update_files(&Paths::from_env());
    let _ = std::fs::remove_file(step);
    let _ = std::fs::remove_file(headers);
    update_reply(output(Command::new(devid_bin()).args(["self-update", "--no-sudo"]), Duration::from_secs(600))?)
}

/// How far a running `devid self-update` is: its step and target version, and the bytes of the
/// download in progress (`got`) out of its announced `size`. Null when none runs.
#[tauri::command]
pub fn self_update_progress() -> Value {
    let paths = Paths::from_env();
    let Some(mut step) = std::fs::read_to_string(devid_daemon::releases::self_update_files(&paths).0)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    else {
        return Value::Null;
    };
    step["got"] = step["file"].as_str().and_then(|f| std::fs::metadata(f).ok()).map(|m| m.len()).into();
    step["size"] = devid_daemon::releases::self_update_size(&paths).into();
    step
}

/// What the page needs from `devid self-update`'s output: the version it installed (none when
/// devid was already the newest), or its last error line.
fn update_reply(out: Output) -> Result<Value, String> {
    if !out.ok {
        let lines: Vec<&str> = out.stderr.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let last = lines.last().copied().unwrap_or("`devid self-update` failed");
        return Err(last.strip_prefix("devid: ").unwrap_or(last).to_string());
    }
    // "downloading devid 0.13.0 (sha256-checked)…", or "devid 0.12.0 is the newest version".
    let installed = out
        .stdout
        .lines()
        .find_map(|l| l.strip_prefix("downloading devid "))
        .and_then(|rest| rest.split_whitespace().next())
        .map(String::from);
    Ok(json!({"installed": installed, "text": first_line(&out.stdout, "done")}))
}

/// Restart this app as the bundle now at its path, with its window on `page` (after an update).
#[tauri::command]
pub fn relaunch(app: tauri::AppHandle, page: Option<String>) {
    let page = page.and_then(|p| crate::start_page(&p));
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || match page {
        Some(p) => crate::restart(&handle, &["--page", p]),
        None => crate::restart(&handle, &[]),
    });
}

/// Quit Devid from the window's menu, as the menu-bar menu does; the sites keep running.
#[tauri::command]
pub fn quit(app: tauri::AppHandle) {
    app.exit(0);
}

/// `devid self-update --check`: its one line, as the CLI prints it.
#[tauri::command]
pub async fn devid_check() -> Result<String, String> {
    let out = output(Command::new(devid_bin()).args(["self-update", "--check"]), Duration::from_secs(60))?;
    if out.ok {
        Ok(first_line(&out.stdout, "no answer"))
    } else {
        Err(first_line(&out.stderr, "`devid self-update --check` failed"))
    }
}

/// Runs `devid setup`, `self-update` or `uninstall` in a terminal: they may ask for the sudo
/// password or for Windows' approval and print their steps, as from the TUI.
#[tauri::command]
pub async fn in_terminal(action: String) -> Result<String, String> {
    if !["setup", "self-update", "uninstall"].contains(&action.as_str()) {
        return Err(format!("unknown action {action}"));
    }
    let terminal = os::run_in_terminal(&devid_bin(), &action, &Paths::from_env().run_dir())?;
    Ok(format!("Opened {terminal} for `devid {action}`"))
}

/// The terminals a database's client can open in: on macOS the apps that run `.command` files,
/// Terminal first; on Linux the desktop's, its default first; on Windows Windows Terminal, PowerShell
/// and Command Prompt.
#[tauri::command]
pub async fn terminals() -> Vec<Value> {
    os::terminals()
}

/// Opens a running database's client in a terminal (one that `terminals` lists), as the engine's
/// main account (D-061). A `.command`, `.sh` or `.cmd` file runs Devid's shim, which reaches the server.
/// MongoDB's `root` logs in through a script only the user can read, and the script deletes itself.
#[tauri::command]
pub async fn open_db_client(engine: String, app: String) -> Result<String, String> {
    let paths = Paths::from_env();
    let eng = Engine::parse(&engine).ok_or(format!("unknown database {engine}"))?;
    let terminal = os::terminal_name(Path::new(&app)).ok_or(format!("{app} is not a terminal app"))?;
    let status = request(&paths, &Request::Status)?;
    if !items(&status["databases"]).any(|d| d["engine"] == eng.name() && d["state"] == "running") {
        return Err(format!("{} is not running", eng.label()));
    }
    let client = match eng {
        Engine::Mysql => "mysql",
        Engine::Mariadb => "mariadb",
        Engine::Postgresql => "psql",
        Engine::Mongodb => "mongosh",
        Engine::Valkey => "valkey-cli",
    };
    let shim = install::command_file(&paths, client);
    if !shim.is_file() {
        return Err(format!("{} is missing", shim.display()));
    }
    let login = match eng {
        Engine::Mongodb => {
            let user = db::main_account(eng);
            let v = request(&paths, &Request::DbEnv { engine: engine.clone(), name: Some(user.into()) })?;
            v["password"].as_str().filter(|p| !p.is_empty()).map(|p| (user, p.to_string()))
        }
        _ => None,
    };
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let js = paths.run_dir().join(format!("devid-mongosh-{stamp}.js"));
    let home = std::env::var_os("DEVID_HOME").filter(|h| !h.is_empty());
    let (sh, script) =
        os::client_script(&shim, home.as_deref(), login.as_ref().map(|(u, p)| (js.as_path(), *u, p.as_str())));
    if let Some(script) = script {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        let mut file = devid_daemon::sys::owner_only(&mut options).open(&js).map_err(|e| e.to_string())?;
        file.write_all(script.as_bytes()).map_err(|e| e.to_string())?;
    }
    let file = paths.run_dir().join(format!("devid-{}.{}", eng.name(), os::SCRIPT_EXT));
    os::write_script(&file, &sh)?;
    if let Err(e) = os::open_script_in(Path::new(&app), &file) {
        let _ = std::fs::remove_file(&js);
        return Err(e);
    }
    Ok(format!("Opened {client} in {terminal}"))
}

/// The script MongoDB's shell runs first: it deletes itself, then logs in. A JSON string is also a
/// JavaScript string literal, so the password needs no quoting of its own.
pub(crate) fn mongosh_login(file: &str, user: &str, password: &str) -> String {
    let lit = |text: &str| Value::from(text).to_string();
    format!(
        "try {{ require('fs').unlinkSync({file}); }} catch (e) {{}}\n\
         try {{ db.getSiblingDB('admin').auth({user}, {password}); }} \
         catch (e) {{ print('Could not log in as ' + {user} + ': ' + e.message); }}\n",
        file = lit(file),
        user = lit(user),
        password = lit(password),
    )
}

fn devid_bin() -> std::path::PathBuf {
    install::installed_bin(&Paths::from_env())
}

fn items(list: &Value) -> impl Iterator<Item = &Value> {
    list.as_array().into_iter().flatten()
}

pub(crate) fn site_url(paths: &Paths, name: &str) -> Result<String, String> {
    let sites = request(paths, &Request::Sites)?;
    items(&sites["sites"])
        .find(|s| s["name"] == name)
        .and_then(|s| s["url"].as_str())
        .map(String::from)
        .ok_or(format!("no site named {name}"))
}

/// The full paths of the logs the daemon lists.
fn log_paths(paths: &Paths) -> Result<Vec<String>, String> {
    let logs = request(paths, &Request::Logs)?;
    Ok(items(&logs["logs"])
        .filter_map(|l| l["name"].as_str())
        .map(|n| paths.log_dir().join(n).display().to_string())
        .collect())
}

/// Only paths the daemon knows: sites, parked folders and removed sites' folders, plus (for Finder) the data folder, the
/// server configs, the logs and the databases' data folders.
fn known(paths: &Paths, path: &str, finder: bool) -> Result<(), String> {
    let sites = request(paths, &Request::Sites)?;
    let mut ok: Vec<&str> = items(&sites["sites"]).filter_map(|s| s["path"].as_str()).collect();
    ok.extend(items(&sites["parked"]).filter_map(Value::as_str));
    ok.extend(items(&sites["ignored"]).filter_map(|i| i["path"].as_str()));
    let home = paths.home.display().to_string();
    let mail = paths.home.join("mail").display().to_string();
    let servers = if finder { request(paths, &Request::ServerList)? } else { Value::Null };
    let logs = if finder { log_paths(paths)? } else { Vec::new() };
    let status = if finder { request(paths, &Request::Status)? } else { Value::Null };
    if finder {
        ok.push(&home);
        ok.push(&mail);
        ok.extend(items(&servers["servers"]).filter_map(|s| s["config"].as_str()));
        ok.extend(logs.iter().map(String::as_str));
        ok.extend(items(&status["databases"]).filter_map(|d| d["data"].as_str()));
    }
    if ok.contains(&path) { Ok(()) } else { Err(format!("{path} is not a Devid site, folder or file")) }
}

struct Output {
    ok: bool,
    stdout: String,
    stderr: String,
}

/// Runs `cmd` and gives up after `limit`.
// shortcut: pipes are read only after the child exits, so a child printing more than the pipe
// buffer (64 KB) would time out; fine for doctor and `--check`, which print a few lines.
fn output(cmd: &mut Command, limit: Duration) -> Result<Output, String> {
    // No console window on Windows for a console program the app runs.
    devid_daemon::sys::no_console(cmd);
    let mut child =
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let start = Instant::now();
    while child.try_wait().map_err(|e| e.to_string())?.is_none() {
        if start.elapsed() > limit {
            let _ = child.kill();
            return Err(format!("no answer after {} s", limit.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    Ok(Output {
        ok: out.status.success(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

fn first_line(text: &str, otherwise: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or(otherwise);
    line.strip_prefix("error: ").or_else(|| line.strip_prefix("devid: ")).unwrap_or(line).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_paths_on_the_site_open() {
        for ok in ["/wp-admin/", "/", "/docs/getting-started", "/a.b_c-d"] {
            assert!(site_page(ok).is_ok(), "{ok}");
        }
        for bad in ["wp-admin", "//evil.test/", "/../x", "/a?b=1", "/a#b", "/a b", "/%2e%2e", "https://x.test", ""] {
            assert!(site_page(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn self_update_output_becomes_the_pages_reply() {
        let out = |ok: bool, stdout: &str, stderr: &str| Output { ok, stdout: stdout.into(), stderr: stderr.into() };
        let installed = update_reply(out(
            true,
            "downloading devid 0.13.0 (sha256-checked)…\ndevid setup:\n  ok  install …\n\ndone. Next: …\n",
            "",
        ))
        .unwrap();
        assert_eq!(installed["installed"], "0.13.0", "relaunch only after a new version");

        let newest = update_reply(out(true, "devid 0.12.1 is the newest version\n", "")).unwrap();
        assert_eq!(
            (newest["installed"].is_null(), newest["text"].as_str()),
            (true, Some("devid 0.12.1 is the newest version"))
        );

        let sudo = update_reply(out(
            false,
            "downloading devid 0.13.0 (sha256-checked)…\n  !!  system setup … needs your password\n",
            "devid: system setup … needs your password\ndevid: devid 0.13.0 is installed, but its system setup (.test DNS, ports 80/443, CA trust) needs your password: run `devid setup` in Terminal\n",
        ))
        .unwrap_err();
        assert!(sudo.starts_with("devid 0.13.0 is installed, but") && sudo.contains("needs your password"), "{sudo}");

        assert_eq!(
            update_reply(out(false, "", "")).unwrap_err(),
            "`devid self-update` failed",
            "no output still says what failed"
        );
    }

    #[test]
    fn doctor_output_becomes_checks_with_their_fixes() {
        let text = "ok       daemon answers\nPROBLEM  DNS stopped\n         fix: change dns_port\nok       Devid CA exists\n\nall good\n";
        let checks = doctor_checks(text);
        assert_eq!(checks.len(), 3);
        assert_eq!(checks[1], json!({"ok": false, "what": "DNS stopped", "fix": "change dns_port"}));
        assert_eq!(checks[2]["fix"], "", "a fix belongs to the problem above it only");
    }

    #[test]
    fn mcp_replies_keep_the_command_and_the_agents_words() {
        let out = |ok: bool, stdout: &str, stderr: &str| Output { ok, stdout: stdout.into(), stderr: stderr.into() };
        let added = mcp_reply(&out(
            true,
            "$ claude mcp add --scope user devid -- /Users/a/.devid/bin/devid mcp\n  Added stdio MCP server devid\n\nadded Devid to Claude Code: its tools only read\n",
            "",
        ));
        assert_eq!(added["ran"], "claude mcp add --scope user devid -- /Users/a/.devid/bin/devid mcp");
        assert_eq!(added["said"], json!(["Added stdio MCP server devid"]));
        assert_eq!(added["result"], "added Devid to Claude Code: its tools only read");
        assert_eq!(added["error"], "");

        let failed = mcp_reply(&out(
            false,
            "$ codex mcp add devid -- /x/devid mcp\n  permission denied\n",
            "error: `codex mcp add` failed (exit status: 1)\n",
        ));
        assert_eq!((failed["ok"].as_bool(), failed["said"][0].as_str()), (Some(false), Some("permission denied")));
        assert_eq!(failed["error"], "`codex mcp add` failed (exit status: 1)");

        assert!(mcp_agent("cursor").is_err(), "only the agents with a command of their own");
    }

    #[test]
    fn the_agents_list_skips_what_the_shell_prints_first() {
        let text = "Welcome {user}\n{\n  \"agents\": [],\n  \"json_clients\": []\n}\n";
        assert_eq!(agents_list(text), Some(json!({"agents": [], "json_clients": []})));
        assert_eq!(agents_list("error: unrecognized subcommand 'mcp'"), None);
    }

    #[test]
    fn an_older_daemon_gets_an_update_hint() {
        let old = too_old("bad request: unknown variant `ignore`, expected one of `status`".into(), || "0.4.1".into());
        assert!(old.starts_with("The running daemon is Devid 0.4.1"), "{old}");
        assert!(old.contains("`devid self-update`"));
        assert_eq!(
            too_old("no site named x".into(), || unreachable!()),
            "no site named x",
            "other errors pass through"
        );
    }

    #[test]
    fn only_changes_redraw_the_menu_bar() {
        assert!(is_read(&Request::Status) && is_read(&Request::Update { check: true }));
        assert!(!is_read(&Request::StopAll) && !is_read(&Request::Update { check: false }));
        assert!(is_read(&Request::MailList { query: String::new(), unread: false, limit: None }));
        assert!(!is_read(&Request::MailMessage { id: "a1".into() }), "opening a message marks it read");
        // The viewer looks without changing anything; a deletion does.
        for look in ["valkey_browse", "valkey_read"] {
            let r = serde_json::json!({ "cmd": look, "db": 0, "id": "61" });
            assert!(is_read(&serde_json::from_value(r).unwrap()), "{look}");
        }
        let delete = serde_json::json!({ "cmd": "valkey_delete", "db": 0, "id": "61" });
        assert!(!is_read(&serde_json::from_value(delete).unwrap()));
    }
}
