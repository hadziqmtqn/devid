//! Linux (Phase 19 X2, D-069): `xdg-open`, the file manager and a running copy of the app over
//! D-Bus, the desktop's terminals (`devid_daemon::platform::linux`), and GTK for the clipboard, the
//! folder dialog, the window's focus and the dark theme.

use super::unix::{WAIT_FOR_ENTER, sh_quote, write_script};
use devid_daemon::{
    paths::user_home,
    platform::linux::{default_terminal, terminals as found_terminals},
};
use gtk::{
    gio,
    glib::{self, prelude::*},
    prelude::*,
};
use serde_json::{Value, json};
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{OnceLock, mpsc},
    time::{Duration, Instant},
};

/// The app's name for the desktop: its menu entry, its icon and its place on the session bus. The
/// same as `identifier` in tauri.conf.json.
pub const APP_ID: &str = "dev.devid.app";
/// Where GTK's own `Activate` of a running copy is (tauri.linux.conf.json turns it on).
const APP_PATH: &str = "/dev/devid/app";

/// The file manager, as the app's messages name it.
pub const FILE_MANAGER: &str = "the file manager";

/// The kind of script a terminal runs.
pub const SCRIPT_EXT: &str = "sh";

/// Before GTK starts, first in main.
///
/// GTK 3 names the window to the desktop by the program's name, which would be "devid-gui". No menu
/// entry is called that, so the title bar and the task bar would show the desktop's stand-in icon.
///
/// `GTK_USE_PORTAL` sends GTK's folder dialog through the desktop's portal, so each desktop shows its
/// own. GTK reads it once; `program` keeps it from the programs the app opens.
pub fn before_gtk() {
    glib::set_prgname(Some(APP_ID));
    if std::env::var_os("GTK_USE_PORTAL").is_none() {
        // SAFETY: called first in main, before any thread starts.
        unsafe { std::env::set_var("GTK_USE_PORTAL", "1") };
    }
}

/// How long a terminal has to say that it cannot start, as in the TUI.
const TERMINAL_FAILS_WITHIN: Duration = Duration::from_millis(500);
/// `xdg-open` tries one program after another. On a desktop it does not know, it stays for as long as
/// the program it opened.
const OPEN_FAILS_WITHIN: Duration = Duration::from_secs(5);

/// Something only the main thread may do, from any thread. None without GTK, as in the tests: no main
/// loop runs there, and what GLib leaves for one would be waited for without end. `gtk::init` makes the
/// main thread the owner of GLib's main context for good, so in the app its loop always runs this. Once
/// that loop has ended, the wait lasts until the process is gone, a moment later.
fn on_main<T: Send + 'static>(what: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    if !gtk::is_initialized() {
        return None;
    }
    let (tx, rx) = mpsc::channel();
    glib::MainContext::default().invoke(move || {
        let _ = tx.send(what());
    });
    rx.recv().ok()
}

/// The click that asks for another program, as that program's startup id: a token on Wayland, the time
/// of the click on X11. Without one a window of a program that runs already, a browser or GNOME
/// Terminal, stays behind this one, as if the click had done nothing.
fn click_token() -> Option<String> {
    unsafe extern "C" {
        fn gdk_x11_display_get_user_time(display: *mut gtk::gdk::ffi::GdkDisplay) -> u32;
    }
    on_main(|| {
        let display = gtk::gdk::Display::default()?;
        match display.type_().name() {
            "GdkWaylandDisplay" => {
                // GIO insists on a program here. GTK does not read it.
                let any = gio::AppInfo::create_from_commandline("true", None, gio::AppInfoCreateFlags::NONE).ok()?;
                display.app_launch_context()?.startup_notify_id(Some(&any), &[]).map(Into::into)
            }
            "GdkX11Display" => {
                // SAFETY: an X11 display, on the main thread.
                let time =
                    unsafe { gdk_x11_display_get_user_time(glib::translate::ToGlibPtr::to_glib_none(&display).0) };
                (time > 0).then(|| format!("devid-{}-{time}_TIME{time}", std::process::id()))
            }
            _ => None,
        }
    })?
}

