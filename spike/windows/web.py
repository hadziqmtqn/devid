"""Phase 17 W1 on a GitHub Windows runner (docs/roadmap/phase-17.md): questions 1 to 6, 8 to 11
and 13, as far as a runner can answer them.

    python spike/windows/web.py

Everything lives under C:\\w1 (W1_ROOT). The runner is an administrator without prompts, so the
elevated parts run for real: the NRPT rule, the machine's Root store, a second local user, IIS.
A process "without admin rights" is one under a restricted token (winjob.spawn_restricted).
Results go to C:\\w1\\out\\web.md and the job summary.
"""

import json
import os
import re
import secrets
import shutil
import socket
import subprocess
import sys
import threading
import time

import psutil

import winjob
from common import (
    HERE,
    OUT,
    ROOT,
    download,
    download_first,
    dump,
    get,
    guard,
    hrefs,
    ps,
    record,
    rss_mb,
    run,
    runtime_dlls,
    sha256_of,
    unzip,
    version_key,
    wait_port,
    write_table,
)

PY = sys.executable
DL, WWW, CERTS, LOGS = ROOT / "dl", ROOT / "www", ROOT / "certs", ROOT / "logs"
RELEASES = "https://downloads.php.net/~windows/releases/"
PECL = "https://downloads.php.net/~windows/pecl/releases/"
SITES = ["shop.test", "*.shop.test", "pool.test", "children.test", "relay.test", "new.test"]
ROGUE = "devid-rogue.example"
CRL_URL = "http://127.0.0.1:8088/devid-ca.crl"
NO_WINDOW = subprocess.CREATE_NO_WINDOW
procs = {}
state = {}


def background(cmd, name, **kwargs):
    kwargs.setdefault("creationflags", NO_WINDOW)
    log = open(LOGS / f"{name}.out", "w", encoding="utf-8")
    procs[name] = subprocess.Popen([str(c) for c in cmd], stdout=log, stderr=subprocess.STDOUT, **kwargs)
    return procs[name]


def stop(name):
    p = procs.pop(name, None)
    if p and p.poll() is None:
        try:
            kids = [c.pid for c in psutil.Process(p.pid).children(recursive=True)]
        except psutil.Error:
            kids = []
        for pid in kids + [p.pid]:
            try:
                psutil.Process(pid).kill()
            except psutil.Error:
                pass
        p.wait(10)


def curl(url, hosts=(), *extra, timeout=40, revoke=False):
    """(exit code, HTTP code, seconds, body, stderr) from Windows' own curl.exe (Schannel).

    Schannel's revocation check fails for a leaf with no CRL or OCSP address
    (CRYPT_E_NO_REVOCATION_CHECK, run 46531834796), so every check passes --ssl-no-revoke except
    the ones about revocation (`revoke=True`)."""
    cmd = ["curl.exe", "-sS", "--max-time", "30", "-o", "-", "-w", "\n%{http_code} %{time_total}"]
    if not revoke:
        cmd.append("--ssl-no-revoke")
    for host in hosts:
        cmd += ["--resolve", f"{host}:443:127.0.0.1", "--resolve", f"{host}:80:127.0.0.1"]
    cmd += list(extra) + [url]
    r = run(cmd, timeout=timeout)
    body, _, tail = r.stdout.rpartition("\n")
    code, _, secs = tail.partition(" ")
    try:
        seconds = float(secs)
    except ValueError:
        seconds = 0.0
    return r.returncode, code, seconds, body, r.stderr.strip()


def php_cgi_pids(parent):
    try:
        return [c.pid for c in psutil.Process(parent).children(recursive=True) if c.name().lower() == "php-cgi.exe"]
    except psutil.Error:
        return []


def browser(which, url, expected, *extra, timeout=120):
    r = run([PY, str(HERE / "browser.py"), which, url, expected, *extra], timeout=timeout)
    return r.returncode == 0, " ".join((r.stdout + r.stderr).split())[:300]


# Q0: the runner.
def runner():
    r = ps("Get-CimInstance Win32_OperatingSystem | ForEach-Object { \"$($_.Caption) $($_.Version)\" }")
    record(0, "INFO", "runner", r.stdout.strip())
    record(0, "INFO", "this process's token has Administrators enabled", winjob.is_admin_token())
    r = ps(
        "Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue | Where-Object { $_.LocalPort -in 53,80,443 } | "
        "ForEach-Object { \"tcp $($_.LocalAddress):$($_.LocalPort) pid $($_.OwningProcess)\" }; "
        "Get-NetUDPEndpoint -LocalPort 53 -ErrorAction SilentlyContinue | "
        "ForEach-Object { \"udp $($_.LocalAddress):$($_.LocalPort) pid $($_.OwningProcess)\" }"
    )
    record(5, "INFO", "listeners on 53, 80 and 443 before the spike", "; ".join(r.stdout.split("\n")).strip("; ") or "none")
    r = run(["netsh", "int", "ipv4", "show", "excludedportrange", "protocol=tcp"])
    record(5, "INFO", "Hyper-V/WinNAT excluded TCP port ranges", " ".join(r.stdout.split())[:300])
    r = ps("(Get-Item C:\\Windows\\System32\\vcruntime140.dll).VersionInfo.FileVersion")
    record(1, "INFO", "the runner's installed VC++ runtime (vcruntime140.dll)", r.stdout.strip())


# Q1: PHP's official builds.
def php_zip(series):
    rel = json.loads(get(RELEASES + "releases.json"))
    for key, val in (rel.get(series) or {}).items():
        if key.startswith("nts-") and key.endswith("-x64") and isinstance(val, dict) and "zip" in val:
            return val["zip"]["path"], val["zip"].get("sha256")
    for base in (RELEASES, RELEASES + "archives/"):
        names = {h.rstrip("/").rsplit("/", 1)[-1] for h in hrefs(base)}
        found = sorted((n for n in names if re.fullmatch(rf"php-{re.escape(series)}\.\d+-nts-Win32-vs\d+-x64\.zip", n)), key=version_key)
        if found:
            return found[-1], None
    raise RuntimeError(f"no NTS x64 zip for PHP {series}")


