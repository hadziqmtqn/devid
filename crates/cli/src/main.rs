//! `devid`: thin client of the daemon (D-012). `devid daemon run` is the daemon itself.

// These replace std's `println!` and `print!` in the whole crate (they are defined before the
// modules). Rust ignores SIGPIPE, so std's macros panic when stdout's reader has gone away
// (`devid sites | head -1`); these end the process quietly with success instead, see
// `stdout_failed`. SIGPIPE itself stays ignored: `devid daemon run` is the daemon, and a client
// that disconnects from its socket must not end it.
macro_rules! println {
    () => {
        $crate::out(format_args!("\n"))
    };
    ($($arg:tt)*) => {
        $crate::out(format_args!("{}\n", format_args!($($arg)*)))
    };
}

macro_rules! print {
    ($($arg:tt)*) => {
        $crate::out(format_args!($($arg)*))
    };
}

/// Write to stdout for `println!` and `print!`.
fn out(args: std::fmt::Arguments) {
    if let Err(e) = std::io::Write::write_fmt(&mut std::io::stdout(), args) {
        stdout_failed(e);
    }
}

/// Flush what `print!` left in stdout's buffer, like `out` on failure.
fn flush_stdout() {
    if let Err(e) = std::io::Write::flush(&mut std::io::stdout()) {
        stdout_failed(e);
    }
}

/// A broken pipe means the reader stopped reading (`head`, `grep -q`), which is not a failure of
/// devid: exit 0, so `devid cmd front | grep -q x` holds under `set -o pipefail`. Any other
/// write error (a full disk) is reported and fails.
fn stdout_failed(e: std::io::Error) -> ! {
    if e.kind() == std::io::ErrorKind::BrokenPipe {
        std::process::exit(0);
    }
    eprintln!("devid: cannot write to stdout: {e}");
    std::process::exit(1);
}

mod mcp;
mod nodes;
mod setup;
mod shim;
mod tui;

use clap::{Parser, Subcommand};
use devid_daemon::{
    paths::Paths,
    platform::{self, FPM},
    protocol::{Request, request},
    server,
};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::ExitCode,
};

