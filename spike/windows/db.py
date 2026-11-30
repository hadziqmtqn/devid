"""Phase 17 W1 on a GitHub Windows runner (docs/roadmap/phase-17.md): question 9's databases, and
question 1's runtime question for their binaries.

    python spike/windows/db.py

MySQL 8.4, PostgreSQL 18 and MongoDB 8.0 from their official Windows archives, which need no
installer: download, start on spare ports, connect, and stop each with its own command, checking
that it stopped cleanly. PostgreSQL is also started directly by an administrator, which it
refuses, and then under a restricted token, the way pg_ctl starts it. Results go to
C:\\w1\\out\\db.md and the job summary.
"""

import subprocess
import time

import psutil

import winjob
from common import (
    ROOT,
    download,
    download_first,
    get,
    guard,
    record,
    rss_mb,
    run,
    runtime_dlls,
    unzip,
    write_table,
)

DB, LOGS = ROOT / "db", ROOT / "logs"
MYSQL_SERIES, MYSQL = "8.4", "8.4.13"
POSTGRES = "18.7"
MONGODB = "8.0.38"
NO_WINDOW = subprocess.CREATE_NO_WINDOW


def tail(text, n=200):
    return " ".join(text.split())[-n:]


def until(fn, seconds):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if fn():
            return True
        time.sleep(0.5)
    return False


def mysql():
    name = f"mysql-{MYSQL}-winx64.zip"
    zp, url = download_first(
        [
            f"https://cdn.mysql.com/Downloads/MySQL-{MYSQL_SERIES}/{name}",
            f"https://downloads.mysql.com/archives/get/p/23/file/{name}",
        ],
        DB / name,
    )
    record(9, "INFO", f"MySQL {MYSQL}: ZIP Archive", f"{zp.stat().st_size >> 20} MB from {url.split('/')[2]}")
    base = unzip(zp, DB) / f"mysql-{MYSQL}-winx64"
    bin_ = base / "bin"
    record(1, "INFO", "mysqld.exe: Visual C++ runtime DLLs it imports", ", ".join(runtime_dlls(bin_ / "mysqld.exe")))
    data = DB / "mysql-data"
    common = ["--no-defaults", f"--basedir={base}", f"--datadir={data}"]
    r = run([str(bin_ / "mysqld.exe"), *common, "--initialize-insecure", "--console"], timeout=600)
    record(9, "PASS" if r.returncode == 0 else "FAIL", "mysqld --initialize-insecure", tail(r.stdout + r.stderr, 160))
    log = open(LOGS / "mysqld.log", "w", encoding="utf-8")
    p = subprocess.Popen(
        [str(bin_ / "mysqld.exe"), *common, "--port=3307", "--bind-address=127.0.0.1", "--mysqlx=OFF", "--console"],
        stdout=log, stderr=subprocess.STDOUT, creationflags=NO_WINDOW,
    )
    admin = [str(bin_ / "mysqladmin.exe"), "--no-defaults", "-h127.0.0.1", "-P3307", "-uroot"]
    ready = until(lambda: run([*admin, "ping"], timeout=10).returncode == 0, 90)
    record(9, "PASS" if ready else "FAIL", "mysqld runs on 127.0.0.1:3307", "" if ready else tail((LOGS / "mysqld.log").read_text(errors="replace")))
    r = run([str(bin_ / "mysql.exe"), "--no-defaults", "-h127.0.0.1", "-P3307", "-uroot", "-N", "-e", "SELECT VERSION()"])
    record(9, "PASS" if MYSQL in r.stdout else "FAIL", "mysql.exe connects", r.stdout.strip() or tail(r.stderr))
    record(13, "INFO", "mysqld idle memory", "%s MB working set, %s MB private" % rss_mb([p.pid]))
    start = time.monotonic()
    run([*admin, "shutdown"], timeout=60)
    try:
        p.wait(90)
    except subprocess.TimeoutExpired:
        pass
    log.close()
    text = (LOGS / "mysqld.log").read_text(errors="replace")
    clean = p.returncode == 0 and "Shutdown complete" in text
    record(9, "PASS" if clean else "FAIL", "mysqladmin shutdown stops mysqld cleanly", f"exit {p.returncode}, {time.monotonic() - start:.1f} s")