def install_php(series):
    name, sha = php_zip(series)
    zp, url = download_first([RELEASES + name, RELEASES + "archives/" + name], DL / name)
    checked = "not published"
    if sha:
        checked = "matches" if sha256_of(zp).lower() == sha.lower() else "DIFFERS"
    dest = unzip(zp, ROOT / f"php{series.replace('.', '')}")
    record(1, "INFO", f"PHP {series}: the PHP project's NTS x64 zip", f"{name}, {zp.stat().st_size >> 20} MB, SHA-256 {checked}")
    r = run([str(dest / "php-cgi.exe"), "-v"])
    first = (r.stdout or r.stderr).strip().splitlines()[:1]
    ok = r.returncode == 0 and "cgi-fcgi" in r.stdout
    record(1, "PASS" if ok else "FAIL", f"php-cgi {series} runs", first[0] if first else f"exit {r.returncode:#x}")
    dlls = set(runtime_dlls(dest / "php-cgi.exe"))
    for lib in dest.glob("php8*.dll"):
        dlls |= set(runtime_dlls(lib))
    record(1, "INFO", f"PHP {series}: Visual C++ runtime DLLs it imports", ", ".join(sorted(dlls)))
    shipped = sorted(p.name for p in dest.glob("*.dll") if p.name.lower().startswith(("vcruntime", "msvcp")))
    record(1, "INFO", f"PHP {series}: runtime DLLs inside the zip", ", ".join(shipped) or "none")
    return dest


def xdebug_url(series):
    html = get("https://xdebug.org/download").decode("utf-8", "replace")
    for path in re.findall(r"/files/php_xdebug-[^\"'\s<>]+\.dll", html):
        name = path.rsplit("/", 1)[-1]
        if f"-{series}-" in name and "-nts-" in name and "x86_64" in name:
            return "https://xdebug.org" + path
    return None


def pecl_url(ext, series):
    base = PECL + ext + "/"
    versions = {h.rstrip("/").rsplit("/", 1)[-1] for h in hrefs(base)}
    stable = sorted((v for v in versions if re.fullmatch(r"\d+\.\d+\.\d+", v)), key=version_key, reverse=True)
    for v in stable[:8]:
        for h in hrefs(f"{base}{v}/"):
            name = h.rsplit("/", 1)[-1]
            if re.fullmatch(rf"php_{ext}-{re.escape(v)}-{re.escape(series)}-nts-vs\d+-x64\.zip", name):
                return f"{base}{v}/{name}"
    return None


def extensions(series, php):
    tag = series.replace(".", "")
    ext_dir = php / "ext"
    lines = [f'extension_dir="{ext_dir.as_posix()}"']
    wanted = []
    for ext in ("apcu", "imagick"):
        url = guard(1, f"find the {ext} DLL for PHP {series}", pecl_url, ext, series)
        if not url:
            record(1, "INFO", f"PHP {series}: no {ext} DLL published", "")
            continue
        zp = download(url, DL / url.rsplit("/", 1)[-1])
        tmp = unzip(zp, ROOT / f"x-{ext}{tag}")
        for dll in tmp.rglob("*.dll"):
            shutil.copy2(dll, ext_dir if dll.name.lower().startswith("php_") else php)
        lines.append(f"extension={ext}")
        wanted.append(ext)
        record(1, "INFO", f"PHP {series}: {ext} DLL", url.rsplit("/", 1)[-1])
    url = guard(1, f"find Xdebug's DLL for PHP {series}", xdebug_url, series)
    if url:
        dll = download(url, ext_dir / "php_xdebug.dll")
        lines.append(f'zend_extension="{dll.as_posix()}"')
        wanted.append("xdebug")
        record(1, "INFO", f"PHP {series}: Xdebug DLL", url.rsplit("/", 1)[-1])
    else:
        record(1, "INFO", f"PHP {series}: no Xdebug DLL on xdebug.org", "")
    ini = ROOT / f"ext{tag}.ini"
    ini.write_text("\n".join(lines) + "\n", encoding="utf-8")
    r = run([str(php / "php.exe"), "-c", str(ini), "-m"])
    loaded = r.stdout.lower()
    for ext in wanted:
        ok = re.search(rf"^{ext}$", loaded, re.M) is not None
        problem = " ".join(r.stderr.split())[:200]
        record(1, "PASS" if ok else "FAIL", f"PHP {series} loads {ext}", "" if ok else problem)
    if "imagick" in wanted:
        r = run([str(php / "php.exe"), "-c", str(ini), "-r", "echo count(Imagick::queryFormats());"])
        record(1, "PASS" if r.stdout.strip().isdigit() else "FAIL", f"PHP {series}: imagick reads its formats", (r.stdout or r.stderr).strip()[:120])


# Certificates like ca.rs: an ECDSA P-256 CA, path length 0, name-constrained to `test`.
def certificates():
    import datetime

    from cryptography import x509
    from cryptography.hazmat.primitives import hashes, serialization
    from cryptography.hazmat.primitives.asymmetric import ec
    from cryptography.x509.oid import ExtendedKeyUsageOID, NameOID

    CERTS.mkdir(parents=True, exist_ok=True)
    now = datetime.datetime.now(datetime.timezone.utc)

    def ca(cn):
        key = ec.generate_private_key(ec.SECP256R1())
        name = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, cn)])
        usage = x509.KeyUsage(True, False, False, False, False, True, True, False, False)
        cert = (
            x509.CertificateBuilder()
            .subject_name(name)
            .issuer_name(name)
            .public_key(key.public_key())
            .serial_number(x509.random_serial_number())
            .not_valid_before(now - datetime.timedelta(days=1))
            .not_valid_after(now + datetime.timedelta(days=30))
            .add_extension(x509.BasicConstraints(ca=True, path_length=0), critical=True)
            .add_extension(usage, critical=True)
            .add_extension(x509.NameConstraints(permitted_subtrees=[x509.DNSName("test")], excluded_subtrees=None), critical=True)
            .add_extension(x509.SubjectKeyIdentifier.from_public_key(key.public_key()), critical=False)
            .sign(key, hashes.SHA256())
        )
        return key, cert

    def leaf(ca_key, ca_cert, names, stem, crl=None):
        key = ec.generate_private_key(ec.SECP256R1())
        usage = x509.KeyUsage(True, False, False, False, False, False, False, False, False)
        builder = x509.CertificateBuilder()
        if crl:
            point = x509.DistributionPoint([x509.UniformResourceIdentifier(crl)], None, None, None)
            builder = builder.add_extension(x509.CRLDistributionPoints([point]), critical=False)
        cert = (
            builder
            .subject_name(x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, names[0])]))
            .issuer_name(ca_cert.subject)
            .public_key(key.public_key())
            .serial_number(x509.random_serial_number())
            .not_valid_before(now - datetime.timedelta(days=1))
            .not_valid_after(now + datetime.timedelta(days=30))
            .add_extension(x509.SubjectAlternativeName([x509.DNSName(n) for n in names]), critical=False)
            .add_extension(x509.BasicConstraints(ca=False, path_length=None), critical=True)
            .add_extension(usage, critical=True)
            .add_extension(x509.ExtendedKeyUsage([ExtendedKeyUsageOID.SERVER_AUTH]), critical=False)
            .add_extension(x509.AuthorityKeyIdentifier.from_issuer_public_key(ca_key.public_key()), critical=False)
            .sign(ca_key, hashes.SHA256())
        )
        (CERTS / f"{stem}.crt").write_bytes(cert.public_bytes(serialization.Encoding.PEM))
        (CERTS / f"{stem}.key").write_bytes(
            key.private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8, serialization.NoEncryption())
        )

    ca_key, ca_cert = ca("Devid W1 spike CA")
    (CERTS / "ca.crt").write_bytes(ca_cert.public_bytes(serialization.Encoding.PEM))
    leaf(ca_key, ca_cert, SITES, "shop")
    leaf(ca_key, ca_cert, [ROGUE], "rogue")
    leaf(ca_key, ca_cert, ["crl.test"], "crl", crl=CRL_URL)
    revoked = (
        x509.CertificateRevocationListBuilder()
        .issuer_name(ca_cert.subject)
        .last_update(now - datetime.timedelta(days=1))
        .next_update(now + datetime.timedelta(days=30))
        .add_extension(x509.AuthorityKeyIdentifier.from_issuer_public_key(ca_key.public_key()), critical=False)
        .add_extension(x509.CRLNumber(1), critical=False)
        .sign(ca_key, hashes.SHA256())
    )
    (CERTS / "ca.crl").write_bytes(revoked.public_bytes(serialization.Encoding.DER))
    _, other = ca("Devid W1 spike CA, user store")
    (CERTS / "other-ca.crt").write_bytes(other.public_bytes(serialization.Encoding.PEM))
    record(6, "INFO", "a CA like ca.rs's (P-256, path length 0, permitted DNS `test`) and leaves", f"{SITES} and {ROGUE}")


