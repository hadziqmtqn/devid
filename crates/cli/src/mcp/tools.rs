//! The tools `devid mcp` offers (D-067). Each is one or two daemon requests. The read tools are
//! always there: the agent sees what `devid status`, `sites`, `php`, `node`, `logs`, `db`, `mail`
//! and `new --list` would show; reading a message marks it read in Mail, the one thing they change.
//! The tools that change something exist only with `devid mcp --allow-changes`, which the user
//! puts in the agent's registration, and carry MCP's hints so a client can ask before each call.
//! Nothing here removes a site, a server or an account, or touches sudo, trust or DBngin's servers.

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
            each one runs, and whether Xdebug and PCOV are on.",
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
        name: "node_versions",
        title: "Node.js versions",
        description: "Node.js, Bun, pnpm and Yarn on this computer: the copies Devid installed \
            (installed), the user's own (own: from nvm, fnm, Volta, Homebrew…), what a new \
            terminal runs (terminal), and the sites that choose a Node.js or whose project files \
            ask for one, with the version each gets (choices).",
        input: no_input,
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
        description: "Devid's own MySQL, MariaDB, PostgreSQL, MongoDB and Valkey (compatible with \
            Redis) servers, not DBngin's or any other database server on this computer: for each, \
            whether it runs, its series and version, and its port on 127.0.0.1; for Valkey also its \
            memory in bytes and its limit in MB.",
        input: no_input,
    },
    Tool {
        name: "db_accounts",
        title: "Database accounts",
        description: "The accounts on one of Devid's own database servers, which must be running: \
            each account's name, its own database, whether it is the server's main account, and \
            whether Devid keeps its password (db_env gives it). Valkey has no accounts.",
        input: engine_input,
    },
    Tool {
        name: "db_env",
        title: "A database's .env lines",
        description: "The lines to put in a project's .env (Laravel's DB_CONNECTION, DB_HOST, \
            DB_PORT, DB_DATABASE, DB_USERNAME, DB_PASSWORD; DB_URI for MongoDB) for one account on \
            one of Devid's own database servers, password included. Every server listens on \
            127.0.0.1 only. Without an account name: the server's main account. For Valkey, which \
            has no accounts: a site's REDIS_ lines, with prefixes that keep its jobs and cache apart \
            from other sites'.",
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
            Symfony, CodeIgniter, static, Node.js apps such as Vite, Next.js, Nuxt, SvelteKit and \
            Astro, and Ghost): each template's name, its starter kits, databases and package managers \
            (pms), and what is missing on this computer to make it. The answer's own pms are the \
            package managers that are here already.",
        input: no_input,
    },
];

/// A tool that changes something, with the hints MCP gives a client to decide whether to ask
/// first. `destructive`: it deletes something. `open_world`: it may download from the internet.
struct ChangeTool {
    tool: Tool,
    destructive: bool,
    open_world: bool,
}

