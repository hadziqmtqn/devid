//! D-068: the PC's shutdown reaches the daemon. The daemon runs in session 0 from a Task Scheduler
//! task, which Windows ends at shutdown without a word, the databases with it (the VPS checks,
//! phase-17.md). So a small Windows service, `DevidShutdown`, asks for preshutdown notice; when it
//! comes, the service sets a named event that every daemon waits on, then waits until each daemon
//! has stopped its servers, as each one's named mutex shows.
//!
//! The service runs as LocalService and never connects to a daemon's pipe: setting the event is all
//! it can do to a daemon, and only it and administrators may set it. A daemon holds one of
//! `SLOTS` mutexes while it runs, readable by the service, and releases it once its servers have
//! stopped; one that crashed leaves it abandoned, which ends the wait as well.

use super::{Handle, OwnerOnly, last_error, os_error, stop_event, user_sid, wait_stopped, wide};
use crate::platform::windows::SHUTDOWN_SERVICE as SERVICE_NAME;
use std::{
    ffi::c_void,
    io,
    ptr::{null, null_mut},
    sync::{Condvar, Mutex},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{
            ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_CALL_NOT_IMPLEMENTED,
            ERROR_FAILED_SERVICE_CONTROLLER_CONNECT, GetLastError, NO_ERROR, WAIT_OBJECT_0, WAIT_TIMEOUT,
        },
        System::{
            Console::CTRL_SHUTDOWN_EVENT,
            EventLog::{
                DeregisterEventSource, EVENTLOG_INFORMATION_TYPE, EVENTLOG_WARNING_TYPE, REPORT_EVENT_TYPE,
                RegisterEventSourceW, ReportEventW,
            },
            Services::{
                CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus, RegisterServiceCtrlHandlerExW,
                SC_MANAGER_CONNECT, SERVICE_ACCEPT_PRESHUTDOWN, SERVICE_ACCEPT_STOP, SERVICE_CONTROL_INTERROGATE,
                SERVICE_CONTROL_PRESHUTDOWN, SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS, SERVICE_RUNNING,
                SERVICE_STATUS, SERVICE_STATUS_HANDLE, SERVICE_STOP_PENDING, SERVICE_STOPPED, SERVICE_TABLE_ENTRYW,
                SERVICE_WIN32_OWN_PROCESS, SetServiceStatus, StartServiceCtrlDispatcherW,
            },
            Threading::{
                CREATE_EVENT_MANUAL_RESET, CREATE_MUTEX_INITIAL_OWNER, CreateEventExW, CreateMutexExW,
                EVENT_MODIFY_STATE, INFINITE, OpenMutexW, ReleaseMutex, SYNCHRONIZATION_SYNCHRONIZE, SetEvent,
                WaitForSingleObject,
            },
        },
    },
    core::PWSTR,
};

/// How long the service waits for the daemons, inside Windows' timeout.
const SERVICE_WAIT: Duration = Duration::from_secs(55);

/// How long a daemon waits for its own stop before it lets the service go on.
const DAEMON_STOP_WAIT: Duration = Duration::from_secs(50);

/// The event the service sets at preshutdown. Manual reset: once set, it stays set, so a daemon
/// that starts during the shutdown stops at once.
const EVENT_NAME: &str = r"Global\Devid-Preshutdown";

/// Full access for SYSTEM, administrators and the service's LocalService; waiting only for every
/// signed-in user, the daemons' S4U logons included.
const EVENT_SDDL: &str = "D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;LS)(A;;0x100000;;;AU)";

/// How many daemons the service waits for: one per user, and a test's.
const SLOTS: u32 = 16;

const SYNCHRONIZE: u32 = SYNCHRONIZATION_SYNCHRONIZE;
/// `MUTEX_MODIFY_STATE`, which `ReleaseMutex` needs.
const MUTEX_MODIFY_STATE: u32 = 0x0001;

fn slot_name(slot: u32) -> String {
    format!(r"Global\Devid-Daemon-{slot}")
}

/// A daemon's slot: full access for its user and SYSTEM, waiting only for the service.
fn slot_sddl(sid: &str) -> String {
    format!("D:(A;;GA;;;{sid})(A;;GA;;;SY)(A;;0x100000;;;LS)")
}

