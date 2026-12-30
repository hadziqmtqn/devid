//! The window's page: `page.mjs` runs the real `ui/app.js` in Node.js, with a stand-in for the web
//! view's document and for the daemon. The app itself does not need Node.js, so a computer without it
//! skips this; CI's runners have it.

use std::{io::ErrorKind, path::Path, process::Command};

#[test]
fn the_page_follows_the_daemon() {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/page.mjs");
    let engines = devid_daemon::db::ENGINES.map(|e| e.name()).join(",");
    let templates = devid_daemon::newproject::templates_json(true, None, None, "8.4").to_string();
    let presets = devid_daemon::sites::PRESETS.map(|p| format!("{}={}", p.key, p.label)).join(",");
    // The page's lists of Node.js start from the daemon's own fields: `node_list` with an empty home and PATH.
    let home = std::env::temp_dir().join("devid-page-test-without-node");
    let look = [("HOME".into(), home.clone().into_os_string())];
    let paths = devid_daemon::paths::Paths { home: home.join(".devid") };
    let look = devid_daemon::node::Look::new(&paths, look.into());
    let nodes = devid_daemon::node::report(&paths, &Default::default(), &look).to_string();
    let out = match Command::new("node").arg(script).args([engines, templates, nodes, presets]).output() {
        Ok(out) => out,
        Err(e) if e.kind() == ErrorKind::NotFound && std::env::var_os("CI").is_none() => {
            return eprintln!("skipped: no node on PATH");
        }
        Err(e) => panic!("node: {e}"),
    };
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}
