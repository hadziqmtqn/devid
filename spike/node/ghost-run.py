#!/usr/bin/env python3
"""Phase 21 N1: Ghost in the foreground, as a site's command would run it (D-036).

  python3 -I ghost-run.py <node> <Ghost's folder> <port> [starts] [idle seconds]

Starts it, times the port and the first 200 from the home page and /ghost/, reads its memory right
away and after an idle spell, and stops it the way Devid does: SIGINT to the group, and on Windows,
which has no signals, an end at once. The next start then shows whether the database survived it.
Windows needs psutil."""
import os, re, signal, subprocess, sys, time, urllib.error, urllib.request

WINDOWS = sys.platform == "win32"
if WINDOWS:
    import psutil

node, site, port = sys.argv[1], sys.argv[2], int(sys.argv[3])
starts, idle = int((sys.argv[4:] or [3])[0]), int((sys.argv[5:] or [20])[0])


def status(path):
    # Ghost sends http to https unless a proxy says the visit came by https.
    req = urllib.request.Request(f"http://127.0.0.1:{port}{path}", headers={"X-Forwarded-Proto": "https", "Host": "ghost-n1.test"})
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            return r.status
    except urllib.error.HTTPError as e:
        return e.code
    except OSError:
        return 0


def group(pg):
    if WINDOWS:
        return [pg, *(c.pid for c in psutil.Process(pg).children(recursive=True))] if psutil.pid_exists(pg) else []
    return [int(l.split()[0]) for l in subprocess.run(["ps", "-axo", "pid=,pgid="], capture_output=True, text=True).stdout.splitlines() if l.split()[1] == str(pg)]


def memory(pids):
    if WINDOWS:
        all_ = [psutil.Process(p).memory_full_info() for p in pids]
        return f"{sum(m.uss for m in all_) / 1e6:.0f} MB in RAM of its own, {sum(m.private for m in all_) / 1e6:.0f} MB private"
    if sys.platform == "darwin":
        text = subprocess.run(["footprint", *map(str, pids)], capture_output=True, text=True).stdout
        return " + ".join(re.findall(r"Footprint: ([\d.]+ \w+)", text))
    return " + ".join(re.search(r"^Pss:\s+(.*)", open(f"/proc/{p}/smaps_rollup").read(), re.M)[1] for p in pids)


for n in range(starts):
    t = time.time()
    env = {k: v for k, v in os.environ.items() if k != "NODE_ENV"}
    p = subprocess.Popen([node, "current/index.js"], cwd=site, env=env, start_new_session=True, stdout=open(f"{site}/../run{n}.log", "w"), stderr=subprocess.STDOUT)
    first = None
    while (s := status("/")) != 200:
        if s and first is None:
            first = (s, time.time() - t)
        if p.poll() is not None or time.time() - t > 90:
            sys.exit(f"FAIL: exit {p.poll()}, last status {s}; see run{n}.log")
        time.sleep(0.05)
    home = time.time() - t
    said = "; ".join(re.findall(r"Ghost (?:server started|database ready|booted) in [\d.]+s", open(f"{site}/../run{n}.log", errors="replace").read()))
    admin = status("/ghost/")
    line = f"start {n + 1}: first answer {first or 'was the page'}, home page {home:.1f} s, /ghost/ {admin}, {len(group(p.pid))} process(es), {memory(group(p.pid))} ({said})"
    if n == starts - 1:
        time.sleep(idle)
        line += f"; after {idle} s idle {memory(group(p.pid))}"
    t = time.time()
    p.kill() if WINDOWS else os.killpg(p.pid, signal.SIGINT)
    p.wait(20)
    print(line + f"; stopped in {time.time() - t:.1f} s, exit {p.returncode}, {len(group(p.pid))} left", flush=True)
