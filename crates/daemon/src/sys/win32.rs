//! Windows' own API behind `sys` (D-066, Phase 17 W3b and W3c): the daemon's named pipe, the job
//! objects that hold its children and each user command, process checks, the user's environment,
//! Ctrl+C, php-cgi on a listening socket, PostgreSQL with a restricted token (W4), the TCP and UDP
//! tables, the Root stores, the user's PATH, and W3d's elevated step: UAC and the NRPT rules in the
//! registry. It uses windows-sys and
//! std's portable parts only, so it also type-checks on macOS and Linux, where windows-sys declares
//! the calls without linking them.

use std::{
    collections::BTreeMap,
    ffi::c_void,
    io,
    mem::size_of,
    os::windows::io::AsRawHandle,
    path::Path,
    process::Command,
    ptr::{null, null_mut},
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::{
    Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
    WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, ENDSESSION_LOGOFF, GetMessageW, HWND_BROADCAST, MSG,
        RegisterClassW, SMTO_ABORTIFHUNG, SW_HIDE, SendMessageTimeoutW, TranslateMessage, WM_ENDSESSION,
        WM_QUERYENDSESSION, WM_SETTINGCHANGE, WNDCLASSW, WS_OVERLAPPED,
    },
};
use windows_sys::{
    Win32::{
        Foundation::{
            CloseHandle, DUPLICATE_SAME_ACCESS, DuplicateHandle, ERROR_ACCESS_DENIED, ERROR_BROKEN_PIPE,
            ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, ERROR_INSUFFICIENT_BUFFER, ERROR_IO_PENDING, ERROR_MORE_DATA,
            ERROR_NO_MORE_ITEMS, ERROR_OPERATION_ABORTED, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED,
            ERROR_PIPE_NOT_CONNECTED, GENERIC_ALL, GENERIC_READ, GENERIC_WRITE, GetLastError, HANDLE,
            HANDLE_FLAG_INHERIT, HWND, INVALID_HANDLE_VALUE, LPARAM, LRESULT, LocalFree, STILL_ACTIVE,
            SetHandleInformation, WAIT_OBJECT_0, WAIT_TIMEOUT, WPARAM,
        },
        NetworkManagement::IpHelper::{
            GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCP_STATE_ESTAB, MIB_TCP_STATE_LISTEN, MIB_TCP6ROW_OWNER_PID,
            MIB_TCPROW_OWNER_PID, MIB_UDP6ROW_OWNER_PID, MIB_UDPROW_OWNER_PID, TCP_TABLE_OWNER_PID_ALL,
            UDP_TABLE_OWNER_PID,
        },
        Networking::WinSock::{AF_INET, AF_INET6, POLLRDNORM, WSAPOLLFD, WSAPoll},
        Security::{
            ACL,
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, ConvertStringSidToSidW,
                EXPLICIT_ACCESS_W, GRANT_ACCESS, NO_MULTIPLE_TRUSTEE, SDDL_REVISION_1, SetEntriesInAclW,
                TRUSTEE_IS_SID, TRUSTEE_IS_USER, TRUSTEE_W,
            },
            CreateRestrictedToken,
            Cryptography::{
                CERT_STORE_OPEN_EXISTING_FLAG, CERT_STORE_PROV_SYSTEM_W, CERT_STORE_READONLY_FLAG,
                CERT_SYSTEM_STORE_LOCAL_MACHINE, CertCloseStore, CertEnumCertificatesInStore, CertOpenStore,
                CertOpenSystemStoreW, HCERTSTORE,
            },
            DISABLE_MAX_PRIVILEGE, EqualSid, GetTokenInformation, NO_INHERITANCE, PSECURITY_DESCRIPTOR, PSID,
            SECURITY_ATTRIBUTES, SID_AND_ATTRIBUTES, SetTokenInformation, TOKEN_ADJUST_DEFAULT, TOKEN_ASSIGN_PRIMARY,
            TOKEN_DEFAULT_DACL, TOKEN_DUPLICATE, TOKEN_ELEVATION, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TOKEN_USER,
            TokenDefaultDacl, TokenElevation, TokenElevationType, TokenElevationTypeFull, TokenElevationTypeLimited,
            TokenIntegrityLevel, TokenUser,
        },
        Storage::FileSystem::{
            CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
            ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
        },
        System::{
            Console::{
                CTRL_BREAK_EVENT, CTRL_LOGOFF_EVENT, CTRL_SHUTDOWN_EVENT, GetStdHandle, STD_ERROR_HANDLE,
                STD_OUTPUT_HANDLE, SetConsoleCtrlHandler, SetStdHandle,
            },
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
                TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
            },
            Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock},
            IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
                JOBOBJECT_BASIC_LIMIT_INFORMATION, JOBOBJECT_BASIC_PROCESS_ID_LIST,
                JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicAccountingInformation, JobObjectBasicProcessIdList,
                JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
                TerminateJobObject,
            },
            LibraryLoader::GetModuleHandleW,
            Pipes::{
                CallNamedPipeW, ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeServerProcessId, PIPE_READMODE_BYTE,
                PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, WaitNamedPipeW,
            },
            Registry::{
                HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ, REG_SZ, RRF_NOEXPAND,
                RRF_RT_REG_BINARY, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_MULTI_SZ, RRF_RT_REG_SZ, RegCloseKey,
                RegDeleteKeyValueW, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegSetKeyValueW,
            },
            Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy},
            Threading::{
                CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateEventW,
                CreateProcessAsUserW, CreateProcessW, DETACHED_PROCESS, DeleteProcThreadAttributeList,
                EVENT_MODIFY_STATE, EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcess, GetExitCodeProcess, INFINITE,
                InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST, OpenEventW, OpenProcess,
                OpenProcessToken, OpenThread, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROCESS_INFORMATION,
                PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, QueryFullProcessImageNameW,
                ResumeThread, STARTF_USESTDHANDLES, STARTUPINFOEXW, STARTUPINFOW, SetEvent,
                SetProcessShutdownParameters, THREAD_SUSPEND_RESUME, TerminateProcess, UpdateProcThreadAttribute,
                WaitForSingleObject,
            },
        },
    },
    core::{BOOL, PWSTR},
};

pub use windows_sys::Win32::System::Console::{CTRL_C_EVENT, CTRL_CLOSE_EVENT};

pub mod preshutdown;

/// A handle this process owns, closed when dropped.
struct Handle(HANDLE);

// SAFETY: a kernel object's handle may be used from any thread.
unsafe impl Send for Handle {}
// SAFETY: as above; the calls made on a shared handle (overlapped reads and writes, each with its
// own OVERLAPPED) are safe to make at once.
unsafe impl Sync for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is open and nothing else closes it.
        unsafe { CloseHandle(self.0) };
    }
}

fn os_error(code: u32) -> io::Error {
    io::Error::from_raw_os_error(code as i32)
}

fn last_error() -> io::Error {
    // SAFETY: GetLastError has no preconditions.
    os_error(unsafe { GetLastError() })
}

/// A NUL-terminated UTF-16 string, for ASCII names such as a pipe's.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// The length of a NUL-terminated UTF-16 string, in units.
///
/// # Safety
/// `text` points to a NUL-terminated UTF-16 string.
unsafe fn wide_len(text: *const u16) -> usize {
    let mut len = 0;
    // SAFETY: the caller promises a terminating NUL.
    while unsafe { *text.add(len) } != 0 {
        len += 1;
    }
    len
}

/// # Safety
/// `text` points to a NUL-terminated UTF-16 string.
unsafe fn from_wide(text: *const u16) -> String {
    // SAFETY: the caller promises a terminating NUL.
    let len = unsafe { wide_len(text) };
    // SAFETY: `len` units were just counted.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, len) })
}

/// The pipe for a socket path: `\\.\pipe\devid-` and a hash of the path, so each Devid home, a
/// test's included, has a pipe of its own. Windows paths ignore case and take either slash, and so
/// does the hash.
pub fn pipe_name(path: &Path) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in path.to_string_lossy().to_lowercase().replace('/', "\\").bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!(r"\\.\pipe\devid-{hash:016x}")
}

/// Calls `f` with the user SID of `process`'s token.
fn with_token_user<T>(process: HANDLE, f: impl FnOnce(PSID) -> io::Result<T>) -> io::Result<T> {
    let mut token = null_mut();
    // SAFETY: `token` receives a new handle, owned below.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
        return Err(last_error());
    }
    let token = Handle(token);
    let mut len = 0u32;
    // SAFETY: a size query; it fails and sets `len`.
    unsafe { GetTokenInformation(token.0, TokenUser, null_mut(), 0, &mut len) };
    // u64s keep TOKEN_USER's pointer aligned.
    let mut buf = vec![0u64; (len as usize).div_ceil(8).max(1)];
    // SAFETY: `buf` holds `len` bytes.
    if unsafe { GetTokenInformation(token.0, TokenUser, buf.as_mut_ptr().cast(), len, &mut len) } == 0 {
        return Err(last_error());
    }
    // SAFETY: the call above wrote a TOKEN_USER at the start of `buf`, which outlives `f`.
    let user = unsafe { &*buf.as_ptr().cast::<TOKEN_USER>() };
    f(user.User.Sid)
}

/// This process's user as a string SID, such as `S-1-5-21-…`: the pipe's access list and the
/// logon task name the user by it.
pub fn user_sid() -> io::Result<String> {
    // SAFETY: GetCurrentProcess returns a pseudo handle that needs no closing.
    with_token_user(unsafe { GetCurrentProcess() }, |sid| {
        let mut text: PWSTR = null_mut();
        // SAFETY: `sid` is valid during this call; `text` is freed below.
        if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
            return Err(last_error());
        }
        // SAFETY: ConvertSidToStringSidW wrote a NUL-terminated string.
        let sid = unsafe { from_wide(text) };
        // SAFETY: LocalFree takes what ConvertSidToStringSidW allocated.
        unsafe { LocalFree(text.cast()) };
        Ok(sid)
    })
}

/// An access list that lets only this user open the pipe, or also an elevated administrator.
/// Windows' default one would let any local user read it (W1).
struct OwnerOnly(PSECURITY_DESCRIPTOR);

// SAFETY: the descriptor is written once, in `new`, and only read after.
unsafe impl Send for OwnerOnly {}
// SAFETY: as above.
unsafe impl Sync for OwnerOnly {}

impl OwnerOnly {
    /// `admins` adds the Administrators group, whose members hold it only in an elevated token.
    fn new(admins: bool) -> io::Result<Self> {
        Self::from_sddl(&owner_only_sddl(&user_sid()?, admins))
    }

    /// A descriptor from its SDDL text, for the preshutdown signal's objects (D-068), whose access
    /// lists also name the service's account.
    fn from_sddl(sddl: &str) -> io::Result<Self> {
        let sddl = wide(sddl);
        let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
        // SAFETY: `sddl` is NUL-terminated; the descriptor is freed on drop.
        let made = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        };
        if made == 0 {
            return Err(last_error());
        }
        Ok(Self(descriptor))
    }

    fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0,
            bInheritHandle: 0,
        }
    }
}

/// The access list: protected (`P`, nothing inherited), full access for `sid`, and with `admins` for
/// the Administrators group (`BA`).
fn owner_only_sddl(sid: &str, admins: bool) -> String {
    format!("D:P(A;;GA;;;{sid}){}", if admins { "(A;;GA;;;BA)" } else { "" })
}

impl Drop for OwnerOnly {
    fn drop(&mut self) {
        // SAFETY: LocalFree takes what ConvertStringSecurityDescriptorToSecurityDescriptorW allocated.
        unsafe { LocalFree(self.0) };
    }
}