const CHANGE_TOOLS: &[ChangeTool] = &[
    ChangeTool {
        tool: Tool {
            name: "link",
            title: "Serve a folder",
            description: "Serve a folder as a site at https://<name>.test, as `devid link` does. \
                Without a path: the folder you work in. Without a name: the folder's name. The site \
                tool says first what it would be served as.",
            input: link_input,
        },
        destructive: false,
        open_world: false,
    },
    ChangeTool {
        tool: Tool {
            name: "isolate",
            title: "Pin a site's PHP",
            description: "Pin this project's site (or the named one) to a PHP version Devid has \
                installed, or pass \"default\" to unpin it so it follows Devid's default PHP.",
            input: isolate_input,
        },
        destructive: false,
        open_world: false,
    },
    ChangeTool {
        tool: Tool {
            name: "php_extension",
            title: "Xdebug or PCOV",
            description: "Turn Xdebug or PCOV on or off for one PHP version (default: the PHP of \
                this project's site). That version restarts.",
            input: php_extension_input,
        },
        destructive: false,
        open_world: false,
    },
    ChangeTool {
        tool: Tool {
            name: "commands",
            title: "Start or stop a site's commands",
            description: "Start or stop the commands saved for this project's site (or the named \
                one): dev servers, queue workers, schedulers, as the site tool lists them. Without \
                a command's name: all of them. Their output goes to the logs (read_log).",
            input: commands_input,
        },
        destructive: false,
        open_world: false,
    },
    ChangeTool {
        tool: Tool {
            name: "restart",
            title: "Restart PHP or the web server",
            description: "Restart one of Devid's services: \"php\" (the PHP of this project's \
                site), a version such as \"php-8.4\", or \"web\" (the web server, nginx, Caddy or \
                Apache).",
            input: restart_input,
        },
        destructive: false,
        open_world: false,
    },
    ChangeTool {
        tool: Tool {
            name: "db_start",
            title: "Start a database server",
            description: "Start Devid's own MySQL, MariaDB, PostgreSQL, MongoDB or Valkey \
                (compatible with Redis) server (never DBngin's) and keep it running. The first start downloads the server, which can take \
                a few minutes.",
            input: db_start_input,
        },
        destructive: false,
        open_world: true,
    },
    ChangeTool {
        tool: Tool {
            name: "db_create",
            title: "Create a database",
            description: "Create a database on one of Devid's own running database servers, \
                without an account of its own (db_user_add makes both). Not on Valkey.",
            input: db_create_input,
        },
        destructive: false,
        open_world: false,
    },
    ChangeTool {
        tool: Tool {
            name: "db_user_add",
            title: "Create a database account",
            description: "Create an account on one of Devid's own running database servers, with a \
                generated password and, by default, a database of its own named after it. The \
                answer has the .env lines to put in the project. Not on Valkey, which has no \
                accounts (db_env gives a site's lines).",
            input: db_user_add_input,
        },
        destructive: false,
        open_world: false,
    },
    ChangeTool {
        tool: Tool {
            name: "mail_clear",
            title: "Delete all mail",
            description: "Delete every message in Devid's Mail, so a test starts with an empty \
                inbox. The messages cannot be brought back.",
            input: no_input,
        },
        destructive: true,
        open_world: false,
    },
    ChangeTool {
        tool: Tool {
            name: "new_project",
            title: "Create a project",
            description: "Create a project with its framework's own tool, as `devid new` does, \
                and serve it at https://<name>.test with its database and Mail set up. The \
                new_templates tool lists the templates and what each needs. The call returns when \
                the project is ready, which can take a few minutes; Composer and the package \
                manager download packages.",
            input: new_project_input,
        },
        destructive: false,
        open_world: true,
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
const ENGINES: [&str; 5] = ["mysql", "mariadb", "postgresql", "mongodb", "valkey"];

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
        "site": {"type": "string", "description": "Only for valkey: a site's name (default: the site of the folder you work in)"},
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

fn link_input() -> Value {
    json!({"type": "object", "properties": {
        "path": {"type": "string", "description": "The folder to serve (default: the folder you work in)"},
        "name": {"type": "string", "description": "The site's name, as in <name>.test (default: the folder's name)"},
    }})
}

fn isolate_input() -> Value {
    json!({"type": "object", "properties": {
        "version": {"type": "string", "description": "8.3, 8.4, 8.5 or 8.6, or \"default\" to unpin"},
        "site": {"type": "string", "description": "A site's name (default: the site of the folder you work in)"},
    }, "required": ["version"]})
}

fn php_extension_input() -> Value {
    json!({"type": "object", "properties": {
        "extension": {"type": "string", "enum": ["xdebug", "pcov"]},
        "enabled": {"type": "boolean", "description": "true turns it on, false off"},
        "version": {"type": "string", "description": "A PHP version (default: the PHP of this project's site)"},
    }, "required": ["extension", "enabled"]})
}

fn commands_input() -> Value {
    json!({"type": "object", "properties": {
        "action": {"type": "string", "enum": ["start", "stop"]},
        "name": {"type": "string", "description": "One command's name (default: all of the site's commands)"},
        "site": {"type": "string", "description": "A site's name (default: the site of the folder you work in)"},
    }, "required": ["action"]})
}

fn restart_input() -> Value {
    json!({"type": "object", "properties": {
        "service": {"type": "string", "description": "\"php\" (this site's PHP), \"php-8.4\" and the like, or \"web\" (the web server)"},
    }, "required": ["service"]})
}

fn db_start_input() -> Value {
    json!({"type": "object", "properties": {
        "engine": {"type": "string", "enum": ENGINES, "description": "Which of Devid's database servers"},
        "series": {"type": "string", "description": "A series such as 8.4 for MySQL or 18 for PostgreSQL (default: the one in use, else the newest)"},
    }, "required": ["engine"]})
}

fn db_create_input() -> Value {
    json!({"type": "object", "properties": {
        "engine": {"type": "string", "enum": ENGINES, "description": "Which of Devid's database servers"},
        "database": {"type": "string", "description": "The new database's name"},
    }, "required": ["engine", "database"]})
}

fn db_user_add_input() -> Value {
    json!({"type": "object", "properties": {
        "engine": {"type": "string", "enum": ENGINES, "description": "Which of Devid's database servers"},
        "name": {"type": "string", "description": "The account's name"},
        "database": {"type": "string", "description": "Its database's name (default: the account's name)"},
        "no_database": {"type": "boolean", "description": "Make no database for it (not for MongoDB)"},
        "create_databases": {"type": "boolean", "description": "Let it create more databases, as a multi-tenant app needs"},
    }, "required": ["engine", "name"]})
}

fn new_project_input() -> Value {
    json!({"type": "object", "properties": {
        "template": {"type": "string", "description": "A template, as new_templates lists them: laravel, wordpress, symfony, react, next, ghost…"},
        "name": {"type": "string", "description": "The project's name, which is also its site's: <name>.test"},
        "path": {"type": "string", "description": "Its folder (default: <Devid's first parked folder>/<name>)"},
        "php": {"type": "string", "description": "Pin it to a PHP version"},
        "db": {"type": "string", "description": "Its database, where the template offers one: sqlite, mysql, mariadb or pgsql"},
        "kit": {"type": "string", "description": "A starter kit, where the template offers them"},
        "multisite": {"type": "string", "enum": ["subdomain", "subdir"], "description": "WordPress only: a Multisite network"},
        "pm": {"type": "string", "enum": ["npm", "pnpm", "yarn", "bun"], "description": "Node.js templates other than Ghost: the package manager (default: npm)"},
        "valkey": {"type": "boolean", "description": "Laravel only: keep its cache, queue and sessions in Devid's Valkey (compatible with Redis), started if it is off"},
    }, "required": ["template", "name"]})
}

/// Every tool, as `tools/list` describes it: the read tools, and with `--allow-changes` the
/// tools that change something.
pub fn list(allow_changes: bool) -> Vec<Value> {
    let read =
        TOOLS.iter().map(|t| describe(t, json!({"title": t.title, "readOnlyHint": true, "openWorldHint": false})));
    let changes = CHANGE_TOOLS.iter().filter(|_| allow_changes).map(|c| {
        let hints = json!({"title": c.tool.title, "readOnlyHint": false, "destructiveHint": c.destructive,
                           "idempotentHint": false, "openWorldHint": c.open_world});
        describe(&c.tool, hints)
    });
    read.chain(changes).collect()
}

fn describe(t: &Tool, annotations: Value) -> Value {
    json!({
        "name": t.name,
        "title": t.title,
        "description": t.description,
        "inputSchema": (t.input)(),
        "annotations": annotations,
    })
}

/// Whether `name` is one of the tools this server offers.
pub fn exists(name: &str, allow_changes: bool) -> bool {
    TOOLS.iter().any(|t| t.name == name) || (allow_changes && CHANGE_TOOLS.iter().any(|c| c.tool.name == name))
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
        "node_versions" => ask(Request::NodeList),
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
        "db_env" => {
            let engine = engine_arg(args)?;
            let name = match engine.as_str() {
                "valkey" => Some(valkey_site(ctx, string_arg(args, "site")?)?),
                _ => string_arg(args, "account")?,
            };
            ask(Request::DbEnv { engine, name })
        }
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
        "link" => {
            let path = match string_arg(args, "path")? {
                Some(p) => folder(&ctx.cwd, &p),
                None => ctx.cwd.clone(),
            };
            ask(Request::Link { name: string_arg(args, "name")?, path })
        }
        "isolate" => {
            let version = string_arg(args, "version")?.ok_or("isolate needs a version, or \"default\" to unpin")?;
            let site = string_arg(args, "site")?;
            let cwd = ctx.cwd.clone();
            match version.as_str() {
                "default" => ask(Request::Unisolate { site, cwd }),
                _ => ask(Request::Isolate { version, site, cwd }),
            }
        }
        "php_extension" => {
            let ext = string_arg(args, "extension")?.ok_or("php_extension needs extension: xdebug or pcov")?;
            if !["xdebug", "pcov"].contains(&ext.as_str()) {
                return Err(format!("extension must be xdebug or pcov, not {ext}"));
            }
            let enabled = bool_arg(args, "enabled")?.ok_or("php_extension needs enabled: true or false")?;
            let version = match string_arg(args, "version")? {
                Some(v) => v,
                None => site_php(ctx)?,
            };
            let mut reply = ask(Request::PhpExt { version: version.clone(), ext: ext.clone(), enabled })?;
            reply["version"] = version.into();
            reply["extension"] = ext.into();
            reply["enabled"] = enabled.into();
            Ok(reply)
        }
        "commands" => {
            let (site, cwd, name) = (string_arg(args, "site")?, ctx.cwd.clone(), string_arg(args, "name")?);
            match string_arg(args, "action")?.as_deref() {
                Some("start") => ask(Request::CommandStart { site, cwd, name }),
                Some("stop") => ask(Request::CommandStop { site, cwd, name }),
                _ => Err("commands needs action: start or stop".into()),
            }
        }
        "restart" => {
            let service = match string_arg(args, "service")?.as_deref() {
                Some("php") => format!("php-{}", site_php(ctx)?),
                Some("web") => {
                    let status = (ctx.daemon)(&Request::Status)?;
                    status["server"].as_str().ok_or("Devid has no web server set")?.to_string()
                }
                Some(s) => s.to_string(),
                None => return Err("restart needs service: php, php-8.4 and the like, or web".into()),
            };
            let mut reply = ask(Request::Restart { service: service.clone() })?;
            reply["service"] = service.into();
            Ok(reply)
        }
        "db_start" => ask(Request::DbStart { engine: engine_arg(args)?, series: string_arg(args, "series")? }),
        "db_create" => {
            let database = string_arg(args, "database")?.ok_or("db_create needs the database's name")?;
            ask(Request::DbCreate { engine: engine_arg(args)?, database })
        }
        "db_user_add" => {
            let name = string_arg(args, "name")?.ok_or("db_user_add needs the account's name")?;
            ask(Request::DbUserAdd {
                engine: engine_arg(args)?,
                name,
                database: string_arg(args, "database")?,
                password: None,
                no_database: bool_arg(args, "no_database")?.unwrap_or(false),
                create_databases: bool_arg(args, "create_databases")?.unwrap_or(false),
            })
        }
        "mail_clear" => ask(Request::MailClear),
        "new_project" => {
            let template = string_arg(args, "template")?.ok_or("new_project needs a template (see new_templates)")?;
            let name = string_arg(args, "name")?.ok_or("new_project needs the project's name")?;
            ask(Request::NewProject {
                template,
                name,
                path: string_arg(args, "path")?.map(|p| folder(&ctx.cwd, &p)),
                php: string_arg(args, "php")?,
                db: string_arg(args, "db")?,
                kit: string_arg(args, "kit")?,
                multisite: string_arg(args, "multisite")?,
                pm: string_arg(args, "pm")?,
                valkey: bool_arg(args, "valkey")?.unwrap_or(false),
            })
        }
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

/// The `engine` argument, which must name one of Devid's servers; other names the daemon knows, such as
/// redis for Valkey, count too.
fn engine_arg(args: &Map<String, Value>) -> Result<String, String> {
    let engine =
        string_arg(args, "engine")?.ok_or("engine is needed: mysql, mariadb, postgresql, mongodb or valkey")?;
    match devid_daemon::db::Engine::parse(&engine) {
        Some(e) => Ok(e.name().to_string()),
        None => Err(format!("engine must be mysql, mariadb, postgresql, mongodb or valkey, not {engine}")),
    }
}

/// The site whose `.env` lines for Valkey to give (D-073): the named one, else this folder's.
fn valkey_site(ctx: &Ctx, name: Option<String>) -> Result<String, String> {
    let found = site(ctx, name)?;
    found["site"]["name"]
        .as_str()
        .map(str::to_string)
        .ok_or("Devid does not serve this folder; name the site whose lines you need".to_string())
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

/// A folder the agent named, absolute: a relative one is taken from the folder it works in.
fn folder(cwd: &str, path: &str) -> String {
    let full = std::path::Path::new(cwd).join(path);
    devid_daemon::paths::canonical(&full).unwrap_or(full).display().to_string()
}

fn bool_arg(args: &Map<String, Value>, key: &str) -> Result<Option<bool>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(format!("{key} must be true or false")),
    }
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
                Request::Status => Ok(json!({"ok": true, "default_php": "8.5", "server": "caddy"})),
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
        assert_eq!(ENGINES, devid_daemon::db::ENGINES.map(|e| e.name()), "every server the daemon runs");
        assert_eq!(call(&ctx("/"), "db_env", &args(json!({"engine": "mongodb"}))).unwrap()["name"], Value::Null);
        let unknown = call(&ctx("/"), "db_env", &args(json!({"engine": "sqlite"}))).unwrap_err();
        assert!(unknown.contains("not sqlite"), "{unknown}");
        assert!(call(&ctx("/"), "db_accounts", &Map::new()).unwrap_err().contains("engine is needed"));
    }

    /// D-073: Valkey has no accounts, so its lines are a site's: the named one, or this folder's.
    #[test]
    fn valkeys_env_lines_are_a_sites() {
        let ask = |cwd, a| call(&ctx(cwd), "db_env", &args(a));
        let here = ask("/p/blog/app", json!({"engine": "redis"})).unwrap();
        assert_eq!((here["engine"].as_str(), here["name"].as_str()), (Some("valkey"), Some("blog")));
        assert_eq!(ask("/q", json!({"engine": "valkey", "site": "api"})).unwrap()["name"], "api");
        assert!(ask("/q/shop", json!({"engine": "valkey"})).unwrap_err().contains("name the site"));
        assert!(ask("/q", json!({"engine": "valkey", "site": "nope"})).unwrap_err().contains("no site named nope"));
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
    fn without_the_flag_every_tool_only_reads() {
        let read = list(false);
        assert_eq!(read.len(), TOOLS.len());
        for tool in &read {
            let name = tool["name"].as_str().unwrap();
            assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
            assert_eq!(tool["inputSchema"]["type"], "object", "{name}");
            assert!(exists(name, false) && exists(name, true));
        }
        for c in CHANGE_TOOLS {
            assert!(!exists(c.tool.name, false), "{} needs --allow-changes", c.tool.name);
            assert!(exists(c.tool.name, true));
        }
    }

    #[test]
    fn with_the_flag_the_change_tools_carry_their_hints() {
        let all = list(true);
        assert_eq!(all.len(), TOOLS.len() + CHANGE_TOOLS.len());
        let hints = |name: &str| all.iter().find(|t| t["name"] == name).unwrap()["annotations"].clone();
        for c in CHANGE_TOOLS {
            let h = hints(c.tool.name);
            assert_eq!(h["readOnlyHint"], false, "{}", c.tool.name);
            assert_eq!(h["destructiveHint"], c.tool.name == "mail_clear", "{}", c.tool.name);
            assert_eq!(h["openWorldHint"], ["db_start", "new_project"].contains(&c.tool.name), "{}", c.tool.name);
        }
        assert_eq!(hints("status")["readOnlyHint"], true);
    }

    /// Run a tool against a daemon that answers every change and records what it was sent.
    fn sent(cwd: &str, tool: &str, a: Value) -> (Result<Value, String>, Vec<Request>) {
        let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let inner = ctx(cwd);
        let seen = std::sync::Arc::clone(&log);
        let ctx = Ctx {
            daemon: Box::new(move |req| {
                seen.lock().unwrap().push(req.clone());
                match (inner.daemon)(req) {
                    Err(e) if e == "not in this test" => Ok(json!({"ok": true})),
                    other => other,
                }
            }),
            cwd: cwd.into(),
        };
        let out = call(&ctx, tool, &args(a));
        let log = log.lock().unwrap().clone();
        (out, log)
    }

    #[test]
    fn change_tools_send_the_request_for_this_folders_site() {
        let cwd = "/p/blog";
        let (_, reqs) = sent(cwd, "link", json!({}));
        assert_eq!(reqs, [Request::Link { name: None, path: cwd.into() }]);
        let (_, reqs) = sent(cwd, "link", json!({"path": "sub", "name": "shop"}));
        assert_eq!(
            reqs,
            [Request::Link {
                name: Some("shop".into()),
                path: std::path::Path::new(cwd).join("sub").display().to_string()
            }],
            "relative to the folder"
        );
        let (_, reqs) = sent(cwd, "isolate", json!({"version": "8.3"}));
        assert_eq!(reqs, [Request::Isolate { version: "8.3".into(), site: None, cwd: cwd.into() }]);
        let (_, reqs) = sent(cwd, "isolate", json!({"version": "default", "site": "api"}));
        assert_eq!(reqs, [Request::Unisolate { site: Some("api".into()), cwd: cwd.into() }]);
        let (out, reqs) = sent(cwd, "php_extension", json!({"extension": "xdebug", "enabled": true}));
        assert_eq!(reqs.last(), Some(&Request::PhpExt { version: "8.4".into(), ext: "xdebug".into(), enabled: true }));
        assert_eq!(out.unwrap()["version"], "8.4", "the site's PHP");
        let (_, reqs) = sent(cwd, "commands", json!({"action": "start", "name": "dev"}));
        assert_eq!(reqs, [Request::CommandStart { site: None, cwd: cwd.into(), name: Some("dev".into()) }]);
        let (_, reqs) = sent(cwd, "commands", json!({"action": "stop"}));
        assert_eq!(reqs, [Request::CommandStop { site: None, cwd: cwd.into(), name: None }]);
        let (_, reqs) = sent(cwd, "restart", json!({"service": "php"}));
        assert_eq!(reqs.last(), Some(&Request::Restart { service: "php-8.4".into() }));
        let (_, reqs) = sent(cwd, "restart", json!({"service": "web"}));
        assert_eq!(reqs.last(), Some(&Request::Restart { service: "caddy".into() }), "the web server in use");
        let (_, reqs) = sent(cwd, "db_user_add", json!({"engine": "mysql", "name": "blog"}));
        let want = Request::DbUserAdd {
            engine: "mysql".into(),
            name: "blog".into(),
            database: None,
            password: None,
            no_database: false,
            create_databases: false,
        };
        assert_eq!(reqs, [want], "a generated password");
        let (_, reqs) = sent("/q", "new_project", json!({"template": "laravel", "name": "shop", "db": "mysql"}));
        let want = Request::NewProject {
            template: "laravel".into(),
            name: "shop".into(),
            path: None,
            php: None,
            db: Some("mysql".into()),
            kit: None,
            multisite: None,
            pm: None,
            valkey: false,
        };
        assert_eq!(reqs, [want]);
        let (_, reqs) = sent("/q", "new_project", json!({"template": "next", "name": "web", "pm": "pnpm"}));
        assert!(matches!(&reqs[..], [Request::NewProject { pm: Some(pm), .. }] if pm == "pnpm"), "{reqs:?}");
        let (_, reqs) = sent("/q", "new_project", json!({"template": "laravel", "name": "shop", "valkey": true}));
        assert!(matches!(&reqs[..], [Request::NewProject { valkey: true, .. }]), "{reqs:?}");
        let (_, reqs) = sent("/q", "node_versions", json!({}));
        assert_eq!(reqs, [Request::NodeList]);
    }

    #[test]
    fn change_tools_check_their_input_before_asking_the_daemon() {
        for (tool, a, says) in [
            ("isolate", json!({}), "needs a version"),
            ("php_extension", json!({"extension": "opcache", "enabled": true}), "xdebug or pcov"),
            ("php_extension", json!({"extension": "xdebug", "enabled": "yes"}), "true or false"),
            ("commands", json!({"action": "restart"}), "start or stop"),
            ("restart", json!({}), "restart needs service"),
            ("db_start", json!({"engine": "sqlite"}), "not sqlite"),
            ("db_create", json!({"engine": "mysql"}), "database's name"),
            ("new_project", json!({"name": "shop"}), "needs a template"),
        ] {
            let (out, reqs) = sent("/p/blog", tool, a);
            assert!(out.unwrap_err().contains(says), "{tool}");
            assert!(reqs.is_empty(), "{tool} sent {reqs:?}");
        }
    }
}
