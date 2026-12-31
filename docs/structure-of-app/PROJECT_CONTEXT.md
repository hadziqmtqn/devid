# Project Context

> Scope: purpose, scope, constraints, plan and environment of Devid
> Verified against: 2026-12-30 for the purpose, the scope and the phase table (v0.28.0); the environment and risk notes are dated where they stand
> Status: current

## Purpose

Devid serves local PHP and Node.js sites at `*.test` with HTTPS and per-site PHP versions on macOS, Linux and Windows 11, like Laravel Herd. It uses no Homebrew and no VM.

The driver is the owner's hardware. Until 2026-11-20 it was an Intel Mac (i5-8210Y, 2 cores/4 threads, 16 GB RAM, macOS 14.8). Since then it is an Apple M1 (8 cores, 8 GB RAM, macOS 26.6), see D-052. Low idle RAM, CPU and battery use is the primary constraint. With 8 GB, RAM is the tightest.

## Alternatives rejected

| Option | Why rejected |
|---|---|
| Lerd + Podman | Needs a Podman VM (3–4 GB reserved) |
| Yerd, EnvKit | Apple Silicon builds only |
| Laravel Herd | Owner does not want it |
| zerobrew | Only a faster Homebrew client |
| php.new | One PHP version, no `.test` domains |

## Scope

**In scope (planned):**
- PHP 8.3, 8.4, 8.5 and 8.6 (D-009, D-062), multiple versions side by side, with a per-site version.
- `.test` DNS, a local CA and HTTPS.
- One global web server: nginx (default, D-015), Caddy or Apache.
- A CLI with a TUI mode, and `php`/`composer` shims. There is no GUI in v1 (D-012); the Tauri desktop app came in Phase 7 (D-023) and is opt-in (`devid setup --gui`).
- Phase 8 (accepted 2026-11-08): Node and static apps at `.test` (D-035), user commands run by the daemon (D-036), a local port per site and Share (D-037).
- Phase 9 (accepted 2026-11-16, done in 0.15.0): Mail, a mail catcher that runs Mailpit (D-049).
- Phase 10 (accepted 2026-11-21): dev servers on demand, started by a site's first request and stopped when idle (D-054). O2 shipped in 0.16.1; O3 to O5 (nginx, Caddy, Apache, the app and the TUI) in 0.17.0, released 2026-11-22.
- Phase 11 (accepted 2026-11-22, done in 0.18.0): Laravel + Vite over HTTPS, so a Laravel site's Vite dev server works in Safari too (D-056).
- Phase 12 (accepted 2026-11-23, done in 0.19.0): Linux, Ubuntu 24.04 and 26.04 on x86_64, with the CLI and the TUI (D-057).
- Phase 13 (accepted 2026-11-24, done in 0.20.0): Arch-based Linux, Arch Linux and the distributions built on it, such as CachyOS, on x86_64 (D-059).
- Phase 14 (accepted 2026-11-25, done in 0.21.0): databases. Devid runs MySQL, PostgreSQL and MongoDB, with accounts and passwords in one step, in the CLI, the TUI and the app (D-061). D2 and D3 shipped in 0.20.1, off by default.
- Phase 15 (accepted 2026-11-25, done in 0.22.0): new projects. `devid new` creates projects with each framework's own tool, in the CLI, the TUI and the app (D-063). A weekly check makes every template with the real tools on macOS and Ubuntu.
- Phase 16 (accepted 2026-11-28, done in 0.23.0): subdomains. Every site also answers on `<sub>.<name>.test` with a certificate for it, MySQL and PostgreSQL accounts may be allowed to create databases, and `devid new` makes WordPress Multisite networks (D-065).
- Phase 17 (accepted 2026-11-30 as a direction, done in 0.25.0): Windows 11 x64. The daemon, the CLI, the TUI and the desktop app, with PHP through php-cgi in a pool the daemon runs, since Windows has no php-fpm (D-066).
- Phase 18 (accepted 2026-12-01, done in 0.24.0): an MCP server for AI agents. `devid mcp` runs over stdio while an agent uses it, read-only unless the user allows changes; `devid mcp add` and the app's AI Agents page add it to Claude Code and Codex (D-067).
- Phase 19 (accepted 2026-12-20 as a direction, confirmed by its spike on 2026-12-24, done in 0.26.0): the desktop app on Linux, Ubuntu and the Arch-based distributions on x86_64, so every system Devid supports has the app. A window from the application menu whose closing stops nothing, without a tray icon in the first release (D-069).
- Phase 20 (accepted 2026-12-26, done 2026-12-27 in 0.27.0): MariaDB as a fourth database engine next to MySQL, on macOS, Linux and Windows at once, with the macOS build made from source (D-071).
- Phase 21 (accepted 2026-12-28, done 2026-12-30 in 0.28.0): Node.js, Bun, pnpm and Yarn from Devid, beside the user's own Node, and Ghost sites from `devid new` (D-072).
- Phase 22 (accepted 2026-12-30, planned as 0.29.0): Valkey, compatible with Redis, as a fifth engine, and a viewer of what is in it in the app for people without technical knowledge (D-073).

