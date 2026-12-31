//! Phase 14 D2 (D-061): Devid installs a database from its database release, sets up the data,
//! runs the server with the daemon and gives Devid its own account. Fake servers (a shell script
//! and perl, which listen on the port and make the socket as the real ones do) stand in for MySQL,
//! MariaDB, PostgreSQL, MongoDB and Valkey; the real ones run in scripts/db-e2e.sh and windows-e2e.ps1. On
//! Windows the stand-in program plays them, and each server stops through its own tool (D-066).

mod common;

use common::*;
use serde_json::{Value, json};
use std::{fs, net::TcpListener, path::Path};

/// The accounts file is the user's alone: mode 0600 on Unix. Windows' files under the profile
/// inherit its access list, which W3d's checks look at.
fn owner_only(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(path).unwrap().permissions().mode() & 0o777, 0o600, "only the user reads it");
    }
    #[cfg(windows)]
    assert!(path.is_file());
}

/// One program of a database archive in `bin`: its shell script on Unix, the stand-in on Windows.
fn program(bin: &Path, name: &str) {
    #[cfg(unix)]
    script(&bin.join(name), &unix_program(name));
    // `mysqld.exe`, as in the Windows archives.
    #[cfg(windows)]
    stand_in(&bin.join(format!("{name}.exe")), name, &[]);
}

#[cfg(unix)]
fn unix_program(name: &str) -> String {
    match name {
        "mysqld" => mysqld(),
        "mariadbd" => mariadbd(),
        "postgres" => postgres(),
        "mongod" => mongod(),
        "valkey-server" => valkey_server(),
        "initdb" => initdb(),
        "mysql" => client("mysql", "root"),
        "mariadb" => client("mariadb", "root"),
        "psql" => client("psql", "postgres"),
        "mongosh" => client("mongosh", "root"),
        // Only Windows stops a database with its own tool (D-066).
        _ => logged(name, "exit 0"),
    }
}

/// Listens on its port and makes its socket like a database, writes its pid file, greets each
/// connection as MySQL and MariaDB do, and on SIGTERM or SIGINT removes the socket and exits: perl <port> <socket or ""> <pid file or ""> <state or "">.
/// A state goes on the pid file's eighth line, as PostgreSQL's postmaster.pid has it.
#[cfg(unix)]
const SERVE: &str = r#"exec perl -MIO::Socket::INET -e '
my ($port, $sock, $pidfile, $state) = @ARGV;
my $s = IO::Socket::INET->new(LocalAddr => "127.0.0.1", LocalPort => $port, Listen => 5, ReuseAddr => 1)
    or die "listen on $port: $!\n";
if ($pidfile) { open(my $p, ">", $pidfile) or die; print $p "$$\n"; print $p "\n" x 6, "$state\n" if $state; close $p; }
if ($sock) { open(my $f, ">", $sock) or die; close $f; }
$SIG{TERM} = $SIG{INT} = sub { unlink $sock if $sock; exit 0 };
$SIG{PIPE} = "IGNORE";
while (1) { my $c = $s->accept or next; print $c "S"; close $c; }
' "$port" "$sock" "$pidfile" "$state""#;

/// A fake server or client: `body` sets `port`, `sock`, `pidfile` and `state` from the arguments (or
/// exits), then SERVE runs. Every call is logged to $DEVID_HOME/db-calls.log.
#[cfg(unix)]
fn logged(name: &str, body: &str) -> String {
    format!("#!/bin/sh\necho \"{name} $*\" >> \"$DEVID_HOME/db-calls.log\"\nport=; sock=; pidfile=; state=\n{body}\n")
}

#[cfg(unix)]
fn mysqld() -> String {
    logged(
        "mysqld",
        &format!(
            "for a in \"$@\"; do case \"$a\" in\n\
               --initialize-insecure) init=1 ;;\n\
               --datadir=*) data=\"${{a#--datadir=}}\" ;;\n\
               --port=*) port=\"${{a#--port=}}\" ;;\n\
               --socket=*) sock=\"${{a#--socket=}}\" ;;\n\
               --pid-file=*) pidfile=\"${{a#--pid-file=}}\" ;;\n\
             esac; done\n\
             if [ -n \"$init\" ]; then mkdir -p \"$data/mysql\"; exit 0; fi\n{SERVE}"
        ),
    )
}

/// `--bootstrap` reads SQL from stdin, into data and temporary folders that must be there; a start
/// also needs its certificate (D-071).
#[cfg(unix)]
fn mariadbd() -> String {
    logged(
        "mariadbd",
        &format!(
            "for a in \"$@\"; do case \"$a\" in\n\
               --bootstrap) init=1 ;;\n\
               --datadir=*) data=\"${{a#--datadir=}}\"; [ -d \"$data\" ] || exit 7 ;;\n\
               --tmpdir=*) [ -d \"${{a#--tmpdir=}}\" ] || exit 8 ;;\n\
               --ssl-cert=*|--ssl-key=*) [ -f \"${{a#--ssl-*=}}\" ] || exit 9 ;;\n\
               --port=*) port=\"${{a#--port=}}\" ;;\n\
               --socket=*) sock=\"${{a#--socket=}}\" ;;\n\
               --pid-file=*) pidfile=\"${{a#--pid-file=}}\" ;;\n\
             esac; done\n\
             if [ -n \"$init\" ]; then cat >> \"$DEVID_HOME/db-calls.log\"; mkdir \"$data/mysql\"; exit; fi\n{SERVE}"
        ),
    )
}

