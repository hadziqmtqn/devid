# Contributing to Devid

Thanks for helping. Devid is a personal project: one maintainer, who uses it daily on an Apple silicon Mac (an Intel Mac until November 2026). Bug reports, small fixes and docs fixes are the easiest to take. For anything bigger, open an issue first, so we can agree on the approach before you write the code.

## Where things go

| You have | Where |
|---|---|
| A bug, or an idea for Devid | [Issues](https://github.com/hadziqmtqn/devid/issues/new/choose) in this repository |
| A PHP extension you want in the catalog | A feature request here, with its name, its PECL or source link and the PHP versions you need |
| A security problem | Privately, as [SECURITY.md](SECURITY.md) explains; never in a public issue |
| A change to the PHP, web server, Mailpit or database builds, or to the extension catalog's build scripts | [`devid-binaries`](https://github.com/hadziqmtqn/devid-binaries) |
| A change to the website or the user guide | [`devid-site`](https://github.com/hadziqmtqn/devid-site) |

## What Devid is, and is not

These limits are decisions (see [`docs/structure-of-app/DECISIONS.md`](docs/structure-of-app/DECISIONS.md)), so a change that breaks one needs a discussion first:

- **No Homebrew and no VM at runtime.** Devid downloads its own builds.
- **PHP 8.3, 8.4, 8.5 and 8.6**, each started on demand: php-fpm in `pm = ondemand`, or on Windows, which has no php-fpm, php-cgi in a pool Devid runs (D-066).
- **One web server for every site:** nginx by default, Caddy or Apache instead.
- **Databases: MySQL, PostgreSQL and MongoDB,** from Devid's own builds (D-061). Each one is off until the user starts it, listens on 127.0.0.1 only, and leaves other servers alone, such as DBngin's or Homebrew's.
- **Idle cost matters.** Devid is built on an Apple M1 with 8 GB of RAM, and it also runs on 2-core Intel Macs. Background work, polling and memory at idle need a reason.
- **One platform at a time** (D-044): macOS on Intel and Apple silicon, then Linux (Ubuntu and Arch), then Windows 11. The desktop app on Linux is next (D-069). Code for one operating system stays in as few places as possible (D-019): `crates/daemon/src/platform/` for the system setup, the background service and each system's own words, `crates/daemon/src/sys/` for its calls, and `crates/gui/src/os/` for the app.

## The code

A Rust workspace:

- `crates/daemon`: the daemon library: config, sites, PHP and web server processes, certificates, updates, and the socket API;
- `crates/cli`: the `devid` binary: the CLI, the TUI, `devid setup` and the daemon process;
- `crates/gui`: the desktop app, Tauri v2. The UI is plain HTML, CSS and JavaScript in `crates/gui/ui`, with no build step. It is not a default member, so build it with `-p devid-gui`;
- `scripts/`: `bundle-app.sh` makes `Devid.app`, and the `*-e2e` scripts run Devid with real PHP and real servers on CI's runners;
- `spike/`: throwaway scripts from early experiments, kept for reference;
- `docs/`: plans, architecture and decisions. Start at [`docs/README.md`](docs/README.md).

## Setting up

You need Rust stable with `rustfmt` and `clippy` (`rustup component add rustfmt clippy`).

- **macOS:** the Xcode Command Line Tools (`xcode-select --install`). That is enough for everything, the desktop app included.
- **Linux:** the daemon, the CLI and the TUI build and run. The desktop app compiles and passes its tests with `libwebkit2gtk-4.1-dev`, as in CI, but does not ship for Linux yet.
- **Windows:** Windows 11 on x64, Rust's MSVC toolchain and the Visual Studio Build Tools with "Desktop development with C++". That is enough for everything. Check out with LF line endings (`git config core.autocrlf false`), as CI does.

```sh
cargo build                  # daemon and CLI
cargo build -p devid-gui     # the desktop app
```

## Running a development copy

A development copy can run next to an installed Devid without touching it. Point `DEVID_HOME` at a separate folder, and give it other ports.

```sh
export DEVID_HOME=~/.devid-dev   # keep it short: macOS limits socket paths to 104 bytes
mkdir -p "$DEVID_HOME"
cat > "$DEVID_HOME/config.toml" <<'TOML'
http_port = 28088
https_port = 28443
dns_port = 28535
update_check_minutes = 0
TOML

cargo run -- daemon run           # in one terminal
cargo run -- php install 8.5      # in another, with the same DEVID_HOME; 8.5 is the default
cargo run -- server install nginx
cargo run -- link --path ~/code/my-app
cargo run -p devid-gui            # the desktop app, on the same daemon
```

On Windows, in PowerShell, only the first part differs. Set both variables in each terminal: Devid also uses ports 9080 to 9086 there, and `DEVID_PORT_BASE` moves them.

```powershell
$env:DEVID_HOME = "$HOME\.devid-dev"
$env:DEVID_PORT_BASE = "29000"
New-Item -ItemType Directory -Force $env:DEVID_HOME | Out-Null
@'
http_port = 28088
https_port = 28443
dns_port = 28535
update_check_minutes = 0
'@ | Set-Content "$env:DEVID_HOME\config.toml"
```

The PHP and nginx builds come from Devid's releases, as for a normal install.

Without the system setup, `.test` names do not resolve and the certificate is not trusted. Reach a site with `curl -k --resolve my-app.test:28443:127.0.0.1 https://my-app.test:28443/` (`curl.exe` on Windows).

Do not run `devid setup`, `devid helper` or `devid uninstall` from a development build unless that is what you are working on. They ask for an administrator and change the system: the `.test` DNS rule, the redirect of ports 80 and 443 on macOS and Linux, and the trusted certificate authority. The same goes for `devid self-update`, which replaces the installed `devid`.

## Before you open a pull request

Run the same checks as CI:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

If you changed the desktop app, also run:

```sh
cargo clippy -p devid-gui --all-targets -- -D warnings
cargo test -p devid-gui
```

The tests use stand-ins for `php`, `php-fpm`, `nginx` and the databases (shell scripts, or on Windows one small program), so they need no PHP build and run on macOS, Linux and Windows. CI runs them on Ubuntu and on Windows. A new behaviour comes with a test, and so does a bug fix when a test can catch it.

## Pull requests

- Branch from `main`, and keep one change per pull request.
- Say what changes for someone using Devid, and why. Link the issue (`Fixes #123`).
- Say how you tested it, and on which system: macOS and which Mac, the Linux distribution, or the Windows version. Add screenshots when a screen changes.
- Update the docs in the same pull request:
  - `docs/` is the source of truth for plans and behaviour;
  - a new or reversed decision is appended to `DECISIONS.md`; entries are never deleted, only marked superseded;
  - a change users can see also needs the user guide in `devid-site`. Say so in the pull request, and the maintainer will make that change when the release ships.
- CI runs the checks above on every pull request. The automatic Claude review does not run on pull requests from forks, which get no secrets; the maintainer reviews those.
- The maintainer merges pull requests and cuts releases. Do not change the version in `Cargo.toml`.

## Style

- `rustfmt.toml` sets the format, and Clippy warnings fail CI.
- Code, comments, docs and commit messages are in English.
- A comment says why, not what. Keep new dependencies rare; each one needs a reason.
- Commit messages: a short summary line, then what changed and why.
- UI text is short and plain, in sentence case.

## License

Devid is under the [GNU AGPL v3](LICENSE) (`AGPL-3.0-only`). By opening a pull request, you agree that your contribution is licensed under the same terms, and that you have the right to submit it. There is no separate contributor agreement.

Be kind and constructive in issues and reviews.