**Non-goals:**
- Databases beyond MySQL, MariaDB (D-071), PostgreSQL, MongoDB and Valkey (D-073), such as Redis itself or Elasticsearch, databases started on demand, and upgrades or imports across series other than dump and restore (D-061). The owner still uses DBngin, next to Devid's servers.
- Per-site web server choice.
- Arbitrary extra PHP extensions in v1 (see D-008).
- In v1: mail catcher, dump viewer, log viewer, share/tunnel (deferred, D-011). Share/tunnel is scheduled for Phase 8 (D-037), the mail catcher for Phase 9 (D-049).

## Phases (estimate 2–2.5 months)

| # | Phase | Status |
|---|---|---|
| 1 | Spike (~1 week): prove the risks below | done 2026-11-02 |
| 2 | daemon + CLI with nginx (D-015), multi-PHP, `.test`, HTTPS; plan in `docs/roadmap/phase-2.md` | done 2026-11-02 (M1–M7) |
| 3 | nginx and Apache adapters | done 2026-11-02 (folded into Phase 2 M7, with Caddy) |
| 4 | TUI (ratatui) on top of the daemon API; colors per D-017; plan in `docs/roadmap/phase-4.md` | done 2026-11-03 (T1–T5, released as v0.2.0) |
| 5 | Ad-hoc signing, self-update, PHP build pipeline (notarization only if public, D-010); plan in `docs/roadmap/phase-5.md` | done 2026-11-02 (R1–R5) |
| 6 | Extra PHP extensions from a trusted catalog (D-021); plan in `docs/roadmap/phase-6.md` | done (2026-11-05): apcu, igbinary, imagick, ldap, memcached, mongodb, msgpack and swoole for 8.3–8.5; Devid v0.4.1 installs them (CLI and TUI); recipe PRs are built, tested and published (E6) |
| 7 | Desktop app: Tauri v2 menu-bar app on the daemon API (D-023), ported from the revised prototype (D-026); plan in `docs/roadmap/phase-7.md` | done 2026-11-06 (G1–G5): Devid.app ships with v0.7.0, installed with `devid setup --gui` |
| 8 | Apps, commands and sharing: app types and presets (D-035), user commands (D-036), a local port per site and Share (D-037); plan in `docs/roadmap/phase-8.md` | done 2026-11-09 (v0.12.1 installed): A2 in v0.8.0, A3 in v0.9.0, A4 in v0.10.0, A5 and A6 in v0.12.0, fixes in v0.12.1; one owner check left (both erd-builder-pro commands from Devid.app) |
| 9 | Mail: Devid runs Mailpit, in two stages (D-049); plan in `docs/roadmap/phase-9.md` | done 2026-11-17: both stages, the inbox in the app included (D-051), released in v0.15.0; Mailpit ships in the runtime release since 2026.11.20-12 |
| 10 | Dev servers on demand: a proxy site's command starts with its first request and stops when idle (D-054); plan in `docs/roadmap/phase-10.md` | done 2026-11-22: O2 in 0.16.1, O3 to O5 (nginx, Caddy, Apache, app, TUI) in 0.17.0, checked on the owner's devid-site |
| 11 | Laravel + Vite over HTTPS: a Laravel site's commands get the site's certificate for Vite when `APP_URL` names the site (D-056); plan in `docs/roadmap/phase-11.md` | done 2026-11-23: V2 in 0.18.0 (released 2026-11-22), the guide page `/docs/laravel-vite`, installed on the owner's M1 |
| 12 | Linux: Ubuntu 24.04 and 26.04 on x86_64, the CLI and the TUI (D-057); plan in `docs/roadmap/phase-12.md` | done 2026-11-24: L1 to L4 on 2026-11-23, and 0.19.0 released on 2026-11-24 after rc.1 and rc.2 on the owner's Ubuntu 24.04 machine (install, browsers, reboot, uninstall, self-update) |
| 13 | Arch-based Linux: Arch Linux and the distributions built on it, x86_64, the CLI and the TUI (D-059); plan in `docs/roadmap/phase-13.md` | done 2026-11-25: A1 to A3 on 2026-11-24, and 0.20.0 released on 2026-11-24 after rc.1 on the owner's Arch Linux, Ubuntu 24.04 and CachyOS machines (install, browsers, reboot, fish, self-update, uninstall) |
| 14 | Databases: Devid runs MySQL, PostgreSQL and MongoDB, with accounts and passwords in one step (D-061); plan in `docs/roadmap/phase-14.md` | done 2026-11-26: D1 to D4 on 2026-11-25 (D2 and D3 shipped in 0.20.1, off by default), and 0.21.0 released after its rc on the owner's M1 and the Ubuntu, Arch and CachyOS VMs (D5) |
| 15 | `devid new`: creating projects with each framework's own tool (D-063); plan in `docs/roadmap/phase-15.md` | done 2026-11-27: N1 to N3 on 2026-11-26, N4's app sheet built the same day, and 0.22.0 released after rc.1 on the owner's M1 and the Ubuntu, Arch and CachyOS VMs and rc.2, with the owner's changes to the app's sheet, on the M1 (N5) |
| 16 | Subdomains of a site, accounts that may create databases, WordPress Multisite (D-065); plan in `docs/roadmap/phase-16.md` | done 2026-11-29: S1 to S4 on 2026-11-28, and 0.23.0 released after rc.1 on the owner's M1 and the Ubuntu, Arch and CachyOS VMs and the owner's try of the app (S5) |
| 17 | Windows 11 x64: the daemon, the CLI, the TUI and the desktop app (D-066); plan in `docs/roadmap/phase-17.md` | done 2026-12-24: W1 on the runners 2026-12-01 and on the owner's Windows 11 VM 2026-12-13, W3 2026-12-11, W2 and W4 2026-12-19, W5, the app, 2026-12-23 with the owner's try of it, and 0.25.0 released after rc.1 to rc.4 on a Windows Server 2025 VPS (W6) |
| 18 | An MCP server for AI agents: `devid mcp` over stdio, `devid mcp add`, and the app's AI Agents page (D-067); plan in `docs/roadmap/phase-18.md` | done 2026-12-01: M1 to M5 on 2026-12-01, and 0.24.0 after rc.1 on the owner's M1 (with their own Claude Code and their try of the app) and the Ubuntu and Arch VMs (M6) |
| 19 | The desktop app on Linux: Ubuntu and the Arch-based distributions, x86_64 (D-069); plan in `docs/roadmap/phase-19.md` | done 2026-12-27: X1, the spike on the owner's Ubuntu, Arch and CachyOS VMs, and X2, the app's Linux sides, on 2026-12-24; X3, `devid setup --gui` and uninstall, and X4, the release build, on 2026-12-25; 0.26.0 released on 2026-12-26 after rc.1 on the three VMs and the owner's try of the app (X5), with self-update and uninstall checked there by 2026-12-27 |
| 20 | MariaDB as a fourth database engine (D-071); plan in `docs/roadmap/phase-20.md` | done 2026-12-27, released in 0.27.0 on macOS, Linux and Windows at once; K1, the spike of the builds and the server's behavior, is done (go on every platform); K2, the builds, was published in db-2026.12.27-27 on 2026-12-27; K3, the daemon, the CLI and the TUI, was built the same day and passes its end-to-end tests on every system (devid#257); K4, the app, `devid new` and `devid mcp`, was built the same day too; K5, the guide and the release: rc.1 and then 0.27.0 passed on the owner's M1, an Ubuntu VM and the Windows VPS the same day, with self-update and uninstall checked; the owner's own word on the app's fourth tab is still open |
| 21 | Node.js, Bun, pnpm and Yarn installed and picked by Devid, and Ghost in `devid new` (D-072); plan in `docs/roadmap/phase-21.md` | done 2026-12-30, released in 0.28.0 on macOS, Linux and Windows at once; N1, the spike, passed on macOS, Linux and Windows on 2026-12-29; N2, the pins in `devid-binaries`, was merged and `node-latest` published the same day (devid-binaries#36); N3, the daemon and the CLI, was built the same day and passes its end-to-end tests on macOS with both chips, Ubuntu, Arch and Windows (devid#263); N4, `devid new --pm`, `devid mcp`, the TUI and the app's Node.js page, was merged on 2026-12-30 (devid#264), and the owner's try of the page is part of the rc's checks; N5, Ghost in `devid new`, was merged the same day and passes on macOS, Ubuntu and Windows in CI (devid#265); N6, the guide, 0.28.0-rc.1 and the release: rc.1 passed on the owner's M1, an Ubuntu VM and the Windows VPS on 2026-12-30, and 0.28.0 has two fixes from there |
| 22 | Valkey, compatible with Redis, as a fifth engine, and a simple viewer of what is in it in the app (D-073); plan in `docs/roadmap/phase-22.md` | accepted 2026-12-30; C1, the spike, passed on macOS, Linux and Windows; C2, the builds, is done, and `db-latest` has Valkey since 2026-12-31; C3, the server in the daemon, the CLI, the TUI and `devid mcp`, and C4, the viewer and `devid new --valkey` to the board that the owner approved, were merged on 2026-12-31, in no full release yet; C5, the guide, 0.29.0-rc.1 and the release, is under way |

## Open risks (Phase 1 must prove)

1. static-php-cli can build php-fpm 8.3, 8.4 and 8.5 for darwin-x64 with `pdo_pgsql`, `pdo_mysql`, `intl`, `gd`, `zip`, `bcmath`, `redis` and `sodium`.
2. The static php-fpm can load `xdebug.so` (and pcov) built for the same version. **Unknown.** If it fails, the fallback in D-008 applies.
3. HTTPS from PHP (`curl`, `file_get_contents`) works with a Devid-generated `cacert.pem`, both to public hosts and to other `.test` sites.
4. nginx can be built as a static binary for macOS. Apache: build it ourselves or use `/usr/sbin/httpd` (undecided).
5. erdbpro-saas (Laravel 13, PHP ^8.3, PostgreSQL) runs on Caddy and on nginx.
6. GitHub Actions still offers an Intel macOS runner. If not, build x64 locally. **Unverified as of 2026-11-02.**

### Spike results so far

**2026-11-02: PHP 8.5.12 static build on the owner's Mac** (spc 2.8.5; script `spike/php/build.sh`). Risk 1 passed for 8.5. Versions 8.1 and 8.4 are not built yet.

- **Time:** 3.5 min to download sources (656 MB), 45 min for a clean build. OpenSSL takes about 7 min, ICU about 6 min, PostgreSQL about 5 min, and PHP itself about 18 min (cli + fpm).
- **Resources:** peak RAM about 500 MB. Disk use is about 2.6 GB for `source/` and 321 MB for `buildroot/`.
- **Output:** `php` and `php-fpm` are 67 MB each (23 MB gzipped). They link only `/usr/lib` and `/System` libraries, and the minimum macOS is 12.0.
- **Extensions:** all 31 requested extensions load, including `pdo_pgsql`.
- **TLS:** HTTPS from `file_get_contents` and `curl` works with no extra config, because the OpenSSL default cert file is `/etc/ssl/cert.pem`. This does not include the Devid CA, so D-008's `cacert.pem` is still needed.
- **Homebrew contamination:** the first attempt failed at link. clang searched `/usr/local/include` and picked up Homebrew's openssl@4 headers. Fix: `export SDKROOT=$(xcrun --show-sdk-path)` and a clean rebuild. Every build must set `SDKROOT` or run on a Homebrew-free machine.
- **Compiled-in ini paths:** the spc default `/usr/local/etc/php` collides with Homebrew PHP. The build now uses `/opt/devid/etc/php`.

**2026-11-02: fresh Laravel 13.39 app on the static PHP 8.5.12** (`spike/laravel`, runtime config in `spike/runtime/`):

- **Stack:** Caddy 2.11.7 on `http://127.0.0.1:8085`, `php_fastcgi` to a unix socket, and php-fpm with `pm = ondemand`. PostgreSQL 17 (DBngin) uses database `devid_spike`, with session, cache and queue drivers set to database (same as erdbpro-saas). `composer create-project`, `migrate` and page requests all work. Requests return 200: about 0.58 s cold, about 0.03 s warm. Sessions are written to PostgreSQL.
- **erdbpro-saas:** `composer check-platform-reqs` passes with this binary.
- **Missing extension:** `pdo_sqlite` and `sqlite3` were not in the list. The default Laravel skeleton and erdbpro-saas's `phpunit.xml` (`:memory:`) need them. They are added to `build.sh` but not rebuilt yet.
- **Idle RAM:** php-fpm master 15.2 MB with 0 workers (a worker of about 29 MB exits 10 s after the last request), Caddy 30.2 MB, CPU 0%. That is about 45 MB in total.
- **For comparison:** the running Valet stack (Homebrew php-fpm 8.4 with 3 idle workers, nginx, dnsmasq) shows about 41 MB RSS. Its processes are days old, so macOS memory compression may understate it. Devid with Caddy is therefore not lighter than Valet at idle. The gain over Valet is no Homebrew and per-site PHP versions, not RAM. Against Lerd + Podman (a 3–4 GB VM) the difference is large.

**2026-11-02: rebuild with SQLite and shared Xdebug/pcov** (`--build-shared=xdebug,pcov`):

- **Rebuild:** 16 min (libraries reused). `pdo_sqlite` and `sqlite3` are now compiled in, which resolves the gap above. The binaries still link only system libraries.
- **Risk 2 passed.** `xdebug.so` (581 KB) and `pcov.so` (34 KB) load into the static `php` and `php-fpm` via `zend_extension`/`extension`. Xdebug step debugging sent a DBGp `init` packet to a test listener.
- **Caveat:** spc fetched **Xdebug 3.6.0alpha1**. Pin a stable release before shipping.
- **erdbpro-saas test suite (Pest):** static PHP 8.5.12 passes 532/532 tests (11,753 assertions) in 175 s. Homebrew PHP 8.4 passes the same 532/532 in 183 s. The run left the project's git status clean.

**2026-11-02: PHP 8.3 and 8.4, and Xdebug pinned** (`PHP_VER=<x.y> spike/php/build.sh`, output in `out/<x.y>/`). Risk 1 is now proven for all D-009 versions.

| Version | Build (libraries cached) | Binary | Xdebug 3.5.3 in cli + fpm | pcov | Links to `/usr/local` |
|---|---|---|---|---|---|
| 8.5.12 | 15.8 min | 68 MB | yes | yes | none |
| 8.4.27 | 14.2 min | 65 MB | yes | yes | none |
| 8.3.36 | 12.7 min | 62 MB | yes | yes | none |

- **Xdebug pin:** `build.sh` now downloads Xdebug 3.5.3 (stable) from PECL instead of spc's 3.6.0alpha1.
- **erdbpro-saas:** static 8.4.27 passes 532/532 tests (173 s). It cannot run on any PHP 8.3, because its locked dependencies require PHP >= 8.4.1 even though `composer.json` says `^8.3`. This is a constraint issue in that project, not a Devid issue.
- **PHP 8.3:** a fresh Laravel 13.39 app created with static 8.3 resolves to Symfony 7.4, migrates on SQLite and passes its 2/2 tests.

**2026-11-02: HTTPS through a Devid CA, and two PHP versions side by side** (`spike/multi/setup.sh` and `test.sh`, state in the gitignored `spike/runtime/multi/`). No sudo and no system trust; `*.test` is pinned to 127.0.0.1 with `--resolve`, because `/etc/resolver` is not set up yet.

- **Setup:**
  - An EC P-256 root CA signs one leaf certificate per site (SAN, `serverAuth`, 825 days).
  - Caddy serves `https://blog.test:8443` through php-fpm **8.5** and `https://api.test:8443` through php-fpm **8.4**, each master with `pm = ondemand`.
- **8/8 checks pass:**
  - Both sites return 200 over HTTP/2, and `X-Powered-By` shows the expected PHP version for each site.
  - curl without the Devid CA is rejected (exit 60), so verification is real.
  - PHP 8.5 calls `api.test` over HTTPS and gets 200 from PHP 8.4, using only `curl.cainfo` from the Devid php.ini (system bundle plus the Devid CA). With `curl.cainfo` cleared the same call fails with error 60. HTTPS to public hosts still works.
  - Risk 3 is passed for PHP; browser trust needs the helper (Phase 2).
- **Idle cost with two versions:** php-fpm 8.5 master 15.4 MB, php-fpm 8.4 master 14.8 MB, Caddy 32.7 MB, about 63 MB in total with 0 workers. Each extra PHP version costs about 15 MB idle. The daemon could start a version's master only when a site on that version gets its first request; this is a Phase 2 design option, not decided.

**2026-11-02: erdbpro-saas served through Caddy, nginx and Apache** (`spike/webservers/`, state in the gitignored `spike/webservers/run/`). Risks 4, 5 and 6 are answered.

- **Setup:** one php-fpm 8.4 pool (`pm = ondemand`) behind all three servers, each with a Devid-CA certificate for `erdbpro-saas.test`: Caddy on :9443, nginx on :9444, Apache on :9445. GET requests only.
- **Identical results on all three:** `/` returns 200 (23,360 B), `/login` returns 200 (20,764 B) with the Inertia `data-page`, the Vite JS asset and `favicon.ico` return 200, an unknown path returns Laravel's 404, and every response is HTTP/2. `/.env` is never served (nginx 403 by a deny rule; Caddy and Apache return Laravel's 404).
- **nginx (risk 4):**
  - nginx 1.30.6 (stable) builds in about 2 min, statically linked with our OpenSSL 3.6.5, zlib and PCRE2. The result is 6.0 MB and links only `libSystem`.
  - Two pitfalls were found and fixed in `build-nginx.sh`:
    - When `-lssl` is not found, nginx's configure falls back to a hard-coded `-L/usr/local/lib`, which pulled in Homebrew's OpenSSL 4 even with `SDKROOT` set. The fix passes `-L<buildroot>/lib -lz` (our libcrypto needs zlib), and the script now fails the build on any `/usr/local` link.
    - The Laravel adapter needs `fastcgi_buffer_size 32k; fastcgi_buffers 16 16k;`. Without them, erdbpro's response headers (cookies, Vite preload links) give a 502 "upstream sent too big header".
