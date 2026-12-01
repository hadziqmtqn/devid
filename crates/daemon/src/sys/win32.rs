//! Windows' own API behind `sys` (D-066, Phase 17 W3b): the daemon's named pipe, the job object
//! that holds its children, process checks, and Ctrl+C. It uses windows-sys and std's portable
//! parts only, so it also type-checks on macOS and Linux, where windows-sys declares the calls
//! without linking them.

use std::{
    io,
    mem::size_of,
    path::Path,
    ptr::{null, null_mut},
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_ACCESS_DENIED, ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_OPERATION_ABORTED,
            ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, ERROR_PIPE_NOT_CONNECTED, GENERIC_READ, GENERIC_WRITE, GetLastError,
            HANDLE, INVALID_HANDLE_VALUE, LocalFree, STILL_ACTIVE, WAIT_TIMEOUT,
        },
        Security::{
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
            },
            EqualSid, GetTokenInformation, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
            TokenUser,
        },
        Storage::FileSystem::{
            CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
            ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
        },
        System::{
            Console::{CTRL_BREAK_EVENT, SetConsoleCtrlHandler},
            IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                JOBOBJECT_BASIC_LIMIT_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JobObjectExtendedLimitInformation, SetInformationJobObject,
            },
            Pipes::{
                ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeServerProcessId, PIPE_READMODE_BYTE,
                PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, WaitNamedPipeW,
            },
            Threading::{
                CreateEventW, GetCurrentProcess, GetExitCodeProcess, INFINITE, OpenProcess, OpenProcessToken,
                PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
            },
        },
    },
    core::{BOOL, PWSTR},
};

pub use windows_sys::Win32::System::Console::{CTRL_C_EVENT, CTRL_CLOSE_EVENT};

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

/// # Safety
/// `text` points to a NUL-terminated UTF-16 string.
unsafe fn from_wide(text: *const u16) -> String {
    let mut len = 0;
    // SAFETY: the caller promises a terminating NUL.
    while unsafe { *text.add(len) } != 0 {
        len += 1;
    }
    // SAFETY: `len` units were just read.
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

/// This process's user as a string SID, such as `S-1-5-21-…`.
fn user_sid() -> io::Result<String> {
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

/// An access list that lets only this user open the pipe. Windows' default one would let any
/// local user read it (W1).
struct OwnerOnly(PSECURITY_DESCRIPTOR);

// SAFETY: the descriptor is written once, in `new`, and only read after.
unsafe impl Send for OwnerOnly {}
// SAFETY: as above.
unsafe impl Sync for OwnerOnly {}

impl OwnerOnly {
    fn new() -> io::Result<Self> {
        let sddl = wide(&format!("D:P(A;;GA;;;{})", user_sid()?));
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
        let path = path.as_ref();
        let name = pipe_name(path);
        let listener = Self { name: wide(&name), owner: OwnerOnly::new()?, next: Mutex::new(None) };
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

/// Puts this process in a new job object that ends every process in it when its last handle
/// closes. Children join their parent's job, so no service or command outlives the daemon, even
/// when it is killed (W1). The handle stays open until the process exits.
pub fn contain_children() -> io::Result<()> {
    // SAFETY: no attributes and no name; the handle is owned below.
    let job = unsafe { CreateJobObjectW(null(), null()) };
    if job.is_null() {
        return Err(last_error());
    }
    let job = Handle(job);
    let info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
        BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION {
            LimitFlags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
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
    // SAFETY: both handles are valid; GetCurrentProcess's needs no closing.
    if limited == 0 || unsafe { AssignProcessToJobObject(job.0, GetCurrentProcess()) } == 0 {
        return Err(last_error());
    }
    std::mem::forget(job);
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

struct Stop {
    event: Mutex<Option<u32>>,
    arrived: Condvar,
}

static STOP: Stop = Stop { event: Mutex::new(None), arrived: Condvar::new() };

/// Ctrl+C, Ctrl+Break, the console closing, log-off and shutdown. Windows ends the process when
/// this returns from the last three, so it gives the stop a few seconds first; the job ends
/// whatever is left.
extern "system" fn on_console_event(event: u32) -> BOOL {
    if let Ok(mut stop) = STOP.event.lock() {
        *stop = Some(event);
        STOP.arrived.notify_all();
    }
    if event != CTRL_C_EVENT && event != CTRL_BREAK_EVENT {
        std::thread::sleep(Duration::from_secs(4));
    }
    1
}

/// Sends the console's stop events to `wait_stop_event` from now on.
pub fn catch_stop_events() {
    let handler: unsafe extern "system" fn(u32) -> BOOL = on_console_event;
    // SAFETY: the handler is a plain function that lives as long as the process.
    unsafe { SetConsoleCtrlHandler(Some(handler), 1) };
}

/// Waits for a console stop event and returns it (a `CTRL_*_EVENT`).
pub fn wait_stop_event() -> u32 {
    let mut stop = STOP.event.lock().unwrap();
    loop {
        if let Some(event) = *stop {
            return event;
        }
        stop = STOP.arrived.wait(stop).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};

    fn socket(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("devid-pipe-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("devid.sock")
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
}
