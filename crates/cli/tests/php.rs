//! PHP manager end to end, with fake `php`/`php-fpm` scripts so it runs without real PHP builds.
//! On Windows (D-066) the fakes are `php.exe` and `php-cgi.exe` stand-ins, and Devid's own pool
//! runs php-cgi in place of php-fpm.

mod common;

use common::*;
use std::{fs, path::Path};

/// A path as an ini value: as it is, or on Windows quoted with forward slashes.
fn ini_path(path: &Path) -> String {
    match cfg!(windows) {
        true => format!("\"{}\"", path.display().to_string().replace('\\', "/")),
        false => path.display().to_string(),
    }
}

/// A shipped extension's file in the installed version: `<ext>.so`, or `php_<ext>.dll` on Windows.
fn module(home: &Path, ext: &str) -> std::path::PathBuf {
    let modules = home.join("php").join("8.5").join("modules");
    match cfg!(windows) {
        true => modules.join(format!("php_{ext}.dll")),
        false => modules.join(format!("{ext}.so")),
    }
}

#[test]
fn php_install_use_supervise() {
    let root = temp_root("devid-php-it");
    let home = root.join("home");
    let (b84, b85) = (fake_build(&root, "8.4"), fake_build(&root, "8.5"));

    let mut daemon = start_daemon(&home);
    assert!(home.join("ca/cacert.pem").exists(), "cacert.pem is created at start");

    // Validation.
    assert!(stderr(&devid(&home, &["php", "use", "8.4"])).contains("not installed"));
    assert!(
        stderr(&devid(&home, &["php", "install", "8.1", "--from", b84.to_str().unwrap()])).contains("not supported")
    );
    assert!(stderr(&devid(&home, &["php", "install", "8.4", "--from", b85.to_str().unwrap()])).contains("not 8.4"));

    // Install both; the default (8.5) starts, 8.4 stays stopped.
    for (v, b) in [("8.4", &b84), ("8.5", &b85)] {
        assert!(devid(&home, &["php", "install", v, "--from", b.to_str().unwrap()]).status.success());
    }
    let ini = fs::read_to_string(home.join("php/8.5/etc/php.ini")).unwrap();
    assert!(ini.contains(&format!("curl.cainfo = {}", ini_path(&home.join("ca").join("cacert.pem")))), "{ini}");
    assert_eq!(ini.contains("\nmax_execution_time = 60\n"), cfg!(windows), "{ini}");
    match cfg!(windows) {
        true => assert!(
            fs::read_to_string(home.join("php/8.5/etc/conf.d/devid-windows.ini"))
                .unwrap()
                .contains("cgi.force_redirect = 0")
        ),
        false => {
            assert!(fs::read_to_string(home.join("php/8.5/etc/php-fpm.conf")).unwrap().contains("pm = ondemand"))
        }
    }
    assert!(module(&home, "xdebug").exists());

    wait_for("8.5 running", || proc_of(&json(&home, &["status", "--json"]), "8.5").0 == "running");
    assert_eq!(proc_of(&json(&home, &["status", "--json"]), "8.4").0, "stopped");

    // Switch the default: 8.4 starts, 8.5 stops, and the choice is saved.
    let (_, old85) = proc_of(&json(&home, &["status", "--json"]), "8.5");
    assert!(devid(&home, &["php", "use", "8.4"]).status.success());
    wait_for("8.4 running", || proc_of(&json(&home, &["status", "--json"]), "8.4").0 == "running");
    assert_eq!(proc_of(&json(&home, &["status", "--json"]), "8.5").0, "stopped");
    assert!(!alive(old85.unwrap()), "old 8.5 master was stopped");
    assert!(fs::read_to_string(home.join("config.toml")).unwrap().contains("default_php = \"8.4\""));

    // A crashed master (on Windows, the pool) is restarted with a new pid.
    let (_, pid) = proc_of(&json(&home, &["status", "--json"]), "8.4");
    devid_daemon::sys::signal(pid.unwrap() as i32, devid_daemon::sys::SIGKILL);
    wait_for("8.4 restarted", || {
        let (s, p) = proc_of(&json(&home, &["status", "--json"]), "8.4");
        s == "running" && p != pid
    });

    // Stopping the daemon stops PHP too.
    let (_, pid) = proc_of(&json(&home, &["status", "--json"]), "8.4");
    assert!(devid(&home, &["daemon", "stop"]).status.success());
    wait_for("daemon exit", || daemon.exited());
    wait_for("php-fpm exit", || !alive(pid.unwrap()));

    fs::remove_dir_all(&root).unwrap();
}

