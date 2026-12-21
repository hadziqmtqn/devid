//! Windows (Phase 17 W5, D-066): the shell's default programs, Explorer, the clipboard, Windows'
//! folder dialog, `.cmd` files in a new console, and `devid` run with the user's environment as
//! the registry holds it, since Windows has no login shell.

use serde_json::{Value, json};
use std::{
    ffi::OsStr,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
};
use windows::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_ALREADY_EXISTS, ERROR_CANCELLED, GetLastError, GlobalFree, HANDLE, HWND, WAIT_ABANDONED,
            WAIT_OBJECT_0,
        },
        Storage::EnhancedStorage::PKEY_AppUserModel_ID,
        System::{
            Com::CoTaskMemFree,
            Com::StructuredStorage::{PROPVARIANT, PropVariantClear},
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
                CoInitializeEx, IPersistFile,
            },
            DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
            Ole::CF_UNICODETEXT,
            Threading::{CreateEventW, CreateMutexW, INFINITE, SetEvent, WaitForSingleObject},
            Variant::VT_LPWSTR,
        },
        UI::{
            Shell::{
                FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, IShellItem, IShellLinkW,
                PropertiesSystem::IPropertyStore, SHCreateItemFromParsingName, SHStrDupW, SIGDN_FILESYSPATH,
                SetCurrentProcessExplicitAppUserModelID, ShellExecuteW, ShellLink,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::{HRESULT, HSTRING, Interface, PCWSTR, w},
};

/// The file manager, as the app's messages name it.
pub const FILE_MANAGER: &str = "Explorer";

/// The kind of script a console runs.
pub const SCRIPT_EXT: &str = "cmd";

/// A new console window for a terminal that is a console program (PowerShell, Command Prompt).
/// Windows 11 shows it in the user's default terminal, Windows Terminal unless they changed it.
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

/// Runs `f` on a thread of its own with COM set up for the shell's calls (single-threaded
/// apartment), never on one of Tauri's async workers.
fn on_shell_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    std::thread::spawn(move || {
        // S_FALSE (already set up) is fine; anything else still lets the shell try.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        f()
    })
    .join()
    .map_err(|_| "the Windows shell call failed".to_string())
}

