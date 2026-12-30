//! Devid's desktop app (Phase 7, D-023, D-026): a menu-bar icon (an icon in the notification
//! area on Windows), plus a window that is created when opened and destroyed when closed. On Linux
//! it is the window alone, and closing that ends the app (Phase 19, D-069). Like the CLI, it is only
//! a daemon client: the sites and databases run on without it.

// A release build on Windows is a windowed program: no console window opens with the app.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod api;
mod mailview;
mod notify;
mod os;
#[cfg(not(target_os = "linux"))]
mod tray;
mod watch;

use std::sync::Mutex;
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

/// D-026: the window opens at this size, shrunk to fit the screen, and never gets smaller
/// than the minimum.
const SIZE: (f64, f64) = (1080.0, 680.0);
const MIN: (f64, f64) = (760.0, 520.0);

/// The app binary this process runs (`os::binary_id`): an update puts another file at its path.
static RUNNING: Mutex<Option<(u64, u64)>> = Mutex::new(None);

fn main() {
    // `devid setup` asks the installed app for its Start menu shortcut (W5b) and waits for it.
    #[cfg(windows)]
    if let Some(link) = std::env::args_os().skip_while(|a| a.to_str() != Some("--shortcut")).nth(1) {
        if let Err(e) = os::make_shortcut(std::path::Path::new(&link)) {
            eprintln!("devid-gui: {e}");
            std::process::exit(1);
        }
        return;
    }
    #[cfg(windows)]
    os::set_app_id();
    #[cfg(target_os = "linux")]
    os::before_gtk();
    // One copy runs (W5): on Windows and Linux a second launch opens the first copy's window and
    // ends; macOS's LaunchServices does this itself. `--restarted` comes from `restart`.
    if !os::first_copy(std::env::args().any(|a| a == "--restarted")) {
        return;
    }
    *RUNNING.lock().unwrap() = os::binary_id();
    // `--background` starts with the menu-bar icon only, for launch at login (G3); `--page
    // settings` opens the window on that page (after an update from the app). Linux has no icon,
    // so there the window always opens.
    let background = cfg!(not(target_os = "linux")) && std::env::args().any(|a| a == "--background");
    let page = std::env::args().skip_while(|a| a != "--page").nth(1).and_then(|p| start_page(&p));
    let app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            api::daemon,
            api::open,
            api::copy_url,
            api::copy_log_path,
            api::copy_mail_env,
            api::copy_db,
            api::copy_text,
            api::sites_folder,
            api::server_config,
            api::choose_folder,
            api::doctor,
            api::mcp_agents,
            api::mcp_add,
            api::mcp_remove,
            api::devid_check,
            api::in_terminal,
            api::terminals,
            api::open_db_client,
            api::login_item,
            api::self_update,
            api::self_update_progress,
            api::relaunch,
            api::quit,
        ])
        // The inbox's email pages (D-051). Off the main thread: each one may ask the daemon.
        .register_asynchronous_uri_scheme_protocol("mailview", |_, req, responder| {
            let path = req.uri().path().to_string();
            std::thread::spawn(move || responder.respond(mailview::reply(&path)));
        })
        .setup(move |app| {
            // Menu bar only while no window is open; in the Dock and Cmd+Tab with one (D-030).
            #[cfg(target_os = "macos")]
            app.set_activation_policy(if background {
                tauri::ActivationPolicy::Accessory
            } else {
                tauri::ActivationPolicy::Regular
            });
            #[cfg(target_os = "linux")]
            {
                os::smooth_text();
                os::follow_dark_style();
            }
            notify::start(app.handle());
            #[cfg(not(target_os = "linux"))]
            tray::start(app)?;
            watch::start(app.handle());
            let handle = app.handle().clone();
            os::on_open_again(move || {
                let app = handle.clone();
                let _ = handle.run_on_main_thread(move || open_window(&app, None));
            });
            if !background {
                open_window(app.handle(), page);
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("cannot start the Devid app");

    #[cfg(target_os = "linux")]
    let mut started = false;
    app.run(move |app, event| match event {
        // The last window closed. Quit passes an exit code and is not caught here.
        // Restarting gives the memory the window used back to the system: about 20 MB, mostly
        // graphics, stays in the process after the window and its web view are gone (D-027).
        // On Linux this event is let through, so the app ends (D-069).
        #[cfg(not(target_os = "linux"))]
        RunEvent::ExitRequested { code: None, api, .. } => {
            api.prevent_exit();
            restart(app, &["--background"]);
        }
        // Opened again from Finder or Spotlight while running.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => open_window(app, None),
        // GTK says this at the start, and again each time the app is opened while it runs
        // (`os::first_copy`, `os::come_forward`).
        #[cfg(target_os = "linux")]
        RunEvent::Ready => {
            if std::mem::replace(&mut started, true) {
                open_window(app, None);
            }
        }
        #[cfg(target_os = "linux")]
        RunEvent::Exit => notify::withdraw(),
        _ => {}
    });
}

/// Shows the window, creating it (and its web view) if it is closed, on `page` if given
/// ("settings" from the menu bar).
pub fn open_window(app: &AppHandle, page: Option<&'static str>) {
    // With a window, Devid is in the Dock and in Cmd+Tab with its icon (D-030). Closing the window
    // restarts the app as icon-only (D-027), which takes it out of both again.
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    // Linux has no icon to notice an update while the window is closed. So opening the app again, or a
    // click on a notification, starts the new version.
    #[cfg(target_os = "linux")]
    if updated() {
        let args: Vec<&str> = page.iter().flat_map(|p| ["--page", p]).collect();
        restart(app, &args);
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        front(&window);
        if let Some(page) = page {
            let _ = window.eval(format!("go('{page}')"));
        }
        return;
    }
    // Updated while only the menu-bar icon ran (the icon checks every 15 s): open the window in
    // the new version, not in this one.
    if updated() {
        restart(app, &[]);
    }
    let (width, height) = fit(app);
    let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("Devid")
        .inner_size(width, height)
        .min_inner_size(MIN.0, MIN.1)
        .center()
        // Links in an email open in the browser, never in the window (D-051).
        .on_navigation(mailview::navigate)
        // Only the app's own page has this title: windows-app-smoke.ps1 reads it to know the page is up.
        .on_document_title_changed(|_, title| eprintln!("devid-gui: the window shows the page {title:?}"))
        .on_new_window(|url, _| {
            mailview::navigate(&url);
            tauri::webview::NewWindowResponse::Deny
        });
    // Before app.js runs: this app's version (to compare with the daemon's, G4), the first page,
    // and the system, whose words the pages use (Phase 17 W5c: Explorer, this PC, Ctrl).
    let builder = builder.initialization_script(format!(
        "window.DEVID_APP_VERSION = '{}'; window.DEVID_START_PAGE = '{}'; window.DEVID_PLATFORM = '{}';",
        env!("CARGO_PKG_VERSION"),
        page.unwrap_or(""),
        std::env::consts::OS
    ));
    // System Settings look: the sidebar runs under the traffic lights, centred in the 52 px
    // toolbar row as on the design canvas (circles at 13, 19). wry puts the 14×16 buttons at
    // (x, y - 6), and each 12 px circle sits 1 px in and 2 px down (measured on macOS 14).
    #[cfg(target_os = "macos")]
    let builder = builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(tauri::LogicalPosition::new(12.0, 23.0));
    match builder.build() {
        Ok(window) => front(&window),
        Err(e) => {
            eprintln!("devid-gui: cannot open the window: {e}");
            // With neither a window nor an icon, nobody could see or end the app.
            #[cfg(target_os = "linux")]
            app.exit(1);
        }
    }
}

fn front(window: &WebviewWindow) {
    #[cfg(target_os = "linux")]
    os::front(window);
    #[cfg(not(target_os = "linux"))]
    let _ = window.set_focus();
}

/// Whether another app binary was installed over this one since it started. Not while the bundle
/// is being swapped (no file at the path), and never because the daemon's version differs: a
/// failed app install would otherwise restart the same binary forever.
pub fn updated() -> bool {
    replaced(*RUNNING.lock().unwrap(), os::binary_id())
}

fn replaced(running: Option<(u64, u64)>, now: Option<(u64, u64)>) -> bool {
    running.is_some() && now.is_some() && now != running
}

/// One of the window's pages, by name.
pub fn start_page(name: &str) -> Option<&'static str> {
    ["sites", "php", "node", "server", "mail", "databases", "logs", "agents", "settings"]
        .into_iter()
        .find(|p| *p == name)
}

/// Starts a fresh copy of the app with `args` (`--background` for the menu-bar icon only, `--page
/// <name>` for its window on that page) and quits this one. Tauri relaunches the bundle through
/// LaunchServices (`open -n`), like any other launch. Replacing this process with exec() instead
/// left the update to 0.14.0 with no icon and no window: the new image waited for a launch event
/// from LaunchServices that never came, until the app was opened again (D-048). On Windows the new
/// copy gets `--restarted`, so it waits for this one to end instead of handing over to it. On Linux
/// it hands over, gets no answer once this one is gone, and then starts (`os::first_copy`).
pub fn restart(app: &AppHandle, args: &[&str]) -> ! {
    // No `RunEvent::Exit` comes on this way out.
    #[cfg(target_os = "linux")]
    notify::withdraw();
    let mut env = app.env();
    let program = env.args_os.first().cloned().unwrap_or_default();
    let restarted = cfg!(windows).then_some("--restarted");
    env.args_os =
        std::iter::once(program).chain(args.iter().copied().chain(restarted).map(std::ffi::OsString::from)).collect();
    tauri::process::restart(&env)
}

/// The default size, shrunk to the primary screen's visible area (without the menu bar
/// and the Dock) minus a margin. Wayland names no primary screen, so any one has to do there.
fn fit(app: &AppHandle) -> (f64, f64) {
    let any = || app.available_monitors().ok()?.into_iter().next();
    let Some(monitor) = app.primary_monitor().ok().flatten().or_else(any) else {
        return SIZE;
    };
    let area = monitor.work_area().size.to_logical::<f64>(monitor.scale_factor());
    clamp(SIZE, (area.width - 40.0, area.height - 40.0))
}

fn clamp(want: (f64, f64), room: (f64, f64)) -> (f64, f64) {
    (want.0.min(room.0).max(MIN.0), want.1.min(room.1).max(MIN.1))
}

#[cfg(test)]
mod tests {
    #[test]
    fn restarts_only_for_another_binary_at_the_path() {
        let replaced = super::replaced;
        assert!(replaced(Some((1, 10)), Some((1, 11))), "the bundle was swapped");
        assert!(!replaced(Some((1, 10)), Some((1, 10))), "same binary");
        assert!(!replaced(Some((1, 10)), None), "mid-swap: no file at the path yet");
        assert!(!replaced(None, Some((1, 11))), "unknown at start");
    }

    #[test]
    fn every_page_can_be_a_start_page() {
        for page in ["sites", "php", "node", "server", "mail", "databases", "logs", "agents", "settings"] {
            assert_eq!(super::start_page(page), Some(page));
        }
        assert_eq!(super::start_page("inbox"), None);
    }

    use super::*;

    #[test]
    fn window_size_fits_the_screen_but_not_below_the_minimum() {
        assert_eq!(clamp(SIZE, (1400.0, 830.0)), SIZE, "a 1440×900 screen fits the default");
        assert_eq!(clamp(SIZE, (1240.0, 735.0)), (1080.0, 680.0), "1280×800 still fits");
        assert_eq!(clamp(SIZE, (984.0, 700.0)), (984.0, 680.0), "1024×768 shrinks the width");
        assert_eq!(clamp(SIZE, (600.0, 400.0)), MIN, "never below the minimum");
    }
}
