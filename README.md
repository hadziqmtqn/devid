# Devid

Devid is a local development environment for Laravel, PHP and Node.js on Macs with Apple silicon (M series) or Intel, on Windows 11 (x64), and on Linux (Ubuntu and Arch, x86_64). Every project folder you park or link gets its own `https://<name>.test` address with a trusted certificate. Devid ships PHP, the web servers and the databases prebuilt, and installs Node.js where you do not have your own, so it needs no Homebrew, no Docker and no virtual machine. You use it from the command line, from a terminal UI (TUI) or from the desktop app.

**Website and guide:** [devid.bekenweb.com](https://devid.bekenweb.com), with the user guide at [devid.bekenweb.com/docs](https://devid.bekenweb.com/docs).

> **Status:** v0.28, used daily on an M1 Mac (an Intel Mac before November 2026, D-052). Apple silicon builds (since v0.14) are tested by hand on the M1 and smoke-tested on GitHub's runners before each release (D-046). Linux builds (Ubuntu since v0.19, D-057; Arch since v0.20, D-059; the desktop app since v0.26, D-069) go through setup, a site over HTTPS and uninstall on Ubuntu and on Arch on GitHub's runners before each release, the app through install, self-update and uninstall on Ubuntu, and were tested by hand on Ubuntu 24.04 Desktop, Arch Linux with KDE Plasma and CachyOS. Windows builds (since v0.25, D-066) go through install, setup, a site over HTTPS, a database, self-update and uninstall on GitHub's Windows Server 2025 runners, and were tested by hand on Windows 11 (the CLI) and on Windows Server 2025 (the app too). This repository holds the source, under the [GNU AGPL v3](LICENSE) (D-043). Issues are [here](https://github.com/hadziqmtqn/devid/issues/new/choose) (D-045). The builds and the releases are in [`devid-binaries`](https://github.com/hadziqmtqn/devid-binaries); the website and the guide are in [`devid-site`](https://github.com/hadziqmtqn/devid-site).

```sh
devid park ~/Projects                  # every subfolder becomes <folder>.test
devid cmd add app dev -- npm run dev   # Devid starts and stops your dev server
devid sites
#  https://shop.test   Laravel   PHP 8.4
#  https://app.test    Vite      proxy :5173
```

## Contents

- [Why Devid](#why-devid)
- [What you get](#what-you-get)
- [Install](#install)
- [Requirements](#requirements)
- [Roadmap](#roadmap)
- [Developing Devid](#developing-devid)
- [License](#license)

## Why Devid

Homebrew moved Intel Macs to Tier 3: there are no more prebuilt packages, so Valet's PHP and nginx build from source. Devid ships them prebuilt, without a package manager. PHP, nginx, Caddy, Mailpit, MySQL, MariaDB, PostgreSQL and MongoDB come from Devid's releases and are sha256-checked. Everything runs as native processes: on a Mac at idle, Devid with nginx and two PHP versions uses about 30 MB.

## What you get

- **Sites:** park `~/Projects` or link one folder. Laravel, WordPress, Symfony, CodeIgniter, Vite, Next.js and other projects are detected per folder and served to match, over HTTPS from a local CA limited to `.test`. Every site also answers on one level of subdomains, such as `acme.shop.test`, with the same certificate: for Laravel's `Route::domain()`, tenancy packages and WordPress networks.
- **PHP:** 8.3, 8.4, 8.5 and 8.6 side by side, with a version pinned per site. Xdebug and pcov are included, off by default. 8.5 stays the default for new installs while 8.6's Xdebug is a preview.
- **Node.js:** Vite, Next.js, Nuxt and Node servers are proxied to your dev server, hot reload included. Node is yours, for example from nvm, or one that Devid installs when you ask: Node.js 22, 24 and 26, Bun, pnpm and Yarn, from their makers' own releases, checked against Devid's checksums (`devid node install`). A site gets the version it is set to or that its `.nvmrc`, `.node-version` or `package.json` asks for, and yours stays the default in a terminal until you change it.
- **Dev servers:** save a command per site once, such as `npm run dev` or a queue worker, then start and stop it from Devid. On demand, a site's first visit starts its dev server, and Devid stops it once the site has been idle, so it uses memory only while you work on it (`devid cmd on-demand`). A Laravel site's Vite, started from Devid, serves HTTPS with the site's certificate, so Safari loads its scripts and CSS too.
- **Extensions:** intl, gd, redis and PDO are built in. apcu, igbinary, imagick, ldap, memcached, mongodb, msgpack and swoole come prebuilt from Devid's catalog, with nothing to compile (no memcached or swoole on Windows). For PHP 8.6 the catalog has imagick, ldap and, except on Windows, mongodb so far; the others follow when their own releases support 8.6.
- **Web server:** nginx by default, or Caddy, or Apache on macOS. One runs at a time; switch with `devid server use`.
- **Share:** `devid share` gives a site a temporary public link through a Cloudflare quick tunnel (it uses your own `cloudflared`, from Homebrew, Cloudflare's Windows installer or `~/.local/bin`). `devid app port` serves a site on a local port for a tunnel of your own.
- **Mail:** `devid mail on` catches the mail your apps send, in an inbox on your computer that the desktop app shows. Laravel's SMTP mailer and PHP's `mail()` both work, and nothing reaches a real mailbox. Devid runs Mailpit for it.
- **Databases:** `devid db start mysql` runs MySQL, MariaDB, PostgreSQL or MongoDB on 127.0.0.1, at the usual port or the next free one, so MySQL and MariaDB run side by side, also next to DBngin or Homebrew. `devid db user add mysql shop` makes an account with its own database and a generated password, `devid db env mysql shop` prints its `.env` lines, and a new password is one more command. An account may also be let make databases, for an app with one per tenant (`--create-databases`). The TUI and the app's Databases page do the same, and the app opens each client in the terminal app you pick. Each database is off until you start it, and its data stays when you stop or uninstall Devid.
- **New projects:** `devid new laravel shop` makes a project with the framework's own tool and serves it at `https://shop.test` right away. The templates are blank PHP, Laravel with its starter kits, WordPress, Symfony, CodeIgniter, static HTML, and Node.js: React, Vue, Svelte or vanilla on Vite, Next.js, Nuxt, SvelteKit, Astro and an Express API, and Ghost, on SQLite or MySQL 8.4. Laravel and Symfony use SQLite, or MySQL, MariaDB or PostgreSQL through an account of their own, and WordPress gets its own MySQL or MariaDB account, as one site or a network on subdomains or in subfolders (`--multisite`). A Node.js project's dev server starts at its first visit; `--pm` picks npm, pnpm, Yarn or Bun. The TUI (`n` on Sites) and the app's New project sheet (⌘N, or Ctrl+N on Windows and Linux) do the same.
- **Terminal commands:** `php`, `composer`, `php8.3` to `php8.6`, `nginx -t`, `caddy` and `mailpit` run Devid's own copies from any terminal, editor or script, and so do `mysql`, `mariadb`, `psql`, `mongosh` and their dump tools once a database is installed, `wp` (WP-CLI) once `devid new` has made a WordPress site, and `node`, `npm`, `npx`, `bun`, `pnpm` and `yarn` once Devid's are installed and chosen. Add to PATH in the app's Settings (or `devid path on`) sets this up.
- **AI agents:** Devid has no AI built in. `devid mcp add claude` (or `codex`) lets your own coding agent see the site of the folder it works in, PHP, logs, the `.env` lines of Devid's databases and the mail your app sent, through Devid's MCP server. It only reads unless you add it with `--allow-changes`, which lets the agent serve a folder, turn Xdebug on, start dev servers and databases, and create projects. Nothing runs until the agent starts it, and `devid mcp agents` prints the JSON for Cursor, VS Code and Claude Desktop.
- **Interfaces:** the CLI, the TUI and the desktop app. Every action works the same in all three. On macOS and Windows the app also has an icon in the menu bar or the notification area. On Linux it is a window only, and closing it leaves your sites and databases running. `devid doctor` checks the whole setup and tells you how to fix what's wrong.

## Install

On macOS, with the desktop app:

```sh
curl -fsSL https://github.com/hadziqmtqn/devid-binaries/releases/download/devid-latest/install.sh | sh -s -- --gui
```

On macOS, the CLI and TUI only:

```sh
curl -fsSL https://github.com/hadziqmtqn/devid-binaries/releases/download/devid-latest/install.sh | sh
```

On Linux (x86_64), install curl and certutil first. With the desktop app, on Ubuntu 24.04 or 26.04:

```sh
sudo apt install curl libnss3-tools
curl -fsSL https://github.com/hadziqmtqn/devid-binaries/releases/download/devid-latest/install.sh | sh -s -- --gui
```

On Arch Linux and the distributions built on it, such as CachyOS (nftables too, which plain Arch may lack, and WebKitGTK, which the app needs; `-Syu` also upgrades the system):

```sh
sudo pacman -Syu --needed curl nss nftables webkit2gtk-4.1
curl -fsSL https://github.com/hadziqmtqn/devid-binaries/releases/download/devid-latest/install.sh | sh -s -- --gui
```

For the CLI and TUI only, leave out `-s -- --gui` and `webkit2gtk-4.1`.

On Windows 11 (x64), in PowerShell as yourself, not as administrator. With the desktop app:

```powershell
& ([scriptblock]::Create((irm https://github.com/hadziqmtqn/devid-binaries/releases/download/devid-latest/install.ps1))) --gui
```

The CLI and TUI only:

```powershell
irm https://github.com/hadziqmtqn/devid-binaries/releases/download/devid-latest/install.ps1 | iex
```

Devid is an open-source personal project, provided as is. The macOS builds are ad-hoc signed and not notarized; the command installs them without a Gatekeeper prompt. The Windows builds are not signed. Setup asks for an administrator once (your password, or Windows' User Account Control prompt) for `.test` DNS, Devid's CA and, on macOS and Linux, ports 80/443, and `devid uninstall` undoes it. The [guide](https://devid.bekenweb.com/docs) covers the install options, Linux and Windows, sites, subdomains, new projects, dev servers on demand, Laravel and Vite, PHP and extensions, web servers, Mail, databases, the desktop app, the TUI, terminal commands, HTTPS, AI agents, updates, troubleshooting and uninstall.

## Requirements

| | |
|---|---|
| macOS | Mac with Apple silicon (M series) or Intel, macOS 12 or newer. Tested by hand on an M1 with macOS 26 Tahoe and on Intel with macOS 14 Sonoma |
| Linux | x86_64 with systemd: Ubuntu 24.04 or 26.04 with `curl` and `libnss3-tools`, or Arch Linux and the distributions built on it with `curl`, `nss` and `nftables`. Where systemd-resolved is off, as on a plain Arch install, setup turns it on and needs NetworkManager. The desktop app needs WebKitGTK 4.1, which Ubuntu's desktop has and Arch's does not (`webkit2gtk-4.1`). No Apache yet. Tested by hand on Ubuntu 24.04 Desktop, Arch Linux (KDE Plasma) and CachyOS (KDE Plasma, fish) |
| Windows | Windows 11 on x64; also checked on Windows Server 2025. No Windows 10, no Arm and no Apache. Setup sends `.test` to Devid with a DNS rule, and the web server listens on ports 80 and 443 itself. Smart App Control must be off: it blocks programs without a signature, which Devid's Windows builds and the PHP project's are |
| Setup | An administrator, once: `.test` DNS, Devid's CA and, on macOS and Linux, ports 80/443 |
| Ports | 80 and 443 free (stop Valet first), and on Windows port 53 on 127.0.0.1. If another program holds 80 or 443 on Windows, such as IIS, setup uses 8088 or 8443 instead and says so |
| Databases | MySQL, and MongoDB 8.0 and 9.0, need macOS 14 or newer; MongoDB 7.0 runs on macOS 12. MariaDB is built for macOS 12 and tried on macOS 15 and newer. MongoDB needs a processor with AVX on x86_64 |
| Not included | Node.js: Devid uses yours, or installs one when you ask |

Everything lives in `~/.devid` (`%USERPROFILE%\.devid` on Windows), except the desktop app and what setup adds to the system. `devid uninstall` undoes setup.

## Roadmap

No dates yet. New macOS versions are added as GitHub's macOS runners make testing possible. The reasons behind each item are in [`docs/structure-of-app/DECISIONS.md`](docs/structure-of-app/DECISIONS.md). Each release and what it added: [devid.bekenweb.com/roadmap](https://devid.bekenweb.com/roadmap).

**Shipped**

- `*.test` sites: park, link, and a PHP version per site.
- PHP 8.3 to 8.6, and the extension catalog (D-009, D-062).
- nginx, Caddy and Apache, with automatic HTTPS.
- Node.js projects and dev servers.
- Sharing a site through a Cloudflare tunnel.
- The CLI, the TUI and the desktop app.
- Apple silicon: Devid, PHP, the extensions and the web servers built for arm64, smoke-tested on GitHub's Apple silicon runners before each release (D-046), and in daily use on an M1 (D-052).
- Mail: Devid runs Mailpit to catch the mail your apps send, with the inbox in the desktop app (D-049, D-051).
- Terminal commands: Devid's PHP versions, nginx, Caddy and Mailpit by name from any shell, with Add to PATH in the app (D-053).
- Dev servers on demand: a site's first visit starts its dev server, and Devid stops it when the site has been idle, on nginx, Caddy and Apache (D-054).
- Laravel and Vite: Vite started from Devid serves HTTPS with the site's certificate, so a Laravel page works in Safari too, hot reload included (D-056).
- Linux: Ubuntu 24.04 and 26.04 on x86_64, with the CLI and the TUI. `.test` goes through systemd-resolved and ports 80/443 through nftables, and Devid's CA is trusted by the system, Chrome and Firefox (D-057).
- Arch Linux: Arch and the distributions built on it, such as CachyOS, on x86_64. Setup turns systemd-resolved on where it is off and trusts Devid's CA through p11-kit, and fish gets its own PATH file, as bash and zsh do (D-059).
- Databases: MySQL, PostgreSQL and MongoDB, each off until started, with an account and its `.env` lines in one step, in the CLI, the TUI and the app (D-061).
- New projects: `devid new` makes PHP, Laravel, WordPress, Symfony, CodeIgniter, static and Node.js projects with each framework's own tool, served at once with their database and dev server, in the CLI, the TUI and the app. A weekly check makes every template with the real tools on macOS and Ubuntu (D-063).
- Subdomains: every site also answers on `<sub>.<name>.test` with a certificate for it, on nginx, Caddy and Apache; database accounts that may make databases, one per tenant; and WordPress Multisite networks from `devid new` (D-065).
- AI agents: `devid mcp`, an MCP server that Claude Code, Codex, Cursor, VS Code and Claude Desktop start themselves, read-only unless added with `--allow-changes`; `devid mcp add` and the app's AI Agents page add it in one step (D-067).
- Windows: Windows 11 on x64, with the CLI, the TUI and the desktop app. `.test` goes through a DNS rule to Devid, PHP runs through php-cgi, started on demand since Windows has no php-fpm, and a small service stops the databases cleanly at shutdown (D-066, D-068).
- The desktop app on Linux: Ubuntu and the Arch-based distributions, x86_64. A window from the application menu, with the desktop's own folder dialog, notifications, file manager and terminal; closing it stops no site and no database (D-069).
- MariaDB: 11.8 or 12.3 next to MySQL on every system, with accounts, `mariadb` and `mariadb-dump` in the terminal, and `devid new --db mariadb` for Laravel, Symfony and WordPress. Devid builds it for macOS itself, Intel included, since MariaDB publishes no macOS build (D-071).
- Node.js and Ghost: Node.js 22, 24 and 26, Bun, pnpm and Yarn from Devid beside the user's own from nvm, fnm, Volta or Homebrew, a version per site, a Node.js page in the TUI and the app, `devid new --pm`, and `devid new ghost` (D-072). A daily check runs each new version on macOS, Linux and Windows before Devid offers it.

**Next**

- macOS 15 up to the latest macOS, on Intel, tested as far as GitHub's macOS runners allow.
- A shorter install command, on Devid's own domain.

**Later**

- More of Linux: arm64, and Debian, Fedora and other distributions (D-057, D-059).
- Developer tools: a dump viewer.

**Out of scope:** Docker- or VM-based setups.

## Developing Devid

The source is a Rust workspace:

- `crates/daemon`: the daemon library;
- `crates/cli`: the `devid` binary and the TUI;
- `crates/gui`: the desktop app (Tauri v2). It is not a default member, so build it with `-p devid-gui`; `scripts/bundle-app.sh` makes `Devid.app` on macOS, and `scripts/bundle-app-linux.sh` packs the app on Linux.

```sh
cargo build
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

CI runs the same checks on every pull request, on Ubuntu and on Windows. Every Monday, a workflow also makes each `devid new` template with the real create tools on macOS and Ubuntu (`scripts/new-e2e.sh`). To publish a release, push a `v*` tag. The release workflow then publishes `devid` to `devid-binaries`. A change users can see also updates the guide, in a `devid-site` pull request that is merged when the release ships (D-034).

The plans and decisions are in [`docs/`](docs/README.md). Start with the project context, then read the architecture and the decisions.

To contribute, read [CONTRIBUTING.md](CONTRIBUTING.md): where issues go, running a development copy next to an installed Devid, and what a pull request needs. Report security problems privately, as [SECURITY.md](SECURITY.md) explains.

## License

Devid is free software under the [GNU Affero General Public License v3.0](LICENSE) (`AGPL-3.0-only`). It comes without any warranty. If you distribute Devid, changed or not, you must offer its source under the same license, and a changed version offered to users over a network must offer its source too.

The desktop app's New project page shows each framework's logo, from [Simple Icons](https://simpleicons.org) (CC0-1.0). The logos are trademarks of their owners, shown only to name each framework.
