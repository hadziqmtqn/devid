//! User-level installation (D-014): the binary and shims in `~/.devid/bin`, a PATH line in the
//! shell's startup files, and composer.phar. The login service that keeps the daemon running (a
//! LaunchAgent or a systemd user unit) is in platform/, the root step in helper.rs.

use crate::{
    helper,
    paths::{Paths, user_home},
    platform, sys,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

/// Names that run through `devid` itself (argv[0] dispatch in the CLI): the PHP of the current
/// folder and composer, then (D-053) one PHP version each, Devid's own nginx, Caddy and Mailpit, and
/// WP-CLI (D-063).
pub const SHIMS: [&str; 10] =
    ["php", "composer", "php8.3", "php8.4", "php8.5", "php8.6", "nginx", "caddy", "mailpit", "wp"];
const RC_MARKER: &str = "# added by devid";
/// Windows keeps the user's PATH in the registry, not in startup files (D-066). Devid lists this
/// value where it lists startup files elsewhere: in setup, `devid path`, the doctor and the app.
pub const REGISTRY_PATH: &str = r"HKCU\Environment\Path";
const COMPOSER_URL: &str = "https://getcomposer.org/download/latest-stable/composer.phar";
/// WP-CLI's newest release, a page that redirects to its tag; the phar and the phar's `.sha512` are
/// assets of that release. Not GitHub's REST API: without a token it allows 60 requests an hour per
/// address, which a shared address (an office, a carrier's NAT, CI runners) runs out of (Phase 15 N5).
const WP_CLI_LATEST: &str = "https://github.com/wp-cli/wp-cli/releases/latest";

fn err(msg: impl Into<String>) -> io::Error {
    io::Error::other(msg.into())
}

pub fn bin_dir(paths: &Paths) -> PathBuf {
    paths.home.join("bin")
}

/// `bin/devid`, or `bin\devid.exe` on Windows, which the logon task runs.
pub fn installed_bin(paths: &Paths) -> PathBuf {
    bin_dir(paths).join(format!("devid{}", std::env::consts::EXE_SUFFIX))
}

pub fn composer_phar(paths: &Paths) -> PathBuf {
    paths.home.join("composer/composer.phar")
}

/// WP-CLI (D-063), kept under `~/.devid` and so outside every parked folder: WordPress takes the
/// folders between the phar and a site below it as part of the site's URL (Phase 15 N1).
pub fn wp_cli_phar(paths: &Paths) -> PathBuf {
    paths.home.join("wp-cli/wp-cli.phar")
}

/// The desktop app's login item (D-031), separate from the daemon's LaunchAgent. On Windows it is
/// also the app's AppUserModelID, which its Start menu shortcut carries (Phase 17 W5b).
pub const APP_LABEL: &str = "dev.devid.app";

#[cfg(not(windows))]
pub fn app_agent_plist_path() -> PathBuf {
    user_home().join("Library/LaunchAgents").join(format!("{APP_LABEL}.plist"))
}

/// The installed desktop app (Phase 7 G4), with no sudo or administrator: ~/Applications/Devid.app
/// on macOS; on Windows (W5b) the folder of the app's files under the user's own programs,
/// `%LOCALAPPDATA%\Programs\Devid`, where Windows puts a program installed for one user; on Linux
/// (Phase 19 X3) `~/.devid/app`, which its entry in the application menu starts.
pub fn app_bundle(paths: &Paths) -> PathBuf {
    if cfg!(windows) {
        user_home().join(r"AppData\Local\Programs\Devid")
    } else if cfg!(target_os = "macos") {
        user_home().join("Applications/Devid.app")
    } else {
        platform::linux::app::folder(paths)
    }
}

/// The app's binary, which the login item runs.
pub fn default_app(paths: &Paths) -> PathBuf {
    if cfg!(windows) {
        app_bundle(paths).join("devid-gui.exe")
    } else if cfg!(target_os = "macos") {
        app_bundle(paths).join("Contents/MacOS/devid-gui")
    } else {
        platform::linux::app::binary(paths)
    }
}

/// Windows: the app's shortcut in the user's Start menu, from which it is opened and pinned. The
/// app writes it itself (`devid-gui --shortcut <path>`), with its AppUserModelID.
pub fn start_menu_shortcut() -> PathBuf {
    user_home().join(r"AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Devid.lnk")
}

/// Opens the desktop app's menu-bar icon at login (`--background`), or stops doing so.
/// Only writes or removes the login item: starting it now would start a second copy next to a
/// running app; the system reads it at the next login. Returns the app it opens, if any.
pub fn set_app_agent(paths: &Paths, enabled: bool, app: Option<&str>) -> Result<Option<String>, String> {
    if !enabled {
        return remove_login_item().map(|_| None);
    }
    if !platform::APP_AT_LOGIN {
        return Err(format!(
            "the Devid app does not open at login on {}: your sites and databases start without it, and the \
             application menu opens it",
            platform::NAME
        ));
    }
    let app = app.map(PathBuf::from).unwrap_or_else(|| default_app(paths));
    if !app.is_file() {
        return Err(format!("the Devid app is not installed at {}", app.display()));
    }
    let app = app.display().to_string();
    write_login_item(&app)?;
    Ok(Some(app))
}

#[cfg(not(windows))]
fn remove_login_item() -> Result<(), String> {
    let plist = app_agent_plist_path();
    match fs::remove_file(&plist) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(format!("{}: {e}", plist.display())),
        _ => Ok(()),
    }
}

