//! M5 without root: the daemon's DNS responder over real UDP, and the helper's dry run and
//! root guard. The root-only `helper apply` itself is verified manually (it changes the system),
//! and on Windows by CI: its runner is an administrator, where the platform's own test and
//! `windows-e2e` run the elevated step for real (Phase 17 W3d).

mod common;

use common::*;
use std::{fs, net::UdpSocket, time::Duration};

fn query(port: u16, name: &str) -> Vec<u8> {
    let mut q = vec![0x12, 0x34, 0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in name.split('.') {
        q.push(label.len() as u8);
        q.extend_from_slice(label.as_bytes());
    }
    q.extend_from_slice(&[0, 0, 1, 0, 1]); // root, type A, class IN
    let sock = UdpSocket::bind("127.0.0.1:0").unwrap();
    sock.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    sock.send_to(&q, ("127.0.0.1", port)).unwrap();
    let mut buf = [0u8; 512];
    let (len, _) = sock.recv_from(&mut buf).expect("DNS reply");
    buf[..len].to_vec()
}

#[test]
fn dns_and_helper_without_root() {
    let root = temp_root("devid-system-it");
    let home = root.join("home");
    let port = free_udp_port();
    fs::create_dir_all(&home).unwrap();
    fs::write(
        home.join("config.toml"),
        format!("dns_port = {port}\nhttp_port = {TEST_HTTP_PORT}\nhttps_port = {TEST_HTTPS_PORT}\n"),
    )
    .unwrap();

    // Before the daemon ever ran there is no CA, and the dry runs still show their plans (0.19
    // stopped with "no Devid CA yet", Phase 13 A1). A HOME of the test's own, though nothing is written.
    let user = root.join("user");
    fs::create_dir_all(&user).unwrap();
    let fresh = |args: &[&str]| {
        std::process::Command::new(BIN).args(args).env("DEVID_HOME", &home).env("HOME", &user).output().unwrap()
    };
    let out = fresh(&["helper", "install", "--dry-run"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(String::from_utf8_lossy(&out.stdout).contains("dry run: nothing changed"));
    let out = fresh(&["setup", "--dry-run", "--no-php", "--no-server"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(!home.join("ca/devid-ca.crt").exists() && fs::read_dir(&user).unwrap().next().is_none());

    let daemon = start_daemon(&home);
    let status = json(&home, &["status", "--json"]);
    assert_eq!(status["dns"], format!("listening on 127.0.0.1:{port}"));
    assert_eq!(status["standard_ports"], false);
    assert!(status["standard_ports_ok"].is_null(), "nothing to check without the redirect (D-047)");

    let reply = query(port, "erdbpro-saas.test");
    assert_eq!(&reply[0..2], &[0x12, 0x34]);
    assert_eq!(reply[3] & 0x0f, 0, "NOERROR");
    assert_eq!(&reply[reply.len() - 4..], &[127, 0, 0, 1]);
    assert_eq!(query(port, "example.com")[3] & 0x0f, 5, "REFUSED outside .test");

    // The dry run lists every system change and changes nothing.
    let out = devid(&home, &["helper", "install", "--dry-run"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let plan = String::from_utf8_lossy(&out.stdout);
    // Each system's own parts (platform/): macOS's resolver file, pf and keychain; Linux's
    // systemd-resolved drop-in, nftables unit and CA store (D-057); Windows' NRPT rule and the
    // machine's Root store (D-066).
    let (install, uninstall): (&[&str], &str) = if cfg!(target_os = "macos") {
        (&["/etc/resolver/test", "pfctl", "add-trusted-cert"], "remove-trusted-cert")
    } else if cfg!(windows) {
        (
            &[
                "as an administrator",
                "certutil.exe -addstore Root",
                "Add-DnsClientNrptRule -Namespace '.test' -NameServers '127.0.0.1' -Comment 'Devid'",
            ],
            "Remove-DnsClientNrptRule",
        )
    } else {
        (
            &["/etc/systemd/resolved.conf.d/devid.conf", "devid-ports.service", "update-ca-certificates"],
            "update-ca-certificates --fresh",
        )
    };
    for expected in install.iter().chain(&["dry run: nothing changed"]) {
        assert!(plan.contains(expected), "dry run mentions {expected}:\n{plan}");
    }
    let out = devid(&home, &["helper", "uninstall", "--dry-run"]);
    assert!(String::from_utf8_lossy(&out.stdout).contains(uninstall));

    // The root step refuses to run without root. CI's Windows runner is an administrator, where it
    // would change the machine.
    #[cfg(unix)]
    refuses_without_root(&home);

    daemon.stop();
    fs::remove_dir_all(&root).unwrap();
}

#[cfg(unix)]
fn refuses_without_root(home: &std::path::Path) {
    let ca = home.join("ca/devid-ca.crt");
    let out = devid(
        home,
        &[
            "helper",
            "apply",
            "install",
            "--tld",
            "test",
            "--dns-port",
            "53535",
            "--http-port",
            "8088",
            "--https-port",
            "8443",
            "--ca",
            ca.to_str().unwrap(),
        ],
    );
    assert!(!out.status.success());
    assert!(stderr(&out).contains("must run as root"));
}
