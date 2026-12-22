//! Adding Devid to AI agents (D-067): `devid mcp add`, `remove` and `agents`, and `devid
//! uninstall`'s part. Devid runs each agent's own command (`claude mcp add`, `codex mcp add`) and
//! never opens an agent's config file; for the clients that have no such command it prints the
//! JSON to paste. What it added is kept in `<Devid's home>/mcp-agents.json`, so `remove` and
//! `uninstall` take out Devid's own entries and nothing else.

use devid_daemon::paths::Paths;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The name Devid's entry has in every agent.
const NAME: &str = "devid";
const RECORD: &str = "mcp-agents.json";

/// An agent with a command of its own to add and remove MCP servers.
#[derive(Debug)]
struct Agent {
    key: &'static str,
    label: &'static str,
    program: &'static str,
}

const AGENTS: [Agent; 2] = [
    Agent { key: "claude", label: "Claude Code", program: "claude" },
    Agent { key: "codex", label: "Codex", program: "codex" },
];

/// Clients that read a JSON file the user edits: where it is, and the key its servers go under.
const JSON_CLIENTS: [(&str, &str, &str, &str); 3] = [
    ("cursor", "Cursor", "~/.cursor/mcp.json, or .cursor/mcp.json in a project", "mcpServers"),
    ("vscode", "VS Code", ".vscode/mcp.json in a project, or MCP: Open User Configuration", "servers"),
    (
        "claude_desktop",
        "Claude Desktop",
        "Settings → Developer → Edit Config (claude_desktop_config.json)",
        "mcpServers",
    ),
];

fn agent(key: &str) -> Result<&'static Agent, String> {
    AGENTS.iter().find(|a| a.key == key).ok_or_else(|| {
        format!("Devid adds itself to claude (Claude Code) and codex (Codex), not {key}; `devid mcp agents` shows the JSON for the others")
    })
}

/// `devid mcp add <agent>`: run the agent's own command to add Devid, replacing an entry named
/// `devid` that is already there, so adding again also switches `--allow-changes`.
pub fn add(paths: &Paths, key: &str, allow_changes: bool) -> Result<(), String> {
    let a = agent(key)?;
    let program = find_program(a.program).ok_or_else(|| {
        format!(
            "{}'s command, `{}`, is not on PATH; install {} first, then run this again",
            a.label, a.program, a.label
        )
    })?;
    // `remove` fails when there is nothing to remove, which is fine here.
    let _ = Command::new(&program).args(remove_args(a)).output();
    let args = add_args(a, &server(paths, allow_changes)?, &env(paths));
    run(&program, &args)?;
    let mut record = read_record(paths);
    record.insert(a.key.into(), json!({"allow_changes": allow_changes}));
    write_record(paths, &record)?;
    let tools = match allow_changes {
        false => format!("its tools only read; `devid mcp add {} --allow-changes` lets them change things", a.key),
        true => "its tools may also change things (serve folders, Xdebug, dev servers, databases, new projects)".into(),
    };
    println!("added Devid to {}: {tools}", a.label);
    Ok(())
}

/// `devid mcp remove [agent]`: take Devid out of one agent, or out of every agent it was added to.
pub fn remove(paths: &Paths, key: Option<&str>) -> Result<(), String> {
    let keys: Vec<String> = match key {
        Some(k) => vec![agent(k)?.key.to_string()],
        None => read_record(paths).keys().cloned().collect(),
    };
    if keys.is_empty() {
        println!("Devid has not added itself to any agent; `devid mcp agents` lists them");
        return Ok(());
    }
    for k in keys {
        println!("{}", remove_one(paths, agent(&k)?)?);
    }
    Ok(())
}

/// `devid uninstall`'s part: the agents Devid was added to, by name, or None.
pub fn recorded(paths: &Paths) -> Option<String> {
    let record = read_record(paths);
    let labels: Vec<&str> = AGENTS.iter().filter(|a| record.contains_key(a.key)).map(|a| a.label).collect();
    (!labels.is_empty()).then(|| labels.join(" and "))
}

/// Take Devid out of every agent it was added to, for `devid uninstall`; what happened, in a line.
pub fn remove_recorded(paths: &Paths) -> Result<String, String> {
    let keys: Vec<String> = read_record(paths).keys().cloned().collect();
    let mut done = Vec::new();
    for k in keys {
        if let Ok(a) = agent(&k) {
            done.push(remove_one(paths, a)?);
        }
    }
    Ok(done.join("; "))
}

