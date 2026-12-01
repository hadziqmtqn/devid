"""W1 question 2, way (a): php-cgi on demand, with the listening socket handed over as stdin.

    python pool.py <php-cgi.exe> <port> <log file> [max 4] [idle seconds 10]

This process holds the version's FastCGI port and runs no php-cgi until a connection waits. Then
it starts php-cgi with the listening socket as its standard input and invalid stdout and stderr,
the way php-cgi's own parent starts its children (php-src sapi/cgi/cgi_main.c): php-cgi sees a
FastCGI listener on stdin and accepts on it. A connection that waits while every php-cgi is busy
starts another one, up to `max`. When no php-cgi has had a connection for `idle` seconds, they
are all stopped. "Busy" comes from the TCP table: established connections on the port owned by
a php-cgi (on-demand's open-connection check, question 10).

The process puts itself in a kill-on-close job, so its php-cgi processes end with it. Each event
is logged as `<monotonic seconds> <event> <php-cgi count>`.
"""

import _winapi
import os
import select
import socket
import subprocess
import sys
import time

import psutil

import winjob

PHP_CGI, PORT, LOG = sys.argv[1], int(sys.argv[2]), sys.argv[3]
MAX = int(sys.argv[4]) if len(sys.argv) > 4 else 4
IDLE = float(sys.argv[5]) if len(sys.argv) > 5 else 10.0
# CreateProcess takes handles unsigned: -1 raised OverflowError in run 46533978044.
INVALID_HANDLE_VALUE = _winapi.INVALID_HANDLE_VALUE

job = winjob.kill_on_close_job()
winjob.add_self(job)

listener = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
listener.bind(("127.0.0.1", PORT))
listener.listen(64)
listener.set_inheritable(True)
log = open(LOG, "a", buffering=1, encoding="utf-8")
env = {**os.environ, "PHP_FCGI_MAX_REQUESTS": "0"}
env.pop("PHP_FCGI_CHILDREN", None)


def note(event, count):
    log.write(f"{time.monotonic():.3f} {event} {count}\n")


def spawn():
    si = subprocess.STARTUPINFO()
    si.dwFlags |= subprocess.STARTF_USESTDHANDLES
    si.hStdInput = listener.fileno()
    si.hStdOutput = INVALID_HANDLE_VALUE
    si.hStdError = INVALID_HANDLE_VALUE
    si.lpAttributeList = {"handle_list": [listener.fileno()]}
    return subprocess.Popen(
        [PHP_CGI, "-n", "-d", "cgi.force_redirect=0"],
        startupinfo=si,
        env=env,
        creationflags=subprocess.CREATE_NO_WINDOW,
    )


def busy(pids):
    """Established connections on the port. This process never accepts, so each one is a php-cgi's.
    Run 46540966101 matched them by php-cgi pid and found none: the TCP table may name the
    listening socket's creator, this process, as their owner. The owners are logged to see."""
    conns = [
        c
        for c in psutil.net_connections(kind="tcp")
        if c.status == psutil.CONN_ESTABLISHED and c.laddr and c.laddr.port == PORT
    ]
    owners = sorted({"pool" if c.pid == os.getpid() else ("php-cgi" if c.pid in pids else str(c.pid)) for c in conns})
    if conns and owners != getattr(busy, "last", None):
        busy.last = owners
        note("owners:" + ",".join(owners), len(pids))
    return len(conns)


kids = []
last_busy = time.monotonic()
last_look = 0.0
note("listening", 0)
while True:
    waiting = bool(select.select([listener], [], [], 0.25)[0])
    now = time.monotonic()
    kids = [p for p in kids if p.poll() is None]
    if not waiting and now - last_look < 1.0:
        continue
    last_look = now
    active = busy({p.pid for p in kids})
    if active:
        last_busy = now
    if waiting:
        if len(kids) < MAX and active >= len(kids):
            kids.append(spawn())
            last_busy = now
            note("start", len(kids))
        time.sleep(0.02)
        continue
    if kids and not active and now - last_busy > IDLE:
        for p in kids:
            p.kill()
        for p in kids:
            p.wait(5)
        kids = []
        note("stop", 0)
