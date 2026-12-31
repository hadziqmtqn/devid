//! Devid's Valkey (D-073, Phase 22): what it needs besides `db`, which runs it like the other
//! databases. A small client for its protocol, its memory limit, its health, why it did not start,
//! and the `.env` lines. The settings are C1's (docs/roadmap/phase-22.md).

use crate::{
    db::{self, Engine},
    paths::Paths,
};
use std::{
    ffi::OsString,
    fs,
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write},
    net::{SocketAddr, TcpStream},
    ops::RangeInclusive,
    path::{Path, PathBuf},
    time::Duration,
};

/// How much data Valkey keeps, in MB, unless the user changes it (D-073).
pub const MEMORY_MB: u32 = 128;

/// The limits `devid db memory` takes, in MB. Without data Valkey itself needs about 1 MB.
pub const MEMORY_RANGE: RangeInclusive<u32> = 32..=8192;

/// Windows: MSYS2 cannot give Valkey its usual 10,000 connections, which it then logs at every start.
const WINDOWS_MAX_CLIENTS: &str = "1000";

pub const NO_ACCOUNTS: &str = "Valkey has no accounts: it answers only to this computer, without a password. \
                               `devid db env valkey <site>` prints the .env lines an app needs";

pub const NO_DATABASES: &str = "Valkey has no databases to make: the apps share one server, and each app's \
                                REDIS_PREFIX keeps its names apart. `devid db env valkey <site>` prints the lines";

const MB: u64 = 1024 * 1024;

fn err(msg: impl Into<String>) -> io::Error {
    io::Error::other(msg.into())
}

/// Valkey's saved data.
pub fn dump(paths: &Paths, series: &str) -> PathBuf {
    db::data(paths, Engine::Valkey, series).join("dump.rdb")
}

/// The memory limit, in a file Valkey reads when it starts. It is not one of the server's arguments,
/// since the supervisor restarts a service whose arguments change.
fn settings_file(paths: &Paths) -> PathBuf {
    paths.run_dir().join("valkey.conf")
}

/// Write the settings file, before each start and whenever the limit changes.
pub fn write_settings(paths: &Paths, memory: u32) -> io::Result<()> {
    let file = settings_file(paths);
    let text = format!("# Devid (D-073): `devid db memory valkey <MB>` changes this.\nmaxmemory {memory}mb\n");
    if fs::read_to_string(&file).is_ok_and(|now| now == text) {
        return Ok(());
    }
    fs::create_dir_all(paths.run_dir())?;
    let tmp = file.with_extension("conf.tmp");
    fs::write(&tmp, text)?;
    fs::rename(tmp, file)
}

/// A path as Valkey takes it: its Windows build is made with MSYS2, where C2 tested `/` only.
fn arg(path: &Path) -> OsString {
    match cfg!(windows) {
        true => path.to_string_lossy().replace('\\', "/").into(),
        false => path.into(),
    }
}

/// Valkey's arguments (C1): on 127.0.0.1 only; saved within five minutes of a change; when it is full,
/// what has an end date goes first, least recently used first; writes go on when a save fails, which
/// `health` reports; and it wakes once a second when idle instead of ten times.
pub fn args(paths: &Paths, series: &str, port: u16, socket: Option<&Path>) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["--bind", "127.0.0.1", "--port", &port.to_string()].map(OsString::from).into();
    if let Some(socket) = socket {
        args.extend(["--unixsocket".into(), socket.into()]);
    }
    if cfg!(windows) {
        args.extend(["--maxclients", WINDOWS_MAX_CLIENTS].map(OsString::from));
        // MSYS2 drops what a program prints to a file that is open only for appending, as the
        // supervisor's log is, so there Valkey opens its log itself.
        args.extend(["--logfile".into(), arg(&db::log(paths, Engine::Valkey))]);
    }
    args.extend(["--dir".into(), arg(&db::data(paths, Engine::Valkey, series))]);
    args.extend(["--save", "300 1", "--maxmemory-policy", "volatile-lru"].map(OsString::from));
    args.extend(["--stop-writes-on-bgsave-error", "no", "--hz", "1"].map(OsString::from));
    args.extend(["--include".into(), arg(&settings_file(paths))]);
    args
}