fn remove_one(paths: &Paths, a: &Agent) -> Result<String, String> {
    let said = match find_program(a.program) {
        Some(program) => {
            let out = Command::new(&program)
                .args(remove_args(a))
                .output()
                .map_err(|e| format!("{}: {e}", program.display()))?;
            match out.status.success() {
                true => format!("removed Devid from {}", a.label),
                false => format!("{} had no entry named {NAME}", a.label),
            }
        }
        None => format!("{}'s `{}` is no longer on PATH, so there was nothing to remove", a.label, a.program),
    };
    let mut record = read_record(paths);
    if record.remove(a.key).is_some() {
        write_record(paths, &record)?;
    }
    Ok(said)
}

/// `devid mcp agents`: each client, whether Devid can add itself to it, what it added, and the
/// JSON for the clients that take a file.
pub fn agents(paths: &Paths, as_json: bool) -> Result<(), String> {
    let record = read_record(paths);
    let server = server(paths, false)?;
    let list: Vec<Value> = AGENTS
        .iter()
        .map(|a| {
            let added = record.get(a.key);
            json!({
                "agent": a.key,
                "label": a.label,
                "command": find_program(a.program).map(|p| p.display().to_string()),
                "added": added.is_some(),
                "allow_changes": added.is_some_and(|v| v["allow_changes"] == true),
            })
        })
        .collect();
    let others: Vec<Value> = JSON_CLIENTS
        .iter()
        .map(|(key, label, place, servers)| {
            let mut entry = json!({"command": server[0], "args": server[1..]});
            if *key == "vscode" {
                entry["type"] = "stdio".into();
            }
            if let Some((k, v)) = env(paths).first() {
                entry["env"] = json!({ k: v });
            }
            json!({"client": key, "label": label, "file": place, "json": {*servers: {NAME: entry}}})
        })
        .collect();
    if as_json {
        let v = json!({"agents": list, "json_clients": others});
        println!("{}", serde_json::to_string_pretty(&v).expect("JSON serializes"));
        return Ok(());
    }
    for a in &list {
        let label = a["label"].as_str().unwrap_or_default();
        let state = match (a["command"].as_str(), a["added"] == true) {
            (None, _) => "not installed".to_string(),
            (Some(_), false) => format!("not added; `devid mcp add {}`", a["agent"].as_str().unwrap_or_default()),
            (Some(_), true) if a["allow_changes"] == true => "added, its tools may change things".into(),
            (Some(_), true) => "added, its tools only read".into(),
        };
        println!("{label:<15} {state}");
    }
    for c in &others {
        let json = serde_json::to_string_pretty(&c["json"]).expect("JSON serializes");
        println!("\n{} ({}):\n{json}", c["label"].as_str().unwrap_or_default(), c["file"].as_str().unwrap_or_default());
    }
    println!("\nAdd \"--allow-changes\" after \"mcp\" in args to let a client's tools change things.");
    Ok(())
}

/// The command an agent runs: Devid's installed binary, by its absolute path, since an app opened
/// from the Dock or the Start menu does not get the shell's PATH (D-053).
fn server(paths: &Paths, allow_changes: bool) -> Result<Vec<String>, String> {
    let installed = devid_daemon::install::installed_bin(paths);
    let bin = match installed.is_file() {
        true => installed,
        false => std::env::current_exe().map_err(|e| format!("Devid's own path: {e}"))?,
    };
    let mut cmd = vec![bin.display().to_string(), "mcp".to_string()];
    if allow_changes {
        cmd.push("--allow-changes".into());
    }
    Ok(cmd)
}

/// DEVID_HOME, when this Devid runs from one (a second install, or a test), so the agent's
/// `devid mcp` reaches the same daemon.
fn env(paths: &Paths) -> Vec<(String, String)> {
    match std::env::var_os("DEVID_HOME") {
        Some(h) if !h.is_empty() => vec![("DEVID_HOME".into(), paths.home.display().to_string())],
        _ => Vec::new(),
    }
}

fn add_args(a: &Agent, server: &[String], env: &[(String, String)]) -> Vec<String> {
    let mut args: Vec<String> = match a.key {
        "claude" => ["mcp", "add", "--scope", "user", NAME].map(String::from).to_vec(),
        _ => ["mcp", "add", NAME].map(String::from).to_vec(),
    };
    // Claude Code's -e takes several values, so it goes last, right before `--`.
    for (k, v) in env {
        args.push(if a.key == "claude" { "-e" } else { "--env" }.into());
        args.push(format!("{k}={v}"));
    }
    args.push("--".into());
    args.extend(server.iter().cloned());
    args
}

fn remove_args(a: &Agent) -> Vec<String> {
    match a.key {
        "claude" => ["mcp", "remove", "--scope", "user", NAME].map(String::from).to_vec(),
        _ => ["mcp", "remove", NAME].map(String::from).to_vec(),
    }
}

