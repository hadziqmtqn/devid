#!/usr/bin/env python3
"""Phase 22 C1 (D-073): run Valkey the way Devid would and measure it.

  spike/valkey/spike.py <folder with bin/valkey-server> <new work folder> [check ...] [--port 46379]
                        [--seconds 60] [--hours 5] [--set name=value] [--results FILE]

Checks (all but `autosave` and `long` when none is named):
  basics    start, a folder with a space, a taken port, stop with its data saved, a web page's POST
  crash     what a killed server loses, also in the middle of a save, and whether it starts again
  memory    empty, 10,000 and 1,000,000 values, and while it saves
  idle      wake-ups, CPU and disk writes of an idle server with `hz 10` and `hz 1`, and what `hz 1` slows
  full      128 MB reached: are waiting jobs kept, and what do programs see when nothing can go
  autosave  does it save by itself within 5 minutes of a change, and only then (11 minutes)
  long      --hours of a worker with 100 MB of data and a save every minute

It listens on 127.0.0.1 and spare ports, and touches nothing outside its work folder, which must not
exist yet. A line with FAIL or DIFF is an answer that differs from the plan's; the script itself ends
with 0."""
import argparse
import ctypes
import glob
import json
import os
import platform
import re
import signal
import socket
import subprocess
import sys
import time

SYSTEM = platform.system()
WINDOWS, MAC = SYSTEM == "Windows", SYSTEM == "Darwin"
EXE = ".exe" if WINDOWS else ""
MB = 1024 * 1024
RESULTS = None


def say(mark, text, **data):
    print(f"{mark:<4} {text}", flush=True)
    if RESULTS:
        with open(RESULTS, "a", encoding="utf-8") as f:
            f.write(json.dumps({"system": SYSTEM, "mark": mark, "text": text, **data}) + "\n")


class ReplyError(Exception):
    pass


class Client:
    """The part of RESP that Devid's daemon will need."""

    def __init__(self, port, timeout=60):
        self.s = socket.create_connection(("127.0.0.1", port), timeout=timeout)
        self.s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        self.f = self.s.makefile("rb")

    def close(self):
        self.f.close()
        self.s.close()

    @staticmethod
    def pack(args):
        out = [b"*%d\r\n" % len(args)]
        for a in args:
            a = a if isinstance(a, bytes) else str(a).encode()
            out.append(b"$%d\r\n%s\r\n" % (len(a), a))
        return b"".join(out)

    def read(self):
        line = self.f.readline()
        if not line.endswith(b"\r\n"):
            raise ConnectionError("the server closed the connection")
        kind, rest = line[:1], line[1:-2]
        if kind == b"+":
            return rest.decode()
        if kind == b"-":
            return ReplyError(rest.decode())
        if kind == b":":
            return int(rest)
        if kind == b"$":
            return None if rest == b"-1" else self.f.read(int(rest) + 2)[:-2]
        if kind == b"*":
            return None if rest == b"-1" else [self.read() for _ in range(int(rest))]
        raise ConnectionError(f"unexpected reply {line!r}")

    def __call__(self, *args):
        self.s.sendall(self.pack(args))
        r = self.read()
        if isinstance(r, ReplyError):
            raise r
        return r

    def many(self, commands):
        """Pipeline; returns the replies, errors included."""
        out, batch = [], []
        for c in commands:
            batch.append(self.pack(c))
            if len(batch) == 1000:
                self.s.sendall(b"".join(batch))
                out += [self.read() for _ in batch]
                batch = []
        self.s.sendall(b"".join(batch))
        return out + [self.read() for _ in batch]

    def info(self):
        text = self("INFO", "everything").decode()
        return dict(line.split(":", 1) for line in text.splitlines() if ":" in line)


# --- what the system says about a process

