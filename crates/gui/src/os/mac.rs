//! macOS: `open`, `pbcopy`, `osascript`, `.command` files run by a terminal app, and the user's
//! login shell.

use serde_json::{Value, json};
use std::{
    ffi::OsStr,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// The file manager, as the app's messages name it.
pub const FILE_MANAGER: &str = "Finder";

/// The kind of script a terminal app runs.
pub const SCRIPT_EXT: &str = "command";

/// `open` by its full path: an app started from a terminal inherits its PATH, where a terminal's
/// own `open` (cmux puts one first) can send URLs to its in-app browser instead of the default
/// browser.
fn open() -> Command {
    Command::new("/usr/bin/open")
}

/// A URL in the default browser.
pub fn open_url(url: &str) -> Result<(), String> {
    run(open().arg(url))
}

/// A text file in the default text editor.
pub fn edit_file(path: &str) -> Result<(), String> {
    run(open().arg("-t").arg(path))
}

/// A file or folder, selected in Finder.
pub fn reveal(path: &str) -> Result<(), String> {
    run(open().arg("-R").arg(path))
}

/// A folder in Terminal; the name of the terminal it opened.
pub fn open_terminal(path: &str) -> Result<String, String> {
    run(open().args(["-a", "Terminal"]).arg(path)).map(|_| "Terminal".into())
}

pub fn copy(text: &str) -> Result<(), String> {
    let mut child = Command::new("/usr/bin/pbcopy").stdin(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    child.stdin.take().expect("piped stdin").write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    match child.wait() {
        Ok(s) if s.success() => Ok(()),
        _ => Err("Could not copy to the clipboard".into()),
    }
}

/// macOS's folder picker, through `osascript`. `None` when the user cancels. `prompt` is one of
/// the app's fixed prompts: nothing from the page reaches the AppleScript source.
pub fn choose_folder(window: &tauri::WebviewWindow, prompt: &str, from_home: bool) -> Result<Option<String>, String> {
    let from = if from_home { " default location (path to home folder)" } else { "" };
    let script = format!("POSIX path of (choose folder with prompt \"{prompt}\"{from})");
    let out = Command::new("/usr/bin/osascript").args(["-e", &script]).output().map_err(|e| e.to_string());
    // The picker belongs to osascript. When it closes, macOS activates the app that was active
    // before, never this Accessory app, so bring the window back.
    let _ = window.set_focus();
    let out = out?;
    if !out.status.success() {
        return Ok(None); // cancelled
    }
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok(Some(if path.len() > 1 { path.trim_end_matches('/').to_string() } else { path }))
}

/// `devid <action>` in Terminal, which may ask for the sudo password and prints its steps, as
/// from the TUI: a `.command` file in `run_dir`, which macOS runs in Terminal.
pub fn run_in_terminal(devid: &Path, action: &str, run_dir: &Path) -> Result<String, String> {
    let script = run_dir.join(format!("devid-{action}.command"));
    write_script(&script, &format!("#!/bin/sh\nexec {} {action}\n", sh_quote(&devid.display().to_string())))?;
    run(open().arg(&script)).map(|_| "Terminal".into())
}

/// Writes a script only the user may run.
pub fn write_script(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| e.to_string())?;
    devid_daemon::sys::set_mode(path, 0o700).map_err(|e| e.to_string())
}

/// Opens a script (`client_script`'s) in a terminal app that `terminals` lists.
pub fn open_script_in(app: &Path, script: &Path) -> Result<(), String> {
    run(open().arg("-a").arg(app).arg(script))
}

/// What macOS calls a `.command` file, and the type it belongs to.
const SCRIPT_TYPES: [&str; 2] = ["com.apple.terminal.shell-script", "public.shell-script"];

/// The terminal apps in the Applications folders, Terminal first: apps whose document types run
/// `.command` files (the `Shell` role), as Terminal, iTerm2 and cmux declare. Editors that open
/// such a file as text declare another role.
pub fn terminals() -> Vec<Value> {
    find_terminals(&[
        PathBuf::from("/System/Applications/Utilities"),
        PathBuf::from("/Applications"),
        PathBuf::from("/Applications/Utilities"),
        devid_daemon::paths::user_home().join("Applications"),
    ])
}

fn find_terminals(dirs: &[PathBuf]) -> Vec<Value> {
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    for dir in dirs {
        let mut apps: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
        apps.sort();
        for app in apps {
            match terminal_name(&app) {
                Some(name) if !found.iter().any(|(n, _)| *n == name) => found.push((name, app)),
                _ => {}
            }
        }
    }
    found.sort_by_key(|(name, _)| (name != "Terminal", name.to_lowercase()));
    found.into_iter().map(|(name, app)| json!({"name": name, "path": app.display().to_string()})).collect()
}

/// An app's name when it runs `.command` files. A look at the bytes rules out most apps first: the
/// role's name is in the Info.plist as text, XML or binary.
pub fn terminal_name(app: &Path) -> Option<String> {
    if app.extension()? != "app" {
        return None;
    }
    let plist = app.join("Contents/Info.plist");
    if !std::fs::read(&plist).ok()?.windows(5).any(|w| w == b"Shell") {
        return None;
    }
    let out = Command::new("/usr/bin/plutil")
        .args(["-extract", "CFBundleDocumentTypes", "json", "-o", "-"])
        .arg(&plist)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let types: Value = serde_json::from_slice(&out.stdout).ok()?;
    match runs_scripts(&types) {
        true => Some(app.file_stem()?.to_string_lossy().into_owned()),
        false => None,
    }
}

/// Whether an app's `CFBundleDocumentTypes`, as JSON, run `.command` files.
fn runs_scripts(types: &Value) -> bool {
    let items = |v: &Value| v.as_array().cloned().unwrap_or_default();
    items(types).iter().any(|t| {
        t["CFBundleTypeRole"] == "Shell"
            && (items(&t["LSItemContentTypes"]).iter().any(|c| c.as_str().is_some_and(|c| SCRIPT_TYPES.contains(&c)))
                || items(&t["CFBundleTypeExtensions"]).iter().any(|e| e.as_str() == Some("command")))
    })
}

/// The `.command` file that runs a client's shim and, with a login (MongoDB), the script that the
/// client runs first. The password stays out of every command line; a JSON string is also a
/// JavaScript string literal.
pub fn client_script(
    shim: &Path,
    home: Option<&OsStr>,
    login: Option<(&Path, &str, &str)>,
) -> (String, Option<String>) {
    let mut sh = String::from("#!/bin/sh\n");
    if let Some(home) = home {
        sh += &format!("export DEVID_HOME={}\n", sh_quote(&home.to_string_lossy()));
    }
    let shim = sh_quote(&shim.display().to_string());
    let Some((js, user, password)) = login else {
        sh += &format!("exec {shim}\n");
        return (sh, None);
    };
    let file = js.display().to_string();
    sh += &format!("{shim} --shell --file {0}\nrm -f {0}\n", sh_quote(&file));
    (sh, Some(crate::api::mongosh_login(&file, user, password)))
}

/// A word as sh, bash, zsh and fish all read it: in single quotes, with each quote and backslash
/// outside them, after a backslash. Inside the quotes fish alone reads `\\` and `\'` as escapes.
fn sh_quote(text: &str) -> String {
    let quoted: String =
        text.chars().map(|c| if matches!(c, '\'' | '\\') { format!(r"'\{c}'") } else { c.into() }).collect();
    format!("'{quoted}'")
}

/// `devid <args>` as Terminal would run it: in the user's interactive login shell, so what it looks
/// for on PATH (doctor's checks, `claude` and `codex` for `devid mcp`) is what the user's PATH has.
/// An app opened from the Dock gets launchd's PATH instead.
pub fn devid_in_shell(devid: &Path, args: &[&str]) -> Result<Command, String> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    Ok(in_shell(&shell, devid, args))
}

