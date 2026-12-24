//! D-031: the two "at login" settings. `autostart` decides whether nginx and php-fpm start with
//! the daemon; `login-item` writes (never loads) the desktop app's LaunchAgent, or on Windows its
//! value under the Run key (Phase 17 W5b), here a test key of its own (`DEVID_RUN_KEY`). On Linux
//! the app does not open at login (D-069), so `login-item on` says so and writes nothing.
mod common;
use common::*;
use std::{fs, path::Path};

#[test]
fn autostart_and_login_item() {
    let root = temp_root("devid-login-it");
    let home = root.join("home");
    let user = root.join("user"); // the daemon's HOME, so ~/Library/LaunchAgents is a test folder
    fs::create_dir_all(&user).unwrap();
    let (b85, nginx) = (fake_build(&root, "8.5"), fake_nginx(&root, &home));
    let s = |p: &Path| p.to_str().unwrap().to_string();
    // On Windows the Run key is in the registry, not under HOME: a test key under HKCU instead.
    let run_key = format!(r"Software\Devid-test-login-{}", std::process::id());
    let env = [("HOME", s(&user)), ("DEVID_RUN_KEY", run_key.clone())];
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();

    let daemon = start_daemon_env(&home, &env);
    assert!(devid(&home, &["php", "install", "8.5", "--from", &s(&b85)]).status.success());
    assert!(devid(&home, &["server", "install", "nginx", "--from", &s(&nginx)]).status.success());
    wait_for("nginx running", || json(&home, &["status", "--json"])["server_status"] == "running");
    assert_eq!(json(&home, &["status", "--json"])["autostart"], true, "on by default");

    // The login item is written for the next login only, and removed again. Linux has none (D-069).
    let app = root.join("devid-gui");
    fs::write(&app, "").unwrap();
    let out = devid(&home, &["login-item", "on", "--app", &s(&app)]);
    let written = || login_item_written(&user, &run_key);
    if devid_daemon::platform::APP_AT_LOGIN {
        assert!(out.status.success(), "{}", stderr(&out));
        assert!(String::from_utf8_lossy(&out.stdout).contains("Devid opens at login"));
        assert!(written().unwrap().contains(&s(&app)));
        assert_eq!(json(&home, &["status", "--json"])["login_item"], s(&app));
    } else {
        assert!(stderr(&out).contains("does not open at login on Linux"), "{}", stderr(&out));
    }
    assert!(devid(&home, &["login-item", "off"]).status.success());
    assert_eq!(written(), None);
    assert_eq!(json(&home, &["status", "--json"])["login_item"], serde_json::Value::Null);
    if devid_daemon::platform::APP_AT_LOGIN {
        assert!(stderr(&devid(&home, &["login-item", "on"])).contains("not installed"), "default app missing");
    }

    // Autostart off: after the daemon restarts (as at login), nginx and php-fpm wait for `start all`.
    assert!(devid(&home, &["autostart", "off"]).status.success());
    daemon.stop();
    let daemon = start_daemon_env(&home, &env);
    let status = json(&home, &["status", "--json"]);
    assert_eq!(status["autostart"], false);
    assert_ne!(status["server_status"], "running", "{status}");
    assert_eq!(proc_of(&status, "8.5").0, "stopped");
    assert!(devid(&home, &["start", "all"]).status.success());
    wait_for("nginx running", || json(&home, &["status", "--json"])["server_status"] == "running");
    assert!(devid(&home, &["autostart", "on"]).status.success());

    daemon.stop();
    if cfg!(windows) {
        let _ = std::process::Command::new("reg").args(["delete", &format!(r"HKCU\{run_key}"), "/f"]).output();
    }
    fs::remove_dir_all(&root).unwrap();
}

/// The login item as written: the LaunchAgent's plist, or on Windows the Run value.
fn login_item_written(user: &Path, run_key: &str) -> Option<String> {
    if cfg!(windows) {
        let key = format!(r"HKCU\{run_key}\Run");
        let out = std::process::Command::new("reg").args(["query", &key, "/v", "Devid"]).output().unwrap();
        return out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned());
    }
    fs::read_to_string(user.join("Library/LaunchAgents/dev.devid.app.plist")).ok()
}