/// A manual-reset event for one overlapped operation.
fn event() -> io::Result<Handle> {
    // SAFETY: no name and no attributes; the handle is owned by the result.
    let event = unsafe { CreateEventW(null(), 1, 0, null()) };
    if event.is_null() { Err(last_error()) } else { Ok(Handle(event)) }
}

/// Runs one overlapped read or write on `pipe` and waits for it, at most `timeout`. `start` begins
/// the operation with the OVERLAPPED it is given; its buffer must stay valid until this returns,
/// which waits for the operation to end even when it is cancelled.
fn overlapped(
    pipe: &Handle,
    timeout: Option<Duration>,
    start: impl FnOnce(HANDLE, *mut OVERLAPPED) -> BOOL,
) -> io::Result<usize> {
    let event = event()?;
    let mut ov = OVERLAPPED { hEvent: event.0, ..Default::default() };
    if start(pipe.0, &raw mut ov) == 0 {
        // SAFETY: GetLastError has no preconditions.
        let code = unsafe { GetLastError() };
        if code != ERROR_IO_PENDING {
            return Err(os_error(code));
        }
        let ms = timeout.map_or(INFINITE, |t| t.as_millis().clamp(1, u128::from(INFINITE - 1)) as u32);
        // SAFETY: the event is open; the operation signals it when it ends.
        if unsafe { WaitForSingleObject(event.0, ms) } == WAIT_TIMEOUT {
            // SAFETY: cancels only this operation; the wait below lets it end before `ov` goes.
            unsafe { CancelIoEx(pipe.0, &ov) };
        }
    }
    let mut done = 0u32;
    // SAFETY: waits for the operation, so neither `ov` nor the caller's buffer is used after this.
    if unsafe { GetOverlappedResult(pipe.0, &ov, &mut done, 1) } == 0 {
        // SAFETY: GetLastError has no preconditions.
        let code = unsafe { GetLastError() };
        if code == ERROR_OPERATION_ABORTED {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "nothing came through the pipe in time"));
        }
        return Err(os_error(code));
    }
    Ok(done as usize)
}

/// The daemon's end of its named pipe, in place of a Unix socket (D-066). Each accepted
/// connection is a pipe instance of its own.
pub struct Listener {
    name: Vec<u16>,
    owner: OwnerOnly,
    next: Mutex<Option<Handle>>,
}

impl Listener {
    /// Creates the pipe for `path` as its first instance, which fails while another process holds
    /// that name, and writes `path` as a marker: as with a Unix socket's file, it says a daemon
    /// listens, and a crashed one leaves it behind.
    pub fn bind(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::bind_with(path.as_ref(), false)
    }

    /// As `bind`, for the elevated step's report (`sys::run_elevated`): a standard user's UAC
    /// prompt asks for an administrator's name and password, and the step then runs as that
    /// administrator, whom an access list of the user alone kept out (W1 on the VM, 2026-12-13).
    pub fn bind_for_admins(path: impl AsRef<Path>) -> io::Result<Self> {
        Self::bind_with(path.as_ref(), true)
    }

    fn bind_with(path: &Path, admins: bool) -> io::Result<Self> {
        let name = pipe_name(path);
        let listener = Self { name: wide(&name), owner: OwnerOnly::new(admins)?, next: Mutex::new(None) };
        let first = listener.instance(true)?;
        *listener.next.lock().unwrap() = Some(first);
        std::fs::write(path, name)?;
        Ok(listener)
    }

    fn instance(&self, first: bool) -> io::Result<Handle> {
        let attributes = self.owner.attributes();
        let mut mode = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
        if first {
            mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
        }
        // SAFETY: the name is NUL-terminated and the attributes outlive the call.
        let pipe = unsafe {
            CreateNamedPipeW(
                self.name.as_ptr(),
                mode,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                64 * 1024,
                64 * 1024,
                0,
                &attributes,
            )
        };
        if pipe == INVALID_HANDLE_VALUE {
            // SAFETY: GetLastError has no preconditions.
            let code = unsafe { GetLastError() };
            if first && code == ERROR_ACCESS_DENIED {
                return Err(io::Error::new(io::ErrorKind::AddrInUse, "another process holds Devid's pipe"));
            }
            return Err(os_error(code));
        }
        Ok(Handle(pipe))
    }

    /// Waits for the next client.
    pub fn accept(&self) -> io::Result<Stream> {
        let accepted = self.wait_for_client();
        if accepted.is_err() {
            // Whatever failed may fail again at once; do not spin.
            std::thread::sleep(Duration::from_millis(100));
        }
        accepted
    }

    fn wait_for_client(&self) -> io::Result<Stream> {
        let pending = self.next.lock().unwrap().take();
        let pipe = match pending {
            Some(pipe) => pipe,
            None => self.instance(false)?,
        };
        let event = event()?;
        let mut ov = OVERLAPPED { hEvent: event.0, ..Default::default() };
        // SAFETY: `ov` and its event outlive the operation, which is waited for below.
        if unsafe { ConnectNamedPipe(pipe.0, &mut ov) } == 0 {
            // SAFETY: GetLastError has no preconditions.
            match unsafe { GetLastError() } {
                ERROR_PIPE_CONNECTED => {}
                ERROR_IO_PENDING => {
                    let mut unused = 0u32;
                    // SAFETY: waits for the connect started above.
                    if unsafe { GetOverlappedResult(pipe.0, &ov, &mut unused, 1) } == 0 {
                        return Err(last_error());
                    }
                }
                code => return Err(os_error(code)),
            }
        }
        // The next instance before this one is handed over, so a client always finds one.
        *self.next.lock().unwrap() = self.instance(false).ok();
        Ok(Stream::new(pipe))
    }

    pub fn incoming(&self) -> impl Iterator<Item = io::Result<Stream>> {
        std::iter::repeat_with(move || self.accept())
    }
}

struct Shared {
    pipe: Handle,
    read_timeout: Mutex<Option<Duration>>,
}

/// One end of a connection on Devid's named pipe. Clones share the pipe and its read timeout, as
/// clones of a Unix socket do.
pub struct Stream(Arc<Shared>);

impl Stream {
    fn new(pipe: Handle) -> Self {
        Self(Arc::new(Shared { pipe, read_timeout: Mutex::new(None) }))
    }

    /// Connects to the daemon's pipe for `path`, waiting up to 5 s while every instance is busy.
    pub fn connect(path: impl AsRef<Path>) -> io::Result<Self> {
        let name = wide(&pipe_name(path.as_ref()));
        let deadline = Instant::now() + Duration::from_secs(5);
        let pipe = loop {
            // SECURITY_IDENTIFICATION: the server may learn who connects, but cannot act as them.
            // SAFETY: the name is NUL-terminated; the handle is owned below.
            let pipe = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                    null_mut(),
                )
            };
            if pipe != INVALID_HANDLE_VALUE {
                break Handle(pipe);
            }
            // SAFETY: GetLastError has no preconditions.
            let code = unsafe { GetLastError() };
            if code != ERROR_PIPE_BUSY || Instant::now() >= deadline {
                return Err(os_error(code));
            }
            // SAFETY: the name is NUL-terminated.
            unsafe { WaitNamedPipeW(name.as_ptr(), 1000) };
        };
        check_server(&pipe)?;
        Ok(Self::new(pipe))
    }

    pub fn try_clone(&self) -> io::Result<Self> {
        Ok(Self(Arc::clone(&self.0)))
    }

    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        if timeout == Some(Duration::ZERO) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "a zero read timeout"));
        }
        *self.0.read_timeout.lock().unwrap() = timeout;
        Ok(())
    }
}

impl io::Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let timeout = *self.0.read_timeout.lock().unwrap();
        let len = u32::try_from(buf.len()).unwrap_or(u32::MAX);
        let read = overlapped(&self.0.pipe, timeout, |pipe, ov| {
            // SAFETY: `buf` holds `len` bytes and outlives the operation (see `overlapped`).
            unsafe { ReadFile(pipe, buf.as_mut_ptr(), len, null_mut(), ov) }
        });
        match read {
            Err(e) if closed(&e) => Ok(0),
            other => other,
        }
    }
}

/// The other end closed the pipe: the end of the stream, as a socket reads it.
fn closed(e: &io::Error) -> bool {
    e.raw_os_error().is_some_and(|code| code == ERROR_BROKEN_PIPE as i32 || code == ERROR_PIPE_NOT_CONNECTED as i32)
}

impl io::Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let len = u32::try_from(buf.len()).unwrap_or(u32::MAX);
        overlapped(&self.0.pipe, None, |pipe, ov| {
            // SAFETY: `buf` holds `len` bytes and outlives the operation (see `overlapped`).
            unsafe { WriteFile(pipe, buf.as_ptr(), len, null_mut(), ov) }
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The pipe's server must run as this user. While no daemon runs, another user could have made a
/// pipe of that name first; its access list would not stop this client.
fn check_server(pipe: &Handle) -> io::Result<()> {
    let mut pid = 0u32;
    // SAFETY: `pipe` is a connected client end.
    if unsafe { GetNamedPipeServerProcessId(pipe.0, &mut pid) } == 0 {
        return Err(last_error());
    }
    // SAFETY: the handle, if any, is owned below.
    let server = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if server.is_null() {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "cannot tell who serves Devid's pipe"));
    }
    let server = Handle(server);
    let same = with_token_user(server.0, |theirs| {
        // SAFETY: as in `user_sid`.
        with_token_user(unsafe { GetCurrentProcess() }, |ours| {
            // SAFETY: both SIDs are valid during these calls.
            Ok(unsafe { EqualSid(theirs, ours) } != 0)
        })
    })?;
    if same {
        Ok(())
    } else {
        Err(io::Error::new(io::ErrorKind::PermissionDenied, "Devid's pipe belongs to another user"))
    }
}

/// A new job object that ends every process in it when its last handle closes, with `limits` too.
fn kill_on_close_job(limits: JOB_OBJECT_LIMIT) -> io::Result<Handle> {
    // SAFETY: no attributes and no name; the handle is owned below.
    let job = unsafe { CreateJobObjectW(null(), null()) };
    if job.is_null() {
        return Err(last_error());
    }
    let job = Handle(job);
    let info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
        BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION {
            LimitFlags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | limits,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: `info` is the structure that this information class names, with its size.
    let limited = unsafe {
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            (&raw const info).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    };
    if limited == 0 {
        return Err(last_error());
    }
    Ok(job)
}

/// Puts this process in a new job object that ends every process in it when its last handle
/// closes. Children join their parent's job, so no service or command outlives the daemon, even
/// when it is killed (W1). The handle stays open until the process exits.
pub fn contain_children() -> io::Result<()> {
    let job = kill_on_close_job(0)?;
    // SAFETY: both handles are valid; GetCurrentProcess's needs no closing.
    if unsafe { AssignProcessToJobObject(job.0, GetCurrentProcess()) } == 0 {
        return Err(last_error());
    }
    std::mem::forget(job);
    Ok(())
}

/// Runs `cmd` for a shim and returns its exit code. Windows cannot replace the shim's process with
/// the program's, so the shim keeps out of the way until the program ends:
/// - Ctrl+C is the program's to handle: psql cancels a query on it and goes on.
/// - Whoever ends the shim means the program, so a job ends that too. What the program itself
///   starts stays out of the job and may outlive it, as without a shim.
pub fn run_in_place(cmd: &mut Command) -> io::Result<i32> {
    let job = kill_on_close_job(JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK)?;
    let handler: unsafe extern "system" fn(u32) -> BOOL = leave_to_the_program;
    // SAFETY: the handler is a plain function that lives as long as the process.
    unsafe { SetConsoleCtrlHandler(Some(handler), 1) };
    let mut program = cmd.spawn()?;
    // SAFETY: both handles are open. It fails for a program that has already ended, and need not work.
    unsafe { AssignProcessToJobObject(job.0, program.as_raw_handle()) };
    Ok(program.wait()?.code().unwrap_or(1))
}

/// The console sends its events to the shim and to the program. Windows ends a process that returns
/// from any but Ctrl+C and Ctrl+Break, such as the window closing, and the shim's job would take the
/// program along: the shim waits, and ends with the program.
extern "system" fn leave_to_the_program(event: u32) -> BOOL {
    if !matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT) {
        std::thread::sleep(Duration::from_secs(60));
    }
    1
}