/// Run an agent's command, printing it and what it said; its failure is the error.
fn run(program: &Path, args: &[String]) -> Result<(), String> {
    let name = program.file_name().map_or_else(|| program.display().to_string(), |n| n.to_string_lossy().into());
    println!("$ {name} {}", args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" "));
    let mut cmd = Command::new(program);
    cmd.args(args);
    // The app runs this with no console; an agent's `.cmd` would otherwise open a console window.
    devid_daemon::sys::no_console(&mut cmd);
    let out = cmd.output().map_err(|e| format!("{}: {e}", program.display()))?;
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    for line in said.lines().filter(|l| !l.trim().is_empty()) {
        println!("  {line}");
    }
    match out.status.success() {
        true => Ok(()),
        false => Err(format!("`{name} mcp add` failed ({})", out.status)),
    }
}

fn quote(arg: &str) -> String {
    match arg.contains(' ') {
        true => format!("\"{arg}\""),
        false => arg.to_string(),
    }
}

/// An agent's program: on PATH, or in `~/.local/bin`, where Claude Code's own installer puts it.
/// On Windows that installer does not add the folder to PATH, only asks the user to (Phase 17 W5d).
///
/// On Windows only names with one of PATHEXT's extensions are programs, so `claude` finds the
/// `claude.cmd` (or the native installer's `claude.exe`) that runs, and never the extensionless
/// shell script npm puts beside `claude.cmd` (Phase 17 W5c).
fn find_program(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH");
    let exts = program_extensions(cfg!(windows), std::env::var("PATHEXT").ok().as_deref());
    path.iter()
        .flat_map(std::env::split_paths)
        .chain([devid_daemon::paths::user_home().join(".local").join("bin")])
        .flat_map(|dir| exts.iter().map(move |ext| dir.join(format!("{name}{ext}"))))
        .find(|p| p.is_file())
}

/// The endings a program's file may have: none on Unix; on Windows PATHEXT's, in its order.
fn program_extensions(windows: bool, pathext: Option<&str>) -> Vec<String> {
    if !windows {
        return vec![String::new()];
    }
    let list = pathext.filter(|l| !l.is_empty()).unwrap_or(".COM;.EXE;.BAT;.CMD");
    list.split(';').filter(|e| !e.is_empty()).map(str::to_lowercase).collect()
}

fn read_record(paths: &Paths) -> Map<String, Value> {
    std::fs::read_to_string(paths.home.join(RECORD))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn write_record(paths: &Paths, record: &Map<String, Value>) -> Result<(), String> {
    let file = paths.home.join(RECORD);
    if record.is_empty() {
        let _ = std::fs::remove_file(&file);
        return Ok(());
    }
    let text = serde_json::to_string_pretty(record).expect("JSON serializes") + "\n";
    std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_gets_its_options_before_the_name_and_env_right_before_the_command() {
        let server = ["/h/.devid/bin/devid".to_string(), "mcp".into(), "--allow-changes".into()];
        let env = [("DEVID_HOME".to_string(), "/t/home".to_string())];
        assert_eq!(
            add_args(&AGENTS[0], &server, &env).join(" "),
            "mcp add --scope user devid -e DEVID_HOME=/t/home -- /h/.devid/bin/devid mcp --allow-changes"
        );
        assert_eq!(add_args(&AGENTS[1], &server[..2], &[]).join(" "), "mcp add devid -- /h/.devid/bin/devid mcp");
        assert_eq!(add_args(&AGENTS[1], &server[..2], &env)[3..5].join(" "), "--env DEVID_HOME=/t/home");
        assert_eq!(remove_args(&AGENTS[0]).join(" "), "mcp remove --scope user devid");
        assert_eq!(remove_args(&AGENTS[1]).join(" "), "mcp remove devid");
    }

    #[test]
    fn windows_finds_only_files_that_run() {
        assert_eq!(program_extensions(false, Some(".EXE;.CMD")), [""], "Unix: the name itself");
        assert_eq!(program_extensions(true, Some(".COM;.EXE;.BAT;.CMD")), [".com", ".exe", ".bat", ".cmd"]);
        assert_eq!(program_extensions(true, None), [".com", ".exe", ".bat", ".cmd"], "no PATHEXT: Windows' own list");
        assert!(!program_extensions(true, Some(".EXE")).contains(&String::new()), "never npm's shell script");
    }

    #[test]
    fn only_claude_and_codex_are_added_by_command() {
        assert!(agent("claude").is_ok() && agent("codex").is_ok());
        assert!(agent("cursor").unwrap_err().contains("devid mcp agents"));
    }
}