/// `ShellExecuteW` with the "open" verb: the default program for a URL or a file.
fn shell_open(target: &str) -> Result<(), String> {
    let target = target.to_string();
    on_shell_thread(move || {
        let file = HSTRING::from(target.as_str());
        let done = unsafe { ShellExecuteW(None, w!("open"), &file, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
        // Above 32 is success; below, one of the documented error codes.
        if done.0 as isize > 32 {
            Ok(())
        } else {
            Err(format!("Windows could not open {target} ({})", done.0 as isize))
        }
    })?
}

/// A URL in the default browser.
pub fn open_url(url: &str) -> Result<(), String> {
    shell_open(url)
}

/// A text file in its default program (Notepad for `.ini`, unless the user chose another).
pub fn edit_file(path: &str) -> Result<(), String> {
    shell_open(path)
}

/// A file or folder, selected in Explorer. Explorer's exit code says nothing, so only its start
/// counts.
pub fn reveal(path: &str) -> Result<(), String> {
    Command::new(windows_dir().join("explorer.exe"))
        .raw_arg(format!("/select,\"{path}\""))
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// A folder in the first terminal `terminals` finds; the name of that terminal.
pub fn open_terminal(path: &str) -> Result<String, String> {
    let Some(terminal) = found_terminals().into_iter().next() else {
        return Err("no terminal found".into());
    };
    let mut cmd = Command::new(&terminal.path);
    match terminal.kind {
        Kind::WindowsTerminal => {
            cmd.raw_arg(format!("-d \"{}\"", wt_escape(path)));
        }
        Kind::PowerShell => {
            cmd.args(["-NoLogo", "-NoExit"]).current_dir(path).creation_flags(CREATE_NEW_CONSOLE);
        }
        Kind::Cmd => {
            cmd.arg("/d").current_dir(path).creation_flags(CREATE_NEW_CONSOLE);
        }
    }
    cmd.spawn().map(|_| terminal.name.to_string()).map_err(|e| e.to_string())
}

/// Text on the clipboard, as Unicode.
pub fn copy(text: &str) -> Result<(), String> {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let failed = || "Could not copy to the clipboard".to_string();
    // Another program may hold the clipboard for a moment.
    let mut open = false;
    for _ in 0..10 {
        if unsafe { OpenClipboard(None) }.is_ok() {
            open = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    if !open {
        return Err(failed());
    }
    let put = unsafe {
        EmptyClipboard().and_then(|_| {
            let mem = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2)?;
            let to = GlobalLock(mem) as *mut u16;
            if to.is_null() {
                let _ = GlobalFree(Some(mem));
                return Err(windows::core::Error::from_thread());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), to, wide.len());
            let _ = GlobalUnlock(mem);
            // On success the clipboard owns the memory; on failure it is still ours.
            SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(HANDLE(mem.0))).map(|_| ()).inspect_err(|_| {
                let _ = GlobalFree(Some(mem));
            })
        })
    };
    let _ = unsafe { CloseClipboard() };
    put.map_err(|_| failed())
}

/// Windows' own folder dialog, owned by the app's window. `None` when the user cancels.
pub fn choose_folder(window: &tauri::WebviewWindow, prompt: &str, from_home: bool) -> Result<Option<String>, String> {
    // The window's handle as a number: it crosses to the dialog's thread.
    let owner = window.hwnd().ok().map(|h| h.0 as isize);
    let prompt = prompt.to_string();
    let start = from_home.then(devid_daemon::paths::user_home);
    let picked = on_shell_thread(move || pick_folder(owner, &prompt, start.as_deref()))?;
    let _ = window.set_focus();
    picked
}

fn pick_folder(owner: Option<isize>, prompt: &str, start: Option<&Path>) -> Result<Option<String>, String> {
    let error = |e: windows::core::Error| format!("the folder dialog failed: {}", e.message());
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(error)?;
        let options = dialog.GetOptions().map_err(error)?;
        dialog.SetOptions(options | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).map_err(error)?;
        dialog.SetTitle(&HSTRING::from(prompt)).map_err(error)?;
        if let Some(dir) = start
            && let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(dir.as_os_str()), None)
        {
            let _ = dialog.SetFolder(&item);
        }
        match dialog.Show(owner.map(|h| HWND(h as *mut _))) {
            Err(e) if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) => return Ok(None),
            Err(e) => return Err(error(e)),
            Ok(()) => {}
        }
        let name = dialog.GetResult().and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH)).map_err(error)?;
        let path = name.to_string();
        CoTaskMemFree(Some(name.0 as *const _));
        path.map(Some).map_err(|_| "the folder's name is not valid text".into())
    }
}

/// `devid <action>` in a new console, which shows its steps and asks Windows for an administrator's
/// approval (UAC) where a step needs it, as from the TUI. The console stays open afterwards.
pub fn run_in_terminal(devid: &Path, action: &str, run_dir: &Path) -> Result<String, String> {
    let script = run_dir.join(format!("devid-{action}.cmd"));
    write_script(&script, &format!("@echo off\r\n{} {action}\r\n", cmd_quote(&devid.display().to_string())))?;
    let terminal = found_terminals().into_iter().next().ok_or("no terminal found")?;
    open_script_in(&terminal.path, &script)?;
    Ok(terminal.name.to_string())
}

/// Writes a script. The profile folder, where Devid's home is, is the user's alone.
pub fn write_script(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| e.to_string())
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    WindowsTerminal,
    PowerShell,
    Cmd,
}

struct Terminal {
    name: &'static str,
    path: PathBuf,
    kind: Kind,
}