- **Apache (risk 4):** macOS ships Apache 2.4.67 at `/usr/sbin/httpd` (Apple-signed) with `mod_proxy_fcgi`, `mod_ssl`, `mod_http2` and `mod_rewrite`. It runs as the user with a Devid-owned config (never `/etc/apache2`), and Laravel's `.htaccess` works. No Apache build is needed. Unknown: whether future macOS releases keep `httpd`.
- **Idle RAM of the web server alone:** Caddy 33.9 MB, nginx 7.8 MB (master + 1 worker), Apache 8.2 MB (2 processes). nginx and Apache are about 4x lighter than Caddy at idle.
- **CI (risk 6):** the GitHub-hosted image list (actions/runner-images README, 2026-11-02) offers x64 macOS as `macos-15-intel` and `macos-26-intel`; macOS 14 images are deprecated. Unverified: whether these labels count as standard (free-quota) runners or as paid larger runners.

**Phase 1 is done when** all of these work on the owner's Mac:
- ✅ (2026-11-02) `php -m` shows the full extension list for 8.3, 8.4 and 8.5.
- `xdebug.so` loads.
- ✅ (2026-11-02) HTTPS calls from PHP succeed, including site-to-site through the Devid CA.
- ✅ (2026-11-02) erdbpro-saas loads through the static php-fpm on Caddy, nginx and Apache.