/// Opens the event, or creates it when the service or a daemon is the first: `access` is what this
/// side needs of it.
fn open_event(access: u32) -> io::Result<Handle> {
    let descriptor = OwnerOnly::from_sddl(EVENT_SDDL)?;
    let attributes = descriptor.attributes();
    let name = wide(EVENT_NAME);
    // SAFETY: valid attributes and a NUL-terminated name.
    let event = unsafe { CreateEventExW(&attributes, name.as_ptr(), CREATE_EVENT_MANUAL_RESET, access) };
    if event.is_null() { Err(last_error()) } else { Ok(Handle(event)) }
}

/// Takes the first free slot, owned by the calling thread. A slot another user's daemon holds
/// refuses this user, and one this user's daemon holds already exists; both are skipped.
fn claim_slot(sid: &str) -> io::Result<(Handle, u32)> {
    let descriptor = OwnerOnly::from_sddl(&slot_sddl(sid))?;
    let attributes = descriptor.attributes();
    for slot in 0..SLOTS {
        let name = wide(&slot_name(slot));
        // SAFETY: valid attributes and a NUL-terminated name.
        let mutex = unsafe {
            CreateMutexExW(&attributes, name.as_ptr(), CREATE_MUTEX_INITIAL_OWNER, SYNCHRONIZE | MUTEX_MODIFY_STATE)
        };
        // SAFETY: no preconditions; read before anything else can change it.
        let error = unsafe { GetLastError() };
        if mutex.is_null() {
            if error == ERROR_ACCESS_DENIED {
                continue;
            }
            return Err(os_error(error));
        }
        let mutex = Handle(mutex);
        if error != ERROR_ALREADY_EXISTS {
            return Ok((mutex, slot));
        }
    }
    Err(io::Error::other(format!("all {SLOTS} of the preshutdown service's slots are taken")))
}

/// The service's account cannot write to a user's log folder, so it writes to Windows' Application
/// log, under its own name.
fn log_event(kind: REPORT_EVENT_TYPE, text: &str) {
    let name = wide(SERVICE_NAME);
    // SAFETY: null names this PC, and a NUL-terminated source name.
    let source = unsafe { RegisterEventSourceW(null(), name.as_ptr()) };
    if source.is_null() {
        return;
    }
    let text = wide(text);
    let strings = [text.as_ptr()];
    // SAFETY: an open source and one NUL-terminated string.
    unsafe { ReportEventW(source, kind, 0, 0, null_mut(), 1, 0, strings.as_ptr(), null()) };
    // SAFETY: the source is open and closed once.
    unsafe { DeregisterEventSource(source) };
}

/// The daemon's side, on a thread of its own for the daemon's life: holds a slot, and when the
/// service sets the event, stops the daemon as a console's shutdown event would, then lets the
/// slot go once its servers have stopped.
pub fn watch() {
    if let Err(e) = watch_for_shutdown() {
        eprintln!("devid: the databases may not stop cleanly when Windows shuts down: {e}");
    }
}

fn watch_for_shutdown() -> io::Result<()> {
    let (slot, number) = claim_slot(&user_sid()?)?;
    let event = open_event(SYNCHRONIZE)?;
    eprintln!("devid: Windows' shutdown reaches this daemon through {SERVICE_NAME} (slot {number})");
    // SAFETY: an open event; this thread does nothing else.
    if unsafe { WaitForSingleObject(event.0, INFINITE) } != WAIT_OBJECT_0 {
        return Err(last_error());
    }
    eprintln!("devid: Windows shuts down; stopping");
    stop_event(CTRL_SHUTDOWN_EVENT);
    let start = Instant::now();
    match wait_stopped(DAEMON_STOP_WAIT) {
        true => eprintln!("devid: stopped in {:.2}s; Windows may shut down", start.elapsed().as_secs_f64()),
        false => eprintln!("devid: not stopped after {DAEMON_STOP_WAIT:?}; Windows shuts down anyway"),
    }
    // SAFETY: this thread owns the slot, from `claim_slot`.
    unsafe { ReleaseMutex(slot.0) };
    Ok(())
}