if MAC:
    libc = ctypes.CDLL("/usr/lib/libSystem.B.dylib")

    class Timebase(ctypes.Structure):
        _fields_ = [("numer", ctypes.c_uint32), ("denom", ctypes.c_uint32)]

    tb = Timebase()
    libc.mach_timebase_info(ctypes.byref(tb))
    FIELDS = ("user system pkg_idle_wkups interrupt_wkups pageins wired resident footprint start exit c_user "
              "c_system c_idle c_interrupt c_pageins c_elapsed disk_read disk_written").split()

    class Rusage(ctypes.Structure):  # rusage_info_v2
        _fields_ = [("uuid", ctypes.c_uint8 * 16)] + [(f, ctypes.c_uint64) for f in FIELDS]
elif WINDOWS:
    from ctypes import wintypes
    k32 = ctypes.WinDLL("kernel32", use_last_error=True)
    k32.OpenProcess.restype = wintypes.HANDLE
    k32.CreateToolhelp32Snapshot.restype = wintypes.HANDLE

    class Counters(ctypes.Structure):  # PROCESS_MEMORY_COUNTERS_EX
        _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD)] + [
            (n, ctypes.c_size_t) for n in ("peak_ws", "ws", "qpp", "qp", "qpnp", "qnp", "pagefile", "peak_pagefile", "private")]

    class Entry(ctypes.Structure):  # PROCESSENTRY32
        _fields_ = [("size", wintypes.DWORD), ("usage", wintypes.DWORD), ("pid", wintypes.DWORD),
                    ("heap", ctypes.c_size_t), ("module", wintypes.DWORD), ("threads", wintypes.DWORD),
                    ("parent", wintypes.DWORD), ("prio", wintypes.LONG), ("flags", wintypes.DWORD), ("exe", ctypes.c_char * 260)]

    class IoCounters(ctypes.Structure):
        _fields_ = [(n, ctypes.c_ulonglong) for n in ("r", "w", "o", "rb", "wb", "ob")]


def stats(pid):
    """CPU seconds, wake-ups, memory in bytes and disk bytes written; None when the process is gone."""
    if MAC:
        r = Rusage()
        if libc.proc_pid_rusage(pid, 2, ctypes.byref(r)):
            return None
        ns = tb.numer / tb.denom
        return {"cpu": (r.user + r.system) * ns / 1e9, "wakeups": r.interrupt_wkups, "idle_wakeups": r.pkg_idle_wkups,
                "memory": r.footprint, "written": r.disk_written}
    if WINDOWS:
        h = k32.OpenProcess(0x1000 | 0x0010, False, pid)
        if not h:
            return None
        h = wintypes.HANDLE(h)
        try:
            code, handles = wintypes.DWORD(), wintypes.DWORD()
            if not k32.GetExitCodeProcess(h, ctypes.byref(code)) or code.value != 259:  # STILL_ACTIVE
                return None
            t, c, io = [wintypes.FILETIME() for _ in range(4)], Counters(), IoCounters()
            c.cb = ctypes.sizeof(c)
            k32.GetProcessTimes(h, *[ctypes.byref(x) for x in t])
            k32.K32GetProcessMemoryInfo(h, ctypes.byref(c), c.cb)
            k32.GetProcessHandleCount(h, ctypes.byref(handles))
            k32.GetProcessIoCounters(h, ctypes.byref(io))
            cpu = sum(((x.dwHighDateTime << 32) + x.dwLowDateTime) / 1e7 for x in t[2:])
            return {"cpu": cpu, "wakeups": None, "memory": c.private, "ws": c.ws, "written": io.wb, "handles": handles.value}
        finally:
            k32.CloseHandle(h)
    try:
        with open(f"/proc/{pid}/stat") as f:
            v = f.read().rsplit(")", 1)[1].split()
        if v[0] == "Z":
            return None
        switches = 0
        for p in glob.glob(f"/proc/{pid}/task/*/status"):
            switches += int(re.search(r"^voluntary_ctxt_switches:\s+(\d+)", open(p).read(), re.M).group(1))
        pss = int(re.search(r"^Pss:\s+(\d+)", open(f"/proc/{pid}/smaps_rollup").read(), re.M).group(1)) * 1024
        written = int(re.search(r"^write_bytes: (\d+)", open(f"/proc/{pid}/io").read(), re.M).group(1))
        return {"cpu": (int(v[11]) + int(v[12])) / os.sysconf("SC_CLK_TCK"), "wakeups": switches, "memory": pss, "written": written}
    except (OSError, AttributeError, IndexError):
        return None