#[derive(Parser)]
#[command(name = "devid", version, about = "Local PHP and Node.js development: every project at https://<name>.test")]
struct Cli {
    /// Without a command, `devid` opens the TUI (in a terminal).
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Open the TUI (also what `devid` with no command does in a terminal)
    Tui,
    /// Show whether the daemon runs and its settings
    Status {
        /// Print the raw JSON response
        #[arg(long)]
        json: bool,
    },
    /// Manage the daemon process
    Daemon {
        #[command(subcommand)]
        action: DaemonAction,
    },
    /// Manage PHP versions (8.3, 8.4, 8.5, 8.6)
    Php {
        #[command(subcommand)]
        action: PhpAction,
    },
    /// Install Devid for this user: binary, PATH, background service, composer, the system setup, then PHP and a web server
    Setup {
        /// Only print what would change
        #[arg(long)]
        dry_run: bool,
        /// PHP version to install (repeatable; the first becomes the default). Default: 8.5 if none is installed
        #[arg(long, value_parser = devid_daemon::php::SUPPORTED)]
        php: Vec<String>,
        /// Web server to install and use. Default: the active one (nginx on a new install)
        #[arg(long, value_parser = devid_daemon::webserver::SERVERS)]
        server: Option<String>,
        /// Do not install PHP
        #[arg(long, conflicts_with = "php")]
        no_php: bool,
        /// Do not install a web server
        #[arg(long, conflicts_with = "server")]
        no_server: bool,
        /// Never ask for an administrator (sudo, or UAC on Windows); a system setup step that needs one is
        /// skipped and reported
        #[arg(long)]
        no_sudo: bool,
        /// Also install the Devid desktop app (macOS: ~/Applications; Windows: your programs and the
        /// Start menu; Linux: the application menu). An installed one is always updated
        #[arg(long)]
        gui: bool,
    },
    /// Check every part of the installation and say how to fix problems
    Doctor,
    /// Undo `devid setup` (keeps ~/.devid data unless --purge)
    Uninstall {
        #[arg(long)]
        dry_run: bool,
        /// Also delete ~/.devid (PHP, config, CA, certificates); the databases in ~/.devid/data stay
        #[arg(long)]
        purge: bool,
        /// With --purge: delete the databases in ~/.devid/data too, for good
        #[arg(long, requires = "purge")]
        delete_databases: bool,
    },
    /// One-time system setup that needs an administrator (.test DNS, ports 80/443, CA trust)
    Helper {
        #[command(subcommand)]
        action: HelperAction,
    },
    /// Restart a service: php-8.4, nginx, caddy or apache
    Restart { service: String },
    /// Stop a service (or `all`) until `devid start`; a daemon restart brings everything back
    Stop { service: String },
    /// Start a service stopped with `devid stop` (or `all`)
    Start { service: String },
    /// List logs, or show one: `devid logs nginx-error.log -n 50 --follow`
    Logs {
        name: Option<String>,
        /// Lines to show from the end
        #[arg(short = 'n', long, default_value_t = 40)]
        lines: usize,
        /// Keep printing new lines (ctrl-c to stop)
        #[arg(short, long)]
        follow: bool,
        /// Empty the log
        #[arg(long)]
        clear: bool,
    },
    /// Update devid itself to the newest release
    SelfUpdate {
        /// Only show whether a newer devid exists
        #[arg(long)]
        check: bool,
        /// Never ask for an administrator (sudo, or UAC on Windows); a system setup step that needs one is
        /// skipped and reported
        #[arg(long)]
        no_sudo: bool,
    },
    /// Make a project with its framework's own tool (Laravel, WordPress, Symfony…) and serve it at
    /// <name>.test. With no template, or --list: the templates and what each needs
    New {
        /// php, laravel, wordpress, symfony, codeigniter, static, react, vue, svelte, vite, next, nuxt,
        /// sveltekit, astro, express or ghost
        template: Option<String>,
        /// The project's name: its folder, and <name>.test
        name: Option<String>,
        /// The project's folder (default: <first parked folder>/<name>)
        #[arg(long)]
        path: Option<PathBuf>,
        /// Pin the site to a PHP version (default: the default PHP)
        #[arg(long)]
        php: Option<String>,
        /// Laravel and Symfony: sqlite (default), mysql, mariadb or pgsql; WordPress: mysql (default) or
        /// mariadb; Ghost: sqlite (default) or mysql, 8.4 only. All but sqlite through a Devid account
        #[arg(long)]
        db: Option<String>,
        /// Laravel: react, vue, svelte or livewire (a starter kit, needs Node.js); Symfony: skeleton
        #[arg(long)]
        kit: Option<String>,
        /// WordPress: a network of sites, on subdomains (shop.<name>.test) or in subfolders
        /// (<name>.test/shop)
        #[arg(long, value_parser = ["subdomain", "subdir"])]
        multisite: Option<String>,
        /// The Node.js templates but Ghost: npm (default), pnpm, yarn or bun installs the packages and
        /// runs the dev server. Your own copy if you have one, else Devid's, which it asks to install
        #[arg(long, value_parser = ["npm", "pnpm", "yarn", "bun"])]
        pm: Option<String>,
        /// Laravel: Devid's Valkey for the cache, the queue and sessions, started if it is off. The names in it
        /// start with the project's own
        #[arg(long)]
        valkey: bool,
        /// Open the site in the browser when it is ready
        #[arg(long)]
        open: bool,
        /// Install Devid's Node.js or package manager without asking, if one is needed that is not here
        #[arg(long, short)]
        yes: bool,
        /// List the templates and what each needs
        #[arg(long)]
        list: bool,
    },
    /// Node.js: Devid's versions and your own, installing, choosing and removing (`devid node` lists)
    Node {
        #[command(subcommand)]
        action: Option<nodes::NodeAction>,
    },
    /// Bun: install, choose or remove Devid's copy
    Bun {
        #[command(subcommand)]
        action: Option<nodes::ToolAction>,
    },
    /// pnpm: install, choose or remove Devid's copy
    Pnpm {
        #[command(subcommand)]
        action: Option<nodes::ToolAction>,
    },
    /// Yarn: install, choose or remove Devid's (Corepack, which gets the Yarn a project names)
    Yarn {
        #[command(subcommand)]
        action: Option<nodes::ToolAction>,
    },
    /// Update what Devid installed (PHP, the web servers, databases, Node.js…) to its newest versions
    Update {
        /// Only show what would be updated
        #[arg(long)]
        check: bool,
    },
    /// Manage the web server binary
    Server {
        #[command(subcommand)]
        action: ServerAction,
    },
    /// List sites with their URL, folder and PHP version
    Sites {
        /// Print the raw JSON response
        #[arg(long)]
        json: bool,
    },
    /// Serve a folder (default: the current one) as <name>.test
    Link {
        /// Site name (default: the folder name)
        name: Option<String>,
        #[arg(long)]
        path: Option<PathBuf>,
    },
    /// Stop serving a linked site
    Unlink { name: String },
    /// Stop serving a parked site; its folder is not touched (`unignore` serves it again)
    Ignore { site: String },
    /// Serve an ignored parked site again
    Unignore { site: String },
    /// Serve sites at login: start nginx and PHP when the daemon starts, or wait for `devid start all`
    Autostart {
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
    /// Open the Devid app (its menu-bar or notification-area icon) at login
    #[command(hide = !platform::APP_AT_LOGIN)]
    LoginItem {
        #[arg(value_parser = ["on", "off"])]
        state: String,
        /// The app's binary (default: the installed app)
        #[arg(long)]
        app: Option<PathBuf>,
    },
    /// Put Devid's commands on PATH for new terminals (php, php8.4, composer, nginx, caddy, mailpit…).
    /// With no state: whether they are
    #[command(name = "path")]
    ShellPath {
        #[arg(value_parser = ["on", "off"])]
        state: Option<String>,
    },
    /// Serve every subfolder of a folder (default: the current one) as <subfolder>.test
    Park { path: Option<PathBuf> },
    /// Stop serving a parked folder
    Unpark { path: Option<PathBuf> },
    /// Pin a site (default: the one containing the current folder) to a PHP version
    Isolate {
        version: String,
        #[arg(long)]
        site: Option<String>,
    },
    /// Return a site to the default PHP version
    Unisolate {
        #[arg(long)]
        site: Option<String>,
    },
    /// Show or change a site's app type: Laravel, Vite, Node.js… and how it is served (php, static, proxy)
    App {
        #[command(subcommand)]
        action: AppAction,
    },
    /// A site's own commands (npm run dev, queue workers…), started and stopped by Devid
    #[command(args_conflicts_with_subcommands = true)]
    Cmd {
        #[command(subcommand)]
        action: Option<CmdAction>,
        /// List this site's commands, as `devid cmd list <site>` does
        site: Option<String>,
    },
    /// Share a site on the internet through a Cloudflare quick tunnel (a temporary
    /// trycloudflare.com link; needs cloudflared). Default: the site containing the current folder
    Share {
        site: Option<String>,
        /// Stop sharing
        #[arg(long)]
        stop: bool,
    },
    /// Catch the mail your apps send, in an inbox on this computer (Mailpit). With no action: its status
    Mail {
        #[command(subcommand)]
        action: Option<MailAction>,
    },
    /// MySQL, MariaDB, PostgreSQL, MongoDB and Valkey (or `redis`), run by Devid on this computer. With no
    /// action: their status
    Db {
        #[command(subcommand)]
        action: Option<DbAction>,
    },
    /// An MCP server for AI coding agents (Claude Code, Codex, Cursor…), over stdin and stdout.
    /// The agent starts it; `devid mcp add claude` adds it to one
    Mcp {
        /// The folder whose site the tools look at (default: the folder the agent starts it in)
        #[arg(long)]
        cwd: Option<PathBuf>,
        /// Also offer the tools that change something: serve a folder, Xdebug, a site's commands,
        /// databases, Mail, new projects. Without it the tools only read
        #[arg(long)]
        allow_changes: bool,
        #[command(subcommand)]
        action: Option<McpAction>,
    },
}

#[derive(Subcommand)]
enum McpAction {
    /// Add Devid to an agent with the agent's own command (claude: Claude Code, codex: Codex),
    /// replacing an entry named devid that is there
    Add {
        agent: String,
        /// Let the agent's tools change things too
        #[arg(long)]
        allow_changes: bool,
    },
    /// Take Devid out of an agent; with no agent, out of every agent Devid was added to
    Remove { agent: Option<String> },
    /// Each agent: installed or not, and what Devid added; the JSON for Cursor, VS Code, Claude Desktop
    Agents {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum DbAction {
    /// Each database's server; --available also lists the series Devid can install here
    List {
        #[arg(long)]
        available: bool,
    },
    /// Download a database without starting it (default series: the one in use, else MySQL 8.4,
    /// MariaDB 11.8, PostgreSQL 18, MongoDB 8.0, Valkey 9.1)
    Install { engine: String, series: Option<String> },
    /// Run a database from now on, with Devid; the first time, Devid downloads it, sets it up and
    /// picks its port (the usual one, or the next free one)
    Start { engine: String, series: Option<String> },
    /// Stop a database and keep it off; its data stays
    Stop { engine: String },
    /// Run another series of a database instead (each series has its own data and accounts)
    Use { engine: String, series: String },
    /// Move a database to another port; it restarts there
    Port { engine: String, port: u16 },
    /// Valkey's memory limit in MB: without a number what it is, with one the new limit, without a restart
    Memory { engine: String, megabytes: Option<u32> },
    /// Make a database without an account of its own
    Create { engine: String, database: String },
    /// Print an account's .env lines (default: the main account), e.g. `devid db env mysql shop >> .env`;
    /// for Valkey, those of a site (default: the one of the current folder)
    Env { engine: String, name: Option<String> },
    /// Remove an installed series that is not in use; its data stays unless --delete-data
    Remove {
        engine: String,
        series: String,
        /// Also delete the series' data in ~/.devid/data, for good
        #[arg(long)]
        delete_data: bool,
    },
    /// Accounts: add, create-databases, password, list, remove
    User {
        #[command(subcommand)]
        action: DbUserAction,
    },
}

#[derive(Subcommand)]
enum DbUserAction {
    /// Make an account with a generated password and a database of its own, named after it
    Add {
        engine: String,
        name: String,
        /// The account's database (default: its name); made if missing
        #[arg(long)]
        database: Option<String>,
        /// The password (default: a generated one)
        #[arg(long)]
        password: Option<String>,
        /// No database of its own (not on MongoDB)
        #[arg(long, conflicts_with = "database")]
        no_database: bool,
        /// It may also make databases, for an app with one per tenant: on MySQL and MariaDB
        /// those named `<name>_…`, on PostgreSQL any (it owns them); not on MongoDB
        #[arg(long)]
        create_databases: bool,
    },
    /// Let an account make databases (`on`), as --create-databases does, or stop it (`off`)
    CreateDatabases {
        engine: String,
        name: String,
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
    /// Give an account a new password: a generated one, or --password
    Password {
        engine: String,
        name: String,
        #[arg(long)]
        password: Option<String>,
    },
    /// The accounts, and which passwords Devid keeps
    List { engine: String },
    /// Remove an account; its databases and their data stay
    Remove { engine: String, name: String },
}

#[derive(Subcommand)]
enum MailAction {
    /// Turn Mail on (the first time, Devid downloads Mailpit)
    On,
    /// Turn Mail off; the mail it caught stays
    Off,
    /// The SMTP port apps send to (default 2525, as in Laravel's .env.example); the inbox takes the next one
    Port { port: u16 },
    /// How many messages to keep; the oldest go first (default 500)
    Keep { count: u32 },
    /// Whether PHP's mail() goes to Mail too, through sendmail_path in Devid's PHP (default on)
    PhpMail {
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
    /// Whether the Devid app posts a notification for new mail
    Notify {
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
    /// Send a test email to the inbox
    Test,
    /// Open the inbox in the browser
    Open,
    /// Delete all mail
    Clear,
    /// List the newest mail, or what matches a search (words, from:, to:, subject:, has:attachment…)
    List {
        query: Vec<String>,
        /// Only unread mail
        #[arg(long)]
        unread: bool,
        /// How many to list (default 20)
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// Show one message: who sent it, to whom, its attachments and its text (marks it read)
    Show { id: String },
    /// Delete messages by ID
    Delete {
        #[arg(required = true)]
        ids: Vec<String>,
    },
    /// Save an attachment to ~/Downloads: `devid mail save <id> <part>` (`show` lists the parts)
    Save { id: String, part: String },
}

#[derive(Subcommand)]
enum CmdAction {
    /// List a site's commands (default: the site containing the current folder) and suggestions
    List { site: Option<String> },
    /// Save a command: `devid cmd add [site] <name> -- <command…>`; the same name again replaces it
    Add {
        #[arg(num_args = 1..=2, required = true, value_name = "SITE NAME")]
        args: Vec<String>,
        #[arg(last = true, required = true, value_name = "COMMAND")]
        run: Vec<String>,
    },
    /// Forget a command (a running one is stopped first): `devid cmd rm [site] <name>`
    Rm {
        #[arg(num_args = 1..=2, required = true, value_name = "SITE NAME")]
        args: Vec<String>,
    },
    /// Start a command, or all of a site's: `devid cmd start [site] [name]`
    Start {
        #[arg(num_args = 0..=2, value_name = "SITE NAME")]
        args: Vec<String>,
    },
    /// Stop a command, or all of a site's: `devid cmd stop [site] [name]`
    Stop {
        #[arg(num_args = 0..=2, value_name = "SITE NAME")]
        args: Vec<String>,
    },
    /// Start a proxy site's command with its first request and stop it when the site is idle:
    /// `devid cmd on-demand [site] <name>`, or `off`
    #[command(name = "on-demand")]
    OnDemand {
        #[arg(num_args = 1..=2, required = true, value_name = "SITE NAME")]
        args: Vec<String>,
        /// Minutes without requests or open connections before it stops (default 10; 0 never)
        #[arg(long, value_name = "MINUTES")]
        idle: Option<u32>,
    },
}

#[derive(Subcommand)]
enum AppAction {
    /// Show a site's type (default: the site containing the current folder) and how it is served
    Show { site: Option<String> },
    /// Change how a site is served; only the options you pass change
    Set {
        site: Option<String>,
        /// App type; resets mode, root and upstream to its defaults unless you pass them too
        #[arg(long, value_parser = devid_daemon::sites::PRESETS.map(|p| p.key))]
        preset: Option<String>,
        /// php: PHP files go to PHP; static: files only; proxy: forward to a dev server
        #[arg(long, value_parser = devid_daemon::sites::Mode::NAMES)]
        mode: Option<String>,
        /// Web root inside the project, for php and static (e.g. public, dist, .)
        #[arg(long)]
        root: Option<String>,
        /// Port of the dev server a proxy site forwards to
        #[arg(long)]
        upstream: Option<u16>,
        /// Static: serve /index.html for paths with no file (single-page apps)
        #[arg(long, value_parser = ["on", "off"])]
        spa: Option<String>,
        /// Proxy: send the .test Host and Origin unchanged (for apps that build links from Host)
        #[arg(long, value_parser = ["on", "off"])]
        pass_host: Option<String>,
    },
    /// Forget your changes; the detected type applies again
    Reset { site: Option<String> },
    /// Also serve a site on http://127.0.0.1:<port>, for a tunnel or a tool. Usage: `devid app port
    /// [site] [PORT|off]`; without a port, the site keeps its own or gets the first free one from 8000
    Port {
        #[arg(num_args = 0..=2, value_name = "SITE PORT")]
        args: Vec<String>,
    },
}

#[derive(Subcommand)]
enum HelperAction {
    /// Set up .test DNS, ports 80/443 and CA trust (asks for an administrator once: sudo, or UAC on Windows)
    Install {
        /// Only print what would change
        #[arg(long)]
        dry_run: bool,
    },
    /// Undo everything `helper install` did
    Uninstall {
        #[arg(long)]
        dry_run: bool,
    },
    /// Show which system pieces are in place
    Status,
    /// Internal: runs as root via sudo, or on Windows as an administrator after UAC's prompt
    #[command(hide = true)]
    Apply {
        mode: String,
        #[arg(long)]
        tld: String,
        #[arg(long)]
        dns_port: u16,
        #[arg(long)]
        http_port: u16,
        #[arg(long)]
        https_port: u16,
        #[arg(long)]
        ca: PathBuf,
        /// Windows: the pipe that `devid helper` reads, since the elevated process has no console of
        /// its own to print to
        #[arg(long)]
        report: Option<PathBuf>,
        /// Windows (D-068): the SID of the user whose setup this is, for the daemon's task
        #[arg(long)]
        task_user: Option<String>,
    },
}

#[derive(Subcommand)]
enum ServerAction {
    /// Install a web server: nginx or caddy (from Devid's releases, or --from <binary>), or apache (/usr/sbin/httpd)
    Install {
        server: String,
        #[arg(long)]
        from: Option<PathBuf>,
    },
    /// Switch the active web server (only one runs at a time)
    Use { server: String },
    /// Show the web servers and which one is active
    List,
}

#[derive(Subcommand)]
enum PhpAction {
    /// List installed versions and whether each one runs
    List,
    /// Install a version from Devid's releases (or --from a build folder)
    Install {
        version: String,
        #[arg(long)]
        from: Option<PathBuf>,
    },
    /// Make a version the default
    Use { version: String },
    /// Extensions. `devid php ext 8.5 xdebug on|off` (xdebug, pcov); catalog extensions:
    /// `available <ver>`, `install <ver> <name>...`, `remove <ver> <name>`, `list <ver>`
    Ext {
        #[arg(required = true, num_args = 2.., value_name = "ARGS")]
        args: Vec<String>,
    },
}

#[derive(Subcommand)]
enum DaemonAction {
    /// Run the daemon in the foreground (used by the background service)
    Run,
    /// Ask the running daemon to stop
    Stop,
    /// Windows: hold PHP <version>'s port and start php-cgi on demand. The daemon runs it.
    #[command(hide = true)]
    PhpPool { version: String },
    /// Windows: the preshutdown service that stops the daemons cleanly at shutdown (D-068). Windows'
    /// service manager runs it.
    #[command(hide = true)]
    ShutdownService,
    /// Windows: start the daemon outside Task Scheduler's job (D-068). The background task runs it.
    #[command(hide = true)]
    Launch,
}

fn main() -> ExitCode {
    if let Some(code) = shim::dispatch() {
        return code;
    }
    let paths = Paths::from_env();
    let command = match Cli::parse().command {
        Some(command) => command,
        // Scripts and pipes get the usual help instead of a full-screen UI.
        None if std::io::IsTerminal::is_terminal(&std::io::stdout()) => Command::Tui,
        None => {
            let _ = <Cli as clap::CommandFactory>::command().print_help();
            return ExitCode::SUCCESS;
        }
    };
    match run(command, &paths) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("devid: {e}");
            // `setup --no-sudo` skipped a sudo step: `self-update --no-sudo` tells that apart.
            if e == setup::NEEDS_PASSWORD { ExitCode::from(setup::NEEDS_PASSWORD_EXIT) } else { ExitCode::FAILURE }
        }
    }
}

/// `~/x` -> the user's home and `/x` (`~\x` too on Windows); the daemon needs absolute paths (it
/// also checks they exist).
pub fn expand_tilde(path: &str) -> String {
    match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') || (cfg!(windows) && rest.starts_with('\\')) => {
            format!("{}{rest}", devid_daemon::paths::user_home().display())
        }
        _ => path.to_string(),
    }
}

/// Absolute form of `path` (default: the current folder); the daemon has a different cwd.
fn abs(path: Option<PathBuf>) -> Result<String, String> {
    let mut path = path.unwrap_or_else(|| PathBuf::from("."));
    // Command Prompt and Windows PowerShell pass `~\Projects` on as it is; other shells expand it.
    if cfg!(windows) {
        path = path.to_str().map(expand_tilde).map_or(path, PathBuf::from);
    }
    let abs = std::path::absolute(&path).map_err(|e| e.to_string())?;
    // Resolve `.`/`..` and symlinks when the folder exists, so links match the real path.
    Ok(devid_daemon::paths::canonical(&abs).unwrap_or(abs).display().to_string())
}

fn cwd() -> Result<String, String> {
    abs(None)
}

fn run(command: Command, paths: &Paths) -> Result<(), String> {
    let send = |req: Request| request(paths, &req);
    match command {
        Command::Daemon { action: DaemonAction::Run } => server::run(paths.clone()).map_err(|e| e.to_string()),
        Command::Daemon { action: DaemonAction::Stop } => send(Request::Stop).map(|_| {
            println!("daemon stopped");
            if let Some(note) = devid_daemon::platform::keep_stopped() {
                println!("{note}");
            }
        }),
        Command::Daemon { action: DaemonAction::PhpPool { version } } => devid_daemon::phpcgi::run(paths, &version),
        Command::Daemon { action: DaemonAction::Launch } => devid_daemon::platform::windows::launch(paths),
        Command::Daemon { action: DaemonAction::ShutdownService } => {
            devid_daemon::sys::run_shutdown_service().map_err(|e| e.to_string())
        }
        Command::Status { json } => send(Request::Status).map(|v| print_status(&v, json)),
        Command::Php { action: PhpAction::List } => send(Request::PhpList).map(|v| print_php(&v["php"])),
        Command::Php { action: PhpAction::Install { version, from } } => {
            let from = match from {
                Some(f) => Some(abs(Some(f))?),
                None => {
                    println!("downloading PHP {version} from Devid's releases (sha256-checked)…");
                    None
                }
            };
            send(Request::PhpInstall { version: version.clone(), from }).map(|v| {
                println!("PHP {} installed", v["version"].as_str().filter(|s| !s.is_empty()).unwrap_or(&version))
            })
        }
        Command::Php { action: PhpAction::Ext { args } } => php_ext(paths, &send, &args),
        Command::Stop { service } if service == "all" => {
            send(Request::StopAll).map(|_| println!("stopped all services"))
        }
        Command::Stop { service } => {
            send(Request::ServiceStop { service: service.clone() }).map(|_| println!("stopped {service}"))
        }
        Command::Start { service } if service == "all" => {
            send(Request::StartAll).map(|_| println!("started all services"))
        }
        Command::Start { service } => {
            send(Request::ServiceStart { service: service.clone() }).map(|_| println!("started {service}"))
        }
        Command::Logs { name: None, .. } => send(Request::Logs).map(|v| {
            for l in v["logs"].as_array().map(Vec::as_slice).unwrap_or_default() {
                println!("{:<24} {:>10} bytes", l["name"].as_str().unwrap_or("?"), l["size"]);
            }
        }),
        Command::Logs { name: Some(name), clear: true, .. } => {
            send(Request::LogClear { name: name.clone() }).map(|_| println!("cleared {name}"))
        }
        Command::Logs { name: Some(name), lines, follow, .. } => {
            let first = send(Request::LogRead { name: name.clone(), offset: None })?;
            let text = first["text"].as_str().unwrap_or_default();
            let all: Vec<&str> = text.lines().collect();
            for line in &all[all.len().saturating_sub(lines)..] {
                println!("{line}");
            }
            if !follow {
                return Ok(());
            }
            let mut offset = first["offset"].as_u64();
            loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
                let next = send(Request::LogRead { name: name.clone(), offset })?;
                print!("{}", next["text"].as_str().unwrap_or_default());
                flush_stdout();
                offset = next["offset"].as_u64();
            }
        }
        Command::Restart { service } => {
            send(Request::Restart { service: service.clone() }).map(|_| println!("restarted {service}"))
        }
        Command::Update { check } => send(Request::Update { check }).map(|v| {
            let changes = v["changes"].as_array().map(Vec::as_slice).unwrap_or_default();
            let release = v["release"].as_str().unwrap_or("?");
            let unknown = v["unknown"].as_array().map(Vec::as_slice).unwrap_or_default();
            if changes.is_empty() && unknown.is_empty() {
                println!("everything is up to date (release {release})");
            }
            for u in unknown {
                println!(
                    "skipped: {} (could not read the installed version; try again, or reinstall it)",
                    u.as_str().unwrap_or("?")
                );
            }
            for c in changes {
                let verb = if check { "available" } else { "updated" };
                println!(
                    "{verb}: {} {} -> {}",
                    c["what"].as_str().unwrap_or("?"),
                    c["from"].as_str().unwrap_or("?"),
                    c["to"].as_str().unwrap_or("?")
                );
            }
            if check && !changes.is_empty() {
                println!("run `devid update` to install");
            }
        }),
        Command::Php { action: PhpAction::Use { version } } => {
            send(Request::PhpUse { version: version.clone() }).map(|_| println!("default PHP is now {version}"))
        }
        Command::Server { action: ServerAction::Install { server, from } } => {
            let from = match from {
                Some(f) => Some(abs(Some(f))?),
                None => None,
            };
            send(Request::ServerInstall { server: server.clone(), from }).map(|_| println!("{server} installed"))
        }
        Command::Server { action: ServerAction::Use { server } } => {
            send(Request::ServerUse { server: server.clone() }).map(|_| println!("now serving with {server}"))
        }
        Command::Server { action: ServerAction::List } => send(Request::ServerList).map(|v| {
            for s in v["servers"].as_array().map(Vec::as_slice).unwrap_or_default() {
                let mark = if s["active"] == true { "*" } else { " " };
                println!("{mark} {:<7} {}", s["server"].as_str().unwrap_or("?"), s["status"].as_str().unwrap_or("?"));
            }
        }),
        Command::Helper { action } => helper(action, paths),
        Command::Setup { dry_run, php, server, no_php, no_server, no_sudo, gui } => {
            setup::setup(paths, dry_run, setup::Pick { php, server, no_php, no_server, gui, no_sudo })
        }
        Command::Doctor => setup::doctor(paths),
        Command::Tui => match tui::run(paths)? {
            // Settings actions that need the plain terminal (sudo, daemon restart) run after the TUI closed.
            Some(args) => {
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                let status = std::process::Command::new(exe).args(&args).status().map_err(|e| e.to_string())?;
                if status.success() { Ok(()) } else { Err(format!("devid {} failed ({status})", args.join(" "))) }
            }
            None => Ok(()),
        },
        Command::SelfUpdate { check, no_sudo } => setup::self_update(paths, check, no_sudo),
        Command::Uninstall { dry_run, purge, delete_databases } => {
            setup::uninstall(paths, dry_run, purge, delete_databases)
        }
        Command::Sites { json } => send(Request::Sites).map(|v| {
            print_sites(&v["sites"], json);
            let ignored: Vec<&str> =
                v["ignored"].as_array().into_iter().flatten().filter_map(|i| i["name"].as_str()).collect();
            if !json && !ignored.is_empty() {
                println!("ignored (`devid unignore <name>` serves one again): {}", ignored.join(", "));
            }
        }),
        Command::Link { name, path } => send(Request::Link { name, path: abs(path)? })
            .map(|v| println!("linked {}", v["site"].as_str().unwrap_or("?"))),
        Command::Unlink { name } => send(Request::Unlink { name: name.clone() }).map(|_| println!("unlinked {name}")),
        Command::Ignore { site } => send(Request::Ignore { site: site.clone() })
            .map(|v| println!("ignored {site}; the folder is still in {}", v["parked"].as_str().unwrap_or("?"))),
        Command::Unignore { site } => {
            send(Request::Unignore { site: site.clone() }).map(|_| println!("serving {site} again"))
        }
        Command::Autostart { state } => send(Request::Autostart { enabled: state == "on" }).map(|_| {
            if state == "on" {
                println!("sites are served at login");
            } else {
                println!("after login, nginx and PHP wait for `devid start all`");
            }
        }),
        Command::LoginItem { state, app } => {
            let app = app.map(|p| abs(Some(p))).transpose()?;
            send(Request::LoginItem { enabled: state == "on", app }).map(|v| match v["login_item"].as_str() {
                Some(app) => println!("Devid opens at login ({app})"),
                None => println!("Devid no longer opens at login"),
            })
        }
        Command::ShellPath { state } => shell_path(paths, state.as_deref()),
        Command::New { template, name, path, php, db, kit, multisite, pm, valkey, open, yes, list } => {
            match (template, name) {
                (Some(template), Some(name)) if !list => {
                    new_project(paths, NewArgs { template, name, path, php, db, kit, multisite, pm, valkey, open, yes })
                }
                (Some(_), None) if !list => Err("name the project: `devid new <template> <name>`".into()),
                _ => send(Request::NewTemplates).map(|v| print_templates(&v["templates"])),
            }
        }
        Command::Park { path } => {
            send(Request::Park { path: abs(path)? }).map(|v| println!("parked {}", v["parked"].as_str().unwrap_or("?")))
        }
        Command::Unpark { path } => send(Request::Unpark { path: abs(path)? }).map(|_| println!("unparked")),
        Command::Isolate { version, site } => send(Request::Isolate { version, site, cwd: cwd()? }).map(|v| {
            println!("{} now uses PHP {}", v["site"].as_str().unwrap_or("?"), v["php"].as_str().unwrap_or("?"))
        }),
        Command::Unisolate { site } => send(Request::Unisolate { site, cwd: cwd()? })
            .map(|v| println!("{} uses the default PHP again", v["site"].as_str().unwrap_or("?"))),
        Command::App { action } => app(action, paths),
        Command::Cmd { action, site } => cmd(action.unwrap_or(CmdAction::List { site }), paths),
        Command::Share { site, stop: true } => send(Request::ShareStop { site, cwd: cwd()? }).map(|v| {
            let site = v["site"].as_str().unwrap_or("?");
            match v["stopped"] == true {
                true => println!("stopped sharing {site}"),
                false => println!("{site} was not shared"),
            }
        }),
        Command::Mail { action } => mail(action, paths),
        Command::Db { action } => db(action, paths),
        Command::Node { action } => nodes::node(paths, action),
        Command::Bun { action } => nodes::tool(paths, "bun", action),
        Command::Pnpm { action } => nodes::tool(paths, "pnpm", action),
        Command::Yarn { action } => nodes::tool(paths, "yarn", action),
        Command::Mcp { cwd, allow_changes, action } => match action {
            None => mcp::run(paths, cwd, allow_changes),
            Some(McpAction::Add { agent, allow_changes }) => mcp::add(paths, &agent, allow_changes),
            Some(McpAction::Remove { agent }) => mcp::remove(paths, agent.as_deref()),
            Some(McpAction::Agents { json }) => mcp::agents(paths, json),
        },
        Command::Share { site, stop: false } => {
            println!("starting a Cloudflare quick tunnel…");
            let v = send(Request::ShareStart { site, cwd: cwd()? })?;
            let site = v["site"].as_str().unwrap_or("?");
            match v["url"].as_str() {
                Some(url) => {
                    println!("{url}  →  {site}");
                    println!("Anyone with the link can open the site until `devid share {site} --stop`.");
                    println!("Links the app builds from APP_URL still point at {site}'s own address.");
                }
                None => println!(
                    "cloudflared is still connecting; `devid share {site}` again shows the link (log: `devid logs {} -f`)",
                    v["log"].as_str().unwrap_or("?")
                ),
            }
            Ok(())
        }
    }
}

/// `devid path [on|off]` (D-053). Done here, not in the daemon, so it works while the daemon is down;
/// the app goes through the daemon's `shell_path`, which does the same.
fn shell_path(paths: &Paths, state: Option<&str>) -> Result<(), String> {
    use devid_daemon::install;
    let files = |list: &[PathBuf]| list.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(" and ");
    let rcs = install::rc_files();
    let commands: Vec<String> =
        install::commands().into_iter().map(String::from).chain(install::linked_node(paths)).collect();
    match state {
        None => {
            let on = rcs.iter().all(|rc| install::rc_has_line(paths, rc));
            println!(
                "path:      {} ({})",
                if on { "new terminals get Devid's commands" } else { "off; `devid path on` adds them" },
                files(&rcs)
            );
            println!("folder:    {}", install::bin_dir(paths).display());
            println!("commands:  {}", commands.join(", "));
        }
        Some(state) => {
            let on = state == "on";
            let changed = install::set_on_path(paths, on).map_err(|e| e.to_string())?;
            match (on, changed.is_empty()) {
                (true, true) => println!("Devid's commands are already on PATH ({})", files(&rcs)),
                (true, false) => {
                    println!("put {} first on PATH in {}", install::bin_dir(paths).display(), files(&changed));
                    // Windows' shells cannot read a changed PATH again.
                    let reload = if cfg!(windows) { "" } else { " (or run `exec $SHELL`)" };
                    println!("open a new terminal{reload} to use: {}", commands.join(", "));
                }
                (false, true) => println!("Devid's PATH line is not in {}", files(&rcs)),
                (false, false) => {
                    println!("removed Devid's PATH line from {}", files(&changed));
                    println!("new terminals no longer find Devid's commands; ~/.devid/bin/devid still works");
                }
            }
        }
    }
    Ok(())
}

fn mail(action: Option<MailAction>, paths: &Paths) -> Result<(), String> {
    let send = |req: Request| request(paths, &req);
    let set = |enabled, port, keep, php_mail, notify| send(Request::MailSet { enabled, port, keep, php_mail, notify });
    let inbox = |v: &serde_json::Value| v["mail"]["inbox_url"].as_str().unwrap_or("?").to_string();
    match action {
        None => send(Request::Status).map(|v| print_mail(&v["mail"])),
        Some(MailAction::On) => {
            println!("turning Mail on (the first time, this downloads Mailpit, sha256-checked)…");
            let v = set(Some(true), None, None, None, None)?;
            let port = &v["mail"]["port"];
            println!("Mail is on: SMTP on 127.0.0.1:{port}, inbox {}", inbox(&v));
            println!("In a Laravel app's .env: MAIL_MAILER=smtp, MAIL_HOST=127.0.0.1, MAIL_PORT={port}");
            Ok(())
        }
        Some(MailAction::Off) => set(Some(false), None, None, None, None)
            .map(|_| println!("Mail is off; the mail it caught stays in ~/.devid/mail")),
        Some(MailAction::Port { port }) => set(None, Some(port), None, None, None).map(|v| {
            println!("Mail's SMTP port is {port}, its inbox {}; set MAIL_PORT={port} in your apps' .env", inbox(&v))
        }),
        Some(MailAction::Keep { count }) => {
            set(None, None, Some(count), None, None).map(|_| println!("Mail keeps the newest {count} messages"))
        }
        Some(MailAction::PhpMail { state }) => {
            set(None, None, None, Some(state == "on"), None).map(|_| match &*state {
                "on" => println!("PHP's mail() goes to Mail while Mail is on"),
                _ => println!("PHP's mail() no longer goes to Mail"),
            })
        }
        Some(MailAction::Notify { state }) => set(None, None, None, None, Some(state == "on")).map(|_| match &*state {
            "on" => println!("the Devid app notifies you of new mail"),
            _ => println!("no notifications for new mail"),
        }),
        Some(MailAction::Test) => send(Request::MailTest).map(|v| {
            let url = v["inbox_url"].as_str().unwrap_or("?");
            println!("sent a test email to {}; see it at {url}", v["to"].as_str().unwrap_or("?"))
        }),
        Some(MailAction::Open) => {
            let v = send(Request::Status)?;
            match v["mail"]["state"].as_str().unwrap_or("off") {
                "running" => {}
                "off" => return Err("Mail is off; `devid mail on` turns it on".into()),
                state => return Err(format!("Mail is {state}; `devid start mail` starts it")),
            }
            let url = inbox(&v);
            std::process::Command::new(devid_daemon::platform::OPEN_COMMAND)
                .arg(&url)
                .status()
                .map_err(|e| e.to_string())?;
            println!("opened {url}");
            Ok(())
        }
        Some(MailAction::Clear) => send(Request::MailClear).map(|_| println!("deleted all mail")),
        Some(MailAction::List { query, unread, limit }) => {
            let v = send(Request::MailList { query: query.join(" "), unread, limit: Some(limit) })?;
            print_mail_list(&v);
            Ok(())
        }
        Some(MailAction::Show { id }) => send(Request::MailMessage { id }).map(|v| print_message(&v["message"])),
        Some(MailAction::Delete { ids }) => send(Request::MailDelete { ids })
            .map(|v| println!("deleted {}", plural(v["deleted"].as_u64().unwrap_or(0), "message"))),
        Some(MailAction::Save { id, part }) => {
            send(Request::MailSave { id, part }).map(|v| println!("saved {}", v["path"].as_str().unwrap_or("?")))
        }
    }
}

/// `devid db` (D-061, Phase 14).
fn db(action: Option<DbAction>, paths: &Paths) -> Result<(), String> {
    let send = |req: Request| request(paths, &req);
    let label = |engine: &str| {
        devid_daemon::db::Engine::parse(engine).map_or_else(|| engine.to_string(), |e| e.label().to_string())
    };
    match action {
        None => send(Request::DbList { available: false }).map(|v| print_databases(&v, false)),
        Some(DbAction::List { available }) => {
            send(Request::DbList { available }).map(|v| print_databases(&v, available))
        }
        Some(DbAction::Install { engine, series }) => {
            println!("downloading {} (sha256-checked)…", label(&engine));
            let v = send(Request::DbInstall { engine, series })?;
            let engine = v["engine"].as_str().unwrap_or("?");
            println!(
                "installed {} {} ({}); `devid db start {engine}` runs it",
                label(engine),
                v["series"].as_str().unwrap_or("?"),
                v["version"].as_str().unwrap_or("?")
            );
            Ok(())
        }
        Some(DbAction::Start { engine, series }) => {
            println!(
                "starting {} (the first time, Devid downloads it, sha256-checked, and sets it up)…",
                label(&engine)
            );
            let v = send(Request::DbStart { engine, series })?;
            let engine = v["engine"].as_str().unwrap_or("?");
            println!(
                "{} {} runs on 127.0.0.1:{}{}",
                label(engine),
                v["version"].as_str().unwrap_or("?"),
                v["port"],
                v["socket"].as_str().map(|s| format!(" (socket {s})")).unwrap_or_default()
            );
            Ok(())
        }
        Some(DbAction::Stop { engine }) => send(Request::DbStop { engine }).map(|v| {
            let engine = v["engine"].as_str().unwrap_or("?");
            println!("{} is off; its data stays in ~/.devid/data", label(engine))
        }),
        Some(DbAction::Use { engine, series }) => {
            println!("starting {} {series} (Devid downloads it first if needed, sha256-checked)…", label(&engine));
            let v = send(Request::DbStart { engine, series: Some(series) })?;
            let engine = v["engine"].as_str().unwrap_or("?");
            println!("{} {} runs on 127.0.0.1:{}", label(engine), v["version"].as_str().unwrap_or("?"), v["port"]);
            println!("each series has its own data and accounts; the others' stay in ~/.devid/data");
            Ok(())
        }
        Some(DbAction::Port { engine, port }) => {
            let v = send(Request::DbPort { engine, port })?;
            let engine = v["engine"].as_str().unwrap_or("?");
            let key = devid_daemon::db::Engine::parse(engine).map_or("DB_PORT", |e| e.port_key());
            match (v["changed"] == true, v["enabled"] == true) {
                (false, _) => println!("{} is on port {port} already", label(engine)),
                (true, true) => println!("{} runs on 127.0.0.1:{port} now; update {key} in your apps", label(engine)),
                (true, false) => println!("{} will run on port {port}; update {key} in your apps", label(engine)),
            }
            Ok(())
        }
        Some(DbAction::Memory { engine, megabytes }) => {
            let v = send(Request::DbMemory { engine, megabytes })?;
            let limit = &v["memory"];
            let holds = v["used"].as_u64().map(|u| format!("; it holds {}", megabytes_of(u))).unwrap_or_default();
            match (megabytes.is_some() && v["changed"] == true, v["running"] == true) {
                (true, true) => println!("Valkey keeps at most {limit} MB now, without a restart{holds}"),
                (true, false) => println!("Valkey will keep at most {limit} MB once it runs"),
                (false, _) => println!("Valkey keeps at most {limit} MB{holds}"),
            }
            Ok(())
        }
        Some(DbAction::Create { engine, database }) => {
            let v = send(Request::DbCreate { engine, database })?;
            let engine = v["engine"].as_str().unwrap_or("?");
            let database = v["database"].as_str().unwrap_or("?");
            if engine == "mongodb" {
                println!("MongoDB makes the database {database} when an app first writes to it");
            } else {
                println!("made the {} database {database}", label(engine));
            }
            println!("`devid db user add {engine} <name> --database {database}` gives an account every right on it");
            Ok(())
        }
        Some(DbAction::Env { engine, name }) => {
            let valkey = devid_daemon::db::Engine::parse(&engine) == Some(devid_daemon::db::Engine::Valkey);
            // D-073: Valkey's lines are a site's, not an account's.
            let name = match name {
                None if valkey => {
                    let sites = send(Request::Sites)?;
                    site_at(sites["sites"].as_array().map_or(&[], Vec::as_slice), &cwd()?)
                        .and_then(|s| s["name"].as_str())
                        .map(String::from)
                }
                name => name,
            };
            let v = send(Request::DbEnv { engine, name })?;
            print_lines(&v["env"]);
            if !valkey && !v["env"].to_string().contains("DB_DATABASE") {
                eprintln!("(DB_DATABASE stays as your app has it; Laravel's `migrate` offers to create a missing one)");
            }
            Ok(())
        }
        Some(DbAction::Remove { engine, series, delete_data }) => {
            let v = send(Request::DbRemove { engine, series, delete_data })?;
            let engine = v["engine"].as_str().unwrap_or("?");
            let series = v["series"].as_str().unwrap_or("?");
            let data = v["data"].as_str().unwrap_or("?");
            match v["data_kept"] == true {
                true => println!("removed {} {series}; its data stays in {data}", label(engine)),
                false => println!("removed {} {series} and its data", label(engine)),
            }
            Ok(())
        }
        Some(DbAction::User { action }) => db_user(action, paths),
    }
}

/// `devid db user`: accounts with passwords Devid generates and keeps (D-061).
fn db_user(action: DbUserAction, paths: &Paths) -> Result<(), String> {
    let send = |req: Request| request(paths, &req);
    let label = |engine: &serde_json::Value| {
        engine
            .as_str()
            .and_then(devid_daemon::db::Engine::parse)
            .map_or_else(|| "?".to_string(), |e| e.label().to_string())
    };
    match action {
        DbUserAction::Add { engine, name, database, password, no_database, create_databases } => {
            let v = send(Request::DbUserAdd { engine, name, database, password, no_database, create_databases })?;
            let with = v["database"].as_str().map(|d| format!(", with the database {d}")).unwrap_or_default();
            let name = v["name"].as_str().unwrap_or("?");
            println!("made the {} account {name}{with}", label(&v["engine"]));
            if v["create_databases"] == true {
                println!("{}", may_create(&v["engine"], name));
            }
            print_account(&v);
            Ok(())
        }
        DbUserAction::CreateDatabases { engine, name, state } => {
            let v = send(Request::DbUserCreateDatabases { engine, name, on: state == "on" })?;
            let name = v["name"].as_str().unwrap_or("?");
            match v["create_databases"] == true {
                true => println!("{}", may_create(&v["engine"], name)),
                false => println!("{name} can no longer make databases; the ones it made stay"),
            }
            Ok(())
        }
        DbUserAction::Password { engine, name, password } => {
            let v = send(Request::DbUserPassword { engine, name, password })?;
            println!("new password for the {} account {}", label(&v["engine"]), v["name"].as_str().unwrap_or("?"));
            print_account(&v);
            Ok(())
        }
        DbUserAction::List { engine } => {
            let v = send(Request::DbUserList { engine })?;
            let engine = v["engine"].as_str().unwrap_or("?");
            println!("{} {} on 127.0.0.1:{}", label(&v["engine"]), v["series"].as_str().unwrap_or("?"), v["port"]);
            println!("{:<20} {:<20} PASSWORD", "ACCOUNT", "DATABASE");
            for u in v["users"].as_array().into_iter().flatten() {
                let name = u["name"].as_str().unwrap_or("?");
                let password = match u["password"].as_str() {
                    Some("kept") => format!("kept by Devid: `devid db env {engine} {name}`"),
                    Some("none") => "none from this computer".to_string(),
                    _ => format!("not known to Devid: `devid db user password {engine} {name}` sets one"),
                };
                println!("{name:<20} {:<20} {password}", u["database"].as_str().unwrap_or("-"));
            }
            for u in v["users"].as_array().into_iter().flatten().filter(|u| u["create_databases"] == true) {
                println!("\n{}", may_create(&v["engine"], u["name"].as_str().unwrap_or("?")));
            }
            Ok(())
        }
        DbUserAction::Remove { engine, name } => send(Request::DbUserRemove { engine, name }).map(|v| {
            println!(
                "removed the {} account {}; its databases stay",
                label(&v["engine"]),
                v["name"].as_str().unwrap_or("?")
            )
        }),
    }
}

/// D-065: what an account that may make databases can make.
fn may_create(engine: &serde_json::Value, name: &str) -> String {
    match engine.as_str() {
        Some("mysql" | "mariadb") => {
            format!("{name} may make and drop databases named {name}_… (a tenancy package's database prefix: {name}_)")
        }
        _ => format!("{name} may make databases, and owns the ones it makes"),
    }
}

/// A new password and the account's `.env` lines.
fn print_account(v: &serde_json::Value) {
    println!("password: {}", v["password"].as_str().unwrap_or("?"));
    println!("\n.env:");
    print_lines(&v["env"]);
    let engine = v["engine"].as_str().unwrap_or("?");
    println!(
        "\nDevid keeps the password; `devid db env {engine} {}` shows these lines again",
        v["name"].as_str().unwrap_or("?")
    );
}

fn print_lines(lines: &serde_json::Value) {
    for line in lines.as_array().into_iter().flatten().filter_map(|l| l.as_str()) {
        println!("{line}");
    }
}

fn print_databases(v: &serde_json::Value, available: bool) {
    for d in v["databases"].as_array().into_iter().flatten() {
        let name = d["label"].as_str().unwrap_or("?");
        let engine = d["engine"].as_str().unwrap_or("?");
        let state = d["state"].as_str().unwrap_or("?");
        let what = match (d["series"].as_str(), d["version"].as_str()) {
            (Some(s), Some(v)) => format!("{s} ({v})"),
            (Some(s), None) => s.to_string(),
            _ => "-".to_string(),
        };
        let wher = match (state, d["port"].as_u64()) {
            ("off", _) => format!("`devid db start {engine}` starts it"),
            (_, Some(port)) => format!("127.0.0.1:{port}"),
            _ => String::new(),
        };
        println!("{name:<11} {what:<16} {state:<13} {wher}");
        if let Some(problem) = d["error"].as_str() {
            println!("            problem: {problem}");
        }
        // D-073: Valkey says how full it is.
        if let Some(used) = d["memory"]["used"].as_u64() {
            println!("            memory: {} of {} MB", megabytes_of(used), d["memory"]["limit"]);
        }
        if let Some(warning) = d["warning"].as_str() {
            println!("            warning: {warning}");
        }
        let installed: Vec<&str> = d["installed"].as_array().into_iter().flatten().filter_map(|s| s.as_str()).collect();
        if installed.len() > 1 {
            println!("            installed: {}", installed.join(", "));
        }
    }
    if available {
        println!("\nin Devid's database release ({}):", v["release"].as_str().unwrap_or("?"));
        for (engine, series) in v["available"].as_object().into_iter().flatten() {
            let list: Vec<&str> = series.as_array().into_iter().flatten().filter_map(|s| s.as_str()).collect();
            let shown = if list.is_empty() { "none for this computer".to_string() } else { list.join(", ") };
            println!("  {engine:<11} {shown}");
        }
    }
}

/// "3 MB" from bytes, for what Valkey holds.
fn megabytes_of(bytes: u64) -> String {
    format!("{} MB", bytes.div_ceil(1024 * 1024))
}

fn plural(n: u64, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

/// "2026-11-16 21:46" from Mailpit's "2026-11-16T21:46:29.965+07:00".
fn short_time(v: &serde_json::Value) -> String {
    v.as_str().map(|t| t.chars().take(16).collect::<String>().replace('T', " ")).unwrap_or_default()
}

/// `devid mail list`: one line per message, unread ones marked with *.
fn print_mail_list(v: &serde_json::Value) {
    let shown = v["messages"].as_array().map_or(0, Vec::len) as u64;
    let count = v["count"].as_u64().unwrap_or(shown);
    let more = if count > shown { format!(", the newest {shown} here") } else { String::new() };
    println!("{}{more} · {} unread in all", plural(count, "message"), v["unread"]);
    for m in v["messages"].as_array().into_iter().flatten() {
        let to: Vec<&str> = m["to"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).collect();
        let files = match m["attachments"].as_u64().unwrap_or(0) {
            0 => String::new(),
            n => format!(" [{}]", plural(n, "file")),
        };
        println!(
            "{} {}  {}  {} → {}: {}{files}",
            if m["read"] == false { "*" } else { " " },
            short_time(&m["created"]),
            m["id"].as_str().unwrap_or("?"),
            m["from"].as_str().unwrap_or("?"),
            to.join(", "),
            m["subject"].as_str().unwrap_or(""),
        );
    }
    if shown > 0 {
        println!("`devid mail show <id>` reads one.");
    }
}

/// `devid mail show`: the header lines, the attachments, then the text.
fn print_message(m: &serde_json::Value) {
    let person = |p: &serde_json::Value| match (p["name"].as_str().filter(|n| !n.is_empty()), p["address"].as_str()) {
        (Some(name), Some(address)) => format!("{name} <{address}>"),
        (_, Some(address)) => address.to_string(),
        _ => "?".into(),
    };
    let list = |v: &serde_json::Value| v.as_array().into_iter().flatten().map(person).collect::<Vec<_>>().join(", ");
    println!("From:     {}", person(&m["from"]));
    println!("To:       {}", list(&m["to"]));
    if m["cc"].as_array().is_some_and(|c| !c.is_empty()) {
        println!("Cc:       {}", list(&m["cc"]));
    }
    println!("Date:     {}", short_time(&m["date"]));
    println!("Subject:  {}", m["subject"].as_str().unwrap_or(""));
    for a in m["attachments"].as_array().into_iter().flatten() {
        println!(
            "File:     {} {} ({}); `devid mail save {} {}`",
            a["part"].as_str().unwrap_or("?"),
            a["name"].as_str().unwrap_or("?"),
            crate::tui::human_size(a["size"].as_u64().unwrap_or(0)),
            m["id"].as_str().unwrap_or("?"),
            a["part"].as_str().unwrap_or("?"),
        );
    }
    println!();
    match m["text"].as_str().filter(|t| !t.trim().is_empty()) {
        Some(text) => println!("{}", text.trim_end()),
        None => println!("(This message has only HTML: open it in Devid's inbox, or `devid mail open`.)"),
    }
}

/// `devid mail`: what Mail does now, and how an app sends to it.
fn print_mail(m: &serde_json::Value) {
    let state = m["state"].as_str().unwrap_or("?");
    let port = &m["port"];
    if state == "off" {
        let first = if m["installed"] == true { "" } else { " (the first time, it downloads Mailpit, 11 MB)" };
        println!("mail:        off; `devid mail on` turns it on{first}");
        return;
    }
    let what = m["version"].as_str().map_or("Mailpit".to_string(), |v| format!("Mailpit {v}"));
    let pid = m["pid"].as_u64().map(|p| format!(", pid {p}")).unwrap_or_default();
    println!("mail:        {state} ({what}{pid})");
    if let Some(problem) = m["error"].as_str() {
        println!("problem:     {problem}");
    }
    println!("smtp:        127.0.0.1:{port}, any login, no TLS");
    println!("  .env:      MAIL_MAILER=smtp MAIL_HOST=127.0.0.1 MAIL_PORT={port}");
    println!("inbox:       {}", m["inbox_url"].as_str().unwrap_or("?"));
    match (m["total"].as_u64(), m["unread"].as_u64()) {
        (Some(total), Some(unread)) => {
            println!("messages:    {total}, {unread} unread (keeps the newest {})", m["keep"])
        }
        _ => println!("keeps:       the newest {} messages", m["keep"]),
    }
    println!("php mail():  {}", if m["php_mail"] == true { "goes to Mail" } else { "not caught" });
    println!("notify:      {}", if m["notify"] == true { "on" } else { "off" });
}

fn cmd(action: CmdAction, paths: &Paths) -> Result<(), String> {
    let send = |req: Request| request(paths, &req);
    let cwd = cwd()?;
    let sites = send(Request::Sites)?;
    let list = sites["sites"].as_array().map(Vec::as_slice).unwrap_or_default();
    let here = site_at(list, &cwd);
    // [site] <name>: one argument is a name in the current site.
    let site_and_name = |args: Vec<String>| match <[String; 2]>::try_from(args) {
        Ok([site, name]) => (Some(site), name),
        Err(mut one) => (None, one.remove(0)),
    };
    // [site] [name]: one argument is a command of the current site if it has one by that name,
    // else a site.
    let site_or_name = |args: Vec<String>| match args.as_slice() {
        [] => (None, None),
        [one] if here.is_some_and(|s| s["commands"].as_array().into_iter().flatten().any(|c| c["name"] == *one)) => {
            (None, Some(one.clone()))
        }
        [one] => (Some(one.clone()), None),
        [site, name] => (Some(site.clone()), Some(name.clone())),
        _ => unreachable!("clap allows at most two"),
    };
    let site = match action {
        CmdAction::List { site } => site,
        CmdAction::Add { args, run } => {
            let (site, name) = site_and_name(args);
            let v = send(Request::CommandAdd { site, cwd: cwd.clone(), name: name.clone(), run: run.join(" ") })?;
            println!("saved {name}; start it with `devid cmd start {name}` in the project, or from Devid");
            v["site"].as_str().map(String::from)
        }
        CmdAction::Rm { args } => {
            let (site, name) = site_and_name(args);
            let v = send(Request::CommandRemove { site, cwd: cwd.clone(), name: name.clone() })?;
            println!("removed {name}");
            v["site"].as_str().map(String::from)
        }
        CmdAction::Start { args } => {
            let (site, name) = site_or_name(args);
            let v = send(Request::CommandStart { site, cwd: cwd.clone(), name })?;
            for r in v["results"].as_array().map(Vec::as_slice).unwrap_or_default() {
                let name = r["name"].as_str().unwrap_or("?");
                match r["ok"] == true {
                    true => println!(
                        "started {name} (pid {}); log: `devid logs {} -f`",
                        r["pid"],
                        r["log"].as_str().unwrap_or("?")
                    ),
                    false => println!("{name} did not start: {}", r["error"].as_str().unwrap_or("?")),
                }
            }
            if let Some(w) = v["warning"].as_str() {
                println!("warning: {w}");
            }
            v["site"].as_str().map(String::from)
        }
        CmdAction::Stop { args } => {
            let (site, name) = site_or_name(args);
            let v = send(Request::CommandStop { site, cwd: cwd.clone(), name: name.clone() })?;
            let stopped: Vec<&str> = v["stopped"].as_array().into_iter().flatten().filter_map(|n| n.as_str()).collect();
            match (stopped.is_empty(), name) {
                (false, _) => println!("stopped {}", stopped.join(", ")),
                (true, Some(n)) => println!("{n} was not running"),
                (true, None) => println!("nothing was running"),
            }
            for n in v["sleeping"].as_array().into_iter().flatten().filter_map(|n| n.as_str()) {
                let site = v["site"].as_str().unwrap_or("?");
                println!(
                    "{n} is on demand: the next request starts it again (`devid cmd on-demand {site} off` keeps it off)"
                );
            }
            v["site"].as_str().map(String::from)
        }
        CmdAction::OnDemand { args, idle } => {
            let (site, name) = site_and_name(args);
            let off = name == "off";
            let v = send(Request::AppSet {
                site,
                cwd: cwd.clone(),
                preset: None,
                mode: None,
                root: None,
                upstream: None,
                spa: None,
                pass_host: None,
                on_demand: Some(if off { String::new() } else { name.clone() }),
                idle_stop: idle,
            })?;
            let site = v["site"].as_str().unwrap_or("?");
            match (off, v["idle_stop"].as_u64()) {
                (true, _) => println!("{site} is not on demand; its commands start and stop when you say"),
                (false, Some(0)) => println!("{name} starts with the first request to {site} and keeps running"),
                (false, minutes) => println!(
                    "{name} starts with the first request to {site} and stops after {} min without requests or open tabs",
                    minutes.unwrap_or(10)
                ),
            }
            Some(site.to_string())
        }
    };
    let sites = send(Request::Sites)?;
    let list = sites["sites"].as_array().map(Vec::as_slice).unwrap_or_default();
    let site = match &site {
        Some(n) => match list.iter().find(|s| s["name"] == n.as_str()) {
            Some(s) => s,
            None => return Ok(()),
        },
        None => site_at(list, &cwd).ok_or(format!("{cwd} is not inside a site; pass a site name"))?,
    };
    print_commands(site);
    Ok(())
}

/// The deepest site folder containing `cwd`, as the daemon picks it.
fn site_at<'a>(list: &'a [serde_json::Value], cwd: &str) -> Option<&'a serde_json::Value> {
    list.iter()
        .filter(|s| s["path"].as_str().is_some_and(|p| Path::new(cwd).starts_with(p)))
        .max_by_key(|s| s["path"].as_str().map_or(0, |p| Path::new(p).components().count()))
}

/// D-054: a site's on-demand state, e.g. "on demand: sleeping; the next request starts it".
fn on_demand_text(od: &serde_json::Value) -> String {
    let stops = match od["idle_stop"].as_u64() {
        Some(0) => "it keeps running once started".to_string(),
        Some(m) => format!("stops after {m} min idle"),
        None => String::new(),
    };
    let idle =
        od["idle_for"].as_u64().filter(|s| *s >= 60).map(|s| format!(", idle {} min", s / 60)).unwrap_or_default();
    match od["state"].as_str() {
        Some("sleeping") => format!("on demand: sleeping; the next request starts it, and it {stops}"),
        Some("starting") => format!("on demand: starting; it {stops}"),
        Some("running") => format!("on demand: running{idle}; it {stops}"),
        Some("failed") => "on demand: it exited by itself; the next request starts it again".into(),
        _ => "on demand".into(),
    }
}

/// D-056: what to fix when a Laravel site's Vite stays on plain HTTP; None when nothing needs doing.
pub(crate) fn vite_note(vite: &serde_json::Value) -> Option<String> {
    (vite["tls"] == "app_url").then(|| {
        let now = vite["app_url"].as_str().map_or_else(|| "not set".to_string(), |u| format!("now {u}"));
        format!(
            "plain HTTP, which Safari blocks; set APP_URL={} in .env ({now}) and restart Vite",
            vite["want"].as_str().unwrap_or("https://<site>")
        )
    })
}

fn print_commands(s: &serde_json::Value) {
    let name = s["name"].as_str().unwrap_or("?");
    println!("{}", s["url"].as_str().unwrap_or("?"));
    let saved = s["commands"].as_array().map(Vec::as_slice).unwrap_or_default();
    let suggestions = s["suggestions"].as_array().map(Vec::as_slice).unwrap_or_default();
    let width = saved.iter().chain(suggestions).filter_map(|c| c["name"].as_str()).map(str::len).max().unwrap_or(0);
    if saved.is_empty() {
        println!("  no commands; add one with `devid cmd add {name} <name> -- <command>`");
    }
    for c in saved {
        let state = match c["state"].as_str() {
            Some("running") => format!("running (pid {})", c["pid"]),
            Some("exited") if c["code"].is_number() => format!("exited (code {})", c["code"]),
            Some("exited") => format!("exited (signal {})", c["signal"]),
            _ => "stopped".into(),
        };
        println!("  {:<width$}  {:<20} {}", c["name"].as_str().unwrap_or("?"), state, c["run"].as_str().unwrap_or("?"));
        let od = &s["on_demand"];
        if od["command"] == c["name"] {
            println!("  {:<width$}  {}", "", on_demand_text(od));
        }
    }
    if let Some(c) = saved.first() {
        println!("  logs: `devid logs {} -f` (one per command)", c["log"].as_str().unwrap_or("?"));
    }
    match (s["vite"]["tls"].as_str(), vite_note(&s["vite"])) {
        (_, Some(note)) => println!("  vite: {note}"),
        (Some("devid"), None) => println!("  vite: started from Devid, it serves HTTPS with this site's certificate"),
        _ => {}
    }
    if !suggestions.is_empty() {
        println!("  suggestions (`devid cmd add {name} <name> -- <command>`):");
        for c in suggestions {
            println!("    {:<width$}  {}", c["name"].as_str().unwrap_or("?"), c["run"].as_str().unwrap_or("?"));
        }
    }
}

fn app(action: AppAction, paths: &Paths) -> Result<(), String> {
    let send = |req: Request| request(paths, &req);
    let on = |v: Option<String>| v.map(|v| v == "on");
    let name = match action {
        AppAction::Show { site } => site,
        AppAction::Set { site, preset, mode, root, upstream, spa, pass_host } => {
            let req = Request::AppSet {
                site,
                cwd: cwd()?,
                preset,
                mode,
                root,
                upstream,
                spa: on(spa),
                pass_host: on(pass_host),
                on_demand: None,
                idle_stop: None,
            };
            Some(send(req)?["site"].as_str().unwrap_or("?").to_string())
        }
        AppAction::Reset { site } => {
            let v = send(Request::AppReset { site, cwd: cwd()? })?;
            Some(v["site"].as_str().unwrap_or("?").to_string())
        }
        AppAction::Port { args } => {
            // One argument is a port when it looks like one ("8000", "off"), else a site name.
            let port = |a: &str| match a {
                "off" => Ok(Some(0)),
                _ => a.parse::<u16>().map(Some).map_err(|_| format!("{a:?} is not a port (1024–65535) or off")),
            };
            let (site, port) = match args.as_slice() {
                [] => (None, None),
                [one] if one == "off" || one.parse::<u16>().is_ok() => (None, port(one)?),
                [one] => (Some(one.clone()), None),
                [site, p] => (Some(site.clone()), port(p)?),
                _ => unreachable!("clap allows at most two"),
            };
            let v = send(Request::AppPort { site, cwd: cwd()?, port })?;
            Some(v["site"].as_str().unwrap_or("?").to_string())
        }
    };
    let cwd = cwd()?;
    let reply = send(Request::Sites)?;
    let list = reply["sites"].as_array().map(Vec::as_slice).unwrap_or_default();
    let site = match &name {
        Some(n) => list.iter().find(|s| s["name"] == n.as_str()).ok_or(format!("no site named {n}"))?,
        None => site_at(list, &cwd).ok_or(format!("{cwd} is not inside a site; pass a site name"))?,
    };
    print_app(site);
    Ok(())
}

fn print_app(s: &serde_json::Value) {
    let text = |k: &str| s[k].as_str().unwrap_or("?").to_string();
    let detected = s["detected"].as_str().and_then(devid_daemon::sites::find_preset).map(|p| p.label);
    let typ = match (s["app"]["preset"].is_string(), detected) {
        (true, Some(d)) => format!("{} (set by you; detected: {d})", text("preset_label")),
        (true, None) => format!("{} (set by you; nothing detected)", text("preset_label")),
        (false, Some(_)) => format!("{} (detected)", text("preset_label")),
        (false, None) => "PHP (nothing detected; served as before)".into(),
    };
    println!("{}", text("url"));
    // D-065: said once, here.
    if let Some(sub) = s["subdomains"].as_str() {
        println!("  also:     {sub} (one level of subdomains, same certificate)");
    }
    println!("  type:     {typ}");
    println!("  serve as: {}", serving(s));
    if let Some(port) = s["port"].as_u64() {
        match s["port_busy"].as_str() {
            Some(who) => println!(
                "  port:     {port} is in use by {who}; Devid leaves it out until it is free, then `devid app port` takes it"
            ),
            None => println!("  port:     http://127.0.0.1:{port}"),
        }
    }
    // The port and the commands are not part of the type; `app reset` keeps them.
    if let Some(url) = s["share"]["url"].as_str() {
        println!("  shared:   {url} (`devid share {} --stop`)", s["name"].as_str().unwrap_or("?"));
    }
    let changed: Vec<&str> = s["app"]
        .as_object()
        .map(|o| o.keys().map(String::as_str).filter(|k| !matches!(*k, "port" | "commands")).collect())
        .unwrap_or_default();
    if !changed.is_empty() {
        println!("  changed:  {} (`devid app reset` goes back to the detected type)", changed.join(", "));
    }
}

/// How a site is served, in a few words: "PHP 8.4", "static dist/", "proxy to localhost:3000".
fn serving(s: &serde_json::Value) -> String {
    let path = s["path"].as_str().unwrap_or("");
    let docroot = s["docroot"].as_str().unwrap_or("");
    // The folder inside the project, written with `/` as in `--root`, Windows included.
    let root = match docroot.strip_prefix(path).map(|r| r.trim_start_matches(['/', '\\'])) {
        Some("") | None => String::new(),
        Some(r) => format!(" {}/", r.replace('\\', "/")),
    };
    match s["mode"].as_str() {
        Some("static") => format!("static{root}{}", if s["spa"] == true { " (SPA)" } else { "" }),
        Some("proxy") => format!(
            "proxy to localhost:{}{}",
            s["upstream"],
            if s["pass_host"] == true { " (Host passed through)" } else { "" }
        ),
        _ => format!("PHP {}{root}", s["php"].as_str().unwrap_or("?")),
    }
}

fn print_status(v: &serde_json::Value, json: bool) {
    if json {
        println!("{v}");
        return;
    }
    println!(
        "devid daemon {} running (pid {}, up {}s)",
        v["version"].as_str().unwrap_or("?"),
        v["pid"],
        v["uptime_secs"]
    );
    println!("  home:        {}", v["home"].as_str().unwrap_or("?"));
    println!(
        "  web server:  {} {} (http {}, https {})",
        v["server"].as_str().unwrap_or("?"),
        v["server_status"].as_str().unwrap_or("?"),
        v["http_port"],
        v["https_port"]
    );
    if v["standard_ports_ok"] == false {
        println!("  ports:       80/443 do not reach it: {}", setup::REDIRECT_FIX);
    }
    println!("  CA:          {}", v["ca"].as_str().unwrap_or("?"));
    println!("  sites:       {}", v["sites"]);
    println!("  default PHP: {}", v["default_php"].as_str().unwrap_or("?"));
    if let Some(line) = nodes::status_line(&v["node"]) {
        println!("  Node.js:     {line}");
    }
    let app = match v["login_item"].is_string() {
        _ if !platform::APP_AT_LOGIN => "",
        true => ", app opens",
        false => ", app does not open",
    };
    println!(
        "  at login:    sites {}{app}",
        if v["autostart"] == false { "wait for `devid start all`" } else { "served" }
    );
    match v["terminal"]["on"].as_bool() {
        Some(true) => println!("  terminal:    Devid's commands are on PATH (`devid path` lists them)"),
        Some(false) => println!("  terminal:    Devid's commands are not on PATH; `devid path on` adds them"),
        None => {} // an older daemon
    }
    if let Some(line) = updates_line(&v["updates"]) {
        println!("  updates:     {line}");
    }
    for share in v["shares"].as_array().into_iter().flatten() {
        println!(
            "  shared:      {} at {}",
            share["site"].as_str().unwrap_or("?"),
            share["url"].as_str().unwrap_or("(connecting)")
        );
    }
    let sleeping = v["sleeping"].as_array().map_or(0, Vec::len);
    if v["commands_running"].as_u64().is_some_and(|n| n > 0) || sleeping > 0 {
        let asleep = match sleeping {
            0 => String::new(),
            n => format!(", {n} on demand and sleeping"),
        };
        println!("  commands:    {} running{asleep} (`devid cmd` in a project lists them)", v["commands_running"]);
    }
    let mail = &v["mail"];
    if let Some(state) = mail["state"].as_str().filter(|s| *s != "off") {
        let unread = mail["unread"].as_u64().map(|n| format!(", {n} unread")).unwrap_or_default();
        println!("  mail:        {state} on 127.0.0.1:{}{unread} (`devid mail`)", mail["port"]);
    }
    print_php(&v["php"]);
}

/// The last automatic update check (D-028), for `devid status`; None before the first check.
pub fn updates_line(u: &serde_json::Value) -> Option<String> {
    let checked = u["checked_at"].as_u64()?;
    let mut found: Vec<String> = u["devid"].as_str().map(|d| format!("devid {d}")).into_iter().collect();
    found.extend(
        u["changes"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| format!("{} {}", c["what"].as_str().unwrap_or("?"), c["to"].as_str().unwrap_or("?"))),
    );
    let ago = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs().saturating_sub(checked))
        / 60;
    Some(match found.is_empty() {
        true => format!("none (checked {ago} min ago)"),
        false => format!("{} (checked {ago} min ago); `devid update` or `devid self-update`", found.join(", ")),
    })
}