fn windows_dir() -> PathBuf {
    std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
}

/// The terminals on this PC, the first one the default: Windows Terminal (its app alias), then
/// PowerShell 7, Windows PowerShell and Command Prompt.
fn found_terminals() -> Vec<Terminal> {
    let system = windows_dir().join("System32");
    let mut list = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        list.push(Terminal {
            name: "Windows Terminal",
            path: PathBuf::from(local).join(r"Microsoft\WindowsApps\wt.exe"),
            kind: Kind::WindowsTerminal,
        });
    }
    if let Some(programs) = std::env::var_os("ProgramFiles") {
        list.push(Terminal {
            name: "PowerShell",
            path: PathBuf::from(programs).join(r"PowerShell\7\pwsh.exe"),
            kind: Kind::PowerShell,
        });
    }
    list.push(Terminal {
        name: "Windows PowerShell",
        path: system.join(r"WindowsPowerShell\v1.0\powershell.exe"),
        kind: Kind::PowerShell,
    });
    list.push(Terminal { name: "Command Prompt", path: system.join("cmd.exe"), kind: Kind::Cmd });
    // An app alias is a reparse point that `is_file` may not follow; `exists` sees it.
    list.into_iter().filter(|t| t.path.exists()).collect()
}

/// The terminals for a database's client, as the page lists them.
pub fn terminals() -> Vec<Value> {
    found_terminals().into_iter().map(|t| json!({"name": t.name, "path": t.path.display().to_string()})).collect()
}

/// A terminal's name, when `app` is one that `terminals` lists.
pub fn terminal_name(app: &Path) -> Option<String> {
    found_terminals().into_iter().find(|t| t.path == app).map(|t| t.name.to_string())
}