/// The jobs of the running user commands, by the pid of each one's first process: the number that
/// `sys::signal_group` and `sys::group_alive` know a command by, as a Unix process group's.
static GROUPS: Mutex<BTreeMap<u32, Arc<Handle>>> = Mutex::new(BTreeMap::new());

fn group_job(pid: u32) -> Option<Arc<Handle>> {
    GROUPS.lock().unwrap().get(&pid).cloned()
}

/// A user command's processes (D-036) in a job of their own, nested in the daemon's, which a stop
/// ends together. Dropping it ends whatever is left, since the job ends its processes when its last
/// handle closes.
pub struct Group {
    pid: u32,
    job: Arc<Handle>,
}

impl Group {
    /// Puts `process`, the caller's child, started suspended, in a new job, then lets it run, so
    /// that even its first child starts inside the job.
    ///
    /// # Safety
    /// `process` is an open handle to process `pid`.
    pub unsafe fn adopt(process: HANDLE, pid: u32) -> io::Result<Self> {
        let job = Arc::new(kill_on_close_job(0)?);
        // SAFETY: the job's handle is open, and the caller promises the process's.
        if unsafe { AssignProcessToJobObject(job.0, process) } == 0 {
            return Err(last_error());
        }
        // On an error the job goes, and the suspended process with it.
        resume(pid)?;
        GROUPS.lock().unwrap().insert(pid, Arc::clone(&job));
        Ok(Self { pid, job })
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        let mut groups = GROUPS.lock().unwrap();
        // A later command may have the same pid, and its own entry.
        if groups.get(&self.pid).is_some_and(|job| Arc::ptr_eq(job, &self.job)) {
            groups.remove(&self.pid);
        }
    }
}

/// Lets process `pid`, started suspended, run: it has one thread so far, its first.
fn resume(pid: u32) -> io::Result<()> {
    // SAFETY: a snapshot of the system's threads; the handle is owned below.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(last_error());
    }
    let snapshot = Handle(snapshot);
    let mut entry = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..Default::default() };
    let mut resumed = false;
    // SAFETY: `entry` carries its size, as the walk requires.
    let mut more = unsafe { Thread32First(snapshot.0, &mut entry) } != 0;
    while more {
        if entry.th32OwnerProcessID == pid {
            // SAFETY: the handle, if any, is owned below.
            let thread = unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID) };
            if thread.is_null() {
                return Err(last_error());
            }
            let thread = Handle(thread);
            // SAFETY: the handle is open with the right to resume the thread.
            if unsafe { ResumeThread(thread.0) } == u32::MAX {
                return Err(last_error());
            }
            resumed = true;
        }
        // SAFETY: as for Thread32First.
        more = unsafe { Thread32Next(snapshot.0, &mut entry) } != 0;
    }
    if resumed { Ok(()) } else { Err(io::Error::new(io::ErrorKind::NotFound, "the new process has no thread")) }
}

/// Ends every process in the job of user command `pid` at once.
pub fn end_group(pid: u32) {
    if let Some(job) = group_job(pid) {
        // SAFETY: the job's handle is open.
        unsafe { TerminateJobObject(job.0, 1) };
    }
}

/// Whether the job of user command `pid` still has a process.
pub fn group_alive(pid: u32) -> bool {
    let Some(job) = group_job(pid) else {
        return false;
    };
    let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
    // SAFETY: `info` is the structure that this information class names, with its size.
    let read = unsafe {
        QueryInformationJobObject(
            job.0,
            JobObjectBasicAccountingInformation,
            (&raw mut info).cast(),
            size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
            null_mut(),
        )
    };
    read != 0 && info.ActiveProcesses > 0
}

/// The pids in the job of user command `pid`, which on-demand's open-connection check matches with
/// the TCP table (W3c); empty for a command Devid does not run, or one with more than 256.
pub fn group_processes(pid: u32) -> Vec<u32> {
    const MAX: usize = 256;
    let Some(job) = group_job(pid) else {
        return Vec::new();
    };
    let header = std::mem::offset_of!(JOBOBJECT_BASIC_PROCESS_ID_LIST, ProcessIdList);
    let bytes = header + MAX * size_of::<usize>();
    let mut buf = vec![0usize; bytes.div_ceil(size_of::<usize>())];
    // SAFETY: `buf` holds `bytes` bytes, aligned for the structure.
    let read = unsafe {
        QueryInformationJobObject(job.0, JobObjectBasicProcessIdList, buf.as_mut_ptr().cast(), bytes as u32, null_mut())
    };
    if read == 0 {
        return Vec::new();
    }
    // SAFETY: the call wrote the structure's counts at the start of `buf`.
    let count = unsafe { (*buf.as_ptr().cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>()).NumberOfProcessIdsInList } as usize;
    // SAFETY: the call wrote `count` pids, at most MAX, after the counts, inside `buf`.
    let ids =
        unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>().add(header).cast::<usize>(), count.min(MAX)) };
    ids.iter().map(|&id| id as u32).collect()
}

/// What a new process of this user gets from the system's and the user's settings, read now, so
/// that a variable set after logon is in it: each name and value in UTF-16. Windows' per-drive
/// folders (`=C:`) are left out.
pub fn user_environment() -> io::Result<Vec<(Vec<u16>, Vec<u16>)>> {
    let mut token = null_mut();
    // SAFETY: GetCurrentProcess's pseudo handle needs no closing; `token` is owned below.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_DUPLICATE, &mut token) } == 0 {
        return Err(last_error());
    }
    let token = Handle(token);
    let mut block: *mut c_void = null_mut();
    // SAFETY: `block` receives a new environment block, freed below; FALSE leaves this process's
    // own variables out.
    if unsafe { CreateEnvironmentBlock(&mut block, token.0, 0) } == 0 {
        return Err(last_error());
    }
    let mut vars = Vec::new();
    let mut at = block.cast::<u16>().cast_const();
    loop {
        // SAFETY: the block is a run of NUL-terminated strings that ends with an empty one.
        let len = unsafe { wide_len(at) };
        if len == 0 {
            break;
        }
        // SAFETY: `len` units were just counted.
        let entry = unsafe { std::slice::from_raw_parts(at, len) };
        let eq = u16::from(b'=');
        if entry[0] != eq
            && let Some(at_eq) = entry.iter().position(|&c| c == eq)
        {
            vars.push((entry[..at_eq].to_vec(), entry[at_eq + 1..].to_vec()));
        }
        // SAFETY: the next string starts after this one's NUL, inside the block.
        at = unsafe { at.add(len + 1) };
    }
    // SAFETY: the block came from CreateEnvironmentBlock and is not used after this.
    unsafe { DestroyEnvironmentBlock(block) };
    Ok(vars)
}

/// The program file of process `pid`, in UTF-16, if this user may read it.
pub fn program_path(pid: u32) -> Option<Vec<u16>> {
    // SAFETY: the handle, if any, is owned below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    let process = Handle(process);
    let mut path = vec![0u16; 32 * 1024];
    let mut len = path.len() as u32;
    // SAFETY: `path` holds `len` units; the call sets `len` to the units it wrote.
    if unsafe { QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut len) } == 0 {
        return None;
    }
    path.truncate(len as usize);
    Some(path)
}

/// Whether this process has a standard error to print to. One the logon task starts has none.
pub fn has_stderr() -> bool {
    // SAFETY: GetStdHandle has no preconditions.
    let handle = unsafe { GetStdHandle(STD_ERROR_HANDLE) };
    !handle.is_null() && handle != INVALID_HANDLE_VALUE
}

/// Makes `file` this process's standard output and error, which std reads at each write and
/// children inherit.
///
/// # Safety
/// `file` is an open handle that nothing closes for the life of the process.
pub unsafe fn print_to(file: HANDLE) -> io::Result<()> {
    // SAFETY: the caller promises an open handle that stays open.
    if unsafe { SetStdHandle(STD_OUTPUT_HANDLE, file) } == 0 || unsafe { SetStdHandle(STD_ERROR_HANDLE, file) } == 0 {
        return Err(last_error());
    }
    Ok(())
}

/// Whether process `pid` runs.
pub fn alive(pid: u32) -> bool {
    // SAFETY: the handle, if any, is owned below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return false;
    }
    let process = Handle(process);
    let mut code = 0u32;
    // SAFETY: the handle is open.
    (unsafe { GetExitCodeProcess(process.0, &mut code) }) != 0 && code == STILL_ACTIVE as u32
}

/// Ends process `pid` at once.
pub fn terminate(pid: u32) {
    // SAFETY: the handle, if any, is owned below.
    let process = unsafe { OpenProcess(PROCESS_TERMINATE, 0, pid) };
    if !process.is_null() {
        let process = Handle(process);
        // SAFETY: the handle is open with the right to end the process.
        unsafe { TerminateProcess(process.0, 1) };
    }
}

/// A process this one started and ends when it chooses (php-cgi in the PHP pool, W3c), or watches
/// (PostgreSQL, started with a restricted token; the daemon that setup starts, `start_alone`).
pub struct Process {
    handle: Handle,
    pub pid: u32,
}

impl Process {
    /// Its exit code once it has exited; None while it runs.
    pub fn exit_code(&self) -> Option<u32> {
        // SAFETY: the handle is open.
        if unsafe { WaitForSingleObject(self.handle.0, 0) } != WAIT_OBJECT_0 {
            return None;
        }
        let mut code = 0u32;
        // SAFETY: as above.
        unsafe { GetExitCodeProcess(self.handle.0, &mut code) };
        Some(code)
    }

    /// Waits for it to exit: its exit code.
    pub fn wait(&self) -> u32 {
        let mut code = 0u32;
        // SAFETY: the handle is open.
        unsafe {
            WaitForSingleObject(self.handle.0, INFINITE);
            GetExitCodeProcess(self.handle.0, &mut code);
        }
        code
    }

    /// Ends it at once and waits up to 5 s for it to be gone.
    pub fn end(&self) {
        // SAFETY: CreateProcess's handle has every right to its process.
        unsafe {
            TerminateProcess(self.handle.0, 1);
            WaitForSingleObject(self.handle.0, 5000);
        }
    }
}

/// Starts `command_line` with listening `socket` as its standard input and no standard output or
/// error, the way php-cgi's own parent starts its children (php-src's `cgi_main.c`): php-cgi then
/// accepts FastCGI connections on that socket. The child inherits the socket and no other handle,
/// gets `environment` and no console.
///
/// `application` (the program's full path) and `command_line` end with a NUL; `environment` is a
/// block of `NAME=value` strings, each ending with a NUL, and one more NUL at the end.
pub fn start_on_socket(
    application: &[u16],
    command_line: Vec<u16>,
    environment: &[u16],
    socket: usize,
) -> io::Result<Process> {
    let handle = socket as HANDLE;
    // SAFETY: the socket is open; only the attribute list below hands it on.
    if unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) } == 0 {
        return Err(last_error());
    }
    let stdio = [handle, INVALID_HANDLE_VALUE, INVALID_HANDLE_VALUE];
    create_process(None, application, command_line, environment, stdio, &[handle])
}

