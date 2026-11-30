"""W1 question 8: a named pipe for the daemon's API that only the user can open.

    python pipe_test.py <other user> <out.json>      (the other user's password in W1_PW)

Checks, each written to out.json:
- `own_user`: the user opens a pipe whose access list names only them, sends a JSON line and gets
  one back, as the CLI does over `run/devid.sock`.
- `other_user_dacl`: another local user (a network logon, impersonated on one thread) opening the
  same kind of pipe for read and write; expected: access denied (5).
- `other_user_default_read`: that user opening a pipe with Windows' default access list, for read
  only; the default lets Everyone read.
- `first_instance`: a second pipe of the same name with FILE_FLAG_FIRST_PIPE_INSTANCE while the
  first exists; expected: access denied (5), so no other process can take the name first.
"""

import json
import os
import sys
import threading
import time

import ntsecuritycon
import pywintypes
import win32api
import win32file
import win32pipe
import win32security

OTHER, OUT = sys.argv[1], sys.argv[2]
PASSWORD = os.environ["W1_PW"]
FIRST_PIPE_INSTANCE = 0x00080000
REJECT_REMOTE_CLIENTS = 0x00000008
results = {}


def user_only():
    token = win32security.OpenProcessToken(win32api.GetCurrentProcess(), ntsecuritycon.TOKEN_QUERY)
    sid = win32security.GetTokenInformation(token, win32security.TokenUser)[0]
    dacl = win32security.ACL()
    dacl.AddAccessAllowedAce(win32security.ACL_REVISION, ntsecuritycon.FILE_ALL_ACCESS, sid)
    sd = win32security.SECURITY_DESCRIPTOR()
    sd.SetSecurityDescriptorDacl(1, dacl, 0)
    sa = win32security.SECURITY_ATTRIBUTES()
    sa.SECURITY_DESCRIPTOR = sd
    return sa


def create(name, sa, first=True):
    mode = win32pipe.PIPE_ACCESS_DUPLEX | (FIRST_PIPE_INSTANCE if first else 0)
    kind = win32pipe.PIPE_TYPE_BYTE | win32pipe.PIPE_READMODE_BYTE | win32pipe.PIPE_WAIT | REJECT_REMOTE_CLIENTS
    return win32pipe.CreateNamedPipe(name, mode, kind, 4, 65536, 65536, 0, sa)


def serve_once(handle):
    """Answer one JSON line on the pipe, then close it."""
    try:
        win32pipe.ConnectNamedPipe(handle, None)
        data = b""
        while not data.endswith(b"\n"):
            _, chunk = win32file.ReadFile(handle, 4096)
            data += chunk
        request = json.loads(data)
        win32file.WriteFile(handle, (json.dumps({"ok": True, "echo": request}) + "\n").encode())
        win32file.FlushFileBuffers(handle)
    except pywintypes.error:
        pass
    finally:
        try:
            win32pipe.DisconnectNamedPipe(handle)
        except pywintypes.error:
            pass
        win32file.CloseHandle(handle)


def open_pipe(name, access):
    return win32file.CreateFile(name, access, 0, None, win32file.OPEN_EXISTING, 0, None)


def as_other(fn):
    """Run fn while impersonating the other user (a network logon: no local logon right needed)."""
    token = win32security.LogonUser(
        OTHER, ".", PASSWORD, win32security.LOGON32_LOGON_NETWORK, win32security.LOGON32_PROVIDER_DEFAULT
    )
    win32security.ImpersonateLoggedOnUser(token)
    try:
        return fn()
    finally:
        win32security.RevertToSelf()


def attempt(fn):
    try:
        handle = fn()
        win32file.CloseHandle(handle)
        return "opened"
    except pywintypes.error as e:
        return f"error {e.winerror}: {e.strerror}"


def fresh(name, sa):
    """A pipe instance that answers its first client, on a thread of its own."""
    threading.Thread(target=serve_once, args=(create(name, sa),), daemon=True).start()
    time.sleep(0.2)


# 1. The user over a user-only pipe.
name = r"\\.\pipe\devid-w1-own"
fresh(name, user_only())
try:
    client = open_pipe(name, win32file.GENERIC_READ | win32file.GENERIC_WRITE)
    win32file.WriteFile(client, b'{"cmd":"status"}\n')
    _, reply = win32file.ReadFile(client, 4096)
    win32file.CloseHandle(client)
    results["own_user"] = reply.decode().strip()
except pywintypes.error as e:
    results["own_user"] = f"error {e.winerror}: {e.strerror}"

# 2. Another user against a user-only pipe.
name = r"\\.\pipe\devid-w1-dacl"
fresh(name, user_only())
results["other_user_dacl"] = as_other(lambda: attempt(lambda: open_pipe(name, win32file.GENERIC_READ | win32file.GENERIC_WRITE)))

# 3. Another user against a pipe with the default access list, read only.
name = r"\\.\pipe\devid-w1-default-r"
fresh(name, None)
results["other_user_default_read"] = as_other(lambda: attempt(lambda: open_pipe(name, win32file.GENERIC_READ)))
name = r"\\.\pipe\devid-w1-default-rw"
fresh(name, None)
results["other_user_default_write"] = as_other(
    lambda: attempt(lambda: open_pipe(name, win32file.GENERIC_READ | win32file.GENERIC_WRITE))
)

# 4. A second first instance of a name that exists.
name = r"\\.\pipe\devid-w1-first"
held = create(name, user_only())
try:
    second = create(name, user_only())
    win32file.CloseHandle(second)
    results["first_instance"] = "created"
except pywintypes.error as e:
    results["first_instance"] = f"error {e.winerror}: {e.strerror}"
win32file.CloseHandle(held)

with open(OUT, "w", encoding="utf-8") as f:
    json.dump(results, f, indent=2)
print(json.dumps(results, indent=2))
