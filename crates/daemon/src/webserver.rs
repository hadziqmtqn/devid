//! The active web server (D-005: one at a time; D-015: nginx by default), behind one interface.

use crate::{apache, ca, caddy, config::Config, helper, nginx, paths::Paths, sites::Site, supervisor::Spec};
use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
    process::Command,
};

pub const SERVERS: [&str; 3] = ["nginx", "caddy", "apache"];

/// How a running server picks up a new config.
pub enum Reload {
    Signal(crate::sys::Signal),
    /// Caddy has no signal reload while its admin API is off.
    Restart,
    /// A program that tells the running server, as `nginx -s reload` does on Windows (D-066).
    Command(PathBuf, Vec<OsString>),
}

pub fn check(name: &str) -> Result<(), String> {
    if !SERVERS.contains(&name) {
        return Err(format!("unknown web server {name:?}; choose one of {}", SERVERS.join(", ")));
    }
    crate::platform::unavailable_server(name).map_or(Ok(()), Err)
}

/// True when the helper's redirect for these ports (pf, or nftables on Linux) is installed, so URLs
/// need no port.
pub fn standard_ports(config: &Config, paths: &Paths) -> bool {
    let plan = helper::Plan {
        tld: config.tld.clone(),
        dns_port: config.dns_port,
        http_port: config.http_port,
        https_port: config.https_port,
        ca_cert: ca::ca_cert(paths),
    };
    crate::platform::redirect_installed(&plan)
}

/// A host's HTTPS address, with the port unless 443 reaches Devid.
pub fn site_url(config: &Config, paths: &Paths, host: &str) -> String {
    match standard_ports(config, paths) {
        true => format!("https://{host}"),
        false => format!("https://{host}:{}", config.https_port),
    }
}

pub fn installed(paths: &Paths, name: &str) -> bool {
    match name {
        "nginx" => nginx::installed(paths),
        "caddy" => caddy::installed(paths),
        "apache" => apache::installed(paths),
        _ => false,
    }
}

/// `from` is required except for Apache, which defaults to the macOS system httpd.
pub fn install(paths: &Paths, name: &str, from: Option<&Path>) -> io::Result<()> {
    let need = |from: Option<&Path>| {
        from.map(Path::to_path_buf).ok_or_else(|| io::Error::other(format!("{name} needs --from <binary>")))
    };
    match name {
        "nginx" => nginx::install(paths, &need(from)?),
        "caddy" => caddy::install(paths, &need(from)?),
        "apache" => apache::install(paths, from),
        _ => Err(io::Error::other(format!("unknown web server {name:?}"))),
    }
}

/// Render and validate the config for `name`; the old config stays if validation fails.
/// Returns whether it changed.
pub fn write_config(paths: &Paths, name: &str, config: &Config, sites: &[Site]) -> io::Result<bool> {
    match name {
        "nginx" => nginx::write_checked(paths, &nginx::render(paths, config, sites)),
        "caddy" => caddy::write_checked(paths, &caddy::render(paths, config, sites)),
        "apache" => apache::write_checked(paths, &apache::render(paths, config, sites)),
        _ => Err(io::Error::other(format!("unknown web server {name:?}"))),
    }
}

/// How to run `name`. It counts as starting until its HTTP port answers, or port 80 when the
/// redirect (`redirected`: pf, or nftables on Linux) forwards that to it: nginx on Windows can take
/// 15 to 25 s after a login to open its ports while its process already runs (Phase 17).
pub fn spec(paths: &Paths, name: &str, http_port: u16, redirected: bool) -> Spec {
    let mut spec = match name {
        "caddy" => caddy::spec(paths),
        "apache" => apache::spec(paths),
        _ => nginx::spec(paths),
    };
    spec.ready_port = Some(http_port);
    spec.ready_redirect = (redirected && http_port != 80).then_some(80);
    spec
}

pub fn reload(paths: &Paths, name: &str) -> Reload {
    match name {
        "caddy" => Reload::Restart,
        // Graceful restart: finish in-flight requests, then load the new config.
        "apache" => Reload::Signal(crate::sys::SIGUSR1),
        // Windows has no SIGHUP: `nginx -s reload` sets the running nginx's reload event.
        _ if !crate::sys::SIGNALS => Reload::Command(nginx::bin(paths), nginx::control(paths, "reload")),
        _ => Reload::Signal(crate::sys::SIGHUP),
    }
}

/// Runs a `Reload::Command`, briefly; the error says what it printed.
pub fn run_reload(program: &Path, args: &[OsString]) -> Result<(), String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    let out = run_briefly(cmd, program, "reload").map_err(|e| e.to_string())?;
    match out.status.success() {
        true => Ok(()),
        false => Err(format!("{} failed: {}", program.display(), String::from_utf8_lossy(&out.stderr).trim())),
    }
}

/// Run `program args` for a version probe, killing it after 5 s: a wrong binary passed to
/// `server install` (e.g. nginx as Caddy, which ignores `version` and starts serving) must not
/// block the daemon forever.
pub(crate) fn probe(program: &Path, args: &[&str]) -> io::Result<std::process::Output> {
    probe_env(program, args, &[])
}