/// Starts `command_line` as `start_on_socket` does, with `input` as its standard input and `output`
/// as its standard output and error, and with this process's token restricted as pg_ctl restricts
/// PostgreSQL's (`src/common/restricted_token.c`): the Administrators and Power Users groups only
/// deny, and no privilege is left but the one every process has. PostgreSQL refuses to run with an
/// administrator's token, which a daemon started from an elevated terminal, or with UAC off, has.
/// The child inherits copies of `input` and `output` and no other handle.
pub fn start_restricted(
    application: &[u16],
    command_line: Vec<u16>,
    environment: &[u16],
    input: HANDLE,
    output: HANDLE,
) -> io::Result<Process> {
    let token = restricted_token()?;
    let input = inheritable_copy(input)?;
    let output = inheritable_copy(output)?;
    let stdio = [input.0, output.0, output.0];
    create_process(Some(&token), application, command_line, environment, stdio, &[input.0, output.0])
}

/// This process's token, with the Administrators and Power Users groups for denying access only
/// and every privilege removed but `SeChangeNotifyPrivilege` (`DISABLE_MAX_PRIVILEGE`).
fn restricted_token() -> io::Result<Handle> {
    let mut token = null_mut();
    // The restricted token gets the same rights: CreateProcessAsUser's, and changing its default DACL.
    let access = TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY | TOKEN_QUERY | TOKEN_ADJUST_DEFAULT;
    // SAFETY: GetCurrentProcess's pseudo handle needs no closing; `token` is owned below.
    if unsafe { OpenProcessToken(GetCurrentProcess(), access, &mut token) } == 0 {
        return Err(last_error());
    }
    let token = Handle(token);
    // BUILTIN\Administrators and BUILTIN\Power Users.
    let admins = Sid::parse("S-1-5-32-544")?;
    let power_users = Sid::parse("S-1-5-32-547")?;
    let disabled =
        [SID_AND_ATTRIBUTES { Sid: admins.0, Attributes: 0 }, SID_AND_ATTRIBUTES { Sid: power_users.0, Attributes: 0 }];
    let mut restricted = null_mut();
    // SAFETY: the SIDs live through the call; no privileges or restricting SIDs are given.
    let made = unsafe {
        CreateRestrictedToken(
            token.0,
            DISABLE_MAX_PRIVILEGE,
            disabled.len() as u32,
            disabled.as_ptr(),
            0,
            null(),
            0,
            null(),
            &mut restricted,
        )
    };
    if made == 0 {
        return Err(last_error());
    }
    let restricted = Handle(restricted);
    add_user_to_default_dacl(&restricted)?;
    Ok(restricted)
}

/// Gives this process's user every right in `token`'s default DACL, as pg_ctl does
/// (`AddUserToTokenDacl`). An elevated administrator's default DACL grants the Administrators group,
/// which only denies in the restricted token, so without this PostgreSQL could not open what it
/// makes itself, such as its shared memory and its backends.
fn add_user_to_default_dacl(token: &Handle) -> io::Result<()> {
    let mut len = 0u32;
    // SAFETY: a size query; it fails and sets `len`.
    unsafe { GetTokenInformation(token.0, TokenDefaultDacl, null_mut(), 0, &mut len) };
    // u64s keep TOKEN_DEFAULT_DACL's pointer aligned.
    let mut buf = vec![0u64; (len as usize).div_ceil(8).max(1)];
    // SAFETY: `buf` holds `len` bytes.
    if unsafe { GetTokenInformation(token.0, TokenDefaultDacl, buf.as_mut_ptr().cast(), len, &mut len) } == 0 {
        return Err(last_error());
    }
    // SAFETY: the call above wrote a TOKEN_DEFAULT_DACL at the start of `buf`, which outlives its use.
    let old = unsafe { &*buf.as_ptr().cast::<TOKEN_DEFAULT_DACL>() }.DefaultDacl;
    // SAFETY: GetCurrentProcess returns a pseudo handle that needs no closing.
    with_token_user(unsafe { GetCurrentProcess() }, |user| {
        let entry = EXPLICIT_ACCESS_W {
            grfAccessPermissions: GENERIC_ALL,
            grfAccessMode: GRANT_ACCESS,
            grfInheritance: NO_INHERITANCE,
            Trustee: TRUSTEE_W {
                pMultipleTrustee: null_mut(),
                MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_USER,
                ptstrName: user.cast(),
            },
        };
        let mut new: *mut ACL = null_mut();
        // SAFETY: `entry`, its SID and the old DACL live through the call; `new` is freed below.
        let code = unsafe { SetEntriesInAclW(1, &entry, old, &mut new) };
        if code != 0 {
            return Err(os_error(code));
        }
        let dacl = TOKEN_DEFAULT_DACL { DefaultDacl: new };
        // SAFETY: `dacl` is the structure this class takes, with its size; the token was made with
        // the rights it needs.
        let set = unsafe {
            SetTokenInformation(
                token.0,
                TokenDefaultDacl,
                (&raw const dacl).cast(),
                size_of::<TOKEN_DEFAULT_DACL>() as u32,
            )
        };
        let result = if set == 0 { Err(last_error()) } else { Ok(()) };
        // SAFETY: SetEntriesInAclW allocated it with LocalAlloc; the token keeps a copy.
        unsafe { LocalFree(new.cast()) };
        result
    })
}

/// A SID from its string form, freed when dropped.
struct Sid(PSID);

impl Sid {
    fn parse(text: &str) -> io::Result<Self> {
        let mut sid = null_mut();
        // SAFETY: the string ends with a NUL; `sid` is freed in Drop.
        if unsafe { ConvertStringSidToSidW(wide(text).as_ptr(), &mut sid) } == 0 {
            return Err(last_error());
        }
        Ok(Self(sid))
    }
}

impl Drop for Sid {
    fn drop(&mut self) {
        // SAFETY: ConvertStringSidToSidW allocated it with LocalAlloc.
        unsafe { LocalFree(self.0) };
    }
}

/// An inheritable copy of `handle`, so that the original stays out of other children's reach.
fn inheritable_copy(handle: HANDLE) -> io::Result<Handle> {
    let mut copy = null_mut();
    // SAFETY: both process handles are this process's pseudo handle; `copy` is owned below.
    let copied = unsafe {
        DuplicateHandle(GetCurrentProcess(), handle, GetCurrentProcess(), &mut copy, 0, 1, DUPLICATE_SAME_ACCESS)
    };
    if copied == 0 {
        return Err(last_error());
    }
    Ok(Handle(copy))
}

/// Creates a process with no console, with `stdio` as its standard input, output and error and
/// `inherited`, which are inheritable, as the only handles it inherits; as this process's user, or
/// with `token`.
fn create_process(
    token: Option<&Handle>,
    application: &[u16],
    mut command_line: Vec<u16>,
    environment: &[u16],
    stdio: [HANDLE; 3],
    inherited: &[HANDLE],
) -> io::Result<Process> {
    let mut size = 0usize;
    // SAFETY: a null list asks for the size a list of one attribute needs; that call fails by design.
    unsafe { InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut size) };
    let mut buffer = vec![0usize; size.div_ceil(size_of::<usize>())];
    let attributes: LPPROC_THREAD_ATTRIBUTE_LIST = buffer.as_mut_ptr().cast();
    // SAFETY: `buffer` has the size asked for and outlives the list.
    if unsafe { InitializeProcThreadAttributeList(attributes, 1, 0, &mut size) } == 0 {
        return Err(last_error());
    }
    let started = (|| {
        // SAFETY: `inherited` outlives the list's use in CreateProcess.
        let updated = unsafe {
            UpdateProcThreadAttribute(
                attributes,
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                inherited.as_ptr().cast(),
                size_of_val(inherited),
                null_mut(),
                null(),
            )
        };
        if updated == 0 {
            return Err(last_error());
        }
        let mut info = STARTUPINFOEXW::default();
        info.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        info.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        [info.StartupInfo.hStdInput, info.StartupInfo.hStdOutput, info.StartupInfo.hStdError] = stdio;
        info.lpAttributeList = attributes;
        // With a token, PostgreSQL: a console without a window, which its backends inherit
        // (`Spec::console`). Without, php-cgi, which starts nothing: no console, no conhost.exe.
        let console = if token.is_some() { CREATE_NO_WINDOW } else { DETACHED_PROCESS };
        let flags = EXTENDED_STARTUPINFO_PRESENT | console | CREATE_UNICODE_ENVIRONMENT;
        let mut process = PROCESS_INFORMATION::default();
        // SAFETY: the strings end with NULs, the environment block with two, and every structure
        // and handle lives through the call.
        let created = unsafe {
            match token {
                None => CreateProcessW(
                    application.as_ptr(),
                    command_line.as_mut_ptr(),
                    null(),
                    null(),
                    1,
                    flags,
                    environment.as_ptr().cast(),
                    null(),
                    &info.StartupInfo,
                    &mut process,
                ),
                // A restricted copy of this process's own token needs no privilege to assign.
                Some(token) => CreateProcessAsUserW(
                    token.0,
                    application.as_ptr(),
                    command_line.as_mut_ptr(),
                    null(),
                    null(),
                    1,
                    flags,
                    environment.as_ptr().cast(),
                    null(),
                    &info.StartupInfo,
                    &mut process,
                ),
            }
        };
        if created == 0 {
            return Err(last_error());
        }
        drop(Handle(process.hThread));
        Ok(Process { handle: Handle(process.hProcess), pid: process.dwProcessId })
    })();
    // SAFETY: the list was initialised above and is no longer used.
    unsafe { DeleteProcThreadAttributeList(attributes) };
    started
}

/// Starts the daemon where Task Scheduler does not (D-068), as a process that outlives this one:
/// `command_line` outside this process's job, which may end it along with a terminal or an SSH
/// session, with `environment`, in the folder `directory` and with no console. Where the job lets
/// nothing leave it, that is `PermissionDenied`.
///
/// It inherits no handle, not even its standard ones. std's `Command` passes on every inheritable
/// one, and the desktop app, which reads `devid self-update`'s output to its end, would then wait for
/// as long as the daemon runs.
///
/// An administrator's elevated process starts it without those rights, as Task Scheduler would, so
/// that the sites do not get them. An account with a single token, such as the built-in Administrator
/// or any administrator with UAC off, runs all of its programs with that one.
pub fn start_alone(
    application: &[u16],
    command_line: Vec<u16>,
    environment: &[u16],
    directory: &[u16],
) -> io::Result<Process> {
    let token = if elevation_type()? == TokenElevationTypeFull { Some(unelevated_token()?) } else { None };
    start_alone_as(token.as_ref(), application, command_line, environment, directory)
}

/// `start_alone` as this process's user, or with `token`, a restricted copy of its own.
fn start_alone_as(
    token: Option<&Handle>,
    application: &[u16],
    mut command_line: Vec<u16>,
    environment: &[u16],
    directory: &[u16],
) -> io::Result<Process> {
    if token.is_some() {
        // The new process gets a copy of the token, an object with this process's default DACL, which
        // grants an elevated administrator's user nothing. The user's programs from another logon,
        // such as the desktop app when this runs over SSH, must read it: whose daemon it is
        // (`check_server`).
        add_user_to_default_dacl(&own_token(TOKEN_QUERY | TOKEN_ADJUST_DEFAULT)?)?;
    }
    let info = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let flags = CREATE_BREAKAWAY_FROM_JOB | DETACHED_PROCESS | CREATE_UNICODE_ENVIRONMENT;
    let mut process = PROCESS_INFORMATION::default();
    // SAFETY: the strings end with NULs, the environment block with two, and everything lives
    // through the call. The 0 is bInheritHandles.
    let created = unsafe {
        match token {
            None => CreateProcessW(
                application.as_ptr(),
                command_line.as_mut_ptr(),
                null(),
                null(),
                0,
                flags,
                environment.as_ptr().cast(),
                directory.as_ptr(),
                &info,
                &mut process,
            ),
            // Such a token needs no privilege to assign.
            Some(token) => CreateProcessAsUserW(
                token.0,
                application.as_ptr(),
                command_line.as_mut_ptr(),
                null(),
                null(),
                0,
                flags,
                environment.as_ptr().cast(),
                directory.as_ptr(),
                &info,
                &mut process,
            ),
        }
    };
    if created == 0 {
        return Err(last_error());
    }
    drop(Handle(process.hThread));
    Ok(Process { handle: Handle(process.hProcess), pid: process.dwProcessId })
}

