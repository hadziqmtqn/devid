"""What the app's Valkey viewer asks of the daemon, against a real Valkey (D-073, Phase 22 C4).

    python3 scripts/valkey-view.py <devid.sock> <Valkey's port>

db-e2e.sh runs it on a throwaway home with the sites shop and blog. It empties that Valkey, and leaves
one name in it. A million names are made inside the server, as they would take a minute from here.
"""
import json
import socket
import sys
import threading
import time

SOCK, PORT = sys.argv[1], int(sys.argv[2])


def ask(cmd, **rest):
    s = socket.socket(socket.AF_UNIX)
    s.connect(SOCK)
    s.sendall(json.dumps({"cmd": cmd, **rest}).encode() + b"\n")
    reply = json.loads(s.makefile("rb").readline())
    s.close()
    return reply


class Client:
    def __init__(self):
        self.s = socket.create_connection(("127.0.0.1", PORT))
        self.f = self.s.makefile("rb")

    def __call__(self, *words):
        words = [w if isinstance(w, bytes) else str(w).encode() for w in words]
        self.s.sendall(b"*%d\r\n" % len(words) + b"".join(b"$%d\r\n%s\r\n" % (len(w), w) for w in words))
        return self.read()

    def read(self):
        line = self.f.readline()[:-2]
        kind, rest = line[:1], line[1:]
        if kind == b"-":
            raise SystemExit("Valkey: " + rest.decode())
        if kind == b"$":
            return None if rest == b"-1" else self.f.read(int(rest) + 2)[:-2]
        if kind == b"*":
            return [self.read() for _ in range(int(rest))]
        return int(rest) if kind == b":" else rest


def browse(**q):
    """All steps of a search: what they found, how many names they saw, and the slowest one."""
    items, looked, slowest, start = [], 0, 0, None
    while True:
        t = time.time()
        r = ask("valkey_browse", **q, **({"from": start} if start else {}))
        assert r["ok"], r
        slowest = max(slowest, time.time() - t)
        items += r["items"]
        looked, start = looked + r["looked"], r["next"]
        if not start:
            return items, looked, slowest


def one(name, **q):
    found = [x for x in browse(**q)[0] if x["full"] == name]
    assert len(found) == 1, (name, found)
    return found[0]


def read(x):
    r = ask("valkey_read", db=x["db"], id=x["id"])
    assert r["ok"], r
    return r


def same(got, want, what):
    assert got == want, "%s is %r, not %r" % (what, got, want)


r = Client()
r("FLUSHALL")
now = int(time.time())


def job(name, **more):
    data = 's:5:"order";i:7;'
    command = 'O:%d:"App\\Jobs\\%s":1:{%s}' % (len(name) + 9, name, data)
    return json.dumps({"displayName": "App\\Jobs\\" + name, "data": {"command": command}, "attempts": 0, "createdAt": now - 60, "id": name, **more})


# Laravel's names, and a site's own.
r("SET", "shop:laravel-cache-settings", 'a:2:{s:3:"tax";d:0.11;s:4:"open";b:1;}', "EX", 600)
r("SET", "shop:laravel-cache-greeting", 's:12:"s3cret-value";')
r("SET", "shop:laravel-cache-visits", 17)
r("SET", "blog:rates", '{"IDR":16250,"none":null}')
r("SET", "blog:photo", b"\x89PNG\r\n\x1a\n\0" * 1000)
r("RPUSH", "blog:recent", *["post %d" % i for i in range(250)])
r("ZADD", "blog:scores", 98.5, "budi", 120, "ani")
r("SADD", "blog:online", "ani")
r("HSET", "blog:profile", "name", "Ani")
odd = b"bin:\xff\0\r\n\xc3\xa9"
r("SET", odd, "odd")
for name in ["A", "B"]:
    r("RPUSH", "shop:queues:default", job(name))
    r("RPUSH", "shop:queues:default:notify", 1)
r("ZADD", "shop:queues:default:delayed", now + 600, job("Later"))
r("ZADD", "shop:queues:default:reserved", now + 90, job("Now", attempts=1))

