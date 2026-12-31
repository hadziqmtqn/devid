# Decisions

> Scope: decisions that constrain Devid's design
> Verified against: 2026-12-30
> Status: current

Never delete an entry. When a decision is replaced, mark it `superseded by D-xxx`.

| ID | Date | Status | Decision |
|---|---|---|---|
| D-001 | 2026-11-01 | accepted | Build our own native app: no Homebrew, no VM |
| D-002 | 2026-11-01 | accepted (`gui` crate dropped by D-012) | Rust workspace: `daemon`, `cli`, `helper`, `gui` |
| D-003 | 2026-11-01 | superseded by D-012 | GUI: Tauri v2 + React + Tailwind + shadcn/ui, menu bar first |
| D-004 | 2026-11-01 | accepted (version range superseded by D-009) | PHP 8.1 to latest from static-php-cli builds, php-fpm with `pm = ondemand` |
| D-005 | 2026-11-01 | accepted (default changed to nginx by D-015; all three implemented in M7) | One global web server: Caddy (default), nginx, Apache |
| D-006 | 2026-11-01 | superseded by D-058 (the binaries) and D-061 (Devid runs them, Phase 14) | Databases are out of scope (DBngin is used) |
| D-007 | 2026-11-01 | accepted (applies to the TUI page structure, D-012) | UI follows macOS System Settings, per the approved prototype |
| D-008 | 2026-11-02 | accepted | How to ship static PHP binaries (details below) |
| D-009 | 2026-11-02 | accepted (8.6 added by D-062) | Supported PHP versions: 8.3, 8.4, 8.5; no 8.1 or 8.2 |
| D-010 | 2026-11-02 | accepted | Personal use first; a public release needs a prominent notice |
| D-011 | 2026-11-02 | accepted | v1 scope: sites, PHP versions, HTTPS, parked folders |
| D-012 | 2026-11-02 | accepted | v1 is CLI + TUI; GUI deferred; all logic in the daemon |
| D-013 | 2026-11-02 | accepted (Windows "not planned" superseded by D-019) | v1 is macOS only; OS-specific code isolated in a `platform` module |
| D-014 | 2026-11-02 | accepted | Install with `install.sh` plus `devid setup`/`doctor`/`uninstall`; no Node |
| D-015 | 2026-11-02 | accepted | nginx is the default web server; Caddy and Apache stay selectable |
| D-016 | 2026-11-02 | accepted ("the code stays private" superseded by D-043; amended by D-072 for Node.js, Bun and pnpm) | Binaries are built and released from a separate public repo, `devid-binaries`; the code stays private |
| D-017 | 2026-11-02 | accepted | TUI colors: semantic, from the terminal's own 16-color palette; not the prototype's exact colors |
| D-018 | 2026-11-03 | proposed | Local HTTPS and the system pieces on other operating systems |
| D-019 | 2026-11-03 | accepted (direction, not scheduled; desktop app technology and timing set by D-023) | After v1: a desktop app and support for every OS (macOS arm64, Linux, Windows) |
| D-020 | 2026-11-03 | superseded by D-021 | Users add PHP extensions that are not bundled: prebuilt loaders such as ionCube first, PECL builds second |
| D-021 | 2026-11-03 | accepted (direction; the Phase 6 spike confirms feasibility) | Extra PHP extensions come only from a Devid catalog built from trusted sources; no user-supplied `.so`, no compiling on the user's Mac |
| D-022 | 2026-11-03 | accepted | Add mysqli, readline and soap to the bundled PHP build (CodeIgniter 4 and WordPress need mysqli) |
| D-023 | 2026-11-04 | accepted (Phase 7, after Phase 6; the G1 spike confirms idle RAM; reference and frontend source amended by D-026) | The desktop app is a Tauri v2 menu-bar app with the prototype's plain HTML, no Node; another daemon client |
| D-024 | 2026-11-04 | accepted | imagick in the catalog keeps every format and adds SVG; Devid ships its ImageMagick config |
| D-025 | 2026-11-04 | accepted | No ionCube Loader in the catalog |
| D-026 | 2026-11-05 | accepted (Phase 7) | The revised prototype is the desktop app's reference, ported to plain HTML; English UI, a 1080×680 window, the padlock-and-prompt logo |
| D-027 | 2026-11-05 | accepted (Phase 7, from the G1 spike) | When its window closes, the desktop app restarts itself in place as icon-only, so the window's memory goes back to the system |
| D-028 | 2026-11-06 | accepted (built in G3) | The daemon checks for updates every 20 minutes (configurable); the menu-bar icon and Settings show a dot when there are any |
| D-029 | 2026-11-06 | accepted | A parked site can be removed (ignored) and restored; its folder is never touched |
| D-030 | 2026-11-06 | accepted (amends D-023's "no Dock icon") | While its window is open, the desktop app is in the Dock and Cmd+Tab with the padlock-and-prompt icon; at idle it is in the menu bar only |
| D-031 | 2026-11-06 | accepted | Two login settings: "Serve sites at login" (nginx and PHP, on by default) and "Open Devid at login" (the app, off by default) |
| D-032 | 2026-11-06 | accepted ("stays private" superseded by D-043; the downloads part stands) | The `devid` source stays private; downloads, the desktop app included, come from `devid-binaries`, whose README and release notes carry D-010's notice |
| D-033 | 2026-11-06 | accepted (the guide's home moved by D-034) | The user guide is public, in `devid-binaries` |
| D-034 | 2026-11-06 | accepted | A website, `devid-site`, with the landing page and the docs |
| D-035 | 2026-11-08 | accepted (Phase 8); amended by D-072 | Each site has a serving mode (`php`, `static`, `proxy`), filled in by a detected preset (Laravel, CodeIgniter, Node, Vite …); the user can change both |
| D-036 | 2026-11-08 | accepted (Phase 8) | A site can have named user commands that the daemon starts and stops, one by one or all at once; never at login, never by themselves |
| D-037 | 2026-11-08 | accepted (Phase 8; schedules D-011's deferred share/tunnel) | A site can also be served on a local port for tunnels; "Share" runs a Cloudflare quick tunnel on demand |
| D-073 | 2026-12-30 | accepted 2026-12-30 (Phase 22; extends D-058 and D-061) | Valkey 9.1, compatible with Redis, as a fifth engine built from source, off until started, on 127.0.0.1 without accounts, with at most 128 MB of data saved to disk within 5 minutes; and a viewer of its contents in the app for people without technical knowledge |
| D-072 | 2026-12-28 | accepted 2026-12-28 (Phase 21; follows D-060; amends D-016 and D-035); done in 0.28.0 2026-12-30 | Devid installs Node.js 22, 24 and 26, Bun and pnpm from their makers, checked against a manifest of ours, and Yarn through Corepack; the user's own Node stays the default where there is one; `devid new ghost` makes a Ghost site on them |
| D-071 | 2026-12-26 | accepted 2026-12-26 (Phase 20; extends D-058 and D-061); K1 confirmed it the same day; done in 0.27.0 2026-12-27 | MariaDB as a fourth database engine next to MySQL: the LTS series 11.8 and 12.3, the official Linux and Windows builds mirrored and macOS built from source, since MariaDB publishes no macOS build; its own server, port, data and accounts, off until started |
| D-070 | 2026-12-23 | accepted 2026-12-23 (builds on D-043) | Devid's three repositories are copied to GitLab by one GitHub Actions workflow in `devid`: every branch and tag, not releases, issues or pull requests; GitHub stays the source |
| D-069 | 2026-12-20 | accepted 2026-12-20 as a direction (Phase 19; supersedes D-059's "the Linux desktop app comes only on request", continues D-057's "the app on Linux after them"); confirmed by X1 on 2026-12-24, without a tray icon in the first release; done in 0.26.0 2026-12-26 | The desktop app comes to Linux (Ubuntu and the Arch-based distributions, x86_64) after Phase 17, so every system Devid supports has it; the same Tauri app on the distribution's WebKitGTK, opt-in through `devid setup --gui` as on macOS; on Linux a normal window from the application menu, whose closing ends the app but never the daemon, its sites or databases, with a tray icon only as an optional extra; notifications, the folder dialog, the terminal and the file manager get Linux sides; a spike on the owner's VMs settles the details first |
| D-068 | 2026-12-19 | accepted 2026-12-19 (Phase 17; supersedes D-066's logon task) | On Windows the daemon runs in the background, in session 0: a Task Scheduler task with an S4U logon (the user's identity, no password stored) at boot, registered in setup's UAC step since only the user's own elevated token may (amended 2026-12-19; a standard account keeps the logon task in its session); a small Windows service as LocalService, from a copy under Program Files, signals the daemon at preshutdown so the databases stop cleanly; setup grants the user "Log on as a batch job" in its UAC step; when Task Scheduler does not run the task, setup starts the daemon without it (amended 2026-12-24) |
| D-067 | 2026-12-01 | accepted 2026-12-01 (Phase 18; builds on D-012, D-052, D-055 and D-061, kept apart from D-066); done in 0.24.0 2026-12-01 | `devid mcp`: an MCP server over stdio that coding agents start themselves and that exits when its stdin closes; no resident process; it reaches the daemon only through `protocol::request`, so Phase 17's transport serves it; Devid's own JSON-RPC layer, not `rmcp`; read-only tools by default, tools that change something only with `--allow-changes`; nothing with sudo, trust, Share or DBngin's servers; `devid mcp add claude\|codex` runs the agent's own command, and an AI Agents page in the app, outside Settings, does it in one click |
| D-066 | 2026-11-30 | accepted 2026-11-30 as a direction (Phase 17; continues D-044, builds on D-013, D-019 and D-065, amends D-004 and D-008 for Windows); W1 on GitHub's runners done 2026-12-01, on the owner's VM 2026-12-13; amended 2026-12-01 (W3b's processes; ships as 0.25.0, since D-067's MCP took 0.24.0; W3c's PHP pool and wake port) and 2026-12-13 (the VM: the Visual C++ DLLs beside php.exe, the console policy, the logon task's time trigger); done and released in 0.25.0 on 2026-12-24 | Devid comes to Windows 11 x64 with the daemon, the CLI, the TUI and the desktop app. Proposed: `.test` through an NRPT rule to Devid's DNS on `127.0.0.1:53`, subdomains included; the CA in the machine's Root store; the web server on `127.0.0.1:80/443`; PHP from the PHP project's NTS builds through php-cgi, started on demand by the daemon; the daemon's API on a named pipe; nginx and Caddy, not Apache; Windows 10 and arm64 out |
| D-065 | 2026-11-28 | accepted 2026-11-28 (Phase 16; builds on D-008, D-035, D-061 and D-063); S1 to S4 done 2026-11-28; done in 0.23.0 2026-11-29 | Every site also answers on one level of subdomains, `<sub>.<name>.test`, with one certificate for `<name>.test` and `*.<name>.test` from the same CA, on nginx, Caddy and Apache, proxy sites included; MySQL and PostgreSQL accounts may be allowed to create databases (MySQL by the `<name>_` prefix, PostgreSQL `CREATEDB`); `devid new wordpress --multisite subdomain|subdir` |
| D-063 | 2026-11-25 | accepted 2026-11-25 (Phase 15; builds on D-035, D-036, D-054 and D-061); done in 0.22.0 2026-11-27 | `devid new` creates projects with each framework's official tool: blank PHP, Laravel and its starter kits, WordPress (WP-CLI, a Devid MySQL account), Symfony, CodeIgniter 4, static, and Node.js (Vite's React, Vue, Svelte and vanilla, Next.js, Nuxt, SvelteKit, Astro, an Express API) on the user's own Node; the daemon runs the job, and the project is served at `https://<name>.test` with its database, Mail and dev-server commands set up |
| D-062 | 2026-11-25 | accepted 2026-11-25 (amends D-009); done in 0.20.1 2026-11-25 | PHP 8.6 joins 8.3, 8.4 and 8.5 in devid 0.20.1, built with static-php-cli 2.8.5 plus small fixes for 8.6 only, Xdebug 3.6.0alpha1, phpredis 6.4.0RC1 and pcov's fix commit; 8.3 stays until 2027-12-31; 8.5 stays the default until Xdebug 3.6.0 is stable and the catalog builds for 8.6, which has imagick, ldap and mongodb so far |
| D-061 | 2026-11-25 | accepted 2026-11-25 (Phase 14; supersedes what D-006 left, builds on D-058 and D-060); D2 and D3 in 0.20.1, off by default; done in 0.21.0 2026-11-26 | Devid runs D-058's MySQL, PostgreSQL and MongoDB: one server per engine under the daemon, on 127.0.0.1 at the usual port or the next free one, data in `~/.devid/data` that `uninstall --purge` keeps, accounts with generated passwords that one command creates or resets, the main MySQL and PostgreSQL account without a password, and `devid db` in the CLI, the TUI and the app |
| D-060 | 2026-11-24 | accepted 2026-11-24 (an order; D-035 stands) | After Phase 13, the next phase wires D-058's databases into Devid; Node and Bun runtimes come later, in a phase of their own |
| D-059 | 2026-11-24 | accepted 2026-11-24 (Phase 13; extends D-057); done in 0.20.0 2026-11-24; "the Linux desktop app comes only on request" superseded by D-069 (2026-12-20) | Arch-based Linux: plain Arch first, then CachyOS and EndeavourOS; each part chosen by what the system has (p11-kit or Debian CA tools, systemd-resolved on or off), setup may turn systemd-resolved on and uninstall restores it, and fish gets a PATH file on every system; tested on GitHub's runners (Arch under QEMU/KVM) and a KDE Plasma VM on the old Mac |
| D-058 | 2026-11-24 | accepted 2026-11-24 (supersedes D-006 in part) | Database binaries for every Devid platform: official MySQL and MongoDB builds mirrored, PostgreSQL built from source, in a release track of their own; Devid does not run them yet |
| D-057 | 2026-11-23 | accepted 2026-11-23 (Phase 12; narrows D-044); L1 details 2026-11-23; L2 runtime 2026-11-23; L3 daemon 2026-11-23; L4 release build 2026-11-23; done in 0.19.0 2026-11-24 | Linux comes as Ubuntu 24.04 and 26.04 LTS on x86_64, with the CLI and the TUI: systemd-resolved for `.test`, an nftables redirect for ports 80/443, the system CA store plus NSS, a systemd user unit, and glibc PHP builds so `.so` extensions load; tested on GitHub's Ubuntu runners and, for the desktop, on the owner's Xubuntu machine over SSH |
| D-056 | 2026-11-22 | accepted 2026-11-22 (Phase 11) | Vite over HTTPS for Laravel sites: a PHP site's commands get `VITE_DEV_SERVER_KEY` and `VITE_DEV_SERVER_CERT` with the site's Devid certificate when the project's `.env` has `APP_URL` on the site's host and sets neither; otherwise the clients say how to fix `APP_URL` |
| D-055 | 2026-11-22 | accepted 2026-11-22 (the owner's request) | The app's site detail puts explanations in tooltips: an (i) after each title, the notes under the cards in their headings' tooltips; what needs action stays on the page, and a status is said once |
| D-054 | 2026-11-21 | accepted 2026-11-21 (Phase 10; amends D-036, D-040); amended 2026-11-21 (O4), 2026-11-22 (O5) and 2026-12-30 | Dev servers on demand: a proxy site can name one saved command that its first request starts (the request waits for it) and that stops after the site has been idle for a set time (10 min by default); off by default, on nginx, Caddy and Apache |
| D-053 | 2026-11-20 | accepted 2026-11-20 (amends D-014) | Devid's commands on PATH for every shell: `php8.3`–`php8.5`, `nginx`, `caddy` and `mailpit` join `php` and `composer` as shims, the PATH line goes into `~/.zshenv` and `~/.zshrc`, and Settings › Terminal, `devid path on/off` and the TUI add or remove it |
| D-052 | 2026-11-20 | accepted 2026-11-20 | The target machine is the owner's Apple M1 (8 cores, 8 GB RAM, macOS 26), not the Intel Mac; RAM is the tightest budget; Intel stays supported |
| D-051 | 2026-11-16 | accepted 2026-11-17 (amends D-049) | The app's inbox shows an email's HTML through its own `mailview:` scheme: its own CSP without scripts, a sandboxed frame, and links that open in the browser |
| D-050 | 2026-11-16 | accepted (amends D-049) | New-mail notifications use the legacy NSUserNotification API, since UserNotifications refuses an ad-hoc signed app; they show the sender and the subject |
| D-049 | 2026-11-16 | accepted (Phase 9; schedules D-011's deferred mail catcher) | Mail: Devid ships the official Mailpit build and runs it when Mail is on (off by default); 0.15.0 opens Mailpit's inbox in the browser, a later 0.15.x shows the inbox in the app (both ship in 0.15.0: D-051) |
| D-048 | 2026-11-16 | accepted (amends D-027, D-039) | The desktop app restarts through LaunchServices (`open -n`), not by replacing itself with `exec` |
| D-047 | 2026-11-15 | accepted (amends D-014) | Ports 80/443 are checked live, since another app can switch pf off on loopback; `devid helper install` undoes that |
| D-046 | 2026-11-14 | accepted (completes D-044, amends D-010) | Apple silicon: every build is native on its own GitHub runner, and a release is smoke-tested with the real PHP and nginx on both arches before it is published |
| D-045 | 2026-11-14 | accepted (amends D-043) | Issues move from `devid-binaries` to `devid`, next to the code; `devid` gains a contributor guide and a security policy |
| D-044 | 2026-11-14 | accepted (amends D-019) | Platforms come one at a time: Apple silicon, then Debian-based Linux, then Windows |
| D-043 | 2026-11-13 | accepted (supersedes part of D-032) | The `devid` source is public under the GNU AGPL v3; binaries and releases stay in `devid-binaries` |
| D-042 | 2026-11-12 | accepted (amends D-035) | A new proxy site whose default dev server port another site uses gets the next free port, saved |
| D-041 | 2026-11-12 | accepted (amends D-036) | A proxy site's commands get its dev server port ("Forward to") as `PORT` |
| D-040 | 2026-11-09 | accepted (amends D-036) | Commands that a Devid-made restart (an update, `devid setup`) interrupts start again in the new daemon; never at login or after a crash |
| D-039 | 2026-11-09 | accepted | The desktop app updates devid in the background and reopens as the new version; Terminal only for a step that needs sudo |
| D-038 | 2026-11-08 | accepted (amends D-016's release layout) | The newest stable devid is GitHub's "Latest" release in `devid-binaries`; the PHP/nginx builds move to a rolling `runtime-latest` release; tags with a suffix are pre-releases |

## D-001: native app, no Homebrew, no VM

- **Context:** a 2-core Intel Mac with 16 GB RAM; idle resources matter.
- **Rejected:** Lerd + Podman (VM uses 3–4 GB), Yerd and EnvKit (Apple Silicon only), Herd (owner preference), zerobrew, php.new.
- **Consequence:** we own PHP builds, web server binaries, DNS and the CA.

## D-004: static PHP, `pm = ondemand`

- **Context:** keep idle RAM near zero and avoid Homebrew dylib chains.
- **Consequence:** we must rebuild for every PHP patch release and every dependency CVE. 8.1 is marked EOL in the UI.

## D-005: one global web server

- **Consequence:** there is no per-site server choice. The nginx static build and the Apache source are still open risks (see PROJECT_CONTEXT).

## D-008: shipping static PHP binaries (proposed 2026-11-02, accepted 2026-11-02)

**Context:** static binaries cause seven problems:
1. Extensions are fixed at build time.
2. Xdebug needs to be loaded as a shared extension.
3. Ini paths are compiled in.
4. Statically linked OpenSSL ignores the macOS Keychain.
5. We become responsible for security rebuilds.
6. Codesigning and the hardened runtime block JIT.
7. Binaries are large (ICU data alone is about 30 MB).

**Proposed direction:**
- A fixed extension set; no pecl in v1.
- Xdebug and pcov as separate `.so` files, off by default.
- `PHPRC` and `PHP_INI_SCAN_DIR` always set by the daemon and the shims.
- A Devid `cacert.pem` (Mozilla bundle plus the Devid CA).
- A weekly CI job that rebuilds on new php.net releases and publishes `manifest.json`.
- JIT off by default.
- Per-version on-demand download with a sha256 check.

See ARCHITECTURE, "PHP runtime".

**Fallback:** if static php-fpm cannot load `xdebug.so`, switch to our own dynamic builds. The libraries are bundled in each version's folder and relinked to `@rpath`. This also enables `phpize` and pecl. Estimated cost: 1–2 extra weeks on the build pipeline.

**Accept when:** Phase 1 confirms risks 1–3 in PROJECT_CONTEXT. Met on 2026-11-02; the owner accepted the risks and the direction above. The fallback is not needed.

**Evidence so far (2026-11-02):** on the owner's Mac, PHP 8.5.12 builds static, loads shared `xdebug.so` and `pcov.so`, serves Laravel through Caddy, and passes erdbpro-saas's 532 tests. The fallback is likely unnecessary. Still open:
- ~~builds for 8.3 and 8.4~~ done 2026-11-02;
- ~~HTTPS to `.test` sites through the Devid CA~~ done 2026-11-02 for PHP clients (browser trust is a Phase 2 helper task);
- ~~pinning a stable Xdebug~~ done 2026-11-02 (3.5.3).

## D-009: supported PHP versions (accepted 2026-11-02)

- **Context:** all of the owner's Laravel projects run on PHP 8.3 or newer. PHP 8.1 is EOL. PHP 8.2 receives security fixes only until the end of 2026. Each supported version costs about 20 minutes of CI per architecture on every release.
- **Decision:** support PHP **8.3, 8.4 and 8.5**. Build and test the fully supported versions (8.5, then 8.4) first; 8.3 is security-only but still required. New sites default to the newest version. 8.1 and 8.2 are not supported.
- **Going forward:** add a new PHP minor version once static-php-cli builds it. When a version reaches end of life, mark it EOL in the UI and stop building it. This replaces the "8.1 to latest" range in D-004.
- **Amended by D-062 (2026-11-25):** PHP 8.6 joins before static-php-cli releases support for it, with small fixes for 8.6 only. New installs keep 8.5 as the default rather than the newest version until 8.6's Xdebug is stable and the catalog builds for it, and 8.3 stays until 2027-12-31.

## D-010: personal use first (accepted 2026-11-02)

- **Context:** Devid is built for the owner's own Intel Mac. An Apple Developer Program membership costs USD 99/year and is only needed to notarize builds for other machines.
- **Decision:** treat Devid as a personal tool for now. There is no Apple Developer membership and no notarization; builds are ad-hoc signed.
- **Consequences:**
  - Phase 5 shrinks to ad-hoc signing and a simple self-update.
  - arm64 builds are deferred until there is a public release. The pipeline stays able to produce them.
- **If Devid goes public:** add a prominent notice in the README, on the download page and on first launch. It must say:
  - this is a personal project provided as-is, without warranty;
  - which builds are unsigned or not notarized, and how to open them;
  - the tested platforms (Intel macOS 14 at the time of writing);
  - that the helper makes system changes (`/etc/resolver`, CA trust, ports 80/443) and how to undo them.

  Choosing a license, a signing approach and an arm64 test plan are separate decisions to make at that point.

## D-011: v1 feature scope (accepted 2026-11-02)

- **In v1:** sites served at `*.test`, multiple PHP versions with a per-site version, HTTPS through the local CA, and parked folders (every subfolder of a parked folder becomes `<name>.test`, as in Valet).
- **Deferred:** mail catcher, dump viewer, log viewer, and share/tunnel. Revisit after v1 is in daily use.
- **Out of scope:** databases (D-006).

## D-012: CLI and TUI instead of a GUI for v1 (accepted 2026-11-02, supersedes D-003)

- **Context:**
  - The owner opens a tool like this briefly, well under an hour a day. A menu-bar GUI would stay resident all day; its WebView cost is estimated at 50–100 MB (not measured), more than the whole PHP + Caddy stack (about 45 MB, PROJECT_CONTEXT).
  - Devid is for personal use first (D-010).
- **Decision:**
  - v1 ships one Rust binary, `devid`. With no arguments it opens a ratatui TUI; subcommands cover every action for scripting.
  - The TUI pages follow the approved prototype: Sites, PHP, Server, Logs, Settings.
  - Logs is a simple tail of the php-fpm and Caddy error logs. A full log viewer stays deferred (D-011).
  - The `gui` crate is dropped; Tauri, React and shadcn are not used.
- **Consequences:**
  - Nothing runs in the background except the daemon and the services it supervises.
  - There is no menu-bar status icon; `devid status` and daemon-sent macOS notifications replace it.
- **GUI later:** possible without reworking the daemon, as long as all behaviour stays behind the daemon's socket API (ARCHITECTURE, "Client rule"). A GUI would then be another client. Choose the technology (Tauri, or a small native Swift menu-bar app) at that time, and measure its idle RAM first.

## D-014: installer (accepted 2026-11-02)

- **Context:** Devid is a single Rust binary. A Node-based installer would depend on the owner's nvm-managed Node, and a tool that manages the environment should not depend on it.
- **Decision:**
  - `install.sh` (repo root, POSIX `sh`, no sudo) detects OS and CPU and downloads the release asset `devid-<os>-<arch>` with `checksums.txt`. It uses `gh` while the repo is private and plain `curl` once it is public. It verifies SHA-256, installs to `~/.devid/bin/devid`, and runs `devid setup`.
  - `devid setup` is idempotent. It downloads Caddy and PHP (sha256-checked), installs the daemon as a user LaunchAgent, then lists the system changes and asks for sudo once for the helper (`/etc/resolver/test`, CA trust, ports 80/443). *(Updated 2026-11-03, v0.2.3: as built, setup installs the binary, PATH, LaunchAgent, composer and the helper first, then downloads PHP 8.5 and nginx (nginx replaced Caddy as the default in D-015). `--php <ver>` (repeatable), `--server <name>`, `--no-php` and `--no-server` change that choice; anything already installed is skipped.)*
  - `devid doctor` reports each component with a fix hint.
  - `devid uninstall` reverses every change made by `setup`.
- **Release contract:** every release publishes `devid-darwin-x86_64` (and `devid-darwin-arm64` once D-010 allows it) plus a `checksums.txt` in `shasum -a 256` format.
- **Status:** `devid setup`, `doctor` and `uninstall` are implemented (M6, 2026-11-02). Phase 5 R4 points `install.sh` at the public `devid-binaries` repo (D-016) and the rolling `devid-latest` release: plain `curl`, SHA-256-checked.

## D-013: macOS only for v1 (accepted 2026-11-02)

- **Context:** the CLI, TUI, Caddy and static-php-cli are cross-platform. DNS, CA trust, privileged ports, background services and php-fpm differ per OS; for example, Windows has no php-fpm.
- **Decision:** v1 targets macOS only. All OS-specific code (resolver, CA trust, port binding, service install, shims) lives in a `platform` module and in the `helper` crate. The rest of the daemon must not call macOS APIs directly.
- **Later:** Linux means a second `platform` implementation. Test it on GitHub Actions Ubuntu runners and a small VPS (1 vCPU / 1 GB is enough to run Devid, but not to build PHP), never in a local VM on the owner's laptop. Windows is a much larger effort and is not planned. *(Superseded by D-019: Windows is now a long-term goal.)*

## D-015: nginx as the default web server (accepted 2026-11-02)

- **Context:** the web server spike (PROJECT_CONTEXT, 2026-11-02) served erdbpro-saas identically on all three servers. At idle the web server alone uses Caddy 33.9 MB, nginx 7.8 MB and Apache 8.2 MB. Caddy's main advantage, automatic HTTPS, is unused because Devid manages its own CA and certificates.
- **Decision:**
  - `devid setup` activates **nginx** by default. It is our own static build, about 6 MB and about 2 min to build (`spike/webservers/build-nginx.sh`).
  - **Caddy** (official binary) and **Apache** (macOS `/usr/sbin/httpd`) remain selectable at any time, for example `devid server use caddy` or the TUI Server page.
  - Only one is active at a time (D-005), with the same site configuration rendered for each.
- **Consequences:**
  - The nginx adapter must include the Laravel FastCGI buffer settings (`fastcgi_buffer_size 32k; fastcgi_buffers 16 16k;`).
  - The nginx build joins the CI pipeline and is subject to the same no-`/usr/local` link check.

## D-016: binaries in a separate public repository (accepted 2026-11-02)

- **Context:**
  - Phase 5 needs CI builds and downloadable releases.
  - The `devid` repo is private: GitHub-hosted macOS minutes count 10x against a private quota (a full PHP build is roughly 500–800 quota minutes), and assets in a private release need a GitHub token to download, which the daemon should not need.
- **Options considered:**
  - make `devid` public: needs the D-010 notice and a license now;
  - keep everything private with frugal CI: quota risk, and the daemon needs a `gh` token;
  - build on the owner's Mac: heavy on the 2-core laptop, and the release step is manual.
- **Decision:** a public repository, `hadziqmtqn/devid-binaries`, holds the PHP and nginx build scripts, their CI and all releases. The private `devid` repo builds only the `devid` binary and uploads it there with a fine-grained token limited to that repository.
- **Consequences:**
  - CI for the heavy builds is free.
  - Installed Devid downloads without a token.
  - `install.sh` can use plain `curl`.
  - Anyone can see the build scripts and download the binaries, which are open-source software plus the compiled `devid`; the Devid source stays private.
  - `install.sh`'s `REPO` changes to `devid-binaries` in R4.
- **Plan:** `docs/roadmap/phase-5.md`.
- **Amended by D-038 (2026-11-08):** devid releases are now GitHub's "Latest" in `devid-binaries`, and the PHP/nginx builds are read from `runtime-latest`.
- **Amended by D-043 (2026-11-13):** the `devid` source is public under the AGPL. The binaries and releases stay in `devid-binaries`.
- **Amended by D-072 (2026-12-28, released 2026-12-30):** Node.js, Bun, pnpm and Corepack come straight from their makers; `devid-binaries` holds only the manifest they are checked against (`node-latest`).

## D-017: TUI colors (accepted 2026-11-02)

- **Context:** the approved prototype is a macOS System Settings–style GUI with its own colors. The v1 interface is a TUI (D-012), and terminals use many themes (dark, light, custom).
- **Options considered:**
  - monochrome: always readable, but running/failed are hard to scan;
  - the prototype's exact truecolor palette: clashes with terminal themes, low-contrast greys on dark backgrounds, and not every terminal supports truecolor;
  - **semantic colors from the terminal's palette**.
- **Decision:** use the terminal's own 16 ANSI colors, and only for meaning:
  - green = running / ok;
  - red = failed / missing;
  - yellow = warning;
  - an accent or inverse for the selected row.
  The TUI takes the prototype's **structure and flows** (sidebar with Sites, PHP, Server, Logs and Settings), not its colors.
- **Rules:**
  - every state also has a symbol and text (`● running`, `✗ failed`), so it reads without color and for color-blind users;
  - `NO_COLOR` (no-color.org) gives a monochrome UI;
  - no truecolor;
  - important text never relies on dim colors, so contrast holds on dark and light themes.

## D-018: local HTTPS and the system pieces on other operating systems (proposed 2026-11-03)

- **Context:** v1 is macOS only. The owner asked how certificates and the system setup would work for a new install and on other OSes.
- **Today (macOS, implemented):**
  - the daemon creates the local CA on first start (name-constrained to `.test`);
  - leaf certificates are issued per site and renewed 30 days before expiry (397-day lifetime);
  - `devid setup` asks for the password once, and the helper trusts the CA in the System keychain;
  - PHP and Composer use Devid's `cacert.pem` (system bundle plus the Devid CA).
  The user does nothing by hand.
- **Known gaps on macOS (to document for users):**
  - Firefox has its own store; on macOS it usually reads the keychain (`security.enterprise_roots.enabled`), not yet tested; *(2026-11-22: Firefox 160 on macOS 26 trusts the Devid CA with default settings, checked with a fresh profile in Phase 11.)*
  - Node and Python use their own bundles and need `NODE_EXTRA_CA_CERTS` (or the Python equivalent) pointing at the Devid CA.
- **Proposal for other OSes:** the CA and certificate code (rcgen) is portable and stays as is. The helper becomes one interface with one implementation per OS, the way mkcert does it:

  | | macOS (now) | Linux | Windows |
  |---|---|---|---|
  | Trust the CA | System keychain (sudo) | `update-ca-certificates` (Debian) or `update-ca-trust` (Fedora), sudo; Chrome/Firefox use NSS (`~/.pki/nssdb`) via `certutil` | `certutil -addstore Root`; the user store only needs a confirmation dialog, no admin |
  | `.test` DNS | `/etc/resolver/test` | systemd-resolved per-domain routing; distros without resolved are the hard case | NRPT, or a hosts entry per site |
  | Ports 80/443 | pf redirect | `setcap` or `net.ipv4.ip_unprivileged_port_start` | no privilege needed |

- **Assessment:**
  - Linux is the most work: many distro variants, plus NSS.
  - Windows is easier for HTTPS, but needs its own static PHP builds and a different process model.
- **Status:** proposed, not scheduled. v1 stays macOS only.

## D-019: direction after v1 (accepted 2026-11-03, not scheduled)

- **Context:** v1 (CLI + TUI on Intel macOS) is done and in daily use (v0.2). The owner wants the longer-term plan written down, including the README roadmap.
- **Decision:** after v1, Devid aims for:
  - **a desktop app** as another client of the daemon API (D-012, "GUI later");
  - **every major OS:**
    - macOS arm64 first (D-010);
    - then Linux (D-013, D-018);
    - then Windows.
- **Supersedes:** D-013's "Windows is … not planned". Windows is a goal now, still the largest effort: it needs its own PHP builds and has no php-fpm.
- **Not decided yet:** order and dates, the GUI technology (measure idle RAM first), and the public-release items of D-010 (license, signing/notarization, notice). *(2026-11-04: D-023 sets the desktop app's technology, Tauri v2, and its timing, Phase 7 after Phase 6.)* *(2026-11-14: D-044 sets the platform order: Apple silicon, then Linux, then Windows.)*
- **Rule that keeps this possible:** all behaviour stays in the daemon behind its socket API, and OS-specific code stays in the `platform`/`helper` layer.
- **Where it is tracked:** the README "Roadmap" section.

## D-020: user-installed PHP extensions (proposed 2026-11-03, Phase 6)

*(Superseded by D-021 on 2026-11-03: no user-supplied `.so` files and no local PECL builds. ionCube was only an example.)*

- **Context:** D-008 ships a fixed extension set with "no pecl in v1"; only Xdebug and pcov are separate `.so` files. The owner needs extensions that are not bundled, first of all the **ionCube Loader**, which is closed source and only ships as prebuilt `.so` files per PHP version and platform.
- **Proposal:**
  1. **Prebuilt extensions first:** `devid php ext add <ver> <file.so>` installs a `.so` the user downloaded (ionCube, or any vendor loader). Devid checks it loads (`php -m`), writes `conf.d`, restarts that php-fpm, and rolls back if PHP fails to start.
  2. **PECL builds second:** `devid php ext install <ver> <name>` builds from PECL with a per-version dev kit (headers, `phpize`, `php-config`) published next to each PHP build. It needs the Xcode Command Line Tools; external C libraries are the user's responsibility.
- **Supersedes, if accepted:** D-008's "no pecl in v1" for user-added extensions. The bundled set stays fixed and is still the only thing Devid builds and updates.
- **Not decided yet:** whether Devid downloads ionCube itself (license and redistribution terms) or the user supplies the file; whether a small catalog of prebuilt optional extensions is worth the CI cost.
- **Accept when:** the Phase 6 spike loads ionCube into Devid's static PHP on the owner's Mac (see `docs/roadmap/phase-6.md`).

## D-021: extra PHP extensions from a trusted catalog (accepted 2026-11-03, Phase 6)

- **Context:** users need PHP extensions that Devid does not bundle (D-008). D-020 proposed installing a user-supplied `.so` and building from PECL on the user's Mac. The owner wants every extension to come from a safe, verified source instead, and ionCube was only an example.
- **Decision:**
  - `devid php ext install <ver> <name>` installs only extensions listed in Devid's **extension catalog**: an `extensions` section in `manifest.json` (D-016) with the name, PHP version, URL, SHA-256, `extension` or `zend_extension`, source and license of each `.so`.
  - CI in `devid-binaries` builds each catalog extension from its official source (PECL, php-src, or the project's own release), pinned by checksum, for every PHP version it supports, and publishes it with the PHP builds. A vendor's closed-source loader can be listed only if its license allows Devid to mirror it or to download it from the vendor's official URL with a pinned checksum.
  - Devid verifies the SHA-256, checks that the extension loads, and rolls back if php-fpm fails to start. A PHP update brings matching extension builds in the same release.
  - There is no `ext add <file.so>` and no local compiling, so users need no Xcode Command Line Tools. An extension that is not in the catalog is requested and added to the catalog.
- **Where users download from (clarified 2026-11-03):**
  - **Open-source extensions:** CI downloads the source from the official provider; users download the built `.so` only from the `devid-binaries` release. Devid never contacts PECL, php-src or a project's site itself.
  - **Closed-source vendor loaders** (ionCube, SourceGuardian and similar): the vendor builds the binary, so the vendor's license decides, per vendor, in this order:
    1. **Mirroring allowed:** CI downloads the vendor's official package, checks that it loads into each PHP build, and republishes it in `devid-binaries` with the vendor's license text. Users download from `devid-binaries`, as for any other extension.
    2. **Only downloads from the vendor allowed:** the manifest entry says `source: vendor` and holds the vendor's official HTTPS URL, a pinned SHA-256 of that file and the path of the right `.so` inside it per PHP version. Devid downloads **directly from the vendor**, only when the user runs `install` or `update`, never in the background. If the file no longer matches the pinned SHA-256 (the vendor replaced it), Devid refuses to install it until the catalog is updated. CI's scheduled upstream check notices a changed vendor file, tests the new one and updates the pin.
    3. **Neither allowed:** the loader is not in the catalog; the README lists it with the reason.
  - **For every vendor entry:** the manifest records the vendor, the license URL, which of the cases above applies and the date the license was checked. Before the first install, Devid shows the vendor and the license link and asks the user to accept (a prompt, or `--accept-license` in scripts). For case 2 it also says that the file comes from the vendor's server.
  - **Never:** a URL from the user or from anywhere but the manifest, a plain-HTTP download, or a file without a pinned SHA-256. The manifest itself comes only from `devid-binaries`.
- **What the catalog holds (clarified 2026-11-03):**
  - Curated, not every extension: Packagist lists 356 PIE extensions, many experimental. An entry needs a stable, maintained release for PHP 8.3–8.5, NTS and macOS, open-source dependencies that can be built in, passing CI load and smoke tests, and a real need.
  - **Priority:** what Laravel, CodeIgniter, Symfony and similar frameworks need, with Laravel Sail's runtime images as the reference set. First: imagick, igbinary, msgpack, memcached, mongodb, swoole, apcu, ldap. The full list is in `docs/roadmap/phase-6.md`.
  - **Source index:** PIE and Packagist first (PECL is deprecated), PECL only for extensions not on PIE yet, php-src for php-src extensions.
  - **Adding entries later** is a dedicated GitHub Actions task in `devid-binaries` (Phase 6, E6): a reviewed recipe goes in, CI builds and tests it for every PHP version and publishes it. Discovery can be automated; adding an entry never is.
- **Supersedes:** D-020. D-008's "fixed extension set" still holds for the bundled set; the catalog is a second, opt-in set.
- **User documentation:** the README lists which kinds of extensions can be added and, for those that cannot, why (closed source without a redistribution license, a proprietary system library, thread-safe PHP only, no PHP 8.3+ support, Windows only, and so on). The draft list is in `docs/roadmap/phase-6.md`.
- **Accept when:** done; the owner accepted the direction on 2026-11-03. The E1 spike decides which extensions are feasible as shared builds against Devid's static PHP.

## D-022: mysqli, readline and soap in the bundled PHP build (proposed and accepted 2026-11-03)

- **Context:** while ranking catalog extensions by framework needs (D-021), three php-src extensions turned out to be missing from Devid's PHP build itself:
  - **mysqli:** CodeIgniter 4's only MySQL driver and WordPress need it; `pdo_mysql` and mysqlnd are already built in.
  - **readline:** `php artisan tinker` (PsySH) and `php -a` lose history and line editing without it.
  - **soap:** used by SOAP clients (payment, government and banking APIs).
  Laravel Sail's PHP 8.4/8.5 images install all three.
- **Proposal:** add `mysqli`, `readline` and `soap` to the `EXT` list of the PHP build in `devid-binaries`. They need no new library (mysqlnd, libedit and libxml2 are already in the build), so the cost is a slightly larger binary.
- **Why bundled, not catalog:** they are small, common, and part of php-src; a catalog download for them would add steps for a basic need.
- **Amends:** D-008's fixed extension set (still fixed, three entries larger).
- **Accepted:** by the owner on 2026-11-03. Implemented in `devid-binaries` (`scripts/build-php.sh`: `EXT`, plus the three in the required-extension check).
- **Rollout:** `devid update` compares PHP version numbers, so a rebuild of the same PHP version is not offered as an update. Installed versions get the new build with `devid php install <ver>` (it re-downloads and keeps `php.ini`), or with the next PHP patch release. Offering same-version rebuilds through `devid update` needs a build marker in `manifest.json`; that is open work, also needed for catalog extensions (Phase 6).
- **Shipped:** 2026-11-03 in the `devid-binaries` release `2026.11.03-4` (PR #6), for PHP 8.3.36, 8.4.27 and 8.5.12. Each tarball matched its `manifest.json` checksum, listed mysqli, mysqlnd, readline and soap in `php -m` and `php-fpm -m`, and linked only system libraries. The README lists them (Devid PR #37). The owner reinstalled 8.4 and 8.5 with `devid php install` on 2026-11-04; `php.ini` was kept.

## D-023: the desktop app is a Tauri v2 menu-bar app with the prototype's HTML (accepted 2026-11-04, Phase 7)

- **Context:** D-019 plans a desktop app after v1 but leaves the technology open. The owner weighed three options on 2026-11-04:
  - **Swift native** (SwiftUI `MenuBarExtra`):
    - likely the leanest;
    - builds with the Command Line Tools alone (Swift 6.0.3 and SDK 15.2 on the owner's Mac, no Xcode);
    - macOS only, and the daemon protocol would have to be rewritten in Swift.
  - **A local web app served by the daemon** at `http://localhost` (pf already sends `127.0.0.1:80` to the web server):
    - costs nothing at idle and opens in any browser;
    - has no menu-bar icon;
    - every page the browser loads could send requests to it, so it needs Host and Origin checks and a login token.
  - **Tauri v2:** chosen.
- **Decision:**
  - **Where:** the desktop app is a Tauri v2 app in a new workspace crate, `crates/gui` (D-002's `gui` crate returns).
  - **Frontend:** the approved prototype's plain HTML, CSS and JS (`devid-prototype/index.html` is one file with no framework or CDN), wired to real data. There is no Node, npm, bundler, React, Tailwind or shadcn, unlike D-003.
  - **It is another daemon client (D-012 client rule):**
    - Its Rust side talks to `~/.devid/run/devid.sock` with the same `Request` types as the CLI.
    - The web view reaches the daemon only through a fixed set of Tauri commands, never the socket or the network directly.
    - Devid opens no new network port.
  - **Idle:** only the menu-bar icon stays resident. The window and its web view are created when the user opens them and destroyed when the window closes.
  - **Look:** the prototype's look (macOS System Settings, D-007). D-017's terminal palette applies to the TUI only.
- **Why Tauri:**
  - the same language and types as the daemon;
  - the prototype is reused as it is;
  - one code base for macOS, Linux and Windows (D-019);
  - the system web view (WKWebView on macOS) instead of a bundled Chromium (Electron stays rejected).
- **Risk:** idle RAM, D-012's reason for deferring a GUI, is not measured yet. Phase 7 starts with a spike (G1) that measures it against limits set in advance (`docs/roadmap/phase-7.md`).
  - If it fails, the fallback is no resident menu-bar icon: the app runs only while its window is open, like the TUI.
  - The fallback would be recorded as a new decision.
- **When:** Phase 7, after Phase 6 is released (E5). E6 (catalog workflow in `devid-binaries`) does not block it. Two reasons:
  - Phase 6 adds daemon requests (extensions) that the GUI's PHP page should show from the start.
  - Phase 6 meets a more immediate need: frameworks that need extensions Devid does not bundle.
- **Amends:**
  - D-012: a GUI now exists, along the "GUI later" path it describes.
  - D-019: the desktop app's technology and timing are decided.
  - D-003 stays superseded. Only its "Tauri v2, menu bar first, no Electron" returns.
- **Not in Phase 7:** arm64, Linux and Windows builds (D-010, D-019), and notarization.

## D-024: imagick in the catalog keeps every format and adds SVG; Devid ships its ImageMagick config (accepted 2026-11-04, Phase 6)

- **Context:** the E1 spike (`docs/roadmap/phase-6.md`, "E1 results") built imagick 3.8.1 against ImageMagick 7.1.2-35 from static-php-cli. spc's recipe builds ImageMagick `--without-xml`, so SVG could not be read. ImageMagick also looks for its config files (`policy.xml`, `type.xml`) in the build root, which does not exist on a user's Mac, so text without an explicit font file fails.
- **Decision:**
  - **Formats:** keep spc's full format set: JPEG, PNG, GIF, WebP, AVIF, JPEG XL, TIFF, and HEIC for reading. AVIF, JPEG XL and HEIC (libaom, libjxl, libheif) are most of the size and the library build time (21 MB and 29 min on the owner's Mac), but phones send HEIC and AVIF is common on the web.
  - **SVG:** build ImageMagick with libxml2 (`--with-xml`), which is already in the PHP build root, so SVG is read through ImageMagick's internal renderer (MSVG). The owner rates SVG as important. Cost: imagick.so grows from 21 MB to 24 MB.
  - **Config files:** the catalog entry ships ImageMagick's own default `policy.xml` (its "open" policy, the same as having none) and a `type.xml` that lists fonts that come with macOS (`/System/Library/Fonts`, `/System/Library/Fonts/Supplemental`), so text and SVG `<text>` work with the default font. ImageMagick's own `type-apple.xml` is out of date: only 60 of its 193 font paths exist on macOS 14.
- **Left out:** writing HEIC (needs the x265 encoder, which is GPL) and reading PDF (needs Ghostscript, AGPL); both stay unavailable.
- **Open for E2 and E3:**
  - **Gradients:** in the spike, SVG gradients (linear and radial) render black, also as MVG and with ImageMagick's own `magick` command, so it is not imagick. The draw log shows the gradient pattern is never drawn; the cause is not found. E2 must find it (another ImageMagick release, a fix, or an upstream report) before SVG counts as supported. If MSVG cannot do it, librsvg is the fallback, at the cost of cairo, pango and glib in the build.
    - **Update 2026-11-04:** the cause is found and patched (`spike/ext/imagemagick-svg-url-fill.patch`; details in `docs/roadmap/phase-6.md`, "SVG gradients"). Gradients in user-space or percent coordinates, patterns and gradient strokes now work. Gradients in `objectBoundingBox` units (SVG's default) are not implemented in ImageMagick's renderer and stay a documented limit. The owner chose this over implementing them or adding librsvg, since no current project needs SVG. Revisit when one does. Reported upstream as ImageMagick/ImageMagick#9093; the patch goes when a release fixes it.
  - **How ImageMagick finds the files:** proposal: Devid sets `MAGICK_CONFIGURE_PATH` for php-fpm and the CLI, as it sets `PHPRC` for `php.ini`. The spike confirmed that this variable makes ImageMagick read the shipped `type.xml`.
- **Accepted:** by the owner on 2026-11-04.

## D-025: no ionCube Loader in the catalog (accepted 2026-11-04, Phase 6)

- **Context:** the E1 spike checked one closed-source loader (`docs/roadmap/phase-6.md`, "Vendor loader: ionCube"). Its license allows mirroring (D-021 case 1) and loader 14.0.0 loads into Devid's PHP 8.3. But ionCube no longer maintains its Intel Mac loaders: they stop at PHP 8.3, and the 8.4 and 8.5 loaders exist for Apple silicon only. D-021 asks for a maintained release for PHP 8.3–8.5.
- **Decision:** the catalog does not offer the ionCube Loader. The owner has not used it on this Mac and expects to need it rarely, if ever.
- **Consequences:**
  - The README's "cannot be added" list names ionCube on Intel Macs, with the reason.
  - E3 builds no vendor-entry support (license prompt, `--accept-license`, `source: vendor` downloads) until a vendor loader is accepted. D-021's rules for vendor loaders stay as written for that case.
- **Revisit:** if a user asks for it, or when Devid supports Apple silicon (D-019), where ionCube still ships PHP 8.4 and 8.5 loaders.
- **Accepted:** by the owner on 2026-11-04.

## D-026: the revised prototype is the desktop app's reference, ported to plain HTML, with the padlock-and-prompt logo (accepted 2026-11-05, Phase 7)

- **Context:** D-023 names `devid-prototype/index.html` (2026-11-01) as the frontend to reuse. On 2026-11-05 the owner redesigned it in Claude Design and revised it over three review rounds: English text, a fixed window size, one confirmation pattern, and real Devid data (catalog sizes, versions, ports, paths). The owner also chose a logo on a separate canvas: concept C, a padlock whose body holds a `>_` prompt, for local HTTPS and the CLI.
- **Decision:**
  - **Reference:** the "Devid — macOS style" board of the Design artifact <https://claude.ai/code/artifact/d60fcdfc-9d87-4c41-9329-01ce1d0acccf> (version `1793875833-a8f0`). Its source files are copied to `devid-prototype/redesign/` (`Main.dc.html`, sha256 `cdd1f0e95d61…`).
    - Only the board's `mac` variant counts.
    - The canvas's "Prototype lama" page, the old `index.html` and the earlier export `Devid Redesign.html` are history.
  - **Frontend source:** the new prototype is a Claude Design file, not plain HTML. It uses `{{…}}` bindings, `<sc-if>` and `<sc-for>` tags and a `DCLogic` class, and Claude Design's own runtime renders it.
    - The app does not ship that runtime.
    - It ports the markup and the `variant-mac` CSS to plain HTML, CSS and JS, with small render functions in place of the template tags.
    - There is still no framework, Node or bundler (D-023).
  - **Language:** all UI text is English.
  - **Messages:** results and errors use the wording the CLI and TUI already print, in sentence case, and say only what the daemon reported. Where the prototype has its own text, the CLI's wording wins.
    - Example: restarting PHP 8.5's php-fpm shows "Restarted php-8.5", as `devid restart php-8.5` prints `restarted php-8.5`.
    - The prototype's "php-fpm 8.5 di-restart / Berjalan normal." is dropped, because the daemon does not report "running normally".
  - **Window:**
    - It opens at 1080×680, clamped to the screen's visible area (without the menu bar and Dock).
    - The minimum size is 760×520.
    - The sidebar is 200 wide, and the content column is at most 720 wide, centered.
    - There is no narrow or mobile layout.
  - **Confirmations:** a short title, one sentence on the effect, then Cancel and the action button. The action button is red when it deletes something.
    - Inside the Extensions dialog, the confirmation does not open a second dialog. It replaces the button row (install) or the extension's own row (remove). (Only the question before a dialog closes opens over it: see the amendment below.)
  - **App icon:** logo C as drawn on the logo canvas's "Ukuran ikon macOS" board (<https://claude.ai/code/artifact/7f3d8221-223e-43b1-8e79-e6ab5935cf05>, version `1793874755-7971`, copied to `devid-prototype/logo/`). The plate is 824 of 1024, inset 100, corner radius 185.
    - `icon.icns` is built with macOS's own `iconutil` from one PNG per size, so the small sizes keep their own drawings:
      - 16 pt @1x: without the prompt;
      - 16 pt @2x and 32 pt @1x: thicker strokes;
      - 32 pt @2x and larger: the full icon.
    - `tauri icon` is not used, because it scales one image to every size. The canvas's `npx` note is not followed either (no Node).
  - **Menu-bar icon:** the prototype's outline padlock with the prompt, as a template image (black and transparent only), so macOS colors it for light, dark and highlighted menu bars.
    - The logo canvas's filled menu-bar version is not used. As a template its white prompt takes the body's color and disappears.
  - **macOS only:** no Windows or Linux icon files (D-023, "Not in Phase 7").
  - **Wordmark:** if the "devid" wordmark is used (the README, an About window), it is converted to SVG paths, so no font loads from the network. App text uses the system font.
- **Amends:** D-023. Its reference file changes, and "the prototype is reused as it is" becomes "ported from the prototype". Everything else in D-023 stands.
- **Accepted:** by the owner on 2026-11-05.
- **Amended (2026-12-29, asked by the owner while trying Phase 21 N4):** every dialog has an X at its top right, and also closes with Esc and with a click outside it. When that would lose something, the app asks first, in its own style and over the dialog, which stays as it is underneath.
  - It asks when a form differs from how it opened, when extensions are selected but not installed, and when WordPress's password, which shows once, was not copied.
  - The dialog's own buttons (Cancel, Done, Close) say what they do, so they do not ask.
  - A running extension install still keeps its dialog open, and a project being made goes on when its sheet is closed.

## D-027: the desktop app restarts itself as icon-only when its window closes (accepted 2026-11-05, Phase 7)

- **Context:** the G1 spike (`docs/roadmap/phase-7.md`, "G1 results") measured the app on the owner's Mac.
  - Icon only: 21 MB footprint and no CPU at idle, within the 30 MB limit.
  - After the window has been open once and is closed, the web view's processes exit, but the app process keeps about 20 MB more (41 to 46 MB). Most of it is graphics memory (IOKit 7.9 MB, IOAccelerator 4.0 MB, 2.0 MB other graphics), the rest malloc. It stayed for the two minutes measured. WebKit's Networking process (2.5 MB) also stays.
  - The limit was "within 5 MB of icon only". The total after closing missed it by about 22 to 27 MB.
- **Decision:**
  - When the last window closes, the app replaces itself with a fresh `devid-gui --background` (`exec`, so the pid stays the same).
  - Measured: 21 to 22 MB, 30 s and 120 s after the window closed, and no WebKit process left.
  - If the restart fails, the app keeps running as before, with that memory. Quit is not affected.
- **Safety:**
  - **Only on window close:** the restart runs only when the last window is destroyed. Tauri (tauri-runtime-wry 2.12.3) sends `ExitRequested` without an exit code only then. Quit Devid passes an exit code, and Cmd+Q, logout and shutdown end through AppKit's terminate. None of them restarts the app.
  - **The restart touches only `devid-gui`:** the daemon, php-fpm and the web server are separate processes, so sites keep running.
  - **Requests in flight:** a daemon request in flight when the window closes still completes, because the daemon runs each connection on its own thread. Only the reply is lost, and the next window shows the new state.
  - **Failure:** if `exec` fails, the app keeps running with the extra memory.
- **Cost:** the menu-bar icon disappears and comes back in about a second when the window closes. macOS should keep its position (status items are restored by order); G3 confirms this with `Devid.app`.
- **Rejected:**
  - **Keep the memory:** about 45 MB from the first time the window opens until logout.
  - **No resident icon** (the fallback in `phase-7.md`): the app runs only while its window is open. It is not needed, because icon-only passes its limit.
  - **A separate process for the window:** the same effect, with more code. The menu-bar process would have to start, track and focus a second process.
- **Amends:** the "30 s after the window closes" limit in `phase-7.md` is met by the restart, not by the process freeing memory.
- **Accepted:** by the owner on 2026-11-05, after seeing the icon blink for about a second, on the condition that the restart stays safe (see Safety).

## D-028: automatic update checks with an indicator in the menu bar (accepted 2026-11-06, Phase 7 G3)

- **Context:** updates are found only when the owner presses "Check for updates" (Settings, `devid update --check`, the TUI). The owner asked for a dot in the menu bar when Devid itself or PHP, a web server or an extension has an update.
- **Decision:**
  - **Who checks:** the daemon, every 20 minutes and a few minutes after it starts. It checks Devid's release (`devid-version.txt`) and the binaries manifest, as "Check for updates" does, and keeps the result.
    - `update_check_minutes` in `config.toml` sets the interval; 0 turns the checks off.
    - The owner chose 20 minutes and left the number open to change. Each check is two small HTTPS requests, so it adds nothing measurable at idle.
  - **Where it shows:** `status` carries the result, so the CLI, the TUI and the app read it from one place (D-012).
    - The menu-bar icon gets a dot. It stays a monochrome template image.
    - The menu starts with "Updates available (n)…", which opens Settings.
    - Settings shows a dot in the sidebar and the result in Updates without a click.
  - **Installing stays manual:** the Update button asks first, because php-fpm and the web server restart.
- **Not included:** macOS notifications. Phase 7 leaves notifications to the daemon, as a later feature.
- **When:** G3, with the menu-bar menu.
- **Accepted:** by the owner on 2026-11-06.

## D-029: removing a parked site from Devid, without touching its folder (accepted 2026-11-06)

- **Context:** a linked site can be unlinked, but a parked site is served for as long as its folder sits in a parked folder. The only way to stop serving one was to unpark the whole folder or move the project. The owner's updated prototype adds "Remove site…" for parked sites. The owner confirmed that it only removes the site from the daemon's list, never the project folder.
- **Decision:**
  - **Config:** `ignored` in `config.toml` lists the folders of removed parked sites. Site resolution skips them. A link of the same name still wins, as before.
  - **CLI:**
    - `devid ignore <name>` refuses a linked site and points to `devid unlink`.
    - `devid unignore <name>` serves a site again.
    - `devid sites` lists the ignored names.
    - The owner chose these names, after `link`/`unlink` and `park`/`unpark`.
  - **Daemon:** the `sites` reply lists the ignored sites (name and folder) for the TUI and the app.
  - **TUI:** "Remove site…" in a parked site's menu asks first. `I` picks an ignored site to serve again.
  - **App:**
    - "Remove site…" in a parked site's ⋯ menu asks with the prototype's wording, in red.
    - A filter on the Sites line switches between Served and Removed, without a section of its own; the owner chose this over a separate area. Removed sites have Restore.
  - **The folder is never touched:** nothing is deleted or moved on disk.
- **Accepted:** by the owner on 2026-11-06.

## D-030: the desktop app is in the Dock and Cmd+Tab while its window is open (accepted 2026-11-06, Phase 7)

- **Context:** D-023 and `phase-7.md` keep the app out of the Dock, so it lives in the menu bar only (an Accessory app). The window was then missing from Cmd+Tab and the Dock, and macOS did not bring it back to the front after a dialog (the folder-picker bug). The owner asked for the logo in the Dock and in Cmd+Tab, in the sizes of the logo canvas.
- **Decision:**
  - **With a window:** while the window is open, the app is a regular app (`ActivationPolicy::Regular`), in the Dock and in Cmd+Tab.
  - **At idle:** with no window, it is in the menu bar only, as before. Closing the window restarts it as icon-only (D-027), which takes it out of the Dock again.
  - **Icon:** `crates/gui/icons/icon.icns`, built with `iconutil` from one PNG per size as D-026 says:
    - 16 pt @1x without the prompt;
    - 16 pt @2x and 32 pt @1x with thicker strokes;
    - 32 pt @2x and up the full icon.
    `render.swift` draws them from the logo's geometry. Tauri sets it as the app icon for an unbundled run, and `Devid.app` (G4) carries it in its bundle.
- **Idle cost:** none. Icon-only is still an Accessory app with no window.
- **Amends:** D-023's "no Dock icon", now "no Dock icon at idle".
- **Accepted:** by the owner on 2026-11-06.

## D-031: two login settings, for the sites and for the app (accepted 2026-11-06, Phase 7 G3)

- **Context:** "launch at login" can mean two things in Devid:
  - **The sites:** nginx, php-fpm and DNS. The daemon's LaunchAgent has always started them at every login.
  - **The desktop app:** its menu-bar icon. The plan made this opt-in.

  The owner pointed out the ambiguity and asked for both to be clear.
- **Decision:** two settings, side by side under "Login" in the app's Settings:
  - **Serve sites at login:** "nginx and PHP start in the background when you log in. Off: they wait until you press Start all."
    - On by default: today's behaviour.
    - `config.toml` `autostart`; CLI `devid autostart on|off`; TUI `a` on Settings.
    - Off, the daemon still starts at login (about 2 MB, no CPU), so the CLI, TUI and app work at once. It starts with nginx and php-fpm stopped, as after `devid stop all`. This also holds after any daemon restart, such as a self-update.
  - **Open Devid at login:** "Shows the Devid icon in the menu bar. Your sites don't need it."
    - Off by default.
    - CLI `devid login-item on|off [--app <path>]`, which writes or removes the LaunchAgent `dev.devid.app`. It runs the app with `--background` in the login session.
    - The plist is written for the next login, never loaded at once, because loading it would start a second copy next to a running app.
    - The default app path is `~/Applications/Devid.app` (G4). The app's switch passes its own binary, and the page cannot name another program: the generic `daemon` command refuses `login_item`.
    - `devid uninstall` removes it.
- **Shown in:**
  - `devid status`: "at login: sites served, app does not open";
  - the TUI's Settings page;
  - the app's Settings.
- **Accepted:** by the owner on 2026-11-06, with the labels, the defaults and the CLI names.

## D-032: the source stays private; downloads come from devid-binaries (accepted 2026-11-06)

- **Context:**
  - The owner built a landing page and asked how it can link to the desktop app while `devid` is private.
  - The owner first planned to make the repository public under the MIT license, then chose to keep it private once it was clear the downloads do not need that.
- **Decision:**
  - **`devid` stays private**, as D-016 decided.
  - **The landing page links to the public `devid-binaries`:**
    - the install command (`install.sh` from `devid-latest`, then `devid setup --gui`);
    - optionally, `Devid-darwin-x86_64.zip` from `devid-latest` (G4).
    Neither needs a GitHub login.
  - **D-010's notice goes where users download:**
    - the `devid-binaries` README, which gains an "Install Devid" section and the system changes `devid setup` makes;
    - the release notes of `devid-v<version>` and `devid-latest` (`release.yml`);
    - the landing page (the owner's).
- **Not now:** the MIT license. The source is not published; a license can come with a later decision to publish it.
- **Cost:** macOS minutes in a private repository count 10x. With Devid.app, a release takes about 10–15 macOS minutes, or 100–150 of the 2,000 free monthly minutes.
- **Still to do from D-010:** the notice at first launch, a signing approach, and an arm64 test plan.
- **Accepted:** by the owner on 2026-11-06.
- **Superseded in part by D-043 (2026-11-13):** the source is public under the AGPL. Downloads still come from `devid-binaries`, with D-010's notice.

## D-033: the user guide is public, in devid-binaries (accepted 2026-11-06)

- **Context:**
  - Devid's usage docs (install options, sites, PHP, extensions, web servers, the desktop app, the TUI, HTTPS, updates, troubleshooting, uninstall, files) were in this repository's README, which is private (D-032).
  - The landing page's visitors and the `devid-binaries` README had only the install commands. The owner asked whether a separate docs page is needed.
- **Decision:**
  - **One user guide:** `GUIDE.md` in the public `devid-binaries`. It names no private files or decisions.
  - **No second copy:** this README keeps the overview, the install commands, the roadmap and development, and links to the guide.
  - **Links:** the `devid-binaries` README and the landing page ("Docs") point to it.
  - **Keeping it current:** a change users can see updates the guide in a `devid-binaries` pull request, merged when the release ships.
- **Not now:** a docs site (GitHub Pages or a generator). It is worth it once the guide outgrows one page, or users ask for search.
- **Accepted:** by the owner on 2026-11-06.

## D-034: a website with the landing page and the docs (accepted 2026-11-06, supersedes part of D-033)

- **Context:**
  - D-033 made `GUIDE.md` in `devid-binaries` the user guide. The owner then asked for a docs page on the website itself, in the same codebase as the landing page, with room for more features later.
  - The owner asked whether Zudoku fits. It is built for API references (OpenAPI, a playground, auth), and Devid has no public API, so its main features would go unused.
- **Decision:**
  - **Repository:** `devid-site`, public, separate from the release repositories.
  - **Stack:** Next.js with Fumadocs, exported as a static site. The search index is built at build time, so the site needs no server.
  - **Hosting:** Vercel, at `devid.bekenweb.com`.
  - **Pages:**
    - `/`: the landing page, ported from the "Devid Landing Page" design canvas, which stays the design reference;
    - `/docs`: the user docs, from `GUIDE.md` split into pages.
  - **One user guide, again:** `devid-site/content/docs` replaces `GUIDE.md` as the guide. Once the site is live, `GUIDE.md` keeps only a link to it, and the READMEs and the landing page link to `/docs`.
  - **Keeping it current:** as in D-033, but the pull request goes to `devid-site`.
- **Out of scope still:** databases (D-006). The docs promise nothing about them.
- **Accepted:** by the owner on 2026-11-06.

## D-035: app types: a serving mode per site, filled in by a detected preset (accepted 2026-11-08, Phase 8)

- **Context:**
  - Devid serves every site as PHP, with `public/` as the docroot when it exists.
  - The owner also works on Node and Vite apps (erd-builder-pro, apps on 3000, 3001 and 8080). They run outside Devid, and their folders are ignored in `~/Projects`.
  - The owner asked for detection like Vercel's framework presets (Laravel, CodeIgniter, Node.js, Vite and others) that the user can change.
- **Decision:**
  - **Mode:** each site has a serving mode: `php` (today's behaviour), `static` (files, optionally with an SPA fallback) or `proxy` (to `127.0.0.1:<upstream>`, WebSockets included).
  - **Preset:** a detected framework label that fills in the mode and its defaults. Detection only reads marker files, never runs anything, and is cached by their mtime.
  - **Override:** the user can change the preset or any field. Overrides live in `config.toml` under `[apps.<site>]`; a missing field falls back to detection.
  - **No match:** a site with no override and no match is served as today.
- **Scope change:** Devid stays a PHP-first app, but it also serves Node and static apps at `.test`. Node itself is the user's own (nvm); Devid ships no Node.
- **Plan:** `docs/roadmap/phase-8.md`.
- **Accepted:** by the owner on 2026-11-08, after the Phase 8 prototype on the Devid Redesign canvas.
- **Amended by D-072 (2026-12-28, released in 0.28.0 on 2026-12-30):** Devid can install Node.js, Bun, pnpm and Yarn itself, and a site can have a Node.js version of its own. The user's own Node stays the default where there is one.

## D-036: user commands run by the daemon (accepted 2026-11-08, Phase 8)

- **Context:**
  - The owner starts the same commands by hand in a terminal every day: `npm run dev:pg:local` and `npm run dev:tauri` in `~/Projects/erd-builder-pro`, and `php artisan serve` for erdbpro-saas.
  - The owner asked to enter commands in the desktop app, run several at once, and stop them.
- **Decision:**
  - **Commands:** a site can have any number of named commands. The daemon starts them in the site's folder with the user's login-shell environment, each in its own process group. Stop ends the whole group.
  - **Output** goes straight to `~/.devid/log/app-<site>-<name>.log`, so the Logs page shows it.
  - **Nothing by itself:** commands are never started at login and never restarted on a crash. Scripts found in `package.json` or `composer.json` are only suggestions.
  - **Lifetime:** a daemon stop stops them all. After a daemon crash, the next start stops the groups left behind.
- **Why not more:** automatic restart and start at login cost RAM and CPU on a 2-core Mac, and a broken build would loop. They can come later if the owner needs them.
- **Plan:** `docs/roadmap/phase-8.md`.
- **Accepted:** by the owner on 2026-11-08, after the Phase 8 prototype on the Devid Redesign canvas.

## D-037: a local port per site, and Share through a Cloudflare quick tunnel (accepted 2026-11-08, Phase 8)

- **Context:**
  - The owner's Cloudflare tunnel (`com.cloudflare.cloudflared`, routes set in the Cloudflare dashboard) targets `127.0.0.1:8000`, which is `php artisan serve`, and port 3000, which is a Node dev server.
  - D-011 deferred share/tunnel.
- **Decision:**
  - **Local port:** a site can also be served on `http://127.0.0.1:<port>`.
    - The default is no port; "Add port" picks the first free port from 8000 up, or the one the user enters.
    - A port that is busy is left out of the config and reported, so it never stops the web server.
    - With it, the tunnel reaches Devid directly, and `artisan serve` is no longer needed.
  - **Share:** `devid share <site>` runs `cloudflared tunnel --url … --http-host-header <name>.test` on demand and shows the random `trycloudflare.com` URL until it is stopped.
    - Devid uses an existing `cloudflared` binary and does not download it.
  - **Never:** Devid does not touch the user's own tunnel, its LaunchDaemon or its dashboard routes.
- **Amends:** D-011. Share/tunnel moves from deferred to Phase 8. The mail catcher stays deferred: the owner already runs Mailpit.
- **Plan:** `docs/roadmap/phase-8.md`.
- **Accepted:** by the owner on 2026-11-08, after the Phase 8 prototype on the Devid Redesign canvas.

## D-038: devid is GitHub's "Latest" release; PHP/nginx builds move to `runtime-latest` (accepted 2026-11-08)

- **Context:**
  - Devid is shared in public from v0.10.1. In `devid-binaries`, GitHub's "Latest" label sat on the PHP/nginx build release (`2026.11.05-7`), because the daemon and `check-upstream.yml` read `releases/latest/download/manifest.json`. The devid releases were published with `--latest=false`, and updates were found through the rolling `devid-latest` release.
  - A visitor saw a PHP build as the newest release, and there was no way to publish a test build: every `v*` tag replaced `devid-latest` at once.
- **Decision:**
  - **devid:** a stable `devid-v<version>` is created with `--latest`. `devid self-update`, the daemon's automatic check, the TUI and the app read `releases/latest/download/devid-version.txt` (through the API's `/releases/latest` when the download link fails).
  - **Pre-releases:** a tag with a suffix (`v0.11.0-rc.1`, with the same version in `Cargo.toml`) is published with `--prerelease`. It never becomes Latest and never touches `devid-latest`; it is installed by hand. A release counts as newer than its own pre-release.
  - **PHP, nginx and Caddy:** their release is created with `--latest=false` and copied to a rolling `runtime-latest` release, whose `manifest.json` the daemon and `check-upstream.yml` read. Artifact URLs still point at the dated release, inside the trusted prefix.
  - **Compatibility:**
    - `devid-latest` stays and is updated by every stable release: `install.sh`'s public link uses it, and devid 0.10.0 and older look for updates there.
    - Every stable devid release also carries `runtime-latest`'s `manifest.json`, and a new PHP/nginx release uploads its manifest to the current Latest devid release. devid 0.10.0 and older read the manifest from `releases/latest`.
- **Order of the switch:** `runtime-latest` exists before the first devid release with `--latest` (0.10.1), because that release copies its manifest.
- **Amends:** D-016's release layout.
- **Accepted:** by the owner on 2026-11-08.

## D-039: the desktop app updates devid in the background (accepted 2026-11-09)

- **Context:** "Update Devid…" opened Terminal and ran `devid self-update` there, because `setup` may ask for the sudo password. On the owner's Mac (2026-11-09, 0.10.1 → 0.12.0) the Terminal window stayed open at "[Process completed]", and the app window stayed on the old version until it was closed by hand. The owner asked for an update like other desktop apps.
- **Decision:**
  - The app runs `devid self-update --no-sudo` itself, with no Terminal, and the button shows "Updating Devid…".
  - When it is done, the app restarts as the new binary (same pid) with its window on Settings.
  - `--no-sudo` (also on `devid setup`) skips a system setup step that would need the password and reports it (exit code 3). Everything else installs.
  - The app then offers Terminal for `devid setup`. That is the only case left for Terminal, besides `setup` and `uninstall` started on purpose.
- **Why it is safe:** an update needs sudo only when the system setup (resolver, CA trust, port forwarding) is missing or changes. The download is still sha256-checked, and the new binary installs itself as before.
- **Accepted:** by the owner on 2026-11-09.

## D-040: commands run again after Devid restarts itself (accepted 2026-11-09, amends D-036)

- **Context:** D-036 says commands never start by themselves, and a daemon stop stops them all. An update restarts the daemon (`self-update` runs the new `devid setup`, which reloads the LaunchAgent). After updating to 0.12.2 from the app, the owner found erd-builder-pro's `start` stopped, and asked whether Devid should start again what was running.
- **Decision:**
  - Right before `devid setup` reloads the daemon, it sends `remember_running`. The running daemon writes its running commands (not shares) to `~/.devid/run/resume.json`, with the time.
  - The next daemon, after applying its config, starts those commands again in the background. Each log is headed "started again after Devid restarted for an update".
  - Then it removes the note. A note older than 10 minutes, a command that was removed and a site that is gone are skipped.
- **What stays as D-036 says:**
  - At login, after a crash, after `devid daemon stop` and at logout, no note is written, so nothing starts.
  - Shares are not started again, because their link would change without notice.
- **Why:** an update is an interruption Devid makes itself, minutes after the owner chose what to run. Login and crashes give no such signal, and on a 2-core Mac a dev server costs 0.5–1 GB.
- **Limit:** the old daemon must know `remember_running`, so this works from the update after 0.12.3 is installed.
- **Accepted:** by the owner on 2026-11-09.

## D-041: a proxy site's commands get its dev server port as PORT (accepted 2026-11-12, amends D-036)

- **Context:**
  - A proxy site forwards to its dev server port ("Forward to"), but the dev server picks its own port. The two were set in two places and could disagree.
  - Two Node sites of the same type both default to its port (Next.js and Node.js: 3000). Vite, and Next.js without a port, then move to the next free port, and the `.test` address shows the other project.
  - The owner asked how a project can avoid a port another one uses, then asked for `PORT` to come from "Forward to" automatically.
- **Decision:**
  - A command of a proxy site starts with `PORT=<Forward to>` in its environment: started by hand, with Start all, or again after an update (D-040).
  - A `PORT=` in the command line (`PORT=4000 npm run api`) still wins, because the shell sets it last.
  - Shares, and the commands of PHP and static sites, get no `PORT`.
- **What follows it:** dev servers that read `PORT`: Next.js, Express, Fastify and most Node servers. Vite ignores it (use `--port <n> --strictPort`), and a `-p` in the project's script wins over it.
- **Trade-off:** a site that runs two servers which both read `PORT` now gives both the same port; the second one sets its own in its command line.
  - The owner's commands were checked on 2026-11-12. erd-builder-pro reads `PORT || 3000` and forwards to 3000. erd-selfhost-local's `.env` has `PORT=3001`, and it forwards to 3001. The Tauri servers set `PORT=3100` themselves.
- **Limit:** a running command keeps the `PORT` it started with. After "Forward to" changes, restart it.
- **Accepted:** by the owner on 2026-11-12.

## D-042: a new proxy site gets a free dev server port (accepted 2026-11-12, amends D-035)

- **Context:**
  - Every site of a type starts with that type's port (Next.js and Node.js: 3000, Vite: 5173).
  - A second project of the same type therefore forwards to the first one's dev server, and its own fails with EADDRINUSE.
  - D-041 made commands follow "Forward to", so a different "Forward to" is now enough to keep them apart. The owner asked for Devid to pick it.
- **Decision:**
  - **Which sites:** a proxy site that Devid has nothing saved for (no `[apps.<site>]` before the change) and that has no `PORT` in `.env`.
  - **When it moves:** when another site already forwards to its default port, it gets the next port that no site uses (as upstream or local port) and no program listens on. The port is saved as its upstream, so it never moves again.
  - **Who keeps the default:** of two such sites, the older folder (by creation time, then name) keeps it, so a new project never moves an existing one.
  - **When it runs:** on every change made through Devid (park, link, `app set`, `cmd add`…) and when the daemon starts. A first `cmd add` on a new site still counts as new.
  - **Not touched:** sites with settings or commands, a port the owner typed, and `PORT` from `.env`. Two sites the owner set to the same port stay as they are.
- **Limits:**
  - A folder created while the daemon runs gets its port at the next change in Devid. Until then it is not in the web server's config either.
  - Vite ignores `PORT`. Its command still needs `--port <n> --strictPort`.
  - The owner's sites on 2026-11-12 all have settings, so none of them moves.
- **Accepted:** by the owner on 2026-11-12.

## D-043: the `devid` source is public under the GNU AGPL v3 (accepted 2026-11-13, supersedes part of D-032)

- **Context:**
  - The release workflow builds on `macos-15-intel`. In a private repository, macOS minutes count 10x against the 2,000 free monthly minutes. The 22 release runs from 2026-11-02 to 2026-11-12 took about 192 runner minutes, so about 1,900 quota minutes, and the free quota is not enough.
  - Standard GitHub-hosted runners are free in a public repository.
  - Before the switch, the history was searched for private keys and tokens; none were found. Two hostnames of the owner's own Cloudflare tunnel were in the docs. They are removed, and older commits still have them.
- **Decision:**
  - `hadziqmtqn/devid` becomes public.
  - **License:** GNU AGPL v3 only (`AGPL-3.0-only`), in `LICENSE`. Whoever distributes Devid, changed or not, must offer its source under the same license; a changed version offered to users over a network must offer its source too.
  - **Downloads do not move:** `install.sh`, the binaries, the releases and the update checks stay in `devid-binaries` (D-016, D-038). Installed copies of Devid change nothing.
  - **Workflows:** Claude Code Review skips pull requests from forks, which get no secrets. `@claude` answers only users with write access, the action's default.
- **What becomes public:** the source and its whole history (the commit author's email included), the docs, past pull requests and issues, and old Actions logs (GitHub masks secrets in them). Actions secrets stay secret.
- **Cannot be undone:** clones and forks made while the repository is public stay public.
- **Still to do from D-010:** the notice at first launch, a signing approach, and an arm64 test plan.
- **Accepted:** by the owner on 2026-11-13.

## D-044: platforms come one at a time: Apple silicon, then Linux, then Windows (accepted 2026-11-14, amends D-019)

- **Context:**
  - D-019 lists macOS arm64 first, then Linux, then Windows, but left the order open. The landing page and the README then listed Apple silicon last, after Linux and Windows (devid-site #7, devid #77).
  - Apple silicon runs the same macOS code. It needs arm64 builds of Devid, PHP, the extensions and the web servers, and tests, but no new platform layer. Today every release job runs on `macos-15-intel` and builds x86_64 only. GitHub's Apple silicon runners are free now that the repository is public (D-043).
  - Linux needs its own DNS, CA trust and port forwarding in place of `/etc/resolver`, the System keychain and pf. Windows also needs its own PHP builds and has no php-fpm.
  - The owner has an Intel Mac only, so arm64 is tested on CI runners, not by hand.
- **Decision:**
  - Apple silicon is next, in the roadmap's "Next" next to macOS 15 and later on Intel.
  - Then Linux (Debian-based), then Windows, one platform at a time. Each one starts after the previous one ships.
- **Unchanged:** no dates; OS-specific code stays in the `platform`/`helper` layer (D-019).
- **Still to do:** the arm64 test plan (D-043).
- **Where it shows:** the README "Roadmap", and the landing page's Roadmap and Requirements in `devid-site`.
- **Accepted:** by the owner on 2026-11-14.

## D-045: issues live in `devid`, next to the code (accepted 2026-11-14, amends D-043)

- **Context:**
  - Since D-043 the source is public, but bug reports and feature requests still went to `devid-binaries`, which holds only build scripts and releases. A pull request in `devid` cannot close an issue there with `Fixes #n`.
  - Both repositories had no issues yet, so nothing has to move.
- **Decision:**
  - Bug reports, feature requests and extension requests go to `hadziqmtqn/devid`. Its bug and feature forms are the ones `devid-binaries` had. Blank issues are off; the chooser also links the security form and the guide.
  - `devid-binaries` keeps its Issues tab, with blank issues off and its forms replaced by links to `devid`.
  - `devid` gets `CONTRIBUTING.md`, `SECURITY.md` and a pull request template.
  - **Security reports:** GitHub's private vulnerability reporting, turned on in `devid` on 2026-11-14. No email address is published.
  - **Contributions:** licensed as `AGPL-3.0-only`, the same as the project (inbound = outbound), with no separate agreement.
- **Not now:** a code of conduct; one line in `CONTRIBUTING.md` asks for kindness.
- **Where it shows:** the `devid` README, the `devid-binaries` README, and the guide's troubleshooting and extensions pages and the landing page footer in `devid-site`.
- **Accepted:** by the owner on 2026-11-14.

## D-046: Apple silicon builds and their test plan (accepted 2026-11-14, completes D-044, amends D-010)

- **Context:**
  - D-044 made Apple silicon the next platform and left its test plan open (D-010, D-043). The owner has an Intel Mac only, so nobody runs the arm64 builds by hand.
  - The code was mostly ready: the manifest has an `arch` slot per asset, and the daemon, `self-update` and `install.sh` already pick `arm64` on Apple silicon. The builds and the release workflows were x86_64 only, and `devid setup --gui` always fetched the Intel app.
- **Decision:**
  - **Native builds:** every asset is built on a runner of its own arch, `macos-15-intel` for x86_64 and `macos-15` for arm64, with no cross-compiling. The build checks then run each binary natively: `php -m`, Xdebug, every extension in `php` and `php-fpm` with its smoke test, `nginx -V`.
  - **devid-binaries:** `release.yml` and `catalog.yml` build each PHP version, its extensions and nginx for both arches; the Caddy mirror takes both official builds of one version. One dated release and one manifest hold both arches.
  - **devid:** `release.yml` builds and tests `devid` and Devid.app on both runners. Before anything is published, `scripts/smoke.sh` runs on each: a daemon in a throwaway `DEVID_HOME` on spare ports installs PHP 8.5 and nginx from `runtime-latest`, serves a linked site, and checks that PHP answers with the runner's own arch (`php_uname("m")`, which Rosetta would report as x86_64). A failure on either arch publishes nothing. `workflow_dispatch` with `dry_run` runs all of it without publishing.
  - **Assets:** `devid-darwin-arm64` and `Devid-darwin-arm64.zip` next to the x86_64 ones, in the same release and the same `checksums.txt`.
  - **Order:** the runtime release with arm64 comes first, since the smoke test needs it; then a devid release.
  - **Honesty:** the release notes, the README and the landing page say Apple silicon is tested on GitHub's runners only, until someone confirms it on a real Mac.
- **Not now:** a universal binary (it doubles every download), and an arm64 job in CI on every pull request (the release builds and smoke-tests both arches).
- **Accepted:** by the owner on 2026-11-14.

## D-047: ports 80/443 are checked live; `helper install` undoes another app's `skip on lo0` (accepted 2026-11-15, amends D-014)

- **Context:**
  - Devid sends 127.0.0.1:80/443 to the web server's high ports with `rdr pass on lo0` rules in the pf anchor `com.apple/devid`. The LaunchDaemon `dev.devid.pf` loads them once, at boot.
  - Yerd works the same way and reported that its redirect dies whenever another pf client sets `skip on lo0`. macOS Internet Sharing does that when OrbStack, Docker or UTM adds a VM network; on one machine it happened 16 times in 45 minutes (https://github.com/forjedio/yerd/issues/253). It came up in the competitor research (`docs/research/competitors-2026-11.md`).
  - Confirmed on the owner's Mac on 2026-11-15 (macOS 14.8.9), changing only pf options:
    - with `skip on lo0`, 127.0.0.1:80 and :443 refuse connections at once, while nginx on 8088/8443 runs;
    - reloading Devid's anchor, which `devid setup` and the LaunchDaemon do, does not help;
    - `pfctl -O -f /etc/pf.conf` (options only) clears the skip, and 80/443 answer again.
  - Nothing noticed it:
    - `doctor`, `setup` and `standard_ports` only compared the files with what Devid writes;
    - `setup` skipped its sudo step when the files matched;
    - Share, which goes through :80 since 0.12.1, failed the same way.
- **Decision:**
  - **Live check:** `webserver::answers_on(80)` asks 127.0.0.1:80 for an unknown host and expects the catch-all reply of Devid's web servers, "No Devid site for this host." Apache now sends that text too. Another server on port 80 does not pass.
  - **Where it shows:**
    - The status reply gains `standard_ports_ok`. It is null without the redirect or a running web server, and is cached for 15 s.
    - `devid status`, the TUI header and Server page, and a banner on every page of the app name the problem and the fix.
    - The menu-bar icon turns red, and its menu starts with the problem.
    - `devid doctor` runs the check every time.
  - **Repair:**
    - `devid helper install`, the fix shown everywhere, also runs `pfctl -O -f /etc/pf.conf`, but only when `lo0` is skipped.
    - `devid setup` checks before it restarts the daemon, and runs its sudo step when port 80 does not answer.
- **Not now:**
  - **Repairing on its own:** a root job woken by macOS's network-change notification could clear the skip at no idle cost. Whether that notification comes every time needs a spike on a Mac with OrbStack or Docker.
  - **Parallels Desktop (2026-12-14):** the owner's Intel Mac with Parallels Desktop showed the app's warning; `devid helper install` alone brought 80/443 back. The warning, `doctor` and `status` now name Parallels Desktop among the apps that switch the redirect off.
  - **Dropping pf:**
    - nginx could listen on `*:80`, which a user process may bind on macOS 14 (unlike `127.0.0.1:80`; checked with port 81), but it would then also face the LAN and the firewall prompt;
    - handing sockets over from a root helper is a larger change.

    Either would also end the iCloud Private Relay conflict that Yerd reports for any pf `rdr` rule (https://github.com/forjedio/yerd/issues/247), which is not yet checked for Devid.
- **Accepted:** by the owner on 2026-11-15.

## D-048: the desktop app restarts through LaunchServices, not with exec (accepted 2026-11-16, amends D-027 and D-039)

- **Context:**
  - The app replaces itself in place with `exec` (same pid) in four cases:
    - its window closes (D-027);
    - after an update from the app, with the window on Settings (D-039);
    - the menu-bar icon finds a new binary at the path (v0.10.1);
    - the window opens after an update (v0.10.1).
  - On 2026-11-16 the owner updated 0.13.0 to 0.14.0 from the app. The app did not come back: no window and no menu-bar icon.
    - The process ran the new binary with the same pid. It sat in AppKit's event loop with two threads, and Tauri's setup never ran because `applicationDidFinishLaunching` never came.
    - Its log showed the check-in with the process manager and LaunchServices registering the swapped bundle again ("Failed to get unit … from store"), then nothing.
    - `open ~/Applications/Devid.app` sent it an event from LaunchServices, and the window and the icon appeared at once.
  - The same `exec` did not hang with a test copy of the app. The tests covered the window open, the icon only, and another version swapped in. So the hang depends on the state of LaunchServices, and `exec` gives no guarantee.
- **Decision:**
  - Every restart goes through `tauri::process::restart`: `open -n` on the bundle with the same arguments, then the old process exits. The new process is an ordinary launch by LaunchServices.
  - Unchanged: when the app restarts, with which arguments, and that the daemon and the sites are not touched. D-027's memory gain stays, since the new process starts fresh.
  - Changed: the pid. For a moment two instances run while the old one quits.
- **Not now:** keeping `exec` and sending the app an event from LaunchServices after the restart. That would be a workaround for one symptom of a behavior Apple does not document.
- **Limit:** the fix ships in the app that an update replaces. The update from 0.14.0 still runs 0.14.0's `exec`. If the app does not come back after it, opening Devid again from Spotlight or `~/Applications` brings it back.
- **Accepted:** by the owner, who merged #89 on 2026-11-16.

## D-049: Mail: Devid runs Mailpit to catch the mail that apps send (accepted 2026-11-16, schedules D-011's deferred mail catcher)

- **Context:**
  - D-011 deferred the mail catcher until v1 was in daily use, which it now is (v0.14.1). D-037 kept it deferred because the owner already runs Mailpit; on 2026-11-16 the owner asked for it in Devid.
  - Herd Pro ($99 a year), ServBay Pro and MAMP PRO charge for mail capture. Sail, DDEV, EnvKit and MAMP 7.5 ship Mailpit (`docs/research/competitors-2026-11.md`).
  - The owner already runs Mailpit 1.33.0 by hand: `~/.local/bin/mailpit`, started by a LaunchAgent, on 127.0.0.1:1025 (SMTP) and 8025 (web). After 34 hours it used 8.4 MB RSS and 2.25 s of CPU in total.
  - A catcher of our own in the daemon would save a process. But SMTP, MIME parsing and an inbox page are far more work than Mailpit already does, for less.
- **Decision:**
  - Devid ships Mailpit's official macOS builds (MIT license) in its runtime release, mirrored without a rebuild like Caddy, and the daemon runs Mailpit under its supervisor while Mail is on.
  - Mail is off by default. Turning it on downloads Mailpit (11 MB); nothing runs before that.
  - Mailpit listens on 127.0.0.1 only, with an allowlist for the Host header, no update check and no relay. SMTP is on 2525 by default (what Laravel's `.env.example` uses), and the inbox and its API on the next port.
  - While Mail runs, PHP's `mail()` lands in it too: Devid's PHP gets a `sendmail_path` that pipes to Mailpit (a setting, on by default).
  - Two stages, as designed on the canvas page "0.15.x", which the owner approved on 2026-11-16:
    - Stage 1, 0.15.0: Mail in the daemon, the CLI (`devid mail`), the TUI and the app, with on/off, status, settings, the `.env` lines and the quick menu. "Open inbox" opens Mailpit's own page in the browser.
    - Stage 2, a later 0.15.x: the inbox inside the app, over Mailpit's API.
- **Consequences:**
  - One more component to mirror and update. Mailpit releases often, so Devid pins the version it ships, as it does for Caddy.
  - With Mail on: about 16 MB RSS at rest and 25 MB with 200 messages, with no idle CPU measured (Phase 9, M1). With Mail off, nothing changes.
  - The owner's own Mailpit can keep its ports. Removing it is the owner's choice once Devid's Mail is in use.
- **Not now:** a dump viewer (the rest of D-011's deferral), an inbox per site (Mailpit stores each message's SMTP user name, so a site that sets `MAIL_USERNAME` could be told apart), and relaying mail to a real server.
- **Accepted:** by the owner on 2026-11-16, with the two stages and the canvas prototype.
- **Amended 2026-11-17 (D-051):** stage 2 was done before 0.15.0 could ship, since 0.15.0 waits for a runtime release with Mailpit. Both stages ship in 0.15.0.

## D-050: notifications for new mail use NSUserNotification (accepted 2026-11-16, amends D-049)

- **Context:**
  - The Mail page's "Notify on new mail" (D-049, the canvas board) needs macOS notifications from Devid.app, which is ad-hoc signed (D-010).
  - Tested on the owner's Mac (macOS 14.8) with ad-hoc signed test bundles:
    - **UserNotifications** (`UNUserNotificationCenter`): `requestAuthorization` failed at once with UNErrorDomain 1, "Notifications are not allowed for this application". No prompt was shown.
    - **`NSUserNotificationCenter`**, deprecated since macOS 11: the first notification made macOS show its permission banner ("Notifications may include alerts, sounds and icon badges", Options › Allow). After Allow, banners showed with their title, subtitle, text and sound.
- **Decision:**
  - Devid.app posts with `NSUserNotificationCenter` through objc2-foundation. Both objc2 crates are already in Tauri's tree; only their NSUserNotification feature is new.
  - **A new message:** the sender as the title, as in Mail.app, and the subject below it. No snippet: three lines were too much text for the owner.
  - **Turning notifications on** posts "Devid Mail · Notifications are on" at once, so macOS asks while the user expects it.
  - **Show** opens the Mail page. Banners show while the Devid window is in front, too.
  - **Checking:** the daemon's `status` carries the newest message (`mail.latest`: when Mailpit received it, the sender and the subject). The menu-bar icon checks every 5 s while Mail runs with notifications on (15 s otherwise). It notifies when the newest message is newer than the one it last saw, and stays quiet at its first look, so old mail does not notify when the app starts.
  - Outside an app bundle (a debug build run from a terminal), nothing is posted.
- **Consequences:**
  - A deprecated API: if a later macOS removes it, notifications stop and the switch should be hidden. A Developer ID signature, which D-010 does not plan, would allow UserNotifications.
  - Allowing notifications is up to the user. After Don't Allow, they stay quiet until allowed in System Settings › Notifications › Devid.
- **Not chosen:** `osascript` with `display notification`, which shows as Script Editor and needs its own permission, and no notifications at all.
- **Accepted:** by the owner on 2026-11-16, after the test notifications and with the two-line layout.

## D-051: the app's inbox shows email HTML through its own `mailview:` scheme (proposed 2026-11-16, accepted 2026-11-17, amends D-049)

- **Context:**
  - Stage 2 of D-049 puts the inbox inside Devid.app, as on the boards "Mail · Inbox" and "Mail · Inbox, empty".
  - Whoever sent an email wrote its HTML. Mailpit's `/view/<id>.html` serves it with its `<script>`, and the app's page can call the app's commands.
  - Laravel's mails need their inline styles and `<style>` blocks, and some embed images by `cid:`. A `srcdoc` frame would inherit the window's CSP (`style-src 'self'`) and lose them.
- **Decision:**
  - **Data through the daemon (D-012):** the page uses the inbox requests of M6a (`mail_list`, `mail_message`, `mail_headers`, `mail_raw`, `mail_read`, `mail_delete`, `mail_save`) and never calls Mailpit's API. New mail shows with the window's 2 s refresh, not over Mailpit's WebSocket.
  - **Email HTML through `mailview://localhost/<id>`,** a URI scheme the app registers:
    - Its reply carries its own CSP: `default-src 'none'; img-src * data:; style-src * 'unsafe-inline'; font-src * data:; form-action 'none'`. No scripts, frames, forms or plugins; styles, images and fonts load.
    - The page shows it in an iframe with `sandbox="allow-popups"`: an opaque origin, no scripts, no navigation of the window.
    - Before serving, `cid:` images point to Mailpit's part URL on 127.0.0.1, every `http-equiv` is renamed so no `<meta http-equiv="refresh">` works, and `<base target="_blank">` is appended.
    - Every `color-scheme` is renamed too, so each email shows its light design: its own backgrounds, and white where it sets none, as in Gmail and Mailpit. In dark mode, an email's dark rules otherwise put light text on that white (seen on 2026-11-16).
    - The HTML comes from the `mail_message` reply the page just got, kept in the app. Asking Mailpit again would mark the message read again after "Mark as unread".
  - **Links:** each link in an email opens as a new window. The window's navigation handler opens http, https and mailto URLs in the default browser, and allows nothing else outside the app's own pages and `mailview:`.
    - WebKit asks that handler before it opens a new window.
    - A link that would navigate the frame itself to http:// is blocked by WebKit as mixed content before the handler is asked; hence the `<base>`.
  - **Opening the inbox:** "Open inbox" in the menu-bar menu and in the quick menu opens the Mail page. Mailpit's own page stays one click away: ⋯ › "Open inbox in Mailpit", and "Open in Mailpit" for one message.
- **Consequences:**
  - Remote images in an email load, as in most mail apps. The mail comes from the user's own apps.
  - An email's dark-mode design does not show. The words `http-equiv` and `color-scheme` in an email's visible text show renamed.
  - A link with an explicit `target="_self"` to an http:// URL does nothing. Laravel's buttons use `target="_blank"`, and its plain links get the `<base>`.
  - Saving an attachment writes to ~/Downloads from the daemon. macOS may ask the first time whether `devid` may use the Downloads folder, and again after an update, since the signature is ad hoc (D-010). Not seen yet: the test daemon ran where Downloads is not reachable.
- **Not chosen:** a `srcdoc` frame (the window's CSP strips the email's styles) and Mailpit's `/view/<id>.html` in a frame (its scripts run).
- **Accepted:** by the owner, who merged #98 on 2026-11-16 after testing a debug build, and chose on 2026-11-17 to ship the inbox in 0.15.0 with stage 1.

## D-052: the target machine is the owner's Apple M1 with 8 GB RAM (proposed and accepted 2026-11-20)

- **Context:**
  - Since the start, the owner's Intel Mac (i5-8210Y, 2 cores/4 threads, 16 GB RAM, macOS 14.8) set the budget for every design choice. CLAUDE.md, PROJECT_CONTEXT and CONTRIBUTING named it.
  - On 2026-11-20 the owner moved Devid work to a new Mac: Apple M1, 8 cores, 8 GB RAM, macOS 26.6.1.
  - Devid 0.15.0 runs on it: `devid doctor` reports all good. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass natively on arm64.
- **Decision:**
  - The target machine is the M1 with 8 GB RAM.
  - Idle RAM, CPU and battery cost still matter in every design choice. RAM is now the tightest, at half of the old Mac's, and macOS, the browser and the owner's dev servers share it.
  - Intel Macs stay a supported platform (D-044 unchanged). Work that is light on 8 cores but heavy on 2 cores still needs a reason.
- **Consequences:**
  - Apple silicon builds are now tested by hand on the owner's Mac, as well as on GitHub's runners (D-046). On the owner's request, the README says Devid supports Macs with Apple silicon (M series) and is tested on an M1.
  - Intel builds keep CI on `macos-15-intel`. Whether they still get a hand test is open.
  - Measurements taken on the Intel Mac (Phase 7, Phase 8, PROJECT_CONTEXT) stay as recorded, with that machine named. New measurements name the M1.
- **Accepted:** by the owner, who merged #102 on 2026-11-20.

## D-053: Devid's commands on PATH for every shell, with a button to add them (proposed and accepted 2026-11-20, amends D-014)

- **Context:**
  - Setup (D-014) puts `~/.devid/bin` on PATH with one line in `~/.zshrc`, and that folder holds `devid`, `php` and `composer`. Only a terminal reads `~/.zshrc`; the shells that editors, scripts and tools such as Claude Code start do not, so `php` and `devid` are missing there.
  - The PHP versions, nginx, Caddy and Mailpit that Devid installs have no command of their own. Running one meant typing a path inside `~/.devid` and the flags Devid passes, such as nginx's prefix and config.
  - Nothing in the app showed whether a terminal finds Devid's commands, or put them back after the line was removed.
  - On 2026-11-20 the owner asked for an "Add to PATH" button, so that Devid's services are easy to call from a terminal, and chose the commands below, Settings plus the CLI, and `~/.zshenv`.
- **Decision:**
  - **More shims** in `~/.devid/bin`, hard links to `devid` like `php` (D-014): `php8.3`, `php8.4` and `php8.5` (that version anywhere, with Devid's ini), `nginx` (Devid's nginx on Devid's config, for `-t`, `-T`, `-s`, `-v`, `-V`, `-h` only, since the daemon starts it), `caddy` (with the daemon's XDG folders) and `mailpit` (`mailpit sendmail` delivers to Devid's SMTP port). A missing program says how to install it.
  - **Two startup files for zsh:** the marked PATH line goes into `~/.zshenv`, which every zsh reads, and stays in `~/.zshrc`. In a terminal, macOS's `/etc/zprofile` runs `path_helper` after `~/.zshenv` and moves its entries behind `/usr/local/bin`, so without the `~/.zshrc` line Homebrew's `php` would win again. bash keeps `~/.bash_profile`. The shell comes from the user database, since the daemon's launchd environment need not have `SHELL`.
  - **One switch in three places:** Settings › Terminal in the app (Add to PATH / Remove from PATH, with the command list) through the daemon's `shell_path`; `devid path [on|off]`, which works while the daemon is down; and `p` on the TUI's Settings page. `status` reports `terminal`, and `devid doctor` checks that every startup file has the line.
- **Consequences:**
  - A terminal opened before the change keeps its PATH until it is reopened; every message says so.
  - `nginx`, `caddy` and `mailpit` on PATH are Devid's. Devid's folder comes first on PATH, so it hides a Homebrew nginx, Caddy or Mailpit too. Removing the line from PATH, or calling the other copy by its full path, reaches those.
  - Existing installs get the shims and the `~/.zshenv` line with the next `devid self-update`, which runs setup.
- **Not chosen:** symlinks for the new commands (PHP resolves them for `PHP_BINARY`, and nginx would run without Devid's config); a PATH line in `~/.zshenv` only (Homebrew's `php` would win in a terminal); adding any folder the user picks, such as `~/.local/bin` (outside Devid's job).
- **Accepted:** by the owner, who merged #103 on 2026-11-20.

## D-054: dev servers on demand (proposed and accepted 2026-11-21, Phase 10, amends D-036 and D-040)

- **Context:**
  - A proxy site's dev server runs from Start to Stop (D-036). Nothing starts at login, so after a login or a crash every proxy site shows "Nothing answers" until its command is started by hand.
  - Once started, a dev server keeps its RAM all day. On the owner's M1 with 8 GB (D-052), three idle proxy sites held about 1.1 GB on 2026-11-21 (devid-site's `next dev` alone 777 MB), with 2.6 GB of swap in use.
  - A warm Next.js dev server answers its first page about 2 s after it starts.
  - Herd 2 starts dev servers on the first request and stops them after 5 minutes idle, behind Herd Studio.
  - On 2026-11-21 the owner picked this as the next feature.
- **Proposal:**
  - **Opt-in:** a proxy site can name one of its saved commands as `on_demand`, with `idle_stop` in minutes (10 by default, 0 for never).
  - **Waking:** when the dev server refuses a request, the web server asks the daemon over a unix socket (`~/.devid/run/wake.sock`). The daemon starts the command once and waits until its port accepts, then the web server sends the same request again (method and body included).
  - **Slow starts:** a page load still starting after 5 s gets a "Starting…" page that refreshes itself. Other requests wait up to 60 s. A command that exits shows its exit code and log.
  - **Idle:** while an on-demand command runs, the daemon checks every 30 s for requests (the site's access log, written only for on-demand sites) and open connections (the command's own sockets). An open tab keeps its HMR WebSocket and so counts as use. After `idle_stop` minutes of neither, the command is stopped and shown as sleeping.
  - **nginx first.** Caddy and Apache follow after a spike, or show on-demand as unavailable.
- **What it changes:**
  - **D-036:** a request, not only the user, can start the one command the user marked. It still never starts at login or by itself, and a repository cannot mark a command.
  - **Stop:** on an on-demand command, Stop means sleep until the next request.
  - **D-040:** the update resume skips on-demand commands.
- **Found on the way:**
  - nginx's implicit upstream for `localhost:<port>` skips a refused address for 10 s. In 0.16 a dev server that has just come up keeps showing "Nothing answers" for up to 10.6 s.
  - The fix is Phase 10's O2, which can ship on its own: a failed request tries once more through an `upstream` group with `max_fails=0`, but only if it never reached the dev server. The main path keeps the skipping group, since `max_fails=0` there would log a refusal on every other request.
- **Not chosen:**
  - `X-Accel-Redirect` back to the dev server, which nginx follows as a GET.
  - A full HTTP proxy in the daemon.
  - Holding every request until the server answers, which shows a blank tab during a long build.
- **Plan:** `docs/roadmap/phase-10.md`.
- **Status:** accepted by the owner on 2026-11-21 ("Ya, mulai O3"). O2 shipped in 0.16.1; O3 (nginx) merged on 2026-11-21 (#110); O4 (Caddy and Apache) merged on 2026-11-21 (#111); O5 (the app and the TUI) merged on 2026-11-22 (#113). They ship in 0.17.0.
- **Amended 2026-11-21 (O4, Caddy and Apache):** both wake on-demand sites, so on-demand is never "unavailable".
  - **Apache sends the client back.** Apache reaches the daemon through `ErrorDocument 503`, which loses the method and cannot send the request again itself. So the daemon answers `307` to the same URL, and the browser sends the request again, method and body included.
  - **No idle connections to an on-demand dev server.** Caddy and Apache would keep idle connections to the dev server open for reuse. The idle check counts an open connection as an open tab, so one held open by a dev server that never closes it kept the site awake. They now close each connection after its request (`keepalive off`, `disablereuse=On`), as nginx does.
  - **Apache keeps long connections, for all proxy sites.** An open tab's HMR WebSocket must survive, as it does on nginx.
    - Its proxy line gets `timeout=3600`, nginx's `proxy_read_timeout 1h`. Apache's `Timeout` of 60 s had cut slow responses and idle WebSockets.
    - `ServerLimit` goes from 1 to 16, so a graceful reload can start its new process while the old one finishes open connections. Before, every request after a config change waited for an open WebSocket to close: 89 s in the check.
    - Not chosen: a hard restart (SIGHUP), as Caddy does. Apache then needs about 10 s to kill a process with an open WebSocket, and every request waits for that.
- **Amended 2026-11-22 (O5, the app and the TUI):** the owner approved the board "Devid — Dev servers on demand (Phase 10 O5)" on 2026-11-22 ("Sudah, bangun app"). Two points differ from the plan's wording:
  - **One On demand card per site.** The card holds the switch, the command and the idle time, instead of a switch on a command row: only one command per site can be on demand.
  - **TUI key `z`.** `o` already opens the site.
- **Amended 2026-12-30 (a folder that is away):** a linked site whose folder cannot be read, because it was moved or its disk is not mounted, keeps its on-demand setting. Without the folder the site looks like a PHP site, so the next change of any setting used to forget it. The setting still goes when its command is removed, or when the site's own settings make it another type.
  - **The daemon listens for visits as soon as any site has the setting saved,** also when it starts without the folder.
  - **Once the folder is back,** `devid start` or any change of a setting serves the site as before. Nothing watches for the folder.

## D-055: explanations in tooltips on the site detail (accepted 2026-11-22)

- **Context:** the site detail had grown with Phase 8 and Phase 10. Every row carried a line of explanation, three cards had a note under them, and an on-demand command's state showed in its row and again in the On demand card. On 2026-11-22 the owner asked: "pada halaman detail site untuk teks-teks keterangan dipindahkan ke tooltip agar lebih ringkas dan bersih, dan kurangi narasi perulangan".
- **Decision:**
  - **Explanations move into tooltips.** Each row's title has an (i) that shows its explanation on hover or keyboard focus.
  - **Notes move to their headings.** The notes under App, Commands, On demand and Share are now the tooltips of those headings.
  - **What needs action stays on the page:** a PHP version that is not installed, a busy local port, a cloudflared that stopped, and why the on-demand switch is disabled.
  - **A status is said once.** The On demand card no longer repeats the command's state, which its row shows. That row says "Sleeping", and its chip's tooltip says when the command starts and stops.
- **How the tooltip works:**
  - It is fixed on the page body, as the menus are, so no card or scroll area clips it.
  - The (i) can be focused, and its label is the same text for screen readers.
  - Esc closes it. A redraw from polling waits until it closes.
- **Scope:** the site detail. Other pages keep their texts until there is a reason to change them.
- **Amended 2026-12-01 (Phase 18 M5):** the tooltip's icon is a (?) instead of an (i), on every page of the app and on the design boards that have one (Databases, New project, AI Agents), at the owner's request in a board comment ("ganti semua ikon (i) dengan (?) termasuk di semua halaman"). The (i) itself stays only where it marks a warning (a New project fact that needs attention, a failed step).

## D-056: Vite over HTTPS for Laravel sites (proposed and accepted 2026-11-22, Phase 11)

- **Context:**
  - laravel-vite-plugin writes Vite's address to `public/hot` (for example `http://[::1]:5173`), and Laravel's `@vite` tags load a page's scripts and CSS from it.
  - The plugin makes Vite serve HTTPS only with Herd's or Valet's certificates, found in their config folders, or with `VITE_DEV_SERVER_KEY` and `VITE_DEV_SERVER_CERT` plus `APP_URL`'s host.
  - With Devid, Vite stays on plain HTTP. In the Phase 11 spike on 2026-11-22, Chrome 158 loaded it from `https://<site>.test`, since it trusts loopback. Safari 26.6 blocked all of it, so the page stayed blank.
  - With the two variables set to the site's Devid certificate, both browsers worked, HMR included.
  - With an `APP_URL` on another host, Vite did not start at all (`ENOTFOUND localhost:8000`).
- **Proposal:**
  - When a PHP site's command starts, the daemon reads the project's `.env` for the host of `APP_URL` and for `VITE_DEV_SERVER_KEY`/`VITE_DEV_SERVER_CERT`.
  - If `APP_URL`'s host is the site's host, with no port, and the project sets neither variable, the command gets both. They point at the site's key and certificate in `~/.devid/certs`. Vite's `loadEnv` lets the process environment win over `.env`.
  - If the project uses laravel-vite-plugin and `APP_URL` names another host, nothing is set. `devid cmd`, the TUI and the app show one note that says how to fix `APP_URL`; it stays on the page, since it needs action (D-055).
  - Vite started in the user's own terminal is covered by the guide: two `.env` lines with absolute paths.
- **What it changes:** a PHP site's command now reads its project's `.env`, but only for `APP_URL` and those two names. Before, `.env` was read only for proxy sites, and only for `PORT`.
- **Not chosen:**
  - **Setting `APP_URL` on the command too.** Laravel keeps an environment `APP_URL` over `.env`, so queue workers, and Vite plugins that call `artisan`, would see another `APP_URL` than the app.
  - **Certificates in `~/.config/valet`.** Other tools read that folder as "Valet is installed".
  - **Proxying Vite through the site's web server.** Vite's module paths and CSS URLs still point at Vite's own address, so the project's `base` would have to change.
- **Plan:** `docs/roadmap/phase-11.md`.
- **Status:** accepted by the owner on 2026-11-22 ("Ya, mulai V2"). V2 (the daemon and the clients) merged on 2026-11-22 (#117) and shipped in 0.18.0, released on 2026-11-22.

## D-057: Linux starts with Ubuntu LTS, the CLI and the TUI (proposed and accepted 2026-11-23, Phase 12)

- **Context:**
  - D-044 puts Debian-based Linux after Apple silicon, which shipped in 0.14.0. On 2026-11-23 the owner chose Linux, not Windows, as the next platform.
  - The daemon's core, the CLI and the TUI already build and pass every test on CI's Ubuntu runners. DNS, ports 80/443, CA trust, start at login, the runtime builds, install and self-update are macOS-only (`docs/roadmap/phase-12.md`, "Where things stand").
  - A fully static musl PHP cannot load `.so` files, and Xdebug, pcov and the extension catalog are `.so` files (D-008, D-021).
  - On Debian, systemd-resolved is a separate package, and installing it takes over `/etc/resolv.conf`. Ubuntu uses it by default.
- **Proposal:**
  - **Target:** Ubuntu 24.04 and 26.04 LTS on x86_64, with the CLI and the TUI. Web servers: nginx and Caddy.
  - **One root step** (`sudo devid helper apply`, undone by `devid uninstall`):
    - systemd-resolved sends only `.test` to Devid's DNS port;
    - an nftables table, loaded at boot by a system unit, redirects `127.0.0.1` and `[::1]` ports 80/443 to the web server's high ports;
    - the Devid CA goes into the system store with `update-ca-certificates`, and browsers get it through NSS.
  - **As the user:** a systemd user unit for the daemon, the PATH line in `~/.bashrc` for bash, and `~/.devid`.
  - **Runtime:** PHP from static-php-cli's glibc targets, built for glibc 2.36 (Debian 12) and later, so `.so` extensions load. nginx and Devid itself as static musl builds.
  - **Testing:**
    - GitHub's Ubuntu runners, which allow `sudo`, for CI and most of the spike.
    - The owner's old Intel Mac running Xubuntu, reached over SSH, for real browsers and reboots. Claude runs these checks.
    - Nothing runs on the owner's M1, and there is no VM on it (D-013).
  - The spike (L1) confirms each part before any code lands.
- **Not chosen:**
  - **`net.ipv4.ip_unprivileged_port_start=80`:** every user's process could take a low port.
  - **`setcap` on the web server:** lost at every update of the binary.
  - **Debian first:** DNS without systemd-resolved needs its own answer. Debian follows Ubuntu.
- **Not in Phase 12:** the app on Linux, arm64 Linux, Debian without systemd-resolved, Fedora, Arch, Apache on Linux, and Windows (D-044).
- **Owner's answers (2026-11-23):**
  - Ubuntu first, on Xubuntu; the owner sets up the machine.
  - Claude runs the desktop checks on the owner's old Intel Mac running Xubuntu, over SSH on the local network.
  - The CLI and the TUI first; the app on Linux after them.
- **L1 (2026-11-23), on GitHub's Ubuntu 24.04 and 26.04 runners:** every part holds, with these details:
  - **PHP:** `SPC_TARGET=x86_64-linux-gnu.2.17`, not `native-…`, which builds for the build machine's CPU and died with SIGILL on older runners. Its newest glibc symbol is 2.17. Xdebug, pcov and apcu load, and it runs on Ubuntu 22.04 to 26.04 and Debian 12 and 13.
  - **DNS:** the global drop-in `/etc/systemd/resolved.conf.d/devid.conf` (`DNS=127.0.0.1:53535`, `Domains=~test`). No query outside `.test` reached Devid's port.
  - **Ports:** an `inet devid` nftables table with an `output` nat hook, loaded by a oneshot system unit. It works next to Docker and ufw.
  - **CA:** the system store serves curl and Firefox 160. Chrome 157 ignores it and needs `~/.pki/nssdb` (`certutil`) or its `CACertificates` policy; L3 picks one.
  - **The rest:** a systemd user unit, the `/proc` connection check, nginx and Devid as static musl builds (Devid's tests pass on musl), and about 19 MB idle for the daemon, nginx and one php-fpm master.
- **L2 (2026-11-23), runtime release `2026.11.23-19` (hadziqmtqn/devid-binaries#19):**
  - **What ships:** the Linux x86_64 runtime sits next to macOS's:
    - PHP 8.3 to 8.5 for glibc 2.17, with the eight catalog extensions;
    - nginx as a static musl build;
    - the official Caddy and Mailpit.
  - **Manifest:** Linux builds go in the same entries under the arch key `linux-x86_64`. Devid on macOS looks up only `x86_64` or `arm64`, so 0.18.0 reads the release unchanged.
  - **Extensions:**
    - linked with `-z nodelete`, so their libraries' exit handlers survive PHP's `dlclose`;
    - linked with `-Bsymbolic`, so their own OpenSSL and libc++ never bind to PHP's;
    - in CI, loaded with `LD_BIND_NOW` and smoke-tested on QEMU's Nehalem CPU too.
  - **imagick's fonts:** a Linux `type.xml` names Debian's and Ubuntu's DejaVu and Liberation fonts, since the static build has no fontconfig.
- **L3 (2026-11-23), the daemon on Linux (#125):**
  - **Chrome:**
    - Setup adds the CA to `~/.pki/nssdb` with `certutil`, as the user, the way mkcert does.
    - The owner chose it over Chrome's `CACertificates` policy on 2026-11-23 ("certutil, tanpa sudo"). The policy covers only Chrome and makes it say it is managed by an organization.
    - Without `libnss3-tools`, setup says so and goes on.
  - **One interface:** `crates/daemon/src/platform/`, as `macos.rs` and `linux.rs`. Both compile on both systems, so each one's plans are tested everywhere.
  - **The root step:**
    - `/etc/systemd/resolved.conf.d/devid.conf`;
    - `/etc/devid-ports.nft`, loaded by `devid-ports.service`;
    - the CA in `/usr/local/share/ca-certificates`.

    IPv4 only, as on macOS.
  - **As the user:**
    - `~/.config/systemd/user/devid.service`, with `KillMode=mixed` so the daemon stops its own children, and without lingering;
    - the PATH line in `~/.bashrc` and `~/.profile` for bash.
  - **Not on Linux yet:** Apache and the desktop app; Devid refuses both with a message.
- **Firefox (2026-11-24, found with 0.19.0-rc.1 on the owner's Ubuntu 24.04 machine):**
  - Ubuntu's Firefox snap (160) showed a security warning for a site that curl and Brave trusted. It reads neither the system store, which Mozilla's own build reads (L1), nor `~/.pki/nssdb`.
  - Setup now also adds the CA to every Firefox profile's database (`~/.mozilla/firefox/*` and `~/snap/firefox/common/.mozilla/firefox/*`), with certutil as the user, in line with the owner's choice for Chrome.
  - Uninstall removes it, and doctor checks each profile. Firefox loaded the site once the CA was in its profile.
- **L4 (2026-11-23), installing and updating on Linux:**
  - From the next release on, every devid release carries `devid-linux-x86_64`, a static musl binary built and tested on Ubuntu 24.04.
  - `install.sh` and self-update pick the binary for their own system. Linux on arm64 is refused until it has a build.
- **L5 (2026-11-24): released in 0.19.0** (#132), after 0.19.0-rc.1 and rc.2 on the owner's Ubuntu 24.04 Desktop machine:
  - install, setup, Brave and Firefox, reboot, and uninstall with every file compared;
  - `devid self-update` to 0.19.0.

  The guide's `/docs/linux` page and the READMEs went out with it. Arch-based distributions are a possible next target (owner, 2026-11-24), not yet a decision.
- **Plan:** `docs/roadmap/phase-12.md`.
- **Status:** accepted by the owner on 2026-11-23, answering the plan's three questions ("ubuntu dulu, berbasis Xubuntu"; "sesuai usulan kamu, dahulukan pondasi CLI dan TUI dulu baru ke desktop app linux").

## D-058: database binaries for every Devid platform (proposed and accepted 2026-11-24; supersedes D-006 in part)

- **Context:**
  - D-006 left databases to DBngin, which runs only on macOS. With Linux coming (D-057), the owner asked on 2026-11-24 for MySQL, PostgreSQL and MongoDB binaries for every OS Devid supports, prepared while Phase 12 testing goes on.
  - What upstream publishes:
    - **MySQL:** official builds for macOS (Intel and Apple silicon) and a generic Linux build for glibc 2.28. Oracle publishes only an MD5, on a download page that refuses scripts, and no machine-readable list of releases.
    - **MongoDB:** official Community builds for macOS and for named Linux distributions, with SHA-256s in its `full.json`. There has been no generic Linux build since 4.4.
    - **PostgreSQL:** source only. postgresql.org has no macOS or generic Linux binaries.
- **Decision:**
  - **Scope:** binaries only, in `devid-binaries`. Installing and running databases from Devid (daemon, CLI, TUI, app) is a later decision, so D-006 still stands for Devid itself.
  - **Platforms:** macOS on Intel and Apple silicon, and Linux x86_64: Ubuntu 22.04 and later, Debian 12 and later, and Arch (D-059). The manifest uses Devid's arch keys (`x86_64`, `arm64`, `linux-x86_64`).
  - **Versions:** every series upstream still supports, pinned in `db/versions.json`:
    - MySQL 8.4 LTS and 9.7 LTS (8.0 reached end of life in April 2026). The 26.x Innovation releases are left out: they have no Intel macOS build and are replaced every few months;
    - PostgreSQL 15 to 19 (14 ended on 2026-11-12);
    - MongoDB 7.0, 8.0 and 9.0 (major releases; the short-lived minor releases 8.2 and 8.3 are left out), with mongosh.
  - **MySQL and MongoDB are mirrored, PostgreSQL is built:**
    - **MySQL:** the official build, checked against the SHA-256 pinned in its pull request, repackaged without the debug server, the MeCab dictionary, static libraries, headers and man pages (about 80 MB instead of 170 MB). The files kept are unmodified.
    - **MySQL per platform:** Oracle stopped building MySQL for Intel Macs after 8.4.11 and 9.7.4; 8.4.13 and 26.x have none. So MySQL is pinned per platform: Intel Macs stay on their last build (8.4.11), and the other platforms move on (8.4.13). Every arch entry in the manifest carries its own `version`.
    - **MySQL on Linux:** three libraries are built from source into `lib/private`, where the binaries' runpath looks first:
      - `libaio.so.1` and `libnuma.so.1` for `mysqld`, since Ubuntu 24.04 ships libaio only as `libaio.so.1t64`;
      - ncurses 6 (`libncurses.so.6`, `libtinfo.so.6`) for the `mysql` client, since Arch has only the wide-character `libncursesw`.
      - They are built with static-php-cli's zig for glibc 2.17, since the runner's glibc would make them need symbols that Ubuntu 22.04 and Debian 12 lack.
    - **MongoDB:** `mongod` only (no `mongos`), checked against `full.json`. Linux uses the Ubuntu 22.04 build, which links OpenSSL 3 and libcurl 4.
    - **MongoDB on Linux:** Arch moved to OpenSSL 4 (`libssl.so.4`; OpenSSL 3 is the optional `openssl-3` package). So the archive carries OpenSSL 3.5's `libssl.so.3` and `libcrypto.so.3` in `lib/`, built with zig like MySQL's libraries. `mongod` has no runpath and stays unmodified, so it runs with `LD_LIBRARY_PATH=<archive>/lib`: Devid must set it when it runs `mongod` on Linux. The supervisor's per-service environment (`Spec.env` in `crates/daemon/src/supervisor.rs`) can carry it, with no wrapper script. libcurl comes from the system; Ubuntu, Debian and Arch all build it with the `CURL_OPENSSL_4` symbols `mongod` needs.
    - **mongosh:** the official build, checked against GitHub's digest.
    - **PostgreSQL:** built from source with OpenSSL 3.5 LTS linked statically (`no-atexit no-thread-pool no-quic`, since libpq refuses a library that can call `exit`), zlib, libedit and the contrib modules; no ICU, uuid-ossp or LLVM. It is relocatable: binaries find `share/` and `lib/` relative to themselves, and the links to libpq are rewritten to `@loader_path` (macOS) or `$ORIGIN` (Linux). macOS uses its own zlib and libedit and targets macOS 12. Linux builds with static-php-cli's zig toolchain for glibc 2.17, as PHP does, and must start on QEMU's Nehalem CPU.
  - **Checks:** every archive is unpacked under a new path on its own platform's runner. A server is created there, started on 127.0.0.1 and a spare port, then queried with the bundled client and stopped (`scripts/db-smoke.sh`). MongoDB is queried through mongosh. On Linux, `ldd` must show the bundled libraries loaded, and every Linux archive runs again in `archlinux` (without `openssl-3`), `debian:12` and `ubuntu:22.04` containers as an ordinary user.
  - **Releases:** a track of their own, `.github/workflows/db-release.yml`:
    - `db-YYYY.MM.DD-N` releases, and the rolling `db-latest` with the newest `manifest.json`;
    - the runtime releases, their manifest and `runtime-latest` do not change, so no Devid release reads the new builds;
    - a pull request that touches the database scripts builds and smoke-tests everything; a merge that changes `db/versions.json` publishes;
    - a weekly `db.py check` reports newer upstream versions and series, and changes nothing.
- **Limits found:**
  - MySQL's macOS builds need macOS 14 or later, and so do MongoDB 8.0 and 9.0 (7.0 needs 11). Devid's PHP and nginx target macOS 12.
  - MongoDB 5.0 and later need AVX on x86_64 (Sandy Bridge or newer), above the Nehalem floor of the rest of Devid's Linux runtime.
  - MySQL on Intel Macs no longer gets security fixes from Oracle's builds. Building it from source for Intel was not chosen: a MySQL build takes about an hour on CI.
- **Not chosen:**
  - **Third-party PostgreSQL builds** (theseus-rs/postgresql-binaries): quicker, but the builds would depend on an outside project.
  - **Adding the databases to the runtime release:** every PHP release would upload about 1.7 GB of database archives again, and the manifest Devid reads would grow.
  - **Downloading from upstream at install time:** MySQL's checksums cannot be fetched by a script, and MongoDB and PostgreSQL would each need their own download path in Devid.
- **Owner's answers (2026-11-24):**
  - Binaries only; every supported series; official MySQL and MongoDB builds mirrored and PostgreSQL built from source; a separate release track.
  - MySQL on Intel Macs: a version per platform, not one version for all and not a source build. MySQL Innovation releases: not yet, LTS only.
  - Arch support in the same pull request, with container smoke tests in CI ("Ya, kerjakan di #22").
- **Status:** accepted on 2026-11-24. The scripts and workflow are on the `db-binaries` branch of `devid-binaries`.
  - The MD5 of every pinned MySQL archive matched Oracle's download pages on 2026-11-24.
  - Every macOS arm64 archive (MySQL 8.4.13 and 9.7.4, PostgreSQL 15 to 19, MongoDB 7.0 to 9.0, mongosh 2.14.3) was built and smoke-tested on the owner's M1.
  - CI (hadziqmtqn/devid-binaries#22) built and smoke-tested every archive on its own runner: macOS Intel and Apple silicon, and Ubuntu 24.04.
  - On the owner's Ubuntu 24.04 VM (2 cores, 2 GB RAM, Devid 0.19.0 installed), every Linux archive passed `db-smoke.sh`, one at a time and without sudo; `mysqld` loaded the libaio and libnuma in its archive. Nothing was left on the VM.

## D-059: Arch-based Linux, starting with plain Arch (proposed and accepted 2026-11-24, Phase 13)

- **Context:**
  - 0.19.0 brought Devid to Ubuntu (D-057). On 2026-11-24 the owner named Arch-based distributions as the next Linux target.
  - Devid's binaries, units and certutil step already work there. Four parts depend on Ubuntu: systemd-resolved (off by default on Arch), `update-ca-certificates` (Arch uses p11-kit), the `nftables` package, and the font paths. A fifth comes with CachyOS, whose default shell is fish.
- **Decision:**
  - **Targets:** plain Arch Linux first ("Arch murni"), then CachyOS and EndeavourOS as derivative checks. Manjaro and others follow later.
  - **One Linux implementation that picks each part by what the system has,** not by distribution name. `/etc/os-release` only names the system in messages.
  - **DNS:** where systemd-resolved is off, setup may turn it on and point `/etc/resolv.conf` at its stub ("Aktifkan resolved"). Uninstall restores the file and the service's state. The spike (A1) must show that this works next to NetworkManager.
  - **CA:** p11-kit's `trust anchor` where `update-ca-certificates` is missing. If Arch's NSS reads the system store, the certutil step can be skipped there.
  - **fish:** a `~/.config/fish/conf.d/devid.fish` PATH file on every system, macOS included.
  - **Testing:**
    - GitHub's runners, with Arch under QEMU/KVM from its official cloud image;
    - a KDE Plasma VM on the old Mac for the desktop checks;
    - CachyOS in CI if possible, otherwise in a third VM used only for the final check.

    Never on the M1 (D-013), and no VPS.
  - **Order:** this phase next, then Windows (D-044). The Linux desktop app comes only on request, since the CLI and the TUI cover everything it does. The owner left the order and the VM's desktop to Claude's proposal. *(The app part is superseded by D-069 on 2026-12-20: the app comes to Linux after Windows.)*
- **Plan:** `docs/roadmap/phase-13.md`.
- **Status:** accepted by the owner on 2026-11-24 ("Terima, mulai A1"), with "Arch murni", "Aktifkan resolved", and "masukkan CachyOS dan dukungan fish ke rencana".
- **A1 (2026-11-24), on an Arch VM under QEMU/KVM on GitHub's runners (spike run 45311846301):** the decision holds, with these details:
  - **DNS:** turning systemd-resolved on works next to NetworkManager, with 0 queries outside `.test` reaching Devid. Undoing it restores `/etc/resolv.conf` and stops resolved together with its sockets, which otherwise restart it. `/etc/resolv.conf` must never be left missing: at the next boot systemd's tmpfiles links it to resolved's stub.
  - **CA:** `trust anchor --store` and `--remove` work, and the bundle comes back byte for byte.
  - **Browsers:** Arch's Chromium and Firefox read the system store through p11-kit. **Changed:** the certutil step stays on Arch as well, instead of being skipped. It covers browsers from outside Arch's repositories and does not clash with the system store.
  - **The rest:** 0.19's nftables unit works unchanged once `nftables` is installed. One `type.xml` serves both font layouts, with Liberation in `/usr/share/fonts/liberation/`. fish's `conf.d` file works as designed. CachyOS gives its installer's user fish and most likely runs resolved.
  - **Still open:** PATH in a desktop session (A1.6), on the KDE Plasma machine.
- **A2 (2026-11-24, #137; Arch run 45318939599):** the Linux platform layer picks each part by what the system has, and Ubuntu's steps are unchanged.
  - **CA:** **changed from A1's plan:** p11-kit's anchors folder (`/etc/ca-certificates/trust-source/anchors/devid-ca.crt`) and `update-ca-trust extract`, not `trust anchor`. That way uninstall does not need the user's CA file.
  - **DNS:** setup turns systemd-resolved on only where it is off and NetworkManager runs. It notes this in `/etc/devid-resolved.state`, and keeps the old `/etc/resolv.conf` as `/etc/resolv.conf.devid-backup`. Uninstall puts the file back and stops resolved with its sockets.
  - **fish:** `~/.config/fish/conf.d/devid.fish` on every OS. `DEVID_LOGIN_SHELL` overrides the login shell, for tests.
  - **0.19's dry-run bug** is fixed. Messages name pacman's packages on Arch, and opening a terminal finds konsole and GNOME's terminals.
  - **Fonts:** devid-binaries#23 lists both layouts in `type-linux.xml`.
- **A3 (2026-11-24, #138):** `scripts/arch-vm.sh` boots Arch's cloud image under QEMU/KVM on a GitHub runner, set up like a desktop. `linux-e2e.sh` runs there in CI's `arch-e2e` job on every pull request. In `release.yml`, an `arch-e2e` job runs it on the Linux binary that ships, and `publish` waits for that job.
- **A1.6 (2026-11-24, #139), on the owner's Arch KDE Plasma VM:** with 0.19's lines, the desktop session had no `~/.devid/bin`. SDDM starts Plasma through `bash --login`, which reads only `~/.bash_profile`, and that file's `~/.bashrc` returns early when the shell is not interactive.
  - **Fix:** bash gets its line in `~/.bash_profile` where that file exists, else in `~/.profile`. `environment.d` was not needed.
  - **Cleaning up:** `devid path off` and uninstall clean every startup file Devid may have written.
  - **Also fixed:** the CA goes to Firefox's XDG profiles (`~/.config/mozilla/firefox`, which Firefox 160 used), to the snap's and to Flathub's. Devid's terminal no longer tries Konsole's Flatpak, which ignores the folder it is given.
- **A4 (2026-11-24 to 2026-11-25): released in 0.20.0** (#140 for rc.1, #142), after 0.20.0-rc.1 on the owner's three VMs on the old Mac:
  - **Arch Linux with KDE Plasma:** install, Firefox and Chromium, a reboot, and `devid self-update` to 0.20.0. Uninstall was then identical to the state before.
  - **Ubuntu 24.04:** rc.1 over 0.19.0, with only the version changing, then the update and uninstall.
  - **CachyOS:** fish's PATH file in a new terminal and in the desktop session (Plasma Login Manager), Firefox, UFW left alone, and uninstall.

  The guide's `/docs/linux` page and the READMEs went out with it. CachyOS confirmed A1's guess: it runs systemd-resolved, so setup only adds the drop-in there.

## D-060: after Phase 13, database integration comes before Node and Bun (accepted 2026-11-24)

- **Context:**
  - D-058 builds MySQL, PostgreSQL and MongoDB for every Devid platform, but no Devid release installs or runs them. Linux has no DBngin.
  - D-035 leaves Node to the user: commands get nvm's Node for their folder (its `.nvmrc`, else nvm's default alias), and otherwise whatever Node or Bun the login shell's `PATH` has. Devid ships neither.
  - On 2026-11-24 the owner asked when Node and Bun binaries would fit.
- **Decision:**
  - The phase after Phase 13 (Arch, D-059) wires D-058's databases into Devid: installing them, running them under the daemon's supervisor, their data folders and ports, and the CLI, the TUI and the app.
  - Node and Bun runtimes come later, in a phase of their own. Until then D-035 stands.
- **Why databases first:**
  - Their binaries are ready and tested (D-058), and Linux and Arch users have no DBngin.
  - Whoever runs a Node dev server in Devid already has Node.
- **For the Node and Bun phase (found 2026-11-24):**
  - **Node lines:** 22 (maintenance until 2027-04-30), 24 (until 2028-04-30) and 26 (Active LTS since 2026-10-28).
  - **macOS:** Node 24 and 26 need macOS 13.5; only Node 22 runs on macOS 11 and later, while Devid targets macOS 12.
  - **Intel Macs:** Node 26 rates Intel macOS Tier 2 until early 2028, Node's main branch rates it Experimental, and Node 27's alpha builds have no Intel macOS build.
  - **pnpm and Yarn:** Node 26 no longer bundles Corepack (Node 24 does), so they need a source of their own.
  - **Bun:** 1.4.5 has baseline builds for CPUs without AVX2, which fits the Nehalem floor of Devid's Linux runtime.
  - **The work:** Node, Bun and Deno publish official builds with checksums, so mirroring them is small. The phase's work is in Devid:
    - choosing a version per project (`.nvmrc`, `.node-version`, `engines` and `packageManager` in `package.json`, Bun's lockfile);
    - living beside nvm, fnm and Volta without fighting over `PATH`;
    - shims for `node`, `npm`, `npx` and `bun` (D-053), and a place for global packages;
    - the Devid CA through `NODE_EXTRA_CA_CERTS`, updates and uninstall.
  - **Cost:** no idle RAM, only disk (about 40 to 70 MB per version), so it fits D-052 whenever it comes.
- **Owner's answer (2026-11-24):** "Integrasi database dulu".
- **Status:** accepted on 2026-11-24. No plan yet: the database phase gets its roadmap file when Phase 13 closes.

## D-061: Devid runs MySQL, PostgreSQL and MongoDB, with accounts (accepted 2026-11-25, Phase 14)

- **Context:**
  - D-058 built the databases for every Devid platform, published in devid-binaries' `db-latest`. D-060 made running them the phase after Arch.
  - macOS users have DBngin; Linux users have nothing comparable. On the owner's M1, DBngin runs PostgreSQL 18 on 5432 and MySQL 9.7 on 3306.
  - The owner asked for easy creation of several accounts and easy password resets: "yang saya harapkan ada fitur mudah membuat beberapa akun database dan mudah reset password".
- **Decision:**
  - **Engines:** MySQL, PostgreSQL and MongoDB from `db-latest`. Devid reads it as a second manifest (`downloads/db-manifest.json`), using each platform entry's own `version`.
  - **One server per engine,** in the series the user picks. Switching series keeps the old data folder.
  - **Folders:**
    - binaries in `~/.devid/db/<engine>-<series>/`;
    - data in `~/.devid/data/<engine>-<series>/`;
    - sockets in `~/.devid/run/`;
    - logs in `~/.devid/log/<engine>.log`.
  - **The supervisor gains** a stop timeout per service, stops that do not hold the lock `status` needs, a log file per service, a readiness check, and an orphan check by executable path.
  - **Starting:** off until started by hand (`devid db start`), then with the daemon. No on-demand start, which would need a TCP relay.
  - **Ports:** 127.0.0.1 only, on the usual port, else the next free one, chosen at the first start and saved. On the owner's M1 that gives 3307 and 5433 next to DBngin.
  - **Accounts:**
    - `devid db user add|password|list|remove`, with generated passwords and `devid db env <engine> <account>` for the `.env` lines;
    - the same actions in the TUI and the app;
    - passwords enforced on every engine;
    - Devid's own way into each server, so any password can be reset, the main account's included;
    - the passwords Devid sets kept in `accounts.toml`, readable only by the user;
    - MySQL's `root` and PostgreSQL's `postgres` without a password from this computer, and MongoDB's `root` with a generated one.
  - **Clients** (`mysql`, `mysqldump`, `psql`, `pg_dump`, `pg_restore`, `mongosh`) as terminal commands (D-053), linked only for installed engines.
  - **Updates** within a series through `devid update`. A new series is a dump and restore.
  - **Uninstall:** `uninstall --purge` keeps `~/.devid/data` unless `--delete-databases` is given.
  - **Limits shown:** macOS 14 for MySQL and for MongoDB 8.0 and 9.0, AVX for MongoDB, no more MySQL fixes on Intel Macs, no Linux arm64, and `LD_LIBRARY_PATH` for `mongod` on Linux.
  - **Interfaces:** `devid db`, a TUI page, `devid doctor`, and an app page built from a design board the owner approves.
  - **DBngin and Homebrew:** Devid never starts, stops or reads their servers or data. It only avoids their ports.
- **Owner's answers (2026-11-25):**
  - "Database dulu": databases before the Linux desktop app.
  - The accounts wish, quoted under Context.
  - "Ikuti rekomendasi" for all ten questions in `phase-14.md`.
- **Plan:** `docs/roadmap/phase-14.md`, milestones D1 to D5, towards 0.21.0.
- **Status:** accepted on 2026-11-25. D1, the spike, comes next.
- **D1 (2026-11-25, spike run 45522275157 and the owner's M1):** the decision holds, with these details:
  - **Accounts:** every account and password check passed on macOS (Apple silicon and Intel), Ubuntu and Arch, for every series, and Devid's PHP and a Laravel migration connected with a Devid account.
  - **MySQL:** runs with `--mysqlx=OFF`, since DBngin's `mysqld` holds 33060 on every interface. It also runs with `--skip-log-bin` and `--performance-schema=OFF`, which halves its idle memory to about 175–225 MB.
  - **PostgreSQL:** `initdb` refuses a password method without a superuser password, so Devid runs `initdb -A trust` and writes `pg_hba.conf` itself. It runs with 32 MB `shared_buffers` and 50 connections, at 11–26 MB idle.
  - **MongoDB:** access control is on from the first start, and the localhost exception creates Devid's administrator. It runs with a 0.25 GB cache and diagnostic data collection off, at 15–35 MB idle on macOS (140–190 MB of PSS on Linux, mostly its program's clean pages).
  - **Socket paths:** MySQL refuses a socket path over 103 bytes, so Devid checks the length.
  - **Orphan check:** on Linux `comm` is only the program's name, so the orphan check reads `/proc/<pid>/exe`.
  - **Not tested yet:** minor updates, since `db-latest` has one build per series. They move to D2.
- **D2 (2026-11-25):** the daemon runs the databases. The decision holds, and D1's details are in the code:
  - **The supervisor:** a stop timeout per service, readiness by the port and the server's own socket, stops outside the status lock, and an orphan check by executable path on Linux.
  - **The database release:** a second manifest, `downloads/db-manifest.json`.
  - **The daemon:** `devid db list|install|start|stop`, and `devid update` within a series.
  - **Tests:** CLI tests with fake servers, and `scripts/db-e2e.sh` with the real builds in CI.
- **D3 (2026-11-25):** the CLI, the TUI and accounts. The decision holds, with these details:
  - **Commands:** `devid db user add|password|list|remove`, `devid db env|use|port|create|remove`, and a Databases page in the TUI with an Accounts view.
  - **PostgreSQL's `postgres`** keeps no password. `devid db user password` refuses it, since `postgres` is trusted from this computer and a password would never be checked. Every other account can get a new one, MySQL's `root` and MongoDB's `root` included.
  - **`.env` lines** of the main account leave `DB_DATABASE` out, so Laravel's default stays.
  - **The clients** reach Devid's server unless told where to go. `mongosh` gets no password on its command line, which `ps` would show.
  - **`uninstall --purge`** keeps `~/.devid/data` unless `--delete-databases`.
  - **Stop time:** the login service now gives the daemon 75 s to stop (launchd's `ExitTimeOut`, systemd's `TimeoutStopSec`), so a database's clean stop is never cut short.
  - **The M1 check:**
    - MySQL 8.4 ran on 3307 and PostgreSQL 18 on 5433, next to DBngin's servers, which Devid never touched.
    - On each engine, the CLI and the TUI made two accounts each and gave one a new password.
    - A Laravel app migrated with each account.
- **D4 (2026-11-25):** the app's Databases page, from the board the owner approved ("Setuju, lanjutkan D4"). The decision holds, with these details:
  - **The page:**
    - tabs per engine;
    - the server's card with a switch;
    - the accounts with Copy `.env` and ⋯;
    - the port and the series in Settings, and the data folder in Storage;
    - explanations behind (i) (D-055).
  - **Secrets stay out of the page:** passwords and `.env` lines reach the clipboard through the app's `copy_db`, which asks the daemon. The page holds a password only while it shows a new one.
  - **Accounts are listed when the server on screen changes or after an action,** not on every refresh, since each list runs the engine's client.
  - **Open in Terminal** was the owner's change after the preview: "ada tombol buka di terminal dan terminal ini bukan hanya bawaan macOS, contohnya di laptop saya ada Cmux maka muncul juga dipilihan itu".
    - **What it opens:** the server's client at its prompt, as the main account, through Devid's shim.
    - **Which terminal apps:** the app lists the apps whose document types run `.command` files (the `Shell` role), as Finder's Open With does. A fixed list of terminals would miss new ones, and an app that only shows scripts as text is left out. The page remembers the last pick.
    - **MongoDB's password** goes through a script only the user can read, which deletes itself, never through a command line.
- **Released so far (2026-11-25):** 0.20.1 was tagged on main for PHP 8.6 (D-062), so it carries D2 and D3: the daemon's databases, `devid db` and the TUI's page. Nothing is installed or started until the user asks for a database. The app's page (D4) and the docs come with 0.21.0.
- **D5 and 0.21.0 (2026-11-26):** the decision holds. Every pull request checks the three engines on macOS, Ubuntu and Arch (`db-e2e`, and `arch-e2e` running `scripts/db-e2e.sh` in its VM). 0.21.0-rc.1 passed on the owner's M1, next to DBngin, and on the Ubuntu, Arch and CachyOS VMs, where a real `uninstall --purge` kept `~/.devid/data`, a reinstall used it again with its accounts, and `--delete-databases` removed it. 0.21.0 adds the app's page and the docs: the README, CONTRIBUTING, PROJECT_CONTEXT, CLAUDE.md and the guide's `/docs/databases`.
- **Released (2026-11-26):** 0.21.0, release run 45755040242, is GitHub's Latest, and `devid-latest` carries it.

## D-062: PHP 8.6 joins 8.3, 8.4 and 8.5 (accepted 2026-11-25, amends D-009)

- **Context:**
  - php.net released PHP 8.6.0 on 2026-11-19. Its active support runs to 2028-12-31 and its security support to 2030-12-31. PHP 8.3's security support ends on 2027-12-31, and 8.4's active support on 2026-12-31.
  - D-009 adds a minor version "once static-php-cli builds it". static-php-cli 2.8.5 (2026-04-18), which builds every Devid PHP, predates 8.6. Its 8.6 support exists only in its unreleased v3 branch ([crazywhalecc/static-php-cli#1226](https://github.com/crazywhalecc/static-php-cli/pull/1226)).
  - Upstream on 2026-11-25:
    - **Xdebug:** 3.5 refuses 8.6. Only 3.6.0alpha1 supports it, a GitHub tag that is not on PECL.
    - **pcov:** 1.0.12 (2024) uses macros 8.6 removed. The fix was merged on 2026-11-24 ([krakjoe/pcov#134](https://github.com/krakjoe/pcov/pull/134)) and is not released.
    - **phpredis**, compiled into Devid's PHP: 6.3.0 predates 8.6's `zend_string` session save path; 6.4.0RC1 (2026-11-23) supports it.
    - **The catalog:** the newest imagick still uses aliases that 8.6 removed (`XtOffsetOf`, `zval_dtor`). apcu 5.1.28 calls `php_verror()` with the argument 8.6 dropped. igbinary and msgpack predate 8.6's `zend_string` `unserialize_callback_func`, and memcached its `zend_string` session save path; their fixes are merged upstream, not released. No swoole release supports 8.6. mongodb's CI tests 8.6, and ldap comes from php-src.
  - The owner asked: "php8.6 sudah rilis, perlu ditambahkan?"
- **Decision:**
  - **Versions:** Devid supports PHP 8.3, 8.4, 8.5 and 8.6 from devid 0.20.1. `php8.6` joins the terminal commands (D-053), and the TUI and the app list 8.6.
  - **8.3 stays** until its security support ends on 2027-12-31. Then D-009's end-of-life rule applies.
  - **The default stays 8.5** for new installs (`default_php`) until Xdebug 3.6.0 is stable and the catalog builds for 8.6. 8.6 then becomes the default in a release of its own.
  - **The build:** static-php-cli 2.8.5 stays. For 8.6 only, `devid-binaries` adds the two fixes spc's v3 branch makes (`--enable-pic` instead of `--with-pic`, and `<locale>` before `php.h` in C++ sources) and builds Xdebug 3.6.0alpha1, phpredis 6.4.0RC1 and pcov from its fix commit. CI turned up two more fixes, also for 8.6 only: phpmicro's patches named exactly, since spc's list of versions ends at 8.5, and on Linux autoconf answers that keep `epoll_pwait2` (glibc 2.35) out of a build for glibc 2.17. Each goes once its project releases 8.6 support. 8.3 to 8.5 build as before.
  - **The catalog for 8.6:** official releases only. The aliases 8.6 removed come back at build time with their 8.5 definitions (`extensions/php-8.6-compat.h`, the list spc v3 restores), so imagick, ldap and mongodb build. apcu, igbinary, memcached, msgpack and swoole skip 8.6 (`SKIP` in their recipes) until a release of theirs supports it.
  - **D-009's rule:** a new minor may ship before static-php-cli releases support for it, when the fixes are small and limited to that version.
- **Why:**
  - 8.6 is supported until 2030, and projects that want it can use it now. Nothing changes for 8.3 to 8.5 or for anyone who does not install 8.6.
  - The default stays on the version where Xdebug and the whole catalog work.
- **Cost:** three more PHP jobs in each runtime release, about 20 minutes per architecture each (D-009). `devid-binaries`' Actions cache already held 10.7 GB in nine PHP caches, over GitHub's 10 GB, so with twelve some release jobs start from a cold cache: slower, still correct.
- **Owner's answers (2026-11-25):** "Setuju" to the decision as proposed, "Tambal untuk 8.6" for the build, "Rilis + alias" for the catalog, and "Boleh" to the CLAUDE.md line.
- **Status:** accepted on 2026-11-25; done in 0.20.1, released on 2026-11-25.
  - **The builds:** hadziqmtqn/devid-binaries#25, then hadziqmtqn/devid-binaries#26 for Linux. The first release run (45566973176) failed because zig cannot link libde265's `__builtin_cpu_supports`, so on Linux libde265 is built without its AVX2 and AVX-512 kernels. Runtime release `2026.11.25-22` has PHP 8.6.0 for all three platforms, with Xdebug, pcov and the 8.6 catalog.
  - **Devid 0.20.1** (#147, tag `v0.20.1`, release run 45624809523 after dry run 45618449527) adds 8.6 to the daemon, the CLI, the TUI and the app. Its smoke test passed with 8.6.0, Xdebug and pcov on arm64, x86_64 and Linux.
  - **Also in 0.20.1:** it was tagged on main, so it carries Phase 14 D2 and D3 (#146, #150): databases in the daemon, `devid db` and the TUI's Databases page. No database is installed or started until the user asks for one, and the docs cover them from 0.21.0.
  - **The guide:** hadziqmtqn/devid-site#21, after the release.
  - **Record:** `docs/implementation-timeline/daemon/2026-11-25-php-8.6.md`.

## D-063: `devid new` creates projects with the frameworks' own tools (accepted 2026-11-25, Phase 15)

- **Context:**
  - The owner asked for a feature that creates projects: "buatkan fitur baru untuk create project PHP, Laravel, Wordpress, NodeJs, dll", with suggestions before any documentation.
  - Devid serves folders (D-011), detects their app type (D-035), runs their dev servers on demand (D-036, D-054) and, from Phase 14, runs databases with accounts (D-061). Making the project itself is still done by hand.
  - Herd's wizard creates Laravel apps only; its WordPress guide is manual. Local covers WordPress only.
  - React retired Create React App on 2025-02-14. The frameworks keep their own create tools current with each release.
- **Decision:**
  - **Interfaces:**
    - `devid new <template> <name>` in the CLI;
    - a wizard in the TUI (`n` on the Sites page);
    - later, a page in the app, built from a design board the owner approves (D-026).
  - **Templates in this phase:**
    - blank PHP, Laravel (plain, and the React, Vue, Svelte and Livewire starter kits), WordPress, Symfony, CodeIgniter 4 and static;
    - Node.js: React, Vue, Svelte and vanilla through Vite, Next.js, Nuxt, SvelteKit, Astro, and an Express API.
  - **Official tools:**
    - Devid runs each framework's own create tool: Composer's `create-project`, WP-CLI, `npm create` or `npx`.
    - The tools run with fixed options, so nothing prompts, and only official packages run, by their exact names.
    - Devid writes files of its own only where no tool exists: blank PHP, static, and the Express API.
  - **The job:** the daemon runs it and reports its progress. The tools' output goes to `~/.devid/log/new-<name>.log`.
  - **Where:** `--path`, else the first parked folder. With none, Devid offers to create and park `~/Sites`.
  - **What Devid sets up:**
    - the site and its preset, and `--php` through `devid isolate`;
    - the database: SQLite for Laravel by default, MySQL or PostgreSQL through Devid's accounts (D-061); always a Devid MySQL account for WordPress;
    - Mail's settings;
    - the dev-server commands with on-demand start (D-054);
    - Vite over HTTPS (D-056).
  - **WP-CLI** joins Devid like `composer.phar`: downloaded from WP-CLI's GitHub release with its SHA-512, and the terminal command `wp` (D-053).
  - **Node.js** stays the user's own (D-035, D-060), found through Devid's nvm lookup. npm is the default; pnpm, Yarn or Bun are used only if already installed.
  - **A failure** keeps what was made, and Devid says what is there and how to remove it.
- **Owner's answers (2026-11-25):**
  - "saya ikut rekomendasi kamu", for the eight recommendations in `phase-15.md`.
  - For Node.js, the official create tools rather than Devid's own templates: "Ya, tulis rencananya".
- **Owner's answer (2026-11-26):** "Ya, seperti Laravel". Symfony gets `--db`, with SQLite by default and MySQL or PostgreSQL through a Devid account (D-061), written to `.env.local`.
- **Owner's answer (2026-11-26), WordPress Multisite:** "ya nanti kamu catat". It is not in this phase. Devid's nginx and Caddy have no multisite rewrite rules, and no site serves `*.<name>.test` or has certificates for it (`phase-15.md`, "Not in this phase").
- **Owner's answer (2026-11-26), multi-tenant Laravel:** "Ya, catat". `devid new` gets no tenancy option, since tenancy is a package plus design choices inside the app. Two pieces of serving are later work: subdomains of a site with their certificates, and an account that may create databases (`phase-15.md`, "Not in this phase").
- **Not in this decision:**
  - templates from a Git repository;
  - Devid's own Node and Bun (D-060);
  - more frameworks;
  - deploying;
  - WordPress Multisite (later; `phase-15.md`, "Not in this phase");
  - a multi-tenant option for Laravel. Subdomains of a site and accounts that may create databases are later work.
- **Plan:** `docs/roadmap/phase-15.md`, milestones N1 to N5, towards 0.22.0, after Phase 14.
- **N1 (2026-11-26):** every official tool ran without prompts on the owner's M1 and the Ubuntu VM. D-063 stands, and N1 settles details for N2 and N3 (`phase-15.md`, "N1 results"):
  - **Node templates:** Devid runs each tool without its own install step, then the package manager itself, since create-astro exited 0 after a failed `npm install`. Next.js, Astro and Nuxt make no Git repository.
  - **Node minimums:** each template's minimum is its framework's `engines.node`, read when `devid new` runs. Astro needs 22.23.4, Nuxt 22.22.3, and Laravel's starter kits 22.18, for Vite+.
  - **Laravel's starter kits** come from each kit's `dev-main` with `--stability=dev`, as Laravel's installer takes them. They run `npm install` and a build inside `create-project`.
  - **Symfony's web app** is made without Docker files (`extra.symfony.docker` set to `false`). Devid writes `DATABASE_URL` and `MAILER_DSN` to `.env.local`. Symfony gets `--db` as Laravel does (the owner's answer below).
  - **WordPress:**
    - `wp core download`'s default `.tar.gz` loses 46 long file names in WordPress 7.1 when WP-CLI 2.12.0 unpacks it, so Devid passes the zip from wordpress.org's version API and runs `wp core verify-checksums` after it;
    - `wp` runs without PHP 8.5's deprecation notices.
- **N2 (2026-11-26):** `devid new` in the daemon and the CLI, for the PHP templates, Laravel with SQLite, MySQL or PostgreSQL and its starter kits, Symfony, CodeIgniter 4 and WordPress. WP-CLI is downloaded on first use with its SHA-512, and `wp` is a terminal command (D-053). Laravel with MySQL or PostgreSQL keeps Laravel's own scripts, since the kits' install runs from them; Devid then switches the database and migrates (`phase-15.md`, "N2 results").
- **N3 (2026-11-26):**
  - **The Node.js templates** (Vite's React, Vue, Svelte and vanilla, Next.js, Nuxt, SvelteKit, Astro, Express) run their create tool without its install or Git step, then `npm install`. They check the framework's `engines.node` first.
  - **The site** gets a free dev port from the framework's usual one, and a `dev` command, which starts on demand (D-054) and follows the site's port through `$PORT`.
  - **The TUI's wizard** is `n` on the Sites page.
  - **Not yet:** `--pm`.
  - **Astro's command** adds `--ignore-lock`, since Astro 7 detaches its dev server when it detects an AI agent (`phase-15.md`, "N3 results").
- **N4 (2026-11-26):**
  - **The app's New project sheet** opens from the + menu on Sites or with ⌘N. It was built from the board the owner approved ("Board N4 sudah oke, lanjut bangun").
  - **It shows** the daemon's job step by step, a first database download's progress, and what was made. `new_templates` now reports the Node the job uses.
  - **Checked** in a browser with a fake daemon. The owner's own try comes with the rc (`phase-15.md`, "N4 results").
- **N5 (2026-11-26 and 2026-11-27):**
  - **A weekly check:** `new-templates.yml` runs `scripts/new-e2e.sh` every Monday on macOS and Ubuntu. It makes 24 projects with the real tools (every template, Laravel's databases and kits, Symfony's databases and skeleton), and each must answer over HTTPS. It also runs on a pull request that changes the templates. All 24 passed on the owner's M1.
  - **N3's first-visit 502** came from the test moving each site's port right before its visit, during nginx's reload, not from `devid new`.
  - **The check's first run on GitHub's runners found a bug.** `devid new` did not start the daemon's on-demand listener, so on a computer with no on-demand site yet, a new Node.js project did not wake at its first visit. N3's checks had turned the listener on with `devid app set` first. Fixed in N5, with a test.
  - **WP-CLI's newest release** is read from the redirect of its `releases/latest` page, not from GitHub's REST API, whose limit without a token (60 requests an hour per address) a CI runner ran out of. The phar and its SHA-512 still come from that release.
  - **The guide's `/docs/new-project` page,** in English and Indonesian, waits in devid-site#25 for the release. 0.22.0-rc.1 comes next (`phase-15.md`, "N5 results").
  - **rc.1 (2026-11-27)** passed on the owner's M1 and on the Ubuntu, Arch and CachyOS VMs. The owner's try of the app's sheet asked for one field component and the frameworks' own logos, which the sheet now has: one 28 px field for the Name input and every select, and each brand's mark from Simple Icons (CC0-1.0). Its next requests followed:
    - the template list keeps its scroll;
    - a pick no longer hands the focus, and its suggestions, back to the Name field;
    - with no parked folder, the Folder field opens Finder's folder chooser directly (`phase-15.md`, "rc.1").
- **rc.2 and 0.22.0 (2026-11-27):** the decision holds. rc.2 carries the sheet's changes, and passed the owner's try in the app on the M1 ("Sudah saya coba, semua berjalan normal"). 0.22.0 ships `devid new` in the CLI, the TUI and the app, WP-CLI as the terminal command `wp`, and the weekly check of every template; the guide's `/docs/new-project` merges with the release (`phase-15.md`, "rc.2").
- **Released (2026-11-27):** 0.22.0, release run 45978586677, is GitHub's Latest, and `devid-latest` carries it (`phase-15.md`, "0.22.0").
- **Status:** accepted on 2026-11-25. N1, N2 and N3 done on 2026-11-26; N4 and N5 done on 2026-11-27, after the owner's tries of rc.1 and rc.2; done in 0.22.0, released on 2026-11-27.

## D-065: subdomains of a site, accounts that may create databases, WordPress Multisite (accepted 2026-11-28, Phase 16)

- **Context:**
  - Phase 15 left WordPress Multisite and a multi-tenant option for Laravel for later (D-063, owner's answers of 2026-11-26). Both need a site's subdomains served, with certificates, and per-tenant databases need an account that may create them.
  - Devid's DNS already answers every name under `.test`. The web servers match each site's exact host, and each certificate names one host. Devid accounts have rights on their own database only (D-061).
  - Valet serves a site's subdomains, and its certificates name `*.<name>.test`. Herd follows it.
  - On 2026-11-28 the owner chose this work over a Linux desktop app and Windows 10/11 ("Subdomain dulu"), and took every recommendation ("Ya, ikuti semua").
- **Decision:**
  - **Subdomains:** every site also answers on one level of subdomains, `<sub>.<name>.test`, with no setting. Deeper names are refused like unknown hosts. Proxy sites get them too, with their `Origin` rewrite widened to the subdomains.
  - **Certificates:** one per site, naming `<name>.test` and `*.<name>.test`, from the same CA. Existing leaves are reissued once; no sudo and no new trust step.
  - **Accounts:** `devid db user add <engine> <name> --create-databases`, and a checkbox in the TUI and the app. On MySQL the account gets every right on databases named `<name>_…`; on PostgreSQL it gets `CREATEDB`. MongoDB is not included.
  - **WordPress Multisite:** `devid new wordpress <name> --multisite subdomain|subdir`. nginx and Caddy get WordPress's subdirectory rules, for a site whose `wp-config.php` turns `MULTISITE` on without `SUBDOMAIN_INSTALL`.
  - **Clients:** a site's details say once that it answers on `*.<name>.test`, with an (i) tooltip (D-055); no design board. The guide gets `/docs/subdomains`.
- **Not decided here:** how nginx and Apache are held to one level (settled in S1), and the name of the command that changes an existing account (settled in S3).
- **S1 (2026-11-28):** the decision holds. On the M1, Safari's stack, Chromium 156 and Firefox 160 accept a `*.<name>.test` leaf from Devid's name-constrained CA and refuse it for deeper names. nginx gets a one-level regular expression next to the site's exact name, since its wildcard matches every depth; Caddy's `*` is one label; Apache's alias matches every depth, so a guard answers deeper names with 421 on HTTP, and its HTTPS keeps the existing shortcut for unknown hosts. Vite needs nothing, while Next.js refuses `/_next/hmr` until the `Origin` map covers the subdomains. WordPress's subdirectory rules work on nginx, and Caddy has its own version of them; Apache reads WordPress's `.htaccess`. On the Ubuntu VM, curl with the system store and Firefox 160 behave the same; Brave headless never finishes a page there, but logs `ERR_CERT_COMMON_NAME_INVALID` only for the deeper name, so S2 adds a subdomain to the Linux e2e check in headless Chrome (`phase-16.md`, "S1 results").
- **S2 (2026-11-28):** built as decided. A site's leaf names `<host>` and `*.<host>`, recorded in a `.names` file beside it, so older leaves are reissued once, and a reissued certificate reloads the web server. nginx, Caddy and Apache serve one level of subdomains, proxy sites included, and refuse deeper names; the local port is unchanged. On the M1, `scripts/smoke.sh` and a Next.js and a Laravel app on a throwaway Devid passed on all three servers; `scripts/linux-e2e.sh` checks a subdomain in curl and headless Chrome (`phase-16.md`, "S2 results").
- **S3 (2026-11-28):** built as decided. The command for an existing account is `devid db user create-databases <engine> <name> on|off`. MySQL's grant escapes the `_` in the account's name. A wildcard in a database grant is deprecated since MySQL 8.2 and works while `partial_revokes` is off, as Devid leaves it; on the M1 it worked on MySQL 9.7 and 8.4, and on PostgreSQL 18 `CREATEDB` let the account own what it made without reaching another account's database. On S2's CI, headless Chrome on Ubuntu loaded a subdomain with Devid's CA, which closes S1's Linux gap (`phase-16.md`, "S2 results" and "S3 results").
- **S4 (2026-11-28):** built as decided. `devid new wordpress --multisite subdomain|subdir` runs `wp core multisite-install` and writes WordPress's own `.htaccess` for the kind, for Apache. nginx and Caddy add the subfolder rules for a site whose `wp-config.php` makes a subfolder network, which a network made by hand gets too. WP-CLI and WordPress 7.1 also accept a URL with a port, so the weekly template check makes both kinds on its spare ports. On the M1 a second site and its admin opened on nginx, Caddy and Apache for both kinds (`phase-16.md`, "S4 results").
- **S5, the clients (2026-11-28):** as decided, no design board.
  - **A site's details:** the CLI (`devid app`), the TUI (the site's menu) and the app (a Subdomains row with an (i)) say once that it answers on `*.<host>`.
  - **New project:** the TUI's wizard and the app's sheet offer WordPress's networks.
  - **Accounts:** the TUI's `m` and the app's checkbox and menu item let an account make databases.
  - **The app's labels:** the network labels are In subfolders and On subdomains, since longer ones were cut in the sheet's narrow select. 0.23.0-rc.1 follows (`phase-16.md`, "S5 results").
- **rc.1 and 0.23.0 (2026-11-29):** the decision holds. 0.23.0-rc.1 passed on the owner's M1 (each site's certificate reissued once, subdomains answering, DBngin untouched) and on the Ubuntu, Arch and CachyOS VMs over the real 443 (subdomains, both kinds of WordPress network, an account that may make databases, a clean uninstall), and the owner's try of the app ("Sudah, semua normal"). 0.23.0 ships Phase 16; the guide's `/docs/subdomains` merges with it (`phase-16.md`, "rc.1 and 0.23.0").
- **Released (2026-11-29):** 0.23.0, release run 46260062377, is GitHub's Latest, and `devid-latest` carries it. The run's first attempt failed in `scripts/smoke.sh`, whose subdomain check asked nginx once, right after a reload; the second attempt passed, and #172 makes the check wait (`phase-16.md`, "0.23.0").
- **Not in this phase:** deeper subdomains, subdomains on a local port or through Share (D-037), a tenancy option in `devid new laravel`, MongoDB accounts that may create databases, and aliases.
- **Plan:** `docs/roadmap/phase-16.md`, milestones S1 to S5, released as 0.23.0.
- **Status:** accepted on 2026-11-28; S1 to S4 done on 2026-11-28; S5 done and released in 0.23.0 on 2026-11-29.

## D-066: Devid on Windows 11 x64, with the app (accepted 2026-11-30 as a direction, Phase 17)

> The logon task in the user's session is superseded by D-068 (2026-12-19): the daemon runs in session 0 from an S4U task at boot, with a preshutdown service.

- **Context:**
  - D-044 orders the platforms: Apple silicon, then Linux, then Windows. Linux shipped in 0.19.0 and 0.20.0 (D-057, D-059).
  - D-019 and the README call Windows the largest effort: it needs its own PHP builds and has no php-fpm.
  - The code uses Unix sockets, POSIX signals and `pre_exec` hooks in 20 files outside `platform/`, and nothing builds for Windows (`phase-17.md`, "Where things stand").
  - On Windows, Herd, Laragon, ServBay and Local write each site's name into the hosts file, which holds exact names only. None of them documents wildcard subdomains there (`phase-17.md`, "What others do").
  - On 2026-11-30 the owner asked "setelah ini, apakah sudah bisa masuk ke Windows app + desktop?" and, after Claude's answer, said "Ya, tulis rencananya".
- **Decision (the direction):**
  - Phase 17 brings Devid to Windows 11 x64, with the daemon, the CLI, the TUI and the desktop app.
  - It starts with a spike (W1) and ships as 0.24.0.
  - Windows 10 and arm64 are out, and the Linux desktop app stays apart (D-059).
- **Proposed design** (W1 tests it; `phase-17.md`, "Proposal"):
  - **DNS:** an NRPT rule sends `.test` to Devid's DNS. A rule cannot name a port, so on Windows Devid's DNS listens on `127.0.0.1:53`. The rule covers D-065's subdomains, which a hosts file cannot.
  - **CA:** the machine's Root store, in the same elevated step.
  - **Ports:** nothing to set. The web server listens on `127.0.0.1:80` and `:443` as the user.
  - **PHP:**
    - the PHP project's NTS x64 builds, which load DLL extensions, so Xdebug and the catalog keep working;
    - php-cgi, which the daemon starts on demand: up to 4 processes per version, stopped after 10 s idle.
    - This amends D-004's php-fpm and D-008's static builds, for Windows only.
  - **The daemon:** a logon task as the user; its API on a named pipe that only the user can open; a job object for its children; each server's own stop and reload commands.
  - **Web servers:** nginx (the default) and Caddy. Apache waits, as on Linux.
  - **Install:** `install.ps1`, unsigned at first. Signing, for example through SignPath Foundation, is the owner's call once W1 shows what Smart App Control does.
- **Not chosen:**
  - the hosts file;
  - Acrylic DNS Proxy;
  - a Windows service running as SYSTEM;
  - WSL (D-001);
  - static-php-cli's Windows build, whose `php.exe` cannot load DLL extensions.
- **W1 on GitHub's runners (2026-12-01):** the direction holds. Runs 46531834796 to 46542144210 on `windows-2025` back the design, with these changes (`phase-17.md`, "W1 results"):
  - **DNS:** an NRPT rule to Devid's DNS on `127.0.0.1:53` works in curl.exe, Chrome, Edge and Firefox, subdomains included. `::1` serves when `127.0.0.1:53` is taken.
  - **The CA** goes in the machine's Root store, and CryptoAPI and the browsers enforce its `.test` constraint. Each leaf also names a CRL that Devid serves, since Windows' own curl.exe refuses a leaf with no CRL address.
  - **PHP on demand:** the daemon hands its listening socket to php-cgi as standard input, the way php-cgi starts its own children. No php-cgi runs while idle; the first request takes about 50 ms, and 4 run at once.
  - **Port 80** can be held on Windows: IIS, HTTP.sys, administered exclusions. Setup and `devid doctor` name the cause, and HTTPS on 443 works either way.
  - **Smaller rules:**
    - nginx's config uses forward slashes;
    - children start with `DETACHED_PROCESS`, so none brings a `conhost.exe`;
    - PostgreSQL never runs under an elevated token;
    - MongoDB stops with its `shutdown` command;
    - the app needs `icons/icon.ico`.
  - **Still open:** the VM's questions (the runtime DLLs, the firewall prompt, WSL, the logon task, Smart App Control and the app).
- **W3b's processes (2026-12-01)** (`phase-17.md`, "W3b's processes"):
  - **User commands** start with a console that has no window (`CREATE_NO_WINDOW`), not with `DETACHED_PROCESS`. A console program started by a process without a console opens a window of its own, and npm starts `cmd.exe` and node. Each command brings one `conhost.exe`.
  - **Services** keep `DETACHED_PROCESS`. The VM checks whether their own children open windows.
  - **MongoDB** stops through mongosh as Devid's administrator, since it runs with access control.
  - **The logon task** runs at priority 4, not Task Scheduler's 7, with no time limit and no stop on battery. It serves Devid's default home only, since a task cannot set `DEVID_HOME`.
- **W3b's tests (2026-12-01)** (`phase-17.md`, "W3b's tests"): Windows' database servers listen on TCP only, and Devid's clients reach them there. MySQL's `--socket` names a pipe on Windows, which stays off.
- **W3c's PHP (2026-12-01)** (`phase-17.md`, "W3c's PHP"):
  - **The pool is a process:** `devid daemon php-pool <version>`, Devid's own binary, which the supervisor runs as it runs php-fpm elsewhere. It is not a thread in the daemon, so the supervisor's restart, stop, pid file and log work as for any service, and a fault in it ends only that version's PHP.
  - **Its ports:** 9083 for PHP 8.3 up to 9086 for 8.6, on `127.0.0.1`.
  - **Extensions:** a Devid-owned `conf.d\devid-windows.ini` turns on Devid's extensions that the build has as DLLs. php.ini stays the owner's.
  - **PHP's CA bundle** is the Root store's certificates plus the Devid CA.
  - **nginx reloads** with `nginx -s reload`.
- **W3c's extensions and new projects (2026-12-01)** (`phase-17.md`, "W3c's extensions and new projects"): a catalog extension's own DLLs stay in its folder under `php-ext`, which goes on PHP's PATH, rather than beside `php.exe`, where a PHP update would remove them.
- **W3c's on-demand dev servers (2026-12-01)** (`phase-17.md`, "W3c's on-demand dev servers"):
  - **The wake endpoint** is a fixed port, `127.0.0.1:9080`, since the web servers' configs name it before the daemon first listens.
  - **Any local user** can reach that port, where a Unix socket admits only the owner. Accepted, since a wake request only starts a command the owner saved for an on-demand site.
- **W3d's user side (2026-12-02)** (`phase-17.md`, "W3d's user side"): Devid's bin goes first in the user's `Path` in the registry, not in the machine's, which would need admin rights for a per-user setting. A PHP on the machine's `Path` still comes first; the doctor says so.
- **W3d's elevated step (2026-12-02)** (`phase-17.md`, "W3d's elevated step"):
  - **UAC:** the step runs as an administrator through `runas`, and reports to the caller through a pipe that only the user can open, since it has no console of the user's.
  - **Windows' default ports** are 80, 443 and 53, where the web server and the DNS listen as the user.
  - **Port 80 or 443 taken:** setup moves the web server to 8088 or 8443 rather than stopping, so HTTPS stays on 443 when only HTTP.sys holds 80, and it names the holder.
  - **The CRL:** each Windows leaf names `http://127.0.0.1:9081/devid-ca.crl`, which the daemon serves, empty and signed at each request. Leaves elsewhere name none, as before.
  - **Deferred:** the `::1` fallback for port 53, until a holder of `127.0.0.1:53` shows up; the doctor names it meanwhile.
- **W1 on the VM (2026-12-13):** the direction holds, with these changes (`phase-17.md`, "W1 results on the VM"):
  - **The Visual C++ runtime ships beside `php.exe`:** a fresh Windows 11 has none, and PHP's builds need it. Each Windows PHP archive carries `vcruntime140.dll`, `vcruntime140_1.dll`, `msvcp140.dll` and `vcomp140.dll`, of 14.51 or newer for 8.6's VS18 build, so setup still installs nothing system-wide (W2). `devid.exe` links the C runtime in (`+crt-static`).
  - **No console for the daemon:** `devid.exe`'s manifest sets `consoleAllocationPolicy` to `detached`, so the logon task's daemon opens no window, and `devid` keeps the terminal's console when run from one. This settles the choice the proposal left to W1, over a windowless second program.
  - **A crashed daemon comes back:** the logon task also has a time trigger every five minutes, which `IgnoreNew` skips while the daemon runs. `RestartOnFailure` did not restart a killed daemon, and a repetition of the logon trigger starts only at the next logon. `devid daemon stop` turns the task off until `devid setup` turns it on again, since the trigger cannot tell a stop from a crash.
  - **For W4:** the task named per user, since `\Devid` is the machine's and a second user got "Access is denied"; the helper's report pipe open to an elevated administrator, for a standard user's UAC; the databases stopped at sign-out and shutdown through a hidden window, since a daemon without a console gets no log-off event.
  - **Smart App Control,** when on, blocks a new unsigned `devid.exe` and PHP's own unsigned `php.exe` and `php-cgi.exe`. Signing stays the owner's call, now with that answer, and so does one Devid user per PC: the CA's removal, the NRPT rule and ports 53, 80 and 443 are the machine's.
  - **Still open:** the app (W5), WSL, and `install.ps1` under Smart App Control (W4).
- **W4's users (2026-12-13):** the logon task is `\Devid-<SID>`, one per user, since task names are the machine's; the SID rather than the account name, which can change. The elevated step's report pipe also admits the Administrators group, since a standard user's UAC prompt runs the step as the administrator who answered it. When the step ends without a word, setup says that Windows may have blocked `devid.exe` or the step could not reach the terminal.
- **W4's sign-out (2026-12-13):** the daemon opens a hidden top-level window, never shown, on a thread of its own. Windows sends `WM_QUERYENDSESSION` and `WM_ENDSESSION` to such windows but no console event to a process without a console, as the logon task's daemon is. The window asks for the same stop as a console's log-off, shows "Devid is stopping its servers" meanwhile, and answers `WM_ENDSESSION` only once every service has stopped, or after 20 s; Windows ends the process once it answers. One thread, no extra process.
- **W4's mail() (2026-12-14):** on Windows PHP's `mail()` reaches Mail through PHP's own SMTP client (`SMTP = 127.0.0.1`, `smtp_port`), not `sendmail_path`: PHP runs that through cmd.exe there, which reads no single quotes. A message without a From header then fails, as it does with PHP's SMTP client anywhere on Windows.
- **W4's PostgreSQL with a restricted token (2026-12-15):** Devid starts PostgreSQL on Windows with a restricted token, as pg_ctl does: the Administrators and Power Users groups only deny, no privilege is left but the one every process has, and the user is added to the token's default DACL. It does so whether or not the daemon is elevated, so PostgreSQL runs under a daemon started from an elevated terminal or with UAC off, and on CI's runner. This supersedes the refusal below.
- **W4's PostgreSQL as an administrator (2026-12-15, superseded the same day by the restricted token above):** PostgreSQL on Windows refuses an administrator's token. Until Devid starts it with a restricted token, as pg_ctl does, `devid db start postgresql` refuses at once when the daemon runs as an administrator (elevated, or UAC off) and says why; `status` and `doctor` say the same. The owner chose this first and the restricted token next.
- **W4's updates (2026-12-14):** on Windows an update stops the service whose files it replaces, puts the new files in place and starts the service again, since Windows can neither replace nor rename a running program or the folder it runs from. The service is down for that moment only, after the download and the checksum. macOS and Linux keep the service running until the new files are in place.
- **Amended (2026-12-01), the version:** Phase 18's MCP (D-067) ships first and takes 0.24.0, as D-067 provides, so Windows ships as 0.25.0. Where this entry and `phase-17.md` said 0.24.0, they now mean 0.25.0.
- **Plan:** `docs/roadmap/phase-17.md`, milestones W1 to W6, released as 0.24.0 (now 0.25.0, see the amendment above).
- **Released (2026-12-24):** 0.25.0, release run 51466208254, is GitHub's Latest, and `devid-latest` carries it, with `install.ps1` and the Windows builds for the first time. It went through four rcs on a Windows Server 2025 VPS. The guide's `/docs/windows` went live the same day (`phase-17.md`, "0.25.0").
- **Status:** accepted on 2026-11-30 as a direction; W1 done on 2026-12-13 except the app, W3 on 2026-12-11, W2 and W4 on 2026-12-19, W5 (the app) on 2026-12-23; W6 done and released in 0.25.0 on 2026-12-24. The design under "Proposal" in `phase-17.md` shipped with the amendments above and D-068.

## D-067: `devid mcp`, an MCP server that agents start over stdio, and an AI Agents page (proposed and accepted 2026-12-01, Phase 18)

- **Context:**
  - Coding agents (Claude Code, Codex, Cursor, VS Code, Claude Desktop) load tools from MCP servers. Laravel Herd ships one, `herd-mcp.phar`, with tools that read sites, PHP and services and others that install and start them (`phase-18.md`, "What others do").
  - Herd's server left orphans: herd-community#1694 counted 108 processes holding about 620 MB, and later reports up to 1,326. A commenter traced it to a server loop that never noticed its stdin had closed. Claude Code starts one server per session and per subagent, so every leak multiplies.
  - The CLI, the TUI and the app reach the daemon only through `protocol::request`, whose Unix socket Phase 17 replaces with a named pipe on Windows (D-066). Most of what an agent wants is already a `Request`.
  - The target machine has 8 GB of RAM (D-052), and the competitors note sold Devid as having no AI features.
  - On 2026-11-30 the owner asked whether an MCP feature could be worked on in parallel with Windows; Claude answered yes, starting with a plan. On 2026-12-01 the owner answered the plan's questions and placed it as Phase 18.
- **Decision:**
  - **`devid mcp`:** a CLI subcommand speaking MCP over stdio, started by the agent and ending when its stdin closes. No resident process, nothing new in the daemon, no network request, no telemetry.
  - **Through the existing client only:** MCP code calls `protocol::request` and never opens the daemon's socket or pipe, so Phase 17's transport serves it unchanged. No `libc`, `std::os::unix` or signal handlers in MCP code; it lives in `crates/cli/src/mcp/` and changes nothing in `server.rs`, `protocol.rs`, `supervisor.rs` or `platform/`.
  - **Protocol:** Devid's own small JSON-RPC layer on serde_json, answering both the `initialize` handshake (2025-11-25 and earlier) and 2026-07-28's `server/discover` and per-request `_meta`; `tools/list` and `tools/call` only. Not `rmcp`, which requires Tokio and a dozen more crates in a workspace with no async runtime, and changed major version three times in 2026.
  - **Tools:** read-only by default (status, sites, this folder's site, PHP, logs, Devid's databases and the `.env` lines of its local accounts, mail, templates). Tools that change something (link, isolate, Xdebug, a site's commands, restart, Devid's database start, create and accounts, clearing mail, `devid new`) exist only with `--allow-changes` in the agent's registration, and carry MCP's hints so the client can ask first.
  - **Never tools:** anything with sudo or the helper, trust, login items, PATH, update, uninstall, removals, Share, adding Devid to an agent, and DBngin's servers (D-061).
  - **Which site:** the agent's working folder, sent as `cwd` the way the CLI sends it, or a `site` name; `--cwd` where a client starts it elsewhere.
  - **Adding Devid to an agent:** `devid mcp add claude|codex [--allow-changes]` runs the agent's own command at once (`claude mcp add --scope user …`, `codex mcp add …`) with the absolute path to `devid`, and `devid mcp remove` runs the agent's remove. Devid never opens an agent's config file; for Cursor, VS Code and Claude Desktop it prints the JSON. It records what it added in a file of its own, and `devid uninstall` removes those entries.
  - **The app:** an AI Agents page, its own item in the sidebar before Settings, so someone new to Devid sees the feature and Settings stays short. Add and Remove for Claude Code and Codex (through `devid mcp add`, run by the same helper as `devid doctor`: the login shell on macOS, `devid` directly on Windows once Phase 17 brings the app there), each other client's JSON with Copy, and an "Allow changes" switch, off by default. A design board comes first.
  - **The competitors note's Trust line** changes from "no AI features" to what Devid offers that others do not: no AI built in, an optional MCP server that is read-only unless the user allows changes, with no resident process.
  - **The release** ships on its own as soon as it is ready, before Windows if it comes first; D-066's 0.24.0 then moves to the next minor.
- **Owner's answers (2026-12-01):**
  - **The Trust line:** "ya pembanding itu diubah agar tetap bisa bersaing di era AI ini, namun tetap membawa perbedaan dari kompetitor".
  - **Changes:** "ya cukup menggunakan flag `--allow-change`", then "menggunaka flag --allow-changes"; no Devid setting.
  - **Adding to agents:** "saya setuju dengan saranmu, MCP di-set ke AI Agent lewat Devid, tentunya ini nantinya muncul di Desktop App agar setup lebih mudah", and "langsung menjalankan perintah".
  - **`db_env`:** "ya boleh hanya env dan akun lokal saja".
  - **The release:** "ya boleh dirilis dulu".
  - **The app:** "saya setuju dengan usulanmu", and "untuk menu MCP dipisah dari `Settings` disisi lain agar orang yang baru kenal Devid langsung faham bahwa fitur ini ada dan halaman Settings juga tetap lega".
  - **The phase:** "MCP masuk ke Phase 18".
- **M1 (2026-12-01):** the decision holds.
  - **Built:** `devid mcp` with the seven read tools, both protocol forms, and tests for them, for end of file and for a killed agent.
  - **Claude Code 2.1.332** speaks 2026-07-28 (`server/discover`, then `tools/list` with `_meta`), connects, and starts the server in the project's folder.
  - **Exit:** `devid mcp` ends 1 to 3 ms after its stdin closes, a call in flight or not, and within about 11 ms of its agent's SIGKILL. Node opens its pipes close-on-exec, so no other process keeps them, and no parent check is needed.
  - **Cost:** idle, 1.7 MB of physical footprint, one thread, no CPU. `devid` grows by 65 KB.
  - **`claude mcp add`** keeps the absolute path and the flag, and refuses a second `devid`, so `devid mcp add` removes the entry first.
  - **Still to check:** a session with the model (does it read `structuredContent` or the text), Claude Desktop, Codex and Cursor (`phase-18.md`, "M1 results").
- **Not decided here:** the page's name and layout, which M5's board settles (working name: AI Agents).
- **Not chosen:** `rmcp`; a resident MCP server or one over HTTP; a Devid setting for changes; Devid editing an agent's config file; a section inside Settings.
- **Plan:** `docs/roadmap/phase-18.md`, milestones M1 to M6.
- **M2 (2026-12-01):** the six other read tools, in `src/mcp/` only. `mail` lists 50 messages at most, since 100 came to about 24,000 tokens with the answer's two copies; a message's HTML comes only when asked for or when it has no text. On a throwaway Devid, Claude Code read a Laravel site's `.env` lines for Devid's MySQL and the email the site sent, through these tools only (`phase-18.md`, "M2 results").
- **M3 (2026-12-01):** the ten change tools, only with `devid mcp --allow-changes`; `mail_clear` is the one marked destructive, `db_start` and `new_project` the ones marked as reaching the internet. On a throwaway Devid, Claude Code started MySQL, created a Laravel project with a kit and MySQL, turned Xdebug on and started Vite through them; Claude Code waited for a 37 s `new_project` without a timeout, and a call dropped mid-way left the daemon's job to finish (`phase-18.md`, "M3 results").
- **M4 (2026-12-01):**
  - `devid mcp add|remove|agents`, with Devid's own record of what it added in `mcp-agents.json`.
  - `devid uninstall` removes those entries first.
  - Agents are found on PATH with PATHEXT's extensions, so Windows needs no OS-specific code.
  - The guide's `/docs/mcp`, README, and the competitors note's Trust line ("no AI built in" plus the optional MCP server).
  - The check with the owner's own Claude Code moves to M6's rc, since `add` registers the installed `devid`, which is 0.23.0 on the M1 (`phase-18.md`, "M4 results").
- **M5 (2026-12-01):**
  - The owner approved the AI Agents board and its name.
  - The app's AI Agents page, after Logs: an Allow changes switch, Add and Remove for Claude Code and Codex, and Copy for the JSON of Cursor, VS Code and Claude Desktop.
  - It runs `devid mcp agents|add|remove` through `devid_in_shell`, the login-shell helper that `doctor` now shares, and never reads an agent's files.
  - The try in the real app with the owner's own Claude Code comes with M6's rc (`phase-18.md`, "M5 results").
- **rc.1 and 0.24.0 (2026-12-01):** the decision holds.
  - 0.24.0-rc.1 passed on the owner's M1: `devid mcp add claude` added Devid to their Claude Code, and a session with only Devid's tools read a Laravel site's URL, PHP version and Xdebug state. DBngin and the tunnel were untouched.
  - It passed on the Ubuntu and Arch VMs: `devid mcp agents`, the 13 and 23 tools over stdio, tool calls, and `add` and `remove` with a stand-in `claude`; each uninstall left the VM as it was.
  - The owner's try of the AI Agents page worked; the one change asked for, the agents' official logos, went in before 0.24.0 (#188).
  - Codex, Cursor, VS Code and Claude Desktop were not tried with Devid: the first three are not installed on the M1, and Claude Desktop's config is the owner's to change. 0.24.0 ships Phase 18 (`phase-18.md`, "M6: 0.24.0-rc.1").
- **Released (2026-12-01):** 0.24.0, release run 46672222172, is GitHub's Latest, and `devid-latest` carries it. The owner's M1 runs it. The guide's `/docs/mcp` went live on 2026-12-02, after the owner redeployed a push Vercel had missed (`phase-18.md`, "0.24.0").
- **Status:** accepted on 2026-12-01; M1 to M5 done on 2026-12-01; M6 done and released in 0.24.0 on 2026-12-01.

## D-068: on Windows the daemon runs in the background, in session 0 (accepted 2026-12-19, Phase 17)

- **Why:** W4's last check, the databases at sign-out, ran on a rented Windows Server 2025 VPS (build 26100) on 2026-12-19 (`phase-17.md`, "The VPS checks").
  - Every service ran with `DETACHED_PROCESS`, so each console program it started got a console window of its own. After a login PostgreSQL opened hundreds, one per backend; its backends hung, DWM crashed and the session was logged off. PR #219 gives services a console without a window instead.
  - With that fixed and every stop logged, a sign-out still killed the databases. The daemon heard the session end, but Windows sent the log-off control event to every console program in the session, which ended php-cgi, nginx, MySQL and PostgreSQL within 0.08 s (exit 0x40010004). `mysqladmin shutdown` and `pg_ctl stop` could not start (0xC0000142), since a session that is ending starts no new process. No daemon in the user's session can stop the databases cleanly at sign-out.
  - A spike on the VPS ran the same `devid.exe daemon run` from a Task Scheduler task with an S4U logon at boot. The daemon and every service ran in session 0, with no window; a sign-out left the same 13 processes running and the data intact; after a reboot everything was ready 12 s after boot with nobody logged on; `https://hello.test` served PHP as the user. A shutdown still killed the databases, without a word in any log: Task Scheduler ends a running task's processes at once, as `Stop-ScheduledTask` showed.
  - The owner asked that no terminal window ever appear, and for a Windows service in the background if possible ("jika bisa tidak sampai muncul terminal seperti ini berapapun itu jumlahnya … jika masih ada upaya bisa pindah ke windows service (balik layar) itu lebih baik").
- **Decision:**
  - **The daemon's task:** setup registers `\Devid-<SID>` (whose action became `devid daemon launch` after the first reboot; see below) with an S4U logon (Task Scheduler's "run whether the user is logged on or not" without storing a password), a boot trigger, and the five-minute time trigger that brings a crashed daemon back. It runs as the user, with the user's normal token, in session 0. It replaces the logon task, which setup removes.
  - **The shutdown service:** `DevidShutdown`, a Windows service that runs as `NT AUTHORITY\LocalService` from a copy of `devid.exe` under `%ProgramFiles%\Devid`, which only administrators can change. At `SERVICE_CONTROL_PRESHUTDOWN` it sets the event `Global\Devid-Preshutdown`, which every daemon waits on, and waits until each daemon's mutex (`Global\Devid-Daemon-<SID>`) is released, up to its preshutdown timeout. It never connects to a daemon's pipe, so it can ask for a stop and nothing else.
  - **The user's right:** S4U needs "Log on as a batch job". Administrators have it; setup's UAC step grants it to the user. *(Superseded by the amendment below: the right was not what Task Scheduler checks.)*
  - **Unchanged:** the daemon runs as the user, with the user's files, commands and PATH; PostgreSQL still starts under a restricted token; `devid daemon stop` still asks over the pipe and then turns the task off.
- **Costs:**
  - Sites and databases run from boot, before and without a login, as a service would. On an 8 GB PC that is their idle memory from boot; `devid autostart` still decides whether nginx and PHP start with the daemon.
  - The service is one more process, idle at a few MB, and setup's UAC step does more. A self-update does not replace the service's copy, and neither does `devid setup` while the system setup is in place, since it then skips the elevated step; `devid helper install` does. *(Corrected on 2026-12-25: this said that `devid setup` does too.)*
  - A window or prompt from a user command (`devid cmd`) cannot reach the desktop from session 0. Dev servers need none.
- **Not chosen:**
  - A Windows service running the daemon as SYSTEM: it would run the user's PHP and commands with SYSTEM's rights (D-066's reason).
  - A Windows service running as the user: it needs the user's password, which many Windows 11 users do not have (a Microsoft account with a PIN or Windows Hello).
  - Keeping the logon task and stopping faster: the sign-out ends every console program before any stop can run.
  - Giving the service access to the daemon's pipe: it could then make any request as the user.
- **Built and checked on the VPS (2026-12-19, PR #220):**
  - **The task launches the daemon outside its job.** The first reboot still killed the databases: Task Scheduler ends everything in a task's job 0.1 s after `shutdown.exe`, before any service gets preshutdown, so the signal came too late. With AllowHardTerminate off the daemon heard it, but its databases had already died with the job. The task now runs `devid daemon launch`, which starts `devid daemon run` with `CREATE_BREAKAWAY_FROM_JOB` and returns; it does nothing while a daemon answers, so the five-minute trigger still brings a crashed one back. Task Scheduler then holds no daemon.
  - **Reboot:** the service's signal stopped PostgreSQL, MySQL and MongoDB in 1.78 s; each logged its normal shutdown, and PostgreSQL started without recovery. The service logs this to the Application log, since LocalService cannot write to the user's logs.
  - **Cost:** the service idles at 1.6 MB of private memory, the daemon at 2.3 MB. No console window at any point.
- **Amended on 2026-12-19: the boot task needs the user's own elevation** (the owner chose this from two ways, "Lanjut pilihan 1").
  - **What the VPS showed:** Task Scheduler registers an S4U task only from the user's own elevated token. A standard account was refused every S4U task, with or without the boot trigger, over SSH and in its own Remote Desktop session, even with "Log on as a batch job". The same account as an administrator was refused while its token was filtered (medium integrity), and allowed every variant once elevated. The built-in Administrator, whose token is never filtered, had hidden this in the first checks. With a filtered token the user can still read, run, end and turn off its boot task, but not turn it back on, replace it or delete it.
  - **An administrator:** setup registers a login task first, then its UAC step, which elevates the same account, replaces it with the boot task and starts it. `devid helper status` and the doctor list "background task at boot" for such an account, so setup asks for UAC until it is there. A setup after `devid daemon stop` starts the daemon by hand, since only the UAC step can turn the boot task back on. `devid uninstall` removes the task in its UAC step.
  - **A standard account:** UAC elevates another account, which may not register an S4U task for it, so its task starts the daemon at its login, in its session, as before D-068, with #219's windowless consoles. Its daemon stops at sign-out, and a sign-out or shutdown still ends its databases without a clean stop, as the first VPS checks found. The preshutdown service is installed but finds no daemon. "Log on as a batch job" is not granted.
  - **S4U's limits, for the boot task:** a logon without a password has no network credentials, so a project on a network share or a mapped drive letter is out of reach; secrets in Windows' Credential Manager, such as a Git credential helper's, are likely out of reach of commands the daemon runs. Local disks are not affected.
  - **Not chosen:** the shutdown service as the daemon's launcher, running as LocalSystem and starting the daemon with an S4U token of each user: every account would get the boot task, but a SYSTEM service that starts programs as users is the kind WampServer's privilege escalation came from, and it is much more work. Asking a standard account for its password to store with the task: D-068's reason against a service as the user.
  - **For comparison:** Laragon starts its servers itself, without Windows services, and can start at login; Laravel Herd for Windows runs them while its tray app runs. Both end with the session, which is what a standard account gets here.
- **Amended on 2026-12-24: setup starts the daemon itself when Task Scheduler does not.**
  - **Why:** Windows locked the VPS's account, after wrong passwords from the internet, in the middle of its self-update to 0.25.0. `schtasks /Run` took the request without an error, the task never ran, and setup gave up after 15 s with every site down (`phase-17.md`, "0.25.0 (2026-12-24)").
  - **What setup does:** it waits 15 s for the task's daemon, then starts `devid daemon run` itself as the signed-in user, outside its own job and with nothing of the terminal's (`platform::windows::start_alone`), and says why. So it does when schtasks refuses to register or run the task, and after the UAC step. It does not use `devid daemon launch`, which serves the sites in its own process when the job lets nothing leave it: setup would never end. There setup fails and names both reasons.
  - **The cause it names** comes from the account's lockout state and the task's last result, a flag and a number, since schtasks speaks the PC's language. The last result alone would not do: on Windows Server 2025 it still read 0 after a start that Windows refused to a locked account.
  - **Its rights:** an elevated setup starts it without the Administrators group's rights, at medium integrity, as the task's `LeastPrivilege` does. An account with a single token, such as the built-in Administrator, runs everything with that one, the task included.
  - **How it stops:** every daemon waits for the preshutdown signal, however it was started. In session 0, as after a setup over SSH, a shutdown therefore stops it as cleanly as the task's daemon, and a sign-out leaves it alone. Started from the desktop, it lives in that session and ends with it, as a standard account's daemon does, and its databases may end without a clean stop. CI has checked the signal; the rest is read from the code and the earlier checks, and nobody has tried a sign-out with such a daemon.
  - **What follows it:** the task takes over once this daemon has ended, at the next five-minute trigger or boot. `devid setup` hands over sooner.
  - **Not chosen:**
    - Ending this daemon by itself as soon as the task can run again: that would stop every site and database in the middle of work.
    - Starting it inside a job that lets nothing leave it, as VS Code's server falls back to: it would end with the terminal, and the databases with it. GitHub's Windows runner has such a job. A search of their sources found none in Windows Terminal or VS Code's terminal, and OpenSSH's lets programs leave.
- **Status:** accepted on 2026-12-19; built in PR #220 (on #219); reboot and sign-out checked on the VPS as the built-in Administrator; amended the same day for administrators with filtered tokens and standard accounts, and both checked on the VPS (`phase-17.md`); released in 0.25.0 on 2026-12-24. The amendment of 2026-12-24 is built in PR #242, which 0.25.1 carries, and checked on CI's Windows Server 2025 runner with the account locked (`phase-17.md`, "0.25.0 (2026-12-24)").

## D-069: the desktop app on Linux too (accepted 2026-12-20 as a direction, Phase 19)

- **Context:**
  - The app ships for macOS only (Phase 7, D-023). Phase 17 brings it to Windows (D-066, W5). On Linux, `devid setup --gui` refuses with a message (D-057).
  - D-057's plan put "the CLI and the TUI first, the app on Linux after them" (the owner: "dahulukan pondasi CLI dan TUI dulu baru ke desktop app linux"). D-059 then said the Linux app comes only on request, since the CLI and the TUI cover everything it does.
  - On 2026-12-20 the owner asked whether Windows had the app yet, then said every system should have one to make Devid easier to use ("jadi nanti setiap OS diusahakan punya desktop/GUI agar mempermudah penggunaan"), and, asked whether the Linux app should join the plan, "Masukkan ke rencana".
  - The app's Rust code already compiles and passes clippy and its tests on Ubuntu: CI's `gui` job builds it there with `libwebkit2gtk-4.1-dev`. What is macOS-only is a handful of `cfg(target_os = "macos")` parts and calls to `osascript` and `/usr/bin/open` (`phase-19.md`, "Where things stand").
- **Decision:**
  - **The app comes to Linux** on the systems Devid's CLI supports: Ubuntu 24.04 and 26.04 and the Arch-based distributions (Arch, CachyOS, EndeavourOS), x86_64. arm64 Linux stays out, as for the CLI.
  - **After Phase 17** (Windows, 0.25.0), as Phase 19, in a minor release of its own. Windows' W5 comes first and gives the app its non-macOS seams; Phase 19 fills them for Linux.
  - **The same app:** one Tauri code base and one interface (`crates/gui/ui`), on the distribution's own WebKitGTK; all logic stays in the daemon (D-012).
  - **Opt-in, as on macOS:** `devid setup --gui` installs it, `devid uninstall` removes it. The CLI and the TUI stay complete without it.
  - **A window, not a tray app (2026-12-20, the owner):** a tray icon is hard across Linux desktops and is not forced ("khusus icon tray di linux dan beda IDE memang sulit, jadi tidak perlu dipaksakan"). The app is a normal window opened from the application menu. Closing it ends the app's process; the daemon keeps serving the sites and running the databases, PHP and Mail under its systemd user unit (D-012), which the owner counts as a plus ("dapat ditutup/buka tanpa harus mematikan Devid server"). A tray icon, where the desktop shows one, is an optional extra that X1 weighs; nothing depends on it.
  - **Linux sides for:** notifications, the folder dialog, Open in Terminal, Show in the file manager, and the app's wording (no "Finder", "Dock" or "menu bar" on Linux; closing the window leaves Devid running). "Open Devid at login" only if X1 finds it worth having without a tray.
  - **A spike first** (X1) on the owner's Ubuntu, Arch KDE Plasma and CachyOS VMs on the old Intel Mac (never on the M1, D-013): what WebKitGTK the systems carry, where the tray icon shows (GNOME needs an AppIndicator extension), closing and reopening the window with the daemon running, the idle RAM of the app and its WebKit processes, and Wayland. The design in `phase-19.md`'s "Proposal" is Claude's until X1's results confirm or change it.
- **Costs:**
  - The app on Linux is one more platform layer to keep working across GNOME, KDE Plasma and Xfce, X11 and Wayland.
  - Notifications come from the app's process, so with the app closed none show; Mail still catches every message for the inbox.
  - WebKitGTK runs extra processes; the target machine's RAM matters (D-052). The app stays opt-in and off at login by default (D-031).
  - The glib Dependabot alert dismissed on 2026-11-22 as Linux-only through Tauri's GTK3 stops being theoretical once the app ships on Linux; X1 looks at it again.
- **Not chosen:**
  - Leaving Linux with the CLI and the TUI only (D-059's position): the owner wants every system to have the app.
  - A second, native GTK or Qt app: two interfaces to keep in step.
  - Shipping it before Windows: Phase 17 is under way and W5 shapes the same seams.
- **Not decided here:** the package (a plain binary with a `.desktop` file under `~/.local/share`, or an AppImage, or the distributions' packages), the folder dialog's mechanism, and whether setup installs WebKitGTK when it is missing. X1 answers them.
- **Plan:** `docs/roadmap/phase-19.md`, milestones X1 to X5.
- **Confirmed by X1 on 2026-12-24**, on the owner's Ubuntu 24.04 (GNOME on Wayland and X11, Xfce), Arch and CachyOS (KDE Plasma) VMs (`phase-19.md`, "X1 results"):
  - **The window:** on every desktop the app's processes end with it, and the site and PostgreSQL answered every request meanwhile. The menu opens it again with the daemon's present state; a second open brings it forward.
  - **No tray icon in the first release** (Claude's proposal from these results). It works on Ubuntu's GNOME and on Xfce. On Plasma it cannot raise a window that is behind others, stock Arch and CachyOS lack its library, without which the app ends at once, and it keeps 20 to 31 MB in memory. It can come later as an extra.
  - **No "Open Devid at login" either:** without the icon it would only open a window at every login, and the sites start with the daemon.
  - **The package** is the plain binary with a menu entry and an icon under the home folder.
  - **The folder dialog** is the desktop's own, through the XDG portal, with GTK's own where there is no portal.
  - **WebKitGTK:** Ubuntu's stock desktops have it, Arch's and CachyOS's with Plasma do not. Setup names the package and does not install it, since on Arch that means upgrading the whole system.
  - **Memory:** 180 to 274 MB with the window open (82 to 115 MB on macOS), nothing with it closed. The app stays opt-in.
  - **The glib alert** is fixed since Tauri 2.13 (devid#198).
- **How setup gets it (X3, 2026-12-24; Claude's choice by the macOS and Windows pattern):** from this devid's own release, checked against its `checksums.txt`, which also says whether the release has the app for Linux. Before X4 publishes it, `devid setup --gui` says that there is none and downloads nothing, so no release promises an app that is not there (`phase-19.md`, "X3").
- **Released (2026-12-26):** 0.26.0, release run 51869178440, is GitHub's Latest, and `devid-latest` carries it, with `Devid-linux-x86_64.tar.gz` for the first time in a full release. rc.1 passed on the owner's Ubuntu, Arch and CachyOS VMs before it, and self-update and uninstall after it. The guide went live the same day (`phase-19.md`, "X5 results").
- **Status:** accepted on 2026-12-20 as a direction, confirmed by X1 on 2026-12-24; X2 (the app's Linux side), X3 (install and uninstall) and X4 (the release build) merged by 2026-12-25; X5 done and released in 0.26.0 on 2026-12-26. The tray icon and "Open Devid at login" stay out, as possible extras.

## D-070: the repositories are mirrored to GitLab (accepted 2026-12-23)

- **Context:** the owner asked for every Devid repository to be mirrored to GitLab through GitHub Actions ("saya ingin semua repo yang berkaitan dengan devid bisa di mirror ke gitlab lewat gitub action"). They are `devid`, `devid-binaries` and `devid-site`, all public and a few MB in git.
- **Decision:**
  - **One workflow for all three,** `.github/workflows/gitlab-mirror.yml` in `devid`. It reads the public repositories without a credential. It runs after a push to `devid`'s `main` or a new tag, every six hours, and by hand.
  - **What is copied:** every branch and tag, and a deletion on GitHub too. After each push it compares both sides and fails on any difference.
  - **`main` is never rewritten on GitLab:** it is pushed without force, so a rewritten `main` on GitHub fails the run instead of replacing the copy.
  - **The credential** is an SSH deploy key that can write to those three GitLab projects and nothing else, in the secret `GITLAB_MIRROR_KEY`. The variable `GITLAB_NAMESPACE` names the GitLab user or group; without it the workflow does nothing, so a fork never runs it.
  - **GitHub stays the source.** Nothing is merged on GitLab, since the next run would undo it.
- **Costs:** `devid-site` and `devid-binaries` reach GitLab up to six hours late. The deploy key stops working if its owner's GitLab account loses access to the projects.
- **Not copied:** issues, pull requests and releases. `devid-binaries`' releases hold the files that `install.sh`, `install.ps1` and `devid` download (66 releases, 14.4 GB on 2026-12-23), so the mirror saves the source, and an install still needs GitHub.
- **Not chosen:**
  - GitLab's own pull mirroring: it needs GitLab Premium.
  - A workflow in each repository: each push would arrive at once, for three copies of the file and of the secret.
  - A personal access token: it opens the whole GitLab account. A project access token needs Premium on GitLab.com.
  - A mirroring action from the Marketplace: it would hold the key, for a few lines of git.

## D-071: MariaDB as a fourth database engine (accepted 2026-12-26, Phase 20)

- **Context:**
  - D-061 gave Devid MySQL, PostgreSQL and MongoDB, and left MariaDB out.
  - On 2026-12-26 a MariaDB developer asked the owner on social media whether Devid has MariaDB. The owner: "jadi ada baiknya disediakan".
  - MariaDB publishes Linux x86_64 and Windows x64 archives with SHA-256s, and none for macOS. Homebrew builds it for Apple silicon, not for Intel.
  - Oracle stopped building MySQL for Intel Macs (D-058), so Devid has no MySQL-compatible server there that still gets fixes.
- **Decision:**
  - **A fourth engine,** `mariadb`, next to MySQL and not instead of it: a server, a port, a data folder and accounts of its own, under D-061's rules (127.0.0.1 only, off until started, kept by `uninstall --purge`). Both can run at once.
  - **Series:** the LTS series 11.8 (the default) and 12.3. No rolling releases.
  - **Builds,** in D-058's release track: the official Linux and Windows archives mirrored and trimmed; macOS on Apple silicon and Intel built from the official source, as PostgreSQL is. Official macOS archives would replace that build if MariaDB ever publishes them.
  - **Terminal commands:** `mariadb` and `mariadb-dump`. `mysql` and `mysqldump` stay MySQL's.
  - **`.env` lines** say `DB_CONNECTION=mariadb`, and `devid new` offers MariaDB for Laravel, Symfony and WordPress without changing its defaults.
  - **One release for every system.** MariaDB comes to macOS, Linux and Windows together, planned as 0.27.0. Devid's own macOS build does not wait for MariaDB's plans.
  - **The app** shows it as a fourth tab on the Databases page. A second sidebar, as on the Logs page, is the alternative if the tabs prove too crowded.
  - **A spike first** (K1). If MariaDB cannot be built reliably for Apple silicon, the phase stops before any Devid code. If only Intel fails, MariaDB ships without it.
- **Costs:** a large C++ build for each series on both Mac runners, fixes for macOS that arrive only when we build them, and larger database releases. No RAM until it is started.
- **Not chosen:**
  - **MariaDB instead of MySQL:** the two differ, and existing sites, data and `.env` files use MySQL.
  - **Linux and Windows only:** macOS is Devid's first platform and the owner's own.
  - **Third-party macOS builds,** or Homebrew's bottles: D-058's reason and D-001.
- **Plan:** `docs/roadmap/phase-20.md`, milestones K1 to K5, with the owner's answers of 2026-12-26.
- **After K1 (2026-12-26): go, on every platform.** Both series build and run on Apple silicon and Intel, and the trimmed official archives run on Linux and Windows. K1 settled or changed these details:
  - **TLS on macOS:** wolfSSL for the server, whose license makes an exception for MariaDB, and a static GnuTLS for the client programs, as in MariaDB's own Linux archives. A static OpenSSL 3 also builds, but its Apache-2.0 license does not fit GPL-2.0-only.
  - **Setup:** Devid runs `mariadbd --bootstrap` with the archive's SQL files instead of `mariadb-install-db`, whose shell script fails on a path with a space and whose Windows program always makes a `test` database.
  - **A temporary folder of its own,** since a MariaDB that starts deletes the temporary tables of any other MariaDB that shares the folder.
  - **A certificate made at setup,** since MariaDB otherwise makes an RSA key at every start, which took 3 to 14 s on the owner's M1 instead of 0.1 s.
  - **Ready means a first sign-in,** not an open port: a SIGTERM before that can hang the server.
  - **The Linux programs are stripped:** 40 MB instead of 394.
- **K2's scripts (2026-12-27)** build or mirror both series for every platform, and all of them pass. They settled two details:
  - **`libcrypt.so.1` for Arch** is in the archive's `lib/`, and the daemon starts `mariadbd` with `LD_LIBRARY_PATH` there, as for MongoDB. The program is not patched.
  - **One list of files** (`mariadb_files.py`) decides what every platform's archive has.
- **Published on 2026-12-27** as db-2026.12.27-27 (devid-binaries#34). Since then a database release also:
  - **needs every archive, Windows included.** Before, a failed Windows build was left out;
  - **carries the sources** of what we compile under the GPL and the LGPL.
- **K3 (2026-12-27)** put MariaDB in the daemon, the CLI and the TUI, and changed two details of K1:
  - **Ready means the server's greeting,** the first bytes it sends on a connection, not a sign-in. On the owner's M1 a SIGTERM at the open port hung 40 of 40 starts of each series, and right after the greeting none of 40. A stop that comes earlier waits for the greeting.
  - **`mariadb-upgrade` is not run:** MariaDB itself says that a new version in the same series does not need it, and Devid never opens one series' data with another.
  - Its end-to-end tests pass on macOS, Ubuntu, Arch and Windows (devid#257).
- **K4 (2026-12-27)** put it in the app, `devid new` and `devid mcp`:
  - **The app keeps four tabs,** without the ports in windows up to 900 px wide. Measured again, they need 338 px of the smallest window's 512. The owner has yet to see them.
  - **WordPress has a choice of database now,** MySQL (the default) or MariaDB. D-063 gave it MySQL only.
  - **Symfony's `serverVersion`** is the series of the account's own server, with `-MariaDB` for MariaDB, since Doctrine takes it for MySQL otherwise.
- **Released (2026-12-27):** 0.27.0, release run 52130253699, is GitHub's Latest, and `devid-latest` carries it. rc.1 passed on the owner's M1, an Ubuntu VM and the Windows VPS before it, and self-update and uninstall after it. The guide went live the same day (`phase-20.md`, "rc.1 results" and "0.27.0 results").
- **Status:** accepted on 2026-12-26; confirmed by K1 the same day; K2 to K5 done and released in 0.27.0 on 2026-12-27.

## D-072: Node.js, Bun, pnpm and Yarn from Devid, and Ghost in `devid new` (accepted 2026-12-28, Phase 21)

- **Context:**
  - D-035 leaves Node to the user. D-060 put Node and Bun in a phase of their own after the databases, and D-071 (MariaDB) went before it.
  - Nine templates of `devid new`, Laravel's starter kits and every Vite project need a Node. Without one Devid can only say so.
  - Node 26 no longer brings Corepack, so pnpm and Yarn need a source of their own.
  - On 2026-12-28 the owner asked whether Node and Bun are enough, proposed creating Ghost projects ("bisa create project Ghost"), and then asked for this plan ("Ya, tulis rencana").
- **Decision:**
  - **Node.js 22, 24 and 26,** one build per series as for PHP, with 26 as the default and 22 on macOS older than 13.5. Bun and pnpm at their newest release. Yarn through Corepack, at the version each project names.
  - **Pins of ours, files of theirs.** A rolling `node-latest` release in `devid-binaries` holds a manifest with each file's URL at its maker and its SHA-256. A daily check runs every new version on every system before it is pinned. This amends D-016, by which Devid downloads only what `devid-binaries` itself publishes.
  - **Which Node:** the site's setting, else what the project asks for (`.nvmrc`, `.node-version`, `engines.node`), else the default. Only the series counts.
  - **The user's own Node stays.** The default is a Devid series or `own`. An update changes nothing, and where Devid finds another Node, the default stays `own` until the user changes it. `node`, `npm` and the others become Devid's commands only when Devid's Node is the default. Nothing of nvm, fnm or Volta is edited.
  - **Nothing is installed twice unasked.** Devid first looks for the user's own Node, Bun, pnpm and Yarn, uses a copy whose version fits, and asks before it downloads one that is missing or too old. The owner asked for this the same day ("agar tidak double install").
  - **`devid new`** offers to install a missing Node, and gets `--pm npm|pnpm|yarn|bun`.
  - **`devid new ghost`** runs the official `ghost-cli` for a local site: SQLite by default or MySQL 8.4 with a Devid account, mail to Devid's Mail, and Ghost in the foreground as a command that the site's first visit starts (D-054).
  - **A spike first** (N1). If the shims cannot live beside nvm without surprises, Devid's Node serves only its sites' commands.
- **Costs:** a daily job that publishes, a wider list of download sources, and 26 to 82 MB per download for whoever installs one. No RAM at idle. Ghost holds 116 to 392 MB while it runs, by system and Node (N1).
- **Found while planning:**
  - Ghost's install page still asks for Python 3, but Ghost 6.50.0 and later get SQLite as a built file, and Ghost-CLI 1.35.1 skips the check for them.
  - Bun's x64 program now runs on Nehalem and newer by itself, so D-060's note about baseline builds no longer matters.
- **Not chosen:**
  - **Mirroring the files,** as D-058 does for the databases: these makers publish checksums that a script can read, and mirroring Bun would pass on the duties of its LGPL-2 parts.
  - **Taking over `node` for everyone,** since Devid's folder comes first on `PATH`.
  - **Python, Ruby, Go and Rust:** they have version managers, and Devid's proxy already serves their dev servers. Deno waits until someone asks.
  - **Valkey in the same phase:** it is a server, so it follows as a phase of its own.
- **Plan:** `docs/roadmap/phase-21.md`, milestones N1 to N6, towards 0.28.0, with the owner's answers of 2026-12-28.
- **N1 (2026-12-28 and 2026-12-29):** the decision holds. The runtimes, the shims, Yarn through Corepack and Ghost work on macOS with both chips, Ubuntu, Arch and Windows (`phase-21.md`, "N1 results").
  - **Beside another Node,** `own` stays the default. With Devid's Node as the default and Devid's `PATH` line last, `nvm use`, `fnm use` and `volta install` have no effect. On Windows a Node of the computer's `PATH`, such as the one from Node.js's own installer, comes before Devid's. So the switch must first say what a terminal will find.
  - **On Windows** npm, npx, corepack, pnpm and yarn need a `.cmd` file beside the `.exe`.
  - **On Linux** Node 26 needs `libatomic.so.1`, which 22 and 24 do not. Devid has to check for it and name the package.
  - **Ghost** needs no Python or compiler, runs in the foreground as `node current/index.js` on every system, and needs its own `Host` header. On Node 26 it holds 192 to 326 MB right after use and 119 to 187 MB after a minute without a visit. Whether it stays in this phase is the owner's call.
- **N2 (2026-12-29):** the pins and their daily check are merged (devid-binaries#36), and `node-latest` is published (`phase-21.md`, "N2 results").
  - **All or nothing:** the manifest changes only when every program passed on every system. One that does not pass holds the others back until a pull request pins it at its last good version.
  - **Two things wait for a person:** a version that goes down, and a file that changed under the same URL.
  - **Node's checksums** count only when one of Node's releasers signed them.
- **N3 (2026-12-29):** the daemon and the CLI are built as decided (`phase-21.md`, "N3 results"). Added while building:
  - **Global packages' commands** are links in `~/.devid/bin` while Devid's Node is the default.
  - **A project made on another Node than the default** keeps that series as its site's setting.
  - **Removing the default** gives it back to the user's own copy, or else to Devid's newest remaining series.
  - **Corepack** never writes a `packageManager` into the user's `package.json`.
  - **The user's own folder for global packages** (npm's `prefix`) wins over Devid's.
- **N4 (2026-12-29):** `devid new --pm`, `node_versions` in `devid mcp`, the TUI's Node.js page and the app's are built, the app's after the boards the owner approved the same day; the owner's try of it is left (`phase-21.md`, "N4 results"). Decided while building:
  - **Devid's Yarn can be installed on its own,** as Corepack, and runs on the user's own Node.
  - **`--pm` chooses who installs the packages and runs the dev server.** The frameworks' create tools still run through npm.
  - **With pnpm, Devid approves the build scripts** of a new project's packages when pnpm stops for them, and says so. npm runs them without asking.
  - **Removing one of Devid's series** clears the setting of the sites set to it, unless the user has that series too.
  - **The app installs what a new project lacks** (Node.js, the package manager) as part of Create, after naming it with its size. The CLI and the TUI ask.
  - **Without a Node.js of Devid's,** a site whose `.nvmrc` asks for a version nvm does not have runs on nvm's default. Before, it got no Node.js at all.
  - **Add to PATH in the ⋯ menu** of each of Devid's versions and tools, while terminals miss Devid's commands (the owner, 2026-12-30). It is D-053's one line for all of Devid's commands, not one per tool. Devid does not put the user's own copies on PATH.
- **N5 (2026-12-30):** Ghost stays in this phase, by the owner's word to go on with N5 after N1's memory figures. `devid new ghost` and the `ghost` preset are built (`phase-21.md`, "N5 results"). Decided while building:
  - **A starting Ghost's visitors wait at the daemon,** by a file that the web server looks for (`run/booting-<site>`), instead of a rule that catches every 503: Ghost's maintenance mode answers 503 too.
  - **Devid gives Ghost its address and port at every start,** as environment variables, so its config needs no edit when the site's name or port changes.
  - **MySQL only at 8.4,** checked before anything is made. No MariaDB or PostgreSQL, and no `--pm`, since Ghost itself installs with pnpm.
  - **The database password** is written into Ghost's config after the install and is never on a command line.
- **N6 (2026-12-30), after 0.28.0-rc.1:**
  - **A starting Ghost's visitors wait up to 300 s** instead of 120 s, on the owner's word: its first start took 199 s on a Windows server with 2 processors.
  - **nginx's `map` and server name hashes have 256-byte buckets.** On Windows the default of 32 bytes refused every Vite-like site with a name of 6 characters or more, in every release since 0.25.0.
- **Released (2026-12-30):** 0.28.0, release run 52720570308, is GitHub's Latest, and `devid-latest` carries it. rc.1 passed on the owner's M1, an Ubuntu VM and the Windows VPS before it. The guide went live the same day (`phase-21.md`, "rc.1 results" and "0.28.0 results").
- **Status:** accepted on 2026-12-28 ("Setuju, lanjut"); N1 to N6 done and released in 0.28.0 on 2026-12-30.

## D-073: Valkey, and a viewer of what is in it (proposed and accepted 2026-12-30, Phase 22)

- **Context:**
  - Laravel can keep its cache, queue and sessions in Redis, and Devid's PHP has phpredis compiled in, but Devid has no such server. D-061, D-071 and D-072 each left it for later.
  - On 2026-12-28 the owner asked about Redis, and then for a GUI client that is easy for ordinary people to understand.
  - Valkey is the BSD-licensed fork of Redis 7.2. It publishes source and archives for Ubuntu, and nothing for macOS or Windows: "There is no official support for Windows builds."
- **Decision:**
  - **A fifth engine,** `valkey` (also `redis`), under D-061's rules: 127.0.0.1 only, 6379 or the next free port, off until started, its data kept by `uninstall --purge`. DBngin's and other servers are never touched.
  - **One series,** 9.1, supported until 2029, with security fixes until 2031.
  - **Built from the official source** in D-058's release track, without TLS: macOS on both chips, Linux, and Windows with MSYS2.
  - **At most 128 MB of data** by default. When it is full, what has an end date goes first, so waiting jobs are never removed.
  - **Saved to disk** within 5 minutes of a change and at every stop.
  - **No accounts and no password** from this computer, unlike the other engines.
  - **`devid db env valkey <site>`** gives each site a `REDIS_PREFIX` of its own. Without it, two Laravel projects with the same `APP_NAME` would run each other's jobs.
  - **`devid new laravel --valkey`,** off by default. `devid mcp` can start the server and give the `.env` lines, but does not read its contents.
  - **The viewer,** in the app only: browse and search by site and kind, values as readable tables, the time left, and deleting one at a time after a question that says what happens. No editing. A board that the owner approves comes first (D-026).
  - **A spike first** (C1). If the Windows build cannot save reliably or Defender blocks it, Valkey ships on macOS and Linux first.
- **Costs:** a few MB of RAM while it runs empty and up to the limit in use (to be measured in C1), at least 10 wake-ups a second while it is on, a database release for every Valkey fix, and a Windows build that Valkey itself does not test.
- **Not chosen:**
  - **Redis 8:** the AGPL is one of its licenses, but its minor series get fixes for months rather than years.
  - **For Windows:** others' builds (D-058), Microsoft's Garnet (another server, and it needs .NET 10), Memurai (closed source), the old native port (Redis 5, no fixes since 2022) and WSL (a VM).
  - **Start on demand,** for D-061's reason.
- **Plan:** `docs/roadmap/phase-22.md`, milestones C1 to C5, towards 0.29.0, with the owner's answers of 2026-12-30.
- **Owner's answer (2026-12-30):** "Setuju semua saran, teruskan ke sesi Phase 22", for all seven recommendations in the plan.
- **C1 (2026-12-30):** the decision holds on macOS, Linux and Windows, where five hours of a worker with a save every minute passed too (`phase-22.md`, "C1 results"). So Valkey ships on all three at once. Two additions:
  - **`hz 1`:** Devid's Valkey wakes once a second while idle, instead of 10 to 12 times. A stop then takes a second.
  - **`HORIZON_PREFIX`** joins the lines of `devid db env`, since Horizon does not use `REDIS_PREFIX`.
  - Measured on the owner's M1: 2.9 MB when empty, and 133 MB at the limit.
- **C2 (2026-12-31):** Valkey 9.1.5 is in the database release for macOS on both chips, Linux and Windows since db-2026.12.31-31 (`phase-22.md`, "C2 results").
- **C3 (2026-12-31):** the server runs in the daemon, the CLI, the TUI and `devid mcp` (`phase-22.md`, "C3 results"). What it adds to the decision:
  - **The memory limit** can be 32 to 8192 MB, and changes without a restart.
  - **Devid asks the running server** for its memory and its last save, only in `devid db`, the doctor and `devid mcp`, and never reads what it holds. To tell a full cache from a full queue it looks at the size of some names with an end date.
  - **The app** leaves Valkey out until its tab comes with the viewer.
- **C4 (2026-12-31):** the viewer is built to the board that the owner approved on that day, and `devid new laravel --valkey` works in the CLI, the TUI, `devid mcp` and the app (`phase-22.md`, "C4 results"). What it adds to the decision:
  - **A whole queue cannot be deleted,** only one job at a time, and not one that a worker has.
  - **While its tab is open,** the app asks Valkey every 10 seconds how full it is. The viewer asks nothing by itself once it is open.
- **Status:** accepted on 2026-12-30. C1, the spike, C2, the builds, C3, the server, and C4, the viewer, are done, in no release yet. The owner tries the viewer before the release.
