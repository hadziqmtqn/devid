//! `devid setup`, `doctor` and `uninstall` (D-014). User-level steps run directly; the root steps
//! go through `devid helper` (sudo, one password prompt).

use crate::{HelperAction, helper, helper_plan, request};
use devid_daemon::{
    ca,
    config::Config,
    db, helper as h, install, node,
    paths::{Paths, user_home},
    php, phpext, platform,
    protocol::Request,
    webserver,
};
use std::{
    net::ToSocketAddrs,
    path::Path,
    thread::sleep,
    time::{Duration, Instant},
};

fn step(dry_run: bool, what: &str, f: impl FnOnce() -> Result<String, String>) -> Result<(), String> {
    if dry_run {
        println!("  - {what}");
        return Ok(());
    }
    let note = f().map_err(|e| format!("{what}: {e}"))?;
    println!("  ok  {what}{}", if note.is_empty() { String::new() } else { format!(" ({note})") });
    Ok(())
}

fn wait_until(timeout: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if cond() {
            return true;
        }
        sleep(Duration::from_millis(100));
    }
    false
}

/// What `devid setup` installs besides the system parts (`--php`, `--server`, `--no-php`, `--no-server`).
pub struct Pick {
    pub php: Vec<String>,
    pub server: Option<String>,
    pub no_php: bool,
    pub no_server: bool,
    /// Install the desktop app (an installed one is always updated).
    pub gui: bool,
    /// Never ask for a password: a system setup step that needs sudo is skipped and reported, as
    /// for an update started from the desktop app with no terminal.
    pub no_sudo: bool,
}

/// The exit code of `setup --no-sudo` when it skipped a sudo step.
pub const NEEDS_PASSWORD_EXIT: u8 = 3;

/// The message for a skipped sudo step; the desktop app looks for "needs your password", or on
/// Windows "needs an administrator".
pub const NEEDS_PASSWORD: &str = if cfg!(windows) {
    "system setup (.test DNS, CA trust) needs an administrator: run `devid setup` in a terminal"
} else {
    "system setup (.test DNS, ports 80/443, CA trust) needs your password: run `devid setup` in Terminal"
};

/// Why ports 80/443 can stop reaching the web server, and the fix (D-047).
pub use devid_daemon::platform::REDIRECT_FIX;

/// Ports 80/443 are set up and the web server runs, yet port 80 does not reach it (D-047).
fn redirect_down(paths: &Paths) -> bool {
    request(paths, &Request::Status).is_ok_and(|s| s["standard_ports"] == true && s["server_status"] == "running")
        && !webserver::answers_on(80)
}

/// PHP versions to install and the version to make the default. Without `--php`, the configured
/// default is installed only when no PHP is installed at all, so a re-run changes nothing.
fn php_plan(requested: &[String], default: &str, installed: &[String]) -> (Vec<String>, Option<String>) {
    if requested.is_empty() {
        return (if installed.is_empty() { vec![default.to_string()] } else { vec![] }, None);
    }
    let mut todo: Vec<String> = Vec::new();
    for v in requested {
        if !installed.contains(v) && !todo.contains(v) {
            todo.push(v.clone());
        }
    }
    (todo, Some(requested[0].clone()).filter(|v| v != default))
}

