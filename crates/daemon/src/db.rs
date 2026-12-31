//! Databases (D-061, Phase 14): Devid installs MySQL, MariaDB (D-071, Phase 20), PostgreSQL, MongoDB
//! and Valkey (D-073, Phase 22; see `valkey`) from devid-binaries' `db-latest` release (D-058) and runs
//! one server per engine under the supervisor, on 127.0.0.1. Binaries live in `db/<engine>-<series>`; data lives in
//! `data/<engine>-<series>`, which nothing in Devid deletes without being asked. The settings are D1's
//! (docs/roadmap/phase-14.md), and K1's for MariaDB (docs/roadmap/phase-20.md).

use crate::{
    config,
    paths::Paths,
    supervisor::{Spec, StopCommand},
    valkey,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Engine {
    Mysql,
    Mariadb,
    Postgresql,
    Mongodb,
    Valkey,
}

pub const ENGINES: [Engine; 5] = [Engine::Mysql, Engine::Mariadb, Engine::Postgresql, Engine::Mongodb, Engine::Valkey];

/// A database gets this long to stop cleanly before SIGKILL; D1's idle servers stopped within 1.5 s.
pub const STOP_TIMEOUT: Duration = Duration::from_secs(60);

/// The longest unix socket path: macOS's sun_path holds 104 bytes with the final NUL. MySQL and
/// MariaDB refuse to start with a longer one (D1); the others then run without a socket.
pub const SOCKET_MAX: usize = 103;

/// pg_hba.conf for Devid's PostgreSQL (D-061, D1): the socket in `run/` (only the user can open it)
/// and `postgres` from this computer need no password; every other account needs one.
const PG_HBA: &str = "# Devid (D-061): the socket and the main account need no password; every other account does.\n\
local   all          all                       trust\n\
host    all          postgres   127.0.0.1/32   trust\n\
host    all          postgres   ::1/128        trust\n\
host    all          all        127.0.0.1/32   scram-sha-256\n\
host    all          all        ::1/128        scram-sha-256\n\
local   replication  all                       trust\n\
host    replication  all        127.0.0.1/32   scram-sha-256\n";

/// MariaDB's own SQL in the archive's `share/`, in the order in which `mariadb-install-db` runs it
/// (devid-binaries' `mariadb_files.py` keeps the same list).
const MARIADB_SETUP: [&str; 6] = [
    "mariadb_system_tables",
    "mariadb_performance_tables",
    "mariadb_system_tables_data",
    "fill_help_tables",
    "maria_add_gis_sp_bootstrap",
    "mariadb_sys_schema",
];

fn err(msg: impl Into<String>) -> io::Error {
    io::Error::other(msg.into())
}

impl Engine {
    pub fn name(self) -> &'static str {
        match self {
            Engine::Mysql => "mysql",
            Engine::Mariadb => "mariadb",
            Engine::Postgresql => "postgresql",
            Engine::Mongodb => "mongodb",
            Engine::Valkey => "valkey",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Engine::Mysql => "MySQL",
            Engine::Mariadb => "MariaDB",
            Engine::Postgresql => "PostgreSQL",
            Engine::Mongodb => "MongoDB",
            Engine::Valkey => "Valkey",
        }
    }

    pub fn parse(name: &str) -> Option<Engine> {
        match name.to_ascii_lowercase().as_str() {
            "mysql" => Some(Engine::Mysql),
            "mariadb" | "maria" => Some(Engine::Mariadb),
            "postgresql" | "postgres" | "pgsql" | "pg" => Some(Engine::Postgresql),
            "mongodb" | "mongo" => Some(Engine::Mongodb),
            // The word people know for it (D-073).
            "valkey" | "redis" => Some(Engine::Valkey),
            _ => None,
        }
    }

    /// The port the engine's docs and Laravel's `.env` use.
    pub fn usual_port(self) -> u16 {
        match self {
            Engine::Mysql | Engine::Mariadb => 3306,
            Engine::Postgresql => 5432,
            Engine::Mongodb => 27017,
            Engine::Valkey => 6379,
        }
    }

    /// The series a first `devid db start` takes.
    pub fn default_series(self) -> &'static str {
        match self {
            Engine::Mysql => "8.4",
            Engine::Mariadb => "11.8",
            Engine::Postgresql => "18",
            Engine::Mongodb => "8.0",
            Engine::Valkey => "9.1",
        }
    }

    fn server(self) -> &'static str {
        match self {
            Engine::Mysql => "mysqld",
            Engine::Mariadb => "mariadbd",
            Engine::Postgresql => "postgres",
            Engine::Mongodb => "mongod",
            Engine::Valkey => "valkey-server",
        }
    }

    /// Part of Devid's server path, for the orphan check on macOS (`ps -o comm=` is the whole path):
    /// DBngin's and Homebrew's servers live elsewhere.
    fn comm(self) -> &'static str {
        match self {
            Engine::Mysql => "/db/mysql-",
            Engine::Mariadb => "/db/mariadb-",
            Engine::Postgresql => "/db/postgresql-",
            Engine::Mongodb => "/db/mongodb-",
            Engine::Valkey => "/db/valkey-",
        }
    }

    /// Whether it has accounts, and databases to make; Valkey has neither (D-073).
    pub fn has_accounts(self) -> bool {
        self != Engine::Valkey
    }

    /// The line of a Laravel app's `.env` that holds the server's port. MongoDB's is part of `DB_URI`.
    pub fn port_key(self) -> &'static str {
        match self {
            Engine::Mongodb => "DB_URI",
            Engine::Valkey => "REDIS_PORT",
            _ => "DB_PORT",
        }
    }

    /// The supervisor's name, also what `devid stop|start` take.
    pub fn service(self) -> &'static str {
        self.name()
    }

    /// The client and the administration tool of MySQL and of MariaDB, which take the same options.
    fn mysql_tools(self) -> (&'static str, &'static str) {
        match self {
            Engine::Mariadb => ("mariadb", "mariadb-admin"),
            _ => ("mysql", "mysqladmin"),
        }
    }
}

fn key(engine: Engine, series: &str) -> String {
    format!("{}-{series}", engine.name())
}

pub fn dir(paths: &Paths, engine: Engine, series: &str) -> PathBuf {
    paths.home.join("db").join(key(engine, series))
}

pub fn bin(paths: &Paths, engine: Engine, series: &str, name: &str) -> PathBuf {
    dir(paths, engine, series).join("bin").join(exe(name))
}

/// A program's file name: `mysqld`, or `mysqld.exe` on Windows, as the archives hold them.
fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// Where every database's data lives: `devid uninstall --purge` keeps it (D-061).
pub fn data_root(paths: &Paths) -> PathBuf {
    paths.home.join("data")
}

/// The server's data. Devid never deletes it unless asked.
pub fn data(paths: &Paths, engine: Engine, series: &str) -> PathBuf {
    data_root(paths).join(key(engine, series))
}

pub fn log(paths: &Paths, engine: Engine) -> PathBuf {
    paths.log_dir().join(format!("{}.log", engine.name()))
}

/// MariaDB's folder for temporary files, one per series. A MariaDB that starts, or sets up its data,
/// deletes every `#sql*` file in that folder, another server's temporary tables included (K1).
fn mariadb_tmp(paths: &Paths, series: &str) -> PathBuf {
    paths.run_dir().join(format!("{}-tmp", key(Engine::Mariadb, series)))
}

/// MariaDB's certificate and its key, next to the data. Without one it makes an RSA key at every
/// start, which took 3 to 14 s on an M1 (K1).
fn mariadb_cert(paths: &Paths, series: &str) -> (PathBuf, PathBuf) {
    let d = data(paths, Engine::Mariadb, series);
    (d.join("devid-cert.pem"), d.join("devid-key.pem"))
}

/// What a server needs to find the libraries in its archive on Linux: MongoDB's OpenSSL 3 (D-058)
/// and MariaDB's `libcrypt.so.1`, which Arch lacks (D-071).
fn library_path(paths: &Paths, engine: Engine, series: &str) -> Vec<(String, OsString)> {
    match engine {
        Engine::Mongodb | Engine::Mariadb if cfg!(target_os = "linux") => {
            vec![("LD_LIBRARY_PATH".into(), dir(paths, engine, series).join("lib").into())]
        }
        _ => Vec::new(),
    }
}

/// mongosh, which MongoDB needs for Devid's own accounts; installed with MongoDB.
pub fn mongosh(paths: &Paths) -> PathBuf {
    paths.home.join("db").join("mongosh").join("bin").join(exe("mongosh"))
}

/// The passwords Devid set on a server (Devid's own account, and the main one on MongoDB), in a
/// file only the user can read.
pub fn accounts_file(paths: &Paths, engine: Engine, series: &str) -> PathBuf {
    data(paths, engine, series).join("accounts.toml")
}

fn version_file(paths: &Paths, engine: Engine, series: &str) -> PathBuf {
    dir(paths, engine, series).join(".devid-version")
}

/// The installed build of a series ("8.4.13"), as `install` recorded it.
pub fn version(paths: &Paths, engine: Engine, series: &str) -> Option<String> {
    fs::read_to_string(version_file(paths, engine, series)).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

pub fn installed(paths: &Paths, engine: Engine, series: &str) -> bool {
    bin(paths, engine, series, engine.server()).is_file() && (engine != Engine::Mongodb || mongosh(paths).is_file())
}

/// The installed series of `engine`, oldest first.
pub fn installed_series(paths: &Paths, engine: Engine) -> Vec<String> {
    let prefix = format!("{}-", engine.name());
    let mut out: Vec<String> = fs::read_dir(paths.home.join("db"))
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|e| e.file_name().to_str()?.strip_prefix(&prefix).map(String::from))
                .filter(|series| !series.ends_with(".old") && installed(paths, engine, series))
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|s| s.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>());
    out
}