#[cfg(unix)]
fn postgres() -> String {
    logged(
        "postgres",
        &format!(
            "while [ $# -gt 0 ]; do case \"$1\" in\n\
               -D) shift; data=\"$1\" ;;\n\
               -p) shift; port=\"$1\" ;;\n\
               unix_socket_directories=*) dir=\"${{1#unix_socket_directories=}}\" ;;\n\
             esac; shift; done\n\
             [ -n \"$dir\" ] && sock=\"$dir/.s.PGSQL.$port\"\n\
             pidfile=\"$data/postmaster.pid\"; state=ready\n{SERVE}"
        ),
    )
}

#[cfg(unix)]
fn mongod() -> String {
    logged(
        "mongod",
        &format!(
            "while [ $# -gt 0 ]; do case \"$1\" in\n\
               --port) shift; port=\"$1\" ;;\n\
               --unixSocketPrefix) shift; dir=\"$1\" ;;\n\
               --pidfilepath) shift; pidfile=\"$1\" ;;\n\
             esac; shift; done\n\
             [ -n \"$dir\" ] && sock=\"$dir/mongodb-$port.sock\"\n{SERVE}"
        ),
    )
}

/// Valkey with the few commands the daemon sends, one connection at a time. What it holds is fixed, and
/// whether it can save is up to a file in $DEVID_HOME.
#[cfg(unix)]
fn valkey_server() -> String {
    logged(
        "valkey-server",
        r#"while [ $# -gt 0 ]; do case "$1" in
  --port) shift; port="$1" ;;
  --unixsocket) shift; sock="$1" ;;
  --dir) shift; dir="$1" ;;
  --include) shift; settings="$1" ;;
esac; shift; done
limit=$(sed -n 's/^maxmemory \([0-9]*\)mb$/\1/p' "$settings")
echo "* Server initialized"
if grep -q '^damaged' "$dir/dump.rdb" 2> /dev/null; then echo "\# Wrong signature trying to load DB from file"; exit 1; fi
exec perl -MIO::Socket::INET -e '
my ($port, $sock, $dir, $limit) = @ARGV;
$limit *= 1048576;
my $s = IO::Socket::INET->new(LocalAddr => "127.0.0.1", LocalPort => $port, Listen => 5, ReuseAddr => 1)
    or die "listen on $port: $!\n";
if ($sock) { open(my $f, ">", $sock) or die; close $f; }
$SIG{TERM} = sub { open(my $f, ">", "$dir/dump.rdb") or die; print $f "saved"; close $f; unlink $sock if $sock; exit 0 };
$SIG{PIPE} = "IGNORE";
while (1) {
    my $c = $s->accept or next;
    while (my $count = <$c>) {
        my @words;
        for (1 .. substr($count, 1)) { my $length = <$c>; my $word = <$c>; $word =~ s/\r\n//; push @words, $word; }
        my $answer = "-ERR unknown command\r\n";
        if ($words[0] eq "PING") { $answer = "+PONG\r\n"; }
        if ($words[0] eq "CONFIG" and $words[3] =~ /^(\d+)mb$/) { $limit = $1 * 1048576; $answer = "+OK\r\n"; }
        if ($words[0] eq "INFO") {
            my $save = -e "$ENV{DEVID_HOME}/valkey-cannot-save" ? "err" : "ok";
            my $info = "used_memory:1000000\r\nmaxmemory:$limit\r\nrdb_last_bgsave_status:$save\r\n";
            $answer = "\$" . length($info) . "\r\n$info\r\n";
        }
        print $c $answer;
    }
    close $c;
}
' "$port" "$sock" "$dir" "$limit""#,
    )
}

/// A client: logs its arguments, and its script (stdin, or mongosh's --file). It keeps the accounts
/// a server would have in $DEVID_HOME/db-users-<name>, starting with the main one, so listing,
/// new passwords and removals see the accounts made before (D3).
#[cfg(unix)]
fn client(name: &str, main: &str) -> String {
    let body = r#"file=; prev=
for a in "$@"; do [ "$prev" = --file ] && file="$a"; prev="$a"; done
if [ -n "$file" ]; then sql=$(cat "$file"); else sql=$(cat); fi
printf '%s\n' "$sql" >> "$DEVID_HOME/db-calls.log"
users="$DEVID_HOME/db-users-@NAME@"
[ -f "$users" ] || echo @MAIN@ > "$users"
# There while an account may make databases of its own (D-065).
prefix="$DEVID_HOME/db-prefix-@NAME@"
case "$sql" in
  *REVOKE*) rm -f "$prefix" ;;
  *'\_%`.* TO'*) : > "$prefix" ;;
esac
case "$sql" in
  *"User NOT IN"*|*"FROM pg_roles"*|*"system.users.find("*) cat "$users" ;;
  *"SELECT Host FROM mysql.user"*)
    n=${sql#*User = \'}; n=${n%%\'*}
    if grep -qx "$n" "$users"; then case "$n-@NAME@" in
      root-mariadb) printf '%s\n' localhost 127.0.0.1 ::1 ;;
      root-*) echo localhost ;;
      *) echo % ;;
    esac; fi ;;
  *"SELECT Host FROM mysql.db"*) if [ -f "$prefix" ]; then echo %; fi ;;
  *"WHERE datallowconn"*) echo postgres ;;
esac
printf '%s\n' "$sql" | sed -n "s/.*CREATE USER '\([a-z0-9_]*\)'.*/\1/p; s/.*CREATE ROLE \([a-z0-9_]*\) .*/\1/p; s/.*createUser({user: \"\([a-z0-9_]*\)\".*/\1/p" >> "$users"
for n in $(printf '%s\n' "$sql" | sed -n "s/.*DROP USER '\([a-z0-9_]*\)'.*/\1/p; s/^DROP ROLE \([a-z0-9_]*\);/\1/p; s/.*dropUser(\"\([a-z0-9_]*\)\").*/\1/p"); do
  grep -vx "$n" "$users" > "$users.new"; mv "$users.new" "$users"
