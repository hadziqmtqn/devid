//! The tools `devid mcp` offers (D-067). Each is one or two daemon requests, and in this phase
//! each only reads: the agent sees what `devid status`, `sites`, `php`, `logs`, `db`, `mail` and
//! `new --list` would show. Reading a message marks it read in Mail, the one thing a tool changes.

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
    Tool {
        name: "databases",
        title: "Devid's databases",
        description: "Devid's own MySQL, PostgreSQL and MongoDB servers (not DBngin's or any other \
            database server on this computer): for each, whether it runs, its series and version, \
            and its port on 127.0.0.1.",
        input: no_input,
    },
    Tool {
        name: "db_accounts",
        title: "Database accounts",
        description: "The accounts on one of Devid's own database servers, which must be running: \
            each account's name, its own database, whether it is the server's main account, and \
            whether Devid keeps its password (db_env gives it).",
        input: engine_input,
    },
    Tool {
        name: "db_env",
        title: "A database's .env lines",
        description: "The lines to put in a project's .env (Laravel's DB_CONNECTION, DB_HOST, \
            DB_PORT, DB_DATABASE, DB_USERNAME, DB_PASSWORD; DB_URI for MongoDB) for one account on \
            one of Devid's own database servers, password included. Every server listens on \
            127.0.0.1 only. Without an account name: the server's main account.",
        input: env_input,
    },
    Tool {
        name: "mail",
        title: "Mail",
        description: "The newest messages that sites on this computer sent through Devid's Mail \
            (Mailpit), which catches every message so none leaves the computer: sender, recipients, \
            subject, a snippet and the id. A query searches them as Mailpit does (words, \
            from:, to:, subject:, has:attachment).",
        input: mail_input,
    },
    Tool {
        name: "mail_message",
        title: "Read a message",
        description: "One message from Devid's Mail, by the id the mail tool gives: sender, \
            recipients, subject, date, its text and its attachments' names. The HTML comes only \
            when asked for, or when the message has no text. Reading it marks it read in Mail.",
        input: message_input,
    },
    Tool {
        name: "new_templates",
        title: "Project templates",
        description: "What `devid new` can create (Laravel and its starter kits, WordPress, \
            Symfony, CodeIgniter, static, and Node.js apps such as Vite, Next.js, Nuxt, SvelteKit \
            and Astro): each template's name, its starter kits and databases, and what is missing \
            on this computer to make it.",
        input: no_input,
    },
];

/// The most of a log a reply holds, so a tool's answer stays well inside an agent's limit.
const MAX_LOG_BYTES: usize = 32 * 1024;
const DEFAULT_LOG_LINES: u64 = 200;
const MAX_LOG_LINES: u64 = 1000;
/// The most of a message's text, and of its HTML, a reply holds.
const MAX_BODY_BYTES: usize = 32 * 1024;
const DEFAULT_MAIL: u64 = 20;
/// The most messages one answer lists: 100 real ones came to 48 KB, and the answer carries it twice.
const MAX_MAIL: u64 = 50;
const ENGINES: [&str; 3] = ["mysql", "postgresql", "mongodb"];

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

fn engine_input() -> Value {
    json!({"type": "object", "properties": {
        "engine": {"type": "string", "enum": ENGINES, "description": "Which of Devid's database servers"},
    }, "required": ["engine"]})
}

fn env_input() -> Value {
    json!({"type": "object", "properties": {
        "engine": {"type": "string", "enum": ENGINES, "description": "Which of Devid's database servers"},
        "account": {"type": "string", "description": "An account's name, as db_accounts lists it (default: the main account)"},
    }, "required": ["engine"]})
}

fn mail_input() -> Value {
    json!({"type": "object", "properties": {
        "query": {"type": "string", "description": "Mailpit's search: words, from:, to:, subject:, has:attachment"},
        "unread": {"type": "boolean", "description": "Only unread messages"},
        "limit": {"type": "integer", "minimum": 1, "maximum": MAX_MAIL, "description": "How many, newest first (default 20)"},
    }})
}

fn message_input() -> Value {
    json!({"type": "object", "properties": {
        "id": {"type": "string", "description": "The message's id, as the mail tool gives it"},
        "html": {"type": "boolean", "description": "Also give the HTML (default: only when the message has no text)"},
    }, "required": ["id"]})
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
        "databases" => ask(Request::DbList { available: false }),
        "db_accounts" => ask(Request::DbUserList { engine: engine_arg(args)? }),
        "db_env" => ask(Request::DbEnv { engine: engine_arg(args)?, name: string_arg(args, "account")? }),
        "mail" => {
            let limit = match args.get("limit") {
                None | Some(Value::Null) => DEFAULT_MAIL,
                Some(n) => n.as_u64().filter(|n| *n >= 1).ok_or("limit must be a whole number from 1")?,
            }
            .min(MAX_MAIL);
            let unread = match args.get("unread") {
                None | Some(Value::Null) => false,
                Some(b) => b.as_bool().ok_or("unread must be true or false")?,
            };
            let query = string_arg(args, "query")?.unwrap_or_default();
            ask(Request::MailList { query, unread, limit: Some(limit as u32) })
        }
        "mail_message" => {
            let id = string_arg(args, "id")?.ok_or("mail_message needs the message's id (see the mail tool)")?;
            let html = match args.get("html") {
                None | Some(Value::Null) => false,
                Some(b) => b.as_bool().ok_or("html must be true or false")?,
            };
            let reply = ask(Request::MailMessage { id })?;
            Ok(message(reply["message"].clone(), html))
        }
        "new_templates" => ask(Request::NewTemplates),
        _ => Err(format!("Unknown tool: {name}")),
    }
}

