#!/usr/bin/env python3
r"""Phase 21 N1 on Windows: what shims.sh, managers.sh, ghost-install.sh and ghost-site.sh check on
macOS and Linux.

  python windows.py <fetch.py's folder> <work folder> shims|managers|ghost|site [devid.exe]

Needs rustc for the shims, and psutil and pywin32 for Ghost. Everything lives in the work folder, with
a profile of its own (USERPROFILE, APPDATA, LOCALAPPDATA). `managers` also installs nvm for Windows,
with its own installer: run it only on a throwaway computer."""
import base64, json, os, pathlib, re, secrets, shutil, socket, subprocess, sys, time, urllib.request, winreg, zipfile

RT, WORK, WHAT = pathlib.Path(sys.argv[1]).resolve(), pathlib.Path(sys.argv[2]).resolve(), sys.argv[3]
HERE = pathlib.Path(__file__).resolve().parent
HOME = WORK / "home"
BIN = HOME / ".devid" / "bin"
NAMES = ("node", "npm", "npx", "corepack", "yarn", "pnpm", "bun")
ROOT = os.environ["SystemRoot"]
BASE = rf"{ROOT}\System32;{ROOT};{ROOT}\System32\Wbem;{ROOT}\System32\WindowsPowerShell\v1.0"
ENV = {k: v for k, v in os.environ.items() if not re.match(r"(?i)(npm_|node|nvm|volta|fnm|corepack|ci$|github_|path$)", k)}
ENV |= {
    "USERPROFILE": str(HOME), "HOME": str(HOME), "APPDATA": str(HOME / "AppData/Roaming"), "LOCALAPPDATA": str(HOME / "AppData/Local"),
    "N1_RT": str(RT), "npm_config_update_notifier": "false", "npm_config_fund": "false", "npm_config_audit": "false",
}