/// `devid_in_shell`'s command. The words are in the line itself: fish has no `"$0" "$@"`.
fn in_shell(shell: &str, devid: &Path, args: &[&str]) -> Command {
    let mut line = sh_quote(&devid.display().to_string());
    for arg in args {
        line += &format!(" {}", sh_quote(arg));
    }
    let mut cmd = Command::new(shell);
    cmd.args(["-ilc", &line]);
    cmd
}

/// The app binary this process runs, as (device, inode). `devid setup` swaps the whole bundle on
/// an update, so the same path then names another file.
pub fn binary_id() -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(std::env::current_exe().ok()?).ok()?;
    Some((meta.dev(), meta.ino()))
}

/// LaunchServices keeps one copy of the app running and tells it when it is opened again
/// (`RunEvent::Reopen`), so every launch goes on.
pub fn first_copy(_restarted: bool) -> bool {
    true
}

/// See `first_copy`: macOS reopens the running copy itself.
pub fn on_open_again(_open: impl Fn() + Send + 'static) {}

fn run(cmd: &mut Command) -> Result<(), String> {
    match cmd.stdout(Stdio::null()).stderr(Stdio::null()).status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("failed ({s})")),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_apps_run_command_files() {
        let runs = |types: Value| runs_scripts(&types);
        assert!(runs(
            json!([{"CFBundleTypeRole": "Shell", "LSItemContentTypes": ["com.apple.terminal.shell-script"]}])
        ));
        assert!(runs(json!([{"CFBundleTypeRole": "Shell", "LSItemContentTypes": ["public.shell-script"]}])));
        assert!(runs(json!([{"CFBundleTypeRole": "Shell", "CFBundleTypeExtensions": ["command", "tool"]}])));
        assert!(
            !runs(json!([{"CFBundleTypeRole": "Editor", "LSItemContentTypes": ["public.shell-script"]}])),
            "an editor"
        );
        assert!(
            !runs(json!([
                {"CFBundleTypeRole": "Viewer", "LSItemContentTypes": ["com.apple.terminal.shell-script"]},
                {"CFBundleTypeRole": "Shell", "LSItemContentTypes": ["public.unix-executable"]}
            ])),
            "the role and the type belong to one entry"
        );
        assert!(!runs(Value::Null));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn terminals_come_from_the_app_folders_terminal_first() {
        let root = std::env::temp_dir().join(format!("devid-terminals-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (dir, app, role) in [
            ("a", "Zeta", "Shell"),
            ("a", "Terminal", "Shell"),
            ("a", "Notes", "Editor"),
            ("b", "Zeta", "Shell"),
            ("b", "alpha", "Shell"),
        ] {
            let contents = root.join(dir).join(format!("{app}.app/Contents"));
            std::fs::create_dir_all(&contents).unwrap();
            let plist = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>\
                 <key>CFBundleDocumentTypes</key><array><dict><key>CFBundleTypeRole</key><string>{role}</string>\
                 <key>LSItemContentTypes</key><array><string>com.apple.terminal.shell-script</string></array>\
                 </dict></array></dict></plist>\n"
            );
            std::fs::write(contents.join("Info.plist"), plist).unwrap();
        }
        std::fs::create_dir_all(root.join("a/NoPlist.app")).unwrap();
        let found = find_terminals(&[root.join("a"), root.join("b"), root.join("missing")]);
        let names: Vec<&str> = found.iter().filter_map(|t| t["name"].as_str()).collect();
        assert_eq!(names, ["Terminal", "alpha", "Zeta"]);
        assert_eq!(found[2]["path"], root.join("a/Zeta.app").display().to_string(), "the first folder wins");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_client_runs_through_its_shim() {
        let (sh, js) = client_script(Path::new("/Users/o'neil/.devid/bin/psql"), None, None);
        assert_eq!(sh, "#!/bin/sh\nexec '/Users/o'\\''neil/.devid/bin/psql'\n");
        assert_eq!(js, None);
        let (sh, _) = client_script(Path::new("/t/bin/mysql"), Some(OsStr::new("/t")), None);
        assert_eq!(sh, "#!/bin/sh\nexport DEVID_HOME='/t'\nexec '/t/bin/mysql'\n", "a test home goes along");
    }

    #[test]
    fn the_login_shell_gets_one_line_of_quoted_words() {
        let words = |devid: &str, args: &[&str]| -> Vec<String> {
            in_shell("/usr/bin/fish", Path::new(devid), args)
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(
            words("/Users/me/.devid/bin/devid", &["mcp", "agents", "--json"]),
            ["-ilc", "'/Users/me/.devid/bin/devid' 'mcp' 'agents' '--json'"]
        );
        assert_eq!(
            words("/Users/o'neil/.devid/bin/devid", &["doctor"]),
            ["-ilc", r"'/Users/o'\''neil/.devid/bin/devid' 'doctor'"]
        );
        assert_eq!(words(r"/t/a\b/devid", &["doctor"]), ["-ilc", r"'/t/a'\\'b/devid' 'doctor'"], "a backslash too");
    }

    /// The real shells, where this computer has them (CI installs zsh and fish): `devid` gets every
    /// word as it is and the PATH of a new terminal, and its output and exit code come back.
    #[test]
    fn real_shells_run_devid_as_a_new_terminal_would() {
        let root = std::env::temp_dir().join(format!("devid-shells-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bin = root.join(r"o'neil\\s\'bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(root.join(".config/fish")).unwrap();
        // zsh reads .zshrc only when it is interactive, sh and bash their files only at a login.
        for file in [".profile", ".bash_profile", ".zshrc"] {
            std::fs::write(root.join(file), "export PATH=\"/new/terminal:$PATH\"\n").unwrap();
        }
        let fish = "if status is-interactive; and status is-login\n    set -gx PATH /new/terminal $PATH\nend\n";
        std::fs::write(root.join(".config/fish/config.fish"), fish).unwrap();
        let devid = bin.join("devid");
        write_script(&devid, "#!/bin/sh\nprintf '%s\\n' \"${PATH%%:*}\" \"$@\"\nexit 7\n").unwrap();

        let args = ["mcp", "two words", "$HOME `id` \"*\"", "it's", r"a\b\\c", r"\'", r"end\", "--json"];
        let fishes = ["/usr/bin/fish", "/opt/homebrew/bin/fish", "/usr/local/bin/fish"];
        let shells = ["/bin/sh", "/bin/bash", "/bin/zsh"].into_iter().chain(fishes);
        for shell in shells.filter(|s| Path::new(s).exists()) {
            let mut cmd = in_shell(shell, &devid, &args);
            cmd.env_clear().env("HOME", &root).env("PATH", "/usr/bin:/bin").stdin(Stdio::null());
            // No terminal, as in an app opened from the Dock; an interactive shell would take over
            // the one that runs the tests.
            devid_daemon::sys::command_child(&mut cmd);
            let out = cmd.output().unwrap();
            let (said, error) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            assert_eq!(said.lines().collect::<Vec<_>>(), [&["/new/terminal"], &args[..]].concat(), "{shell}: {error}");
            assert_eq!(out.status.code(), Some(7), "{shell}: {error}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn mongodb_logs_in_from_a_file_not_the_command_line() {
        let secret = devid_daemon::db::password();
        let (sh, js) =
            client_script(Path::new("/h/bin/mongosh"), None, Some((Path::new("/h/run/in.js"), "root", &secret)));
        assert_eq!(sh, "#!/bin/sh\n'/h/bin/mongosh' --shell --file '/h/run/in.js'\nrm -f '/h/run/in.js'\n");
        let js = js.unwrap();
        assert!(js.starts_with("try { require('fs').unlinkSync(\"/h/run/in.js\"); }"), "{js}");
        assert!(js.contains(&format!("db.getSiblingDB('admin').auth(\"root\", \"{secret}\")")), "{js}");
    }
}