/// `restricted_token` at medium integrity: an elevated administrator's token with the rights of the
/// programs they start without UAC's prompt.
fn unelevated_token() -> io::Result<Handle> {
    let token = restricted_token()?;
    // Mandatory Label\Medium Mandatory Level.
    let medium = Sid::parse("S-1-16-8192")?;
    const SE_GROUP_INTEGRITY: u32 = 0x20;
    let label = TOKEN_MANDATORY_LABEL { Label: SID_AND_ATTRIBUTES { Sid: medium.0, Attributes: SE_GROUP_INTEGRITY } };
    // SAFETY: `label` is the structure this class takes, with its size, and its SID lives through the
    // call; the token was made with the right to change its defaults, which includes its integrity.
    let set = unsafe {
        SetTokenInformation(
            token.0,
            TokenIntegrityLevel,
            (&raw const label).cast(),
            size_of::<TOKEN_MANDATORY_LABEL>() as u32,
        )
    };
    if set == 0 {
        return Err(last_error());
    }
    Ok(token)
}

/// Whether a connection waits to be accepted on listening `socket`, waiting up to `timeout` for one.
pub fn connection_waits(socket: usize, timeout: Duration) -> io::Result<bool> {
    let mut entry = WSAPOLLFD { fd: socket, events: POLLRDNORM, revents: 0 };
    let millis = timeout.as_millis().min(i32::MAX as u128) as i32;
    // SAFETY: one valid entry; Winsock is started, since std made the socket.
    let ready = unsafe { WSAPoll(&mut entry, 1, millis) };
    if ready < 0 {
        return Err(last_error());
    }
    Ok(ready > 0 && entry.revents & POLLRDNORM != 0)
}

/// One IPv4 TCP connection or listener, with the process that owns it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TcpEntry {
    pub established: bool,
    pub listening: bool,
    pub local_port: u16,
    pub remote_port: u16,
    pub pid: u32,
}

/// The TCP table, IPv4 and IPv6. A connection accepted on a socket that another process created is
/// owned by that creator (W1, question 2).
pub fn tcp_table() -> io::Result<Vec<TcpEntry>> {
    let mut entries = tcp_rows(AF_INET)?;
    entries.extend(tcp_rows(AF_INET6)?);
    Ok(entries)
}

/// One family's table. Its rows are u32s: an IPv4 row is state, local address and port, remote
/// address and port, and pid; an IPv6 row has 16-byte addresses with a scope after each, and the
/// state after the remote port.
fn tcp_rows(family: u16) -> io::Result<Vec<TcpEntry>> {
    // (u32s in a row, then the state's, local port's, remote port's and pid's places in it)
    let (row, state, local, remote, pid) = match family {
        AF_INET => (size_of::<MIB_TCPROW_OWNER_PID>() / 4, 0, 2, 4, 5),
        _ => (size_of::<MIB_TCP6ROW_OWNER_PID>() / 4, 12, 5, 11, 13),
    };
    let rows = owner_table(row, |table, size| {
        // SAFETY: `table` holds `size` bytes, aligned for the table's fields.
        unsafe { GetExtendedTcpTable(table, size, 0, family as u32, TCP_TABLE_OWNER_PID_ALL, 0) }
    })?;
    Ok(rows
        .chunks_exact(row)
        .map(|r| TcpEntry {
            established: r[state] == MIB_TCP_STATE_ESTAB as u32,
            listening: r[state] == MIB_TCP_STATE_LISTEN as u32,
            local_port: table_port(r[local]),
            remote_port: table_port(r[remote]),
            pid: r[pid],
        })
        .collect())
}

/// A port as the tables keep it: in network order, in the low 16 bits.
fn table_port(raw: u32) -> u16 {
    u16::from_be((raw & 0xffff) as u16)
}

/// The rows of a table that `read` fills, as GetExtendedTcpTable and GetExtendedUdpTable do: a
/// count, then rows of `row` u32s each.
fn owner_table(row: usize, mut read: impl FnMut(*mut c_void, &mut u32) -> u32) -> io::Result<Vec<u32>> {
    let mut size = 0u32;
    loop {
        // u32 units: the table is a count followed by its rows.
        let mut table = vec![0u32; (size as usize).div_ceil(4).max(1)];
        let code = read(table.as_mut_ptr().cast(), &mut size);
        if code == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if code != 0 {
            return Err(os_error(code));
        }
        let count = table[0] as usize;
        if 1 + count * row > table.len() {
            return Err(io::Error::other("the table is shorter than its count"));
        }
        table.truncate(1 + count * row);
        table.remove(0);
        return Ok(table);
    }
}

/// The processes with a UDP socket on local port `port` that keeps Devid's DNS, on 127.0.0.1, from
/// it: one on 127.0.0.1, or on every address (0.0.0.0, or `::`, which may take IPv4 too). One on
/// another address is no clash: dockerd holds 53 on its own network's gateway on GitHub's Windows
/// runners, where Devid's DNS answers on 127.0.0.1 all the same.
pub fn udp_owners(port: u16) -> io::Result<Vec<u32>> {
    let mut pids = Vec::new();
    for family in [AF_INET, AF_INET6] {
        // (u32s in a row, then the local port's and pid's places in it; the address comes first)
        let (row, local, pid) = match family {
            AF_INET => (size_of::<MIB_UDPROW_OWNER_PID>() / 4, 1, 2),
            _ => (size_of::<MIB_UDP6ROW_OWNER_PID>() / 4, 5, 6),
        };
        let rows = owner_table(row, |table, size| {
            // SAFETY: `table` holds `size` bytes, aligned for the table's fields.
            unsafe { GetExtendedUdpTable(table, size, 0, family as u32, UDP_TABLE_OWNER_PID, 0) }
        })?;
        pids.extend(
            rows.chunks_exact(row)
                .filter(|r| table_port(r[local]) == port && clashes_with_loopback(&r[..local]))
                .map(|r| r[pid]),
        );
    }
    Ok(pids)
}

/// Whether a UDP table row's local address, as its u32s in memory (one for IPv4; four, then the
/// scope, for IPv6), takes 127.0.0.1: 127.0.0.1 itself, 0.0.0.0, or `::`.
fn clashes_with_loopback(address: &[u32]) -> bool {
    match address {
        [v4] => matches!(v4.to_ne_bytes(), [0, 0, 0, 0] | [127, 0, 0, 1]),
        [a, b, c, d, ..] => [a, b, c, d].iter().all(|w| **w == 0),
        _ => true,
    }
}

/// The certificates of the Root store, in DER: the user's and, through it, the machine's.
pub fn root_certificates() -> io::Result<Vec<Vec<u8>>> {
    let name = wide("ROOT");
    // SAFETY: no provider; the name ends with a NUL.
    let store = unsafe { CertOpenSystemStoreW(0, name.as_ptr()) };
    if store.is_null() {
        return Err(last_error());
    }
    Ok(store_certificates(store))
}

/// Whether the machine's own Root store holds `der`, where the elevated step puts the Devid CA
/// (D-066). It opens the store read-only, which needs no administrator.
pub fn machine_root_has(der: &[u8]) -> io::Result<bool> {
    let name = wide("ROOT");
    let flags = CERT_SYSTEM_STORE_LOCAL_MACHINE | CERT_STORE_READONLY_FLAG | CERT_STORE_OPEN_EXISTING_FLAG;
    // SAFETY: the system store provider takes the store's NUL-terminated name.
    let store = unsafe { CertOpenStore(CERT_STORE_PROV_SYSTEM_W, 0, 0, flags, name.as_ptr().cast()) };
    if store.is_null() {
        return Err(last_error());
    }
    Ok(store_certificates(store).iter().any(|cert| cert == der))
}

/// Every certificate in `store`, in DER. The store is closed after.
fn store_certificates(store: HCERTSTORE) -> Vec<Vec<u8>> {
    let mut found = Vec::new();
    let mut cert = null_mut();
    loop {
        // SAFETY: the store is open; the previous context, if any, came from it and is freed here.
        cert = unsafe { CertEnumCertificatesInStore(store, cert) };
        if cert.is_null() {
            break;
        }
        // SAFETY: a context from the store, valid until the next call.
        let context = unsafe { &*cert };
        // SAFETY: the encoded certificate has the length the context gives.
        found.push(
            unsafe { std::slice::from_raw_parts(context.pbCertEncoded, context.cbCertEncoded as usize) }.to_vec(),
        );
    }
    // SAFETY: the store is open and nothing from it is used after.
    unsafe { CertCloseStore(store, 0) };
    found
}

/// Whether this process runs elevated: with an administrator's full token, as after UAC's prompt,
/// or as any administrator where UAC is off, as on GitHub's runners.
pub fn is_elevated() -> bool {
    let mut token = null_mut();
    // SAFETY: GetCurrentProcess's pseudo handle needs no closing; `token` is owned below.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return false;
    }
    let token = Handle(token);
    let mut elevation = TOKEN_ELEVATION::default();
    let mut len = 0u32;
    // SAFETY: `elevation` is the structure this class writes, of the size given.
    let read = unsafe {
        GetTokenInformation(
            token.0,
            TokenElevation,
            (&raw mut elevation).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
    };
    read != 0 && elevation.TokenIsElevated != 0
}

/// Whether this process has an administrator's filtered token: UAC's prompt would elevate this
/// same account.
pub fn is_filtered_admin() -> bool {
    elevation_type().is_ok_and(|kind| kind == TokenElevationTypeLimited)
}

/// Which token this process has of the two UAC gives an administrator: the whole one
/// (TokenElevationTypeFull) or the filtered one (TokenElevationTypeLimited). A standard account and
/// an administrator without UAC have one token (TokenElevationTypeDefault).
fn elevation_type() -> io::Result<i32> {
    let token = own_token(TOKEN_QUERY)?;
    let mut kind = 0i32;
    let mut len = 0u32;
    // SAFETY: TokenElevationType writes a TOKEN_ELEVATION_TYPE, an i32, of the size given.
    let read = unsafe {
        GetTokenInformation(token.0, TokenElevationType, (&raw mut kind).cast(), size_of::<i32>() as u32, &mut len)
    };
    if read == 0 { Err(last_error()) } else { Ok(kind) }
}

/// This process's token, open for `access`.
fn own_token(access: u32) -> io::Result<Handle> {
    let mut token = null_mut();
    // SAFETY: GetCurrentProcess's pseudo handle needs no closing; `token` is owned by the result.
    if unsafe { OpenProcessToken(GetCurrentProcess(), access, &mut token) } == 0 {
        return Err(last_error());
    }
    Ok(Handle(token))
}

