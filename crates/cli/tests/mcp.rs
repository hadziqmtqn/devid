//! `devid mcp` end to end (D-067): an agent's side of the pipe, against a test daemon. Both kinds
//! of client, the read tools, and the process ending when its stdin closes or its agent dies.

mod common;

use common::*;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

/// `devid mcp` as an agent starts it: stdin and stdout are pipes, the working folder is the
/// project's, and HOME is a temporary folder.
struct Agent {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: mpsc::Receiver<Value>,
    next_id: u64,
}

impl Agent {
    fn start(root: &Path, home: &Path, cwd: &Path) -> Agent {
        Agent::start_with(root, home, cwd, &[])
    }

    /// Start `devid mcp` with more arguments, such as `--allow-changes`.
    fn start_with(root: &Path, home: &Path, cwd: &Path, more: &[&str]) -> Agent {
        let mut child = Command::new(BIN)
            .arg("mcp")
            .args(more)
            .env("DEVID_HOME", home)
            .env("HOME", root)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                // Nothing but MCP messages may reach stdout.
                let msg: Value =
                    serde_json::from_str(&line).unwrap_or_else(|e| panic!("not JSON on stdout: {line} ({e})"));
                if tx.send(msg).is_err() {
                    break;
                }
            }
        });
        Agent { stdin: child.stdin.take(), child, lines, next_id: 0 }
    }

    fn send(&mut self, msg: Value) {
        writeln!(self.stdin.as_mut().unwrap(), "{msg}").unwrap();
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        let msg = self.lines.recv_timeout(Duration::from_secs(10)).expect("an answer from devid mcp");
        assert_eq!(msg["id"], id, "{msg}");
        msg
    }

    /// Open as a client on the handshake revisions does.
    fn handshake(&mut self) {
        let params = json!({"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}});
        assert_eq!(self.ask("initialize", params)["result"]["protocolVersion"], "2025-11-25");
        self.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    }

    /// A tool's result.
    fn call(&mut self, name: &str, args: Value) -> Value {
        let msg = self.ask("tools/call", json!({"name": name, "arguments": args}));
        msg["result"].clone()
    }

    /// Close stdin, as an agent does when it stops a server, and return how long the process took
    /// to end.
    fn close(&mut self) -> Duration {
        let start = Instant::now();
        drop(self.stdin.take());
        while self.child.try_wait().unwrap().is_none() {
            assert!(start.elapsed() < Duration::from_secs(5), "devid mcp still runs 5 s after its stdin closed");
            std::thread::sleep(Duration::from_millis(2));
        }
        start.elapsed()
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn read_tools_for_both_kinds_of_client() {
    let root = temp_root("devid-mcp-it");
    let home = root.join("home");
    let project = root.join("projects/blog");
    let elsewhere = root.join("other/shop");
    for dir in [project.join("public/css"), elsewhere.clone(), home.join("log")] {
        fs::create_dir_all(dir).unwrap();
    }
    let b84 = fake_build(&root, "8.4");
    let daemon = start_daemon(&home);
    assert!(devid(&home, &["php", "install", "8.4", "--from", b84.to_str().unwrap()]).status.success());
    assert!(devid(&home, &["php", "use", "8.4"]).status.success());
    assert!(devid(&home, &["link", "--path", project.to_str().unwrap()]).status.success());
    let log: String = (1..=300).map(|i| format!("line {i}\n")).collect();
    fs::write(home.join("log/test.log"), log).unwrap();

    // A handshake client, working in a subfolder of the project.
    let mut agent = Agent::start(&root, &home, &project.join("public/css"));
    agent.handshake();
    let tools = agent.ask("tools/list", json!({}))["result"]["tools"].clone();
    let names: Vec<&str> = tools.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            "status",
            "sites",
            "site",
            "php_versions",
            "php_extensions",
            "node_versions",
            "logs",
            "read_log",
            "databases",
            "db_accounts",
            "db_env",
            "mail",
            "mail_message",
            "new_templates"
        ]
    );

    let status = agent.call("status", json!({}));
    assert_eq!(status["isError"], false, "{status}");
    assert_eq!(status["structuredContent"]["version"], env!("CARGO_PKG_VERSION"));
    let text: Value = serde_json::from_str(status["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(text, status["structuredContent"], "the text holds the same JSON");

    let site = agent.call("site", json!({}))["structuredContent"].clone();
    assert_eq!(site["served"], true);
    assert_eq!(site["site"]["name"], "blog");
    assert_eq!(site["site"]["url"], format!("https://blog.test:{TEST_HTTPS_PORT}"));
    assert_eq!(site["site"]["subdomains"], format!("https://*.blog.test:{TEST_HTTPS_PORT}"));
    assert_eq!(site["site"]["php"], "8.4");
    assert_eq!(agent.call("sites", json!({}))["structuredContent"]["sites"][0]["name"], "blog");
    assert_eq!(agent.call("php_versions", json!({}))["structuredContent"]["php"][0]["version"], "8.4");
    let ext = agent.call("php_extensions", json!({}));
    assert_eq!(ext["isError"], false, "{ext}");
    assert_eq!(ext["structuredContent"]["version"], "8.4", "the site's PHP");

    let node = agent.call("node_versions", json!({}))["structuredContent"].clone();
    assert_eq!((&node["installed"], &node["series"]), (&json!([]), &json!(["22", "24", "26"])), "{node}");
    assert!(node["terminal"]["yarn"].is_object(), "{node}");

    let logs = agent.call("logs", json!({}))["structuredContent"]["logs"].clone();
    assert!(logs.as_array().unwrap().iter().any(|l| l["name"] == "test.log"), "{logs}");
    let log = agent.call("read_log", json!({"name": "test.log"}))["structuredContent"].clone();
    assert_eq!(log["lines"], 200);
    assert!(log["text"].as_str().unwrap().starts_with("line 101\n"), "{log}");
    assert!(log["note"].is_string(), "says the start was left out");
    let all = agent.call("read_log", json!({"name": "test.log", "lines": 1000}))["structuredContent"].clone();
    assert_eq!(all["lines"], 300);
    assert!(all.get("note").is_none());

    // Devid's databases, none of which has run here, and Mail, which is off.
    let dbs = agent.call("databases", json!({}))["structuredContent"]["databases"].clone();
    let engines: Vec<&str> = dbs.as_array().unwrap().iter().map(|d| d["engine"].as_str().unwrap()).collect();
    assert_eq!(engines, ["mysql", "mariadb", "postgresql", "mongodb", "valkey"], "{dbs}");
    let env = agent.call("db_env", json!({"engine": "mysql"}));
    assert_eq!(env["isError"], true, "{env}");
    assert!(env["content"][0]["text"].as_str().unwrap().contains("has not run yet"), "{env}");
    let redis = agent.call("db_accounts", json!({"engine": "redis"}));
    assert_eq!(redis["isError"], true, "{redis}");
    assert!(redis["content"][0]["text"].as_str().unwrap().contains("Valkey has no accounts"), "{redis}");
    let mail = agent.call("mail", json!({}));
    assert_eq!(mail["isError"], true, "{mail}");
    assert!(mail["content"][0]["text"].as_str().unwrap().contains("Mail is off"), "{mail}");
    let templates = agent.call("new_templates", json!({}))["structuredContent"]["templates"].clone();
    assert!(templates.as_array().unwrap().iter().any(|t| t["template"] == "laravel"), "{templates}");
    assert!(templates.as_array().unwrap().iter().any(|t| t["pms"][1] == "pnpm"), "{templates}");

    let nameless = agent.call("read_log", json!({}));
    assert_eq!(nameless["isError"], true, "a tool's failure, for the agent to read");
    let unknown = agent.ask("tools/call", json!({"name": "nope"}));
    assert_eq!(unknown["error"]["code"], -32602);
    assert!(agent.close() < Duration::from_secs(1));

    // A 2026-07-28 client, with no handshake, in a folder Devid does not serve.
    let meta = json!({"io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientCapabilities": {}});
    let mut agent = Agent::start(&root, &home, &elsewhere);
    let discover = agent.ask("server/discover", json!({"_meta": meta}))["result"].clone();
    assert_eq!(discover["resultType"], "complete");
    assert_eq!(discover["supportedVersions"][0], "2026-07-28");
    let list = agent.ask("tools/list", json!({"_meta": meta}))["result"].clone();
    assert_eq!(list["tools"].as_array().unwrap().len(), 14);
    let site = agent.ask("tools/call", json!({"name": "site", "_meta": meta}))["result"].clone();
    assert_eq!(site["resultType"], "complete");
    assert_eq!(site["structuredContent"]["served"], false);
    assert_eq!(site["structuredContent"]["if_linked"]["host"], "shop.test");
    drop(agent);
    daemon.stop();
}

#[test]
fn change_tools_only_with_allow_changes() {
    let root = temp_root("devid-mcp-changes");
    let home = root.join("home");
    let project = root.join("projects/shop");
    fs::create_dir_all(project.join("public")).unwrap();
    let b84 = fake_build(&root, "8.4");
    let daemon = start_daemon(&home);
    assert!(devid(&home, &["php", "install", "8.4", "--from", b84.to_str().unwrap()]).status.success());
    assert!(devid(&home, &["php", "use", "8.4"]).status.success());

    // Without the flag: the read tools only, and a change tool is unknown.
    let mut agent = Agent::start(&root, &home, &project);
    agent.handshake();
    assert_eq!(agent.ask("tools/list", json!({}))["result"]["tools"].as_array().unwrap().len(), 14);
    let refused = agent.ask("tools/call", json!({"name": "link", "arguments": {}}));
    assert_eq!(refused["error"]["code"], -32602, "{refused}");
    assert_eq!(agent.call("site", json!({}))["structuredContent"]["served"], false, "nothing was linked");
    drop(agent);

    // With it: the agent serves the folder it works in and pins its PHP.
    let mut agent = Agent::start_with(&root, &home, &project, &["--allow-changes"]);
    agent.handshake();
    let tools = agent.ask("tools/list", json!({}))["result"]["tools"].clone();
    assert_eq!(tools.as_array().unwrap().len(), 24);
    let clear = tools.as_array().unwrap().iter().find(|t| t["name"] == "mail_clear").unwrap();
    assert_eq!(clear["annotations"]["destructiveHint"], true);
    let linked = agent.call("link", json!({}));
    assert_eq!(linked["isError"], false, "{linked}");
    let site = agent.call("site", json!({}))["structuredContent"].clone();
    assert_eq!(site["served"], true, "{site}");
    assert_eq!(site["site"]["name"], "shop");
    let pinned = agent.call("isolate", json!({"version": "8.4"}));
    assert_eq!(pinned["isError"], false, "{pinned}");
    let unknown = agent.call("isolate", json!({"version": "7.4"}));
    assert_eq!(unknown["isError"], true, "the daemon's refusal reaches the agent: {unknown}");
    assert!(agent.close() < Duration::from_secs(1));
    daemon.stop();
}

#[test]
fn a_stopped_daemon_is_the_tools_failure() {
    let root = temp_root("devid-mcp-nodaemon");
    let home = root.join("home");
    fs::create_dir_all(&home).unwrap();
    let mut agent = Agent::start(&root, &home, &root);
    agent.handshake();
    let status = agent.call("status", json!({}));
    assert_eq!(status["isError"], true);
    assert!(status["content"][0]["text"].as_str().unwrap().contains("daemon is not running"), "{status}");
}

#[test]
fn ends_when_its_stdin_closes_even_during_a_call() {
    let root = temp_root("devid-mcp-eof");
    let home = root.join("home");
    fs::create_dir_all(home.join("run")).unwrap();
    let mut agent = Agent::start(&root, &home, &root);
    agent.handshake();
    let idle = agent.close();
    assert!(idle < Duration::from_secs(1), "idle: {idle:?}");

    // A daemon that takes the call and never answers it: the call is in flight when stdin closes.
    let daemon = devid_daemon::sys::Listener::bind(home.join("run").join("devid.sock")).unwrap();
    let mut agent = Agent::start(&root, &home, &root);
    agent.handshake();
    agent.send(json!({"jsonrpc": "2.0", "id": 99, "method": "tools/call", "params": {"name": "status"}}));
    let _call = daemon.incoming().next().unwrap().unwrap();
    let busy = agent.close();
    assert!(busy < Duration::from_secs(1), "with a call in flight: {busy:?}");
}

/// Whether a process exists and is not a zombie.
#[cfg(unix)]
fn running(pid: &str) -> bool {
    let out = Command::new("ps").args(["-o", "stat=", "-p", pid]).output().unwrap();
    let stat = String::from_utf8_lossy(&out.stdout);
    !stat.trim().is_empty() && !stat.trim().starts_with('Z')
}

/// A stand-in agent made of a shell, a fifo and SIGKILL, which only Unix has.
#[cfg(unix)]
#[test]
fn ends_when_its_agent_is_killed() {
    let root = temp_root("devid-mcp-kill");
    let home = root.join("home");
    fs::create_dir_all(&home).unwrap();
    // A stand-in agent: a shell that holds the only write end of devid mcp's stdin, as an agent
    // holds its pipe, and has a child of its own that got no copy of it (3>&-), as an agent's
    // pipes are close-on-exec. Then the shell is killed with SIGKILL.
    let script = r#"mkfifo "$2"
"$1" mcp < "$2" &
mcp=$!
exec 3>"$2"
sleep 600 3>&- &
echo "$mcp $!"
wait"#;
    let mut agent = Command::new("sh")
        .args(["-c", script, "sh", BIN, root.join("pipe").to_str().unwrap()])
        .env("DEVID_HOME", &home)
        .env("HOME", &root)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut pids = String::new();
    BufReader::new(agent.stdout.take().unwrap()).read_line(&mut pids).unwrap();
    let (mcp, sleep) = pids.trim().split_once(' ').unwrap();
    assert!(running(mcp), "devid mcp waits for its agent");

    agent.kill().unwrap();
    agent.wait().unwrap();
    let start = Instant::now();
    while running(mcp) {
        assert!(start.elapsed() < Duration::from_secs(5), "devid mcp outlived its agent");
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = Command::new("kill").arg(sleep).status();
    assert!(start.elapsed() < Duration::from_secs(1), "{:?}", start.elapsed());
}

/// MCP code reaches the daemon only through `protocol::request` and has no platform code of its
/// own, so Phase 17's transport serves it on Windows unchanged (D-067).
#[test]
fn mcp_code_has_no_platform_code() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/mcp");
    let banned =
        ["libc", "std::os::", "cfg(unix)", "cfg(windows)", "cfg(target_os", "UnixStream", ".socket()", "sigaction"];
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let text = fs::read_to_string(&path).unwrap();
        for word in banned {
            assert!(!text.contains(word), "{} has {word:?}", path.display());
        }
    }
}

/// A stand-in for `claude` or `codex`: `mcp add` keeps one entry and refuses a second, as Claude
/// Code does; `mcp remove` fails when there is nothing to remove. Every call is logged.
#[cfg(unix)]
fn stand_in(bin: &Path, name: &str) {
    let script = format!(
        r#"#!/bin/sh
dir="$(dirname "$0")"
echo "$*" >> "$dir/{name}.log"
entry="$dir/{name}.entry"
case "$1 $2" in
  "mcp add") [ -f "$entry" ] && {{ echo "MCP server devid already exists" >&2; exit 1; }}; echo "$*" > "$entry"; echo "Added devid" ;;
  "mcp remove") [ -f "$entry" ] || {{ echo "No MCP server named devid" >&2; exit 1; }}; rm "$entry"; echo "Removed devid" ;;
  *) exit 2 ;;
esac
"#
    );
    let path = bin.join(name);
    fs::write(&path, script).unwrap();
    assert!(Command::new("chmod").arg("+x").arg(&path).status().unwrap().success());
}

