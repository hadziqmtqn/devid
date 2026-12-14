//! Phase 5 R3: install and update from a release manifest, using a local `file://` release with
//! fake binaries (same layout and manifest schema as devid-binaries): shell scripts on Unix, the
//! stand-in program on Windows, where PHP and nginx stop while their new files go in place (W4).

mod common;

use common::*;
use serde_json::{Value, json};
use std::{fs, path::Path};

/// Package a fake PHP `full` (e.g. 8.5.12) or nginx release asset into `rel`; returns (file name, sha256).
fn asset(root: &Path, rel: &Path, tool: &str, full: &str) -> (String, String) {
    let stage = root.join(format!("stage-{tool}-{full}"));
    fs::create_dir_all(stage.join("modules")).unwrap();
    let minor: String = full.splitn(3, '.').take(2).collect::<Vec<_>>().join(".");
    stage_programs(root, &stage, tool, full, &minor);
    let name = format!("{tool}-{full}-darwin-x86_64.tar.gz");
    tar_gz(&rel.join(&name), &stage);
    let sum = sha256(&rel.join(&name));
    (name, sum)
}

#[cfg(unix)]
fn stage_programs(root: &Path, stage: &Path, tool: &str, full: &str, minor: &str) {
    if tool == "php" {
        script(
            &stage.join("php"),
            &format!("#!/bin/sh\ncase \"$*\" in *'echo PHP_VERSION;'*) echo {full} ;; *) echo {minor} ;; esac\n"),
        );
        script(&stage.join("php-fpm"), IDLE_FPM);
        fs::write(stage.join("modules/xdebug.so"), b"").unwrap();
    } else {
        let fake = fake_nginx(stage, &root.join("home"));
        let body = fs::read_to_string(&fake).unwrap().replace("nginx/fake", &format!("nginx/{full}"));
        script(&stage.join("nginx"), &body);
        fs::remove_file(fake).unwrap();
    }
}

/// The PHP project's folder layout (`php.exe`, `php-cgi.exe`, `ext`), and `nginx.exe`.
#[cfg(windows)]
fn stage_programs(_root: &Path, stage: &Path, tool: &str, full: &str, minor: &str) {
    if tool == "php" {
        stand_in(&stage.join("php.exe"), "php", &[("version", minor), ("full", full)]);
        stand_in(&stage.join("php-cgi.exe"), "php-cgi", &[]);
        fs::create_dir_all(stage.join("ext")).unwrap();
        fs::write(stage.join("modules/php_xdebug.dll"), b"").unwrap();
    } else {
        stand_in(&stage.join("nginx.exe"), "nginx", &[("version", full)]);
    }
}

fn entry(rel: &Path, (name, sum): &(String, String)) -> Value {
    every_arch(json!({"url": file_url(&rel.join(name)), "sha256": sum, "size": 1}))
}

fn publish(rel: &Path, tag: &str, php: &(String, String), php_full: &str, nginx: &(String, String), nginx_ver: &str) {
    let manifest = json!({
        "schema": 1, "tag": tag, "repo": "local/test",
        "php": {"8.5": {"version": php_full, "arch": entry(rel, php)}},
        "nginx": {"version": nginx_ver, "arch": entry(rel, nginx)}
    });
    fs::write(rel.join("manifest.json"), serde_json::to_string_pretty(&manifest).unwrap()).unwrap();
}

