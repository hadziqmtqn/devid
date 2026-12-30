# Phase 22 Plan: Valkey, and a simple viewer of what is in it

> Scope: Valkey, a server compatible with Redis, as Devid's fifth server for projects on macOS, Linux and Windows, in the daemon, the CLI, the TUI, `devid new` and `devid mcp`, and a viewer of its contents in the desktop app for people without technical knowledge (D-073)
> Verified against: 2026-12-30 (Devid main f4be76e; Valkey's releases, release policy, docs and the source of 9.1.5 and 9.2.2; Laravel's and phpredis's default branches; the Windows builds and alternatives named below). Everything was read, and nothing was built or run: what only a running server can answer is listed in C1
> Status: accepted 2026-12-30 (D-073), with the owner's answers in "Owner's answers". Nothing is built: C1, the spike, comes first and has not started, and the viewer waits for a board that the owner approves (D-026)

## Why

- **It is next in line.** On 2026-12-28 the owner asked about Redis, and then for a GUI that ordinary people can follow. Phase 21 left both to a phase of their own.
- **Laravel uses Redis for three things:** its cache, its queue and its sessions. A new Laravel project keeps all three in its database, and `.env.example` already has the `REDIS_*` lines [L1].
- **Devid's PHP is ready for it.** phpredis is compiled into every Devid PHP, and its README names Valkey as supported [P1].
- **Linux and Windows users have little else.** DBngin is macOS only. Herd Pro's list of services for Windows has only Redis 7.0.0 [H1].
- **Phase 14 did the hard part.** Downloads, the supervisor, ports, updates and uninstall already work per engine.

## Where things stand

### Valkey

A fork of Redis 7.2, started in 2024 when Redis left its open license, and run under the Linux Foundation.

| Series | First release | Newest | Bug fixes until | Security fixes until |
|---|---|---|---|---|
| 9.2 | 2026-11-19 | 9.2.2 | 2029-11-19 | 2031-11-19 |
| **9.1** | 2026-05-19 | 9.1.5 | 2029-05-19 | 2031-05-19 |
| 9.0 | 2025-10-21 | 9.0.9 | 2028-10-21 | 2028-10-21 |
| 8.1 | 2025-03-31 | 8.1.13 | 2028-03-31 | 2030-03-31 |

Sources: [V1], [V2]. 8.0 and 7.2 are also still supported.

- **License:** BSD-3-Clause [V3]. Devid may ship it if the archive carries the license text. It fits Devid's AGPL.
- **Fixes come often.** The supported series got a release every three to eight weeks in the second half of 2026, most recently on 2026-12-09 with security fixes [V1].
- **9.2 is six weeks old.** Its two patch releases fixed several crashes [V4].

### Where the binaries come from

| System | What Valkey publishes | What Devid would do |
|---|---|---|
| macOS, Apple silicon | source only. Homebrew builds 9.2.2 [B1] | build from source |
| macOS, Intel | source only. Homebrew has no Intel build [B1] | build from source |
| Linux x86_64 | archives for Ubuntu 22.04 and 24.04, about 40 MB for 9.1.5 [V5]. Arch packages it in 1.8 MB [A1] | build from source, one build for every distribution, as for PostgreSQL (D-058) |
| Windows x64 | **nothing.** "There is no official support for Windows builds" [V6] | see "Windows" |

- **Building it is small work.** It is C with its dependencies in its own source, built with `make`. Without TLS it needs no OpenSSL, and Devid's server listens only on 127.0.0.1.
- **The checksums exist.** Valkey publishes a SHA-256 for every release's source [V7].

### Windows

Valkey closed the request for native Windows support in 2025, and the pull request that added it in August 2026 without merging it [W1]. The options:

| Option | For | Against |
|---|---|---|
| **A. Build the official source ourselves with MSYS2** (recommended) | the same Valkey and version as on the other systems; the same viewer and settings; others already do it: `valkey-windows` has 9.0, 9.1 and 9.2 [W2] | needs `msys-2.0.dll`, which imitates Unix, also for saving in the background; its license is LGPL-3 with an exception for linking [W3]; people who build Redis this way report a crash and a virus scanner's alarm, probably a false one [W4] |
| B. Ship `valkey-windows`' files | no build of our own | D-058's rule against third-party builds: a small project whose files we cannot check |
| C. A native build with Visual Studio (`SamuelMarks/valkey-windows`) | no imitation layer | one person's project, which rewrites Valkey's source by machine; its newest is 9.1.3, two releases behind [W5] |
| D. Microsoft's Garnet | an official Windows build, MIT | another server than on macOS and Linux; needs .NET 10; the Lua scripts Laravel's queue uses are off by default [W6], [L2] |
| E. Memurai | made for Windows | closed source; it stops itself after 10 days without a paid license [W7] |
| F. The old native port of Redis | widely used | Redis 5.0.14 from February 2022, with no fixes since [W8] |
| G. WSL | the official Linux build | a VM, which Devid rules out (D-001) |

**Recommendation: A, decided by the spike.** If it cannot save reliably or Defender blocks it, Valkey ships on macOS and Linux first, and Devid says so on Windows, as it does for MongoDB without AVX.

### Port 6379

- **On the owner's M1 nothing of theirs listens on 6379** (2026-12-30), and DBngin has only MySQL and PostgreSQL there.
- **Elsewhere it may be taken** by DBngin, Homebrew, Docker or a distribution's own Redis. D-061's rule already covers it: 6379 if it is free, else the next free port, chosen at the first start and saved. Devid never starts, stops or reads those servers.
- **The other way around:** once Devid holds 6379, another tool's Redis cannot start there. The app and `devid doctor` name the port, and it can be changed.

### Memory, disk and battery

| Subject | What is known | Devid's setting |
|---|---|---|
| RAM, empty | about 3 MB of data structures [V8]. For comparison, Devid's PostgreSQL idles at 11 to 26 MB and MySQL at 175 to 225 MB (D-061). **Not measured on the M1:** C1 does | off until started |
| RAM, in use | about 85 MB for a million small values [V8] | **at most 128 MB** of data, which can be changed |
| When it is full | by default every write then fails [V9] | what has an end date goes first, least recently used first (`volatile-lru`). Waiting jobs have none, so they are never removed |
| While saving | a second process shares the memory; only what changes meanwhile is copied [V8] | in the worst case up to twice the data, for a moment |
| Saved to disk | by default after an hour if one thing changed, sooner after many changes [V10] | **within 5 minutes of a change, and at every stop.** An idle server writes nothing |
| If a save fails | by default the server then refuses every write | writes go on, and `devid doctor` and the app show it |
| Battery | it wakes at least 10 times a second even when idle (`hz 10`) [V9] | C1 measures it, and `hz 1` against it |

- **No start on demand,** for D-061's reason: a relay would have to stand in front of the port.
- **A power cut** can lose the last 5 minutes. Valkey can log every change instead (AOF), at the cost of steady disk writes. For local development that is not worth it.

### How Laravel uses it

Read in Laravel's source [L1], [L2], [L3]:

- **The switches** are `CACHE_STORE=redis`, `QUEUE_CONNECTION=redis` and `SESSION_DRIVER=redis`.
- **Two projects can mix up their jobs.** Laravel puts `APP_NAME` before every name, and every new project is called "Laravel". On one shared server, a worker of one project would then run the other's jobs. **So Devid's `.env` lines carry a `REDIS_PREFIX` with the site's name.**
- **`php artisan cache:clear` empties the cache of every project** on the server, since it empties the whole database number 1. Jobs and sessions are in number 0 and stay. For a cache this is harmless, and the guide says so.

## Proposal (D-073)

### The server

- **A fifth engine,** `valkey`, in `crates/daemon/src/db.rs`, under D-061's rules: 127.0.0.1 only, off until `devid db start valkey`, then with the daemon. `redis` works as another name for it, since that is the word people know.
- **One series, 9.1.** Projects do not depend on the series the way they depend on MySQL's, so a choice would only be one more thing to understand. 9.2 can follow once it has settled.
- **Builds** in `devid-binaries`' database release: a new `build-valkey.sh` for macOS 12 and later on both chips and for Linux (glibc 2.17, as PostgreSQL), and MSYS2 for Windows. Without TLS. The archive has `valkey-server`, `valkey-cli` and the licenses.
- **Folders:** `~/.devid/db/valkey-9.1/`, `~/.devid/data/valkey-9.1/`, `~/.devid/run/valkey.sock` and `~/.devid/log/valkey.log`.
- **No accounts and no password** from this computer, as for MySQL's `root`. Valkey has no database per account, and Laravel's default is `REDIS_PASSWORD=null`. It closes a connection that a web page tries to open to it [V11]. `devid db user` and `devid db create` say why they do not apply.
- **The memory limit** is a setting: `devid db memory valkey 256`, and in the app. It changes without a restart.
- **Stopping saves first:** SIGTERM on macOS and Linux, and Valkey's own `SHUTDOWN` on Windows, sent by the daemon.
- **`uninstall --purge` keeps its data,** unless `--delete-databases` is given.
- **`valkey-cli`** becomes a terminal command (D-053). `redis-cli` does not, so nobody's own command changes its server.

### In a project

- **`devid db env valkey blog`** prints the lines for the site `blog`. In a site's folder the name can be left out.

  ```
  REDIS_CLIENT=phpredis
  REDIS_HOST=127.0.0.1
  REDIS_PORT=6379
  REDIS_PASSWORD=null
  REDIS_PREFIX=blog:
  # Remove the # to use Valkey for the cache, the queue or the sessions:
  # CACHE_STORE=redis
  # QUEUE_CONNECTION=redis
  # SESSION_DRIVER=redis
  ```

- **The last three stay switched off,** since each changes how the app works: sessions sign everyone out once, and a queue needs its worker running. Devid already offers `php artisan queue:work` as a command. As today, Devid does not edit an existing project's `.env`.
- **`devid new laravel --valkey`,** and a checkbox in the app: starts Valkey if needed and writes the lines with all three on. Off by default. Laravel only in this phase.
- **`devid mcp`:** `databases`, `db_start` and `db_env` accept `valkey`; `db_accounts`, `db_create` and `db_user_add` explain that it has none. No new tool reads the contents: sessions are private, and an agent with a terminal has `valkey-cli`.
- **The TUI** shows the server with its switch and port, without the viewer.

### The viewer

For someone who has never heard of a key or a TTL. It is in the desktop app only.

```
 ‹ Databases    What is in Valkey                          3 MB of 128 MB   [Refresh]
 [ Search by name…          ]   [ All | Cache | Queues | Sessions | Other ]   Site: All ▾
 ┌───────────────────────────────┬──────────────────────────────────────────────┐
 │ products.featured             │ products.featured                  [Delete…] │
 │ Cache · blog · 12 min left    │ Cache of blog · 2 KB                          │
 │                               │ Goes away by itself in 12 minutes             │
 │ default                       │ ───────────────────────────────────────────── │
 │ Queue · shop · 3 waiting      │ name     Red shoes                            │
 │                               │ price    25                                   │
 │ 8fK2…q9Zt                     │ stock    true                                 │
 │ Session · blog · 2 h left     │                                    ▸ Details  │
 └───────────────────────────────┴──────────────────────────────────────────────┘
```

**The smallest useful version:**

| The owner asked for | What the person sees |
|---|---|
| Browse | a list by site and kind (Cache, Queues, Sessions, Other), 200 at a time |
| Search | part of a name, upper or lower case |
| See values by type | a text as text; JSON and PHP's own format as a readable table; a list, set, scores or fields as rows; anything else as "Data that cannot be shown as text", with its size |
| Time left | "Goes away by itself in 12 minutes", or "Stays until it is deleted" |
| Delete, with a confirmation | one at a time, and the question says what happens: "blog makes it again when it needs it", "This job will not run" or "Whoever uses this session is signed out" |

- **Kind and site come from the name.** Laravel's queues start with `queues:`, its cache has a prefix of its own, and a session's name ends in 40 random letters and digits [L2], [L3]. The site is what `REDIS_PREFIX` says. What does not match is "Other", never a guess. **Details** always shows the real name, type and database number.
- **It only looks.** No editing, no command box. Open in Terminal starts `valkey-cli` for whoever wants that.
- **It never slows the server.** The daemon asks in small steps (`SCAN`, never `KEYS`), stops after 200 names or half a second, and reads at most the first 100 rows or 64 KB of a value. Looking does not change what is removed first when the memory is full (`CLIENT NO-TOUCH`).
- **It costs nothing when closed.** It asks when it opens, on Refresh and after a deletion. The time left counts down in the page.
- **Private:** values go only to the app's window, never to a log. PHP's format is read by a small parser in the daemon, which never runs PHP or creates objects.
- **Only Devid's own Valkey,** not DBngin's or any other server.

**Where it goes:** Valkey becomes a fifth tab on the Databases page, with the same card as the others. Where they have Accounts, it has a line of counts and **Browse**, which opens the viewer with the Mail page's layout.

- **Five tabs should fit.** Phase 20 measured four at 338 px without ports, of the 512 px in the smallest window. A fifth adds about 80. With ports in the default window the estimate is about 610 of 664 px. The board measures both.
- **The alternative** is a page of its own in the sidebar, as Mail has.

**The board comes first (D-026):** empty, full, searching, each kind of value, the deletion, the server off, and memory nearly full, in light and dark and at the smallest window size. Nothing of the page is built before the owner approves it.

## Costs

- **RAM:** none until it is started. Then a few MB when empty, and up to the limit when used.
- **CI:** a short C build on four runners. A new Valkey version means a new database release, which today builds and uploads every engine again. At Valkey's pace that is about once a month.
- **Windows upkeep:** Valkey does not test there, so each new version may break until we fix it. 9.2 already needed a change to start [W4].
- **Code:** a small client for Valkey's protocol in the daemon, with no new dependency, and the parser for PHP's format.
- **Disk:** a few MB for the programs. The saved data is usually smaller than what it takes in memory.

## C1: what the spike must answer

On GitHub's runners, the owner's M1 and, for session 0, the Windows VPS, with a Devid home of its own and spare ports. Nothing is published, and the owner's servers are not touched.

1. **The builds:** do they run on macOS 12's target on both chips, on Ubuntu 22.04, Debian 12 and Arch, and on the oldest CPU Devid supports? How large are they?
2. **Windows:** does 9.1 built with MSYS2 start in session 0 (D-068), save with 128 MB of data, run for 5 hours with a worker, stop with its data saved, take a path with a space, and pass the Defender scan? Does 9.2's saving without a second process [V9] do better?
3. **Memory on the M1:** empty, with 10,000 and 1,000,000 values, and while it saves. The target when empty is no more than PostgreSQL's 11 to 26 MB.
4. **Battery:** wake-ups per second and CPU while idle, at `hz 10` and `hz 1`, and what `hz 1` breaks.
5. **Full:** with 128 MB reached, are waiting jobs kept, and what does Laravel show when nothing can be removed?
6. **After a crash:** what is lost after SIGKILL, and does it start again from its file?
7. **Laravel,** on PHP 8.3 to 8.6: cache, queue, delayed jobs, sessions and Horizon; two projects with the same `APP_NAME` and different prefixes; `cache:clear`.
8. **The names:** do the rules for kind and site hold for a new Laravel project and an older one?

**Go or no-go after C1:**

- If macOS or Linux fails, the phase stops before any Devid code.
- If only Windows fails, it ships without Windows, and the database release stops expecting that archive.
- If it wakes too often even at `hz 1`, the owner decides whether it stays on with the daemon.

## Milestones

| # | Milestone | Done when |
|---|---|---|
| C1 | **Spike:** the builds, Windows, memory, battery and Laravel | the answers are in this doc, and D-073 is confirmed or changed to match them |
| C2 | **The builds** in `devid-binaries`, with the weekly check for new versions | `db-latest` has Valkey for every platform C1 allows; every archive passed its smoke test on its own system and in the Linux containers |
| C3 | **The daemon, the CLI, the TUI and `devid mcp`:** the server, its port, memory limit, `db env`, doctor, updates and uninstall | unit and CLI tests; the end-to-end test passes on macOS, Ubuntu, Arch and Windows, with another server on 6379; an update from 0.28.0 starts nothing |
| C4 | **The viewer and `devid new --valkey`** | the owner approved the board first and then tried the page; tests cover each kind of value, a million values, binary names and a deletion |
| C5 | **Docs and release:** the README, PROJECT_CONTEXT, the guide in English and Indonesian, an rc and the release | the rc passes on the owner's M1 next to DBngin, on a Linux VM and on the Windows VPS |

- **The release** is planned as 0.29.0, on every system C1 allows at once. It also carries the on-demand fix (devid#270), unless that goes out earlier.
- **The board** can be drawn while C2 and C3 are built, since it does not depend on them.
- **CLAUDE.md** names Devid's databases. It changes with the release, and only with the owner's OK.

## Questions for the owner

Answered on 2026-12-30; see "Owner's answers".

1. **Series:** only 9.1? *Recommended: yes. 9.2 is six weeks old, and 9.1 gets fixes until 2029.*
2. **Windows:** build it ourselves with MSYS2, and ship macOS and Linux first if that fails? *Recommended: yes. There is no official Windows build, and every other option is closed, outdated or a different server.*
3. **Memory:** at most 128 MB, removing what has an end date first? *Recommended: yes. It is plenty for local projects and safe on 8 GB, and it can be changed.*
4. **Saving to disk:** within 5 minutes of a change and at every stop? *Recommended: yes. A power cut can lose the last 5 minutes.*
5. **No accounts or password?** *Recommended: yes. It answers only to this computer, as MySQL's `root` does.*
6. **Place in the app:** a fifth tab on Databases with a Browse button, or a page of its own like Mail? *Recommended: the fifth tab. The board can show both.*
7. **`devid new`:** a Valkey option for Laravel, off by default? *Recommended: yes.*

## Owner's answers (2026-12-30)

"Setuju semua saran, teruskan ke sesi Phase 22", for all seven recommendations:

1. **Series:** Valkey 9.1 only.
2. **Windows:** built by us with MSYS2. If that fails, macOS and Linux ship first.
3. **Memory:** at most 128 MB, which can be changed. When it is full, what has an end date goes first.
4. **Saving to disk:** within 5 minutes of a change and at every stop.
5. **Accounts:** none, and no password.
6. **Place in the app:** a fifth tab on Databases. The board may show both places.
7. **`devid new`:** a Valkey option for Laravel, off by default.

The board itself is still to be drawn and approved (D-026).

## Not in this phase

- **Redis itself.** Since Redis 8 it may be used under the AGPL [R1], so the license alone would not rule it out. But its minor series get fixes for months rather than years [R2], and Laravel needs nothing that Valkey lacks.
- **In the viewer:** editing values, deleting many at once, live updates, and servers that are not Devid's.
- **More servers:** several Valkeys at once, a cluster, TLS, modules such as search and JSON, and importing another Redis' data.
- **Ready-made settings for Symfony and WordPress.** Both can use the server by hand, and the guide shows how.
- **Starting it on demand** (D-061).

## Sources

Read on 2026-12-30.

- **Valkey**
  - [V1] Releases: <https://github.com/valkey-io/valkey/releases>
  - [V2] Release and support policy: <https://valkey.io/topics/releases/>
  - [V3] License: <https://github.com/valkey-io/valkey/blob/unstable/COPYING>
  - [V4] Release notes of 9.2: <https://github.com/valkey-io/valkey/blob/9.2/00-RELEASENOTES>
  - [V5] Downloads: <https://valkey.io/download/>; the sizes are those of the archives there
  - [V6] Introduction: <https://valkey.io/topics/introduction/>
  - [V7] Checksums: <https://github.com/valkey-io/valkey-hashes>
  - [V8] FAQ (memory, saving): <https://valkey.io/topics/faq/>
  - [V9] The settings file (`maxmemory-policy`, `stop-writes-on-bgsave-error`, `hz`, and 9.2's `forkless-policy`): <https://github.com/valkey-io/valkey/blob/9.2/valkey.conf>
  - [V10] Default save times, in `src/server.c` of 9.1: <https://github.com/valkey-io/valkey/blob/9.1/src/server.c>; how saving works: <https://valkey.io/topics/persistence/>
  - [V11] The check for `POST` and `Host:`, in the same `src/server.c`
- **Packages:** [B1] Homebrew: <https://formulae.brew.sh/formula/valkey>. [A1] Arch: <https://archlinux.org/packages/extra/x86_64/valkey/>
- **Windows**
  - [W1] The request: <https://github.com/valkey-io/valkey/issues/92>; the pull request: <https://github.com/valkey-io/valkey/pull/3427>
  - [W2] <https://github.com/valkey-windows/valkey-windows>
  - [W3] Cygwin's license, on which MSYS2's runtime is based: <https://cygwin.com/licensing.html>
  - [W4] A crash and an alarm in a similar project for Redis: <https://github.com/redis-windows/redis-windows/issues/85> and <https://github.com/redis-windows/redis-windows/issues/67>; 9.2 not starting: <https://github.com/valkey-windows/valkey-windows/pull/6>
  - [W5] <https://github.com/SamuelMarks/valkey-windows>
  - [W6] Garnet: <https://github.com/microsoft/garnet>; its defaults: <https://github.com/microsoft/garnet/blob/main/libs/host/defaults.conf>
  - [W7] Memurai: <https://docs.memurai.com/en/config-license>
  - [W8] <https://github.com/tporadowski/redis/releases>
- **Laravel, phpredis and Herd**
  - [L1] `.env.example` and `config/`: <https://github.com/laravel/laravel>
  - [L2] The queue: <https://github.com/laravel/framework/blob/HEAD/src/Illuminate/Queue/RedisQueue.php>
  - [L3] The cache's `flush()` and the sessions: `Cache/RedisStore.php`, `Session/SessionManager.php` and `Session/Store.php` in the same repository
  - [P1] <https://github.com/phpredis/phpredis>; its own tests use Valkey 8.1.3
  - [H1] <https://herd.laravel.com/docs/windows/herd-pro-services/service-versions>
- **Redis:** [R1] <https://github.com/redis/redis/blob/unstable/LICENSE.txt>. [R2] <https://endoflife.date/redis>
