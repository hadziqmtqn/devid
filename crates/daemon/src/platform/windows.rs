//! Windows 11 x64 (D-066). W3a puts the interface in place; W3's later steps fill it
//! (docs/roadmap/phase-17.md), each marked on its function:
//! - W3b: the logon task that starts the daemon;
//! - W3c: on-demand's open-connection check;
//! - W3d: the elevated step (an NRPT rule for `.test`, the CA in the machine's Root store), PATH in
//!   the registry, and `devid doctor`'s checks;
//! - W5: the desktop app and Open in Terminal.

use super::Check;
use crate::{
    helper::{Action, Plan},
    paths::Paths,
};
use std::{
    io,
    path::{Path, PathBuf},
    process::Command,
};

pub const NAME: &str = "Windows";
/// `explorer.exe <url>` opens it in the default browser.
pub const OPEN_COMMAND: &str = "explorer";
pub const COPY_COMMANDS: &[&[&str]] = &[&["clip"]];
/// Never shown: the web server listens on ports 80 and 443 itself, with no redirect to lose.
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

/// The web server listens on ports 80 and 443 itself, so no redirect can be missing.
pub fn redirect_installed(_plan: &Plan) -> bool {
    true
}

/// Setup stops here until W3 is done.
pub fn prerequisites() -> Result<(), String> {
    Err("Devid does not run on Windows yet (Phase 17)".into())
}

/// Devid's `bin` goes on PATH in the registry (W3d), not in a startup file.
pub fn rc_files_for(_shell: &str, _home: &Path) -> Vec<PathBuf> {
    Vec::new()
}

/// The logon task's path in Task Scheduler (W3b), which setup names.
pub fn service_path() -> PathBuf {
    PathBuf::from(r"\Devid")
}

/// W3b.
pub fn load_service(_paths: &Paths) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "the logon task comes to Windows in Phase 17 W3b"))
}

/// W3b.
pub fn stop_service() {}

/// W3b.
pub fn remove_service() {}

/// W3b.
pub fn service_loaded() -> bool {
    false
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

/// W3c: the TCP table with each connection's owning process.
pub fn established(_pgid: i32, _port: u16) -> bool {
    false
}