### Phase 6 E1 spike (2026-11-03, 2026-11-04)

Shared extensions built separately against the static PHP build root load into Devid's released PHP 8.5.12 and 8.4.27, in the CLI and php-fpm, next to each other and to Xdebug (script `spike/ext/build.sh`):
- **apcu 5.1.28:** builds in 6–8 s, 91 KB, links only `libSystem`; works.
- **mongodb 2.5.5:** builds in about 4–5 min, 8.7 MB, carries its own static OpenSSL; BSON and TLS verification work, also next to PHP's OpenSSL.
- **ldap (php-src):** OpenLDAP 2.7.2 from spc (5.5 min), extension 388 KB; uses PHP's own OpenSSL; LDAPS bind verifies the certificate and host name.
- **imagick 3.8.1:** ImageMagick 7.1.2 from spc (29 min, mostly AVIF, JPEG XL and HEIC libraries), extension 21 MB; JPEG, PNG, GIF, WebP, AVIF, JPEG XL and TIFF work next to gd; HEIC read only, no PDF reading (needs Ghostscript); SVG works once ImageMagick is built with libxml2 (24 MB); gradients need a small ImageMagick patch and still fail in `objectBoundingBox` units (D-024); adds about 0.15 s to every CLI start.
- **ionCube Loader 14.0.0:** its license allows mirroring; loads into the released PHP 8.3.36 (CLI and php-fpm), and must come before Xdebug. ionCube's Intel Mac loaders stop at PHP 8.3 and are no longer maintained; 8.4 and 8.5 loaders exist for Apple silicon only.