#[cfg(not(windows))]
fn write_login_item(app: &str) -> Result<(), String> {
    let plist = app_agent_plist_path();
    fs::create_dir_all(plist.parent().expect("LaunchAgents folder")).map_err(|e| e.to_string())?;
    fs::write(&plist, app_agent_plist(app)).map_err(|e| format!("{}: {e}", plist.display()))
}

/// The app the login item opens, if there is one.
#[cfg(not(windows))]
pub fn app_agent_program() -> Option<String> {
    let text = fs::read_to_string(app_agent_plist_path()).ok()?;
    let args = &text[text.find("<key>ProgramArguments</key>")?..];
    let start = args.find("<string>")? + "<string>".len();
    let end = start + args[start..].find("</string>")?;
    Some(xml_unescape(&args[start..end]))
}

#[cfg(not(windows))]
fn app_agent_plist(app: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{APP_LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{}</string>
        <string>--background</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <!-- The menu bar exists only in the login (Aqua) session. -->
    <key>LimitLoadToSessionType</key>
    <string>Aqua</string>
</dict>
</plist>
"#,
        xml_escape(app)
    )
}

#[cfg(not(windows))]
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(not(windows))]
fn xml_unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

/// Windows (W5b): the login item is a value under the user's Run key, the list Windows starts at
/// each sign-in and that Task Manager's Startup apps page shows and can turn off.
#[cfg(windows)]
mod run_key {
    use crate::sys;
    use std::ffi::OsStr;

    pub const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    /// Where Task Manager records a Run value the user turned off: its first byte is odd then.
    pub const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    pub const VALUE: &str = "Devid";

    /// The Run value's command: the app, quoted, with `--background`.
    pub fn command(app: &str) -> String {
        format!("\"{app}\" --background")
    }

    /// The program a Run command starts.
    pub fn program(command: &str) -> Option<String> {
        match command.strip_prefix('"') {
            Some(rest) => rest.split_once('"').map(|(p, _)| p.to_string()),
            None => command.split_whitespace().next().map(String::from),
        }
    }

    /// Writes the value, and drops an earlier "off" from Task Manager: turning it on in the app
    /// should start it at the next sign-in.
    pub fn write(run: &str, approved: &str, app: &str) -> Result<(), String> {
        sys::set_user_registry_string(run, VALUE, OsStr::new(&command(app)))
            .map_err(|e| format!("HKCU\\{run}\\{VALUE}: {e}"))?;
        let _ = sys::remove_user_registry_value(approved, VALUE);
        Ok(())
    }

    pub fn remove(run: &str, approved: &str) -> Result<(), String> {
        sys::remove_user_registry_value(run, VALUE).map_err(|e| format!("HKCU\\{run}\\{VALUE}: {e}"))?;
        let _ = sys::remove_user_registry_value(approved, VALUE);
        Ok(())
    }

    /// The app the value starts, unless there is none or Task Manager turned it off.
    pub fn read(run: &str, approved: &str) -> Option<String> {
        let command = sys::user_registry_string(run, VALUE).ok()??;
        let off = sys::user_registry_bytes(approved, VALUE)
            .ok()
            .flatten()
            .is_some_and(|b| b.first().is_some_and(|f| f & 1 == 1));
        if off {
            return None;
        }
        program(&command.to_string_lossy())
    }
}

/// The Run key and Task Manager's key for it. `DEVID_RUN_KEY` names a key under HKCU to use
/// instead, holding both as `Run` and `Approved`, so that tests never touch the user's own Run key,
/// as `HOME` keeps them out of ~/Library/LaunchAgents on macOS.
#[cfg(windows)]
fn run_keys() -> (String, String) {
    match std::env::var("DEVID_RUN_KEY").ok().filter(|k| !k.is_empty()) {
        Some(key) => (format!(r"{key}\Run"), format!(r"{key}\Approved")),
        None => (run_key::RUN.into(), run_key::APPROVED.into()),
    }
}

#[cfg(windows)]
fn remove_login_item() -> Result<(), String> {
    let (run, approved) = run_keys();
    run_key::remove(&run, &approved)
}

#[cfg(windows)]
fn write_login_item(app: &str) -> Result<(), String> {
    let (run, approved) = run_keys();
    run_key::write(&run, &approved, app)
}

/// The app the login item opens, if there is one and Task Manager has not turned it off.
#[cfg(windows)]
pub fn app_agent_program() -> Option<String> {
    let (run, approved) = run_keys();
    run_key::read(&run, &approved)
}

/// The user's login shell from the user database. The daemon runs under launchd, whose
/// environment need not have SHELL; $SHELL is the fallback. DEVID_LOGIN_SHELL comes first, for the
/// tests and for anyone whose account names a shell they do not use.
pub fn login_shell() -> String {
    if let Some(shell) = std::env::var("DEVID_LOGIN_SHELL").ok().filter(|s| !s.is_empty()) {
        return shell;
    }
    sys::login_shell().filter(|s| !s.is_empty()).or_else(|| std::env::var("SHELL").ok()).unwrap_or_default()
}

/// The startup files that put `~/.devid/bin` on PATH (D-053) for the login shell.
pub fn rc_files() -> Vec<PathBuf> {
    rc_files_for(&login_shell(), &user_home())
}

