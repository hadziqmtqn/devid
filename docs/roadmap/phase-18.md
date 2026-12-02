# Phase 18 Plan: An MCP server for AI agents

> Scope: `devid mcp`, a Model Context Protocol server over stdio that coding agents (Claude Code, Codex, Cursor, VS Code, Claude Desktop) start themselves, so an agent can see a project's site, PHP, logs, databases and mail, and, only when the user allows it, change them; `devid mcp add`, which adds Devid to Claude Code and Codex with their own commands; and an AI Agents page in the app that does the same in one click (D-067)
> Verified against: 2026-12-02 (Devid 0.24.0-rc.1 on the M1 and the Ubuntu and Arch VMs, and 0.24.0 on the M1; rc.1's release run 46620894221 and 0.24.0's release run 46672222172; main 663b081; planned against Devid 0.23.0, main e44bf33; `protocol.rs`, `server.rs`'s accept loop and `Status`, `config.rs`, `db.rs`'s bind addresses, `paths.rs`, `commands.rs`'s login shell environment, `crates/cli/src/main.rs` and `setup.rs`'s `uninstall`, `crates/gui/src/api.rs`'s `doctor`, `crates/gui/ui/app.js`'s pages, the workspace's `Cargo.toml` files; the installed `~/.devid/bin/devid`; the web sources in "What others do" and "Sources")
> Status: accepted 2026-12-01 (D-067): the owner put MCP in Phase 18 and settled every open point (see "Owner's answers"). Written to run beside Phase 17 (Windows) without touching its files. **M1 built 2026-12-01** on branch `phase18-m1`: `devid mcp` with the seven read tools, both protocol forms and its tests; Claude Code 2.1.332 connects to it over 2026-07-28 (see "M1 results"). A session with a model, Claude Desktop, Codex and Cursor are still to check. **M2 done 2026-12-01** on branch `phase18-m2`: the six other read tools, and Claude Code reads a Laravel site's `.env` lines and its email through them on a throwaway Devid (see "M2 results"). **M3 done 2026-12-01** on branch `phase18-m3`: ten tools that change something, only with `--allow-changes`; on a throwaway Devid, Claude Code started MySQL, created a Laravel project, turned Xdebug on and started its Vite dev server (see "M3 results"). **M4 built 2026-12-01** on branch `phase18-m4`: `devid mcp add`, `remove` and `agents`, `uninstall`'s part, the guide and the Trust line (see "M4 results"); the check with the owner's own Claude Code moves to M6's rc, since it needs a `devid` with MCP installed. M4 merged 2026-12-01 (#182). **M5 built 2026-12-01** on branch `phase18-m5`, after the owner approved its board: the app's AI Agents page (see "M5 results"). M5 merged 2026-12-01 (#184). **M6 done 2026-12-01:** 0.24.0-rc.1 (from main 8363ca5) passed on the M1 and the Ubuntu and Arch VMs and in the owner's try of the app; the logos they asked for went in with #188, and 0.24.0 ships Phase 18 (see "M6: 0.24.0-rc.1 and 0.24.0"). **Done 2026-12-01:** 0.24.0 released, and the guide's page live on 2026-12-02 (see "0.24.0").

On 2026-11-30, with Phase 17's plan merged, the owner asked whether an MCP feature for AI agents could be worked on in parallel with Windows. Claude's answer was yes, starting with a plan, kept platform-neutral so that it does not collide with the Windows work. No MCP decision existed before this one. On 2026-12-01 the owner answered the plan's questions and placed it as Phase 18.

## Where things stand (2026-12-01)

- **One client for every interface:** the CLI, the TUI and the desktop app reach the daemon only through `protocol::request` (`crates/daemon/src/protocol.rs`). It sends one typed `Request` as a JSON line and reads one JSON reply with `ok`. An MCP server built on it needs no new daemon API for what agents want.
- **The transport is about to change:** `protocol::request` opens `run/devid.sock` with `std::os::unix::net::UnixStream`. Phase 17 replaces that with a named pipe on Windows (D-066). Code that calls `protocol::request` and never opens the socket itself gets the Windows transport with no change.
- **The daemon serves each connection on its own thread** (`server.rs`, the accept loop). A request that takes minutes, such as `NewProject`, holds only its own connection. The reply goes to whoever asked; the job runs in the daemon's thread either way.
- **What the protocol already exposes**, grouped the way an agent would use it:

  | Area | Reads | Changes |
  |---|---|---|
  | Devid itself | `Status` (version, web server, ports, DNS, PHP versions, updates) | `Stop`, `StopAll`, `StartAll`, `Restart`, `ServiceStop`, `ServiceStart`, `Update`, `Autostart`, `LoginItem`, `ShellPath` |
  | Sites | `Sites`, `LinkPreview` | `Link`, `Unlink`, `Park`, `Unpark`, `Ignore`, `Unignore`, `Isolate`, `Unisolate`, `AppSet`, `AppReset`, `AppPort` |
  | A site's commands (D-036, D-054) | in `Sites` | `CommandAdd`, `CommandRemove`, `CommandStart`, `CommandStop` |
  | Share (D-037) | in `Sites` | `ShareStart`, `ShareStop` |
  | PHP | `PhpList`, `PhpExtList`, `PhpExtCatalog`, `PhpExtProgress` | `PhpInstall`, `PhpUse`, `PhpExt`, `PhpExtInstall`, `PhpExtRemove` |
  | Web servers | `ServerList` | `ServerInstall`, `ServerUse` |
  | Logs | `Logs`, `LogRead` | `LogClear` |
  | Mail (D-049) | `MailList`, `MailMessage` (marks it read), `MailHeaders`, `MailRaw` | `MailSet`, `MailTest`, `MailClear`, `MailRead`, `MailDelete`, `MailSave` (writes to `~/Downloads`) |
  | Databases (D-061, D-065) | `DbList`, `DbUserList`, `DbEnv` (holds the password) | `DbInstall`, `DbStart`, `DbStop`, `DbUserAdd`, `DbUserCreateDatabases`, `DbUserPassword`, `DbUserRemove`, `DbCreate`, `DbPort`, `DbRemove` |
  | New projects (D-063) | `NewTemplates`, `NewProjectProgress` | `NewProject` |

- **Requests that name a site** take `site: Option<String>` and `cwd`, and the daemon picks the site that contains `cwd` when `site` is left out. An agent runs in a project's folder, so most tools need no site name.
- **Devid's databases listen on 127.0.0.1 only** (`db.rs`: `--bind-address`, `listen_addresses`, `--bind_ip`). The passwords `DbEnv` returns open nothing beyond this computer.
- **No async runtime:** the daemon and the CLI use threads from `std`. Their dependencies are serde, serde_json, toml, clap, ratatui, libc, ring, rcgen and time. The installed `devid` is 3.4 MB (`opt-level = "s"`, LTO, stripped).
- **The app already runs the CLI:** `crates/gui/src/api.rs` runs `devid doctor` through the user's interactive login shell (`$SHELL -ilc`), so it sees the user's PATH, and runs `devid self-update` directly.
- **The app's pages:** Sites, PHP, Web Server, Mail, Databases, Logs and Settings, in that order (`PAGES` in `crates/gui/ui/app.js`).
- **The daemon owns `config.toml`:** it keeps the config in memory and saves it; the CLI only reads it. Anything else Devid records goes in a file of its own.
- **The positioning today:** `docs/research/competitors-2026-11.md` lists "no AI features" under Trust, and notes users pushing back on Herd 2's AI features (herd-community#1773, #1776).

## What others do (2026-12-01)

- **Laravel Herd** ships `herd-mcp.phar` in the app bundle (`%USERPROFILE%/.config/herd/bin/` on Windows), run by the user's `php`. Laravel Boost registers it, or the user runs `claude mcp add herd php /Applications/Herd.app/Contents/Resources/herd-mcp.phar -e SITE_PATH="$(pwd)"` in the project. `SITE_PATH` names the project; without it the tools are global.
  - **Tools:** `find_available_services`, `get_all_php_versions`, `get_all_sites` and `get_last_deployment_information` (Forge) read. `install_service`, `start_or_stop_service`, `install_php_version`, `secure_or_unsecure_site` and `isolate_or_unisolate_site` change state, with no read-only mode in the docs.
  - **Also:** a `debug_site` prompt (queries, jobs, logs, dumps, outgoing HTTP) and a `site_information` resource (URL, environment, PHP and Node versions).
  - **The orphans (herd-community#1694, opened 2026-05-11, closed 2026-10-08):** 108 `herd-mcp.phar` processes with PPID 1 held about 620 MB and 67% CPU on an arm64 Mac; later reports counted 106, 140 and 1,326, the last at 574% CPU. A commenter traced it to the bundled `symfony/mcp-sdk` at `dev-main`: its transport reports itself connected forever and the server loops with `usleep(1000)`, so after the agent closes the pipe, `fgets` returns false in a loop and the process never exits. Another commenter found Claude Code starting a full set of MCP servers per session, per prewarmed spare process and per subagent, so each discarded parent left one behind. Herd 1.30.2 fixed it; the maintainers did not describe the fix.
- **DBngin** runs its own MCP server on the owner's M1 (its tools list, start, stop and delete DBngin's servers). An agent there sees both, so Devid's tool descriptions must say they mean Devid's servers, never DBngin's.
- **The clients** (how a user adds a stdio server):
  - **Claude Code:** `claude mcp add [options] <name> -- <command> [args...]`; scopes local (the default) and user write `~/.claude.json`, project writes `.mcp.json`; `claude mcp remove <name>` undoes it. To stop a stdio server on macOS and Linux it sends SIGINT, then SIGTERM after 100 ms, then SIGKILL after 400 ms more; on Windows it closes stdin and ends the process tree after 300 ms. Its docs give a default limit of 25,000 tokens for a tool's output (`MAX_MCP_OUTPUT_TOKENS`).
  - **Codex:** `codex mcp add <name> -- <command>`, written to `~/.codex/config.toml` as `[mcp_servers.<name>]` with `command` and `args`; `startup_timeout_sec` and `tool_timeout_sec` per server.
  - **Cursor:** `~/.cursor/mcp.json` or the project's `.cursor/mcp.json`, an `mcpServers` object with `command` and `args`; no command line to add one.
  - **VS Code (Copilot):** `.mcp.json` in the workspace or `~/.copilot/mcp-config.json` with `mcpServers`; `.vscode/mcp.json` with `servers` is the older form.
  - **Claude Desktop:** `~/Library/Application Support/Claude/claude_desktop_config.json`, `mcpServers`.
- **The protocol:** the current revision is 2026-07-28. It drops the `initialize` handshake: each request carries its protocol version and client capabilities in `_meta`, and a server must answer `server/discover`. Clients on 2025-11-25 and earlier still start with `initialize`. On stdio, a message is one line of JSON, nothing but MCP messages may go to stdout, logs may go to stderr, and the 2026-07-28 text says servers "SHOULD exit promptly when their standard input is closed or reads return end-of-file."
- **The official Rust SDK, `rmcp`:** 3.12.0, released 2026-11-26. Tokio is a required dependency, with futures, tokio-util, tracing, thiserror, indexmap, jiff, sha2 and two Unicode crates; the server feature adds schemars, and stdio needs `transport-io` on top. Its major version went 1.0 (2026-03-03), 2.0 (2026-06-29) and 3.0 (2026-07-28) in five months. It supports 2026-07-28 and stays compatible with 2025-11-25 and earlier.

## Ground rules

- **No resident process (D-052):** nothing in this phase runs while no agent is open. `devid mcp` lives exactly as long as the agent's pipe, and the daemon gains no thread, listener or timer for it.
- **Platform-neutral, so Phase 17 is untouched:**
  - MCP code reaches the daemon only through `protocol::request`, never opening `run/devid.sock` or any other socket or pipe itself.
  - No `libc`, no `std::os::unix`, no `cfg(unix)` and no signal handlers in MCP code. A test in CI fails if any appears in it.
  - **Where the code goes:** the server and `devid mcp add` in new files, `crates/cli/src/mcp/`; one subcommand in `crates/cli/src/main.rs`; one call in `setup.rs`'s `uninstall`; the app's page as one new block in `crates/gui/ui/app.js` and `app.css`, with its commands in `crates/gui/src/api.rs`. Nothing in `server.rs`, `protocol.rs`, `supervisor.rs` or `platform/`. If MCP needs a new `Request` after all, the variant goes at the end of the enum and its handler in a new function, so a merge with Phase 17's work stays mechanical. Phase 17's W5 also edits the app's files for Windows; the page lands as one block so a rebase stays simple.
- **Read-only by default:** a tool that changes anything exists only when the user turned changes on (see "Proposal"). MCP is not a security boundary: an agent with a shell can run `devid` itself. The default keeps an agent from changing Devid by accident, and the tools' annotations let the agent's client ask before a change.
- **Never on the system or on others' servers:** no tool reaches `sudo`, the helper, `/etc/resolver`, the CA's trust, LaunchAgents, the shell's startup files, self-update or uninstall. Devid's database tools act on Devid's servers only, never DBngin's (D-061).
- **Agents' files are theirs:** Devid never opens an agent's config file, to read or to write. It adds itself to an agent only with that agent's own command, and only when the user asks.
- **Nothing leaves the computer:** `devid mcp` makes no network request and sends no telemetry. Share (D-037), which puts a site on the internet, is not a tool in this phase.
- **Tests never touch the owner's Devid or agents:**
  - Tests run with a fake `HOME` and `DEVID_HOME` (as the CLI's tests do) on spare ports, and with stand-in `claude` and `codex` scripts on PATH that record their arguments.
  - On the M1, the read tools may talk to the installed 0.23.0 daemon; the change tools are tried on a throwaway Devid only.
  - `devid mcp add` with the owner's real Claude Code or Codex runs only with the owner's OK, since it writes their `~/.claude.json` or `~/.codex/config.toml`.

## Proposal (D-067)

- **`devid mcp`, over stdio:** the agent starts it, writes JSON-RPC lines to its stdin and reads replies from its stdout. It reads its first request before doing anything else, holds no state beyond the connection, and keeps nothing open to the daemon between calls: each tool call is one `protocol::request`.
  - **When stdin closes, it exits.** The reading loop blocks on stdin, and end of file ends the process at once, even with a call in flight; the daemon finishes or drops that call on its own thread. There is no polling loop anywhere, so an EOF cannot become a spin like Herd's.
  - **Signals:** none are caught, so Claude Code's SIGINT ends it as the default action does.
  - **Orphans:** M1 starts `devid mcp` under a parent, kills the parent with SIGKILL, and checks that it exits; it does the same with a grandchild that inherits the pipe. If any case leaves a process alive, a parent check goes into `platform/` (Unix: the parent's PID; Windows, which has no parent PID that outlives the parent: a handle to the parent opened at startup with `SYNCHRONIZE` and waited on), called from MCP code through a neutral function, and the Phase 17 session is told so its `platform/windows.rs` carries the Windows side. A blocked read on stdin also returns end of file on Windows when the agent dies, so EOF stays the first defence everywhere.
  - **Cost:** one process per agent session, and Claude Code starts one per subagent too. M1 measures its RSS while waiting; the code pages of `devid` are shared between processes, so each one's own memory should stay at a few MB. The budget: under 5 MB of private memory each, and no CPU while waiting.
- **Which site:** the agent's working folder, as Herd's `SITE_PATH` does, but with nothing to set. `devid mcp` sends its own `cwd` with every request that takes one, and every site tool also takes an optional `site` name. M1 records the folder each client starts it in; where a client starts it elsewhere (Claude Desktop does not run in a project), `--cwd <path>` sets it.
- **The daemon off:** a tool call answers with an error result carrying `protocol::request`'s own message, that the daemon is not running and how to start it. `devid mcp` never starts the daemon.
- **Protocol:** a small JSON-RPC layer in Devid's own code, over serde_json, which the workspace already has:
  - `initialize`, `notifications/initialized` and `ping` for clients on 2025-11-25, 2025-06-18 and 2025-03-26;
  - `server/discover` and the version in each request's `_meta` for clients on 2026-07-28;
  - `tools/list` and `tools/call`; nothing else in this phase.
  - A tool's failure is a result with `isError: true` and the daemon's message, which the agent reads; an unknown method or tool is a JSON-RPC error.
  - Each result carries the daemon's JSON as `structuredContent` and the same JSON as text. Long output is cut (logs to their last 200 lines and 32 KB, mail bodies to 32 KB) with a note saying so, to stay under Claude Code's 25,000-token default.
  - **Not chosen, `rmcp`:** it brings Tokio and about a dozen crates into a workspace that has no async runtime, to serve four methods over stdio. Its major version changed three times in 2026, and Devid would follow each. The layer Devid needs is estimated at a few hundred lines with tests, and the MCP Inspector and the real clients check it. If Devid later serves MCP over HTTP, `rmcp` is reconsidered then.
- **Tools, read-only (always there):**

  | Tool | Request | What the agent gets |
  |---|---|---|
  | `status` | `Status` | Devid's version, web server, ports, PHP versions, default PHP, updates |
  | `sites` | `Sites` | every site: name, URL, folder, type, PHP, local port, commands, on demand |
  | `site` | `Sites`, else `LinkPreview` | this folder's site with its `https://<name>.test` URL and its subdomains (D-065); or, for a folder Devid does not serve, what `devid link` would make of it |
  | `php_versions` | `PhpList` | installed versions and the default |
  | `php_extensions` | `PhpExtList` | a version's bundled and installed extensions, Xdebug and PCOV on or off |
  | `logs` | `Logs` | the log files: web server, PHP, each site's commands |
  | `read_log` | `LogRead` | a log's tail, cut as above |
  | `databases` | `DbList` | Devid's MySQL, PostgreSQL and MongoDB: running or not, series, ports |
  | `db_accounts` | `DbUserList` | an engine's accounts |
  | `db_env` | `DbEnv` | the `.env` lines for one of Devid's local accounts, password included (127.0.0.1 only; owner's answer 4) |
  | `mail` | `MailList` | the newest messages, or those matching a Mailpit search |
  | `mail_message` | `MailMessage` | one message's text and HTML, cut as above; Mailpit marks it read, the one thing a read tool changes |
  | `new_templates` | `NewTemplates` | what `devid new` can make, and what each template needs |

  Each is marked `readOnlyHint`. Descriptions name Devid and say what the tool is for ("Devid's own MySQL, not DBngin's").
- **Tools that change something (only with `--allow-changes`):**

  | Tool | Requests | Notes |
  |---|---|---|
  | `link` | `Link` | serve a folder; `unlink` is not a tool |
  | `isolate` | `Isolate`, `Unisolate` | pin this site to a PHP version, or unpin it |
  | `php_extension` | `PhpExt` | Xdebug or PCOV on or off; restarts that version's php-fpm |
  | `commands` | `CommandStart`, `CommandStop` | start or stop the site's saved commands (dev servers); adding a command (a shell line) is not a tool |
  | `restart` | `Restart` | restart PHP or the web server |
  | `db_start` | `DbStart` | start Devid's server for an engine; may download it first |
  | `db_create` | `DbCreate` | a database |
  | `db_user_add` | `DbUserAdd` | an account with its own database; returns the `.env` lines |
  | `mail_clear` | `MailClear` | delete every message, for a test that starts empty |
  | `new_project` | `NewProject`, `NewProjectProgress` | make a project; the call returns when the job ends, and M1 checks each client's tool timeout against a Laravel project's few minutes |

  Each is marked with MCP's hints (`destructiveHint` for `mail_clear`, `openWorldHint` for downloads), so a client that asks before a change asks here.
- **Never tools:** stopping the daemon or everything (`Stop`, `StopAll`), `Autostart`, `LoginItem`, `ShellPath`, `Update`, PHP and web server installs and switches, `Unlink`, `Unpark`, `DbStop`, `DbPort`, `DbRemove`, `DbUserRemove`, `DbUserPassword`, `CommandAdd`, `AppSet`, `AppPort`, `MailSave`, Share, adding Devid to or removing it from an agent, and everything outside the protocol (setup, helper, uninstall, self-update). Each is one command for the user, and none is something an agent needs to do its work on a project.
- **Turning changes on (owner's answer 2):** the flag `--allow-changes` in the agent's registration, `devid mcp --allow-changes`. No Devid setting holds it, so the user sees it where Devid is registered and can give one agent changes and another none. Without it, `tools/list` holds the read tools only.
- **Adding Devid to an agent (owner's answer 3):**
  - **`devid mcp add claude`** runs Claude Code's own command at once and prints it with its output: `claude mcp add --scope user devid -- <home>/.devid/bin/devid mcp`. The user scope makes Devid's tools available in every project; the working folder picks the site.
  - **`devid mcp add codex`** runs `codex mcp add devid -- <home>/.devid/bin/devid mcp`, which writes `~/.codex/config.toml`.
  - **`--allow-changes` on `add`** puts the flag into the registered command. An entry named `devid` that already exists is removed first with the agent's own remove command, so `add` also switches the flag.
  - **`devid mcp remove claude|codex`** runs `claude mcp remove --scope user devid` or `codex mcp remove devid`.
  - **The command registered** is the absolute path to `devid`, written out, since apps started from the Dock do not get the shell's PATH (D-053). Self-update replaces `devid` in place, so the path stays valid.
  - **Cursor, VS Code and Claude Desktop** have no command to add a server, so Devid prints their JSON for the user to paste and does not edit their files.
  - **What Devid added** goes in a small file of its own in `~/.devid`, not in `config.toml`: each agent, and whether its entry carries `--allow-changes`. `devid mcp agents [--json]` lists every client: whether its command is on PATH, what Devid added, and the JSON for the others.
  - **Uninstall:** `devid uninstall` removes what that file lists, with each agent's own remove command, so no agent is left starting a `devid` that is gone.
  - **Help:** `devid mcp` run in a terminal (stdin is a terminal, `std::io::IsTerminal`, which works on every platform) prints how to add Devid to each client, to stderr, and exits.
  - **The guide:** `/docs/mcp` in English and Indonesian.
- **The app's AI Agents page (owner's answers 3 and 6):**
  - **Its own item in the sidebar,** after Logs and before Settings, not a section inside Settings: someone new to Devid sees at once that the feature exists, and Settings stays short.
  - **One line** on what it gives an agent; MCP and the rest go in an (i) tooltip (D-055).
  - **Claude Code and Codex:** an Add button each. It runs `devid mcp add claude|codex` through the same helper as `devid doctor`, which M5 turns into one function in `api.rs`: on macOS it runs `devid` in the user's login shell, so `claude` and `codex` are found on the user's PATH. Phase 17's W5 swaps in its Windows side there, where PATH comes from the registry and `devid` runs directly. Once added, the row says so and offers Remove. Where an agent's command is not on PATH, its row says it is not installed.
  - **Cursor, VS Code and Claude Desktop:** their JSON with a Copy button.
  - **An "Allow changes" switch,** off by default: what is added or copied carries `--allow-changes` when it is on, and switching it re-adds the agents Devid added.
  - **The page reads `devid mcp agents --json`,** never the agents' files.
  - **A design board first,** which the owner approves, as for Phase 15's New project sheet. The board also settles the page's name; the working name is AI Agents, since "MCP" alone tells a newcomer nothing.
- **Interfaces:** the CLI and the app. The TUI gets nothing in this phase; `devid mcp add` covers its users.

## M1: what the first milestone must answer

1. **Clients:** which protocol version does each of Claude Code, Codex, Cursor and Claude Desktop send (the `initialize` handshake or 2026-07-28's `_meta`)? Which working folder does each start `devid mcp` in?
2. **Exit:** does `devid mcp` exit within 100 ms when stdin closes, with and without a call in flight? After SIGKILL of its parent, and of the parent with a grandchild holding the pipe? Is a parent check needed at all?
3. **Cost:** its private memory and CPU while waiting, on the M1; the size `devid` grows by.
4. **Timeouts:** each client's limit for one tool call, against `new_project` for Laravel and a first `db_start` that downloads.
5. **Output:** does a 200-line log tail fit each client's limit, and is `structuredContent` shown or ignored?
6. **A dropped call:** when the agent quits during `new_project`, does the daemon's job finish and its progress stay readable?
7. **Adding:** does `claude mcp add --scope user` keep the absolute path and `mcp --allow-changes` after `--`, and what do `claude` and `codex` print when an entry named `devid` already exists? Does the app's login-shell run find both on the M1?

## M1 results (2026-12-01)

- **Built** on branch `phase18-m1`, from main abf3367:
  - `devid mcp [--cwd <path>]` in `crates/cli/src/mcp/`: `mod.rs` holds the stdio loop, `rpc.rs` the JSON-RPC layer for both forms, and `tools.rs` the seven read tools. `main.rs` gains one subcommand. No new dependency.
  - **The handshake form:** `initialize` for 2024-11-05 to 2025-11-25, `ping`, and `notifications/cancelled`, whose request then gets no answer.
  - **The 2026-07-28 form:** `server/discover`; the version in each request's `_meta`; `resultType` and the server's name in each result; error -32022 for a version Devid does not speak.
  - **Answers:** each tool's answer is the daemon's JSON, as `structuredContent` (2025-06-18 and later) and as text. `read_log` gives the last 200 lines, at most 1000, and at most 32 KB.
  - **In a terminal,** `devid mcp` prints how to add it to Claude Code, Codex and the JSON-configured clients, and exits.
- **Tests:**
  - 9 unit tests (the protocol, `site`, `php_extensions`, the log cut).
  - 5 integration tests in `crates/cli/tests/mcp.rs`: both forms against a test daemon with all seven tools; a stopped daemon; end of file, idle and with a call held by a daemon that never answers; SIGKILL of a stand-in agent; and a check that `src/mcp/` holds no `libc`, `std::os::`, `cfg(unix)`, `UnixStream` or socket path.
  - All pass on the M1, with clippy and fmt clean. Ubuntu CI runs them on the pull request.
- **1. Clients:**
  - **Claude Code 2.1.332 speaks 2026-07-28.** Its health check (`claude mcp list`) probes with `server/discover` (id `server-discover-probe-1`), then sends `tools/list` with `_meta` and no `initialize`, and reports Connected. It sends its own name and version in `_meta`, and capabilities for roots and elicitation, which this server does not use. The check ran with a throwaway `CLAUDE_CONFIG_DIR`, so the owner's `~/.claude.json` was not touched.
  - **It starts the server in its own working folder,** the project, so `site` needs no `--cwd`.
  - **Not checked yet:** Codex and Cursor are not installed on the M1. Claude Desktop is, but checking it means adding Devid to the owner's `claude_desktop_config.json`.
- **2. Exit** (from a Node script that starts `devid mcp` the way Node-based agents do, `child_process.spawn` with pipes):
  - **When stdin closes,** it exits in 1 to 3 ms, idle and with a call in flight.
  - **When the agent is killed with SIGKILL,** it ends within about 11 ms, including the `ps` polling. The agent's other child holds no copy of the pipe (lsof), since Node opens its pipes close-on-exec; Rust's standard library does the same.
  - **A process that keeps the pipe's write end** (in the test, a shell's child that inherited it) keeps `devid mcp` waiting, and it ends when that process ends, as any pipe stays open while it has a writer. No client checked hands its pipe on.
  - **So no parent check:** end of file is enough, and M1 adds nothing to `platform/`.
- **3. Cost** (release build, M1):
  - **Idle:** 1.7 MB physical footprint (3.3 MB RSS, which counts the shared code pages), one thread, and no CPU over 10 s.
  - **After six read calls against the owner's daemon:** 2.0 MB, still one thread. Each call's thread ends with the call.
  - **Size:** `devid` grows from 3,388,016 to 3,454,240 bytes, 65 KB or 2%.
- **4. Timeouts:** M1's tools answer in milliseconds. A client's limit matters for `new_project` and a first `db_start`, which come in M3, so M3 measures it against them.
- **5. Output:**
  - **Answers from the owner's daemon:** `sites` is 7.5 KB of JSON, and its whole line 16 KB, since the text and `structuredContent` each carry it. `status` is 2.3 KB, the others under 1 KB. A log's tail is cut at 32 KB.
  - **Limits:** even counted twice, that stays far inside Claude Code's 25,000-token default.
  - **Still open:** whether Claude Code hands the model the text or `structuredContent` needs a session with the model.
- **6. A dropped call,** read from the code: the daemon runs `NewProject` on the connection's own thread (`server.rs`, `new_project`) to its end, whether or not the client is still there. Writing the reply then fails and is logged; Rust ignores SIGPIPE, so the daemon carries on. `NewProjectProgress` keeps the last job. M3 checks it end to end with `new_project`.
- **7. Adding** (Claude Code 2.1.332, in a throwaway config):
  - **Storage:** `claude mcp add --scope user devid -- /abs/devid mcp --allow-changes` stores `"command": "/abs/devid"` and `"args": ["mcp", "--allow-changes"]` unchanged.
  - **The same name again** fails: "MCP server devid already exists in user config", exit 1. So `devid mcp add` removes the entry first, as planned. `claude mcp remove --scope user devid` removes it.
  - **With `CLAUDE_CONFIG_DIR` set,** the file is `$CLAUDE_CONFIG_DIR/.claude.json` instead of `~/.claude.json`.
  - **The login shell** (`zsh -ilc`) finds `claude` in `~/.local/bin`. Codex is not installed, so its answer waits.
- **D-067 holds.** The 2026-07-28 form is what Claude Code speaks today, not only a later client's.

## M2 results (2026-12-01)

- **Built** on branch `phase18-m2`, from main a6c6c46, in `crates/cli/src/mcp/` only; nothing in the daemon, since each tool is a request the daemon already answers:
  - `databases` (`DbList`), `db_accounts` (`DbUserList`) and `db_env` (`DbEnv`), each taking `mysql`, `postgresql` or `mongodb` and describing them as Devid's own servers, not DBngin's;
  - `mail` (`MailList`): 20 messages by default, 50 at most, with Mailpit's search and `unread`;
  - `mail_message` (`MailMessage`): the text, cut to 32 KB; the HTML, cut to 32 KB, only with `html: true` or when there is no text; a note says what was left out;
  - `new_templates` (`NewTemplates`).
  - The server's instructions and the terminal help now name databases, Mail and templates, and say that reading a message marks it read, the one thing a read tool changes.
- **Tests:** 4 more unit tests (the engines, the mail limits, the message's text and HTML and their cut), and the integration test now lists all 13 tools and calls the new ones against a test daemon whose databases have never run and whose Mail is off, so each failure reaches the agent as the daemon's own message. fmt, clippy and every test pass on the M1.
- **Against the owner's daemon on the M1** (0.23.0, read only, passwords hidden in the output; `mail_message` only on messages already read):
  - `databases`: 753 bytes; Devid's MySQL 8.4 (3307) and PostgreSQL 18 (5433) are configured and off, MongoDB never ran.
  - `db_env` answers for a server that is off, from its saved port: `DB_CONNECTION`, `DB_HOST=127.0.0.1`, `DB_PORT`, `DB_USERNAME` and `DB_PASSWORD`, 145 to 158 bytes. `db_accounts` needs the server running and says how to start it.
  - `mail`: 100 messages came to 47.7 KB, which the answer carries twice, near 95 KB or about 24,000 tokens, close to Claude Code's 25,000-token default. So the most is 50, about 12,000 tokens; the default, 20, about 5,000.
  - `mail_message`: 1.2 KB with the text alone and a note that HTML exists; 5.8 KB with `html: true`.
  - `new_templates`: 1.2 KB, all 15 templates.
- **The agent's check, done** (2026-12-01, with the owner's OK), on a throwaway Devid:
  - **The throwaway:** this branch's `devid` in a `DEVID_HOME` under `$TMPDIR`, which keeps MySQL's socket path short, with a test `HOME` and spare ports: 18088/18443, DNS 15353, MySQL 13306, Mail 28525/28526. It got PHP 8.5, nginx and Composer as `scripts/new-e2e.sh` does them, then `devid mail on` and `devid new laravel --db mysql shop` (21 s). The site sent one email through Laravel's mailer.
  - **The agent:** Claude Code 2.1.332 in `-p` mode, run in the project's folder, with Devid added only through `--mcp-config` and `--strict-mcp-config`, so the owner's config was not touched. Read, Bash, Grep and Glob were blocked, so the agent could not open `.env` itself.
  - **What it did:** it called `site`, `db_accounts`, `mail` and `db_env` (`mysql`, account `shop`). It gave the six `DB_` lines for MySQL on 13306, with the same password as the project's `.env`, and the email's tracking code, which `mail`'s snippet already held. 6 turns, about $0.16.
  - **Afterwards:** the throwaway daemon stopped with all of its servers, no process was left, and its folder was deleted. The owner's Devid, DBngin and dev servers kept running, and `~/.zshrc` and `~/.zshenv` stayed as they were.

## M3 results (2026-12-01)

- **Built** on branch `phase18-m3`, from main af1a15e:
  - **`devid mcp --allow-changes`,** a flag in `main.rs` (the one line outside `src/mcp/`; the Phase 17 session was told the branch first). Without it, `tools/list` holds the 13 read tools and a call to any other tool is a JSON-RPC error. The server's instructions say which of the two it is.
  - **Ten tools** in `tools.rs`, in their own list:
    - `link`: a folder, by default the one the agent works in; a relative path is taken from there.
    - `isolate`: a version, or `default` to unpin.
    - `php_extension`: Xdebug or PCOV, for the site's PHP by default.
    - `commands`: start or stop the site's saved commands.
    - `restart`: `php` (the site's), `php-8.x`, or `web` (the server in use).
    - `db_start`, `db_create`, `db_user_add`: the account's password is always generated.
    - `mail_clear`.
    - `new_project`.
  - **Each change tool says `readOnlyHint: false`.** Only `mail_clear` is `destructiveHint: true`, and only `db_start` and `new_project`, which download, are `openWorldHint: true`, so a client that asks before a change can ask more firmly there.
  - **Still not tools:** removals, `DbStop`, password changes, adding a command, Share, and everything with sudo.
- **Tests:**
  - 4 more unit tests (16 in all): each change tool sends the exact request (`Request` compares) for the folder's site, checks its input before asking the daemon, and is missing without the flag. The hints are checked too.
  - 1 more integration test: without the flag, 13 tools and `link` refused; with it, 23 tools, and the agent links its folder and pins its PHP against a test daemon.
  - fmt, clippy and every test pass on the M1.
- **The agent's check** (2026-12-01, owner's OK), on a throwaway Devid set up as in M2.
  - **No database build yet:** MySQL had never been downloaded in it.
  - **Node:** a symlink `.nvm` in the test `HOME` let Devid find the owner's Node 24 for the starter kit.
  - **The agent:** Claude Code 2.1.332 in `-p` mode, Devid added through `--mcp-config` with `mcp --allow-changes`, and Read, Bash, Grep, Glob, Edit and Write blocked. It was asked to start MySQL, create a Laravel project with the Livewire kit and MySQL, turn Xdebug on, and start the dev server.
  - **What it called:** `db_start` (9.9 s, the download included), `new_templates` (10.2 s, at the same time), `new_project` (`laravel`, `livewire`, `mysql`: 37.2 s), `php_extension` (0.1 s), `commands` (`start vite`) and `site`. 67 s in all, 8 turns, about $0.20.
  - **Checked with the CLI afterwards:**
    - MySQL 8.4.13 running on 13306;
    - Xdebug on for PHP 8.5;
    - `vite` running;
    - `https://shop.test:18443/` answering 200 with Laravel's page.
  - **DBngin's MySQL and PostgreSQL** were the same processes before and after.
- **4. Timeouts:** Claude Code waited 37 s for `new_project` and 10 s for a first `db_start` without a timeout, so neither needs progress notifications for now. A kit with a slow network takes longer; M6's rc checks a cold one.
- **6. A dropped call, end to end:**
  - `devid mcp` called `new_project` (Laravel), and its stdin closed 4 s in.
  - The process ended 5 ms later.
  - The daemon logged one "Broken pipe" when it wrote the reply, kept running, and finished the job: `NewProjectProgress` said `done` with no error and all three steps done, and the site was served.
- **Afterwards:**
  - The throwaway daemon stopped with all of its servers, Vite included, no process was left, and its folder was deleted (the symlink only; `~/.nvm` is intact).
  - The owner's Devid kept running, and `~/.zshrc` and `~/.zshenv` stayed as they were.
- **One note from the agent:** the throwaway's port 18443 makes Laravel's `APP_URL` carry the port, which Devid's Vite advice flags. A normal install on 443 does not, so nothing changes for M3.

## M4 results (2026-12-01)

- **Built** on branch `phase18-m4`, from main e5a50b2; the Phase 17 session was told the branch first, since W3a was not merged yet.
  - **`crates/cli/src/mcp/agents.rs`:**
    - `devid mcp add claude|codex [--allow-changes]` runs the agent's own command with the absolute path to Devid's installed `devid`, or the running one where none is installed:
      - `claude mcp add --scope user devid -- … mcp`;
      - `codex mcp add devid -- … mcp`.
    - It removes an entry named `devid` first, since Claude Code refuses a second (M1), so `add` also switches the flag.
    - `devid mcp remove [agent]` runs the agent's remove; with no agent, every agent Devid was added to.
    - `devid mcp agents [--json]` says, for Claude Code and Codex, whether the command is on PATH and what Devid added, and gives the entry for Cursor and Claude Desktop (`mcpServers`) and VS Code (`servers`, `"type": "stdio"`).
  - **Where `DEVID_HOME` is set** (a second install, a test), the entry carries it: `-e` for Claude Code, placed last before `--` since its `-e` takes several values; `--env` for Codex.
  - **The record:** `<Devid's home>/mcp-agents.json` says which agents Devid added and with which flag. It goes once it is empty.
  - **Finding `claude` and `codex`:** PATH is searched with PATHEXT's extensions too where that variable is set, so `claude.cmd` resolves on Windows (Phase 17) with no OS-specific code in `src/mcp/`.
  - **`main.rs`:** the `Mcp` command gains its three subcommands. `devid mcp` with no subcommand serves MCP as before.
  - **`setup.rs`:** `devid uninstall` removes Devid from the recorded agents before `devid` is deleted, so no agent is left starting a program that is gone. `--dry-run` names them.
  - **The terminal help** (`devid mcp` in a terminal) now points at `devid mcp add` and `devid mcp agents`.
- **Tests:**
  - 2 unit tests: each agent's arguments, and `claude -e` right before `--`.
  - 1 integration test with stand-in `claude` and `codex`, which keep one entry, refuse a second as Claude Code does, and fail `remove` when there is nothing. It covers:
    - `agents --json`;
    - `add`, then `add --allow-changes`, which removes first;
    - `add codex`;
    - `remove codex`;
    - `uninstall --dry-run`, which names Claude Code and changes nothing;
    - `remove` with no agent;
    - a refused `add cursor`, and an agent missing from PATH.
  - fmt, clippy and every test pass on the M1.
- **The guide:** devid-site branch `docs/mcp`, built locally:
  - `/docs/mcp` in English and Indonesian ("AI agents (MCP)", after Databases in the menu);
  - a line on the Uninstall page in both languages.
- **README:** an "AI agents" item under "What you get".
- **The competitors note's Trust line** (owner's answer 1): "no AI built in. An optional MCP server for your own agent (D-067): read-only unless you allow changes, no resident process, free."
- **Still to do for M4's row, moved to M6's rc:**
  - `devid mcp add claude` registers the installed `~/.devid/bin/devid`. On the M1 that is 0.23.0, which has no `devid mcp`, so the check with the owner's own Claude Code (with their OK, since it changes their `~/.claude.json`) needs an rc installed.
  - Codex, which is not installed on the M1.
  - The JSON in Cursor and Claude Desktop.

## M5 results (2026-12-01)

- **The board:** "Fase 18: AI agents" on the Devid Redesign canvas. It holds the page, changes allowed with both agents added, Codex not installed, and a failed Add. The owner approved it on 2026-12-01, with the name AI Agents.
- **The owner's board comments, the same day:** the sidebar icon became sparkles instead of a plug, and every tooltip's (i) became a (?), on every page of the app and on the boards (D-055, amended). Official logos for Claude Code and Codex wait for the owner's answer on fetching the providers' SVGs.
- **Built** on branch `phase18-m5`, from main 76af213; the Phase 17 session was told the branch and the files first.
  - **`crates/gui/src/api.rs`:**
    - `devid_in_shell(args, limit)` runs `devid <args>` in the user's interactive login shell. `doctor` now uses it too, and Phase 17's W5 adds its Windows side there.
    - Three commands:
      - `mcp_agents` gives `devid mcp agents --json`, skipping anything the shell's startup files print first;
      - `mcp_add(agent, allow_changes)` runs `devid mcp add`;
      - `mcp_remove(agent)` runs `devid mcp remove`.
    - `mcp_add` and `mcp_remove` reply with the command that ran (the `$ ` line), the agent's own lines, the last line, and the error. Only `claude` and `codex` are accepted.
  - **`build.rs`, `capabilities/main.json`, `main.rs`:** the three commands, and `agents` as a start page.
  - **`crates/gui/ui/app.js` and `app.css`:** the `agents` page, after Logs and before Settings:
    - **The title** has an (i) for MCP; the subtitle is the one line on what an agent gets.
    - **Allow changes:** a switch with its (i). With agents added, it runs `mcp_add` again for each with the new flag. With none, it only sets what Add and the JSON carry.
    - **Agents:** Claude Code and Codex.
      - Add or Remove, as `act` runs them.
      - A toast shows the command that ran, or the error with the agent's own words.
      - A row whose command is not on PATH says it is not installed and has no button.
    - **Other apps:** Cursor, VS Code and Claude Desktop. Each shows the file to paste into and its entry, with `command` before `args` and lists on one line, plus Copy.
    - **The list** is asked for when the page opens and after a change, then once a minute at most, since each ask starts a login shell. Polling every 2 s does not run it.
- **Tests:**
  - 2 unit tests in `api.rs`: `mcp_reply` keeps the command and the agent's lines, failed or not; `agents_list` skips what the shell prints first.
  - **The login-shell runs, on the M1:** the exact `zsh -ilc '"$0" "$@"' devid mcp …` with a fake HOME, whose `.zshrc` prints a line with braces and puts a stand-in `claude` first on PATH, with `env -i` so the real `claude` is not found.
    - `agents --json` found the stand-in and no `codex`.
    - `add claude` and `add claude --allow-changes` ran the stand-in's remove and then add, with `-e DEVID_HOME` before `--`.
    - `add codex` failed with "not on PATH".
    - `remove claude` ran the stand-in's remove, and `mcp-agents.json` went once it was empty.
  - **The page, in the browser pane,** with a stand-in `invoke` that answers with those replies, in light and dark:
    - Add showed "Adding…", then Added, "Its tools only read." and the command in the toast.
    - The switch added Devid again with `--allow-changes`, and the JSON gained it.
    - VS Code's Copy copied its entry, with `"type": "stdio"`.
    - Remove worked, and a failing Add showed the agent's error.
  - fmt, clippy and every test pass on the M1.
- **Still to do for M5's row, at M6's rc:**
  - The owner tries the page in the real app, with their own Claude Code (it changes `~/.claude.json`, so with their OK).
  - The installed `devid` must have MCP for that.

## M6: 0.24.0-rc.1 and 0.24.0 (2026-12-01)

- **The release:** tag `v0.24.0-rc.1` ran release.yml (run 46620894221) with every job green, and devid-binaries got `devid-v0.24.0-rc.1` as a pre-release; Latest stayed 0.23.0.

- **On the M1:**
  - rc.1 installed with `install.sh --gui --no-sudo`; `doctor` all ok. DBngin, cloudflared and the shell files were untouched.
  - `devid mcp add claude` added Devid to the owner's Claude Code (user scope, Connected). A `claude -p` session in `~/Projects/test-laravel`, with only Devid's tools, read the site's URL, PHP version and Xdebug state.
- **The owner's try of the AI Agents page:** everything worked: Add, Remove, the switch, the JSON tabs and Copy.
  - One change asked for on the board: the official logos instead of the "CC" and "Cx" letters.
  - #188 (merged as 1db2967) draws them: Claude's mark on Claude's clay (#D97757) for Claude Code, and OpenAI's mark on black for Codex. The path data comes from Simple Icons 15.0.0 (CC0); the marks stay their owners' trademarks and only name the agent.
  - It changes only `app.js` and `app.css`, and it went into 0.24.0 without another rc.
- **On the VMs (the CLI), one script per VM: install, a parked site, then `devid mcp`:**

  | Check | Ubuntu 24.04 | Arch |
  |---|---|---|
  | Install with `DEVID_VERSION=0.24.0-rc.1`, setup, `doctor` | all good | all good |
  | A parked PHP site over 443 | `hello 8.5.13` | `hello 8.5.13` |
  | `devid mcp agents`, no agent installed | both "not installed", JSON with the Linux path | same |
  | `devid mcp` over stdio | protocol 2025-06-18, 13 tools; 23 with `--allow-changes` | same |
  | `site` and `php_extensions` calls | the site's data, the bundled extensions | same |
  | `mcp add` and `remove` with a stand-in `claude` | the right `claude mcp` commands; "added, its tools only read" | same |
  | Idle memory | daemon 3.6 MB, nginx 11 MB, php-fpm 38 MB | daemon 5.8 MB, nginx 11 MB, php-fpm 44 MB |
  | `uninstall --purge` | shell files, CA bundle, resolver, NSS and nft as before | the same, resolved off again and NetworkManager on |

- **A tool call sent just before stdin closes gets no answer.** The first VM run piped its requests and closed stdin at once, so the `site` call was dropped. This is by design since M3: a closed stdin means the agent is gone. With stdin held open, the calls answered on both VMs and on the M1.
- **Not tried with Devid:** Codex, Cursor and VS Code (not installed on the M1) and Claude Desktop (its config is the owner's to change). Their entries are the ones `devid mcp agents` prints, and the guide covers them.

## 0.24.0 (2026-12-01)

- **Released:** the owner merged #190 (main 663b081) and tagged `v0.24.0`. Release run 46672222172 passed every job on its first attempt: both macOS builds, Linux, `arch-e2e` and publish.
- **Published:** `devid-v0.24.0` in devid-binaries has been GitHub's Latest since 15:04 UTC, with 9 files. Each file listed in `checksums.txt` matches GitHub's digest, and `devid-latest` carries the release. `install.sh` is the same as rc.1's.
- **The owner's M1:** `devid self-update --no-sudo` took it from rc.1 to 0.24.0, the app included.
  - `devid doctor` said all good. The eight sites answered as before, and DBngin's servers, the cloudflared tunnel and the shell files were untouched.
  - The Devid entry stays in the owner's Claude Code, with `--allow-changes` since their try of the app's switch.
- **The guide:** devid-site#28's three commits reached devid-site's main directly (d025eb8), so #28 was closed with nothing left to merge.
  - Vercel did not deploy that push; after 14 minutes there was still no status on the commit.
  - The owner redeployed it from Vercel. `/docs/mcp` and `/id/docs/mcp` have been live since 2026-12-02 00:30 UTC, with the roadmap's 0.24 entry, dated 1 December 2026, and the landing page's latest release.
- **Main's CI on 663b081 (run 46672072448):** `linux-e2e` failed while downloading `runtime-latest/manifest.json`: GitHub's release download answered HTTP 618. The same URL answered 200 minutes later. The job was re-run on the same commit (attempt 2, 2026-12-02) and passed, so the whole run is green.
- **Phase 17:** its session was told the tag exists, so its Windows PRs (#186, #187, #189) can follow; Windows ships as 0.25.0.
- **Still untried with Devid:** Codex, Cursor, VS Code and Claude Desktop. Their entries are the ones `devid mcp agents` prints, and the guide covers them.

## Sources (2026-12-01)

- **Herd:**
  - https://herd.laravel.com/docs/macos/advanced-usage/ai-integrations
  - https://herd.laravel.com/docs/windows/advanced-usage/ai-integrations
  - https://github.com/beyondcode/herd-community/issues/1694
- **The protocol:**
  - https://modelcontextprotocol.io/specification/versioning
  - https://modelcontextprotocol.io/specification/latest/changelog
  - https://modelcontextprotocol.io/specification/latest/basic/transports/stdio
  - https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle
  - https://modelcontextprotocol.io/specification/latest/server/tools
- **`rmcp`:** https://github.com/modelcontextprotocol/rust-sdk, https://docs.rs/crate/rmcp/latest and https://crates.io/api/v1/crates/rmcp/3.12.0/dependencies
- **The clients:**
  - https://code.claude.com/docs/en/mcp
  - https://developers.openai.com/codex/mcp
  - https://cursor.com/docs/mcp
  - https://code.visualstudio.com/docs/agents/reference/mcp-configuration
  - https://modelcontextprotocol.io/docs/develop/connect-local-servers

## Milestones

| # | Milestone | Done when |
|---|---|---|
| M1 | **`devid mcp` with the read tools:** the JSON-RPC layer, both protocol forms, exit on EOF, `status`, `sites`, `site`, `php_versions`, `php_extensions`, `logs` and `read_log` | the answers to "M1: what the first milestone must answer" are in this doc; tests cover both protocol forms, EOF and the parent kill on macOS and Ubuntu in CI; Claude Code and Codex on the M1 list the tools and read this site's URL and a log; D-067 is confirmed or changed to match |
| M2 | **The other read tools:** databases, mail and templates, with the output cuts | an agent on the M1 reads a Laravel site's `.env` lines for Devid's MySQL and a message the site sent through Mail, on a throwaway Devid |
| M3 | **Changes, behind `--allow-changes`** | without the flag `tools/list` holds read tools only (a test); with it, an agent on a throwaway Devid makes a Laravel project, starts its database, turns Xdebug on and starts its dev server; DBngin's servers untouched |
| M4 | **Adding Devid to agents in the CLI:** `devid mcp add`, `remove` and `agents`, the record file, `uninstall`'s part, the terminal help, the guide's `/docs/mcp` (English and Indonesian), README, and the competitors note's Trust line (owner's answer 1) | tests with the stand-in `claude` and `codex` cover add, the flag's switch, remove and uninstall; with the owner's OK, `devid mcp add claude` and `add codex` on the M1 make each agent list Devid's tools, and `remove` takes them out; the JSON works in Cursor and Claude Desktop |
| M5 | **The app's AI Agents page:** a board first, then the page | the owner approves the board; on the M1 the page adds Devid to Claude Code and removes it, switches the flag and copies each JSON; the owner tries it |
| M6 | **Release** | an rc on the M1 (the CLI and the app) and on the Ubuntu and Arch VMs (the CLI), then the owner's try with their own agent |

M1 to M5 can land while Phase 17 runs. MCP ships in its own minor release as soon as M6 passes, before Windows if it is ready first (owner's answer 5); D-066's 0.24.0 then moves to the next minor, which the Phase 17 session changes in its own docs.

## Owner's answers (2026-12-01)

1. **AI in Devid's positioning:** "ya pembanding itu diubah agar tetap bisa bersaing di era AI ini, namun tetap membawa perbedaan dari kompetitor". M4 changes the competitors note's Trust line from "no AI features" to what Devid offers and Herd does not, for example: "No AI built in, no telemetry. An optional MCP server for your own agent: read-only unless you allow changes, no resident process, free."
2. **Changes:** first "ya cukup menggunakan flag `--allow-change`", then, asked about the spelling, "menggunaka flag --allow-changes". A flag in the agent's registration, no Devid setting.
3. **The agents' config files:** the owner asked what running the agent's own command meant. After Claude's explanation: "saya setuju dengan saranmu, MCP di-set ke AI Agent lewat Devid, tentunya ini nantinya muncul di Desktop App agar setup lebih mudah", and "langsung menjalankan perintah". `devid mcp add` runs the agent's own command at once, with no further question, and the app's Add button does the same.
4. **Passwords:** "ya boleh hanya env dan akun lokal saja". `db_env` stays a read tool; it gives the `.env` lines of Devid's local accounts on 127.0.0.1, nothing else.
5. **Release:** "ya boleh dirilis dulu". MCP may ship before Windows.
6. **The app:** the owner asked what it would show. After Claude's explanation (each client's command or JSON with Copy, a switch for the flag, no reading of the agents' files): "saya setuju dengan usulanmu", and "untuk menu MCP dipisah dari `Settings` disisi lain agar orang yang baru kenal Devid langsung faham bahwa fitur ini ada dan halaman Settings juga tetap lega". The AI Agents page, an item of its own in the sidebar, in this phase (M5).
7. **The phase number:** "MCP masuk ke Phase 18". The Phase 17 session had heard "Phase 19"; this answer settles it.

No question is open. The page's name and layout come with M5's board.

## Not in this phase

- **MCP over HTTP**, a resident MCP server, or one inside the daemon or the app.
- **Resources and prompts,** such as Herd's `debug_site`: tools first, and only what an agent asks for.
- **Share as a tool,** which puts a site on the internet.
- **Queries against a database:** Devid gives the connection; the agent uses its own client or the framework's.
- **A dump viewer or request profiling** (D-011's deferral stands).
- **The TUI:** no screen for agents; `devid mcp add` covers its users. On request.
- **Reading the agents' own config files,** for example to find a registration Devid did not make.
- **Windows:** `devid mcp` works there once Phase 17's transport does, with nothing of its own to port. Adding it to agents there and testing it are part of Phase 17's W4 and W5, or the next release after both:
  - npm installs `claude.cmd` and `codex.cmd`, which `Command::new("claude")` does not find, since Rust does not try PATHEXT; `devid mcp add` resolves the full path from PATH there. Rust escapes arguments to a `.cmd` for cmd.exe since 1.77.2, so that path goes to `Command` as it is.
  - The registered command is a path with a drive letter, `%USERPROFILE%\.devid\bin\devid.exe` written out.
  - The app's helper runs `devid` directly (see "The app's AI Agents page").