Details, findings for the catalog build (load-time symbol check, which OpenSSL, CA trust, build paths, ImageMagick config files), open questions for E2 and what is still untested are in `docs/roadmap/phase-6.md`, "E1 results". After the spike, the gitignored build root in `spike/php` holds PHP 8.4.27 with OpenLDAP and ImageMagick.

### Phase 7 G1 spike (2026-11-05)

Release build of `crates/gui` (Tauri 2.12.5, system WKWebView) on the owner's Mac. Footprint as `footprint` and Activity Monitor show it. Details in `docs/roadmap/phase-7.md`, "G1 results".
- **Icon only:** 21 MB footprint (41 MB RSS), 0.00 s CPU in 5 minutes, no WebKit process. That is within the 30 MB limit, and about as much as the web server and php-fpm (nginx 7.8 MB plus a php-fpm master of 15 MB).
- **Window open on Sites:** about 82–115 MB in total. The app takes 41–46 MB, WebKit's WebContent process 39–67 MB and its Networking process 2.5 MB.
- **After the window closes:**
  - WebContent exits, but the app keeps about 20 MB, mostly graphics memory.
  - Restarting in place as icon-only (D-027) brings it back to 21 MB.
- **Builds:**
  - **Cold:** 8.5 min debug, 10.7 min release.
  - **Incremental release:** 2–3 min.
  - **Release binary:** 8.2 MB.
  - **Daemon and CLI builds:** unaffected (not a default member).

