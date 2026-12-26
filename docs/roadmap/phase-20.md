# Phase 20 Plan: MariaDB

> Scope: MariaDB as Devid's fourth database engine, next to MySQL, PostgreSQL and MongoDB, on macOS, Linux and Windows, in the daemon, the CLI, the TUI, the app, `devid new` and `devid mcp` (D-071)
> Verified against: 2026-12-26 (Devid 0.26.0, main ee597b7; devid-binaries main 6453bc9; MariaDB's download API; the source of MariaDB 11.8.10; Homebrew's formula for 13.1.2)
> Status: accepted 2026-12-26 as a direction (D-071), with the owner's answers in "Owner's answers". K1, the spike, comes next and confirms or changes the details. Nothing is built, and nothing about MariaDB here has run yet: K1 tests what is marked "K1".

## Why

- **It was asked for.** A MariaDB developer asked the owner on social media whether Devid has MariaDB (2026-12-26). The owner: "jadi ada baiknya disediakan".
- **MariaDB is not MySQL.** Its SQL, system tables and tools have moved apart, so an app that runs on MariaDB in production is best developed on it. Laravel has had a `mariadb` connection of its own next to `mysql` since Laravel 11.
- **Intel Macs gain a maintained server.** Oracle stopped building MySQL for them after 8.4.11 and 9.7.4 (D-058), so Devid's MySQL gets no more fixes there. A MariaDB that Devid builds would.
- **Phase 14 did the hard part.** The supervisor, ports, accounts, updates, uninstall and every interface already work per engine.

## Where things stand

### What MariaDB publishes

From its download API on 2026-12-26, each file with a SHA-256:

| Series | Newest | Supported until | Linux x86_64 | Windows x64 | macOS | Source |
|---|---|---|---|---|---|---|
| 12.3 LTS | 12.3.4 | 2029-06-12 | 456 MB | 107 MB | none | 232 MB |
| 11.8 LTS | 11.8.10 | 2028-06-04 | 413 MB | 99 MB | none | 231 MB |
| 11.4 LTS | 11.4.14 | 2029-05-29 | 360 MB | 97 MB | none | 230 MB |

- 10.11 LTS, the oldest series still supported (until 2028-02-16), was not checked further.
- **There is no macOS build,** for Apple silicon or Intel. MariaDB's docs point to Homebrew, which Devid does not use (D-001).
- **Homebrew builds it for Apple silicon only.** Its bottles for 13.1, 11.8 and 11.4 cover arm64 macOS and Linux, none of them Intel macOS. So a macOS build works in general, and an Intel one is ours to prove.
- **The Linux archive is about five times the size** of what Devid ships for MySQL (80 to 91 MB). What makes it so large is not checked yet (K1).
- **The license** is GPL-2.0-only. The archives must carry it, and for a build of our own the source and the build script must be named.

### What Devid has

- **The code is per engine.** `Engine` in `crates/daemon/src/db.rs` has three values, and the compiler points at most of the places a fourth one needs. Written out by hand are the engine list in `mcp/tools.rs`, `DB_ENGINES` and `DB_CLIENT` in the app's `app.js`, and the database choices in `newproject.rs`.
- **An older Devid is not disturbed.** It reads the database release's manifest by engine name and skips an unknown `[databases.<name>]` in `config.toml`. So the new builds can be published before a Devid that knows them, and going back to an older Devid leaves MariaDB's data alone.
- **`devid-binaries`** mirrors MySQL's official builds (`mirror-mysql.sh`, `windows-db.py`) and builds PostgreSQL from source on macOS and Linux (`build-postgres.sh`). MariaDB needs both ways.

### Where MariaDB differs from Devid's MySQL

Read in the source of 11.8.10; K1 confirms each one on a running server.

