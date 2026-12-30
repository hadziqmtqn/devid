#!/usr/bin/env python3
r"""Phase 21 N1: the newest Node.js 22, 24 and 26, Bun, pnpm and Corepack from their makers.

  python3 -I fetch.py <folder> [name ...]

The names are node-22, node-24, node-26, bun, pnpm and corepack; without one, all of them.

Each file is checked against its maker's own checksum (Node: SHASUMS256.txt; Bun and pnpm: the
digest GitHub shows; Corepack: npm's integrity) before it is unpacked, into <folder>/<name>.
Prints one line per program: version, download and unpacked size. Nothing outside <folder> is
written. macOS, Linux x86_64 and Windows x64.
"""
import base64, hashlib, json, os, pathlib, platform, subprocess, sys, urllib.request, zipfile

OS = {"Darwin": "darwin", "Linux": "linux", "Windows": "win"}[platform.system()]
ARM = platform.machine().lower() in ("arm64", "aarch64")


def get(url):
    req = urllib.request.Request(url, headers={"User-Agent": "curl/8"})
    # GitHub's API allows few anonymous calls; CI passes its own token.
    token = os.environ.get("GITHUB_TOKEN")
    if token and url.startswith("https://api.github.com/"):
        req.add_header("Authorization", "Bearer " + token)
    with urllib.request.urlopen(req) as r:
        return r.read()


def files():
    index = json.loads(get("https://nodejs.org/dist/index.json"))
    for series in ("22", "24", "26"):
        v = next(r["version"] for r in index if r["version"].startswith(f"v{series}."))
        name = f"node-{v}-{OS}-{'arm64' if ARM else 'x64'}" + (".zip" if OS == "win" else ".tar.xz")
        base = f"https://nodejs.org/dist/{v}/"
        sums = dict(reversed(l.split()) for l in get(base + "SHASUMS256.txt").decode().splitlines())
        yield f"node-{series}", v, base + name, "sha256", sums[name]
    bun = {"darwin": "bun-darwin-" + ("aarch64" if ARM else "x64"), "linux": "bun-linux-x64", "win": "bun-windows-x64"}[OS] + ".zip"
    pnpm = {"darwin": "pnpm-darwin-" + ("arm64" if ARM else "x64") + ".tar.gz", "linux": "pnpm-linux-x64.tar.gz", "win": "pnpm-win32-x64.zip"}[OS]
    for name, repo, file in (("bun", "oven-sh/bun", bun), ("pnpm", "pnpm/pnpm", pnpm)):
        rel = json.loads(get(f"https://api.github.com/repos/{repo}/releases/latest"))
        a = next(a for a in rel["assets"] if a["name"] == file)
        yield name, rel["tag_name"], a["browser_download_url"], "sha256", a["digest"].removeprefix("sha256:")
    c = json.loads(get("https://registry.npmjs.org/corepack/latest"))
    algo, digest = c["dist"]["integrity"].split("-", 1)
    yield "corepack", c["version"], c["dist"]["tarball"], algo, base64.b64decode(digest).hex()


def main():
    out = pathlib.Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    for name, version, url, algo, want in files():
        if sys.argv[2:] and name not in sys.argv[2:]:
            continue
        data = get(url)
        if hashlib.new(algo, data).hexdigest() != want:
            sys.exit(f"FAIL: {url}: wrong {algo}")
        pack = out / url.rsplit("/", 1)[1]
        pack.write_bytes(data)
        dest = out / name
        dest.mkdir()
        if pack.suffix == ".zip":
            with zipfile.ZipFile(pack) as z:
                for i in z.infolist():
                    p = pathlib.Path(z.extract(i, dest))
                    if i.external_attr >> 16 & 0o111 and p.is_file():
                        p.chmod(0o755)
        else:
            # The system's tar: macOS's own Python 3.9 has no safe extraction filter.
            tar = os.path.join(os.environ["SystemRoot"], "System32", "tar.exe") if OS == "win" else "tar"
            subprocess.run([tar, "-xf", str(pack), "-C", str(dest)], check=True)
        pack.unlink()
        inside = list(dest.iterdir())
        # Node, Bun and Corepack have one folder at the top; what counts is in it.
        if len(inside) == 1 and inside[0].is_dir():
            for p in inside[0].iterdir():
                p.rename(dest / p.name)
            inside[0].rmdir()
        size = sum(p.lstat().st_size for p in dest.rglob("*") if p.is_file() and not p.is_symlink())
        print(f"{name:9} {version:12} {len(data) / 1e6:6.1f} MB download {size / 1e6:7.1f} MB unpacked  {url}", flush=True)


main()