pub fn setup(paths: &Paths, dry_run: bool, pick: Pick) -> Result<(), String> {
    println!("devid setup{}:", if dry_run { " (dry run, nothing changes)" } else { "" });
    // Before the daemon restarts below, while its web server still runs: the files of the system
    // setup can all be in place while pf ignores them (D-047), and only the sudo step repairs that.
    let ports_down = !dry_run && redirect_down(paths);
    let bin = install::installed_bin(paths);
    step(dry_run, &format!("install {} and the shims beside it (php, composer…)", bin.display()), || {
        install::install_binary(paths).map(|_| String::new()).map_err(|e| e.to_string())
    })?;
    let rcs: Vec<String> = install::rc_files().iter().map(|rc| rc.display().to_string()).collect();
    step(
        dry_run,
        &format!("put {} first on PATH in {}", install::bin_dir(paths).display(), rcs.join(" and ")),
        || {
            install::set_on_path(paths, true)
                .map(|changed| if changed.is_empty() { "already there".into() } else { "open a new terminal".into() })
                .map_err(|e| e.to_string())
        },
    )?;
    // Windows (D-066): the web server listens on 80 and 443 itself, so it moves off one that another
    // program holds before the daemon starts it.
    if !dry_run && let Some(moved) = platform::free_web_ports(paths) {
        println!("  !!  {moved}");
    }
    let mut without_task = None;
    step(dry_run, &format!("run the daemon as a {} ({})", platform::SERVICE, platform::SERVICE_STARTS), || {
        // D-040: the running commands start again in the new daemon. An older daemon does not know
        // the request, and none may run; either way there is nothing to note.
        let _ = request(paths, &Request::RememberRunning);
        // A daemon started by hand would hold the socket; hand over to launchd or systemd.
        if !platform::service_loaded() && request(paths, &Request::Stop).is_ok() {
            wait_until(Duration::from_secs(15), || !paths.socket().exists());
        }
        without_task = platform::start_service(paths)?;
        Ok(platform::service_path().display().to_string())
    })?;
    if let Some(why) = without_task {
        println!("  !!  {why}");
    }
    step(dry_run, "download composer.phar (sha256-checked)", || {
        install::ensure_composer(paths)
            .map(|new| if new { "downloaded".into() } else { "already there".into() })
            .map_err(|e| e.to_string())
    })?;

    let plan = helper_plan(paths)?;
    let mut needs_password = false;
    if ports_down {
        println!("  !!  ports 80/443 do not reach the web server: {REDIRECT_FIX}");
    }
    if !dry_run && !ports_down && h::status(&plan).iter().all(|(_, ok)| *ok) {
        println!("  ok  {} already in place", platform::SYSTEM_SETUP);
    } else if pick.no_sudo && !dry_run {
        // Everything else still installs; the caller finishes this step in Terminal.
        println!("  !!  {NEEDS_PASSWORD}");
        needs_password = true;
    } else {
        println!("  {} {} via {}:", if dry_run { "-" } else { ".." }, platform::SYSTEM_SETUP, platform::ELEVATE_WITH);
        helper(HelperAction::Install { dry_run }, paths)?;
    }
    trust_in_browsers(paths, dry_run);

    // After the sudo step, so the password prompt comes before the downloads.
    let config = Config::load_or_create(&paths.config()).map_err(|e| e.to_string())?;
    if !pick.no_php {
        let installed = php::installed(paths);
        let (todo, default) = php_plan(&pick.php, &config.default_php, &installed);
        if todo.is_empty() && default.is_none() {
            println!("  ok  PHP {} already installed", installed.join(", "));
        }
        for version in todo {
            step(dry_run, &format!("download and install PHP {version} (sha256-checked)"), || {
                request(paths, &Request::PhpInstall { version: version.clone(), from: None })
                    .map(|v| v["version"].as_str().unwrap_or_default().to_string())
            })?;
        }
        if let Some(version) = default {
            step(dry_run, &format!("make PHP {version} the default"), || {
                request(paths, &Request::PhpUse { version: version.clone() }).map(|_| String::new())
            })?;
        }
    }
    if !pick.no_server {
        let server = pick.server.unwrap_or(config.server.clone());
        if webserver::installed(paths, &server) {
            println!("  ok  {server} already installed");
        } else {
            step(dry_run, &format!("install {server}"), || {
                request(paths, &Request::ServerInstall { server: server.clone(), from: None }).map(|_| String::new())
            })?;
        }
        if server != config.server {
            step(dry_run, &format!("serve sites with {server}"), || {
                request(paths, &Request::ServerUse { server: server.clone() }).map(|_| String::new())
            })?;
        }
    }
    // The desktop app (Phase 7 G4): installed on request, and kept in step with devid once it is
    // there, so `devid self-update` (which runs the new binary's setup) updates it too.
    let app = install::app_bundle(paths);
    if pick.gui || app.exists() {
        step(dry_run, &format!("install the Devid app ({}, sha256-checked)", app.display()), || {
            install_app(paths).map(|_| OPEN_APP_FROM.into())
        })?;
        if !dry_run && let Some(missing) = platform::app_missing() {
            println!("  !!  {missing}");
        }
    }
    if needs_password {
        return Err(NEEDS_PASSWORD.into());
    }
    if !dry_run {
        println!("\ndone. Next: `devid park ~/Projects` (or `devid link` in one project), then `devid doctor`.");
    }
    Ok(())
}

/// Where the system store is not enough (on Linux, Chrome reads `~/.pki/nssdb` and each Firefox
/// profile its own database), add the CA there as the user. A missing tool is reported, not fatal: the rest of setup still works.
fn trust_in_browsers(paths: &Paths, dry_run: bool) {
    const WHAT: &str = "trust the Devid CA in the browsers' certificate databases (Chrome, Firefox)";
    if dry_run {
        if platform::browser_trust_needed() {
            println!("  - {WHAT}");
        }
        return;
    }
    match platform::browser_trust(&ca::ca_cert(paths)) {
        None => {}
        Some(Ok(db)) => println!("  ok  {WHAT} ({db})"),
        Some(Err(e)) => println!("  !!  {e}"),
    }
}

/// The release asset with the desktop app: Devid.app for this Mac's arch (scripts/bundle-app.sh), on
/// Windows a zip of the app's files (release.yml, Phase 17 W5b), and on Linux a tar of its folder
/// (scripts/bundle-app-linux.sh, Phase 19 X3), since unpacking a zip there takes a package of its own.
#[cfg(target_os = "macos")]
const APP_ASSET: &str =
    if cfg!(target_arch = "aarch64") { "Devid-darwin-arm64.zip" } else { "Devid-darwin-x86_64.zip" };
#[cfg(windows)]
const APP_ASSET: &str = "Devid-windows-x86_64.zip";
#[cfg(not(any(windows, target_os = "macos")))]
const APP_ASSET: &str =
    if cfg!(target_arch = "aarch64") { "Devid-linux-arm64.tar.gz" } else { "Devid-linux-x86_64.tar.gz" };

/// Where setup says the installed app opens from.
const OPEN_APP_FROM: &str = if cfg!(windows) {
    "open it from the Start menu"
} else if cfg!(target_os = "macos") {
    "open it from Spotlight or ~/Applications"
} else {
    "open it from the application menu"
};

/// Installs or updates the desktop app from this devid's own release (`devid-v<version>`), so the
/// app and the daemon have the same version. The release's checksums.txt says whether it has the app
/// for this system: nothing is downloaded, or promised, that is not in it.
fn install_app(paths: &Paths) -> Result<std::path::PathBuf, String> {
    use devid_daemon::releases;
    let release = format!("devid-v{}", devid_daemon::VERSION);
    let get = |name: &str| releases::fetch_devid(paths, &release, name).map_err(|e| e.to_string());
    let sums = std::fs::read_to_string(get("checksums.txt")?).map_err(|e| e.to_string())?;
    let expected = checksum_for(&sums, APP_ASSET).map_err(|_| {
        format!(
            "devid {} has no desktop app for {}; the CLI and the TUI do the same work",
            devid_daemon::VERSION,
            platform::NAME
        )
    })?;
    let dest = paths.home.join("downloads").join(format!("self-update-{APP_ASSET}"));
    let step = serde_json::json!({"to": devid_daemon::VERSION, "step": "app", "file": dest});
    releases::self_update_step(paths, &step, false);
    let zip = get(APP_ASSET)?;
    let placed = place_app(&zip, &expected, &install::app_bundle(paths));
    let _ = std::fs::remove_file(&zip);
    let placed = placed?;
    #[cfg(windows)]
    start_menu_shortcut(&install::default_app(paths))?;
    if cfg!(target_os = "linux") {
        platform::linux::app::add_to_menu(paths, &user_home()).map_err(|e| format!("the application menu: {e}"))?;
    }
    Ok(placed)
}

