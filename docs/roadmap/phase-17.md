# Phase 17 Plan: Windows

> Scope: Devid on Windows 11 x64 (the daemon, the CLI, the TUI and the desktop app), with `.test` DNS and its subdomains, HTTPS and ports 80/443 as on macOS and Linux (D-066)
> Verified against: 2026-11-30 (Devid 0.23.0, main eff0157; `platform/`, `helper.rs`, `install.rs`, `php.rs`, `supervisor.rs`, `ondemand.rs`, `server.rs`, `db.rs`, `crates/gui`; the web sources in "What others do" and "Sources"; W1's runs 46531834796 to 46542144210 on GitHub's `windows-2025`; the owner's Windows 11 VM on 2026-12-13 with PR #203's builds; 0.25.0's four rcs and the released 0.25.0, release run 51466208254 at main f62ca92, on the Windows Server 2025 VPS from 2026-12-21 to 2026-12-24)
> Status: accepted 2026-11-30 as a direction (D-066): Windows 11 x64 with the app, starting with a spike. The design under "Proposal" is Claude's; W1 tests it, and the owner confirms it with W1's results. The owner's words are in "Owner's answers". **W1's runner part done 2026-12-01** (see "W1 results"): the design holds with the changes listed there. **W1's VM part done 2026-12-13** (see "W1 results on the VM"): PR #203 fixes what it found in Devid's own code, and the rest is W2's and W4's work; the app's question moves to W5. **W4 done 2026-12-19** (see "W4 done"): install, update, the Windows release build and `windows-e2e`, and the databases' clean stop through D-068; W5, the app, is next. **W5a to W5c merged 2026-12-20** (#223, #224, #225; see "W5 in steps"); W5d, the checks on the VM, started with 0.25.0-rc.1, the first release with the Windows app, whose window stayed blank (see "W5d so far"); 0.25.0-rc.2 carries the fix (#230) and was the target of W5d's self-update check. **W5 done 2026-12-23** on the VPS (#233), except Windows 11's own parts. **W6 done 2026-12-24** (see "0.25.0"): the docs (#236), the guide (devid-site#29) and the fixes that writing it found (#235). 0.25.0-rc.3 (#237) and rc.4 (#239) were checked on the VPS on 2026-12-23, rc.3 from scratch. 0.25.0 (#240) added the fixes of what rc.4's check found and was released on 2026-12-24.

D-044 orders the platforms: Apple silicon, then Linux, then Windows. Linux shipped in 0.19.0 (Ubuntu) and 0.20.0 (Arch). On 2026-11-28 the owner put subdomains first (Phase 16, 0.23.0). On 2026-11-30 they asked whether Windows, the app included, could come next, and after Claude's answer said "Ya, tulis rencananya". The README and D-019 call Windows the largest platform effort: it needs its own PHP builds and has no php-fpm.

## Where things stand (2026-11-30)

- **Portable already:**
  - The daemon's logic: site detection, the web servers' configs as text, the CA and certificates (rcgen with ring, no OpenSSL), the DNS responder, Mail, accounts, `devid new`'s jobs.
  - The TUI: ratatui on crossterm, which supports Windows consoles.
  - The app's interface, HTML and JavaScript in `crates/gui/ui`, and Tauri v2 (`wry`, `tray-icon`), which builds for Windows.
- **Never built for Windows:** `libc` and `std::os::unix` appear in 20 files outside `platform/`, across the daemon, the CLI and the app. Nothing compiles for Windows today, and CI has no Windows job.
- **Unix-only today:**

  | Part | macOS and Linux (where) | Windows |
  |---|---|---|
  | The daemon's API | a Unix socket, `run/devid.sock` (`server.rs`, `protocol.rs`) | no Unix sockets in Rust's standard library |
  | On-demand's wake | a Unix socket, `run/wake.sock`, that the web server proxies to (`ondemand.rs`, each server's `site_body`) | nginx for Windows has no Unix sockets |
  | PHP | one php-fpm master per version on a Unix socket, `pm = ondemand`, 4 children, 10 s idle (`php.rs`) | no php-fpm |
  | Child processes | `pre_exec` hooks (`setsid`, signal masks); stop and reload with SIGTERM, SIGINT, SIGHUP and SIGKILL (`supervisor.rs`, `commands.rs`, `db.rs`, `webserver.rs`, `server.rs`) | no POSIX signals or process groups |
  | `.test` DNS | `/etc/resolver/test` on macOS, systemd-resolved on Linux, both to Devid's DNS on port 53535 (`helper.rs`, `platform/`) | neither exists |
  | Ports 80/443 | a pf anchor or an nftables table redirects them to 8088/8443 (`helper.rs`, `platform/`) | no low-port privilege to work around |
  | CA trust | the System keychain; the system store plus NSS (`platform/`) | the Windows certificate store |
  | Start at login | a LaunchAgent; a systemd user unit (`platform/`) | neither exists |
  | PATH | a line in the shell's startup files (`install.rs`, D-053) | the user's `Path` in the registry |
  | Terminal commands | hard links to `devid` in `~/.devid/bin`, run by name (`cli/src/shim.rs`) | the same idea works with `.exe` names |
  | On-demand's open-connection check | libproc; `/proc` (`platform/`) | neither exists |
  | The home | `$HOME`, else the password database (`paths.rs`) | `%USERPROFILE%` |
  | Runtime | PHP, its extensions and nginx built on macOS and Linux runners; Caddy and Mailpit mirrored; manifest keys `x86_64`, `arm64`, `linux-x86_64`, `linux-arm64` (devid-binaries, `releases.rs`) | no builds |
  | Databases | D-058's builds in `db-latest`, for macOS and Linux (`db.rs`) | no builds |
  | Apache | macOS's own httpd; not on Linux yet (`apache.rs`, `platform::unavailable_server`) | no system httpd |
  | Install and update | `install.sh`; `devid-darwin-*`, `devid-linux-x86_64`, `Devid-darwin-*.zip` (`setup.rs`, `releases.rs`) | no installer |
  | The app | WKWebView; NSUserNotification (D-050); an `osascript` folder picker; terminals found in the app folders; the Dock and menu-bar modes and the title bar (`crates/gui`) | WebView2 and the notification area |

## What others do (2026-11-30)

Most tools on Windows write each site's name into the hosts file, which holds exact names only. None of the four below documents wildcard subdomains there.

- **Laravel Herd for Windows:**
  - a HerdHelper Windows service, installed with admin rights, writes each name into the hosts file;
  - php-cgi per PHP version, behind nginx;
  - its troubleshooting page names IIS or Apache on port 80/443 as a reason nginx does not start.
  - Sources: https://herd.laravel.com/docs/windows/troubleshooting/common-issues and https://herd.laravel.com/docs/windows/sites/workspaces
- **Laragon:**
  - writes the hosts file itself, and asks to run as administrator when it cannot;
  - its public config runs php-cgi on 127.0.0.1:9001 for nginx, with more processes through `Upstream=N`, and mod_fcgid for Apache;
  - version 7 is paid.
  - Sources: https://laragon.org/docs/pretty-urls and https://github.com/leokhoa/laragon
