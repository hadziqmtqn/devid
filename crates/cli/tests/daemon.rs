//! End to end: start the real daemon in a temporary DEVID_HOME, talk to it with the CLI, stop it.

use std::{
    path::PathBuf,
    process::{Command, Output},
    thread::sleep,
    time::{Duration, Instant},
};

const BIN: &str = env!("CARGO_BIN_EXE_devid");

fn devid(home: &PathBuf, args: &[&str]) -> Output {
    Command::new(BIN).args(args).env("DEVID_HOME", home).output().unwrap()
}

fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
    let start = Instant::now();
    while !cond() {
        assert!(start.elapsed() < Duration::from_secs(5), "timed out waiting for {what}");
        sleep(Duration::from_millis(50));
    }
}

/// While the daemon is down, the doctor says so, and its fix for name lookups names the daemon
/// rather than the helper: Devid's DNS runs in the daemon (W1 on the VM). A TLD that resolves
/// nowhere, so a Devid running on this machine cannot pass the check. Read-only.
#[test]
fn the_doctor_names_a_stopped_daemon() {
    let home = std::env::temp_dir().join(format!("devid-doctor-it-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("config.toml"), "tld = \"devidnone\"\n").unwrap();
    let doctor = String::from_utf8_lossy(&devid(&home, &["doctor"]).stdout).into_owned();
    assert!(doctor.contains("PROBLEM  daemon answers"), "{doctor}");
    let fix = |problem: &str| {
        let at = doctor.find(problem).expect(&doctor);
        doctor[at..].lines().nth(1).unwrap_or_default()
    };
    assert!(fix("PROBLEM  *.devidnone resolves").contains("start the daemon first"), "{doctor}");
    // This home's shim is on no terminal's PATH. Homebrew is where another PHP comes from on macOS only.
    let php = fix("PROBLEM  php on PATH is Devid's shim");
    assert_eq!(php.contains("Homebrew"), cfg!(target_os = "macos"), "{doctor}");
    assert_eq!(php.contains("such as /usr/bin"), cfg!(target_os = "linux"), "{doctor}");
    assert_eq!(php.contains("the system's Path"), cfg!(windows), "{doctor}");
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn daemon_lifecycle() {
    let home = std::env::temp_dir().join(format!("devid-it-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let sock = home.join("run/devid.sock");
    // Its own DNS port, so a Devid running on this machine cannot interfere.
    let dns = std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("config.toml"), format!("dns_port = {dns}\n")).unwrap();

    // Without a daemon, status fails with a helpful message.
    let out = devid(&home, &["status"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("daemon is not running"));

    let mut daemon = Command::new(BIN).args(["daemon", "run"]).env("DEVID_HOME", &home).spawn().unwrap();
    wait_for("socket", || sock.exists());

    let out = devid(&home, &["status", "--json"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let status: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(status["ok"], true);
    assert_eq!(status["server"], "nginx");
    assert_eq!(status["pid"], daemon.id());
    assert!(home.join("config.toml").exists(), "config is created on first start");

    // A second daemon refuses to start while the first one runs.
    let out = devid(&home, &["daemon", "run"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("already running"));

    assert!(devid(&home, &["daemon", "stop"]).status.success());
    wait_for("daemon exit", || daemon.try_wait().unwrap().is_some());
    assert!(!sock.exists(), "socket is removed on stop");

    // A stale socket file (daemon crashed) does not block the next start.
    std::fs::write(&sock, b"").unwrap();
    let mut daemon = Command::new(BIN).args(["daemon", "run"]).env("DEVID_HOME", &home).spawn().unwrap();
    wait_for("status after stale socket", || devid(&home, &["status"]).status.success());
    assert!(devid(&home, &["daemon", "stop"]).status.success());
    wait_for("daemon exit", || daemon.try_wait().unwrap().is_some());

    std::fs::remove_dir_all(&home).unwrap();
}
