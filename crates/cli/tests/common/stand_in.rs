//! The integration tests' stand-in on Windows (Phase 17 W3b, D-066): one program that plays nginx,
//! Caddy, Apache's httpd, php and php-cgi, Mailpit, cloudflared, the databases with their tools,
//! and a released devid (W4's self-update), as the shell scripts in `tests/common` do on Unix.
//!
//! `tests/common` builds it with rustc and copies it under each name a test needs, with its role
//! and settings (`key=value` lines) after a marker at the end of the file. Windows loads a program
//! and ignores what follows it.
//!
//! Windows has no signals, so a server's own stop command reaches the running stand-in:
//! - `nginx -s quit` and `-s reload` through a file in the Devid home;
//! - Valkey's own `SHUTDOWN`, which the daemon sends to its port;
//! - `mysqladmin shutdown`, `mariadb-admin shutdown`, `pg_ctl stop` and mongosh's `shutdownServer` as a `shutdown` line on the
//!   server's port.
//!
//! It uses std only, so rustc builds it without cargo.

use std::{
    collections::BTreeMap,
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Command, exit},
    thread,
    time::Duration,
};

const MARKER: &[u8] = b"\n--devid-stand-in--\n";

fn main() {
    let settings = settings();
    let args: Vec<String> = env::args().skip(1).collect();
    let setting = |key: &str| settings.get(key).cloned().unwrap_or_default();
    match setting("role").as_str() {
        "php" => php(&args, &setting),
        "php-cgi" => php_cgi(&args),
        "node" => node(&setting("version"), &args),
        "tool" => tool(&setting("name"), &setting("version"), &args),
        "npm" => npm(&args),
        "nginx" => nginx(&setting("version"), &args),
        "caddy" => caddy(&args),
        "httpd" => httpd(&args),
        "mailpit" => mailpit(&setting("version"), &args),
        "cloudflared" => cloudflared(&setting("mode"), &args),
        "mysqld" => mysqld(&args),
        "mariadbd" => mariadbd(&args),
        "postgres" => postgres(&args),
        "mongod" => mongod(&args),
        "valkey-server" => valkey_server(&args),
        "valkey-cli" => log_call("valkey-cli", &args),
        "initdb" => initdb(&args),
        "mysql" => client("mysql", "root", &args),
        "mariadb" => client("mariadb", "root", &args),
        "psql" => client("psql", "postgres", &args),
        "mongosh" => client("mongosh", "root", &args),
        "mysqladmin" => mysqladmin("mysqladmin", &args),
        "mariadb-admin" => mysqladmin("mariadb-admin", &args),
        "pg_ctl" => pg_ctl(&args),
        "devid" => devid(&setting("version"), &args),
        other => {
            eprintln!("stand-in: unknown role {other:?}");
            exit(2)
        }
    }
}

/// The settings after the last marker in this program's own file.
fn settings() -> BTreeMap<String, String> {
    let bytes = fs::read(env::current_exe().expect("own path")).expect("own file");
    let Some(at) = bytes.windows(MARKER.len()).rposition(|w| w == MARKER) else { return BTreeMap::new() };
    String::from_utf8_lossy(&bytes[at + MARKER.len()..])
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn home() -> PathBuf {
    PathBuf::from(env::var_os("DEVID_HOME").expect("DEVID_HOME, which the daemon passes on"))
}

fn append(path: &Path, text: &str) {
    let mut file = fs::OpenOptions::new().create(true).append(true).open(path).expect("append");
    file.write_all(text.as_bytes()).expect("append");
}

/// The argument after `flag`.
fn after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).map(String::as_str)
}

/// The value of `--name=value`.
fn value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().find_map(|a| a.strip_prefix(name)?.strip_prefix('='))
}

/// Writes this process's pid where `pid_of` in tests/common looks.
fn write_pid(role: &str) {
    fs::write(home().join(format!("{role}.stand-in-pid")), std::process::id().to_string()).expect("pid");
}

/// Runs until the daemon ends it.
fn idle() -> ! {
    loop {
        thread::sleep(Duration::from_secs(3600));
    }
}