fn print_sites(list: &serde_json::Value, json: bool) {
    if json {
        println!("{list}");
        return;
    }
    let sites = list.as_array().map(Vec::as_slice).unwrap_or_default();
    if sites.is_empty() {
        println!("no sites; run `devid park` in your projects folder or `devid link` in a project");
    }
    for s in sites {
        let php = s["php"].as_str().unwrap_or("?");
        let note = match (s["mode"].as_str(), s["isolated"] == true, s["php_installed"] == true) {
            (Some("static" | "proxy"), ..) => serving(s),
            (_, _, false) => format!("PHP {php} (not installed!)"),
            (_, true, _) => format!("PHP {php} (isolated)"),
            (_, false, _) => format!("PHP {php}"),
        };
        let note = match (s["port"].as_u64(), s["port_busy"].is_string()) {
            (Some(p), false) => format!("{note}, :{p}"),
            (Some(p), true) => format!("{note}, :{p} busy"),
            (None, _) => note,
        };
        let note = match s["on_demand"]["state"].as_str() {
            Some("sleeping") => format!("{note}, on demand (sleeping)"),
            Some(_) => format!("{note}, on demand"),
            None => note,
        };
        let typ = s["preset_label"].as_str().unwrap_or("PHP");
        println!(
            "{:<40} {:<14} {:<26} {}",
            s["url"].as_str().unwrap_or("?"),
            typ,
            note,
            s["path"].as_str().unwrap_or("?")
        );
    }
}