/// Runs a `.cmd` file in a terminal that `terminals` lists, in a console that stays open.
pub fn open_script_in(app: &Path, script: &Path) -> Result<(), String> {
    let terminal = found_terminals().into_iter().find(|t| t.path == app).ok_or("not a terminal Devid knows")?;
    let script = script.display().to_string();
    let mut cmd = Command::new(&terminal.path);
    match terminal.kind {
        // `cmd /s /k ""<file>""`: /s takes the outer quotes off and keeps the inner ones.
        Kind::Cmd => {
            cmd.raw_arg(format!("/d /s /k \"\"{script}\"\"")).creation_flags(CREATE_NEW_CONSOLE);
        }
        Kind::WindowsTerminal => {
            let cmd_exe = windows_dir().join(r"System32\cmd.exe");
            cmd.raw_arg(format!("\"{}\" /d /s /k \"\"{}\"\"", cmd_exe.display(), wt_escape(&script)));
        }
        Kind::PowerShell => {
            cmd.args(["-NoLogo", "-NoExit", "-Command", &format!("& '{}'", script.replace('\'', "''"))])
                .creation_flags(CREATE_NEW_CONSOLE);
        }
    }
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Windows Terminal reads `;` as the end of a command; `\;` is a plain one.
fn wt_escape(text: &str) -> String {
    text.replace(';', r"\;")
}

/// A word for a `.cmd` file, in double quotes. `%` would start a variable there, even quoted.
/// Windows paths cannot hold `"`.
fn cmd_quote(text: &str) -> String {
    format!("\"{}\"", text.replace('%', "%%"))
}

/// The `.cmd` file that runs a client's shim and, with a login (MongoDB), the script that the
/// client runs first. The password stays out of every command line.
pub fn client_script(
    shim: &Path,
    home: Option<&OsStr>,
    login: Option<(&Path, &str, &str)>,
) -> (String, Option<String>) {
    let mut text = String::from("@echo off\r\n");
    if let Some(home) = home {
        text += &format!("set \"DEVID_HOME={}\"\r\n", home.to_string_lossy().replace('%', "%%"));
    }
    let shim = cmd_quote(&shim.display().to_string());
    let Some((js, user, password)) = login else {
        text += &format!("{shim}\r\n");
        return (text, None);
    };
    let file = js.display().to_string();
    text += &format!("{shim} --shell --file {0}\r\ndel /q {0} 2>nul\r\n", cmd_quote(&file));
    (text, Some(crate::api::mongosh_login(&file, user, password)))
}

/// `devid <args>` with the user's environment as Windows builds it at a login, from the registry:
/// the PATH a new terminal would have, which `devid setup` may have changed since this app
/// started. Windows has no login shell to ask. No console window opens for it.
pub fn devid_in_shell(devid: &Path, args: &[&str]) -> Result<Command, String> {
    let mut cmd = Command::new(devid);
    cmd.args(args).env_clear().envs(devid_daemon::sys::login_environment()?);
    // A test home goes along.
    if let Some(home) = std::env::var_os("DEVID_HOME").filter(|h| !h.is_empty()) {
        cmd.env("DEVID_HOME", home);
    }
    devid_daemon::sys::no_console(&mut cmd);
    Ok(cmd)
}

/// The app binary this process runs, as its creation and last write times. A self-update moves
/// the running file aside and puts a new one at the path, which has new times.
pub fn binary_id() -> Option<(u64, u64)> {
    use std::os::windows::fs::MetadataExt;
    let meta = std::fs::metadata(std::env::current_exe().ok()?).ok()?;
    Some((meta.creation_time(), meta.last_write_time()))
}

/// Names in the session's own namespace: each signed-in user has their own copy of the app.
const MUTEX: PCWSTR = w!("Local\\Devid-App");
const OPEN_EVENT: PCWSTR = w!("Local\\Devid-App-Open");

/// Whether this is the only running copy of the app. A second launch, from the Start menu say,
/// asks the first copy to open its window and ends. A copy that `restart` started waits for the
/// one before it to end (up to 10 s), since that one still holds the mutex.
pub fn first_copy(restarted: bool) -> bool {
    let Ok(mutex) = (unsafe { CreateMutexW(None, true, MUTEX) }) else {
        return true;
    };
    if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
        return true; // kept open, and owned, until this process ends
    }
    if restarted {
        let waited = unsafe { WaitForSingleObject(mutex, 10_000) };
        // Abandoned: the copy before ended without letting go, which is how an exit lets go.
        if waited != WAIT_OBJECT_0 && waited != WAIT_ABANDONED {
            eprintln!("devid-gui: the previous copy did not end; starting anyway");
        }
        return true;
    }
    if let Ok(event) = unsafe { CreateEventW(None, false, false, OPEN_EVENT) } {
        let _ = unsafe { SetEvent(event) };
        let _ = unsafe { CloseHandle(event) };
    }
    let _ = unsafe { CloseHandle(mutex) };
    false
}

/// Calls `open` each time another launch asks this copy to open its window.
pub fn on_open_again(open: impl Fn() + Send + 'static) {
    static STARTED: OnceLock<()> = OnceLock::new();
    if STARTED.set(()).is_err() {
        return;
    }
    let Ok(event) = (unsafe { CreateEventW(None, false, false, OPEN_EVENT) }) else {
        return;
    };
    // A HANDLE is a pointer, which does not cross threads; its number does.
    let raw = event.0 as isize;
    std::thread::spawn(move || {
        let event = HANDLE(raw as *mut _);
        while unsafe { WaitForSingleObject(event, INFINITE) } == WAIT_OBJECT_0 {
            open();
        }
    });
}

/// The app's AppUserModelID (W5b): its Start menu shortcut carries it, and the process says it
/// too, so that the taskbar puts the app's window and a pin of the shortcut on one button, and
/// notifications (W5c) name the app.
pub const APP_ID: &str = devid_daemon::install::APP_LABEL;

/// Gives this process the app's AppUserModelID, before it opens a window.
pub fn set_app_id() {
    let _ = unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(APP_ID)) };
}

