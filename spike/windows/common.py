"""Shared helpers for the Phase 17 W1 spike on GitHub's Windows runners (docs/roadmap/phase-17.md).

Every check records one row: PASS, FAIL or INFO, with a detail. A failed check never stops the
others; `guard` turns an exception into a FAIL row. `write_table` puts the rows in out/<name>.md
and in the job's summary.
"""

import hashlib
import json
import os
import pathlib
import re
import subprocess
import time
import urllib.request
import zipfile

ROOT = pathlib.Path(os.environ.get("W1_ROOT", r"C:\w1"))
OUT = ROOT / "out"
HERE = pathlib.Path(__file__).resolve().parent

rows = []


def record(q, status, check, detail=""):
    rows.append((q, status, check, str(detail)))
    line = f"{status}: [Q{q}] {check}"
    if detail:
        line += f" -- {detail}"
    print(line, flush=True)


def guard(q, check, fn, *args, **kwargs):
    """Run fn; an exception becomes a FAIL row. Returns fn's result, or None."""
    try:
        return fn(*args, **kwargs)
    except Exception as e:  # noqa: BLE001 - a spike records every failure and goes on
        record(q, "FAIL", check, f"{type(e).__name__}: {str(e)[:400]}")
        return None


def write_table(name):
    OUT.mkdir(parents=True, exist_ok=True)
    lines = [f"## W1 {name}", "", "| Q | Result | Check | Detail |", "|---|---|---|---|"]
    for q, status, check, detail in rows:
        cell = detail.replace("|", "\\|").replace("\r", " ").replace("\n", " ")[:500]
        lines.append(f"| {q} | {status} | {check} | {cell} |")
    count = {s: sum(1 for r in rows if r[1] == s) for s in ("PASS", "FAIL", "INFO")}
    lines += ["", f"{count['PASS']} PASS, {count['FAIL']} FAIL, {count['INFO']} INFO"]
    text = "\n".join(lines) + "\n"
    (OUT / f"{name}.md").write_text(text, encoding="utf-8")
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as f:
            f.write(text + "\n")
    print(text)


def run(cmd, timeout=120, **kwargs):
    """Run a command and return its CompletedProcess; never raises on a non-zero exit."""
    return subprocess.run(cmd, capture_output=True, text=True, timeout=timeout, errors="replace", **kwargs)


def ps(script, timeout=120, shell="powershell", env=None):
    """Run a PowerShell script (Windows PowerShell 5.1 by default, `pwsh` for 7). Windows PowerShell
    gets no PSModulePath: the one pwsh sets (the runner's shell) stops 5.1 loading its own modules,
    such as Microsoft.PowerShell.Security, in run 46531834796."""
    env = dict(env or os.environ)
    if shell == "powershell":
        env = {k: v for k, v in env.items() if k.upper() != "PSMODULEPATH"}
    return run([shell, "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script], timeout=timeout, env=env)


def get(url, timeout=60):
    headers = {"User-Agent": "devid-w1-spike"}
    token = os.environ.get("GH_TOKEN")
    if token and url.startswith("https://api.github.com/"):
        headers["Authorization"] = f"Bearer {token}"
    with urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=timeout) as r:
        return r.read()


def sha256_of(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def download(url, dest, sha256=None):
    dest = pathlib.Path(dest)
    dest.parent.mkdir(parents=True, exist_ok=True)
    if not dest.exists():
        subprocess.run(
            ["curl.exe", "-fsSL", "--retry", "5", "--retry-delay", "3", "--retry-all-errors", "-o", str(dest), url],
            check=True,
            timeout=900,
        )
    if sha256 and sha256_of(dest).lower() != sha256.lower():
        dest.unlink()
        raise RuntimeError(f"{dest.name}: SHA-256 does not match {sha256}")
    return dest


def download_first(urls, dest):
    """The first URL that downloads; returns (path, url)."""
    errors = []
    for url in urls:
        try:
            return download(url, dest), url
        except subprocess.CalledProcessError as e:
            errors.append(f"{url}: curl {e.returncode}")
            pathlib.Path(dest).unlink(missing_ok=True)
    raise RuntimeError("; ".join(errors))


def unzip(archive, dest):
    dest = pathlib.Path(dest)
    with zipfile.ZipFile(archive) as z:
        z.extractall(dest)
    return dest


def hrefs(url):
    """The href values of a page (directory listings, download pages)."""
    html = get(url).decode("utf-8", "replace")
    return re.findall(r"""href=["']([^"']+)["']""", html)


def version_key(text):
    return tuple(int(x) for x in re.findall(r"\d+", text))


def imports(exe):
    """The DLLs a PE file imports, lowercased (pefile)."""
    import pefile

    pe = pefile.PE(str(exe), fast_load=True)
    pe.parse_data_directories(directories=[pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_IMPORT"]])
    return sorted({e.dll.decode().lower() for e in getattr(pe, "DIRECTORY_ENTRY_IMPORT", [])})


def runtime_dlls(exe):
    """The Visual C++ runtime and UCRT DLLs among a program's imports."""
    names = imports(exe)
    return [n for n in names if n.startswith(("vcruntime", "msvcp", "api-ms-win-crt", "ucrtbase", "concrt", "vccorlib"))]


def wait_port(port, host="127.0.0.1", timeout=30.0):
    import socket

    end = time.monotonic() + timeout
    while time.monotonic() < end:
        try:
            with socket.create_connection((host, port), timeout=1):
                return True
        except OSError:
            time.sleep(0.2)
    return False


def rss_mb(pids):
    """Working set and private bytes of the given processes, in MB."""
    import psutil

    ws = priv = 0
    for pid in pids:
        try:
            m = psutil.Process(pid).memory_info()
            ws += m.rss
            priv += getattr(m, "private", 0)
        except psutil.Error:
            pass
    return round(ws / 2**20, 1), round(priv / 2**20, 1)


def descendants(pid):
    import psutil

    try:
        return [p.pid for p in psutil.Process(pid).children(recursive=True)]
    except psutil.Error:
        return []


def dump(name, obj):
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / name).write_text(json.dumps(obj, indent=2, default=str), encoding="utf-8")