/// `devid new --list`: each template, its kits and databases, and what this computer lacks for it.
fn print_templates(list: &serde_json::Value) {
    let s = |v: &serde_json::Value| v.as_str().unwrap_or("?").to_string();
    let words = |v: &serde_json::Value| {
        v.as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default()
    };
    println!("devid new <template> <name>, with:");
    for t in list.as_array().into_iter().flatten() {
        let mut extra = Vec::new();
        if !words(&t["kits"]).is_empty() {
            extra.push(format!("--kit {}", words(&t["kits"])));
        }
        if !words(&t["dbs"]).is_empty() {
            extra.push(format!("--db {}", words(&t["dbs"])));
        }
        if !words(&t["pms"]).is_empty() {
            extra.push(format!("--pm {}", words(&t["pms"])));
        }
        println!("  {:<12} {:<14} {}", s(&t["template"]), s(&t["label"]), extra.join(" · "));
        for limit in t["limits"].as_array().into_iter().flatten() {
            println!("  {:<12} {:<14} ! {}", "", "", s(limit));
        }
        for (db, why) in t["no_dbs"].as_object().into_iter().flatten() {
            println!("  {:<12} {:<14} ! --db {db} {}", "", "", s(why));
        }
    }
    let from = if cfg!(windows) { "from your PATH" } else { "nvm's default" };
    println!("The Node.js templates use your own Node.js ({from}), or Devid's (`devid node`).");
}

