"""W1 question 2, way (c): php-cgi on demand behind a FastCGI relay in the daemon.

    python relay.py <php-cgi.exe> <port> <log file> [max 4] [idle seconds 10]

This process listens on the version's port and owns up to `max` php-cgi processes, each bound
to its own port (`php-cgi -b 127.0.0.1:<port+1+i>`) and started only when a connection finds no
idle one. Each connection is relayed byte for byte to one php-cgi, which serves one request at a
time. When no connection has been open for `idle` seconds, every php-cgi stops.

The process puts itself in a kill-on-close job, so its php-cgi processes end with it. Each event
is logged as `<monotonic seconds> <event> <php-cgi count>`.
"""

import os
import socket
import subprocess
import sys
import threading
import time

import winjob

PHP_CGI, PORT, LOG = sys.argv[1], int(sys.argv[2]), sys.argv[3]
MAX = int(sys.argv[4]) if len(sys.argv) > 4 else 4
IDLE = float(sys.argv[5]) if len(sys.argv) > 5 else 10.0

job = winjob.kill_on_close_job()
winjob.add_self(job)
env = {**os.environ, "PHP_FCGI_MAX_REQUESTS": "0"}
env.pop("PHP_FCGI_CHILDREN", None)
log = open(LOG, "a", buffering=1, encoding="utf-8")
lock = threading.Condition()
backends = {}  # port -> {"proc": Popen, "busy": bool}
open_connections = 0
last_used = time.monotonic()


def note(event):
    log.write(f"{time.monotonic():.3f} {event} {len(backends)}\n")


def acquire():
    """An idle php-cgi's port, starting one if none is idle and fewer than MAX run."""
    with lock:
        while True:
            for port, b in list(backends.items()):
                if b["proc"].poll() is not None:
                    del backends[port]
            for port, b in backends.items():
                if not b["busy"]:
                    b["busy"] = True
                    return port, False
            if len(backends) < MAX:
                port = next(p for p in range(PORT + 1, PORT + 1 + MAX) if p not in backends)
                proc = subprocess.Popen(
                    [PHP_CGI, "-n", "-d", "cgi.force_redirect=0", "-b", f"127.0.0.1:{port}"],
                    env=env,
                    creationflags=subprocess.CREATE_NO_WINDOW,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
                backends[port] = {"proc": proc, "busy": True}
                note("start")
                return port, True
            lock.wait(1)


def release(port):
    with lock:
        if port in backends:
            backends[port]["busy"] = False
        lock.notify()


def pump(src, dst):
    try:
        while True:
            data = src.recv(65536)
            if not data:
                break
            dst.sendall(data)
    except OSError:
        pass
    finally:
        try:
            dst.shutdown(socket.SHUT_WR)
        except OSError:
            pass


def serve(client):
    global open_connections, last_used
    with lock:
        open_connections += 1
    port, fresh = acquire()
    try:
        deadline = time.monotonic() + (10 if fresh else 2)
        while True:
            try:
                upstream = socket.create_connection(("127.0.0.1", port), timeout=1)
                break
            except OSError:
                if time.monotonic() > deadline:
                    raise
                time.sleep(0.02)
        upstream.settimeout(None)
        back = threading.Thread(target=pump, args=(upstream, client), daemon=True)
        back.start()
        pump(client, upstream)
        back.join(120)
        upstream.close()
    except OSError as e:
        note(f"error:{e.__class__.__name__}")
    finally:
        client.close()
        release(port)
        with lock:
            open_connections -= 1
            last_used = time.monotonic()


def reaper():
    while True:
        time.sleep(0.5)
        with lock:
            if backends and open_connections == 0 and time.monotonic() - last_used > IDLE:
                for b in backends.values():
                    b["proc"].kill()
                backends.clear()
                note("stop")


listener = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
listener.bind(("127.0.0.1", PORT))
listener.listen(64)
note("listening")
threading.Thread(target=reaper, daemon=True).start()
while True:
    conn, _ = listener.accept()
    threading.Thread(target=serve, args=(conn,), daemon=True).start()