/// Where the server's unix socket goes: one server of each engine runs at a time, and PostgreSQL and
/// MongoDB name theirs after the port.
pub fn socket(paths: &Paths, engine: Engine, port: u16) -> PathBuf {
    paths.run_dir().join(match engine {
        Engine::Mysql => "mysql.sock".to_string(),
        Engine::Mariadb => "mariadb.sock".to_string(),
        Engine::Postgresql => format!(".s.PGSQL.{port}"),
        Engine::Mongodb => format!("mongodb-{port}.sock"),
        Engine::Valkey => "valkey.sock".to_string(),
    })
}

/// Whether a server's Unix socket can be used: not on Windows, whose servers listen on TCP only
/// (D-066), and elsewhere only a path MySQL takes.
pub fn socket_fits(path: &Path) -> bool {
    cfg!(unix) && path.as_os_str().len() <= SOCKET_MAX
}

/// Why a server cannot start here: MySQL and MariaDB need their socket, and refuse a path over
/// `SOCKET_MAX`.
pub fn check_socket(paths: &Paths, engine: Engine, port: u16) -> Result<(), String> {
    let sock = socket(paths, engine, port);
    // On Windows neither needs a socket: their `--socket` names a pipe, which stays off.
    if cfg!(unix) && matches!(engine, Engine::Mysql | Engine::Mariadb) && !socket_fits(&sock) {
        return Err(format!(
            "{0}'s socket path {1} is longer than {SOCKET_MAX} bytes, which {0} refuses; use a shorter DEVID_HOME",
            engine.label(),
            sock.display()
        ));
    }
    Ok(())
}

/// Put a build in place as `db/<engine>-<series>`, replacing an older build of the series (its data
/// stays in `data/`), and record its version. `from` is the unpacked archive.
pub fn install(paths: &Paths, engine: Engine, series: &str, from: &Path, version: &str) -> io::Result<()> {
    if !from.join("bin").join(exe(engine.server())).is_file() {
        return Err(err(format!("{} has no bin/{}; not a {} build", from.display(), engine.server(), engine.label())));
    }
    put_in_place(from, &dir(paths, engine, series))?;
    fs::write(version_file(paths, engine, series), format!("{version}\n"))
}

/// Put mongosh in place as `db/mongosh` and record its version.
pub fn install_mongosh(paths: &Paths, from: &Path, version: &str) -> io::Result<()> {
    if !from.join("bin").join(exe("mongosh")).is_file() {
        return Err(err(format!("{} has no bin/mongosh", from.display())));
    }
    let target = paths.home.join("db").join("mongosh");
    put_in_place(from, &target)?;
    fs::write(target.join(".devid-version"), format!("{version}\n"))
}