### Phase 8 A1 spike (2026-11-08)

Dev commands started the way the daemon will, plus a throwaway nginx in front of them. Details in `docs/roadmap/phase-8.md`, "A1 results".
- **Environment:** a launchd job has only the system `PATH`. `zsh -l -c` adds `cargo` in 10–220 ms. nvm loads only in an interactive shell (5.9 s, with gitstatus errors), so Devid adds nvm's `bin` itself.
- **GUI:** a window opened from a launchd job shows on screen, so `tauri dev` can run from the daemon.
- **Stop:** one SIGINT to the process group ends Vite (3 processes) and Next.js (5 processes).
- **Proxy:** Vite 6.4 and Next.js 16.4 need `Host: localhost:<port>`, and Next.js also needs the site's own `Origin` rewritten. Then pages, assets and the HMR WebSocket work through nginx, and foreign origins are still refused.
- **Cost:** detection of 19 folders takes about 3 ms warm. A Next.js dev server uses 941 MB RSS while it runs.
- **erd-builder-pro:** `PORT=3010 npm run dev:pg:local` ran next to the owner's own instance on 3000. It was ready in 14 s at 784 MB, served through the proxy rules, and stopped cleanly (6 processes). Its HMR runs on Vite's separate port 24678, which an HTTPS page cannot reach. That is a setting in the app (`server.hmr.server`), not in Devid.