/// Windows: the app writes its own Start menu shortcut, with the AppUserModelID that groups its
/// windows on the taskbar and names its notifications; Windows' COM calls for that are in the app.
#[cfg(windows)]
fn start_menu_shortcut(app: &Path) -> Result<(), String> {
    let link = install::start_menu_shortcut();
    let out = std::process::Command::new(app)
        .arg("--shortcut")
        .arg(&link)
        .output()
        .map_err(|e| format!("{}: {e}", app.display()))?;
    match out.status.success() && link.is_file() {
        true => Ok(()),
        false => Err(format!(
            "the Start menu shortcut {} was not made: {}",
            link.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        )),
    }
}

/// The folder that the app's archive holds, and the app's binary in it.
#[cfg(not(windows))]
const APP_IN_ASSET: (&str, &str) =
    if cfg!(target_os = "macos") { ("Devid.app", "Contents/MacOS/devid-gui") } else { ("Devid", "devid-gui") };

/// The command that unpacks the app's archive: `ditto` keeps what macOS signs.
#[cfg(not(windows))]
fn unpack_app(archive: &Path, into: &Path) -> std::process::Command {
    let mut cmd;
    if cfg!(target_os = "macos") {
        cmd = std::process::Command::new("/usr/bin/ditto");
        cmd.args(["-x", "-k"]).arg(archive).arg(into);
    } else {
        cmd = std::process::Command::new(devid_daemon::sys::tar());
        cmd.arg("-xzf").arg(archive).arg("-C").arg(into);
    }
    cmd
}

/// Checks `archive` against `expected`, unpacks it next to `dest` and swaps it in whole: a running
/// copy keeps its files (it restarts into the new one, D-027), and a failed swap puts the old
/// bundle back.
#[cfg(not(windows))]
fn place_app(archive: &Path, expected: &str, dest: &Path) -> Result<std::path::PathBuf, String> {
    let actual = devid_daemon::releases::sha256_hex(archive).map_err(|e| e.to_string())?;
    if actual != expected {
        return Err(format!("checksum mismatch for {APP_ASSET}; not installed"));
    }
    let (name, binary) = APP_IN_ASSET;
    let dir = dest.parent().ok_or("no folder for the app")?;
    let (staging, old) = (dir.join(format!(".{name}.new")), dir.join(format!(".{name}.old")));
    let _ = std::fs::remove_dir_all(&staging);
    let _ = std::fs::remove_dir_all(&old);
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let unpacked = unpack_app(archive, &staging).output();
    let new = staging.join(name);
    if !matches!(&unpacked, Ok(o) if o.status.success()) || !new.join(binary).is_file() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("{APP_ASSET} does not hold {name}/{binary}"));
    }
    let had_old = dest.exists();
    if had_old {
        std::fs::rename(dest, &old).map_err(|e| e.to_string())?;
    }
    if let Err(e) = std::fs::rename(&new, dest) {
        if had_old {
            let _ = std::fs::rename(&old, dest);
        }
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e.to_string());
    }
    let _ = std::fs::remove_dir_all(&old);
    let _ = std::fs::remove_dir_all(&staging);
    Ok(dest.to_path_buf())
}

/// Windows: checks `zip` against `expected`, unpacks it next to the app's folder `dest`, and moves
/// each of its files in. A running app's file cannot be replaced or deleted, but it can be
/// renamed: the old one moves aside to `<name>.<pid>.old` first, the running copy keeps it and
/// restarts into the new one (D-027), and the next install deletes it. A failed move puts the old
/// files back.
#[cfg(windows)]
fn place_app(zip: &Path, expected: &str, dest: &Path) -> Result<std::path::PathBuf, String> {
    use std::fs;
    let actual = devid_daemon::releases::sha256_hex(zip).map_err(|e| e.to_string())?;
    if actual != expected {
        return Err(format!("checksum mismatch for {APP_ASSET}; not installed"));
    }
    let dir = dest.parent().ok_or("no folder for the app")?;
    let staging = dir.join(".Devid.new");
    let _ = fs::remove_dir_all(&staging);
    fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let unzip =
        std::process::Command::new(devid_daemon::sys::tar()).arg("-xf").arg(zip).arg("-C").arg(&staging).output();
    if !matches!(&unzip, Ok(o) if o.status.success()) || !staging.join("devid-gui.exe").is_file() {
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("{APP_ASSET} does not hold devid-gui.exe"));
    }
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    // What earlier updates moved aside, unless that copy still runs.
    for entry in fs::read_dir(dest).map_err(|e| e.to_string())?.flatten() {
        if entry.file_name().to_string_lossy().ends_with(".old") {
            let _ = fs::remove_file(entry.path());
        }
    }
    let files: Vec<_> = fs::read_dir(&staging).map_err(|e| e.to_string())?.flatten().map(|e| e.file_name()).collect();
    // (the file's path, where its old version went)
    let mut moved: Vec<(std::path::PathBuf, Option<std::path::PathBuf>)> = Vec::new();
    let undo = |moved: &[(std::path::PathBuf, Option<std::path::PathBuf>)]| {
        for (target, old) in moved.iter().rev() {
            let _ = fs::remove_file(target);
            if let Some(old) = old {
                let _ = fs::rename(old, target);
            }
        }
    };
    for name in files {
        let target = dest.join(&name);
        let old = target.exists().then(|| dest.join(format!("{}.{}.old", name.to_string_lossy(), std::process::id())));
        if let Some(old) = &old
            && let Err(e) = fs::rename(&target, old)
        {
            undo(&moved);
            let _ = fs::remove_dir_all(&staging);
            return Err(format!("{}: {e}", target.display()));
        }
        if let Err(e) = fs::rename(staging.join(&name), &target) {
            if let Some(old) = &old {
                let _ = fs::rename(old, &target);
            }
            undo(&moved);
            let _ = fs::remove_dir_all(&staging);
            return Err(format!("{}: {e}", target.display()));
        }
        moved.push((target, old));
    }
    let _ = fs::remove_dir_all(&staging);
    // Gone now unless the app runs from it.
    for (_, old) in moved {
        if let Some(old) = old {
            let _ = fs::remove_file(old);
        }
    }
    Ok(dest.to_path_buf())
}

