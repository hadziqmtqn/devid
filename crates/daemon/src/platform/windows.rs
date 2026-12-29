//! Windows 11 x64 (D-066). W3a put the interface in place; W3's later steps fill it
//! (docs/roadmap/phase-17.md):
//! - W3b: the task that starts the daemon, since D-068 in session 0 at boot, with the preshutdown
//!   service that stops it cleanly at shutdown;
//! - W3c: on-demand's open-connection check;
//! - W3d: PATH in the registry; the elevated step, run after UAC's prompt: an NRPT rule that sends
//!   `.test` to Devid's DNS on 127.0.0.1:53, and the CA in the machine's Root store; the web server
//!   on 80 and 443 itself, and `devid doctor`'s checks of the rule and of whatever holds those ports;
//! - W5 and W6: the desktop app and Open in Terminal.

use super::Check;
use crate::{
    ca,
    config::Config,
    helper::{Action, Plan},
    install,
    paths::{self, Paths},
    ports,
    protocol::{self, Request},
};
use std::{
    ffi::{OsStr, OsString},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub const NAME: &str = "Windows";
/// Who makes the system setup's changes, and what asks for that: `sudo`, or on Windows UAC's prompt
/// (D-066).
pub const ADMIN: &str = "an administrator";
pub const ELEVATE_WITH: &str = "UAC";
/// What the system setup sets up, as setup and uninstall name it.
pub const SYSTEM_SETUP: &str = "system setup (.test DNS, CA trust)";
/// `explorer.exe <url>` opens it in the default browser, and exits with 1 when it did.
pub const OPEN_COMMAND: &str = "explorer";
pub const COPY_COMMANDS: &[&[&str]] = &[&["clip"]];
/// Where cloudflared's 64-bit and 32-bit MSI put it, for Share (D-037).
pub const CLOUDFLARED_DIRS: &[&str] = &[r"C:\Program Files\cloudflared", r"C:\Program Files (x86)\cloudflared"];
/// What runs PHP, as messages name it: Windows has no php-fpm (D-066). Nor has it a redirect: the web
/// server listens on ports 80 and 443 itself.
pub const FPM: &str = "php-cgi";
pub const REDIRECT: Option<&str> = None;
/// Where Devid finds the user's Node.js, as messages say it.
pub const NODE_FROM: &str = "node on your PATH";
/// Why a terminal runs another Node.js than Devid's, though Devid's is the default, and the fix.
pub const NODE_ORDER: &str =
    "Windows puts the system's Path before yours, so take the other Node.js's folder out of it";
/// What doctor's advice for `php` on PATH adds: where another PHP comes first, and what to do.
pub const OTHER_PHP: &str = "; Windows puts the system's Path before yours, so take another PHP's folder out of it";
/// Shown when the web server, set to ports 80 and 443, does not answer on them. There is no
/// redirect to lose: another program holds the port, and `devid doctor` names it (`os_checks`).
pub const REDIRECT_FIX: &str = "another program holds port 80 or 443; `devid doctor` names it";
pub const SERVICE: &str = "background task";
/// When the task starts the daemon, as setup says it (D-068).
pub const SERVICE_STARTS: &str = "now, and at every boot or login";

/// D-068: the Windows service that stops the daemons cleanly when the PC shuts down
/// (`sys::win32::preshutdown`), installed by the elevated step.
pub const SHUTDOWN_SERVICE: &str = "DevidShutdown";

/// How long Windows waits for that service at shutdown, in milliseconds (its `PreshutdownTimeout`).
/// MySQL and PostgreSQL stopped in well under a second on the VPS; this is room for a busy one.
pub const PRESHUTDOWN_TIMEOUT_MS: u32 = 60_000;
/// "Open Devid at login" (D-031): the app starts as its icon in the notification area.
pub const APP_AT_LOGIN: bool = true;

/// This PC's devid binary in a devid release (install.ps1 and self-update, W4).
pub const DEVID_ASSET: &str = "devid-windows-x86_64.exe";

/// The arch key of Windows builds in both manifests (W2).
pub fn arch_key() -> &'static str {
    "windows-x86_64"
}

/// The comment on Devid's NRPT rule, by which setup replaces it and uninstall removes it.
pub const NRPT_COMMENT: &str = "Devid";

/// Windows PowerShell, which every Windows 11 has, for the NRPT cmdlets.
fn powershell() -> PathBuf {
    system32(r"WindowsPowerShell\v1.0\powershell.exe")
}

/// A step that runs `script` in Windows PowerShell and fails at the script's first error.
fn powershell_step(script: &str) -> Action {
    let args = ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command"];
    Action::Run {
        program: powershell().display().to_string(),
        args: args
            .iter()
            .map(|a| a.to_string())
            .chain([format!("$ErrorActionPreference = 'Stop'; {script}")])
            .collect(),
        ok_to_fail: false,
    }
}

/// Removes every NRPT rule with Devid's comment.
fn remove_nrpt_rules() -> String {
    format!(
        "Get-DnsClientNrptRule | Where-Object Comment -eq '{NRPT_COMMENT}' | \
         ForEach-Object {{ Remove-DnsClientNrptRule -Name $_.Name -Force }}"
    )
}

/// Replaces Devid's NRPT rule with one that sends `.<tld>` and every name under it, and nothing
/// else, to Devid's DNS on 127.0.0.1 (a rule takes no port, so the DNS listens on 53), then empties
/// the DNS cache, which may hold a failed lookup. The TLD is a valid site name (`helper::validate`),
/// so it needs no quoting beyond the script's own.
pub fn nrpt_install_script(tld: &str) -> String {
    format!(
        "{}; Add-DnsClientNrptRule -Namespace '.{tld}' -NameServers '127.0.0.1' -Comment '{NRPT_COMMENT}'; \
         Clear-DnsClientCache",
        remove_nrpt_rules()
    )
}

/// Removes the Devid CA from the machine's Root store, by its name (`ca::CA_NAME`): an earlier one
/// before setup adds the current one, or the current one at uninstall.
fn remove_ca_script() -> String {
    format!(
        "Get-ChildItem Cert:\\LocalMachine\\Root | Where-Object {{ $_.Subject -like '*CN={}*' }} | Remove-Item",
        ca::CA_NAME
    )
}

/// A string for a PowerShell script, in single quotes, which leave everything but a quote as it is.
fn ps_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// Windows' `sc.exe`, which configures services.
fn sc(args: &[&str], ok_to_fail: bool) -> Action {
    Action::Run {
        program: system32("sc.exe").display().to_string(),
        args: args.iter().map(|a| a.to_string()).collect(),
        ok_to_fail,
    }
}

/// Where the preshutdown service's copy of devid lives: under Program Files, which only
/// administrators can change, since the service runs it at every boot.
fn shutdown_service_dir() -> PathBuf {
    let root = std::env::var_os("ProgramFiles").filter(|r| !r.is_empty()).unwrap_or_else(|| r"C:\Program Files".into());
    PathBuf::from(root).join("Devid")
}

/// The service if it is installed, else nothing. Not `Get-Service -Name`, whose error for a
/// missing service, even silenced, makes Windows PowerShell exit with 1 (the VPS, 2026-12-19).
fn find_shutdown_service() -> String {
    format!("Get-Service | Where-Object Name -eq '{SHUTDOWN_SERVICE}'")
}

/// Stops the service if it runs, so its program can be replaced or removed.
fn stop_shutdown_service() -> String {
    format!(
        "$s = {}; if ($s -and $s.Status -ne 'Stopped') {{ Stop-Service -Name {SHUTDOWN_SERVICE} -Force }}",
        find_shutdown_service()
    )
}

/// The service's access list: Windows' default for a new service, which lets only interactive and
/// service logons read its state, and the same read rights for any signed-in user, so `devid
/// doctor` over SSH sees it too (the VPS, 2026-12-19). Starting, stopping and changing it stay with
/// administrators and SYSTEM.
const SHUTDOWN_SERVICE_SDDL: &str = "D:(A;;CCLCSWRPWPDTLOCRRC;;;SY)(A;;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;BA)\
     (A;;CCLCSWLOCRRC;;;IU)(A;;CCLCSWLOCRRC;;;SU)(A;;CCLCSWLOCRRC;;;AU)";