done
exit 0"#;
    logged(name, &body.replace("@NAME@", name).replace("@MAIN@", main))
}

#[cfg(unix)]
fn initdb() -> String {
    logged(
        "initdb",
        "while [ $# -gt 0 ]; do [ \"$1\" = -D ] && { shift; mkdir -p \"$1\"; echo 18 > \"$1/PG_VERSION\"; }; shift; done\nexit 0",
    )
}

const MARIADB_SQL: [&str; 6] = [
    "mariadb_system_tables",
    "mariadb_performance_tables",
    "mariadb_system_tables_data",
    "fill_help_tables",
    "maria_add_gis_sp_bootstrap",
    "mariadb_sys_schema",
];

/// An archive with the programs `files` in bin/, and its manifest entry for every platform.
fn asset(root: &Path, rel: &Path, name: &str, version: &str, files: &[&str]) -> Value {
    let stage = root.join(format!("stage-{name}"));
    fs::create_dir_all(stage.join("bin")).unwrap();
    for file in files {
        program(&stage.join("bin"), file);
    }
    if name.starts_with("mariadb-") {
        // What `mariadbd --bootstrap` reads, in this order; the third also names the computer.
        fs::create_dir_all(stage.join("share")).unwrap();
        for sql in MARIADB_SQL {
            let host = if sql.ends_with("_data") { "SELECT @@hostname INTO @current_hostname;\n" } else { "" };
            fs::write(stage.join("share").join(format!("{sql}.sql")), format!("{host}-- {sql}\n")).unwrap();
        }
    }
    let archive = format!("{name}-{version}.tar.gz");
    tar_gz(&rel.join(&archive), &stage);
    let build = json!({"version": version, "url": file_url(&rel.join(&archive)),
                       "sha256": sha256(&rel.join(&archive)), "size": 1});
    json!({"version": version, "arch": every_arch(build)})
}