def trust_ca():
    r = run(["certutil", "-addstore", "Root", str(CERTS / "ca.crt")])
    tail = " ".join(r.stdout.split())[-160:]
    record(6, "PASS" if r.returncode == 0 else "FAIL", "the CA into the machine's Root store, elevated (certutil -addstore Root)", tail)


# The web root, the PHP backends and nginx.
def web_root():
    (WWW / "shop").mkdir(parents=True, exist_ok=True)
    (WWW / "static").mkdir(parents=True, exist_ok=True)
    (WWW / "shop" / "index.php").write_text(
        "<?php echo 'shop ', PHP_VERSION, ' pid ', getmypid(), ' host ', $_SERVER['HTTP_HOST'] ?? '';\n", encoding="utf-8"
    )
    (WWW / "shop" / "sleep.php").write_text(
        "<?php usleep(((int) ($_GET['ms'] ?? 1000)) * 1000); echo 'slept pid ', getmypid();\n", encoding="utf-8"
    )
    (WWW / "static" / "index.html").write_text("w1-rogue-body\n", encoding="utf-8")


def backends(cgi):
    background([PY, HERE / "pool.py", cgi, 9101, LOGS / "pool.log"], "pool")
    env = {**os.environ, "PHP_FCGI_CHILDREN": "4", "PHP_FCGI_MAX_REQUESTS": "0"}
    background([cgi, "-n", "-d", "cgi.force_redirect=0", "-b", "127.0.0.1:9201"], "children", env=env)
    background([PY, HERE / "relay.py", cgi, 9301, LOGS / "relay.log"], "relay")
    for port, name in ((9101, "on demand, socket handed over (a)"), (9201, "PHP_FCGI_CHILDREN=4 (b)"), (9301, "on demand, relay (c)")):
        ok = wait_port(port, timeout=20)
        record(2, "PASS" if ok else "FAIL", f"PHP backend listens on 127.0.0.1:{port}: {name}", "")


def nginx_download():
    links = hrefs("https://nginx.org/en/download.html")
    versions = sorted(
        {m.group(1) for h in links if (m := re.search(r"/download/nginx-(\d+\.\d+\.\d+)\.zip$", h))},
        key=version_key,
    )
    stable = [v for v in versions if int(v.split(".")[1]) % 2 == 0]
    version = stable[-1]
    zp = download(f"https://nginx.org/download/nginx-{version}.zip", DL / f"nginx-{version}.zip")
    unzip(zp, ROOT)
    record(3, "INFO", "nginx for Windows from nginx.org", f"{version} (stable), {zp.stat().st_size >> 10} KB")
    return ROOT / f"nginx-{version}"


def nginx_conf(nginx, extra_sites=(), slash="/"):
    def p(path):
        text = str(path)
        return text.replace("\\", "/") if slash == "/" else text.replace("/", "\\")

    def php_site(names, port, cert="shop"):
        return f"""
    server {{
        listen 127.0.0.1:443 ssl;
        server_name {names};
        ssl_certificate "{p(CERTS / (cert + '.crt'))}";
        ssl_certificate_key "{p(CERTS / (cert + '.key'))}";
        root "{p(WWW / 'shop')}";
        index index.php;
        location ~ \\.php$ {{
            fastcgi_pass 127.0.0.1:{port};
            include "{p(nginx / 'conf' / 'fastcgi_params')}";
            fastcgi_param SCRIPT_FILENAME $document_root$fastcgi_script_name;
        }}
    }}"""

    sites = [
        php_site("shop.test ~^[a-z0-9-]+\\.shop\\.test$", 9201),
        php_site("pool.test", 9101),
        php_site("children.test", 9201),
        php_site("relay.test", 9301),
        php_site("crl.test", 9201, cert="crl"),
        f"""
    server {{
        listen 127.0.0.1:443 ssl;
        server_name {ROGUE};
        ssl_certificate "{p(CERTS / 'rogue.crt')}";
        ssl_certificate_key "{p(CERTS / 'rogue.key')}";
        root "{p(WWW / 'static')}";
    }}""",
    ] + [php_site(n, port) for n, port in extra_sites]
    temp = ROOT / "ntemp"
    return f"""worker_processes 1;
error_log "{p(LOGS / 'nginx-error.log')}";
pid "{p(LOGS / 'nginx.pid')}";
events {{ worker_connections 1024; }}
http {{
    include "{p(nginx / 'conf' / 'mime.types')}";
    access_log "{p(LOGS / 'nginx-access.log')}";
    client_body_temp_path "{p(temp / 'body')}";
    proxy_temp_path "{p(temp / 'proxy')}";
    fastcgi_temp_path "{p(temp / 'fastcgi')}";
    uwsgi_temp_path "{p(temp / 'uwsgi')}";
    scgi_temp_path "{p(temp / 'scgi')}";
    server {{
        listen 127.0.0.1:8088 default_server;
        location = /devid-ca.crl {{
            root "{p(CERTS)}";
            try_files /ca.crl =404;
            default_type application/pkix-crl;
        }}
        location / {{
            return 404;
        }}
    }}
    server {{
        listen 127.0.0.1:443 ssl default_server;
        ssl_reject_handshake on;
    }}{''.join(sites)}
}}
"""