/// Runs until the daemon ends it, with its pid written first.
fn run(role: &str) -> ! {
    write_pid(role);
    idle()
}

/// The command-line PHP (W3c): Composer and artisan as `tests/new.rs`'s fake plays them; `-m`
/// with the extensions conf.d turns on; `PHP_VERSION` (setting `full`), phpinfo's PHP API (setting
/// `api`) and imagick's variable; anything else prints the major.minor version.
fn php(args: &[String], setting: &dyn Fn(&str) -> String) {
    let all = args.join(" ");
    // The shim test's PHP: its version, the ini folder it was given, and its arguments.
    if setting("echo") == "1" {
        println!("{} {} {all}", setting("version"), env::var("PHPRC").unwrap_or_default());
        return;
    }
    match args.first().map(String::as_str) {
        Some(first) if first.ends_with("composer.phar") => composer(&args[1..]),
        Some("artisan") => append(&home().join("calls"), &format!("artisan {}\n", args[1..].join(" "))),
        Some("wait") => wait_for_break(),
        Some("background") => {
            Command::new(env::current_exe().expect("own path")).arg("wait").spawn().expect("php wait");
        }
        _ if args.iter().any(|a| a == "-m") => modules(args),
        _ if all.contains("echo PHP_VERSION;") => println!("{}", setting("full")),
        _ if all.contains("PHP API") => println!("{}", setting("api")),
        _ if all.contains("getenv") => println!("magick={}", env::var("MAGICK_CONFIGURE_PATH").unwrap_or_default()),
        _ => println!("{}", setting("version")),
    }
}

/// `php wait` runs until something ends it. On Ctrl+Break it takes a moment to clean up, then exits
/// with 5, as a script with `sapi_windows_set_ctrl_handler` can.
fn wait_for_break() -> ! {
    #[cfg(windows)]
    {
        unsafe extern "system" {
            fn SetConsoleCtrlHandler(handler: extern "system" fn(u32) -> i32, add: i32) -> i32;
        }
        extern "system" fn clean_up(_event: u32) -> i32 {
            thread::sleep(Duration::from_millis(500));
            exit(5)
        }
        // SAFETY: the handler is a plain function.
        unsafe { SetConsoleCtrlHandler(clean_up, 1) };
    }
    run("php")
}

/// `composer create-project <package> <folder>` makes a folder that looks like the package's;
/// every call is recorded in `<DEVID_HOME>/calls`. A folder named `broken` fails, as a network
/// error would.
fn composer(args: &[String]) {
    append(&home().join("calls"), &format!("composer {}\n", args.join(" ")));
    if args.first().map(String::as_str) != Some("create-project") {
        return;
    }
    let (package, dir) = (&args[1], Path::new(&args[2]));
    fs::create_dir_all(dir.join("public")).expect("public");
    fs::create_dir_all(dir.join("database")).expect("database");
    fs::write(dir.join(".package"), format!("{package}\n")).expect(".package");
    if args[2].contains("broken") {
        eprintln!("fake composer: the network is down");
        exit(3)
    }
    let write = |name: &str, text: &str| fs::write(dir.join(name), text).expect(name);
    if package.starts_with("laravel/") {
        write(
            ".env",
            "APP_NAME=Laravel\nAPP_URL=http://localhost:8000\n\nDB_CONNECTION=sqlite\n# DB_HOST=127.0.0.1\n# DB_PORT=3306\n# DB_DATABASE=laravel\n\nMAIL_MAILER=log\n",
        );
        write("composer.json", "{\"require\": {\"laravel/framework\": \"^13\"}}\n");
        write("artisan", "");
        write("database/database.sqlite", "");
    } else if package.starts_with("codeigniter4/") {
        write("env", "# ENVIRONMENT\n\n# CI_ENVIRONMENT = production\n\n# app.baseURL = ''\n");
    } else if package.starts_with("symfony/") {
        write(".env", "DATABASE_URL=\"postgresql://app:!ChangeMe!@127.0.0.1:5432/app\"\n");
    }
}