def cmd(line, path=None, cwd=None, timeout=300, **more):
    """A line as npm and Devid run one: cmd.exe /d /s /c "line". Returns (exit code, output)."""
    env = {**ENV, "PATH": path or f"{BIN};{BASE}", **more}
    p = subprocess.run(f'{ROOT}\\System32\\cmd.exe /d /s /c "{line}"', cwd=cwd or WORK, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace", timeout=timeout)
    return p.returncode, p.stdout.strip()


def last(line, **kw):
    return (cmd(line, **kw)[1].splitlines() or [""])[-1].strip()


def ok(what, got, want):
    print(f"ok    {what}: {got}" if got == want else f"DIFF  {what}: got '{got}', wanted '{want}'", flush=True)


def major(line, **kw):
    return re.sub(r"^v?(\d+).*", r"\1", last(line, **kw))


def folder(name, **files):
    d = WORK / "p" / name
    d.mkdir(parents=True, exist_ok=True)
    for f, text in files.items():
        (d / f.replace("__", ".").removeprefix("dot")).write_text(text)
    return d


def make_shims():
    for d in (BIN, pathlib.Path(ENV["APPDATA"]), pathlib.Path(ENV["LOCALAPPDATA"])):
        d.mkdir(parents=True, exist_ok=True)
    if not (BIN / "node.exe").exists():
        subprocess.run(["rustc", "-O", str(HERE / "shim.rs"), "-o", str(WORK / "shim.exe")], check=True)
        for n in NAMES:
            os.link(WORK / "shim.exe", BIN / f"{n}.exe")


def twins(on):
    """The .cmd files that Node's own installer has next to npm: many tools call `npm.cmd` by name."""
    for n in NAMES[1:6]:
        f = BIN / f"{n}.cmd"
        f.write_text(f'@"%~dp0{n}.exe" %*\r\n') if on else f.unlink(missing_ok=True)


def shims():
    d = folder("nvmrc", dot__nvmrc="v24.11.0")
    (d / "sub").mkdir(exist_ok=True)
    ok(".nvmrc above the folder", major("node -v", cwd=d / "sub"), "24")
    ok(".node-version", major("node -v", cwd=folder("nodever", **{"dot__node-version": "22"})), "22")
    ok("engines.node", major("node -v", cwd=folder("engines", package__json='{"engines":{"node":">=24 <25"}}')), "24")
    ok("the default", major("node -v", cwd=folder("none")), "26")

    s = folder("scripts", dot__nvmrc="24",
        package__json=json.dumps({"name": "s", "version": "1.0.0", "scripts": {"v": "node -p process.version", "deep": "npm run -s v", "bin": "semver 1.2.3"}, "dependencies": {"semver": "7"}}),
        t__js="""const { spawnSync, fork, execSync } = require('child_process'); const { Worker, isMainThread, parentPort } = require('worker_threads');
if (process.argv[2] === 'child') { process.send(process.version); process.exit() }
if (!isMainThread) { parentPort.postMessage(process.version) } else {
  const said = (r) => r.error ? r.error.code : r.stdout.toString().trim() || r.stderr.toString().trim().split('\\n')[0];
  const out = { exec: process.execPath.includes('node-24'), spawn: said(spawnSync('node', ['-v'])), npm: said(spawnSync('npm', ['-v'])), 'npm in a shell': execSync('npm -v').toString().trim(), 'npm.cmd in a shell': said(spawnSync('npm.cmd', ['-v'], { shell: true })) };
  fork(__filename, ['child']).on('message', (m) => { out.fork = m; new Worker(__filename).on('message', (w) => { out.worker = w; console.log(JSON.stringify(out)) }) })
}
""")
    ok("npm install", cmd("npm install --silent", cwd=s)[0], 0)
    ok("npm run", major("npm run -s v", cwd=s), "24")
    ok("npm run in npm run", major("npm run -s deep", cwd=s), "24")
    ok("a script's own program", last("npm run -s bin", cwd=s), "1.2.3")
    ok("npx", last("npx --no semver 2.0.0", cwd=s), "2.0.0")
    other = f"{BIN};{RT / 'node-22'};{BASE}"  # another Node behind Devid's folder, with its npm.cmd and npm.ps1
    npm22 = last(f'"{RT / "node-22" / "npm.cmd"}" -v', cwd=s)
    for on in (False, True):
        twins(on)
        print(f"      {'with' if on else 'without'} .cmd files beside the shims (Node 22's npm is {npm22}):")
        print(f"        processes: {last('node t.js', cwd=s)}")
        print(f"        npm.cmd -v: {last('npm.cmd -v', cwd=s)}; with Node 22 later on PATH: npm.cmd -v {last('npm.cmd -v', cwd=s, path=other)}, npm -v {last('npm -v', cwd=s, path=other)}, npm -v in PowerShell {last('powershell -NoProfile -ExecutionPolicy Bypass -Command npm -v', cwd=s, path=other)}", flush=True)

    n = folder("native", dot__nvmrc="26", package__json='{"name":"n","version":"1.0.0","gypfile":true,"scripts":{"install":"node-gyp rebuild"}}',
        binding__gyp='{"targets":[{"target_name":"n","sources":["n.c"]}]}',
        n__c="#include <node_api.h>\nNAPI_MODULE_INIT() { napi_value v; napi_create_int32(env, 42, &v); return v; }\n")
    code, out = cmd("npm install", cwd=n, path=f"{BIN};{BASE};{os.path.dirname(sys.executable)}")
    ok("npm install with node-gyp", code, 0)
    print("" if code == 0 else "\n".join("        " + l for l in out.splitlines()[-15:]))
    ok("the module it built", last("node -p require('./build/Release/n.node')", cwd=n), "42")
    ok("bun", last("bun -e console.log(6*7)", cwd=n), "42")

    rc, g = RT / "node-26/node_modules/npm/npmrc", HOME / ".devid/node/global/26"
    print(f"      Node's own npmrc: {rc.read_text().strip() if rc.exists() else 'none'}")
    g.mkdir(parents=True, exist_ok=True)
    rc.write_text(f"prefix={g.as_posix()}\n")
    none = folder("none")
    ok("npm's global folder", last("npm prefix -g", cwd=none).lower(), str(g).lower())
    ok("npm install -g", cmd("npm install -g --silent cowsay@1.6.0", cwd=none)[0], 0)
    ok("its command, by its path", (cmd(f'"{g}\\cowsay.cmd" hi', cwd=none)[1].splitlines() + ["", ""])[1].strip(), "< hi >")
    ok("~/.npmrc untouched", (HOME / ".npmrc").exists(), False)
    cmd("npm install -g --silent npm@latest", cwd=none)
    print(f"      after npm install -g npm: the runtime's npmrc {'kept' if rc.exists() else 'gone'}, npm in the global folder {last(f'{g}/npm.cmd -v'.replace('/', chr(92)), cwd=none)}, the shim's npm {last('npm -v', cwd=none)}")

    more = {"COREPACK_ENABLE_DOWNLOAD_PROMPT": "0", "COREPACK_HOME": str(HOME / ".devid/corepack-cache")}
    for series in ("22", "24", "26"):
        for y in ("none", "yarn@1.22.22", "yarn@4.19.0"):
            d = folder(f"yarn-{series}-{y}", dot__nvmrc=series, package__json=json.dumps({"name": "y"} if y == "none" else {"name": "y", "packageManager": y}))
            ok(f"yarn on Node {series}, packageManager {y}", last("yarn --version", cwd=d, **more), "1.22.22" if y == "none" else y[5:])


def registry_path(hive, key):
    with winreg.OpenKey(hive, key) as k:
        return os.path.expandvars(winreg.QueryValueEx(k, "Path")[0])


def new_terminal():
    """PATH as Windows builds it for a new process: the computer's, then the user's."""
    machine = registry_path(winreg.HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment")
    try:
        user = registry_path(winreg.HKEY_CURRENT_USER, "Environment")
    except OSError:
        user = ""
    return machine, user


def get(url, to):
    with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "curl/8"})) as r:
        to.write_bytes(r.read())
    return to


