#!/usr/bin/env python3
"""Phase 22 C1 (D-073), questions 7 and 8: Laravel on Devid's PHP with Valkey.

  spike/valkey/laravel.py <folder with bin/valkey-server> <new work folder> [--php 8.3,8.4,8.5,8.6] [--port 47379]

It downloads Devid's PHP and Composer (checksums checked), makes a new Laravel project, a copy of it
with the same APP_NAME and an older one (Laravel 10), and tries the cache, the queue, delayed jobs,
sessions, throttling, Horizon (not on Windows), `cache:clear`, a full server and a server that is off.
Then it lists every name that is in Valkey and what the plan's rules make of it. Everything stays in
the work folder. A line with FAIL or DIFF is an answer that differs from the plan's."""
import argparse
import hashlib
import http.cookiejar
import importlib.util
import json
import os
import platform
import re
import shutil
import signal
import subprocess
import sys
import time
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("valkey_spike", os.path.join(HERE, "spike.py"))
v = importlib.util.module_from_spec(spec)
spec.loader.exec_module(v)
say, WINDOWS = v.say, v.WINDOWS
MANIFEST = "https://github.com/hadziqmtqn/devid-binaries/releases/download/runtime-latest/manifest.json"
COMPOSER = "https://getcomposer.org/download/latest-stable/composer.phar"

JOB = r"""<?php
namespace App\Jobs;
use Illuminate\Bus\Queueable;
use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Foundation\Bus\Dispatchable;
use Illuminate\Queue\InteractsWithQueue;
use Illuminate\Queue\SerializesModels;
class Note implements ShouldQueue {
    use Dispatchable, InteractsWithQueue, Queueable, SerializesModels;
    public $tries = 1;
    public function __construct(public string $text) {}
    public function handle(): void {
        if ($this->text === 'fail') throw new \RuntimeException('asked to fail');
        file_put_contents(getenv('C1_NOTES'), getenv('C1_SITE').' ran '.$this->text."\n", FILE_APPEND);
    }
}
"""

ROUTES = r"""
Route::get('/c1/put', function (Illuminate\Http\Request $r) { $r->session()->put('name', 'Budi'); return 'put'; });
Route::get('/c1/get', fn (Illuminate\Http\Request $r) => 'name='.$r->session()->get('name', '-'));
Route::get('/c1/limited', fn () => 'ok')->middleware('throttle:2,1');
"""

SCRIPT = r"""<?php
require __DIR__.'/vendor/autoload.php';
$app = require __DIR__.'/bootstrap/app.php';
$app->make(Illuminate\Contracts\Console\Kernel::class)->bootstrap();
use App\Jobs\Note;
use Illuminate\Support\Facades\Cache;
use Illuminate\Support\Facades\Queue;
$check = function (string $what, bool $good) { echo $good ? 'ok ' : 'BAD ', $what, "\n"; };
try {
    switch ($argv[1]) {
        case 'cache':
            Cache::put('products.featured', ['name' => 'Red shoes', 'price' => 25, 'stock' => true], 720);
            $check('array', Cache::get('products.featured')['name'] === 'Red shoes');
            Cache::forever('settings', (object) ['theme' => 'dark']);
            $check('forever', Cache::get('settings') !== null);
            Cache::put('visits', 1, 600); Cache::increment('visits', 4);
            $check('increment', (int) Cache::get('visits') === 5);
            $check('remember', Cache::remember('slow', 60, fn () => 'made') === 'made' && Cache::remember('slow', 60, fn () => 'again') === 'made');
            Cache::put('gone', 'x', 1); usleep(1200000);
            $check('expiry', Cache::get('gone') === null);
            $lock = Cache::lock('report', 30);
            $check('lock', $lock->get() && ! Cache::lock('report', 30)->get());
            Cache::tags(['people', 'authors'])->put('Anne', 'A', 600);
            $check('tags', Cache::tags(['people', 'authors'])->get('Anne') === 'A');
            Cache::tags('people')->flush();
            $check('tags flush', Cache::tags(['people', 'authors'])->get('Anne') === null);
            Cache::tags(['people'])->put('Budi', 'B', 600);
            Cache::put(sha1('forty letters'), 'x', 600);
            Cache::put('laporan bulan:é/日本', 'nama aneh', 600);
            Cache::lock('framework'.DIRECTORY_SEPARATOR.'schedule-'.sha1('nightly'), 600)->get();
            break;
        case 'dispatch':
            foreach (array_slice($argv, 2) as $text) {
                str_starts_with($text, 'later') ? Note::dispatch($text)->delay(now()->addSeconds((int) substr($text, 5) ?: 2)) : Note::dispatch($text);
            }
            echo 'waiting ', Queue::size(), "\n";
            break;
        case 'has': echo Cache::get($argv[2]) === null ? 'no' : 'yes', "\n"; break;
        case 'put': Cache::put($argv[2], str_repeat('x', (int) $argv[3]), 600); echo "put\n"; break;
        case 'client': echo config('database.redis.client'), ' ', phpversion('redis'), ' laravel ', app()->version(), ' prefix ', config('database.redis.options.prefix'), ' cache ', config('cache.prefix'), "\n"; break;
    }
} catch (Throwable $e) {
    echo get_class($e), ': ', $e->getMessage(), "\n";
    exit(1);
}
"""