/// Starts another program: an error when it fails within `limit`. One that runs on is collected when
/// it ends, or it would stay behind as a dead process until the app closes.
fn program(mut cmd: Command, limit: Duration) -> Result<(), String> {
    if let Some(token) = click_token() {
        cmd.env("XDG_ACTIVATION_TOKEN", &token).env("DESKTOP_STARTUP_ID", token);
    }
    let name = cmd.get_program().to_string_lossy().into_owned();
    cmd.env_remove("GTK_USE_PORTAL").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("{name}: {e}"))?;
    let start = Instant::now();
    while start.elapsed() < limit {
        match child.try_wait() {
            Ok(Some(s)) if s.success() => return Ok(()),
            Ok(Some(s)) => return Err(format!("{name} failed ({s})")),
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(format!("{name}: {e}")),
        }
    }
    std::thread::spawn(move || child.wait());
    Ok(())
}

fn xdg_open(target: impl AsRef<std::ffi::OsStr>) -> Result<(), String> {
    let mut cmd = Command::new("xdg-open");
    cmd.arg(target);
    program(cmd, OPEN_FAILS_WITHIN)
}

/// A URL in the default browser.
pub fn open_url(url: &str) -> Result<(), String> {
    xdg_open(url)
}

/// A text file in the default text editor.
pub fn edit_file(path: &str) -> Result<(), String> {
    xdg_open(path)
}

/// A file or folder, selected in the file manager, or the folder it is in where no file manager
/// offers that (Dolphin as a Flatpak). A hidden folder such as `~/.devid` opens itself, since file
/// managers do not show it in the folder it is in. One that is gone is not asked for, since Thunar
/// 4.18.8 crashes on it (X1): its folder opens, and the message says so.
pub fn reveal(path: &str) -> Result<(), String> {
    let path = Path::new(path);
    if !path.exists() {
        xdg_open(nearest_folder(path))?;
        return Err(format!("{} is not there any more; its folder is open instead", path.display()));
    }
    let (method, folder) =
        if is_hidden_folder(path) { ("ShowFolders", path) } else { ("ShowItems", nearest_folder(path)) };
    let uri = glib::filename_to_uri(path, None).map_err(|e| e.to_string())?.to_string();
    let args = (vec![uri], click_token().unwrap_or_default()).to_variant();
    let manager = "org.freedesktop.FileManager1";
    let shown =
        call(manager, "/org/freedesktop/FileManager1", manager, method, &args, gio::DBusCallFlags::NONE, 10_000);
    shown.map(|_| ()).or_else(|_| xdg_open(folder))
}

fn is_hidden_folder(path: &Path) -> bool {
    path.is_dir() && path.file_name().is_some_and(|n| n.as_encoded_bytes().starts_with(b"."))
}

/// The folder a path is in, or the closest one above it that exists.
fn nearest_folder(path: &Path) -> &Path {
    path.ancestors().skip(1).find(|p| p.is_dir()).unwrap_or(Path::new("/"))
}

/// A folder in the desktop's terminal; the name of the terminal it opened.
pub fn open_terminal(path: &str) -> Result<String, String> {
    let terminal = default_terminal()?;
    program(terminal.in_folder(path), TERMINAL_FAILS_WITHIN).map(|_| terminal.name)
}

/// `devid <action>` in the desktop's terminal, which may ask for the sudo password and prints its
/// steps, as from the TUI. A terminal closes with the script, so the script waits for Enter.
pub fn run_in_terminal(devid: &Path, action: &str, run_dir: &Path) -> Result<String, String> {
    let script = run_dir.join(format!("devid-{action}.{SCRIPT_EXT}"));
    let devid = sh_quote(&devid.display().to_string());
    write_script(&script, &format!("#!/bin/sh\n{devid} {action}\n{WAIT_FOR_ENTER}"))?;
    let terminal = default_terminal()?;
    program(terminal.run_script(&script), TERMINAL_FAILS_WITHIN).map(|_| terminal.name)
}

