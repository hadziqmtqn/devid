//! MCP's JSON-RPC messages, for both kinds of client (D-067): those on the revisions that open
//! with an `initialize` handshake (2024-11-05 to 2025-11-25), and those on 2026-07-28, which send
//! no handshake and name their revision in each request's `_meta`.

use super::tools::{self, Ctx};
use serde_json::{Map, Value, json};

/// Revisions a client may open with `initialize`, newest first.
pub const HANDSHAKE_VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
/// Revisions whose requests carry their version in `_meta`, with no handshake.
pub const STATELESS_VERSIONS: [&str; 1] = ["2026-07-28"];

const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const CLIENT_INFO_KEY: &str = "io.modelcontextprotocol/clientInfo";
const SERVER_INFO_KEY: &str = "io.modelcontextprotocol/serverInfo";

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
/// 2026-07-28's UnsupportedProtocolVersionError.
pub const UNSUPPORTED_VERSION: i64 = -32022;

/// How long a 2026-07-28 client may keep the tool list: it never changes while this process runs.
const LIST_TTL_MS: u64 = 3_600_000;

const ABOUT: &str = "Devid serves this computer's local PHP and Node.js sites at \
https://<name>.test, with PHP 8.3 to 8.6 and nginx, Caddy or Apache, its own MySQL, MariaDB, \
PostgreSQL, MongoDB and Valkey (compatible with Redis) on 127.0.0.1, and Mail, which catches every message the sites send. The \
site tools look at the folder this server was started in unless you name a site.";

