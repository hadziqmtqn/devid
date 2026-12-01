//! The tools `devid mcp` offers (D-067). Each is one or two daemon requests, and in this milestone
//! each only reads: the agent sees what `devid status`, `sites`, `php` and `logs` would show.

use devid_daemon::protocol::Request;
use serde_json::{Map, Value, json};

/// One request to the daemon: `protocol::request` outside the tests.
pub type Daemon = Box<dyn Fn(&Request) -> Result<Value, String> + Send + Sync>;

/// What the tools need from outside: the daemon, and the folder whose site they look at.
pub struct Ctx {
    pub daemon: Daemon,
    pub cwd: String,
}

struct Tool {
    name: &'static str,
    title: &'static str,
    description: &'static str,
    input: fn() -> Value,
}

const TOOLS: &[Tool] = &[
    Tool {
        name: "status",
        title: "Devid status",
        description: "Devid's state on this computer: its version, the web server (nginx, Caddy or \
            Apache) and whether it runs, the HTTP and HTTPS ports, the installed PHP versions and \
            the default one, and whether updates are available.",
        input: no_input,
    },
    Tool {
        name: "sites",
        title: "Sites",
        description: "Every site Devid serves on this computer: its name, its https://<name>.test \
            URL, its folder, app type, PHP version and local port, and its saved commands (dev \
            servers, queue workers) with whether each runs.",
        input: no_input,
    },
    Tool {
        name: "site",
        title: "This project's site",
        description: "The site this project is served as: its https://<name>.test URL, the \
            https://*.<name>.test subdomains that reach it too, its PHP version, app type, \
            document root and commands. Without a site name it is the site whose folder holds the \
            folder you work in. For a folder Devid does not serve, it says what `devid link` \
            would serve it as.",
        input: site_input,
    },
    Tool {
        name: "php_versions",
        title: "PHP versions",
        description: "The PHP versions Devid has installed, which one is the default, whether \
            each one's php-fpm runs, and whether Xdebug and PCOV are on.",
        input: no_input,
    },
    Tool {
        name: "php_extensions",
        title: "PHP extensions",
        description: "The extensions of one PHP version: those built in, Xdebug and PCOV on or \
            off, and those installed from Devid's catalog. Without a version: the PHP of this \
            project's site, else the default PHP.",
        input: version_input,
    },
    Tool {
        name: "logs",
        title: "Log files",
        description: "Devid's log files, with their sizes: the web server's, each PHP version's \
            php-fpm, and the output of each site's commands (dev servers, queue workers). Read \
            one with read_log.",
        input: no_input,
    },
    Tool {
        name: "read_log",
        title: "Read a log",
        description: "The end of one of Devid's log files (named as the logs tool lists them): \
            the last 200 lines by default.",
        input: log_input,
    },
];

/// The most of a log a reply holds, so a tool's answer stays well inside an agent's limit.
const MAX_LOG_BYTES: usize = 32 * 1024;
const DEFAULT_LOG_LINES: u64 = 200;
const MAX_LOG_LINES: u64 = 1000;

fn no_input() -> Value {
    json!({"type": "object", "properties": {}})
}

fn site_input() -> Value {
    json!({"type": "object", "properties": {
        "site": {"type": "string", "description": "A site's name, as in <name>.test (default: the site of the folder you work in)"},
    }})
}

fn version_input() -> Value {
    json!({"type": "object", "properties": {
        "version": {"type": "string", "description": "A PHP version: 8.3, 8.4, 8.5 or 8.6"},
    }})
}

fn log_input() -> Value {
    json!({"type": "object", "properties": {
        "name": {"type": "string", "description": "The log's file name, as the logs tool lists it"},
        "lines": {"type": "integer", "minimum": 1, "maximum": MAX_LOG_LINES, "description": "How many lines from the end (default 200)"},
    }, "required": ["name"]})
}

/// Every tool, as `tools/list` describes it.
pub fn list() -> Vec<Value> {
    TOOLS
        .iter()
        .map(|t| {
            json!({
                "name": t.name,
                "title": t.title,
                "description": t.description,
                "inputSchema": (t.input)(),
                "annotations": {"title": t.title, "readOnlyHint": true, "openWorldHint": false},
            })
        })
        .collect()
}