def nginx_cmd(nginx, conf, *extra):
    return [str(nginx / "nginx.exe"), "-p", nginx.as_posix() + "/", "-c", conf.as_posix(), *extra]


def start_nginx(nginx):
    (ROOT / "ntemp").mkdir(exist_ok=True)
    conf = ROOT / "nginx.conf"
    conf.write_text(nginx_conf(nginx), encoding="utf-8")
    r = run(nginx_cmd(nginx, conf, "-t"), cwd=nginx)
    record(3, "PASS" if r.returncode == 0 else "FAIL", "nginx -t accepts Devid-style config with drive-letter paths (C:/...)", " ".join(r.stderr.split())[-160:])
    back = ROOT / "nginx-backslash.conf"
    back.write_text(nginx_conf(nginx, slash="\\"), encoding="utf-8")
    r = run(nginx_cmd(nginx, back, "-t"), cwd=nginx)
    record(3, "INFO", "nginx -t with backslash paths (C:\\...) in quotes", ("accepted" if r.returncode == 0 else "refused: ") + " ".join(r.stderr.split())[-160:])
    background(nginx_cmd(nginx, conf), "nginx", cwd=nginx)
    ok = wait_port(443, timeout=15)
    record(3, "PASS" if ok else "FAIL", "nginx listens on 127.0.0.1:443 as an ordinary child process", "")
    state["nginx_conf"] = conf
    return conf


def serve_checks():
    code, http, secs, body, err = curl("https://shop.test/", ["shop.test"])
    ok = http == "200" and body.startswith("shop")
    detail = body[:80] if ok else f"curl {code} {err[:200]}"
    record(3, "PASS" if ok else "FAIL", "https://shop.test/ through nginx, PHP on demand (curl.exe, Schannel, --ssl-no-revoke)", detail)
    code, http, _, body, err = curl("https://shop.test/", ["shop.test"], revoke=True)
    record(6, "INFO", "curl.exe's default revocation check, leaf with no CRL address", f"curl {code} HTTP {http} {err[:140]}")
    code, http, _, body, err = curl("https://shop.test/", ["shop.test"], "--ssl-revoke-best-effort", revoke=True)
    record(6, "INFO", "the same with --ssl-revoke-best-effort", f"curl {code} HTTP {http} {err[:140]}")
    code, http, _, body, err = curl("https://crl.test/", ["crl.test"], revoke=True)
    record(6, "PASS" if http == "200" else "FAIL", f"curl.exe's default revocation check, leaf naming a CRL at {CRL_URL}", f"curl {code} HTTP {http} {body[:40]} {err[:140]}")
    code, http, _, body, err = curl("https://acme.shop.test/", ["acme.shop.test"])
    record(3, "PASS" if http == "200" and "acme.shop.test" in body else "FAIL", "a subdomain, https://acme.shop.test/", body[:80] or err[:160])
    code, http, _, body, err = curl("https://a.b.shop.test/", ["a.b.shop.test"])
    record(3, "PASS" if http != "200" else "FAIL", "a deeper name, a.b.shop.test, is refused (ssl_reject_handshake)", f"curl {code}: {err[:120]}")


# Q2: PHP on demand, three ways.
def parallel(url, host, n=4, ms=1000):
    out = [None] * n

    def one(i):
        out[i] = curl(f"{url}?ms={ms}", [host])

    threads = [threading.Thread(target=one, args=(i,)) for i in range(n)]
    start = time.perf_counter()
    for t in threads:
        t.start()
    for t in threads:
        t.join(60)
    wall = time.perf_counter() - start
    pids = {m.group(1) for r in out if r and (m := re.search(r"pid (\d+)", r[3]))}
    return wall, pids, out


def watch_peak(parent, stop_event, peak):
    while not stop_event.is_set():
        peak[0] = max(peak[0], len(php_cgi_pids(parent)))
        time.sleep(0.05)


def on_demand(name, host, proc_name):
    parent = procs[proc_name].pid
    start = time.monotonic()
    while php_cgi_pids(parent) and time.monotonic() - start < 25:
        time.sleep(0.5)
    record(2, "PASS" if not php_cgi_pids(parent) else "FAIL", f"{name}: no php-cgi while idle", f"{len(php_cgi_pids(parent))} running")
    code, http, first, body, err = curl(f"https://{host}/", [host])
    record(2, "INFO", f"{name}: the first request, which starts php-cgi", f"HTTP {http}, {first * 1000:.0f} ms")
    code, http, warm, body, err = curl(f"https://{host}/", [host])
    record(2, "INFO", f"{name}: a request with php-cgi running", f"HTTP {http}, {warm * 1000:.0f} ms")
    peak, done = [0], threading.Event()
    threading.Thread(target=watch_peak, args=(parent, done, peak), daemon=True).start()
    wall, pids, _ = parallel(f"https://{host}/sleep.php", host)
    done.set()
    ok = wall < 2.5 and len(pids) == 4
    record(2, "PASS" if ok else "FAIL", f"{name}: 4 requests of 1 s at once", f"{wall:.2f} s, {len(pids)} php-cgi served them, peak {peak[0]} running")
    record(13, "INFO", f"{name}: memory of the php-cgi processes under load", "%s MB working set, %s MB private" % rss_mb(php_cgi_pids(parent)))
    start = time.monotonic()
    while php_cgi_pids(parent) and time.monotonic() - start < 25:
        time.sleep(0.5)
    left = len(php_cgi_pids(parent))
    record(2, "PASS" if not left else "FAIL", f"{name}: php-cgi stops after 10 s idle", f"{left} left after {time.monotonic() - start:.1f} s")
    if proc_name == "pool":
        owners = [l.split()[1] for l in (LOGS / "pool.log").read_text().splitlines() if " owners:" in l]
        record(10, "INFO", "TCP table owner of connections php-cgi accepted on the inherited socket", "; ".join(sorted(set(owners))) or "none seen")


def fixed_pool():
    parent = procs["children"].pid
    count = len(php_cgi_pids(parent)) + 1
    record(2, "INFO", "PHP_FCGI_CHILDREN=4: php-cgi processes while idle", f"{count} (a parent and its children)")
    record(13, "INFO", "PHP_FCGI_CHILDREN=4: idle memory", "%s MB working set, %s MB private" % rss_mb(php_cgi_pids(parent) + [parent]))
    wall, pids, _ = parallel("https://children.test/sleep.php", "children.test")
    record(2, "PASS" if wall < 2.5 and len(pids) == 4 else "FAIL", "PHP_FCGI_CHILDREN=4: 4 requests of 1 s at once", f"{wall:.2f} s, {len(pids)} php-cgi served them")