/// `-m`: Core, then each conf.d `extension=` whose file starts with "ok"; any other file gets PHP's
/// startup warning instead. `-n -m` reads no conf.d.
fn modules(args: &[String]) {
    println!("[PHP Modules]\nCore");
    if args.iter().any(|a| a == "-n") {
        return;
    }
    let dir = PathBuf::from(env::var_os("PHP_INI_SCAN_DIR").unwrap_or_default());
    let mut inis: Vec<PathBuf> = fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    inis.sort();
    for ini in inis.iter().filter(|p| p.extension().is_some_and(|e| e == "ini")) {
        let text = fs::read_to_string(ini).unwrap_or_default();
        let Some(file) = text.lines().find_map(|l| l.strip_prefix("extension=")) else { continue };
        let file = file.trim().trim_matches('"');
        // A bare name is one of the build's own DLLs in `extension_dir` (devid-windows.ini).
        if !file.contains(['/', '\\']) {
            println!("{file}");
            continue;
        }
        match fs::read_to_string(file).unwrap_or_default().starts_with("ok") {
            true => {
                let stem = Path::new(file).file_stem().unwrap_or_default().to_string_lossy().into_owned();
                println!("{}", stem.strip_prefix("php_").unwrap_or(&stem));
            }
            false => println!("PHP Warning:  PHP Startup: Unable to load dynamic library '{file}'"),
        }
    }
}