/// `probe` with extra environment variables. Output stays small (it is read after exit).
pub(crate) fn probe_env(
    program: &Path,
    args: &[&str],
    env: &[(String, std::path::PathBuf)],
) -> io::Result<std::process::Output> {
    let mut cmd = Command::new(program);
    cmd.args(args).envs(env.iter().map(|(k, v)| (k, v)));
    run_briefly(cmd, program, &args.join(" "))
}

/// Runs `cmd` with its output piped and no console window (D-066), killing it after 5 s.
/// `program` and `shown_args` name it in errors.
fn run_briefly(mut cmd: Command, program: &Path, shown_args: &str) -> io::Result<std::process::Output> {
    use std::{
        process::Stdio,
        thread::sleep,
        time::{Duration, Instant},
    };
    crate::sys::no_console(&mut cmd);
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| io::Error::other(format!("{}: {e}", program.display())))?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while child.try_wait()?.is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other(format!("{} {shown_args} did not finish in 5 s", program.display())));
        }
        sleep(Duration::from_millis(50));
    }
    child.wait_with_output()
}

/// Version of an installed nginx ("1.30.6") or Caddy ("2.11.7"); None for Apache (the OS owns it).
pub fn installed_version(paths: &Paths, name: &str) -> Option<String> {
    let (bin, args): (std::path::PathBuf, &[&str]) = match name {
        "nginx" => (nginx::bin(paths), &["-v"]),
        "caddy" => (caddy::bin(paths), &["version"]),
        _ => return None,
    };
    let out = probe(&bin, args).ok()?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let raw = match name {
        "nginx" => text.split("nginx/").nth(1)?,
        _ => text.trim_start().strip_prefix('v')?,
    };
    Some(raw.split_whitespace().next()?.to_string())
}

/// The catch-all reply of every Devid web server to a host that is not one of its sites.
pub const NO_SITE: &str = "No Devid site for this host.";

/// Whether Devid's web server answers on 127.0.0.1:`port`: its catch-all reply (NO_SITE) to an
/// unknown host, so another server on that port does not count. Port 80 reaches the web server only
/// through pf's redirect, which another app can switch off (D-047).
pub fn answers_on(port: u16) -> bool {
    use std::io::{Read, Write};
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(500)) else {
        return false;
    };
    let timeout = Some(std::time::Duration::from_secs(1));
    let _ = stream.set_read_timeout(timeout);
    let _ = stream.set_write_timeout(timeout);
    if stream.write_all(b"GET / HTTP/1.0\r\nHost: devid-probe.invalid\r\nConnection: close\r\n\r\n").is_err() {
        return false;
    }
    let mut reply = Vec::new();
    let _ = stream.take(4096).read_to_end(&mut reply);
    String::from_utf8_lossy(&reply).contains(NO_SITE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    /// Each web server counts as starting until its own HTTP port answers, or port 80 when the
    /// redirect forwards it there; with no redirect, or on port 80 itself (Windows), only that port.
    #[test]
    fn a_web_server_waits_for_its_http_port() {
        let paths = Paths { home: PathBuf::from("/h/.devid") };
        let ready = |name, port, redirected| {
            let s = spec(&paths, name, port, redirected);
            (s.ready_port, s.ready_redirect)
        };
        for name in SERVERS {
            assert_eq!(ready(name, 8088, true), (Some(8088), Some(80)), "{name}");
            assert_eq!(ready(name, 18088, false), (Some(18088), None), "{name}");
        }
        assert_eq!(ready("nginx", 80, true), (Some(80), None), "Windows' nginx listens on 80 itself");
    }

    /// A one-request HTTP server on a free port that replies 404 with `body`.
    fn serve(body: &'static str) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let _ = s.read(&mut [0; 1024]);
                let _ = write!(s, "HTTP/1.1 404 Not Found\r\nContent-Length: {}\r\n\r\n{body}", body.len());
            }
        });
        port
    }

    /// nginx reloads with SIGHUP, or on Windows with `nginx -s reload` (D-066); Caddy restarts.
    #[test]
    fn each_server_reloads_its_own_way() {
        let paths = Paths { home: PathBuf::from("/h/.devid") };
        match reload(&paths, "nginx") {
            Reload::Signal(sig) if crate::sys::SIGNALS => assert_eq!(sig, crate::sys::SIGHUP),
            Reload::Command(program, args) if !crate::sys::SIGNALS => {
                assert_eq!(program, nginx::bin(&paths));
                assert_eq!(args[args.len() - 2..], ["-s", "reload"]);
            }
            _ => panic!("nginx reloads with SIGHUP, or on Windows with `nginx -s reload`"),
        }
        assert!(matches!(reload(&paths, "caddy"), Reload::Restart));
    }

    #[test]
    fn answers_on_needs_devids_own_reply() {
        assert!(answers_on(serve("No Devid site for this host.\n")));
        assert!(!answers_on(serve("404 page not found\n")), "another server on the port does not count");
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert!(!answers_on(closed), "nothing listening");
    }
}