/// What the service manager asked for: stop, or preshutdown.
struct Service {
    handle: Mutex<usize>,
    control: Mutex<Option<u32>>,
    arrived: Condvar,
}

static SERVICE: Service = Service { handle: Mutex::new(0), control: Mutex::new(None), arrived: Condvar::new() };

fn report(state: u32, checkpoint: u32, wait: Duration, exit_code: u32) {
    let status = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: if state == SERVICE_RUNNING { SERVICE_ACCEPT_PRESHUTDOWN | SERVICE_ACCEPT_STOP } else { 0 },
        dwWin32ExitCode: exit_code,
        dwServiceSpecificExitCode: 0,
        dwCheckPoint: checkpoint,
        dwWaitHint: wait.as_millis() as u32,
    };
    let handle = *SERVICE.handle.lock().unwrap();
    // SAFETY: the handle RegisterServiceCtrlHandlerExW returned, and a filled-in status.
    unsafe { SetServiceStatus(handle as SERVICE_STATUS_HANDLE, &status) };
}

/// `devid daemon shutdown-service`, which only the service manager starts: runs the service until
/// it is stopped or the PC shuts down.
pub fn run_service() -> io::Result<()> {
    let mut name = wide(SERVICE_NAME);
    let table = [
        SERVICE_TABLE_ENTRYW { lpServiceName: name.as_mut_ptr(), lpServiceProc: Some(service_main) },
        SERVICE_TABLE_ENTRYW { lpServiceName: null_mut(), lpServiceProc: None },
    ];
    // SAFETY: a table ended by a null entry, whose name outlives the call, which returns once the
    // service has stopped.
    if unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) } == 0 {
        // SAFETY: no preconditions.
        return Err(match unsafe { GetLastError() } {
            ERROR_FAILED_SERVICE_CONTROLLER_CONNECT => {
                io::Error::other("only Windows' service manager runs this; `devid helper install` installs it")
            }
            code => os_error(code),
        });
    }
    Ok(())
}

unsafe extern "system" fn service_main(_argc: u32, _argv: *mut PWSTR) {
    let name = wide(SERVICE_NAME);
    let control: unsafe extern "system" fn(u32, u32, *mut c_void, *mut c_void) -> u32 = on_control;
    // SAFETY: a NUL-terminated name and a handler that lives as long as the process.
    let handle = unsafe { RegisterServiceCtrlHandlerExW(name.as_ptr(), Some(control), null()) };
    if handle.is_null() {
        return;
    }
    *SERVICE.handle.lock().unwrap() = handle as usize;
    let event = match open_event(EVENT_MODIFY_STATE | SYNCHRONIZE) {
        Ok(event) => event,
        Err(e) => {
            report(SERVICE_STOPPED, 0, Duration::ZERO, e.raw_os_error().unwrap_or(1) as u32);
            return;
        }
    };
    report(SERVICE_RUNNING, 0, Duration::ZERO, NO_ERROR);
    let mut control = SERVICE.control.lock().unwrap();
    while control.is_none() {
        control = SERVICE.arrived.wait(control).unwrap();
    }
    let preshutdown = *control == Some(SERVICE_CONTROL_PRESHUTDOWN);
    drop(control);
    if preshutdown {
        let start = Instant::now();
        // SAFETY: an open event with EVENT_MODIFY_STATE.
        unsafe { SetEvent(event.0) };
        let (daemons, stopped) = wait_for_daemons(SERVICE_WAIT);
        let took = start.elapsed().as_secs_f64();
        match stopped {
            true => log_event(
                EVENTLOG_INFORMATION_TYPE,
                &format!("Windows shuts down: {daemons} Devid daemon(s) stopped in {took:.2}s"),
            ),
            false => log_event(
                EVENTLOG_WARNING_TYPE,
                &format!("Windows shuts down: not every one of {daemons} Devid daemon(s) stopped in {took:.2}s"),
            ),
        }
    }
    report(SERVICE_STOPPED, 0, Duration::ZERO, NO_ERROR);
}