def get(url):
    with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "curl/8"}), timeout=120) as r:
        return r.read()


def fetch(url, want, dest):
    data = get(url)
    if hashlib.sha256(data).hexdigest() != want:
        sys.exit(f"FAIL: {url}: wrong sha256")
    with open(dest, "wb") as f:
        f.write(data)


class Php:
    def __init__(self, work, series, manifest):
        key = {"Darwin": "arm64" if platform.machine() == "arm64" else "x86_64", "Linux": "linux-x86_64", "Windows": "windows-x86_64"}[v.SYSTEM]
        build = manifest["php"][series]["arch"][key]
        self.dir, self.series = os.path.join(work, f"php-{series}"), series
        os.makedirs(self.dir)
        archive = self.dir + ".tar.gz"
        fetch(build["url"], build["sha256"], archive)
        tar = os.path.join(os.environ["SystemRoot"], "System32", "tar.exe") if WINDOWS else "tar"
        subprocess.run([tar, "-xzf", archive, "-C", self.dir], check=True)
        self.args = [os.path.join(self.dir, "php" + v.EXE), "-d", "memory_limit=-1"]
        if WINDOWS:  # what Devid's php.ini does there: every extension is a DLL, and only Devid's own list is on
            ext = os.path.join(self.dir, "ext")
            with open(os.path.join(HERE, "../../crates/daemon/src/php.rs"), encoding="utf-8") as f:
                names = re.findall(r'"(\w+)"', re.search(r"const WINDOWS_EXTENSIONS: .*? = \[(.*?)\];", f.read(), re.S).group(1))
            names = [n for n in names if os.path.exists(os.path.join(ext, f"php_{n}.dll"))]
            with open(os.path.join(self.dir, "php.ini"), "w") as f:
                f.write(f'extension_dir = "{ext}"\n' + "".join(f"{'zend_extension' if n == 'opcache' else 'extension'}={n}\n" for n in names))


class Site:
    def __init__(self, dir, name, port, notes, **env):
        self.dir, self.name = dir, name
        self.env = {**os.environ, "APP_NAME": "Laravel", "REDIS_CLIENT": "phpredis", "REDIS_HOST": "127.0.0.1", "REDIS_PORT": str(port),
                    "REDIS_PASSWORD": "null", "REDIS_PREFIX": f"{name}:", "CACHE_STORE": "redis", "CACHE_DRIVER": "redis",
                    "QUEUE_CONNECTION": "redis", "SESSION_DRIVER": "redis", "C1_NOTES": notes, "C1_SITE": name, **env}
        self.env = {k: x for k, x in self.env.items() if x is not None}

    def run(self, php, *args, timeout=180):
        r = subprocess.run([*php.args, *args], cwd=self.dir, env=self.env, capture_output=True, timeout=timeout, encoding="utf-8", errors="replace")
        return r.returncode, (r.stdout + r.stderr).strip()

    def c1(self, php, *args):
        return self.run(php, "c1.php", *args)

    def work(self, php):
        return self.run(php, "artisan", "queue:work", "--stop-when-empty", "--sleep=0")


def last(text, n=300):
    return " / ".join(x.strip() for x in text.splitlines() if x.strip())[-n:]


# What the plan says about names (question 8), made exact by what this spike found.
def classify(db, name, sites):
    site = next((s for s in sites if name.startswith(s + ":")), None)
    rest = name[len(site) + 1:] if site else re.sub(r"^[a-z0-9_-]+?[-_]database[-_]", "", name)
    if rest.startswith("queues:"):
        queue, _, part = rest[7:].partition(":")
        return site, "Queue", queue + (f" ({part})" if part else "")
    m = re.match(r"[a-z0-9_-]*?[-_]cache[-_]:?(.*)$", rest, re.S)
    if m:
        if db == 0 and re.fullmatch(r"[A-Za-z0-9]{40}", m.group(1)):
            return site, "Session", m.group(1)
        return site, "Cache", m.group(1)
    return site, "Other", rest


