# Phase 20 Plan: MariaDB

> Scope: MariaDB as Devid's fourth database engine, next to MySQL, PostgreSQL and MongoDB, on macOS, Linux and Windows, in the daemon, the CLI, the TUI, the app, `devid new` and `devid mcp` (D-071)
> Verified against: 2026-12-26 (Devid 0.26.0, main ee597b7; devid-binaries main 6453bc9; MariaDB's download API; the source of MariaDB 11.8.10; Homebrew's formula for 13.1.2), and 2026-12-27 (the released 0.27.0, main 861e6ba, on the owner's M1, an Ubuntu VM and the Windows VPS)
> Status: done 2026-12-27, released as 0.27.0 on macOS, Linux and Windows at once; the owner's own word on the app's fourth tab is still open. Accepted 2026-12-26 (D-071), with the owner's answers in "Owner's answers". K1, the spike, is done: go, see "K1 results". K2, the builds, is done: `db-latest` has MariaDB since 2026-12-27, see "K2 results". K3, the daemon, the CLI and the TUI, is done: built on 2026-12-27, and its end-to-end tests pass on macOS, Ubuntu, Arch and Windows, see "K3 results". K4, the app, `devid new` and `devid mcp`, was built the same day, see "K4 results". K5, the guide, the rc and the release, is done: rc.1 and then 0.27.0 passed on the owner's M1, an Ubuntu VM and the Windows VPS, see "rc.1 results" and "0.27.0 results".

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

Read in the source of 11.8.10, and confirmed by K1 on running servers of both series.

| Subject | MySQL in Devid | MariaDB |
|---|---|---|
| Setting up the data | `mysqld --initialize-insecure` | `mariadb-install-db`, a shell script on macOS and Linux and a program with other options on Windows. Devid runs `mariadbd --bootstrap` itself instead (K1) |
| `root` without a password | from that same option | only with `--auth-root-authentication-method=normal`, since the default signs `root` in through the socket. It then makes `root` for `localhost`, `127.0.0.1`, `::1` and the computer's own name |
| A `test` database | none | made, unless `--skip-test-db` |
| X Protocol | `--mysqlx=OFF` | does not exist, so the option must not be passed |
| Performance schema | `--performance-schema=OFF` | off by default |
| System accounts | `mysql.*` | also `mariadb.sys`, which the account list must leave out |
| `REVOKE IF EXISTS` (D-065's "may create databases", switched off) | used | not in its grammar, so Devid asks first whether the grant is there |
| Programs | `mysqld`, `mysql`, `mysqldump`, `mysqladmin` | `mariadbd`, `mariadb`, `mariadb-dump`, `mariadb-admin` |
| Clean stop on Windows | `mysqladmin shutdown`, and the event `mysqld<pid>_shutdown` while Windows ends the session | `mariadb-admin shutdown`, and the event `MySQLShutdown<pid>` |
| Temporary files | its own names | a starting server deletes every `#sql*` file in its temporary folder, another server's too, so Devid gives it a folder of its own (K1) |
| Certificate | made once, at the first start | made at every start, which takes seconds, unless the server is given one, so Devid makes one at setup (K1) |
| Ready | when the port answers | a SIGTERM before the server serves connections can hang it, so Devid waits for its greeting (K1, K3) |

## Proposal (D-071)

- **A fourth engine, not a replacement.** `mariadb` stands next to `mysql`, with a server, a port, data and accounts of its own. Both can run at once.
- **Series:** 11.8 and 12.3, both LTS, with 11.8 as the default. Rolling releases (13.x) stay out, as MySQL's Innovation releases do. Every further series costs two more builds from source on macOS.
- **The builds,** in `devid-binaries`' database release (`db-latest`):
  - **Linux x86_64 and Windows x64:** the official archives, checked against a SHA-256 pinned in `db/versions.json`, repackaged without what a local server does not need (tests, headers, static libraries, debug symbols, the large storage engines). The Linux programs are stripped, since most of their size is debug symbols (K1), and `BUILDINFO` says so, since D-058's mirrors otherwise leave every file as it was.
  - **macOS on Apple silicon and Intel:** built from the official source by a new `build-mariadb.sh`, on GitHub's runner for each, relocatable, for macOS 12 and later as PostgreSQL's build. Left out: Mroonga, Spider, CONNECT, RocksDB, OQGraph, ColumnStore, Galera and the unit tests. The server uses the wolfSSL in MariaDB's source, and the client programs a static GnuTLS, as in MariaDB's own Linux archives (K1).
  - **If MariaDB publishes official macOS archives,** they replace our build.
  - **No third-party builds,** for D-058's reason: Devid's downloads would depend on an outside project.
- **Folders:** `~/.devid/db/mariadb-<series>/`, `~/.devid/data/mariadb-<series>/`, `~/.devid/run/mariadb.sock` and `~/.devid/log/mariadb.log`.
- **Port:** 3306 when it is free, else the next free one, chosen at the first start and saved. Whichever of MySQL and MariaDB starts second takes 3307 or later.
- **Settings:** 127.0.0.1 only, no binary log, performance schema off, and a certificate and a temporary folder of its own. Off until `devid db start mariadb`, then with the daemon, as the other engines (D-061).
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
- **K4 measured the tabs again** with stand-ins for the fonts of Linux and Windows ("K4 results"). The real app on those two systems is left to K5's rc.

### Costs

- **CI time.** MariaDB is a large C++ program, built twice per series (Apple silicon and Intel). D-058 turned down building MySQL for Intel Macs because it takes about an hour; this accepts that kind of cost for an engine with no macOS build at all. The jobs run only when the database scripts or pins change.
- **Upkeep.** MariaDB's fixes reach macOS users only when we build them. `db.py check`, which reports newer versions every week, gains MariaDB.
- **Download and disk.** Two series on four platforms in every database release, and about as much disk as MySQL for whoever installs it.
- **RAM** only while it runs. The target was no more than MySQL's 175 to 225 MB at idle, and K1 measured about half of it.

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

## K1 results (2026-12-26)

**Go, on every platform, Intel Macs included.** MariaDB 11.8.10 and 12.3.4 were built or trimmed and then run on GitHub's runners: macOS 15 on Apple silicon and Intel, Ubuntu 24.04, and Windows Server 2025. Nothing was published, and nothing was compiled on the owner's M1. The scripts are on the branch `spike/mariadb` of `devid-binaries`; the last runs are 51948209976 (the macOS builds), 51951155832 (Linux and Windows) and 51951155857 (macOS).

1. **macOS build:** both series build on both runners.
   - **Time** for the whole job: 8 minutes for 11.8 and 13 for 12.3 on Apple silicon, 32 and 39 minutes on Intel, of which GnuTLS and what it needs take 3 to 4 and 10 minutes. That is far from the hour that D-058 feared for MySQL.
   - **Size:** 35 to 36 MB on Apple silicon and 38 to 39 MB on Intel (113 to 122 MB unpacked), against 77 to 87 MB for Devid's MySQL on macOS.
   - **Relocatable:** the archives ran on a second runner, in another folder, with Homebrew's libraries moved away. Every program links only `/usr/lib` and `/System`, and has macOS 12.0 as its minimum. The Apple silicon build of 11.8 also ran on the owner's M1 with macOS 27.3. No macOS older than 15 was tried.
   - **Options:** `Release`, `INSTALL_LAYOUT=STANDALONE`, `WITH_SSL=bundled`, PCRE2 and fmt bundled, macOS's own zlib, no unit tests, and the engines listed in the proposal off. For the client library, a plugin is switched off with `OFF`, where the server's plugins take `NO`.
   - **bison** comes from the runner's Homebrew, for the build only, since macOS's own is too old.
   - **GMP must be built with `--enable-fat` on Intel.** Otherwise it is tuned to the runner's processor and may not start on an older one.
2. **What the build fetches:** MariaDB's CMake files download PCRE2 10.49 and fmt 12.2.0 from GitHub and check only an MD5. `build-mariadb.sh` fetches both itself, checks a SHA-256 and points CMake at the files. GnuTLS and what it needs are ours to fetch, so K2 pins these in `db/versions.json`:

   | Source | SHA-256 | License |
   |---|---|---|
   | MariaDB 11.8.10 | `77d62a86477d5b836da960f5228eb4e13458692ab775f2ad95d55fd4a4d3b117` | GPL-2.0-only |
   | MariaDB 12.3.4 | `75aae4d48df905734e24a85b955bbcdc43f4b122b450bc4ad2bc92f5d1ac578d` | GPL-2.0-only |
   | PCRE2 10.49 (zip) | `40fa9173e167648fb872beaaeab667c8778eb37fabeefffa99a7753edb1a9479` | BSD-3-Clause |
   | fmt 12.2.0 (zip) | `a2f4a8d51178f954e4c339007f77edd76ba0cb2e36f87a48e5a5403d9be5878f` | MIT |
   | GMP 6.3.0 | `a3c2b80201b89e68616f4ad30bc66aee4927c3ce50e33929ca819d5c43538898` | LGPL-3.0-or-later or GPL-2.0-or-later |
   | nettle 4.0 | `3addbc00da01846b232fb3bc453538ea5468da43033f21bb345cb1e9073f5094` | LGPL-3.0-or-later or GPL-2.0-or-later |
   | libtasn1 4.21.0 | `1d8a444a223cc5464240777346e125de51d8e6abf0b8bac742ac84609167dc87` | LGPL-2.1-or-later |
   | GnuTLS 3.8.14 | `7e2d258071f5db9620aa7ff34259331d004f7beafa3eb18560cfaf60acfbf02a` | LGPL-2.1-or-later (the library) |

   MariaDB's digests are the ones in its archive's `sha256sums.txt`. The two zips match the digests GitHub shows for them, and the last four match Homebrew's formulas.
3. **The TLS library: wolfSSL for the server and a static GnuTLS for the client programs,** as in MariaDB's own Linux archives.
   - wolfSSL's license names MariaDB as an exception, so it may be used under GPL-2.0. The client library has no wolfSSL support, and CMake then asks for GnuTLS, whose libraries all allow GPL-2.0.
   - **Devid's static OpenSSL 3.5 works too** and was built for comparison. It is not chosen: OpenSSL 3 is under Apache-2.0, which the FSF considers incompatible with GPL-2.0-only, and Devid would be shipping the two in one program.
4. **Linux:** debug symbols make the official archive so large.
   - **Size:** 1,255 MB unpacked for 11.8, of which `mariadbd` is 382 MB; without its debug sections it is 32 MB. RocksDB (252 MB) and the tests (218 MB) are most of the rest. Stripped and trimmed, 11.8 is a 40 MB archive (137 MB unpacked) and 12.3 is 41 MB. `BUILDINFO` says that the files were stripped.
   - **Missing libraries:** none on Debian 12, Ubuntu 22.04 and Ubuntu 24.04. Arch lacks only `libcrypt.so.1`, and with it the server set up and ran. K2 bundles it, as MySQL's libraries are. The official programs have no runpath, so K2 adds one or the daemon sets `LD_LIBRARY_PATH`, as for MongoDB.
   - It needs glibc 2.28 or newer, as MySQL's build does.
5. **Windows:** the official zip is 94 MB for 11.8 and 102 MB for 12.3 (307 and 337 MB unpacked). Trimmed, and with the Visual C++ runtime, it is 17 and 18 MB (65 and 66 MB unpacked).
   - The programs need `msvcp140.dll`, `vcruntime140.dll` and `vcruntime140_1.dll`, which `vcredist.py` already bundles.
   - `mariadb-install-db.exe` takes `--datadir`, `--port`, `--password` and a few others, but has no `--skip-test-db`, always makes a `test` database, and needs `mysqld.exe` next to it. Devid does without it (see 6).
   - **A clean stop without a console** works in two ways: `mariadb-admin shutdown`, and the named event `MySQLShutdown<pid>` (0.3 to 0.4 s and 2 to 3 s on a busy runner, both with exit code 0). MySQL's event is `mysqld<pid>_shutdown`, so the daemon needs only the other name for the case where Windows ends the session. The event was tried on a running session, not on one that ends.
6. **Behavior:** each of the eight archives passed all 56 checks. What differs from the table above, or adds to it:
   - **Setup: Devid runs `mariadbd --bootstrap` itself,** with the SQL files in the archive's `share/`, which is what `mariadb-install-db` does. It works the same on every system, makes the same 133 tables, no `test` database, and `root` only for `localhost`, `127.0.0.1` and `::1`. The official shell script fails when a folder's name has a space ("Could not find my_print_defaults"), and it also makes a `root` for the computer's name. Alone on the runner it took 0.8 s on Linux, 1.7 to 1.9 s on Apple silicon, 4 to 7 s on Intel Macs and 6 to 7 s on Windows.
   - **A certificate of its own (`--ssl-cert`, `--ssl-key`), made once at setup.** Without one MariaDB makes a 4096-bit RSA key at every start, and wolfSSL has no fast code for that on Apple silicon: on the owner's M1 a start took 3.3 to 13.7 s, and 0.1 s with a ready certificate. On GitHub's runners the median start went from 7 to 9 s to 0.15 s on Apple silicon, from about 1 s to 0.4 s on Intel, from 0.6 s to 0.1 to 0.2 s on Linux, and from 1.1 s to 0.6 s on Windows.
     - A P-256 key works, which is what Devid's `ca.rs` makes. wolfSSL refuses an EC key that spells its curve out instead of naming it.
     - Turning TLS off is no way out: the `mariadb` client then refuses every account with a password.
   - **A temporary folder of its own (`--tmpdir`).** A MariaDB server that starts deletes every `#sql*` file in its temporary folder, whoever made it. In the test a second server deleted the files of the first one's temporary table while a client was using it, on every system; without the second server the files stayed. Without its own folder, Devid's MariaDB could do that to another MariaDB on the computer, such as one of DBngin's.
   - **Accounts:** adding, a new password, removing, and "may create databases" work with MySQL's statements, except `REVOKE IF EXISTS`. `REVOKE ALL` fails with 1141 when the grant is not there, so Devid asks `mysql.db` first, with the query it already has. The wrong and the old password are refused.
   - **The account list** leaves out `mariadb.sys`.
   - **A stop right after the start can hang.** MariaDB's port answers before the server has finished starting. A SIGTERM sent at that moment left 35 of 180 servers running, on Linux and macOS and in both series, until a SIGKILL: the main thread waits in `init_slave()` for the `slave_deadlock_handler` thread to say that it runs, but after the signal that thread says so and ends at once, and the main thread can miss it (the source of both versions, `sql/slave.cc`). After a client had signed in, it was 0 of 180. Devid takes an open port for "ready" and gives a database 60 s to stop, so K3 waits for a first sign-in before it calls MariaDB ready or stops it (K3 found that the server's greeting is enough, see "K3 results"). Windows stops the server without a signal, so it was not tested there.
   - **Performance schema** is off by default, so the option changes nothing.
   - **PHP and Laravel:** Devid's PHP 8.5 connects over TCP and the socket. A new Laravel 13 migrates with `DB_CONNECTION=mariadb` and with `mysql`, and `artisan schema:dump` works with `mariadb-dump` in the path.
   - **After a SIGKILL** the server recovered and had all its rows, in 0.2 s on Linux, 0.3 to 0.4 s on Apple silicon, 1 to 3 s on Intel and about 5 s on the busy Windows runner.
   - **The `mariadb` client** prints a warning when `root` signs in over TCP without a password. It cannot sign in to a MySQL 8.4 account with `caching_sha2_password` unless `--plugin-dir` names the archive's plugins.
7. **Memory at idle,** with a new data folder, 25 s after the start:

   | | MariaDB, Devid's settings | MySQL 8.4, Devid's settings |
   |---|---|---|
   | Linux (PSS) | 96 MB | 212 to 213 MB |
   | macOS, Apple silicon (footprint) | 94 to 95 MB | 226 MB |
   | macOS, Intel (footprint) | 93 MB | 174 to 175 MB |
   | Windows, in RAM (working set) | 118 MB | 212 to 213 MB |
   | Windows, reserved (private bytes) | 478 MB | 408 MB |

   - **The target is met.** MariaDB takes about half of MySQL's RAM on every platform. Windows reserves more for it than for MySQL, though not in RAM.
   - **Devid's settings save little,** since MariaDB's defaults already leave the performance schema off. A 64 MB buffer pool saves nothing in RAM; on Windows it lowers the reserved memory by 65 MB. Devid keeps the default of 128 MB.
   - **A new data folder** takes 155 MB.
8. **Moving from MySQL 8.4:** a `mysqldump` of a Laravel database loads into MariaDB with the same rows, and Laravel then finds nothing to migrate.
   - MySQL 8's default collation `utf8mb4_0900_ai_ci` is accepted, and so are JSON columns (kept as `longtext` with a check), generated columns, views and descending indexes.
   - What does not load is a table that uses a function MariaDB lacks, such as `UUID_TO_BIN()` as a default. An invisible index loads as a visible one.
   - The way back works for that Laravel database: MySQL 8.4 loads a `mariadb-dump` of it.

**What this changes in the proposal:** the setup runs `mariadbd --bootstrap` and makes a certificate, the server gets a temporary folder of its own and counts as ready only after a first sign-in, the Linux files are stripped, and the macOS build carries GnuTLS for the client programs. The rest stands.

**Not tried in K1:** macOS 12 to 14, a stop while Windows ends the session, and Windows 11. K2's checks and K5's rc cover them where Devid has the machines.

## K2 results (2026-12-27)

**MariaDB is in Devid's database release on every platform.** devid-binaries#34 was merged on 2026-12-27 (main 5b89f5b) with the owner's word, and `db-latest` moved from db-2026.12.19-21 to db-2026.12.27-27. No released Devid offers it.

1. **The builds:**
   - **macOS** (`scripts/build-mariadb.sh`, with `scripts/build-gnutls.sh` for the clients' GnuTLS): both series, on both runners, in 7 to 15 minutes on Apple silicon and 30 to 38 on Intel. The archives are 32 and 33 MB on Apple silicon and 35 and 36 MB on Intel, about 102 MB unpacked. The build stops if a file links anything outside `/usr/lib` and `/System`, or is for another macOS than 12.0. The 11.8 build for Apple silicon also passed its smoke test on the owner's M1.
   - **Linux** (`scripts/mirror-mariadb.sh`): 37 MB for 11.8 and 38 MB for 12.3, 125 MB unpacked.
   - **Windows** (`scripts/windows-db.py mariadb <series>`): 16 MB for both, 60 MB unpacked.
   - **One list of files for every platform,** `scripts/mariadb_files.py`. It fails when MariaDB drops a file that Devid needs, and names what it leaves out. The archives have no `mysql*` names, no `mariadb-install-db` and no `my_print_defaults`.
2. **`libcrypt.so.1` for Arch** is libxcrypt 4.5.2, built for glibc 2.17 by `scripts/db-linux-libs.sh` into the archive's `lib/`. K1 left open how the server finds it: **the daemon starts `mariadbd` with `LD_LIBRARY_PATH=<archive>/lib`,** as it does for MongoDB, and also when it sets the data up with `--bootstrap`. Adding a runpath with `patchelf` was turned down, since a program changed that way once crashed in PostgreSQL's build.
3. **Pinned sources:** PCRE2 and fmt come from `db/versions.json` with a SHA-256. A source that MariaDB's CMake files name and that is not pinned cannot be downloaded, so the build stops there.
4. **The smoke test** sets MariaDB up as K3 will: `--bootstrap` with the SQL in `share/`, a folder with a space, a P-256 certificate, a temporary folder of its own, and ready at the first sign-in. It then checks the accounts, that there is no `test` database, a password sign-in through TLS, a dump, `mariadb-upgrade` and a clean stop.
   - `--bootstrap` reads one statement per line. Two on one line are a syntax error, which K3 must keep in mind.
5. **All of `db-release.yml`:** a dry run on 2026-12-27 (run 52026425305) built every engine for every platform in 62 minutes, most of it waiting for macOS runners. All of it passed, and the 13 Linux archives passed again in Arch, Debian 12 and Ubuntu 22.04. Its manifest has both MariaDB series for all four platforms. The other engines keep the versions that `db-latest` has now, so nobody is offered an update for them.
6. **An older Devid with the new manifest:** Devid 0.21.0, the first with databases, and 0.26.0 passed `scripts/db-e2e.sh` with the dry run's manifest and archives, on Apple silicon and Linux (run 52033210732). 0.26.0 on Windows installed and started all three engines (run 52033470585). Each lists the same series as before, does not offer MariaDB, and answers `devid db start mariadb` with "unknown database". The test is `spike/mariadb/old-devid.sh` on the branch `spike/mariadb`.
7. **`psql` on Linux** (devid-binaries#32): the smoke test opens `psql` on a terminal with `xterm-256color` and fails on "dumb terminal"; all five PostgreSQL series pass it.

**The release, db-2026.12.27-27:**
- **It has what the pull request tested, built again from the same commits:** 52 archives and the sources, each with the SHA-256 that the manifest and `checksums.txt` give. The other engines have the versions they had.
- **It took two attempts.** In the first, the job of MariaDB 11.8 for Intel Macs passed its tests and then could not upload its archive (`ENOTFOUND`, a network failure of the runner), so nothing was published. Re-running that job alone was enough.
- **Tried from the release on the owner's M1:** both MariaDB archives pass the smoke test, and Devid 0.26.0, in a home of its own, lists the same engines as before and refuses `devid db start mariadb`.

**Settled for it:**
- **The `psql` fix reaches only new installs.** `devid update` compares versions, and PostgreSQL's stay the same, so an installed one keeps the old `psql` until PostgreSQL's next version.
- **A release carries the sources of what we compile under the GPL and the LGPL,** about 480 MB, so the source is offered from the same place as the programs: MariaDB, what is linked into its macOS programs, and the LGPL libraries bundled on Linux (`db.py sources`). MySQL's source is not attached: its archives are Oracle's builds, mirrored since D-058.
- **Done 2026-12-27: a release needs the Windows builds too.** Until then a failed one was left out and the release went out without it (`WINDOWS_REQUIRED = False` in `scripts/db.py`, and the same rule in the workflow). That was right until a Devid release read the Windows archives, and 0.25.0 does. `db.py` now refuses a release that lacks any archive, which was tried with each of the dry run's 52 archives left out in turn, and the workflow's release job runs only when every job passed. After a failure by chance, re-running the failed jobs is enough.

## K3 results (2026-12-27)

**MariaDB runs in the daemon, the CLI and the TUI as MySQL does:** `devid db start|stop|use|user|env mariadb`, `devid update`, the doctor, uninstall and the TUI's Databases page. The engines are listed as MySQL, MariaDB, PostgreSQL, MongoDB. No code was needed for updates, the doctor or uninstall, which work per engine.

1. **Ready is the server's greeting, not a sign-in.** A MySQL or MariaDB server speaks first on a new connection, and MariaDB does so only once it serves connections. Tried on the owner's M1 with both released series, a SIGTERM sent 40 times each:

   | SIGTERM sent | 11.8.10 | 12.3.4 |
   |---|---|---|
   | as soon as the port opens | 40 of 40 hung | 40 of 40 hung |
   | right after the greeting | 0 of 40 | 0 of 40 |

   - So the check needs no account and no client program (`Spec.ready_greeting`, `ports::greets`). A start takes about 0.1 s until then.
   - **A stop that comes earlier waits** for the greeting before it sends the signal, and so does a new daemon that finds a server left by one that was killed (for 5 s at most, since that server may be on another port).
2. **Setup** is K1's: `mariadbd --bootstrap` with the archive's six SQL files, then a P-256 certificate, `devid-cert.pem` and `devid-key.pem`, in the data folder. If only the certificate is missing, only that is made. The first `devid db start mariadb` took 7.4 s on the M1, download included.
3. **The temporary folder** is `~/.devid/run/mariadb-<series>-tmp`, made again before every start.
4. **`mariadb-upgrade` is not run.** Between two versions of the same series MariaDB itself says that there is no need, forcing it takes about 25 s, and Devid never opens one series' data with another.
5. **Accounts:** the list leaves out `devid`, `mariadb.sys` and roles. "May create databases" is taken back only on the hosts where `mysql.db` has the grant.
6. **Next to MySQL:** each has its own port, socket, data and accounts. On the M1, next to DBngin's MySQL on 3306, whichever started first took 3307. RAM at idle (macOS's footprint): 94 MB for MariaDB 11.8, 209 MB for MySQL 8.4.
7. **On the client's warning:** over TCP without a password, MariaDB's clients print "option --ssl-verify-server-cert is disabled, because of an insecure passwordless login". Devid's `mariadb` command uses the socket on macOS and Linux and prints nothing. Windows has no socket, so `root` gets the warning there; it is harmless, and K5's guide should say so.
8. **The app** got only what keeps its Databases page working with a fourth engine: a name, a color and a client for it. How the tab looks, `devid new` and `devid mcp` are K4's.

**Checked:**
- **On the owner's M1:** all tests, `scripts/db-e2e.sh` with the four released engines, and by hand a killed daemon, 12.3 next to 11.8's data and back, a dump, and a password for `root`. DBngin's servers were not touched.
- **In CI** (devid#257, 2026-12-27): every check passed. `db-e2e.sh` ran MariaDB 11.8.10 on Ubuntu, Arch and macOS, and `windows-e2e.ps1` did on Windows. Before the push, only clippy had run here for Linux and Windows.

## K4 results (2026-12-27)

**MariaDB is in the app, `devid new` and `devid mcp`.** What is left of K4 is the owner's own word on the fourth tab.

1. **The Databases page** has four tabs: MySQL, MariaDB, PostgreSQL, MongoDB. Up to a window width of 900 px they leave out the ports, which the server's card shows anyway.
2. **The New project sheet** offers MariaDB for Laravel, Symfony and WordPress. WordPress had no database field before, since it had only MySQL.
3. **`devid new --db mariadb`** works for the same three. The defaults stay: SQLite for Laravel and Symfony, MySQL for WordPress. The TUI's wizard has the same choices.
4. **Symfony's `DATABASE_URL`** names the server: `serverVersion=11.8.0-MariaDB`. Without that, Doctrine takes MariaDB for MySQL. The version is now the series of the account's own server for every engine; before, it was always 8.4 or 18, also on MySQL 9.7 or PostgreSQL 17.
5. **`devid mcp`:** the five database tools and `new_project` take `mariadb`. A test keeps the tools' list of engines the same as the daemon's.
6. **The weekly template check** (`new-e2e.sh`, `new-templates.yml`) makes Laravel, Symfony and WordPress on MariaDB, and asks each project which server it is on, so MySQL in MariaDB's place fails it.

**The four tabs, measured** in macOS's WebKit with the real page, every server shown as running, and three fonts. The app's font list ends in `sans-serif`, which is Arial on Windows; Verdana is about as wide as DejaVu Sans on Linux.

| Window | Room for the tabs | macOS's font | Arial | Verdana |
|---|---|---|---|---|
| 760 px, the smallest, without ports | 512 px | 326 | 322 | 338 |
| 900 px, the last without ports | 652 px | 326 | 322 | 338 |
| 901 px, the first with ports | 653 px | 497, or 518 with five-digit ports | 493, or 512 | 509, or 529 |
| 1080 px, the default | 672 px | 497, or 518 | 493, or 512 | 509, or 529 |

So the tabs have room to spare at every size, and nothing here asks for the second sidebar.

**Checked on the owner's M1,** in throwaway homes, with the released MariaDB 11.8.10:
- **`new-e2e.sh`:** all six projects were made and answered: Laravel, Symfony and WordPress on MariaDB, Symfony on MySQL and PostgreSQL, and WordPress on MySQL.
- **The app's page** in a hidden WebKit window with a real daemon: the first start with its download, an account, off and on, the arrow keys, light and dark, 760 × 520, and a Laravel project made from the sheet on MariaDB. No errors on the page.
- **`devid mcp`,** as a client would use it: start, a database, an account, its `.env` lines, and a WordPress project on MariaDB.
- **All tests** of the daemon, the CLI and the app, and clippy, also for Linux and Windows (the daemon and the CLI).
- **Not checked:** the buttons in the app's own window, since these tests may not press them, and the app on Linux and Windows.

## K5: the guide, the rc and the release

**The guide** is a pull request in `devid-site`, in English and Indonesian: MariaDB on the Databases page and on the six other pages that name the engines, how to move a database from MySQL, the landing page's copy of the app, and 0.27 on the roadmap. The site is live, so it is merged with 0.27.0 and not before. The README and CONTRIBUTING change in the 0.27.0 pull request for the same reason: the README's commands install the newest full release.

The guide's commands from MySQL to MariaDB ran on the owner's M1 on 2026-12-27, from MySQL 8.4 to MariaDB 11.8, with a JSON column, a generated column, a view and an emoji.

**0.27.0-rc.1** comes first, as a pre-release: `devid-latest`, `devid self-update` and every install stay on 0.26.0. Its version pull request comes after devid#253, #257 and #258. `release.yml` now runs `scripts/db-e2e.sh` on its Intel Mac too, before anything is published. Until then Devid itself had never run MariaDB on one, only the builds had been tested there (K2). After the publish, `devid-v0.27.0-rc.1` has to hold every file named in its `checksums.txt`, and `devid-latest` has to be as before.

**On the owner's M1 next to DBngin, on one Linux VM and on the Windows VPS,** with a record of the machine before and after:

1. rc.1 goes over the installed 0.26.0 with `DEVID_VERSION=0.27.0-rc.1`. `devid doctor` says "all good", and the databases, accounts and settings from before are still there.
2. `devid db start mariadb` downloads 11.8 and picks a free port. MySQL runs next to it, and on the M1 DBngin's servers keep their ports and process IDs.
3. An account with its `.env` lines, a dump and a restore, and `devid new wordpress --db mariadb` answering over HTTPS.
4. MariaDB comes back after `devid daemon stop` and a start, and on Linux and Windows after a restart of the machine. On Windows its log must show a clean stop before the restart.
5. In the app: the four tabs at the smallest window and at the default one, an account from the page, and Open in Terminal. This is the first look at the real page on Linux and Windows.
6. `devid mcp`'s database tools with `mariadb`, on the M1.
7. The owner's own try of the app.
8. `devid self-update` from rc.1 to 0.27.0 once that is out. On the VM, `devid uninstall --purge` then keeps the data, and with `--delete-databases` leaves the machine as in the first record.

**Not covered by these machines:** macOS 12 to 14, Intel Macs by hand, and Windows 11 itself, since the VPS is Windows Server 2025. The guide says that MariaDB has only been tried on macOS 15 and newer.

**Then 0.27.0:** its version pull request with the README and CONTRIBUTING, the release, the guide, and the closing docs.

### rc.1 results (2026-12-27)

0.27.0-rc.1 was published at 14:39 UTC (run 52121783320): 11 files that match `checksums.txt`, and `devid-latest` and GitHub's Latest still on 0.26.0.

| | Owner's M1 | Ubuntu 24.04 VM | Windows Server 2025 VPS |
|---|---|---|---|
| Update to rc.1 | from 0.26.0, 5 s, a site away for 0.5 s | from 0.26.0, 6 s, a site away for 0.9 s | from 0.25.1, 75 s (below) |
| Sites, settings, accounts and databases from before | same | same | same |
| Ports | MariaDB 3309, Devid's MySQL 3307, DBngin's on 3306, 3308 and 5432 with the same process IDs | 3307 and 3306 | 3307 and 3306 |
| A MySQL dump into MariaDB, `mariadb-dump` and back | passed | passed | passed |
| WordPress on MariaDB over HTTPS | passed | passed | passed, with WP-CLI put there by hand (below) |
| MariaDB after a restart | of the daemon: back after a clean stop | of the daemon and of the VM: the same | of Windows: the same, stopped in 1.7 s |
| Memory, MariaDB and MySQL | 98 MB and 232 MB (footprint) | 111 MB and 205 MB (Pss) | 478 MB and 406 MB private, 120 MB and 221 MB in the working set |

On the M1, `devid mcp`'s database tools work with `mariadb`: 13 tools that only read, 23 with `--allow-changes`.

1. **`devid new wordpress` failed on Windows,** before WordPress or MariaDB came into it: Devid could not read WP-CLI's newest release. It asked curl for the redirect with `-o /dev/null -w`. Windows' own curl 8.8.0 exits 43 on `-w` for github.com, and `/dev/null` is no path there (exit 23). 0.25 and 0.26 have the same code. 0.27.0 reads the headers instead, and `windows-e2e.ps1`, which only made a Laravel project, now makes a WordPress site on MariaDB too.
2. **The VPS's 75 s** went to its old MySQL. 0.25.1 asked it to stop, it logged "Normal shutdown" and never finished, so Devid ended it after 60 s; its data was intact. It had started at boot, while the VPS's clock ran 15 hours ahead before it was set back, which is the likely cause. Under rc.1 it stopped in 2.2 s.
3. **WordPress's first files took 6 minutes on the VPS,** with little work for PHP or the disk, probably Defender's first look at thousands of files.

**Not checked with rc.1:** the app's Databases page by hand on any of the three (step 5), and MariaDB after a restart of the M1.

### 0.27.0 results (2026-12-27)

0.27.0 was published at 15:44 UTC (run 52130253699, main 861e6ba). It is GitHub's Latest, `devid-latest` has it, and the files in both match their checksums. The guide (devid-site#31) went live with it.

| | Owner's M1 | Ubuntu 24.04 VM | Windows Server 2025 VPS |
|---|---|---|---|
| From rc.1 to 0.27.0 | already updated when the check began, it seems with the app's own button (below) | `devid self-update`, 7 s, a site away for 1.3 s | `devid self-update`, 19 s |
| Databases that ran before it | none ran | MySQL and MariaDB came back with their rows | all four came back within 2 s; MariaDB's and MySQL's rows were looked at |
| Sites, settings and accounts from before | same, except one setting changed before the update (below) | same | same |
| `devid doctor` | all good | all good | all good |

1. **The M1's update was not measured.** The new daemon started at 23:09:10 (WIB) and the app opened again on its Settings page 3 s later, which is what the app's own update does. The binary is the released one, by its checksum. MariaDB started under it, and DBngin's servers and cloudflared kept their process IDs. The one difference in `config.toml` is a site that is no longer started on demand; that changed a minute before the update.
2. **`devid new wordpress --db mariadb` works on the VPS** without help: Devid fetched WP-CLI itself, and the site answered over HTTPS. It took 347 s, about as long as with rc.1, and PHP had used 3 s of processor time near the end. So the wait is still the first write of some 4,000 files, probably under Defender's scan.
3. **The app on Linux,** the released build on the Ubuntu VM, on an off-screen display: four tabs, with ports at 1080 × 680 and without them at 780 × 520, and room to spare in both. An account added on the MariaDB tab got its password and `.env` lines, and the server had it. This is the first look at the real page on Linux.
4. **Uninstall, on the VM:**
   - `devid uninstall --purge` kept `~/.devid/data`. After a new install with `install.sh`, both servers had their rows and accounts, and Devid still knew the passwords.
   - **The ports can change then,** since `--purge` deletes the settings and the server started first takes 3306. Here MariaDB and MySQL swapped theirs, so a project's `.env` has to be looked at after that.
   - `--purge --delete-databases` left the VM as in the first record, apart from the empty `~/.pki/nssdb` that Phase 12 already found, and files that the desktop itself writes.

**Not checked:** Open in Terminal on the MariaDB tab, the app's page by hand on the M1 and on Windows, MariaDB after a restart of the M1, and CachyOS. Arch runs MariaDB in CI on every pull request.

## Milestones

| # | Milestone | Done when |
|---|---|---|
| K1 | **Spike** in `devid-binaries`: the macOS build, the trimmed Linux and Windows archives, and how the server behaves | the answers are in this doc, and D-071 is confirmed or changed to match them |
| K2 | **The builds:** `build-mariadb.sh`, a mirror script, `windows-db.py`, `db.py` (pins, matrix, manifest, weekly check) and `db-smoke.sh` | every archive passes its smoke test on its own runner and in the Arch, Debian 12 and Ubuntu 22.04 containers, and a `db-latest` release carries MariaDB, with an older Devid still working against it. The same release brings `devid-binaries#32`, so `psql` on Linux no longer prints "Cannot read termcap database" |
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