/// The installed mongosh's version, as `install_mongosh` recorded it.
pub fn mongosh_version(paths: &Paths) -> Option<String> {
    let file = paths.home.join("db").join("mongosh").join(".devid-version");
    fs::read_to_string(file).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

pub(crate) fn put_in_place(from: &Path, target: &Path) -> io::Result<()> {
    fs::create_dir_all(target.parent().expect("db folder has a parent"))?;
    let old = PathBuf::from(format!("{}.old", target.display()));
    let _ = fs::remove_dir_all(&old);
    if target.exists() {
        fs::rename(target, &old)?;
    }
    fs::rename(from, target)?;
    let _ = fs::remove_dir_all(&old);
    Ok(())
}

/// Whether the data folder is set up: MySQL's system schema, MariaDB's and its certificate,
/// PostgreSQL's PG_VERSION, or MongoDB's or Valkey's folder.
pub fn initialized(paths: &Paths, engine: Engine, series: &str) -> bool {
    let d = data(paths, engine, series);
    match engine {
        Engine::Mysql => d.join("mysql").is_dir(),
        Engine::Mariadb => {
            let (cert, key) = mariadb_cert(paths, series);
            d.join("mysql").is_dir() && cert.is_file() && key.is_file()
        }
        Engine::Postgresql => d.join("PG_VERSION").is_file(),
        Engine::Mongodb | Engine::Valkey => d.is_dir(),
    }
}

/// Set up the data folder once (D1): MySQL and MariaDB without a root password; PostgreSQL with
/// `trust` and Devid's own pg_hba.conf, since initdb refuses a password method for TCP unless the
/// superuser has a password; an empty folder for Valkey, and for MongoDB, whose accounts come at its
/// first start (`bootstrap`).
pub fn init(paths: &Paths, engine: Engine, series: &str) -> io::Result<()> {
    if initialized(paths, engine, series) {
        return Ok(());
    }
    let d = data(paths, engine, series);
    let existed = d.exists();
    fs::create_dir_all(d.parent().expect("data folder has a parent"))?;
    fs::create_dir_all(paths.log_dir())?;
    let done = match engine {
        Engine::Mysql => run(
            Command::new(bin(paths, engine, series, "mysqld"))
                .args(["--no-defaults", "--initialize-insecure"])
                .arg(format!("--basedir={}", dir(paths, engine, series).display()))
                .arg(format!("--datadir={}", d.display()))
                .arg(format!("--log-error={}", log(paths, engine).display())),
            "mysqld --initialize-insecure",
        ),
        Engine::Mariadb => init_mariadb(paths, series),
        Engine::Postgresql => run(
            Command::new(bin(paths, engine, series, "initdb")).arg("-D").arg(&d).args([
                "-U",
                "postgres",
                "-A",
                "trust",
                "-E",
                "UTF8",
                "--locale=C",
            ]),
            "initdb",
        )
        .and_then(|_| fs::write(d.join("pg_hba.conf"), PG_HBA)),
        Engine::Mongodb | Engine::Valkey => fs::create_dir_all(&d),
    };
    if let Err(e) = done {
        // A half-made folder would make the next try fail ("the data directory has files in it").
        if !existed {
            let _ = fs::remove_dir_all(&d);
        }
        return Err(e);
    }
    crate::sys::set_mode(&d, 0o700)
}

/// MariaDB's data (D-071): `mariadbd --bootstrap` with the archive's own SQL, which is what
/// `mariadb-install-db` does. Devid runs it itself, since that script fails on a path with a space and
/// its Windows program always makes a `test` database. Then Devid's certificate, on its own if only
/// that is missing.
fn init_mariadb(paths: &Paths, series: &str) -> io::Result<()> {
    let d = data(paths, Engine::Mariadb, series);
    if !d.join("mysql").is_dir() {
        let root = dir(paths, Engine::Mariadb, series);
        let mut files = Vec::new();
        for name in MARIADB_SETUP {
            let file = root.join("share").join(format!("{name}.sql"));
            files.push(fs::read_to_string(&file).map_err(|e| err(format!("{}: {e}", file.display())))?);
        }
        let tmp = mariadb_tmp(paths, series);
        fs::create_dir_all(&d)?;
        fs::create_dir_all(&tmp)?;
        let mut cmd = Command::new(bin(paths, Engine::Mariadb, series, "mariadbd"));
        cmd.arg("--no-defaults")
            .arg(format!("--basedir={}", root.display()))
            .arg(format!("--datadir={}", d.display()))
            .arg(format!("--tmpdir={}", tmp.display()))
            // As mariadb-install-db passes them.
            .args(["--bootstrap", "--enforce-storage-engine=", "--max-allowed-packet=8M", "--net-buffer-length=16K"])
            .envs(library_path(paths, Engine::Mariadb, series));
        feed(&mut cmd, &mariadb_setup_sql(&files), "mariadbd --bootstrap")?;
    }
    let (cert, key) = mariadb_cert(paths, series);
    crate::ca::self_signed("Devid MariaDB", &cert, &key)
}

/// What `mariadbd --bootstrap` reads, one statement per line: `files` run in a new `mysql` database,
/// with a `root` that needs no password (the default signs it in through the socket only), and
/// without the lines that make a `root` for the computer's own name.
fn mariadb_setup_sql(files: &[String]) -> String {
    let mut sql = String::from("CREATE DATABASE mysql;\nUSE mysql;\nSET @auth_root_socket=NULL;\n");
    for line in files.iter().flat_map(|f| f.lines()).filter(|l| !l.contains("@current_hostname")) {
        sql.push_str(line);
        sql.push('\n');
    }
    sql
}

fn run(cmd: &mut Command, what: &str) -> io::Result<()> {
    crate::sys::no_console(cmd);
    let out = cmd.stdin(Stdio::null()).output().map_err(|e| err(format!("{what}: {e}")))?;
    if out.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let text = if text.is_empty() { String::from_utf8_lossy(&out.stdout).trim().to_string() } else { text };
    Err(err(failure(what, &out.status.to_string(), out.status.code(), &text)))
}

/// What `run` says when a program fails. On Windows a program whose DLLs are missing ends before it
/// can write anything, with the loader's STATUS_DLL_NOT_FOUND (0xC0000135).
fn failure(what: &str, status: &str, code: Option<i32>, text: &str) -> String {
    if text.is_empty() && code.map(|c| c as u32) == Some(0xC000_0135) {
        return format!(
            "{what} failed: a DLL it needs is missing (0xC0000135); the database needs the Visual C++ runtime"
        );
    }
    format!("{what} failed ({status}): {}", tail(text, 600))
}

/// The last `n` characters of `text`.
fn tail(text: &str, n: usize) -> &str {
    let start = text.char_indices().rev().nth(n.saturating_sub(1)).map_or(0, |(i, _)| i);
    &text[start..]
}

/// How the supervisor runs a server (D1's settings), on 127.0.0.1 only:
/// - MySQL without its X Protocol (DBngin's MySQL holds 33060 on every interface), binary log or
///   performance schema, which halves its idle memory;
/// - MariaDB the same way (it has no X Protocol), with a certificate and a folder for temporary files
///   of its own (K1);
/// - PostgreSQL with 32 MB of shared buffers and 50 connections;
/// - MongoDB with access control, a 0.25 GB cache, no diagnostic data, and on Linux its bundled
///   OpenSSL 3 (D-058);
/// - Valkey as `valkey::args` says (D-073).
pub fn spec(paths: &Paths, engine: Engine, series: &str, port: u16) -> Spec {
    let d = data(paths, engine, series);
    let sock = socket(paths, engine, port);
    let sockets = socket_fits(&sock);
    let run_dir = paths.run_dir();
    let log = log(paths, engine);
    let (args, pid_file, stop_signal): (Vec<OsString>, PathBuf, crate::sys::Signal) = match engine {
        Engine::Mysql => {
            let pid = run_dir.join("mysql.pid");
            let args = vec![
                "--no-defaults".into(),
                format!("--basedir={}", dir(paths, engine, series).display()).into(),
                format!("--datadir={}", d.display()).into(),
                format!("--port={port}").into(),
                "--bind-address=127.0.0.1".into(),
                format!("--socket={}", sock.display()).into(),
                "--mysqlx=OFF".into(),
                "--skip-log-bin".into(),
                "--performance-schema=OFF".into(),
                format!("--log-error={}", log.display()).into(),
                format!("--pid-file={}", pid.display()).into(),
            ];
            (args, pid, crate::sys::SIGTERM)
        }
        Engine::Mariadb => {
            let pid = run_dir.join("mariadb.pid");
            let (cert, key) = mariadb_cert(paths, series);
            let args = vec![
                "--no-defaults".into(),
                format!("--basedir={}", dir(paths, engine, series).display()).into(),
                format!("--datadir={}", d.display()).into(),
                format!("--tmpdir={}", mariadb_tmp(paths, series).display()).into(),
                format!("--port={port}").into(),
                "--bind-address=127.0.0.1".into(),
                format!("--socket={}", sock.display()).into(),
                "--skip-log-bin".into(),
                "--performance-schema=OFF".into(),
                format!("--ssl-cert={}", cert.display()).into(),
                format!("--ssl-key={}", key.display()).into(),
                format!("--log-error={}", log.display()).into(),
                format!("--pid-file={}", pid.display()).into(),
            ];
            (args, pid, crate::sys::SIGTERM)
        }
        Engine::Postgresql => {
            let socket_dir = if sockets { run_dir.display().to_string() } else { String::new() };
            let args = vec![
                "-D".into(),
                d.clone().into(),
                "-p".into(),
                port.to_string().into(),
                "-c".into(),
                "listen_addresses=127.0.0.1".into(),
                "-c".into(),
                format!("unix_socket_directories={socket_dir}").into(),
                "-c".into(),
                "shared_buffers=32MB".into(),
                "-c".into(),
                "max_connections=50".into(),
            ];
            // PostgreSQL's own pid file; its first line is the postmaster's pid.
            (args, d.join("postmaster.pid"), crate::sys::SIGINT)
        }
        Engine::Mongodb => {
            let pid = run_dir.join("mongod.pid");
            let mut args: Vec<OsString> = vec![
                "--dbpath".into(),
                d.clone().into(),
                "--port".into(),
                port.to_string().into(),
                "--bind_ip".into(),
                "127.0.0.1".into(),
            ];
            // mongod on Windows has no Unix socket and refuses both options ("unrecognised option").
            if sockets {
                args.extend(["--unixSocketPrefix".into(), run_dir.clone().into()]);
            } else if cfg!(unix) {
                args.push("--nounixsocket".into());
            }
            // On Windows mongod opens its --logpath without sharing it, so it could not open the
            // file the supervisor already writes its output to (`FileNotOpen`); there it logs to
            // its standard output, which the supervisor puts in the same file.
            if cfg!(unix) {
                args.extend(["--logpath".into(), log.clone().into(), "--logappend".into()]);
            }
            args.extend([
                "--auth".into(),
                "--wiredTigerCacheSizeGB".into(),
                "0.25".into(),
                "--setParameter".into(),
                "diagnosticDataCollectionEnabled=false".into(),
                "--pidfilepath".into(),
                pid.clone().into(),
            ]);
            (args, pid, crate::sys::SIGTERM)
        }
        // SIGTERM saves first. It takes about a second, since Valkey looks for it once a second (C1).
        Engine::Valkey => (
            valkey::args(paths, series, port, sockets.then_some(sock.as_path())),
            run_dir.join("valkey.pid"),
            crate::sys::SIGTERM,
        ),
    };
    Spec {
        program: bin(paths, engine, series, engine.server()),
        args,
        env: library_path(paths, engine, series),
        pid_file,
        // On Windows Valkey would write MSYS2's pid of itself, which is not Windows'.
        write_pid: engine == Engine::Valkey,
        comm: engine.comm(),
        stop_signal,
        // Windows has no signals (D-066): the server's own shutdown, as Devid's account.
        stop_command: Some(StopCommand::Database {
            home: paths.home.clone(),
            engine,
            series: series.to_string(),
            port,
        }),
        stop_timeout: STOP_TIMEOUT,
        log: Some(log),
        ready_port: Some(port),
        ready_redirect: None,
        // Its own socket shows that the server on the port is Devid's (D1: DBngin's MySQL could
        // hold a port), when the path fits.
        ready_file: sockets.then_some(sock),
        // PostgreSQL listens on both while it still starts up, and turns connections away.
        ready_in_pid_file: engine == Engine::Postgresql,
        ready_greeting: engine == Engine::Mariadb,
        ready_pong: engine == Engine::Valkey,
        cut_off_saves: (engine == Engine::Valkey).then_some(d),
        // PostgreSQL refuses an administrator's token on Windows; pg_ctl starts it with a
        // restricted one, and so does the supervisor (D-066).
        restricted: engine == Engine::Postgresql,
        console: engine != Engine::Mongodb,
    }
}

/// Make what a server needs besides its data before it starts, in `run/`, which may have been emptied
/// since the last start: MariaDB's folder for temporary files, and Valkey's memory limit. It also runs
/// while the server does, after any change in Devid.
pub fn prepare(paths: &Paths, engine: Engine, d: &config::Database) -> io::Result<()> {
    match engine {
        Engine::Mariadb => fs::create_dir_all(mariadb_tmp(paths, &d.series)),
        Engine::Valkey => valkey::write_settings(paths, d.memory.unwrap_or(valkey::MEMORY_MB)),
        _ => Ok(()),
    }
}

/// The port a first start takes: the engine's usual one when Devid does not use it and nothing
/// listens there, else the next free one (D-061). Next to DBngin's 3306 and 5432 that is 3307 and
/// 5433.
pub fn pick_port(engine: Engine, taken: &[u16], in_use: impl Fn(u16) -> bool) -> Option<u16> {
    let start = engine.usual_port();
    (start..start.saturating_add(100)).find(|p| !taken.contains(p) && !in_use(*p))
}

/// An account whose password Devid set (D-061), and the database it was made for.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "AccountToml")]
pub struct Account {
    pub password: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database: Option<String>,
}

/// How `accounts.toml` holds an account: a table, or D2's password alone (`root = "…"`).
#[derive(Deserialize)]
#[serde(untagged)]
enum AccountToml {
    Password(String),
    Table {
        #[serde(default)]
        password: String,
        #[serde(default)]
        database: Option<String>,
    },
}

impl From<AccountToml> for Account {
    fn from(entry: AccountToml) -> Self {
        match entry {
            AccountToml::Password(password) => Account { password, database: None },
            AccountToml::Table { password, database } => Account { password, database },
        }
    }
}

/// The passwords Devid set on one server, in `accounts.toml` (mode 0600).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Accounts {
    /// Devid's own account (`devid`), with every right: how Devid manages accounts and resets a
    /// lost password on MySQL and MongoDB.
    pub devid: String,
    /// Accounts whose password Devid set, by name.
    pub users: BTreeMap<String, Account>,
}

pub fn read_accounts(paths: &Paths, engine: Engine, series: &str) -> Option<Accounts> {
    toml::from_str(&fs::read_to_string(accounts_file(paths, engine, series)).ok()?).ok()
}

fn write_accounts(path: &Path, accounts: &Accounts) -> io::Result<()> {
    let text = format!(
        "# Devid (D-061): the passwords Devid set on this server. Only you can read this file.\n{}",
        toml::to_string_pretty(accounts).expect("accounts serialize")
    );
    let tmp = path.with_extension("toml.tmp");
    let _ = fs::remove_file(&tmp);
    let mut file = crate::sys::owner_only(fs::OpenOptions::new().write(true).create_new(true)).open(&tmp)?;
    file.write_all(text.as_bytes())?;
    drop(file);
    fs::rename(tmp, path)
}

/// A random password: 24 letters and digits, nothing that needs quoting in `.env`.
pub fn password() -> String {
    use ring::rand::{SecureRandom, SystemRandom};
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let rng = SystemRandom::new();
    let mut out = String::new();
    let mut byte = [0u8; 1];
    while out.len() < 24 {
        rng.fill(&mut byte).expect("the system's random source works");
        // 248 = 4 × 62: higher bytes are skipped, so every character is as likely.
        if byte[0] < 248 {
            out.push(CHARS[(byte[0] % 62) as usize] as char);
        }
    }
    out
}

/// Each engine's main account: `root`, or PostgreSQL's `postgres`. Valkey has none (`has_accounts`).
pub fn main_account(engine: Engine) -> &'static str {
    match engine {
        Engine::Postgresql => "postgres",
        _ => "root",
    }
}

/// Account and database names Devid makes: lowercase letters, digits and `_`, starting with a
/// letter or `_`, at most 32 characters (MySQL's limit for account names). They need no quoting in
/// SQL, in MongoDB or in `.env`, and PostgreSQL keeps them as typed.
pub fn check_name(what: &str, name: &str) -> Result<(), String> {
    let ok = !name.is_empty()
        && name.len() <= 32
        && name.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    match ok {
        true => Ok(()),
        false => Err(format!(
            "{what} {name:?}: use lowercase letters, digits and _, starting with a letter or _ (at most 32)"
        )),
    }
}