| Subject | MySQL in Devid | MariaDB |
|---|---|---|
| Setting up the data | `mysqld --initialize-insecure` | `mariadb-install-db`, a shell script on macOS and Linux and a program with other options on Windows |
| `root` without a password | from that same option | only with `--auth-root-authentication-method=normal`, since the default signs `root` in through the socket. It then makes `root` for `localhost`, `127.0.0.1`, `::1` and the computer's own name |
| A `test` database | none | made, unless `--skip-test-db` |
| X Protocol | `--mysqlx=OFF` | does not exist, so the option must not be passed |
| Performance schema | `--performance-schema=OFF` | off by default |
| System accounts | `mysql.*` | also `mariadb.sys`, which the account list must leave out |
| `REVOKE IF EXISTS` (D-065's "may create databases", switched off) | used | not in its grammar, so Devid asks first whether the grant is there |
| Programs | `mysqld`, `mysql`, `mysqldump`, `mysqladmin` | `mariadbd`, `mariadb`, `mariadb-dump`, `mariadb-admin` |
| Clean stop on Windows | `mysqladmin shutdown`, and a named event while Windows ends the session | `mariadb-admin shutdown`; what works while the session ends is open (K1) |

## Proposal (D-071)

- **A fourth engine, not a replacement.** `mariadb` stands next to `mysql`, with a server, a port, data and accounts of its own. Both can run at once.
- **Series:** 11.8 and 12.3, both LTS, with 11.8 as the default. Rolling releases (13.x) stay out, as MySQL's Innovation releases do. Every further series costs two more builds from source on macOS.
- **The builds,** in `devid-binaries`' database release (`db-latest`):
  - **Linux x86_64 and Windows x64:** the official archives, checked against a SHA-256 pinned in `db/versions.json`, repackaged without what a local server does not need (tests, headers, static libraries, debug symbols, the large storage engines). If K1 finds that the size comes from debug symbols inside the programs, they are stripped, and `BUILDINFO` says so, since D-058's mirrors otherwise leave every file as it was.
  - **macOS on Apple silicon and Intel:** built from the official source by a new `build-mariadb.sh`, on GitHub's runner for each, relocatable, for macOS 12 and later as PostgreSQL's build. Left out: Mroonga, Spider, CONNECT, RocksDB, OQGraph, ColumnStore, Galera and the unit tests.
  - **If MariaDB publishes official macOS archives,** they replace our build.
  - **No third-party builds,** for D-058's reason: Devid's downloads would depend on an outside project.
- **Folders:** `~/.devid/db/mariadb-<series>/`, `~/.devid/data/mariadb-<series>/`, `~/.devid/run/mariadb.sock` and `~/.devid/log/mariadb.log`.
- **Port:** 3306 when it is free, else the next free one, chosen at the first start and saved. Whichever of MySQL and MariaDB starts second takes 3307 or later.
- **Settings:** 127.0.0.1 only, no binary log, performance schema off. Off until `devid db start mariadb`, then with the daemon, as the other engines (D-061).
- **Accounts:** as for MySQL. Devid's own account `devid`, `root` without a password from this computer, `devid db user` with generated passwords, and "may create databases" for `<name>_*` (D-065).
- **`.env` lines:** `DB_CONNECTION=mariadb`. The guide says that a Laravel without that connection takes `mysql` with the same lines.
- **Terminal commands:** `mariadb` and `mariadb-dump`. `mysql` and `mysqldump` stay MySQL's, so nobody's command changes its server.
- **`devid new`:** `--db mariadb` for Laravel and Symfony, and MariaDB as a second choice for WordPress. The defaults stay (SQLite; MySQL for WordPress).
- **The interfaces:** `devid db`, the TUI's Databases page, `devid doctor`, a fourth tab on the app's Databases page (see "The Databases page with four engines"), and `mariadb` in `devid mcp`'s database tools.
- **`uninstall --purge`** keeps MariaDB's data too, unless `--delete-databases` is given.
- **DBngin and Homebrew:** Devid never starts, stops or reads their servers, MariaDB's included. It only avoids their ports.

### The Databases page with four engines

The owner allows a second sidebar if four tabs crowd the page. Both were drawn on 2026-12-26 as a static page with the app's own `app.css`, in macOS's WebKit, with every server running and its port shown:

| Window | Four tabs | Second sidebar, as on the Logs page (`.lg-src`) |
|---|---|---|
| 1080 × 680, the default | room to spare: 166 px a tab, for 97 to 125 px of text | fits; the cards are 599 px wide instead of 671 |
| 760 × 520, the smallest | just fit: they need 507 of the 512 px with the usual ports, 528 with five-digit ports, and 336 without ports | the cards shrink to 315 px, and the server's name, chip and buttons run into each other |

- **Four tabs for this phase,** without the port in windows up to 900 px wide, where the Logs and Mail pages change their layout too. The server's card below the tabs shows the port anyway.
- **The second sidebar is the alternative,** if the owner prefers it on seeing K4's page, or when more engines come. Its server card then needs a layout for narrow windows.
- **K4 measures the tabs again** in the real app on Linux and Windows, whose fonts are not macOS's.

### Costs

- **CI time.** MariaDB is a large C++ program, built twice per series (Apple silicon and Intel). D-058 turned down building MySQL for Intel Macs because it takes about an hour; this accepts that kind of cost for an engine with no macOS build at all. The jobs run only when the database scripts or pins change.
- **Upkeep.** MariaDB's fixes reach macOS users only when we build them. `db.py check`, which reports newer versions every week, gains MariaDB.
- **Download and disk.** Two series on four platforms in every database release, and about as much disk as MySQL for whoever installs it.
- **RAM** only while it runs. K1 measures it; the target is no more than MySQL's 175 to 225 MB at idle.

## K1: what the spike must answer

In `devid-binaries`, on a branch, on GitHub's runners, publishing nothing. Nothing heavy is compiled on the owner's M1.

1. **macOS build:** does 11.8.10 build on `macos-15` and `macos-15-intel`, with which options, in how many minutes and at what size? Does the archive run from another folder, linking only `/usr/lib` and `/System`, on macOS 12's target?
2. **What the build fetches:** PCRE2, fmt and the TLS library must be pinned with their SHA-256s, as `build-postgres.sh` pins OpenSSL.
3. **The TLS library:** the wolfSSL in MariaDB's source (`WITH_SSL=bundled`) or our static OpenSSL 3.5? The choice must fit MariaDB's GPL-2.0-only license; what the official Linux and Windows builds use is the guide.
4. **Linux:** what makes the official archive 413 MB, how small a trimmed one gets, and which libraries it lacks on Arch, Debian 12 and Ubuntu 22.04 (MySQL lacked libaio, libnuma and ncurses).
5. **Windows:** the same for the zip, the Visual C++ runtime it needs, `mariadb-install-db.exe`'s options, and a clean stop without a console.
6. **Behavior,** on every platform and both series: each row of the table above; the account actions (add, reset, remove, may create databases); the wrong and the old password refused; `pdo_mysql` from Devid's PHP; `artisan migrate` with `DB_CONNECTION=mariadb`; and a start after SIGKILL.
7. **Memory** at idle, with the defaults and with Devid's settings, measured as in Phase 14's D1.
8. **Moving from MySQL:** does a `mysqldump` of a Laravel database from MySQL 8.4 load into MariaDB, collations included? The guide needs the answer.

**Go or no-go after K1:**
- If Apple silicon cannot be built reliably, the phase stops before any Devid code, and D-071 records why.
- If only Intel fails, or takes longer than a job may, MariaDB ships without it, and Devid says so there, as it does for MongoDB without AVX.

## Milestones

| # | Milestone | Done when |
|---|---|---|
| K1 | **Spike** in `devid-binaries`: the macOS build, the trimmed Linux and Windows archives, and how the server behaves | the answers are in this doc, and D-071 is confirmed or changed to match them |
| K2 | **The builds:** `build-mariadb.sh`, a mirror script, `windows-db.py`, `db.py` (pins, matrix, manifest, weekly check) and `db-smoke.sh` | every archive passes its smoke test on its own runner and in the Arch, Debian 12 and Ubuntu 22.04 containers, and a `db-latest` release carries MariaDB, with an older Devid still working against it |
| K3 | **The daemon, the CLI and the TUI:** the engine, setup, settings, accounts, clients, doctor, updates, uninstall | unit and CLI tests with a fake server; `scripts/db-e2e.sh` and the Windows end-to-end test run MariaDB with the real builds; MySQL and MariaDB run side by side on their own ports |
| K4 | **The app, `devid new` and `devid mcp`** | the owner has seen the fourth tab and added an account on it; `devid new` makes a Laravel, a Symfony and a WordPress site on MariaDB, and the weekly template check covers them |
| K5 | **Docs and release:** the README, CONTRIBUTING, PROJECT_CONTEXT, the guide's `/docs/databases` in English and Indonesian, an rc and the release | the rc passes on the owner's M1 next to DBngin, on a Linux VM and on the Windows VPS, and the owner has tried it |

- **The release** is 0.27.0, the next stable minor after 0.26.0, and it brings MariaDB to macOS, Linux and Windows at once. Fixes that cannot wait for it ship as 0.26.x.
- **K1 and K2 are in `devid-binaries`,** so they can start while Phase 19's last checks and closing docs finish.
- **K5's guide starts after devid-site#30** (the Linux app's guide) is merged, since both change `/docs/databases`.
- **Intel Macs** are checked on GitHub's runner.
- **CLAUDE.md** names Devid's engines too; it changes only with the owner's OK.

