# Architecture

> Scope: planned components, runtime flow and file layout of Devid
> Verified against: 2026-11-22 (Vite over HTTPS for Laravel sites, Phase 11 V2)
> Status: partial (Phase 2 implemented; the TUI and the GUI are proposed)

## Components (Rust Cargo workspace)

Implemented in M1:
- `crates/daemon` (library `devid-daemon`): paths, `config.toml`, the JSON-lines protocol and the unix socket server (a named pipe on Windows, D-066).
- `crates/cli` (binary `devid`): `devid status`, `devid daemon run` and `devid daemon stop`.

Implemented in M2:
- `daemon::php`: install from a build folder into `~/.devid/php/<ver>/{bin,modules,etc}`. Devid writes `etc/php.ini` once (the owner's to edit) and rewrites `etc/php-fpm.conf` (Devid-owned).
- `daemon::supervisor`: one php-fpm master per wanted version, with restart on crash (gives up after 5 crashes in 60 s) and a stop sequence of SIGQUIT repeated every second, then SIGKILL after 10 s.
- `~/.devid/ca/cacert.pem` (system bundle for now; the Devid CA is added in M4).
- CLI: `devid php list`, `devid php install <ver> --from <dir>` and `devid php use <ver>`.

Implemented in M3:
- `daemon::sites` resolves sites from `config.toml`:
  - `parked` folders: every non-hidden subfolder with a valid DNS-label name;
  - `links`: name → folder; a link wins over a parked folder with the same name;
  - `isolated`: name → PHP version.
  The docroot is `<folder>/public` when it exists.
- `daemon::nginx` renders one `nginx.conf` for all sites:
  - listens on `127.0.0.1:<http_port>`, with a default server that answers 404;
  - includes the Laravel FastCGI buffer settings;
  - leaves out any path that cannot be quoted safely (quote, backslash, `$`, control characters) instead of injecting it.
  Every new config is checked with `nginx -t` before it replaces the old one. The error log is passed with `-e`.
- `daemon::supervisor` is generic (`Spec`) and runs php-fpm masters and nginx with the same restart and stop logic. Config changes reach a running nginx through SIGHUP.
- Every site-changing command goes through `State::mutate`: apply the new config, and save `config.toml` only if nginx accepted it; otherwise roll back.
- Running PHP masters = the default version plus every version a site uses, if installed.
- CLI: `devid sites`, `link`, `unlink`, `park`, `unpark`, `isolate <ver>`, `unisolate` and `server install nginx --from <file>`. `isolate` and `unisolate` default to the site that contains the current folder.
- `link_preview` (2026-11-14, for the app's Link a site dialog) answers what `link` would make of a folder without saving it: the name, type, mode, dev server port after D-042's spreading, the PHP version, and `taken`, the path of a site that already has that name.

Implemented in M4:
- `daemon::ca` (rcgen with the ring backend):
  - The Devid Local CA is an ECDSA P-256 key created on the first daemon start: `~/.devid/ca/devid-ca.key` (0600) and `devid-ca.crt`, valid for 10 years with `pathlen=0`. **Name constraints** limit it to `<tld>` (`.test`), so even a trusted, leaked CA key cannot impersonate a real domain. A TLD change replaces the CA. The CA is rebuilt from the stored key and a fixed DN, so no X.509 parser is needed.
  - Per-site leaves in `~/.devid/certs/<host>.{crt,key}` carry a SAN, the `serverAuth` EKU and an AKI, and are valid for 397 days counted from `not_before`. They are reissued 30 days before expiry; the expiry is recorded at issue time.
  - Creating a new CA removes the old leaves.
- `~/.devid/ca/cacert.pem` = the system bundle plus the Devid CA, rewritten only when it changes. It is set as `curl.cainfo`/`openssl.cafile` in php.ini (D-008).
- nginx: every site also listens on `127.0.0.1:<https_port>` (default 8443) with `ssl` and `http2`. The HTTPS default server uses `ssl_reject_handshake`, so unknown hosts get no certificate.
- The CA is **not** trusted system-wide until the M5 helper adds it to the keychain; browsers warn until then.

Implemented in M5:
- `daemon::dns`: a UDP responder on `127.0.0.1:<dns_port>` (default 53535).
  - `<anything>.<tld>` A → 127.0.0.1; other types → no data, so clients use IPv4; names outside the TLD → REFUSED.
  - Questions are bounds-checked, compression pointers in a question are rejected, and responses are never answered (no reflection).
- `daemon::helper` (macOS-only, D-013) is the only code that runs as root, via `sudo devid helper apply …`, with every value passed explicitly and validated:
  - the TLD is a DNS label;
  - the target ports are at least 1024 (not on Windows, which has no privileged ports and no redirect);
  - the CA path is a regular file ending in `ca/devid-ca.crt`.
- `devid helper install` (and `uninstall`, `status`, `--dry-run`) does the following, and uninstall reverses it:
  - `/etc/resolver/<tld>` → `nameserver 127.0.0.1` / `port <dns_port>`. A foreign file (Valet's) is backed up once to `<file>.devid-backup` and restored on uninstall.
  - The pf anchor `com.apple/devid` (`/etc/pf.anchors/dev.devid`) holds `rdr pass on lo0` 127.0.0.1:80 → `http_port` and :443 → `https_port`. pf is enabled with `pfctl -E`. The LaunchDaemon `dev.devid.pf` reloads the rules at boot.
  - Another app can switch pf off on loopback (`skip on lo0`), and the rules then stop matching. An anchor reload does not undo that, so `helper install` also runs `pfctl -O -f /etc/pf.conf`, but only when `lo0` is skipped (D-047).
  - The Devid CA is trusted for SSL only in the System keychain; it is name-constrained to `.<tld>`.
  - The DNS cache is flushed.
- **On Windows (D-066, Phase 17 W3d),** the step runs as an administrator after UAC's prompt (`sys::run_elevated`, `ShellExecuteEx` with `runas`), or at once where the user already is one, as on CI's runner:
  - **What it does:** an NRPT rule, commented `Devid`, sends `.<tld>` and every name under it to `127.0.0.1` (`Add-DnsClientNrptRule`, then `Clear-DnsClientCache`); the Devid CA goes into the machine's Root store (`certutil -addstore Root`), after any earlier one. Uninstall removes the rule and the CA by their marks. Nothing else needs an administrator: Windows has no privileged ports, so the web server listens on `127.0.0.1:80/443` and the DNS on `127.0.0.1:53` as the user. These are the defaults there (`config.rs`), and a rule names no port.
  - **Its output:** the elevated process has no console of the user's, so it reports each line through a pipe in the run folder that it gets on its command line (`--report`), with the plan. UAC starts it with the user's own environment, not the caller's, so `DEVID_HOME` would not reach it.
  - **Status** reads the rules from the registry (`DnsPolicyConfig` under `Dnscache\Parameters`) and the CA from the machine's Root store, which needs no administrator. `devid doctor` also reads a domain's Group Policy rules, which replace the local ones once there are any, and names whatever other program holds the web server's or the DNS's port (`ports::describe`; pid 4 is HTTP.sys, as IIS uses it).
  - **Port 80 or 443 taken:** setup moves the web server to 8088 or 8443 first (`platform::free_web_ports`), so HTTPS stays on 443 when only 80 is taken, and says how to set it back.
  - **The CRL:** each Windows leaf names `http://127.0.0.1:9081/devid-ca.crl`, which the daemon serves (`ca::serve_crl`): an empty CRL, signed at each request and good for 7 days. Schannel, and so curl.exe, refuses a leaf whose revocation it cannot check.
- Once the pf rules are in place, `devid sites` shows URLs without a port (`standard_ports` in status).
- `standard_ports_ok` in status (D-047) says whether port 80 really reaches the running web server. The check asks for an unknown host and expects "No Devid site for this host.", the catch-all reply of all three web servers. `doctor`, `devid status`, the TUI and the app show a failed check with its fix, and `setup` runs its sudo step for it.

Implemented in M6:
- **Signals.** The daemon blocks SIGTERM/SIGINT/SIGHUP before starting any thread. A `sigwait` thread turns them into the same clean stop as `devid daemon stop`. The supervisor clears the inherited mask in children (`pre_exec`), so nginx still gets SIGHUP for reloads.
- **No inherited fds.** Services and site commands mark every fd above stderr close-on-exec (`supervisor::keep_no_fds`, 2026-11-16). On macOS, std marks a new pipe or socket close-on-exec only after creating it, so a child forked by another thread in between could keep another spawn's exec-status pipe open for its whole life, and that spawn would never return.
- **`daemon::install`** (user level, no root):
  - copies the binary to `~/.devid/bin/devid`, with the shims as hard links to it: `php`, `composer`, `php8.3`, `php8.4`, `php8.5`, `php8.6`, `nginx`, `caddy`, `mailpit` (D-053, D-062);
  - adds a marked PATH line to `~/.zshenv` and `~/.zshrc` (or `~/.bash_profile`) for the login shell read from the user database (D-053). `~/.zshenv` reaches every zsh, including those that editors and scripts start; the line in `~/.zshrc`, read after macOS's `path_helper`, keeps Devid's `php` ahead of Homebrew's. `devid path on|off`, the daemon's `shell_path` and Settings › Terminal in the app add or remove it; `status` reports it as `terminal`;
  - installs the LaunchAgent `dev.devid.daemon` (`RunAtLoad`, restart only on a crash, log in `~/.devid/log/daemon.log`) through `launchctl bootstrap gui/<uid>`;
  - on Windows (D-066, Phase 17 W3b), the logon task `\Devid` in Task Scheduler instead (`platform::windows`):
    - `devid daemon run` at the user's logon, as the user (`InteractiveToken`, `LeastPrivilege`), with no password stored;
    - no time limit, no stop on battery, and priority 4, a normal one, where Task Scheduler's default 7 lowers CPU, I/O and memory priority;
    - registered from UTF-16 XML through `schtasks /Create /XML`; a stop asks the daemon over its pipe and waits for it to exit, and only then runs `schtasks /End`, which would end it at once;
    - Devid's default home only, since a task cannot set `DEVID_HOME`;
    - a daemon started without a console prints to `~/.devid/log/daemon.log` itself (`sys::print_to_log_without_console`);
    - since D-068 the task is `\Devid-<SID>`: for an administrator it starts at boot, in session 0, and runs `devid daemon launch`, which starts the daemon outside the task's job;
    - when Task Scheduler does not run the task, as for a locked account, setup starts the daemon itself and says why (`platform::windows::settle`, `start_alone`);
  - downloads `composer.phar` with its published sha256.
- **Shims** (argv[0] dispatch in the CLI): `php` runs the version of the site that contains the current folder (isolated or default), with Devid's `PHPRC`/`PHP_INI_SCAN_DIR`. `composer` runs `composer.phar` with that PHP. `php8.3`/`php8.4`/`php8.5` run that version anywhere, with `argv[0]` kept so `PHP_BINARY` comes back through the same shim. `nginx` runs Devid's nginx on Devid's prefix and config, and only for `-t`, `-T`, `-s`, `-v`, `-V` or `-h`: starting it is the daemon's job. `caddy` runs Devid's Caddy with the daemon's XDG folders. `mailpit` runs Devid's Mailpit, and `mailpit sendmail` delivers to Devid's SMTP port unless given `-S`. All read `config.toml` directly and work without the daemon (D-053). On Unix a shim becomes its program (`exec`). On Windows it runs beside the program, leaves Ctrl+C to it, returns its exit code, and ends it when the shim itself is ended (`sys::win32::run_in_place`).
- **`devid setup [--dry-run]`** runs the user steps, then `devid helper install` (sudo) only if the system pieces are missing. **`devid doctor`** is a read-only check with a fix per problem, including another `php` (Homebrew's on macOS) shadowing the shim and Valet still running. **`devid uninstall [--dry-run] [--purge]`** reverses setup and keeps `~/.devid` data unless `--purge`.
  - **The desktop app (`devid setup --gui`)** comes from this devid's own release, checked against its `checksums.txt`, and is swapped in whole: `~/Applications/Devid.app`; on Windows `%LOCALAPPDATA%\Programs\Devid` with a Start menu shortcut (D-066); on Linux `~/.devid/app` with a menu entry and icons under `~/.local/share` (`platform::linux::app`, D-069, Phase 19 X3). Once it is there, every `devid setup` updates it, and so does `devid self-update`, which runs the new devid's `setup`. A release whose `checksums.txt` does not name it for this system has none: setup says so and downloads nothing.
  - **On Linux** the CLI is a static binary and cannot load WebKitGTK to test for it, so it looks for the library's file and names the package for apt or pacman when it is missing. `~/.devid/app-folders.txt` lists the folders that setup made for the menu entry and the icons, so that uninstall removes only those.

Implemented in M7:
- **`daemon::webserver`** puts the three adapters behind one interface (install, render + validate, spec, reload). Only `config.server` is wanted by the supervisor, so `devid server use <name>` stops the old server and starts the new one (D-005). The switch goes through `State::mutate`: if the new server rejects its config, the old one keeps serving.
- **nginx** (default, D-015): as in M3/M4.
- **Caddy** (`devid server install caddy --from <binary>`):
  - the Caddyfile turns off the admin API and auto-HTTPS and uses Devid's certificates;
  - each site gets an HTTPS block and an HTTP block, because Caddy rejects `tls` in a block that also listens on HTTP;
  - unknown hosts get 404 on HTTP and no handshake on HTTPS;
  - it is validated with `caddy validate`, restarted on change (no signal reload while the admin API is off), and stopped with SIGTERM;
  - paths containing `{`/`}` (placeholders) are rejected.
- **Apache** (`devid server install apache`, by default a symlink to `/usr/sbin/httpd`):
  - its own `httpd.conf` (never `/etc/apache2`) with the module list from the spike, `127.0.0.1` listeners, and a 404 default vhost for HTTP;
  - it is validated with `httpd -t`, reloaded gracefully with SIGUSR1, and stopped with SIGTERM.
  - **One serving process** (`StartServers 1`, `ThreadsPerChild` = `MaxRequestWorkers` = 25), with `ServerLimit 16`. The extra slots are only for the old processes of a graceful reload, which finish their open connections while the new one takes new requests. Before Phase 10 O4 it was `ServerLimit 1`. The new process then waited for the old one, so an open WebSocket held every request after a config change (89 s in the O4 check, otherwise as long as the tab stayed open).
  - **Proxy sites:** `ProxyPass … upgrade=websocket retry=0 timeout=3600`. The timeout matches nginx's `proxy_read_timeout 1h`; before O4, Apache's `Timeout` (60 s) cut slow responses and idle WebSockets.
  - `shortcut:` the first HTTPS vhost also answers unknown hosts.
- **`Spec.stop_signal`:** the supervisor stops each service with its own graceful signal: SIGQUIT for php-fpm and nginx, SIGTERM for Caddy, Apache and Mailpit.
- **`Spec.stop_command`** (Windows, D-066), in place of the signal, which Windows does not have:
  - nginx: `nginx -s quit` with the service's own `-e`, `-p` and `-c`;
  - the databases: `db::Admin::shutdown`, which runs `mysqladmin shutdown` (MariaDB: `mariadb-admin shutdown`) as Devid's account, `pg_ctl stop -m fast -W`, MongoDB's `shutdown` command through mongosh as Devid's administrator, or Valkey's `SHUTDOWN` over its port, once that port is held by Devid's own `valkey-server` (`ports::held_by`, D-073). Before Devid's account exists, MySQL's `root` and MongoDB's localhost exception serve;
  - Caddy and Mailpit have none and end at once: `caddy stop` needs the admin API, which is off.
  - The command runs on its own thread, again every 5 s, until the service exits or its stop timeout ends it. The tools start without a console (`sys::no_console`), so they open no window when the daemon has none.
- **`Spec.write_pid`:** for a service that writes no pid file of its own (Mailpit), the supervisor writes the child's pid to `pid_file`, so the next daemon can stop an orphan. Caddy writes none either and does not use it yet.
- **Readiness of a database (D-061):** a database counts as starting, and `devid db start` waits, until it shows that it takes connections:
  - `Spec.ready_port`: its port on 127.0.0.1 answers;
  - `Spec.ready_file`: its own socket exists, so another program on the port never passes for it. The supervisor removes the socket before each start, so one left by a crash does not count. Windows' servers have none: they listen on TCP only, and Devid's clients reach them there (`db::socket_fits`, D-066);
  - `Spec.ready_in_pid_file`, for PostgreSQL only: its `postmaster.pid` names the child and says `ready` on its eighth line, which is what `pg_ctl -w` waits for. PostgreSQL listens on its port and socket while it still starts up, and until then it answers "the database system is starting up" (2026-11-30, after a CI run's `psql` came 60 ms too early). The supervisor checks the port only once the pid file says ready: each connection costs PostgreSQL a backend, on Windows a process of its own (2026-12-18).
  - `Spec.ready_greeting`, for MariaDB only (D-071): `ready_port` also sends the first bytes of its greeting (`ports::greets`). MariaDB opens its port before it serves connections, and a SIGTERM in between can leave it running until the SIGKILL 60 s later. So a stop, and the next daemon's stop of an orphan, wait for the greeting before they ask.
  - `Spec.ready_pong`, for Valkey only (D-073): `ready_port` answers `PING` with `PONG` (`valkey::answers`). Valkey listens before it has read its saved data, and exits with 1 if it cannot read it; until then it answers `LOADING`. It takes a stop signal at any time.
- **Valkey (D-073)** is in `valkey.rs`: a small client for its protocol, its settings, its health and the `.env` lines. `db.rs` runs it like the other engines. `valkey_view.rs` answers the app's viewer (`valkey_browse`, `valkey_read`, `valkey_delete`): it names the kind and the site, and looks in steps. `readable.rs` turns JSON and PHP's own format into rows without running PHP.
  - **Its memory limit** is in `~/.devid/run/valkey.conf`, read through `--include` at each start, so that a new limit does not change the service's arguments, which would restart it. A running server gets it with `CONFIG SET`.
  - **`Spec.cut_off_saves`:** the supervisor deletes `temp-*.rdb` from the data folder before each start.
  - **Its memory in use and its warnings** come with `DbList`, never with `Status`, which the app and the TUI ask for every few seconds.
- **Readiness of the web server (2026-12-17):** nginx, Caddy or Apache counts as starting until its HTTP port answers (`Spec.ready_port` = `http_port`). At a Windows login nginx's process ran 15 to 25 s before it opened its ports (Phase 17), and `status`, the doctor and the app called it running meanwhile.
  - `Spec.ready_redirect`: when the helper's redirect is installed (pf, or nftables on Linux), an answer on port 80 counts too. On macOS new direct connections to pf's redirect target (8088) can hang while port 80 answers; with pf off on loopback (D-047), 8088 answers instead. Windows listens on 80 itself and has none.
  - A web server that has a process but is not ready yet is still reloaded on a config change, and its local ports still count as its own (`Supervisor::spawned`): it may have read its config and bound them already.
  - The port is checked every 100 ms only while the server starts; nothing polls once it is ready.
- **Version probes** for `server install` time out after 5 s, so a wrong binary cannot hang the daemon.

Implemented in Phase 5 R3:
- **`daemon::releases`** reads `manifest.json` from `https://github.com/hadziqmtqn/devid-binaries/releases/download/runtime-latest/` (D-016; `releases/latest/download/` before D-038). It refuses any artifact URL outside that repository's release downloads, downloads with `curl --proto =https`, verifies SHA-256 (with `ring`, already in the tree) before unpacking, and removes the archive and the unpacked folder after installing. `DEVID_MANIFEST_URL` overrides the location for tests (`file://`).
- `devid php install <ver>` and `devid server install <nginx|caddy>` download from the manifest when `--from` is omitted. `--from` still installs a local build.
- `devid update [--check]` compares the installed PHP versions (`PHP_VERSION`), nginx, Caddy and Mailpit with the manifest and installs the newer ones through the same path, restarting the affected service.
- **Update progress (2026-11-14):**
  - `update` first plans every change, then installs them one at a time. The order is each PHP version, then its changed catalog extensions, then nginx and Caddy. Each change in the reply carries its download `size` from the manifest.
  - While it installs, `update_progress` answers:
    - the items;
    - the one being installed and its phase (`downloading`, `checking` once the archive is complete, `installing`, `restarting`);
    - the bytes of its archive on disk, out of the manifest size;
    - a percentage counted like an extension install's: downloads 0–90 % by bytes, finished items share the rest.
  - The job stays as `done`, or as `failed` with the error, until the next update starts.
  - `devid self-update` writes its step to `run/self-update.json`: `devid` (the binary downloads), `install` (its setup runs and the daemon restarts) or `app` (that setup downloads Devid.app).
  - While that file exists, downloads from a devid release keep their response headers in `run/self-update.headers`. The Content-Length of the last response is the download's size. Both files go when self-update returns.
  - The app reads them through `self_update_progress`.

`helper` is created in M5. The table below is the target layout.

| Crate | Runs as | Responsibility |
|---|---|---|
| `daemon` | User | Supervises one php-fpm pool per PHP version, the active web server, the `.test` DNS resolver and the local CA. Exposes a unix socket API (a named pipe on Windows). |
| `cli` | User | A thin client of the daemon over the unix socket (the named pipe on Windows). Subcommands such as `link`, `park`, `use` and `secure`. |
| `helper` | Root, one time | Writes `/etc/resolver/test`, trusts the CA, installs a LaunchDaemon that binds ports 80/443. |
| `cli` (TUI mode) | User | Running `devid` with no arguments opens a ratatui TUI with pages for Sites, PHP, Server, Logs and Settings, mapped from the prototype. Every action is also a plain subcommand. |

- **Paths the clients send** are absolute, with `.`, `..` and links resolved (`paths::canonical`). On Windows that drops the `\\?\` that `fs::canonicalize` puts before a drive path, which cmd.exe refuses as a working folder.
- **Paths in web server configs** are quoted by `nginx::quotable`, which leaves out a path it cannot quote safely. On Windows it writes the backslashes as `/`, which nginx and Caddy read there too; in nginx's quotes, `\r` in `C:\Users\runner` would be a carriage return.
- **Site addresses** drop their port when ports 80 and 443 reach the web server (`platform::redirect_installed`): through pf on macOS and the ports unit on Linux. On Windows there is no redirect, so that holds only when the web server listens on 80 and 443 itself.
- **Integration tests' stand-ins** (`crates/cli/tests/common`): shell scripts on Unix, which the daemon stops and reloads with signals; on Windows, copies of one program (`stand_in.rs`, built by rustc at test time) that take each server's own stop command (Phase 17 W3b).

## Request flow

```text
browser → foo.test
  → /etc/resolver/test → Devid DNS resolver → 127.0.0.1
  → :443 (LaunchDaemon from helper) → active web server (Caddy | nginx | Apache)
  → php-fpm socket for the site's PHP version (pm = ondemand)
     (Windows: 127.0.0.1:<port> of Devid's PHP pool, which starts php-cgi on demand)
```

There is exactly one active web server globally.

## PHP runtime (accepted, D-008)

- **Binaries:** static php-fpm and php CLI from static-php-cli, built by us for x86_64 and arm64, each on its own runner (D-046).
- **Install:** downloaded per version on demand from GitHub Releases into `~/.devid/php/<version>/` (all state lives under `~/.devid`, see `docs/roadmap/phase-2.md`). The download is checked against a `manifest.json` (version, sha256).
- **Configuration:** php-fpm and the CLI shims always start with `PHPRC` and `PHP_INI_SCAN_DIR` pointing at that version's folder. Compiled-in ini paths are never used.
- **TLS:** the base ini sets `openssl.cafile` and `curl.cainfo` to a Devid `cacert.pem` (Mozilla bundle plus the Devid CA). The file is regenerated whenever the CA changes.
- **Xdebug and pcov:** shipped as separate `.so` files per version. They are off by default. Enabling one drops an ini into the scan dir and restarts that version's php-fpm.
- **OPcache:** on. JIT is off (`opcache.jit = disable` with `opcache.jit_buffer_size = 0`; a bare `off` parses as an empty boolean), so no JIT entitlement is needed under the hardened runtime.
- **Shims:** `php` and `composer` live in `~/.devid/bin`. A shim resolves the version from the current directory: an isolated site's version if the directory belongs to one, otherwise the global default. `php8.3`, `php8.4` and `php8.5` beside them always run that version (D-053). On Windows (D-066) they are hard links named `php.exe` and the rest. An install moves a running one aside (`<name>.old`) before it puts the new one in place, since Windows can rename a running program but not replace it. Devid's bin goes first in the user's `Path` in the registry (`HKCU\Environment`, `REG_EXPAND_SZ`, then `WM_SETTINGCHANGE`), which Devid lists where it lists startup files elsewhere (`install::REGISTRY_PATH`).
- **Windows (D-066, Phase 17 W3c):** no php-fpm there, so Devid runs php-cgi itself.
  - **The build:** the PHP project's own NTS x64 build, as it is, in `php\<version>\`: `php.exe` and `php-cgi.exe` beside `php8.dll`, the libraries they load and `ext\`. Devid's `modules\php_xdebug.dll` and `php_pcov.dll` sit beside them (`php::cli_bin`, `server_bin`, `module`).
  - **Extensions:** most of Devid's are DLLs there. `etc\conf.d\devid-windows.ini`, which Devid owns, sets `extension_dir` and turns on each of Devid's extensions that the build has as a DLL, so php.ini stays the owner's. Ini paths on Windows are quoted with forward slashes.
  - **The pool** (`daemon::phpcgi`): for each wanted version the supervisor runs `devid daemon php-pool <version>`, Devid's own binary, as it runs php-fpm elsewhere.
    - It holds `127.0.0.1:<port>`: 9083 for PHP 8.3, up to 9086 for 8.6 (`php::port`). Tests give each daemon a base of its own in `DEVID_PORT_BASE` (`ports::own_port`), since ports, unlike sockets, are the whole computer's.
    - It runs no php-cgi until a connection waits. Then it starts php-cgi with the listening socket as its standard input and no standard output or error, the way php-cgi's own parent starts its children, and php-cgi accepts on it (W1's way (a)).
    - While more connections are established on the port than php-cgi run, it starts another, up to 4. Once the port has had none for 10 s, it ends them all, as `pm = ondemand` with `pm.max_children = 4` and `pm.process_idle_timeout = 10s`.
    - "Established" comes from the TCP table: the pool never accepts, so each connection is a php-cgi's or waits for one.
    - php-cgi gets no `PHP_FCGI_CHILDREN` and no request limit. One that exits within 2 s of its start is logged with its exit code, and the next start waits 1 s.
    - The pool sits in a kill-on-close job of its own, so its php-cgi end with it. It writes `run\php<tag>.sock` once it listens, as the sign the supervisor waits for, and logs to `log\php<tag>-cgi.log`.
  - **The web server** reaches it on `127.0.0.1:<port>` (`php::fastcgi`), since nginx for Windows has no Unix sockets. nginx reloads with `nginx -s reload` there (`webserver::Reload::Command`), and the config checks start with no console.
  - **TLS:** `cacert.pem` is the Root store's certificates plus the Devid CA (`ca::write_cacert`). Windows fetches some public roots only when a check first needs them, so a root it has never fetched is not in the bundle.
  - **Catalog extensions** (D-021): an archive holds `php_<name>.dll` and any DLLs it needs, which ext.json's `dlls` lists. Windows looks for a DLL's own DLLs beside the program and on PATH, not beside the DLL, so `php::env` puts those extensions' folders before PATH for php.exe, php-cgi and every tool Devid runs on PHP (`phpext::dll_dirs`). The PHP API that an archive must match comes from phpinfo's "PHP API" line there, since Windows' extension folder carries no number.
  - **`devid new`:** npm and npx run as `npm.cmd` and `npx.cmd`, and a Node template's dev command reads `%PORT%`, as cmd.exe expands it.

## Client rule (D-012)

All behaviour lives in `daemon` and is reached through its socket API. `cli` and the TUI only render state and send commands. A future GUI must be just another client of the same API. The desktop app planned for Phase 7 (D-023, Tauri v2) is such a client: its Rust side sends the same `Request`s over the socket, and its web view only calls a fixed set of Tauri commands.

## Trust boundaries

- Only `helper` runs as root, and only during setup. `daemon` and `cli` run as the user.
- Downloaded PHP binaries are trusted only after the sha256 check against the manifest. All binaries are codesigned in CI.

## Unknowns

- Whether future macOS releases keep `/usr/sbin/httpd` (used for the Apache adapter; see PROJECT_CONTEXT spike results).
- The daemon socket protocol and the on-disk config format are not designed yet.
- **On the owner's Mac (2026-11-09), new direct connections to `127.0.0.1:8088` and `127.0.0.1:8443` hang in `SYN_RCVD`.** These are the targets of pf's 80/443 redirect. `:80`, `:443` and a local port on the same nginx answer.
  - Ruled out: pf state (the table is empty) and nginx (a restart does not help).
  - Candidates: the application firewall (on, with Devid's nginx not listed) and a leftover Cloudflare WARP daemon.
  - Share avoids the path since 0.12.1. Tests and checks on that Mac should use `:80`/`:443` or a local port.
  - 2026-11-15:
    - Direct connections connected after a fresh boot, and while `lo0` was skipped.
    - They hung again right after `pfctl -O -f /etc/pf.conf` and a reload of Devid's anchor.
    - This points at pf's handling of `lo0` rather than the firewall.

## TUI (Phase 4)

`crates/cli/src/tui/` (D-012 client rule, D-017 colors):
- `app.rs` holds the state and the key handling as a pure function (tested without a terminal or a daemon).
- `ui.rs` renders. Pages: Sites, PHP, Node.js (Phase 21, D-072), Server, Mail (Phase 9, D-049), Databases (Phase 14, D-061), Logs, Settings. It uses the 16-color palette semantically, gives every state a symbol and text, and honours `NO_COLOR` (selection uses REVERSED, so it still shows).
- `mod.rs` runs the loop. `ratatui::init()` sets up the alternate screen and a panic hook that restores the terminal. The loop polls `status` + `sites` every 2 s (or on `r`), checks keys every 250 ms, and stops polling when the TUI closes.
- `devid` with no command opens the TUI only when stdout is a terminal; scripts and pipes get the help text. `devid tui` opens it explicitly.
- **Actions (T2).** Keys produce an `Effect` instead of doing anything themselves: a daemon request, open a URL (`open`), open a folder in Terminal (`open -a Terminal`), or copy (`pbcopy`). Overlays (`Mode`) handle a site's action menu, path input (`~` expanded), a pick list (PHP version, parked folder) and a y/n confirmation for destructive actions. The result appears as ✓/✗ in the footer, and state refreshes right away. The daemon's `sites` reply includes the `parked` folders for unpark.
- **Phase 8 (A5).** The Sites table shows each site's type and how it is served (PHP version, `proxy :<port>` or `static`), its local port and its running commands. A site's menu adds App type…, Serve as…, Local port… (a port, `off`, or empty for the first free one), Commands… (start or stop one), Start/Stop all commands, Remove a command… and Add a command… (the site's suggestions, or a name and a command typed in). Each command's log is on the Logs page.
- **Phase 10 (O5, D-054).** The Sites table adds `· sleeping`, or `· ● on demand` when the on-demand command is the only one running. A proxy site's menu with commands adds `z` On demand… (the command or Off, then the idle time: 5, 10, 15, 30 or 60 min, or never), and Commands… marks the command "sleeping, on demand".
- **Phase 21 (N4, D-072).** The Node.js page shows `node_list`, which starts the user's shell to see what they have (0.2 to 0.6 s). So it is asked when the page opens, on `r` and after a change, not every 2 s. `Effect::Node` installs, chooses or removes a runtime through `nodes::change`, which returns a question first where the CLI would ask one. A New project that stops for want of a Node.js or a package manager uses the same way to offer Devid's, then goes on.

Implemented in T3:
- **Extensions (D-008):** `php_ext` writes `php/<ver>/etc/conf.d/devid-xdebug.ini` (`zend_extension`, `xdebug.mode=debug,develop`, `start_with_request=trigger`, port 9003) or `devid-pcov.ini` (`extension`, `pcov.enabled=1`), or removes it, then restarts that version's php-fpm. The CLI shim reads the same scan dir, so `php` on the command line follows the toggle. The `php` list in `status` reports each version's `extensions` and `ini` path.
- **`restart`** restarts one supervised service (`php-8.4`, `nginx`, …).
- CLI: `devid php ext <ver> <xdebug|pcov> <on|off>`, `devid restart <service>`.
- TUI PHP page: every supported version (D-009), with install for missing ones, make default, Xdebug/pcov toggles, edit `php.ini` (the TUI steps aside for `$VISUAL`/`$EDITOR`, then restarts php-fpm), restart, `u` check for updates and `U` update (confirmed). Slow actions show "⏳ working…" first.

Implemented in T4:
- **Stop/start:** the daemon keeps a `paused` set, and `apply` leaves those services out of the wanted set, so a stopped service stays stopped across site or config changes. `stop`/`start` accept only services Devid would run (php-fpm for the default and site versions, the active server). `stop all` pauses all of them. The set is not persisted: a daemon restart (login) brings everything back. `status` lists `paused`.
- **Logs (`daemon::logs`):**
  - lists `~/.devid/log/*.log`;
  - reads the tail (last 64 KB, first partial line dropped) or what is new since an offset (a shrunk file is read from the start);
  - takes terminal escape sequences (colors, cursor moves) out of what it returns, and leaves an escape sequence or a UTF-8 character cut off at the end for the next read; `\r` stays, and the TUI and the app show the last draw of a progress line (2026-11-14);
  - clears a log by truncating it in place, so writers keep their file;
  - accepts only plain `*.log` names, never paths.
- **`server_list`** adds each server's version, config path and `paused`.
- **CLI:** `devid stop|start <service|all>`, and `devid logs [name] [-n N] [--follow] [--clear]` (follow polls the daemon by offset every second).
- **TUI:**
  - Server page: servers with status/version/active; actions install, use (switch), restart, stop/start, and view config in `$PAGER`; `S` stop all (confirmed), `A` start all.
  - Logs page: log list plus the selected log's tail; `f` follow (1 s refresh), `c` clear (confirmed).

Implemented in T5:
- **Settings page:** domain, ports, storage, CA and version, plus:
  - `d` runs the same checks as `devid doctor` (`setup::doctor_checks`) and lists them with a fix for each problem;
  - `u` checks for a newer devid (`devid-version.txt` in GitHub's Latest release, D-038) and newer PHP/nginx/Caddy (`update --check`); `U` installs the binaries (confirmed).
- **Handover:** `D` (`self-update`, confirmed), `s` (`setup`) and `X` (`uninstall`, confirmed) need the plain terminal for sudo prompts and the daemon restart. `tui::run` returns those arguments, and `main` runs `devid <args>` after the terminal is restored.

## App types (Phase 8 A2, D-035)

`daemon::sites` gives every site an app type. Details and checks are in `docs/roadmap/phase-8.md`, "A2 as built".
- **Detection:** `sites::detect` reads marker files in a fixed order and returns a preset key, or None:
  - `artisan` with `laravel/framework`, `spark`, `system/…/CodeIgniter.php`, `bin/console` with `symfony/framework-bundle`, `wp-config.php`;
  - then a Ghost that Ghost-CLI installed (`.ghost-cli` and `current/index.js`, D-072);
  - then any PHP marker;
  - then `package.json` dependencies (next, nuxt, express/fastify/koa/hono, vite) or a `dev`/`start` script;
  - then `index.html`.
  It never runs project code.
- **Preset:** the label filling in a mode, a dev-server port and a static build folder. `config.toml` `[apps.<site>]` holds only the owner's overrides, and `resolve` combines both.
- **Free dev server ports (D-042):** `sites::spread_ports` runs in `mutate` and at daemon start. A proxy site with nothing saved and no `.env` `PORT`, whose default port another site uses, gets the next free port saved as its upstream; the older folder keeps the default.
- **Modes:**
  - **php:** as before.
  - **static:** files only, `$uri.html`, optional SPA fallback.
  - **proxy:** to `localhost:<upstream>`, so IPv4 or IPv6.
    - `Host: localhost:<upstream>`, and the site's own Origin rewritten, so Vite and Next.js accept `.test`. A foreign Origin is unchanged.
    - WebSocket upgrades, `X-Forwarded-*` headers, and a plain-text error when nothing answers.
    - **Retry on nginx (Phase 10 O2):** `localhost:<upstream>` is two addresses, and nginx skips one that refused for 10 s. A failed request (502, 504) goes once more through `@devid_again`, to an `upstream devid_again_<site>` with `max_fails=0` on 127.0.0.1 and ::1, so a dev server that has just started answers at once instead of after 10 s. Only a request with no bytes sent upstream goes again (`$upstream_bytes_sent`), so a POST the dev server took and dropped is not repeated. The main path keeps the skipping group, since `max_fails=0` there would log a refusal on every other request to a server on one address. Caddy keeps no failure state unless passive health checks are configured (`fail_duration`), and Apache's proxy line has `retry=0`; neither was tested for this.
    - `pass_host` keeps Host and Origin.
- **Web servers:** all three render each mode (nginx `map` and `proxy_pass`; Caddy `reverse_proxy`; Apache `mod_proxy_http` with `upgrade=websocket retry=0`). Apache now refuses hidden paths per `<Directory>`.
- **php-fpm:** only for the PHP versions of PHP-mode sites, plus the default.
- **Requests:** `app_set` and `app_reset`. The `sites` reply adds `preset`, `preset_label`, `detected`, `mode`, `upstream`, `spa`, `pass_host` and `app` (the overrides).
- **CLI:** `devid app show|set|reset [site]`, and a type column in `devid sites`.

## Local ports (Phase 8 A3, D-037)

- **What it does:** a site may also be served on `http://127.0.0.1:<port>`, for a tunnel or a tool. The web server gets a plain-HTTP block on that port with the site's usual body, answering any Host.
- **`daemon::ports`:**
  - `in_use` is a connect test over 127.0.0.1 and ::1. A bind test misses a listener on `*`.
  - `holder` asks `lsof` for the program on a port.
  - `first_free` picks a port from 8000.
- **`apply`:**
  - Leaves out a port another program listens on, and records it for the `sites` reply (`port_busy`), so a busy port never stops the web server.
  - Ports in the running server's last config count as its own.
- **Forwarded headers:** a tunnel's `X-Forwarded-*` headers are kept on proxy sites (nginx map, Caddy `trusted_proxies` for loopback, Apache `setifempty`).
- **Request and CLI:** `app_port`; `devid app port [site] [PORT|off]`.

## User commands (Phase 8 A4, D-036)

- **What it does:** a site keeps named shell lines in `[[apps.<site>.commands]]`, which the daemon starts and stops one by one or all at once. Nothing starts at login or restarts by itself.
- **`daemon::commands`:**
  - Each command is `$SHELL -c '<run>'` in the site's folder, in its own session, so its pid is its process group. stdin is `/dev/null`; output is appended to `~/.devid/log/app-<site>-<name>.log` (emptied at start, cut to 1 MB past 10 MB).
  - The environment is the login shell's (`$SHELL -l -c 'env -0'`, read once per daemon), with the site's Node.js (`node::choose`, D-072) and Devid's `bin` first on `PATH` (`node::command_path`). `commands::site_vars` adds what Devid sets for the site: `PORT=<upstream>` on a proxy site's commands (D-041), and for a PHP site that uses laravel-vite-plugin with `APP_URL` on its host, `VITE_DEV_SERVER_KEY` and `VITE_DEV_SERVER_CERT` with the site's certificate, so Vite serves HTTPS (D-056; `sites::vite_tls` reads only those three names from the `.env` files Vite reads). The sites reply carries the result as `vite`, which the clients show.
  - Stop: SIGINT to the group, SIGTERM after 5 s, SIGKILL after 10 s, until no process of the group is left.
  - **On Windows (D-066, Phase 17 W3b):**
    - each command is `cmd.exe /d /s /c "<run>"`, as npm runs a script;
    - it starts suspended, with a console but no window, which the console programs it starts inherit, so none of them opens a window. It brings one `conhost.exe` (W1: 6.9 MB);
    - `sys::command_started` puts it in a job of its own, nested in the daemon's, then resumes its thread, found through a Toolhelp snapshot. The job is known by the command's pid, as a process group is;
    - a stop ends the job at once: Ctrl+C reaches only the processes on the sender's console, and the command has a console of its own;
    - the environment is the user's, from `CreateEnvironmentBlock`, read at the first start, so a variable set after logon counts. Variable names are kept in capitals for the lookups, since Windows does not tell `Path` from `PATH`;
    - the daemon's `DEVID_HOME` goes in too, so a command's `php` reaches the same Devid; on Unix the login shell passes it on.
  - A watcher thread per running command records its exit; `~/.devid/run/app-<site>-<name>.pid` (pid and start time) lets the next daemon stop what a crashed one left.
- **Lifetime:** the daemon stops every command when it stops (logout, `devid daemon stop`, a self-update). Before `devid setup` reloads the daemon (an update), `remember_running` notes the running commands in `run/resume.json`. The next daemon starts them again and removes the note (D-040); a note older than 10 minutes is dropped.
- **Requests and CLI:** `command_add`, `command_remove`, `command_start`, `command_stop`; `devid cmd [list|add|rm|start|stop]`. The `sites` reply carries each command's state and suggestions from `package.json` and Laravel; `status` lists `running_commands` for the menu bar.
- **Share (A6, D-037):** `share_start` runs an existing `cloudflared`, the first one in the folders its installer uses (`platform::CLOUDFLARED_DIRS`: Homebrew's on macOS, `/usr/local/bin` on Linux, `cloudflared` under both Program Files on Windows), `~/.local/bin`, `~/bin` or the daemon's PATH (launchd's system folders; on Windows, PATH as it was when the daemon started): `cloudflared tunnel --url http://127.0.0.1:<http_port> --http-host-header <site>.<tld>` as the site's `.share` command entry and reads its `trycloudflare.com` URL from `share-<site>.log`; `share_stop` ends it. `sites` reports `share` per site, `status` the `shares`. The command line runs cloudflared in the shell's place (`exec '…'`), or on Windows names it in quotes for cmd.exe (`sys::shell_program`).
- **Desktop app (A5):** a site's detail view (type, serving, local port, commands with their log) and the menu bar's running commands with Stop; every action is a daemon request the CLI also sends.
- **Desktop app (Phase 21 N4, D-072):** the Node.js page and a site's Node.js row show `node_list`, which starts the user's shell. So the page keeps the list and asks again only when it opens, when a site opens, when the window gets the focus back, or when `status.node` or `status.terminal` changed, not on every poll. `node_available` (builds and sizes, from the manifest) is asked once. `status.node.download` draws the progress, whoever started the download. A running command's `node` in `status` is the version Devid chose when it started it, and tells the page that the command still runs on the one the site had before. New project runs `node_install` for what is missing, then `new_project`.
- **The app's dialogs (D-026, amended 2026-12-29):** all of them go through `showDialog(node, close, unsaved)` in `app.js`, which adds the X. The X, Esc and a click outside run `close`; without one, nothing closes the dialog. `unsaved` returns the question to ask first, or null; `changedFrom` makes it for a form.

## Dev servers on demand (Phase 10 O3–O5, D-054)

- **Setting:** `[apps.<site>] on_demand = "<command>"` and `idle_stop = <minutes>` (default 10, 0 never, at most 1440). It applies only to a proxy site whose command is saved (`Site.on_demand`); `mutate` drops it when the site stops being a proxy site or loses the command. nginx, Caddy and Apache all wake it.
- **Waking (nginx):** an on-demand site's `@devid_again` hands a failure to `@devid_wake` instead of `@devid_down`.
  - `@devid_wake` proxies to `~/.devid/run/wake.sock` with `proxy_pass_request_body off` and `X-Devid-Site: <site>`, behind the same `$upstream_bytes_sent` guard.
  - The daemon (`ondemand::wake`) starts the command once (a lock around `Commands::start`, which also returns a running one) with the log note "started by a request to <host>", then checks the port every 50 ms.
  - It answers `418` once the port accepts; nginx sends the same request, method and body included, through `@devid_retry` (the retry group, with its own `error_page` to `@devid_down`).
  - A GET with `text/html` in `Accept` still starting after 5 s gets `503`, the "Starting <host>…" page: the command, the seconds so far and the last 20 log lines, refreshing every second, `Retry-After: 1`, `no-store`. Other requests wait up to 60 s, then `504`. A command that exits gets `500` with its exit code and log. These pass through to the client unchanged.
  - The daemon never answers `502`: that is nginx's when the wake socket is not there.
  - The wake socket (mode 0600) is bound from the first on-demand site until the daemon stops: one thread blocked in `accept`, a thread per wake request.
- **Waking (Caddy, O4):** an on-demand site's `handle_errors 502` matches a dial error (`vars_regexp {http.error.message} "^dial "`), so only a request that never reached the dev server wakes it; a server that took the request and closed gives `EOF` or a write error and keeps the "Nothing answers" text.
  - That request goes to the wake socket through `reverse_proxy unix/<wake.sock>` with `method GET`, which makes Caddy drop the body, and `X-Devid-Method: {method}`, which the daemon reads instead of the request line.
  - On the daemon's `418`, `handle_response` sends the same request, body included, to the dev server with the main path's `header_up Host`; any other answer passes through.
  - An error inside `handle_errors` cannot be handled again: if the wake socket does not answer, or the dev server refuses again right after the 418, the client gets an empty 502.
- **Waking (Apache, O4):** mod_proxy answers 503 when the dev server refuses and 502 when it took the request and failed. An on-demand site's `ErrorDocument 503` is `/.devid-wake`, which is `ProxyPass`ed (before `/`) to `unix:<wake.sock>|http://localhost/` with `timeout=75`.
  - That internal redirect is a GET, but mod_proxy_http still sends the original body to the socket, so the daemon reads and drops any body (`Content-Length` or chunked) before it answers.
  - `X-Devid-Request: %{THE_REQUEST}` carries the original request line. The daemon takes the method from it and answers `307` with `Location` set to the original target (a path that starts with one `/` and has only visible ASCII, else `/`). The client then sends the request again, method and body included; browsers and `fetch` follow a 307, and curl does with `-L`.
  - `Require env REDIRECT_STATUS` refuses a client that asks for `/.devid-wake` itself. If the wake socket does not answer, Apache shows its own 503 page.
- **Ghost (Phase 21 N5, D-072)** opens its port before it is ready and answers 503 until then. `ondemand::start` writes `run/booting-<site>` when it starts an on-demand Ghost, and a thread removes it once `HEAD /robots.txt` is no longer 503, after 300 s, or when the command is gone.
  - While the file is there, every request goes to the wake socket as if nothing listened: nginx by `if (-f …)`, Caddy by a `file` matcher, Apache by `RewriteCond … -f`. The daemon answers "ready" only once the file is gone.
  - `commands::site_vars` gives Ghost `url`, `server__port` and `NODE_ENV`, which it puts before its own config.
- **No idle connections to an on-demand dev server (O4):** Caddy (`transport http { keepalive off }`) and Apache (`disablereuse=On`) close each connection to the dev server after its request, as nginx does by default. Otherwise a dev server that never closes idle connections would keep one open, which the idle check counts as an open tab.
- **Idle stop:** a thread runs only while an on-demand command runs, every 30 s (`ondemand::tick`).
  - Requests: the web server writes a line per request of an on-demand site to `run/requests-<site>` (nginx `$msec` through `log_format devid_last`; Caddy a short JSON line through `log` with `format filter`; Apache `%{msec}t` through `CustomLog`), in every block of the site; the daemon reads the file's mtime and empties it past 64 KB, keeping the mtime. All three open it for appending, so they keep writing at the new end.
  - Open connections: any ESTABLISHED TCP socket of the command's process group on the upstream port, read through libproc (`proc_listpgrppids`, `PROC_PIDLISTFDS`, `PROC_PIDFDSOCKETINFO`; `socket_fdinfo` fields by offset, checked with clang on both arches). An open tab's HMR WebSocket counts. One check on devid-site's 19-process `next dev` takes 0.1–0.3 ms.
  - A site with neither for `idle_stop` minutes (counting from the command's start, the last request, wake-up or open connection) is stopped as `command_stop` does, with a line in its log and the daemon's.
- **Windows (D-066, Phase 17 W3c):**
  - **The wake endpoint** is `127.0.0.1:9080` (`ondemand::wake_port`, `ports::own_port`), since nginx there has no Unix sockets. nginx proxies to `http://127.0.0.1:9080` and Caddy to `127.0.0.1:9080`. `run\wake.sock` holds the address once the daemon listens.
  - **Who may wake a site:** any local user can reach that port, where elsewhere only the owner can open the socket. A wake request only starts a command the owner saved for an on-demand site.
  - **The open-connection check** reads the TCP table, IPv4 and IPv6, with each connection's process (`GetExtendedTcpTable`), and matches it with the processes in the command's job (`sys::group_established`).
- **Stop and lifetime:** `command_stop` on an on-demand command puts it to sleep (the reply lists it in `sleeping`). `command_start` works as before and the idle stop then applies. The update resume (D-040) skips on-demand commands. Nothing starts at login.
- **Requests and CLI:** `app_set` gains `on_demand` (a command name, or `""` for off) and `idle_stop`. `sites` gives each site `on_demand`: null or `{command, idle_stop, state, idle_for}`, with `state` sleeping, starting, running or failed. `status` lists the `sleeping` sites. CLI: `devid cmd on-demand [site] <name>|off [--idle <minutes>]`; `devid cmd`, `devid sites` and `devid status` show it.
- **Desktop app (O5),** after the board "Devid — Dev servers on demand (Phase 10 O5)" on the Devid Redesign canvas, which the owner approved on 2026-11-22:
  - **Sites table:** a "Sleeping" chip, with "Sleeping" in place of "Not running", or an "On demand" chip while the command runs.
  - **Site detail of a proxy site:** an On demand card under Commands holds the "Start on the first visit" switch (off with no command), then the command (a segmented control), "Stop when idle" (5, 10, 15, 30, 60 min, Never, plus a time set from the CLI). Every change is one `app_set` with `on_demand` and `idle_stop`. The card does not repeat the command's state, which its row shows.
  - **Command rows:** the on-demand command has an "On demand" chip (its tooltip: when it starts and stops), "Sleeping", "Starting · pid …" or "Running · pid … · idle N min"; Stop says that it sleeps until the next visit.
  - **The detail's toolbar:** Open in browser, which also wakes a sleeping site.
  - **Explanations in tooltips (D-055):** every title on the site detail has an (i) (`tip()`, `titled()` in `app.js`), and the notes under App, Commands, On demand and Share are their headings' tooltips. The tooltip is fixed on the body like the menus, opens on hover or focus, closes with Esc, and holds back a redraw while it is open.
- **Menu bar (O5):** `tray::View.sleeping` comes from `status.sleeping`. The Commands section reads "Commands · 2 running · 1 sleeping" and lists each sleeping site as "Open <site> (sleeping)", which opens its URL (`api::site_url`) and so wakes it. The count next to the icon stays the running commands.
- **TUI (O5):** see "TUI (Phase 4)", Phase 10.

## Mail (Phase 9 M3, D-049)

- **What it does:** the daemon runs Mailpit, so the mail apps send lands in an inbox on this Mac. Off by default; `[mail]` in `config.toml` holds `enabled`, `port` (SMTP, default 2525), `keep` (500), `php_mail` (on) and `notify` (off). The inbox and its API listen on `port + 1`.
- **`daemon::mail`:**
  - The first `mail_set {enabled: true}` downloads the `mailpit` artifact from the runtime release (sha256 checked) to `~/.devid/mailpit/bin/mailpit` and records its version in `~/.devid/mailpit/version`.
  - The `mail` service runs `mailpit --smtp 127.0.0.1:<port> --listen 127.0.0.1:<port+1> --allowed-hosts 127.0.0.1:<port+1>,localhost:<port+1> --database ~/.devid/mail/mailpit.db --max <keep> --log-file ~/.devid/log/mailpit.log --disable-version-check --smtp-disable-rdns --smtp-auth-accept-any --smtp-auth-allow-insecure`. The Host allowlist keeps a web page from reading the inbox through DNS rebinding.
  - Its orphan check matches `mailpit/bin/mailpit`, so a Mailpit the user runs elsewhere (`~/.local/bin`, Homebrew) is never signalled.
  - **PHP's `mail()`:** while Mail is on with `php_mail`, every installed PHP gets `etc/conf.d/devid-mail.ini` with `sendmail_path` set to Mailpit's sendmail mode; `apply` restarts each php-fpm whose file changed. The CLI shim reads the same `conf.d`.
  - **API calls:** HTTP/1.0 over a `TcpStream` to 127.0.0.1 (no HTTP client in the daemon): `/api/v1/info` for `status`, `DELETE /api/v1/messages` for `mail_clear`. `mail_test` speaks SMTP to Mailpit, as an app would.
- **Ports:** `mail_set` refuses a port below 1024 or 65535, Devid's own ports, a site's local or dev server port, and one another program listens on (with its holder from `lsof`). A Mailpit that fails at start reports the holder of its port in `status`.
- **Service:** `mail` is in `services()` while Mail is on, so `devid stop|start mail`, Stop all and Start all cover it, and it waits for `start all` when `autostart` is off. Turning Mail on clears a `stop mail`.
- **Requests and CLI:** `mail_set`, `mail_test`, `mail_clear`; `status` carries `mail` (state, pid, version, ports, inbox URL, counts, settings, error). `devid mail [on|off|port|keep|php-mail|notify|test|open|clear]`; `devid status` prints a `mail:` line; `devid doctor` checks a Mail that is on.
- **Updates:** `plan_updates` compares the recorded version with the release's, like nginx and Caddy, and installs a newer Mailpit, which then restarts.
- **TUI (M4):** a Mail page (key 4): its state, ports, `.env` lines, inbox and counts; `m` on/off, `t` test mail, `o` inbox in the browser, `c` copy the `.env` lines, `p` PHP's `mail()`, `X` delete all. Logs and Settings move to keys 5 and 6.
- **Inbox requests (M6a):** `mail_list`, `mail_message`, `mail_headers`, `mail_raw` (512 KB at most), `mail_read`, `mail_delete` and `mail_save` call Mailpit's API (`/api/v1/messages`, `/api/v1/search`, `/api/v1/message/<id>…`) through the same HTTP/1.0 helper, which now returns bytes. Message IDs are checked to be letters and digits. `mail_save` writes an attachment to ~/Downloads under its last path part, without control characters or a leading dot, and never over an existing file. CLI: `devid mail list|show|delete|save`.
- **Notifications (D-050):** `notify.rs` posts through `NSUserNotificationCenter`, since UserNotifications refuses an ad-hoc signed app. The menu-bar icon reads `status.mail.latest` (received time, sender, subject) every 5 s while Mail runs with notifications on and posts the sender and the subject of a newer message. Turning them on posts one at once, so macOS asks for permission then; Show opens the Mail page.
- **Desktop app (M4, M6b):**
  - A Mail page in the sidebar. Off: Turn on Mail, with the first download's progress from `status.mail.download`. On: the inbox, with the settings (status, `.env` lines, PHP `mail()`, port, Keep, notifications, folder) behind ⋯ › Mail settings…; while Mail is stopped, the settings only.
  - A Mail section in both quick menus; their Open inbox opens the Mail page.
  - Open in Mailpit goes through the `open` command's `inbox` target (one message, or the whole inbox), which takes the URL from `status` and only a `http://127.0.0.1:` one. `copy_mail_env` copies the `.env` lines.
- **Inbox in the app (M6b, D-051):**
  - The page lists `mail_list` (the newest 200; search; All or Unread), opens a message with `mail_message` (Mailpit marks it read), and loads Headers and Raw when their tab opens.
  - A list refresh redraws only the list (`PAGES.mail.patch`), so the open email's frame does not reload.
  - `crates/gui/src/mailview.rs` serves the email's HTML on the `mailview:` scheme with its own CSP, for a sandboxed frame. Its `navigate` is the window's navigation handler: links open in the browser.
