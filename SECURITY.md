# Security policy

## Reporting a vulnerability

Report it privately through [Report a vulnerability](https://github.com/hadziqmtqn/devid/security/advisories/new) (the repository's Security tab). Do not open a public issue, pull request or discussion for it.

Please include:

- the Devid version (`devid --version`), and your system: the macOS version and Mac (Intel or Apple silicon), the Linux distribution, or the Windows version;
- what an attacker can do, and what they need first (a local user, a website open in your browser, a file in a project folder);
- steps to reproduce it, or a proof of concept.

Devid is a personal project, so replies are best effort. You will get an answer in the advisory, and credit in it when the fix ships, if you want it.

## Supported versions

Only the latest release gets fixes. `devid self-update` installs it, and the desktop app does so on its own.

## What counts

Devid changes the system once, during `devid setup` (with your password, or an administrator's approval on Windows), and then runs as your user. Reports about these parts matter most:

- the system setup: the `.test` resolver; on macOS and Linux the pf or nftables rules that forward ports 80 and 443; on Windows the background task and the `DevidShutdown` service, which runs as LocalService; and Devid's certificate authority, which the whole system trusts;
- the private key of that certificate authority, and the site certificates it signs;
- the daemon's socket (a named pipe on Windows), and anything that lets another local user or a website drive it;
- downloads and updates: `install.sh`, `install.ps1`, `devid self-update`, `devid update` and their checksum checks;
- Share, which opens a local site to the internet through a tunnel.

The PHP, web server, Mailpit and database builds come from [`devid-binaries`](https://github.com/hadziqmtqn/devid-binaries). Report a flaw in Devid's build or packaging of them here. Report a flaw in PHP, nginx or the others themselves to those projects.