fn out(o: &std::process::Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn install_and_update_from_a_release() {
    let root = temp_root("devid-releases-it");
    let home = root.join("home");
    let rel = root.join("release");
    fs::create_dir_all(&rel).unwrap();
    let (php1, nginx1) = (asset(&root, &rel, "php", "8.5.12"), asset(&root, &rel, "nginx", "1.30.5"));
    publish(&rel, "r1", &php1, "8.5.12", &nginx1, "1.30.5");
    let url = file_url(&rel.join("manifest.json"));
    let daemon = start_daemon_env(&home, &[("DEVID_MANIFEST_URL", &url)]);

    // Install without --from: downloaded from the manifest, verified, running.
    let o = devid(&home, &["php", "install", "8.5"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(out(&o).contains("PHP 8.5.12 installed"), "{}", out(&o));
    let o = devid(&home, &["server", "install", "nginx"]);
    assert!(o.status.success(), "{}", stderr(&o));
    wait_for("php + nginx running", || {
        let s = json(&home, &["status", "--json"]);
        s["server_status"] == "running" && proc_of(&s, "8.5").0 == "running"
    });
    assert!(out(&devid(&home, &["update", "--check"])).contains("everything is up to date (release r1)"));
    let leftovers: Vec<_> = fs::read_dir(home.join("downloads")).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(leftovers, ["manifest.json"], "archives and unpacked folders are cleaned up");

    // A new release: --check lists it without installing; update installs it.
    let (php2, nginx2) = (asset(&root, &rel, "php", "8.5.13"), asset(&root, &rel, "nginx", "1.30.6"));
    publish(&rel, "r2", &php2, "8.5.13", &nginx2, "1.30.6");
    let check = out(&devid(&home, &["update", "--check"]));
    assert!(check.contains("available: php 8.5 8.5.12 -> 8.5.13"), "{check}");
    assert!(check.contains("available: nginx 1.30.5 -> 1.30.6"), "{check}");
    assert!(out(&devid(&home, &["update", "--check"])).contains("8.5.12 -> 8.5.13"), "--check changed nothing");
    // `status` keeps what the last check found (D-028), for the menu-bar dot and the CLI.
    let found = &json(&home, &["status", "--json"])["updates"];
    assert_eq!(found["changes"].as_array().map(Vec::len), Some(2), "{found}");
    assert!(out(&devid(&home, &["status"])).contains("updates:     php 8.5 8.5.13, nginx 1.30.6"));
    let o = devid(&home, &["update"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(out(&o).contains("updated: php 8.5 8.5.12 -> 8.5.13"), "{}", out(&o));
    // The app follows an update through update_progress; it stays as the update ended.
    let p = &request_json(&home, r#"{"cmd":"update_progress"}"#)["progress"];
    assert_eq!((&p["state"], &p["percent"], &p["index"]), (&json!("done"), &json!(100), &json!(1)), "{p}");
    let whats: Vec<&str> = p["items"].as_array().unwrap().iter().filter_map(|i| i["what"].as_str()).collect();
    assert_eq!(whats, ["php 8.5", "nginx"], "PHP first, then the web server");
    assert_eq!(json(&home, &["status", "--json"])["updates"]["changes"], serde_json::json!([]), "applied");
    assert!(out(&devid(&home, &["update", "--check"])).contains("everything is up to date (release r2)"));
    wait_for("8.5 running after update", || proc_of(&json(&home, &["status", "--json"]), "8.5").0 == "running");

    // A tampered asset is refused and the installed version stays.
    let mut bad = php2.clone();
    bad.1 = "0".repeat(64);
    publish(&rel, "r3", &bad, "8.5.14", &nginx2, "1.30.6");
    let o = devid(&home, &["php", "install", "8.5"]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("checksum mismatch"), "{}", stderr(&o));
    assert!(out(&devid(&home, &["update", "--check"])).contains("8.5.13 -> 8.5.14"), "8.5.13 still installed");
    let o = devid(&home, &["update"]);
    assert!(!o.status.success(), "{}", out(&o));
    let p = &request_json(&home, r#"{"cmd":"update_progress"}"#)["progress"];
    assert_eq!(
        (&p["state"], &p["index"], &p["items"][0]["what"]),
        (&json!("failed"), &json!(0), &json!("php 8.5")),
        "{p}"
    );
    assert!(p["error"].as_str().unwrap().contains("checksum mismatch"), "{p}");

    // An asset outside the manifest's own folder is refused before any download.
    let mut manifest: Value = serde_json::from_str(&fs::read_to_string(rel.join("manifest.json")).unwrap()).unwrap();
    let outside = file_url(&root.join("elsewhere.tar.gz"));
    manifest["php"]["8.5"]["arch"] = every_arch(json!({"url": outside, "sha256": php2.1, "size": 1}));
    fs::write(rel.join("manifest.json"), manifest.to_string()).unwrap();
    let o = devid(&home, &["php", "install", "8.5"]);
    assert!(stderr(&o).contains(&format!("refusing {outside}")), "{}", stderr(&o));

    // --from still works and needs no manifest.
    let local = fake_build(&root, "8.5");
    assert!(devid(&home, &["php", "install", "8.5", "--from", local.to_str().unwrap()]).status.success());

    // An installed PHP whose version cannot be read is skipped, never offered or reinstalled as "older".
    publish(&rel, "r4", &php2, "8.5.13", &nginx2, "1.30.6");
    // On Windows a file that is no program, which Windows refuses to start.
    let (php_bin, broken) = match cfg!(windows) {
        true => (home.join("php/8.5/php.exe"), "not a program\n"),
        false => (home.join("php/8.5/bin/php"), "#!/bin/sh\nexit 1\n"),
    };
    #[cfg(unix)]
    script(&php_bin, broken);
    #[cfg(windows)]
    fs::write(&php_bin, broken).unwrap();
    let check = out(&devid(&home, &["update", "--check"]));
    assert!(check.contains("skipped: php 8.5 (could not read the installed version"), "{check}");
    assert!(!check.contains("available: php") && !check.contains("up to date"), "{check}");
    let o = devid(&home, &["update"]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(!out(&o).contains("updated: php"), "{}", out(&o));
    assert_eq!(fs::read_to_string(&php_bin).unwrap(), broken, "not reinstalled");

    daemon.stop();
    fs::remove_dir_all(&root).unwrap();
}