/// The desktop's terminals, the default first. A `path` is the program's name.
pub fn terminals() -> Vec<Value> {
    found_terminals().into_iter().map(|t| json!({"name": t.name, "path": t.program})).collect()
}

/// The name of a terminal that `terminals` lists.
pub fn terminal_name(app: &Path) -> Option<String> {
    found_terminals().into_iter().find(|t| Path::new(&t.program) == app).map(|t| t.name)
}

/// Opens a script (`client_script`'s) in a terminal that `terminals` lists.
pub fn open_script_in(app: &Path, script: &Path) -> Result<(), String> {
    let terminal = found_terminals().into_iter().find(|t| Path::new(&t.program) == app);
    let terminal = terminal.ok_or_else(|| format!("{} is not a terminal here", app.display()))?;
    program(terminal.run_script(script), TERMINAL_FAILS_WITHIN)
}

/// GTK's clipboard lives on the main thread.
pub fn copy(text: &str) -> Result<(), String> {
    let text = text.to_string();
    let copied = on_main(move || {
        let clipboard = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
        clipboard.set_text(&text);
        // For the clipboard manager, or the text would go with the app.
        clipboard.store();
    });
    copied.ok_or_else(|| "Could not copy to the clipboard".into())
}

/// GTK's native folder dialog: the desktop's own through the portal (`before_gtk`), or GTK's where no
/// portal picks folders. `None` when the user cancels. It always starts at the home folder: left to
/// itself it starts at GNOME's list of recent files, which has no folders to choose.
pub fn choose_folder(window: &tauri::WebviewWindow, prompt: &str, _from_home: bool) -> Result<Option<String>, String> {
    let (tx, rx) = mpsc::channel();
    let (win, prompt) = (window.clone(), prompt.to_string());
    window
        .run_on_main_thread(move || {
            let parent = win.gtk_window().ok();
            let action = gtk::FileChooserAction::SelectFolder;
            let dialog = gtk::FileChooserNative::new(Some(&prompt), parent.as_ref(), action, None, None);
            dialog.set_modal(true);
            dialog.set_current_folder(user_home());
            // GTK does not keep a native dialog, so this does until it answers.
            let alive = Cell::new(Some(dialog.clone()));
            dialog.connect_response(move |dialog, response| {
                let picked = (response == gtk::ResponseType::Accept).then(|| dialog.filename()).flatten();
                let _ = tx.send(picked);
                alive.take();
            });
            dialog.show();
        })
        .map_err(|e| e.to_string())?;
    let picked = rx.recv().map_err(|_| "the folder dialog did not open")?;
    Ok(picked.map(|p| p.display().to_string()))
}

/// The app binary at the path this process started from, as (device, inode). `/proc/self/exe`, and
/// so `current_exe()`, follows the running file: after an update it names the deleted one.
pub fn binary_id() -> Option<(u64, u64)> {
    static STARTED_FROM: OnceLock<Option<PathBuf>> = OnceLock::new();
    file_id(STARTED_FROM.get_or_init(|| std::env::current_exe().ok()).as_deref()?)
}

fn file_id(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.dev(), meta.ino()))
}