def postgres():
    urls = [f"https://get.enterprisedb.com/postgresql/postgresql-{POSTGRES}-{n}-windows-x64-binaries.zip" for n in (1, 2, 3)]
    zp, url = download_first(urls, DB / f"postgresql-{POSTGRES}-windows-x64-binaries.zip")
    record(9, "INFO", f"PostgreSQL {POSTGRES}: EDB's binaries zip", f"{url.rsplit('/', 1)[-1]}, {zp.stat().st_size >> 20} MB")
    base = unzip(zp, DB) / "pgsql"
    bin_ = base / "bin"
    record(1, "INFO", "postgres.exe: Visual C++ runtime DLLs it imports", ", ".join(runtime_dlls(bin_ / "postgres.exe")))
    data = DB / "pg-data"
    r = run([str(bin_ / "initdb.exe"), "-D", str(data), "-U", "postgres", "-A", "trust", "-E", "UTF8", "--no-instructions"], timeout=300)
    record(9, "PASS" if r.returncode == 0 else "FAIL", "initdb, run by an administrator", tail(r.stdout + r.stderr, 160))
    try:
        r = run([str(bin_ / "postgres.exe"), "-D", str(data), "-p", "5433"], timeout=20)
        record(9, "INFO", "postgres.exe started directly by an administrator", f"exit {r.returncode}: " + tail(r.stdout + r.stderr, 220))
    except subprocess.TimeoutExpired:
        record(9, "INFO", "postgres.exe started directly by an administrator", "it ran (no refusal within 20 s)")
        for proc in psutil.process_iter(["name"]):
            if (proc.info["name"] or "").lower() == "postgres.exe":
                proc.kill()
        time.sleep(2)
    cmd = f'"{bin_ / "postgres.exe"}" -D "{data}" -p 5433 -c listen_addresses=127.0.0.1'
    process, pid = winjob.spawn_restricted(cmd, output=LOGS / "postgres.log")
    pidfile = data / "postmaster.pid"

    def ready():
        try:
            lines = pidfile.read_text().splitlines()
        except OSError:
            return False
        return len(lines) >= 8 and lines[0].strip() == str(pid) and lines[7].strip() == "ready"

    ok = until(ready, 60)
    lines = pidfile.read_text().splitlines() if pidfile.exists() else []
    detail = " | ".join(lines[:8])
    if not ok:
        ended = winjob.wait(process, 1)
        detail += f" (process {'exited ' + format(winjob.exit_code(process), '#x') if ended else 'still running'}; log: {tail((LOGS / 'postgres.log').read_text(errors='replace'), 200)})"
    record(9, "PASS" if ok else "FAIL", "postgres under a restricted token: postmaster.pid names it and says `ready` on line 8", detail)
    if not ok:
        pg_ctl_start(bin_, data)
        return
    r = run([str(bin_ / "psql.exe"), "-h", "127.0.0.1", "-p", "5433", "-U", "postgres", "-At", "-c", "SELECT version()"])
    record(9, "PASS" if "PostgreSQL" in r.stdout else "FAIL", "psql connects", r.stdout.strip()[:80] or tail(r.stderr))
    record(13, "INFO", "postgres idle memory (all its processes)", "%s MB working set, %s MB private" % rss_mb([pid] + [c.pid for c in psutil.Process(pid).children(recursive=True)]))
    start = time.monotonic()
    r = run([str(bin_ / "pg_ctl.exe"), "stop", "-D", str(data), "-m", "fast"], timeout=90)
    stopped = winjob.wait(process, 60)
    text = (LOGS / "postgres.log").read_text(errors="replace")
    clean = stopped and "database system is shut down" in text
    record(9, "PASS" if clean else "FAIL", "pg_ctl stop -m fast stops it cleanly", f"{time.monotonic() - start:.1f} s; pg_ctl: {tail(r.stdout + r.stderr, 100)}")
    pg_ctl_start(bin_, data)