pub fn exists(name: &str) -> bool {
    TOOLS.iter().any(|t| t.name == name)
}

/// Run one tool: its answer, or the reason it failed, for the agent to read.
pub fn call(ctx: &Ctx, name: &str, args: &Map<String, Value>) -> Result<Value, String> {
    let ask = |req: Request| (ctx.daemon)(&req).map(without_ok);
    match name {
        "status" => ask(Request::Status),
        "sites" => ask(Request::Sites),
        "site" => site(ctx, string_arg(args, "site")?),
        "php_versions" => ask(Request::PhpList),
        "php_extensions" => {
            let version = match string_arg(args, "version")? {
                Some(v) => v,
                None => site_php(ctx)?,
            };
            let mut reply = ask(Request::PhpExtList { version: version.clone() })?;
            reply["version"] = version.into();
            Ok(reply)
        }
        "logs" => ask(Request::Logs),
        "read_log" => {
            let name = string_arg(args, "name")?.ok_or("read_log needs the log's name (see the logs tool)")?;
            let lines = match args.get("lines") {
                None | Some(Value::Null) => DEFAULT_LOG_LINES,
                Some(n) => n.as_u64().filter(|n| *n >= 1).ok_or("lines must be a whole number from 1")?,
            }
            .min(MAX_LOG_LINES);
            let reply = ask(Request::LogRead { name: name.clone(), offset: None })?;
            let (text, cut) = tail(reply["text"].as_str().unwrap_or_default(), lines as usize);
            let mut answer = json!({
                "name": name,
                "lines": text.lines().count(),
                "size_bytes": reply["offset"],
                "text": text,
            });
            if cut {
                answer["note"] = format!(
                    "Only the end of the log is shown (at most {lines} lines and {} KB); pass lines, up to {MAX_LOG_LINES}, for more.",
                    MAX_LOG_BYTES / 1024
                )
                .into();
            }
            Ok(answer)
        }
        _ => Err(format!("Unknown tool: {name}")),
    }
}

/// This folder's site, or the named one; for a folder no site holds, what `devid link` would make.
fn site(ctx: &Ctx, name: Option<String>) -> Result<Value, String> {
    let reply = (ctx.daemon)(&Request::Sites)?;
    let list = reply["sites"].as_array().map(Vec::as_slice).unwrap_or_default();
    if let Some(name) = name {
        let site = list.iter().find(|s| s["name"] == name.as_str());
        let site = site.ok_or(format!("Devid has no site named {name}; the sites tool lists them"))?;
        return Ok(json!({"served": true, "site": site}));
    }
    if let Some(site) = crate::site_at(list, &ctx.cwd) {
        return Ok(json!({"folder": ctx.cwd, "served": true, "site": site}));
    }
    let preview = (ctx.daemon)(&Request::LinkPreview { name: None, path: ctx.cwd.clone() });
    Ok(match preview {
        Ok(p) => json!({
            "folder": ctx.cwd,
            "served": false,
            "note": format!("Devid does not serve this folder. `devid link` would serve it as https://{}", p["host"].as_str().unwrap_or("?")),
            "if_linked": without_ok(p),
        }),
        Err(e) => json!({"folder": ctx.cwd, "served": false, "note": format!("Devid does not serve this folder: {e}")}),
    })
}

/// The PHP of this folder's site, else the default PHP.
fn site_php(ctx: &Ctx) -> Result<String, String> {
    let reply = (ctx.daemon)(&Request::Sites)?;
    let list = reply["sites"].as_array().map(Vec::as_slice).unwrap_or_default();
    if let Some(php) = crate::site_at(list, &ctx.cwd).and_then(|s| s["php"].as_str()) {
        return Ok(php.to_string());
    }
    let status = (ctx.daemon)(&Request::Status)?;
    status["default_php"].as_str().map(str::to_string).ok_or("Devid has no default PHP version".to_string())
}

fn string_arg(args: &Map<String, Value>, key: &str) -> Result<Option<String>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if !s.is_empty() => Ok(Some(s.clone())),
        Some(_) => Err(format!("{key} must be a non-empty string")),
    }
}

/// The daemon's reply without its `ok`, which the tool's result says already.
fn without_ok(mut reply: Value) -> Value {
    if let Some(map) = reply.as_object_mut() {
        map.remove("ok");
    }
    reply
}