/// Delete the `temp-<pid>.rdb` files of saves that a kill cut off, which Valkey never does (C1). Only
/// while no server runs on `data`: a save in progress writes one. A save that outlived its server then
/// cannot replace a newer `dump.rdb` either.
pub fn remove_cut_off_saves(data: &Path) {
    for entry in fs::read_dir(data).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("temp-") && name.ends_with(".rdb") {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Whether the server on `port` takes commands. While it reads its saved data it accepts connections
/// and answers `LOADING`.
pub fn answers(port: u16) -> bool {
    Client::connect(port).and_then(|mut c| c.call(&["PING"])).is_ok_and(|r| r == Reply::Text(b"PONG".into()))
}

/// Why Valkey did not start, when the cause is its saved data: it ends with 1 then (C1). From the last
/// start in its log: lines that Valkey logs itself, since on Windows what it prints is lost (`args`).
pub fn damaged(paths: &Paths, series: &str) -> Option<String> {
    let log = tail(&db::log(paths, Engine::Valkey), 16 * 1024)?;
    let last = &log[log.rfind("Server initialized")?..];
    let refused = ["Internal error in RDB reading", "Wrong signature trying to load DB", "Can't handle RDB format"];
    refused.iter().any(|line| last.contains(line)).then(|| {
        format!(
            "Valkey cannot read its saved data: {} is damaged, or from a newer Valkey. Move that file away and run \
             `devid db start valkey`; Valkey then starts empty",
            dump(paths, series).display()
        )
    })
}

/// The last `bytes` of a file.
fn tail(path: &Path, bytes: u64) -> Option<String> {
    let mut file = fs::File::open(path).ok()?;
    let start = file.metadata().ok()?.len().saturating_sub(bytes);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut text = Vec::new();
    file.read_to_end(&mut text).ok()?;
    Some(String::from_utf8_lossy(&text).into_owned())
}

/// What an answer holds. `Client::call` makes an `io::Error` of a refusal.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Reply {
    Text(Vec<u8>),
    Number(i64),
    None,
    List(Vec<Reply>),
    Refused(String),
}

impl Reply {
    pub(crate) fn number(&self) -> Option<i64> {
        match self {
            Reply::Number(n) => Some(*n),
            _ => None,
        }
    }
}

/// The largest text and the longest list Devid takes from the server; what it asks for is far smaller.
const MAX_REPLY: i64 = 16 * 1024 * 1024;

/// A connection to Devid's own Valkey. The supervisor counts the server as running only once its socket
/// is there, so another program on the port is never asked; `shutdown` looks again itself.
pub(crate) struct Client {
    conn: BufReader<TcpStream>,
}

impl Client {
    pub(crate) fn connect(port: u16) -> io::Result<Client> {
        let conn = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_millis(300))?;
        conn.set_read_timeout(Some(Duration::from_secs(1)))?;
        conn.set_write_timeout(Some(Duration::from_secs(1)))?;
        Ok(Client { conn: BufReader::new(conn) })
    }

    pub(crate) fn call<A: AsRef<[u8]>>(&mut self, command: &[A]) -> io::Result<Reply> {
        let mut out = Vec::new();
        write_command(&mut out, command);
        self.conn.get_mut().write_all(&out)?;
        match read_reply(&mut self.conn, 0)? {
            Reply::Refused(why) => Err(err(why)),
            reply => Ok(reply),
        }
    }

    /// Many commands at once, and one answer for each, which may be a refusal.
    pub(crate) fn call_all<C: AsRef<[Vec<u8>]>>(&mut self, commands: &[C]) -> io::Result<Vec<Reply>> {
        let mut out = Vec::new();
        for command in commands {
            write_command(&mut out, command.as_ref());
        }
        self.conn.get_mut().write_all(&out)?;
        commands.iter().map(|_| read_reply(&mut self.conn, 0)).collect()
    }
}

fn write_command<A: AsRef<[u8]>>(out: &mut Vec<u8>, command: &[A]) {
    out.extend(format!("*{}\r\n", command.len()).bytes());
    for part in command {
        let part = part.as_ref();
        out.extend(format!("${}\r\n", part.len()).bytes());
        out.extend(part);
        out.extend(b"\r\n");
    }
}