# Q3: a reload with a request in flight.
def reload_check(nginx):
    conf = state["nginx_conf"]
    result = {}
    t = threading.Thread(target=lambda: result.update(r=curl("https://shop.test/sleep.php?ms=4000", ["shop.test"])))
    t.start()
    time.sleep(1.5)
    conf.write_text(nginx_conf(nginx, extra_sites=[("new.test", 9201)]), encoding="utf-8")
    r = run(nginx_cmd(nginx, conf, "-s", "reload"), cwd=nginx)
    record(3, "PASS" if r.returncode == 0 else "FAIL", "nginx -s reload (it signals the master through a named event)", " ".join(r.stderr.split())[-120:])
    t.join(30)
    code, http, secs, body, err = result.get("r", (None, "", 0, "", "no answer"))
    record(3, "PASS" if http == "200" and "slept" in body else "FAIL", "a 4 s request in flight during the reload completes", f"HTTP {http}, {secs:.1f} s {err[:100]}")
    for _ in range(10):
        code, http, _, body, err = curl("https://new.test/", ["new.test"])
        if http == "200":
            break
        time.sleep(0.5)
    record(3, "PASS" if http == "200" else "FAIL", "the reload added https://new.test/", body[:60] or err[:120])
    pids = [procs["nginx"].pid] + [c.pid for c in psutil.Process(procs["nginx"].pid).children(recursive=True)]
    record(13, "INFO", "nginx idle memory (master and worker)", "%s MB working set, %s MB private" % rss_mb(pids))


# Q4: DNS through an NRPT rule.
def dns_start(address="127.0.0.1"):
    stop("dns")
    background([PY, HERE / "dns_server.py", address, 53, LOGS / "dns.log"], "dns")
    time.sleep(1.5)
    return procs["dns"].poll() is None


def resolve(name):
    r = ps(f"(Resolve-DnsName -Name '{name}' -Type A -DnsOnly -QuickTimeout -ErrorAction Stop | Where-Object Type -eq 'A').IPAddress")
    return r.stdout.strip(), " ".join(r.stderr.split())[:160]


def dns_checks():
    ok = dns_start()
    record(4, "PASS" if ok else "FAIL", "Devid's DNS stand-in listens on 127.0.0.1:53, UDP and TCP, as a user process", (LOGS / "dns.out").read_text()[-200:] if not ok else "")
    r = ps("Add-DnsClientNrptRule -Namespace '.test' -NameServers '127.0.0.1'; Clear-DnsClientCache; (Get-DnsClientNrptRule | Measure-Object).Count")
    record(4, "PASS" if r.returncode == 0 else "FAIL", "Add-DnsClientNrptRule -Namespace .test -NameServers 127.0.0.1, elevated", (r.stdout + r.stderr).strip()[:160])
    r = ps("Get-DnsClientNrptPolicy -Effective | ForEach-Object { \"$($_.Namespace) -> $($_.NameServers)\" }")
    record(4, "INFO", "Get-DnsClientNrptPolicy -Effective", r.stdout.strip()[:200])
    for name in ("shop.test", "acme.shop.test", "a.b.shop.test"):
        ip, err = resolve(name)
        record(4, "PASS" if ip == "127.0.0.1" else "FAIL", f"Resolve-DnsName {name}", ip or err)
    log = (LOGS / "dns.log").read_text(encoding="utf-8")
    record(4, "PASS" if "acme.shop.test 1" in log else "FAIL", "those queries reached Devid's DNS", " / ".join(log.strip().splitlines()[-4:]))
    ip, err = resolve("github.com")
    log = (LOGS / "dns.log").read_text(encoding="utf-8")
    record(4, "PASS" if ip and "github.com" not in log else "FAIL", "other names keep their normal route", ip.splitlines()[0] if ip else err)
    r = run(["nslookup", "shop.test"])
    record(4, "INFO", "nslookup shop.test (it uses its own resolver)", " ".join((r.stdout + r.stderr).split())[-160:])
    for host in ("shop.test", "acme.shop.test"):
        code, http, _, body, err = curl(f"https://{host}/")
        record(4, "PASS" if http == "200" else "FAIL", f"curl.exe https://{host}/ with no --resolve", body[:60] or err[:120])
    for which in ("chrome", "edge", "firefox"):
        ok, out = browser(which, "https://acme.shop.test/", "shop ")
        record(4, "PASS" if ok else "FAIL", f"{which} opens https://acme.shop.test/ (NRPT, the machine's Root store)", out)
    ok, out = browser("firefox", "https://shop.test/", "shop ", "--pref", "network.trr.mode=3", "--pref", "network.trr.uri=https://mozilla.cloudflare-dns.com/dns-query")
    record(4, "INFO", "firefox, DNS over HTTPS only (max protection)", ("opens it: " if ok else "fails: ") + out)
    ok, out = browser(
        "firefox", "https://shop.test/", "shop ",
        "--pref", "network.trr.mode=3",
        "--pref", "network.trr.uri=https://mozilla.cloudflare-dns.com/dns-query",
        "--pref", "network.trr.excluded-domains=localhost,local,test",
    )
    record(4, "INFO", "firefox, max protection with `test` in network.trr.excluded-domains", ("opens it: " if ok else "fails: ") + out)


def negative_cache():
    stop("dns")
    ps("Clear-DnsClientCache")
    ip, err = resolve("later.test")
    record(4, "INFO", "with Devid's DNS down, later.test fails", ip or err)
    r = ps("Get-DnsClientCache -Entry 'later.test' -ErrorAction SilentlyContinue | ForEach-Object { \"status $($_.Status) ttl $($_.TimeToLive)\" }")
    record(4, "INFO", "what the DNS client cached for it", r.stdout.strip() or "nothing")
    dns_start()
    start = time.monotonic()
    while time.monotonic() - start < 120:
        ip, err = resolve("later.test")
        if ip == "127.0.0.1":
            break
        time.sleep(1)
    waited = time.monotonic() - start
    record(4, "INFO", "with Devid's DNS back, seconds until later.test resolves", f"{waited:.0f} s" + ("" if ip == "127.0.0.1" else " (never, within 120 s)"))


def ipv6_rule():
    ok = dns_start("::1")
    ps("Get-DnsClientNrptRule | Remove-DnsClientNrptRule -Force; Add-DnsClientNrptRule -Namespace '.test' -NameServers '::1'; Clear-DnsClientCache")
    ip, err = resolve("six.test")
    record(5, "PASS" if ok and ip == "127.0.0.1" else "FAIL", "an NRPT rule to ::1, with Devid's DNS on [::1]:53", ip or err)
    ps("Get-DnsClientNrptRule | Remove-DnsClientNrptRule -Force; Add-DnsClientNrptRule -Namespace '.test' -NameServers '127.0.0.1'; Clear-DnsClientCache")
    dns_start()