/// The agents' stand-ins are shell scripts on PATH. On Windows, finding `claude` and `codex` (npm
/// puts `.cmd` files on PATH) comes with the app's AI Agents page there (W5).
#[cfg(unix)]
#[test]
fn adding_devid_to_agents_with_their_own_commands() {
    let root = temp_root("devid-mcp-agents");
    let (home, bin) = (root.join("home"), root.join("agents-bin"));
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&bin).unwrap();
    stand_in(&bin, "claude");
    stand_in(&bin, "codex");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let run = |args: &[&str]| {
        let out = Command::new(BIN)
            .args(args)
            .env("DEVID_HOME", &home)
            .env("HOME", &root)
            .env("PATH", &path)
            .output()
            .unwrap();
        (
            out.status.success(),
            format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)),
        )
    };
    let entry = |name: &str| fs::read_to_string(bin.join(format!("{name}.entry"))).ok();
    let record =
        || fs::read_to_string(home.join("mcp-agents.json")).ok().map(|s| serde_json::from_str::<Value>(&s).unwrap());

    let (ok, out) = run(&["mcp", "agents", "--json"]);
    assert!(ok, "{out}");
    let listed: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(listed["agents"][0]["command"], bin.join("claude").display().to_string());
    assert_eq!(listed["agents"][0]["added"], false);
    assert_eq!(listed["json_clients"][0]["json"]["mcpServers"]["devid"]["args"], json!(["mcp"]));
    assert_eq!(listed["json_clients"][1]["json"]["servers"]["devid"]["type"], "stdio", "VS Code's own key");

    // Added read-only: the agent's own command, with DEVID_HOME since this Devid runs from one.
    let (ok, out) = run(&["mcp", "add", "claude"]);
    assert!(ok, "{out}");
    let added = entry("claude").unwrap();
    let want = format!("mcp add --scope user devid -e DEVID_HOME={} -- ", home.display());
    assert!(added.starts_with(&want), "{added}");
    assert!(added.trim_end().ends_with("/devid mcp"), "{added}");
    assert_eq!(record().unwrap()["claude"]["allow_changes"], false);

    // Adding again switches the flag: Devid removes its entry first, which the agent requires.
    let (ok, out) = run(&["mcp", "add", "claude", "--allow-changes"]);
    assert!(ok, "{out}");
    assert!(entry("claude").unwrap().trim_end().ends_with("/devid mcp --allow-changes"));
    assert_eq!(record().unwrap()["claude"]["allow_changes"], true);
    let (ok, out) = run(&["mcp", "add", "codex"]);
    assert!(ok, "{out}");
    assert!(entry("codex").unwrap().starts_with(&format!("mcp add devid --env DEVID_HOME={} -- ", home.display())));
    let (_, out) = run(&["mcp", "agents"]);
    assert!(out.contains("added, its tools may change things") && out.contains("added, its tools only read"), "{out}");

    // One agent out; then uninstall's dry run names the other, and `remove` with no agent takes it out.
    let (ok, out) = run(&["mcp", "remove", "codex"]);
    assert!(ok && out.contains("removed Devid from Codex"), "{out}");
    assert!(entry("codex").is_none());
    assert!(record().unwrap().get("codex").is_none());
    let (ok, out) = run(&["uninstall", "--dry-run"]);
    assert!(ok, "{out}");
    assert!(out.contains("remove Devid from Claude Code, with their own commands"), "{out}");
    assert!(entry("claude").is_some(), "a dry run changes nothing");
    let (ok, out) = run(&["mcp", "remove"]);
    assert!(ok && out.contains("removed Devid from Claude Code"), "{out}");
    assert!(entry("claude").is_none());
    assert!(record().is_none(), "the record goes once it is empty");
    let (_, out) = run(&["uninstall", "--dry-run"]);
    assert!(!out.contains("remove Devid from"), "nothing left to remove: {out}");

    // Clients Devid does not add itself to, and an agent that is not installed.
    let (ok, out) = run(&["mcp", "add", "cursor"]);
    assert!(!ok && out.contains("devid mcp agents"), "{out}");
    fs::remove_file(bin.join("codex")).unwrap();
    let (ok, out) = run(&["mcp", "add", "codex"]);
    assert!(!ok && out.contains("`codex`, is not on PATH"), "{out}");

    // Claude Code's own installer puts it in ~/.local/bin, which may not be on PATH; PATH comes first.
    let local = root.join(".local/bin");
    fs::create_dir_all(&local).unwrap();
    stand_in(&local, "claude");
    let command = || {
        let (_, out) = run(&["mcp", "agents", "--json"]);
        serde_json::from_str::<Value>(&out).unwrap()["agents"][0]["command"].clone()
    };
    assert_eq!(command(), bin.join("claude").display().to_string());
    fs::remove_file(bin.join("claude")).unwrap();
    assert_eq!(command(), local.join("claude").display().to_string());
    let (ok, out) = run(&["mcp", "add", "claude"]);
    assert!(ok && local.join("claude.entry").is_file(), "{out}");
}