struct NewArgs {
    template: String,
    name: String,
    path: Option<PathBuf>,
    php: Option<String>,
    db: Option<String>,
    kit: Option<String>,
    multisite: Option<String>,
    pm: Option<String>,
    valkey: bool,
    open: bool,
    yes: bool,
}

/// `devid new <template> <name>`: with no parked folder and no --path, offer to park ~/Sites; then
/// send `NewProject` and print each step as `NewProjectProgress` reaches it.
fn new_project(paths: &Paths, a: NewArgs) -> Result<(), String> {
    use std::io::IsTerminal;
    let path = match a.path {
        // The folder does not exist yet: resolve its parent, so /tmp/x matches a parked /private/tmp.
        Some(p) => {
            let p = std::path::absolute(&p).map_err(|e| e.to_string())?;
            let parent = p.parent().map(|d| devid_daemon::paths::canonical(d).unwrap_or_else(|_| d.to_path_buf()));
            Some(match (parent, p.file_name()) {
                (Some(parent), Some(file)) => parent.join(file).display().to_string(),
                _ => p.display().to_string(),
            })
        }
        None => None,
    };
    if path.is_none() {
        let sites = request(paths, &Request::Sites)?;
        if sites["parked"].as_array().is_none_or(|p| p.is_empty()) && std::io::stdin().is_terminal() {
            let folder = devid_daemon::paths::user_home().join("Sites");
            print!("No parked folder yet. Create {} and park it, so new projects go there? [Y/n] ", folder.display());
            let _ = std::io::stdout().flush();
            let mut answer = String::new();
            std::io::stdin().read_line(&mut answer).map_err(|e| e.to_string())?;
            if !matches!(answer.trim(), "" | "y" | "Y" | "yes") {
                return Err("no folder for the project; pass --path, or park one with `devid park <folder>`".into());
            }
            std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
            let folder = devid_daemon::paths::canonical(&folder).unwrap_or(folder).display().to_string();
            request(paths, &Request::Park { path: folder.clone() })?;
            println!("parked {folder}");
        }
    }
    let name = a.name.clone();
    let req = Request::NewProject {
        template: a.template,
        name: a.name,
        path,
        php: a.php,
        db: a.db,
        kit: a.kit,
        multisite: a.multisite,
        pm: a.pm,
        valkey: a.valkey,
    };
    // D-072: without a Node.js that fits, or without the package manager, the job stops before it
    // makes anything. Each is offered once.
    let mut offers = 2;
    let v = loop {
        match new_with_progress(paths, req.clone(), |label| println!("  → {label}")) {
            Ok(v) => break v,
            Err(e) if offers == 0 || !nodes::offer_for_project(paths, &name, a.yes)? => return Err(e),
            Err(_) => offers -= 1,
        }
    };
    let s = |v: &serde_json::Value| v.as_str().unwrap_or("?").to_string();
    println!("\n{} is ready: {}", s(&v["name"]), s(&v["url"]));
    println!("  folder   {}", s(&v["path"]));
    if v["php"].is_string() {
        println!("  PHP      {}", s(&v["php"]));
    }
    if let Some(port) = v["port"].as_u64() {
        println!("  dev      port {port}, started by the site's first visit (`devid cmd` in the folder)");
    }
    if v["account"].is_object() {
        let acc = &v["account"];
        println!(
            "  database {} account {} with its database; password {} (in the project's settings)",
            s(&acc["label"]),
            s(&acc["name"]),
            s(&acc["password"])
        );
    }
    if let Some(port) = v["valkey"].as_u64() {
        println!("  Valkey   cache, queue and sessions, on port {port}; its names there start with {}:", s(&v["name"]));
    }
    if v["admin"].is_object() {
        println!(
            "  sign in  {} / {}  (shown once: Devid does not keep it)",
            s(&v["admin"]["user"]),
            s(&v["admin"]["password"])
        );
    }
    for c in v["commands"].as_array().into_iter().flatten() {
        println!("  command  {}: {}", s(&c["name"]), s(&c["run"]));
    }
    for note in v["notes"].as_array().into_iter().flatten() {
        println!("  note     {}", s(note));
    }
    println!("  log      {}", s(&v["log"]));
    if a.open {
        std::process::Command::new(devid_daemon::platform::OPEN_COMMAND)
            .arg(s(&v["url"]))
            .status()
            .map_err(|e| format!("opening the browser: {e}"))?;
    }
    Ok(())
}

