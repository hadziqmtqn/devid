# Phase 22 Plan: Valkey, and a simple viewer of what is in it

> Scope: Valkey, a server compatible with Redis, as Devid's fifth server for projects on macOS, Linux and Windows, in the daemon, the CLI, the TUI, `devid new` and `devid mcp`, and a viewer of its contents in the desktop app for people without technical knowledge (D-073)
> Verified against: 2026-12-30 (Devid main f4be76e; Valkey's releases, release policy, docs and the source of 9.1.5 and 9.2.2; Laravel's and phpredis's default branches; the Windows builds and alternatives named below). The plan was read from those, not run; what was run since is in "C1 results" (2026-12-30: the owner's M1, GitHub's runners for macOS, Linux and Windows, and the Windows VPS)
> Status: accepted 2026-12-30 (D-073), with the owner's answers in "Owner's answers". C1, the spike, passed on macOS, Linux and Windows on 2026-12-30 ("C1 results"). C2, the builds, is done: `db-latest` has Valkey since 2026-12-31 ("C2 results"). C3, the server in the daemon, the CLI, the TUI and `devid mcp`, is built ("C3 results"). C4, the viewer and `devid new --valkey`, is built to the board that the owner approved, and was merged on 2026-12-31 ("C4 results"). C5, the guide, 0.29.0-rc.1 and the release, is under way ("C5"). No full release has any of it yet

## Why

- **It is next in line.** On 2026-12-28 the owner asked about Redis, and then for a GUI that ordinary people can follow. Phase 21 left both to a phase of their own.
- **Laravel uses Redis for three things:** its cache, its queue and its sessions. A new Laravel project keeps all three in its database, and `.env.example` already has the `REDIS_*` lines [L1].
- **Devid's PHP is ready for it.** phpredis is in every Devid PHP, compiled in on macOS and Linux and as a DLL on Windows, and its README names Valkey as supported [P1].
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
| RAM, empty | **2.9 MB on the M1,** 2 to 8 MB elsewhere (C1). For comparison, Devid's PostgreSQL idles at 11 to 26 MB and MySQL at 175 to 225 MB (D-061) | off until started |
| RAM, in use | about 150 MB of data for a million small values (C1); Valkey's FAQ says 85 [V8] | **at most 128 MB** of data, which can be changed |
| When it is full | by default every write then fails [V9] | what has an end date goes first, least recently used first (`volatile-lru`). Waiting jobs have none, so they are never removed |
| While saving | a second process shares the memory; only what changes meanwhile is copied [V8] | in the worst case up to twice the data, for a moment. On Windows always, for about a second at the limit (C1) |
| Saved to disk | by default after an hour if one thing changed, sooner after many changes [V10] | **within 5 minutes of a change, and at every stop.** An idle server writes nothing |
| If a save fails | by default the server then refuses every write | writes go on, and `devid doctor` and the app show it |
| Battery | it wakes at least 10 times a second even when idle (`hz 10`) [V9] | **`hz 1`:** once a second (C1) |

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
  HORIZON_PREFIX=blog:horizon:
  # Remove the # to use Valkey for the cache, the queue or the sessions:
  # CACHE_STORE=redis
  # QUEUE_CONNECTION=redis
  # SESSION_DRIVER=redis
  ```

- **`HORIZON_PREFIX`** is there because Horizon does not use `REDIS_PREFIX` (C1). A project without Horizon ignores it.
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

- **Kind and site come from the name.** Laravel's queues start with `queues:`, its cache has a prefix of its own, and a session is a name in database 0 with exactly 40 letters and digits after that prefix [L2], [L3], as C1 found. The site is what `REDIS_PREFIX` says. What does not match is "Other", never a guess. **Details** always shows the real name, type and database number.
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

## C1 results (2026-12-30)

**Go on macOS, Linux and Windows.** Run on the owner's M1 (macOS 27.3), on GitHub's runners (macOS 15 on both chips, Ubuntu 24.04, Windows Server 2025, and Ubuntu 22.04, Debian 12 and Arch in containers) and on the Windows VPS. The scripts are in `spike/valkey/`, the jobs in `.github/workflows/spike-valkey.yml` (runs 52774249335, 52775005669 and 52776872568). Nothing was published, and on the M1 and the VPS everything stayed in a folder and on ports of its own.

**What C1 changes in the plan:**

| Finding | For |
|---|---|
| `hz 1` wakes once a second instead of 10 to 12 times, and Laravel does not notice | C3: Devid sets `hz 1` |
| Horizon ignores `REDIS_PREFIX`, so two projects called "Laravel" share one Horizon dashboard | C3: `db env` adds `HORIZON_PREFIX` |
| A session is a name in database 0 with exactly 40 letters and digits after the cache's prefix. "Ends in 40" also fits rate limits, tagged values and scheduler locks | C4: the rule for the kind |
| Valkey does not start from a damaged `dump.rdb` | C3: `devid doctor` and the app say so, and name the file |
| A kill during a save can leave a `temp-*.rdb` behind for good | C3: Devid deletes those before it starts Valkey, which also keeps an orphaned save from replacing a newer file |
| When only jobs are left in a full server, every write fails, and a page with a session answers HTTP 500 | C3 and C4: say it before that, and how to raise the limit |
| On Windows a save copies all the memory, for about a second at 128 MB | C3: nothing to build; the guide names it |
| On Windows Valkey asks for 10,000 connections and logs that it cannot have them | C3: a lower `maxclients`, tried there |
| On Windows Lua's two entry points must be exported from the program: Valkey looks both up by name, one at the start and one at a stop | C2: `build-valkey.sh` |

1. **The builds** work everywhere, without a change to Valkey's source except on Windows (2).

   | Valkey 9.1.5 | Build | Server | Archive | Needs |
   |---|---|---|---|---|
   | macOS, Apple silicon | 12 s on the M1 | 2.6 MB | 1.3 MB | macOS 12 |
   | macOS, Intel | 47 to 53 s | 2.7 MB | 1.4 MB | macOS 12 |
   | Linux | 59 s | 3.3 MB | 1.8 MB | glibc 2.17 |
   | Windows | 38 to 45 s | 2.4 MB, and 3.5 MB for two DLLs | 2.6 MB | nothing else |

   - macOS 12 is what the programs declare. No Mac with macOS 12 was at hand to run them.
   - On Linux both programs also start on an emulated Nehalem (2008) and Conroe (2006). zig lacks GCC's table of processors, so the build links `libgcc.a` for it.
2. **Windows:** 9.1 built with MSYS2 starts in session 0 from a task without a password, as Devid's daemon runs (D-068). It saves with 128 MB of data, takes a path with a space, and keeps its data at a stop and after a kill.
   - **Defender** finds nothing in the four files, with its cloud off, as it is on the runner. On the VPS its real-time protection was on, and it raised nothing while Valkey ran. Smart App Control was not tried.
   - **A save doubles the memory** for a moment, since MSYS2 copies the process: 278 MB in all at the limit, for 0.5 to 1.3 seconds. On the VPS, with 2 processors and 2 GB, 96 MB of data became 192 MB for 2 to 3 seconds.
   - **9.2 with its saving without a second process** does better: 140 MB in all, and 1.2 seconds. That is a reason to move to 9.2 once it has settled, and not enough to take it now: its last patch releases fixed crashes in exactly that part.
   - **`-O0`,** which others use against a crash, was not needed: `-O2` passed the same checks.
   - **Five hours of a worker** passed on the runner, twice with 9.1 and twice with 9.2. A small client stood in for Laravel's worker: it put jobs in the queue, took them out again and wrote to the cache, with 80,000 cache values in the server and a save every minute.

     | Five hours | Jobs | Saves | Failures | Memory between saves | Slowest save | Longest job |
     |---|---|---|---|---|---|---|
     | 9.1.5, first run | 352,617 | 299 | 0 | 95 MB throughout | 0.8 s | 54 ms |
     | 9.1.5, second run | 353,118 | 299 | 0 | 95 MB throughout | 1.6 s | 30 ms |
     | 9.2.2 | 353,533 | 298 | 0 | 95 MB throughout | 1.0 s | 18 ms |
     | 9.2.2, saving without a second process | 348,422 | 296 | 0 | 96 MB throughout | 1.9 s | 36 ms |

     The number of open handles did not grow either. After the five hours each server stopped in 0.3 to 0.5 seconds with exit code 0, and was back in 0.5 seconds with all 80,000 values.
3. **Memory:** empty it takes 2.9 MB on the M1, far below the target of 11 to 26 MB.

   | In all | M1 | Mac, Intel | Linux | Windows |
   |---|---|---|---|---|
   | Empty | 2.9 MB | 1.9 MB | 4.3 MB | 7.9 MB |
   | 10,000 values of 40 letters | 4.9 MB | 3.9 MB | 6.0 MB | 9.6 MB |
   | 1,000,000 values | 182 MB | 166 MB | 153 MB | 180 MB |
   | Full, at 128 MB of data | 133 MB | 146 MB | 141 MB | 139 MB |
   | Full, while it saves | 261 MB (see below) | 285 MB (see below) | 146 to 186 MB | 278 MB |

   - **A million values take 150 MB of data,** not the 85 MB of Valkey's FAQ, so 128 MB holds about 850,000 of them.
   - **While it saves,** Linux counts the shared memory once: 146 MB, and 186 MB when much is written meanwhile. The figures for macOS add up both processes, and may count what they share twice. How much a Mac really needs then is not settled.
   - A save at the limit takes 0.2 seconds on the M1. Three seconds after a million values were deleted it still held 3 to 96 MB on Macs, 114 MB on Linux and 132 MB on Windows. A restart frees that.
4. **Battery:** idle, it writes nothing to the disk.

   | Idle on the M1 | Wake-ups per second | CPU per second |
   |---|---|---|
   | `hz 10`, Valkey's default | 11.5 | 1.49 ms |
   | **`hz 1`** | **1.0** | **0.24 ms** |

   - **What `hz 1` costs:** a stop takes 1 second instead of 0.1, except on Windows. Values past their time are gone for readers at once, but their memory is freed after 2 to 15 seconds instead of about 1. A command that waits with a limit of 1 second returns after up to 2. Laravel's worker does not wait that way by default (`block_for` is null).
   - One change is saved by itself after 301 seconds, and with no more changes nothing is written.
5. **Full:** 300 MB of cache went into 128 MB. Every waiting and delayed job and everything without an end date was kept, about 189,000 cache values were removed, and nothing failed.
   - When only jobs are left, writes fail with `OOM command not allowed when used memory > 'maxmemory'`. Laravel shows it as a `RedisException`, for the cache too, and a page with a session as HTTP 500. Workers still read and take jobs, so it recovers by itself.
   - A higher limit works at once, without a restart.
   - **When Valkey is off,** Laravel says "Connection refused", such a page is HTTP 500, and a running `queue:work` ends with 1.
6. **After a kill** it starts at once (0.5 seconds on Windows) with everything up to the last save, and without what came later. Killed during a save, it also starts from the last finished one. The saving process then lives on: a short save it finishes by itself, but a longer one it gives up after about a second, when it cannot report to the server any more. In 2 of 28 tries on the runners that left a `temp-*.rdb` of up to 9 MB, which Valkey never deletes. From a cut-off `dump.rdb` it does not start and ends with 1.
7. **Laravel** 13 passes on PHP 8.3 to 8.6, on macOS with both chips, Linux and Windows: the cache, locks, tags, the queue, delayed and failing jobs, sessions and rate limits. Horizon passes on macOS and Linux; it does not run on Windows.
   - **Two projects with the same `APP_NAME`** stay apart with a `REDIS_PREFIX` each. Without it, one project's worker ran the other's job, as the plan feared.
   - **`cache:clear`** in one project empties the other's cache too. Jobs and sessions stay.
   - **Horizon** ran 10 of 10 jobs in the right project, but keeps its own data under `laravel_horizon:` for everyone. With `HORIZON_PREFIX=blog:horizon:` the projects are apart.
   - **Laravel 10** passes as well, except for emptying a tag: it begins its scan with "0", which phpredis 6.1 and newer take for the end. That happens with every server, and Laravel 13 handles it.
8. **The names:** every name of a new project and of a Laravel 10 project got its site and kind, on every system, with the rule for sessions above. Two things for the board:
   - **Horizon's names** are many, and would all be "Other".
   - **Laravel's own helpers** look odd in a list: rate limits and tags have names like `5c785c03…`, and a queue has a second list, `queues:default:notify`.

**D-073 holds,** with `hz 1` and `HORIZON_PREFIX` added.

**Not checked:** a Mac with macOS 12, Smart App Control, Windows on an old processor, and Defender with its cloud on for a file straight from the internet.

## C2 results (2026-12-31)

**Valkey 9.1.5 is in Devid's database release on every platform.** devid-binaries#37 was merged on 2026-12-31 (main 8a7d579) with the owner's word, and `db-latest` moved from db-2026.12.27-27 to db-2026.12.31-31. No released Devid offers it.

1. **One script for every system,** `scripts/build-valkey.sh`. On Windows `scripts/windows-db.py valkey 9.1` starts it in MSYS2.

   | Valkey 9.1.5 | Build and smoke test | Server | Archive | Needs |
   |---|---|---|---|---|
   | macOS, Apple silicon | 27 s | 2.6 MB | 1.3 MB | macOS 12 |
   | macOS, Intel | 67 s | 2.7 MB | 1.4 MB | macOS 12 |
   | Linux | 50 s | 3.3 MB | 1.8 MB | glibc 2.17 |
   | Windows | 68 s, with MSYS2's update | 2.4 MB, and 3.4 MB for one DLL | 2.5 MB | nothing else |

   - **One DLL on Windows instead of C1's two:** `msys-2.0.dll`. libgcc is linked into the programs.
   - **Its license** is the LGPL-3, with an exception for programs that link it. The archive carries that license and the GPL-3, and `BUILDINFO` names the exact source package at MSYS2. The build stops if that package is not there.
   - **zig,** for the old glibc on Linux, is pinned in `db/versions.json` with a SHA-256, like Valkey's source.
2. **The smoke test** starts Valkey with Devid's settings in a folder with a space. It writes, runs a Lua script, saves in the background, stops (SIGTERM, or `SHUTDOWN` on Windows) and starts again, and everything must be back. The Linux archive passes it again in Arch, Debian 12 and Ubuntu 22.04, and the Apple silicon build passed it on the owner's M1.
3. **Defender is part of the release:** it scans the three Windows files with its newest signatures, and a release stops if it reports one. It found nothing, with its cloud off, as in C1.
4. **New versions:** the Monday check compares the pin with Valkey's own list of checksums. It prints the new version of a series with the SHA-256 to pin, and names a newer series. On 2026-12-31 that was 9.2.2, and 9.1.5 was still the newest 9.1.
   - **A Valkey fix costs a whole database release:** the workflow builds every engine on the pull request and again after the merge, mostly waiting for macOS runners.
5. **An older Devid with the new manifest:** Devid 0.28.0, in a home of its own on the owner's M1, lists the same engines as before and answers `devid db start valkey` with "unknown database". Older ones, back to 0.21.0, look engines up by name in the same way (read in their code, not run this time; Phase 20 ran 0.21.0 and 0.26.0 when MariaDB was added).
6. **For C3:** on Windows `--dir` was tested with forward slashes only (`C:/Users/…`), and `msys-2.0.dll` must stay beside the programs.

**The release, db-2026.12.31-31:**
- **It has what the pull request tested, built again from the same files:** 56 archives and the sources, each with the SHA-256 that the manifest and `checksums.txt` give. The other engines have the versions they had, so nobody is offered an update for them.
- **It took one attempt** (run 52888273321, 34 minutes; the pull request's run took 38).
- **Tried from the release on the owner's M1:** Valkey for Apple silicon passes the smoke test, and Devid 0.28.0 behaves as in 5.
- **`db-latest` can lag behind:** for two to three minutes after the release, GitHub's public address still gave the manifest before it, from a cache. Nothing breaks meanwhile, since the old manifest points at the old release.

## C3 results (2026-12-31)

**Valkey runs in the daemon, the CLI, the TUI and `devid mcp`:** `devid db start|stop|port|env|memory|remove valkey`, or `redis` for the same, `devid update`, the doctor and uninstall. It is in no release yet. Updates and uninstall work per engine and needed no code.

1. **Ready means it answers a command.** Valkey listens before it has read its saved data, and it ends if it cannot read it. So the daemon counts it as starting until `PING` gets `PONG` (`Spec.ready_pong`). A stop signal works at any moment, unlike MariaDB's.
2. **The memory limit** is in `~/.devid/run/valkey.conf`, which Valkey reads when it starts, and not among its arguments, since a service whose arguments change is restarted. A running server gets the new limit through its own protocol. Devid takes 32 to 8192 MB.
3. **What a kill leaves:** the `temp-*.rdb` files of a save that was cut off are deleted before each start, and only then, since a running server may be writing one.
4. **Data it cannot read:** `devid db start valkey`, the doctor and the TUI name the `dump.rdb` and say how to go on without it.
5. **Two warnings,** in `devid db`, the doctor and `devid mcp`'s `databases`:
   - the last save failed. Valkey goes on taking changes, and tries again by itself;
   - the memory is at least 90 % full, and less than a tenth of the limit can be removed. A full cache is normal and gives no warning; a full queue does, before its writes start to fail.
   - **They are asked for only there.** `devid status` runs every few seconds while the app or the TUI is open, so it sends Valkey nothing.
6. **On Windows** the daemon stops it with `SHUTDOWN` on its port, after a look at which program holds that port, so it can never stop somebody else's Redis. `maxclients` is 1000 there, which MSYS2 can give.
   - **It writes its log itself there** (`--logfile`). MSYS2 drops what a program prints to a file that is open only for appending, which is how the daemon opens a service's log, so `valkey.log` stayed empty and Devid could not say why Valkey did not start. The first CI run found it. For the same reason Devid recognizes damaged data only by lines that Valkey logs itself, on every system. That was tried with seven kinds of damage.
7. **`.env` lines** are a site's: the named one, or the one of the current folder. In `devid mcp`, `db_env` has a `site` for that.
8. **`valkey-cli`** goes to Devid's port unless it is told where to go. `redis-cli` is not touched.
9. **The TUI** has the server with its switch, its port, its memory limit and a site's `.env` lines to copy. Its menu has no Accounts and no New database.
10. **The app** leaves Valkey out of its Databases page until its tab comes with C4. Its menu-bar icon already lists a Valkey that runs.
11. **An update starts nothing.** A copy of the installed 0.28.0 ran on a home of its own, then this build on the same home: Valkey is off, nothing was downloaded, and `config.toml` was the same. Going back to 0.28.0 with Valkey on works too: it leaves Valkey alone and keeps its settings.

**Checked on the owner's M1,** in throwaway homes and on ports of their own, without touching DBngin's servers:
- **All tests,** with a stand-in for Valkey, and Clippy for macOS and Windows. The Windows stand-in only runs in CI.
- **`scripts/db-e2e.sh`** with the released Valkey 9.1.5, MariaDB and PostgreSQL. For Valkey: another server on 6379, the settings, the memory limit with the same process, both cases of a full memory, a kill, a cut-off `dump.rdb`, a restart of the daemon, and stops while it starts. It takes 13 seconds for Valkey alone.
- **By hand:** Devid's PHP 8.5 with phpredis and the `.env` lines, `devid mcp` with the real server, and the doctor with a save that failed and then one that worked.

**Checked in CI** (devid#274, 2026-12-31, run 52905103890): every job passed.
- **`db-e2e.sh`** ran all five engines on macOS, Ubuntu and Arch.
- **`windows-e2e.ps1`** ran Valkey on Windows: next to another server on 6379, PHP through the `.env` lines, a new limit, a stop, a cut-off `dump.rdb`, a kill, a restart of the daemon and a sign-out. Its first two runs failed at the cut-off file, which led to 6's fixes.
- **Not tried there:** a Windows user name with letters outside ASCII, and phpredis with Devid's own server. C1 tried phpredis on Windows with a Valkey it started itself.

## C4 results (2026-12-31)

**The app has a Valkey tab and the viewer, and `devid new laravel --valkey` works** in the CLI, the TUI, `devid mcp` and the app. The owner approved the board, the canvas page "Fase 22: Valkey", as it was. None of it is in a release yet.

1. **Three requests,** in `valkey_view.rs`: `valkey_browse`, `valkey_read` and `valkey_delete`. The daemon decides the kind and the site, so the app only draws them. A name travels as hex, since it may hold any bytes.
2. **A step of the list ends at 200 names or half a second,** and gives a place to go on from. SCAN answers in batches, so a step may have a few more than 200.
3. **PHP's own format** is read by `readable.rs`, which makes no objects. It stops at the first 100 rows of a table and at 64 KB of a value, and says so. What it cannot read is shown as "Data that cannot be shown as text".
4. **A queue is one row,** made of Laravel's four names for it. Its jobs are listed as Running, Waiting and Later. One job can be deleted while it waits; a running one cannot, since a worker has it already, and a whole queue cannot either.
5. **Laravel's coded names** (rate limits, tags and locks) and Horizon's own data are folded. A search shows them.
6. **When the app asks Valkey something:**
   - on the tab: how full it is, when the tab opens and every 10 seconds after that;
   - in the viewer: when it opens, on Refresh, for more names, for the name that is picked and after a deletion. The time left counts down in the page.
7. **`devid new laravel --valkey`** starts Valkey first, with a download if it is not there. A project it cannot have it for is not made. The checkbox in the app says which of these will happen.

**What differs from the board,** each time because the board said more than Devid can know:
- A running job shows which try it is and when it was added. Laravel does not store when it started.
- The warning about a full memory names what stays: waiting jobs, and values without an end date. The board blamed the jobs alone.
- The site filter offers every site until the whole list is loaded, and then only those with something in it.
- The first start says "port 6379 or the next free one", as for the other engines.

**Checked on the owner's M1,** in throwaway homes and on ports of their own:
- **All tests** of the daemon, the CLI and the app. The app's page test covers the tab, each kind of value, the folds, a search, the questions before a deletion, a name that ends while it is open, and the checkbox.
- **`scripts/valkey-view.py`,** which `db-e2e.sh` now runs against the real Valkey 9.1.5: each kind of value, a name of any bytes, the deletion of one name and of one job, and that no value is in a log. With a million names, a page took 9 ms, a search through all of them 0.4 seconds in one step, and another client waited at most 0.3 ms meanwhile.
- **`scripts/new-e2e.sh laravel-valkey`,** new: a real Laravel 13 keeps its session, a cached list and a job in Valkey, and `queue:work` runs that job.
- **By hand,** the app's page with this daemon, in Chromium and in macOS's WebKit, light and dark, also at 860 by 560: a project made with the checkbox, its cache, session and queue in the viewer, deletions, another port, a new limit, and Valkey off.
- **The built app:** the owner had a test copy of it from 2026-12-31, with a home, a daemon and sample data of its own, and then gave the word to merge devid#275.
- **Not tried yet:** the page on Linux and Windows.

**Checked in CI** (devid#275, 2026-12-31): every job passed. `valkey-view.py` ran on macOS, Ubuntu and Arch, and `new-e2e.sh laravel-valkey` on macOS and Ubuntu.

## C5: the guide, the rc and the release

**The guide** is a pull request in `devid-site`, in English and Indonesian: a page for Valkey, the pages that list Devid's databases, `--valkey` on the New project page, the landing page's copy of the app, and 0.29 on the roadmap. The site is live, so it is merged with 0.29.0 and not before. The README changes in the 0.29.0 pull request for the same reason.

**0.29.0-rc.1** comes first, as a pre-release: `devid-latest`, `devid self-update` and every install stay on 0.28.0. Its release run is the first to try Valkey on an Intel Mac with Devid (`db-e2e.sh` in `release.yml`).

**On the owner's M1 next to DBngin, on one Linux VM and on the Windows VPS,** with a record of the machine before and after:

1. rc.1 goes over the installed 0.28.0 with `DEVID_VERSION=0.29.0-rc.1`. `devid doctor` says "all good". Sites, settings, databases and accounts are as before, and Valkey is off with nothing downloaded.
2. `devid db start valkey` takes 6379, or the next free port next to another server. `devid db env valkey <site>`, `devid db memory valkey` and `valkey-cli` answer, and DBngin's servers keep their processes.
3. `devid new laravel <name> --valkey`: the page, a value in the cache, a session, and a job that `queue:work` runs.
4. The app: the Valkey tab, Browse, a search, each kind of value and both deletions. On Linux and Windows this is the page's first try.
5. A stop, a restart of the daemon and a restart of the computer: what was in Valkey is back.
6. On Windows: Defender with its cloud on, for the files straight from the release, and phpredis with Devid's own server.
7. An on-demand site keeps its setting while its folder is away (devid#270, which 0.29.0 also brings).
8. `devid self-update` from rc.1 to 0.29.0 once that is out.

**Then 0.29.0:** its version pull request with the README, the release, the guide, and the closing docs.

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