/// Regression: stopping right after php-fpm starts must not hang the daemon (signals lost at startup).
#[cfg(unix)]
#[test]
fn stop_during_php_startup_does_not_hang() {
    use std::time::{Duration, Instant};
    let root = temp_root("devid-php-stop-it");
    let home = root.join("home");
    let build = fake_build_with(&root, "8.3", SLOW_START_FPM);

    let mut daemon = start_daemon(&home);
    assert!(devid(&home, &["php", "install", "8.3", "--from", build.to_str().unwrap()]).status.success());
    assert!(devid(&home, &["php", "use", "8.3"]).status.success());
    wait_for("8.3 running", || proc_of(&json(&home, &["status", "--json"]), "8.3").0 == "running");
    let (_, pid) = proc_of(&json(&home, &["status", "--json"]), "8.3");

    let stop = Instant::now();
    assert!(devid(&home, &["daemon", "stop"]).status.success());
    wait_for("daemon exit", || daemon.exited());
    assert!(stop.elapsed() < Duration::from_secs(5), "stop took {:?}", stop.elapsed());
    assert!(!alive(pid.unwrap()));

    fs::remove_dir_all(&root).unwrap();
}

/// launchd stops the LaunchAgent with SIGTERM: the daemon must stop PHP and clean up like `stop`.
#[cfg(unix)]
#[test]
fn sigterm_stops_daemon_and_php() {
    let root = temp_root("devid-sigterm-it");
    let home = root.join("home");
    let build = fake_build(&root, "8.5");
    let mut daemon = start_daemon(&home);
    assert!(devid(&home, &["php", "install", "8.5", "--from", build.to_str().unwrap()]).status.success());
    wait_for("8.5 running", || proc_of(&json(&home, &["status", "--json"]), "8.5").0 == "running");
    let status = json(&home, &["status", "--json"]);
    let (daemon_pid, php_pid) = (status["pid"].as_u64().unwrap(), proc_of(&status, "8.5").1.unwrap());

    std::process::Command::new("kill").args(["-TERM", &daemon_pid.to_string()]).status().unwrap();
    wait_for("daemon exit", || daemon.exited());
    assert!(!alive(php_pid), "php-fpm stopped with the daemon");
    assert!(!home.join("run/devid.sock").exists(), "socket removed");
    fs::remove_dir_all(&root).unwrap();
}

