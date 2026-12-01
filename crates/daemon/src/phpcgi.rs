//! PHP on Windows (D-066, Phase 17 W3c): Devid's own php-fpm, since Windows has none.
//!
//! The supervisor runs `devid daemon php-pool <version>` for each PHP version that a site or the
//! default needs, as it runs php-fpm elsewhere (`php::spec`). That process holds the version's port
//! on 127.0.0.1 (`php::port`) and runs no php-cgi until a connection waits. Then it starts php-cgi
//! with the listening socket as its standard input, and php-cgi accepts on it, as php-cgi's own
//! parent starts its children. W1 measured this way, (a), as the fastest: php-cgi starts in about
//! 50 ms, and no hop is added.
//! - **More php-cgi:** while more connections are open than php-cgi run, another starts, up to
//!   `MAX`, as php-fpm's `pm = ondemand` with `pm.max_children = 4`.
//! - **Idle:** once no connection has been open for `IDLE`, every php-cgi stops, as with
//!   `pm.process_idle_timeout = 10s`.
//! - **Busy:** the established connections on the port, from the TCP table. The pool never accepts,
//!   so each one is a php-cgi's or waits for one. The table names the pool, which made the socket,
//!   as their owner, so php-cgi cannot be told apart by pid (W1).
//! - **Ending:** the pool puts itself in a kill-on-close job, so its php-cgi end with it, however it
//!   ends.

use std::time::Duration;

/// php-cgi processes per version at most, as `pm.max_children` elsewhere.
pub const MAX: usize = 4;

/// How long the port may be quiet before every php-cgi stops, as `pm.process_idle_timeout`.
pub const IDLE: Duration = Duration::from_secs(10);

/// A php-cgi that exits within this long of its start is taken to have failed to start (a missing
/// DLL, a broken php.ini), and the next one waits `RETRY`, so that a broken build is not started
/// again and again.
#[cfg(windows)]
const EARLY_EXIT: Duration = Duration::from_secs(2);
#[cfg(windows)]
const RETRY: Duration = Duration::from_secs(1);

/// What the pool does next.
#[cfg(any(windows, test))]
#[derive(Debug, PartialEq)]
enum Step {
    Start,
    StopAll,
    Wait,
}

#[cfg(any(windows, test))]
/// The pool's choice with `running` php-cgi, whether a connection `waits` to be accepted, `busy`
/// established connections on the port, and `quiet` since the port last had one.
fn next_step(running: usize, waits: bool, busy: usize, quiet: Duration, idle: Duration) -> Step {
    // A waiting connection is one of `busy`, so `busy > running` means none is free to take it.
    if waits && running < MAX && (running == 0 || busy > running) {
        return Step::Start;
    }
    if !waits && running > 0 && busy == 0 && quiet >= idle {
        return Step::StopAll;
    }
    Step::Wait
}

#[cfg(any(windows, test))]
/// php-cgi's environment: the pool's own, which holds php.ini's paths (`php::env`), with no
/// `PHP_FCGI_CHILDREN`, so that php-cgi never starts children of its own, and no request limit,
/// as php-fpm's `pm.max_requests = 0`.
fn cgi_env(
    own: impl Iterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    let ours = |name: &std::ffi::OsStr| {
        ["PHP_FCGI_CHILDREN", "PHP_FCGI_MAX_REQUESTS"].iter().any(|n| name.eq_ignore_ascii_case(n))
    };
    own.filter(|(name, _)| !ours(name)).chain([("PHP_FCGI_MAX_REQUESTS".into(), "0".into())]).collect()
}

/// Runs the pool for `version` until it is ended. Windows only.
#[cfg(unix)]
pub fn run(_paths: &crate::paths::Paths, _version: &str) -> Result<(), String> {
    Err("the PHP pool runs on Windows; php-fpm serves PHP here".into())
}