/// A password the user picks: 8 to 64 letters, digits and `-_.~!@#%^*+=`, nothing that needs
/// quoting in `.env` or SQL.
pub fn check_password(password: &str) -> Result<(), String> {
    let ok = (8..=64).contains(&password.len())
        && password.chars().all(|c| c.is_ascii_alphanumeric() || "-_.~!@#%^*+=".contains(c));
    match ok {
        true => Ok(()),
        false => Err("a password needs 8 to 64 letters, digits and -_.~!@#%^*+= (nothing to quote)".into()),
    }
}

/// Devid's own way into a server it just started for the first time (D-061): MySQL and MariaDB get the
/// account `devid`, MongoDB the administrator `devid` (through MongoDB's localhost exception, D1) and the
/// main account `root`, all with generated passwords kept in `accounts.toml`. PostgreSQL needs
/// none: its socket and `postgres` from this computer are trusted. Valkey has no accounts. Does nothing
/// once done.
pub fn bootstrap(paths: &Paths, engine: Engine, series: &str, port: u16) -> io::Result<()> {
    let file = accounts_file(paths, engine, series);
    if matches!(engine, Engine::Postgresql | Engine::Valkey) || file.exists() {
        return Ok(());
    }
    let mut accounts = Accounts { devid: password(), users: BTreeMap::new() };
    match engine {
        Engine::Mysql | Engine::Mariadb => {
            let (client, _) = engine.mysql_tools();
            let mut cmd = Command::new(bin(paths, engine, series, client));
            cmd.args(["--no-defaults", "-uroot", "--batch"]);
            cmd.args(mysql_target(paths, engine, port));
            feed(
                &mut cmd,
                &format!(
                    "CREATE USER IF NOT EXISTS 'devid'@'localhost' IDENTIFIED BY '{}';\n\
                     GRANT ALL ON *.* TO 'devid'@'localhost' WITH GRANT OPTION;\n",
                    accounts.devid
                ),
                client,
            )?;
        }
        Engine::Mongodb => {
            let root = password();
            mongo_script(
                paths,
                port,
                &format!(
                    "db.getSiblingDB('admin').createUser({{user: 'devid', pwd: '{0}', roles: ['root']}});\n\
                     db.getSiblingDB('admin').auth('devid', '{0}');\n\
                     db.getSiblingDB('admin').createUser({{user: 'root', pwd: '{1}', roles: ['root']}});\n",
                    accounts.devid, root
                ),
            )?;
            accounts.users.insert("root".into(), Account { password: root, database: Some("admin".into()) });
        }
        Engine::Postgresql | Engine::Valkey => unreachable!(),
    }
    write_accounts(&file, &accounts)
}

/// How a client of MySQL or MariaDB reaches Devid's server: the socket when it fits and is there, else
/// 127.0.0.1 and the port. The host is always given, so a `host` in the user's option files cannot
/// send the client elsewhere.
pub fn mysql_target(paths: &Paths, engine: Engine, port: u16) -> Vec<String> {
    let sock = socket(paths, engine, port);
    match socket_fits(&sock) && sock.exists() {
        true => vec!["--host=localhost".into(), format!("--socket={}", sock.display())],
        false => vec!["--host=127.0.0.1".into(), format!("--port={port}")],
    }
}

/// Where a PostgreSQL client finds Devid's server (`-h`, `PGHOST`): the folder of its socket when
/// the socket fits and is there, else 127.0.0.1.
pub fn pg_host(paths: &Paths, port: u16) -> String {
    let sock = socket(paths, Engine::Postgresql, port);
    match socket_fits(&sock) && sock.exists() {
        true => paths.run_dir().display().to_string(),
        false => "127.0.0.1".into(),
    }
}

/// A file in `run` for one client run: `<stem>-<pid>-<n>.<ext>`, so that two at once, such as a
/// stop and a request, never share one.
fn run_file(paths: &Paths, stem: &str, ext: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    paths.run_dir().join(format!("{stem}-{}-{n}.{ext}", std::process::id()))
}