/// T3: xdebug/pcov toggles write or remove conf.d/devid-<ext>.ini and restart php-fpm; `restart`.
#[test]
fn extensions_and_restart() {
    let root = temp_root("devid-php-ext-it");
    let home = root.join("home");
    let build = fake_build(&root, "8.5");
    let pcov = if cfg!(windows) { "php_pcov.dll" } else { "pcov.so" };
    fs::write(build.join("modules").join(pcov), b"").unwrap();
    let daemon = start_daemon(&home);
    assert!(devid(&home, &["php", "install", "8.5", "--from", build.to_str().unwrap()]).status.success());
    wait_for("8.5 running", || proc_of(&json(&home, &["status", "--json"]), "8.5").0 == "running");
    let ext = |s: &serde_json::Value, e: &str| s["php"][0]["extensions"][e].as_bool().unwrap();
    assert!(!ext(&json(&home, &["status", "--json"]), "xdebug"), "off by default (D-008)");

    let (_, pid) = proc_of(&json(&home, &["status", "--json"]), "8.5");
    let o = devid(&home, &["php", "ext", "8.5", "xdebug", "on"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let ini = fs::read_to_string(home.join("php/8.5/etc/conf.d/devid-xdebug.ini")).unwrap();
    assert!(ini.contains(&format!("zend_extension={}", ini_path(&module(&home, "xdebug")))), "{ini}");
    assert!(ini.contains("xdebug.start_with_request=trigger"));
    wait_for("8.5 restarted", || {
        let (s, p) = proc_of(&json(&home, &["status", "--json"]), "8.5");
        s == "running" && p != pid
    });
    assert!(ext(&json(&home, &["status", "--json"]), "xdebug"));
    assert!(devid(&home, &["php", "ext", "8.5", "pcov", "on"]).status.success());
    assert!(fs::read_to_string(home.join("php/8.5/etc/conf.d/devid-pcov.ini")).unwrap().contains(pcov));

    assert!(devid(&home, &["php", "ext", "8.5", "xdebug", "off"]).status.success());
    assert!(!home.join("php/8.5/etc/conf.d/devid-xdebug.ini").exists());
    assert!(devid(&home, &["php", "ext", "8.5", "xdebug", "off"]).status.success(), "off twice is fine");
    assert!(stderr(&devid(&home, &["php", "ext", "8.5", "opcache", "on"])).contains("unknown extension"));
    assert!(stderr(&devid(&home, &["php", "ext", "8.4", "xdebug", "on"])).contains("not installed"));

    let (_, pid) = proc_of(&json(&home, &["status", "--json"]), "8.5");
    assert!(devid(&home, &["restart", "php-8.5"]).status.success());
    wait_for("restarted", || {
        let (s, p) = proc_of(&json(&home, &["status", "--json"]), "8.5");
        s == "running" && p != pid
    });
    assert!(stderr(&devid(&home, &["restart", "php-7.4"])).contains("is not running"));

    daemon.stop();
    fs::remove_dir_all(&root).unwrap();
}

/// Windows (D-066, W3c): the pool runs no php-cgi until a connection comes, starts another while
/// every one is busy, and stops them all once the port has been quiet for the idle time.
#[cfg(windows)]
#[test]
fn php_cgi_starts_on_demand_and_stops_when_idle() {
    use std::{
        io::{BufRead, BufReader},
        net::TcpStream,
    };
    let root = temp_root("devid-php-cgi-it");
    let home = root.join("home");
    let build = fake_build(&root, "8.5");
    let daemon = start_daemon_env(&home, &[("DEVID_PHP_IDLE", "1")]);
    assert!(devid(&home, &["php", "install", "8.5", "--from", build.to_str().unwrap()]).status.success());
    wait_for("8.5 running", || proc_of(&json(&home, &["status", "--json"]), "8.5").0 == "running");
    let status = json(&home, &["status", "--json"]);
    let port = status["php"][0]["port"].as_u64().expect("the pool's port") as u16;
    let started = || fs::read_to_string(home.join("php-cgi-pids")).map(|s| s.lines().count()).unwrap_or(0);
    assert_eq!(started(), 0, "no php-cgi before a request");

    // Each connection reads the pid of the php-cgi that took it, and holds that php-cgi busy.
    let connect = || {
        let conn = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut line = String::new();
        BufReader::new(conn.try_clone().unwrap()).read_line(&mut line).unwrap();
        (conn, line.trim().parse::<u64>().unwrap())
    };
    let (first, a) = connect();
    let (second, b) = connect();
    assert_ne!(a, b, "the first php-cgi is busy, so a second one starts");
    assert!(alive(a) && alive(b));
    drop((first, second));
    wait_for("idle php-cgi stopped", || !alive(a) && !alive(b));

    // The next request starts php-cgi again.
    let (_conn, c) = connect();
    assert!(alive(c) && c != a && c != b);
    assert_eq!(started(), 3);
    daemon.stop();
    wait_for("php-cgi ended with the pool", || !alive(c));
    fs::remove_dir_all(&root).unwrap();
}