/// The SHA-256 of `asset` in a release's checksums.txt.
fn checksum_for(sums: &str, asset: &str) -> Result<String, String> {
    sums.lines()
        .find_map(|l| l.split_once("  ").filter(|(_, f)| *f == asset).map(|(h, _)| h.to_string()))
        .ok_or(format!("no checksum for {asset} in the release"))
}

/// One `doctor` result.
pub struct Check {
    pub ok: bool,
    pub what: String,
    pub fix: String,
}

/// Print the checks; fails if any problem was found.
pub fn doctor(paths: &Paths) -> Result<(), String> {
    let checks = doctor_checks(paths)?;
    for c in &checks {
        if c.ok {
            println!("ok       {}", c.what);
        } else {
            println!("PROBLEM  {}\n         fix: {}", c.what, c.fix);
        }
    }
    match checks.iter().filter(|c| !c.ok).count() {
        0 => {
            println!("\nall good");
            Ok(())
        }
        n => Err(format!("{n} problem(s) found")),
    }
}

/// Whether a part of Devid still starts, by the daemon's `status`.
fn starting(status: &serde_json::Value) -> bool {
    let each = |list: &'static str| status[list].as_array().into_iter().flatten();
    status["server_status"] == "starting"
        || status["mail"]["state"] == "starting"
        || each("php").any(|p| p["status"] == "starting")
        || each("databases").any(|d| d["state"] == "starting")
}