def pg_ctl_start(bin_, data):
    """pg_ctl start, run by an administrator: pg_ctl restarts itself under a restricted token."""
    log = LOGS / "pg_ctl.log"
    # No pipes: the server pg_ctl starts inherits them and keeps them open, which hung
    # subprocess.run until the job's timeout in run 46533978044.
    with open(LOGS / "pg_ctl.out", "w", encoding="utf-8") as out:
        code = subprocess.run(
            [str(bin_ / "pg_ctl.exe"), "start", "-D", str(data), "-o", "-p 5434 -c listen_addresses=127.0.0.1", "-l", str(log), "-w", "-t", "60"],
            stdout=out, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, timeout=120,
        ).returncode
    said = (LOGS / "pg_ctl.out").read_text(errors="replace")
    record(9, "PASS" if code == 0 else "FAIL", "pg_ctl start, run by an administrator", tail(said, 160))
    r = run([str(bin_ / "psql.exe"), "-h", "127.0.0.1", "-p", "5434", "-U", "postgres", "-At", "-c", "SELECT 1"])
    record(9, "PASS" if r.stdout.strip() == "1" else "FAIL", "psql reaches the pg_ctl-started server", r.stdout.strip() or tail(r.stderr))
    r = run([str(bin_ / "pg_ctl.exe"), "stop", "-D", str(data), "-m", "fast", "-w"], timeout=90)
    text = log.read_text(errors="replace") if log.exists() else ""
    record(9, "PASS" if r.returncode == 0 and "database system is shut down" in text else "FAIL", "pg_ctl stop of that server", tail(r.stdout + r.stderr, 120))


def mongodb():
    url = f"https://fastdl.mongodb.org/windows/mongodb-windows-x86_64-{MONGODB}.zip"
    sha = None
    try:
        sha = get(url + ".sha256").decode().split()[0]
    except Exception:  # noqa: BLE001 - the checksum file is optional here
        pass
    zp = download(url, DB / url.rsplit("/", 1)[-1], sha256=sha)
    record(9, "INFO", f"MongoDB {MONGODB}: Windows zip", f"{zp.stat().st_size >> 20} MB, SHA-256 {'matches' if sha else 'not checked'}")
    folder = unzip(zp, DB / "mongodb")
    mongod = next(folder.rglob("mongod.exe"))
    record(1, "INFO", "mongod.exe: Visual C++ runtime DLLs it imports", ", ".join(runtime_dlls(mongod)))
    data = DB / "mongo-data"
    data.mkdir(parents=True, exist_ok=True)
    p = subprocess.Popen(
        [str(mongod), "--dbpath", str(data), "--port", "27018", "--bind_ip", "127.0.0.1", "--logpath", str(LOGS / "mongod.log")],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=NO_WINDOW,
    )
    from pymongo import MongoClient

    client = MongoClient("mongodb://127.0.0.1:27018/?directConnection=true", serverSelectionTimeoutMS=2000)

    def ping():
        try:
            client.admin.command("ping")
            return True
        except Exception:  # noqa: BLE001
            return False

    ok = until(ping, 90)
    record(9, "PASS" if ok else "FAIL", "mongod runs on 127.0.0.1:27018", "")
    if ok:
        client.w1.items.insert_one({"name": "w1"})
        found = client.w1.items.find_one({"name": "w1"})
        record(9, "PASS" if found else "FAIL", "pymongo writes and reads a document", "")
    record(13, "INFO", "mongod idle memory", "%s MB working set, %s MB private" % rss_mb([p.pid]))
    start = time.monotonic()
    try:
        client.admin.command("shutdown")
    except Exception:  # noqa: BLE001 - the server closes the connection as it stops
        pass
    try:
        p.wait(90)
    except subprocess.TimeoutExpired:
        pass
    text = (LOGS / "mongod.log").read_text(errors="replace")
    clean = p.returncode == 0 and "Shutting down" in text
    record(9, "PASS" if clean else "FAIL", "the shutdown command stops mongod cleanly", f"exit {p.returncode}, {time.monotonic() - start:.1f} s")
    r = run([str(mongod), "--shutdown", "--dbpath", str(data)], timeout=30)
    record(9, "INFO", "mongod --shutdown on Windows", f"exit {r.returncode}: " + tail(r.stdout + r.stderr, 160))


def main():
    for d in (DB, LOGS):
        d.mkdir(parents=True, exist_ok=True)
    guard(9, "MySQL", mysql)
    guard(9, "PostgreSQL", postgres)
    guard(9, "MongoDB", mongodb)
    write_table("db")


if __name__ == "__main__":
    main()