def children(pid):
    if WINDOWS:
        snap = wintypes.HANDLE(k32.CreateToolhelp32Snapshot(2, 0))
        e, found = Entry(), []
        e.size = ctypes.sizeof(e)
        more = k32.Process32First(snap, ctypes.byref(e))
        while more:
            if e.parent == pid and e.exe.lower() == b"valkey-server.exe":
                found.append(e.pid)
            more = k32.Process32Next(snap, ctypes.byref(e))
        k32.CloseHandle(snap)
        return found
    out = subprocess.run(["pgrep", "-P", str(pid)], capture_output=True, text=True).stdout
    return [int(x) for x in out.split()]


# --- the server

class Server:
    def __init__(self, a, name, **settings):
        self.bin = os.path.join(a.home, "bin", "valkey-server" + EXE)
        self.data, self.log = os.path.join(a.work, name, "data"), os.path.join(a.work, name, "valkey.log")
        os.makedirs(self.data)
        self.port, self.p = a.port, None
        self.settings = {"save": "300 1", "maxmemory": "128mb", "maxmemory-policy": "volatile-lru",
                         "stop-writes-on-bgsave-error": "no", "hz": "10", **settings,
                         **dict(x.split("=", 1) for x in getattr(a, "set", None) or [])}

    def spawn(self):
        # Valkey on Windows is a Cygwin program: it takes C:/... with forward slashes.
        args = [self.bin, "--bind", "127.0.0.1", "--port", str(self.port), "--dir", self.data.replace("\\", "/")]
        for k, v in self.settings.items():
            args += ["--" + k, *(v.split(" ") if k == "save" else [v])]
        extra = {"creationflags": 0x08000000} if WINDOWS else {"start_new_session": True}  # CREATE_NO_WINDOW
        with open(self.log, "ab") as out:
            self.p = subprocess.Popen(args, stdout=out, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, **extra)

    def start(self, wait=60):
        """The seconds until it answers; None when it ended or never did."""
        t = time.time()
        self.spawn()
        while time.time() - t < wait:
            if self.p.poll() is not None:
                return None
            try:
                c = Client(self.port)
                try:
                    if c("PING") == "PONG":
                        return time.time() - t
                except ReplyError:  # LOADING
                    pass
                finally:
                    c.close()
            except OSError:
                pass
            time.sleep(0.01)
        self.kill()
        return None

    def up(self, wait=60):
        t = self.start(wait)
        if t is None:
            raise RuntimeError(f"the server does not start (exit code {self.p.poll()}):\n{self.tail()}")
        return t, Client(self.port)

    def stop(self, wait=120):
        """As Devid will: SIGTERM, or SHUTDOWN on Windows. Returns the seconds it took and the exit code."""
        t = time.time()
        if WINDOWS:
            try:
                Client(self.port)("SHUTDOWN")
            except OSError:
                pass
        else:
            self.p.send_signal(signal.SIGTERM)
        try:
            code = self.p.wait(wait)
        except subprocess.TimeoutExpired:
            self.kill()
            return float("inf"), None
        return time.time() - t, code

    def kill(self):
        self.p.kill()
        self.p.wait()

    def tail(self, n=15):
        with open(self.log, encoding="utf-8", errors="replace") as f:
            return "".join(f.readlines()[-n:])

    def memory(self):
        return (stats(self.p.pid) or {}).get("memory", 0)

    def save(self, c, during=None):
        """BGSAVE: the seconds, the most memory of server and saving process together, and the status."""
        t, peak, n = time.time(), 0, 0
        c("BGSAVE")
        while True:
            peak = max(peak, self.memory() + sum((stats(p) or {}).get("memory", 0) for p in children(self.p.pid)))
            if during:
                during(n)
                n += 1
            i = c.info()
            if i["rdb_bgsave_in_progress"] == "0":
                return time.time() - t, peak, i["rdb_last_bgsave_status"]
            time.sleep(0.005)


