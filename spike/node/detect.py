#!/usr/bin/env python3
"""Phase 21 N1, question 4: which Node, npm, pnpm, Yarn, Bun and Corepack are already there, whose
they are and their version, without running anything that could download.

  python3 -I detect.py

Looks at the login shell's PATH (the PATH itself on Windows) and in the version folders of nvm, fnm
and Volta. The only program it runs is a real Node, for its version, when no file says it. Volta's
shims and Corepack's launchers are recognized by their files."""
import json, os, pathlib, re, subprocess, sys, time

WINDOWS, MAC = sys.platform == "win32", sys.platform == "darwin"
HOME = pathlib.Path.home()
NAMES = ("node", "npm", "pnpm", "yarn", "bun", "corepack")
VERSION = re.compile(r"v?(\d+\.\d+\.\d+)")


def env(name, *rest):
    return pathlib.Path(os.environ[name], *rest) if os.environ.get(name) else None


def login_path(flags):
    if WINDOWS:
        return os.environ["PATH"].split(";")
    # A new terminal's start: the shell gets nothing of this process's PATH.
    clean = {**{k: os.environ[k] for k in ("HOME", "USER", "LANG") if k in os.environ}, "PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "TERM": "dumb"}
    out = subprocess.run([os.environ.get("SHELL", "/bin/sh"), flags, "echo; printenv PATH"], stdin=subprocess.DEVNULL, capture_output=True, text=True, env=clean).stdout
    return (out.strip().splitlines() or [""])[-1].split(":")


def version_folders():
    sub = "" if WINDOWS else "bin"
    for home in {env("NVM_HOME") if WINDOWS else env("NVM_DIR") or HOME / ".nvm"} - {None}:
        yield from (d / sub for d in home.glob("v*" if WINDOWS else "versions/node/v*"))
        yield from (f.parent for f in home.glob("installs/**/node.exe"))  # nvm for Windows 2
    for home in {env("FNM_DIR"), HOME / ".local/share/fnm", HOME / "Library/Application Support/fnm", env("APPDATA", "fnm"), env("LOCALAPPDATA", "fnm")} - {None}:
        yield from (d / "installation" / sub for d in home.glob("node-versions/v*"))
    for home in {env("VOLTA_HOME") or (env("LOCALAPPDATA", "Volta") if WINDOWS else HOME / ".volta")} - {None}:
        yield from (d / sub for d in home.glob("tools/image/node/*"))
        yield from (d / "bin" for kind in ("yarn", "pnpm") for d in home.glob(f"tools/image/{kind}/*"))


def owner(real):
    p = real.as_posix().lower()
    for sign, name in (("/node-versions/", "fnm"), ("/homebrew/", "Homebrew"), ("volta", "Volta"), ("nvm", "nvm"), ("/cellar/", "Homebrew"), ("program files/nodejs", "the installer"), ("hostedtoolcache", "the runner's tool cache")):
        if sign in p:
            return name
    if MAC and subprocess.run(["pkgutil", "--file-info", str(real)], capture_output=True, text=True).stdout.count("org.nodejs"):
        return "the installer"
    for query in (["dpkg", "-S", str(real)], ["pacman", "-Qo", str(real)]):
        try:
            if subprocess.run(query, capture_output=True).returncode == 0:
                return "the distribution"
        except OSError:
            pass
    return "unknown"


def package(file):
    """(name, version) of the npm package a launcher belongs to."""
    if file.suffix.lower() in (".cmd", ".ps1"):
        m = re.search(r"node_modules[\\/]((?:@[^\\/]+[\\/])?[^\\/]+)", file.read_text(errors="replace"))
        dirs = [file.parent / "node_modules" / m[1]] if m else []
    else:
        dirs = file.parents
    for d in dirs:
        if (d / "package.json").is_file():
            j = json.loads((d / "package.json").read_text())
            if "version" in j:
                return j["name"], j["version"]
    return None


def describe(name, file):
    real = file.resolve()
    who = owner(real)
    if who == "unknown" and name != "node" and (node := file.with_name("node.exe" if WINDOWS else "node")).is_file():
        who = owner(node.resolve())  # Homebrew's npm lives outside its Cellar: it is its neighbour's
    if real.stem in ("volta-shim", "volta") or (who == "Volta" and "image" not in real.parts):
        return who, "a shim that may download"
    if WINDOWS and file.parent.name == ".nodejs" and who == "nvm":  # a link: its target has another name
        return who, "nvm 2's launcher"
    if name in ("node", "bun"):
        m = VERSION.search(str(real.parent))
        header = real.parent.parent / "include/node/node_version.h"
        if m:
            return who, m[1]
        if name == "node" and header.is_file():
            return who, ".".join(re.search(rf"define NODE_{k}_VERSION (\d+)", header.read_text())[1] for k in ("MAJOR", "MINOR", "PATCH"))
        return who, subprocess.run([str(real), "--version"], capture_output=True, text=True).stdout.strip().lstrip("v") + " (asked it)"
    found = package(real)
    if found and found[0] == "corepack" and name != "corepack":
        return who, f"Corepack's launcher ({found[1]})"
    return who, found[1] if found else "?"


def main():
    t = time.time()
    path = login_path("-lc")
    took = time.time() - t
    if not WINDOWS:
        t = time.time()
        interactive = login_path("-lic")
        print(f"login shell {took:.2f} s, interactive too {time.time() - t:.2f} s; only the second has {[p for p in interactive if p not in path] or 'nothing more'}")
        path = interactive
    t = time.time()
    seen = set()
    for where, dirs in (("PATH", path), ("folder", version_folders())):
        for d in dirs:
            for name in NAMES:
                for file in [pathlib.Path(d, name + s) for s in ((".exe", ".cmd") if WINDOWS else ("",))]:
                    if not d or not file.is_file() or (key := (name, file.resolve())) in seen:
                        continue
                    seen.add(key)
                    print(f"  {where:6} {name:8} {' '.join(str(x) for x in describe(name, file)[::-1]):40} {file}")
    print(f"looked in {time.time() - t:.2f} s")


main()