unsafe extern "system" fn on_control(control: u32, _kind: u32, _data: *mut c_void, _context: *mut c_void) -> u32 {
    match control {
        SERVICE_CONTROL_PRESHUTDOWN | SERVICE_CONTROL_STOP => {
            report(SERVICE_STOP_PENDING, 1, Duration::from_secs(5), NO_ERROR);
            if let Ok(mut asked) = SERVICE.control.lock() {
                asked.get_or_insert(control);
                SERVICE.arrived.notify_all();
            }
            NO_ERROR
        }
        SERVICE_CONTROL_INTERROGATE => NO_ERROR,
        _ => ERROR_CALL_NOT_IMPLEMENTED,
    }
}

/// Waits until every slot a daemon holds is let go or abandoned, or `limit` passes, telling the
/// service manager every two seconds that the stop goes on. How many daemons there were, and
/// whether all of them stopped.
fn wait_for_daemons(limit: Duration) -> (u32, bool) {
    let deadline = Instant::now() + limit;
    let mut checkpoint = 1;
    let mut daemons = 0;
    for slot in 0..SLOTS {
        let name = wide(&slot_name(slot));
        // SAFETY: a NUL-terminated name.
        let mutex = unsafe { OpenMutexW(SYNCHRONIZE, 0, name.as_ptr()) };
        if mutex.is_null() {
            continue;
        }
        let mutex = Handle(mutex);
        daemons += 1;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return (daemons, false);
            }
            checkpoint += 1;
            report(SERVICE_STOP_PENDING, checkpoint, Duration::from_secs(5), NO_ERROR);
            let step = left.min(Duration::from_secs(2)).as_millis() as u32;
            // SAFETY: an open mutex with SYNCHRONIZE. Getting it, released or abandoned, means its
            // daemon is done; this thread then holds it until the service ends, which is harmless.
            if unsafe { WaitForSingleObject(mutex.0, step) } != WAIT_TIMEOUT {
                break;
            }
        }
    }
    (daemons, true)
}

/// Whether the service is installed, and then whether it runs.
pub fn service_running() -> Option<bool> {
    // SAFETY: null names this PC and its active database.
    let manager = unsafe { OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT) };
    if manager.is_null() {
        return None;
    }
    let name = wide(SERVICE_NAME);
    // SAFETY: an open manager and a NUL-terminated name.
    let service = unsafe { OpenServiceW(manager, name.as_ptr(), SERVICE_QUERY_STATUS) };
    let running = (!service.is_null()).then(|| {
        // SAFETY: a zeroed SERVICE_STATUS is a valid out value.
        let mut status: SERVICE_STATUS = unsafe { std::mem::zeroed() };
        // SAFETY: an open service with SERVICE_QUERY_STATUS.
        let queried = unsafe { QueryServiceStatus(service, &mut status) } != 0;
        // SAFETY: the handle is open and closed once.
        unsafe { CloseServiceHandle(service) };
        queried && status.dwCurrentState == SERVICE_RUNNING
    });
    // SAFETY: as above.
    unsafe { CloseServiceHandle(manager) };
    running
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::windows::PRESHUTDOWN_TIMEOUT_MS;

    /// The service's LocalService may only wait for a daemon's slot, and every other user may not
    /// touch it; the event may be set by SYSTEM, administrators and the service only.
    #[test]
    fn the_access_lists_name_who_may_do_what() {
        assert_eq!(slot_sddl("S-1-5-21-1-2-3-1001"), "D:(A;;GA;;;S-1-5-21-1-2-3-1001)(A;;GA;;;SY)(A;;0x100000;;;LS)");
        assert!(EVENT_SDDL.contains("(A;;0x100000;;;AU)"), "users may only wait");
        assert_eq!(SYNCHRONIZE, 0x0010_0000);
        assert!(SERVICE_WAIT < Duration::from_millis(PRESHUTDOWN_TIMEOUT_MS.into()));
        assert!(DAEMON_STOP_WAIT < SERVICE_WAIT);
    }

    /// The service and the daemons, Global so that session 0 and a user's session meet.
    #[test]
    fn the_names_are_global() {
        assert!(EVENT_NAME.starts_with(r"Global\"));
        assert_eq!(slot_name(3), r"Global\Devid-Daemon-3");
    }
}
