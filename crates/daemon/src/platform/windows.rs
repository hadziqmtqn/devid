//! Windows 11 x64 (D-066). W3a puts the interface in place; W3's later steps fill it
//! (docs/roadmap/phase-17.md), each marked on its function:
//! - W3b: the logon task that starts the daemon (done);
//! - W3c: on-demand's open-connection check;
//! - W3d: the elevated step (an NRPT rule for `.test`, the CA in the machine's Root store), PATH in
//!   the registry, and `devid doctor`'s checks;
//! - W5: the desktop app and Open in Terminal.

use super::Check;
use crate::{
    helper::{Action, Plan},
    install,
    paths::{self, Paths},
    protocol::{self, Request},
};
use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub const NAME: &str = "Windows";
/// `explorer.exe <url>` opens it in the default browser.
pub const OPEN_COMMAND: &str = "explorer";
pub const COPY_COMMANDS: &[&[&str]] = &[&["clip"]];
/// Shown when the web server, set to ports 80 and 443, does not answer on them. There is no
/// redirect to lose.
pub const REDIRECT_FIX: &str = "ports 80 and 443 do not reach the web server; run `devid doctor`";
pub const SERVICE: &str = "logon task Devid";
/// The desktop app comes to Windows in W5.
pub const DESKTOP_APP: bool = false;

/// This PC's devid binary in a devid release (install.ps1 and self-update, W4).
pub const DEVID_ASSET: &str = "devid-windows-x86_64.exe";

/// The arch key of Windows builds in both manifests (W2).
pub fn arch_key() -> &'static str {
    "windows-x86_64"
}

/// W3d.
pub fn install_actions(_plan: &Plan) -> Vec<Action> {
    Vec::new()
}

/// W3d.
pub fn uninstall_actions(_plan: &Plan) -> Vec<Action> {
    Vec::new()
}

/// W3d.
pub fn system_status(_plan: &Plan) -> Vec<(&'static str, bool)> {
    Vec::new()
}

/// Whether ports 80 and 443 reach the web server. There is no redirect on Windows: the web server
/// listens on its configured ports itself (D-066), so they do exactly when those are 80 and 443.
/// Otherwise a site's address keeps its port.
pub fn redirect_installed(plan: &Plan) -> bool {
    plan.http_port == 80 && plan.https_port == 443
}

/// Setup stops here until W3 is done.
pub fn prerequisites() -> Result<(), String> {
    Err("Devid does not run on Windows yet (Phase 17)".into())
}

/// Windows keeps the user's PATH in the registry (D-066), which Devid lists where it lists startup
/// files elsewhere (`install::REGISTRY_PATH`).
pub fn rc_files_for(_shell: &str, _home: &Path) -> Vec<PathBuf> {
    vec![PathBuf::from(crate::install::REGISTRY_PATH)]
}

/// The logon task's path in Task Scheduler.
const TASK: &str = r"\Devid";

/// The logon task's path, which setup names.
pub fn service_path() -> PathBuf {
    PathBuf::from(TASK)
}

/// The logon task (D-066) in Task Scheduler's XML: `devid daemon run` at the user's logon, as the
/// user, with no password stored. Task Scheduler's defaults would end it after 72 hours, keep it
/// from starting on battery and end it when the PC goes on battery, and run it at priority 7: CPU
/// below normal, with low I/O and memory priority, which would slow every page while the PC is busy,
/// as launchd's `ProcessType` Background did (macos.rs). Priority 4 is what a program started from
/// Explorer gets. It starts again after a failure, if Task Scheduler counts the daemon's exit as
/// one (the VM checks).
pub fn task_xml(sid: &str, bin: &Path) -> String {
    let (sid, bin) = (xml(sid), xml(&bin.display().to_string()));
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Devid's daemon: local sites, PHP and the web server. `devid setup` made this task, and `devid uninstall` removes it.</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>{sid}</UserId>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{sid}</UserId>
      <LogonType>InteractiveToken</LogonType>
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
      <Arguments>daemon run</Arguments>
    </Exec>
  </Actions>
</Task>
"#
    )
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