/// Deletes the `run_file`s an earlier daemon left when it ended during a client run, as at a shutdown
/// of Windows: they hold Devid's own passwords. For the daemon's start, once it has the socket.
pub fn remove_run_files(paths: &Paths) {
    for entry in fs::read_dir(paths.run_dir()).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let ours = |stem: &str, ext: &str| {
            let n = name.strip_prefix(stem).and_then(|n| n.strip_suffix(ext));
            n.is_some_and(|n| n.split('-').count() == 2 && n.chars().all(|c| c.is_ascii_digit() || c == '-'))
        };
        if ours("mongosh-", ".js") || ours("mysql-devid-", ".cnf") {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Run a mongosh script against the server on `port` and return what it printed; the script,
/// credentials included, goes in through a file only the user can read rather than the command line.
fn mongo_script(paths: &Paths, port: u16, js: &str) -> io::Result<String> {
    let script = run_file(paths, "mongosh", "js");
    let _ = fs::remove_file(&script);
    let mut file = crate::sys::owner_only(fs::OpenOptions::new().write(true).create_new(true)).open(&script)?;
    file.write_all(js.as_bytes())?;
    drop(file);
    let mut cmd = Command::new(mongosh(paths));
    cmd.args(["--quiet", "--norc", &format!("mongodb://127.0.0.1:{port}/admin"), "--file"]).arg(&script);
    let result = feed(&mut cmd, "", "mongosh");
    let _ = fs::remove_file(&script);
    result
}

/// Run `cmd` with `input` on stdin; what it printed, or why it failed.
fn feed(cmd: &mut Command, input: &str, what: &str) -> io::Result<String> {
    crate::sys::no_console(cmd);
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| err(format!("{what}: {e}")))?;
    // A program that gives up before it has read everything says why itself.
    let written = child.stdin.take().expect("stdin is piped").write_all(input.as_bytes());
    let out = child.wait_with_output()?;
    if out.status.success() {
        written?;
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let text = String::from_utf8_lossy(&out.stderr);
    let text = if text.trim().is_empty() { String::from_utf8_lossy(&out.stdout) } else { text };
    Err(err(failure(what, &out.status.to_string(), out.status.code(), text.trim())))
}

/// Devid's own way into a running server (D-061), for accounts and databases.
pub struct Admin<'a> {
    paths: &'a Paths,
    engine: Engine,
    series: &'a str,
    port: u16,
}

impl<'a> Admin<'a> {
    pub fn new(paths: &'a Paths, engine: Engine, series: &'a str, port: u16) -> Self {
        Self { paths, engine, series, port }
    }

    fn accounts(&self) -> io::Result<Accounts> {
        match self.engine {
            Engine::Valkey => Err(err(valkey::NO_ACCOUNTS)),
            Engine::Postgresql => Ok(read_accounts(self.paths, self.engine, self.series).unwrap_or_default()),
            _ => read_accounts(self.paths, self.engine, self.series).filter(|a| !a.devid.is_empty()).ok_or_else(|| {
                err(format!(
                    "Devid's own account on {} is missing; `devid db start {}` sets it up",
                    self.engine.label(),
                    self.engine.name()
                ))
            }),
        }
    }

    fn save(&self, accounts: &Accounts) -> io::Result<()> {
        write_accounts(&accounts_file(self.paths, self.engine, self.series), accounts)
    }

    /// SQL as Devid's own account on MySQL or MariaDB, or as `postgres` through PostgreSQL's socket (or from
    /// 127.0.0.1, which is trusted for it), in `database`; what it printed.
    fn sql(&self, database: &str, sql: &str) -> io::Result<String> {
        match self.engine {
            Engine::Mysql | Engine::Mariadb => self.mysql(self.engine.mysql_tools().0, &["--batch", "-N"], sql),
            Engine::Postgresql => {
                let host = pg_host(self.paths, self.port);
                let mut cmd = Command::new(bin(self.paths, Engine::Postgresql, self.series, "psql"));
                cmd.args(["-X", "-q", "-A", "-t", "-w", "-v", "ON_ERROR_STOP=1", "-h", &host])
                    .args(["-p", &self.port.to_string(), "-U", "postgres", "-d", database, "-f", "-"])
                    .env_remove("PGPASSWORD");
                feed(&mut cmd, sql, "psql")
            }
            Engine::Mongodb | Engine::Valkey => unreachable!("neither takes SQL"),
        }
    }

    /// A `program` of MySQL or MariaDB (mysql, mariadb-admin) as Devid's own account, with `args` after
    /// where to reach the server, and `input`; what it printed. The password goes in through an option file
    /// only the user can read, never the command line.
    fn mysql(&self, program: &str, args: &[&str], input: &str) -> io::Result<String> {
        let password = self.accounts()?.devid;
        let cnf = run_file(self.paths, "mysql-devid", "cnf");
        let _ = fs::remove_file(&cnf);
        let mut file = crate::sys::owner_only(fs::OpenOptions::new().write(true).create_new(true)).open(&cnf)?;
        let written = write!(file, "[client]\nuser=devid\npassword={password}\n");
        drop(file);
        let out = written.and_then(|()| {
            let mut cmd = Command::new(bin(self.paths, self.engine, self.series, program));
            cmd.arg(format!("--defaults-file={}", cnf.display()))
                .args(mysql_target(self.paths, self.engine, self.port))
                .args(args);
            feed(&mut cmd, input, program)
        });
        let _ = fs::remove_file(&cnf);
        out
    }

    /// Ask the server started as `pid` to stop cleanly without starting a process, which may fail
    /// while Windows ends the session (on the VM, 2026-12-18): MySQL's event `mysqld<pid>_shutdown`
    /// (the pid is its monitor's, the process Devid starts), MariaDB's `MySQLShutdown<pid>` (K1), and
    /// PostgreSQL's signal pipe, which gets SIGINT (2), a fast shutdown, as `pg_ctl stop -m fast` sends
    /// it. MongoDB and Valkey have neither.
    pub fn signal_shutdown(engine: Engine, pid: u32) -> io::Result<()> {
        match engine {
            Engine::Mysql => crate::sys::set_named_event(&format!("mysqld{pid}_shutdown")),
            Engine::Mariadb => crate::sys::set_named_event(&format!("MySQLShutdown{pid}")),
            Engine::Postgresql => crate::sys::call_pipe(&format!(r"\\.\pipe\pgsignal_{pid}"), 2),
            Engine::Mongodb => Err(io::Error::new(io::ErrorKind::Unsupported, "MongoDB stops through mongosh")),
            Engine::Valkey => Err(io::Error::new(io::ErrorKind::Unsupported, "Valkey stops through its port")),
        }
    }

    /// Ask the server to stop cleanly, where no signal can (Windows, D-066): `mysqladmin shutdown` or
    /// `mariadb-admin shutdown` as Devid's account, `pg_ctl stop` in fast mode, Valkey's `SHUTDOWN`, sent
    /// from here so that it also works at a sign-out, or MongoDB's `shutdown` command as its
    /// administrator. Before Devid's account exists, `root` has no password and MongoDB's
    /// localhost exception lets this computer in. MongoDB closes the connection as it stops, so
    /// mongosh may report a failure that is none.
    pub fn shutdown(&self) -> io::Result<()> {
        let devid = read_accounts(self.paths, self.engine, self.series).map(|a| a.devid).filter(|d| !d.is_empty());
        let (_, admin) = self.engine.mysql_tools();
        match (self.engine, devid) {
            (Engine::Mysql | Engine::Mariadb, Some(_)) => self.mysql(admin, &["shutdown"], "").map(drop),
            (Engine::Mysql | Engine::Mariadb, None) => {
                let mut cmd = Command::new(bin(self.paths, self.engine, self.series, admin));
                cmd.args(["--no-defaults", "-uroot"])
                    .args(mysql_target(self.paths, self.engine, self.port))
                    .arg("shutdown");
                feed(&mut cmd, "", admin).map(drop)
            }
            (Engine::Postgresql, _) => {
                let mut cmd = Command::new(bin(self.paths, Engine::Postgresql, self.series, "pg_ctl"));
                cmd.args(["stop", "-D"]).arg(data(self.paths, self.engine, self.series)).args(["-m", "fast", "-W"]);
                feed(&mut cmd, "", "pg_ctl").map(drop)
            }
            (Engine::Valkey, _) => {
                valkey::shutdown(self.port, &bin(self.paths, self.engine, self.series, self.engine.server()))
            }
            (Engine::Mongodb, devid) => {
                let auth = devid
                    .map_or_else(String::new, |d| format!("db.getSiblingDB('admin').auth('devid', {});\n", quote(&d)));
                let js = format!("{auth}db.getSiblingDB('admin').shutdownServer();\n");
                mongo_script(self.paths, self.port, &js).map(drop)
            }
        }
    }

    /// A mongosh script as Devid's administrator.
    fn js(&self, js: &str) -> io::Result<String> {
        let devid = self.accounts()?.devid;
        mongo_script(
            self.paths,
            self.port,
            &format!("db.getSiblingDB('admin').auth('devid', {});\n{js}", quote(&devid)),
        )
    }

    /// The accounts on the server that people sign in with, Devid's own left out.
    pub fn users(&self) -> io::Result<Vec<String>> {
        let out = match self.engine {
            Engine::Mysql => self.sql(
                "",
                "SELECT User FROM mysql.user WHERE User NOT IN ('devid', '') AND User NOT LIKE 'mysql.%' ORDER BY User;",
            )?,
            // MariaDB's roles are in the same table.
            Engine::Mariadb => self.sql(
                "",
                "SELECT User FROM mysql.user WHERE User NOT IN ('devid', 'mariadb.sys', '') AND is_role = 'N' ORDER BY User;",
            )?,
            Engine::Postgresql => self.sql("postgres", "SELECT rolname FROM pg_roles WHERE rolcanlogin ORDER BY 1;")?,
            Engine::Mongodb => self.js(
                "db.getSiblingDB('admin').system.users.find({user: {$ne: 'devid'}}, {user: 1}).toArray()\
                 .forEach(u => print(u.user));",
            )?,
            Engine::Valkey => return Err(err(valkey::NO_ACCOUNTS)),
        };
        let mut users: Vec<String> = out.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
        users.sort();
        users.dedup();
        Ok(users)
    }

    /// Make an account with `password`, and by default a database of its own with every right on
    /// it (on MongoDB it lives in that database, and reads and writes it). With `create_databases`
    /// it may also make databases (D-065, see `allow_create`); MongoDB accounts may not.
    pub fn add_user(
        &self,
        name: &str,
        database: Option<&str>,
        password: &str,
        create_databases: bool,
    ) -> io::Result<()> {
        if create_databases && self.engine == Engine::Mongodb {
            return Err(err(NO_MONGO_CREATE));
        }
        let mut accounts = self.accounts()?;
        match self.engine {
            Engine::Mysql | Engine::Mariadb => {
                let mut sql = format!("CREATE USER '{name}'@'%' IDENTIFIED BY '{password}';\n");
                if let Some(db) = database {
                    sql =
                        format!("CREATE DATABASE IF NOT EXISTS `{db}`;\n{sql}GRANT ALL ON `{db}`.* TO '{name}'@'%';\n");
                }
                if create_databases {
                    sql.push_str(&format!("GRANT ALL ON `{}`.* TO '{name}'@'%';\n", mysql_prefix(name)));
                }
                self.sql("", &sql)?;
            }
            Engine::Postgresql => {
                let createdb = if create_databases { " CREATEDB" } else { "" };
                self.sql("postgres", &format!("CREATE ROLE {name} LOGIN{createdb} PASSWORD '{password}';\n"))?;
                if let Some(db) = database {
                    let owned = self.pg_own_database(name, db);
                    if owned.is_err() {
                        let _ = self.sql("postgres", &format!("DROP ROLE {name};\n"));
                    }
                    owned?;
                }
            }
            Engine::Mongodb => {
                let db = database.unwrap_or(name);
                self.js(&format!(
                    "db.getSiblingDB({0}).createUser({{user: {1}, pwd: {2}, roles: [{{role: 'readWrite', db: {0}}}, {{role: 'dbAdmin', db: {0}}}]}});",
                    quote(db),
                    quote(name),
                    quote(password)
                ))?;
            }
            Engine::Valkey => return Err(err(valkey::NO_ACCOUNTS)),
        }
        let database = match self.engine {
            Engine::Mongodb => Some(database.unwrap_or(name).to_string()),
            _ => database.map(String::from),
        };
        accounts.users.insert(name.into(), Account { password: password.into(), database });
        self.save(&accounts)
    }

    /// Give an account a new password; the main one included, except on PostgreSQL.
    pub fn set_password(&self, name: &str, password: &str) -> io::Result<()> {
        let mut accounts = self.accounts()?;
        match self.engine {
            Engine::Mysql | Engine::Mariadb => {
                let users: Vec<String> = self
                    .mysql_hosts(name)?
                    .iter()
                    .map(|host| format!("'{name}'@'{}' IDENTIFIED BY '{password}'", mysql_str(host)))
                    .collect();
                self.sql("", &format!("ALTER USER {};\n", users.join(", ")))?;
            }
            Engine::Postgresql => {
                self.sql("postgres", &format!("ALTER ROLE {name} PASSWORD '{password}';\n"))?;
            }
            Engine::Mongodb => {
                let db = self.mongo_db(&accounts, name)?;
                self.js(&format!(
                    "db.getSiblingDB({}).changeUserPassword({}, {});",
                    quote(&db),
                    quote(name),
                    quote(password)
                ))?;
            }
            Engine::Valkey => return Err(err(valkey::NO_ACCOUNTS)),
        }
        let entry = accounts.users.entry(name.into()).or_default();
        entry.password = password.into();
        if self.engine == Engine::Mongodb && entry.database.is_none() {
            entry.database = Some(self.mongo_db(&Accounts::default(), name)?);
        }
        self.save(&accounts)
    }

    /// Remove an account; its databases and their data stay (on PostgreSQL they pass to `postgres`).
    pub fn remove_user(&self, name: &str) -> io::Result<()> {
        let mut accounts = self.accounts()?;
        match self.engine {
            Engine::Mysql | Engine::Mariadb => {
                let users: Vec<String> =
                    self.mysql_hosts(name)?.iter().map(|host| format!("'{name}'@'{}'", mysql_str(host))).collect();
                self.sql("", &format!("DROP USER {};\n", users.join(", ")))?;
            }
            Engine::Postgresql => {
                // The role's tables and databases pass to postgres, database by database.
                let dbs = self.sql("postgres", "SELECT datname FROM pg_database WHERE datallowconn ORDER BY 1;")?;
                for db in dbs.lines().map(str::trim).filter(|l| !l.is_empty()) {
                    self.sql(db, &format!("REASSIGN OWNED BY {name} TO postgres;\nDROP OWNED BY {name};\n"))?;
                }
                self.sql("postgres", &format!("DROP ROLE {name};\n"))?;
            }
            Engine::Mongodb => {
                let db = self.mongo_db(&accounts, name)?;
                self.js(&format!("db.getSiblingDB({}).dropUser({});", quote(&db), quote(name)))?;
            }
            Engine::Valkey => return Err(err(valkey::NO_ACCOUNTS)),
        }
        accounts.users.remove(name);
        self.save(&accounts)
    }

    /// D-065: let an account make databases, or stop it, for an app with a database per tenant.
    /// - **MySQL:** every right on the databases whose names start with `<name>_`, so it can make
    ///   and drop its tenants' databases and still cannot touch anyone else's. A wildcard in a
    ///   database grant is deprecated since MySQL 8.2 and works while `partial_revokes` is off,
    ///   as it is by default.
    /// - **MariaDB:** the same grant. Its `REVOKE` has no `IF EXISTS` and fails when the grant is not
    ///   there, so only the hosts that have it lose it (K1).
    /// - **PostgreSQL:** `CREATEDB`; the account owns the databases it makes.
    /// - **MongoDB:** not offered.
    pub fn allow_create(&self, name: &str, on: bool) -> io::Result<()> {
        match self.engine {
            Engine::Mysql | Engine::Mariadb => {
                let prefix = mysql_prefix(name);
                let (hosts, revoke) = match (on, self.engine) {
                    (false, Engine::Mariadb) => (self.mariadb_grant_hosts(name)?, "REVOKE"),
                    _ => (self.mysql_hosts(name)?, "REVOKE IF EXISTS"),
                };
                let sql: String = hosts
                    .iter()
                    .map(|host| match on {
                        true => format!("GRANT ALL ON `{prefix}`.* TO '{name}'@'{}';\n", mysql_str(host)),
                        false => format!("{revoke} ALL ON `{prefix}`.* FROM '{name}'@'{}';\n", mysql_str(host)),
                    })
                    .collect();
                if sql.is_empty() {
                    return Ok(());
                }
                self.sql("", &sql).map(|_| ())
            }
            Engine::Postgresql => {
                let createdb = if on { "CREATEDB" } else { "NOCREATEDB" };
                self.sql("postgres", &format!("ALTER ROLE {name} {createdb};\n")).map(|_| ())
            }
            Engine::Mongodb => Err(err(NO_MONGO_CREATE)),
            Engine::Valkey => Err(err(valkey::NO_ACCOUNTS)),
        }
    }

    /// Whether an account may make databases the way `allow_create` lets it.
    pub fn can_create(&self, name: &str) -> io::Result<bool> {
        let out = match self.engine {
            Engine::Mysql | Engine::Mariadb => self.sql(
                "",
                &format!(
                    "SELECT COUNT(*) FROM mysql.db WHERE User = '{name}' AND Db = '{}' AND Create_priv = 'Y';\n",
                    mysql_str(&mysql_prefix(name))
                ),
            )?,
            Engine::Postgresql => {
                self.sql("postgres", &format!("SELECT 1 FROM pg_roles WHERE rolname = '{name}' AND rolcreatedb;\n"))?
            }
            Engine::Mongodb | Engine::Valkey => return Ok(false),
        };
        Ok(out.trim().parse::<u64>().is_ok_and(|n| n > 0))
    }

    /// A database without an account of its own; MongoDB makes one when an app first writes to it.
    pub fn create_database(&self, name: &str) -> io::Result<()> {
        match self.engine {
            Engine::Mysql | Engine::Mariadb => self.sql("", &format!("CREATE DATABASE `{name}`;\n")).map(|_| ()),
            Engine::Postgresql => self.sql("postgres", &format!("CREATE DATABASE {name};\n")).map(|_| ()),
            Engine::Mongodb => Ok(()),
            Engine::Valkey => Err(err(valkey::NO_DATABASES)),
        }
    }

    /// The hosts an account of MySQL or MariaDB has: `%` for the ones Devid makes, `localhost` for
    /// `root`, which MariaDB also has for `127.0.0.1` and `::1`.
    fn mysql_hosts(&self, name: &str) -> io::Result<Vec<String>> {
        // A MariaDB role is in the same table, without a host.
        let roles = if self.engine == Engine::Mariadb { " AND is_role = 'N'" } else { "" };
        let hosts = self.hosts(&format!("SELECT Host FROM mysql.user WHERE User = '{name}'{roles};\n"))?;
        match hosts.is_empty() {
            true => Err(err(format!("{} has no account {name:?}", self.engine.label()))),
            false => Ok(hosts),
        }
    }

    /// The hosts for which a MariaDB account has the grant of `allow_create`.
    fn mariadb_grant_hosts(&self, name: &str) -> io::Result<Vec<String>> {
        self.hosts(&format!(
            "SELECT Host FROM mysql.db WHERE User = '{name}' AND Db = '{}';\n",
            mysql_str(&mysql_prefix(name))
        ))
    }

    fn hosts(&self, sql: &str) -> io::Result<Vec<String>> {
        Ok(self.sql("", sql)?.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect())
    }

    /// Give a new PostgreSQL account its database: a new one, or `db` if it is there already.
    fn pg_own_database(&self, name: &str, db: &str) -> io::Result<()> {
        let there = self.sql("postgres", &format!("SELECT 1 FROM pg_database WHERE datname = '{db}';\n"))?;
        // CREATE DATABASE cannot run in a transaction, so on its own.
        let sql = match there.trim().is_empty() {
            true => format!("CREATE DATABASE {db} OWNER {name};\n"),
            false => format!("ALTER DATABASE {db} OWNER TO {name};\n"),
        };
        self.sql("postgres", &sql).map(|_| ())
    }

    /// The database a MongoDB account lives in: from accounts.toml, else asked of the server.
    fn mongo_db(&self, accounts: &Accounts, name: &str) -> io::Result<String> {
        if let Some(db) = accounts.users.get(name).and_then(|a| a.database.clone()) {
            return Ok(db);
        }
        let out = self.js(&format!(
            "const u = db.getSiblingDB('admin').system.users.findOne({{user: {}}}); if (u) print(u.db);",
            quote(name)
        ))?;
        out.lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .map(String::from)
            .ok_or_else(|| err(format!("MongoDB has no account {name:?}")))
    }
}

const NO_MONGO_CREATE: &str =
    "MongoDB accounts cannot be given that: the packages that make a database per tenant use MySQL or PostgreSQL";

/// D-065: the databases an account of MySQL or MariaDB may make, as a grant's database pattern: `<name>_` and
/// anything after it. `_` is a wildcard in such patterns, so the name's own are escaped.
pub fn mysql_prefix(name: &str) -> String {
    format!("{}\\_%", name.replace('_', "\\_"))
}

/// A MySQL string's inside, for a host name read back from `mysql.user`.
fn mysql_str(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\'', "''")
}