/// Send `NewProject` from another thread and call `on_step` with each step's label once, as the job
/// reaches it (`NewProjectProgress`), until the daemon replies. Shared by the CLI and the TUI.
pub fn new_with_progress(
    paths: &Paths,
    req: Request,
    mut on_step: impl FnMut(&str),
) -> Result<serde_json::Value, String> {
    let worker = {
        let paths = paths.clone();
        std::thread::spawn(move || request(&paths, &req))
    };
    let mut shown = 0;
    let mut report = |progress: &serde_json::Value| {
        for step in progress["steps"].as_array().map(Vec::as_slice).unwrap_or_default().iter().skip(shown) {
            if step["state"] == "pending" {
                break;
            }
            on_step(step["label"].as_str().unwrap_or("?"));
            shown += 1;
        }
    };
    // Only this run's job: the last one's steps stay in the daemon until a new job starts.
    let mut started = false;
    while !worker.is_finished() {
        std::thread::sleep(std::time::Duration::from_millis(300));
        if let Ok(v) = request(paths, &Request::NewProjectProgress)
            && v["progress"].is_object()
            && (started || v["progress"]["done"] == false)
        {
            started = true;
            report(&v["progress"]);
        }
    }
    let reply = worker.join().map_err(|_| "the request thread panicked".to_string())?;
    if started && let Ok(v) = request(paths, &Request::NewProjectProgress) {
        report(&v["progress"]);
    }
    reply
}