/// D-068: the preshutdown service. A copy of this devid under Program Files runs as LocalService,
/// with no privilege but the one every process has, starts at boot, and has a minute at shutdown.
/// An `installed` one is only configured again: `sc create` would fail, and setup's output would show
/// "CreateService FAILED 1073".
fn shutdown_service_actions(installed: bool) -> Vec<Action> {
    let exe = shutdown_service_dir().join("devid-shutdown.exe");
    let current = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("devid.exe"));
    let bin = format!("\"{}\" daemon shutdown-service", exe.display());
    let config = |verb: &'static str| -> Vec<&str> {
        vec![verb, SHUTDOWN_SERVICE, "binPath=", &bin, "start=", "auto", "obj=", r"NT AUTHORITY\LocalService"]
    };
    let key = format!(r"HKLM:\SYSTEM\CurrentControlSet\Services\{SHUTDOWN_SERVICE}");
    let mut actions = vec![powershell_step(&stop_shutdown_service()), Action::Copy { from: current, to: exe.clone() }];
    if !installed {
        let mut create = config("create");
        create.extend(["DisplayName=", "Devid shutdown"]);
        actions.push(sc(&create, true));
    }
    actions.extend([
        sc(&config("config"), false),
        sc(
            &[
                "description",
                SHUTDOWN_SERVICE,
                "Stops Devid's databases cleanly when Windows shuts down. `devid uninstall` removes it.",
            ],
            true,
        ),
        sc(&["privs", SHUTDOWN_SERVICE, "SeChangeNotifyPrivilege"], false),
        sc(&["sdset", SHUTDOWN_SERVICE, SHUTDOWN_SERVICE_SDDL], false),
        powershell_step(&format!(
            "Set-ItemProperty -LiteralPath {} -Name PreshutdownTimeout -Value {PRESHUTDOWN_TIMEOUT_MS} -Type DWord; \
             Start-Service -Name {SHUTDOWN_SERVICE}",
            ps_quote(&key)
        )),
    ]);
    actions
}

/// The service and its folder go. The program may hold its file a moment after the stop.
fn remove_shutdown_service() -> Action {
    let dir = ps_quote(&shutdown_service_dir().display().to_string());
    powershell_step(&format!(
        "{}; if ({}) {{ \
         & {} delete {SHUTDOWN_SERVICE} | Out-Null }}; \
         for ($i = 0; $i -lt 20 -and (Test-Path -LiteralPath {dir}); $i++) {{ \
         Remove-Item -LiteralPath {dir} -Recurse -Force -ErrorAction SilentlyContinue; \
         if (Test-Path -LiteralPath {dir}) {{ Start-Sleep -Milliseconds 250 }} }}",
        stop_shutdown_service(),
        find_shutdown_service(),
        ps_quote(&system32("sc.exe").display().to_string())
    ))
}

/// The elevated step (D-066): the CA in the machine's Root store, which Chrome, Edge, Firefox and
/// curl.exe trust, and the NRPT rule for `.<tld>`; since D-068 also the preshutdown service.
/// Nothing else needs an administrator: the web server and the DNS listen on 80, 443 and 53 as
/// the user.
pub fn install_actions(plan: &Plan) -> Vec<Action> {
    let mut actions = vec![
        powershell_step(&remove_ca_script()),
        Action::Run {
            program: system32("certutil.exe").display().to_string(),
            args: vec!["-addstore".into(), "Root".into(), plan.ca_cert.display().to_string()],
            ok_to_fail: false,
        },
        powershell_step(&nrpt_install_script(&plan.tld)),
    ];
    actions.extend(shutdown_service_actions(shutdown_service().is_some()));
    actions
}

/// What `install_actions` did, undone: Devid's NRPT rule, its CA and the preshutdown service go.
pub fn uninstall_actions(_plan: &Plan) -> Vec<Action> {
    vec![
        powershell_step(&format!("{}; Clear-DnsClientCache", remove_nrpt_rules())),
        powershell_step(&remove_ca_script()),
        remove_shutdown_service(),
    ]
}

/// Whether the elevated step's parts are in place: Devid's NRPT rule among the machine's local
/// rules, and the CA in the machine's Root store. Both are read from where Windows keeps them,
/// which needs no administrator.
pub fn system_status(plan: &Plan) -> Vec<(&'static str, bool)> {
    let rule = nrpt_rules()
        .is_ok_and(|(local, _)| local.iter().any(|(names, servers)| sends_to_devid(names, servers, &plan.tld)));
    let trusted = ca_der(&plan.ca_cert).is_some_and(|der| crate::sys::in_machine_root(&der).unwrap_or(false));
    let mut status =
        vec![("NRPT rule", rule), ("CA trusted", trusted), ("shutdown service", shutdown_service() == Some(true))];
    // A standard account cannot have the boot task (`Start`), so only an administrator's setup is
    // missing it.
    if crate::sys::boot_task_possible() {
        status.push(("background task at boot", boot_task_on()));
    }
    status
}

/// Whether the preshutdown service is installed, and then whether it runs (D-068).
#[cfg(windows)]
fn shutdown_service() -> Option<bool> {
    crate::sys::shutdown_service_running()
}

#[cfg(not(windows))]
fn shutdown_service() -> Option<bool> {
    None
}

/// The CA certificate at `path` in DER, as the Root store keeps it.
fn ca_der(path: &Path) -> Option<Vec<u8>> {
    pem::parse(fs::read(path).ok()?).ok().map(|p| p.into_contents())
}

/// An NRPT rule as namespaces and DNS servers.
type Rule = (Vec<String>, Vec<String>);

/// The machine's local NRPT rules and those of a domain's Group Policy.
#[cfg(windows)]
fn nrpt_rules() -> io::Result<(Vec<Rule>, Vec<Rule>)> {
    let pairs = |rules: Vec<crate::sys::NrptRule>| -> Vec<Rule> {
        rules.into_iter().map(|r| (r.namespaces, r.servers)).collect()
    };
    let (local, policy) = crate::sys::nrpt_rules()?;
    Ok((pairs(local), pairs(policy)))
}

/// The registry's NRPT rules exist only on Windows; this copy keeps the module building elsewhere.
#[cfg(not(windows))]
fn nrpt_rules() -> io::Result<(Vec<Rule>, Vec<Rule>)> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Whether a rule sends `.<tld>` to Devid's DNS. Namespaces ignore case, as DNS names do.
fn sends_to_devid(namespaces: &[String], servers: &[String], tld: &str) -> bool {
    let ours = format!(".{tld}");
    namespaces.iter().any(|n| n.eq_ignore_ascii_case(&ours)) && servers.iter().any(|s| s == "127.0.0.1")
}

/// The doctor's NRPT check: the rules in effect send `.<tld>` to Devid's DNS. A domain's Group
/// Policy rules, once there are any, replace the machine's local ones, Devid's included.
fn nrpt_check(local: &[Rule], policy: &[Rule], tld: &str) -> Check {
    let effective = if policy.is_empty() { local } else { policy };
    let ok = effective.iter().any(|(names, servers)| sends_to_devid(names, servers, tld));
    let from = if policy.is_empty() { "" } else { ", from your domain's Group Policy" };
    let fix = if !policy.is_empty() && local.iter().any(|(names, servers)| sends_to_devid(names, servers, tld)) {
        format!(
            "your domain's Group Policy sets NRPT rules, which replace Devid's; ask its administrator for a rule that \
             sends .{tld} to 127.0.0.1"
        )
    } else {
        "run `devid helper install`".to_string()
    };
    (ok, format!("Windows sends .{tld} lookups to Devid's DNS (the NRPT rules in effect{from})"), fix)
}

/// Whether a process that holds one of Devid's ports is Devid's own: a program in its home (the
/// installed devid, nginx, Caddy), or this very program, as in a test home.
fn devid_process(paths: &Paths, program: Option<&Path>) -> bool {
    let Some(program) = program else { return false };
    let lower = |p: &Path| p.to_string_lossy().to_lowercase();
    let current = std::env::current_exe().ok();
    lower(program).starts_with(&lower(&paths.home)) || current.is_some_and(|c| lower(&c) == lower(program))
}

/// Each of the web server's and the DNS's ports with the processes of other programs that hold it,
/// as `describe` names them: whatever keeps Devid from it.
fn ports_taken(
    paths: &Paths,
    config: &Config,
    holders: impl Fn(u16, bool) -> Vec<(u32, Option<PathBuf>)>,
) -> Vec<(u16, &'static str, Vec<String>)> {
    [(config.http_port, false, "HTTP"), (config.https_port, false, "HTTPS"), (config.dns_port, true, "DNS")]
        .into_iter()
        .map(|(port, udp, what)| {
            let others = holders(port, udp)
                .into_iter()
                .filter(|(_, program)| !devid_process(paths, program.as_deref()))
                .map(|(pid, program)| ports::describe(pid, program.as_deref()))
                .collect();
            (port, what, others)
        })
        .collect()
}

/// Who holds a port, from the TCP and UDP tables.
#[cfg(windows)]
fn holders(port: u16, udp: bool) -> Vec<(u32, Option<PathBuf>)> {
    crate::sys::port_holders(port, udp)
}