/// A JavaScript string literal for mongosh.
fn quote(text: &str) -> String {
    serde_json::to_string(text).expect("a string serializes")
}

/// The `.env` lines a Laravel app needs for an account (D-061). On MongoDB, `DB_URI` carries the
/// account and the database it lives in (laravel-mongodb reads it). Valkey's are `valkey::env_lines`.
pub fn env_lines(engine: Engine, port: u16, user: &str, password: &str, database: Option<&str>) -> Vec<String> {
    match engine {
        Engine::Mongodb => {
            let db = database.unwrap_or("admin");
            // A password of the user's own may hold `@` or `%`, which a URI must escape.
            let password = uri_escape(password);
            vec![
                "DB_CONNECTION=mongodb".into(),
                format!("DB_URI=mongodb://{user}:{password}@127.0.0.1:{port}/{db}?authSource={db}"),
                format!("DB_DATABASE={db}"),
            ]
        }
        _ => {
            let mut lines = vec![
                format!("DB_CONNECTION={}", if engine == Engine::Postgresql { "pgsql" } else { engine.name() }),
                "DB_HOST=127.0.0.1".into(),
                format!("DB_PORT={port}"),
            ];
            // An account without a database of its own (the main one) leaves DB_DATABASE as the app
            // has it: an empty value would mean no database, while Laravel's default (`laravel`) is
            // one `artisan migrate` offers to create.
            if let Some(db) = database {
                lines.push(format!("DB_DATABASE={db}"));
            }
            lines.push(format!("DB_USERNAME={user}"));
            lines.push(format!("DB_PASSWORD={password}"));
            lines
        }
    }
}

/// Percent-escape everything in `text` but RFC 3986's unreserved characters.
fn uri_escape(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The clients Devid puts in `~/.devid/bin` once an engine is installed (D-053), each set to reach
/// Devid's own server unless told otherwise.
pub const CLIENTS: [&str; 9] =
    ["mysql", "mysqldump", "mariadb", "mariadb-dump", "psql", "pg_dump", "pg_restore", "mongosh", "valkey-cli"];

pub fn clients(engine: Engine) -> &'static [&'static str] {
    match engine {
        Engine::Mysql => &CLIENTS[0..2],
        Engine::Mariadb => &CLIENTS[2..4],
        Engine::Postgresql => &CLIENTS[4..7],
        Engine::Mongodb => &CLIENTS[7..8],
        // Never `redis-cli`, so nobody's own command changes its server (D-073).
        Engine::Valkey => &CLIENTS[8..],
    }
}

pub fn client_engine(name: &str) -> Option<Engine> {
    ENGINES.into_iter().find(|e| clients(*e).contains(&name))
}