def mb(n):
    return f"{n / MB:.1f} MB"


def values(n, size=40, ttl=3600):
    for i in range(n):
        yield ("SET", f"blog:laravel-cache-item:{i}", f's:{size}:"{"x" * size}";', "EX", ttl)


def errors(replies):
    return [str(r) for r in replies if isinstance(r, ReplyError)]


# --- the checks

def basics(a):
    s = Server(a, "a folder with a space")
    t, c = s.up()
    i = c.info()
    say("ok", f"Valkey {i['valkey_version']} ready in {t:.2f} s, in a folder with a space; "
              f"allocator {i['mem_allocator']}, {i['multiplexing_api']}", ready=t)
    c.many(values(1000))
    c("RPUSH", "blog:queues:default", '{"job":1}', '{"job":2}')
    c("SET", "ключ:é:日本", b"\x00\xff\x80binary")
    lua = c("EVAL", "return {redis.call('llen', KEYS[1]), _VERSION}", 1, "blog:queues:default")
    say("ok" if lua[0] == 2 else "FAIL", f"Lua scripts run ({lua[1].decode()})")
    other = Server(a, "taken port")
    other.spawn()
    try:
        code = other.p.wait(10)
        last = other.tail(3).strip().splitlines()[-1]
        say("ok" if code else "DIFF", f"a second server on a taken port ends with {code}: {last}")
    except subprocess.TimeoutExpired:
        other.kill()
        say("FAIL", "a second server runs on a taken port")
    web = socket.create_connection(("127.0.0.1", a.port), timeout=5)
    web.sendall(b"POST / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\nSET hacked 1\r\n")
    try:
        got = web.recv(200)
    except OSError as e:
        got = str(e).encode()
    say("ok" if c("GET", "hacked") is None else "FAIL", f"a web page's POST gets {got!r} and changes nothing")
    t, code = s.stop()
    dump = os.path.join(s.data, "dump.rdb")
    say("ok" if code == 0 else "DIFF",
        f"stopped in {t:.2f} s with exit code {code}; dump.rdb is {os.path.getsize(dump) if os.path.exists(dump) else 'missing'} bytes")
    bad = [x for x in s.tail(400).splitlines() if re.search(r"\bfailed\b|\berror\b", x, re.I)]
    say("DIFF" if bad else "ok", f"its log has {'no complaint' if not bad else bad}")
    t, c = s.up()
    same = (c("DBSIZE"), c("LLEN", "blog:queues:default"), c("GET", "ключ:é:日本"), c("TTL", "blog:laravel-cache-item:5") > 3000)
    say("ok" if same == (1002, 2, b"\x00\xff\x80binary", True) else "FAIL", f"after a restart its data is back: {same}")
    s.stop()


