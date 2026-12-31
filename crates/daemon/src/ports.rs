//! Local ports for sites (D-037, Phase 8 A3): whether a port is taken, by whom, and a free one.

use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    time::Duration,
};

/// Whether something accepts connections on `port` over IPv4 or IPv6 loopback. A bind test is not
/// enough: on macOS, binding 127.0.0.1:<port> succeeds next to a listener on *:<port> (checked in
/// A3), and the web server would then take that program's traffic, a tunnel's included.
pub fn in_use(port: u16) -> bool {
    ["127.0.0.1", "[::1]"].iter().any(|ip| {
        let addr: SocketAddr = format!("{ip}:{port}").parse().expect("a valid loopback address");
        TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok()
    })
}

/// Whether the server on `port` speaks first within a second, as MySQL and MariaDB do once they serve
/// connections. An open port alone does not say that: the system accepts connections for a server
/// that has not come to them yet.
pub fn greets(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut conn) = TcpStream::connect_timeout(&addr, Duration::from_millis(300)) else { return false };
    conn.set_read_timeout(Some(Duration::from_secs(1))).is_ok() && conn.read_exact(&mut [0]).is_ok()
}

/// The status an HTTP server on `port` answers to a small request; None if it does not answer within
/// two seconds.
pub fn http_status(port: u16) -> Option<u16> {
    let connect = |ip: &str| {
        let addr: SocketAddr = format!("{ip}:{port}").parse().expect("a valid loopback address");
        TcpStream::connect_timeout(&addr, Duration::from_millis(300)).ok()
    };
    let mut conn = connect("127.0.0.1").or_else(|| connect("[::1]"))?;
    conn.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    // As the web server sends it: Ghost redirects a request that did not come by HTTPS.
    let ask = "HEAD /robots.txt HTTP/1.1\r\nHost: localhost\r\nX-Forwarded-Proto: https\r\nConnection: close\r\n\r\n";
    conn.write_all(ask.as_bytes()).ok()?;
    let mut line = [0; 12];
    conn.read_exact(&mut line).ok()?;
    std::str::from_utf8(&line).ok()?.strip_prefix("HTTP/1.")?.get(2..)?.parse().ok()
}

/// "php (pid 38571)" for the program listening on `port`, from lsof; None if lsof cannot tell.
#[cfg(unix)]
pub fn holder(port: u16) -> Option<String> {
    let out = std::process::Command::new("lsof")
        .args(["-nP", &format!("-iTCP:{port}"), "-sTCP:LISTEN", "-Fpc"])
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let pid = text.lines().find_map(|l| l.strip_prefix('p'))?;
    let command = text.lines().find_map(|l| l.strip_prefix('c')).unwrap_or("?");
    Some(format!("{command} (pid {pid})"))
}

/// "nginx.exe (pid 4120)" for the program listening on `port`, from the TCP table (D-066).
#[cfg(windows)]
pub fn holder(port: u16) -> Option<String> {
    crate::sys::port_holders(port, false).first().map(|(pid, program)| describe(*pid, program.as_deref()))
}

/// Whether the program listening on `port` is `program`, for a server Devid is about to stop through its
/// port. Only Windows asks (D-066); elsewhere a signal goes to the process itself.
pub fn held_by(port: u16, program: &std::path::Path) -> bool {
    #[cfg(windows)]
    return crate::sys::port_holders(port, false)
        .iter()
        .any(|(pid, _)| crate::sys::runs_program(*pid as i32, program) == Some(true));
    #[cfg(unix)]
    {
        let _ = program;
        in_use(port)
    }
}

/// A process that holds a port, as setup and `devid doctor` name it. On Windows, pid 4 is the
/// System process: HTTP.sys, which IIS and other Windows services listen through (D-066).
pub fn describe(pid: u32, program: Option<&std::path::Path>) -> String {
    match program.and_then(|p| p.file_name()) {
        Some(name) => format!("{} (pid {pid})", name.to_string_lossy()),
        None if cfg!(windows) && pid == 4 => {
            "System (pid 4: HTTP.sys, which IIS and other Windows services use)".into()
        }
        None => format!("pid {pid}"),
    }
}

/// Devid's own ports on Windows (D-066), where a Unix socket serves elsewhere: on-demand's wake
/// endpoint at 9080 (`ondemand::wake_port`) and each PHP version's pool at 9083 to 9086
/// (`php::port`). Ports are the whole computer's, unlike sockets in each Devid home, so tests that
/// run daemons side by side give each one a base of its own in `DEVID_PORT_BASE`.
pub fn own_port(offset: u16) -> u16 {
    let base = std::env::var("DEVID_PORT_BASE").ok().and_then(|b| b.parse().ok()).unwrap_or(9000);
    base + offset
}

/// The first port from 8000 to 8999 that `taken` allows and nothing listens on.
pub fn first_free(taken: impl Fn(u16) -> bool) -> Option<u16> {
    (8000..9000).find(|p| !taken(*p) && !in_use(*p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, net::TcpListener};

    #[test]
    fn a_server_greets_only_once_it_serves_its_connections() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(in_use(port) && !greets(port), "an open port that nobody serves yet");
        let server = std::thread::spawn(move || {
            // in_use's connection and the one that gave up are still in the queue.
            for conn in listener.incoming().take(3) {
                let _ = conn.unwrap().write_all(b"S");
            }
        });
        assert!(greets(port));
        server.join().unwrap();
        assert!(!greets(port), "nothing listens any more");
    }

    #[test]
    fn a_web_servers_status() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            for answer in ["HTTP/1.1 503 Service Unavailable\r\n\r\n", "HTTP/1.1 200 OK\r\n\r\n", "SSH-2.0-x\r\n"] {
                let mut conn = listener.accept().unwrap().0;
                let mut asked = Vec::new();
                while !asked.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    conn.read_exact(&mut byte).unwrap();
                    asked.push(byte[0]);
                }
                conn.write_all(answer.as_bytes()).unwrap();
            }
        });
        assert_eq!(http_status(port), Some(503));
        assert_eq!(http_status(port), Some(200));
        assert_eq!(http_status(port), None, "no web server");
        server.join().unwrap();
        assert_eq!(http_status(port), None, "nothing listens");
    }

    #[test]
    fn a_wildcard_listener_counts_as_in_use() {
        let listener = TcpListener::bind("0.0.0.0:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(in_use(port), "a listener on * is found through loopback");
        if let Some(who) = holder(port) {
            assert!(who.contains(&format!("pid {}", std::process::id())), "{who}");
        }
        drop(listener);
        // Another test or process can take the freed port at once (this failed a release dry run
        // on GitHub's arm64 runner), so a few fresh ports may stand in: one must be free.
        let fresh = (0..5).map(|_| TcpListener::bind("0.0.0.0:0").unwrap().local_addr().unwrap().port());
        assert!(std::iter::once(port).chain(fresh).any(|p| !in_use(p)), "in_use says yes to every closed port");
        assert_eq!(first_free(|p| p < 8005), (8005..9000).find(|p| !in_use(*p)));
    }
}