/// One line for a running `PhpExtInstall` (`PhpExtProgress`), e.g. "installing 2/3 imagick… 52%".
pub fn ext_progress_text(p: &serde_json::Value) -> String {
    let s = |v: &serde_json::Value| v.as_str().unwrap_or("?").to_string();
    let (i, n, pct) = (&p["index"], &p["total"], &p["percent"]);
    match p["phase"].as_str() {
        Some("downloading") => format!("installing {i}/{n} {}… {pct}%", s(&p["name"])),
        Some("checking") => format!("checking {i}/{n} {}… {pct}%", s(&p["name"])),
        Some("restarting") => format!("restarting {FPM} {}… {pct}%", s(&p["version"])),
        _ => format!("starting… {pct}%"),
    }
}

/// Summary of a `PhpExtInstall` reply; true when any extension failed.
pub fn ext_install_summary(reply: &serde_json::Value) -> (String, bool) {
    let results = reply["results"].as_array().map(Vec::as_slice).unwrap_or_default();
    let name = |r: &serde_json::Value| r["name"].as_str().unwrap_or("?").to_string();
    let ok: Vec<String> = results
        .iter()
        .filter(|r| r["ok"] == true)
        .map(|r| format!("{} {}", name(r), r["installed"].as_str().unwrap_or("")))
        .collect();
    let failed: Vec<String> = results
        .iter()
        .filter(|r| r["ok"] != true)
        .map(|r| format!("{} ({})", name(r), r["error"].as_str().unwrap_or("?").lines().next().unwrap_or("?")))
        .collect();
    let mut parts = Vec::new();
    if !ok.is_empty() {
        parts.push(format!("installed {}", ok.join(", ")));
    }
    if reply["restarted"] == true {
        parts.push(format!("{FPM} {} restarted", reply["version"].as_str().unwrap_or("?")));
    }
    if !failed.is_empty() {
        parts.push(format!("failed: {}", failed.join(", ")));
    }
    (parts.join(" · "), !failed.is_empty())
}