/// Registers the logon task and starts it, so the daemon runs now and at every logon. Task
/// Scheduler cannot set an environment variable, so the task runs Devid's default home.
pub fn load_service(paths: &Paths) -> io::Result<()> {
    if paths.home != paths::user_home().join(".devid") {
        return Err(io::Error::other(format!(
            "the logon task runs Devid's default home only, since Task Scheduler cannot set DEVID_HOME; \
             start the daemon for {} with `devid daemon run`",
            paths.home.display()
        )));
    }
    let xml = task_xml(&crate::sys::user_sid()?, &install::installed_bin(paths));
    fs::create_dir_all(paths.run_dir())?;
    let file = paths.run_dir().join("logon-task.xml");
    fs::write(&file, utf16(&xml))?;
    stop_daemon(paths);
    let created = schtasks(&[
        OsStr::new("/Create"),
        OsStr::new("/TN"),
        OsStr::new(TASK),
        OsStr::new("/XML"),
        file.as_os_str(),
        OsStr::new("/F"),
    ]);
    let _ = fs::remove_file(&file);
    created?;
    schtasks(&[OsStr::new("/Run"), OsStr::new("/TN"), OsStr::new(TASK)])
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
    let _ = schtasks(&[OsStr::new("/End"), OsStr::new("/TN"), OsStr::new(TASK)]);
}

/// Stop the daemon; the task stays, so it starts again at the next logon.
pub fn stop_service() {
    stop_daemon(&Paths::from_env());
}

/// Stop the daemon and delete the task, so nothing starts it at the next logon.
pub fn remove_service() {
    stop_service();
    let _ = schtasks(&[OsStr::new("/Delete"), OsStr::new("/TN"), OsStr::new(TASK), OsStr::new("/F")]);
}

/// Whether the task is there and a daemon holds its pipe. schtasks' word for a running task is in
/// the PC's language, so the pipe says whether it runs.
pub fn service_loaded() -> bool {
    schtasks(&[OsStr::new("/Query"), OsStr::new("/TN"), OsStr::new(TASK)]).is_ok()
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

/// W3d: the effective NRPT policy, and what holds ports 53, 80 and 443.
pub fn os_checks(_paths: &Paths) -> Vec<Check> {
    Vec::new()
}

/// W5: Windows Terminal, else PowerShell.
pub fn terminal_command(_dir: &str) -> Result<Command, String> {
    Err("Open in Terminal comes to Windows in Phase 17 W5".into())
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

    /// The task runs the installed binary as the user at their logon, with nothing that would stop
    /// it or slow it down.
    #[test]
    fn the_logon_task_runs_the_daemon_as_the_user() {
        let task = task_xml("S-1-5-21-1-2-3-1001", Path::new(r"C:\Users\Ana & Bo\.devid\bin\devid.exe"));
        assert_eq!(task.matches("<UserId>S-1-5-21-1-2-3-1001</UserId>").count(), 2, "the trigger and the principal");
        assert!(task.contains("<LogonTrigger>") && task.contains("<LogonType>InteractiveToken</LogonType>"));
        assert!(task.contains("<RunLevel>LeastPrivilege</RunLevel>"), "never elevated");
        assert!(task.contains(r#"<Command>"C:\Users\Ana &amp; Bo\.devid\bin\devid.exe"</Command>"#), "{task}");
        assert!(task.contains("<Arguments>daemon run</Arguments>"));
        assert!(task.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"), "no 72-hour limit");
        assert!(task.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(task.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
        assert!(task.contains("<Priority>4</Priority>"), "a normal priority, not the default 7");
        let file = utf16(&task);
        assert_eq!(file[..4], [0xFF, 0xFE, b'<', 0], "UTF-16 with its byte order mark, as declared");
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

    /// Task Scheduler takes the task as written: its schema is strict, so this registers it under a
    /// test name, reads it back and removes it.
    #[cfg(windows)]
    #[test]
    fn task_scheduler_takes_the_logon_task() {
        let name = format!(r"\Devid-test-{}", std::process::id());
        let task = task_xml(&crate::sys::user_sid().unwrap(), Path::new(r"C:\devid-test\bin\devid.exe"));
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
        let deleted = schtasks(&[OsStr::new("/Delete"), OsStr::new("/TN"), OsStr::new(&name), OsStr::new("/F")]);
        queried.unwrap();
        deleted.unwrap();
        assert!(schtasks(&[OsStr::new("/Query"), OsStr::new("/TN"), OsStr::new(&name)]).is_err(), "removed");
    }
}