/// The last `lines` lines of `text`, in at most MAX_LOG_BYTES, and whether any were left out.
fn tail(text: &str, lines: usize) -> (String, bool) {
    let body = text.strip_suffix('\n').unwrap_or(text);
    let start = body.rmatch_indices('\n').nth(lines - 1).map_or(0, |(i, _)| i + 1);
    let mut kept = &text[start..];
    let mut cut = start > 0;
    if kept.len() > MAX_LOG_BYTES {
        let mut from = kept.len() - MAX_LOG_BYTES;
        while !kept.is_char_boundary(from) {
            from += 1;
        }
        // Whole lines only: drop the one the cut went through.
        kept = kept[from..].split_once('\n').map_or("", |(_, rest)| rest);
        cut = true;
    }
    (kept.to_string(), cut)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(cwd: &str) -> Ctx {
        Ctx {
            daemon: Box::new(|req| match req {
                Request::Sites => Ok(json!({"ok": true, "sites": [
                    {"name": "blog", "path": "/p/blog", "php": "8.4", "url": "https://blog.test"},
                    {"name": "api", "path": "/p/blog/api", "php": "8.5", "url": "https://api.test"},
                ]})),
                Request::Status => Ok(json!({"ok": true, "default_php": "8.5"})),
                Request::PhpExtList { version } => Ok(json!({"ok": true, "bundled": [version]})),
                Request::LinkPreview { path, .. } => Ok(json!({"ok": true, "host": format!("{}.test", &path[3..])})),
                _ => Err("not in this test".into()),
            }),
            cwd: cwd.into(),
        }
    }

    fn args(v: Value) -> Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn site_is_the_deepest_one_holding_the_folder() {
        let in_api = call(&ctx("/p/blog/api/src"), "site", &Map::new()).unwrap();
        assert_eq!(in_api["site"]["name"], "api");
        assert_eq!(in_api["served"], true);
        let named = call(&ctx("/elsewhere"), "site", &args(json!({"site": "blog"}))).unwrap();
        assert_eq!(named["site"]["name"], "blog");
        assert!(call(&ctx("/"), "site", &args(json!({"site": "nope"}))).unwrap_err().contains("no site named nope"));
        let outside = call(&ctx("/q/shop"), "site", &Map::new()).unwrap();
        assert_eq!(outside["served"], false);
        assert_eq!(outside["if_linked"]["host"], "shop.test");
        assert!(outside["if_linked"].get("ok").is_none());
    }

    #[test]
    fn php_extensions_default_to_the_sites_php() {
        assert_eq!(call(&ctx("/p/blog"), "php_extensions", &Map::new()).unwrap()["version"], "8.4");
        assert_eq!(call(&ctx("/q"), "php_extensions", &Map::new()).unwrap()["version"], "8.5");
        let given = call(&ctx("/q"), "php_extensions", &args(json!({"version": "8.3"}))).unwrap();
        assert_eq!(given["bundled"], json!(["8.3"]));
        assert!(call(&ctx("/q"), "php_extensions", &args(json!({"version": 8}))).is_err());
    }

    #[test]
    fn tail_keeps_whole_lines_within_the_limits() {
        assert_eq!(tail("a\nb\nc\n", 2), ("b\nc\n".to_string(), true));
        assert_eq!(tail("a\nb\nc\n", 3), ("a\nb\nc\n".to_string(), false));
        assert_eq!(tail("a\nb\nc", 9), ("a\nb\nc".to_string(), false));
        let long: String = (0..2000).map(|i| format!("line {i} {}\n", "é".repeat(20))).collect();
        let (kept, cut) = tail(&long, 1000);
        assert!(cut && kept.len() <= MAX_LOG_BYTES);
        assert!(kept.starts_with("line ") && kept.ends_with(&format!("line 1999 {}\n", "é".repeat(20))));
    }

    #[test]
    fn every_tool_only_reads_and_takes_an_object() {
        for tool in list() {
            assert_eq!(tool["annotations"]["readOnlyHint"], true, "{}", tool["name"]);
            assert_eq!(tool["inputSchema"]["type"], "object", "{}", tool["name"]);
            assert!(exists(tool["name"].as_str().unwrap()));
        }
    }
}