/// fish gets a file of Devid's own in conf.d on every OS, which fish reads in every shell,
/// interactive or not (D-059); bash and zsh get the OS's files (`platform::rc_files_for`).
pub fn rc_files_for(shell: &str, home: &Path) -> Vec<PathBuf> {
    if cfg!(windows) {
        return crate::platform::rc_files_for(shell, home);
    }
    if shell.ends_with("fish") {
        vec![home.join(".config/fish/conf.d/devid.fish")]
    } else {
        crate::platform::rc_files_for(shell, home)
    }
}

/// The PATH line for one startup file: `fish_add_path` in fish's, `export PATH` in the others.
pub fn rc_line(paths: &Paths, rc: &Path) -> String {
    let bin = bin_dir(paths).display().to_string();
    if rc.extension().is_some_and(|e| e == "fish") {
        // --move puts it first even when PATH already has it further on; --path changes PATH itself,
        // so fish writes no universal variable (Phase 13 A1).
        let quoted = format!("'{}'", bin.replace('\\', "\\\\").replace('\'', "\\'"));
        format!("fish_add_path --global --move --path {quoted} {RC_MARKER}")
    } else {
        format!("export PATH=\"{bin}:$PATH\" {RC_MARKER}")
    }
}

/// Every startup file Devid may have put its line in, for each shell: taking Devid off PATH cleans
/// them all, so a login shell changed since setup, or a ~/.bash_profile that took over from
/// ~/.profile (as 0.19 wrote it on Arch, Phase 13 A1.6), leaves no line behind.
pub fn all_rc_files(home: &Path) -> Vec<PathBuf> {
    if cfg!(windows) {
        return vec![PathBuf::from(REGISTRY_PATH)];
    }
    let mut files: Vec<PathBuf> =
        ["/bin/bash", "/bin/zsh", "/usr/bin/fish"].iter().flat_map(|shell| rc_files_for(shell, home)).collect();
    // bash's two login files, whichever one rc_files_for picks now.
    files.extend([home.join(".bash_profile"), home.join(".profile")]);
    files.sort();
    files.dedup();
    files
}

/// Whether `rc` has this install's exact PATH line; on Windows, whether the user's PATH in the
/// registry finds Devid's commands in its bin (`path_finds`).
pub fn rc_has_line(paths: &Paths, rc: &Path) -> bool {
    if rc == Path::new(REGISTRY_PATH) {
        return registry_path()
            .is_ok_and(|path| path_finds(&path, &bin_dir(paths).display().to_string(), holds_a_command));
    }
    let line = rc_line(paths, rc);
    fs::read_to_string(rc).is_ok_and(|t| t.lines().any(|l| l == line))
}

/// The commands `~/.devid/bin` holds: devid and its shims (D-053).
pub fn commands() -> Vec<&'static str> {
    std::iter::once("devid").chain(SHIMS).collect()
}

/// Put Devid's bin on PATH in every startup file of the login shell, or take it out of them
/// (D-053). A terminal that is already open keeps its PATH until a new one opens. Returns the
/// files that changed.
pub fn set_on_path(paths: &Paths, on: bool) -> io::Result<Vec<PathBuf>> {
    if cfg!(windows) {
        let path = registry_path()?;
        let new = path_with(&path, &bin_dir(paths).display().to_string(), on);
        if new == path {
            return Ok(Vec::new());
        }
        sys::set_user_environment_value(&path_value(), std::ffi::OsStr::new(&new))?;
        return Ok(vec![PathBuf::from(REGISTRY_PATH)]);
    }
    let mut changed = Vec::new();
    let files = if on { rc_files() } else { all_rc_files(&user_home()) };
    for rc in files {
        let did = if on { ensure_rc_line(&rc, &rc_line(paths, &rc)) } else { remove_rc_line(&rc) };
        if did.map_err(|e| err(format!("{}: {e}", rc.display())))? {
            changed.push(rc);
        }
    }
    Ok(changed)
}

/// The registry value that holds the user's PATH on Windows: `Path`, or in tests a value of their
/// own (`DEVID_PATH_VALUE`), so that a test never changes the PATH of whoever runs it.
fn path_value() -> String {
    std::env::var("DEVID_PATH_VALUE").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "Path".into())
}

/// The user's PATH in the registry, `%VAR%`s unexpanded; empty when it has none.
fn registry_path() -> io::Result<String> {
    match sys::user_environment_value(&path_value())? {
        Some(path) => path.into_string().map_err(|_| err("the user's PATH holds text Devid cannot edit")),
        None => Ok(String::new()),
    }
}

/// A PATH entry as Windows compares it: without case and without a trailing `\`.
fn path_key(entry: &str) -> String {
    entry.trim_end_matches('\\').to_lowercase()
}

/// `path`, a `;`-separated PATH, with `dir` first, or without it. Entries compare without case and
/// without a trailing `\`, as Windows reads them. Everything else stays as it was, empty entries and
/// a trailing `;` too, so that taking `dir` out gives back the user's PATH as it was.
fn path_with(path: &str, dir: &str, on: bool) -> String {
    let rest: Vec<&str> = match path {
        "" => Vec::new(),
        _ => path.split(';').filter(|e| e.is_empty() || path_key(e) != path_key(dir)).collect(),
    };
    match on {
        true => std::iter::once(dir).chain(rest).collect::<Vec<_>>().join(";"),
        false => rest.join(";"),
    }
}

/// Whether `path`, a `;`-separated PATH, reaches `dir` before any folder that `shadows` it. Other
/// folders may come first: Codex's installer, for one, puts its own there (Phase 17 W5d).
fn path_finds(path: &str, dir: &str, shadows: impl Fn(&str) -> bool) -> bool {
    path.split(';')
        .filter(|e| !e.is_empty())
        .find_map(|e| match path_key(e) == path_key(dir) {
            true => Some(true),
            false => shadows(e).then_some(false),
        })
        .unwrap_or(false)
}