/// The program behind a client: the series' own, or mongosh's folder.
pub fn client_bin(paths: &Paths, engine: Engine, series: &str, name: &str) -> PathBuf {
    match name {
        "mongosh" => mongosh(paths),
        _ => bin(paths, engine, series, name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_dll_is_named() {
        let code = Some(0xC000_0135_u32 as i32);
        let msg = failure("initdb", "exit code: 0xc0000135", code, "");
        assert!(msg.contains("a DLL it needs is missing") && msg.contains("Visual C++ runtime"), "{msg}");
        let msg = failure("initdb", "exit code: 0xc0000135", code, "initdb: error");
        assert!(msg.ends_with("initdb: error"), "{msg}");
        assert_eq!(failure("initdb", "exit status: 1", Some(1), "boom"), "initdb failed (exit status: 1): boom");
    }

    fn paths(home: &str) -> Paths {
        Paths { home: PathBuf::from(home) }
    }

    fn args(spec: &Spec) -> Vec<String> {
        spec.args.iter().map(|a| a.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn engines_parse_and_have_their_usual_ports() {
        assert_eq!(Engine::parse("MySQL"), Some(Engine::Mysql));
        assert_eq!(Engine::parse("MariaDB"), Some(Engine::Mariadb));
        assert_eq!(Engine::parse("postgres"), Some(Engine::Postgresql));
        assert_eq!(Engine::parse("pg"), Some(Engine::Postgresql));
        assert_eq!(Engine::parse("mongo"), Some(Engine::Mongodb));
        assert_eq!((Engine::parse("valkey"), Engine::parse("Redis")), (Some(Engine::Valkey), Some(Engine::Valkey)));
        assert_eq!(Engine::parse("memcached"), None);
        let ports: Vec<u16> = ENGINES.iter().map(|e| e.usual_port()).collect();
        assert_eq!(ports, [3306, 3306, 5432, 27017, 6379]);
    }

    /// D1's settings, and the paths: binaries in db/, data in data/, logs in log/. Paths are compared
    /// with `/`, which Windows joins with `\`. Windows has no sockets (D-066).
    #[test]
    fn each_server_runs_with_d1s_settings_on_127_0_0_1() {
        let p = paths("/h/.devid");
        let slash = |path: &Path| path.to_string_lossy().replace('\\', "/");
        let mysql = spec(&p, Engine::Mysql, "8.4", 3307);
        assert_eq!(slash(&mysql.program), format!("/h/.devid/db/mysql-8.4/bin/{}", exe("mysqld")));
        let a: Vec<String> = args(&mysql).iter().map(|x| x.replace('\\', "/")).collect();
        for flag in [
            "--port=3307",
            "--bind-address=127.0.0.1",
            "--mysqlx=OFF",
            "--skip-log-bin",
            "--performance-schema=OFF",
            "--datadir=/h/.devid/data/mysql-8.4",
            "--socket=/h/.devid/run/mysql.sock",
        ] {
            assert!(a.iter().any(|x| x == flag), "{flag} in {a:?}");
        }
        assert_eq!(a[0], "--no-defaults", "MySQL reads no my.cnf of the system's");
        assert_eq!(
            (mysql.stop_signal, mysql.ready_port, mysql.stop_timeout),
            (crate::sys::SIGTERM, Some(3307), STOP_TIMEOUT)
        );
        assert_eq!(mysql.log.as_deref().map(slash).as_deref(), Some("/h/.devid/log/mysql.log"));
        assert_eq!(mysql.ready_file.is_some(), cfg!(unix), "its socket shows it is Devid's, where there is one");

        // MariaDB: the same, without MySQL's X Protocol, and with a certificate and a folder for
        // temporary files of its own (D-071).
        let maria = spec(&p, Engine::Mariadb, "11.8", 3308);
        assert_eq!(slash(&maria.program), format!("/h/.devid/db/mariadb-11.8/bin/{}", exe("mariadbd")));
        let a: Vec<String> = args(&maria).iter().map(|x| x.replace('\\', "/")).collect();
        for flag in [
            "--port=3308",
            "--bind-address=127.0.0.1",
            "--skip-log-bin",
            "--performance-schema=OFF",
            "--datadir=/h/.devid/data/mariadb-11.8",
            "--socket=/h/.devid/run/mariadb.sock",
            "--tmpdir=/h/.devid/run/mariadb-11.8-tmp",
            "--ssl-cert=/h/.devid/data/mariadb-11.8/devid-cert.pem",
            "--ssl-key=/h/.devid/data/mariadb-11.8/devid-key.pem",
        ] {
            assert!(a.iter().any(|x| x == flag), "{flag} in {a:?}");
        }
        assert_eq!(a[0], "--no-defaults");
        assert!(!a.iter().any(|x| x.starts_with("--mysqlx")), "MariaDB refuses an option it does not know: {a:?}");
        assert_eq!((maria.stop_signal, maria.ready_port), (crate::sys::SIGTERM, Some(3308)));
        assert!(maria.ready_greeting && !mysql.ready_greeting, "only MariaDB is ready at its greeting");
        let libs = maria.env.iter().find(|(k, _)| k == "LD_LIBRARY_PATH");
        assert_eq!(libs.is_some(), cfg!(target_os = "linux"), "only Linux needs the bundled libcrypt.so.1 (D-071)");

        let pg = spec(&p, Engine::Postgresql, "18", 5433);
        let a = args(&pg).join(" ").replace('\\', "/");
        assert!(a.contains("-D /h/.devid/data/postgresql-18 -p 5433 -c listen_addresses=127.0.0.1"), "{a}");
        let sockets = if cfg!(unix) { "unix_socket_directories=/h/.devid/run" } else { "unix_socket_directories= " };
        assert!(a.contains(sockets) && a.contains("shared_buffers=32MB"), "{a}");
        assert_eq!(slash(&pg.pid_file), "/h/.devid/data/postgresql-18/postmaster.pid");
        assert_eq!(pg.stop_signal, crate::sys::SIGINT, "PostgreSQL's fast shutdown");
        let stop =
            StopCommand::Database { home: p.home.clone(), engine: Engine::Postgresql, series: "18".into(), port: 5433 };
        assert_eq!(pg.stop_command, Some(stop), "Windows: its own shutdown, by series and port (D-066)");
        assert!(pg.ready_in_pid_file && !mysql.ready_in_pid_file, "only PostgreSQL waits for its pid file");

        let mongo = spec(&p, Engine::Mongodb, "8.0", 27017);
        let a = args(&mongo).join(" ").replace('\\', "/");
        assert!(
            a.contains("--bind_ip 127.0.0.1") && a.contains("--auth") && a.contains("--wiredTigerCacheSizeGB 0.25")
        );
        assert!(a.contains("diagnosticDataCollectionEnabled=false"), "{a}");
        assert_eq!(a.contains("--unixSocketPrefix /h/.devid/run"), cfg!(unix), "{a}");
        assert!(!a.contains("--nounixsocket"), "Windows' mongod refuses it: {a}");
        assert_eq!(a.contains("--logpath"), cfg!(unix), "Windows: mongod logs to the supervisor's file: {a}");
        assert_eq!(slash(mongo.log.as_deref().expect("a log file")), "/h/.devid/log/mongodb.log");
        let libs = mongo.env.iter().find(|(k, _)| k == "LD_LIBRARY_PATH");
        assert_eq!(libs.is_some(), cfg!(target_os = "linux"), "only Linux needs the bundled OpenSSL 3 (D-058)");
    }

    /// The archive's SQL, one statement per line as `--bootstrap` reads it, without the lines that
    /// name this computer.
    #[test]
    fn mariadbs_setup_sql_makes_root_without_a_password() {
        let files =
            ["CREATE TABLE a;\n-- no newline at the end".to_string(), "SELECT 1 INTO @current_hostname;\nB;\n".into()];
        assert_eq!(
            mariadb_setup_sql(&files),
            "CREATE DATABASE mysql;\nUSE mysql;\nSET @auth_root_socket=NULL;\nCREATE TABLE a;\n-- no newline at the end\nB;\n"
        );
    }

    /// A first start that was cut off between the data and the certificate makes only the
    /// certificate the next time.
    #[test]
    fn mariadb_is_set_up_once_its_certificate_is_there() {
        let home = std::env::temp_dir().join(format!("devid-db-maria-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let p = Paths { home: home.clone() };
        let d = data(&p, Engine::Mariadb, "11.8");
        fs::create_dir_all(d.join("mysql")).unwrap();
        assert!(!initialized(&p, Engine::Mariadb, "11.8"));
        init(&p, Engine::Mariadb, "11.8").unwrap();
        assert!(initialized(&p, Engine::Mariadb, "11.8"));
        let (cert, key) = mariadb_cert(&p, "11.8");
        let made = fs::read_to_string(&key).unwrap();
        assert!(made.contains("PRIVATE KEY") && fs::read_to_string(cert).unwrap().contains("BEGIN CERTIFICATE"));
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&key).unwrap().permissions()) & 0o777, 0o600);
        init(&p, Engine::Mariadb, "11.8").unwrap();
        assert_eq!(fs::read_to_string(&key).unwrap(), made, "made once");
        prepare(&p, Engine::Mariadb, &config::Database { series: "11.8".into(), ..Default::default() }).unwrap();
        assert!(mariadb_tmp(&p, "11.8").is_dir());
        fs::remove_dir_all(&home).unwrap();
    }

    /// MySQL and MariaDB refuse a socket path over 103 bytes (D1); PostgreSQL and MongoDB run without
    /// one. Windows uses none, so nothing is refused there.
    #[test]
    fn a_long_home_turns_sockets_off_or_stops_mysql() {
        let long = format!("/{}", "x".repeat(100));
        let p = paths(&long);
        match cfg!(unix) {
            true => {
                assert!(check_socket(&p, Engine::Mysql, 3306).unwrap_err().contains("shorter DEVID_HOME"));
                assert!(check_socket(&p, Engine::Mariadb, 3306).unwrap_err().starts_with("MariaDB's socket path"));
            }
            false => assert!(check_socket(&p, Engine::Mysql, 3306).is_ok()),
        }
        assert!(check_socket(&p, Engine::Postgresql, 5432).is_ok());
        assert!(args(&spec(&p, Engine::Postgresql, "18", 5432)).contains(&"unix_socket_directories=".to_string()));
        let mongo = args(&spec(&p, Engine::Mongodb, "8.0", 27017));
        assert_eq!(mongo.contains(&"--nounixsocket".to_string()), cfg!(unix), "{mongo:?}");
        assert!(!mongo.contains(&"--unixSocketPrefix".to_string()), "{mongo:?}");
        assert!(check_socket(&paths("/Users/someone/.devid"), Engine::Mysql, 3306).is_ok());
    }

    #[test]
    fn the_port_is_the_usual_one_or_the_next_free() {
        let dbngin = |p: u16| p == 3306 || p == 5432;
        assert_eq!(pick_port(Engine::Mysql, &[], dbngin), Some(3307), "next to DBngin's MySQL");
        assert_eq!(pick_port(Engine::Postgresql, &[], dbngin), Some(5433));
        assert_eq!(pick_port(Engine::Mongodb, &[], dbngin), Some(27017));
        assert_eq!(pick_port(Engine::Mysql, &[3307], dbngin), Some(3308), "a port Devid uses is skipped");
        assert_eq!(pick_port(Engine::Mariadb, &[3306], |_| false), Some(3307), "next to Devid's own MySQL");
        assert_eq!(pick_port(Engine::Mysql, &[], |_| true), None);
    }

    #[test]
    fn passwords_are_24_letters_and_digits_and_differ() {
        let (a, b) = (password(), password());
        assert_eq!(a.len(), 24);
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric()), "{a}");
        assert_ne!(a, b);
    }

    #[test]
    fn installs_find_series_and_keep_the_data() {
        let home = std::env::temp_dir().join(format!("devid-db-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let p = Paths { home: home.clone() };
        let unpacked = |name: &str, bin: &str| {
            let d = home.join("downloads").join(name);
            fs::create_dir_all(d.join("bin")).unwrap();
            fs::write(d.join("bin").join(exe(bin)), "#!/bin/sh\n").unwrap();
            d
        };
        let err = install(&p, Engine::Mysql, "8.4", &unpacked("wrong", "postgres"), "8.4.13").unwrap_err();
        assert!(err.to_string().contains("not a MySQL build"), "{err}");
        install(&p, Engine::Mysql, "9.7", &unpacked("m97", "mysqld"), "9.7.4").unwrap();
        install(&p, Engine::Mysql, "8.4", &unpacked("m84", "mysqld"), "8.4.13").unwrap();
        assert_eq!(installed_series(&p, Engine::Mysql), ["8.4", "9.7"]);
        assert_eq!(version(&p, Engine::Mysql, "8.4").as_deref(), Some("8.4.13"));
        // A newer build of the series replaces the binaries, never the data.
        fs::create_dir_all(data(&p, Engine::Mysql, "8.4").join("mysql")).unwrap();
        install(&p, Engine::Mysql, "8.4", &unpacked("m84b", "mysqld"), "8.4.14").unwrap();
        assert_eq!(version(&p, Engine::Mysql, "8.4").as_deref(), Some("8.4.14"));
        assert!(initialized(&p, Engine::Mysql, "8.4"), "the data folder stayed");
        // MongoDB counts as installed only with mongosh, which Devid's accounts need.
        install(&p, Engine::Mongodb, "8.0", &unpacked("g80", "mongod"), "8.0.38").unwrap();
        assert!(!installed(&p, Engine::Mongodb, "8.0"));
        install_mongosh(&p, &unpacked("sh", "mongosh"), "2.14.3").unwrap();
        assert!(installed(&p, Engine::Mongodb, "8.0"));
        assert_eq!(mongosh_version(&p).as_deref(), Some("2.14.3"));
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn names_and_passwords_need_no_quoting() {
        for ok in ["shop", "_tmp", "app_2", "a2345678901234567890123456789012"] {
            assert!(check_name("account", ok).is_ok(), "{ok}");
        }
        for bad in ["", "Shop", "2shop", "my-app", "a b", "x'; DROP", "a23456789012345678901234567890123"] {
            assert!(check_name("account", bad).is_err(), "{bad}");
        }
        assert!(check_password("secret-1.2").is_ok());
        assert!(check_password(&password()).is_ok(), "Devid's own pass its own check");
        for bad in ["short", "has space1", "quote'1234", "back\\slash", "dollar$1234", &"x".repeat(65)] {
            assert!(check_password(bad).is_err(), "{bad}");
        }
    }

    /// The `.env` lines Laravel reads (DB_URI for laravel-mongodb).
    /// D2 kept the passwords alone; D3 adds the database, and reads D2's file as it is.
    #[test]
    fn accounts_from_d2_still_read() {
        let d2: Accounts = toml::from_str("devid = \"d\"\n[users]\nroot = \"r\"\n").unwrap();
        assert_eq!(d2.users["root"], Account { password: "r".into(), database: None });
        let mut now = d2.clone();
        now.users.insert("shop".into(), Account { password: "s".into(), database: Some("shop".into()) });
        let text = toml::to_string_pretty(&now).unwrap();
        assert!(text.contains("[users.shop]") && text.contains("database = \"shop\""), "{text}");
        assert_eq!(toml::from_str::<Accounts>(&text).unwrap(), now);
    }

    #[test]
    fn a_tenant_prefix_matches_only_the_accounts_own_names() {
        // D-065: `_` is a wildcard in a grant's database pattern, so `my_app`'s own are escaped and
        // the grant covers `my_app_t1`, not `myXapp_t1`.
        assert_eq!(mysql_prefix("shop"), r"shop\_%");
        assert_eq!(mysql_prefix("my_app"), r"my\_app\_%");
        assert_eq!(mysql_str(&mysql_prefix("my_app")), r"my\\_app\\_%", "as a string, as mysql.db stores it");
    }

    #[test]
    fn env_lines_for_laravel() {
        assert_eq!(
            env_lines(Engine::Mysql, 3307, "shop", "pw", Some("shop")),
            [
                "DB_CONNECTION=mysql",
                "DB_HOST=127.0.0.1",
                "DB_PORT=3307",
                "DB_DATABASE=shop",
                "DB_USERNAME=shop",
                "DB_PASSWORD=pw"
            ]
        );
        assert_eq!(env_lines(Engine::Mariadb, 3308, "shop", "pw", None)[0], "DB_CONNECTION=mariadb");
        assert_eq!(
            env_lines(Engine::Postgresql, 5433, "postgres", "", None),
            ["DB_CONNECTION=pgsql", "DB_HOST=127.0.0.1", "DB_PORT=5433", "DB_USERNAME=postgres", "DB_PASSWORD="]
        );
        assert_eq!(
            env_lines(Engine::Mongodb, 27017, "shop", "pw", Some("shop"))[1],
            "DB_URI=mongodb://shop:pw@127.0.0.1:27017/shop?authSource=shop"
        );
        // No URI with credentials in the source, which secret scanners flag.
        let uri = &env_lines(Engine::Mongodb, 27017, "shop", "a@b%c!d", Some("shop"))[1];
        assert!(uri.contains(":a%40b%25c%21d@127.0.0.1"), "a password of the user's own is escaped: {uri}");
        assert_eq!(main_account(Engine::Postgresql), "postgres");
        assert_eq!(main_account(Engine::Mongodb), "root");
    }

    #[test]
    fn each_engine_brings_its_clients() {
        assert_eq!(clients(Engine::Mysql), ["mysql", "mysqldump"]);
        assert_eq!(clients(Engine::Mariadb), ["mariadb", "mariadb-dump"]);
        assert_eq!(clients(Engine::Postgresql), ["psql", "pg_dump", "pg_restore"]);
        assert_eq!(clients(Engine::Mongodb), ["mongosh"]);
        assert_eq!(clients(Engine::Valkey), ["valkey-cli"]);
        assert_eq!(client_engine("redis-cli"), None, "nobody's own command changes its server");
        assert_eq!(client_engine("mongosh"), Some(Engine::Mongodb));
        assert_eq!(client_engine("mysqldump"), Some(Engine::Mysql), "MariaDB never takes MySQL's names");
        assert_eq!(client_engine("php"), None);
        let p = paths("/h/.devid");
        // `mongosh.exe` on Windows, which joins with `\`.
        let slash = |path: PathBuf| path.to_string_lossy().replace('\\', "/");
        assert_eq!(
            slash(client_bin(&p, Engine::Mongodb, "8.0", "mongosh")),
            format!("/h/.devid/db/mongosh/bin/{}", exe("mongosh"))
        );
        assert_eq!(
            slash(client_bin(&p, Engine::Postgresql, "18", "psql")),
            format!("/h/.devid/db/postgresql-18/bin/{}", exe("psql"))
        );
    }

    #[test]
    fn the_start_removes_client_files_of_an_earlier_daemon() {
        let home = std::env::temp_dir().join(format!("devid-db-run-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let p = Paths { home: home.clone() };
        fs::create_dir_all(p.run_dir()).unwrap();
        let left = [run_file(&p, "mongosh", "js"), run_file(&p, "mysql-devid", "cnf")];
        let kept = ["devid.sock", "mysql.pid", "mongosh-notes.js", "mysql-devid-1.cnf"].map(|n| p.run_dir().join(n));
        for file in left.iter().chain(&kept) {
            fs::write(file, "x").unwrap();
        }
        remove_run_files(&p);
        assert!(left.iter().all(|f| !f.exists()) && kept.iter().all(|f| f.exists()));
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn accounts_are_written_for_the_user_only() {
        let home = std::env::temp_dir().join(format!("devid-db-accounts-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let p = Paths { home: home.clone() };
        fs::create_dir_all(data(&p, Engine::Mongodb, "8.0")).unwrap();
        let file = accounts_file(&p, Engine::Mongodb, "8.0");
        let root = Account { password: "b".into(), database: Some("admin".into()) };
        let accounts = Accounts { devid: "a".into(), users: BTreeMap::from([("root".into(), root)]) };
        write_accounts(&file, &accounts).unwrap();
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&file).unwrap().permissions()) & 0o777, 0o600);
        assert_eq!(read_accounts(&p, Engine::Mongodb, "8.0"), Some(accounts));
        assert!(fs::read_to_string(&file).unwrap().starts_with("# Devid (D-061)"));
        fs::remove_dir_all(&home).unwrap();
    }
}