/// `node --version`: its own version, or v24.22.3. With a version
/// of its own it also "runs" a script as `tests/node.rs`'s Unix fake does: it says the script's name,
/// its arguments and its version, and as npm installs or removes a package with one command.
fn node(version: &str, args: &[String]) {
    if !version.is_empty() {
        let first = args.first().map(String::as_str).unwrap_or_default();
        if matches!(first, "--version" | "-v") {
            return println!("v{version}");
        }
        let script = Path::new(first);
        if !script.is_file() {
            return println!("node {} on {version}", args.join(" "));
        }
        let name = script.file_stem().unwrap().to_string_lossy();
        if name == "npm-cli" {
            let npmrc = fs::read_to_string(script.parent().unwrap().join("..").join("npmrc")).expect("npmrc");
            let prefix = PathBuf::from(npmrc.lines().find_map(|l| l.strip_prefix("prefix=")).expect("prefix"));
            let package = |name: &str| prefix.join("node_modules").join(name);
            match args.get(1).map(String::as_str) {
                Some("install") => {
                    let name = &args[3];
                    fs::create_dir_all(package(name)).expect("the package");
                    fs::write(package(name).join(name), "").expect("its script");
                    let run = format!(r#""%_prog%"  "%dp0%\node_modules\{name}\{name}" %*"#);
                    fs::write(prefix.join(format!("{name}.cmd")), run).expect("its command");
                }
                Some("uninstall") => fs::remove_file(prefix.join(format!("{}.cmd", args[3]))).expect("its command"),
                _ => {}
            }
        }
        return println!("{name} {} on {version}", args[1..].join(" "));
    }
    println!("v24.22.3");
}

/// Bun and pnpm.
fn tool(name: &str, version: &str, args: &[String]) {
    match args.first().map(String::as_str) {
        Some("--version") => println!("{version}"),
        _ => println!("{name} {} on {version}", args.join(" ")),
    }
}

/// npm, npx and pnpm, which `npm.cmd` and so on start with their own name first, as `tests/new.rs`'s
/// Unix fake plays them: every call goes to `<DEVID_HOME>/calls`; the create tools make a
/// package.json like the framework's, `npm install` a node_modules folder, and `npm view` answers
/// with Vite's `engines.node`, or what `<DEVID_HOME>/vite-engines` says.
fn npm(args: &[String]) {
    append(&home().join("calls"), &format!("{}\n", args.join(" ")));
    let package = |dir: &str, json: &str| {
        fs::create_dir_all(dir).expect("the project");
        fs::write(Path::new(dir).join("package.json"), json).expect("package.json");
    };
    match args.get(1).map(String::as_str) {
        Some("--version") if args[0] == "pnpm" => {
            let version = fs::read_to_string(home().join("pnpm-version"));
            println!("{}", version.as_deref().unwrap_or("12.31.0").trim())
        }
        Some("view") if args[2] == "ghost" => {
            println!(r#"{{"cli": "^1.29.1", "node": "^22.24.0 || ^24.22.3"}}"#)
        }
        // npx --yes ghost-cli@latest install local --url <url> --port <port> …
        Some("--yes") if args[2] == "ghost-cli@latest" => {
            if env::current_dir().expect("the site").ends_with("broken") {
                eprintln!("fake ghost-cli: the network is down");
                exit(1)
            }
            fs::create_dir_all("current").expect("current");
            fs::write("current/index.js", "").expect("Ghost");
            fs::write(".ghost-cli", "{}").expect(".ghost-cli");
            let config = format!(r#"{{"url": "{}", "server": {{"port": {}}}}}"#, args[6], args[8]);
            fs::write("config.development.json", config).expect("the config");
        }
        Some("view") => {
            let engines = fs::read_to_string(home().join("vite-engines"));
            println!("{}", engines.as_deref().unwrap_or("^20.19.0 || >=22.12.0").trim())
        }
        Some("install") if args[0] == "pnpm" && !Path::new("approved").exists() => {
            println!("[ERR_PNPM_IGNORED_BUILDS] Ignored build scripts: esbuild");
            exit(1)
        }
        Some("approve-builds") => fs::write("approved", "").expect("approved"),
        Some("install") => fs::create_dir_all("node_modules").expect("node_modules"),
        Some("create") => package(&args[3], r#"{"scripts": {"dev": "vite"}, "devDependencies": {"vite": "^8"}}"#),
        Some("--yes") => package(&args[3], r#"{"scripts": {"dev": "next dev"}, "dependencies": {"next": "16"}}"#),
        _ => {}
    }
}

/// Like php-cgi under Devid's PHP pool (W3c): accepts on the listening socket it gets as its
/// standard input. It logs its pid to `<DEVID_HOME>/php-cgi-pids` as it starts. Each connection
/// gets the pid in a line and stays open until the client closes it, so that the pool counts this
/// php-cgi as busy meanwhile.
#[cfg(windows)]
fn php_cgi(args: &[String]) {
    if args.iter().any(|a| a == "-m") {
        return modules(args);
    }
    use std::os::windows::io::FromRawSocket;
    unsafe extern "system" {
        fn GetStdHandle(which: u32) -> *mut std::ffi::c_void;
    }
    // std starts Winsock with the first socket it makes itself.
    drop(TcpListener::bind("127.0.0.1:0"));
    // SAFETY: STD_INPUT_HANDLE, where the pool passes its listening socket.
    let socket = unsafe { GetStdHandle(-10i32 as u32) } as u64;
    // SAFETY: the socket was inherited from the pool, and nothing else here uses it.
    let listener = unsafe { TcpListener::from_raw_socket(socket) };
    let pid = std::process::id();
    append(&home().join("php-cgi-pids"), &format!("{pid}\n"));
    for conn in listener.incoming() {
        let Ok(mut conn) = conn else { continue };
        let _ = writeln!(conn, "{pid}");
        let _ = conn.read(&mut [0u8; 64]);
    }
    exit(0)
}

#[cfg(not(windows))]
fn php_cgi(_args: &[String]) {
    panic!("php-cgi stands in on Windows only")
}

/// Writes the pid of `role`, then listens on the HTTP port in `<DEVID_HOME>/config.toml` on a
/// thread of its own, as a web server opens its ports, once `<DEVID_HOME>/web.hold` is gone
/// (tests/common's `WEB_HOLD`). The pid comes first: the daemon calls a web server running once its
/// port answers, and a test that then reads the pid must find it.
fn serve_http(role: &str) {
    write_pid(role);
    let config = fs::read_to_string(home().join("config.toml")).expect("config.toml");
    let port: u16 = config
        .lines()
        .find_map(|l| l.strip_prefix("http_port = "))
        .and_then(|p| p.trim().parse().ok())
        .expect("an http_port line");
    thread::spawn(move || {
        while home().join("web.hold").exists() {
            thread::sleep(Duration::from_millis(50));
        }
        let listener = loop {
            match TcpListener::bind(("127.0.0.1", port)) {
                Ok(listener) => break listener,
                Err(_) => thread::sleep(Duration::from_millis(100)),
            }
        };
        for conn in listener.incoming() {
            drop(conn);
        }
    });
}

/// `-v` (nginx/`version`, else nginx/fake), `-t` (refusing a config that names reject.test),
/// `-s quit|reload` to the running nginx, and running, where a reload appends a line to
/// `<DEVID_HOME>/reloads`.
fn nginx(version: &str, args: &[String]) {
    let has = |flag: &str| args.iter().any(|a| a == flag);
    if has("-v") {
        eprintln!("nginx version: nginx/{}", if version.is_empty() { "fake" } else { version });
        exit(0)
    }
    if has("-t") {
        if fs::read_to_string(after(args, "-c").unwrap_or_default()).unwrap_or_default().contains("reject.test") {
            eprintln!("emerg: fake rejection");
            exit(1)
        }
        exit(0)
    }
    let control = home().join("nginx.stand-in-signal");
    if let Some(signal) = after(args, "-s") {
        fs::write(&control, signal).expect("the signal file");
        exit(0)
    }
    let _ = fs::remove_file(&control);
    serve_http("nginx");
    loop {
        if let Ok(signal) = fs::read_to_string(&control) {
            let _ = fs::remove_file(&control);
            match signal.trim() {
                "quit" | "stop" => exit(0),
                "reload" => append(&home().join("reloads"), "reload\n"),
                _ => {}
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// `version`, `validate` (refusing a config that names reject.test), and running.
fn caddy(args: &[String]) {
    match args.first().map(String::as_str) {
        Some("version") => println!("v2.99.0 fake"),
        Some("validate") => {
            if fs::read_to_string(after(args, "--config").unwrap_or_default())
                .unwrap_or_default()
                .contains("reject.test")
            {
                eprintln!("Error: fake rejection");
                exit(1)
            }
        }
        _ => {
            serve_http("caddy");
            idle()
        }
    }
}

fn httpd(args: &[String]) {
    match args.first().map(String::as_str) {
        Some("-v") => println!("Server version: Apache/2.4.99 (Win64)"),
        Some("-t") => {}
        _ => {
            serve_http("httpd");
            idle()
        }
    }
}

/// Reports `version` for `version --no-release-check`; plain `version` hangs, as Mailpit's online
/// release check can. Running, it writes its arguments to `<DEVID_HOME>/mailpit-args`.
fn mailpit(version: &str, args: &[String]) {
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["version", "--no-release-check"] => {
            let me = env::current_exe().expect("own path");
            println!("{} v{version} compiled with go1.27.3 on windows/amd64", me.display());
        }
        ["version", ..] => thread::sleep(Duration::from_secs(30)),
        _ => {
            fs::write(home().join("mailpit-args"), args.join(" ") + "\n").expect("mailpit-args");
            run("mailpit")
        }
    }
}

/// A released devid for `devid self-update`, as tests/self_update.rs's script is on Unix:
/// `--version` names its version; `setup` writes `setup-marker` and keeps the self-update step it
/// ran in as `step-seen`, or with `--no-sudo` and `FAKE_NEEDS_SUDO` set, exits 3 as a setup that
/// skipped its elevated step does.
fn devid(version: &str, args: &[String]) {
    match args.first().map(String::as_str) {
        Some("--version") => println!("devid {version}"),
        Some("setup") => {
            let flag = args.get(1).map(String::as_str).unwrap_or_default();
            if flag == "--no-sudo" && env::var_os("FAKE_NEEDS_SUDO").is_some() {
                exit(3);
            }
            fs::write(home().join("setup-marker"), format!("setup by {version} {flag}\n")).expect("setup-marker");
            fs::copy(home().join("run/self-update.json"), home().join("step-seen")).expect("step-seen");
        }
        _ => exit(2),
    }
}

/// `mode=ok`: writes its arguments to `<DEVID_HOME>/cloudflared-args`, then prints a quick tunnel's
/// link a second later, as cloudflared does. `mode=fail`: cannot get a tunnel.
fn cloudflared(mode: &str, args: &[String]) {
    if mode == "fail" {
        eprintln!(
            "ERR failed to request quick Tunnel: Post \"https://api.trycloudflare.com/tunnel\": dial tcp: i/o timeout"
        );
        exit(1)
    }
    fs::write(home().join("cloudflared-args"), args.join(" ") + "\n").expect("cloudflared-args");
    thread::sleep(Duration::from_secs(1));
    eprintln!("2026-11-08T10:00:02Z INF |  https://test-lamp-river.trycloudflare.com    |");
    run("cloudflared")
}

/// Every database program logs its call, as the Unix scripts do.
fn log_call(name: &str, args: &[String]) {
    append(&home().join("db-calls.log"), &format!("{name} {}\n", args.join(" ")));
}

/// Listens on `port` like a database, makes its socket and pid file, greets each connection as MySQL
/// and MariaDB do, and stops when one sends `shutdown`. With a `state`, the pid file is PostgreSQL's postmaster.pid: the port on its
/// fourth line, which `pg_ctl stop` reads, and the state on its eighth.
fn serve(port: &str, sock: Option<PathBuf>, pid_file: Option<PathBuf>, state: Option<&str>) -> ! {
    let port: u16 = port.parse().expect("a port");
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap_or_else(|e| {
        eprintln!("listen on {port}: {e}");
        exit(1)
    });
    if let Some(file) = &pid_file {
        let pid = std::process::id();
        let text = match state {
            Some(state) => format!("{pid}\n\n\n{port}\n\n\n\n{state}\n"),
            None => format!("{pid}\n"),
        };
        fs::write(file, text).expect("pid file");
    }
    if let Some(sock) = &sock {
        fs::write(sock, "").expect("socket");
    }
    for conn in listener.incoming() {
        let Ok(mut conn) = conn else { continue };
        let _ = conn.write_all(b"S");
        let sock = sock.clone();
        thread::spawn(move || {
            let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
            let mut line = String::new();
            if BufReader::new(conn).read_line(&mut line).is_ok() && line.trim() == "shutdown" {
                if let Some(sock) = sock {
                    let _ = fs::remove_file(sock);
                }
                exit(0)
            }
        });
    }
    exit(0)
}

/// Asks the stand-in server on `port` to stop.
fn shutdown(port: &str) {
    let port: u16 = port.trim().parse().expect("a port");
    let mut conn = TcpStream::connect(("127.0.0.1", port)).expect("the server");
    conn.write_all(b"shutdown\n").expect("shutdown");
    // Until the server ends: closing with its greeting unread could reset the connection before it
    // reads the line.
    let _ = conn.read_to_end(&mut Vec::new());
}

fn mysqld(args: &[String]) {
    log_call("mysqld", args);
    let data = value(args, "--datadir").expect("--datadir");
    if args.iter().any(|a| a == "--initialize-insecure") {
        fs::create_dir_all(Path::new(data).join("mysql")).expect("data folder");
        exit(0)
    }
    let sock = value(args, "--socket").map(PathBuf::from);
    let pid_file = value(args, "--pid-file").map(PathBuf::from);
    serve(value(args, "--port").expect("--port"), sock, pid_file, None)
}

/// `--bootstrap` reads SQL from stdin, into data and temporary folders that must be there; a start
/// also needs its certificate (D-071).
fn mariadbd(args: &[String]) {
    log_call("mariadbd", args);
    let path = |name: &str| PathBuf::from(value(args, name).unwrap_or_else(|| panic!("{name}")));
    let data = path("--datadir");
    assert!(data.is_dir() && path("--tmpdir").is_dir(), "the data and temporary folders");
    if args.iter().any(|a| a == "--bootstrap") {
        let mut sql = String::new();
        std::io::stdin().read_to_string(&mut sql).expect("stdin");
        append(&home().join("db-calls.log"), &sql);
        fs::create_dir(data.join("mysql")).expect("the mysql database");
        exit(0)
    }
    assert!(path("--ssl-cert").is_file() && path("--ssl-key").is_file(), "the certificate and its key");
    let sock = value(args, "--socket").map(PathBuf::from);
    serve(value(args, "--port").expect("--port"), sock, Some(path("--pid-file")), None)
}

fn postgres(args: &[String]) {
    log_call("postgres", args);
    let data = PathBuf::from(after(args, "-D").expect("-D"));
    let port = after(args, "-p").expect("-p");
    let dir = args.iter().find_map(|a| a.strip_prefix("unix_socket_directories=")).unwrap_or_default();
    let sock = (!dir.is_empty()).then(|| Path::new(dir).join(format!(".s.PGSQL.{port}")));
    serve(port, sock, Some(data.join("postmaster.pid")), Some("ready"))
}

fn mongod(args: &[String]) {
    log_call("mongod", args);
    let port = after(args, "--port").expect("--port");
    let sock = after(args, "--unixSocketPrefix").map(|dir| Path::new(dir).join(format!("mongodb-{port}.sock")));
    serve(port, sock, after(args, "--pidfilepath").map(PathBuf::from), None)
}

/// Valkey with the few commands the daemon sends, one connection at a time. What it holds and whether it
/// can save come from files in the Devid home, as in `tests/db.rs`'s script.
fn valkey_server(args: &[String]) -> ! {
    log_call("valkey-server", args);
    let settings = fs::read_to_string(after(args, "--include").expect("--include")).expect("the settings");
    let mut limit = settings.lines().find_map(|l| megabytes(l.strip_prefix("maxmemory ")?)).expect("a limit");
    let dump = Path::new(after(args, "--dir").expect("--dir")).join("dump.rdb");
    println!("* Server initialized");
    if fs::read_to_string(&dump).is_ok_and(|text| text.starts_with("damaged")) {
        println!("# Wrong signature trying to load DB from file");
        exit(1)
    }
    let port: u16 = after(args, "--port").expect("--port").parse().expect("a port");
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("the port");
    for conn in listener.incoming() {
        let Ok(mut conn) = conn else { continue };
        let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
        let mut from = BufReader::new(conn.try_clone().expect("the connection"));
        while let Some(words) = valkey_command(&mut from) {
            let answer = match words[0].as_str() {
                "PING" => "+PONG\r\n".to_string(),
                "CONFIG" => {
                    limit = megabytes(&words[3]).expect("a limit in mb");
                    "+OK\r\n".to_string()
                }
                "INFO" => {
                    let save = if home().join("valkey-cannot-save").exists() { "err" } else { "ok" };
                    let info = format!("used_memory:1000000\r\nmaxmemory:{limit}\r\nrdb_last_bgsave_status:{save}\r\n");
                    format!("${}\r\n{info}\r\n", info.len())
                }
                "SHUTDOWN" => {
                    fs::write(&dump, "saved").expect("the data");
                    exit(0)
                }
                other => format!("-ERR unknown command '{other}'\r\n"),
            };
            if conn.write_all(answer.as_bytes()).is_err() {
                break;
            }
        }
    }
    exit(0)
}

/// `256mb` in bytes.
fn megabytes(text: &str) -> Option<u64> {
    Some(text.strip_suffix("mb")?.parse::<u64>().ok()? * 1024 * 1024)
}

/// One command: `*2`, then each word's length and the word, a line each. None once the client is gone.
fn valkey_command(from: &mut impl BufRead) -> Option<Vec<String>> {
    let mut line = || {
        let mut text = String::new();
        from.read_line(&mut text).ok().filter(|n| *n > 0)?;
        Some(text.trim_end().to_string())
    };
    let count: usize = line()?.strip_prefix('*')?.parse().ok()?;
    (0..count).map(|_| line().and_then(|_| line())).collect()
}

fn initdb(args: &[String]) {
    log_call("initdb", args);
    let data = Path::new(after(args, "-D").expect("-D"));
    fs::create_dir_all(data).expect("data folder");
    fs::write(data.join("PG_VERSION"), "18\n").expect("PG_VERSION");
}

fn mysqladmin(name: &str, args: &[String]) {
    log_call(name, args);
    if args.iter().any(|a| a == "shutdown") {
        shutdown(value(args, "--port").expect("--port"));
    }
}

/// `pg_ctl stop -D <data>`: the port is on postmaster.pid's fourth line.
fn pg_ctl(args: &[String]) {
    log_call("pg_ctl", args);
    if args.first().is_some_and(|a| a == "stop") {
        let pid_file = Path::new(after(args, "-D").expect("-D")).join("postmaster.pid");
        let text = fs::read_to_string(pid_file).expect("postmaster.pid");
        shutdown(text.lines().nth(3).expect("a port line"));
    }
}

/// The name in `line` after the last `prefix`, made of `[a-z0-9_]`, when `end` follows it.
fn name_after(line: &str, prefix: &str, end: char) -> Option<String> {
    let rest = &line[line.rfind(prefix)? + prefix.len()..];
    let name: String = rest.chars().take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_').collect();
    rest[name.len()..].starts_with(end).then_some(name)
}

/// A client (mysql, mariadb, psql, mongosh): logs its call and its script (stdin, or mongosh's `--file`), and
/// keeps the accounts a server would have in `<DEVID_HOME>/db-users-<name>`, starting with `main`,
/// so that listing, new passwords and removals see the accounts made before (D3).
fn client(name: &str, main: &str, args: &[String]) {
    log_call(name, args);
    let mut script = String::new();
    match after(args, "--file") {
        Some(file) => script = fs::read_to_string(file).expect("the script"),
        None => {
            std::io::stdin().read_to_string(&mut script).expect("stdin");
        }
    }
    let script = script.trim_end_matches('\n').to_string();
    let calls = home().join("db-calls.log");
    append(&calls, &format!("{script}\n"));
    let users_file = home().join(format!("db-users-{name}"));
    if !users_file.exists() {
        fs::write(&users_file, format!("{main}\n")).expect("users");
    }
    // There while an account may make databases of its own (D-065).
    let prefix_grant = home().join(format!("db-prefix-{name}"));
    if script.contains("REVOKE") {
        let _ = fs::remove_file(&prefix_grant);
    } else if script.contains(r"\_%`.* TO") {
        fs::write(&prefix_grant, "").expect("the grant");
    }
    let mut users: Vec<String> = fs::read_to_string(&users_file).expect("users").lines().map(String::from).collect();
    if ["User NOT IN", "FROM pg_roles", "system.users.find("].iter().any(|q| script.contains(q)) {
        for user in &users {
            println!("{user}");
        }
    } else if let Some(at) = script.find("SELECT Host FROM mysql.user").and(script.find("User = '")) {
        let rest = &script[at + "User = '".len()..];
        let wanted = &rest[..rest.find('\'').unwrap_or(rest.len())];
        if users.iter().any(|u| u == wanted) {
            match (wanted, name) {
                ("root", "mariadb") => println!("localhost\n127.0.0.1\n::1"),
                ("root", _) => println!("localhost"),
                _ => println!("%"),
            }
        }
    } else if script.contains("SELECT Host FROM mysql.db") {
        if prefix_grant.exists() {
            println!("%");
        }
    } else if script.contains("WHERE datallowconn") {
        println!("postgres");
    }
    for line in script.lines() {
        let made = name_after(line, "CREATE USER '", '\'')
            .or_else(|| name_after(line, "CREATE ROLE ", ' '))
            .or_else(|| name_after(line, "createUser({user: \"", '"'));
        users.extend(made);
    }
    for line in script.lines() {
        let gone = name_after(line, "DROP USER '", '\'')
            .or_else(|| line.strip_prefix("DROP ROLE ").and_then(|_| name_after(line, "DROP ROLE ", ';')))
            .or_else(|| name_after(line, "dropUser(\"", '"'));
        if let Some(gone) = gone {
            users.retain(|u| *u != gone);
        }
    }
    fs::write(&users_file, users.iter().map(|u| format!("{u}\n")).collect::<String>()).expect("users");
    if name == "mongosh" && script.contains("shutdownServer") {
        let url = args.iter().find(|a| a.starts_with("mongodb://")).expect("the server's address");
        let port = url.rsplit(':').next().and_then(|p| p.split('/').next()).expect("a port");
        shutdown(port);
    }
}