/// Send `PhpExtInstall` from another thread and report its progress every 200 ms until it replies.
pub fn ext_install_with_progress(
    paths: &Paths,
    version: &str,
    names: &[String],
    mut on_progress: impl FnMut(&str),
) -> Result<serde_json::Value, String> {
    let req = Request::PhpExtInstall { version: version.to_string(), names: names.to_vec() };
    let worker = {
        let paths = paths.clone();
        std::thread::spawn(move || request(&paths, &req))
    };
    while !worker.is_finished() {
        if let Ok(v) = request(paths, &Request::PhpExtProgress)
            && v["progress"].is_object()
        {
            on_progress(&ext_progress_text(&v["progress"]));
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    worker.join().map_err(|_| "the install thread panicked".to_string())?
}

/// `devid php ext …`: xdebug/pcov on/off, or the catalog commands (Phase 6).
fn php_ext(
    paths: &Paths,
    send: &dyn Fn(Request) -> Result<serde_json::Value, String>,
    args: &[String],
) -> Result<(), String> {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let s = |v: &serde_json::Value| v.as_str().unwrap_or("?").to_string();
    match a.as_slice() {
        ["available", version] => send(Request::PhpExtCatalog { version: version.to_string() }).map(|v| {
            println!("catalog for PHP {version} (release {}):", s(&v["release"]));
            let list = v["extensions"].as_array().map(Vec::as_slice).unwrap_or_default();
            if list.is_empty() {
                println!("  nothing for PHP {version} in this release");
            }
            for e in list {
                let mark = e["installed"].as_str().map_or(String::new(), |i| format!("installed {i}"));
                println!("  {:<10} {:<9} {:<12} {mark}", s(&e["name"]), s(&e["version"]), s(&e["license"]));
            }
        }),
        ["install", version, names @ ..] if !names.is_empty() => {
            use std::io::IsTerminal;
            let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
            println!("downloading {} for PHP {version} from Devid's releases (sha256-checked)…", names.join(", "));
            let tty = std::io::stdout().is_terminal();
            let reply = ext_install_with_progress(paths, version, &names, |line| {
                if tty {
                    print!("\r\x1b[K{line}");
                    let _ = std::io::stdout().flush();
                }
            });
            if tty {
                print!("\r\x1b[K");
            }
            let reply = reply?;
            let (summary, failed) = ext_install_summary(&reply);
            println!("{summary}");
            for r in reply["results"].as_array().into_iter().flatten().filter(|r| r["ok"] != true) {
                eprintln!("{}: {}", s(&r["name"]), s(&r["error"]));
            }
            if failed { Err("not every extension was installed".into()) } else { Ok(()) }
        }
        ["remove", version, name] => {
            send(Request::PhpExtRemove { version: version.to_string(), name: name.to_string() })
                .map(|_| println!("{name} removed from PHP {version} ({FPM} restarted)"))
        }
        ["list", version] => send(Request::PhpExtList { version: version.to_string() }).map(|v| {
            let names = |l: &serde_json::Value| -> Vec<String> {
                l.as_array().map(Vec::as_slice).unwrap_or_default().iter().map(s).collect()
            };
            println!("PHP {version}");
            println!("  bundled: {}", names(&v["bundled"]).join(", "));
            let shipped: Vec<String> = v["shipped"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, on)| format!("{k} {}", if on == true { "on" } else { "off" }))
                .collect();
            println!("  shipped: {}", shipped.join(", "));
            let catalog: Vec<String> = v["catalog"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
                .iter()
                .map(|e| format!("{} {}", s(&e["name"]), s(&e["version"])))
                .collect();
            if catalog.is_empty() {
                println!("  catalog: none (see `devid php ext available {version}`)");
            } else {
                println!("  catalog: {}", catalog.join(", "));
            }
        }),
        [version, ext, state @ ("on" | "off")] => {
            send(Request::PhpExt { version: version.to_string(), ext: ext.to_string(), enabled: *state == "on" })
                .map(|_| println!("{ext} {state} for PHP {version} ({FPM} restarted)"))
        }
        _ => Err("usage: devid php ext <ver> xdebug|pcov on|off, or devid php ext available|list <ver>, \
                  or devid php ext install <ver> <name>..., or devid php ext remove <ver> <name>"
            .into()),
    }
}

fn print_php(list: &serde_json::Value) {
    let versions = list.as_array().map(Vec::as_slice).unwrap_or_default();
    if versions.is_empty() {
        println!("  no PHP installed; run `devid php install <version>`");
    }
    for p in versions {
        let pid = p["pid"].as_u64().map(|pid| format!(" (pid {pid})")).unwrap_or_default();
        let default = if p["default"] == true { "  default" } else { "" };
        println!(
            "  PHP {}  {}{pid}{default}",
            p["version"].as_str().unwrap_or("?"),
            p["status"].as_str().unwrap_or("?")
        );
    }
}

/// The helper plan from config.toml, so it works even when the daemon is not running.
fn helper_plan(paths: &Paths) -> Result<devid_daemon::helper::Plan, String> {
    let config = devid_daemon::config::Config::load_or_create(&paths.config()).map_err(|e| e.to_string())?;
    Ok(devid_daemon::helper::Plan {
        tld: config.tld,
        dns_port: config.dns_port,
        http_port: config.http_port,
        https_port: config.https_port,
        ca_cert: devid_daemon::ca::ca_cert(paths),
    })
}

fn helper(action: HelperAction, paths: &Paths) -> Result<(), String> {
    use devid_daemon::helper::{self as h, Plan};
    match action {
        HelperAction::Status => {
            for (name, ok) in h::status(&helper_plan(paths)?) {
                println!("{} {name}", if ok { "ok     " } else { "missing" });
            }
            Ok(())
        }
        HelperAction::Install { dry_run } | HelperAction::Uninstall { dry_run } => {
            let install = matches!(action, HelperAction::Install { .. });
            let plan = helper_plan(paths)?;
            // A dry run shows the plan before the daemon has made the CA; 0.19 refused it there
            // (Phase 13 A1).
            if install && !dry_run {
                if !plan.ca_cert.is_file() {
                    return Err("no Devid CA yet; start the daemon once (`devid daemon run`) to create it".into());
                }
                devid_daemon::platform::prerequisites()?;
            }
            let actions = if install { h::install_actions(&plan) } else { h::uninstall_actions(&plan) };
            println!("devid helper will (as {}):", devid_daemon::platform::ADMIN);
            for a in &actions {
                println!("  - {}", a.describe());
            }
            if dry_run {
                println!("dry run: nothing changed");
                return Ok(());
            }
            let mut args: Vec<std::ffi::OsString> = ["helper", "apply", if install { "install" } else { "uninstall" }]
                .into_iter()
                .map(Into::into)
                .collect();
            for (flag, value) in [
                ("--tld", plan.tld.clone()),
                ("--dns-port", plan.dns_port.to_string()),
                ("--http-port", plan.http_port.to_string()),
                ("--https-port", plan.https_port.to_string()),
            ] {
                args.extend([flag.into(), value.into()]);
            }
            args.extend(["--ca".into(), plan.ca_cert.clone().into_os_string()]);
            // D-068: the elevated process makes or removes this user's daemon task, and may be
            // another account, so it gets the user's SID.
            #[cfg(windows)]
            args.extend(["--task-user".into(), devid_daemon::sys::user_sid().map_err(|e| e.to_string())?.into()]);
            #[cfg(windows)]
            if install {
                return elevate_with_daemon(paths, args);
            }
            elevate(paths, args)
        }
        HelperAction::Apply { mode, tld, dns_port, http_port, https_port, ca, report, task_user } => {
            if !devid_daemon::sys::is_root() {
                return Err(format!(
                    "`helper apply` must run as {}; use `devid helper install`",
                    devid_daemon::platform::ADMIN
                ));
            }
            let mut out = devid_daemon::sys::report_to(report.as_deref()).map_err(|e| e.to_string())?;
            let plan = Plan { tld, dns_port, http_port, https_port, ca_cert: ca };
            let applied = h::validate(&plan).map_err(|e| e.to_string()).and_then(|()| {
                let actions = match mode.as_str() {
                    "install" => h::install_actions(&plan),
                    "uninstall" => h::uninstall_actions(&plan),
                    other => return Err(format!("unknown helper mode {other:?}")),
                };
                h::apply(&actions, |step| {
                    let _ = writeln!(out, "  {step}");
                })
                .map_err(|e| e.to_string())?;
                #[cfg(windows)]
                if let Some(sid) = &task_user {
                    let did = devid_daemon::platform::windows::elevated_task(mode == "install", sid)?;
                    let _ = writeln!(out, "  {did}");
                }
                #[cfg(not(windows))]
                let _ = &task_user;
                Ok(())
            });
            // Through a report, the error goes there too: this process has no console to show it.
            let _ = match &applied {
                Ok(()) => writeln!(out, "helper {mode} done"),
                Err(e) if report.is_some() => writeln!(out, "devid: {e}"),
                Err(_) => Ok(()),
            };
            applied
        }
    }
}

/// Runs `devid <args>` with the rights of the system setup: through sudo.
#[cfg(unix)]
fn elevate(_paths: &Paths, args: Vec<std::ffi::OsString>) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let status = std::process::Command::new("sudo")
        .arg(exe)
        .args(args)
        .status()
        .map_err(|e| format!("could not run sudo: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("helper failed ({status})")) }
}

/// Runs `devid <args>` with the rights of the system setup: as an administrator after UAC's
/// prompt (D-066), or at once in this console when this process already is one. The elevated
/// process reports through a pipe in the run folder, which it gets on its command line, as it gets
/// the plan: UAC starts it with the user's own environment, not this process's.
#[cfg(windows)]
fn elevate(paths: &Paths, mut args: Vec<std::ffi::OsString>) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if devid_daemon::sys::is_root() {
        let status = std::process::Command::new(exe).args(args).status().map_err(|e| e.to_string())?;
        return if status.success() { Ok(()) } else { Err(format!("helper failed ({status})")) };
    }
    std::fs::create_dir_all(paths.run_dir()).map_err(|e| e.to_string())?;
    let report = paths.run_dir().join("helper.sock");
    args.extend(["--report".into(), report.clone().into_os_string()]);
    println!("  (Windows asks whether Devid may make these changes)");
    let mut reported = false;
    let code = devid_daemon::sys::run_elevated(&exe, &args, &report, |line| {
        reported = true;
        println!("{line}")
    })
    .map_err(|e| format!("the system setup did not run: {e}"))?;
    match code {
        0 => Ok(()),
        // It ended before it said anything, so it could not reach this terminal, or Windows did
        // not let it start (Smart App Control, W1 on the VM).
        _ if !reported => Err(format!(
            "the system setup ended (exit code {code}) before it reported anything: Windows may have \
             blocked devid.exe (Smart App Control), or the step could not reach this terminal"
        )),
        _ => Err(format!("helper failed (exit code {code})")),
    }
}

/// `elevate` for the install step, which stops the daemon and starts it again from the boot task it
/// registers (D-068): the daemon runs after it as well, with the task or without it.
#[cfg(windows)]
fn elevate_with_daemon(paths: &Paths, args: Vec<std::ffi::OsString>) -> Result<(), String> {
    let ran = request(paths, &Request::Status).is_ok();
    let done = elevate(paths, args);
    if !ran && !(done.is_ok() && devid_daemon::sys::boot_task_possible()) {
        return done;
    }
    match devid_daemon::platform::windows::after_elevated_task(paths) {
        Ok(None) => done,
        Ok(Some(why)) => {
            println!("  !!  {why}");
            done
        }
        // The step's own error, when it has one, comes first.
        Err(e) => done.and(Err(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tilde() {
        let home = devid_daemon::paths::user_home().display().to_string();
        assert_eq!(expand_tilde("~"), home);
        assert_eq!(expand_tilde("~/a"), format!("{home}/a"));
        assert_eq!(expand_tilde("~other/a"), "~other/a");
        assert_eq!(expand_tilde("/abs"), "/abs");
    }

    /// `devid park ~/Projects` in a shell that leaves `~` to the program, as Windows' own do.
    #[test]
    fn windows_paths_may_start_with_a_tilde() {
        let folder = devid_daemon::paths::user_home().join("devid-no-such-folder");
        let typed = abs(Some("~/devid-no-such-folder".into())).unwrap();
        assert_eq!(typed == folder.display().to_string(), cfg!(windows), "{typed}");
    }
}