def crash(a):
    s = Server(a, "crash", maxmemory="0")
    dump = os.path.join(s.data, "dump.rdb")
    _, c = s.up()
    c.many(("SET", f"saved:{i}", "1") for i in range(1000))
    s.save(c)
    c.many(("SET", f"later:{i}", "1") for i in range(500))
    s.kill()
    t, c = s.up()
    n = (len(c("KEYS", "saved:*")), len(c("KEYS", "later:*")))
    say("ok" if n == (1000, 0) else "DIFF", f"killed: it starts again in {t:.2f} s with {n[0]} of 1000 saved values and {n[1]} of 500 later ones")

    # In the middle of a save: enough data that the kill lands inside it.
    c.many(("SET", f"big:{i}", os.urandom(16).hex() * 32) for i in range(150_000))
    c("BGSAVE")
    time.sleep(0.05)
    kids = children(s.p.pid)
    s.kill()
    left, alive = glob.glob(os.path.join(s.data, "temp-*.rdb")), any(stats(k) for k in kids)
    t, c = s.up()
    say("ok" if c("EXISTS", "saved:1") else "FAIL",
        f"killed while saving ({len(left)} temporary file, the saving process {'lives on' if alive else 'is gone'}): starts again in {t:.2f} s with {c('DBSIZE'):,} values")
    time.sleep(5)
    left, alive = glob.glob(os.path.join(s.data, "temp-*.rdb")), any(stats(k) for k in kids)
    say("ok" if not left else "DIFF", f"5 s later {len(left)} temporary files are left ({mb(sum(map(os.path.getsize, left)))}), "
        f"dump.rdb is {mb(os.path.getsize(dump))}, the saving process {'lives on' if alive else 'is gone'}")
    s.stop()

    # A damaged file: does it refuse, and does it say so?
    with open(dump, "r+b") as f:
        f.truncate(max(os.path.getsize(dump) // 2, 20))
    if s.start(20) is None:
        say("ok", f"a cut-off dump.rdb: it refuses to start, exit code {s.p.returncode}: {' / '.join(x.strip()[-110:] for x in s.tail(4).splitlines())}")
    else:
        say("DIFF", f"a cut-off dump.rdb: it starts with {Client(a.port)('DBSIZE')} values")
        s.stop()


def memory(a):
    s = Server(a, "memory", maxmemory="0")
    _, c = s.up()
    time.sleep(3)
    empty = s.memory()
    say("ok" if empty < 26 * MB else "DIFF", f"empty: {mb(empty)}, of which data {mb(int(c.info()['used_memory']))}", empty=empty)
    for n in (10_000, 1_000_000):
        c("FLUSHALL")
        c.many(values(n))
        time.sleep(1)
        used, real = int(c.info()["used_memory"]), s.memory()
        took, peak, status = s.save(c)
        size = os.path.getsize(os.path.join(s.data, "dump.rdb"))
        say("ok" if status == "ok" else "FAIL", f"{n:,} values of 40 letters: {mb(real)} (data {mb(used)}); a save takes {took:.2f} s, "
            f"{mb(peak)} at most in all, {mb(size)} on disk, {status}", values=n, memory=real, used=used, peak=peak, save=took)
        i = [0]

        def busy(_):
            c.many(("SET", f"blog:laravel-cache-item:{(i[0] + k) * 37 % n}", "y" * 48, "EX", 3600) for k in range(2000))
            i[0] += 2000
        took, peak, status = s.save(c, busy)
        say("ok" if status == "ok" else "FAIL", f"{n:,} values, while {i[0]:,} are written: {took:.2f} s, {mb(peak)} at most in all, {status}", values=n, busy_peak=peak)
    took, code = s.stop()
    t, c = s.up()
    say("ok" if code == 0 else "DIFF", f"with 1,000,000 values a stop takes {took:.2f} s (exit code {code}) and a start {t:.2f} s", stop=took, start=t)
    before = s.memory()
    c("FLUSHALL")
    time.sleep(3)
    say("ok", f"emptied: {mb(before)} before, {mb(s.memory())} after 3 s")
    s.stop()


def rate(pid, seconds):
    a, t = stats(pid), time.time()
    time.sleep(seconds)
    b, t = stats(pid), time.time() - t
    out = {"cpu_ms_per_s": (b["cpu"] - a["cpu"]) * 1000 / t, "written": b["written"] - a["written"]}
    for k in ("wakeups", "idle_wakeups"):
        if a.get(k) is not None:
            out[k] = (b[k] - a[k]) / t
    return out


def idle(a):
    for hz in ("10", "1"):
        s = Server(a, f"idle hz {hz}", hz=hz)
        _, c = s.up()
        c.many(values(10_000, ttl=86400))
        c("SAVE")
        time.sleep(3)
        r = rate(s.p.pid, a.seconds)
        w = f"{r['wakeups']:.1f} wake-ups a second" if "wakeups" in r else "wake-ups not counted here"
        if "idle_wakeups" in r:
            w += f" ({r['idle_wakeups']:.1f} of a sleeping processor)"
        say("ok", f"hz {hz}, idle for {a.seconds} s with 10,000 values: {w}, {r['cpu_ms_per_s']:.2f} ms of CPU a second, {r['written']} bytes written", hz=hz, **r)
        # What a slower clock makes slower.
        t = time.time()
        c("BLPOP", "nothing", "1")
        block = time.time() - t
        c.many(("SET", f"short:{k}", "1", "PX", 500) for k in range(5000))
        time.sleep(0.6)
        gone = c("GET", "short:1") is None
        t, n = time.time(), 1
        while time.time() - t < 30 and n > 0:
            time.sleep(0.1)
            n = c("DBSIZE") - 10_000
        cleared = time.time() - t
        stop, _ = s.stop()
        say("ok" if gone else "FAIL", f"hz {hz}: BLPOP with a 1 s limit returns after {block:.2f} s; a value past its time is {'gone' if gone else 'STILL THERE'} at once, "
            f"5,000 of them are cleared from memory {cleared:.1f} s later ({max(n, 0)} left); a stop takes {stop:.2f} s", hz=hz, block=block, cleared=cleared, stop=stop)


def full(a):
    s = Server(a, "full")
    _, c = s.up()
    job = json.dumps({"displayName": "App\\Jobs\\SendMail", "data": "x" * 400})
    jobs = 20_000
    c.many(("RPUSH", "blog:queues:default", job) for _ in range(jobs))
    c.many(("ZADD", "blog:queues:default:delayed", time.time() + 600 + k, f"{k}{job}") for k in range(2000))
    c("SET", "blog:forever", "kept")
    bad = errors(c.many(("SET", f"blog:laravel-cache-page:{k}", "p" * 1000, "EX", 3600) for k in range(300_000)))
    i = c.info()
    kept = (c("LLEN", "blog:queues:default"), c("ZCARD", "blog:queues:default:delayed"), c("GET", "blog:forever"))
    real = s.memory()
    say("ok" if kept == (jobs, 2000, b"kept") and not bad else "FAIL",
        f"300 MB of cache into 128 MB: jobs, delayed jobs and what has no end date are kept {kept}, {int(i['evicted_keys']):,} cache values removed, "
        f"{len(bad)} errors; {mb(real)} in all", memory=real)
    took, peak, status = s.save(c)
    say("ok" if status == "ok" else "FAIL", f"a save when full: {took:.2f} s, {mb(peak)} at most in all, {status}", peak=peak)
    k = [0]

    def busy(_):
        c.many(("SET", f"blog:laravel-cache-page:{k[0] + j}", "q" * 1000, "EX", 3600) for j in range(2000))
        k[0] += 2000
    took, peak, status = s.save(c, busy)
    say("ok" if status == "ok" else "FAIL", f"a save when full and written to: {took:.2f} s, {k[0]:,} writes, {mb(peak)} at most in all, {status}", busy_peak=peak)
    bad, n = [], 0
    while not bad and n < 400_000:
        bad = errors(c.many(("RPUSH", "blog:queues:default", job) for _ in range(5000)))
        n += 5000
    say("ok" if bad else "DIFF", f"only jobs left: after {n:,} more, writes fail with: {bad[0] if bad else 'nothing'}")
    reads = c("LLEN", "blog:queues:default")
    popped = c("LPOP", "blog:queues:default") is not None
    cache = (errors(c.many([("SET", "x", "1", "EX", 5)])) or ["OK"])[0]
    say("ok" if popped else "FAIL", f"then reading ({reads:,} jobs) and taking a job still work; a cache write says: {cache}")
    c("CONFIG", "SET", "maxmemory", "256mb")
    say("ok", f"with the limit raised to 256 MB while it runs, a write says {c('SET', 'x', '1', 'EX', 5)}")
    s.stop()


def autosave(a):
    s = Server(a, "autosave")
    _, c = s.up()
    first = c("LASTSAVE")
    c("SET", "one", "change")
    t = time.time()
    while c("LASTSAVE") == first and time.time() - t < 400:
        time.sleep(1)
    took, status = time.time() - t, c.info()["rdb_last_bgsave_status"]
    say("ok" if took < 310 and status == "ok" else "FAIL", f"one change is saved by itself after {took:.0f} s ({status})")
    dump = os.path.join(s.data, "dump.rdb")
    m, w = os.path.getmtime(dump), stats(s.p.pid)["written"]
    time.sleep(330)
    say("ok" if os.path.getmtime(dump) == m else "DIFF", f"with no more changes nothing is saved in the next 330 s ({stats(s.p.pid)['written'] - w} bytes written)")
    s.stop()


def long(a):
    s = Server(a, "long")
    _, c = s.up()
    w = Client(a.port)
    bad = errors(c.many(("SET", f"blog:laravel-cache-page:{k}", "p" * 1000, "EX", 86400) for k in range(80_000)))
    end, minute, jobs, saves, failed, slowest, longest = time.time() + a.hours * 3600, 0, 0, 0, [], 0.0, 0.0
    took, peak, status = s.save(c)
    x = stats(s.p.pid)
    say("ok", f"start: {mb(x['memory'])}, {x.get('handles')} handles; the first save took {took:.1f} s, {mb(peak)} at most, {status}")
    try:
        while time.time() < end:
            t0 = time.time()
            while time.time() - t0 < 60:
                t = time.time()
                c.many([("RPUSH", "blog:queues:default", f"{jobs}"), ("SET", f"blog:laravel-cache-page:{jobs % 80_000}", "r" * 1000, "EX", 86400)])
                got = w("BLPOP", "blog:queues:default", "1")
                if got is None or got[1] != str(jobs).encode():
                    failed.append(f"job {jobs} came back as {got}")
                jobs += 1
                longest = max(longest, time.time() - t)
                time.sleep(0.05)
            took, peak, status = s.save(c)
            saves += 1
            slowest = max(slowest, took)
            if status != "ok":
                failed.append(f"save {saves}: {status}")
            minute += 1
            if minute % 20 == 0:
                x = stats(s.p.pid)
                say("ok" if not failed else "FAIL", f"{minute} min: {jobs:,} jobs, {saves} saves, slowest {slowest:.1f} s, longest job {longest * 1000:.0f} ms, "
                    f"{mb(x['memory'])}, {x.get('handles')} handles, {x['cpu']:.0f} s of CPU, {len(failed)} failures {failed[:2]}", minute=minute, memory=x["memory"])
    except (OSError, ReplyError) as e:
        return say("FAIL", f"after {minute} min, {jobs:,} jobs and {saves} saves: {type(e).__name__} {e}; exit code {s.p.poll()}\n" + s.tail(40))
    n = c("DBSIZE")
    took, code = s.stop()
    t, c = s.up()
    say("ok" if c("DBSIZE") == n and not failed and not bad else "FAIL",
        f"after {a.hours} h: {jobs:,} jobs, {saves} saves, {len(failed)} failures; stopped in {took:.1f} s with {code}, back in {t:.1f} s with {c('DBSIZE'):,} of {n:,} values")
    s.stop()


def main():
    global RESULTS
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")
    checks = {f.__name__: f for f in (basics, crash, memory, idle, full, autosave, long)}
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("home")
    ap.add_argument("work")
    ap.add_argument("checks", nargs="*")
    ap.add_argument("--port", type=int, default=46379)
    ap.add_argument("--seconds", type=int, default=60)
    ap.add_argument("--hours", type=float, default=5)
    ap.add_argument("--set", action="append", metavar="NAME=VALUE", help="another setting for every server")
    ap.add_argument("--results")
    a = ap.parse_args()
    a.home, a.work, RESULTS = os.path.abspath(a.home), os.path.abspath(a.work), a.results
    os.makedirs(a.work)
    where = ""
    if WINDOWS:
        session = wintypes.DWORD()
        k32.ProcessIdToSessionId(os.getpid(), ctypes.byref(session))
        where = f", session {session.value}"
    print(f"{platform.platform()}, {os.cpu_count()} processors{where}", flush=True)
    for name in a.checks or [n for n in checks if n not in ("autosave", "long")]:
        print(f"== {name}", flush=True)
        while True:
            with socket.socket() as probe:
                if probe.connect_ex(("127.0.0.1", a.port)) != 0:
                    break
            a.port += 1
        try:
            checks[name](a)
        except Exception as e:  # one check must not hide the others
            say("FAIL", f"{name}: {type(e).__name__}: {e}")
        a.port += 1


if __name__ == "__main__":
    main()
