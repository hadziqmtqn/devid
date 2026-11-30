"""Job objects and restricted tokens for the W1 spike (pywin32).

- `kill_on_close_job()`: a job whose processes all end when its last handle closes, the way the
  daemon would hold its children (question 9).
- `job_pids(job)`: the processes in a job, for on-demand's open-connection check (question 10).
- `spawn_restricted(...)`: a process whose token has the Administrators group as deny-only and no
  privileges, as a standard user's process would have (questions 5 and 9). CreateProcessAsUser needs
  no SeAssignPrimaryTokenPrivilege for a restricted copy of the caller's own token; pg_ctl starts
  PostgreSQL the same way.
"""

import ntsecuritycon
import win32api
import win32con
import win32event
import win32file
import win32job
import win32process
import win32security

DISABLE_MAX_PRIVILEGE = 0x1
CREATE_NO_WINDOW = 0x08000000
STARTF_USESTDHANDLES = 0x100


def kill_on_close_job():
    job = win32job.CreateJobObject(None, "")
    info = win32job.QueryInformationJobObject(job, win32job.JobObjectExtendedLimitInformation)
    info["BasicLimitInformation"]["LimitFlags"] |= win32job.JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
    win32job.SetInformationJobObject(job, win32job.JobObjectExtendedLimitInformation, info)
    return job


def add(job, pid):
    handle = win32api.OpenProcess(win32con.PROCESS_SET_QUOTA | win32con.PROCESS_TERMINATE, False, pid)
    win32job.AssignProcessToJobObject(job, handle)
    win32api.CloseHandle(handle)


def add_self(job):
    win32job.AssignProcessToJobObject(job, win32api.GetCurrentProcess())


def job_pids(job):
    return set(win32job.QueryInformationJobObject(job, win32job.JobObjectBasicProcessIdList))


def spawn_restricted(cmdline, cwd=None, output=None):
    """Start `cmdline` (a string) under a restricted copy of this process's token. Returns
    (process handle, pid). Standard output and error go to `output` when given."""
    token = win32security.OpenProcessToken(
        win32api.GetCurrentProcess(),
        ntsecuritycon.TOKEN_DUPLICATE
        | ntsecuritycon.TOKEN_ASSIGN_PRIMARY
        | ntsecuritycon.TOKEN_QUERY
        | ntsecuritycon.TOKEN_ADJUST_DEFAULT,
    )
    admins = win32security.CreateWellKnownSid(win32security.WinBuiltinAdministratorsSid, None)
    restricted = win32security.CreateRestrictedToken(token, DISABLE_MAX_PRIVILEGE, [(admins, 0)], None, None)
    # An administrator's default DACL grants Administrators and SYSTEM only. With Administrators
    # deny-only, the new process could not open its own objects and died silently (run
    # 46531834796), so the user's SID joins the default DACL, as PostgreSQL's
    # AddUserToTokenDacl does.
    user = win32security.GetTokenInformation(token, win32security.TokenUser)[0]
    dacl = win32security.GetTokenInformation(restricted, win32security.TokenDefaultDacl)
    dacl.AddAccessAllowedAce(win32security.ACL_REVISION, win32con.GENERIC_ALL, user)
    win32security.SetTokenInformation(restricted, win32security.TokenDefaultDacl, dacl)
    si = win32process.STARTUPINFO()
    inherit = False
    if output:
        sa = win32security.SECURITY_ATTRIBUTES()
        sa.bInheritHandle = True
        out = win32file.CreateFile(
            str(output),
            win32file.GENERIC_WRITE,
            win32file.FILE_SHARE_READ | win32file.FILE_SHARE_WRITE,
            sa,
            win32file.CREATE_ALWAYS,
            0,
            None,
        )
        si.dwFlags = STARTF_USESTDHANDLES
        si.hStdOutput = out
        si.hStdError = out
        inherit = True
    process, thread, pid, _ = win32process.CreateProcessAsUser(
        restricted, None, cmdline, None, None, inherit, CREATE_NO_WINDOW, None, cwd, si
    )
    win32api.CloseHandle(thread)
    if output:
        win32api.CloseHandle(out)
    return process, pid


def wait(process, seconds):
    """True when the process ended within `seconds`; its exit code is then available."""
    return win32event.WaitForSingleObject(process, int(seconds * 1000)) == win32event.WAIT_OBJECT_0


def exit_code(process):
    return win32process.GetExitCodeProcess(process)


def is_admin_token():
    """Whether this process's token has the Administrators group enabled."""
    admins = win32security.CreateWellKnownSid(win32security.WinBuiltinAdministratorsSid, None)
    return win32security.CheckTokenMembership(None, admins)
