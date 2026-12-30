//! Everything that differs between macOS, Linux and Windows (D-013, D-057, D-066), behind one set
//! of functions: the root step's actions and status, the login service, the shell startup files,
//! the arch key of the runtime manifest, on-demand's open-connection check, the browser trust step
//! that runs as the user, and the programs that open a URL or copy text. Apart from the few calls
//! in `sys`, nothing else branches on the OS.
//!
//! Every implementation compiles on every system, so each one's generated files and action lists
//! are tested on the owner's Mac and on CI alike; only the calls into the OS are behind `cfg`.

pub mod linux;
pub mod macos;
pub mod windows;

#[cfg(all(unix, not(target_os = "macos")))]
use linux as os;
#[cfg(target_os = "macos")]
use macos as os;
#[cfg(windows)]
use windows as os;

pub use os::{
    ADMIN, APP_AT_LOGIN, CLOUDFLARED_DIRS, COPY_COMMANDS, DEVID_ASSET, ELEVATE_WITH, FPM, NAME, NODE_FROM, NODE_ORDER,
    OPEN_COMMAND, OTHER_PHP, REDIRECT, REDIRECT_FIX, SERVICE, SERVICE_STARTS, SYSTEM_SETUP, app_missing, arch_key,
    browser_trust, browser_trust_needed, browser_untrust, established, free_web_ports, install_actions, keep_stopped,
    node_needs, os_checks, os_version, package_owner, prerequisites, rc_files_for, redirect_installed, remove_service,
    service_loaded, service_path, start_service, stop_service, system_status, terminal_command, unavailable_server,
    uninstall_actions, unzip_command,
};

use crate::{
    paths::Paths,
    protocol::{self, Request},
};
use std::{
    thread,
    time::{Duration, Instant},
};

/// Seconds the login service gives the daemon to stop: a database may take a minute to stop
/// cleanly (`db::STOP_TIMEOUT`, D-061), and the rest stops alongside it.
pub const EXIT_TIMEOUT: u64 = crate::db::STOP_TIMEOUT.as_secs() + 15;

/// How long a daemon gets to answer after it was started.
const START_TIMEOUT: Duration = Duration::from_secs(15);

/// Whether the daemon answers, waiting up to `START_TIMEOUT` for it.
fn daemon_answers(paths: &Paths) -> bool {
    let deadline = Instant::now() + START_TIMEOUT;
    while protocol::request(paths, &Request::Status).is_err() {
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(100));
    }
    true
}

/// The end of `start_service` on macOS and Linux: launchd and systemd say so themselves when they do
/// not start the daemon, so one that never answers has the reason in its log.
fn await_daemon(paths: &Paths) -> Result<Option<String>, String> {
    match daemon_answers(paths) {
        true => Ok(None),
        false => Err(format!("daemon did not start; see {}", paths.log_dir().join("daemon.log").display())),
    }
}

/// A health check for `devid doctor`: whether it holds, what it checks, and the fix.
pub type Check = (bool, String, String);

#[cfg(test)]
pub(crate) mod tests {
    use crate::helper::Action;
    use std::path::PathBuf;

    /// Uninstall removes every file install writes or copies, and puts back every file it links.
    pub fn uninstall_removes_every_file(install: &[Action], uninstall: &[Action]) {
        let written = install.iter().filter_map(|a| match a {
            Action::Write { path, .. } | Action::Link { path, .. } => Some(path),
            Action::Copy { to, .. } => Some(to),
            _ => None,
        });
        let removed: Vec<&PathBuf> = uninstall
            .iter()
            .filter_map(|a| match a {
                Action::Remove { path, .. } | Action::Restore { path } => Some(path),
                _ => None,
            })
            .collect();
        for path in written {
            assert!(removed.contains(&path), "{} is cleaned up by uninstall", path.display());
        }
    }

    /// `established` sees a connection this test process holds, and only while it is open.
    #[cfg(unix)]
    pub fn sees_an_open_connection(established: fn(i32, u16) -> bool) {
        use std::net::{TcpListener, TcpStream};
        // SAFETY: getpgrp(2) has no preconditions.
        let group = unsafe { libc::getpgrp() };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(!established(group, port), "listening only");
        let client = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let (server, _) = listener.accept().unwrap();
        assert!(established(group, port), "the accepted side has local port {port}");
        let other = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert!(!established(group, other));
        drop((client, server));
        assert!(!established(group, port), "closed");
        assert!(!established(i32::MAX, port), "no such group");
    }
}