def powershell(script, path, **more):
    p = subprocess.run([rf"{ROOT}\System32\WindowsPowerShell\v1.0\powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script], env={**{k: v for k, v in ENV.items() if k.upper() != "PSMODULEPATH"}, "PATH": path, **more}, cwd=WORK, stdin=subprocess.DEVNULL, capture_output=True, text=True, errors="replace", timeout=300)
    return p.stdout.strip() or p.stderr.strip()


def managers():
    machine, user = new_terminal()
    has = [p for p in machine.split(";") if (pathlib.Path(p) / "node.exe").is_file()]
    print(f"The installer's Node: in the computer's PATH {has}, in the user's {[p for p in user.split(';') if p and (pathlib.Path(p) / 'node.exe').is_file()]}")
    print(f"  a new terminal with Devid's folder first in the user's PATH: node {last('node -v', path=f'{machine};{BIN};{user}')}, from {(cmd('where node', path=f'{machine};{BIN};{user}')[1].splitlines() or ['nowhere'])[0]}")

    fnm = WORK / "fnm"
    with zipfile.ZipFile(get("https://github.com/Schniz/fnm/releases/latest/download/fnm-windows.zip", WORK / "fnm.zip")) as z:
        z.extractall(fnm)
    p = f"{BASE};{BIN};{fnm}"
    for line in ("fnm install 24", "fnm install 22", "fnm default 22"):
        code, out = cmd(line, path=p)
        code and print(f"  {line}: exit {code}: {out[-300:]}")
    start = "fnm env --use-on-cd --shell powershell | Out-String | Invoke-Expression; "
    print(f"fnm, its line in PowerShell's profile, Devid's folder in the user's PATH: new terminal {powershell(start + 'node -v', p)}, after fnm use 24 {powershell(start + 'fnm use 24 | Out-Null; node -v', p)}; cmd.exe, which has no profile: {last('node -v', path=p)}")

    volta = WORK / "volta"
    with zipfile.ZipFile(get("https://github.com/volta-cli/volta/releases/download/v2.0.2/volta-2.0.2-windows.zip", WORK / "volta.zip")) as z:
        z.extractall(volta)
    vbin = pathlib.Path(ENV["LOCALAPPDATA"]) / "Volta" / "bin"
    code, out = cmd("volta install node@24 node@22", path=f"{BASE};{volta}")
    print(f"Volta: exit {code} {out[-200:] if code else ''}; its folder has {sorted(x.name for x in vbin.glob('*'))}; beside volta.exe {sorted(x.name for x in volta.rglob('*.exe'))}")
    for name, p in (("Volta's folders before Devid's", f"{BASE};{volta};{vbin};{BIN}"), ("after Devid's", f"{BASE};{BIN};{volta};{vbin}")):
        print(f"  {name}: new terminal {last('node -v', path=p)}, after volta install node@24 {last('volta install node@24 >nul 2>&1 & node -v', path=p)}")
        cmd("volta install node@22", path=p)

    setup = get("https://github.com/coreybutler/nvm-windows/releases/latest/download/nvm-2.1.0-x64-setup.exe", WORK / "nvm-setup.exe")
    try:
        code = subprocess.run([str(setup), "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"], timeout=150).returncode
    except subprocess.TimeoutExpired:
        code = "none after 150 s"
    m2, u2 = new_terminal()
    print(f"nvm for Windows: exit {code}; new in the computer's PATH {[x for x in m2.split(';') if x not in machine.split(';')]}, in the user's {[x for x in u2.split(';') if x not in user.split(';')]}")
    with_nvm = {}
    for hive, key in ((winreg.HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment"), (winreg.HKEY_CURRENT_USER, "Environment")):
        with winreg.OpenKey(hive, key) as k:
            for i in range(winreg.QueryInfoKey(k)[1]):
                n, v, _ = winreg.EnumValue(k, i)
                if n.upper().startswith("NVM"):
                    with_nvm[n] = os.path.expandvars(v)
    print(f"  its settings: {with_nvm}")
    extra = [x for x in (m2 + ";" + u2).split(";") if x and x not in (machine + ";" + user).split(";")]
    # A computer without the installer's Node: Windows' own folders, then nvm's, and Devid's on either side.
    for name, p in (("nvm's folders before Devid's", ";".join([BASE, *extra, str(BIN)])), ("after Devid's", ";".join([BASE, str(BIN), *extra]))):
        said = [cmd(line, path=p, timeout=240, **with_nvm)[1][-160:].replace("\n", " ") for line in ("nvm version", "nvm install 24", "nvm install 22", "nvm use 22")]
        a = last("node -v", path=p, **with_nvm)
        cmd("nvm use 24", path=p, **with_nvm)
        print(f"  {name}: {said}; new terminal {a}, after nvm use 24 {last('node -v', path=p, **with_nvm)}")

    print("Detection:")
    env = {**ENV, "PATH": ";".join([machine, str(vbin), *extra]), **with_nvm}
    print(subprocess.run([sys.executable, "-I", str(HERE / "detect.py")], env=env, capture_output=True, text=True).stdout)


def size(d):
    return sum(f.lstat().st_size for f in d.rglob("*") if f.is_file() and not f.is_symlink()) / 1e6


def run_without_privileges(line, cwd, env, log):
    """cmd.exe with this user's token less its privileges, as an ordinary user has: no symbolic links."""
    import win32api, win32con, win32event, win32process, win32security
    token = win32security.OpenProcessToken(win32api.GetCurrentProcess(), win32con.MAXIMUM_ALLOWED)
    less = win32security.CreateRestrictedToken(token, 1, [], [], [])  # DISABLE_MAX_PRIVILEGE
    process, _, _, _ = win32process.CreateProcessAsUser(less, None, f'{ROOT}\\System32\\cmd.exe /d /s /c "({line}) >"{log}" 2>&1 <nul"', None, None, False, win32con.CREATE_NO_WINDOW | win32con.CREATE_UNICODE_ENVIRONMENT if hasattr(win32con, "CREATE_UNICODE_ENVIRONMENT") else win32con.CREATE_NO_WINDOW, env, str(cwd), win32process.STARTUPINFO())
    win32event.WaitForSingleObject(process, 600_000)
    return win32process.GetExitCodeProcess(process)


def ghost():
    twins(True)
    try:
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock") as k:
            print(f"Developer Mode: {winreg.QueryValueEx(k, 'AllowDevelopmentWithoutDevLicense')[0]}")
    except OSError:
        print("Developer Mode: off")
    line = "npx --yes ghost-cli@latest install local --url https://ghost-n1.test --port 23680 --no-start --no-prompt --no-stack --mail SMTP --mailhost 127.0.0.1 --mailport 25999"
    # No Python on PATH, and node-gyp is told of one that does not exist.
    env = {**ENV, "PATH": f"{BIN};{BASE}", "N1_DEFAULT": "26", "npm_config_python": r"C:\no-python\python.exe"}
    for name in ("site", "site-user"):
        site, log = WORK / name, WORK / f"{name}.log"
        site.mkdir()
        free, t = shutil.disk_usage(WORK).free, time.time()
        if name == "site":
            code, out = cmd(line, cwd=site, timeout=900, N1_DEFAULT="26", npm_config_python=env["npm_config_python"])
            log.write_text(out, encoding="utf-8")
        else:
            run_without_privileges("whoami /priv & mklink /d link .", WORK, env, WORK / "priv.log")
            print("  without privileges: " + " / ".join(l.strip() for l in (WORK / "priv.log").read_text(errors="replace").splitlines() if "ink" in l or "Se" in l))
            code = run_without_privileges(line, site, env, log)
            out = log.read_text(errors="replace")
        print(f"ghost install local ({name}): exit {code} in {time.time() - t:.0f} s, {(free - shutil.disk_usage(WORK).free) / 1e6:.0f} MB of disk, npm's cache included")
        if code:
            print("\n".join("    " + l for l in out.splitlines()[-40:]))
            continue
        current = site / "current"
        kind = "a symbolic link" if current.is_symlink() else "a junction" if os.path.realpath(current).lower() != str(current).lower() else "a copy"
        print(f"  current is {kind}; node-gyp was {'called' if re.search('gyp (info|ERR|verb)', out) else 'not called'}; the longest path is {max(len(str(f)) for f in site.rglob('*'))} characters", flush=True)


def site():
    devid_src = pathlib.Path(sys.argv[4]).resolve()
    node, ghost_dir = RT / "node-26/node.exe", WORK / "site"
    T = WORK / "devid"
    home = T / "home"
    (home / "bin").mkdir(parents=True)
    devid = home / "bin/devid.exe"
    shutil.copy(devid_src, devid)
    https, port = 18443, 23680
    (home / "config.toml").write_text(f'http_port = 18088\nhttps_port = {https}\ndns_port = 15353\nupdate_check_minutes = 0\n\n[databases.mysql]\nseries = "8.4"\nport = 13306\n')
    env = {**os.environ, "DEVID_HOME": str(home)}
    config = ghost_dir / "config.development.json"
    before = config.read_text()

    def d(*args, quiet=True):
        p = subprocess.run([str(devid), *args], env=env, capture_output=True, text=True, errors="replace", timeout=600)
        if p.returncode:
            print(f"FAIL: devid {' '.join(args)}: {(p.stdout + p.stderr).strip()[-400:]}", flush=True)
        return p.stdout

    url = f"https://ghost-n1.test:{https}"

    def curl(*args):
        return subprocess.run([rf"{ROOT}\System32\curl.exe", "-sk", "--max-time", "75", "--resolve", f"ghost-n1.test:{https}:127.0.0.1", *map(str, args)], capture_output=True, text=True, errors="replace").stdout.strip()

    def merge(**more):
        config.write_text(json.dumps(json.loads(config.read_text()) | more, indent=2))

    def running():
        with socket.socket() as s:
            return "stopped" if s.connect_ex(("127.0.0.1", port)) else "running"

    def visits():
        t, codes = time.time(), []
        while len(codes) < 80 and codes[-1:] != ["200"]:
            codes and time.sleep(0.3)
            codes.append(curl("-o", T / "page", "-w", "%{http_code}", url + "/"))
        page = (T / "page").read_text(errors="replace")
        print(f"  first visit: {' '.join(codes)}, the page after {time.time() - t:.1f} s; links to {sorted(set(re.findall(r'https?://ghost-n1.test[:0-9]*', page)))}")
        print(f"  /ghost/ {curl('-o', T / 'x', '-w', '%{http_code} after %{num_redirects} redirects', '-L', '--max-redirs', 5, url + '/ghost/')}")
        password = secrets.token_hex(12)  # for the throwaway Ghost's account; printed nowhere
        (T / "setup.json").write_text(json.dumps({"setup": [{"name": "Test", "email": "test@example.com", "password": password, "blogTitle": "N1"}]}))
        (T / "login.json").write_text(json.dumps({"username": "test@example.com", "password": password}))
        api, h = url + "/ghost/api/admin", ("-H", "Origin: " + url, "-H", "Accept-Version: v6.0", "-H", "Content-Type: application/json", "-o", T / "x", "-w", "%{http_code}")
        (T / "jar").unlink(missing_ok=True)
        account, login = curl(*h, "-d", f"@{T / 'setup.json'}", api + "/authentication/setup/"), curl(*h, "-c", T / "jar", "-d", f"@{T / 'login.json'}", api + "/session/")
        (T / "dot.png").write_bytes(base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="))
        image = re.search(r'https?:[^"]+png', curl("-b", T / "jar", "-H", "Origin: " + url, "-F", f"file=@{T / 'dot.png'};type=image/png", "-F", "purpose=image", api + "/images/upload/"))
        print(f"  account {account}, login {login}, image {image[0] if image else 'FAILED'}, served {curl('-o', T / 'x', '-w', '%{http_code}', image[0]) if image else '-'}", flush=True)

    daemon = subprocess.Popen([str(devid), "daemon", "run"], env=env, stdout=open(T / "daemon.log", "w"), stderr=subprocess.STDOUT, creationflags=subprocess.CREATE_NEW_PROCESS_GROUP)
    try:
        for _ in range(100):
            if subprocess.run([str(devid), "status"], env=env, capture_output=True).returncode == 0:
                break
            time.sleep(0.2)
        for s in ("nginx", "caddy"):
            d("server", "install", s)
        d("link", "ghost-n1", "--path", str(ghost_dir))
        d("app", "set", "ghost-n1", "--preset", "node", "--upstream", str(port), "--pass-host", "on")
        d("cmd", "add", "ghost-n1", "ghost", "--", f'"{node}" current\\index.js')
        d("cmd", "on-demand", "ghost-n1", "ghost", "--idle", "1")
        db = ghost_dir / "content/data/ghost-n1.db"
        for s in ("nginx", "caddy"):
            d("cmd", "stop", "ghost-n1", "ghost")
            d("server", "use", s)
            for f in db.parent.glob("ghost-n1.db*"):
                f.unlink()
            merge(url=url, database={"client": "sqlite3", "connection": {"filename": str(db)}})
            print(f"{s}, SQLite:", flush=True)
            time.sleep(1)
            visits()
        d("cmd", "stop", "ghost-n1", "ghost")
        d("db", "start", "mysql", "8.4")
        d("db", "user", "add", "mysql", "ghostn1")
        v = {k: x.strip('"') for k, _, x in (l.partition("=") for l in d("db", "env", "mysql", "ghostn1").splitlines())}
        merge(database={"client": "mysql", "connection": {"host": "127.0.0.1", "port": int(v["DB_PORT"]), "user": v["DB_USERNAME"], "password": v["DB_PASSWORD"], "database": v["DB_DATABASE"]}})
        print("caddy, MySQL 8.4:", flush=True)
        visits()
        import psutil
        lines = [" ".join(p.info["cmdline"] or []) for p in psutil.process_iter(["cmdline"])]
        print(f"  processes that show its password: {sum(v['DB_PASSWORD'] in l for l in lines)}")
        print(f"  before the idle spell: {running()}", flush=True)
        time.sleep(80)
        print(f"  after 80 s without a visit: {running()}")
        t, codes = time.time(), []
        while len(codes) < 80 and codes[-1:] != ["200"]:
            codes and time.sleep(0.3)
            codes.append(curl("-L", "-o", T / "x", "-w", "%{http_code}", url + "/"))
        print(f"  visited again: {' '.join(codes)}, {running()}")
    finally:
        d("daemon", "stop")
        try:
            daemon.wait(60)
        except subprocess.TimeoutExpired:
            daemon.kill()
        config.write_text(before)
        print("daemon's log: " + " | ".join((T / "daemon.log").read_text(errors="replace").splitlines()[-5:]))


sys.stdout.reconfigure(encoding="utf-8", errors="replace")
WORK.mkdir(parents=True, exist_ok=True)
make_shims()
{"shims": shims, "managers": managers, "ghost": ghost, "site": site}[WHAT]()