/// Writes the Start menu shortcut `link` to this app, with the app's AppUserModelID, as `devid
/// setup` asks (`devid-gui --shortcut <path>`). Windows' shell objects do this; no shell is shown.
pub fn make_shortcut(link: &Path) -> Result<(), String> {
    let app = std::env::current_exe().map_err(|e| e.to_string())?;
    if let Some(dir) = link.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let link = link.to_path_buf();
    on_shell_thread(move || write_shortcut(&app, &link).map_err(|e| format!("{}: {e}", link.display())))?
}

fn write_shortcut(app: &Path, link: &Path) -> windows::core::Result<()> {
    unsafe {
        let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shortcut.SetPath(&HSTRING::from(app.as_os_str()))?;
        if let Some(dir) = app.parent() {
            shortcut.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        }
        shortcut.SetDescription(w!("Local PHP and Node.js sites at .test"))?;
        let store: IPropertyStore = shortcut.cast()?;
        let mut value = PROPVARIANT::default();
        let text = SHStrDupW(&HSTRING::from(APP_ID))?;
        (*value.Anonymous.Anonymous).vt = VT_LPWSTR;
        (*value.Anonymous.Anonymous).Anonymous.pwszVal = text;
        let set = store.SetValue(&PKEY_AppUserModel_ID, &value).and_then(|_| store.Commit());
        // Frees the string, which the variant owns.
        let _ = PropVariantClear(&mut value);
        set?;
        shortcut.cast::<IPersistFile>()?.Save(&HSTRING::from(link.as_os_str()), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_runs_through_its_shim() {
        let (text, js) = client_script(Path::new(r"C:\Users\A B\.devid\bin\psql.exe"), None, None);
        assert_eq!(text, "@echo off\r\n\"C:\\Users\\A B\\.devid\\bin\\psql.exe\"\r\n");
        assert_eq!(js, None);
        let (text, _) = client_script(Path::new(r"C:\t\bin\mysql.exe"), Some(OsStr::new(r"C:\t%x")), None);
        assert_eq!(
            text, "@echo off\r\nset \"DEVID_HOME=C:\\t%%x\"\r\n\"C:\\t\\bin\\mysql.exe\"\r\n",
            "a test home goes along"
        );
    }

    #[test]
    fn mongodb_logs_in_from_a_file_not_the_command_line() {
        let secret = devid_daemon::db::password();
        let (text, js) = client_script(
            Path::new(r"C:\h\bin\mongosh.exe"),
            None,
            Some((Path::new(r"C:\h\run\in.js"), "root", &secret)),
        );
        assert_eq!(
            text,
            "@echo off\r\n\"C:\\h\\bin\\mongosh.exe\" --shell --file \"C:\\h\\run\\in.js\"\r\ndel /q \"C:\\h\\run\\in.js\" 2>nul\r\n"
        );
        assert!(!text.contains(&secret), "the password stays in the login script");
        assert!(js.unwrap().contains(&format!("auth(\"root\", \"{secret}\")")));
    }

    #[test]
    fn quoting_for_cmd_and_windows_terminal() {
        assert_eq!(cmd_quote(r"C:\100%\devid.exe"), "\"C:\\100%%\\devid.exe\"");
        assert_eq!(wt_escape(r"C:\a;b"), r"C:\a\;b");
    }

    #[test]
    fn command_prompt_is_always_a_terminal() {
        let found = found_terminals();
        assert!(found.iter().any(|t| t.kind == Kind::Cmd), "System32's cmd.exe");
        let cmd = found.iter().find(|t| t.kind == Kind::Cmd).unwrap();
        assert_eq!(terminal_name(&cmd.path).as_deref(), Some("Command Prompt"));
        assert_eq!(terminal_name(Path::new(r"C:\Windows\notepad.exe")), None);
    }

    #[test]
    fn the_running_binary_has_an_id() {
        assert!(binary_id().is_some());
    }
}