/// One answer in Valkey's protocol (RESP2).
pub(crate) fn read_reply(from: &mut impl BufRead, depth: u8) -> io::Result<Reply> {
    let mut line = Vec::new();
    from.take(64 * 1024).read_until(b'\n', &mut line)?;
    let Some(line) = line.strip_suffix(b"\r\n").filter(|l| !l.is_empty()) else {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "Valkey closed the connection"));
    };
    let text = String::from_utf8_lossy(&line[1..]).into_owned();
    let number = || text.parse::<i64>().map_err(|_| err(format!("not an answer of Valkey: {text:?}")));
    match line[0] {
        b'+' => Ok(Reply::Text(line[1..].into())),
        b'-' => Ok(Reply::Refused(text)),
        b':' => number().map(Reply::Number),
        b'$' | b'*' if number()? < 0 => Ok(Reply::None),
        b'$' | b'*' if number()? > MAX_REPLY => Err(err("Valkey's answer is too large")),
        b'$' => {
            let mut body = vec![0; number()? as usize + 2];
            from.read_exact(&mut body)?;
            body.truncate(body.len() - 2);
            Ok(Reply::Text(body))
        }
        b'*' if depth < 8 => {
            (0..number()?).map(|_| read_reply(from, depth + 1)).collect::<Result<_, _>>().map(Reply::List)
        }
        _ => Err(err(format!("not an answer of Valkey: {:?}", String::from_utf8_lossy(line)))),
    }
}

/// Change a running server's memory limit, without a restart.
pub fn set_memory(port: u16, memory: u32) -> io::Result<()> {
    Client::connect(port)?.call(&["CONFIG", "SET", "maxmemory", &format!("{memory}mb")]).map(drop)
}

/// Save and stop, where no signal can ask for it (Windows, D-066). `program` is Devid's own server:
/// while it starts, another program could still hold the port, and Devid never stops that one.
pub fn shutdown(port: u16, program: &Path) -> io::Result<()> {
    if !crate::ports::held_by(port, program) {
        return Err(err(format!("port {port} is not Devid's Valkey's")));
    }
    let mut client = Client::connect(port)?;
    client.conn.get_ref().set_read_timeout(Some(Duration::from_secs(5)))?;
    use io::ErrorKind::{ConnectionAborted, ConnectionReset, TimedOut, UnexpectedEof, WouldBlock};
    match client.call(&["SHUTDOWN"]) {
        // It closes the connection as it ends, and a large save may take longer than Devid listens.
        Err(e) if ![ConnectionAborted, ConnectionReset, TimedOut, UnexpectedEof, WouldBlock].contains(&e.kind()) => {
            Err(e)
        }
        _ => Ok(()),
    }
}

/// How a running server is doing.
#[derive(Debug, Clone, PartialEq)]
pub struct Health {
    /// The data it holds, in bytes.
    pub used: u64,
    /// How many names it holds.
    pub names: u64,
    /// The limit in MB to raise it to, while the memory is filling up with what Valkey never removes.
    pub raise: Option<u32>,
    /// What the user should know: the last save failed, or the memory is filling up with what Valkey
    /// never removes.
    pub warning: Option<String>,
}

/// Ask the server on `port` how it is doing: one `INFO`, and more only when its memory is nearly full.
pub fn health(paths: &Paths, port: u16) -> io::Result<Health> {
    let mut client = Client::connect(port)?;
    let Reply::Text(info) = client.call(&["INFO", "persistence", "memory", "keyspace"])? else {
        return Err(err("Valkey's INFO has no text"));
    };
    let info = Info::parse(&String::from_utf8_lossy(&info));
    let raise = (info.nearly_full() && client.removable(&info)? < info.limit / 10).then(|| twice(info.limit));
    let warning = if info.save_failed {
        Some(format!(
            "Valkey could not save its data the last time; what changed since then is lost if it is killed or the \
             power fails. Is the disk full? {} has the reason",
            db::log(paths, Engine::Valkey).display()
        ))
    } else {
        raise.map(|more| full(info.used, info.limit, more))
    };
    Ok(Health { used: info.used, names: info.names, raise, warning })
}

/// Twice a limit in bytes, in MB and within what Devid takes.
fn twice(limit: u64) -> u32 {
    u32::try_from(limit / MB * 2).unwrap_or(u32::MAX).clamp(*MEMORY_RANGE.start(), *MEMORY_RANGE.end())
}

fn full(used: u64, limit: u64, more: u32) -> String {
    format!(
        "Valkey's memory is nearly full ({} of {} MB), mostly with what it never removes by itself, such as waiting \
         jobs; once it is full, every write fails. Run the queue workers, or raise the limit: `devid db memory valkey \
         {more}`",
        used / MB,
        limit / MB
    )
}