/// Whether the folder of a PATH entry holds a program with the name of one of Devid's commands.
fn holds_a_command(entry: &str) -> bool {
    let dir = PathBuf::from(expand_vars(entry, |name| std::env::var(name).ok()));
    commands().iter().any(|c| ["exe", "cmd", "bat", "com"].iter().any(|ext| dir.join(format!("{c}.{ext}")).is_file()))
}

/// `text` with each `%NAME%` that `var` knows replaced by its value, as Windows reads PATH.
fn expand_vars(text: &str, var: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        match after.split_once('%').and_then(|(name, tail)| Some((var(name)?, tail))) {
            Some((value, tail)) => {
                out.push_str(&value);
                rest = tail;
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out + rest
}

/// Append the PATH line once. Appending puts Devid's bin in front of earlier PATH entries, so its
/// `php` wins over Homebrew's. Returns whether the file changed.
pub fn ensure_rc_line(rc: &Path, line: &str) -> io::Result<bool> {
    let text = fs::read_to_string(rc).unwrap_or_default();
    if text.lines().any(|l| l == line) {
        return Ok(false);
    }
    let mut new = text;
    if !new.is_empty() && !new.ends_with('\n') {
        new.push('\n');
    }
    new.push_str(line);
    new.push('\n');
    if let Some(dir) = rc.parent() {
        // fish's conf.d may not exist yet.
        fs::create_dir_all(dir)?;
    }
    fs::write(rc, new)?;
    Ok(true)
}

/// Remove every line Devid added (marked), leaving the rest untouched; a file left with nothing
/// in it was Devid's own and goes. Returns whether it changed.
pub fn remove_rc_line(rc: &Path) -> io::Result<bool> {
    let Ok(text) = fs::read_to_string(rc) else { return Ok(false) };
    let kept: Vec<&str> = text.lines().filter(|l| !l.ends_with(RC_MARKER)).collect();
    if kept.len() == text.lines().count() {
        return Ok(false);
    }
    if kept.iter().all(|l| l.trim().is_empty()) {
        fs::remove_file(rc)?;
        return Ok(true);
    }
    let mut new = kept.join("\n");
    if text.ends_with('\n') {
        new.push('\n');
    }
    fs::write(rc, new)?;
    Ok(true)
}

/// A command's file in `~/.devid/bin`: `php`, or `php.exe` on Windows (D-066).
pub fn command_file(paths: &Paths, name: &str) -> PathBuf {
    bin_dir(paths).join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

/// Moves `path` out of the way so that a new file can take its name. Windows cannot delete or
/// overwrite a program while it runs, but it can rename it: the running one becomes
/// `<name>.old`, or `<name>.old-<n>` while an older one still runs, and a later install deletes
/// those once nothing runs them.
fn move_aside(path: &Path) -> io::Result<()> {
    if !helper::present(path) {
        return Ok(());
    }
    if cfg!(unix) {
        return fs::remove_file(path);
    }
    for n in 0..100 {
        let aside = PathBuf::from(match n {
            0 => format!("{}.old", path.display()),
            _ => format!("{}.old-{n}", path.display()),
        });
        if helper::present(&aside) && fs::remove_file(&aside).is_err() {
            continue;
        }
        return fs::rename(path, aside);
    }
    Err(err(format!("{} is in use, and so are its 100 earlier copies", path.display())))
}

/// Deletes what `move_aside` left in `~/.devid/bin`, as far as nothing runs it any more.
fn clean_aside(paths: &Paths) {
    for entry in fs::read_dir(bin_dir(paths)).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".old") || name.rsplit_once(".old-").is_some_and(|(_, n)| n.parse::<u32>().is_ok()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Copy the running binary to `~/.devid/bin/devid` (unless it already runs from there) and point
/// the shims at it.
pub fn install_binary(paths: &Paths) -> io::Result<()> {
    let target = installed_bin(paths);
    fs::create_dir_all(bin_dir(paths))?;
    clean_aside(paths);
    let current = std::env::current_exe()?;
    if fs::canonicalize(&current).ok() != fs::canonicalize(&target).ok() {
        let tmp = target.with_extension("new");
        fs::copy(&current, &tmp)?;
        sys::set_mode(&tmp, 0o755)?;
        if cfg!(windows) {
            move_aside(&target)?;
        }
        fs::rename(tmp, &target)?;
    }
    for shim in SHIMS {
        let link = command_file(paths, shim);
        move_aside(&link)?;
        // A hard link, not a symlink: PHP resolves symlinks for PHP_BINARY, and child processes
        // (`artisan serve`, parallel tests) must come back through the shim, not run `devid`.
        fs::hard_link(&target, &link)?;
    }
    // D-061: the installed databases' clients, onto the new binary too.
    for engine in crate::db::ENGINES {
        if !crate::db::installed_series(paths, engine).is_empty() {
            link_clients(paths, engine, true);
        }
    }
    // D-072: and the commands of the Node.js, Bun and pnpm that Devid installed.
    for name in linked_node(paths) {
        let _ = move_aside(&command_file(paths, &name));
    }
    if paths.config().is_file()
        && let Ok(config) = crate::config::Config::load_or_create(&paths.config())
    {
        link_node(paths, &config.node);
    }
    // What stepped aside and does not run goes now; a running one goes at a later install.
    clean_aside(paths);
    Ok(())
}

/// Put an engine's clients (`mysql`, `mariadb`, `psql`, `mongosh`…) in `~/.devid/bin` as shims, or take them
/// out (D-053, D-061). Only installed engines have them, since they come before DBngin's or
/// Homebrew's clients on PATH. Without an installed devid (a test daemon) nothing is linked.
pub fn link_clients(paths: &Paths, engine: crate::db::Engine, on: bool) {
    let target = installed_bin(paths);
    for name in crate::db::clients(engine) {
        let link = command_file(paths, name);
        let _ = move_aside(&link);
        if on && target.is_file() {
            let _ = fs::hard_link(&target, &link);
        }
    }
}

/// The database clients `~/.devid/bin` holds now.
pub fn linked_clients(paths: &Paths) -> Vec<&'static str> {
    crate::db::CLIENTS.into_iter().filter(|c| command_file(paths, c).exists()).collect()
}

/// The Node.js, Bun and pnpm commands that Devid put in `~/.devid/bin`, as it noted them.
pub fn linked_node(paths: &Paths) -> Vec<String> {
    let text = fs::read_to_string(node_links(paths)).unwrap_or_default();
    text.lines().filter(|n| command_file(paths, n).exists()).map(String::from).collect()
}

fn node_links(paths: &Paths) -> PathBuf {
    paths.home.join("node").join("commands")
}

/// Windows programs start these by their `.cmd` name (`spawn("npm.cmd")`), as Node.js's own are.
const CMD_NAMES: [&str; 5] = ["npm", "npx", "corepack", "pnpm", "yarn"];

/// Brings the Node.js, Bun and pnpm commands in `~/.devid/bin` in line with what is installed and
/// whose copy is the default (D-072, `node::commands`). A name it did not put there and no longer
/// wants stays: only its own notes say what it may delete. Without an installed devid (a test
/// daemon) nothing is linked.
pub fn link_node(paths: &Paths, node: &crate::config::Node) {
    let target = installed_bin(paths);
    let wanted = match target.is_file() {
        true => crate::node::commands(paths, node),
        false => Default::default(),
    };
    let cmd = |name: &str| bin_dir(paths).join(format!("{name}.cmd"));
    for name in linked_node(paths).iter().filter(|n| !wanted.contains(*n)) {
        let _ = move_aside(&command_file(paths, name));
        if cfg!(windows) {
            let _ = fs::remove_file(cmd(name));
        }
    }
    // A hard link shares its file's size and time; one that is there already stays, since Windows
    // cannot replace it while it runs.
    let stamp = |p: &Path| fs::metadata(p).ok().map(|m| (m.len(), m.modified().ok()));
    for name in &wanted {
        let link = command_file(paths, name);
        if stamp(&link) != stamp(&target) && move_aside(&link).is_ok() {
            let _ = fs::hard_link(&target, &link);
        }
        if cfg!(windows) && CMD_NAMES.contains(&name.as_str()) {
            let _ = fs::write(cmd(name), format!("@\"%~dp0{name}.exe\" %*\r\n"));
        }
    }
    let notes = node_links(paths);
    if wanted.is_empty() {
        let _ = fs::remove_file(notes);
        // Only when empty: no Node.js of Devid's, and no global packages.
        let _ = fs::remove_dir(paths.home.join("node"));
        return;
    }
    let _ = fs::create_dir_all(paths.home.join("node"));
    let _ = fs::write(notes, wanted.iter().map(|n| format!("{n}\n")).collect::<String>());
}

/// Download composer.phar with its published SHA-256, if missing.
// shortcut: trusts getcomposer.org over HTTPS plus its sha256; verifying Composer's signature comes with the Phase 5 pipeline.
pub fn ensure_composer(paths: &Paths) -> io::Result<bool> {
    let target = composer_phar(paths);
    if target.is_file() {
        return Ok(false);
    }
    fs::create_dir_all(target.parent().expect("phar has a parent"))?;
    let tmp = target.with_extension("download");
    let fetch = |url: &str, out: &Path| -> io::Result<()> {
        let status = Command::new(sys::curl()).args(["-fsSL", "--proto", "=https", "-o"]).arg(out).arg(url).status()?;
        if status.success() { Ok(()) } else { Err(err(format!("download failed: {url}"))) }
    };
    fetch(COMPOSER_URL, &tmp)?;
    let sum_file = tmp.with_extension("sha256");
    fetch(&format!("{COMPOSER_URL}.sha256sum"), &sum_file)?;
    let expected = fs::read_to_string(&sum_file)?.split_whitespace().next().unwrap_or_default().to_string();
    let actual = crate::releases::sha256_hex(&tmp)?;
    let _ = fs::remove_file(&sum_file);
    if expected.len() != 64 || expected != actual {
        let _ = fs::remove_file(&tmp);
        return Err(err("composer.phar checksum mismatch; not installed"));
    }
    fs::rename(tmp, target)?;
    Ok(true)
}

/// Download WP-CLI's phar from its newest GitHub release and check it against the SHA-512 published
/// beside it (D-063), if missing. Returns the version it downloaded.
pub fn ensure_wp_cli(paths: &Paths) -> io::Result<Option<String>> {
    let target = wp_cli_phar(paths);
    if target.is_file() {
        return Ok(None);
    }
    fs::create_dir_all(target.parent().expect("phar has a parent"))?;
    let tmp = target.with_extension("download");
    let tag = latest_tag(WP_CLI_LATEST)?;
    let version = tag.trim_start_matches('v');
    let url = format!("https://github.com/wp-cli/wp-cli/releases/download/{tag}/wp-cli-{version}.phar");
    curl_to(&url, &tmp)?;
    let expected = curl_text(&format!("{url}.sha512"))?.split_whitespace().next().unwrap_or_default().to_string();
    let actual = crate::releases::sha512_hex(&tmp)?;
    if expected.len() != 128 || expected != actual {
        let _ = fs::remove_file(&tmp);
        return Err(err("wp-cli.phar checksum mismatch; not installed"));
    }
    fs::rename(tmp, target)?;
    Ok(Some(version.to_string()))
}

/// The tag that a GitHub `releases/latest` page redirects to, read without following it.
/// Only the headers (`-I`): Windows' own curl 8.8.0 fails with `-w`, and `/dev/null` is no file there.
fn latest_tag(page: &str) -> io::Result<String> {
    let out = Command::new(sys::curl()).args(["-fsSI", "--proto", "=https", page]).output()?;
    match location(&String::from_utf8_lossy(&out.stdout)).and_then(release_tag) {
        Some(tag) if out.status.success() => Ok(tag),
        _ => Err(err(format!("could not read the newest release from {page}"))),
    }
}

/// Where a response's headers redirect to. HTTP/2 names are in lower case, HTTP/1.1's are not.
fn location(headers: &str) -> Option<&str> {
    headers.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("location").then(|| value.trim())
    })
}

/// `v2.12.0` from `https://github.com/<owner>/<repo>/releases/tag/v2.12.0`: a `v`, then only
/// digits and dots, since the tag goes into download URLs.
fn release_tag(url: &str) -> Option<String> {
    let tag = url.trim().rsplit_once("/releases/tag/")?.1;
    let number = tag.strip_prefix('v')?;
    let ok = number.starts_with(|c: char| c.is_ascii_digit()) && number.chars().all(|c| c.is_ascii_digit() || c == '.');
    ok.then(|| tag.to_string())
}

fn curl_to(url: &str, out: &Path) -> io::Result<()> {
    let status = Command::new(sys::curl()).args(["-fsSL", "--proto", "=https", "-o"]).arg(out).arg(url).status()?;
    if status.success() { Ok(()) } else { Err(err(format!("download failed: {url}"))) }
}

/// A small text download (a checksum, a release's JSON).
pub fn curl_text(url: &str) -> io::Result<String> {
    let out = Command::new(sys::curl()).args(["-fsSL", "--proto", "=https", url]).output()?;
    if !out.status.success() {
        return Err(err(format!("download failed: {url}")));
    }
    String::from_utf8(out.stdout).map_err(|_| err(format!("{url} is not text")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_release_is_the_tag_its_page_redirects_to() {
        let tag = |url: &str| release_tag(url);
        assert_eq!(tag("https://github.com/wp-cli/wp-cli/releases/tag/v2.12.0\n").as_deref(), Some("v2.12.0"));
        assert_eq!(tag(""), None, "no redirect");
        assert_eq!(tag("https://github.com/wp-cli/wp-cli/releases"), None, "no tag");
        assert_eq!(tag("https://github.com/wp-cli/wp-cli/releases/tag/2.12.0"), None, "WP-CLI's tags start with v");
        assert_eq!(tag("https://github.com/wp-cli/wp-cli/releases/tag/v"), None);
        assert_eq!(tag("https://github.com/wp-cli/wp-cli/releases/tag/v2.12.0/../../x"), None, "only a version");
    }

    #[test]
    fn a_redirect_is_read_from_the_headers() {
        let to = "https://github.com/wp-cli/wp-cli/releases/tag/v3.0.1";
        assert_eq!(
            location(&format!("HTTP/2 302 \r\ndate: Sun, 27 Dec 2026 15:00:00 GMT\r\nlocation: {to}\r\n\r\n")),
            Some(to)
        );
        assert_eq!(location(&format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\n\r\n")), Some(to));
        assert_eq!(location("HTTP/2 200 \r\ncontent-location: /x\r\n\r\n"), None, "no redirect");
    }

    /// The shims are hard links to the installed devid: `php`, or `php.exe` on Windows (D-066),
    /// where the files an install replaces step aside and go once nothing runs them.
    #[test]
    fn shims_are_hard_links_to_the_installed_binary() {
        let paths = Paths { home: std::env::temp_dir().join(format!("devid-shim-test-{}", std::process::id())) };
        for _ in 0..2 {
            install_binary(&paths).unwrap(); // twice: re-linking an existing install works
            let installed = fs::metadata(installed_bin(&paths)).unwrap();
            for shim in SHIMS {
                let link = fs::symlink_metadata(command_file(&paths, shim)).unwrap();
                assert!(!link.is_symlink(), "{shim} is not a symlink");
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    assert_eq!(link.ino(), installed.ino(), "{shim} is the installed devid");
                }
                #[cfg(windows)]
                assert_eq!(link.len(), installed.len(), "{shim} is the installed devid");
            }
        }
        let left: Vec<String> = fs::read_dir(bin_dir(&paths))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".old"))
            .collect();
        assert!(left.is_empty(), "nothing runs them, so nothing is left aside: {left:?}");
        fs::remove_dir_all(&paths.home).unwrap();
    }

    /// `~/.devid/bin` follows the Node.js settings, and Devid deletes only names it put there itself.
    #[test]
    fn node_commands_come_and_go_with_the_default() {
        use crate::{config, node::Tool};
        let paths = Paths { home: std::env::temp_dir().join(format!("devid-node-link-{}", std::process::id())) };
        fs::create_dir_all(bin_dir(&paths)).unwrap();
        fs::write(installed_bin(&paths), "devid").unwrap();
        let mut node = config::Node::default();
        link_node(&paths, &node);
        assert!(!paths.home.join("node").exists(), "no Node.js of Devid's leaves no trace");

        let tool = Tool::Node("24".into());
        fs::create_dir_all(tool.program(&paths).parent().unwrap()).unwrap();
        fs::write(tool.program(&paths), "").unwrap();
        fs::write(tool.dir(&paths).join(".devid-version"), "24.24.0").unwrap();
        fs::create_dir_all(Tool::Corepack.program(&paths).parent().unwrap()).unwrap();
        fs::write(Tool::Corepack.program(&paths), "").unwrap();
        let theirs = command_file(&paths, "mine");
        fs::write(&theirs, "the user's").unwrap();
        node.default = "24".into();
        link_node(&paths, &node);
        assert_eq!(linked_node(&paths), ["corepack", "node", "node24", "npm", "npx", "yarn"]);
        assert_eq!(cfg!(windows), bin_dir(&paths).join("npm.cmd").exists());
        node.default = config::OWN.into();
        link_node(&paths, &node);
        assert_eq!(linked_node(&paths), ["node24"]);
        assert!(!command_file(&paths, "npm").exists() && !bin_dir(&paths).join("npm.cmd").exists());
        assert_eq!(fs::read_to_string(&theirs).unwrap(), "the user's");
        fs::remove_dir_all(&paths.home).unwrap();
    }

    #[test]
    fn every_supported_php_has_a_versioned_command() {
        for v in crate::php::SUPPORTED {
            assert!(SHIMS.contains(&format!("php{v}").as_str()), "php{v} is a shim");
        }
        assert_eq!(commands()[0], "devid");
        assert!(commands().contains(&"mailpit"));
    }

    /// Windows' PATH in the registry (D-066): Devid's bin goes first, once, whatever case or trailing
    /// `\\` an earlier copy of it has, and comes out without touching the rest.
    #[test]
    fn the_registry_path_gets_devids_bin_first() {
        let bin = r"C:\Users\me\.devid\bin";
        let path = r"%USERPROFILE%\AppData\Local\Microsoft\WindowsApps;C:\Tools;;c:\users\ME\.devid\bin\";
        let on = path_with(path, bin, true);
        assert_eq!(on, format!(r"{bin};%USERPROFILE%\AppData\Local\Microsoft\WindowsApps;C:\Tools;"));
        assert_eq!(path_with(&on, bin, true), on, "already first: no change");
        assert_eq!(path_with(&on, bin, false), r"%USERPROFILE%\AppData\Local\Microsoft\WindowsApps;C:\Tools;");
        assert_eq!(path_with("", bin, true), bin, "a user with no PATH of their own");
        assert_eq!(path_with("", bin, false), "");
        assert_eq!(path_with(bin, bin, false), "");
        // On, then off, gives back the PATH as it was: GitHub's runner ends its user Path with `;`.
        for before in
            [r"%USERPROFILE%\.cargo\bin;%USERPROFILE%\AppData\Local\Microsoft\WindowsApps;", r"C:\A;;C:\B", "C:\\A"]
        {
            assert_eq!(path_with(&path_with(before, bin, true), bin, false), before);
        }
    }

    /// Another program's folder may come before Devid's bin, unless it holds one of Devid's commands.
    #[test]
    fn the_registry_path_may_have_other_folders_before_devids_bin() {
        let bin = r"C:\Users\me\.devid\bin";
        let php = |e: &str| e == r"C:\xampp\php";
        assert!(path_finds(&format!(r"C:\Codex\bin;{bin};C:\xampp\php"), bin, php));
        assert!(path_finds(r";c:\users\ME\.devid\bin\;", bin, php), "case and a trailing `\\` do not count");
        assert!(!path_finds(&format!(r"C:\xampp\php;{bin}"), bin, php), "another php comes first");
        assert!(!path_finds(r"C:\Codex\bin;C:\Tools", bin, php) && !path_finds("", bin, php));

        let var = |name: &str| (name == "USERPROFILE").then(|| r"C:\Users\me".to_string());
        assert_eq!(expand_vars(r"%USERPROFILE%\bin", var), r"C:\Users\me\bin");
        assert_eq!(expand_vars(r"D:\50%\%NOPE%\%USERPROFILE%", var), r"D:\50%\%NOPE%\C:\Users\me");
    }

    /// Startup files are Unix's: Windows keeps PATH in the registry (`path_with`).
    #[cfg(unix)]
    #[test]
    fn rc_line_is_added_once_and_removed_cleanly() {
        let dir = std::env::temp_dir().join(format!("devid-rc-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let rc = dir.join(".zshrc");
        fs::write(&rc, "export FOO=1\nexport PATH=\"/x:$PATH\"").unwrap(); // no trailing newline
        let paths = Paths { home: PathBuf::from("/Users/me/.devid") };
        let line = rc_line(&paths, &rc);
        assert_eq!(line, "export PATH=\"/Users/me/.devid/bin:$PATH\" # added by devid");

        assert!(ensure_rc_line(&rc, &line).unwrap());
        assert!(!ensure_rc_line(&rc, &line).unwrap(), "idempotent");
        let text = fs::read_to_string(&rc).unwrap();
        assert!(text.ends_with(&format!("$PATH\"\n{line}\n")), "appended last so Devid's php wins");

        assert!(remove_rc_line(&rc).unwrap());
        assert_eq!(fs::read_to_string(&rc).unwrap(), "export FOO=1\nexport PATH=\"/x:$PATH\"\n");
        assert!(!remove_rc_line(&rc).unwrap());

        let own = dir.join(".zshenv"); // a file Devid created goes again
        assert!(ensure_rc_line(&own, &line).unwrap());
        assert!(remove_rc_line(&own).unwrap());
        assert!(!own.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// fish (D-059): Devid's own file in conf.d, on every OS, made with its folder and deleted again.
    /// Startup files are Unix's: Windows keeps PATH in the registry (`path_with`).
    #[cfg(unix)]
    #[test]
    fn fish_gets_its_own_conf_d_file() {
        let home = std::env::temp_dir().join(format!("devid-fish-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let rcs = rc_files_for("/usr/bin/fish", &home);
        assert_eq!(rcs, [home.join(".config/fish/conf.d/devid.fish")]);
        assert_eq!(rc_files_for("/bin/bash", &home), crate::platform::rc_files_for("/bin/bash", &home));

        let paths = Paths { home: PathBuf::from("/home/me/.devid") };
        let fish = &rcs[0];
        let line = rc_line(&paths, fish);
        assert_eq!(line, "fish_add_path --global --move --path '/home/me/.devid/bin' # added by devid");
        assert!(!rc_has_line(&paths, fish));
        assert!(ensure_rc_line(fish, &line).unwrap(), "conf.d is made too");
        assert!(rc_has_line(&paths, fish));
        assert_eq!(fs::read_to_string(fish).unwrap(), format!("{line}\n"));
        assert!(remove_rc_line(fish).unwrap());
        assert!(!fish.exists(), "Devid's own file goes");
        let odd = Paths { home: PathBuf::from("/home/o'neil/.devid") };
        assert_eq!(
            rc_line(&odd, fish),
            r"fish_add_path --global --move --path '/home/o\'neil/.devid/bin' # added by devid"
        );
        fs::remove_dir_all(&home).unwrap();
    }

    /// Taking Devid off PATH cleans every file it may have written, whatever the shell is now.
    /// Startup files are Unix's: Windows keeps PATH in the registry (`path_with`).
    #[cfg(unix)]
    #[test]
    fn every_startup_file_devid_may_have_written() {
        let home = Path::new("/home/me");
        let mut want = vec![".bash_profile", ".config/fish/conf.d/devid.fish", ".profile", ".zshenv", ".zshrc"];
        // Devid writes ~/.bashrc only on Linux; macOS's bash gets ~/.bash_profile.
        if cfg!(not(target_os = "macos")) {
            want.push(".bashrc");
        }
        let mut want: Vec<PathBuf> = want.into_iter().map(|f| home.join(f)).collect();
        want.sort();
        assert_eq!(all_rc_files(home), want);
    }

    #[cfg(not(windows))]
    #[test]
    fn app_login_item_round_trips_its_path() {
        let plist = app_agent_plist("/Users/a&b/Devid.app/Contents/MacOS/devid-gui");
        assert!(plist.contains("<string>/Users/a&amp;b/Devid.app/Contents/MacOS/devid-gui</string>"));
        assert!(plist.contains("<string>--background</string>") && plist.contains("<string>Aqua</string>"));
        let args = &plist[plist.find("<key>ProgramArguments</key>").unwrap()..];
        let start = args.find("<string>").unwrap() + 8;
        let end = start + args[start..].find("</string>").unwrap();
        assert_eq!(xml_unescape(&args[start..end]), "/Users/a&b/Devid.app/Contents/MacOS/devid-gui");
    }

    /// The Run value, under a key of the test's own rather than the user's real Run key.
    #[cfg(windows)]
    #[test]
    fn app_login_item_in_the_run_key() {
        use super::run_key::*;
        let base = format!(r"Software\Devid-test-{}", std::process::id());
        let (run, approved) = (format!(r"{base}\Run"), format!(r"{base}\Approved"));
        let app = r"C:\Users\A B\AppData\Local\Programs\Devid\devid-gui.exe";
        assert_eq!(command(app), format!("\"{app}\" --background"));
        assert_eq!(program(&command(app)).as_deref(), Some(app));
        assert_eq!(program(r"C:\x\devid-gui.exe --background").as_deref(), Some(r"C:\x\devid-gui.exe"));

        assert_eq!(read(&run, &approved), None);
        write(&run, &approved, app).unwrap();
        assert_eq!(read(&run, &approved).as_deref(), Some(app));
        // Task Manager's "Disabled": 03 then a time stamp.
        let off = std::process::Command::new("reg")
            .args([
                "add",
                &format!(r"HKCU\{approved}"),
                "/v",
                VALUE,
                "/t",
                "REG_BINARY",
                "/d",
                "030000000000000000000000",
                "/f",
            ])
            .output()
            .unwrap();
        assert!(off.status.success());
        assert_eq!(read(&run, &approved), None, "turned off in Task Manager");
        write(&run, &approved, app).unwrap();
        assert_eq!(read(&run, &approved).as_deref(), Some(app), "turning it on again clears that");
        remove(&run, &approved).unwrap();
        assert_eq!(read(&run, &approved), None);
        remove(&run, &approved).unwrap();
        let _ = std::process::Command::new("reg").args(["delete", &format!(r"HKCU\{base}"), "/f"]).output();
    }
}
