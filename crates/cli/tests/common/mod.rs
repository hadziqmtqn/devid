//! Helpers shared by the integration tests. Stand-ins take the place of the real builds (php,
//! php-fpm, nginx and the rest), so the suite runs anywhere, CI included, in a temporary DEVID_HOME.
//! - **Unix:** the stand-ins are shell scripts, which the daemon stops and reloads with signals.
//! - **Windows (Phase 17 W3b):** they are copies of one program, `stand_in.rs`, which takes each
//!   server's own stop command instead (D-066). Each copy carries its role after its code.
#![allow(dead_code)]

use serde_json::Value;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::Mutex,
    thread::sleep,
    time::{Duration, Instant},
};

pub const BIN: &str = env!("CARGO_BIN_EXE_devid");

pub fn devid(home: &Path, args: &[&str]) -> Output {
    Command::new(BIN).args(args).env("DEVID_HOME", home).output().unwrap()
}

pub fn json(home: &Path, args: &[&str]) -> Value {
    let out = devid(home, args);
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

pub fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

pub fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
    let start = Instant::now();
    while !cond() {
        assert!(start.elapsed() < Duration::from_secs(10), "timed out waiting for {what}");
        sleep(Duration::from_millis(50));
    }
}

/// A shell script, made executable.
#[cfg(unix)]
pub fn script(path: &Path, body: &str) {
    fs::write(path, body).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// A copy of the stand-in program at `path`, playing `role` with `settings` (see stand_in.rs).
#[cfg(windows)]
pub fn stand_in(path: &Path, role: &str, settings: &[(&str, &str)]) {
    let mut program = fs::read(stand_in_program()).unwrap();
    program.extend_from_slice(b"\n--devid-stand-in--\n");
    program.extend_from_slice(format!("role={role}\n").as_bytes());
    for (key, value) in settings {
        program.extend_from_slice(format!("{key}={value}\n").as_bytes());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(path, program).unwrap();
}

/// The stand-in program, built by rustc once for each version of its source, in cargo's folder for
/// test files. No cargo build runs inside cargo test, so no build lock is in the way.
#[cfg(windows)]
fn stand_in_program() -> &'static Path {
    static PROGRAM: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    PROGRAM.get_or_init(|| {
        let source = include_str!("stand_in.rs");
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in source.bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("stand-in");
        let program = dir.join(format!("stand-in-{hash:016x}.exe"));
        if !program.exists() {
            fs::create_dir_all(&dir).unwrap();
            let src = dir.join(format!("stand_in-{hash:016x}.rs"));
            fs::write(&src, source).unwrap();
            // Another test binary may build it at the same time; the rename keeps one whole copy.
            let built = dir.join(format!("stand-in-{hash:016x}-{}.exe", std::process::id()));
            let rustc = Path::new(env!("CARGO")).with_file_name("rustc.exe");
            let out = Command::new(rustc).args(["--edition", "2024", "-o"]).arg(&built).arg(&src).output().unwrap();
            assert!(out.status.success(), "building the stand-in: {}", String::from_utf8_lossy(&out.stderr));
            if fs::rename(&built, &program).is_err() {
                let _ = fs::remove_file(&built);
            }
        }
        program
    })
}

// Like php-fpm, the fakes create the `listen` socket path from their config (arg 3) and remove it on exit.
#[cfg(unix)]
pub const IDLE_FPM: &str = concat!(
    "#!/bin/sh\n",
    "sock=$(sed -n 's/^listen = //p' \"$3\")\ntouch \"$sock\"\n",
    "trap 'rm -f \"$sock\"; exit 0' QUIT TERM\nwhile :; do sleep 0.1; done\n"
);
/// Like real php-fpm during startup: signals arriving in the first 1.5 s are lost.
#[cfg(unix)]
pub const SLOW_START_FPM: &str = concat!(
    "#!/bin/sh\n",
    "trap '' QUIT TERM\nsleep 1.5\n",
    "sock=$(sed -n 's/^listen = //p' \"$3\")\ntouch \"$sock\"\n",
    "trap 'rm -f \"$sock\"; exit 0' QUIT TERM\nwhile :; do sleep 0.1; done\n"
);

/// A build folder whose `php` reports `version` and whose `php-fpm` makes its socket and runs.
#[cfg(unix)]
pub fn fake_build(root: &Path, version: &str) -> PathBuf {
    fake_build_with(root, version, IDLE_FPM)
}

/// On Windows (D-066) the build is the PHP project's folder: `php.exe`, `php-cgi.exe`, `ext` and
/// Devid's `modules`.
#[cfg(windows)]
pub fn fake_build(root: &Path, version: &str) -> PathBuf {
    let dir = root.join(format!("build-{version}"));
    stand_in(&dir.join("php.exe"), "php", &[("version", version)]);
    stand_in(&dir.join("php-cgi.exe"), "php-cgi", &[]);
    fs::create_dir_all(dir.join("ext")).unwrap();
    fs::create_dir_all(dir.join("modules")).unwrap();
    fs::write(dir.join("modules").join("php_xdebug.dll"), b"").unwrap();
    dir
}

/// A build folder whose `php` reports `version` and whose `php-fpm` runs the script `fpm`.
#[cfg(unix)]
pub fn fake_build_with(root: &Path, version: &str, fpm: &str) -> PathBuf {
    let dir = root.join(format!("build-{version}"));
    fs::create_dir_all(dir.join("modules")).unwrap();
    script(&dir.join("php"), &format!("#!/bin/sh\necho {version}\n"));
    script(&dir.join("php-fpm"), fpm);
    fs::write(dir.join("modules/xdebug.so"), b"").unwrap();
    dir
}

/// (status, pid) of one version in `devid php list --json`-style output.
pub fn proc_of(status: &Value, version: &str) -> (String, Option<u64>) {
    let p = status["php"].as_array().unwrap().iter().find(|p| p["version"] == version).expect("version listed");
    (p["status"].as_str().unwrap().to_string(), p["pid"].as_u64())
}

pub fn alive(pid: u64) -> bool {
    devid_daemon::sys::alive(pid as i32)
}

/// The pid of the running stand-in for `role` (nginx, caddy, cloudflared), which it writes to
/// `<DEVID_HOME>/<role>.stand-in-pid` as it starts; None once that process is gone.
pub fn pid_of(home: &Path, role: &str) -> Option<u64> {
    let pid = fs::read_to_string(home.join(format!("{role}.stand-in-pid"))).ok()?.trim().parse().ok()?;
    alive(pid).then_some(pid)
}

/// While this file is in a Devid home, its fake web server runs without listening on the HTTP
/// port, as nginx on Windows can for 15 to 25 s after a login (Phase 17).
pub const WEB_HOLD: &str = "web.hold";

/// What a fake web server runs once it starts: it writes its pid to
/// `$DEVID_HOME/<role>.stand-in-pid`, appends "reload" to `reloads` on the signal `reload` (HUP,
/// USR1), exits on SIGQUIT or SIGTERM, and listens on the HTTP port in config.toml unless
/// `WEB_HOLD` is there, as the real one opens its ports.
#[cfg(unix)]
fn serve_http(role: &str, reload: Option<(&str, &Path)>) -> String {
    let (signal, reloads) = reload.map_or((String::new(), String::new()), |(s, p)| (s.into(), p.display().to_string()));
    format!(
        r#"port=$(sed -n 's/^http_port = //p' "$DEVID_HOME/config.toml")
exec perl -MIO::Socket::INET -e '
my ($port, $pidfile, $signal, $reloads, $hold) = @ARGV;
$SIG{{QUIT}} = $SIG{{TERM}} = sub {{ exit 0 }};
$SIG{{$signal}} = sub {{ open(my $r, ">>", $reloads) or die; print $r "reload
"; close $r }} if $signal;
open(my $p, ">", $pidfile) or die; print $p "$$
"; close $p;
select(undef, undef, undef, 0.05) while -e $hold;
my $s;
select(undef, undef, undef, 0.1)
    until $s = IO::Socket::INET->new(LocalAddr => "127.0.0.1", LocalPort => $port, Listen => 5, ReuseAddr => 1);
while (1) {{ my $c = $s->accept; close $c if $c; }}
' "$port" "$DEVID_HOME/{role}.stand-in-pid" "{signal}" "{reloads}" "$DEVID_HOME/{WEB_HOLD}"
"#
    )
}

/// A fake nginx: `-v` prints a version, `-t` rejects configs that mention `reject.test`, and a
/// running instance appends "reload" to `<home>/reloads` on a reload: SIGHUP on Unix, `nginx -s
/// reload` on Windows, which also takes `-s quit`. It listens on the HTTP port (`WEB_HOLD`).
#[cfg(unix)]
pub fn fake_nginx(root: &Path, home: &Path) -> PathBuf {
    let path = root.join("fake-nginx");
    let body = format!(
        "#!/bin/sh\n\
         case \"$*\" in\n\
           *-v*) echo 'nginx version: nginx/fake' >&2; exit 0 ;;\n\
           *-t*) conf=$(echo \"$*\" | sed 's/.*-c //; s/ .*//'); \
                 if grep -q reject.test \"$conf\"; then echo 'emerg: fake rejection' >&2; exit 1; fi; exit 0 ;;\n\
         esac\n\
         {}",
        serve_http("nginx", Some(("HUP", &home.join("reloads"))))
    );
    script(&path, &body);
    path
}

#[cfg(windows)]
pub fn fake_nginx(root: &Path, _home: &Path) -> PathBuf {
    let path = root.join("fake-nginx");
    stand_in(&path, "nginx", &[]);
    path
}

/// A running daemon that is always stopped when dropped, even if the test panics; otherwise its
/// orphaned children keep cargo's output pipe open and the whole run hangs.
pub struct Daemon {
    home: PathBuf,
    child: std::process::Child,
}

/// The HTTPS port of test daemons: never the real one (8443), so a Devid running on this Mac (or
/// its pf redirect) cannot interfere. Nothing listens on it in tests.
pub const TEST_HTTPS_PORT: u16 = 18443;

pub fn free_udp_port() -> u16 {
    std::net::UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// The web server lines of a test daemon's config.toml. Each daemon gets an HTTP port of its own,
/// since the fake web servers listen on it (the daemon calls a web server running only once it
/// answers there) and tests run side by side.
pub fn test_ports() -> String {
    format!("http_port = {}\nhttps_port = {TEST_HTTPS_PORT}\n", free_tcp_port())
}

/// A free TCP port that no other test here was given: the system may offer one again as soon as it is
/// let go, and the daemon refuses a port that two of its servers would share.
pub fn free_tcp_port() -> u16 {
    static GIVEN: Mutex<BTreeSet<u16>> = Mutex::new(BTreeSet::new());
    loop {
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        if GIVEN.lock().unwrap().insert(port) {
            return port;
        }
    }
}

/// The HTTP port in `home`'s config.toml.
pub fn http_port(home: &Path) -> u16 {
    let config = fs::read_to_string(home.join("config.toml")).unwrap();
    config.lines().find_map(|l| l.strip_prefix("http_port = ")).expect("an http_port line").trim().parse().unwrap()
}

pub fn start_daemon(home: &Path) -> Daemon {
    start_daemon_env(home, &[])
}

/// Like `start_daemon`, with extra environment for the daemon (e.g. DEVID_MANIFEST_URL).
pub fn start_daemon_env(home: &Path, env: &[(&str, &str)]) -> Daemon {
    let config = home.join("config.toml");
    if !config.exists() {
        fs::create_dir_all(home).unwrap();
        fs::write(
            &config,
            // No automatic update checks (D-028): tests never reach the network on their own.
            format!("{}dns_port = {}\nupdate_check_minutes = 0\n", test_ports(), free_udp_port()),
        )
        .unwrap();
    }
    let mut daemon = Command::new(BIN);
    daemon.args(["daemon", "run"]).env("DEVID_HOME", home);
    // On Windows, PHP's pools and the wake endpoint listen on ports, which daemons running side by
    // side must not share (`ports::own_port`).
    if cfg!(windows) {
        static NEXT: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0);
        let base = 20_000 + 100 * NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        daemon.env("DEVID_PORT_BASE", base.to_string());
    }
    let child = daemon.envs(env.iter().copied()).spawn().unwrap();
    let daemon = Daemon { home: home.to_path_buf(), child };
    wait_for("daemon", || devid(home, &["status"]).status.success());
    daemon
}

impl Daemon {
    /// Stop through the CLI and assert it worked.
    pub fn stop(mut self) {
        assert!(devid(&self.home, &["daemon", "stop"]).status.success());
        wait_for("daemon exit", || self.child.try_wait().unwrap().is_some());
    }

    pub fn exited(&mut self) -> bool {
        self.child.try_wait().unwrap().is_some()
    }

    /// End the daemon at once, as a crash would: SIGKILL, or on Windows TerminateProcess.
    pub fn kill(&mut self) {
        self.child.kill().unwrap();
        let _ = self.child.wait();
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        if self.exited() {
            return;
        }
        let _ = devid(&self.home, &["daemon", "stop"]);
        let deadline = Instant::now() + Duration::from_secs(15);
        while !self.exited() && Instant::now() < deadline {
            sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
    }
}

/// A fresh temp folder with symlinks resolved (/var -> /private/var on macOS), matching the
/// canonical paths the CLI sends.
pub fn temp_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    devid_daemon::paths::canonical(&root).unwrap()
}

/// A fake Caddy: `version` says v2, `validate` rejects configs mentioning `reject.test`, and a
/// running instance exits on SIGTERM (Caddy reloads by restart, so no reload signal). It listens on
/// the HTTP port (`WEB_HOLD`).
#[cfg(unix)]
pub fn fake_caddy(root: &Path) -> PathBuf {
    let path = root.join("fake-caddy");
    let body = format!(
        "#!/bin/sh\n\
         case \"$1\" in\n\
           version) echo 'v2.99.0 fake'; exit 0 ;;\n\
           validate) grep -q reject.test \"$5\" && {{ echo 'Error: fake rejection' >&2; exit 1; }}; exit 0 ;;\n\
         esac\n\
         {}",
        serve_http("caddy", None)
    );
    script(&path, &body);
    path
}

#[cfg(windows)]
pub fn fake_caddy(root: &Path) -> PathBuf {
    let path = root.join("fake-caddy");
    stand_in(&path, "caddy", &[]);
    path
}

/// A fake httpd: `-v` says Apache/2.4, `-t` accepts, a running instance appends "reload" to
/// `<home>/apache-reloads` on SIGUSR1 (graceful restart), exits on SIGTERM and listens on the HTTP
/// port (`WEB_HOLD`).
#[cfg(unix)]
pub fn fake_httpd(root: &Path, home: &Path) -> PathBuf {
    let path = root.join("fake-httpd");
    let body = format!(
        "#!/bin/sh\n\
         case \"$1\" in\n\
           -v) echo 'Server version: Apache/2.4.99 (Unix)'; exit 0 ;;\n\
           -t) exit 0 ;;\n\
         esac\n\
         {}",
        serve_http("httpd", Some(("USR1", &home.join("apache-reloads"))))
    );
    script(&path, &body);
    path
}

/// Apache does not run on Windows (D-066); this one is only there to be refused.
#[cfg(windows)]
pub fn fake_httpd(root: &Path, _home: &Path) -> PathBuf {
    let path = root.join("fake-httpd");
    stand_in(&path, "httpd", &[]);
    path
}

/// A fake cloudflared for Share (D-037). It writes its arguments to `<DEVID_HOME>/cloudflared-args`
/// and a second later prints a quick tunnel's link the way the real one does. With `fails`, it
/// cannot get a tunnel and exits. Nothing reaches the internet.
#[cfg(unix)]
pub fn fake_cloudflared(root: &Path, fails: bool) -> PathBuf {
    let path = root.join("cloudflared");
    let body = match fails {
        false => {
            "#!/bin/sh\necho \"$*\" > \"$DEVID_HOME/cloudflared-args\"\nsleep 1\n\
             echo '2026-11-08T10:00:02Z INF |  https://test-lamp-river.trycloudflare.com    |' >&2\n\
             echo $$ > \"$DEVID_HOME/cloudflared.stand-in-pid\"\nsleep 300\n"
        }
        true => {
            "#!/bin/sh\necho 'ERR failed to request quick Tunnel: Post \"https://api.trycloudflare.com/tunnel\": dial tcp: i/o timeout' >&2\nexit 1\n"
        }
    };
    script(&path, body);
    path
}

/// Named `.exe`: Share runs it through cmd.exe, which looks a program up by its extension.
#[cfg(windows)]
pub fn fake_cloudflared(root: &Path, fails: bool) -> PathBuf {
    let path = root.join("cloudflared.exe");
    stand_in(&path, "cloudflared", &[("mode", if fails { "fail" } else { "ok" })]);
    path
}

/// Send one raw JSON request to the daemon's socket and return the reply (for fields the CLI
/// does not print).
pub fn request_json(home: &Path, line: &str) -> Value {
    use std::io::{BufRead, BufReader, Write};
    let mut stream = devid_daemon::sys::Stream::connect(home.join("run").join("devid.sock")).unwrap();
    stream.write_all(format!("{line}\n").as_bytes()).unwrap();
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply).unwrap();
    serde_json::from_str(&reply).unwrap()
}

/// A `file://` URL for a local release: `file:///C:/…` on Windows, which curl.exe reads.
pub fn file_url(path: &Path) -> String {
    let path = path.display().to_string();
    match cfg!(windows) {
        true => format!("file:///{}", path.replace('\\', "/")),
        false => format!("file://{path}"),
    }
}

pub fn sha256(path: &Path) -> String {
    devid_daemon::releases::sha256_hex(path).unwrap()
}

/// A `.tar.gz` of everything in `stage`, as the releases ship it. On Windows it is Windows' own
/// bsdtar, which reads a drive letter in a path that a GNU tar earlier on PATH would take for a host.
pub fn tar_gz(archive: &Path, stage: &Path) {
    let tar = match cfg!(windows) {
        true => PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32").join("tar.exe"),
        false => PathBuf::from("tar"),
    };
    let status = Command::new(tar).arg("-czf").arg(archive).arg("-C").arg(stage).arg(".").status().unwrap();
    assert!(status.success(), "tar of {}", stage.display());
}

/// A manifest entry with the same build for every arch key, this system's included.
pub fn every_arch(build: Value) -> Value {
    serde_json::json!({
        "x86_64": build.clone(), "arm64": build.clone(), "linux-x86_64": build.clone(), "windows-x86_64": build
    })
}

/// A shell line for this system: `unix` for sh, `windows` for cmd.exe.
pub fn shell<'a>(unix: &'a str, windows: &'a str) -> &'a str {
    if cfg!(windows) { windows } else { unix }
}