def names(port, sites, title):
    print(f"-- {title}", flush=True)
    c, found = v.Client(port), []
    for db in (0, 1):
        c("SELECT", db)
        cursor = b"0"
        while True:
            cursor, keys = c("SCAN", cursor, "COUNT", 500)
            for k in keys:
                site, kind, short = classify(db, k.decode(errors="replace"), sites)
                found.append((db, k.decode(errors="replace"), c("TYPE", k), c("TTL", k), site, kind, short))
            if cursor == b"0":
                break
    for f in sorted(found):
        print(f"     {f[0]} {f[2]:6} {f[3]:6} {f[4] or '?':6} {f[5]:8} {f[6][:60]:60} <- {f[1]}", flush=True)
    return found


def browse(site, php, port):
    """Two visits with one cookie, and the throttle, through PHP's own web server."""
    router = os.path.join(site.dir, "vendor/laravel/framework/src/Illuminate/Foundation/resources/server.php")
    p = subprocess.Popen([*php.args, "-S", f"127.0.0.1:{port}", router], cwd=os.path.join(site.dir, "public"), env=site.env,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))

        def visit(path):
            try:
                with opener.open(f"http://127.0.0.1:{port}{path}", timeout=60) as r:
                    return r.read().decode()[:300]
            except urllib.error.HTTPError as e:
                return f"HTTP {e.code} " + " ".join(re.findall(r"<title>(.*?)</title>", e.read().decode(errors="replace"), re.S))[:200]
        for _ in range(100):
            try:
                urllib.request.build_opener(urllib.request.ProxyHandler({})).open(f"http://127.0.0.1:{port}/robots.txt", timeout=5).close()
                break
            except OSError:
                time.sleep(0.2)
        return [visit("/c1/put"), visit("/c1/get")] + [visit("/c1/limited") for _ in range(3)]
    finally:
        p.kill()
        p.wait()


def everyday(php, site, notes, web):
    """Cache, queue, delayed and failing jobs, sessions and the throttle of one project on one PHP."""
    where = f"PHP {php.series}, {site.name}"
    code, out = site.c1(php, "client")
    if code:
        return say("FAIL", f"{where}: {last(out)}")
    where += f" ({out})"
    code, out = site.c1(php, "cache")
    # Laravel 10 starts its scan of a tag at "0", which phpredis 6.1 and newer takes for its end: not Valkey's doing.
    known = " laravel 10." in where and [x for x in out.splitlines() if x.startswith("BAD")] == ["BAD tags flush"]
    good = code == 0 and (known or "BAD" not in out) and out.count("ok ") == (7 if known else 8)
    say("ok" if good else "FAIL", f"{where}: cache: {last(out)}{' (known, Laravel 10 with phpredis 6.1+)' if known else ''}")
    open(notes, "w").close()
    code, out = site.c1(php, "dispatch", "one", "two", "fail", "later3")
    _, first = site.work(php)
    ran = open(notes).read().split("\n")[:-1]
    time.sleep(3.5)
    _, second = site.work(php)
    late = open(notes).read().split("\n")[:-1][len(ran):]
    good = ran == [f"{site.name} ran one", f"{site.name} ran two"] and late == [f"{site.name} ran later3"] and "FAIL" in first
    say("ok" if good else "FAIL", f"{where}: queue: {last(out, 40)}, ran {ran}, delayed {late}, one failed as asked" + ("" if good else f"; {last(out + first + second)}"))
    got = browse(site, php, web)
    say("ok" if got[:2] == ["put", "name=Budi"] and got[2:4] == ["ok", "ok"] and "429" in got[4] else "FAIL", f"{where}: session and throttle: {got}")