## Machine state

**2026-11-09: devid 0.12.1 installed** (Phase 8 done). erdbpro-saas is also served on `127.0.0.1:8000` (`[apps.erdbpro-saas] port = 8000`), which the owner's static Cloudflare tunnel now targets in place of `php artisan serve`. erd-builder-pro is served again (proxy to its dev server on 3000), with its two commands saved (`dev:pg:local`, `tauri`). Share works through the site's local port or `:80`. New direct connections to `127.0.0.1:8088`/`8443` hang on this Mac (cause open; see ARCHITECTURE Unknowns).

**2026-11-07: resource use and a load test of the installed stack** (devid 0.7.0, nginx 1.30.6, PHP 8.4.27 and 8.5.12 with `pm = ondemand` and `pm.max_children = 4`, Devid.app running as an icon). Nothing was changed for the test.

- **Idle:** about 35 MB footprint in total (43 MB RSS), CPU 0%, 0 php-fpm workers. php-fpm 8.5 master 12 MB, php-fpm 8.4 master 9.6 MB, nginx master + worker 4.6 MB, daemon 2.9 MB, `devid-gui` 5.5 MB. Without the app, about 29 MB.
- **Load test setup:** ApacheBench 2.3 from macOS, HTTPS with keep-alive, run on the same Mac. All requests to a site reuse one session cookie, so erdbpro-saas's database session table does not grow. RAM is the RSS of php-fpm plus nginx, sampled every 0.3 s. No request failed.

  | Target | Requests / concurrency | Throughput | Latency p50 / p95 / max | Peak RAM |
  |---|---|---|---|---|
  | `erdbpro-saas.test/robots.txt` (static, nginx only) | 3000 / 10 | 2607 req/s | 2 / 27 / 145 ms | 27.8 MB, 0 workers |
  | `phpmyadmin.test/` (PHP 8.4) | 200 / 4 | 8.8 req/s | 450 / 597 / 780 ms | 90 MB, 4 workers (about 15 MB each) |
  | `erdbpro-saas.test/` (Laravel, PHP 8.5) | 100 / 4 | 4.9 req/s | 784 / 1094 / 1497 ms | 178 MB, 4 workers (about 37 MB each) |

- **Findings:**
  - nginx adds a few milliseconds per request; it is not the bottleneck.
  - PHP is CPU-bound on the 2 cores. One warm request takes about 450 ms on erdbpro-saas `/` and about 180 ms on phpMyAdmin; with 4 at once, each takes about twice as long. `pm.max_children = 4` fits this machine.
  - erdbpro-saas `/` is slow because of the app, not Devid. Opcache is on, and a fresh Laravel app on the same static PHP answered in about 0.03 s warm (spike results above). erdbpro-saas keeps sessions and cache in PostgreSQL and runs with `APP_DEBUG=true`. Unmeasured: how much changing those would gain.
  - `pm = ondemand` works as designed: workers exit about 11 s after the last request, and php-fpm plus nginx return to 28.4 MB.
  - The first request to erdbpro-saas `/` after idle took 6.1 s, the next ones 0.43–0.75 s. Cause not investigated.
- **Not tested:** concurrency above 4, HTTP/2 (ab speaks HTTP/1.0), Caddy and Apache. ab shared the 2 cores with the server, so throughput is somewhat understated.