/// Starts `program` with `parameters`, one NUL-terminated command line without the program, as an
/// administrator through UAC's prompt, with no window, and waits for it to end: its exit code. A
/// declined prompt is `PermissionDenied`.
pub fn run_as_admin(program: &[u16], parameters: &[u16]) -> io::Result<u32> {
    let verb = wide("runas");
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: verb.as_ptr(),
        lpFile: program.as_ptr(),
        lpParameters: parameters.as_ptr(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    // SAFETY: the strings end with NULs and outlive the call; the process handle is owned below.
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        // SAFETY: GetLastError has no preconditions.
        return Err(match unsafe { GetLastError() } {
            ERROR_CANCELLED => io::Error::new(io::ErrorKind::PermissionDenied, "the administrator prompt was declined"),
            code => os_error(code),
        });
    }
    if info.hProcess.is_null() {
        return Err(io::Error::other("UAC started no process"));
    }
    let process = Handle(info.hProcess);
    // SAFETY: the handle is open.
    unsafe { WaitForSingleObject(process.0, INFINITE) };
    let mut code = 0u32;
    // SAFETY: the handle is open.
    if unsafe { GetExitCodeProcess(process.0, &mut code) } == 0 {
        return Err(last_error());
    }
    Ok(code)
}

/// One NRPT rule as the registry keeps it: the namespaces it covers (`.test`), its DNS servers, and
/// its comment, by which Devid knows its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NrptRule {
    pub namespaces: Vec<String>,
    pub servers: Vec<String>,
    pub comment: String,
}

/// Where `Add-DnsClientNrptRule` keeps the local rules, under HKEY_LOCAL_MACHINE.
pub const LOCAL_NRPT: &str = r"SYSTEM\CurrentControlSet\Services\Dnscache\Parameters\DnsPolicyConfig";
/// Where a domain's Group Policy puts its rules, which replace the local ones once there are any.
pub const POLICY_NRPT: &str = r"SOFTWARE\Policies\Microsoft\Windows NT\DNSClient\DnsPolicyConfig";

/// A registry key this process opened, closed when dropped.
struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the key is open and nothing else closes it.
        unsafe { RegCloseKey(self.0) };
    }
}

/// The NRPT rules under `HKEY_LOCAL_MACHINE\<path>` (`LOCAL_NRPT` or `POLICY_NRPT`), one subkey each.
/// Any user may read them.
pub fn nrpt_rules(path: &str) -> io::Result<Vec<NrptRule>> {
    let mut key = null_mut();
    // SAFETY: the path ends with a NUL; `key` is owned below.
    match unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, wide(path).as_ptr(), 0, KEY_READ, &mut key) } {
        0 => {}
        ERROR_FILE_NOT_FOUND => return Ok(Vec::new()),
        code => return Err(os_error(code)),
    }
    let key = Key(key);
    let mut rules = Vec::new();
    for index in 0.. {
        // A key's name has at most 255 units.
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        // SAFETY: `name` holds `len` units; the call sets `len` to those it wrote.
        let code = unsafe {
            RegEnumKeyExW(key.0, index, name.as_mut_ptr(), &mut len, null(), null_mut(), null_mut(), null_mut())
        };
        match code {
            0 => {}
            ERROR_NO_MORE_ITEMS => break,
            code => return Err(os_error(code)),
        }
        let rule: Vec<u16> = name[..len as usize].iter().copied().chain(Some(0)).collect();
        let text = |value: &str| -> io::Result<Vec<String>> {
            let data = registry_value(key.0, &rule, value, RRF_RT_REG_SZ | RRF_RT_REG_MULTI_SZ)?.unwrap_or_default();
            Ok(data.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect())
        };
        rules.push(NrptRule {
            namespaces: text("Name")?,
            servers: text("GenericDNSServers")?
                .iter()
                .flat_map(|s| s.split(';').map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect(),
            comment: text("Comment")?.join(" "),
        });
    }
    Ok(rules)
}

struct Stop {
    event: Mutex<Option<u32>>,
    arrived: Condvar,
    /// Set by `stopped` once the daemon has stopped its services.
    done: Mutex<bool>,
    finished: Condvar,
}

static STOP: Stop =
    Stop { event: Mutex::new(None), arrived: Condvar::new(), done: Mutex::new(false), finished: Condvar::new() };

/// How long the end of a session waits for the daemon's stop, the databases' own shutdown included.
/// Windows shows "Devid is stopping its servers" meanwhile, and the user may sign out anyway.
const SESSION_STOP_WAIT: Duration = Duration::from_secs(20);

/// The hidden window's class, which gets the session's end.
const SESSION_WINDOW_CLASS: &str = "DevidSessionEnd";

fn stop_event(event: u32) {
    if let Ok(mut stop) = STOP.event.lock() {
        stop.get_or_insert(event);
        STOP.arrived.notify_all();
    }
}

/// Waits until `stopped` is called, or `limit` passes; true if it was called.
fn wait_stopped(limit: Duration) -> bool {
    let Ok(done) = STOP.done.lock() else { return false };
    STOP.finished.wait_timeout_while(done, limit, |done| !*done).is_ok_and(|(done, _)| *done)
}

/// Ctrl+C, Ctrl+Break, the console closing, log-off and shutdown. Windows ends the process when
/// this returns from the last three, so it gives the stop a few seconds first; the job ends
/// whatever is left.
extern "system" fn on_console_event(event: u32) -> BOOL {
    stop_event(event);
    if event != CTRL_C_EVENT && event != CTRL_BREAK_EVENT {
        wait_stopped(Duration::from_secs(4));
    }
    1
}