/// The part of `INFO` that `health` reads.
#[derive(Debug, Default, PartialEq)]
struct Info {
    used: u64,
    limit: u64,
    save_failed: bool,
    names: u64,
    /// Each database that holds names with an end date, and how many.
    expiring: Vec<(String, u64)>,
}

impl Info {
    fn parse(text: &str) -> Info {
        let mut info = Info::default();
        for (key, value) in text.lines().filter_map(|l| l.trim_end().split_once(':')) {
            match key {
                "used_memory" => info.used = value.parse().unwrap_or(0),
                "maxmemory" => info.limit = value.parse().unwrap_or(0),
                "rdb_last_bgsave_status" => info.save_failed = value != "ok",
                _ => {
                    // db0:keys=2,expires=1,avg_ttl=0,…
                    let field = |name: &str| value.split(',').find_map(|f| f.strip_prefix(name)?.parse::<u64>().ok());
                    let Some(db) = key.strip_prefix("db").filter(|db| db.parse::<u32>().is_ok()) else { continue };
                    info.names += field("keys=").unwrap_or(0);
                    if let Some(n @ 1..) = field("expires=") {
                        info.expiring.push((db.into(), n));
                    }
                }
            }
        }
        info
    }

    fn nearly_full(&self) -> bool {
        self.limit > 0 && self.used >= self.limit / 10 * 9
    }
}

impl Client {
    /// About how many bytes the server may remove when it is full: what has an end date. A full cache is
    /// normal and needs no warning, and `INFO` does not tell it from a full queue. So this looks at the
    /// size of some names with an end date, at most 1,000 names per database, in the server's small steps
    /// (`SCAN`), and without changing what is removed first.
    fn removable(&mut self, info: &Info) -> io::Result<u64> {
        let mut total = 0;
        for (db, expiring) in &info.expiring {
            self.call(&["SELECT", db])?;
            let (mut cursor, mut sizes) = (b"0".to_vec(), Vec::new());
            for _ in 0..10 {
                let Reply::List(found) = self.call(&[b"SCAN".as_slice(), &cursor, b"COUNT", b"100"])? else { break };
                let [Reply::Text(next), Reply::List(names)] = found.as_slice() else { break };
                for name in names.iter().filter_map(|n| if let Reply::Text(name) = n { Some(name) } else { None }) {
                    if self.call(&[b"PTTL", name.as_slice()])?.number().is_some_and(|ms| ms >= 0) {
                        // None for a name that has just gone.
                        sizes.extend(self.call(&[b"MEMORY".as_slice(), b"USAGE", name])?.number());
                    }
                }
                cursor.clone_from(next);
                if cursor == b"0" || sizes.len() >= 100 {
                    break;
                }
            }
            // None among 1,000 names: they are few next to the rest.
            let average = sizes.iter().sum::<i64>().checked_div(sizes.len() as i64).unwrap_or(1024);
            total += expiring * average as u64;
        }
        Ok(total)
    }
}

/// The name in front of everything an app keeps in Valkey: a site's name, or another one like it.
pub fn check_name(name: &str) -> Result<(), String> {
    match crate::sites::valid_name(name) {
        true => Ok(()),
        false => Err(format!("{name:?}: use a site's name (lowercase letters, digits and -)")),
    }
}

/// The `.env` lines of a Laravel app (D-073). Every new Laravel project is called "Laravel", so without a
/// prefix of its own one project's worker runs another's jobs (C1). Horizon has a prefix apart. The
/// last three change how the app works, so they are off until its owner wants them.
pub fn env_lines(port: u16, name: &str) -> Vec<String> {
    vec![
        "REDIS_CLIENT=phpredis".into(),
        "REDIS_HOST=127.0.0.1".into(),
        format!("REDIS_PORT={port}"),
        "REDIS_PASSWORD=null".into(),
        format!("REDIS_PREFIX={name}:"),
        format!("HORIZON_PREFIX={name}:horizon:"),
        "# Remove the # to use Valkey for the cache, the queue or the sessions:".into(),
        "# CACHE_STORE=redis".into(),
        "# QUEUE_CONNECTION=redis".into(),
        "# SESSION_DRIVER=redis".into(),
    ]
}