/// Runs the pool for `version` until it is ended.
#[cfg(windows)]
pub fn run(paths: &crate::paths::Paths, version: &str) -> Result<(), String> {
    use crate::{php, sys};
    use std::{fs, thread, time::Instant};

    php::check_supported(version).map_err(|e| e.to_string())?;
    let port = php::port(version);
    sys::contain_children().map_err(|e| format!("a job for php-cgi: {e}"))?;
    let listener = sys::FastCgiPort::bind(port).map_err(|e| format!("127.0.0.1:{port}: {e}"))?;
    let program = php::server_bin(paths, version);
    let args: Vec<std::ffi::OsString> = vec!["-c".into(), php::etc(paths, version).join("php.ini").into()];
    let env = cgi_env(std::env::vars_os());
    // Tests shorten the idle time.
    let idle = std::env::var("DEVID_PHP_IDLE").ok().and_then(|s| s.parse().ok()).map_or(IDLE, Duration::from_secs);
    // The supervisor counts the pool as running once this exists, as php-fpm's socket elsewhere.
    fs::write(php::socket(paths, version), format!("127.0.0.1:{port}\n"))
        .map_err(|e| format!("{}: {e}", php::socket(paths, version).display()))?;
    eprintln!("devid: PHP {version} on 127.0.0.1:{port}, php-cgi on demand");

    struct Cgi {
        process: sys::Process,
        started: Instant,
    }
    let mut running: Vec<Cgi> = Vec::new();
    let mut last_busy = Instant::now();
    let mut last_look: Option<Instant> = None;
    let mut hold_until: Option<Instant> = None;
    loop {
        let waits = listener.connection_waits(Duration::from_millis(250)).map_err(|e| e.to_string())?;
        running.retain(|cgi| match cgi.process.exit_code() {
            None => true,
            Some(code) => {
                if cgi.started.elapsed() < EARLY_EXIT {
                    eprintln!("devid: php-cgi for PHP {version} exited at once (exit code {code:#x})");
                    hold_until = Some(Instant::now() + RETRY);
                }
                false
            }
        });
        // With no connection waiting, the TCP table is read once a second.
        if !waits && last_look.is_some_and(|at| at.elapsed() < Duration::from_secs(1)) {
            continue;
        }
        last_look = Some(Instant::now());
        let busy = sys::established_on(port).map_err(|e| format!("the TCP table: {e}"))?;
        if busy > 0 || waits {
            last_busy = Instant::now();
        }
        match next_step(running.len(), waits, busy, last_busy.elapsed(), idle) {
            Step::Start if hold_until.is_none_or(|t| Instant::now() >= t) => {
                let process =
                    listener.start(&program, &args, &env).map_err(|e| format!("{}: {e}", program.display()))?;
                running.push(Cgi { process, started: Instant::now() });
            }
            Step::StopAll => {
                for cgi in running.drain(..) {
                    cgi.process.end();
                }
            }
            _ => {}
        }
        if waits {
            // Gives a php-cgi time to accept before the next look.
            thread::sleep(Duration::from_millis(20));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Duration = Duration::from_secs(1);

    #[test]
    fn php_cgi_starts_for_a_waiting_connection_when_none_is_free() {
        assert_eq!(next_step(0, true, 0, S, IDLE), Step::Start, "the first, even before the table shows it");
        assert_eq!(next_step(1, true, 1, S, IDLE), Step::Wait, "the one running takes it");
        assert_eq!(next_step(1, true, 3, S, IDLE), Step::Start, "every php-cgi is busy");
        assert_eq!(next_step(3, true, 4, S, IDLE), Step::Start);
        assert_eq!(next_step(MAX, true, 9, S, IDLE), Step::Wait, "never more than MAX");
    }

    #[test]
    fn every_php_cgi_stops_once_the_port_is_quiet() {
        assert_eq!(next_step(2, false, 0, IDLE, IDLE), Step::StopAll);
        assert_eq!(next_step(2, false, 0, IDLE - S, IDLE), Step::Wait, "not before the idle time");
        assert_eq!(next_step(2, false, 1, IDLE, IDLE), Step::Wait, "a request still runs");
        assert_eq!(next_step(0, false, 0, IDLE, IDLE), Step::Wait, "nothing to stop");
    }

    #[test]
    fn php_cgi_gets_no_children_and_no_request_limit() {
        let own = [("Path", "C:\\Windows"), ("php_fcgi_children", "8"), ("PHP_FCGI_MAX_REQUESTS", "500")]
            .map(|(k, v)| (k.into(), v.into()));
        let env = cgi_env(own.into_iter());
        let names: Vec<_> =
            env.iter().map(|(k, v)| format!("{}={}", k.to_string_lossy(), v.to_string_lossy())).collect();
        assert_eq!(names, ["Path=C:\\Windows", "PHP_FCGI_MAX_REQUESTS=0"]);
    }
}