#[cfg(not(windows))]
fn holders(_port: u16, _udp: bool) -> Vec<(u32, Option<PathBuf>)> {
    Vec::new()
}

/// What `free_web_ports` does: a web port of 80 or 443 that another program holds moves to Devid's
/// port elsewhere, 8088 or 8443, so the web server can start (D-066). HTTP.sys holds 80 wherever
/// IIS or another of Windows' own services listens through it. Each move, with who holds the port.
fn ports_to_move(taken: &[(u16, &'static str, Vec<String>)]) -> Vec<(u16, u16, String)> {
    taken
        .iter()
        .filter(|(_, _, others)| !others.is_empty())
        .filter_map(|(port, _, others)| match port {
            80 => Some((80, 8088, others.join(", "))),
            443 => Some((443, 8443, others.join(", "))),
            _ => None,
        })
        .collect()
}

/// WebView2, which draws the app's page, comes with Windows 11.
pub fn app_missing() -> Option<String> {
    None
}

/// Before setup starts the daemon: moves the web server off port 80 or 443 while another program
/// holds it, so that Devid still serves, with HTTPS on 443 when only 80 is taken. What moved, for
/// setup to say.
pub fn free_web_ports(paths: &Paths) -> Option<String> {
    let mut config = Config::load_or_create(&paths.config()).ok()?;
    let moves = ports_to_move(&ports_taken(paths, &config, holders));
    if moves.is_empty() {
        return None;
    }
    let mut said = Vec::new();
    for (from, to, who) in moves {
        if from == 80 {
            config.http_port = to;
        } else {
            config.https_port = to;
        }
        said.push(format!("port {from} is held by {who}, so the web server listens on {to}"));
    }
    config.save(&paths.config()).ok()?;
    Some(format!(
        "{}; once it is free, set it back in {} and run `devid setup` again",
        said.join("; "),
        paths.config().display()
    ))
}

/// Whether ports 80 and 443 reach the web server. There is no redirect on Windows: the web server
/// listens on its configured ports itself (D-066), so they do exactly when those are 80 and 443.
/// Otherwise a site's address keeps its port.
pub fn redirect_installed(plan: &Plan) -> bool {
    plan.http_port == 80 && plan.https_port == 443
}

/// PowerShell's NRPT cmdlets and certutil come with every Windows 11.
pub fn prerequisites() -> Result<(), String> {
    Ok(())
}

/// Windows keeps the user's PATH in the registry (D-066), which Devid lists where it lists startup
/// files elsewhere (`install::REGISTRY_PATH`).
pub fn rc_files_for(_shell: &str, _home: &Path) -> Vec<PathBuf> {
    vec![PathBuf::from(crate::install::REGISTRY_PATH)]
}

/// The daemon's task's path in Task Scheduler, one per user: `\Devid-<SID>`. Task names are the
/// machine's, so with a single `\Devid` a second user's setup failed with "Access is denied" (W1 on
/// the VM, 2026-12-13). The SID, not the account name, since a name can change and may hold
/// characters a task name cannot. D-068 kept the name, so setup replaces the logon task.
fn task_name(sid: &str) -> OsString {
    OsString::from(format!(r"\Devid-{sid}"))
}

/// This user's task.
fn task() -> io::Result<OsString> {
    crate::sys::user_sid().map(|sid| task_name(&sid))
}

/// The task's path, which setup names.
pub fn service_path() -> PathBuf {
    PathBuf::from(task().unwrap_or_else(|_| task_name("<your SID>")))
}

/// When the daemon's task starts it (D-068).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// At boot, with an S4U logon: the user's identity without a password, in session 0. It runs
    /// whether or not the user is signed in, a sign-out leaves it alone, no console program it
    /// starts can open a window on the user's desktop, and the preshutdown service stops it cleanly
    /// when the PC shuts down. Task Scheduler registers an S4U task only for the user's own
    /// elevated token (the VPS checks, 2026-12-19): an administrator's setup does it in its UAC
    /// step.
    Boot,
    /// At login, in the user's session, as before D-068: what a standard account gets, whose UAC
    /// prompt elevates another account, and an administrator's setup until its UAC step.
    Login,
}

/// The daemon's task (D-068) in Task Scheduler's XML: `devid daemon launch` as the user, in the
/// background, at boot or at login (`Start`), which starts the daemon outside Task Scheduler's job
/// (`launch`). Task Scheduler's defaults would end
/// it after 72 hours, keep it from starting on battery and end it when the PC goes on battery, and
/// run it at priority 7: CPU below normal, with low I/O and memory priority, which would slow every
/// page while the PC is busy, as launchd's `ProcessType` Background did (macos.rs). Priority 4 is
/// what a program started from Explorer gets.
///
/// Task Scheduler's RestartOnFailure covers a start that failed, not a daemon that ended: on the
/// owner's VM (2026-12-13) a killed daemon stayed down. So a second trigger fires every five minutes,
/// whose launch does nothing while a daemon answers, and a crashed daemon is back within five minutes, as
/// launchd's KeepAlive and systemd's Restart=on-failure bring it back on macOS and Linux. It is a
/// time trigger from a fixed day in the past, which also starts the daemon within five minutes of
/// `devid setup` should its own start fail. `devid daemon stop` turns the task off (`keep_stopped`),
/// since the trigger cannot tell a clean stop from a crash.
pub fn task_xml(sid: &str, bin: &Path, start: Start) -> String {
    let (sid, bin) = (xml(sid), xml(&bin.display().to_string()));
    let (trigger, logon) = match start {
        Start::Boot => ("<BootTrigger>\n      <Enabled>true</Enabled>\n    </BootTrigger>".to_string(), "S4U"),
        Start::Login => (
            format!("<LogonTrigger>\n      <Enabled>true</Enabled>\n      <UserId>{sid}</UserId>\n    </LogonTrigger>"),
            "InteractiveToken",
        ),
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Devid's daemon: local sites, PHP, the web server and the databases, in the background. `devid setup` made this task, and `devid uninstall` removes it.</Description>
  </RegistrationInfo>
  <Triggers>
    {trigger}
    <TimeTrigger>
      <StartBoundary>2026-01-01T00:00:00Z</StartBoundary>
      <Enabled>true</Enabled>
      <Repetition>
        <Interval>PT5M</Interval>
        <StopAtDurationEnd>false</StopAtDurationEnd>
      </Repetition>
    </TimeTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{sid}</UserId>
      <LogonType>{logon}</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <WakeToRun>false</WakeToRun>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
    <RestartOnFailure>
      <Interval>PT1M</Interval>
      <Count>3</Count>
    </RestartOnFailure>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>"{bin}"</Command>
      <Arguments>daemon launch</Arguments>
    </Exec>
  </Actions>
</Task>
"#
    )
}

/// `devid daemon launch`, the task's action (D-068): starts `devid daemon run` outside Task
/// Scheduler's job and returns, so the task's instance ends and Task Scheduler no longer holds the
/// daemon. At shutdown it ends whatever its job holds at once, before any service hears of it: the
/// databases died within 0.1 s on the VPS (2026-12-19), with or without AllowHardTerminate. Outside
/// the job, the daemon lives until the preshutdown service's signal stops it. When a daemon already
/// answers, as when the five-minute trigger fires, it does nothing. Should Windows refuse to let the
/// daemon leave the job, it runs here, as before, so this may not return: only the task calls it, and
/// setup, which has more to do, has `start_alone`.
pub fn launch(paths: &Paths) -> Result<(), String> {
    if protocol::request(paths, &Request::Status).is_ok() {
        return Ok(());
    }
    let log = paths.log_dir().join("daemon.log");
    fs::create_dir_all(paths.log_dir()).map_err(|e| e.to_string())?;
    let open = || fs::OpenOptions::new().create(true).append(true).open(&log);
    let (out, err) = (open().map_err(|e| e.to_string())?, open().map_err(|e| e.to_string())?);
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(exe);
    cmd.args(["daemon", "run"]).stdin(Stdio::null()).stdout(out).stderr(err);
    #[cfg(windows)]
    crate::sys::daemon_child(&mut cmd);
    match cmd.spawn() {
        Ok(mut child) => {
            let deadline = Instant::now() + Duration::from_secs(15);
            while Instant::now() < deadline && protocol::request(paths, &Request::Status).is_err() {
                if child.try_wait().ok().flatten().is_some() {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
            Ok(())
        }
        Err(e) => {
            // A login task's job lets nothing leave (the VPS, 2026-12-19), and its daemon ends with
            // the session anyway; the task's own output goes nowhere, so this goes to the log.
            if let Ok(mut log) = open() {
                let _ = writeln!(log, "devid: the daemon runs inside Task Scheduler's job ({e})");
            }
            crate::server::run(paths.clone()).map_err(|e| e.to_string())
        }
    }
}

/// Text for an XML element.
fn xml(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The XML as Task Scheduler reads a file: UTF-16, with its byte order mark.
fn utf16(text: &str) -> Vec<u8> {
    [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect()
}

/// A program in Windows' System32 folder, by its full path.
fn system32(name: &str) -> PathBuf {
    let root = std::env::var_os("SystemRoot").filter(|r| !r.is_empty()).unwrap_or_else(|| "C:\\Windows".into());
    PathBuf::from(root).join("System32").join(name)
}

/// Runs Windows' `schtasks` with `args`; what it said when it fails.
fn schtasks(args: &[&OsStr]) -> io::Result<()> {
    let out = Command::new(system32("schtasks.exe")).args(args).stdin(Stdio::null()).output()?;
    if out.status.success() {
        return Ok(());
    }
    let said =
        String::from_utf8_lossy(if out.stderr.is_empty() { &out.stdout } else { &out.stderr }).trim().to_string();
    let args: Vec<_> = args.iter().map(|a| a.to_string_lossy()).collect();
    Err(io::Error::other(format!("`schtasks {}` failed: {said}", args.join(" "))))
}

/// Registers the task and starts it, so the daemon runs now and at every boot or login, and waits
/// for the daemon to answer. Task Scheduler cannot set an environment variable, so the task runs
/// Devid's default home. When Task Scheduler does not start the daemon, this does, and the result
/// says why (`settle`).
///
/// An elevated setup registers the boot task itself. Without elevation Task Scheduler refuses an S4U
/// task, and it refuses to turn one back on or to replace it, so a boot task already there is
/// started as it is, or, after `devid daemon stop` turned it off, the daemon runs without it until
/// the UAC step (`elevated_task`) registers it again. Otherwise the task starts at login.
pub fn start_service(paths: &Paths) -> Result<Option<String>, String> {
    if !default_home(paths) {
        return Err(format!(
            "the background task runs Devid's default home only, since Task Scheduler cannot set DEVID_HOME; \
             start the daemon for {} with `devid daemon run`",
            paths.home.display()
        ));
    }
    let sid = crate::sys::user_sid().map_err(|e| e.to_string())?;
    let asked = if crate::sys::is_root() {
        register(paths, &sid, Start::Boot)
    } else {
        match task_state(&task_name(&sid)) {
            Some((Start::Boot, true)) => {
                stop_daemon(paths);
                schtasks(&[OsStr::new("/Run"), OsStr::new("/TN"), &task_name(&sid)])
            }
            Some((Start::Boot, false)) => {
                stop_daemon(paths);
                return start_alone(paths).map(|_| None).map_err(|e| format!("the daemon did not start: {e}"));
            }
            _ => register(paths, &sid, Start::Login),
        }
    };
    settle(asked, || super::daemon_answers(paths), || refusal(&task_name(&sid), &sid), || start_alone(paths))
}

/// After the UAC step (`elevated_task`), which started the daemon again from the boot task: it has
/// the same trouble with a task that does not run, and as an administrator it leaves starting the
/// daemon without the task to the process that asked for it.
pub fn after_elevated_task(paths: &Paths) -> Result<Option<String>, String> {
    if !default_home(paths) {
        return Ok(None);
    }
    let sid = crate::sys::user_sid().map_err(|e| e.to_string())?;
    settle(Ok(()), || super::daemon_answers(paths), || refusal(&task_name(&sid), &sid), || start_alone(paths))
}

/// The home the task runs.
fn default_home(paths: &Paths) -> bool {
    paths.home == paths::user_home().join(".devid")
}

/// The daemon must run after setup, with Task Scheduler or without it. `asked` is what schtasks said
/// to the request to run the task. That it took the request does not mean that the task runs: on the
/// VPS (2026-12-24) Windows locked the account one second before a self-update asked, and every site
/// was down until the lock ended, with nothing in daemon.log. So a daemon that does not answer in
/// time is started without the task, by `start`, which says whether the daemon that then answers is
/// its own, since the task's may only have been slow.
///
/// None when the task's daemon runs, else what the user should know. The task needs nothing more to
/// take over: its launcher does nothing while a daemon answers, and its next trigger after this one
/// has ended starts a new one.
fn settle(
    asked: io::Result<()>,
    answers: impl FnOnce() -> bool,
    refusal: impl FnOnce() -> String,
    start: impl FnOnce() -> Result<bool, String>,
) -> Result<Option<String>, String> {
    let (why, then) = match asked {
        Ok(()) if answers() => return Ok(None),
        Ok(()) => (refusal(), "the task takes over once this daemon ends, at the latest when the PC restarts"),
        Err(e) => (e.to_string(), "run `devid setup` again, so that it also starts by itself"),
    };
    match start() {
        Ok(false) => Ok(None),
        Ok(true) => Ok(Some(format!("{why}. The daemon now runs without the task; {then}"))),
        Err(e) => Err(format!("{why}. The daemon did not start without the task either: {e}")),
    }
}

/// Why `task` did not start the daemon, as far as Windows says: the error of its last start, and
/// whether the account `sid` is locked, since a start that Windows refuses a locked account leaves
/// that error as it was (CI's runner, 2026-12-24). schtasks reports neither when it is asked to run a
/// task, and says what it does in the PC's language, so PowerShell gets both, as a number and as True
/// or False.
fn refusal(task: &OsStr, sid: &str) -> String {
    let task = ps_quote(task.to_string_lossy().trim_start_matches('\\'));
    let account = ps_quote(&format!("LocalAccount = TRUE AND SID = '{sid}'"));
    let script = format!(
        "$s = New-Object -ComObject Schedule.Service; $s.Connect(); \
         $s.GetFolder('\\').GetTask({task}).LastTaskResult; \
         (Get-CimInstance Win32_UserAccount -Filter {account}).Lockout"
    );
    let out = Command::new(powershell())
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .stdin(Stdio::null())
        .output();
    refusal_from(&out.map(|out| decode(&out.stdout)).unwrap_or_default())
}

/// `refusal` from what its script printed, a line each. The result is an HRESULT, which PowerShell
/// prints as a signed number.
fn refusal_from(said: &str) -> String {
    /// SCHED_S_TASK_HAS_NOT_RUN.
    const HAS_NOT_RUN: u32 = 0x0004_1303;
    if said.lines().any(|line| line.trim() == "True") {
        return "Windows has locked this account after too many wrong passwords, and Task Scheduler starts \
                nothing for it until the lock ends"
            .into();
    }
    match said.lines().find_map(|line| line.trim().parse::<i64>().ok()).map(|code| code as u32) {
        // It ran and its daemon does not answer, or this is what an earlier run left.
        Some(0) => "the background task did not start the daemon, though Task Scheduler reports no error".into(),
        Some(HAS_NOT_RUN) => "Task Scheduler did not run the background task".into(),
        // A Win32 error, such as an account without the right to log on as a batch job.
        Some(code) if code >> 16 == 0x8007 => format!(
            "Task Scheduler could not run the background task: {}",
            io::Error::from_raw_os_error((code & 0xFFFF) as i32)
        ),
        Some(code) => format!("the background task did not start the daemon: its last result is {code:#x}"),
        None => "the background task did not start the daemon, and Windows does not say why".into(),
    }
}

/// Starts the daemon without the task, outside this process's job (`sys::start_alone`), and waits for
/// a daemon to answer: whether it is this one. Unlike `launch` it never runs the daemon in this
/// process: where the job lets nothing leave it, that is an error.
#[cfg(windows)]
fn start_alone(paths: &Paths) -> Result<bool, String> {
    let log = paths.log_dir().join("daemon.log");
    let args = ["daemon", "run"].map(OsString::from);
    let daemon = crate::sys::start_alone(&install::installed_bin(paths), &args).map_err(|e| match e.kind() {
        io::ErrorKind::PermissionDenied => {
            format!("{e}; if this terminal lets no program outlive it, run `devid setup` in another one")
        }
        _ => e.to_string(),
    })?;
    let deadline = Instant::now() + super::START_TIMEOUT;
    loop {
        // Asked before the request, so that a daemon that ended because another one runs gets that
        // one's answer.
        let ended = daemon.exit_code();
        if let Ok(status) = protocol::request(paths, &Request::Status) {
            return Ok(status["pid"] == daemon.pid);
        }
        if let Some(code) = ended {
            return Err(format!("it ended with {code:#x}; see {}", log.display()));
        }
        if Instant::now() >= deadline {
            return Err(format!("it does not answer; see {}", log.display()));
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Jobs exist only on Windows; this copy keeps the module building elsewhere.
#[cfg(not(windows))]
fn start_alone(_paths: &Paths) -> Result<bool, String> {
    Err(io::Error::from(io::ErrorKind::Unsupported).to_string())
}

/// Registers `sid`'s task to start the daemon at `start`, replacing what was there, and starts it.
fn register(paths: &Paths, sid: &str, start: Start) -> io::Result<()> {
    let (xml, task) = (task_xml(sid, &install::installed_bin(paths), start), task_name(sid));
    fs::create_dir_all(paths.run_dir())?;
    let file = paths.run_dir().join("task.xml");
    fs::write(&file, utf16(&xml))?;
    stop_daemon(paths);
    let created = schtasks(&[
        OsStr::new("/Create"),
        OsStr::new("/TN"),
        &task,
        OsStr::new("/XML"),
        file.as_os_str(),
        OsStr::new("/F"),
    ]);
    let _ = fs::remove_file(&file);
    created?;
    schtasks(&[OsStr::new("/Run"), OsStr::new("/TN"), &task])
}

/// The UAC step's part in the task (D-068), for the user `sid` who ran setup. Installing, the task
/// becomes the boot task when this elevated process is that user, as for an administrator; a
/// standard account's prompt elevates another account, which Task Scheduler does not let register
/// an S4U task for it, so its task stays the login task. Uninstalling, the task goes whoever
/// elevated, since the user could not delete a boot task without elevation. What it did, for the
/// helper's report.
pub fn elevated_task(install: bool, sid: &str) -> Result<String, String> {
    let task = task_name(sid);
    if !install {
        let _ = schtasks(&[OsStr::new("/Delete"), OsStr::new("/TN"), &task, OsStr::new("/F")]);
        return Ok(format!("removed the background task {}", task.to_string_lossy()));
    }
    if crate::sys::user_sid().map_err(|e| e.to_string())? != sid {
        return Ok("the background task starts at login: an S4U task needs the user's own administrator rights".into());
    }
    let paths = Paths::from_env();
    if !default_home(&paths) {
        return Ok("the background task runs Devid's default home only; nothing to change".into());
    }
    // D-040: the running commands start again in the restarted daemon.
    let _ = protocol::request(&paths, &Request::RememberRunning);
    register(&paths, sid, Start::Boot).map_err(|e| e.to_string())?;
    Ok(format!("the background task {} starts the daemon at every boot", task.to_string_lossy()))
}

/// The task's start and whether it is turned on, from its XML, or None when there is none.
fn task_state(task: &OsStr) -> Option<(Start, bool)> {
    let out = Command::new(system32("schtasks.exe"))
        .args([OsStr::new("/Query"), OsStr::new("/TN"), task, OsStr::new("/XML")])
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|out| out.status.success())?;
    parse_task_state(&decode(&out.stdout))
}

/// schtasks writes the XML in UTF-16 or in the console's code page, which keeps its ASCII tags.
fn decode(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes.iter().skip(1).step_by(2).take(64).all(|b| *b == 0) {
        let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

/// `task_state` from the XML: S4U starts at boot, and the task's own `Enabled`, the one in
/// `Settings`, says whether it is on.
fn parse_task_state(xml: &str) -> Option<(Start, bool)> {
    let start = if xml.contains("<LogonType>S4U</LogonType>") { Start::Boot } else { Start::Login };
    let settings = &xml[xml.find("<Settings>")?..];
    let settings = &settings[..settings.find("</Settings>")?];
    Some((start, !settings.contains("<Enabled>false</Enabled>")))
}

/// Whether the user's task is a boot task that is turned on: the UAC step's part, which
/// `system_status` lists where the user can make it.
fn boot_task_on() -> bool {
    task().is_ok_and(|task| task_state(&task) == Some((Start::Boot, true)))
}

/// Asks the daemon to stop over its pipe and waits until it is gone, as `stop` on macOS and Linux
/// waits for launchd and systemd: it stops its services first, databases included, which
/// `schtasks /End` would end at once with its job. The pipe's marker goes last, as the daemon
/// exits. Then the task is ended, in case the daemon never answered.
fn stop_daemon(paths: &Paths) {
    if protocol::request(paths, &Request::Stop).is_ok() {
        let deadline = Instant::now() + Duration::from_secs(super::EXIT_TIMEOUT + 5);
        while paths.socket().exists() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(100));
        }
    }
    if let Ok(task) = task() {
        let _ = schtasks(&[OsStr::new("/End"), OsStr::new("/TN"), &task]);
    }
}

/// After `devid daemon stop`: the task's repetition would start the daemon again within five
/// minutes, so the task is turned off until `devid setup` registers it again. None when there is no
/// task, as for a daemon started with `devid daemon run`.
pub fn keep_stopped() -> Option<String> {
    let name = task().ok()?;
    let task = [OsStr::new("/TN"), &name];
    schtasks(&[&[OsStr::new("/Query")][..], &task].concat()).ok()?;
    Some(match schtasks(&[&[OsStr::new("/Change")][..], &task, &[OsStr::new("/DISABLE")]].concat()) {
        Ok(()) => "the background task is off until `devid setup` turns it on again".to_string(),
        Err(e) => {
            format!("could not turn the background task off ({e}); it may start the daemon again within five minutes")
        }
    })
}

/// Stop the daemon; the task stays, so it starts again at the next boot.
pub fn stop_service() {
    stop_daemon(&Paths::from_env());
}

/// Stop the daemon and delete the task, so nothing starts it at the next boot.
pub fn remove_service() {
    stop_service();
    if let Ok(task) = task() {
        let _ = schtasks(&[OsStr::new("/Delete"), OsStr::new("/TN"), &task, OsStr::new("/F")]);
    }
}

/// Whether the task is there and a daemon holds its pipe. schtasks' word for a running task is in
/// the PC's language, so the pipe says whether it runs.
pub fn service_loaded() -> bool {
    task().is_ok_and(|task| schtasks(&[OsStr::new("/Query"), OsStr::new("/TN"), &task]).is_ok())
        && crate::sys::Stream::connect(Paths::from_env().socket()).is_ok()
}

/// The machine's Root store serves Chrome, Edge and Firefox (D-066), so no step runs as the user.
pub fn browser_trust_needed() -> bool {
    false
}

pub fn browser_trust(_ca: &Path) -> Option<Result<String, String>> {
    None
}

pub fn browser_untrust() -> Option<Result<String, String>> {
    None
}

/// Only macOS sets a floor for Node.js's and Bun's builds (D-072).
pub fn os_version() -> Option<String> {
    None
}

/// What Node.js `series` needs that this system may lack (D-072): nothing here.
pub fn node_needs(_series: &str) -> Result<(), String> {
    Ok(())
}

/// Windows has no quick record of which installer owns a file; its folder says it
/// (`node::owner`).
pub fn package_owner(_file: &Path) -> Option<&'static str> {
    None
}

/// Unpacks a zip archive into `dir`: Windows' own tar.exe is bsdtar, which reads zip too.
pub fn unzip_command(archive: &Path, dir: &Path) -> Result<Command, String> {
    let mut cmd = Command::new(crate::sys::tar());
    cmd.arg("-xf").arg(archive).arg("-C").arg(dir);
    Ok(cmd)
}

/// The NRPT rules in effect, Devid's DNS on 53, and whatever else holds the web server's or the
/// DNS's port.
pub fn os_checks(paths: &Paths) -> Vec<Check> {
    let config = Config::load_or_create(&paths.config()).unwrap_or_default();
    let mut checks = Vec::new();
    match nrpt_rules() {
        Ok((local, policy)) => checks.push(nrpt_check(&local, &policy, &config.tld)),
        Err(e) => checks.push((false, "Windows' NRPT rules can be read".into(), e.to_string())),
    }
    checks.push((
        config.dns_port == 53,
        format!("Devid's DNS is on port 53, where the NRPT rule sends .{} (now {})", config.tld, config.dns_port),
        format!("set dns_port = 53 in {}, then run `devid setup`, which restarts Devid", paths.config().display()),
    ));
    for (port, what, others) in ports_taken(paths, &config, holders) {
        let fix = match (what, port) {
            ("DNS", _) => "stop it: the NRPT rule can send lookups to port 53 only".to_string(),
            (_, 80) => "stop it, or run `devid setup`, which moves HTTP to 8088 (HTTPS stays on 443)".to_string(),
            (_, 443) => "stop it, or run `devid setup`, which moves HTTPS to 8443".to_string(),
            _ => format!("stop it, or change the port in {}, then run `devid setup`", paths.config().display()),
        };
        checks.push((
            others.is_empty(),
            match others.is_empty() {
                true => format!("port {port} ({what}) is free for Devid"),
                false => format!("port {port} ({what}) is free for Devid: {} holds it", others.join(", ")),
            },
            fix,
        ));
    }
    checks
}

/// The terminal to open in `dir` and its arguments; `found` says which programs exist. Windows
/// Terminal comes with Windows 11, as an app alias. The others are console programs, which `start`
/// gives a window of their own: started by the TUI itself, they would write into its console.
fn terminal_for(dir: &str, local: &Path, programs: &Path, found: impl Fn(&Path) -> bool) -> (PathBuf, Vec<String>) {
    let wt = local.join(r"Microsoft\WindowsApps\wt.exe");
    if found(&wt) {
        // Windows Terminal reads `;` as the end of a command; `\;` is a plain one.
        return (wt, vec!["-d".into(), dir.replace(';', r"\;")]);
    }
    let pwsh = programs.join(r"PowerShell\7\pwsh.exe");
    let shell = if found(&pwsh) { pwsh } else { powershell() };
    let args = ["/d", "/c", "start", "", &shell.to_string_lossy(), "-NoLogo"].map(String::from);
    (system32("cmd.exe"), args.to_vec())
}

/// Opens Windows Terminal in `dir`, else PowerShell.
pub fn terminal_command(dir: &str) -> Result<Command, String> {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from).unwrap_or_default();
    // `exists`: `is_file` may not follow an app alias.
    let (program, args) = terminal_for(dir, &var("LOCALAPPDATA"), &var("ProgramFiles"), |p| p.exists());
    let mut cmd = Command::new(program);
    cmd.args(args).current_dir(dir);
    Ok(cmd)
}

/// Apache waits on Windows, as on Linux (D-066).
pub fn unavailable_server(name: &str) -> Option<String> {
    (name == "apache").then(|| "Apache is not available on Windows; use nginx or Caddy".to_string())
}

/// Whether a process of user command `pgid` has an established TCP connection on its local port
/// `port` (see the macOS twin), from the TCP table and the command's job (`sys::group_established`).
#[cfg(windows)]
pub fn established(pgid: i32, port: u16) -> bool {
    crate::sys::group_established(pgid, port)
}

/// The TCP table and the jobs exist only on Windows; this copy keeps the module building elsewhere.
#[cfg(not(windows))]
pub fn established(_pgid: i32, _port: u16) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_in_terminal_takes_windows_terminal_first() {
        let (local, programs) = (Path::new("/local"), Path::new("/programs"));
        let (program, args) = terminal_for("/sites/a;b", local, programs, |_| true);
        assert!(program.starts_with(local) && program.to_string_lossy().ends_with("wt.exe"), "{program:?}");
        assert_eq!(args, ["-d", r"/sites/a\;b"]);

        // Without it, PowerShell in a window of its own, in the folder `terminal_command` sets.
        let (program, args) = terminal_for("/sites/shop", local, programs, |p| !p.starts_with(local));
        assert!(program.to_string_lossy().ends_with("cmd.exe"), "{program:?}");
        assert_eq!(args[..4], ["/d", "/c", "start", ""]);
        assert!(args[4].ends_with("pwsh.exe"), "{args:?}");
        let (_, args) = terminal_for("/sites/shop", local, programs, |_| false);
        assert!(args[4].ends_with("powershell.exe"), "every Windows has it: {args:?}");
    }

    /// Each user has a task of their own, since task names are the machine's.
    #[test]
    fn the_task_is_named_by_the_user() {
        assert_eq!(task_name("S-1-5-21-1-2-3-1001"), r"\Devid-S-1-5-21-1-2-3-1001");
        assert_ne!(task_name("S-1-5-21-1-2-3-1001"), task_name("S-1-5-21-1-2-3-1002"));
    }

    /// The task runs the installed binary as the user from boot, in the background (D-068), with
    /// nothing that would stop it or slow it down.
    #[test]
    fn the_task_runs_the_daemon_as_the_user_in_the_background() {
        let bin = Path::new(r"C:\Users\Ana & Bo\.devid\bin\devid.exe");
        let task = task_xml("S-1-5-21-1-2-3-1001", bin, Start::Boot);
        assert_eq!(task.matches("<UserId>S-1-5-21-1-2-3-1001</UserId>").count(), 1, "the principal");
        assert!(task.contains("<BootTrigger>") && task.contains("<LogonType>S4U</LogonType>"), "{task}");
        assert!(!task.contains("LogonTrigger") && !task.contains("InteractiveToken"), "not in the user's session");
        assert!(task.contains("<RunLevel>LeastPrivilege</RunLevel>"), "never elevated");
        assert!(task.contains(r#"<Command>"C:\Users\Ana &amp; Bo\.devid\bin\devid.exe"</Command>"#), "{task}");
        assert!(task.contains("<Arguments>daemon launch</Arguments>"), "outside Task Scheduler's job");
        assert!(task.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"), "no 72-hour limit");
        assert!(task.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(task.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
        assert!(task.contains("<Priority>4</Priority>"), "a normal priority, not the default 7");
        assert!(
            task.contains("<TimeTrigger>") && task.contains("<Interval>PT5M</Interval>"),
            "back within five minutes"
        );
        assert!(task.contains("<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>"), "one daemon");
        let file = utf16(&task);
        assert_eq!(file[..4], [0xFF, 0xFE, b'<', 0], "UTF-16 with its byte order mark, as declared");
        assert_eq!(parse_task_state(&task), Some((Start::Boot, true)));

        // A standard account's task: at its login, in its session, otherwise the same.
        let login = task_xml("S-1-5-21-1-2-3-1001", bin, Start::Login);
        assert_eq!(login.matches("<UserId>S-1-5-21-1-2-3-1001</UserId>").count(), 2, "the trigger and the principal");
        assert!(login.contains("<LogonTrigger>") && login.contains("<LogonType>InteractiveToken</LogonType>"));
        assert!(!login.contains("BootTrigger") && !login.contains("S4U"), "{login}");
        assert!(login.contains("<Arguments>daemon launch</Arguments>") && login.contains("<Interval>PT5M</Interval>"));
        assert_eq!(parse_task_state(&login), Some((Start::Login, true)));
    }

    /// `devid daemon stop` turns the task off: its own Enabled in Settings, not a trigger's.
    #[test]
    fn the_task_state_reads_the_tasks_own_switch() {
        let on = task_xml("S-1-5-21-1-2-3-1001", Path::new(r"C:\devid.exe"), Start::Boot);
        let off = on.replace(
            "<AllowStartOnDemand>true</AllowStartOnDemand>\n    <Enabled>true</Enabled>",
            "<AllowStartOnDemand>true</AllowStartOnDemand>\n    <Enabled>false</Enabled>",
        );
        assert_ne!(on, off);
        assert_eq!(parse_task_state(&off), Some((Start::Boot, false)));
        let trigger_off = on.replacen("<Enabled>true</Enabled>", "<Enabled>false</Enabled>", 1);
        assert_eq!(parse_task_state(&trigger_off), Some((Start::Boot, true)), "a trigger's switch is not the task's");
        assert_eq!(parse_task_state("ERROR: The system cannot find the file specified."), None);
        let wide: Vec<u8> = "<Task>".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(decode(&wide), "<Task>");
        assert_eq!(decode(b"<Task>"), "<Task>");
    }

    /// Setup ends with a running daemon whether or not Task Scheduler runs the task, and says so when
    /// it does not.
    #[test]
    fn the_daemon_starts_without_a_task_that_does_not_run() {
        let why = || "the account is locked".to_string();
        let no_question = || -> String { panic!("asked why, with nothing to explain") };
        let no_start = || -> Result<bool, String> { panic!("started a second daemon") };
        assert_eq!(settle(Ok(()), || true, no_question, no_start), Ok(None), "the task's daemon answers");

        // Task Scheduler takes the request and does not run the task (the VPS, 2026-12-24).
        let note = settle(Ok(()), || false, why, || Ok(true)).unwrap().unwrap();
        assert!(note.starts_with("the account is locked. The daemon now runs without the task"), "{note}");
        assert!(note.contains("the task takes over"), "{note}");

        // schtasks refuses the request: its own words, and no wait for a daemon nobody started.
        let refused = Err(io::Error::other("`schtasks /Create` failed: ERROR: Access is denied."));
        let no_wait = || -> bool { panic!("waited for a task that was not started") };
        let note = settle(refused, no_wait, no_question, || Ok(true)).unwrap().unwrap();
        assert!(note.contains("ERROR: Access is denied.") && note.contains("run `devid setup` again"), "{note}");

        // The task was only slow: its daemon answers, not the second one.
        assert_eq!(settle(Ok(()), || false, why, || Ok(false)), Ok(None));

        // Neither way works, as in a job that lets nothing leave it: an error with both reasons.
        let error = settle(Ok(()), || false, why, || Err("Access is denied. (os error 5)".into())).unwrap_err();
        assert!(error.starts_with("the account is locked") && error.ends_with("Access is denied. (os error 5)"));
    }

    /// The task runs the default home alone, so nothing starts a daemon in its place for another one.
    #[test]
    fn another_home_has_no_task_to_stand_in_for() {
        let paths = Paths { home: PathBuf::from("/devid-test/another-home") };
        let error = start_service(&paths).unwrap_err();
        assert!(error.contains("default home only") && error.contains("`devid daemon run`"), "{error}");
        assert_eq!(after_elevated_task(&paths), Ok(None));
    }

    /// The message names what kept the task from running, from numbers that do not depend on the PC's
    /// language.
    #[test]
    fn the_refusal_names_its_cause() {
        let locked = "Windows has locked this account after too many wrong passwords";
        assert!(refusal_from("0\r\nTrue\r\n").starts_with(locked), "the last start was an earlier one");
        let no_batch_logon = refusal_from("-2147023511\r\nFalse\r\n");
        assert!(no_batch_logon.ends_with("(os error 1385)"), "0x80070569 in Windows' words: {no_batch_logon}");
        assert!(refusal_from("0\r\nFalse\r\n").ends_with("reports no error"));
        assert!(refusal_from("267011\r\nFalse\r\n").ends_with("did not run the background task"));
        assert!(refusal_from("1\r\nFalse\r\n").ends_with("its last result is 0x1"));
        assert!(refusal_from("False\r\n").ends_with("Windows does not say why"), "no such task");
        assert!(refusal_from("").ends_with("Windows does not say why"), "no PowerShell");
    }

    /// With no redirect, a site's address drops its port only when the web server listens on 80
    /// and 443 itself.
    #[test]
    fn the_standard_ports_are_the_web_servers_own() {
        let plan = |http_port, https_port| Plan {
            tld: "test".into(),
            dns_port: 5353,
            http_port,
            https_port,
            ca_cert: PathBuf::from(r"C:\Users\me\.devid\ca\devid-ca.crt"),
        };
        assert!(redirect_installed(&plan(80, 443)));
        assert!(!redirect_installed(&plan(8088, 8443)), "the defaults elsewhere, reached through a redirect");
        assert!(!redirect_installed(&plan(80, 18443)));
    }

    fn plan(tld: &str, ca: &Path) -> Plan {
        Plan { tld: tld.into(), dns_port: 53, http_port: 80, https_port: 443, ca_cert: ca.to_path_buf() }
    }

    /// The elevated step replaces Devid's earlier CA and rule with the current ones, for `.test` only,
    /// and uninstall removes both. Each PowerShell step stops at its first error.
    #[test]
    fn the_elevated_step_adds_the_ca_and_the_rule_and_uninstall_removes_them() {
        let ca = Path::new(r"C:\Users\Ana O'Neil\.devid\ca\devid-ca.crt");
        let install = install_actions(&plan("test", ca));
        let scripts = |actions: &[Action]| -> Vec<String> {
            actions
                .iter()
                .filter_map(|a| match a {
                    Action::Run { program, args, .. } if program.ends_with("powershell.exe") => args.last().cloned(),
                    _ => None,
                })
                .collect()
        };
        let ps = scripts(&install);
        assert_eq!(ps.len(), 4, "the CA, the rule, and the shutdown service's stop and start");
        assert!(ps.iter().all(|s| s.starts_with("$ErrorActionPreference = 'Stop'; ")), "{ps:?}");
        assert!(ps[0].contains("Cert:\\LocalMachine\\Root") && ps[0].contains("'*CN=Devid Local CA*'"), "{}", ps[0]);
        match &install[1] {
            Action::Run { program, args, ok_to_fail: false } => {
                assert!(program.replace('/', "\\").ends_with(r"System32\certutil.exe"), "{program}");
                assert_eq!(
                    args,
                    &["-addstore", "Root", r"C:\Users\Ana O'Neil\.devid\ca\devid-ca.crt"],
                    "the path as one word"
                );
            }
            other => panic!("{other:?}"),
        }
        let rule = &ps[1];
        let (removed, added) =
            (rule.find("Remove-DnsClientNrptRule").unwrap(), rule.find("Add-DnsClientNrptRule").unwrap());
        assert!(removed < added, "Devid's earlier rule goes first: {rule}");
        assert!(rule.contains("Where-Object Comment -eq 'Devid'"));
        assert!(rule.contains("-Namespace '.test' -NameServers '127.0.0.1' -Comment 'Devid'"), "{rule}");
        assert!(rule.ends_with("Clear-DnsClientCache"), "a failed lookup may be cached");

        let undo = scripts(&uninstall_actions(&plan("test", ca)));
        assert_eq!(undo.len(), 3);
        assert!(undo[0].contains("Remove-DnsClientNrptRule") && !undo[0].contains("Add-"), "{}", undo[0]);
        assert!(undo[1].contains("'*CN=Devid Local CA*'") && undo[1].ends_with("Remove-Item"));
    }

    /// D-068: the preshutdown service runs a copy of devid from Program Files as LocalService, with
    /// one privilege, a minute at shutdown, and a command line that keeps its spaced path whole.
    /// Uninstall stops it before it removes it and its folder.
    #[test]
    fn the_elevated_step_installs_the_shutdown_service_and_uninstall_removes_it() {
        let install = shutdown_service_actions(false);
        let copy = install.iter().position(|a| matches!(a, Action::Copy { .. })).expect("a copy");
        match &install[copy] {
            Action::Copy { to, .. } => {
                assert!(to.ends_with("devid-shutdown.exe") && to.parent().unwrap().ends_with("Devid"), "{to:?}")
            }
            _ => unreachable!(),
        }
        let sc_args = |verb: &str| -> Vec<String> {
            install
                .iter()
                .find_map(|a| match a {
                    Action::Run { program, args, .. } if program.ends_with("sc.exe") && args[0] == verb => {
                        Some(args.clone())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("no sc {verb}"))
        };
        for verb in ["create", "config"] {
            let args = sc_args(verb);
            assert_eq!(args[1], "DevidShutdown");
            let bin = &args[args.iter().position(|a| a == "binPath=").unwrap() + 1];
            assert!(bin.starts_with('"') && bin.ends_with(r#"devid-shutdown.exe" daemon shutdown-service"#), "{bin}");
            assert!(args.windows(2).any(|w| w == ["obj=", r"NT AUTHORITY\LocalService"]), "{args:?}");
            assert!(args.windows(2).any(|w| w == ["start=", "auto"]));
        }
        let again = shutdown_service_actions(true);
        let creates = |a: &Action| matches!(a, Action::Run { args, .. } if args[0] == "create");
        assert!(creates(&install[copy + 1]) && !again.iter().any(creates), "a second setup only configures it");
        assert_eq!(again.len(), install.len() - 1, "and does the rest again");
        assert_eq!(sc_args("privs"), ["privs", "DevidShutdown", "SeChangeNotifyPrivilege"]);
        let sd = &sc_args("sdset")[2];
        assert!(sd.ends_with("(A;;CCLCSWLOCRRC;;;AU)"), "signed-in users read its state, no more: {sd}");
        assert_eq!(sd.matches("RPWP").count(), 2, "only SYSTEM and administrators start and stop it: {sd}");
        let stop = match &install[0] {
            Action::Run { args, .. } => args.last().unwrap().clone(),
            other => panic!("{other:?}"),
        };
        assert!(copy > 0 && stop.contains("Stop-Service -Name DevidShutdown"), "stopped before its file is replaced");
        let start = match install.last().unwrap() {
            Action::Run { args, .. } => args.last().unwrap().clone(),
            other => panic!("{other:?}"),
        };
        assert!(start.contains("-Name PreshutdownTimeout -Value 60000 -Type DWord"), "{start}");
        assert!(start.ends_with("Start-Service -Name DevidShutdown"));

        let remove = match uninstall_actions(&plan("test", Path::new("ca.crt"))).last().unwrap() {
            Action::Run { args, .. } => args.last().unwrap().clone(),
            other => panic!("{other:?}"),
        };
        let (stopped, deleted) = (remove.find("Stop-Service").unwrap(), remove.find(" delete DevidShutdown").unwrap());
        assert!(stopped < deleted && remove.contains("Remove-Item -LiteralPath"), "{remove}");
        assert_eq!(ps_quote("C:\\Ana O'Neil"), "'C:\\Ana O''Neil'");
    }

    /// The doctor reads the rules in effect: the machine's own, unless a domain's Group Policy sets
    /// any, which then replace them, Devid's included.
    #[test]
    fn the_rules_in_effect_send_the_tld_to_devid() {
        let rule = |namespace: &str, server: &str| (vec![namespace.to_string()], vec![server.to_string()]);
        let ours = rule(".test", "127.0.0.1");
        assert!(nrpt_check(std::slice::from_ref(&ours), &[], "test").0);
        assert!(nrpt_check(&[rule(".TEST", "127.0.0.1")], &[], "test").0, "names ignore case");
        assert!(!nrpt_check(&[rule(".test", "10.0.0.1")], &[], "test").0, "another DNS server");
        assert!(!nrpt_check(&[rule(".shop.test", "127.0.0.1")], &[], "test").0, "a narrower rule");
        let missing = nrpt_check(&[], &[], "test");
        assert!(!missing.0 && missing.2 == "run `devid helper install`");

        let replaced = nrpt_check(std::slice::from_ref(&ours), &[rule(".corp.example", "10.0.0.1")], "test");
        assert!(!replaced.0, "Group Policy's rules replace the local ones");
        assert!(replaced.1.contains("Group Policy") && replaced.2.contains("administrator"), "{replaced:?}");
        assert!(nrpt_check(&[], &[ours], "test").0, "a policy that itself sends .test to 127.0.0.1");
    }

    /// Setup moves the web server off 80 or 443 while another program holds it, never off a port that
    /// Devid's own server holds, and never the DNS's.
    #[test]
    fn a_web_port_that_another_program_holds_moves() {
        let paths = Paths { home: PathBuf::from("C:/Users/Me/.devid") };
        let config = Config { http_port: 80, https_port: 443, dns_port: 53, ..Config::default() };
        let svchost = || Some(PathBuf::from("C:/Windows/System32/svchost.exe"));
        let taken = |http: Vec<(u32, Option<PathBuf>)>| {
            let https = vec![(9120, Some(PathBuf::from("c:/users/me/.DEVID/nginx/nginx.exe")))];
            ports_taken(&paths, &config, move |port, udp| match (port, udp) {
                (80, false) => http.clone(),
                (443, false) => https.clone(),
                (53, true) => vec![(2208, svchost())],
                _ => Vec::new(),
            })
        };
        let system = ports::describe(4, None);
        let held = taken(vec![(4, None)]);
        assert_eq!(held[0], (80, "HTTP", vec![system.clone()]));
        assert_eq!(held[1], (443, "HTTPS", vec![]), "Devid's own nginx, whatever the case of its path");
        assert_eq!(held[2], (53, "DNS", vec!["svchost.exe (pid 2208)".to_string()]));
        assert_eq!(ports_to_move(&held), [(80, 8088, system)], "the DNS stays on 53, which the NRPT rule needs");
        assert_eq!(ports_to_move(&taken(Vec::new())), []);
    }

    /// Task Scheduler takes the task as written: its schema is strict, so this registers it under a
    /// test name, reads it back and removes it.
    #[cfg(windows)]
    #[test]
    fn task_scheduler_takes_both_tasks() {
        for start in [Start::Boot, Start::Login] {
            task_scheduler_takes(start);
        }
    }

    #[cfg(windows)]
    fn task_scheduler_takes(start: Start) {
        let name = format!(r"\Devid-test-{}", std::process::id());
        let task = task_xml(&crate::sys::user_sid().unwrap(), Path::new(r"C:\devid-test\bin\devid.exe"), start);
        let file = std::env::temp_dir().join(format!("devid-task-{}.xml", std::process::id()));
        fs::write(&file, utf16(&task)).unwrap();
        let created = schtasks(&[
            OsStr::new("/Create"),
            OsStr::new("/TN"),
            OsStr::new(&name),
            OsStr::new("/XML"),
            file.as_os_str(),
            OsStr::new("/F"),
        ]);
        let _ = fs::remove_file(&file);
        created.unwrap();
        let queried = schtasks(&[OsStr::new("/Query"), OsStr::new("/TN"), OsStr::new(&name)]);
        let state = task_state(OsStr::new(&name));
        let deleted = schtasks(&[OsStr::new("/Delete"), OsStr::new("/TN"), OsStr::new(&name), OsStr::new("/F")]);
        queried.unwrap();
        deleted.unwrap();
        assert_eq!(state, Some((start, true)), "read back from schtasks' XML");
        assert!(schtasks(&[OsStr::new("/Query"), OsStr::new("/TN"), OsStr::new(&name)]).is_err(), "removed");
    }

    /// Task Scheduler takes the request to run a task whose program is not there, as it does for a
    /// locked account, and the error is in the task's last result. As an administrator, whom it lets
    /// register an S4U task.
    #[cfg(windows)]
    #[test]
    fn the_refusal_comes_from_task_scheduler() {
        if !crate::sys::is_root() {
            eprintln!("skipped: only as an administrator");
            return;
        }
        let name = OsString::from(format!(r"\Devid-test-refusal-{}", std::process::id()));
        let sid = crate::sys::user_sid().unwrap();
        let file = std::env::temp_dir().join(format!("devid-task-refusal-{}.xml", std::process::id()));
        let missing = std::env::temp_dir().join("devid-no-such-program.exe");
        fs::write(&file, utf16(&task_xml(&sid, &missing, Start::Boot))).unwrap();
        let task = |verb: &str, rest: &[&OsStr]| {
            schtasks(&[&[OsStr::new(verb), OsStr::new("/TN"), name.as_os_str()], rest].concat())
        };
        let created = task("/Create", &[OsStr::new("/XML"), file.as_os_str(), OsStr::new("/F")]);
        let _ = fs::remove_file(&file);
        created.unwrap();
        let asked = task("/Run", &[]);
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut why = refusal(&name, &sid);
        while !why.ends_with("(os error 2)") && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(500));
            why = refusal(&name, &sid);
        }
        task("/Delete", &[OsStr::new("/F")]).unwrap();
        assert!(asked.is_ok(), "schtasks says nothing of it: {asked:?}");
        assert!(why.starts_with("Task Scheduler could not run") && why.ends_with("(os error 2)"), "{why}");
    }

    /// The tables name the process that listens on a TCP port or holds a UDP one: this one.
    #[cfg(windows)]
    #[test]
    fn the_tables_name_who_holds_a_port() {
        let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let me = std::process::id();
        let exe = std::env::current_exe().unwrap();
        for (port, is_udp) in [(tcp.local_addr().unwrap().port(), false), (udp.local_addr().unwrap().port(), true)] {
            let held = holders(port, is_udp);
            assert!(
                held.iter().any(|(pid, program)| *pid == me && program.as_deref() == Some(exe.as_path())),
                "{held:?}"
            );
        }
        assert!(ports::holder(tcp.local_addr().unwrap().port()).unwrap().ends_with(&format!("(pid {me})")));
    }

    /// The elevated step for real, on CI's runner, which is an administrator without a prompt: the CA
    /// and the rule are in place after install, as the Root store and the registry say, a second
    /// install replaces rather than adds, and uninstall takes both away. Never elsewhere: it changes
    /// the machine.
    #[cfg(windows)]
    #[test]
    fn the_elevated_step_on_a_runner() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() || !crate::sys::is_root() {
            eprintln!("skipped: only on CI's runner, as an administrator");
            return;
        }
        let home = std::env::temp_dir().join(format!("devid-elevated-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let paths = Paths { home: home.clone() };
        ca::ensure_ca(&paths, "devid-it").unwrap();
        let plan = plan("devid-it", &ca::ca_cert(&paths));
        crate::helper::validate(&plan).unwrap();
        let ours = |rules: &[Rule]| rules.iter().filter(|(names, _)| names.iter().any(|n| n == ".devid-it")).count();
        // The CA and the rule only: the shutdown service would run this test's own program. The
        // setup end to end (scripts/windows-setup-e2e.ps1) installs and removes it with devid.exe.
        let status = || system_status(&plan)[..2].to_vec();
        let without_service = |actions: Vec<Action>, service: usize| actions[..actions.len() - service].to_vec();
        let service = shutdown_service_actions(shutdown_service().is_some());
        let install = without_service(install_actions(&plan), service.len());
        let uninstall = without_service(uninstall_actions(&plan), 1);
        assert_eq!(status(), [("NRPT rule", false), ("CA trusted", false)]);
        for _ in 0..2 {
            crate::helper::apply(&install, |line| eprintln!("{line}")).unwrap();
            assert_eq!(status(), [("NRPT rule", true), ("CA trusted", true)]);
            let (local, _) = nrpt_rules().unwrap();
            assert_eq!(ours(&local), 1, "{local:?}");
            assert!(local.iter().any(|(names, servers)| names == &[".devid-it"] && servers == &["127.0.0.1"]));
        }
        crate::helper::apply(&uninstall, |line| eprintln!("{line}")).unwrap();
        assert_eq!(status(), [("NRPT rule", false), ("CA trusted", false)]);
        assert_eq!(ours(&nrpt_rules().unwrap().0), 0);
        fs::remove_dir_all(&home).unwrap();
    }
}