/// Read-only health checks with a fix for every problem (also shown in the TUI Settings page).
pub fn doctor_checks(paths: &Paths) -> Result<Vec<Check>, String> {
    let mut checks = Vec::new();
    let mut check = |ok: bool, what: &str, fix: &str| {
        checks.push(Check { ok, what: what.to_string(), fix: fix.to_string() });
    };

    let on_path = |name: &str| {
        std::env::var_os("PATH")
            .and_then(|p| {
                // `php.exe` on Windows; EXE_SUFFIX is empty elsewhere.
                let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
                std::env::split_paths(&p).map(|d| d.join(&file)).find(|c| c.is_file())
            })
            .map(|p| p.display().to_string())
    };
    let ours = |name: &str| on_path(name).is_some_and(|p| Path::new(&p).starts_with(install::bin_dir(paths)));
    // The PATH line may already be in the startup files but not loaded by this (older) terminal.
    let rcs = install::rc_files();
    let missing: Vec<String> =
        rcs.iter().filter(|rc| !install::rc_has_line(paths, rc)).map(|rc| rc.display().to_string()).collect();
    let path_fix = if missing.is_empty() {
        // Windows' shells cannot read a changed PATH again.
        let reload = if cfg!(windows) { "" } else { " or run `exec $SHELL`" };
        format!("Devid's PATH line is in place; open a new terminal{reload}")
    } else {
        "run `devid path on` (or Add to PATH in the app's Settings), then open a new terminal".to_string()
    };
    check(
        missing.is_empty(),
        &format!(
            "new terminals get Devid's commands: the PATH line is in {}",
            rcs.iter().map(|rc| rc.display().to_string()).collect::<Vec<_>>().join(" and ")
        ),
        &format!("missing in {}; run `devid path on`", missing.join(" and ")),
    );
    check(ours("devid"), "devid on PATH is ~/.devid/bin/devid", &path_fix);
    check(
        ours("php"),
        &format!("php on PATH is Devid's shim (now: {})", on_path("php").unwrap_or_else(|| "none".into())),
        &format!("{path_fix}{}", platform::OTHER_PHP),
    );
    check(platform::service_loaded(), &format!("{} runs", platform::SERVICE), "run `devid setup`");

    // Right after setup, an update or a boot, the databases still start, which is no problem yet.
    let patience = Instant::now() + Duration::from_secs(15);
    let status = loop {
        let status = request(paths, &Request::Status);
        if !status.as_ref().is_ok_and(starting) || Instant::now() > patience {
            break status;
        }
        sleep(Duration::from_millis(250));
    };
    let daemon_up = status.is_ok();
    match status {
        Ok(s) => {
            check(true, "daemon answers", "");
            check(
                s["dns"].as_str().is_some_and(|d| d.starts_with("listening")),
                &format!("DNS {}", s["dns"].as_str().unwrap_or("?")),
                "another program holds the DNS port; change dns_port in ~/.devid/config.toml",
            );
            let server = s["server"].as_str().unwrap_or("nginx");
            check(
                s["server_status"] == "running",
                &format!("{server} {}", s["server_status"].as_str().unwrap_or("?")),
                &format!("`devid server install {server}`; logs in ~/.devid/log/"),
            );
            if s["standard_ports"] == true && s["server_status"] == "running" {
                check(webserver::answers_on(80), &format!("ports 80/443 reach {server}"), REDIRECT_FIX);
            }
            let default = s["default_php"].as_str().unwrap_or("?");
            let running =
                s["php"].as_array().is_some_and(|l| l.iter().any(|p| p["default"] == true && p["status"] == "running"));
            check(running, &format!("default PHP {default} runs"), &format!("`devid php install {default}`"));
            let mail = &s["mail"];
            if mail["enabled"] == true {
                let state = mail["state"].as_str().unwrap_or("?");
                check(
                    state == "running",
                    &format!("mail {state} on 127.0.0.1:{}", mail["port"]),
                    mail["error"].as_str().unwrap_or("`devid start mail`; its log is ~/.devid/log/mailpit.log"),
                );
            }
            // D-061: every database that is on.
            for d in s["databases"].as_array().into_iter().flatten().filter(|d| d["enabled"] == true) {
                let engine = d["engine"].as_str().unwrap_or("?");
                let state = d["state"].as_str().unwrap_or("?");
                let fix = match (state, d["error"].as_str()) {
                    (_, Some(error)) => error.to_string(),
                    ("not installed", _) => format!("`devid db start {engine}` downloads it again"),
                    _ => format!("`devid start {engine}`; its log is ~/.devid/log/{engine}.log"),
                };
                check(
                    state == "running",
                    &format!(
                        "{} {} {state} on 127.0.0.1:{}",
                        d["label"].as_str().unwrap_or("?"),
                        d["series"].as_str().unwrap_or("?"),
                        d["port"]
                    ),
                    &fix,
                );
            }
            // D-073: what a running Valkey itself reports, which `status` does not ask for.
            let list = request(paths, &Request::DbList { available: false }).unwrap_or_default();
            for d in list["databases"].as_array().into_iter().flatten() {
                if d["memory"]["used"].is_u64() {
                    let warning = d["warning"].as_str();
                    let what = format!("{} saves its data and has room", d["label"].as_str().unwrap_or("?"));
                    check(warning.is_none(), &what, warning.unwrap_or_default());
                }
            }
        }
        Err(e) => check(false, "daemon answers", &format!("{e}; or `devid setup`")),
    }

    let plan = helper_plan(paths)?;
    for (name, ok) in h::status(&plan) {
        check(ok, &format!("system: {name}"), "run `devid helper install`");
    }
    let probe = format!("devid-doctor.{}:443", plan.tld);
    let resolves = probe.to_socket_addrs().is_ok_and(|mut a| a.any(|a| a.ip().is_loopback()));
    // Devid's DNS answers from the daemon: while it is down, the system's part may be fine.
    let resolve_fix = if daemon_up {
        "run `devid helper install`"
    } else {
        "start the daemon first (see above): Devid's DNS runs in it"
    };
    check(resolves, &format!("*.{} resolves to 127.0.0.1 through {}", plan.tld, platform::NAME), resolve_fix);
    check(ca::ca_cert(paths).is_file(), "Devid CA exists", "start the daemon once");

    for version in php::installed(paths) {
        let names: Vec<String> = phpext::installed(paths, &version).into_iter().map(|e| e.name).collect();
        if names.is_empty() {
            continue;
        }
        let want: Vec<&str> = names.iter().map(String::as_str).collect();
        let loads = phpext::preflight(paths, &version, &want);
        check(
            loads.is_ok(),
            &format!(
                "PHP {version} loads {}{}",
                names.join(", "),
                loads.err().map(|e| format!(" ({e})")).unwrap_or_default()
            ),
            &format!("`devid php ext install {version} <name>` again, or `devid php ext remove {version} <name>`"),
        );
    }

    node_checks(paths, &mut check);

    for (ok, what, fix) in platform::os_checks(paths) {
        check(ok, &what, &fix);
    }
    Ok(checks)
}

/// Node.js (D-072): which one a new terminal runs, and the sites that do not get what they ask for.
/// Nothing to say on a computer without one.
fn node_checks(paths: &Paths, check: &mut impl FnMut(bool, &str, &str)) {
    let config = match paths.config().is_file().then(|| Config::load_or_create(&paths.config())) {
        Some(Ok(config)) => config,
        _ => return,
    };
    let report = node::report(paths, &config, &node::Look::terminal(paths));
    for (tool, mine) in [("node", "Node.js"), ("bun", "Bun"), ("pnpm", "pnpm"), ("yarn", "Yarn")] {
        let terminal = &report["terminal"][tool];
        let text = terminal["text"].as_str().unwrap_or_default();
        let default = report[if tool == "node" { "default" } else { tool }].as_str().unwrap_or_default();
        let devids = !matches!(default, "" | "own");
        match terminal["runs"].as_str() {
            // Devid's commands off PATH is a check of its own, above.
            Some("nothing") if default == "own" => check(
                false,
                &format!("{tool} in a new terminal: none, and the setting is your own"),
                &format!("`devid {tool}` shows what is here, and `devid {tool} use` makes Devid's the default"),
            ),
            Some("nothing") => {}
            Some("own") if devids && terminal["on_path"] == true => check(
                false,
                &format!("{tool} in a new terminal is yours, {text}, though Devid's {mine} is the default"),
                &format!("{}; or `devid {tool} use own` makes yours the default", platform::NODE_ORDER),
            ),
            _ => check(true, &format!("{tool} in a new terminal: {text}"), ""),
        }
    }
    // Without a Node.js of Devid's the sites are the version manager's affair, as before Phase 21.
    let mine = report["installed"].as_array().is_some_and(|l| l.iter().any(|i| i["tool"] == "node"));
    for site in report["choices"].as_array().into_iter().flatten().filter(|s| mine || s["set"].is_string()) {
        if let Some(problem) = site["problem"].as_str() {
            let gets =
                site["version"].as_str().map_or("no version of Devid's choice".into(), |v| format!("Node.js {v}"));
            check(false, &format!("{} runs on {gets}", site["site"].as_str().unwrap_or("?")), problem);
        }
    }
}