/// Whether this is the only copy. One that runs already is asked to show its window, with the token
/// the menu gave this launch: Wayland lets a window come forward only with one. GTK hands a second
/// launch over by itself too (`enableGTKAppId`), but tao 0.38 ends it before its message has left.
pub fn first_copy(_restarted: bool) -> bool {
    let (bus, flags) = ("org.freedesktop.DBus", gio::DBusCallFlags::NO_AUTO_START);
    let runs = call(bus, "/org/freedesktop/DBus", bus, "NameHasOwner", &(APP_ID,).to_variant(), flags, 3_000)
        .is_ok_and(|v| v.child_value(0).get::<bool>() == Some(true));
    if !runs {
        return true;
    }
    let token = |env: &str| std::env::var(env).ok();
    let args = activation(token("XDG_ACTIVATION_TOKEN"), token("DESKTOP_STARTUP_ID"));
    // An error means that the other copy ended meanwhile, as it does when it restarts after an
    // update: then this one takes its place.
    call(APP_ID, APP_PATH, "org.freedesktop.Application", "Activate", &args, flags, 3_000).is_err()
}

/// GTK reopens the running copy itself: another `RunEvent::Ready` (main.rs).
pub fn on_open_again(_open: impl Fn() + Send + 'static) {}

/// Opens this running app again with a token, as the menu does, so that a Wayland desktop lets its
/// window come forward: the token of a click on a notification. On the main thread.
pub fn come_forward(token: &str) {
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else { return };
    bus.call(
        Some(APP_ID),
        APP_PATH,
        "org.freedesktop.Application",
        "Activate",
        Some(&activation(Some(token.into()), Some(token.into()))),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        3_000,
        gio::Cancellable::NONE,
        |_| {},
    );
}

/// What `org.freedesktop.Application.Activate` takes.
fn activation(token: Option<String>, startup_id: Option<String>) -> glib::Variant {
    let data = glib::VariantDict::new(None);
    for (key, value) in [("activation-token", token), ("desktop-startup-id", startup_id)] {
        if let Some(value) = value {
            data.insert(key, value);
        }
    }
    glib::Variant::tuple_from_iter([data.end()])
}

/// One call on the session bus; its interface has the service's name or its own.
pub fn call(
    service: &str,
    path: &str,
    interface: &str,
    method: &str,
    args: &glib::Variant,
    flags: gio::DBusCallFlags,
    timeout_ms: i32,
) -> Result<glib::Variant, String> {
    gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
        .and_then(|bus| {
            bus.call_sync(
                Some(service),
                path,
                interface,
                method,
                Some(args),
                None,
                flags,
                timeout_ms,
                gio::Cancellable::NONE,
            )
        })
        .map_err(|e| e.to_string())
}

/// Brings the window forward, on the main thread. On X11 tao asks with the time of the last click in
/// this app. When another program was used since, Xfce takes that for old news: it raises the window
/// and leaves the keyboard with the other program. So this asks with the X server's present time.
pub fn front(window: &tauri::WebviewWindow) {
    unsafe extern "C" {
        fn gdk_x11_get_server_time(window: *mut gtk::gdk::ffi::GdkWindow) -> u32;
    }
    let gtk_window = window.gtk_window().ok();
    match gtk_window.and_then(|w| w.window().map(|inner| (w, inner))) {
        Some((w, inner)) if inner.type_().name() == "GdkX11Window" => {
            // SAFETY: an X11 window of this app, on the main thread.
            let now = unsafe { gdk_x11_get_server_time(glib::translate::ToGlibPtr::to_glib_none(&inner).0) };
            w.present_with_time(now);
        }
        _ => {
            let _ = window.set_focus();
        }
    }
}

/// Smooths text with grays, as GTK 4's apps do. Ubuntu asks for subpixels, and those come out too bold
/// wherever the page scrolls: WebKit scrolls a layer that has nothing behind its text.
pub fn smooth_text() {
    if let Some(gtk_settings) = gtk::Settings::default() {
        gtk_settings.set_gtk_xft_rgba(Some("none"));
    }
}

/// Follows the desktop's dark style, on the main thread and before the window opens. The page follows
/// GTK's theme, and GTK 3 only knows the theme's name: a dark one (Plasma, Xfce and Ubuntu's Settings
/// set one) or not. GNOME's own dark style sets `color-scheme` alone.
pub fn follow_dark_style() {
    const SCHEMA: &str = "org.gnome.desktop.interface";
    const KEY: &str = "color-scheme";
    // GSettings ends the program over a schema or a key that is not there.
    let known = gio::SettingsSchemaSource::default().and_then(|s| s.lookup(SCHEMA, true));
    if !known.is_some_and(|s| s.has_key(KEY)) {
        return;
    }
    let desktop = gio::Settings::new(SCHEMA);
    let follow = |desktop: &gio::Settings| {
        let Some(gtk_settings) = gtk::Settings::default() else { return };
        if desktop.string(KEY) == "prefer-dark" {
            gtk_settings.set_gtk_application_prefer_dark_theme(true);
        } else {
            gtk_settings.reset_property("gtk-application-prefer-dark-theme");
        }
    };
    desktop.connect_changed(Some(KEY), move |desktop, _| follow(desktop));
    follow(&desktop);
    // It tells of changes for as long as it lives.
    std::mem::forget(desktop);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(line: &str) -> Command {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", line]);
        cmd
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("devid-os-linux-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// CI, 2026-12-26: two tests started a program at the same moment. One had GLib's main context, so
    /// GLib left the other's question for a main loop, and that test waited until the job was stopped.
    #[test]
    fn without_gtk_nothing_waits_for_a_main_loop() {
        let context = glib::MainContext::default();
        let _taken = context.acquire().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || tx.send((click_token(), on_main(|| ()))));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok((None, None)));
    }

    #[test]
    fn a_program_that_cannot_start_says_so() {
        let limit = Duration::from_secs(5);
        assert_eq!(program(sh("exit 0"), limit), Ok(()));
        assert_eq!(program(sh("exit 3"), limit), Err("/bin/sh failed (exit status: 3)".into()));
        assert!(
            program(Command::new("devid-no-such-program"), limit).unwrap_err().starts_with("devid-no-such-program: ")
        );
    }

    /// X1: a terminal that had been closed stayed behind as a dead process.
    #[test]
    fn a_program_that_runs_on_is_collected_when_it_ends() {
        let dir = temp("collect");
        let pid_file = dir.join("pid");
        let line = format!("echo $$ > '{}'; sleep 0.4", pid_file.display());
        assert_eq!(program(sh(&line), Duration::from_millis(100)), Ok(()));
        let pid = std::fs::read_to_string(&pid_file).unwrap();
        let process = Path::new("/proc").join(pid.trim());
        assert!(process.exists(), "it runs on");
        let start = Instant::now();
        while process.exists() {
            assert!(start.elapsed() < Duration::from_secs(5), "a dead process is left");
            std::thread::sleep(Duration::from_millis(50));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_missing_file_opens_the_closest_folder() {
        let dir = temp("reveal");
        assert_eq!(nearest_folder(&dir.join("gone.log")), dir);
        assert_eq!(nearest_folder(&dir.join("gone/too/gone.log")), dir);
        assert_eq!(nearest_folder(Path::new("/")), Path::new("/"));
        std::fs::create_dir(dir.join(".devid")).unwrap();
        std::fs::write(dir.join(".env"), "").unwrap();
        assert!(is_hidden_folder(&dir.join(".devid")));
        assert!(!is_hidden_folder(&dir.join(".env")) && !is_hidden_folder(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_update_puts_another_file_at_the_path() {
        let dir = temp("update");
        let (app, new) = (dir.join("devid-gui"), dir.join("devid-gui.new"));
        std::fs::write(&app, "1").unwrap();
        let running = file_id(&app);
        assert!(running.is_some());
        std::fs::write(&new, "2").unwrap();
        std::fs::rename(&new, &app).unwrap();
        assert!(file_id(&app).is_some_and(|now| Some(now) != running));
        std::fs::remove_file(&app).unwrap();
        assert_eq!(file_id(&app), None, "mid-swap");
        assert!(binary_id().is_some(), "this process's own");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