# Q6: the name constraint and the clients.
def constraint_checks(php):
    r = run(["certutil", "-verify", str(CERTS / "rogue.crt")])
    text = " ".join(r.stdout.split())
    found = re.search(r"(CERT_TRUST_[A-Z_]*NAME_CONSTRAINT[A-Z_]*|0x800b0114|[Nn]ame [Cc]onstraint[^.]*)", text)
    record(6, "PASS" if found else "FAIL", "certutil -verify: CryptoAPI flags a leaf outside `.test`", found.group(0) if found else text[-200:])
    r = run(["certutil", "-verify", str(CERTS / "shop.crt")])
    text = " ".join(r.stdout.split())
    record(6, "INFO", "certutil -verify on the shop.test leaf", text[-200:])
    code, http, _, body, err = curl(f"https://{ROGUE}/", [ROGUE])
    cert_error = code in (35, 60) and any(m in err for m in ("CERT", "certificate", "SEC_E", "trust"))
    record(6, "PASS" if cert_error else "FAIL", f"curl.exe refuses https://{ROGUE}/ from the same CA, with a certificate error", f"curl {code}: {err[:160]}" if http != "200" else body[:60])
    for which in ("chrome", "edge"):
        ok, out = browser(which, f"https://{ROGUE}/", "w1-rogue-body", "--map", ROGUE)
        cert_error = "ERR_CERT" in out or "Privacy error" in out
        record(6, "PASS" if not ok and cert_error else "FAIL", f"{which} refuses https://{ROGUE}/ with a certificate error", out)
    hosts = r"C:\Windows\System32\drivers\etc\hosts"
    original = open(hosts, encoding="utf-8", errors="replace").read()
    try:
        with open(hosts, "a", encoding="utf-8") as f:
            f.write(f"\n127.0.0.1 {ROGUE}\n")
        ps("Clear-DnsClientCache")
        ok, out = browser("firefox", f"https://{ROGUE}/", "w1-rogue-body")
        cert_error = any(m in out for m in ("Insecure", "SEC_ERROR", "nssFailure", "MOZILLA_PKIX"))
        record(6, "PASS" if not ok and cert_error else "FAIL", f"firefox refuses https://{ROGUE}/ with a certificate error", out)
    finally:
        with open(hosts, "w", encoding="utf-8") as f:
            f.write(original)
    ext = (php / "ext").as_posix()
    code = (
        "$c = curl_init('https://shop.test/'); curl_setopt($c, CURLOPT_RETURNTRANSFER, true); "
        "curl_setopt($c, CURLOPT_RESOLVE, ['shop.test:443:127.0.0.1']); %s"
        "$r = curl_exec($c); echo $r === false ? 'error: ' . curl_error($c) : 'ok: ' . substr($r, 0, 30);"
    )
    base = [str(php / "php.exe"), "-n", "-d", f"extension_dir={ext}", "-d", "extension=curl", "-d", "extension=openssl", "-r"]
    r = run(base + [code % ""])
    record(6, "INFO", "PHP's curl with no CA setting", (r.stdout + r.stderr).strip()[:200])
    r = run(base + [code % "curl_setopt($c, CURLOPT_SSL_OPTIONS, CURLSSLOPT_NATIVE_CA); "])
    out = (r.stdout + r.stderr).strip()
    record(6, "PASS" if out.startswith("ok") else "FAIL", "PHP's curl with CURLSSLOPT_NATIVE_CA (the Windows store)", out[:200])
    r = run(base + [code % f"curl_setopt($c, CURLOPT_CAINFO, '{(CERTS / 'ca.crt').as_posix()}'); "])
    out = (r.stdout + r.stderr).strip()
    record(6, "PASS" if out.startswith("ok") else "FAIL", "PHP's curl with the CA file (curl.cainfo, as on macOS and Linux)", out[:200])
    try:
        r = run(["certutil", "-user", "-addstore", "Root", str(CERTS / "other-ca.crt")], timeout=25)
        record(6, "INFO", "certutil -user -addstore Root (the user's store)", f"exit {r.returncode}: " + " ".join((r.stdout + r.stderr).split())[-160:])
    except subprocess.TimeoutExpired:
        record(6, "INFO", "certutil -user -addstore Root (the user's store)", "no answer in 25 s: it waits for a confirmation dialog")


# Q3, Caddy.
def caddy_checks(nginx):
    run(nginx_cmd(nginx, state["nginx_conf"], "-s", "quit"), cwd=nginx)
    try:
        procs["nginx"].wait(15)
    except subprocess.TimeoutExpired:
        stop("nginx")
    procs.pop("nginx", None)
    release = json.loads(get("https://api.github.com/repos/caddyserver/caddy/releases/latest"))
    asset = next(a for a in release["assets"] if a["name"].endswith("_windows_amd64.zip"))
    zp = download(asset["browser_download_url"], DL / asset["name"])
    caddy_dir = unzip(zp, ROOT / "caddy")
    record(3, "INFO", "Caddy for Windows", f"{release['tag_name']}, {asset['name']}")
    caddyfile = ROOT / "Caddyfile"
    crt, key = (CERTS / "shop.crt").as_posix(), (CERTS / "shop.key").as_posix()
    caddyfile.write_text(
        "{\n\tadmin off\n\tauto_https off\n}\n"
        "https://shop.test:443, https://*.shop.test:443 {\n"
        f"\tbind 127.0.0.1\n\ttls {crt} {key}\n\troot * {(WWW / 'shop').as_posix()}\n\tphp_fastcgi 127.0.0.1:9201\n\tfile_server\n}}\n"
        "https://pool.test:443 {\n"
        f"\tbind 127.0.0.1\n\ttls {crt} {key}\n\troot * {(WWW / 'shop').as_posix()}\n\tphp_fastcgi 127.0.0.1:9101\n\tfile_server\n}}\n"
        "https://children.test:443 {\n"
        f"\tbind 127.0.0.1\n\ttls {crt} {key}\n\troot * {(WWW / 'shop').as_posix()}\n\tphp_fastcgi 127.0.0.1:9201\n\tfile_server\n}}\n",
        encoding="utf-8",
    )
    exe = caddy_dir / "caddy.exe"
    r = run([str(exe), "validate", "--config", str(caddyfile), "--adapter", "caddyfile"])
    record(3, "PASS" if r.returncode == 0 else "FAIL", "caddy validate on a Devid-style Caddyfile", " ".join((r.stdout + r.stderr).split())[-160:])
    background([exe, "run", "--config", caddyfile, "--adapter", "caddyfile"], "caddy")
    ok = wait_port(443, timeout=20)
    record(3, "PASS" if ok else "FAIL", "Caddy listens on 127.0.0.1:443", "" if ok else (LOGS / "caddy.out").read_text()[-300:])
    for host in ("shop.test", "acme.shop.test", "pool.test"):
        code, http, secs, body, err = curl(f"https://{host}/", [host])
        record(3, "PASS" if http == "200" else "FAIL", f"Caddy serves https://{host}/ through php-cgi", f"{body[:60]} {err[:100]}")
    pids = [procs["caddy"].pid]
    record(13, "INFO", "Caddy idle memory", "%s MB working set, %s MB private" % rss_mb(pids))
    stop("caddy")