def horizon(php, sites, notes, port):
    ps = []
    try:
        for s in sites:
            ps.append(subprocess.Popen([*php.args, "artisan", "horizon"], cwd=s.dir, env=s.env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True))
        time.sleep(8)
        open(notes, "w").close()
        for s in sites:
            s.c1(php, "dispatch", *[f"{s.name}-{i}" for i in range(5)])
        time.sleep(6)
        ran = open(notes).read().split("\n")[:-1]
        right = [r for r in ran if r.split(" ran ")[0] == r.split(" ran ")[1].split("-")[0]]
        say("ok" if len(right) == len(ran) == 5 * len(sites) else "DIFF", f"Horizon with {len(sites)} projects: {len(ran)} jobs ran, {len(right)} in the right project")
        _, status = sites[0].run(php, "artisan", "horizon:supervisors")
        masters = sorted(k for _, k, *_ in names(port, [s.name for s in sites], "Horizon's names") if "master" in k or "supervisor" in k)
        print("     " + last(status, 700), flush=True)
        return masters
    finally:
        for p in ps:
            p.send_signal(signal.SIGTERM)
        for p in ps:
            try:
                p.wait(20)
            except subprocess.TimeoutExpired:
                os.killpg(p.pid, signal.SIGKILL)
                p.wait()


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("home")
    ap.add_argument("work")
    ap.add_argument("--php", default="8.3,8.4,8.5,8.6")
    ap.add_argument("--port", type=int, default=47379)
    ap.add_argument("--results")
    a = ap.parse_args()
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")
    a.home, a.work, v.RESULTS = os.path.abspath(a.home), os.path.abspath(a.work), a.results
    os.makedirs(a.work)
    os.environ.update(HOME=a.work, COMPOSER_HOME=os.path.join(a.work, "composer"), COMPOSER_CACHE_DIR=os.path.join(a.work, "composer-cache"), COMPOSER_NO_INTERACTION="1")
    manifest = json.loads(get(MANIFEST))
    phar = os.path.join(a.work, "composer.phar")
    fetch(COMPOSER, get(COMPOSER + ".sha256sum").decode().split()[0], phar)
    phps = [Php(a.work, s, manifest) for s in a.php.split(",")]
    php, notes = phps[0], os.path.join(a.work, "notes.txt")

    def composer(*args, cwd=a.work):
        t = time.time()
        r = subprocess.run([*php.args, phar, *args, "--no-interaction", "--quiet"], cwd=cwd, capture_output=True, encoding="utf-8", errors="replace")
        if r.returncode:
            raise RuntimeError(f"composer {' '.join(args)}: {last(r.stdout + r.stderr, 900)}")
        print(f"     composer {args[0]} {args[1]}: {time.time() - t:.0f} s", flush=True)

    def prepare(dir):
        os.makedirs(os.path.join(dir, "app/Jobs"), exist_ok=True)
        for path, text, mode in (("app/Jobs/Note.php", JOB, "w"), ("c1.php", SCRIPT, "w"), ("routes/web.php", ROUTES, "a")):
            with open(os.path.join(dir, path), mode, encoding="utf-8") as f:
                f.write(text)

    composer("create-project", "laravel/laravel", "blog")
    prepare(os.path.join(a.work, "blog"))
    old = None
    try:
        # An old Laravel has known advisories, which Composer refuses to install by default.
        composer("create-project", "laravel/laravel", "old", "^10.0", "--no-security-blocking")
        old = os.path.join(a.work, "old")
        prepare(old)
    except RuntimeError as e:
        say("DIFF", f"no Laravel 10: {e}")
    s = v.Server(a, "valkey")
    t, c = s.up()
    say("ok", f"Valkey {c.info()['valkey_version']} on {a.port}")
    blog = Site(os.path.join(a.work, "blog"), "blog", a.port, notes)
    if old:
        # The old project's failed jobs go to a table that it has not made; `null` keeps them out of the way.
        older = Site(old, "old", a.port, notes, QUEUE_FAILED_DRIVER="null", DB_CONNECTION="sqlite", DB_DATABASE=os.path.join(blog.dir, "database/database.sqlite"))

    for php in phps:
        print(f"== PHP {php.series}", flush=True)
        c("FLUSHALL")
        everyday(php, blog, notes, a.port + 100)
        if old and php.series in ("8.3", "8.4"):  # Laravel 10 is for PHP 8.1 to 8.3; 8.4 shows deprecations
            everyday(php, older, notes, a.port + 101)
    php = phps[-2] if len(phps) > 1 else phps[0]

    print(f"== names, on PHP {php.series}", flush=True)
    c("FLUSHALL")
    every = [blog] + ([older] if old else [])
    for site in every:
        site.c1(php, "cache")
        site.c1(php, "dispatch", "waiting", "later600")
        browse(site, php, a.port + 100)
    found = names(a.port, [x.name for x in every], "a new project" + (" and an older one" if old else ""))
    kinds = {(f[4], f[5]) for f in found}
    want = {(x.name, k) for x in every for k in ("Queue", "Session", "Cache")}
    other = [f[1] for f in found if f[5] == "Other" or f[4] is None]
    say("ok" if kinds == want and not other else "DIFF", f"every name has its site and kind; not recognised: {other}")
    odd = [f[1] for f in found if f[5] == "Session" and c.many([("SELECT", 0), ("TYPE", f[1])]) and b"_token" not in (c("GET", f[1]) or b"")]
    loose = [f[1] for f in found if re.search(r"[A-Za-z0-9]{40}$", f[1]) and f[5] != "Session"]
    say("ok" if not odd else "DIFF", f"sessions that are none: {odd}; names that end in 40 letters and digits and are no session: {loose}")

    print("== two projects, both called Laravel", flush=True)
    shutil.copytree(blog.dir, os.path.join(a.work, "shop"), symlinks=True)
    for with_prefix in (True, False):
        c("FLUSHALL")
        extra = {} if with_prefix else {"REDIS_PREFIX": None}
        x, y = (Site(os.path.join(a.work, n), n, a.port, notes, **extra) for n in ("blog", "shop"))
        open(notes, "w").close()
        y.c1(php, "dispatch", "shop-job")
        x.work(php)
        mixed = open(notes).read().strip()
        x.c1(php, "put", "mine", "10")
        sees = y.c1(php, "has", "mine")[1]
        say(("ok" if not mixed and sees == "no" else "FAIL") if with_prefix else "ok",
            f"{'with' if with_prefix else 'without'} REDIS_PREFIX: blog's worker {'ran it: ' + repr(mixed) if mixed else 'leaves the job of shop alone'}; shop sees blog's cache: {sees}")
    c("FLUSHALL")
    shop = Site(os.path.join(a.work, "shop"), "shop", a.port, notes)
    for x in (blog, shop):
        x.c1(php, "put", "page", "10")
        x.c1(php, "dispatch", "stays")
        browse(x, php, a.port + 100)
    c("SELECT", 0)
    before = c("DBSIZE")
    code, out = blog.run(php, "artisan", "cache:clear")
    say("ok" if shop.c1(php, "has", "page")[1] == "no" and c("DBSIZE") == before else "DIFF",
        f"cache:clear in blog: {last(out, 80)}; shop's cached page is there: {shop.c1(php, 'has', 'page')[1]}; jobs and sessions {before} before, {c('DBSIZE')} after")

    if not WINDOWS:
        print("== Horizon", flush=True)
        try:
            composer("require", "laravel/horizon", cwd=blog.dir)
            composer("require", "laravel/horizon", cwd=shop.dir)
            for x in (blog, shop):
                x.run(php, "artisan", "horizon:install")
                x.env["APP_ENV"] = "local"
            c("FLUSHALL")
            horizon(php, [blog], notes, a.port)
            c("FLUSHALL")
            both = horizon(php, [blog, shop], notes, a.port)
            c("FLUSHALL")
            for x in (blog, shop):
                x.env["HORIZON_PREFIX"] = f"{x.name}:horizon:"
            apart = horizon(php, [blog, shop], notes, a.port)
            print(f"     masters and supervisors, same HORIZON_PREFIX: {both}\n     a HORIZON_PREFIX each: {apart}", flush=True)
        except (RuntimeError, OSError) as e:
            say("FAIL", f"Horizon: {e}")

    print("== a full server, and none", flush=True)
    c("FLUSHALL")
    c.many(("RPUSH", "blog:queues:default", "x" * 1000) for _ in range(4000))
    c("CONFIG", "SET", "maxmemory", "2mb")  # below what is in it, so that nothing small fits either
    say("ok", f"full: Cache::put says: {last(blog.c1(php, 'put', 'big', '100')[1])}")
    say("ok", f"full: dispatch says: {last(blog.c1(php, 'dispatch', 'one')[1])}")
    say("ok", f"full: a page with a session says: {browse(blog, php, a.port + 100)[0]}")
    c("FLUSHALL")
    c("CONFIG", "SET", "maxmemory", "128mb")
    worker = subprocess.Popen([*php.args, "artisan", "queue:work", "--sleep=1"], cwd=blog.dir, env=blog.env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    time.sleep(4)
    s.stop()
    say("ok", f"off: Cache::put says: {last(blog.c1(php, 'put', 'big', '100')[1])}")
    say("ok", f"off: a page with a session says: {browse(blog, php, a.port + 100)[0]}")
    try:
        code = worker.wait(10)
        say("ok", f"off: a running queue:work ends with {code}: {last(worker.stdout.read().decode(errors='replace'), 200)}")
    except subprocess.TimeoutExpired:
        s.up()
        open(notes, "w").close()
        blog.c1(php, "dispatch", "after")
        time.sleep(6)
        ran = open(notes).read().strip()
        say("ok" if ran else "DIFF", f"off: a running queue:work goes on, and after Valkey is back it ran {ran!r}")
        worker.kill()
        s.stop()


if __name__ == "__main__":
    main()