/// What the server tells the client about itself, which says whether its tools change anything.
fn instructions(allow_changes: bool) -> String {
    let tools = match allow_changes {
        false => {
            "These tools read Devid's state; the only thing they change is that reading a \
            message marks it read in Mail. The user can let them change things by adding Devid with \
            `devid mcp --allow-changes`."
        }
        true => {
            "The user let these tools change things: serve a folder, pin a site's PHP, turn \
            Xdebug or PCOV on, start a site's commands, restart PHP or the web server, start Devid's \
            database servers and add databases and accounts, clear Mail, and create projects. None \
            removes a site, a server or an account."
        }
    };
    format!("{ABOUT} {}", tools.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// What the client said about itself so far.
#[derive(Clone, Default)]
pub struct Session {
    /// The revision agreed by `initialize`, for a client that opened with one.
    handshake: Option<String>,
    /// Whether the client's name and revision went to stderr already.
    announced: bool,
    /// `devid mcp --allow-changes`: the tools that change something are offered too.
    pub allow_changes: bool,
}

/// What one line from the client asks for.
pub enum Incoming {
    /// Answer at once with this message.
    Reply(Value),
    /// Run a tool, then answer.
    Call(Call),
    /// The client cancelled one of its requests: this id.
    Cancel(Value),
    /// A notification, or a client's answer: nothing to send.
    Nothing,
}

pub struct Call {
    pub id: Value,
    name: String,
    args: Map<String, Value>,
    /// The request named a 2026-07-28 revision in `_meta`.
    stateless: bool,
    /// The client's revision knows `structuredContent` (2025-06-18 and later).
    structured: bool,
}

/// Read one line from the client.
pub fn read(session: &mut Session, cwd: &str, line: &[u8]) -> Incoming {
    let msg: Value = match serde_json::from_slice(line) {
        Ok(msg) => msg,
        Err(e) => return Incoming::Reply(error(&Value::Null, PARSE_ERROR, &format!("not JSON: {e}"))),
    };
    if msg.is_array() {
        return Incoming::Reply(error(&Value::Null, INVALID_REQUEST, "batches are not supported"));
    }
    let Some(method) = msg["method"].as_str() else {
        // An answer to a request: this server sends none.
        return Incoming::Nothing;
    };
    let params = &msg["params"];
    let Some(id) = msg.get("id").filter(|id| id.is_string() || id.is_number()) else {
        return match method {
            "notifications/cancelled" => Incoming::Cancel(params["requestId"].clone()),
            _ => Incoming::Nothing,
        };
    };
    if !(params.is_null() || params.is_object()) {
        return Incoming::Reply(error(id, INVALID_PARAMS, "params must be an object"));
    }
    if method == "initialize" {
        let requested = params["protocolVersion"].as_str().unwrap_or_default();
        let agreed = HANDSHAKE_VERSIONS.into_iter().find(|v| *v == requested).unwrap_or(HANDSHAKE_VERSIONS[0]);
        announce(session, &params["clientInfo"], agreed, cwd);
        session.handshake = Some(agreed.to_string());
        let result = json!({
            "protocolVersion": agreed,
            "capabilities": {"tools": {"listChanged": false}},
            "serverInfo": server_info(),
            "instructions": instructions(session.allow_changes),
        });
        return Incoming::Reply(reply(id, result, false));
    }
    let stateless = match params["_meta"][VERSION_KEY].as_str() {
        Some(v) if STATELESS_VERSIONS.contains(&v) => {
            announce(session, &params["_meta"][CLIENT_INFO_KEY], v, cwd);
            true
        }
        Some(v) => {
            let supported: Vec<&str> = STATELESS_VERSIONS.into_iter().chain(HANDSHAKE_VERSIONS).collect();
            let mut msg = error(id, UNSUPPORTED_VERSION, "Unsupported protocol version");
            msg["error"]["data"] = json!({"supported": supported, "requested": v});
            return Incoming::Reply(msg);
        }
        None => false,
    };
    match method {
        "ping" => Incoming::Reply(reply(id, json!({}), stateless)),
        "server/discover" => {
            let result = json!({
                "supportedVersions": STATELESS_VERSIONS.into_iter().chain(HANDSHAKE_VERSIONS).collect::<Vec<_>>(),
                "capabilities": {"tools": {"listChanged": false}},
                "instructions": instructions(session.allow_changes),
                "ttlMs": LIST_TTL_MS,
                "cacheScope": "private",
            });
            Incoming::Reply(reply(id, result, true))
        }
        "tools/list" => {
            let mut result = json!({"tools": tools::list(session.allow_changes)});
            if stateless {
                result["ttlMs"] = LIST_TTL_MS.into();
                result["cacheScope"] = "private".into();
            }
            Incoming::Reply(reply(id, result, stateless))
        }
        "tools/call" => {
            let Some(name) = params["name"].as_str() else {
                return Incoming::Reply(error(id, INVALID_PARAMS, "tools/call needs the tool's name"));
            };
            if !tools::exists(name, session.allow_changes) {
                return Incoming::Reply(error(id, INVALID_PARAMS, &format!("Unknown tool: {name}")));
            }
            let args = match &params["arguments"] {
                Value::Null => Map::new(),
                Value::Object(args) => args.clone(),
                _ => return Incoming::Reply(error(id, INVALID_PARAMS, "arguments must be an object")),
            };
            // 2025-06-18 brought `structuredContent`; a client that skipped the handshake gets it too.
            let structured = stateless || session.handshake.as_deref().is_none_or(|v| v >= "2025-06-18");
            Incoming::Call(Call { id: id.clone(), name: name.to_string(), args, stateless, structured })
        }
        _ => Incoming::Reply(error(id, METHOD_NOT_FOUND, &format!("Method not found: {method}"))),
    }
}

/// Run a tool and build its answer. A tool that fails answers with `isError`, which the agent
/// reads, and with the daemon's message; only an unknown tool is a protocol error (in `read`).
pub fn finish(ctx: &Ctx, call: &Call) -> Value {
    let result = match tools::call(ctx, &call.name, &call.args) {
        Ok(value) => {
            let text = serde_json::to_string(&value).expect("a reply serializes");
            let mut result = json!({"content": [{"type": "text", "text": text}], "isError": false});
            if call.structured {
                result["structuredContent"] = value;
            }
            result
        }
        Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
    };
    reply(&call.id, result, call.stateless)
}

fn server_info() -> Value {
    json!({"name": "devid", "title": "Devid", "version": devid_daemon::VERSION})
}

/// A result. A 2026-07-28 one also says it is complete and names the server.
fn reply(id: &Value, mut result: Value, stateless: bool) -> Value {
    if stateless {
        result["resultType"] = "complete".into();
        result["_meta"] = json!({ SERVER_INFO_KEY: server_info() });
    }
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// One line on stderr when a client first speaks: which client, which revision, which folder.
/// Agents keep a server's stderr in their logs.
fn announce(session: &mut Session, client: &Value, version: &str, cwd: &str) {
    if session.announced {
        return;
    }
    session.announced = true;
    let name = client["name"].as_str().unwrap_or("an unnamed client");
    let client_version = client["version"].as_str().unwrap_or("");
    eprintln!("devid mcp: {name} {client_version} speaks MCP {version}; folder {cwd}");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Ctx {
        Ctx {
            daemon: Box::new(|req| match req {
                devid_daemon::protocol::Request::Status => Ok(json!({"ok": true, "version": "9.9.9"})),
                _ => Err("not in this test".into()),
            }),
            cwd: "/nowhere".into(),
        }
    }

    fn answer(session: &mut Session, line: &str) -> Value {
        match read(session, "/nowhere", line.as_bytes()) {
            Incoming::Reply(msg) => msg,
            Incoming::Call(call) => finish(&ctx(), &call),
            Incoming::Cancel(_) | Incoming::Nothing => panic!("no answer to {line}"),
        }
    }

    const META: &str = r#""_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": {}}"#;

    #[test]
    fn initialize_agrees_on_a_revision() {
        let mut s = Session::default();
        let msg = answer(
            &mut s,
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#,
        );
        assert_eq!(msg["id"], 1);
        assert_eq!(msg["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(msg["result"]["serverInfo"]["name"], "devid");
        assert_eq!(msg["result"]["capabilities"]["tools"]["listChanged"], false);
        assert!(msg["result"].get("resultType").is_none(), "a handshake result has no resultType");
        // A revision this server does not know gets its newest handshake revision.
        let msg = answer(
            &mut s,
            r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"1999-01-01"}}"#,
        );
        assert_eq!(msg["result"]["protocolVersion"], HANDSHAKE_VERSIONS[0]);
    }

    #[test]
    fn notifications_get_no_answer_and_cancel_names_the_request() {
        let mut s = Session::default();
        assert!(matches!(
            read(&mut s, "/", br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
            Incoming::Nothing
        ));
        match read(&mut s, "/", br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7}}"#) {
            Incoming::Cancel(id) => assert_eq!(id, 7),
            _ => panic!("expected a cancel"),
        }
        // A client's answer to a request (this server sends none) is ignored.
        assert!(matches!(read(&mut s, "/", br#"{"jsonrpc":"2.0","id":3,"result":{}}"#), Incoming::Nothing));
    }

    #[test]
    fn bad_input_gets_json_rpc_errors() {
        let mut s = Session::default();
        assert_eq!(answer(&mut s, "{nope")["error"]["code"], PARSE_ERROR);
        assert_eq!(answer(&mut s, r#"[{"jsonrpc":"2.0","id":1,"method":"ping"}]"#)["error"]["code"], INVALID_REQUEST);
        assert_eq!(
            answer(&mut s, r#"{"jsonrpc":"2.0","id":1,"method":"resources/list"}"#)["error"]["code"],
            METHOD_NOT_FOUND
        );
        let unknown = answer(&mut s, r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"nope"}}"#);
        assert_eq!(unknown["error"]["code"], INVALID_PARAMS);
        assert_eq!(unknown["error"]["message"], "Unknown tool: nope");
        let args = answer(
            &mut s,
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"status","arguments":[1]}}"#,
        );
        assert_eq!(args["error"]["code"], INVALID_PARAMS);
        assert_eq!(answer(&mut s, r#"{"jsonrpc":"2.0","id":"p","method":"ping"}"#)["result"], json!({}));
    }

    #[test]
    fn tool_results_carry_text_and_structured_content() {
        let mut s = Session::default();
        answer(&mut s, r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#);
        let msg = answer(&mut s, r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"status"}}"#);
        assert_eq!(msg["result"]["isError"], false);
        assert_eq!(msg["result"]["structuredContent"], json!({"version": "9.9.9"}));
        assert_eq!(msg["result"]["content"][0]["text"], r#"{"version":"9.9.9"}"#);
        // A daemon error is the tool's failure, for the agent to read.
        let msg = answer(&mut s, r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"sites"}}"#);
        assert_eq!(msg["result"]["isError"], true);
        assert_eq!(msg["result"]["content"][0]["text"], "not in this test");
        // 2025-03-26 has no structuredContent.
        let mut old = Session::default();
        answer(&mut old, r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#);
        let msg = answer(&mut old, r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"status"}}"#);
        assert!(msg["result"].get("structuredContent").is_none());
    }

    #[test]
    fn stateless_requests_name_their_revision() {
        let mut s = Session::default();
        let msg =
            answer(&mut s, &format!(r#"{{"jsonrpc":"2.0","id":1,"method":"server/discover","params":{{{META}}}}}"#));
        let result = &msg["result"];
        assert_eq!(result["resultType"], "complete");
        assert_eq!(result["supportedVersions"][0], "2026-07-28");
        assert_eq!(result["_meta"][SERVER_INFO_KEY]["name"], "devid");
        assert!(result["ttlMs"].is_u64() && result["cacheScope"] == "private");

        let msg = answer(&mut s, &format!(r#"{{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{{{META}}}}}"#));
        assert_eq!(msg["result"]["resultType"], "complete");
        assert!(msg["result"]["tools"].as_array().is_some_and(|t| !t.is_empty()));
        let msg = answer(
            &mut s,
            &format!(r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"status",{META}}}}}"#),
        );
        assert_eq!(msg["result"]["resultType"], "complete");
        assert_eq!(msg["result"]["structuredContent"]["version"], "9.9.9");

        let msg = answer(
            &mut s,
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"1900-01-01"}}}"#,
        );
        assert_eq!(msg["error"]["code"], UNSUPPORTED_VERSION);
        assert_eq!(msg["error"]["data"]["requested"], "1900-01-01");
        assert_eq!(msg["error"]["data"]["supported"][0], "2026-07-28");
    }

    #[test]
    fn change_tools_need_the_flag() {
        let call = r#"{"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "link"}}"#;
        let list = r#"{"jsonrpc": "2.0", "id": 2, "method": "tools/list"}"#;
        let init =
            r#"{"jsonrpc": "2.0", "id": 3, "method": "initialize", "params": {"protocolVersion": "2025-11-25"}}"#;

        let mut reading = Session::default();
        let refused = answer(&mut reading, call);
        assert_eq!(refused["error"]["code"], INVALID_PARAMS, "{refused}");
        let names = |msg: &Value| {
            msg["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].clone()).collect::<Vec<_>>()
        };
        assert!(!names(&answer(&mut reading, list)).contains(&json!("link")));
        assert!(answer(&mut reading, init)["result"]["instructions"].as_str().unwrap().contains("--allow-changes"));

        let mut changing = Session { allow_changes: true, ..Session::default() };
        assert!(matches!(read(&mut changing, "/nowhere", call.as_bytes()), Incoming::Call(_)));
        assert!(names(&answer(&mut changing, list)).contains(&json!("new_project")));
        assert!(
            answer(&mut changing, init)["result"]["instructions"].as_str().unwrap().contains("let these tools change")
        );
    }
}