# Q5: ports for a process without admin rights.
def bind_as_user(name, *ports):
    out = OUT / f"bind-{name}.json"
    out.unlink(missing_ok=True)
    cmd = f'"{PY}" "{HERE / "bindtest.py"}" "{out}" ' + " ".join(str(p) for p in ports)
    process, _ = winjob.spawn_restricted(cmd, output=LOGS / f"bind-{name}.log")
    ended = winjob.wait(process, 30)
    try:
        return json.loads(out.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        code = f"{winjob.exit_code(process):#x}" if ended else "still running"
        return {"exit": code, "log": (LOGS / f"bind-{name}.log").read_text(errors="replace")[-300:]}


def bind_as_admin(*ports):
    out = OUT / "bind-admin.json"
    run([PY, str(HERE / "bindtest.py"), str(out), *[str(p) for p in ports]])
    return json.loads(out.read_text(encoding="utf-8"))


def port_checks():
    stop("dns")
    result = bind_as_user("free")
    ok = result.get("admin") is False and all(result.get(k) == "ok" for k in ("tcp/443", "tcp/53", "udp/53"))
    record(5, "PASS" if ok else "FAIL", "without admin rights, a process listens on 127.0.0.1:443 and :53 (TCP and UDP)", json.dumps(result))
    record(5, "INFO", "the same ports for an administrator", json.dumps(bind_as_admin()))


def port80():
    r = run(["netsh", "http", "show", "servicestate", "view=requestq"])
    urls = sorted(set(re.findall(r"(https?://\S+)", r.stdout)))
    record(5, "INFO", "HTTP.sys URLs before IIS (the System process, PID 4, holds :80)", ", ".join(urls[:8]) or "none")
    r = run(["netsh", "int", "ipv4", "delete", "excludedportrange", "protocol=tcp", "startport=80", "numberofports=1"])
    record(5, "INFO", "netsh int ipv4 delete excludedportrange for port 80", " ".join((r.stdout + r.stderr).split())[:160] or "done")
    record(5, "INFO", "without admin rights, 127.0.0.1:80 after that", json.dumps(bind_as_user("no-exclusion", 80)))


def conhost_check(cgi):
    for label, flags in (("CREATE_NO_WINDOW", subprocess.CREATE_NO_WINDOW), ("DETACHED_PROCESS", subprocess.DETACHED_PROCESS)):
        p = subprocess.Popen([str(cgi), "-n", "-b", "127.0.0.1:9401"], creationflags=flags, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        serving = wait_port(9401, timeout=10)
        try:
            hosts = [c.pid for c in psutil.Process(p.pid).children() if c.name().lower() == "conhost.exe"]
        except psutil.Error:
            hosts = []
        ws, _ = rss_mb(hosts)
        record(13, "INFO", f"php-cgi started with {label}", f"{'serves' if serving else 'does not serve'}; conhost.exe children: {len(hosts)} ({ws} MB)")
        p.kill()
        p.wait(10)


def iis_checks():
    r = ps("Install-WindowsFeature Web-Server -ErrorAction Stop | Out-Null; (Get-Service W3SVC).Status", timeout=900)
    record(5, "INFO", "IIS installed (Install-WindowsFeature Web-Server)", (r.stdout + r.stderr).strip()[-120:])
    r = run(["netstat", "-ano", "-p", "TCP"])
    holders = [" ".join(l.split()) for l in r.stdout.splitlines() if re.search(r":80\s+\S+\s+LISTENING", l)]
    record(5, "INFO", "what holds port 80 with IIS running", "; ".join(holders) or "nothing")
    result = bind_as_user("iis", 80)
    record(5, "INFO", "without admin rights, 127.0.0.1:80 with IIS running", json.dumps(result))
    r = run(["netsh", "http", "show", "servicestate", "view=requestq"])
    urls = sorted(set(re.findall(r"(https?://\S+:\d+/\S*)", r.stdout)))
    record(5, "INFO", "netsh http show servicestate: the URLs HTTP.sys serves", ", ".join(urls[:6]) or " ".join(r.stdout.split())[:160])
    ps("Stop-Service W3SVC, WAS -Force -ErrorAction SilentlyContinue")
    result = bind_as_user("iis-stopped", 80)
    record(5, "INFO", "127.0.0.1:80 after Stop-Service W3SVC, WAS", json.dumps(result))


# Q8: the named pipe.
def pipe_checks():
    import win32net
    import win32netcon

    env = {**os.environ, "W1_PW": secrets.token_urlsafe(18) + "Aa1!"}
    win32net.NetUserAdd(
        None,
        1,
        {
            "name": "w1user",
            "password": env["W1_PW"],
            "priv": win32netcon.USER_PRIV_USER,
            "home_dir": None,
            "comment": "Devid W1 spike",
            "flags": win32netcon.UF_SCRIPT | win32netcon.UF_DONT_EXPIRE_PASSWD,
            "script_path": None,
        },
    )
    record(8, "INFO", "a second local user, w1user, in Users (NetUserAdd)", "created")
    r = run([PY, str(HERE / "pipe_test.py"), "w1user", str(OUT / "pipes.json")], env=env, timeout=90)
    try:
        res = json.loads((OUT / "pipes.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        record(8, "FAIL", "pipe_test.py", (r.stdout + r.stderr)[-300:])
        return
    record(8, "PASS" if '"ok": true' in res.get("own_user", "") else "FAIL", "the user sends a JSON line over a pipe whose access list names only them", res.get("own_user", ""))
    record(8, "PASS" if res.get("other_user_dacl", "").startswith("error 5") else "FAIL", "another user cannot open that pipe", res.get("other_user_dacl", ""))
    record(8, "INFO", "another user, a pipe with the default access list, read only", res.get("other_user_default_read", ""))
    record(8, "INFO", "another user, a pipe with the default access list, read and write", res.get("other_user_default_write", ""))
    record(8, "PASS" if res.get("first_instance", "").startswith("error 5") else "FAIL", "a second FILE_FLAG_FIRST_PIPE_INSTANCE pipe of a taken name fails", res.get("first_instance", ""))


# Q9: children end with the daemon.
def job_checks(nginx, cgi):
    out = OUT / "jobpids.json"
    out.unlink(missing_ok=True)
    daemon = subprocess.Popen([PY, str(HERE / "job_daemon.py"), str(nginx), str(cgi), str(out)], creationflags=NO_WINDOW)
    for _ in range(40):
        if out.exists():
            break
        time.sleep(0.5)
    data = json.loads(out.read_text(encoding="utf-8"))
    names = []
    for pid in data["children"]:
        try:
            names.append(psutil.Process(pid).name())
        except psutil.Error:
            names.append("?")
    record(9, "INFO", "the stand-in daemon's children, all in its kill-on-close job", f"{len(data['children'])}: {', '.join(sorted(names))}; job lists {len(data['in_job'])} processes")
    run(["taskkill", "/F", "/PID", str(data["daemon"])])
    daemon.wait(10)
    time.sleep(3)
    left = [pid for pid in data["children"] if psutil.pid_exists(pid)]
    record(9, "PASS" if not left else "FAIL", "taskkill /F of the daemon ends every child and grandchild", f"{len(left)} left")


# Q10: on-demand's open-connection check.
def tcp_table_check():
    job = winjob.kill_on_close_job()
    server = subprocess.Popen(
        [PY, "-c", "import socket,time; s=socket.socket(); s.bind(('127.0.0.1',0)); s.listen(); "
         "print(s.getsockname()[1], flush=True); c,_=s.accept(); time.sleep(30)"],
        stdout=subprocess.PIPE, text=True, creationflags=NO_WINDOW,
    )
    winjob.add(job, server.pid)
    port = int(server.stdout.readline())

    def established():
        pids = winjob.job_pids(job)
        return any(
            c.status == psutil.CONN_ESTABLISHED and c.laddr and c.laddr.port == port and c.pid in pids
            for c in psutil.net_connections(kind="tcp")
        )

    listening = established()
    client = socket.create_connection(("127.0.0.1", port))
    time.sleep(0.5)
    open_ = established()
    client.close()
    time.sleep(0.5)
    closed = established()
    start = time.perf_counter()
    for _ in range(10):
        psutil.net_connections(kind="tcp")
    cost = (time.perf_counter() - start) / 10 * 1000
    ok = (listening, open_, closed) == (False, True, False)
    record(10, "PASS" if ok else "FAIL", "the TCP table with owning processes sees a job's open connection, and only while open", f"listening {listening}, open {open_}, closed {closed}; one read {cost:.1f} ms")
    server.kill()


# Q11: the Mark of the Web.
def motw_checks():
    folder = ROOT / "motw"
    folder.mkdir(exist_ok=True)
    url = "https://nginx.org/favicon.ico"
    ways = {
        "Windows PowerShell 5.1, Invoke-WebRequest -UseBasicParsing": ["powershell", "-NoProfile", "-NonInteractive", "-Command", f"Invoke-WebRequest -UseBasicParsing -Uri {url} -OutFile {folder / 'ps51.bin'}"],
        "PowerShell 7, Invoke-WebRequest": ["pwsh", "-NoProfile", "-NonInteractive", "-Command", f"Invoke-WebRequest -Uri {url} -OutFile {folder / 'ps7.bin'}"],
        "curl.exe": ["curl.exe", "-fsSL", "-o", str(folder / "curl.bin"), url],
    }
    files = {"Windows PowerShell 5.1, Invoke-WebRequest -UseBasicParsing": "ps51.bin", "PowerShell 7, Invoke-WebRequest": "ps7.bin", "curl.exe": "curl.bin"}
    for way, cmd in ways.items():
        r = run(cmd, timeout=60)
        path = folder / files[way]
        if not path.exists():
            record(11, "FAIL", f"{way} downloads a file", (r.stdout + r.stderr)[-160:])
            continue
        marked = os.path.exists(str(path) + ":Zone.Identifier")
        record(11, "PASS" if not marked else "FAIL", f"{way}: no Mark of the Web on the download", "Zone.Identifier present" if marked else "")
    try:
        r = run(["powershell", "-NoProfile", "-NonInteractive", "-Command", f"Invoke-WebRequest -Uri {url} -OutFile {folder / 'ps51-plain.bin'}"], timeout=40)
        record(11, "INFO", "Windows PowerShell 5.1, Invoke-WebRequest without -UseBasicParsing", f"exit {r.returncode} " + " ".join((r.stdout + r.stderr).split())[:160])
    except subprocess.TimeoutExpired:
        record(11, "INFO", "Windows PowerShell 5.1, Invoke-WebRequest without -UseBasicParsing", "no answer in 40 s (a prompt?)")


def main():
    for d in (DL, WWW, CERTS, LOGS, OUT):
        d.mkdir(parents=True, exist_ok=True)
    guard(0, "runner facts", runner)
    php84 = guard(1, "PHP 8.4", install_php, "8.4")
    php86 = guard(1, "PHP 8.6", install_php, "8.6")
    if php84:
        guard(1, "PHP 8.4 extensions", extensions, "8.4", php84)
    if php86:
        guard(1, "PHP 8.6 extensions", extensions, "8.6", php86)
    guard(6, "certificates", certificates)
    guard(6, "trust the CA", trust_ca)
    web_root()
    if not php84:
        write_table("web")
        return
    cgi = php84 / "php-cgi.exe"
    guard(2, "PHP backends", backends, cgi)
    nginx = guard(3, "nginx download", nginx_download)
    if nginx and guard(3, "nginx start", start_nginx, nginx):
        guard(3, "serving", serve_checks)
        guard(2, "on demand (a)", on_demand, "on demand, socket handed over (a)", "pool.test", "pool")
        guard(2, "fixed pool (b)", fixed_pool)
        guard(2, "on demand (c)", on_demand, "on demand, relay (c)", "relay.test", "relay")
        guard(3, "reload", reload_check, nginx)
        guard(4, "DNS", dns_checks)
        guard(4, "negative cache", negative_cache)
        guard(5, "NRPT to ::1", ipv6_rule)
        guard(6, "name constraint", constraint_checks, php84)
        guard(3, "Caddy", caddy_checks, nginx)
    guard(5, "ports", port_checks)
    guard(5, "port 80", port80)
    guard(13, "conhost", conhost_check, cgi)
    guard(8, "named pipe", pipe_checks)
    if nginx:
        guard(9, "job objects", job_checks, nginx, cgi)
    guard(10, "TCP table", tcp_table_check)
    guard(11, "Mark of the Web", motw_checks)
    guard(5, "IIS on port 80", iis_checks)
    for name in list(procs):
        stop(name)
    dump("procs.json", {"done": True})
    write_table("web")


if __name__ == "__main__":
    main()