**2026-11-06: devid 0.7.0 and Devid.app installed** (owner ran `devid self-update`, then `devid setup --gui`). `~/Applications/Devid.app` runs as a menu-bar icon after its window closes. At login, sites are served and the app does not open (the app's login item is off).

**2026-11-04: PHP 8.4 and 8.5 reinstalled with the D-022 build** (owner ran `devid php install 8.5` and `devid php install 8.4`, release `2026.11.03-4`). Both now include mysqli, readline and soap in the CLI and php-fpm; `php.ini` was kept; php-fpm 8.5 restarted on the new binary; `erdbpro-saas.test/login` 200 (0.1 s warm) and `:8000` unaffected.

**2026-11-03: Valet removed** (owner ran `valet stop`, then `valet uninstall --force`, `devid helper install` and `composer global remove laravel/valet`).

- Gone: Valet itself, Homebrew `php` / `php@8.4` / `nginx` / `dnsmasq`, Valet's CA and certificates in the keychain, and its sudoers and loopback entries.
- Left behind (harmless, the owner may delete them):
  - `~/.config/valet` (old configs and site certificates; Valet's uninstall did not remove the folder);
  - `/usr/local/etc/php-valet-bak<timestamp>` (old php.ini files);
  - `/etc/resolver/test.devid-backup` (Valet's resolver). `devid uninstall` would restore it and point `.test` at a dnsmasq that no longer exists, so removing it (`sudo rm`) is cleaner.
- `valet uninstall` deleted `/etc/resolver/test`; `devid helper install` put Devid's back.
- The two `php@8.4` PATH lines in `~/.zshrc` were removed (backup `~/.zshrc.bak`). New terminals get only Devid's `php` (8.5.12) and `composer`.
- `php artisan serve` for erdbpro-saas (the tunnel's `:8000`) runs on Devid's PHP through the shim since v0.2.1.
- Checked after the removal: `devid doctor` all ok; `phpmyadmin.test` and `erdbpro-saas.test` 200; `:8000` 200.
- devid 0.2.1 is installed (`devid self-update`).

**2026-11-02: `.test` switched from Valet to Devid** (owner ran `devid helper install`).

- Devid's daemon (home `~/.devid`) serves `~/Projects` (parked) on nginx with static PHP 8.5, the same version Valet used for every site.
- `/etc/resolver/test` points to Devid's DNS (127.0.0.1:53535). Valet's file is kept as `/etc/resolver/test.devid-backup`.
- The pf anchor `com.apple/devid` redirects 127.0.0.1:80/443 to 8088/8443, and the LaunchDaemon `dev.devid.pf` reloads it at boot.
- The Devid CA is trusted (SSL only, name-constrained to `.test`) in the System keychain. Brave shows `https://erdbpro-saas.test` as secure, issued by "Devid Local CA".
- Only `erdbpro-saas` and `phpmyadmin` still exist among Valet's 9 secured sites. The other 7 were leftover configs for deleted folders.
- The cloudflared tunnel targets `127.0.0.1:8000` and ports 3xxx, so the switch does not touch it; `:8000` was verified 200 afterwards.
- **Since M6 (2026-11-02, the owner ran `devid setup`):**
  - launchd runs the daemon from `~/.devid/bin/devid` (LaunchAgent `dev.devid.daemon`; starts at login, restarts on a crash);
  - `~/.zshrc` line 153 puts `~/.devid/bin` before Homebrew's `php@8.4`, so new terminals get Devid's `php` (8.5.12 static) and `composer` (2.11.1);
  - `devid doctor` is all ok except that Valet still runs.
- **Since Phase 5 (2026-11-02):** everything Devid runs comes from releases:
  - PHP 8.4.27 / 8.5.12 and nginx 1.30.6 from `devid-binaries` release `2026.11.02-3`, installed with `devid php install` / `devid server install`;
  - `devid` 0.1.0 itself, installed with `curl … install.sh | sh`.

  Updates are `devid self-update` and `devid update`. The local `spike/` builds are no longer used at runtime.
- Rollback (until 2026-11-03): `devid uninstall` (restores Valet's resolver), then `valet start`. Superseded: Valet has been removed.
- Valet (root nginx, dnsmasq, php-fpm) kept running without traffic until the owner stopped and removed it on 2026-11-03.

### Before the switch (2026-11-01)

- Laravel Valet serves 9 `.test` sites. It uses Homebrew `php@8.4`, `nginx` and `dnsmasq`, which run as root LaunchDaemons. Devid conflicts with it on ports 80/443 until Valet is stopped.
- The cloudflared tunnel runs as the system daemon `com.cloudflare.cloudflared` from `/usr/local/bin/cloudflared`, which is a symlink into Homebrew. Before Homebrew is removed, replace it with the official binary at the same path. The tunnel must keep working.
- The Homebrew agent `sh.brew.cloudflared` runs no tunnel and can be removed.
- Node comes from nvm. PostgreSQL comes from DBngin (PG 17 on port 5432).
- Homebrew removal has not started. First run `brew bundle dump --file=~/Brewfile-backup`.

## Working rules

- Reply to the owner in Bahasa Indonesia.
- Commit and push only on request. Do not add a "Generated with Claude Code" line to PR or issue text.
- Ask before any installer or system-level change: sudo, LaunchDaemons, `/etc/resolver`, CA trust.