/// The same lines for a new project that uses Valkey for all three (`devid new laravel --valkey`).
pub fn project_env(port: u16, name: &str) -> Vec<(String, String)> {
    env_lines(port, name)
        .iter()
        .filter_map(|l| l.trim_start_matches("# ").split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn home(name: &str) -> Paths {
        let home = std::env::temp_dir().join(format!("devid-valkey-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        Paths { home }
    }

    /// C1's settings, with paths in `/` on Windows too, and the socket only where there is one.
    #[test]
    fn it_runs_with_c1s_settings_on_127_0_0_1() {
        let p = Paths { home: PathBuf::from("/h/.devid") };
        let text = |args: Vec<OsString>| args.iter().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>();
        let spec = db::spec(&p, Engine::Valkey, "9.1", 6380);
        let a = text(spec.args).join(" ");
        assert!(a.starts_with("--bind 127.0.0.1 --port 6380 "), "{a}");
        assert_eq!(a.contains(" --unixsocket /h/.devid/run/valkey.sock "), cfg!(unix), "{a}");
        assert_eq!(a.contains(" --maxclients 1000 --logfile /h/.devid/log/valkey.log "), cfg!(windows), "{a}");
        for part in [
            " --dir /h/.devid/data/valkey-9.1 ",
            " --save 300 1 ",
            " --maxmemory-policy volatile-lru ",
            " --stop-writes-on-bgsave-error no ",
            " --hz 1 ",
            " --include /h/.devid/run/valkey.conf",
        ] {
            assert!(a.contains(part), "{part} in {a}");
        }
        assert!(!a.contains("--maxmemory "), "a new limit must not restart the server: {a}");
        assert_eq!(spec.stop_signal, crate::sys::SIGTERM);
        assert!(spec.ready_pong && spec.write_pid && spec.console && !spec.ready_greeting);
        assert_eq!(spec.cut_off_saves, Some(db::data(&p, Engine::Valkey, "9.1")));
        assert!(db::spec(&p, Engine::Mysql, "8.4", 3307).cut_off_saves.is_none());
        assert!(!text(args(&p, "9.1", 6380, None)).contains(&"--unixsocket".to_string()), "a long DEVID_HOME");
    }

    #[test]
    fn the_memory_limit_is_in_a_file_read_at_each_start() {
        let p = home("settings");
        let mut d = crate::config::Database { series: "9.1".into(), port: 6379, ..Default::default() };
        db::prepare(&p, Engine::Valkey, &d).unwrap();
        let read = || fs::read_to_string(settings_file(&p)).unwrap();
        assert!(read().ends_with("\nmaxmemory 128mb\n"), "{}", read());
        d.memory = Some(256);
        db::prepare(&p, Engine::Valkey, &d).unwrap();
        assert!(read().ends_with("\nmaxmemory 256mb\n"), "{}", read());
        fs::remove_dir_all(&p.home).unwrap();
    }

    #[test]
    fn only_cut_off_saves_are_deleted() {
        let p = home("saves");
        let files = ["temp-4120.rdb", "temp-1790000000.77.rdb", "dump.rdb", "temp-notes.txt", "my-temp-1.rdb"];
        for file in files {
            fs::write(p.home.join(file), "x").unwrap();
        }
        remove_cut_off_saves(&p.home);
        let left: Vec<&str> = files.into_iter().filter(|f| p.home.join(f).exists()).collect();
        assert_eq!(left, ["dump.rdb", "temp-notes.txt", "my-temp-1.rdb"]);
        fs::remove_dir_all(&p.home).unwrap();
        remove_cut_off_saves(&p.home);
    }

    /// Lines of the real 9.1.5's log (2026-12-31), with a `dump.rdb` that was cut off, one that is something
    /// else, one it may not read, and none.
    #[test]
    fn damaged_data_is_named() {
        let p = home("damaged");
        let log = db::log(&p, Engine::Valkey);
        fs::create_dir_all(log.parent().unwrap()).unwrap();
        assert_eq!(damaged(&p, "9.1"), None, "no log");
        let start = "33202:M 31 Dec 2026 11:22:16.829 * Server initialized\n";
        let cut = format!(
            "{start}650:M 31 Dec 2026 04:52:59.776 # Short read or OOM loading DB. Unrecoverable error, aborting now.\n\
             650:M 31 Dec 2026 04:52:59.777 # Internal error in RDB reading offset 0, function at rdb.c:3649 -> \
             Unexpected EOF reading RDB file\n"
        );
        let other = format!(
            "{start}33202:M 31 Dec 2026 11:22:16.829 # Wrong signature trying to load DB from file: this is n\n\
             33202:M 31 Dec 2026 11:22:16.829 # Fatal error loading the DB, check server logs. Exiting.\n"
        );
        for text in [&cut, &other] {
            fs::write(&log, text).unwrap();
            let why = damaged(&p, "9.1").expect("damaged");
            assert!(
                why.contains(&dump(&p, "9.1").display().to_string()) && why.contains("devid db start valkey"),
                "{why}"
            );
        }
        let fine = format!("{start}33218:M 31 Dec 2026 11:22:19.798 * Ready to accept connections tcp\n");
        let denied = format!(
            "{start}33218:M 31 Dec 2026 11:22:19.798 # Fatal error: can't open the RDB file dump.rdb for reading: \
             Permission denied\n33218:M 31 Dec 2026 11:22:19.798 # Fatal error loading the DB, check server logs. Exiting.\n"
        );
        for text in [&fine, &denied] {
            fs::write(&log, format!("{cut}{text}")).unwrap();
            assert_eq!(damaged(&p, "9.1"), None, "only the last start counts: {text}");
        }
        fs::remove_dir_all(&p.home).unwrap();
    }

    #[test]
    fn answers_are_read() {
        let read = |bytes: &[u8]| read_reply(&mut BufReader::new(bytes), 0);
        assert_eq!(read(b"+OK\r\n").unwrap(), Reply::Text(b"OK".into()));
        assert_eq!(read(b":-2\r\n").unwrap(), Reply::Number(-2));
        assert_eq!(read(b"$-1\r\n").unwrap(), Reply::None);
        assert_eq!(read(b"$4\r\na\r\n\xff\r\n").unwrap(), Reply::Text(b"a\r\n\xff".into()), "any bytes");
        let list = read(b"*2\r\n$1\r\n0\r\n*1\r\n$1\r\nk\r\n").unwrap();
        assert_eq!(list, Reply::List(vec![Reply::Text(b"0".into()), Reply::List(vec![Reply::Text(b"k".into())])]));
        assert_eq!(read(b"-LOADING wait\r\n").unwrap(), Reply::Refused("LOADING wait".into()));
        for bad in [&b""[..], b"HTTP/1.1 400\r\n", b"$999999999999\r\n", b"$5\r\nab", b"+OK"] {
            assert!(read(bad).is_err(), "{:?}", String::from_utf8_lossy(bad));
        }
    }

    /// A stand-in for the server, for one connection: `answer` gets each command and says what comes back;
    /// None closes the connection.
    fn serve(answer: impl Fn(&str) -> Option<String> + Send + 'static) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let mut conn = BufReader::new(listener.accept().unwrap().0);
            while let Ok(Reply::List(parts)) = read_reply(&mut conn, 0) {
                let words: Vec<String> =
                    parts
                        .iter()
                        .map(|p| {
                            if let Reply::Text(t) = p { String::from_utf8_lossy(t).into_owned() } else { String::new() }
                        })
                        .collect();
                let Some(reply) = answer(&words.join(" ")) else { return };
                conn.get_mut().write_all(reply.as_bytes()).unwrap();
            }
        });
        port
    }

    fn bulk(text: &str) -> String {
        format!("${}\r\n{text}\r\n", text.len())
    }

    /// `used` MB of 128, with `expires` names that have an end date of `size` bytes each.
    fn nearly(used: u64, expires: u64, size: u64, save: &'static str) -> u16 {
        serve(move |command| {
            Some(match command.split(' ').next()? {
                "INFO" => bulk(&format!(
                    "# Memory\r\nused_memory:{}\r\nused_memory_human:x\r\nmaxmemory:134217728\r\n\r\n# Persistence\r\n\
                     rdb_last_bgsave_status:{save}\r\n\r\n# Keyspace\r\n\
                     db0:keys=9,expires=0,avg_ttl=0\r\ndb1:keys=900000,expires={expires},avg_ttl=5\r\n",
                    used * MB
                )),
                "SELECT" if command == "SELECT 1" => "+OK\r\n".into(),
                "SCAN" => format!("*2\r\n{}*2\r\n{}{}", bulk("0"), bulk("forever"), bulk("cached")),
                "PTTL" => if command == "PTTL cached" { ":5000\r\n" } else { ":-1\r\n" }.into(),
                "MEMORY" if command == "MEMORY USAGE cached" => format!(":{size}\r\n"),
                _ => format!("-ERR not expected: {command}\r\n"),
            })
        })
    }

    #[test]
    fn a_warning_only_when_the_user_can_lose_something() {
        let p = Paths { home: PathBuf::from("/h/.devid") };
        let warning = |port| health(&p, port).unwrap().warning;
        let fine = Health { used: 3 * MB, names: 900_009, raise: None, warning: None };
        assert_eq!(health(&p, nearly(3, 0, 0, "ok")).unwrap(), fine);
        assert_eq!(warning(nearly(127, 500_000, 200, "ok")), None, "a full cache makes room by itself");
        let full_of_jobs = health(&p, nearly(121, 2_000, 200, "ok")).unwrap();
        assert_eq!(full_of_jobs.raise, Some(256));
        let jobs = full_of_jobs.warning.expect("nearly full of jobs");
        assert!(jobs.contains("121 of 128 MB") && jobs.contains("devid db memory valkey 256"), "{jobs}");
        assert_eq!(warning(nearly(100, 0, 0, "ok")), None, "there is room left");
        assert!(warning(nearly(3, 0, 0, "err")).unwrap().contains("could not save"));
        assert_eq!(twice(8192 * MB), 8192, "never more than Devid takes");
    }

    #[test]
    fn it_answers_once_its_data_is_read() {
        assert!(answers(serve(|c| (c == "PING").then(|| "+PONG\r\n".into()))));
        assert!(!answers(serve(|_| Some("-LOADING Valkey is loading the dataset in memory\r\n".into()))));
        assert!(!answers(serve(|_| None)));
    }

    #[test]
    fn a_new_limit_goes_to_the_running_server() {
        let port = serve(|c| (c == "CONFIG SET maxmemory 256mb").then(|| "+OK\r\n".into()));
        set_memory(port, 256).unwrap();
        assert!(set_memory(serve(|_| Some("-ERR no\r\n".into())), 256).is_err());
    }

    /// Unix stops it with a signal; there the port's holder is not looked at.
    #[cfg(unix)]
    #[test]
    fn a_shutdown_ends_with_a_closed_connection() {
        // `held_by` connects once first.
        let once = |reply: Option<&'static str>| {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            std::thread::spawn(move || {
                drop(listener.accept());
                let mut conn = BufReader::new(listener.accept().unwrap().0);
                let asked = read_reply(&mut conn, 0).unwrap();
                assert_eq!(asked, Reply::List(vec![Reply::Text(b"SHUTDOWN".into())]));
                if let Some(reply) = reply {
                    conn.get_mut().write_all(reply.as_bytes()).unwrap();
                }
            });
            shutdown(port, Path::new("/h/valkey-server"))
        };
        once(None).unwrap();
        assert!(
            once(Some("-ERR Errors trying to SHUTDOWN. Check logs.\r\n")).unwrap_err().to_string().contains("Errors")
        );
    }

    #[test]
    fn env_lines_keep_two_laravel_projects_apart() {
        let lines = env_lines(6380, "blog");
        assert_eq!(
            lines[..6],
            [
                "REDIS_CLIENT=phpredis",
                "REDIS_HOST=127.0.0.1",
                "REDIS_PORT=6380",
                "REDIS_PASSWORD=null",
                "REDIS_PREFIX=blog:",
                "HORIZON_PREFIX=blog:horizon:"
            ]
        );
        assert!(lines[6..].iter().all(|l| l.starts_with('#')), "nothing changes how the app works: {lines:?}");
        let on = project_env(6380, "blog");
        assert_eq!(on.len(), 9);
        for key in ["CACHE_STORE", "QUEUE_CONNECTION", "SESSION_DRIVER"] {
            assert!(on.contains(&(key.into(), "redis".into())), "{on:?}");
        }
        assert!(on.contains(&("REDIS_PREFIX".into(), "blog:".into())), "{on:?}");
        assert!(check_name("my-blog").is_ok());
        for bad in ["", "Blog", "a b", "x:y", "a\nREDIS_HOST=h"] {
            assert!(check_name(bad).is_err(), "{bad:?}");
        }
    }
}