pub fn uninstall(paths: &Paths, dry_run: bool, purge: bool, delete_databases: bool) -> Result<(), String> {
    println!("devid uninstall{}:", if dry_run { " (dry run, nothing changes)" } else { "" });
    let plan = helper_plan(paths)?;
    if dry_run || h::status(&plan).iter().any(|(_, ok)| *ok) {
        println!("  {} undo system setup via {}:", if dry_run { "-" } else { ".." }, platform::ELEVATE_WITH);
        helper(HelperAction::Uninstall { dry_run }, paths)?;
    }
    if platform::browser_trust_needed() {
        step(dry_run, "remove the Devid CA from the browsers' certificate databases", || {
            platform::browser_untrust().unwrap_or(Ok(String::new()))
        })?;
    }
    // D-067: before `devid` goes, so no agent is left starting a program that is gone.
    if let Some(agents) = crate::mcp::recorded(paths) {
        step(dry_run, &format!("remove Devid from {agents}, with their own commands"), || {
            crate::mcp::remove_recorded(paths)
        })?;
    }
    step(dry_run, &format!("stop the daemon and remove the {}", platform::SERVICE), || {
        platform::remove_service();
        let _ = install::set_app_agent(paths, false, None);
        Ok(String::new())
    })?;
    // On Linux the app is rare so far, and uninstall names it only where it is.
    let has_app = !cfg!(target_os = "linux") || platform::linux::app::installed(paths, &user_home());
    if has_app {
        let app = install::app_bundle(paths);
        let menu = if cfg!(target_os = "linux") { " and its entry in the application menu" } else { "" };
        step(dry_run, &format!("quit and delete the Devid app ({}){menu}", app.display()), || {
            if cfg!(target_os = "linux") {
                platform::linux::app::quit(paths);
                platform::linux::app::remove_from_menu(paths, &user_home());
            } else {
                devid_daemon::sys::end_program(&install::default_app(paths));
            }
            if cfg!(windows) {
                let _ = std::fs::remove_file(install::start_menu_shortcut());
            }
            // Windows lets go of an ended program's file a moment later.
            let gone = wait_until(Duration::from_secs(5), || {
                let _ = std::fs::remove_dir_all(&app);
                !app.exists()
            });
            Ok(if gone { String::new() } else { format!("{} is left; delete it once the app has quit", app.display()) })
        })?;
    }
    let rcs: Vec<String> = install::rc_files().iter().map(|rc| rc.display().to_string()).collect();
    // Every file Devid may have written goes clean, so the note names the files that changed.
    step(dry_run, &format!("remove Devid's PATH line from {}", rcs.join(" and ")), || {
        install::set_on_path(paths, false)
            .map(|changed| changed.iter().map(|f| f.display().to_string()).collect::<Vec<_>>().join(", "))
            .map_err(|e| e.to_string())
    })?;
    // D-061: the databases cannot be rebuilt, so `--purge` keeps them unless told otherwise.
    let data = db::data_root(paths);
    let databases: Vec<String> = std::fs::read_dir(&data)
        .map(|entries| entries.flatten().filter_map(|e| e.file_name().to_str().map(String::from)).collect())
        .unwrap_or_default();
    let keep = purge && !delete_databases && !databases.is_empty();
    let target = if purge { paths.home.clone() } else { install::bin_dir(paths) };
    let what = match keep {
        true => format!("delete {}, all but {}", target.display(), data.display()),
        false => format!("delete {}", target.display()),
    };
    step(dry_run, &what, || {
        let moved = move_running_exe(&target);
        // Windows lets go of an ended program's files a moment later.
        let mut left = Vec::new();
        wait_until(Duration::from_secs(5), || {
            left = delete_all_but(&target, keep.then_some(data.as_path()));
            left.is_empty()
        });
        Ok(match (left.first(), moved) {
            (Some(path), _) => format!("{} is left; delete it once nothing runs from it", path.display()),
            (None, Some(exe)) => format!("the devid that runs now moved to {}", exe.display()),
            (None, None) => String::new(),
        })
    })?;
    if keep {
        let mut sorted = databases;
        sorted.sort();
        println!(
            "  kept your databases in {} ({}); `devid uninstall --purge --delete-databases` deletes them too",
            data.display(),
            sorted.join(", ")
        );
    }
    if !purge {
        println!(
            "  kept {} (PHP, Node.js, config, CA, certificates, databases); `devid uninstall --purge` removes all but the databases",
            paths.home.display()
        );
    }
    Ok(())
}

/// On Windows, moves this devid to the temporary folder when it runs from `target`, and returns
/// where it went. Windows does not delete a running program but renames it, and every command in
/// `~/.devid/bin` is a name of this one file (`install::install_binary`), so the last one stayed.
fn move_running_exe(target: &Path) -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().and_then(std::fs::canonicalize).ok().filter(|_| cfg!(windows))?;
    exe.starts_with(std::fs::canonicalize(target).ok()?).then_some(())?;
    let moved = std::env::temp_dir().join(format!("devid-uninstalled-{}.old", std::process::id()));
    std::fs::rename(&exe, &moved).ok().map(|()| moved)
}