## Questions for the owner

Answered on 2026-12-26; see "Owner's answers".

1. **When:** right after Phase 19 closes, before the Node and Bun runtimes that D-060 put in a later phase? *Recommended: yes. Someone asked for this one, and K1 is small enough to stop after.*
2. **Series:** 11.8 (the default) and 12.3? Or 11.4 as well? *Recommended: the two. 11.4 can come when someone needs it.*
3. **macOS:** build it ourselves if MariaDB has no plans for an official build? *Recommended: yes, but ask the developer first, since their answer could save most of K2.*
4. **Intel Macs:** included, as long as the build fits CI? *Recommended: yes. They are where MySQL no longer gets fixes.*
5. **`devid new`:** MariaDB as a choice for Laravel, Symfony and WordPress, with today's defaults? *Recommended: yes.*
6. **The app:** a fourth tab like the other three, shown to you as a screenshot instead of a new design board? *Recommended: a screenshot. Nothing on the page is new except the tab.*

## Owner's answers (2026-12-26)

1. **When:** yes, before the Node and Bun runtimes, and "apakah bisa bersamaan rilis stabil yang akan datang?". It can: 0.26.0 came out the same day, so MariaDB is planned as 0.27.0, the next stable minor.
2. **Series:** agreed, 11.8 (the default) and 12.3.
3. **macOS:** "jika bisa langsung semua OS, bisa?". The goal is one release with MariaDB on every system Devid supports. So Devid's own macOS build does not wait for the developer's answer; official macOS archives can still replace it later. The go or no-go after K1 stands.
4. **Intel Macs:** included, built in CI.
5. **`devid new`:** agreed.
6. **The app:** "jika dirasi tab list horizontal terlalu penuh bisa ubah menjadi second sidebar (alternatif)". Four tabs fit once narrow windows leave out the ports, so they come first, and the second sidebar is the alternative ("The Databases page with four engines").

## Not in this phase

- Moving a MySQL data folder to MariaDB in place. It is a dump and restore, which the guide shows if K1 finds that it works.
- Galera clusters, ColumnStore, and the other storage engines left out above.
- Rolling releases, 10.11, and MariaDB on arm64 Linux (D-057).
- Redis or Valkey, and databases started on demand (D-061).