for full, kind, site, shape, value in [
    ("shop:laravel-cache-settings", "cache", "shop", "table", {"list": False, "class": None, "total": 2, "rows": [["tax", "0.11"], ["open", "true"]]}),
    ("shop:laravel-cache-greeting", "cache", "shop", "text", "s3cret-value"),
    ("shop:laravel-cache-visits", "cache", "shop", "text", "17"),
    ("blog:rates", "other", "blog", "table", {"list": False, "class": None, "total": 2, "rows": [["IDR", "16250"], ["none", None]]}),
    ("blog:photo", "other", "blog", "odd", None),
    ("blog:recent", "other", "blog", "list", ["post %d" % i for i in range(100)]),
    ("blog:scores", "other", "blog", "scores", [["ani", "120"], ["budi", "98.5"]]),
    ("blog:online", "other", "blog", "set", ["ani"]),
    ("blog:profile", "other", "blog", "fields", [["name", "Ani"]]),
]:
    x = one(full)
    v = read(x)
    same((x["kind"], x["site"], v["as"]), (kind, site, shape), full)
    if value is not None:
        same(v["value"], value, full)
same(one("blog:recent")["left"], None, "the time left of a name that stays")
assert 590 <= one("shop:laravel-cache-settings")["left"] <= 600
queue = one("shop:queues:default", kind="queue")
same(queue["jobs"], {"waiting": 2, "later": 1, "running": 1}, "the queue")
q = read(queue)["queue"]
same([[j["name"] for j in q[part]["jobs"]] for part in ["running", "waiting", "later"]], [["Now"], ["A", "B"], ["Later"]], "its jobs")
print("ok: the viewer reads each kind of value, and a queue's jobs")

# Deletions: one name and one job, and nothing beside them.
before = r("DBSIZE")
x = next(x for x in browse(site="")[0] if bytes.fromhex(x["id"]) == odd)
same(read(x)["value"], "odd", "a name that is no text")
same(ask("valkey_delete", db=x["db"], id=x["id"]), {"ok": True, "deleted": True}, "deleting it")
same(read(x), {"ok": True, "gone": True}, "a deleted name")
same(ask("valkey_delete", db=x["db"], id=x["id"]), {"ok": True, "deleted": False}, "deleting it again")
same(r("DBSIZE"), before - 1, "the names left")
b = q["waiting"]["jobs"][1]
same(ask("valkey_delete", db=queue["db"], id=queue["id"], job=b["id"]), {"ok": True, "deleted": True}, "deleting a job")
same([json.loads(j)["id"] for j in r("LRANGE", "shop:queues:default", 0, -1)], ["A"], "the jobs left")
same(r("LLEN", "shop:queues:default:notify"), 1, "Laravel's count for its workers")
assert not ask("valkey_delete", db=queue["db"], id=queue["id"])["ok"], "a whole queue was deleted"
print("ok: the viewer deletes one name and one job, a name of any bytes too")

# A million names: a page of them comes at once, a search sees them all, and other clients do not wait.
fill = "for i=ARGV[1],ARGV[1]+99999 do redis.call('SET','blog:laravel-cache-posts.'..string.format('%d',i),'x') end return 1"
for i in range(10):
    r("EVAL", fill, 0, i * 100000)
t = time.time()
first = ask("valkey_browse")
page = time.time() - t
assert first["next"] and 200 <= len(first["items"]) <= 400, (first["next"], len(first["items"]))
worst, going = [0], [True]


def ping():
    other = Client()
    while going:
        t = time.time()
        other("PING")
        worst[0] = max(worst[0], time.time() - t)


beside = threading.Thread(target=ping)
beside.start()
found, looked, slowest = browse(text="POSTS.777777")
going.clear()
beside.join()
same([x["name"] for x in found], ["posts.777777"], "what a search found")
assert looked >= 1000000, looked
# Loose limits: CI's computers are slow. On an M1: 11 ms, 0.3 s and 0.3 ms.
assert page < 1 and slowest < 3 and worst[0] < 0.5, (page, slowest, worst[0])
print("ok: a million names: a page in %.0f ms, a step of a search in %.0f ms, another client waited %.1f ms"
      % (page * 1e3, slowest * 1e3, worst[0] * 1e3))
r("FLUSHALL")
r("SET", "blog:greeting", "hello")