/// Delete `target`, or with `keep`, everything in it but that. Returns what could not be deleted.
fn delete_all_but(target: &Path, keep: Option<&Path>) -> Vec<std::path::PathBuf> {
    let mut doomed = match keep {
        None => vec![target.to_path_buf()],
        Some(_) => std::fs::read_dir(target).into_iter().flatten().flatten().map(|e| e.path()).collect(),
    };
    doomed.retain(|path| Some(path.as_path()) != keep);
    for path in &doomed {
        let _ = std::fs::remove_dir_all(path).or_else(|_| std::fs::remove_file(path));
    }
    doomed.retain(|path| path.symlink_metadata().is_ok());
    doomed
}

fn fetch_latest(paths: &Paths, name: &str) -> Result<std::path::PathBuf, String> {
    devid_daemon::releases::fetch_latest(paths, name).map_err(|e| e.to_string())
}

/// The newest released devid version (the daemon's periodic check uses the same code, D-028).
pub fn latest_devid(paths: &Paths) -> Result<String, String> {
    devid_daemon::releases::latest_devid(paths).map_err(|e| e.to_string())
}

/// `devid self-update`: download the newest devid from the `devid-latest` release, verify it against
/// that release's checksums.txt, then run its `setup`, which installs it and restarts the daemon.
pub fn self_update(paths: &Paths, check: bool, no_sudo: bool) -> Result<(), String> {
    use devid_daemon::releases;
    let get = |name: &str| fetch_latest(paths, name);
    let latest = latest_devid(paths)?;
    let current = devid_daemon::VERSION;
    if !releases::newer(&latest, current) {
        println!("devid {current} is the newest version");
        return Ok(());
    }
    if check {
        println!("devid {latest} is available (installed: {current}); run `devid self-update`");
        return Ok(());
    }

    let asset = platform::DEVID_ASSET;
    println!("downloading devid {latest} (sha256-checked)…");
    let sums = std::fs::read_to_string(get("checksums.txt")?).map_err(|e| e.to_string())?;
    let expected = checksum_for(&sums, asset)?;
    // The app follows these steps (`self_update_progress`); the files go when this returns.
    struct Steps(std::path::PathBuf, std::path::PathBuf);
    impl Drop for Steps {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
            let _ = std::fs::remove_file(&self.1);
        }
    }
    let (file, headers) = releases::self_update_files(paths);
    let _steps = Steps(file, headers);
    let dest = paths.home.join("downloads").join(format!("self-update-{asset}"));
    releases::self_update_step(paths, &serde_json::json!({"to": latest, "step": "devid", "file": dest}), true);
    let bin = get(asset)?;
    let actual = releases::sha256_hex(&bin).map_err(|e| e.to_string())?;
    if actual != expected {
        let _ = std::fs::remove_file(&bin);
        return Err(format!("checksum mismatch for {asset}; not installed"));
    }
    devid_daemon::sys::set_mode(&bin, 0o755).map_err(|e| e.to_string())?;
    // The new binary installs itself (copy to ~/.devid/bin, restart of the login service); same steps
    // as setup.
    releases::self_update_step(paths, &serde_json::json!({"to": latest, "step": "install"}), false);
    let mut setup = std::process::Command::new(&bin);
    setup.arg("setup");
    if no_sudo {
        setup.arg("--no-sudo");
    }
    let status = setup.status().map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&bin);
    match status.code() {
        Some(0) => Ok(()),
        Some(code) if no_sudo && code == i32::from(NEEDS_PASSWORD_EXIT) => {
            Err(format!("devid {latest} is installed, but its {NEEDS_PASSWORD}"))
        }
        _ => Err(format!("devid {latest} setup failed ({status})")),
    }
}

#[cfg(test)]
mod tests {
    use super::php_plan;

