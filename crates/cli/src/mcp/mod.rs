//! `devid mcp`: a Model Context Protocol server over stdio for AI coding agents (D-067).
//!
//! The agent starts it and writes one JSON-RPC message per line to its stdin. Replies go to
//! stdout, one per line, and nothing else is ever written there. It holds nothing open between
//! calls: each tool call is one `protocol::request`, so whatever transport the daemon uses on a
//! platform serves it too. When stdin closes, the process ends at once, calls in flight included,
//! so an agent that quits or dies leaves nothing behind.

mod agents;
mod rpc;
mod tools;

pub use agents::{add, agents, recorded, remove, remove_recorded};

use devid_daemon::{paths::Paths, protocol::request};
use rpc::Incoming;
use serde_json::Value;
use std::{
    collections::HashSet,
    io::{BufRead, IsTerminal, Write},
    path::PathBuf,
    sync::{Arc, Mutex},
};

/// Serve MCP on stdin and stdout until stdin closes. In a terminal, say how to add Devid to an
/// agent instead, since a person has nothing to type here.
pub fn run(paths: &Paths, cwd: Option<PathBuf>, allow_changes: bool) -> Result<(), String> {
    if std::io::stdin().is_terminal() {
        eprint!("{}", help(paths));
        return Ok(());
    }
    let cwd = crate::abs(cwd)?;
    let daemon_paths = paths.clone();
    let ctx = Arc::new(tools::Ctx { daemon: Box::new(move |req| request(&daemon_paths, req)), cwd });
    let cancelled: Arc<Mutex<HashSet<String>>> = Arc::default();
    let mut session = rpc::Session::default();
    session.allow_changes = allow_changes;
    let mut stdin = std::io::stdin().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        // A blocking read: no polling, so end of file cannot turn into a busy loop.
        match stdin.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => std::process::exit(0),
            Ok(_) => {}
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        match rpc::read(&mut session, &ctx.cwd, &line) {
            Incoming::Reply(msg) => send(&msg),
            Incoming::Nothing => {}
            Incoming::Cancel(id) => {
                cancelled.lock().unwrap().insert(id.to_string());
            }
            // A tool call runs off this thread, so the next line, and end of file, are read
            // while the daemon works.
            Incoming::Call(call) => {
                let (ctx, cancelled) = (Arc::clone(&ctx), Arc::clone(&cancelled));
                std::thread::spawn(move || {
                    let msg = rpc::finish(&ctx, &call);
                    // A cancelled request gets no answer.
                    if !cancelled.lock().unwrap().remove(&call.id.to_string()) {
                        send(&msg);
                    }
                });
            }
        }
    }
}

/// Write one message as one line, whole, even with calls finishing on other threads. A failed
/// write means the agent stopped reading, so the process ends.
fn send(msg: &Value) {
    let mut line = serde_json::to_string(msg).expect("a message serializes");
    line.push('\n');
    let mut out = std::io::stdout().lock();
    if out.write_all(line.as_bytes()).and_then(|()| out.flush()).is_err() {
        std::process::exit(0);
    }
}

/// How to add Devid to the agents, for `devid mcp` run in a terminal.
fn help(paths: &Paths) -> String {
    let bin = devid_daemon::install::installed_bin(paths).display().to_string();
    format!(
        "devid mcp is Devid's MCP server for AI coding agents. The agent starts it and talks to it\n\
         over stdin and stdout, so there is nothing to type here. To add it:\n\
         \n\
         Claude Code:  devid mcp add claude\n\
         Codex:        devid mcp add codex\n\
         Cursor, VS Code, Claude Desktop: `devid mcp agents` prints the JSON for their settings,\n\
         \x20 which runs {bin} mcp\n\
         \n\
         The tools read the site of the folder the agent works in, PHP, logs, Devid's databases\n\
         and their .env lines, Mail, and what `devid new` can make. To let the agent also change\n\
         things (serve a folder, Xdebug, start dev servers and databases, create projects), add it\n\
         with `--allow-changes`: `devid mcp add claude --allow-changes`.\n"
    )
}