- **ServBay for Windows** (since June 2025): hosts entries, since its dnsmasq features are macOS-only; nginx, Apache and Caddy (https://support.servbay.com/getting-started/windows-release-notes).
- **Local (WordPress):** a router on port 80 and hosts entries, which need admin rights. Without them, a site gets no HTTPS (https://localwp.com/help-docs/router-mode/).
- **Two that resolve wildcards:**
  - the community Valet port for Windows runs Acrylic DNS Proxy (https://github.com/cretueusebiu/valet-windows);
  - a Docker-based dev tool documents an NRPT rule, `Add-DnsClientNrptRule -Namespace ".test" -NameServers "127.0.0.1"`, pointing at its own dnsmasq (https://rewardenv.readthedocs.io/en/latest/configuration/automatic-dns-resolution.html).

So D-065's subdomains on Windows need a DNS route for all of `.test`, which most of these tools do not have.

## Ground rules

- **Where it is tested (D-013):**
  - **GitHub's Windows runners,** for CI and most of the spike. They run as an administrator without prompts, so the elevated step runs for real there, and they carry Chrome, Edge and Firefox.
  - **A Windows 11 x64 VM** in Parallels on the owner's old Intel Mac, beside the Linux VMs. The owner sets it up and turns on Windows' OpenSSH server, and Claude reaches it over SSH. What needs the screen, such as the UAC prompt, the notification area and the app, is checked by the owner in the VM's desktop.
  - It runs on the old Mac, so D-013's rule against a VM on the owner's M1 still holds.
- **The owner's M1 stays as it is:** nothing in this phase installs anything or changes a setting there. It has 8 GB of RAM (D-052).
- **Admin rights:** Claude asks before any step that needs them, as CLAUDE.md requires, and never types a password.
- **Same model as macOS and Linux:**
  - One elevated step at setup, which `devid uninstall` undoes.
  - Everything else runs as the user, in `%USERPROFILE%\.devid`.
  - The CA stays name-constrained to `.test`, so trusting it vouches for no real domain.
- **Resources:** idle cost is measured as on macOS: the daemon, the web server, and PHP with no request in progress. Windows gets no resident process that macOS does not have.
- **One interface (D-013, D-019):** OS-specific code goes into `platform/windows.rs`, beside `macos.rs` and `linux.rs`, and builds on every system with only the OS calls behind `cfg`. The Unix-only code outside `platform/` moves behind small helpers with a Unix and a Windows side. The clients only show what the daemon says (D-012).
- **Builds:** Windows binaries are built on GitHub's Windows runners, never on the M1 or the VM.

## Proposal (D-066)

- **Target:** Windows 11 x64, versions 25H2 and 26H2. Windows 10 and arm64 are not in this phase (see "Not in this phase").
- **Interfaces:** the CLI, the TUI and the desktop app. The owner asked for the app with Windows, and on Windows it needs only WebView2, which Windows 11 has.
- **Web servers:** nginx (the default, D-015) and Caddy. Apache waits, as on Linux.
  - nginx's own page calls its Windows build a beta: it uses `select()` or `poll()`, and only one worker does any work. That is enough for one developer's sites, and Herd for Windows runs nginx too.
  - `nginx -s reload` works on Windows. Caddy already restarts on a config change, since Devid runs it with its admin API off.
- **The elevated step** (`devid helper apply`, once, at setup; W1 confirms each part):
  - **DNS:** an NRPT rule sends `.test` names, and nothing else, to Devid's DNS on `127.0.0.1`. A rule takes addresses only, no port, so on Windows Devid's DNS listens on `127.0.0.1:53`, over UDP and TCP, and setup flushes the DNS cache. One rule for `.test` covers every name under it, D-065's subdomains included.
    - Once any NRPT rule exists, Chrome and Edge leave their own DNS client for the system's, and Firefox turns off its automatic DNS over HTTPS.
    - Rules from a domain's Group Policy replace local ones, so `devid doctor` reads the effective policy (`Get-DnsClientNrptPolicy -Effective`).
  - **CA:** the Devid CA goes into the machine's Root store. The step runs elevated anyway, and the user's Root store asks for a confirmation for each certificate. Chrome and Edge, whose own verifier enforces a root's name constraints since version 128, Firefox since 120, and Node with `--use-system-ca` read both stores.
  - **Ports:** nothing to set. Windows has no privileged ports, so the web server listens on `127.0.0.1:80` and `:443` itself, as the user, and a listener on loopback alone raises no firewall prompt. Setup and `devid doctor` name whatever already holds 53, 80 or 443: HTTP.sys shows as PID 4 (IIS, BranchCache), and ICS holds UDP 53 while WSL2 runs in NAT mode.
- **As the user:**
  - **The home:** `%USERPROFILE%\.devid`, the same layout as `~/.devid`.
  - **Start at logon:** a Task Scheduler task at the user's logon, which needs no admin rights and no password. The defaults stop a task after 72 hours and on battery, so Devid's task turns both off. The daemon runs without a console window; W1 picks between a windowless entry point and a console allocation policy in the manifest.
  - **The daemon's API:** a named pipe that only the user can open, in place of `run/devid.sock`. Windows' default access list lets every local user read a pipe, so Devid's names only the user. Devid also creates it as the first instance, so no other process can take the name, and refuses remote clients.
  - **PATH:** Devid's `bin` folder in the user's `Path` in the registry. Devid writes the value itself, keeps it `REG_EXPAND_SZ`, and broadcasts `WM_SETTINGCHANGE`; .NET's `SetEnvironmentVariable` is reported to turn the value into `REG_SZ`. New terminals pick it up, open ones do not, as on macOS.
  - **Terminal commands:** hard links to `devid.exe` named `php.exe`, `composer.exe`, `wp.exe` and the rest, run by name as on macOS (`cli/src/shim.rs`). No `.bat` or `.cmd` files.
- **PHP:**
  - **Builds:** the PHP project's own NTS x64 builds, mirrored in devid-binaries. They hold `php-cgi.exe` and load DLL extensions, so Xdebug and the extension catalog keep working (D-008, D-021).
    - The current builds, all of 2026-11-19: 8.3.37 (VS16), 8.4.28 (VS17), 8.5.13 (VS17) and 8.6.0 (VS18).
    - They need the Visual C++ runtime. W1 checks whether its DLLs can sit beside `php.exe`, so that setup installs nothing system-wide.
    - **Not chosen, static-php-cli:** its 3.0.0, released on 2026-11-30, builds cli and micro on Windows, and its cgi there is untested. A static `php.exe` cannot load DLLs, so it could never load Xdebug or a catalog extension.
  - **Extensions:** the catalog from the DLLs that the PHP Foundation's `php-windows-builder` publishes for more than 100 extensions, and Xdebug from xdebug.org. Xdebug and imagick have no 8.6 DLL yet.
  - **On demand,** as `pm = ondemand` is elsewhere: no php-cgi while a version gets no request, up to 4 processes under load, stopped after 10 s idle. W1 picks how:
    - the daemon holds each version's port and starts php-cgi on the first connection, handing the listening socket over as its standard input, the way php-cgi's own parent starts its children (php-src's `cgi_main.c`);
    - php-cgi's own `PHP_FCGI_CHILDREN`, supported on Windows since PHP 7.1: a fixed pool with no idle stop, so the daemon would start and stop the whole pool;
    - a FastCGI relay in the daemon.
  - **The web server reaches PHP over TCP** on `127.0.0.1`, one port per version, since nginx for Windows has no Unix sockets.
- **Child processes:** a job object holds every child, so they all stop with the daemon, even when it is killed.
  - **Stops and reloads:** each server's own command. `nginx -s quit` and `-s reload` set named events; MySQL has `mysqladmin shutdown`; PostgreSQL has `pg_ctl stop`, fast by default; MongoDB has its `shutdown` command, since `mongod --shutdown` is Linux-only. Console control events reach only processes on the caller's console, so they are not the general way.
  - **User commands (D-036)** run through `cmd /c`, as npm runs its scripts on Windows, in a job of their own and without a console window.
- **On-demand dev servers (D-054):** the wake endpoint moves from `run/wake.sock` to a port on `127.0.0.1`. On-demand's open-connection check reads the TCP table with each connection's owning process (`GetExtendedTcpTable`) and matches it with the processes in the command's job, as libproc and `/proc` do.
- **Binaries in devid-binaries,** each with a `windows-x86_64` key, which no Devid on macOS or Linux looks up:
  - mirrors of PHP, nginx (1.30.8, nginx.org's Windows zip), Caddy (`windows_amd64`) and Mailpit (`windows-amd64`);
  - in `db-latest`, the official Windows archives of MySQL (8.4 LTS and 9.7 LTS, "ZIP Archive") and MongoDB 8.0, mirrored as D-058 mirrors them for macOS and Linux, and EDB's binaries zip of PostgreSQL 17 and 18, which devid-binaries builds from source elsewhere;
  - Share (D-037) uses the user's own cloudflared, as on macOS; Cloudflare publishes `cloudflared-windows-amd64.exe`.
- **Install and update:**
  - `install.ps1`, run from PowerShell, as `install.sh` is from a shell; `devid-windows-x86_64.exe` and the app's zip.
  - Self-update renames the running `devid.exe` aside before putting the new one in its place, since Windows cannot overwrite a running program.
- **The app:**
  - WebView2, an icon in the notification area, and the window closing to it, as the menu-bar icon does on macOS;
  - Windows' own folder dialog in place of `osascript`;
  - Open in Terminal: Windows Terminal, else PowerShell;
  - Explorer in place of Finder, and Windows wording wherever the text names macOS;
  - notifications, which Windows shows only for an app whose Start menu shortcut carries its AppUserModelID, so `install.ps1 --gui` makes that shortcut;
  - **its idle RAM,** which W1 measures. A third-party benchmark puts an empty Tauri app on Windows near 312 MB with WebView2's processes. If the webview stays alive behind the notification-area icon, the app closes it with the window.
- **Signing:** none at first, as on macOS (D-010).
  - Windows' curl and PowerShell write no Mark of the Web on what they download, so SmartScreen's download check does not run on what `install.ps1` fetches. Windows PowerShell 5.1 needs `-UseBasicParsing` since its updates of December 2025.
  - Smart App Control checks the signature of every program, downloaded or not. Where it is on, an unsigned `devid.exe` may not run; W1 checks.
  - If signing is needed, SignPath Foundation signs open-source releases built on CI for free, with itself as the publisher; Devid's AGPL is an OSI license. Microsoft's Artifact Signing takes individuals from the US and Canada only, and EV certificates no longer skip SmartScreen. The owner decides.
- **Not chosen:**
  - **The hosts file,** as Herd, Laragon and ServBay use it: it holds exact names, so D-065's subdomains would not resolve, and every new site would need admin rights.
  - **Acrylic DNS Proxy:** a third-party program that replaces the system's DNS route, more than Devid needs for one suffix.
  - **A Windows service running as SYSTEM:** the daemon works in the user's folders and starts the user's commands, so it runs as the user, as on macOS and Linux.
  - **WSL:** a VM (D-001).

## W1: what the spike must answer

On GitHub's Windows runners (Windows Server 2025), except where a question names the VM. W1 can start on the runners before the VM is ready.

1. **PHP's builds:** do the official NTS x64 builds of 8.4 and 8.6 run `php-cgi.exe` on the VM with the Visual C++ runtime's DLLs beside it and no runtime installed? Do Xdebug's DLL and two catalog DLLs (apcu, imagick) load?
2. **PHP on demand:** the daemon holds a version's port and hands the listening socket to php-cgi as its standard input, as php-cgi's own parent does for its children.
   - Does that give no process while idle, up to 4 at once, and a stop after 10 s idle?
   - Compare it with `PHP_FCGI_CHILDREN` and with a relay: the first request's delay, RAM with 0 and 4 processes, and 4 requests at once, behind nginx and Caddy.
3. **nginx and Caddy:** do nginx 1.30.8 from nginx.org and Caddy's Windows build serve a site over HTTPS on `127.0.0.1:443` with Devid's configs and drive-letter paths? Does `nginx -s reload` add a site without dropping a request in progress?
4. **DNS,** with the NRPT rule and Devid's DNS on `127.0.0.1:53`:
   - Do `Resolve-DnsName`, curl.exe, Edge, Chrome and Firefox reach `<site>.test` and `<sub>.<site>.test`, while every other name keeps its normal route? (the VM for the browsers)
   - Does the negative cache hide a site added after a failed lookup, and for how long?
   - What does Firefox do in its "max protection" DNS over HTTPS mode?
5. **Ports** (the VM):
   - Can the user's process listen on `127.0.0.1:53`, `:80` and `:443` without admin rights and without a firewall prompt?
   - What happens with WSL2 in NAT mode (ICS on UDP 53) and in mirrored mode, with Hyper-V's excluded port ranges, and with IIS or BranchCache on 80?
   - If `127.0.0.1:53` is taken, does `::1` work as the rule's address?
6. **CA,** in the machine's Root store:
   - Do Edge, Chrome, Firefox, curl.exe (Schannel) and PHP's curl reach a site?
   - Is the `.test` name constraint enforced? Microsoft does not document it for CryptoAPI.
   - Does adding the CA show any prompt?
7. **The daemon's start** (the VM): does the logon task start the daemon without a console window, keep it running on battery, and bring it back after a reboot and login? What happens at sign-out?
8. **The named pipe:** with its own access list, is another local user kept out? Does the CLI's request and answer format work unchanged over it?
9. **Child processes:** does the job object take every child down when the daemon is killed? Do MySQL, PostgreSQL and MongoDB stop cleanly with their own commands?
10. **On-demand's check:** does `GetExtendedTcpTable` find a dev server's open HMR connection among the processes of a job?
11. **Install and signing** (the VM): does `install.ps1`, run from Windows PowerShell 5.1 and from PowerShell 7, install Devid without admin rights? With Smart App Control on, do the unsigned `devid.exe`, `php-cgi.exe` and `nginx.exe` run?
12. **The app** (the VM):
    - Does it start in the notification area, show a notification through its Start menu shortcut, and open Windows Terminal and Explorer?
    - How much RAM does it hold with its window open, and after the window closes?
13. **Idle cost:** the daemon, nginx, and no php-cgi, measured as on macOS.
14. **Devid's own build:** which files fail to compile for `x86_64-pc-windows-msvc` today, to size W3.

## W1 results (2026-12-01)

### Setup

- **The spike:** `.github/workflows/spike-windows.yml` runs `spike/windows/` on every push to a `spike/windows-*` branch. It has three jobs on `windows-2025` (Windows Server 2025 Datacenter 10.0.26100):
  - **build:** `cargo check` of the workspace;
  - **web:** PHP, the web servers, DNS, the CA, ports, the pipe, job objects and the TCP table;
  - **db:** the three databases.
- **The runner:**
  - It is an administrator without prompts, so the elevated steps ran for real.
  - "Without admin rights" means a process under a restricted token: the Administrators group deny-only, no privileges, and the user added to the default DACL.
- **Runs:**
  - 46531834796, 46533978044 and 46540966101 found and fixed the spike's own bugs;
  - 46542144210 is the run every number below comes from, unless one names another.
- **Not on a runner:** the VM's questions (1's missing runtime, 5's firewall prompt and WSL, 7, 11's Smart App Control, and 12) wait for the owner's Windows 11 VM.

### Answers

1. **PHP's builds:**
   - **The builds run:** the PHP project's 8.4.28 (VS17) and 8.6.0 (VS18) run as `php-cgi`. Each zip's SHA-256 matched `releases.json`.
   - **No runtime inside:** neither zip carries the Visual C++ runtime. The runner has 14.52, new enough for the VS18 build. Whether its DLLs can sit beside `php.exe` on a machine without it is the VM's question.
   - **Extensions on 8.4:** apcu 5.1.28, imagick 3.8.1 (273 formats) and Xdebug 3.5.3 load.
   - **Extensions on 8.6:** none of the three has a DLL for 8.6 yet.
2. **PHP on demand,** behind nginx, 4 requests of 1 s at once:

   | Way | php-cgi while idle | First request | Next request | 4 at once | Memory |
   |---|---|---|---|---|---|
   | (a) the socket handed over as stdin | 0 | 55 ms | 15 ms | 1.11 s | 55 MB for 4 |
   | (b) `PHP_FCGI_CHILDREN=4` | 5, always | — | — | 1.05 s | 69 MB working set, idle |
   | (c) a relay in front of php-cgi on ports of their own | 0 | 519 ms | 35 ms | 1.56 s | 55 MB for 4 |

   - **Idle stop:** (a) and (c) stopped every php-cgi after 10 s idle. Caddy reached (a) as nginx did.
   - **Way (a) is the fastest:** php-cgi starts in about 50 ms, and no hop is added, since php-cgi accepts on the daemon's own socket.
   - **Counting busy php-cgi:** the TCP table names the daemon, which created that socket, as the owner of the connections php-cgi accepts. So the daemon counts busy php-cgi by the established connections on the port, not by pid.
3. **nginx and Caddy:**
   - **nginx 1.30.8** (nginx.org's Windows zip) runs as an ordinary child.
     - It takes Devid-style config with `C:/` paths. It refuses backslash paths, since `\` escapes in its config, so Devid writes forward slashes.
     - It serves a site, its subdomain, and PHP over HTTPS on `127.0.0.1:443`. `ssl_reject_handshake` refuses `a.b.shop.test`.
     - `nginx -s reload` (a named event) added a site, and a 4 s request in flight finished with 200.
   - **Caddy 2.11.9,** with its admin API and automatic HTTPS off, served the same sites through php-cgi.
4. **DNS:**
   - **The NRPT rule:** `Add-DnsClientNrptRule -Namespace .test -NameServers 127.0.0.1` needs admin rights. With it, `Resolve-DnsName` sent `shop.test`, `acme.shop.test` and `a.b.shop.test` to the stand-in on `127.0.0.1:53`, while `github.com` kept its normal route.
   - **Clients:** curl.exe and the browsers reached `https://acme.shop.test/` with no other setting, through the rule and the machine's Root store: Chrome 158, Edge 158 and Firefox 160. `nslookup` bypasses the rule, since it has its own resolver.
   - **With Devid's DNS down:** a lookup fails at once ("forcibly closed"), nothing is cached, and the name resolves as soon as the DNS is back.
   - **Firefox's "max protection" DNS over HTTPS** cannot resolve `.test`. It can once `test` is in `network.trr.excluded-domains`.
5. **Ports:**
   - **Without admin rights:** a process listens on `127.0.0.1:443`, and on `127.0.0.1:53` over TCP and UDP. ICS's DNS proxy on the runner held port 53 on its own address only (`172.x.x.1`), not on loopback.
   - **An NRPT rule to `::1`** works, for when `127.0.0.1:53` is taken.
   - **Port 80 on the runner:**
     - it is an administered port exclusion, and HTTP.sys (the System process, PID 4) listens on `[::]:80`, so a bind to `127.0.0.1:80` failed with 10013 even for an administrator;
     - `netsh int ipv4 delete excludedportrange` was refused;
     - after IIS was installed and `W3SVC` and `WAS` were stopped, the bind succeeded.
   - **Excluded ranges:** Hyper-V/WinNAT's were 5985–5986, 47001 and 49696–49895. Devid's ports stay out of them.
6. **CA:**
   - **Adding it:** in the machine's Root store, `certutil -addstore Root` needs no prompt when elevated. The user's store waits for a confirmation dialog.
   - **The `.test` constraint is enforced.** `certutil -verify` flags `CERT_TRUST_HAS_NOT_PERMITTED_NAME_CONSTRAINT` on a leaf outside `.test`, and the same CA's leaf for `devid-rogue.example` is refused by:
     - curl.exe (`SEC_E_WRONG_PRINCIPAL`);
     - Firefox (an insecure-certificate error);
     - Chrome and Edge (`ERR_CERT_INVALID`).
   - **Revocation:**
     - curl.exe (Schannel) refuses a leaf with no CRL address: `CRYPT_E_NO_REVOCATION_CHECK`. `--ssl-no-revoke` and `--ssl-revoke-best-effort` get past it.
     - A leaf that names a CRL, which nginx served from `http://127.0.0.1:8088/devid-ca.crl`, passes curl.exe's default check. The browsers do not ask.
   - **PHP's curl** (OpenSSL) trusts the CA through `curl.cainfo`, as on macOS and Linux, or through `CURLSSLOPT_NATIVE_CA`. With neither, it fails.
7. **The daemon's start:** the VM's question.
8. **The named pipe:**
   - **The user's pipe:** with an access list naming only the user, the user sent a JSON line and got one back, and another local user was refused (5).
   - **The default access list** lets that user open a pipe for reading.
   - **The name:** a second `FILE_FLAG_FIRST_PIPE_INSTANCE` pipe of a taken name fails.
9. **Child processes:**
   - **The job object:** `taskkill /F` of a stand-in daemon in a kill-on-close job ended all 12 of its processes: nginx's master and worker, php-cgi's parent and children, a sleeper, and their `conhost.exe`.
   - **MySQL 8.4.13** (ZIP Archive, 268 MB) initialised, ran on `127.0.0.1:3307` and stopped cleanly with `mysqladmin shutdown` in under 1.1 s.
   - **PostgreSQL 18.7** (EDB's binaries zip, 371 MB):
     - it refuses to run under an administrator's token;
     - under a restricted token it ran, and `postmaster.pid` named it with `ready` on line 8, as on Unix;
     - `pg_ctl stop -m fast` stopped it cleanly in 0.1 s;
     - `pg_ctl start`, run by an administrator, restricts itself and works too.
   - **MongoDB 8.0.38** (771 MB) ran and stopped cleanly with its `shutdown` command. `mongod --shutdown` does not exist on Windows.
10. **On-demand's check:** psutil's reading of the TCP table with owning processes found a process's open connection only while it was open, at 0.4 to 0.7 ms a read. For a socket handed over from another process, the table names the process that created it (question 2).
11. **The Mark of the Web:** none on files that Windows PowerShell 5.1 (`Invoke-WebRequest -UseBasicParsing`), PowerShell 7 or curl.exe downloaded. Smart App Control is the VM's question.
12. **The app:** the VM's question.
13. **Idle cost:**
    - **nginx:** 31 MB working set, 7 MB private.
    - **Caddy:** 33 MB working set, 56 MB private.
    - **php-cgi:** none in ways (a) and (c).
    - **The databases** (working set): MySQL 28 MB; PostgreSQL 130 MB across its processes, 32 MB private; MongoDB 137 MB.
    - **conhost.exe:** each console program started with `CREATE_NO_WINDOW` gets one, 6.9 MB each; with `DETACHED_PROCESS` it gets none.
14. **Devid's own build:**
    - **The daemon:** `cargo check` stops in `devid-daemon` with 92 errors in 16 files: `supervisor.rs` 21, `commands.rs` 16, `server.rs` 14, `install.rs` 9, `helper.rs` 7, `db.rs` 6, `ca.rs` 5, `paths.rs` 5, and 1 or 2 in eight more. They are Unix-only APIs:
      - `libc` functions such as `setsid` (E0425, 44);
      - methods such as `Permissions::mode`, `Command::pre_exec` and `Metadata::ino` (E0599, 28);
      - `std::os::unix` (E0433, 17).
    - **The CLI and the app** were not checked behind it.
    - **The app's build script** needs `crates/gui/icons/icon.ico`.

### What this changes in the plan

- **DNS:** NRPT to `127.0.0.1:53` as proposed, with `::1` when `127.0.0.1:53` is taken. `devid doctor` checks the effective policy.
- **The CA:**
  - in the machine's Root store, as proposed;
  - a site's leaf also names a CRL, which Devid serves on `127.0.0.1`, so Windows' own curl.exe accepts Devid's sites as browsers do;
  - PHP gets the CA through `curl.cainfo` and `openssl.cafile`, as on macOS and Linux.
- **Port 80** can be unavailable on Windows: IIS, HTTP.sys and administered exclusions. Setup and `devid doctor` name the cause, and Devid serves HTTPS on 443 either way.
- **PHP on demand:** way (a).
  - The daemon holds each version's port and hands the socket to php-cgi as its standard input on the first connection.
  - It starts another php-cgi while every one is busy, up to 4, and stops them after 10 s idle.
  - It counts busy php-cgi by the established connections on the port.
- **nginx's config** uses forward slashes on Windows.
- **Children start with `DETACHED_PROCESS`,** not `CREATE_NO_WINDOW`, so none brings a `conhost.exe`.
- **PostgreSQL** starts as the daemon starts it elsewhere, from a daemon that is not elevated. The logon task runs it that way. If the daemon is ever elevated, it starts PostgreSQL under a restricted token with the user in the default DACL, as `pg_ctl` does. (W4 starts it that way always, as `pg_ctl` does; see "W4's PostgreSQL with a restricted token".)
- **MongoDB** stops with its `shutdown` command.
- **Extensions for 8.6:** neither Xdebug, apcu nor imagick has an 8.6 DLL yet. W2 builds them with `php-windows-builder` or waits.
- **The app** needs `icons/icon.ico` (W5).

### Still open, on the VM (answered 2026-12-13 in "W1 results on the VM", except the app)

- The Visual C++ runtime's DLLs beside `php.exe` on a machine without it (question 1).
- The firewall prompt, and WSL (question 5).
- The logon task (question 7):
  - The console allocation policy needs Windows 11 24H2 or Windows Server 2025 (build 26100), which every target and the runner have.
  - Does Task Scheduler start the task again after the daemon crashes? `RestartOnFailure` is set, but reports differ on whether a non-zero exit counts as a failure.
  - Can a user without admin rights register it?
- Smart App Control (question 11).
- The app (question 12).

## W1 results on the VM (2026-12-13)

### Setup

- **The VM:** Windows 11 Home 26H2, build 26300.10251, a fresh install in Parallels on the old Intel Mac (2 vCPU i5-8210Y, 6 GB), bridged, reached over OpenSSH. No Visual C++ runtime, Smart App Control in evaluation mode, WSL not installed. A snapshot came first, and the VM went back to it after the Smart App Control check.
- **What ran:** the runtime release 2026.12.07-23's Windows archives (PHP 8.3.37, 8.4.28, 8.5.13 and 8.6.0, nginx 1.30.8, Mailpit 1.34.1, apcu and imagick), and `devid.exe` from PR #203's `windows-release` job at each of its commits.
- **Who did what:** the owner ran `devid setup` in a normal Terminal, answered UAC, rebooted, signed out, signed in as a standard user and switched Smart App Control on; Claude ran the rest over SSH, and from the console session through interactive scheduled tasks where a window or a prompt mattered.

### Answers

1. **PHP's builds without the Visual C++ runtime:**
   - The runtime release's `php.exe` does not start: it ends at once with 0xC0000135, since `VCRUNTIME140.dll` is missing. The archives carry no runtime, and Devid's setup then fails with `php.exe -r failed:` and nothing after it.
   - **The DLLs beside `php.exe` work:** with `vcruntime140.dll`, `vcruntime140_1.dll`, `msvcp140.dll` and `vcomp140.dll` in PHP's folder, 1.1 MB in all, `php.exe` and `php-cgi.exe` of 8.3, 8.4, 8.5 and 8.6 run, and System32 still has no runtime. The four are Microsoft-signed, from `vc_redist.x64.exe` 14.52.37025, and Microsoft lets them ship beside an app.
   - **8.6 needs 14.51 or newer:** its VS18 build refuses 14.44 ("'…VCRUNTIME140.dll' 14.44 is not compatible with this PHP build linked with 14.51") and exits 1. 14.52 serves all four.
   - **What imports what:** PHP itself needs `vcruntime140`, `vcruntime140_1` and `msvcp140`; imagick's ImageMagick DLLs add `vcomp140` (OpenMP), which must sit beside `php.exe`, since Windows looks beside the program and on PATH, not beside the DLL.
   - **Extensions** with the four DLLs: 35 of the build's own, Xdebug 3.5.3, PCOV 1.0.12, apcu 5.1.28 and imagick 3.8.1 (a PNG, 273 formats) on 8.5; intl, gd, curl, pdo_pgsql and imagick on 8.6, which has no Xdebug yet. `pdo_firebird` needs `fbclient.dll`, which PHP does not ship, and `snmp` creates `C:\usr\snmp` when it loads.
   - **devid.exe had the same fault:** nothing set `+crt-static`, so the MSVC build imported `VCRUNTIME140.dll` too. PR #203 links the C runtime in, and the release `devid.exe` then imports only Windows' own DLLs and runs on the VM.
5. **The firewall and WSL:**
   - A process of the user's, not elevated, in the console session listens on `127.0.0.1:80` and `:443` (nginx) and UDP `127.0.0.1:53` (php.exe) and answers there, with no prompt and no firewall rule. The same kind of process on `0.0.0.0:8080` raised the "Windows Defender Firewall has blocked some features" dialog at once, so the check shows a prompt when one is due.
   - Ports 53, 80 and 443 were free on the fresh install, and ICS was stopped. WSL was not installed, so its NAT and mirrored modes stay unchecked.
7. **The daemon's start:**
   - **A console window:** `devid.exe` is a console program, so the logon task's `devid.exe daemon run` got a `conhost.exe` and a Windows Terminal window on the desktop, which showed what the daemon printed; `daemon.log` stayed empty. GitHub's runners have no desktop, so CI never showed it. PR #203 embeds a manifest with `consoleAllocationPolicy` `detached` (build 26100): the task's daemon then has no console and no window, and `devid` still uses the terminal's console when run from one.
   - **A reboot:** after the owner's reboot and login, the task started the daemon a second after Explorer, with no window, and `https://hello.test/` answered. nginx started 27 s after the daemon; the start-timing logs of PR #214 measured why (see "The start at a login" below).
   - **A crash:** after `Stop-Process -Force` on the daemon, its nginx and php-cgi went with it (the job), and Task Scheduler did not start it again in four minutes, despite `RestartOnFailure` (3 times, 1 minute): that setting covers a start that failed, not a program that ended. A five-minute repetition added to the logon trigger did nothing either, since a logon trigger starts repeating only when it fires, at the next logon. A separate time trigger every five minutes brought the daemon back at its next firing, and `IgnoreNew` skips it while the daemon runs. A fixed start in the past (2026-01-01) works too, so the task needs no clock. PR #203 adds that trigger, and `devid daemon stop` turns the task off, since the trigger cannot tell a stop from a crash; `devid setup` turns it on again.
   - **Sign-out:** the daemon and its children ended and ports 80 and 443 came free. The daemon has no console, so it gets no log-off or shutdown event: Windows ends it with its job, and the databases are killed rather than stopped.
   - **A standard user:** can register the task. The first try failed with "Access is denied", since the task's name, `\Devid`, is the machine's, and the admin account's task already had it. With that one deleted, the standard user's setup registered `\Devid` as theirs.
   - **UAC for a standard user** asks for an administrator's name and password. The elevated step then runs as that administrator, who cannot open the report pipe, since its access list names only the user: it exited 1 with no message, and setup said only `helper failed (exit code 1)`. (The admin account on the VM had no password, so Continue went through.)
   - **Several users on one PC:** the elevated step removes every "Devid Local CA" from the machine's Root store, so a second user's setup would untrust the first one's CA. The NRPT rule and ports 53, 80 and 443 are the machine's, so two signed-in users cannot both serve.
11. **Smart App Control,** switched on by the owner:
    - Blocked, with "An Application Control policy has blocked this file" (policy VerifiedAndReputableDesktop, CodeIntegrity events 3033, 3077 and 3118): the official `php.exe` and `php-cgi.exe` of 8.5 and 8.6, which PHP does not sign, and copies of `devid.exe` and `nginx.exe` with a new hash, which no reputation covers.
    - Allowed: the `devid.exe`, `nginx.exe` and `mailpit.exe` that had already run in evaluation mode, whose verdict Windows keeps on the file.
    - Windows' notice names the parent: "Part of this app has been blocked. Some features of Windows PowerShell 5.1 may not work because we can't confirm who published php.exe that the app tried to load." With Devid it would name the daemon, `devid.exe`, and `php-cgi.exe`.
    - So with Smart App Control on, every new Devid release and PHP itself are blocked. `install.ps1` does not exist yet (W4), so its half of question 11 waits.
12. **The app:** not tried; W5 checks it on the VM.

### What else the VM found

- **Web servers and Mailpit from the release:** `devid server install nginx` failed with "The system cannot find the file specified": the archive holds `nginx.exe` and Devid looked for `nginx`. Caddy and Mailpit had the same fault, and Mailpit's version line names `mailpit.exe`. CI's Windows jobs install with `--from`, so they never saw it. Fixed in PR #203; with it, a site served `https://hello.test/` through Windows' own curl.exe, with the CA trusted and no `-k`.
- **The nginx worker** gets a `conhost.exe` without a window, about 7 MB.
- **While the daemon is down,** `devid status` seemed to print nothing and exit 1 (the check script hid its output; it does say so), and `devid doctor` suggests `devid helper install` for `.test`, when the daemon is the cause.
- **`devid --help`** still says "Local PHP development for macOS" (fixed in W6).

### The start at a login (2026-12-17)

PR #214 makes the daemon log each stage of its start (`devid: start +<since start>s: <stage> took <s>s`) and each service's spawn and readiness. The release `devid.exe` from its CI ran on the VM (2 vCPU, 6 GB, Smart App Control in evaluation, Defender on) after `devid setup` with PHP 8.5 and nginx, and three reboots and logins.

- **The daemon's stages are not the delay.** Started by hand they take 0.1 s in all, and `nginx -t` 0.09 s. At a login every stage is 10 to 40 times slower: reading the config 0.8 to 2.4 s, the socket 0.2 to 1.1 s, the CA 0.8 to 2.8 s, `nginx -t` 0.14 to 0.96 s. The daemon answered 5 to 14 s after its first line, and that first line came 3 to 9 s after Windows created its process.
- **nginx's master is where the most time goes.** Its worker, which serves ports 80 and 443, was created 25 s, 25.4 s and 17.7 s after the master. Started by hand, both start in the same second. With nginx's log at `notice` for one login (a temporary commit, reverted), the master wrote its first line ("using the "select" event method") 14 s after Windows created it, and made its worker 4 s after that.
- **Not a fixed wait:** the time changes from one login to the next, and the CodeIntegrity, AppLocker and SmartScreen logs had no event in the gap; Defender logged only configuration changes, and Windows' own services (Software Protection) were still starting. nginx's log has whole seconds, so what the master waits for inside its 14 s is not known.
- **A site could answer 42 to 53 s after the login:** 6 to 11 s until the logon task started the daemon, its start, then nginx's.
- **`devid status` says nginx is running** as soon as its master exists, before port 80 answers, since nginx has no ready port in the supervisor. Fixed on 2026-12-18 (branch `web-server-ready-port`): every web server counts as starting until its HTTP port answers, or port 80 through the redirect (see ARCHITECTURE, "Readiness of the web server"). Checked on the VM the same day with the PR's release `devid.exe`: right after `devid setup`, `devid status` said "nginx starting" and then "running"; after a reboot and login, nginx was spawned at +9.35 s, its worker came 31.4 s after its master, and the daemon logged "nginx ready" at +41.43 s, 0.7 s after the worker existed.
- **A login probe** (a task at logon that polled port 80) started 64 s after the login, too late to see any of it; it was removed.

### What this changes

- **Done in PR #203:**
  - `+crt-static` for the Windows targets, and a `windows-release` CI job that builds the release `devid.exe`, checks it imports no Visual C++ runtime and carries the console policy, and keeps it for a week;
  - the console allocation policy in `devid.exe`'s manifest;
  - `nginx.exe`, `caddy.exe` and `mailpit.exe` from the release, and Mailpit's Windows version line;
  - PHP's failure says why, a missing DLL included;
  - the logon task's five-minute time trigger, and `devid daemon stop` turning the task off.
- **W2 (devid-binaries):** each Windows PHP archive carries `vcruntime140.dll`, `vcruntime140_1.dll`, `msvcp140.dll` and `vcomp140.dll` from a redistributable of 14.51 or newer, beside `php.exe`.
- **W4:**
  - the logon task named per user, and found by that name in `doctor` and `uninstall` (done in W4's first step: `\Devid-<SID>`);
  - the helper's report pipe also open to an elevated administrator, and a reason left when it cannot report (done in W4's first step);
  - the databases stopped cleanly at sign-out and shutdown, through a hidden window that gets `WM_QUERYENDSESSION` and `WM_ENDSESSION` (done in W4's second step: the window waits up to 20 s for the daemon's stop; `windows-e2e` checks it; on the VM a real sign-out still ended the databases first, fixed with the daemon's shutdown level, see "W4's sign-out on the VM"; the VPS then showed that no daemon in the user's session can stop them cleanly at sign-out, which D-068 settles, see "The VPS checks");
  - `devid status` says the daemon is down, and the doctor's `.test` fix names the daemon when it is down (done in W4's third step: `status` already said so, as `daemon_lifecycle` checks on the Windows runner, and the VM's check script had hidden it; the doctor's fix now says to start the daemon first);
  - why nginx starts 27 s after the daemon at login (measured in PR #214: Windows' load after a login, not a step of Devid's; see "The start at a login").
  - `devid status`, the doctor and the app say nginx is starting, not running, until its port answers (done on 2026-12-18 in PR #215, and checked on the VM at a login the same day; see "The start at a login").
- **The owner's calls** (see D-066):
  - **Signing:** an Authenticode signature for `devid.exe` (for example Azure Trusted Signing or SignPath Foundation), and whether Devid also signs the PHP, nginx and Mailpit it ships, or the guide says that Smart App Control must be off. Smart App Control is on only after a clean install, and in evaluation mode it turns itself off on most developers' PCs.
  - **One Devid user per PC,** with `devid doctor` naming another user's Devid, or per-user CA names and ports.

## The VPS checks (2026-12-19)

The Intel Mac's VMs were too slow for Windows Server 2025, so the owner rented an hourly Windows VPS for W4's last check, the databases at sign-out.

### Setup

- **The VPS:** Windows Server 2025 Standard 10.0.26100.1742 with Desktop Experience, a Xeon E5-2690 v4 with 4 logical CPUs, 8 GB, Defender on, and no Visual C++ runtime. Claude reached it over OpenSSH, key only; the owner signed in, out and back over RDP, as the built-in Administrator.
- **What ran:** `devid.exe` from main a682b69's `windows-release` job, then from PR #219's; the new releases from devid-binaries#31 (below).

### What it found

- **devid-binaries#31 works.** With the Visual C++ DLLs beside the programs, merged 2026-12-19 as ed2a7f0 and released as `db-2026.12.19-21` and `2026.12.19-25`, MySQL 8.4.13.1, PostgreSQL 18.7, MongoDB 8.0.38 and PHP 8.5.14 ran on a PC without the runtime. Before them, all four ended at once with 0xC0000135.
- **A window per console child.** Every service ran with `DETACHED_PROCESS`, so each console program it starts got a console, and a window, of its own: PostgreSQL's backends and io workers, nginx's worker, mysqld under its monitor. After a login PostgreSQL opened hundreds; 400 backends piled up, connections hung, DWM crashed and Windows logged the session off. The children's log lines went to their windows, so `postgresql.log` never showed recovery or errors. PR #219: services, the database tools and PostgreSQL's restricted start get `CREATE_NO_WINDOW`, one console without a window that the children inherit (`conhost.exe`, about 1.5 MB of private memory each). With it: no window, all of PostgreSQL's log in its file, `psql` in 0.4 s.
- **MongoDB never started on Windows.** `mongod` there refuses `--nounixsocket`, and opens its `--logpath` without sharing it, while the supervisor already writes its output to that file. PR #219 passes neither on Windows; `mongod` logs to its output, into the same `mongodb.log`.
- **A database tool that ends with 0xC0000135** now says that a DLL is missing and the Visual C++ runtime is needed, as PHP did (PR #219).
- **Sign-out with the logon task**, with PR #219 logging every stop: the daemon heard the session end, but Windows' log-off control event ended php-cgi, nginx, MySQL and PostgreSQL within 0.08 s (exit 0x40010004), and `mysqladmin shutdown` and `pg_ctl stop` failed with 0xC0000142, since an ending session starts no process. PostgreSQL then recovered at the next start. No daemon in the user's session can stop the databases cleanly at sign-out.
- **The background spike:** the same daemon from a Task Scheduler task with an S4U logon at boot (`Devid-S4U-spike`, by hand).
  - Everything ran in session 0, with no window.
  - A sign-out left the same 13 processes running, with the data intact and nothing in any log.
  - After a reboot the daemon started with nobody logged on, and nginx, PHP, PostgreSQL and MySQL were ready 12 s after it; `https://hello.test` answered from PHP running as the user.
  - A shutdown killed the databases without a word in any log: Task Scheduler ends a task's processes at once, as `Stop-ScheduledTask` also did.
- **The decision:** D-068, accepted by the owner on 2026-12-19 ("Setuju D-068"): the S4U task at boot instead of the logon task, and a small preshutdown service that signals the daemon, so the databases stop cleanly at shutdown.

### D-068 on the VPS (2026-12-19, PR #220)

- **The service** (`DevidShutdown`, LocalService, `SeChangeNotifyPrivilege` only, a 60 s preshutdown timeout) installed through `devid helper install`; a second run replaced it. A first setup failed at once: `Get-Service -Name` for a missing service makes Windows PowerShell exit with 1 even when silenced, so the step lists services instead.
- **The signal by hand:** setting `Global\Devid-Preshutdown` as an administrator stopped the daemon in 1.4 s, and MySQL, PostgreSQL and MongoDB each logged a normal shutdown.
- **Reboot 1:** the databases died uncleanly. The service only got preshutdown 13 s after `shutdown.exe`, after Windows Modules Installer in `PreshutdownOrder`, and found no daemon.
- **Reboot 2,** with Task Scheduler's log on: Task Scheduler ended the task's instance (event 111) 0.1 s after `shutdown.exe`, before any service heard of the shutdown. Task Scheduler itself only accepts the later SHUTDOWN control.
- **Reboot 3,** AllowHardTerminate off: the daemon heard the signal, but the databases in the task's job were already dead.
- **The fix:** the task runs `devid daemon launch`, which starts the daemon with `CREATE_BREAKAWAY_FROM_JOB`; Windows allowed it, the task's instance ends with 0, and the daemon runs on in session 0.
- **Reboot 4:** "Windows shuts down: 1 Devid daemon(s) stopped in 1.78s" in the Application log; PostgreSQL's fast shutdown and a start without recovery, MySQL's "Shutdown complete", MongoDB's "shutdown complete". After the boot everything was back with nobody signed in, `https://hello.test` answered, and no console window opened.
- **Cost:** the service idles at 1.6 MB of private memory, the daemon at 2.3 MB.
- **Sign-out:** the owner signed out of Remote Desktop and back in; the daemon and the three databases ran on, the same processes since boot, in session 0.
- **A test account `devidtest`:** as a standard account, `devid setup` stopped at "Access is denied" when it registered the task. A probe in its own Remote Desktop session found every S4U variant refused (boot trigger, login trigger, neither), with "Log on as a batch job" granted and after a reboot, while a login task was accepted. As an administrator it was still refused with its filtered token, and allowed everything once elevated. The built-in Administrator's token is never filtered, which is why the first checks passed. With a filtered token the account could read, run, end and turn off its boot task, not turn it back on or delete it.
- **The amendment (D-068):** an administrator's boot task is registered in setup's UAC step, and a standard account keeps the login task. The owner compared both ways with what Herd and Laragon do and chose this one.
- **The amendment on the VPS (build 3b008d6):** `devidtest` as a filtered administrator ran setup in its own session and approved UAC: the login task became the S4U boot task, a reboot stopped its PostgreSQL in 0.38 s and MySQL in 1.72 s with their normal shutdowns, and both came back in session 0 before any login. `devid uninstall` removed the task and the service in its UAC step. As a standard account (signed in again after leaving Administrators) setup registered the login task without "Access is denied" and without a UAC prompt, since the system setup was in place; the daemon and its databases ran in its session with no window. Its daemon stays inside the task's job, which lets nothing leave, and now says so in daemon.log.
- **The service's state over SSH:** Windows' default access list for a service lets only interactive and service logons read its state, so `devid helper status` over SSH as a standard account said "missing shutdown service". The service now also lets every signed-in user read it; starting and stopping it stay with administrators.


## W4 done (2026-12-19)

- **Pull requests:** #204 (a logon task per user), #205 (the clean stop at sign-out and shutdown), #206 (the doctor and a stopped daemon), #207 (`install.ps1` and the Windows build in `release.yml`), #208 (self-update), #210 (`devid update`), #212 (Mail, databases and `devid new` in `windows-e2e`), #213 (PostgreSQL with a restricted token), #214 (the start's timing), #215 (the web server's ready port), #216 (the stand-in's pid), #217 (on demand in `windows-e2e`), #218 (the daemon ends before its databases), #219 (no console windows, logged stops, MongoDB) and #220 (D-068); devid-binaries#31 (the Visual C++ runtime beside the programs). #218, #219 and #220 were merged in that order with merge commits; the conflicts between them kept #218's console per service (`Spec::console`) and #219's logging of a failed stop.
- **Done when:** the release workflow's dry run 49117156430 (2026-12-13, main 6e1ba97) built macOS (arm64, x86_64), Linux and Windows and passed their smoke tests. Since then every pull request's CI has built the release `devid.exe` (`windows-release`) and run `windows-e2e`, `windows-setup` and the other platforms' end to end tests; #220's merge (03a1b85) passed all of them.
- **Not checked:** the three last pull requests together on a real Windows PC. The VPS ran #219's and #220's builds one at a time; the rc of 0.25.0 runs the combined build on the VM (W6).
- **Still open:** the owner's calls under "What this changes" (signing, one Devid user per PC). `devid --help`'s macOS wording was fixed in W6.

## W5 in steps (2026-12-20)

W5 brings the desktop app to Windows. Before it, `crates/gui` had never been built for Windows: CI's `gui` job builds it on Ubuntu, where the macOS calls compile but do nothing, and `tauri-build` needs `icons/icon.ico` on Windows. W5 lands as four pull requests, each with CI green:

- **W5a, the app builds and its actions work:** `icons/icon.ico`; the app's macOS calls (`/usr/bin/open`, `pbcopy`, `osascript`, `.command` files, the login shell, inodes) move behind one module with a macOS side and a Windows side; on Windows: the default browser and editor through the shell, Explorer with the item selected, the clipboard, Windows' own folder dialog, a new console for Open in Terminal and for `devid setup`, `self-update` and `uninstall`, the terminals it finds (Windows Terminal, PowerShell 7, Windows PowerShell, Command Prompt) for a database's client, `devid` run directly with the user's environment from the registry (no login shell), no console window for the programs the app runs, one running copy (a second launch opens the first one's window), the notification-area icon that opens the window on a click and shows its menu on a right click, and no console window for the app itself; a `gui-windows` CI job that lints, tests and builds the release app.
- **W5b, install and update:** `devid setup --gui` on Windows, a Start menu shortcut that carries the app's AppUserModelID, Open Devid at login through the user's `Run` key, `devid uninstall`, self-update of a running app, and the app's zip in `release.yml`.
- **W5c, notifications and wording:** new mail as a Windows notification through the shortcut's AppUserModelID; the app's text names Explorer, this PC and Ctrl where it names Finder, this Mac and ⌘; the AI Agents page with `claude` and `codex` on Windows.
- **W5d, the VM:** the app's checks on the Windows 11 VM, its idle RAM with the window open and closed, and the owner's try.

**W5b as built (2026-12-20):**

- **Where the app goes:** `%LOCALAPPDATA%\Programs\Devid\devid-gui.exe`, where Windows puts a program installed for one user, so `devid setup --gui` needs no administrator, as `~/Applications/Devid.app` needs no sudo. The release asset is `Devid-windows-x86_64.zip`, sha256-checked against `checksums.txt` and unpacked with Windows' own `tar.exe`.
- **Updating a running app:** Windows does not let a running program's file be replaced or deleted, but it can be renamed. Setup moves each old file aside to `<name>.<pid>.old` and puts the new one at its path. The running app sees a new file there (`os::binary_id`) and restarts into it (D-027), and the next install deletes the `.old` files. A failed move puts the old files back.
- **The Start menu shortcut:** `Devid.lnk` in the user's Start menu, with the AppUserModelID `dev.devid.app`. Setting that needs Windows' shell objects (COM), which the app already uses, so setup runs `devid-gui.exe --shortcut <path>` and the app writes the shortcut. The app gives its own process the same ID, so the taskbar keeps its window and a pinned shortcut on one button, and W5c's notifications can name the app.
- **Open at login:** the value `Devid` under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, `"<app>" --background`, written by the daemon as it writes the macOS login item. If the user turned it off in Task Manager's Startup apps, the app shows it as off, and turning it on in the app clears that.
- **`devid uninstall`:** removes the Run value, ends the app (each process whose image is the installed `devid-gui.exe`), and deletes the shortcut and the app's folder.
- **Checks:** a Windows unit test updates the app while a program runs from its path; another one writes, reads and removes the Run value under a test key. `DEVID_RUN_KEY` points the daemon at a test key too, so `tests/login.rs` never touches the user's own Run key. `windows-app-smoke.ps1` runs the app alone in a folder, as the zip holds it, and checks the shortcut and its AppUserModelID, and that the window's WebView2 processes start. `devid-gui.exe` names `WebView2Loader.dll`, but the loader is linked into the app, so the zip holds only `devid-gui.exe`. `release.yml` builds, checks and publishes the zip.
- **Left for W5d:** `devid setup --gui` and a self-update from a real release on the VM, and whether the daemon, started by the boot task (S4U, D-068), writes the user's Run key as the signed-in user sees it.

**W5c as built (2026-12-20):**

- **New mail as a Windows notification:** a toast with the sender and the subject, posted under the AppUserModelID `dev.devid.app`. Windows shows a desktop app's toasts only when a Start menu shortcut carries that ID, as W5b's does, and names the app from it. A click opens the window on the Mail page. The app keeps the newest 20 toast objects, since a toast's click handler lives only as long as its object. Turning notifications off and on is Windows' own setting (Settings › System › Notifications), and the Mail page says so.
- **Wording:** `main.rs` passes `DEVID_PLATFORM` to the pages. On Windows `app.js` says this PC, Explorer, Ctrl+N (the shortcut is Ctrl+N there), the notification area, a terminal window, Windows asking for an administrator where macOS has sudo, and the user's PATH as Windows keeps it. It also names Devid's data folder from the daemon rather than `~/.devid`. Apache's words stay macOS-only: the daemon does not list Apache on Windows.
- **AI Agents:** on Windows only names with one of PATHEXT's endings are programs. Before this, `claude` found the extensionless shell script npm puts beside `claude.cmd`, and Windows cannot run it. An agent's `mcp add` and `mcp remove` run with no console window, since the app has none.
- **Left for W5d:** a toast and its click on the VM, which needs the installed app and its shortcut; `claude` and `codex` from npm and from Claude Code's native installer on the AI Agents page; the pages' wording read through on Windows.

**W5d so far (2026-12-22):** 0.25.0-rc.1 on the Windows Server 2025 VPS (see "The VPS checks"), as the built-in Administrator, over an older build. The owner used the app over RDP.

- **Passed on rc.1:**
  - `install.ps1` with `--gui`; the app's one file; the Start menu shortcut and its AppUserModelID; every check in `devid doctor`.
  - Open at login: the daemon runs from the boot task (S4U) in session 0, and its Run value lands in the user's own hive.
  - After a reboot with nobody signed in, the daemon, nginx and the three databases started 13 s after the boot. At the sign-in the app started with its icon only.
- **The window was blank, and `tauri.localhost` opened in the browser.** WebView2 has no URL schemes of an app's own, so on Windows the app's pages are `http://tauri.localhost` and an email's is `http://mailview.localhost`. `mailview::navigate` knew only `tauri:` and `mailview:` and sent the app's own page to the browser. Fixed in #230, with the email preview, which had the same gap. CI had passed because `windows-app-smoke.ps1` only saw WebView2's processes run; it now waits for the page itself.
- **A new Laravel project from the app** took about 4 minutes: Composer, the migrations, then `https://laravel.test` with a trusted certificate. Its folder shows as `C:\Users\Administrator\Projects/laravel`, with a mixed separator (cosmetic, fixed in W6).
- **With #230's build, the owner's try passed:** the window, new mail as a toast and its click, the email preview, a site's actions, the pages' wording, the AI Agents page with no agent installed, and one window from the Start menu. The running app also restarted into the new file by itself.
- **The owner's request:** the sidebar had an empty 52 px at its top, the room for macOS's window buttons. Outside macOS its sections now start 10 px from the top.
- **Memory (private working set):** 1.4 MB with the icon only at the sign-in; 67.8 MB with the window open (the app 3 MB, WebView2's six processes the rest), with no CPU use.
- **Self-update from rc.1 to rc.2 passed.** It ended with exit 0 in 10 s, checked the SHA-256, and the running app restarted into the release's own file. Devid counts every rc of a version as equal and offers only GitHub's Latest, so `DEVID_RELEASE_BASE` pointed at a local copy of rc.2's files that named itself 0.25.0.
- **Then Microsoft Defender deleted rc.2's `devid.exe`,** about 30 s later, as `Trojan:Win32/Bearfoos.A!ml` (signatures 1.467.113.0). `!ml` marks a guess of its machine-learning model, not a known malware. It also ended the daemon and removed Devid's boot task, so every site stopped. rc.1 had run there for hours, and the daemon's and CLI's code differs from it only in the version. The VPS went back to rc.1; Defender's settings were not changed.
  - **Newer signatures cleared it.** On the VPS, a scan of the same file reported the threat with 1.467.113.0 and nothing with 1.467.118.0, updated in between. rc.2 then ran there with real-time protection and behavior monitoring on, and a second self-update from rc.1 to rc.2 passed (70 s), with every check in `devid doctor` good and no new detection. GitHub's `windows-2025` runner, on 1.467.118.0, also finds rc.2 clean. A PC with older signatures may still delete rc.2, and a later build may be guessed at again.
  - **`scripts/windows-defender-scan.ps1`** scans `devid.exe`, `devid-gui.exe` and the app's zip with the newest signatures. `release.yml` publishes nothing when Defender reports one; CI only warns. It checks itself with the EICAR test file. It sees only that day's signatures, so it lowers the risk and does not end it. Signing `devid.exe` is still the owner's decision (see "Signing").
- **The slow first request is Defender's.** The Laravel site's first answer took 19 s after hours of quiet, and more than 20 s after a boot; the next one took 0.1 s.
  - **Measured** with Defender's own recorder (`New-MpPerformanceRecording`): 17.4 of the 19 s went to real-time scans of the 577 files that php-cgi opened (540 `.php`, 34 DLLs), one after the other. PHP needed under 2 s and MySQL almost nothing.
  - **When:** Defender keeps its verdicts, so a file costs this once. A boot and a signature update (often daily) start it over. It also happened once right after a self-update and once after four quiet hours, for a reason not found. Restarting PHP alone does not (1.5 s), nor does emptying Windows' file cache.
  - **Not Devid's own:** any PHP on Windows opens the same files. This VPS's old Xeon makes it worse than a recent PC would; that is not measured.
  - **`opcache.file_cache`** does not help when cold (10 s after a signature update), since PHP still opens each source file. It does halve the first request after php-cgi's 10 s idle stop, from about 1.2 s to 0.6 s, for 16.5 MB on disk per Laravel site.
  - **Reading in parallel helps:** four threads opened 540 cold scripts in 4.5 s. Devid could read a site's known scripts ahead of PHP; not built.
  - **Dev Drive** (Windows 11) is Microsoft's own answer: Defender scans there after the file opens, not before. Not tried. Devid adds no Defender exclusion, since that would lower the user's protection.
  - **Decided (the owner, 2026-12-22):** 0.25.0 explains it in the guide's Troubleshooting page, with Dev Drive. `opcache.file_cache` and the parallel read come after 0.25.0.
- **AI agents (2026-12-22), with `devid mcp` over SSH:** Claude Code 2.1.355 and Codex 0.179.0, no account signed in.
  - **From npm** (`claude.cmd`, `codex.cmd`) and **from their own installers** (`claude.exe`, `codex.exe`): add, list, add again with `--allow-changes`, and remove work, and `claude mcp list` says Connected. With npm's, a Devid folder with a space in its path is kept whole.
  - **Found:** Claude Code's installer puts `claude.exe` in `~\.local\bin` and does not add that folder to PATH, so Devid called it not installed. Devid now also looks in `~/.local/bin`, after PATH, on every system. Codex's installer adds its folder itself.
  - **Found:** Codex's installer puts its folder before Devid's in the user's PATH, and `devid doctor` then said that Devid's was missing. Another folder may now come first, unless it holds one of Devid's commands, such as `php.exe`.
  - **The app's AI Agents page, with #233's build:** the owner's try over RDP passed with both agents from their own installers. With Allow changes on, `.claude.json` and Codex's `config.toml` both hold `devid.exe mcp --allow-changes`. The message that shows the command breaks `--allow-changes` at a hyphen (cosmetic, fixed in 0.25.0-rc.3).
- **Memory after the window closes (2026-12-23):** 1.2 MB, as before it was ever opened. Closing ends the app and WebView2's six processes, and the app starts again as its icon only (D-027), within 4 s. Measured over SSH on a copy of rc.2's app with a test home, closed with the message its X button sends: 1.2 MB, then 55.5 MB with the window open, then 1.2 MB. With the owner's sites it was 64 to 79 MB open.
- **The VPS lost power once** (2026-12-22, no clean shutdown). After the next boot, with nobody signed in, every check in `devid doctor` was good.
- **Left:** Windows 11's own parts (Smart App Control, the Home edition), which a server does not have.

## W6: what writing the guide found (2026-12-23)

Going through every page of the guide against the Windows code turned up places that still behaved or read as on macOS. Fixed:

- **The app joined and compared paths with `/`,** while the daemon's paths have `\` there. New project sent `C:\Users\me\Sites/shop`; "Copy path" on the Logs page answered "no log named …"; a parked folder counted 0 sites inside it; the Document root showed as a full path; the data folder's lines mixed both separators. `app.js` now uses one `SEP`, and `api.rs` compares file names.
- **"~/Sites, made and parked"** in New project kept the `\\?\` that `fs::canonicalize` puts before a drive path, which cmd.exe refuses as its folder. It goes through `paths::canonical` now, as every other path does.
- **The TUI's Open in Terminal** still answered "comes to Windows in Phase 17 W5". It opens Windows Terminal, else PowerShell 7, else Windows PowerShell, each in a window of its own.
- **The TUI said "failed (exit code: 1)" after it opened a site:** Explorer exits with 1 when it opened the URL (checked on the VPS). On Windows only a failed start counts now.
- **`devid park ~\Projects`** in Command Prompt or Windows PowerShell, which leave `~` to the program, looked for a folder named `~`. The CLI expands it on Windows, as the TUI did.
- **Share** looked for `cloudflared` in Homebrew's folders and named them in its error. On Windows it looks in the folders of Cloudflare's 64-bit and 32-bit installers, then `~\.local\bin`, `~\bin` and PATH.
- **`devid --help`** no longer says "for macOS", "LaunchAgent" or "your password"; the TUI's uninstall question names UAC.
- **Words for programs that Windows does not have.** The CLI, the TUI and the app said php-fpm where Windows runs php-cgi, "the pf redirect" where the web server has the ports itself, "LaunchAgent", `exec $SHELL`, Homebrew and nvm. What differs is a constant in `platform/` now (`FPM`, `REDIRECT`, `NODE_FROM`, `NODE_NEWER`), so Linux's TUI says "nftables" too. A self-update that skipped the elevated step says "needs an administrator", which the app recognizes as it does "needs your password".
- **`devid php ext list` left out 18 extensions,** mbstring, curl, openssl, gd, intl and pdo_mysql among them, though every site had them. The list came from `php -n -m`, and Windows' PHP loads those from DLLs that `conf.d/devid-windows.ini` names, which `-n` skips. The app's Extensions window and the MCP tool `php_extensions` read the same list, so an AI agent would have called them missing. The list now adds the DLLs.
- **Xdebug for PHP 8.6** has no Windows build yet, and turning it on said "reinstall PHP 8.6", which would not help. The error now says that there is none yet.
- **The Logs page** listed Windows' PHP log, `php85-cgi.log`, under Other and did not open it first: it looked for `php85-fpm.log`.
- **Files with Devid's own database passwords stayed in `run`** (18 on the VPS): the ones a `mongosh` or `mysqladmin` run reads, which the daemon deletes afterwards, unless Windows shuts down in between. Only the user can read them. The daemon now deletes them at its start, on every system.
- **The doctor's advice for a held port** named `devid daemon restart`, which does not exist. It now says `devid setup`, which moves the web server off a held 80 or 443 by itself and restarts the daemon. For the DNS it no longer offers another port, since the NRPT rule can only name a server, not its port. A one-off check found no other `devid …` command in the code, the README, the installers or the guide that does not exist.

Fixed for 0.25.0-rc.3, the first from a check on the VPS (2026-12-23) and the others left from W4 and W5d:

- **`ldap` refused every `ldaps://` server** with "certificate verify failed": PHP's `php_ldap.dll` trusts no certificate by itself. With ldap installed, PHP now gets `LDAPTLS_CACERT` with Devid's `cacert.pem` (the system's certificates and Devid's CA). By hand on the VPS, that variable made a bind to a public server work. It also overrides `TLS_CACERT` in OpenLDAP's own `C:\openldap\sysconf\ldap.conf`, so Devid leaves it out when that file exists, or when the user set `LDAPTLS_CACERT`, `LDAPCONF` or `LDAPRC`.

- **"[SC] CreateService FAILED 1073: The specified service already exists."** stood in the output of every elevated step after the first, though `sc config` then did the work. `sc create` now runs only when the service is missing, and `windows-setup-e2e.ps1` runs the step a second time.
- **The app's messages broke `--allow-changes` at a hyphen** where the line wrapped. Options stay whole now.

Fixed for 0.25.0-rc.4, all found by the check of rc.3 below:

- **An extension that just came did not work in the sites** until something else changed, such as a site added or the daemon restarted. The daemon restarted PHP on the spec it had run with, and that spec's environment was from before the install: the folder of imagick's DLLs was not on PATH, so no site loaded imagick, and ldap had no certificates. `devid restart php-8.5` did the same. PHP in a terminal was right each time, which hid it. PHP now restarts on a spec made at that moment (`State::restart_php`).
- **`devid php ext remove` failed with "Access is denied. (os error 5)"** while a php-cgi had the extension loaded. Its ini file was gone by then and its files were not, so Devid went on listing it as installed. PHP now stops first, as `devid update` already did, and the folder is renamed before it is deleted, so an `artisan serve` in a terminal does not stop a removal either.
- **`devid uninstall` left `bin\wp.exe` (5 MB) and said nothing.** Every command in `bin` is a hard link to one file, and Windows does not delete the last name of a program that runs, here the devid that runs uninstall. It now moves to the temporary folder first and says so, and uninstall names whatever it could not delete. CI missed it because its uninstall ran from the build folder; it runs the installed `devid.exe` now.
- **`devid doctor` called a database that still starts a problem,** for example right after a self-update: MongoDB takes about 7 s on the VPS. It now waits up to 15 s first, on every system.
- **The TUI's data folder** still read `~\.devid/data/mysql-8.4`.

Fixed after rc.4, found by its check below:

- **A command from `~\.devid\bin` got in its program's way.** Windows cannot replace a process, so `php.exe` there, a hard link to devid, starts the real PHP and waits for it.
  - **Ctrl+C ended the command at once, but not always the program.** On a query in `mysql` it gave the shell's prompt back while `mysql` went on reading from the same window, so what one typed next went to `mysql`. A PHP script that handles Ctrl+C itself did the same.
  - **Ending the command left the program running,** which kept its port and its extensions' files: `php -S` went on after its `php8.5.exe` was ended.
  - **Now** the command leaves Ctrl+C to the program, returns the program's exit code, and holds it in a job that ends with the command (`sys::win32::run_in_place`). What the program itself starts stays out of that job, so a script's background process lives on as it does without Devid.
- **An extension could not be removed a second time while an older PHP still ran:** "The directory is not empty. (os error 145)". A PHP in a terminal held the files that the first removal had put aside, and there was one name for them. Each change now takes a free name, and later ones delete what nothing uses any more. An update whose new files do not load puts them aside the same way, so the previous version comes back for certain.
- **A Laravel project's first page could come back empty.** PHP ends a page after 30 s (`max_execution_time`), and on Windows that counts waiting too, here for Defender's scans. Right after the install below, while another program was being installed on the VPS too, laravel.test answered after 32.7 s with nothing; the project's log has the same limit from the day before; and with the limit set to 1 s, a page that hit it early got a 500 with 0 bytes. A new `php.ini` on Windows now allows 60 s, as long as nginx waits. One that is there already stays as it is.
- **A unit test of the supervisor** failed once in rc.4's release build: on a busy Mac its script got SIGTERM before it had set out to ignore it. The test now waits for that.

**rc.3 on the VPS from scratch (2026-12-23),** which has 6 GB of RAM since that day. Passed:

- **Self-update** from rc.2 with rc.3's own release files: 12 s, the app included. They came from a folder on the VPS, since an rc is never the newest release.
- **`devid uninstall --purge`:** the DNS rule, the CA, the task, the service, PATH, the app and the agents' entries went; the databases stayed.
- **`install.ps1 --gui`:** 31 s, `devid doctor` "all good", no FAILED line, and none when the elevated step ran again.
- **The databases after that:** with the kept `data` folder back in place, the three engines started with the same accounts, and a Laravel project opened with its old database (27 s the first time, then 0.2 s).
- **`devid park ~\Projects`** in PowerShell and in Command Prompt.
- **A site and its subdomain** over HTTPS and HTTP/2 in Edge 159, Chrome 159 and Firefox 162, each with a new profile and no certificate warning.
- **ldap in a terminal** to a public `ldaps://` server without any setting; with an `ldap.conf` of the user's own, that file decides.
- **The TUI's** pages and menus over SSH.
- **A reboot:** the databases stopped in 5.5 s, and Devid served the sites again 12 s into the boot, with nobody signed in.
- **Earlier that day, with rc.2 and PHP 8.5:** imagick draws text and SVG text with Windows' own fonts (143 found). mongodb uses OpenSSL with Windows' certificate store, so it trusts public servers and Devid's own `.test` certificates, and refuses an unknown CA. After two stops of the VPS without a clean shutdown, Devid came back by itself.

**Share was half checked:** Devid found the `cloudflared` of Cloudflare's own installer, which got an address and connected ("Registered tunnel connection"), but no page opened through a link within 100 s (error 1016 at Cloudflare's edge). After a few links in a row Cloudflare also answered 429. rc.4's check below found why.

**rc.4 on the VPS (2026-12-23).** Passed:

- **Self-update** from rc.3 with rc.4's own release files: 16 s. `devid doctor` right after it waited for the databases that still started and said "all good".
- **Extensions in a site:** imagick, ldap and mongodb worked in hello.test right after one `devid php ext install`, and went while a php-cgi and a PHP in a terminal had them loaded.
- **`devid uninstall --purge`** by the installed `devid.exe`: 9 s. Only `~\.devid\data` was left, and the running exe in the temporary folder.
- **`install.ps1 --gui`** from the published release: 30 s, "all good". The three databases started on the kept data with the same accounts, and the files on the release page are the ones CI built and scanned.
- **Share:** a page opened through a link 332 s after Devid printed it, over HTTP/2 with a valid certificate, and `--stop` ended it. Since about 2026-12-15, Cloudflare puts a new `trycloudflare.com` address in its DNS only minutes after it gives it out ([cloudflare/cloudflared#1835](https://github.com/cloudflare/cloudflared/issues/1835)). The guide's Share section says so.
- **The TUI's** Databases page shows `~\.devid\data\mysql-8.4`.

**Left for the owner over RDP:**

- In the app: New project's path and "Open in Terminal", "Copy path" and the PHP log on the Logs page, the Extensions window.
- In the TUI: opening a site, Open in Terminal.

Windows' own curl 8.8.0 on that VPS (build 26100.1742, no updates) exits 43 on every ECDSA certificate when `-w` is given, github.com's as well as Devid's. Checks there leave `-w` out.

## 0.25.0 (2026-12-24)

- **#240's Windows build on the VPS, before the merge.** All of it passed:
  - Ctrl+C on a query in `mysql` and `psql` cancels it, and both stay open. A PHP script that handles Ctrl+C itself finishes before the prompt is back, with its own exit code.
  - Ending `php8.5.exe -S` ends the PHP behind it and frees its port, and so does `devid cmd stop`. What a PHP script leaves in the background goes on.
  - imagick went and came twice while a PHP in a terminal held its files, and nothing of it was left at the end.
  - A page had 60 s with the new line in `php.ini`.
- **Released:** the owner merged #240 (main f62ca92) and published `v0.25.0`. Release run 51466208254 passed every job on its first attempt: both macOS builds, Linux, Windows with Defender's scan, `arch-e2e` and publish.
- **Published:** `devid-v0.25.0` in devid-binaries has been GitHub's Latest since 2026-12-23 23:58 UTC (24 December in Indonesia), with 12 files. The ten that `checksums.txt` lists match GitHub's digests. `devid-latest` carries the release, for the first time with `install.ps1`, `devid-windows-x86_64.exe` and `Devid-windows-x86_64.zip`.
- **The released 0.25.0 on the VPS:**
  - **Self-update from rc.4**, as a user's PC gets it: 13 s, `devid doctor` "all good", the sites answer, and Defender reports nothing. `devid.exe` and the app are the release's files, by their checksums.
  - **The guide's command,** `install.ps1` with `--gui`, over that install: 10 s, "all good".
  - **The guide's Windows page,** 18 statements checked by a script: what setup changes, the ports, PHP, the extension catalog, the names. All hold.
- **The first try of that self-update failed,** with "daemon did not start; see …\daemon.log" and exit code 1. The new files were in place and every site was down.
  - **Why:** Windows had locked the Administrator account one second after the new files came, since bots on the internet guess that server's RDP password. The security log has the lockout (event 4740, 15:59:25). Windows starts no task as a locked account: `daemon.log` shows no new start, and the five-minute runs at 16:00 and 16:05 were missed too. SSH was refused as well.
  - **It came back by itself:** the lockout ended after 10 minutes, and the task's five-minute trigger started the new daemon 36 s later. `devid doctor` said all good. The app stayed on rc.4, since setup had stopped before it.
  - **Not fixed in 0.25.0:** the message names a log that says nothing about it, and setup could start the daemon itself when Task Scheduler does not. A PC that nobody attacks meets this only after ten wrong passwords in ten minutes.
  - **Fixed in 0.25.1** (2026-12-24, PR #242; D-068's amendment of that day has the design):
    - When no daemon answers 15 s after setup asked for the task, setup starts one itself, says why, and goes on with its other steps. So it does after the UAC step.
    - When that fails too, the error names the cause, such as the locked account, and what kept the daemon from starting.
    - `self-update` runs the new version's `setup`, so the first update to that version has it already.
  - **Checked on CI's Windows Server 2025 runner** (run 51487319793, d7fd216). `scripts/windows-setup-e2e.ps1` locks the runner's own account with wrong passwords, as the bots did here. Then:
    - `self-update`, in a job like an SSH session's, names the lock and ends with exit code 0, and the site answers. The elevated step does the same.
    - The preshutdown signal stops that daemon as cleanly as the task's.
    - `devid setup` in a job that lets nothing leave it ends with exit code 1 and both reasons: the lock, and "Access is denied".
    - Once the account is unlocked, the task's time trigger starts the daemon again. The script has it fire every minute instead of every five.
  - **What Task Scheduler says of the lock:** nothing. It took the request to run the task, and the task's last result still read 0 afterwards. Only the account's lockout state tells.
  - **0.25.1 on the VPS (2026-12-24):** the owner published it the same day (run 51513224541, every job green). `devid self-update` from 0.25.0 ended with exit code 0 after 21 s, and the site was away for 7.7 s of them. `devid doctor` said "all good". The three databases, the settings and the agents' entries were as before, `devid.exe` matched the release's checksum, the app was 0.25.1, and Defender reported nothing. No lockout fell into it, so Task Scheduler started the daemon as usual, and setup's own start is still proven on CI only.
  - **The shutdown service's copy** of `devid.exe` was still rc.4's after these two self-updates. That is harmless, since the signal it gives has not changed (D-068, "Costs").
  - **Not checked:** a real sign-out or shutdown of a PC whose daemon setup had started this way, which CI cannot do, and any of this from a terminal on a Windows 11 desktop.
- **The guide:** devid-site#29 was merged on 2026-12-24 and has been live since 00:38 UTC, with `/docs/windows` and `/id/docs/windows`, Windows on the other pages, the roadmap's 0.25 entry and the landing page's Windows tab. All 56 pages answer, none of their 1,875 internal links is broken, and the install scripts they name are the release's.
- **Not checked:** the app's changes since the owner's last try, which nobody has used by hand yet ("Left for the owner over RDP" above), the app on Windows 11 itself, since only the CLI ran there (W1's VM), Windows 11 Home, projects on a Dev Drive, and a PC in daily use.
- **Open, the owner's calls:** signing `devid.exe`, without which Smart App Control blocks it, and one Devid user per PC.
- **Ideas for later:** `opcache.file_cache` and reading a site's scripts ahead of PHP, against the slow first page (see "W5d so far").

## W3 in steps (2026-12-01)

W3 is the largest milestone, so it lands as five pull requests. Each one keeps CI green, its `windows` job included.

| Step | What | Done when |
|---|---|---|
| W3a | **The build:** the daemon and the CLI compile on Windows. The calls that differ between Unix and Windows move behind `sys`, with a Unix and a Windows side: signals, how a child starts, the daemon's socket, file modes and links, the account's home and login shell, and curl. `platform/windows.rs` holds the platform functions, which the steps below fill. | CI's `windows` job passes clippy and the unit tests. The integration tests stay Unix-only, since their stand-ins are shell scripts. |
| W3b | **The daemon runs:** the named pipe; child processes in a job object, started with `DETACHED_PROCESS`; each server's own stop command; `cmd /c` for user commands; the logon task. The integration tests' stand-ins become programs that run on Windows too. Three pull requests: the daemon's side first (the pipe, its job, Ctrl+C), then the processes (each server's stop command, user commands in jobs of their own, the logon task), then the integration tests' stand-ins. | `devid daemon run` answers the CLI on a runner, and the integration tests run on Windows. |
| W3c | **PHP and the web servers:** the php-cgi pool (way (a)); nginx's and Caddy's configs with forward slashes (the paths' slashes came with W3b's tests); the wake port; on-demand's TCP table. Three pull requests: PHP and the web servers first, then catalog extensions and new projects, then on-demand dev servers. | A site's PHP answers through nginx and through Caddy on a runner. |
| W3d | **The elevated step and the user's side:** the NRPT rule; the CA in the machine's Root store, with its CRL; `devid helper` under UAC; PATH in the registry; the shims as hard links named `php.exe` and the rest; `devid doctor`'s checks. Two pull requests: the user's side first (PATH, the shims), then the elevated step (NRPT, the CA, UAC, Windows' ports, the doctor). | `devid setup` and `devid uninstall` work on a runner. |
| W3e | **End to end:** `scripts/windows-e2e.ps1` in CI, which W4 extends. | W3's "Done when" (see "Milestones"). |

From W3b's first pull request, the daemon runs on Windows and answers on its named pipe. Since the second, each server stops through its own command and each user command runs in a job of its own ("W3b's processes"). Since the third, the integration tests run on Windows too, except for those whose subject a later step brings ("W3b's tests"). Setup stops at `platform::prerequisites` until W3d. Nobody can run a Devid build on Windows before W4 makes one.

### W3b's processes (2026-12-01)

The second pull request settles these:

- **Stopping a server.** Windows has no signals, so the supervisor runs each server's own stop command (`supervisor::StopCommand`) where Unix sends a signal:
  - **nginx:** `nginx -s quit`, with the same `-e`, `-p` and `-c` that it runs with.
  - **MySQL:** `mysqladmin shutdown` as Devid's account. The password goes through an option file that only the user can read.
  - **PostgreSQL:** `pg_ctl stop -m fast -W`.
  - **MongoDB:** its `shutdown` command through mongosh, as Devid's administrator. `mongod --shutdown` does not exist on Windows.
  - Before Devid's account exists, MySQL's `root` has no password, and MongoDB's localhost exception lets the command in.
  - **Caddy and Mailpit** end at once. `caddy stop` needs the admin API, which is off, and neither keeps anything to flush.
  - **How a stop runs:** the command runs on its own thread and again every 5 s, in case the server could not take it yet, such as a database still starting up. The supervisor ends the server once its stop timeout passes.
- **User commands:**
  - Each runs as `cmd.exe /d /s /c "<run>"`, as npm runs a script.
  - It starts suspended, with a console but no window. A console program started by a process without a console would open a console window of its own, and npm starts `cmd.exe` and node. The cost is one `conhost.exe` per command.
  - A job of its own, nested in the daemon's, holds it and everything it starts. A stop ends that job at once.
  - Its environment is the user's, from `CreateEnvironmentBlock`.
- **The tools the daemon runs for a database** (`mysqladmin`, `psql`, mongosh, `initdb`) start without a console. W3c does the same for the web servers' config checks.
- **The logon task:**
  - It runs `devid daemon run` as the user at logon, from XML that `schtasks /Create` registers.
  - It has no time limit and no stop on battery.
  - It runs at priority 4. Task Scheduler's default, 7, lowers CPU, I/O and memory priority, as launchd's `ProcessType` Background did.
  - A stop asks the daemon over its pipe and waits for it to exit before `schtasks /End`, which would end it and its databases at once.
  - It serves Devid's default home only, since a task cannot set `DEVID_HOME`.
  - A daemon started without a console prints to `log\daemon.log`.
- **Still open on the VM:**
  - Whether a server's own console children open windows, such as PostgreSQL's backends, which a postmaster without a console starts. If they do, services get a console without a window too, as user commands do.
  - The logon task's console window, its restart after a crash, and what happens at sign-out (question 7).

### W3b's tests (2026-12-01)

The third pull request brings the integration tests to Windows:

- **The stand-in:** on Unix the stand-ins stay shell scripts, which the daemon stops and reloads with signals. On Windows they are copies of one program, `tests/common/stand_in.rs`:
  - `tests/common` builds it with rustc, without cargo, so no build lock is in the way, once for each version of its source;
  - each copy carries its role and settings after its code;
  - it plays nginx, Caddy, httpd, php and php-fpm, Mailpit, cloudflared, and MySQL, PostgreSQL and MongoDB with their tools;
  - a server's own stop command reaches the running copy: `nginx -s quit` through a file, `mysqladmin shutdown`, `pg_ctl stop` and mongosh's `shutdownServer` as a line on its port.
- **The test files now on Windows:** `daemon`, `commands`, `services`, `servers`, `login`, `output`, `mail`, `db` and `mcp`. Where Windows behaves differently, the test says how and checks that:
  - a user command is a cmd.exe line, and its stop is immediate, since no Ctrl+C reaches it;
  - a crashed daemon's job ends its commands;
  - Apache is refused;
  - there are no Unix sockets.
- **Still Unix-only, each named after the step that brings it:**
  - `sites`, `php`, `ext`, `new` and `releases`: W3c, PHP on Windows; `releases` also needs W4;
  - `shim`, `terminal` and `system`: W3d;
  - `self_update`: W4.
  - Two tests stay Unix-only for good: a broken login shell, and an agent killed with SIGKILL through a fifo. The test that adds Devid to `claude` and `codex` waits for W5.
- **Updates on Windows:**
  - Windows cannot replace a running program's file, so `mail` and `db` skipped their update step there. W4 handled that for every update; see "W4's updates".
- **Found on the way, and fixed:**
  - **Paths:** `fs::canonicalize` gives `\\?\C:\…` on Windows. cmd.exe refuses that as a working folder, and it would end up in configs. `paths::canonical` drops the prefix; the CLI and the MCP tools resolve folders with it.
  - **User commands:**
    - They get the daemon's `DEVID_HOME`, which Windows' user environment lacks. Without it, their `php` would reach the default home.
    - Share runs cloudflared with a cmd.exe line on Windows, where `exec '…'` means nothing.
  - **Databases:** on Windows they listen on TCP only, with no socket and no socket to wait for (`db::socket_fits`). MySQL's `--socket` names a pipe there, which stays off.
  - **tar:** releases unpack with Windows' own bsdtar, by its full path. A GNU tar earlier on PATH would take `C:` for a host.
  - **Web server configs:** a Windows path's backslashes are written as `/`, which nginx and Caddy read there too. A quoted `\` starts an escape in nginx, so every path was refused and rendering a config panicked. This is W3c's first piece, since every test that installs a web server renders one. The configs' unit tests stay marked for W3c.
  - **Site addresses:** with no redirect on Windows, they drop their port only when the web server listens on 80 and 443 itself. Before, `redirect_installed` was always true there.
  - **The TUI's `~`** is the user's home on Windows too.
  - **Unit tests:** the database and Mailpit spec tests, and the TUI's `~` tests, which W3a had marked for W3b, now run on Windows.

### W3c's PHP (2026-12-01)

The first of W3c's pull requests: PHP answers through nginx and through Caddy on Windows.

- **The build:** the PHP project's folder, as it is, in `php\<version>\`, with Devid's `modules\php_xdebug.dll` and `php_pcov.dll`. `devid php install --from` takes such a folder, as a release's archive will hold one (W2's `windows-runtime.py`).
- **Extensions:** `conf.d\devid-windows.ini`, which Devid owns, sets `extension_dir` and turns on each of Devid's extensions that the build has as a DLL. php.ini stays the owner's, and its paths are quoted with forward slashes.
- **The pool** (`daemon::phpcgi`) is way (a) from W1:
  - **Where it runs:** the supervisor runs it as `devid daemon php-pool <version>`, a process of Devid's own binary, where php-fpm runs elsewhere.
  - **What it does:** it holds `127.0.0.1:9083` to `:9086`. When a connection waits, it starts php-cgi with the listening socket as its standard input. It starts more while every one is busy, up to 4, and ends them all after 10 s with no connection.
  - **Busy:** the established connections on the port, from the TCP table.
  - **Ending:** a kill-on-close job ends its php-cgi with it.
- **The web servers:**
  - nginx and Caddy reach PHP on `127.0.0.1:<port>`.
  - nginx reloads with `nginx -s reload`.
  - Their config checks start with no console.
  - The configs' unit tests run on Windows, apart from on-demand sites, whose wake port is W3c's third part.
- **PHP's CA bundle:** the Root store's certificates plus the Devid CA. Windows fetches some public roots only when a check first needs them, so a root it has never fetched is missing from the bundle. W3d's `devid doctor` may need to say so.
- **Tests:**
  - **Integration:** `php` and `sites` run on Windows. The stand-ins are `php.exe` and a `php-cgi.exe` that accepts on the socket it is given, and a new test checks the pool's on-demand start, growth and idle stop.
  - **Two tests stay Unix-only:** a stop during php-fpm's startup, and SIGTERM.
  - **Test ports:** each test daemon gets a port base of its own (`DEVID_PORT_BASE`, which W3c's third part named so; the wake endpoint shares it), and a short idle time (`DEVID_PHP_IDLE`) where a test needs one.
- **CI's `windows-e2e` job:** the real thing on a runner, with no setup (W3d) and PHP, nginx and Caddy from upstream.
  - PHP 8.5 answers through nginx over HTTP and HTTPS, with Devid's extensions, and makes an HTTPS request with the CA bundle.
  - 4 requests at once take several php-cgi, which stop when idle.
  - A new site is served after `nginx -s reload`.
  - PHP answers through Caddy too.
  - Nothing is left running after the daemon stops.
- **Next in W3c:**
  - catalog extensions and `devid new` (the `ext` and `new` tests);
  - on-demand dev servers: the wake port and the TCP table.

### W3c's extensions and new projects (2026-12-01)

The second of W3c's pull requests: catalog extensions and `devid new`'s PHP templates on Windows.

- **Catalog extensions** (`phpext.rs`), as devid-binaries' `windows-runtime.py` packs them:
  - **The archive** holds `php_<name>.dll`, with any DLLs it needs beside it, which ext.json's `dlls` lists.
  - **PATH:** Windows looks for a DLL's own DLLs beside the program and on PATH, not beside the DLL. So `php::env` puts the folders of the extensions that bring DLLs before PATH, for php-cgi through the pool, the command-line PHP, the extension checks and `devid new` (`phpext::dll_dirs`).
  - **The PHP API** that an archive must match comes from phpinfo's "PHP API" line, which `windows-runtime.py` records. Windows' `PHP_EXTENSION_DIR` has no number.
  - **The ini** names the DLL by its path, quoted with forward slashes.
  - **One environment:** php.exe, php-cgi, the shim, `devid new` and the extension checks all take PHP's environment from `php::env`.
- **`devid new`** (`newproject.rs`):
  - npm and npx run as `npm.cmd` and `npx.cmd`.
  - A Node template's dev command reads `%PORT%`, which cmd.exe expands.
  - A failed step names `php.exe` as `php`, so the message says which of Composer, WP-CLI or artisan failed.
- **Tests:**
  - **`ext` on Windows:** a fake release with a `php.exe` that answers `-m` from conf.d, as the Unix fakes do. The check that imagick's variable reaches the pool and the shim stays Unix-only until W3d brings the shims.
  - **`new`'s PHP templates on Windows:** the stand-in `php.exe` plays Composer and artisan.
  - **Still Unix-only:** the Laravel starter kit check (the runner's real Node would run real npm) and the Node templates. Both wait for W3c's third part, with on-demand dev servers.
- **Not checked yet:** a real catalog DLL on Windows. That waits for a runtime release with Windows builds (W2), as the PHP and nginx downloads in `windows-e2e` do.

### W3c's on-demand dev servers (2026-12-01)

The third of W3c's pull requests: on-demand dev servers (D-054) on Windows, and with them the rest of `devid new`'s tests.

- **The wake endpoint:**
  - It is `127.0.0.1:9080`, since nginx for Windows has no Unix sockets. The port comes from `ports::own_port`, which the PHP pool's 9083 to 9086 now share; tests give each daemon its own base in `DEVID_PORT_BASE`.
  - It is fixed, because nginx's and Caddy's configs name it before the daemon first listens.
  - `run\wake.sock` holds the address once the daemon listens.
  - The reading of a wake request no longer depends on the kind of stream, so the Unix socket and TCP share it, and its tests run on every system over TCP.
  - **The cost:** any local user can reach the port, where only the owner can open the Unix socket. A wake request only starts a command the owner saved for an on-demand site.
- **The open-connection check:** the TCP table, now IPv4 and IPv6, matched with the processes in the command's job (`sys::group_established`), as libproc and `/proc` serve it elsewhere.
- **Tests:**
  - **Unit tests:** nginx's and Caddy's on-demand configs, and the wake request's reading, run on Windows. Windows' own tests check that both tables name each connection's process, and that a dev server in a command's job (PowerShell listening) is seen while a connection is open and not after.
  - **`new`'s Node templates on Windows:** fakes in `<DEVID_HOME>\bin`, a `node.exe` stand-in and `npm.cmd`/`npx.cmd` batch files that start a stand-in, as npm is a batch file there.
  - **Still Unix-only:** the Laravel starter kit check in the PHP templates test, which has no fake Node, while the runner's real Node would run real npm.
  - **`windows-e2e`:** an on-demand site's first request wakes its dev server, the runner's own Node, through nginx. After a stop it wakes again through Caddy.
- **W3c is done with this:** PHP answers through nginx and through Caddy on a runner, and so does an on-demand dev server.

### W3d's user side (2026-12-02)

The first of W3d's pull requests: what setup does on Windows without admin rights.

- **PATH** (`install::set_on_path`): Devid's bin goes first in the user's `Path` in the registry (`HKCU\Environment`), kept `REG_EXPAND_SZ` with its `%VAR%`s as they are, and Devid then broadcasts `WM_SETTINGCHANGE`, so new terminals get it. Entries compare without case and without a trailing `\`, and `devid path off` and uninstall take it out without touching the rest.
  - **Where it shows:** Devid lists `HKCU\Environment\Path` where it lists startup files elsewhere (`install::REGISTRY_PATH`). Setup, uninstall, `devid path`, the doctor and the app's Add to PATH need no Windows code of their own.
  - **A limit:** Windows puts the machine's `Path` before the user's, so a PHP on the machine's `Path` still comes first; the doctor's "php on PATH is Devid's shim" check says so.
- **The shims** (`install::install_binary`): hard links to `bin\devid.exe` named `php.exe`, `composer.exe`, `php8.5.exe` and the rest, the database clients too. The shim finds its name without `.exe`.
  - **Replacing a running program:** Windows cannot delete or overwrite a program while it runs, but it can rename it. An install moves `devid.exe` and each shim aside (`<name>.old`, or `<name>.old-<n>` while an older one still runs) before it puts the new one in place, and deletes what is aside once nothing runs it. W4's self-update builds on this.
- **The doctor** looks for `<name>.exe` on PATH on Windows.
- **Tests:**
  - **`shim` on Windows:** a copy of devid named `php.exe` picks the site's PHP. It is a copy because the tests' binary and their temporary folder may be on different drives, where no hard link reaches. Setup's and uninstall's dry runs name the logon task and the registry's PATH.
  - **`terminal` on Windows:** a new test runs the app's button and `devid path` against a registry value of its own (`DEVID_PATH_VALUE`), never the real `Path`. The startup-file tests stay Unix's.
  - **Unit tests:** the PATH edit (on every system) and the shims as hard links, on Windows too.
- **Next in W3d:** the elevated step under UAC (the NRPT rule, the CA in the machine's Root store with its CRL), Windows' own ports (53, 80 and 443) and the doctor's Windows checks; `system` waits for it.

### W3d's elevated step (2026-12-02)

The second of W3d's pull requests: the part of setup that needs an administrator, Windows' own ports, and the doctor's Windows checks.

- **UAC** (`sys::run_elevated`): `devid helper install` and `uninstall` start `devid helper apply` as an administrator through `ShellExecuteEx` with `runas`, with no window, and wait for it. Where the user already is one, as on CI's runner, it runs at once in the same console.
  - **Its output:** the elevated process has no console of the user's, so it reports through a pipe in the run folder (`--report`), which only the user can open. The caller prints each line as it comes, the step's command output and its error included.
  - **Its values** come on its command line, as with sudo: UAC starts it with the user's own environment, not the caller's.
  - A declined prompt is an error that says so.
- **The steps** (`platform::windows`):
  - **The CA:** an earlier Devid CA leaves the machine's Root store (PowerShell, by its name), and `certutil -addstore Root` adds the current one.
  - **The NRPT rule:** Devid's earlier rule goes (by its comment, `Devid`), `Add-DnsClientNrptRule -Namespace .<tld> -NameServers 127.0.0.1` adds the new one, and `Clear-DnsClientCache` empties the cache.
  - **Uninstall** removes the rule and the CA by the same marks.
- **Status, without admin rights:** the rule from the registry (`DnsPolicyConfig` under `Dnscache\Parameters`), the CA from the machine's Root store, opened read-only. Setup skips the step when both are in place.
- **Windows' ports:**
  - **The defaults** there are 80, 443 and 53 (`config.rs`). The web server listens on them itself, as the user, and an NRPT rule names no port.
  - **A port another program holds:** before setup starts the daemon, a web port of 80 or 443 that another program holds moves to 8088 or 8443 (`platform::free_web_ports`), so HTTPS stays on 443 when only HTTP.sys holds 80. Setup names the holder and says how to set the port back.
  - **Who holds a port** comes from the TCP and UDP tables (`sys::port_holders`), and `ports::holder` uses them on Windows. Pid 4 is named as HTTP.sys, which IIS and Windows' other services listen through.
- **The CRL:** each Windows leaf names `http://127.0.0.1:9081/devid-ca.crl` (`ca::crl_url`), and the daemon serves it there (`ca::serve_crl`). It is empty, signed at each request, and good for 7 days, which Windows caches. So Windows' own curl.exe accepts Devid's sites with its default revocation check, as browsers do.
- **The doctor on Windows** (`os_checks`):
  - **The NRPT rules in effect** send `.<tld>` to 127.0.0.1: a domain's Group Policy rules, once there are any, replace the local ones, and the fix then says to ask its administrator;
  - **Devid's DNS** is on 53;
  - **The web server's and the DNS's ports** are free for Devid, or held by its own programs; otherwise the check names who holds each.
- **Not done, and why:**
  - **`::1` when `127.0.0.1:53` is taken:** the doctor names the holder of 53 instead. No runner or user has shown a holder on loopback yet; W1 found ICS on its own address only.
  - **DNS over TCP:** Devid's answers are always far under 512 bytes, so no client falls back to TCP.
- **Tests:**
  - **Unit tests:** the steps and their order, the rules in effect with and without Group Policy, the port moves, and the CRL with a leaf that names it, which openssl verifies.
  - **On CI's runner only,** as an administrator: the steps for real, with a TLD of the test's own, twice, then uninstall, checking the registry and the Root store each time; and `run_elevated` with PowerShell reporting through the pipe. The tables name the process that holds a TCP or UDP port.
  - **`system` on Windows:** the DNS over UDP and the dry runs. The check that `helper apply` refuses to run without root stays Unix-only: the runner is an administrator.
  - **`windows-e2e`:** with its DNS on 53, `devid helper install`; `blog.test` and `acme.blog.test` resolve through the rule while `github.com` keeps its route; Windows' own curl.exe reaches `https://blog.test:8443/` by name with no `-k`; the doctor's checks pass; `devid helper uninstall` leaves no rule, no CA and no `.test` name.

### W3e: setup and uninstall end to end (2026-12-03)

CI's `windows-setup` job runs `scripts/windows-setup-e2e.ps1` on a runner, which is an administrator without UAC prompts. Where `windows-e2e` runs the daemon in a test home, this one runs Devid as a user would, in the default home:

- **`devid setup --no-php --no-server`:**
  - installs `devid.exe` and its shims;
  - puts Devid's bin first in the user's `Path` in the registry;
  - registers and starts the logon task;
  - runs the elevated step (the NRPT rule, the CA in the machine's Root store).
  - HTTP.sys holds port 80 on the runner, so setup moves HTTP to 8088 and keeps HTTPS on 443; the script checks that it says so and writes it to `config.toml`.
- **PHP 8.5 and nginx** from upstream, as in `windows-e2e`, until a runtime release carries Windows builds (W2, W4). Then a site, `shop`.
- **By name, with every check on:**
  - `shop.test` and `acme.shop.test` resolve through the rule.
  - Windows' own curl.exe gets both over HTTPS on 443, with Schannel's revocation check through Devid's CRL, and `http://shop.test:8088/`.
  - Headless Chrome and Edge get both pages too.
- **The doctor,** with a new terminal's PATH, passes its Windows checks: the logon task, the DNS on 53, the NRPT rules in effect, the CA, the ports, and `devid` on PATH.
- **`devid uninstall --purge`** must put back what setup changed: no home, no logon task, no NRPT rule, no CA, the user's `Path` as it was, no `.test` name, and nothing of Devid's running.

With it, W3's "Done when" holds on a runner. The VM's questions (UAC's prompt as a standard user, the logon task after a reboot, the firewall, WSL) wait for the owner's Windows 11 VM.

### W4's install (2026-12-13)

- **`install.ps1`,** beside `install.sh` in every devid release, does on Windows what `install.sh` does elsewhere: it fetches `devid-windows-x86_64.exe` and `checksums.txt`, checks the SHA-256, puts the program at `%USERPROFILE%\.devid\bin\devid.exe` and runs `devid setup`, which asks for administrator rights once (UAC). It needs none itself.
  - It runs in Windows PowerShell 5.1 and in PowerShell 7: `irm <url> | iex`, or `& ([scriptblock]::Create((irm <url>))) <setup options>` to pass options to setup. `DEVID_VERSION` picks a release, `DEVID_NO_SETUP` stops before setup, and `DEVID_RELEASE_BASE` points at another release, as for `install.sh`.
  - Piped to `iex`, it runs in the caller's session, so it never calls `exit`, which would close the window, and keeps its variables in a script block.
  - Over an older devid that is running, as a daemon is, it moves `devid.exe` aside under the names setup uses (`devid.exe.old`, `.old-<n>`), and setup deletes them once nothing runs them.
  - It refuses a 32-bit or Arm PC (Devid on Windows is x64 only) and any URL but https, or file for the tests. PowerShell 5.1 gets TLS 1.2 and no progress bar, which slows its downloads.
- **`scripts/windows-install-e2e.ps1`** installs the optimized `devid.exe` from a release on disk, in both PowerShells: `irm | iex` leaves no variables, `DEVID_VERSION` picks a tag, a wrong checksum stops it with the session still running and `devid.exe` untouched, an update while the daemon runs moves the running program aside, and an http URL is refused. CI's `windows-release` job runs it.
- **`release.yml`'s `build-windows` job** builds `devid-windows-x86_64.exe` on `windows-2025`, runs the tests, checks that it imports no Visual C++ runtime and carries the console policy, then runs `windows-e2e.ps1` and `windows-install-e2e.ps1` on it. `publish` waits for it and adds the program and `install.ps1` to the release and to `checksums.txt`. Its smoke test takes PHP and the web servers from upstream until the runtime release's Windows PHP carries the Visual C++ DLLs (devid-binaries#31).
- **Self-update on Windows** needed no new code: it downloads `devid-windows-x86_64.exe` (`platform::DEVID_ASSET`), checks it, and runs its `setup`, which moves the running `devid.exe` aside, puts itself in place and restarts the logon task's daemon from it. `tests/self_update.rs` now runs on Windows too, with the stand-in as the released devid, and `windows-setup-e2e.ps1` runs a real `devid self-update` while the daemon runs: a release on disk holds the same build labelled 99.0.0, `devid.exe` becomes a new file (its NTFS file ID changes; setup deletes the old one at its end once nothing runs it), the old daemon stops, a daemon from the new file starts, and the site still answers.
- **W4's updates (2026-12-14):** `devid update`, and installing again over what is installed, put new files in place through `Supervisor::replace`. Windows can neither replace nor rename a running program's file or a folder it runs from, so there the service stops first and starts again once the files are in place, whether that worked or not; on macOS and Linux it keeps running until the files are in place, as before. It covers PHP (its php-cgi pool), nginx and Caddy, Mailpit, and the database series in use. Changing a catalog extension also stops that version's php-cgi on Windows, since php-cgi holds its DLL. The update steps in `tests/mail.rs` and `tests/db.rs` now run on Windows, and so does `tests/releases.rs`, with the stand-in as PHP and nginx; a unit test checks that the service is stopped while its files change on Windows only.
- **W4's end to end (2026-12-14):** `scripts/windows-e2e.ps1` also turns Mail on from the runtime release, sends a message with PHP's `mail()` and finds it in the inbox; starts MySQL from the database release and reaches it through PDO with `devid db env`'s account, while `devid db start postgresql` refuses, as it must on the runner (see below); and runs `devid new laravel`, which fetches Composer and makes a project that nginx serves. At the end MySQL stops with the daemon, and at sign-out before `WM_ENDSESSION` returns.
  - **Found and fixed:** PHP's `mail()` did not reach Mail on Windows. Devid's `sendmail_path` quotes Mailpit's path with `'`, which cmd.exe, which PHP runs it through on Windows, does not read. On Windows `devid-mail.ini` now sets `SMTP` and `smtp_port` instead, so PHP's own SMTP client sends to Mailpit.
  - **Found:** PostgreSQL refuses to run with an administrator's token ("Execution of PostgreSQL by a user with administrative permissions is not permitted"); pg_ctl gets around that with a restricted token, but Devid runs `postgres.exe` itself. The logon task's daemon has the user's normal token, so this hits a daemon started from an elevated terminal, the built-in Administrator, and administrators with UAC off, as on GitHub's runners. For now `devid db start postgresql` refuses there at once and says why, and `status` and `doctor` give the same reason for a PostgreSQL that fails that way. Starting it with a restricted token, as pg_ctl does, is the next step; it would also let CI run the real PostgreSQL. Done the next day (below).
  - **Found and fixed:** Devid looked for a database's programs without `.exe` (`bin/mysqld`), so it refused the real Windows archives as "not a MySQL build". Starting them worked because Windows adds `.exe` to a program without an extension, and the tests' stand-ins had no extension either. `db::bin` and mongosh's path now name `mysqld.exe` and the others on Windows, and the stand-ins have that name, as in the archives.
- **W4's PostgreSQL with a restricted token (2026-12-15):** the supervisor starts PostgreSQL on Windows as pg_ctl does (`src/common/restricted_token.c`): with a restricted copy of the daemon's token, in which the Administrators and Power Users groups only deny and no privilege is left but `SeChangeNotifyPrivilege`, and with the user added to the token's default DACL, since an elevated token's default DACL grants the Administrators group, which PostgreSQL then could not use for its own shared memory and backends. It does so always, as pg_ctl does, not only when the daemon is elevated; for a daemon with the user's normal token nothing changes. `Spec::restricted` asks for it, and only PostgreSQL's spec sets it. The child is created with `CreateProcessAsUserW`, inherits only copies of `NUL` and its log, and joins the daemon's job as every child does. `devid db start postgresql` no longer refuses an elevated daemon (the refusal of 2026-12-14 is gone, and with it `DEVID_POSTGRES_AS_ADMIN`). `windows-e2e.ps1` now runs PostgreSQL 18 from the database release on the runner, whose daemon is an administrator's, reaches it through PDO, and waits for it at sign-out too; the CLI tests' stand-in PostgreSQL runs restricted, and a unit test checks on the runner that a restricted service has no administrator's rights (`net session`) while another one does.
- **W4's on demand end to end (2026-12-18):** besides the first request through nginx and Caddy (W3c), `windows-e2e.ps1` checks what `smoke.sh` checks on macOS and Linux: `devid cmd` and the command's log say a request started it; with `--idle 1` the idle check finds no open connection in the TCP table of the command's job and stops the dev server within 150 s, and the next request wakes it; a page load to a command still starting after 5 s gets the Starting page (503) with its log, and a command that exits gets its exit code and log (500).
- **W4's sign-out on the VM (2026-12-18):** with MySQL 8.4 and PostgreSQL 18 from the database release running under the logon task's daemon, a sign-out ended both without a shutdown: after `WTSLogoffSession` and after a plain `shutdown /l` from the user's own session, the daemon logged its stop, php-cgi exited with 0x40010004 (ended by Windows), MySQL's log had no "Shutdown complete", and everything was gone within 3 to 5 s. Windows goes through a session's processes from the highest shutdown level down and ends one without a window or a console when its turn comes; php-cgi and the databases had the default level, as did the daemon, so they could go before its hidden window heard of the sign-out. Two changes:
  - **The shutdown level:** the daemon takes 0x3FF (`SetProcessShutdownParameters`), the top of the range for applications that end first. With it alone, Windows logged "devid.exe is delaying system shutdown after 5046 milliseconds", and the databases still ended without a shutdown: neither logged that `pg_ctl stop` or `mysqladmin shutdown` reached it, though both stop cleanly in 1.6 and 3.1 s at any other time.
  - **A stop without a new process:** the daemon now asks a database to stop the way its own tools do, from inside its own process: MySQL through the event `mysqld<pid>_shutdown` that its monitor process waits on (shut down cleanly in 1.9 s on the VM), PostgreSQL through `\\.\pipe\pgsignal_<pid>` with SIGINT, a fast shutdown, as `pg_ctl stop -m fast` sends it (2.7 s, cluster state "shut down"). `mysqladmin` and `pg_ctl` stay as the fallback, and MongoDB, which has neither, keeps mongosh.
  - `windows-e2e` cannot show this, since it sends the messages to the window itself: unit tests check the level, the event and the pipe, and the VM checks the sign-out.
- **W4's console windows (2026-12-18):** on the VM's desktop, empty Windows Terminal windows titled `C:\Users\…\.devid\db\…` kept opening: about 70 `conhost.exe`, one for each PostgreSQL backend (one per connection, so each `devid status` or app poll opened one), MySQL's server under its monitor and nginx's worker. W1 started every service with no console (`DETACHED_PROCESS`) to spare it a `conhost.exe` (6.9 MB), and a console program started by a process without a console gets a console window of its own. A service that starts processes of its own (`Spec::console`: PostgreSQL, MySQL, nginx) now gets a console without a window (`CREATE_NO_WINDOW`), which its children share; php-cgi, Caddy, Mailpit and MongoDB keep none. The runners have no desktop, so only the VM shows it.
- **W4's PostgreSQL backends at start (2026-12-18):** right after a login the VM had about 70 `postgres.exe` at once, each with a `conhost.exe`, and 9 a minute later. While PostgreSQL started up (it listens 19 s before it takes connections) the supervisor checked its port every 100 ms, and PostgreSQL on Windows starts a process for every connection. The supervisor now checks the port only once `postmaster.pid` says ready. The Win11 VM's host showed the VM at 27.8 GB in Activity Monitor at the time, which is mostly Parallels' own accounting (the host's memory used was 11.8 GB, swap 39 MB), but these processes added to the guest's load.
- **W4's stop under 5 s (2026-12-18):** at a shutdown the VM showed Windows' "apps preventing shutdown" screen with `devid.exe`: Windows shows it for an app that takes more than about 5 s to end, and the daemon took about 6 s, though the databases were done 2.7 s after the session's end reached it. The daemon's log now has a `stop +` line for each step, as the start has `start +` lines (`timing`), and the site commands stop together with the services, which stop all at once. A Windows service would end without that screen, but it needs an administrator for every install and update, runs as SYSTEM in session 0 and must start every PHP, Node and database process with the user's token; the logon task stays. (Changed on 2026-12-19 by D-068: an administrator's daemon starts at boot in session 0 through an S4U task, and a small preshutdown service signals it; see "D-068 on the VPS".)
- **W4's nginx stop without a new process (2026-12-18):** at the session's end on the VM nginx waited out its stop timeout: `nginx -s quit` is a new process, which may never run once the session ends, as `mysqladmin` and `pg_ctl` did not. `nginx -s quit` only sets the running master's event `Global\ngx_quit_<pid>`, so the daemon now sets that event itself (`StopCommand::Event`) and runs `nginx -s quit` only if the event cannot be opened. A unit test checks the event's name; the VM checks the stop.
- **In W6:** the release notes' Windows sentences (in `release.yml` since 0.25.0-rc.1) and the guide (devid-site#29).

## Sources (2026-11-30)

- **NRPT:** https://learn.microsoft.com/en-us/windows-server/networking/dns/name-resolution-policy-table and https://learn.microsoft.com/en-us/powershell/module/dnsclient/add-dnsclientnrptrule
- **Chromium and NRPT:** https://chromium.googlesource.com/chromium/src/+/main/net/dns/public/win_dns_system_settings.cc
- **Firefox and NRPT:** https://wiki.mozilla.org/Security/DNS_Over_HTTPS/Heuristics
- **Ports:**
  - https://learn.microsoft.com/en-us/windows/win32/winsock/using-so-reuseaddr-and-so-exclusiveaddruse
  - https://learn.microsoft.com/en-us/windows/wsl/wsl-config
- **Root stores:**
  - https://learn.microsoft.com/en-us/windows/win32/seccrypto/managing-certificates-with-certificate-stores
  - https://chromium.googlesource.com/chromium/src/+/main/net/data/ssl/chrome_root_store/faq.md
  - https://learn.microsoft.com/en-us/deployedge/microsoft-edge-browser-policies/enforcelocalanchorconstraintsenabled
  - https://bugzilla.mozilla.org/show_bug.cgi?id=1848815
  - https://nodejs.org/api/cli.html
- **PHP:**
  - https://www.php.net/downloads.php?os=windows
  - https://www.php.net/manual/en/migration71.windows-support.php
  - https://github.com/php/php-src/blob/master/sapi/cgi/cgi_main.c
  - https://thephp.foundation/blog/2026/06/26/maintaining-php-build-infrastructure-for-windows-tooling-for-builds-and-security-updates/
  - https://xdebug.org/download
- **static-php-cli:** https://static-php.dev/en/guide/sapi-reference.html, https://static-php.dev/en/guide/extensions.html and https://github.com/crazywhalecc/static-php-cli/releases/tag/3.0.0
- **nginx for Windows:** https://nginx.org/en/docs/windows.html
- **Caddy:** https://caddyserver.com/docs/running
- **Databases:**
  - https://dev.mysql.com/downloads/mysql/8.4.html
  - https://www.enterprisedb.com/download-postgresql-binaries
  - https://www.mongodb.com/docs/manual/tutorial/manage-mongodb-processes/
- **Named pipes:** https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights
- **Logon tasks:**
  - https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-tsch/d90eccec-83e9-450c-b144-17633c47be9a
  - https://learn.microsoft.com/en-us/windows/win32/taskschd/tasksettings
  - https://learn.microsoft.com/en-us/windows/console/console-allocation-policy
- **Process control:** https://learn.microsoft.com/en-us/windows/console/generateconsolectrlevent
- **PATH:** https://learn.microsoft.com/en-us/dotnet/api/system.environment.setenvironmentvariable
- **Signing:**
  - https://textslashplain.com/2016/04/04/downloads-and-the-mark-of-the-web/
  - https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation
  - https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart
  - https://signpath.org/terms
  - https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options
- **Tauri on Windows:**
  - https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution
  - https://v2.tauri.app/plugin/notification/
  - https://github.com/Elanis/web-to-desktop-framework-comparison
- **Windows versions:**
  - https://www.microsoft.com/en-us/windows/extended-security-updates
  - https://learn.microsoft.com/en-us/windows/release-health/windows11-release-information

## Milestones

| # | Milestone | Done when |
|---|---|---|
| W1 | **Spike** on GitHub's Windows runners and the VM | the answers to "W1: what the spike must answer" are in this doc, and D-066 is confirmed or changed to match them (the runners' part done 2026-12-01, see "W1 results"; the VM's part done 2026-12-13, see "W1 results on the VM", except the app, which W5 checks) |
| W2 | **Runtime for Windows** (devid-binaries): PHP 8.3–8.6 from the PHP project's NTS builds, and the catalog's DLLs that exist for them; nginx, Caddy and Mailpit; MySQL, PostgreSQL and MongoDB; `windows-x86_64` entries in both manifests | a runtime release and `db-latest` hold Windows builds, and Devid 0.23 on macOS and Linux still updates from them (done 2026-12-19 with the Visual C++ runtime in the archives, devid-binaries#27 to #31) |
| W3 | **Daemon on Windows:** the workspace builds; the platform interface's Windows side (the elevated step, the logon start, PATH, browser trust); the named pipe; the child processes; the PHP pool; the wake port; `devid doctor` | clippy and the tests pass on a Windows runner; on a runner, `devid setup` serves a site and a subdomain at `https://<site>.test` (curl and headless Chrome and Edge), and `devid uninstall` removes what setup added (done 2026-12-11, see "W3 in steps") |
| W4 | **Install, update and CI:** `install.ps1` and self-update on Windows; a Windows build in `release.yml`; `scripts/windows-e2e.ps1` in CI, with Mail, a database, `devid new` and on-demand | a dry run builds macOS, Linux and Windows and passes the smoke tests on each (done 2026-12-19, see "W4 done") |
| W5 | **The app on Windows:** WebView2, the notification area, notifications, the folder dialog, Open in Terminal, Explorer, start at login, and Windows wording in the app's text | the app's checks pass on the VM, and the owner has tried it there (done 2026-12-23 on the VPS, see "W5 in steps") |
| W6 | **Docs and release 0.25.0:** README, CONTRIBUTING, CLAUDE.md's constraints, and the guide's requirements and install pages in English and Indonesian | released after an rc on the VM: install from `install.ps1`, setup, a site and its subdomain in Edge, Chrome and Firefox, a reboot, self-update and uninstall (done 2026-12-24 on the VPS, see "0.25.0") |

W2 lands before W4, as it did for Linux: the runtime release first, then Devid.

## Owner's answers (2026-11-30)

- **The question:** "setelah ini, apakah sudah bisa masuk ke Windows app + desktop?"
- **Claude's answer:** yes, once #174 merged. Windows is the largest effort so far:
  - no php-fpm, so Devid needs its own php-cgi pool;
  - Unix sockets and signals in 20 files outside `platform/`;
  - NRPT for `.test`, which points at port 53 only, since a hosts file cannot hold D-065's wildcard;
  - the Windows certificate store;
  - Windows builds of every binary;
  - the app's macOS-only code and wording;
  - SmartScreen, without a code signing certificate.

  Claude recommended Windows 11 x64 with the app as Phase 17, Windows 10 out, arm64 later, a spike first, and the Linux desktop app kept apart.
- **The owner:** "Ya, tulis rencananya".

## Not in this phase

- **Windows 10:** out of support since 14 October 2025. Its paid consumer updates (ESU) run to 12 October 2027.
- **Windows on Arm:** no arm64 builds. Whether the x64 builds run under emulation there is not tested.
- **Apache on Windows,** as on Linux.
- **The Linux desktop app:** on request (D-059), and kept apart from this phase.
- **WSL:** neither Devid inside WSL nor sites on WSL's file system.
- **A code signing certificate, MSI or MSIX packages, winget and Scoop:** the owner's call, after W1 shows what Smart App Control does.
- **Windows-only PHP extensions,** such as `sqlsrv` and `pdo_sqlsrv`: on request.