/// The database release (`mysql` is MySQL 8.4's build), and an empty runtime release, so `devid
/// update` reads nothing from the network.
fn publish(root: &Path, rel: &Path, tag: &str, mysql: &str) {
    let manifest = json!({
        "schema": 1, "tag": tag, "repo": "local/test",
        "mysql": {"8.4": asset(root, rel, "mysql-8.4", mysql, &["mysqld", "mysql", "mysqladmin"])},
        "mariadb": {"11.8": asset(root, rel, "mariadb-11.8", "11.8.10", &["mariadbd", "mariadb", "mariadb-admin", "mariadb-dump"])},
        "postgresql": {"18": asset(root, rel, "postgresql-18", "18.7", &["postgres", "initdb", "psql", "pg_ctl"])},
        "mongodb": {"8.0": asset(root, rel, "mongodb-8.0", "8.0.38", &["mongod"])},
        "valkey": {"9.1": asset(root, rel, "valkey-9.1", "9.1.5", &["valkey-server", "valkey-cli"])},
        "mongosh": asset(root, rel, "mongosh", "2.14.3", &["mongosh"]),
    });
    fs::write(rel.join("manifest.json"), serde_json::to_string_pretty(&manifest).unwrap()).unwrap();
    let runtime = rel.join("runtime");
    fs::create_dir_all(&runtime).unwrap();
    fs::write(runtime.join("manifest.json"), r#"{"schema": 1, "tag": "r1", "repo": "local/test", "php": {}}"#).unwrap();
}

fn database(home: &Path, engine: &str) -> Value {
    let list = json(home, &["status", "--json"])["databases"].clone();
    list.as_array().unwrap().iter().find(|d| d["engine"] == engine).unwrap().clone()
}

fn calls(home: &Path) -> String {
    fs::read_to_string(home.join("db-calls.log")).unwrap_or_default()
}

fn out(o: &std::process::Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn pid_of(home: &Path, engine: &str) -> u64 {
    database(home, engine)["pid"].as_u64().unwrap_or_else(|| panic!("{engine} has no pid"))
}

/// The `password: …` line of `devid db user add|password`.
fn password_in(text: &str) -> String {
    text.lines().find_map(|l| l.strip_prefix("password: ")).unwrap_or_else(|| panic!("no password in {text}")).into()
}

/// A home with a database release and each engine's port in config.toml, and the daemon's env.
fn setup(tag: &str) -> (std::path::PathBuf, std::path::PathBuf, [u16; 5], [(String, String); 2]) {
    let root = temp_root(tag);
    let home = root.join("home");
    let rel = root.join("release");
    fs::create_dir_all(&rel).unwrap();
    fs::create_dir_all(&home).unwrap();
    publish(&root, &rel, "db-test-1", "8.4.13");
    let ports = [(); 5].map(|()| free_tcp_port());
    fs::write(
        home.join("config.toml"),
        format!(
            "{}dns_port = {}\nupdate_check_minutes = 0\n\
             [databases.mysql]\nport = {}\n[databases.postgresql]\nport = {}\n[databases.mongodb]\nport = {}\n\
             [databases.mariadb]\nport = {}\n[databases.valkey]\nport = {}\n",
            test_ports(),
            free_udp_port(),
            ports[0],
            ports[1],
            ports[2],
            ports[3],
            ports[4]
        ),
    )
    .unwrap();
    let env = [
        ("DEVID_DB_MANIFEST_URL".to_string(), file_url(&rel.join("manifest.json"))),
        ("DEVID_MANIFEST_URL".to_string(), file_url(&rel.join("runtime").join("manifest.json"))),
    ];
    (root, home, ports, env)
}

#[test]
fn databases_install_start_stop_and_come_back() {
    let root = temp_root("devid-db-it");
    let home = root.join("home");
    let rel = root.join("release");
    fs::create_dir_all(&rel).unwrap();
    fs::create_dir_all(&home).unwrap();
    publish(&root, &rel, "db-test-1", "8.4.13");
    let (my, pg, mongo) = (free_tcp_port(), free_tcp_port(), free_tcp_port());
    fs::write(
        home.join("config.toml"),
        format!(
            "{}dns_port = {}\nupdate_check_minutes = 0\n\
             [databases.mysql]\nport = {my}\n[databases.postgresql]\nport = {pg}\n[databases.mongodb]\nport = {mongo}\n",
            test_ports(),
            free_udp_port()
        ),
    )
    .unwrap();
    let url = file_url(&rel.join("manifest.json"));
    let runtime = file_url(&rel.join("runtime").join("manifest.json"));
    let env = [("DEVID_DB_MANIFEST_URL", url.as_str()), ("DEVID_MANIFEST_URL", runtime.as_str())];
    let daemon = start_daemon_env(&home, &env);

    // Off and not installed at first; `devid db` says how to start each.
    assert_eq!(database(&home, "mysql")["state"], "off");
    let list = out(&devid(&home, &["db"]));
    assert!(list.contains("`devid db start postgresql` starts it"), "{list}");
    let available = out(&devid(&home, &["db", "list", "--available"]));
    assert!(available.contains("db-test-1") && available.contains("mysql       8.4"), "{available}");

    // MySQL: downloaded, set up without a root password, run with D1's settings on its port, and
    // given Devid's own account through root.
    let started = devid(&home, &["db", "start", "mysql"]);
    assert!(started.status.success(), "{}", stderr(&started));
    assert!(out(&started).contains(&format!("MySQL 8.4.13 runs on 127.0.0.1:{my}")), "{}", out(&started));
    let d = database(&home, "mysql");
    assert_eq!(
        (d["state"].as_str(), d["series"].as_str(), d["port"].as_u64()),
        (Some("running"), Some("8.4"), Some(my as u64))
    );
    assert!(home.join("data/mysql-8.4/mysql").is_dir(), "set up by --initialize-insecure");
    assert_eq!(d["data"], home.join("data").join("mysql-8.4").display().to_string(), "the app's Show in Finder");
    let log = calls(&home);
    assert!(log.contains("--initialize-insecure"), "{log}");
    for flag in ["--mysqlx=OFF", "--skip-log-bin", "--performance-schema=OFF", "--bind-address=127.0.0.1"] {
        assert!(log.contains(flag), "{flag}: {log}");
    }
    assert!(log.contains("CREATE USER IF NOT EXISTS 'devid'@'localhost'"), "{log}");
    let accounts = home.join("data/mysql-8.4/accounts.toml");
    owner_only(&accounts);
    assert!(fs::read_to_string(&accounts).unwrap().contains("devid = "));

    // PostgreSQL: initdb with trust, Devid's own pg_hba.conf, no account of Devid's needed.
    let started = devid(&home, &["db", "start", "pg"]);
    assert!(started.status.success(), "{}", stderr(&started));
    assert_eq!(database(&home, "postgresql")["state"], "running");
    let hba = fs::read_to_string(home.join("data/postgresql-18/pg_hba.conf")).unwrap();
    assert!(hba.contains("postgres   127.0.0.1/32   trust") && hba.contains("all        127.0.0.1/32   scram-sha-256"));
    assert!(!home.join("data/postgresql-18/accounts.toml").exists());

    // MongoDB brings mongosh, runs with access control, and Devid creates its administrator and
    // the main account `root` through the localhost exception.
    let started = devid(&home, &["db", "start", "mongodb"]);
    assert!(started.status.success(), "{}", stderr(&started));
    assert!(home.join(format!("db/mongosh/bin/mongosh{}", std::env::consts::EXE_SUFFIX)).is_file());
    let log = calls(&home);
    assert!(log.contains("--auth") && log.contains("--wiredTigerCacheSizeGB 0.25"), "{log}");
    assert!(log.contains("createUser({user: 'devid'") && log.contains("createUser({user: 'root'"), "{log}");
    assert!(fs::read_to_string(home.join("data/mongodb-8.0/accounts.toml")).unwrap().contains("[users.root]"));

    // A series the release does not build for this computer.
    let missing = devid(&home, &["db", "install", "mysql", "9.7"]);
    assert!(stderr(&missing).contains("MySQL 9.7 is not built for this computer; it has 8.4"), "{}", stderr(&missing));
    assert!(stderr(&devid(&home, &["db", "start", "sqlite"])).contains("unknown database"));

    // `devid stop` pauses a database like any service; `devid db stop` turns it off for good.
    let pid = pid_of(&home, "mysql");
    assert!(devid(&home, &["stop", "mysql"]).status.success());
    wait_for("mysql paused", || database(&home, "mysql")["state"] == "paused");
    assert!(!alive(pid), "the server stopped");
    assert!(devid(&home, &["start", "mysql"]).status.success());
    wait_for("mysql back", || database(&home, "mysql")["state"] == "running");
    let pg_pid = pid_of(&home, "postgresql");
    assert!(devid(&home, &["db", "stop", "postgresql"]).status.success());
    assert_eq!(database(&home, "postgresql")["state"], "off");
    assert!(!alive(pg_pid));
    assert!(stderr(&devid(&home, &["db", "stop", "postgresql"])).contains("is not on"));

    // A newer build of a series: `devid update` replaces the binaries and restarts the server on
    // them; the data stays. Windows cannot replace a running program's files, so there the server
    // stops while the new build goes in place (W4).
    assert!(out(&devid(&home, &["update", "--check"])).contains("everything is up to date"));
    publish(&root, &rel, "db-test-2", "8.4.14");
    let check = out(&devid(&home, &["update", "--check"]));
    assert!(check.contains("available: mysql 8.4 8.4.13 -> 8.4.14"), "{check}");
    let before = pid_of(&home, "mysql");
    let updated = devid(&home, &["update"]);
    assert!(updated.status.success(), "{}", stderr(&updated));
    wait_for("mysql on 8.4.14", || {
        let d = database(&home, "mysql");
        d["version"] == "8.4.14" && d["state"] == "running" && d["pid"].as_u64() != Some(before)
    });
    assert!(home.join("data/mysql-8.4/mysql").is_dir() && home.join("data/mysql-8.4/accounts.toml").exists());

    // After the daemon restarts, the databases that are on start again with it; the data stays.
    let (my_pid, mongo_pid) = (pid_of(&home, "mysql"), pid_of(&home, "mongodb"));
    daemon.stop();
    assert!(!alive(my_pid) && !alive(mongo_pid), "the daemon stopped its databases");
    let daemon = start_daemon_env(&home, &env);
    wait_for("mysql and mongodb again", || {
        database(&home, "mysql")["state"] == "running" && database(&home, "mongodb")["state"] == "running"
    });
    assert_eq!(database(&home, "postgresql")["state"], "off");
    assert_eq!(fs::read_to_string(home.join("data/postgresql-18/PG_VERSION")).unwrap().trim(), "18");
    daemon.stop();
    fs::remove_dir_all(&root).unwrap();
}

/// Phase 20 (D-071): MariaDB next to MySQL, each on its own port. It is set up by `--bootstrap`, runs
/// with a certificate and a temporary folder of its own, and has accounts and clients of its own.
#[test]
fn mariadb_runs_next_to_mysql() {
    let (root, home, [my, _, _, maria, _], env) = setup("devid-db-maria");
    let command = |name: &str| home.join(format!("bin/{name}{}", std::env::consts::EXE_SUFFIX));
    // The clients are links to an installed devid.
    fs::create_dir_all(home.join("bin")).unwrap();
    fs::write(command("devid"), "").unwrap();
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let daemon = start_daemon_env(&home, &env);
    let ok = |args: &[&str]| {
        let o = devid(&home, args);
        assert!(o.status.success(), "{args:?}: {}", stderr(&o));
        out(&o)
    };
    ok(&["db", "start", "mysql"]);
    let text = ok(&["db", "start", "mariadb"]);
    assert!(text.contains(&format!("MariaDB 11.8.10 runs on 127.0.0.1:{maria}")), "{text}");
    for (engine, port) in [("mysql", my), ("mariadb", maria)] {
        let d = database(&home, engine);
        assert_eq!((d["state"].as_str(), d["port"].as_u64()), (Some("running"), Some(port as u64)), "{d}");
    }

    // The archive's own SQL in its order, one statement per line, and no account for the computer's
    // name.
    let log = calls(&home);
    let sql: String = MARIADB_SQL.iter().map(|name| format!("-- {name}\n")).collect();
    assert!(log.contains(&format!("CREATE DATABASE mysql;\nUSE mysql;\nSET @auth_root_socket=NULL;\n{sql}")), "{log}");
    assert!(!log.contains("@current_hostname"), "{log}");
    assert!(log.contains("CREATE USER IF NOT EXISTS 'devid'@'localhost'"), "{log}");
    let runs: Vec<&str> = log.lines().filter(|l| l.starts_with("mariadbd ") && l.contains("--port=")).collect();
    assert_eq!(runs.len(), 1, "{log}");
    for flag in ["--ssl-cert=", "--ssl-key=", "--tmpdir=", "--skip-log-bin", "--performance-schema=OFF"] {
        assert!(runs[0].contains(flag), "{flag}: {}", runs[0]);
    }
    owner_only(&home.join("data/mariadb-11.8/devid-key.pem"));
    owner_only(&home.join("data/mariadb-11.8/accounts.toml"));

    // Clients under MariaDB's own names; `mysql` stays MySQL's.
    for client in ["mysql", "mysqldump", "mariadb", "mariadb-dump"] {
        assert!(command(client).is_file(), "{client}");
    }

    // Accounts, and Laravel's own driver name for MariaDB.
    let text = ok(&["db", "user", "add", "mariadb", "my_app", "--create-databases"]);
    assert!(text.contains(&format!("DB_CONNECTION=mariadb\nDB_HOST=127.0.0.1\nDB_PORT={maria}\n")), "{text}");
    assert!(text.contains("my_app may make and drop databases named my_app_…"), "{text}");
    // MariaDB's REVOKE fails without the grant, so a second `off` sends none.
    for _ in 0..2 {
        ok(&["db", "user", "create-databases", "mariadb", "my_app", "off"]);
    }
    let revokes = calls(&home).matches(r"REVOKE ALL ON `my\_app\_%`.* FROM 'my_app'@'%';").count();
    assert_eq!((revokes, calls(&home).contains("REVOKE IF EXISTS")), (1, false));
    // `root` signs in from three hosts, and gets one password for all of them.
    ok(&["db", "user", "password", "mariadb", "root", "--password", "root-pass-1"]);
    let users = ["localhost", "127.0.0.1", "::1"].map(|h| format!("'root'@'{h}' IDENTIFIED BY 'root-pass-1'"));
    assert!(calls(&home).contains(&format!("ALTER USER {};", users.join(", "))), "{}", calls(&home));

    // Each stops on its own; the data stays, and the clients go with the last series.
    let (my_pid, maria_pid) = (pid_of(&home, "mysql"), pid_of(&home, "mariadb"));
    ok(&["db", "stop", "mariadb"]);
    wait_for("mariadb to stop", || !alive(maria_pid));
    assert!(alive(my_pid) && database(&home, "mysql")["state"] == "running");
    assert!(ok(&["db", "remove", "mariadb", "11.8"]).contains("its data stays in"));
    assert!(home.join("data/mariadb-11.8/mysql").is_dir());
    assert!(!command("mariadb").exists() && !command("mariadb-dump").exists() && command("mysql").exists());
    daemon.stop();
    fs::remove_dir_all(&root).unwrap();
}

/// D3 (D-061): accounts with generated passwords, their `.env` lines, a database of its own, a new
/// port, and removing a series while its data stays.
#[test]
fn accounts_env_port_and_remove() {
    let (root, home, [my, pg, mongo, ..], env) = setup("devid-db-acc");
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let daemon = start_daemon_env(&home, &env);
    let ok = |args: &[&str]| {
        let o = devid(&home, args);
        assert!(o.status.success(), "{args:?}: {}", stderr(&o));
        out(&o)
    };
    let fails = |args: &[&str]| {
        let o = devid(&home, args);
        assert!(!o.status.success(), "{args:?} should fail: {}", out(&o));
        stderr(&o)
    };
    assert!(fails(&["db", "user", "add", "mysql", "shop"]).contains("MySQL is not on"));
    for engine in ["mysql", "postgresql", "mongodb"] {
        ok(&["db", "start", engine]);
    }

    // MySQL: an account with a database of its own and a generated password, kept for `db env`.
    let text = ok(&["db", "user", "add", "mysql", "shop"]);
    assert!(text.contains("made the MySQL account shop, with the database shop"), "{text}");
    let pw = password_in(&text);
    assert_eq!(pw.len(), 24);
    let lines = format!(
        "DB_CONNECTION=mysql\nDB_HOST=127.0.0.1\nDB_PORT={my}\nDB_DATABASE=shop\nDB_USERNAME=shop\nDB_PASSWORD={pw}\n"
    );
    assert!(text.contains(&lines), "{text}");
    let log = calls(&home);
    assert!(log.contains("CREATE DATABASE IF NOT EXISTS `shop`;"), "{log}");
    assert!(log.contains(&format!("CREATE USER 'shop'@'%' IDENTIFIED BY '{pw}';")), "{log}");
    assert!(log.contains("GRANT ALL ON `shop`.* TO 'shop'@'%';"), "{log}");
    assert_eq!(ok(&["db", "env", "mysql", "shop"]), lines, "`db env` prints only the lines");
    assert!(fails(&["db", "user", "add", "mysql", "shop"]).contains("has an account shop already"));
    assert!(fails(&["db", "user", "add", "mysql", "Shop"]).contains("use lowercase letters"));
    assert!(fails(&["db", "user", "add", "mysql", "root"]).contains("one of the server's own accounts"));
    assert!(fails(&["db", "user", "add", "mysql", "x1", "--password", "short"]).contains("8 to 64"));

    // A second account, without a database, with a password of the user's own.
    let text = ok(&["db", "user", "add", "mysql", "blog", "--no-database", "--password", "blog-pass-1"]);
    assert!(!text.contains("DB_DATABASE") && text.contains("DB_PASSWORD=blog-pass-1"), "{text}");
    let list = ok(&["db", "user", "list", "mysql"]);
    for want in ["root", "none from this computer", "shop", "kept by Devid", "blog"] {
        assert!(list.contains(want), "{want}: {list}");
    }

    // New passwords: a generated one, and one of the user's own for the main account.
    let new = password_in(&ok(&["db", "user", "password", "mysql", "shop"]));
    assert_ne!(new, pw);
    assert!(calls(&home).contains(&format!("ALTER USER 'shop'@'%' IDENTIFIED BY '{new}';")));
    assert!(ok(&["db", "env", "mysql", "shop"]).contains(&format!("DB_PASSWORD={new}")));
    let main = ok(&["db", "env", "mysql"]);
    assert!(main.contains("DB_USERNAME=root\nDB_PASSWORD=\n") && !main.contains("DB_DATABASE"), "{main}");
    ok(&["db", "user", "password", "mysql", "root", "--password", "root-pass-1"]);
    assert!(calls(&home).contains("ALTER USER 'root'@'localhost' IDENTIFIED BY 'root-pass-1';"));
    assert!(ok(&["db", "env", "mysql"]).contains("DB_PASSWORD=root-pass-1"));
    assert!(fails(&["db", "user", "password", "mysql", "nobody"]).contains("has no account nobody"));

    // Removing an account keeps its database; the main account stays.
    ok(&["db", "user", "remove", "mysql", "shop"]);
    assert!(calls(&home).contains("DROP USER 'shop'@'%';"));
    assert!(!fs::read_to_string(home.join("data/mysql-8.4/accounts.toml")).unwrap().contains("[users.shop]"));
    assert!(fails(&["db", "user", "remove", "mysql", "root"]).contains("it stays"));
    ok(&["db", "create", "mysql", "news"]);
    assert!(calls(&home).contains("CREATE DATABASE `news`;"));

    // D-065: an account that may make databases named after it, for an app with one per tenant. The
    // `_` in its name is escaped, since `_` is a wildcard in a grant's database pattern.
    let text = ok(&["db", "user", "add", "mysql", "my_app", "--create-databases"]);
    assert!(text.contains("my_app may make and drop databases named my_app_…"), "{text}");
    let log = calls(&home);
    assert!(log.contains(r"GRANT ALL ON `my\_app\_%`.* TO 'my_app'@'%';"), "{log}");
    ok(&["db", "user", "create-databases", "mysql", "my_app", "off"]);
    assert!(calls(&home).contains(r"REVOKE IF EXISTS ALL ON `my\_app\_%`.* FROM 'my_app'@'%';"));
    ok(&["db", "user", "create-databases", "mysql", "my_app", "on"]);
    assert!(fails(&["db", "user", "create-databases", "mysql", "root", "on"]).contains("can make databases already"));
    assert!(fails(&["db", "user", "create-databases", "mysql", "nobody", "on"]).contains("has no account nobody"));

    // PostgreSQL: a role that owns its database; postgres needs no password from this computer.
    let text = ok(&["db", "user", "add", "pg", "shop"]);
    let pg_pw = password_in(&text);
    assert!(
        text.contains(&format!("DB_CONNECTION=pgsql\nDB_HOST=127.0.0.1\nDB_PORT={pg}\nDB_DATABASE=shop")),
        "{text}"
    );
    let log = calls(&home);
    assert!(log.contains("CREATE ROLE shop LOGIN PASSWORD") && log.contains(&format!("'{pg_pw}';")), "{log}");
    assert!(log.contains("CREATE DATABASE shop OWNER shop;"), "{log}");
    owner_only(&home.join("data/postgresql-18/accounts.toml"));
    // The main account is trusted from this computer, so Devid gives it none. Its name comes from the
    // daemon crate: written out next to this subcommand, secret scanners took it for a credential.
    let postgresql = devid_daemon::db::Engine::Postgresql;
    let refused = fails(&["db", "user", "password", postgresql.name(), devid_daemon::db::main_account(postgresql)]);
    assert!(refused.contains("needs no password"));
    ok(&["db", "user", "remove", "postgresql", "shop"]);
    let log = calls(&home);
    assert!(log.contains("REASSIGN OWNED BY shop TO postgres;") && log.contains("DROP ROLE shop;"), "{log}");
    // D-065: CREATEDB, so the account owns the databases it makes.
    let text = ok(&["db", "user", "add", "postgresql", "tenants", "--create-databases"]);
    assert!(text.contains("tenants may make databases, and owns the ones it makes"), "{text}");
    assert!(calls(&home).contains("CREATE ROLE tenants LOGIN CREATEDB PASSWORD"));
    ok(&["db", "user", "create-databases", "postgresql", "tenants", "off"]);
    assert!(calls(&home).contains("ALTER ROLE tenants NOCREATEDB;"));

    // MongoDB: the account lives in its database; the main account has a password.
    let text = ok(&["db", "user", "add", "mongodb", "shop"]);
    let m_pw = password_in(&text);
    assert!(text.contains(&format!("DB_URI=mongodb://shop:{m_pw}@127.0.0.1:{mongo}/shop?authSource=shop")), "{text}");
    assert!(calls(&home).contains("createUser({user: \"shop\""));
    let root_env = ok(&["db", "env", "mongodb"]);
    assert!(root_env.contains("DB_URI=mongodb://root:") && root_env.contains("/admin?authSource=admin"), "{root_env}");
    assert!(fails(&["db", "user", "add", "mongodb", "x2", "--no-database"]).contains("lives in a database"));
    assert!(fails(&["db", "user", "add", "mongodb", "x3", "--create-databases"]).contains("cannot be given that"));
    assert!(!calls(&home).contains("createUser({user: \"x3\""), "nothing is made");

    // Another port: the server restarts there, and the `.env` lines follow.
    let port = free_tcp_port();
    let before = pid_of(&home, "mysql");
    assert!(ok(&["db", "port", "mysql", &port.to_string()]).contains(&format!("runs on 127.0.0.1:{port} now")));
    wait_for("mysql on its new port", || {
        let d = database(&home, "mysql");
        d["port"] == port && d["state"] == "running" && d["pid"].as_u64() != Some(before)
    });
    assert!(ok(&["db", "env", "mysql", "blog"]).contains(&format!("DB_PORT={port}")));
    assert!(ok(&["db", "port", "mysql", &port.to_string()]).contains("on port"), "the same port changes nothing");
    assert!(fails(&["db", "port", "mysql", &pg.to_string()]).contains("the port of Devid's PostgreSQL"));
    assert!(fails(&["db", "port", "mysql", "80"]).contains("from 1024"));
    let busy = TcpListener::bind("127.0.0.1:0").unwrap();
    assert!(fails(&["db", "port", "mysql", &busy.local_addr().unwrap().port().to_string()]).contains("is in use"));

    // Removing a series: never the one in use; its data stays unless asked.
    assert!(fails(&["db", "remove", "mysql", "8.4"]).contains("in use"));
    ok(&["db", "stop", "mysql"]);
    assert!(ok(&["db", "remove", "mysql", "8.4"]).contains("its data stays in"));
    assert!(!home.join("db/mysql-8.4").exists() && home.join("data/mysql-8.4/mysql").is_dir());
    assert!(fails(&["db", "remove", "mysql", "8.4"]).contains("not installed"));
    assert!(fails(&["db", "remove", "mysql", "../../x"]).contains("not installed"));
    daemon.stop();
    fs::remove_dir_all(&root).unwrap();
}

/// Phase 22 (D-073): Valkey has no accounts and no databases to make. It has a memory limit that changes
/// without a restart, `.env` lines for a site, and it says why it cannot start.
#[test]
fn valkey_memory_env_lines_and_damaged_data() {
    let (root, home, [my, .., port], env) = setup("devid-db-valkey");
    let command = |name: &str| home.join(format!("bin/{name}{}", std::env::consts::EXE_SUFFIX));
    fs::create_dir_all(home.join("bin")).unwrap();
    fs::write(command("devid"), "").unwrap();
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let daemon = start_daemon_env(&home, &env);
    let ok = |args: &[&str]| {
        let o = devid(&home, args);
        assert!(o.status.success(), "{args:?}: {}", stderr(&o));
        out(&o)
    };
    let fails = |args: &[&str]| {
        let o = devid(&home, args);
        assert!(!o.status.success(), "{args:?} should fail: {}", out(&o));
        stderr(&o)
    };

    // Off until it is started; Redis' name works too, and nothing takes over Redis' own command.
    assert_eq!(database(&home, "valkey")["state"], "off");
    // What the app says before that: the build it would download, and that there is nothing to look at.
    let offered = request_json(&home, r#"{"cmd":"db_list","available":true}"#);
    assert_eq!(offered["builds"]["valkey"]["version"], "9.1.5", "{offered}");
    assert!(offered["builds"]["valkey"]["size"].as_u64().is_some_and(|n| n > 0), "{offered}");
    let look = request_json(&home, r#"{"cmd":"valkey_browse"}"#);
    assert!(look["error"].as_str().is_some_and(|e| e.contains("Valkey is not on")), "{look}");
    let text = ok(&["db", "start", "redis"]);
    assert!(text.contains(&format!("Valkey 9.1.5 runs on 127.0.0.1:{port}")), "{text}");
    let log = calls(&home);
    assert!(log.contains(&format!("valkey-server --bind 127.0.0.1 --port {port} ")), "{log}");
    assert!(log.contains("--save 300 1 --maxmemory-policy volatile-lru"), "{log}");
    assert!(command("valkey-cli").is_file() && !command("redis-cli").exists() && !command("valkey-server").exists());

    // Its memory limit: a new one needs no restart, and the next start keeps it.
    let pid = pid_of(&home, "valkey");
    assert_eq!(ok(&["db", "memory", "valkey"]), "Valkey keeps at most 128 MB; it holds 1 MB\n");
    let text = ok(&["db", "memory", "valkey", "256"]);
    assert_eq!(text, "Valkey keeps at most 256 MB now, without a restart; it holds 1 MB\n");
    assert_eq!(pid_of(&home, "valkey"), pid, "the same server");
    assert!(ok(&["db"]).contains("memory: 1 MB of 256 MB"), "{}", ok(&["db"]));
    assert!(fails(&["db", "memory", "valkey", "8"]).contains("from 32 to 8192 MB"));
    assert!(fails(&["db", "memory", "mysql", "256"]).contains("only Valkey has a memory limit"));

    // The lines of a site: the one of this folder, or the named one. No accounts, no databases.
    let blog = root.join("sites/blog");
    fs::create_dir_all(blog.join("app")).unwrap();
    ok(&["link", "--path", blog.to_str().unwrap()]);
    let here = std::process::Command::new(BIN)
        .args(["db", "env", "valkey"])
        .env("DEVID_HOME", &home)
        .current_dir(blog.join("app"))
        .output()
        .unwrap();
    let lines = out(&here);
    assert!(lines.starts_with(&format!("REDIS_CLIENT=phpredis\nREDIS_HOST=127.0.0.1\nREDIS_PORT={port}\n")), "{lines}");
    assert!(lines.contains("\nREDIS_PREFIX=blog:\nHORIZON_PREFIX=blog:horizon:\n"), "{lines}");
    assert_eq!(stderr(&here), "", "no hint about DB_DATABASE");
    assert_eq!(ok(&["db", "env", "valkey", "blog"]), lines);
    assert!(fails(&["db", "env", "valkey"]).contains("name the site"));
    assert!(fails(&["db", "env", "valkey", "Blog App"]).contains("use a site's name"));
    for args in [&["db", "user", "add", "valkey", "blog"][..], &["db", "user", "list", "valkey"]] {
        assert!(fails(args).contains("Valkey has no accounts"), "{args:?}");
    }
    assert!(fails(&["db", "create", "valkey", "blog"]).contains("Valkey has no databases to make"));

    // A save that failed is a warning, not a stop.
    fs::write(home.join("valkey-cannot-save"), "").unwrap();
    assert!(ok(&["db"]).contains("warning: Valkey could not save its data"), "{}", ok(&["db"]));
    fs::remove_file(home.join("valkey-cannot-save")).unwrap();
    assert!(!ok(&["db"]).contains("warning"));

    // Another port, which Laravel reads from a line of its own.
    let port = free_tcp_port();
    let text = ok(&["db", "port", "valkey", &port.to_string()]);
    assert!(text.contains(&format!("runs on 127.0.0.1:{port} now; update REDIS_PORT")), "{text}");
    assert!(fails(&["db", "port", "valkey", &my.to_string()]).contains("the port of Devid's MySQL"));

    // With the daemon it stops, saves and comes back, and the files of a save cut off are gone.
    let pid = pid_of(&home, "valkey");
    let data = home.join("data").join("valkey-9.1");
    daemon.stop();
    assert!(!alive(pid), "the daemon stopped it");
    assert_eq!(fs::read_to_string(data.join("dump.rdb")).unwrap(), "saved");
    fs::write(data.join("temp-4242.rdb"), "half").unwrap();
    let daemon = start_daemon_env(&home, &env);
    wait_for("valkey again", || database(&home, "valkey")["state"] == "running");
    assert!(!data.join("temp-4242.rdb").exists());
    assert!(ok(&["db", "memory", "valkey"]).contains("at most 256 MB"));

    // Data it cannot read: the reason and the file to move away, which then helps.
    ok(&["db", "stop", "valkey"]);
    fs::write(data.join("dump.rdb"), "damaged").unwrap();
    let text = fails(&["db", "start", "valkey"]);
    assert!(text.contains("cannot read its saved data") && text.contains("dump.rdb is damaged"), "{text}");
    fs::remove_file(data.join("dump.rdb")).unwrap();
    ok(&["db", "start", "valkey"]);
    ok(&["db", "stop", "valkey"]);
    assert!(ok(&["db", "remove", "valkey", "9.1"]).contains("its data stays in"));
    assert!(data.is_dir() && !command("valkey-cli").exists());
    daemon.stop();
    fs::remove_dir_all(&root).unwrap();
}
