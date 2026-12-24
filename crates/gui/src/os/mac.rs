//! macOS: `open`, `pbcopy`, `osascript` and `.command` files run by a terminal app.

use super::unix::{sh_quote, write_script};
use serde_json::{Value, json};
use std::{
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
}
