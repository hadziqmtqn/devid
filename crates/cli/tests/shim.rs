//! M6: `php`/`composer` shims pick the PHP version per folder; setup/uninstall dry runs change nothing.
//! On Windows (D-066) a shim is a copy of devid named `php.exe` (the tests' binary and their
//! temporary folder may sit on different drives, where no hard link reaches).

mod common;

use common::*;
use std::{fs, path::Path, process::Command};

/// devid under a shim's name in `bin`: a symlink, or on Windows a copy named `<name>.exe`.
fn make_shim(bin: &Path, name: &str) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(BIN, bin.join(name)).unwrap();
    #[cfg(windows)]
    fs::copy(BIN, bin.join(format!("{name}.exe"))).unwrap();
}

/// Run the shim `name` (devid under that name) in `cwd`.
fn shim(bin_dir: &Path, name: &str, home: &Path, cwd: &Path, args: &[&str]) -> std::process::Output {
    Command::new(bin_dir.join(name)).args(args).current_dir(cwd).env("DEVID_HOME", home).output().unwrap()
}

#[test]
fn php_shim_follows_the_site_version() {
    let root = temp_root("devid-shim-it");
    let home = root.join("home");
    let projects = root.join("projects");
    for dir in ["projects/legacy/src", "projects/modern", "outside"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    let daemon = start_daemon(&home);
    // `php install` checks the version with `php -r`, so a plain fake goes in first. Then a fake
    // that prints its version, the ini dir it was given and its arguments takes its place, so the
    // test sees which one ran.
    for v in ["8.4", "8.5"] {
        let plain = fake_build(&root.join(format!("plain-{v}")), v);
        assert!(devid(&home, &["php", "install", v, "--from", plain.to_str().unwrap()]).status.success());
        #[cfg(unix)]
        fs::write(home.join(format!("php/{v}/bin/php")), format!("#!/bin/sh\necho \"{v} $PHPRC $*\"\n")).unwrap();
        #[cfg(windows)]
        stand_in(&home.join("php").join(v).join("php.exe"), "php", &[("version", v), ("echo", "1")]);
    }
    assert!(devid(&home, &["park", projects.to_str().unwrap()]).status.success());
    assert!(devid(&home, &["isolate", "8.4", "--site", "legacy"]).status.success());
    daemon.stop(); // shims must work without the daemon

    let bin = root.join("bin");
    fs::create_dir_all(&bin).unwrap();
    for name in ["php", "composer"] {
        make_shim(&bin, name);
    }
    let out = |cwd: &Path, args: &[&str]| {
        let o = shim(&bin, "php", &home, cwd, args);
        assert!(o.status.success(), "{}", stderr(&o));
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    };
    let etc84 = home.join("php").join("8.4").join("etc").display().to_string();
    assert_eq!(
        out(&projects.join("legacy/src"), &["-v"]),
        format!("8.4 {etc84} -v"),
        "isolated site, from a subfolder"
    );
    assert!(out(&projects.join("modern"), &[]).starts_with("8.5 "), "site on the default version");
    assert!(out(&root.join("outside"), &["-r", "echo 1;"]).starts_with("8.5 "), "outside any site: default");

    // composer without composer.phar explains how to get it.
    let o = shim(&bin, "composer", &home, &projects.join("modern"), &["--version"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("devid setup"), "{}", stderr(&o));

    // A version that is not installed gives a clear error instead of running something else.
    fs::write(
        home.join("config.toml"),
        fs::read_to_string(home.join("config.toml")).unwrap().replace("\"8.5\"", "\"8.3\""),
    )
    .unwrap();
    let o = shim(&bin, "php", &home, &root.join("outside"), &[]);
    assert!(stderr(&o).contains("PHP 8.3 is not installed"), "{}", stderr(&o));

    fs::remove_dir_all(&root).unwrap();
}

/// Windows has no exec, so a shim runs beside its program there (D-066) and must not be in its way:
/// Ctrl+C and the exit code are the program's, ending the shim ends the program, and what the
/// program left in the background goes on.
#[cfg(windows)]
#[test]
fn a_shim_on_windows_lives_as_long_as_its_program() {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
    const CTRL_BREAK_EVENT: u32 = 1;
    unsafe extern "system" {
        fn GenerateConsoleCtrlEvent(event: u32, group: u32) -> i32;
    }
    let root = temp_root("devid-shim-win-it");
    let home = root.join("home");
    stand_in(&home.join(r"php\8.5\php.exe"), "php", &[("version", "8.5")]);
    make_shim(&root, "php");
    let start = |command: &str| {
        // Ctrl+Break can be sent to a process group alone; Ctrl+C would reach the tests too.
        let mut php = Command::new(root.join("php.exe"));
        php.arg(command).env("DEVID_HOME", &home).creation_flags(CREATE_NEW_PROCESS_GROUP).spawn().unwrap()
    };
    let php = || pid_of(&home, "php");

    let mut shim = start("wait");
    wait_for("php to start", || php().is_some());
    // SAFETY: a plain call; the group is the shim's.
    assert_ne!(
        unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, shim.id()) },
        0,
        "{}",
        std::io::Error::last_os_error()
    );
    assert_eq!(shim.wait().unwrap().code(), Some(5), "the shim waits for php's own answer to Ctrl+Break");

    let mut shim = start("wait");
    wait_for("php to start again", || php().is_some());
    let pid = php().unwrap();
    shim.kill().unwrap();
    shim.wait().unwrap();
    wait_for("php to end with its shim", || !alive(pid));

    assert_eq!(start("background").wait().unwrap().code(), Some(0));
    wait_for("php's own background process", || php().is_some());
    std::thread::sleep(std::time::Duration::from_millis(300));
    let pid = php().expect("the background process outlives the php that started it").to_string();
    assert!(Command::new("taskkill").args(["/f", "/pid", &pid]).output().unwrap().status.success());
    wait_for("the background process to end", || php().is_none());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn setup_and_uninstall_dry_runs_change_nothing() {
    let root = temp_root("devid-setup-dry-it");
    let home = root.join("home");
    let fake_home = root.join("user");
    fs::create_dir_all(&fake_home).unwrap();
    let daemon = start_daemon(&home); // creates the CA the helper plan points at
    daemon.stop();

    let run = |args: &[&str]| {
        let o = Command::new(BIN).args(args).env("DEVID_HOME", &home).env("HOME", &fake_home).output().unwrap();
        assert!(o.status.success(), "{args:?}: {}", stderr(&o));
        String::from_utf8_lossy(&o.stdout).into_owned()
    };
    // Each system's own steps (platform/): a LaunchAgent, /etc/resolver and the keychain on macOS;
    // a systemd user unit, systemd-resolved, the CA store and Chrome's database on Linux (D-057); a
    // background task (D-068) and PATH in the registry on Windows (D-066), whose elevated step W3d's
    // second part brings.
    let (service, setup_os, uninstall_os): (&str, &[&str], &[&str]) = if cfg!(target_os = "macos") {
        ("LaunchAgent", &["/etc/resolver/test"], &["remove-trusted-cert"])
    } else if cfg!(windows) {
        ("background task", &[r"HKCU\Environment\Path"], &[r"HKCU\Environment\Path"])
    } else {
        (
            "systemd user unit",
            &["/etc/systemd/resolved.conf.d/devid.conf", "browsers' certificate databases"],
            &["update-ca-certificates --fresh", "browsers' certificate databases"],
        )
    };
    let plan = run(&["setup", "--dry-run"]);
    for expected in
        ["shims", "PATH", service, "composer.phar", "dry run: nothing changed", "install PHP 8.5", "install nginx"]
            .iter()
            .chain(setup_os)
    {
        assert!(plan.contains(expected), "setup dry run mentions {expected}:\n{plan}");
    }
    let plan = run(&["setup", "--dry-run", "--php", "8.3", "--php", "8.4", "--server", "caddy"]);
    for expected in
        ["install PHP 8.3", "install PHP 8.4", "make PHP 8.3 the default", "install caddy", "serve sites with caddy"]
    {
        assert!(plan.contains(expected), "setup dry run with choices mentions {expected}:\n{plan}");
    }
    let plan = run(&["setup", "--dry-run", "--no-php", "--no-server"]);
    assert!(!plan.contains("PHP") && !plan.contains("nginx"), "--no-php --no-server installs neither:\n{plan}");
    let plan = run(&["uninstall", "--dry-run", "--purge"]);
    for expected in [service, "PATH line", "delete"].iter().chain(uninstall_os) {
        assert!(plan.contains(expected), "uninstall dry run mentions {expected}:\n{plan}");
    }
    assert!(!plan.contains("all but"), "no databases, nothing to keep:\n{plan}");
    // D-061: --purge keeps the databases unless --delete-databases.
    fs::create_dir_all(home.join("data/mysql-8.4")).unwrap();
    let plan = run(&["uninstall", "--dry-run", "--purge"]);
    assert!(plan.contains(&format!("all but {}", home.join("data").display())), "{plan}");
    assert!(plan.contains("kept your databases") && plan.contains("mysql-8.4"), "{plan}");
    let plan = run(&["uninstall", "--dry-run", "--purge", "--delete-databases"]);
    assert!(!plan.contains("all but") && !plan.contains("kept your databases"), "{plan}");
    let alone = Command::new(BIN)
        .args(["uninstall", "--dry-run", "--delete-databases"])
        .env("DEVID_HOME", &home)
        .env("HOME", &fake_home)
        .output()
        .unwrap();
    assert!(!alone.status.success(), "--delete-databases needs --purge");
    assert!(home.join("data/mysql-8.4").is_dir(), "a dry run deletes nothing");
    assert!(fs::read_dir(&fake_home).unwrap().next().is_none(), "nothing written to the user's home");
    assert!(!home.join("bin").exists(), "binary not installed");
    fs::remove_dir_all(&root).unwrap();
}