    /// D-061: `uninstall --purge` deletes everything in ~/.devid but the databases.
    #[test]
    fn purge_keeps_the_databases() {
        use std::fs;
        let dir = std::env::temp_dir().join(format!("devid-purge-{}", std::process::id()));
        for d in ["bin", "php/8.4/bin", "data/mysql-8.4/mysql"] {
            fs::create_dir_all(dir.join(d)).unwrap();
        }
        fs::write(dir.join("config.toml"), "").unwrap();
        // A link goes, not what it points to. Windows makes one only in Developer Mode.
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.join("php"), dir.join("php-link")).unwrap();
        assert!(super::delete_all_but(&dir, Some(&dir.join("data"))).is_empty());
        let left: Vec<_> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left, ["data"]);
        assert!(dir.join("data/mysql-8.4/mysql").is_dir());
        assert!(super::delete_all_but(&dir, None).is_empty());
        assert!(!dir.exists());
    }

    /// The app's folder as macOS and Linux swap it in; Windows' way is below.
    #[cfg(unix)]
    mod app {
        use super::super::{APP_IN_ASSET, checksum_for, place_app};
        use std::{fs, path::Path, process::Command};

        /// A fake app holding `marker`, packed as the release does (scripts/bundle-app.sh and
        /// bundle-app-linux.sh); returns the archive's SHA-256.
        fn app_archive(dir: &Path, marker: &str, with_binary: bool) -> (std::path::PathBuf, String) {
            let (name, binary) = APP_IN_ASSET;
            let src = dir.join(format!("src-{marker}"));
            let binary = src.join(name).join(binary);
            fs::create_dir_all(binary.parent().unwrap()).unwrap();
            if with_binary {
                fs::write(binary, marker).unwrap();
            }
            let archive = dir.join(format!("{marker}.archive"));
            let mut pack;
            if cfg!(target_os = "macos") {
                pack = Command::new("/usr/bin/ditto");
                pack.args(["-c", "-k", "--keepParent"]).arg(src.join(name)).arg(&archive);
            } else {
                pack = Command::new("tar");
                pack.arg("-czf").arg(&archive).arg("-C").arg(&src).arg(name);
            }
            assert!(pack.status().unwrap().success());
            let sum = devid_daemon::releases::sha256_hex(&archive).unwrap();
            (archive, sum)
        }

        #[test]
        fn the_app_is_checked_unpacked_and_swapped_in_whole() {
            let dir = std::env::temp_dir().join(format!("devid-app-test-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            let dest = dir.join("Applications/Devid.app");
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            let binary = |d: &Path| fs::read_to_string(d.join(APP_IN_ASSET.1)).unwrap();

            let (v1, sum1) = app_archive(&dir, "v1", true);
            place_app(&v1, &sum1, &dest).unwrap();
            assert_eq!(binary(&dest), "v1");

            let (v2, sum2) = app_archive(&dir, "v2", true);
            place_app(&v2, &sum2, &dest).unwrap();
            assert_eq!(binary(&dest), "v2", "an update replaces the bundle");
            let left: Vec<_> = fs::read_dir(dest.parent().unwrap()).unwrap().flatten().map(|e| e.file_name()).collect();
            assert_eq!(left, ["Devid.app"], "no staging or backup folders left");

            assert!(place_app(&v1, &sum2, &dest).unwrap_err().contains("checksum mismatch"));
            let (empty, sum) = app_archive(&dir, "empty", false);
            assert!(place_app(&empty, &sum, &dest).unwrap_err().contains("does not hold Devid"));
            assert_eq!(binary(&dest), "v2", "a failed install keeps the app that was there");

            assert_eq!(
                checksum_for(&format!("{sum1}  Devid-darwin-x86_64.zip\n"), "Devid-darwin-x86_64.zip").unwrap(),
                sum1
            );
            fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// Windows (W5b): the app's files move in one by one, and a running app's file moves aside.
    #[cfg(windows)]
    mod app {
        use super::super::place_app;
        use std::{fs, path::Path, process::Command};

        /// A zip of the app's files, made with Windows' tar as release.yml makes it; returns it and
        /// its SHA-256.
        fn app_zip(dir: &Path, marker: &str, files: &[&str]) -> (std::path::PathBuf, String) {
            let src = dir.join(format!("src-{marker}"));
            fs::create_dir_all(&src).unwrap();
            for f in files {
                fs::write(src.join(f), marker).unwrap();
            }
            let zip = dir.join(format!("{marker}.zip"));
            let ok = Command::new(devid_daemon::sys::tar())
                .arg("-a")
                .arg("-cf")
                .arg(&zip)
                .arg("-C")
                .arg(&src)
                .args(files)
                .status()
                .unwrap();
            assert!(ok.success());
            let sum = devid_daemon::releases::sha256_hex(&zip).unwrap();
            (zip, sum)
        }

        fn names(dir: &Path) -> Vec<String> {
            let mut names: Vec<String> =
                fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            names
        }

        #[test]
        fn the_app_updates_while_it_runs() {
            let dir = std::env::temp_dir().join(format!("devid-app-test-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            let dest = dir.join(r"Programs\Devid");
            fs::create_dir_all(&dest).unwrap();
            let exe = dest.join("devid-gui.exe");

            // A program running from the app's path holds its file, as the app does: here a copy
            // of Command Prompt that waits.
            let system = std::env::var_os("SystemRoot").unwrap();
            fs::copy(Path::new(&system).join(r"System32\cmd.exe"), &exe).unwrap();
            let mut running = Command::new(&exe).args(["/c", "ping -n 60 127.0.0.1 >nul"]).spawn().unwrap();
            std::thread::sleep(std::time::Duration::from_millis(500));
            assert!(fs::remove_file(&exe).is_err(), "a running program's file cannot be deleted");

            let (v2, sum2) = app_zip(&dir, "v2", &["devid-gui.exe"]);
            place_app(&v2, &sum2, &dest).unwrap();
            assert_eq!(fs::read_to_string(&exe).unwrap(), "v2", "the new app is at the path");
            let old = names(&dest);
            assert_eq!(old.len(), 2, "the running file moved aside: {old:?}");
            assert!(old[1].starts_with("devid-gui.exe.") && old[1].ends_with(".old"));
            assert!(!dir.join(r"Programs\.Devid.new").exists(), "no staging folder left");

            let _ = running.kill();
            let _ = running.wait();
            std::thread::sleep(std::time::Duration::from_millis(500));
            let (v3, sum3) = app_zip(&dir, "v3", &["devid-gui.exe", "extra.dll"]);
            place_app(&v3, &sum3, &dest).unwrap();
            assert_eq!(names(&dest), ["devid-gui.exe", "extra.dll"], "the old file went once nothing ran it");
            assert_eq!(fs::read_to_string(&exe).unwrap(), "v3");

            assert!(place_app(&v2, &sum3, &dest).unwrap_err().contains("checksum mismatch"));
            let (other, sum) = app_zip(&dir, "other", &["readme.txt"]);
            assert!(place_app(&other, &sum, &dest).unwrap_err().contains("does not hold devid-gui.exe"));
            assert_eq!(fs::read_to_string(&exe).unwrap(), "v3", "a failed install keeps the app that was there");
            fs::remove_dir_all(&dir).unwrap();
        }
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn php_plan_installs_only_what_is_missing() {
        // No --php: the configured default on a fresh machine, nothing on a re-run.
        assert_eq!(php_plan(&[], "8.5", &[]), (s(&["8.5"]), None));
        assert_eq!(php_plan(&[], "8.5", &s(&["8.4"])), (vec![], None));
        // --php: missing ones (no duplicates); the first becomes the default unless it already is.
        assert_eq!(php_plan(&s(&["8.3", "8.4", "8.3"]), "8.5", &s(&["8.4"])), (s(&["8.3"]), Some("8.3".into())));
        assert_eq!(php_plan(&s(&["8.5"]), "8.5", &s(&["8.5"])), (vec![], None));
    }
}