/// The session's end, for a process without a console: the logon task's daemon. Windows sends
/// `WM_QUERYENDSESSION` and then `WM_ENDSESSION` to every top-level window, hidden ones included,
/// and ends the process once `WM_ENDSESSION` returns; a console's handler never hears of it. So the
/// stop runs, and the window answers once it is done: the databases shut down instead of being
/// killed (W1 on the VM, phase-17.md).
unsafe extern "system" fn on_window_message(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_QUERYENDSESSION => {
            let reason = wide("Devid is stopping its servers");
            // SAFETY: our own window and a NUL-terminated string.
            unsafe { ShutdownBlockReasonCreate(window, reason.as_ptr()) };
            1
        }
        WM_ENDSESSION => {
            if wparam != 0 {
                let logoff = (lparam as u32) & ENDSESSION_LOGOFF != 0;
                crate::timing::stop_begins();
                crate::timing::stop_mark(if logoff { "the session ends (sign-out)" } else { "the session ends" });
                stop_event(if logoff { CTRL_LOGOFF_EVENT } else { CTRL_SHUTDOWN_EVENT });
                if !wait_stopped(SESSION_STOP_WAIT) {
                    crate::timing::stop_mark("Windows goes on before the stop is done");
                }
            }
            // SAFETY: as above; the session goes on when `wparam` is 0.
            unsafe { ShutdownBlockReasonDestroy(window) };
            0
        }
        // SAFETY: the arguments Windows passed in.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

/// Opens the hidden window that gets the session's end, owned by this thread, which must then
/// dispatch its messages (`dispatch_messages`).
fn open_session_window() -> io::Result<HWND> {
    let class = wide(SESSION_WINDOW_CLASS);
    // SAFETY: a null name asks for this program's own module.
    let instance = unsafe { GetModuleHandleW(null()) };
    let window_class = WNDCLASSW {
        style: 0,
        lpfnWndProc: Some(on_window_message),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: instance,
        hIcon: null_mut(),
        hCursor: null_mut(),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: class.as_ptr(),
    };
    // SAFETY: a filled-in class whose strings outlive the call. A second registration in this
    // process (a test) fails with "class already exists", which is no problem.
    unsafe { RegisterClassW(&window_class) };
    let title = wide("Devid");
    // SAFETY: the class above, a NUL-terminated title, and no parent: a top-level window, never shown.
    let window = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() { Err(io::Error::last_os_error()) } else { Ok(window) }
}

/// Dispatches this thread's window messages until its message queue ends.
fn dispatch_messages() {
    // SAFETY: a zeroed MSG is a valid out value for GetMessageW.
    let mut message: MSG = unsafe { std::mem::zeroed() };
    // SAFETY: a valid MSG; null asks for every window of this thread. -1 is an error.
    while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
        // SAFETY: the message GetMessageW filled in.
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

/// The daemon's shutdown level: the top of the range for applications that end first (0x300 to
/// 0x3FF). At a sign-out or shutdown Windows goes through a session's processes from the highest
/// level down, and ends a process without a window or a console when its turn comes. php-cgi,
/// MySQL and PostgreSQL keep the default 0x280, so at the same level as the daemon they could be
/// ended before its hidden window heard of the session's end (on the VM, 2026-12-18: the databases
/// never logged a shutdown). Above them, the daemon stops them first.
const SHUTDOWN_LEVEL: u32 = 0x3FF;

/// Asks Windows to tell this process of a session's end before the processes it starts.
fn end_before_children() -> io::Result<()> {
    // SAFETY: plain values; no flags.
    if unsafe { SetProcessShutdownParameters(SHUTDOWN_LEVEL, 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Sets the named event `name`, looked up in this session's namespace as the program that made it.
pub fn set_named_event(name: &str) -> io::Result<()> {
    let wide_name = wide(name);
    // SAFETY: a NUL-terminated name; the handle is closed when dropped.
    let event = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, wide_name.as_ptr()) };
    if event.is_null() {
        return Err(io::Error::last_os_error());
    }
    let event = Handle(event);
    // SAFETY: an event handle opened with EVENT_MODIFY_STATE.
    if unsafe { SetEvent(event.0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Writes `byte` to the named pipe `name` and reads one byte back, waiting up to a second for it.
pub fn call_pipe(name: &str, byte: u8) -> io::Result<()> {
    let wide_name = wide(name);
    let mut answer = 0u8;
    let mut read = 0u32;
    // SAFETY: a NUL-terminated name and one-byte buffers that outlive the call.
    let ok = unsafe {
        CallNamedPipeW(
            wide_name.as_ptr(),
            (&byte as *const u8).cast(),
            1,
            (&mut answer as *mut u8).cast(),
            1,
            &mut read,
            1000,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Sends the console's stop events, the session's end, and the PC's shutdown (the preshutdown
/// service's signal, D-068) to `wait_stop_event` from now on.
pub fn catch_stop_events() {
    let handler: unsafe extern "system" fn(u32) -> BOOL = on_console_event;
    // SAFETY: the handler is a plain function that lives as long as the process.
    unsafe { SetConsoleCtrlHandler(Some(handler), 1) };
    if let Err(e) = end_before_children() {
        eprintln!("devid: Windows may end the databases before the daemon at sign-out: {e}");
    }
    std::thread::spawn(|| match open_session_window() {
        Ok(_) => dispatch_messages(),
        Err(e) => eprintln!("devid: the databases may not stop cleanly at sign-out: {e}"),
    });
    std::thread::spawn(preshutdown::watch);
}

/// Waits for a stop event and returns it (a `CTRL_*_EVENT`).
pub fn wait_stop_event() -> u32 {
    let mut stop = STOP.event.lock().unwrap();
    loop {
        if let Some(event) = *stop {
            return event;
        }
        stop = STOP.arrived.wait(stop).unwrap();
    }
}

/// The daemon has stopped its services: a session that is ending may end now.
pub fn stopped() {
    if let Ok(mut done) = STOP.done.lock() {
        *done = true;
        STOP.finished.notify_all();
    }
}

/// A value of `HKEY_CURRENT_USER\Environment` as stored, its `%VAR%`s unexpanded; None if there is
/// none. Windows builds a new process's PATH from the machine's `Path` and then this one.
pub fn user_environment_value(name: &str) -> io::Result<Option<Vec<u16>>> {
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    registry_value(HKEY_CURRENT_USER, &wide("Environment"), name, flags)
}

/// Value `name` of `key\<subkey>` as stored, of the types `flags` allows; None if there is none. Its
/// trailing NULs are dropped; a REG_MULTI_SZ keeps the NULs between its strings.
fn registry_value(key: HKEY, subkey: &[u16], name: &str, flags: u32) -> io::Result<Option<Vec<u16>>> {
    Ok(registry_bytes(key, subkey, name, flags)?.map(|bytes| {
        let mut data: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        while data.last() == Some(&0) {
            data.pop();
        }
        data
    }))
}

/// The bytes of value `name` of `key\<subkey>`, of the types `flags` allows; None if there is none.
fn registry_bytes(key: HKEY, subkey: &[u16], name: &str, flags: u32) -> io::Result<Option<Vec<u8>>> {
    let value = wide(name);
    loop {
        let mut size = 0u32;
        // SAFETY: no buffer: the call reports the size; the strings end with NULs.
        let code =
            unsafe { RegGetValueW(key, subkey.as_ptr(), value.as_ptr(), flags, null_mut(), null_mut(), &mut size) };
        if code == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        if code != 0 {
            return Err(os_error(code));
        }
        let mut data = vec![0u8; size as usize];
        let mut bytes = size;
        // SAFETY: `data` holds `bytes` bytes.
        let code = unsafe {
            RegGetValueW(key, subkey.as_ptr(), value.as_ptr(), flags, null_mut(), data.as_mut_ptr().cast(), &mut bytes)
        };
        if code == ERROR_MORE_DATA {
            // It grew in between.
            continue;
        }
        if code != 0 {
            return Err(os_error(code));
        }
        data.truncate(bytes as usize);
        return Ok(Some(data));
    }
}

/// Deletes a value of `HKEY_CURRENT_USER\Environment`, if it is there.
pub fn remove_user_environment_value(name: &str) -> io::Result<()> {
    remove_user_value("Environment", name)
}

/// A string value of `HKEY_CURRENT_USER\<subkey>` (REG_SZ or REG_EXPAND_SZ, unexpanded); None if
/// there is none.
pub fn user_string(subkey: &str, name: &str) -> io::Result<Option<Vec<u16>>> {
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    registry_value(HKEY_CURRENT_USER, &wide(subkey), name, flags)
}

/// A REG_BINARY value of `HKEY_CURRENT_USER\<subkey>`; None if there is none.
pub fn user_binary(subkey: &str, name: &str) -> io::Result<Option<Vec<u8>>> {
    registry_bytes(HKEY_CURRENT_USER, &wide(subkey), name, RRF_RT_REG_BINARY)
}

/// Writes `HKEY_CURRENT_USER\<subkey>\<name>` as REG_SZ, making the key if it is not there.
pub fn set_user_string(subkey: &str, name: &str, value: &[u16]) -> io::Result<()> {
    let (key, name) = (wide(subkey), wide(name));
    let data: Vec<u16> = value.iter().copied().chain(Some(0)).collect();
    // SAFETY: the strings end with NULs, and `data` holds the size given.
    let code = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            data.as_ptr().cast(),
            (data.len() * 2) as u32,
        )
    };
    if code != 0 { Err(os_error(code)) } else { Ok(()) }
}

/// Deletes a value of `HKEY_CURRENT_USER\<subkey>`, if it is there.
pub fn remove_user_value(subkey: &str, name: &str) -> io::Result<()> {
    let (key, name) = (wide(subkey), wide(name));
    // SAFETY: both strings end with NULs.
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) } {
        0 | ERROR_FILE_NOT_FOUND => Ok(()),
        code => Err(os_error(code)),
    }
}

/// Every running process's ID, from a snapshot of the system's processes.
pub fn process_ids() -> io::Result<Vec<u32>> {
    // SAFETY: a snapshot of the system's processes; the handle is owned below.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(last_error());
    }
    let snapshot = Handle(snapshot);
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut pids = Vec::new();
    // SAFETY: `entry` carries its size, as the walk requires.
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) } != 0;
    while more {
        pids.push(entry.th32ProcessID);
        // SAFETY: as for Process32FirstW.
        more = unsafe { Process32NextW(snapshot.0, &mut entry) } != 0;
    }
    Ok(pids)
}

/// Writes `HKEY_CURRENT_USER\Environment\<name>` as REG_EXPAND_SZ, as Windows' own editor keeps
/// PATH, then tells running programs that the environment changed, so that Explorer, and the
/// terminals it starts from then on, read it again.
pub fn set_user_environment_value(name: &str, value: &[u16]) -> io::Result<()> {
    let (key, name) = (wide("Environment"), wide(name));
    let data: Vec<u16> = value.iter().copied().chain(Some(0)).collect();
    // SAFETY: the strings end with NULs, and `data` holds the size given.
    let code = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_EXPAND_SZ,
            data.as_ptr().cast(),
            (data.len() * 2) as u32,
        )
    };
    if code != 0 {
        return Err(os_error(code));
    }
    let what = wide("Environment");
    let mut result = 0usize;
    // SAFETY: a broadcast with a NUL-terminated string; windows that hang are skipped after 5 s.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            what.as_ptr() as isize,
            SMTO_ABORTIFHUNG,
            5000,
            &mut result,
        )
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use windows_sys::Win32::System::JobObjects::JOB_OBJECT_LIMIT_BREAKAWAY_OK;

    /// A database's stop without a new process: the named event MySQL waits on is set, and a pipe
    /// that answers as PostgreSQL's signal pipe gets the byte.
    #[test]
    fn a_database_is_asked_to_stop_without_a_process() {
        let name = format!("devid-test-{}_shutdown", std::process::id());
        let wide_name = wide(&name);
        // SAFETY: a NUL-terminated name; auto-reset, not set.
        let event = Handle(unsafe { CreateEventW(null(), 0, 0, wide_name.as_ptr()) });
        assert!(!event.0.is_null());
        set_named_event(&name).unwrap();
        // SAFETY: our own event handle.
        assert_eq!(unsafe { WaitForSingleObject(event.0, 0) }, 0, "the event is set");
        assert!(set_named_event("devid-test-no-such-event").is_err());

        let pipe = format!(r"\\.\pipe\devid-test-signal-{}", std::process::id());
        let wide_pipe = wide(&pipe);
        // CallNamedPipe needs a message pipe, as PostgreSQL's signal pipe is.
        let message = windows_sys::Win32::System::Pipes::PIPE_TYPE_MESSAGE
            | windows_sys::Win32::System::Pipes::PIPE_READMODE_MESSAGE;
        // SAFETY: a NUL-terminated name; default security.
        let server = Handle(unsafe {
            CreateNamedPipeW(wide_pipe.as_ptr(), PIPE_ACCESS_DUPLEX, message | PIPE_WAIT, 1, 16, 16, 0, null())
        });
        assert_ne!(server.0, INVALID_HANDLE_VALUE);
        let raw = server.0 as usize;
        let reader = std::thread::spawn(move || {
            let server = raw as HANDLE;
            // SAFETY: the pipe above, kept open by the test until this thread is joined.
            unsafe { ConnectNamedPipe(server, null_mut()) };
            let mut got = 0u8;
            let mut n = 0u32;
            // SAFETY: as above, with a one-byte buffer.
            unsafe { ReadFile(server, (&mut got as *mut u8).cast(), 1, &mut n, null_mut()) };
            // SAFETY: as above.
            unsafe { WriteFile(server, (&got as *const u8).cast(), 1, &mut n, null_mut()) };
            got
        });
        call_pipe(&pipe, 2).unwrap();
        assert_eq!(reader.join().unwrap(), 2, "the fast-shutdown byte, as pg_ctl sends it");
        assert!(call_pipe(r"\\.\pipe\devid-test-no-such-pipe", 2).is_err());
    }

    /// The daemon hears of a session's end before php-cgi and the databases, which keep the
    /// default shutdown level.
    #[test]
    fn the_daemon_ends_before_its_children() {
        end_before_children().unwrap();
        let (mut level, mut flags) = (0u32, 0u32);
        // SAFETY: two valid out values.
        assert_ne!(
            unsafe { windows_sys::Win32::System::Threading::GetProcessShutdownParameters(&mut level, &mut flags) },
            0
        );
        assert_eq!((level, flags), (SHUTDOWN_LEVEL, 0));
        assert!(level > 0x280, "above the default of the processes it starts");
    }

    /// Sign-out reaches the hidden window: it asks for the stop as a log-off, and Windows may end
    /// the process only once the daemon says it has stopped. The only test that uses the process's
    /// stop state.
    #[test]
    fn the_session_end_waits_for_the_stop() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            tx.send(open_session_window().map(|w| w as usize).map_err(|e| e.to_string())).unwrap();
            dispatch_messages();
        });
        let window = rx.recv().unwrap().unwrap() as HWND;
        let logoff = ENDSESSION_LOGOFF as LPARAM;
        // SAFETY: a window of this process, alive while its thread dispatches.
        assert_eq!(unsafe { SendMessageW(window, WM_QUERYENDSESSION, 0, logoff) }, 1, "sign-out may go on");

        let answered = Arc::new(AtomicBool::new(false));
        let ending = {
            let (answered, raw) = (Arc::clone(&answered), window as usize);
            std::thread::spawn(move || {
                // SAFETY: as above.
                unsafe { SendMessageW(raw as HWND, WM_ENDSESSION, 1, logoff) };
                answered.store(true, Ordering::SeqCst);
            })
        };
        assert_eq!(wait_stop_event(), CTRL_LOGOFF_EVENT);
        std::thread::sleep(Duration::from_millis(500));
        assert!(!answered.load(Ordering::SeqCst), "WM_ENDSESSION waits while the daemon stops");
        stopped();
        ending.join().unwrap();
        assert!(answered.load(Ordering::SeqCst));
    }

    /// A UDP socket on 127.0.0.1 or on every address keeps Devid's DNS from 127.0.0.1; one on another
    /// address, such as dockerd's on its gateway, does not.
    #[test]
    fn which_udp_addresses_clash_with_loopback() {
        let v4 = |b: [u8; 4]| [u32::from_ne_bytes(b)];
        assert!(clashes_with_loopback(&v4([127, 0, 0, 1])));
        assert!(clashes_with_loopback(&v4([0, 0, 0, 0])));
        assert!(!clashes_with_loopback(&v4([172, 22, 0, 1])));
        assert!(!clashes_with_loopback(&v4([127, 0, 0, 2])));
        assert!(clashes_with_loopback(&[0, 0, 0, 0, 0]), "::");
        assert!(!clashes_with_loopback(&[0, 0, 0, u32::from_ne_bytes([0, 0, 0, 1]), 0]), "::1");
    }

    /// The table names a socket on 127.0.0.1 and leaves out one on another address.
    #[test]
    fn udp_owners_by_address() {
        let me = std::process::id();
        let held = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        assert!(udp_owners(held.local_addr().unwrap().port()).unwrap().contains(&me));
        // An address of this machine other than loopback, when it has one.
        let Some(other) = std::net::UdpSocket::bind("0.0.0.0:0")
            .and_then(|s| s.connect("192.0.2.1:9").map(|_| s))
            .and_then(|s| s.local_addr())
            .ok()
            .map(|a| a.ip())
            .filter(|ip| !ip.is_loopback() && !ip.is_unspecified())
        else {
            return;
        };
        let apart = std::net::UdpSocket::bind((other, 0)).unwrap();
        assert!(!udp_owners(apart.local_addr().unwrap().port()).unwrap().contains(&me));
    }

    fn socket(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("devid-pipe-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("devid.sock")
    }

    /// The daemon's pipe admits its user alone; the elevated step's report also an elevated
    /// administrator, who may be another account than the user's (W1 on the VM).
    #[test]
    fn the_report_pipe_also_admits_administrators() {
        assert_eq!(owner_only_sddl("S-1-5-21-1-2-3-1001", false), "D:P(A;;GA;;;S-1-5-21-1-2-3-1001)");
        assert_eq!(owner_only_sddl("S-1-5-21-1-2-3-1001", true), "D:P(A;;GA;;;S-1-5-21-1-2-3-1001)(A;;GA;;;BA)");
        let sock = socket("admins");
        let listener = Listener::bind_for_admins(&sock).unwrap();
        let client = std::thread::spawn({
            let sock = sock.clone();
            move || Stream::connect(&sock).map(|_| ())
        });
        drop(listener.accept().unwrap());
        client.join().unwrap().unwrap();
        drop(listener);
        std::fs::remove_dir_all(sock.parent().unwrap()).unwrap();
    }

    /// A line goes each way, the marker is written, and only one daemon can hold the name.
    #[test]
    fn a_line_each_way_and_one_listener() {
        let sock = socket("echo");
        let listener = Listener::bind(&sock).unwrap();
        assert!(sock.is_file(), "the marker at the socket's path");
        let second = Listener::bind(&sock).err().map(|e| e.kind());
        assert_eq!(second, Some(io::ErrorKind::AddrInUse), "the first instance holds the name");
        let server = std::thread::spawn(move || {
            let stream = listener.accept().unwrap();
            let mut writer = stream.try_clone().unwrap();
            let mut line = String::new();
            BufReader::new(stream).read_line(&mut line).unwrap();
            writer.write_all(format!("echo {line}").as_bytes()).unwrap();
        });
        let mut client = Stream::connect(&sock).unwrap();
        client.write_all(b"ping\n").unwrap();
        let mut reply = String::new();
        BufReader::new(client).read_line(&mut reply).unwrap();
        assert_eq!(reply, "echo ping\n");
        server.join().unwrap();
        std::fs::remove_dir_all(sock.parent().unwrap()).unwrap();
    }

    /// The wake socket's timeout holds, the pipe still works after it, and a closed end reads as
    /// the end of the stream.
    #[test]
    fn a_read_times_out_and_a_closed_end_reads_as_the_end() {
        let sock = socket("timeout");
        let listener = Listener::bind(&sock).unwrap();
        let mut client = Stream::connect(&sock).unwrap();
        let mut server = listener.accept().unwrap();
        server.set_read_timeout(Some(Duration::from_millis(200))).unwrap();
        let mut buf = [0u8; 8];
        let started = Instant::now();
        assert_eq!(server.read(&mut buf).unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() >= Duration::from_millis(150), "{:?}", started.elapsed());
        client.write_all(b"x").unwrap();
        assert_eq!(server.read(&mut buf).unwrap(), 1, "the pipe works after a timeout");
        drop(client);
        assert_eq!(server.read(&mut buf).unwrap(), 0);
        drop((server, listener));
        std::fs::remove_dir_all(sock.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_process_runs_until_it_is_ended() {
        let mut child = std::process::Command::new("ping").args(["-n", "30", "127.0.0.1"]).spawn().unwrap();
        assert!(alive(child.id()));
        terminate(child.id());
        child.wait().unwrap();
        assert!(!alive(child.id()));
        assert!(!alive(u32::MAX - 1), "no such process");
    }

    /// Runs `test`, the test that calls this, again in a process of its own, in a job that a program
    /// may leave, as an SSH session's is; cargo's, which the tests run in, lets nothing leave it before
    /// 1.101. What that process printed; None inside it, where the test goes on.
    fn apart(test: &str) -> Option<String> {
        const APART: &str = "DEVID_TEST_APART";
        if std::env::var_os(APART).is_some() {
            let job = kill_on_close_job(JOB_OBJECT_LIMIT_BREAKAWAY_OK).unwrap();
            // SAFETY: both handles are valid; GetCurrentProcess's needs no closing.
            assert_ne!(unsafe { AssignProcessToJobObject(job.0, GetCurrentProcess()) }, 0);
            // Open until this process ends, which then ends whatever the job still holds.
            std::mem::forget(job);
            return None;
        }
        let out = Command::new(std::env::current_exe().unwrap())
            .args([&format!("sys::win32::tests::{test}"), "--exact", "--nocapture"])
            .env(APART, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(out.status.success(), "{said}{}", String::from_utf8_lossy(&out.stderr));
        Some(said)
    }

    /// The daemon as setup starts it without Task Scheduler (D-068): it outlives the job of what
    /// started it and holds nothing of that process, and where a job lets nothing leave it, it does
    /// not start.
    #[test]
    fn a_program_started_alone_outlives_the_job_and_holds_no_handle() {
        let started = Instant::now();
        let Some(said) = apart("a_program_started_alone_outlives_the_job_and_holds_no_handle") else {
            let args = ["-n", "40", "127.0.0.1"].map(Into::into);
            let ping = || crate::sys::start_alone(&crate::sys::system32("ping.exe"), &args);
            println!("alone: {}", ping().unwrap().pid);
            contain_children().unwrap();
            let refused = ping().err().map(|e| e.kind());
            assert_eq!(refused, Some(io::ErrorKind::PermissionDenied), "from a job that lets nothing leave it");
            return;
        };
        // `apart` read that process's output to its end, as the app reads `devid self-update`'s: it
        // ends once nothing holds the pipe.
        let took = started.elapsed();
        let pid = said.lines().find_map(|line| line.split_once("alone: ")?.1.trim().parse().ok()).expect("its pid");
        let runs = alive(pid);
        terminate(pid);
        assert!(runs, "it ended with the job");
        assert!(took < Duration::from_secs(30), "it held the pipe: {took:?}");
    }

    /// It starts as Task Scheduler starts the task: in System32, not in the terminal's folder, which it
    /// would hold, and with the user's environment, not the terminal's.
    #[test]
    fn a_program_started_alone_has_nothing_of_the_terminal() {
        if apart("a_program_started_alone_has_nothing_of_the_terminal").is_some() {
            return;
        }
        let file = std::env::temp_dir().join(format!("devid-alone-{}.txt", std::process::id()));
        let line = format!("(cd & set) >{}", file.display());
        let args = ["/d", "/s", "/c", &line].map(Into::into);
        let program = crate::sys::start_alone(&crate::sys::system32("cmd.exe"), &args).unwrap();
        assert_eq!(program.wait(), 0);
        let said = String::from_utf8_lossy(&std::fs::read(&file).unwrap()).into_owned();
        std::fs::remove_file(&file).unwrap();
        let folder = crate::sys::system32("").display().to_string();
        assert!(said.lines().next().unwrap().eq_ignore_ascii_case(folder.trim_end_matches('\\')), "{said}");
        // cargo sets it for the tests.
        assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
        assert!(!said.contains("CARGO_MANIFEST_DIR=") && said.contains("USERPROFILE="), "{said}");
    }

    /// An elevated setup starts the daemon without its administrator's rights, at medium integrity, as
    /// Task Scheduler does. A program without those rights can tell whose it is, which every client of
    /// the daemon asks first (`check_server`), even when only the user's own SID lets it, as from
    /// another logon.
    #[test]
    fn an_elevated_process_starts_a_program_without_its_rights() {
        use windows_sys::Win32::{
            Security::{DuplicateTokenEx, SecurityImpersonation, TOKEN_IMPERSONATE, TokenImpersonation},
            System::Threading::SetThreadToken,
        };
        if !is_elevated() {
            eprintln!("skipped: only as an administrator");
            return;
        }
        if apart("an_elevated_process_starts_a_program_without_its_rights").is_some() {
            return;
        }
        let token = unelevated_token().unwrap();
        let env = crate::sys::environment_block(&std::env::vars_os().collect::<Vec<_>>());
        let start = |token: Option<&Handle>, program: &str, args: &str| {
            let folder = r"C:\Windows\System32";
            let line = wide(&format!("{program} {args}"));
            start_alone_as(token, &wide(&format!(r"{folder}\{program}")), line, &env, &wide(folder)).unwrap()
        };
        // fltmc lists the file system's drivers to an administrator only.
        assert_eq!(start(None, "cmd.exe", "/d /c fltmc").wait(), 0, "as this process");
        assert_ne!(start(Some(&token), "cmd.exe", "/d /c fltmc").wait(), 0, "without its rights");

        let daemon = start(Some(&token), "ping.exe", "-n 30 127.0.0.1");
        assert_eq!(integrity(daemon.handle.0), 0x2000);
        // With a restricting SID, Windows grants what that SID alone would get as well.
        // SAFETY: GetCurrentProcess returns a pseudo handle that needs no closing.
        let client = with_token_user(unsafe { GetCurrentProcess() }, |user| {
            let user = SID_AND_ATTRIBUTES { Sid: user, Attributes: 0 };
            let (mut only_user, mut client) = (null_mut(), null_mut());
            // SAFETY: the SID lives through the call; both handles are owned at once.
            unsafe {
                if CreateRestrictedToken(token.0, 0, 0, null(), 0, null(), 1, &user, &mut only_user) == 0 {
                    return Err(last_error());
                }
                let only_user = Handle(only_user);
                let access = TOKEN_QUERY | TOKEN_IMPERSONATE;
                let (level, kind) = (SecurityImpersonation, TokenImpersonation);
                if DuplicateTokenEx(only_user.0, access, null(), level, kind, &mut client) == 0 {
                    return Err(last_error());
                }
            }
            Ok(Handle(client))
        })
        .unwrap();
        // SAFETY: this thread acts as that program until it gives the token back below.
        assert_ne!(unsafe { SetThreadToken(null(), client.0) }, 0, "{}", last_error());
        // SAFETY: the handle, if any, is owned below.
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, daemon.pid) };
        let whose = if process.is_null() { Err(last_error()) } else { with_token_user(Handle(process).0, |_| Ok(())) };
        // SAFETY: back to the process's own token.
        unsafe { SetThreadToken(null(), null_mut()) };
        daemon.end();
        whose.unwrap();
    }

    /// The integrity level `process` runs at: 0x2000 is medium, as a user's programs have, and 0x3000
    /// high, as an elevated one has.
    fn integrity(process: HANDLE) -> u32 {
        use windows_sys::Win32::Security::GetSidSubAuthority;
        let mut token = null_mut();
        // SAFETY: the handle is open; `token` is owned below.
        assert_ne!(unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }, 0, "{}", last_error());
        let token = Handle(token);
        // u64s keep TOKEN_MANDATORY_LABEL's pointer aligned; its SID has one number.
        let mut label = [0u64; 8];
        let mut len = 0u32;
        // SAFETY: `label` has the size given.
        let read = unsafe {
            let size = size_of_val(&label) as u32;
            GetTokenInformation(token.0, TokenIntegrityLevel, label.as_mut_ptr().cast(), size, &mut len)
        };
        assert_ne!(read, 0, "{}", last_error());
        // SAFETY: the call wrote a TOKEN_MANDATORY_LABEL at the start of `label`, and its SID after it.
        unsafe { *GetSidSubAuthority((*label.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid, 0) }
    }

    /// The environment a new process of this user gets, as Explorer would give it.
    #[test]
    fn the_users_environment_is_read() {
        let vars = user_environment().unwrap();
        let names: Vec<String> = vars.iter().map(|(k, _)| String::from_utf16_lossy(k).to_ascii_uppercase()).collect();
        for name in ["PATH", "USERPROFILE", "SYSTEMROOT", "COMSPEC"] {
            assert!(names.iter().any(|n| n == name), "{name} in {names:?}");
        }
        assert!(names.iter().all(|n| !n.is_empty() && !n.starts_with('=')), "{names:?}");
    }

    #[test]
    fn a_process_names_its_program() {
        let path = String::from_utf16_lossy(&program_path(std::process::id()).unwrap());
        let me = std::env::current_exe().unwrap();
        assert!(path.eq_ignore_ascii_case(&me.to_string_lossy()), "{path} is {}", me.display());
        assert!(program_path(u32::MAX - 1).is_none(), "no such process");
    }
}