/// A message as the agent gets it: the text, and the HTML only when asked for or when there is no
/// text, each cut to MAX_BODY_BYTES, with a note for what was left out.
fn message(mut m: Value, want_html: bool) -> Value {
    let text = m["text"].as_str().unwrap_or_default().to_string();
    let html = m["html"].as_str().unwrap_or_default().to_string();
    let mut notes = Vec::new();
    let (text, cut) = head(&text, MAX_BODY_BYTES);
    if cut {
        notes.push(format!("The text is cut to its first {} KB.", MAX_BODY_BYTES / 1024));
    }
    m["text"] = text.into();
    if want_html || m["text"] == "" {
        let (html, cut) = head(&html, MAX_BODY_BYTES);
        if cut {
            notes.push(format!("The HTML is cut to its first {} KB.", MAX_BODY_BYTES / 1024));
        }
        m["html"] = html.into();
    } else if let Some(map) = m.as_object_mut() {
        map.remove("html");
        if !html.is_empty() {
            notes.push("The message has HTML too; pass html: true for it.".to_string());
        }
    }
    if !notes.is_empty() {
        m["note"] = notes.join(" ").into();
    }
    m
}

/// The start of `text`, in at most `max` bytes, and whether any was left out.
fn head(text: &str, max: usize) -> (&str, bool) {
    if text.len() <= max {
        return (text, false);
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (&text[..end], true)
}

/// The `engine` argument, which must name one of Devid's three servers.
fn engine_arg(args: &Map<String, Value>) -> Result<String, String> {
    let engine = string_arg(args, "engine")?.ok_or("engine is needed: mysql, postgresql or mongodb")?;
    match ENGINES.contains(&engine.as_str()) {
        true => Ok(engine),
        false => Err(format!("engine must be mysql, postgresql or mongodb, not {engine}")),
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
                Request::DbEnv { engine, name } => Ok(json!({"ok": true, "engine": engine, "name": name})),
                Request::MailList { query, unread, limit } => {
                    Ok(json!({"ok": true, "query": query, "unread": unread, "limit": limit}))
                }
                Request::MailMessage { id } => Ok(json!({"ok": true, "message": match id.as_str() {
                    "both" => json!({"id": id, "text": "Hello", "html": "<p>Hello</p>"}),
                    "html-only" => json!({"id": id, "text": "", "html": "<p>Hi</p>"}),
                    _ => json!({"id": id, "text": "é".repeat(MAX_BODY_BYTES), "html": ""}),
                }})),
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
    fn database_tools_take_one_of_devids_engines() {
        let env = call(&ctx("/"), "db_env", &args(json!({"engine": "mysql", "account": "blog"}))).unwrap();
        assert_eq!((env["engine"].as_str(), env["name"].as_str()), (Some("mysql"), Some("blog")));
        assert!(env.get("ok").is_none());
        assert_eq!(call(&ctx("/"), "db_env", &args(json!({"engine": "mongodb"}))).unwrap()["name"], Value::Null);
        assert!(call(&ctx("/"), "db_env", &args(json!({"engine": "redis"}))).unwrap_err().contains("not redis"));
        assert!(call(&ctx("/"), "db_accounts", &Map::new()).unwrap_err().contains("engine is needed"));
    }

    #[test]
    fn mail_lists_twenty_by_default_and_fifty_at_most() {
        let none = call(&ctx("/"), "mail", &Map::new()).unwrap();
        assert_eq!(none, json!({"query": "", "unread": false, "limit": 20}));
        let some =
            call(&ctx("/"), "mail", &args(json!({"query": "to:a@b.test", "unread": true, "limit": 500}))).unwrap();
        assert_eq!(some, json!({"query": "to:a@b.test", "unread": true, "limit": 50}));
        assert!(call(&ctx("/"), "mail", &args(json!({"limit": 0}))).is_err());
        assert!(call(&ctx("/"), "mail", &args(json!({"unread": "yes"}))).is_err());
    }

    #[test]
    fn a_message_gives_its_text_and_the_html_when_needed() {
        let both = call(&ctx("/"), "mail_message", &args(json!({"id": "both"}))).unwrap();
        assert_eq!(both["text"], "Hello");
        assert!(both.get("html").is_none());
        assert!(both["note"].as_str().unwrap().contains("html: true"));
        let asked = call(&ctx("/"), "mail_message", &args(json!({"id": "both", "html": true}))).unwrap();
        assert_eq!(asked["html"], "<p>Hello</p>");
        assert!(asked.get("note").is_none());
        let html_only = call(&ctx("/"), "mail_message", &args(json!({"id": "html-only"}))).unwrap();
        assert_eq!(html_only["html"], "<p>Hi</p>");
        let long = call(&ctx("/"), "mail_message", &args(json!({"id": "long"}))).unwrap();
        let text = long["text"].as_str().unwrap();
        assert!(text.len() <= MAX_BODY_BYTES && text.len() > MAX_BODY_BYTES - 2, "cut on a character");
        assert!(long["note"].as_str().unwrap().contains("first 32 KB"));
        assert!(long.get("html").is_none(), "no HTML to give");
        assert!(call(&ctx("/"), "mail_message", &Map::new()).unwrap_err().contains("needs the message's id"));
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
