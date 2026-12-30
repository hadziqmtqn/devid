# Phase 21 Plan: Node.js, Bun, pnpm and Yarn, and Ghost in `devid new`

> Scope: Devid installs and picks Node.js, Bun, pnpm and Yarn on macOS, Linux and Windows, in the daemon, the CLI, the TUI, the app and `devid mcp`, and `devid new ghost` makes a Ghost site on them (D-072)
> Verified against: 2026-12-28 (Devid 0.27.0, main 98015f4; nodejs.org's release index and schedule; the releases of Bun, pnpm, Yarn and Corepack; the source of Ghost-CLI's main branch, 1.35.1 on npm, and the npm packages of Ghost 6.85.2 and better-sqlite3 13.2.0). The plan was read from those, not run; what was run since is in "N1 results" (2026-12-29: the owner's M1, and GitHub's runners for Linux, Windows and Intel Macs), and in "rc.1 results" and "0.28.0 results" (2026-12-30)
> Status: done 2026-12-30, released as 0.28.0 on macOS, Linux and Windows at once. Accepted 2026-12-28 (D-072), with the owner's answers in "Owner's answers". N1, the spike, passed on macOS, Linux and Windows by 2026-12-29. N2, the pins, was merged the same day (devid-binaries#36), and `node-latest` is published. N3, the daemon and the CLI, is built and passes on macOS with both chips, Ubuntu, Arch and Windows (devid#263, "N3 results"). N4, the TUI, the app, `devid mcp` and `--pm`, was merged on 2026-12-30 (devid#264, "N4 results"). N5, Ghost, was merged the same day (devid#265, "N5 results"). N6, the guide, the rc and the release, is done: rc.1 passed on the owner's M1, an Ubuntu VM and the Windows VPS on 2026-12-30, and 0.28.0 followed the same day ("rc.1 results", "0.28.0 results")

## Why

- **It is next in line.** D-060 put Node and Bun in a phase of their own after the databases, and Phase 20 (MariaDB) went first by the owner's choice.
- **Devid needs a Node it does not have.** Vite, Next.js, Laravel's starter kits and nine templates of `devid new` need Node.js. Devid only finds the user's own (D-035). Someone without one gets "no Node.js found" and has to learn about nvm first, and on Windows Devid takes whatever `node` is on `PATH`.
- **Versions matter more now.** Each framework asks for its own minimum (Phase 15, N1), and Ghost supports three exact ranges and nothing else.
- **Node 26 no longer brings Corepack** (D-060), so pnpm and Yarn need a source of their own.
- **Ghost was asked for** by the owner on 2026-12-28: "bisa create project Ghost". It needs a fitting Node and pnpm, so it is also the best test of this phase.

## Where things stand

### What the makers publish

Read on 2026-12-28. Every file has a SHA-256: Node's in `SHASUMS256.txt`, which is signed too, Bun's and pnpm's as GitHub's digests.

| Program | Newest | macOS arm64 | macOS x86_64 | Linux x86_64 | Windows x64 | License |
|---|---|---|---|---|---|---|
| Node.js 26, Active LTS until 2027-10-20, ends 2029-04-30 | 26.15.1 | 31 MB | 33 MB | 35 MB | 41 MB | MIT and others |
| Node.js 24, maintenance, ends 2028-04-30 | 24.24.0 | 28 MB | 29 MB | 32 MB | 38 MB | MIT and others |
| Node.js 22, maintenance, ends 2027-04-30 | 22.24.0 | 26 MB | 28 MB | 31 MB | 36 MB | MIT and others |
| Bun | 1.5.0 | 68 MB | 73 MB | 80 MB | 82 MB | MIT, with LGPL-2 parts |
| pnpm | 12.31.0 | 26 MB | 29 MB | 30 MB | 27 MB | MIT |

Node's sizes are the `.tar.xz` files, and the `.zip` on Windows.

- **macOS versions:** Node 24 (D-060) and 26 need macOS 13.5, Bun needs 13.0, and only Node 22 runs on the macOS 12 that Devid targets.
- **Intel Macs:** Node 26 rates them Tier 2 until early 2028. The newest alpha of Node 27 has no `.tar` for them, only a `.pkg`.
- **Linux:** Node 26 needs glibc 2.28 and Bun 2.17, below every distribution Devid supports. Node 26 also needs `libatomic.so.1`, which is not on every one (N1).
- **Older processors:** Bun's x64 program runs on Nehalem and newer and picks AVX2 while it runs. Its docs now call the separate "baseline" files aliases, so D-060's note about them no longer matters.
- **pnpm 12 is a native program** and installs the version that a project's `packageManager` names.
- **Yarn** is JavaScript: 1.22.22 (Classic) or 4.19.0. **Corepack** 0.37.0 (2026-12-05, MIT, 0.5 MB) is still maintained outside Node. It fetches the Yarn a project names, and 1.22.22 where none is named.

### What Devid has

- **Commands** (D-036) get a `PATH` of Devid's shims, then nvm's Node for the folder (`.nvmrc`, else nvm's default), then the login shell's `PATH`: `env_for` and `nvm_bin` in `crates/daemon/src/commands.rs`. `.node-version`, `engines`, fnm and Volta are not read. On Windows only `PATH` counts.
- **Suggested commands** already use the package manager that a project's lockfile shows (`suggest_commands` in `sites.rs`), whether or not it is installed.
- **`devid new`** checks `engines.node` of the framework before it starts, and only knows npm: `--pm` was planned in Phase 15 and left out, since the M1 had no other manager to check it with.
- **Shims** (D-053, D-061) are hard links to `devid` in `~/.devid/bin`, which stands first on `PATH`. The database clients' shims appear only once their engine is installed, which is the pattern to follow here.
- **Downloads** (D-016) come from `devid-binaries` only, by a manifest with a SHA-256 per file. Composer and WP-CLI are the exceptions: they come from their makers.
- **The Devid CA:** Node does not read the system's trusted certificates by default, so a Node app cannot call another `https://<name>.test`. Nothing sets `NODE_EXTRA_CA_CERTS` today.

### What Ghost needs

From the packages and Ghost-CLI's source, which are newer than Ghost's install page.

| Subject | What Ghost does | What it means for Devid |
|---|---|---|
| Node.js | `^22.24.0 \|\| ^24.24.0 \|\| ^26.15.1`; anything else is refused | Devid's newest patch of each series fits today |
| Python | **not needed.** Ghost's page still asks for Python 3 and setuptools, but since Ghost 6.50.0 SQLite comes from better-sqlite3, whose npm package has built files for every system Devid runs on, and Ghost-CLI skips the check | no compiler and no Python, on Windows either, to be confirmed by N1 |
| pnpm | needed since Ghost 6.30, version 11.10.0 or later, or else Corepack | Devid installs pnpm first |
| Database | SQLite for a local site; "MySQL 8 is the only supported database in production" | SQLite by default, MySQL 8.4 as the choice; MariaDB and MySQL 9.7 are not offered |
| Port | 2368, on 127.0.0.1 | a free port from 2368, behind the proxy |
| The site's address | written to its config; `--url` takes `https://<name>.test` | set when the site is made; the config changes if the site is renamed |
| Starting | `ghost start` puts it in the background with a pid file of its own | Devid must run it in the foreground instead, or it could neither see nor stop it |
| Mail | "Direct" by default, which sends real mail | SMTP to Devid's Mail |
| Its own list of sites | `~/.ghost/config` | the only thing outside the project and `~/.devid`; uninstall leaves it alone |

## Proposal (D-072)

### Runtimes

- **Node.js 22, 24 and 26,** the lines Node still supports, one build per series as with PHP. 26 is the default, and 22 on macOS 12 up to 13.4. 22 leaves when Node ends it in April 2027.
- **Bun and pnpm:** the newest release, one of each.
- **Yarn through Corepack,** so a project gets the Yarn it names.
- **Nothing is installed by `devid setup`.** A runtime comes with `devid node install`, from the app, or when something needs it: `devid new next` without a Node offers to install one instead of stopping.
- **No RAM at idle:** none of these is a service.

### Where the files come from

**Pins of ours, files of theirs.** A new rolling release `node-latest` in `devid-binaries` holds only a `manifest.json`: for each program and platform its version, its maker's URL and its SHA-256. Devid downloads from nodejs.org or the maker's GitHub releases, and unpacks only what matches.

- **A daily check** in CI finds new versions, downloads them, runs each on its own system (macOS on both chips, Linux, Windows) and only then writes the manifest. A security fix then reaches users within a day or a day and a half of its release (GitHub starts the check hours late, see "N2 results"), without waiting for the weekly check or for us.
- **Not mirrored,** unlike the databases (D-058). Their reasons do not hold here: these makers publish checksums a script can read. Mirroring would also make us a distributor of Bun's LGPL-2 parts, with the duty to offer what is needed to relink it.
- **The cost:** this widens D-016. Devid would accept exactly four more URL prefixes, and only with a checksum from our manifest: `https://nodejs.org/dist/`, `https://github.com/oven-sh/bun/releases/download/`, `https://github.com/pnpm/pnpm/releases/download/` and, for Corepack, `https://registry.npmjs.org/corepack/-/`.

### Which Node a site gets

For a site's commands, and for `node` in a terminal inside its folder once Devid's Node is the default (see "Beside nvm, fnm and Volta"):

1. **The site's own setting:** `devid node use 24 --site shop`, or the app.
2. **What the project asks for:** `.nvmrc`, then `.node-version`, then `engines.node` in `package.json`.
3. **The default Node.**

- **Only the series counts.** A project that asks for 24.11.0 gets Devid's newest 24, as `devid isolate` works for PHP. If the user's nvm has the exact version, that one is used.
- **A series Devid does not have** (20, say) comes from nvm if it is there, as today. Otherwise the site's page and `devid doctor` say so and offer the nearest one.
- **Always reachable:** `node22`, `node24` and `node26`, like `php8.4`.

### What is already there

The owner asked on 2026-12-28 that Devid detect an existing Node, Yarn, Bun and the rest, "agar tidak double install". So Devid looks first, and downloads only what is missing or does not fit.

- **Where it looks:** the `PATH` of an interactive login shell (on Windows the computer's and the user's `PATH`), and the version folders of nvm, fnm and Volta. For each program it keeps the version, the path and who installed it.
- **When:** as something needs a program, when the Node.js page opens, and in `devid doctor`. Nothing watches in the background.
- **It fits: it is used.** `devid new`, Ghost and a site's commands take the user's own copy when its version meets what the project or the tool asks for. Nothing is downloaded.
- **It is too old, or missing: Devid asks.** It names the version found, the one needed and the size of the download. The user can also update their own copy instead. `devid new` in a script, with nobody to ask, stops with that message unless `--yes` is given.
- **An install that would double one:** `devid node install 24` beside nvm's 24.24.0 says so first, and goes on only if the user wants Devid's copy as well.
- **Shown as what it is:** the Node.js page, the TUI and `devid node list` mark each one "yours (nvm)" or "Devid's". Devid neither updates nor removes the user's.
- **If the user removes theirs later,** the sites that used it say so and offer Devid's.
- **Corepack's stand-ins:** a `pnpm` or `yarn` on `PATH` may be Corepack's launcher, which can download the real one when it is run. Devid recognizes it by its file, not by running it.

### Beside nvm, fnm and Volta

This is the phase's main risk: Devid's folder comes first on `PATH`, so a careless `node` shim would take over every terminal of someone who already has Node.

- **The default Node is one setting:** a Devid series, or `own` (the user's, as today). With `own`, terminals keep the user's Node, and a site's commands look in nvm before Devid's series, unless the site itself is set to one.
- **An update changes nothing.** Without a Node from Devid, there are no new shims, and commands work as before.
- **The first install decides once.** If Devid finds another Node, the default stays `own`, and Devid says how to change it (`devid node use 26`, or a switch in the app). If it finds none, its Node becomes the default.
- **`node`, `npm`, `npx`, `corepack`, `pnpm`, `yarn` and `bun` are linked** only when Devid's copy is the default. `devid doctor` names the `node` a terminal finds.
- **Devid never edits** nvm's, fnm's or Volta's files.

### Details

- **Global packages** (`npm install -g`) go to a folder per series outside the runtime, so a patch update does not delete them. npm reads such a folder from its own built-in config file, without a setting that disturbs nvm. How their commands reach `PATH` is N1's question.
- **The Devid CA:** shims and commands set `NODE_EXTRA_CA_CERTS`, unless the user has set it.
- **Updates:** `devid update` moves each series to its newest build, as for PHP. A running dev server keeps the old one until it restarts.
- **Folders:** `~/.devid/node/<series>/`, `~/.devid/bun/`, `~/.devid/pnpm/` and `~/.devid/corepack/`. `uninstall --purge` removes them all.
- **`devid new --pm npm|pnpm|yarn|bun`** for the Node.js templates, with the user's own copy if it fits, else Devid's after asking. npm stays the default.
- **Interfaces:** `devid node [list|install|use|remove]`, `devid bun`, `devid pnpm` and `devid yarn` for theirs, a Node.js page in the TUI and the app next to PHP's, a Node.js row on a site's page, and `node_versions` in `devid mcp`.

### Ghost

`devid new ghost blog`, or "Ghost" in the app's New project sheet:

1. Takes the user's own Node and pnpm if they fit, and offers Devid's if they do not ("What is already there").
2. Runs the official `ghost-cli` for a local site, without prompts and without starting it: the installed one if this Ghost accepts its version, else through `npx`, without a global install.
3. Sets its address to `https://blog.test`, a free port, and mail to Devid's Mail.
4. Saves the command that runs Ghost in the foreground, started by the site's first visit (D-054).
5. Opens `https://blog.test/ghost`, where the user makes their account.

- **Database:** SQLite, or `--db mysql` with a Devid account when Devid's MySQL is 8.4.
- **A `ghost` preset,** so an existing Ghost folder is recognized too.
- **Themes** are edited in `content/themes`. Edits show at once; a new file needs a restart.
- **While it is stopped,** scheduled posts do not go out. The site's idle time can be turned off for that.

### Costs

- **Upkeep:** a daily job that must not publish a broken manifest, and a new Node series each year.
- **Disk:** a Node series, Bun and pnpm for whoever installs them, plus a Ghost site's own files. N1 measures them unpacked.
- **RAM:** Ghost is a Node process that stays while it is used. On the 8 GB M1 its size decides how prominently to offer it, so N1 measures it.

## N1: what the spike must answer

On GitHub's runners and the owner's M1, with a Devid home of its own. Nothing is published, and the owner's nvm, sites and servers are not touched.

1. **The programs:** do all of them run from `~/.devid` on every platform, unsigned by us, past Gatekeeper and Defender? How large are they unpacked?
2. **Shims:** does a hard link named `node` or `npm` work for npm's scripts, `npx`, `node-gyp`, workers and `child_process`? On Windows, tools call `npm.cmd` by name; what do they find?
3. **Beside nvm, fnm and Volta:** which `node` wins in zsh, bash, fish and PowerShell, in a new terminal and after `nvm use`, with the default at `own` and at a series?
4. **Detection:** are copies from nvm, fnm, Volta, Homebrew, a distribution's packages, the Node.js installer and Corepack all found and named correctly, without starting a download, and how long does it take?
5. **Global packages:** does the built-in config file hold after an update, does nvm stay quiet, and how do the commands get on `PATH`?
6. **Yarn:** does Corepack from npm's registry work on Node 22, 24 and 26, for Yarn 1 and 4, without asking?
7. **The CA:** does `NODE_EXTRA_CA_CERTS` work for `fetch` in Node and in Bun, against another `.test` site?
8. **Ghost:**
   - `ghost install local` with `--url`, `--port`, `--no-start` and the mail options, without prompts, on every platform; is Python really not needed?
   - Which command runs it in the foreground everywhere, Windows included, and stops cleanly?
   - Through nginx, Caddy and Apache: the admin at `/ghost`, no redirect loop, images uploaded;
   - Time from the first visit to the page, memory at idle, disk, and the time to install;
   - MySQL 8.4 without the password on a command line, which `ps` would show.

**Go or no-go after N1:**
- If the shims cannot live beside nvm without surprises, Devid's Node serves only its own sites' commands, and terminals keep the user's.
- If Ghost cannot run in the foreground on Windows, it ships for macOS and Linux first, and Devid says so there.
- If Ghost takes more memory than MySQL's 205 to 232 MB (Phase 20), the owner decides whether it stays in this phase.

## N1 results (2026-12-28 and 2026-12-29)

**Go for the runtimes on every system. Ghost works on every system too, Windows included, and its memory is the owner's call (8).** Run on the owner's M1 (macOS 27.3) and, on 2026-12-29, on GitHub's runners: macOS 15 on both chips, Ubuntu 24.04 and 26.04, Arch in a container, and Windows Server 2025. The scripts are in `spike/node/`, the jobs in `.github/workflows/spike-node.yml` (runs 52430026150, 52431159090 and, for detection on Windows, 52433445734). On the M1 everything stayed in a folder and a `HOME` of its own.

**What N1 changes in the plan:**

| Finding | For |
|---|---|
| Node 26 does not start on a Linux without `libatomic.so.1` | N3: check for it, and name the package to install |
| On Windows npm, npx, corepack, pnpm and yarn need a `.cmd` file beside the `.exe` | N3 |
| On Windows a Node of the computer's `PATH` comes before anything Devid can set for the user | N3: say which `node` a terminal finds, and promise nothing more |
| nvm and Volta are on `PATH` only in an interactive shell, which Devid does not read today | N3: detection |
| Ghost answers 503 for a while before its page, up to 46 s on Windows | N5: the `ghost` preset waits for that to end |

1. **The programs** all start from an ordinary folder, with nothing signed by us. On macOS and Windows, Node and Bun carry their makers' signatures. pnpm has an ad-hoc one on macOS and **none on Windows**. Defender finds nothing in the five Windows programs, with its cloud protection off, as it is on the runner. Smart App Control was not tried.

   | Unpacked | Node 22.24.0 | Node 24.24.0 | Node 26.15.1 | Bun 1.5.0 | pnpm 12.31.0 |
   |---|---|---|---|---|---|
   | macOS, Apple silicon | 185 MB | 198 MB | 222 MB | 139 MB | 55 MB |
   | macOS, Intel | 187 MB | 201 MB | 225 MB | 151 MB | 66 MB |
   | Linux | 196 MB | 202 MB | 228 MB | 159 MB | 71 MB |
   | Windows | 99 MB | 105 MB | 113 MB | 163 MB | 65 MB |
   | Oldest macOS | 11.0 | 13.5 | 13.5 | 13.0 | 11.0 |
   | Oldest glibc | 2.28 | 2.28 | 2.28 | 2.17 | 2.18 |

   Corepack is 0.5 MB. **Node 26 on Linux also needs `libatomic.so.1`,** which 22 and 24 do not. The bare images of Ubuntu 24.04, 26.04 and Arch lack it, and Node 26 stops there with "cannot open shared object file". Ubuntu's desktop installs it (`libatomic1`); on Arch it is the package `libatomic`, and with it everything below passed.
2. **Shims:** hard links to one program work as `node`, `npm` and `npx` on every system, with npm's scripts (one inside another too), `child_process`, `fork` and workers. The series follows `.nvmrc`, `.node-version` and `engines.node`, from a folder further up as well. `pnpm`, `yarn` and `bun` were used through their shims too. An install script that builds a native module with `node-gyp` works on Node 26 where a compiler and Python are installed.
   - **Windows needs `.cmd` files as well.** Many tools call `npm.cmd` by name. With only `npm.exe` there, that call fails, or finds the npm of another Node later on `PATH`. A one-line `npm.cmd` that calls the `npm.exe` beside it settles it, and `npm` in PowerShell works too.
3. **Beside nvm, fnm and Volta,** with Devid's series as the default, what wins depends on which line comes last in the shell's startup file. zsh and bash agree for all three managers, on macOS and Linux:

   | The last line | A new terminal | After `nvm use 24`, `fnm use 24` or `volta install node@24` |
   |---|---|---|
   | Devid's | Devid's 26 | **still Devid's 26** |
   | the manager's | the manager's 22 | the manager's 24 |

   - **nvm can mislead here:** behind Devid's shims it may print "Now using node v24.24.0" while `node` is still 26.
   - **In fish the manager always wins:** its line in `config.fish` runs after Devid's file in `conf.d`. Tried with fnm and Volta on macOS and Linux; nvm does not support fish.
   - **With `own`** the manager always wins, as today.
   - **On Windows** the computer's `PATH` comes before the user's, and Devid only writes the user's:

     | Already there | Its folder is in | With Devid's folder first in the user's `PATH` |
     |---|---|---|
     | Node.js's own installer | the computer's `PATH` | the installer's Node wins |
     | Volta 2.0.2 | the computer's `PATH` | Volta wins |
     | nvm for Windows 1.2.2 | both | nvm wins |
     | nvm for Windows 2.1.0 | the user's `PATH` | Devid's wins, and `nvm use` has no effect; with nvm's folder first, nvm wins |
     | fnm | PowerShell's profile | fnm wins in PowerShell, Devid's in `cmd.exe` |

   So `own` stays the default beside another Node, and the switch away from it must first say what a terminal will find. A site's commands are not affected, since Devid sets their `PATH` itself.
4. **Detection:** copies from nvm, fnm, Volta, Homebrew, Ubuntu's and Arch's packages and Node.js's own installers were found and named, in 0.05 to 0.54 s, without a download. Corepack's launchers and Volta's shims are recognized by their files, not by running them.
   - **`PATH` has to come from an interactive login shell.** nvm and Volta write to `.zshrc` and `.bashrc`, which a plain login shell does not read. That one takes up to 0.03 s and the interactive one 0.16 to 0.64 s. Devid reads only the plain one today and finds nvm by its folder.
   - **nvm for Windows 2** keeps its versions in `installs`, not beside its program as 1.x does. Its launchers in `.nodejs` are recognized by that folder, without running them.
5. **Global packages:** one line, `prefix=…`, in the built-in `npmrc` of Devid's own npm sends them to a folder outside the runtime, and no file of the user's is written. `npm install -g npm` lands there as well, while the shim goes on using the npm that came with Node. Node's zip for Windows has no built-in `npmrc`, so Devid adds one there. Their commands still need a place on `PATH` (N3).
6. **Yarn:** through Corepack on Node 22, 24 and 26, a project gets the Yarn it names (1.22.22, 4.19.0), and 1.22.22 when it names none, on every system. `COREPACK_ENABLE_DOWNLOAD_PROMPT=0` keeps it from asking, and Corepack writes no pin into `package.json`.
7. **The CA:** without `NODE_EXTRA_CA_CERTS`, `fetch` refuses a site with a local certificate in all three Nodes and in Bun. With it, all four accept it, on every system.
8. **Ghost 6.85.2** (Ghost-CLI 1.35.1):
   - **Installed without a prompt,** with Devid's shims for Node 26 and pnpm. **No Python, `make` or compiler was called** on any system.

     | | M1 | Intel Mac | Linux | Windows |
     |---|---|---|---|---|
     | Time to install | 23 to 24 s | 55 to 97 s | 9 to 15 s | 62 to 141 s |
     | Disk, npm's cache included | 777 MB | 998 to 1,049 MB | 773 to 775 MB | 632 to 849 MB |

     On the M1 about 580 MB of that is Ghost itself. `du` says 1.4 GB there, since pnpm's store and Ghost share their data on APFS.
   - **On Windows it needs no right to make symbolic links,** no Developer Mode and no long paths switched on. `current` is then a junction, and Ghost runs with paths of up to 343 characters. Tried with an administrator's account less its privileges; a real standard account is for the rc's check (N6).
   - **The command is `node current/index.js`** everywhere. It stays in the foreground as one process and leaves none behind. On macOS and Linux it ends at once, with exit 0, on the SIGINT that Devid sends. Windows has no such signal, so Devid ends the process there, and the next start found its SQLite database in order each time.
   - **Speed:** from the start to the page 1.2 to 2.5 s on the M1 and Linux, 2.1 to 5.4 s on Windows and 3.3 to 9.6 s on the Intel runner. The first start makes the database and takes longer: up to 6.0 s on the M1, 3.9 s on Linux, 9.8 s on Windows and 15.5 s on the Intel runner.
   - **Through Devid 0.27.0,** started on demand: the page, `/ghost/` without a redirect loop, an account, a login and an uploaded image all work, with SQLite and with MySQL 8.4. Tried with nginx and Caddy on every system, and with Apache on both Macs. It stopped 65 to 81 s after the last visit, with its idle time at one minute, and the next visit started it again.
   - **On Windows the first visit can be slow:** 10 to 46 s, most of it Ghost making its database. With SQLite that took 7 s one time and 35 s another, and 38 s with MySQL. Why it varies so much is not known, so N5 measures it on the Windows VPS.
   - **The site must get its own `Host`** (`pass_host` on). Without it the login answers 400.
   - **The first visit shows Ghost's "We'll be right back":** Ghost opens its port before it is ready and answers 503 until then, and Devid only waits for the port. The `ghost` preset should wait until that 503 is over (N5).
   - **MySQL's password** was written into `config.development.json` after a SQLite install, and no process showed it. Ghost-CLI's own `--dbpass` would put it on a command line, so `devid new` should do the same (N5).
   - **Memory** of a start with the database already made, right after the first pages and after 60 s without a visit:

     | | Node 22 | Node 24 | Node 26 | MySQL 8.4, idle (Phase 20) |
     |---|---|---|---|---|
     | M1 (footprint) | 204 → 138 MB | 278 → 140 MB | 229 → 146 MB | 232 MB |
     | Intel Mac (footprint) | 159 → 122 MB | 259 → 116 MB | 192 → 119 MB | 174 to 175 MB |
     | Linux (Pss) | 232 to 236 → 182 to 187 MB | 302 to 303 → 180 MB | 265 to 271 → 183 to 187 MB | 205 MB |
     | Windows (private) | 280 → 159 MB | 392 → 169 MB | 326 → 169 MB | 406 MB |

     **Idle, Ghost stays under the plan's line (MySQL's 205 to 232 MB) everywhere, on all three Nodes. Right after use it goes over it:** Node 24 on every system, 22 and 26 on Linux and Windows. Node only gives memory back after a while: the first M1 figures, taken after 12 to 15 s, said 225 MB for Node 26 and 280 MB for Node 24. The first start of all, which makes the database, took up to 324 MB on Linux and 376 MB on Windows. On demand it stops 10 minutes after the last visit by default (D-054) and then takes nothing. Per the go or no-go above, the owner decides. *Recommended: keep it in this phase, on Node 26.* The owner kept it on 2026-12-30.

**Not tried in N1:** Smart App Control on Windows 11, where the unsigned `pnpm.exe` may be stopped; Defender with its cloud protection on; fish on an Intel Mac; and Gatekeeper with files that a browser downloaded, which Devid's own downloads are not. The first two, and a standard Windows account, belong to N3 and to the rc's checks in N6.

## N2 results (2026-12-29)

**The pins are published, after every program passed on every system.** devid-binaries#36 was merged on 2026-12-29 (main 4dda477) with the owner's word, and the first check on `main` created `node-latest` the same day. No released Devid reads it. The scripts are `scripts/node.py` and `.github/workflows/node.yml`.

1. **Every program passed** on macOS 15 with both chips, Ubuntu 24.04 and Windows Server 2025, in under a minute per system (run 52438026183): Node.js 22.24.0, 24.24.0 and 26.15.1, Bun 1.5.0, pnpm 12.31.0 and Corepack 0.37.0. Each prints its version, installs a package from npm and runs a small web server with it, and Corepack brings Yarn 1.22.22 and 4.19.0 on each Node.
2. **What the runners would hide is checked too:** the oldest macOS of each program, a start on plain Ubuntu 24.04, 26.04 and Arch images, where only Node 26's `libatomic.so.1` may be missing, and that no Windows program needs the Visual C++ runtime.
3. **The checksums** come from somewhere other than the file: Node's from its `SHASUMS256.txt`, whose signature is checked with the releasers' keys on GitHub, Bun's and pnpm's from GitHub's digests, and Corepack's from npm's SHA-512.
4. **Refused,** tried with the real Node 22 archive on the M1: a wrong SHA-256, a wrong size, another version than stated, a newer macOS than stated, and half of the program under its own right checksum.
5. **All or nothing:** one refused program holds back the whole manifest, and the published one stays. A version that goes down and a file that changed under the same URL also stop the run. A person then pins that program in `HOLD` (`scripts/node.py`), and the others go on.
6. **The first check on `main`** (run 52478909010) was started by hand with the owner's OK, instead of waiting for the next day's. It took 72 seconds, publishing included. Of the published manifest:
   - All 24 pins have the checksum and the size that their makers give, read again without the script's help.
   - Its six programs for Apple silicon pass on the owner's M1.
   - A second look finds nothing new, so a quiet day ends after the first job.
   - No other release changed, and "Latest" is still 0.27.0.
7. **GitHub starts this repository's schedules late:** 6 to 14.5 hours, on all eight Mondays since 2026-11-09. The daily check is planned for 08:30 Asia/Jakarta and will rather come in the afternoon or the evening. Its first run by itself, on 2026-12-30, is still to be seen.

**For N3:**

- **The manifest** has the shape that `releases.rs` reads: `schema` 1, then `node.<series>`, `bun`, `pnpm` and `corepack`, each with `version` and `arch.<key>.{url, sha256, size}`. New is `macos_min` under the two macOS keys. Corepack has the same file under every key, and there is no `tag`.
- **Unpacking:** `download_under` calls `tar -xzf`. Node's files for macOS and Linux are `.tar.xz`, so it must be `-xf`.
- **Bun's file is a `.zip` on Linux too,** and GNU tar reads none. Arch always has `bsdtar`, since pacman needs its package, and Ubuntu's desktop has `unzip` but no `bsdtar`. *Recommended: use whichever is there, and name the package to install when neither is.* That needs no new crate.

## N3 results (2026-12-29)

**Built, and passing on every system:** on the owner's M1, and in the CI of its pull request (devid#263, run 52501564523) on macOS 15 with both chips, Ubuntu 24.04, Arch and Windows Server 2025, each time with the makers' real builds.

**What was checked:**

1. **Tests with a fake release:** `crates/cli/tests/node.rs` installs, switches, updates and removes a runtime, once without a Node of the user's and once beside a copy of nvm, and makes a project that needs another Node. The whole suite passes on the M1, on Ubuntu, and on Windows, where the test of the new project does not run.
2. **`scripts/node-e2e.sh`, with the makers' real builds,** passes on the M1, an Intel Mac, Ubuntu and Arch, in about a minute and in a throwaway home:
   - **Without a Node:** `devid new express` stops and names `devid node install`, and with `--yes` it installs Node 26 and makes the project. npm, npx, Corepack, Yarn (1.22.22, and 4.9.2 where a project names it), Bun, pnpm and a global package's command work. A folder's `.nvmrc` picks the series, for its commands too.
   - **An update** replaces Node 24 while a `node24` runs, and that program goes on.
   - **Beside a real nvm:** nothing is downloaded where nvm's Node fits, `node` in a new terminal changes only with `devid node use 24` and goes back with `own`, and not a byte of nvm's files or the shell's startup file changes.
3. **An update from 0.27.0 changes nothing:** without a Node from Devid there are no new commands and no `~/.devid/node`, and `node-latest` is not read.
4. **A shim costs nothing to notice:** `node -e 0` takes 0.03 s with and without it (the M1).
5. **On Windows,** `windows-e2e.ps1` runs them next to the runner's own Node.js 22, which stays the default until `devid node use 24`. `npm.cmd`, Yarn through Corepack, Bun, pnpm and a global package's command with quotes and `&` in its arguments work. An update replaces a Node 24 that runs, and `devid node remove 24` is refused until that program has ended.
6. **`uninstall --purge`** takes a Node.js along on Ubuntu, and the computer is as it was before `devid setup`.

**In CI,** for every pull request: a `node-e2e` job on Ubuntu 24.04 and on macOS 15 with both chips, the same script on Arch in `arch-e2e`, a Node.js part in `windows-e2e.ps1`, and a Node.js to remove in `linux-e2e.sh`.

**Found while those ran for the first time:**

- **A mistake of Devid's, on Windows,** seen in the code before CI got there: after an update while a Node ran, `devid node remove` looked only at the new `node.exe`, not at the one that was set aside and still ran, so Windows could stop the removal halfway. Now Devid says what runs and deletes nothing, and a test on Windows holds that.
- **Two mistakes of the tests:** GitHub's Macs have bash as the account's shell while the test wrote zsh's startup files, and its Windows names npm's folder for global packages itself (`npm_config_prefix`).
- **That folder of the user's wins** over Devid's, as npm's order of settings has it. Their global packages then stay where they were, and Devid links no commands for them.

**Not checked:** Smart App Control on Windows 11, Defender with its cloud protection on, a standard Windows account, and fish in a new terminal. The hints for a missing `libatomic.so.1` or `unzip` ran in unit tests only, since the test systems have both. The first three belong to the rc's checks in N6.

**Decided while building:**

- **A global package's command** gets a link in `~/.devid/bin`, as `node` has, while Devid's Node is the default. `npm install -g` and `npm uninstall -g` through Devid's npm add and remove it at once.
- **The `PATH` of a site's command:** the chosen Node when it is Devid's, then Devid's commands, then the user's Node when that is the choice, then the login shell's `PATH`. So `php` stays Devid's whatever an npm package brings.
- **A project made on another Node than the default** gets that series as its site's setting, so its commands go on working.
- **Removing the default Node** makes the user's own the default if there is one, else Devid's newest remaining series. Bun and pnpm work the same.
- **`devid node use`** says what a new terminal runs now and what it will run, and asks. If the version manager's line comes after Devid's in the startup file, it says that nothing changes in a terminal, and `devid doctor` reports it with the fix.
- **`devid new --yes`** installs a missing Node without asking. Without it, a script stops and changes nothing.
- **Corepack** neither asks before it downloads a Yarn nor writes a `packageManager` into the user's `package.json` (`COREPACK_ENABLE_DOWNLOAD_PROMPT=0`, `COREPACK_ENABLE_AUTO_PIN=0`).
- **On Linux** a missing `libatomic.so.1` (Node 26) stops an install before the download, and a missing `unzip` or `bsdtar` (Bun) stops it too, each with the package to install.
- **On Windows** a runtime that runs now can be updated, but not removed: Devid says so instead of leaving half of it.

**For N4:** `status` carries `node` (what is installed, the defaults, the sites' settings and a download's progress). The user's own copies are looked up only by `devid node list`, since that starts a shell. A stopped `devid new` carries `needs_node` with the range and the version found, so the app can offer the install.

## N4 results (2026-12-29)

**Built: `devid new --pm`, `devid mcp`, the TUI and the app.** The owner approved the app's boards on 2026-12-29 (D-026): page "Fase 21: Node.js" of the "Devid Redesign" canvas, with 8 boards of the Node.js page and a site's page, and 2 of the New project sheet. The owner's own try of the page is what is left of N4.

**What was built:**

- **`devid new --pm npm|pnpm|yarn|bun`** for the nine Node.js templates, in the CLI, the TUI's wizard and `devid mcp`'s `new_project`. The framework's create tool still runs through npm, which comes with every Node.js. The chosen manager then installs the packages and runs the dev server.
- **A manager that is not here** stops the job before the folder is made. The CLI and the TUI offer Devid's, `--yes` installs it without asking, and the project goes on.
- **`node_versions` in `devid mcp`,** a tool that only reads: Devid's versions, the user's own, the defaults and the sites with a version of their own. There are now 14 tools, and 24 with `--allow-changes`.
- **The TUI's Node.js page** (key 3; the pages after it moved up by one): each version and tool with Devid's copy and the user's side by side, install, default and remove, what a new terminal runs, and the sites with a version of their own. A site's menu has "Node.js version…".
- **The app's Node.js page,** after PHP in the sidebar, whose chip has the default's series: what a new terminal runs and the choice of the default, each version and tool with Devid's copy and the user's side by side, and the sites with a version of their own. Installing a series or a tool the user already has asks first. Where the terminal still runs the user's own although Devid's is the default, a row says which line of which file to move, and opens that file.
- **A site's page in the app** has a Node.js row: what the project asks for, or a series the user picks. It offers the one that is not here. A command that still runs on the Node.js the site had before says so, with a Restart button.
- **The app's New project sheet** has the package manager. What is missing (Node.js, or the manager) is named with its size, and "Install and create" installs it first. A framework that wants a newer Node.js than the one here offers that one, and tries again.
- **New in the daemon's API** for the app: `node_available` (the newest builds and their sizes, without starting a shell), `usual` and `offer` in `node_list`, the Node.js of a running command in `status`, and `new_templates` says whose Node.js a project and Laravel's starter kits would get.

**What was checked, on the owner's M1:**

| Check | Result |
|---|---|
| React, Next.js, Nuxt, SvelteKit, Astro and Express, each with pnpm 12.31.0, Yarn 1.22.22 and Bun 1.5.0 | all 18 projects are made, and their dev servers answer 200 |
| `scripts/new-e2e.sh`, six `--pm` projects on a home without Node.js | all six are made and answer over HTTPS; the first one also gets Devid's Node.js and pnpm |
| `scripts/node-e2e.sh`, with Devid's Yarn on nvm's Node.js, also beside a Yarn of the user's | all 28 checks pass; nvm's `node`, its files and the shell's stay as they were |
| The app's page in WebKit, against a real daemon on a home of its own: install, choose, keep the user's own, remove; a site's row with a running command; a React project with Bun on a computer without Node.js; light and dark | all as on the boards; the project gets Node.js 26 and Bun 1.5.0 first, and is made |
| `crates/gui/tests/page.mjs`, with the daemon's own `node_list` and templates | the questions, the toasts, the site's row, and what New project installs first |
| The TUI in a real terminal: the page, its menus, and a Vue project with a pnpm that was not here | the wizard offers pnpm, downloads it and makes the project |

The weekly template check runs the six `--pm` projects too.

**Found while building:**

- **pnpm 12 stops Nuxt's install** with `ERR_PNPM_IGNORED_BUILDS`: it runs no package's build script until the project approves it, and exits with an error. npm, Yarn and Bun do not stop there. Devid then runs `pnpm approve-builds --all`, installs again, and says so in the project's notes. The approval is in the project's `pnpm-workspace.yaml`.
- **`pnpm run dev -- --port 5173`** hands the `--` on to Vite, which then ignores the port. Only npm gets a `--`.

**Decided while building:**

- **Devid's Yarn can be installed on its own** (`devid yarn install`, 0.5 MB), as Bun and pnpm can. Before, it came only with Devid's Node.js, so `--pm yarn` beside the user's own Node would have downloaded 31 MB for nothing. It is still Corepack, and gets the Yarn a project names. While a Node.js of Devid's is there, it stays.
- **Removing one of Devid's series clears the setting of the sites that were set to it,** unless the user has that series too. They go by their own files again, else the default, and Devid says which sites. A setting for a Node.js that is gone would only show an error.
- **`devid doctor` checks the sites' versions** only once Devid has a Node.js or a site has a setting, so an update to 0.28.0 brings nobody a new warning.
- **Small additions to the boards:** a row for a series the user has and Devid does not offer, and "Back to the form" in New project after an install that failed.

**Fixed on the way:**

- Removing the last of Devid's runtimes left an empty `~/.devid/node` behind.
- **A site whose `.nvmrc` asks for a version that nvm does not have** got no Node.js at all while Devid had none of its own: its command ended with `npm: command not found`, as in 0.27.0 and before. It now runs on nvm's default, as it already did once Devid has a Node.js, and the app still says which version is missing. Found while setting up the test copy of the app for the owner's try.
- **`devid.exe` has 8 MB of stack for its main thread,** as on macOS and Linux, instead of Windows' 1 MB. With N4's commands, a debug build overflowed it while reading its arguments, so the pull request's three Windows jobs failed.
- **Closing the app's dialogs,** asked by the owner during the try: every dialog has an X, closes with Esc and with a click outside, and asks first when something would be lost (D-026, amended). Esc now works wherever the focus is; before, it did nothing after a click on a button or on the dialog's text.
- **Add to PATH on the Node.js page,** asked by the owner during the try (2026-12-30): the ⋯ menu of each of Devid's versions and tools has it while new terminals miss Devid's commands. The row then says "not on PATH", unless the Default card says so for all of them. It is the same one line per startup file as Settings' button (D-053), so it brings all of Devid's commands at once, and the entry's hint says that. A copy of the user's own has no such entry, since its PATH is its manager's. The toasts after an install and after "Use Devid's in the terminal" now point there, where the second one used to say that a new terminal was enough.

**Not checked:** Windows and Linux, beyond a clippy run of the daemon and the CLI for both, and the page's own wording for them; their end-to-end tests run in CI with the pull request. The app was built as a test copy for the owner's try, and its window opens on the Node.js page and talks to its daemon; what it draws was checked only in WebKit without the window around it.

**Left:** the owner's try of the app's page.

## N5 results (2026-12-30)

`devid new ghost` makes a Ghost site, on SQLite or with `--db mysql`, in the CLI, the TUI, the app and `devid mcp`. A folder that Ghost-CLI installed is recognized as Ghost. The owner had asked for the milestone after the question whether Ghost stays in this phase, so it stays.

**What was checked, on the owner's M1, with Ghost 6.85.2, Ghost-CLI 1.35.1 and Node.js 26.15.1:**

| Check | Result |
|---|---|
| `scripts/new-e2e.sh ghost ghost-mysql`, on a home without Node.js | both sites are made (33 s with Devid's Node.js and pnpm downloaded first, then 21 s) and answer 200, 4 s after the first visit, with no 503 before it; an account, a login and an uploaded image work on both |
| Requests all through a start, with nginx, Caddy and Apache | none got Ghost's 503 page |
| One minute idle | the site stops, and the next visit gets its page in 1.8 s |
| Mail | Ghost's welcome letter and its password reset arrive in Devid's Mail |
| The same Ghost under another name (`devid link`) | every link on its page has the new address |
| Devid's MySQL at 9.7 | `--db mysql` is refused before anything is made, and says how to switch; the lists show why |
| A pnpm 10.2.0 of the user's | Ghost gets Devid's pnpm; without one, Devid offers it and says why |
| The app's New project sheet in WebKit, against a real daemon, light and dark | a SQLite and a MySQL site made from the page |

The unit tests, the CLI tests with a stand-in Ghost-CLI, and clippy for macOS, Linux and Windows pass. The weekly template check has both Ghost sites, and `scripts/windows-e2e.ps1` makes both on Windows and prints how long the first visit took.

**Decided while building:**

- **The first visitor waits for Ghost,** as for any other sleeping site. Ghost's own 503 cannot be told from its maintenance mode, so Devid does not judge the visitor's answer. While an on-demand Ghost starts, a file `run/booting-<site>` sends its requests to the daemon, and the daemon asks Ghost for `/robots.txt` until that is no longer 503. After 300 s visitors get Ghost's own answer (120 s in rc.1; the owner raised it on 2026-12-30, after the rc's check on the VPS).
- **The address and the port come from Devid at every start,** as environment variables, which Ghost puts before its config. So a new link name, another HTTPS port and an existing `localhost:2368` Ghost all work without editing its files.
- **MySQL 8.4 only,** as Ghost supports. MariaDB and PostgreSQL are not offered.
- **The password never goes on a command line.** Ghost is installed on SQLite, and Devid then writes the MySQL account into `config.development.json`.
- **No `--pm`:** Ghost installs itself with pnpm, version 11.10.0 or later.
- **Mail always goes to Devid's Mail port,** also while Mail is off; Devid then says how to turn it on.

**For the guide (N6):**

- The account is made at `/ghost`.
- Scheduled posts wait while the site sleeps. `devid cmd on-demand <name> dev --idle 0` keeps it running.
- A theme's edits show at once; a new file needs a restart.
- **Moving or renaming the folder breaks a Ghost,** since Ghost writes absolute paths into its config and its `current` link. A new name comes from `devid link`.

**Fixed on the way:** a pnpm or Yarn of the user's that does not say its version was shown as "('s launcher)". It is now named by its path.

**In the CI of its pull request** (devid#265), on GitHub's runners:

| | Made in (SQLite, MySQL) | First visit | Started again |
|---|---|---|---|
| Ubuntu 24.04 | 17 s, 7 s | 4 s, 6 s | not measured |
| macOS 15, Apple silicon | 22 s, 15 s | 4 s, 7 s | not measured |
| Windows Server 2025 | 226 s, 138 s | 34 s, 66 s | 14 s, 14 s |

So Ghost is slow on that Windows, and the visitor sees Devid's "Starting" page meanwhile. The guide says so.

**Not checked:** how long Ghost's first start takes on a real Windows, since the VPS could not be reached on 2026-12-30, and Ghost on a Windows without the Visual C++ runtime, which GitHub's runners have. Ghost has no design board of its own; its sheet follows the approved one for the other templates.

## N6: the guide, the rc and the release

**The guide** is a pull request in `devid-site`, in English and Indonesian: a page for Node.js, Bun, pnpm and Yarn, Ghost and `--pm` on the New project page, the pages that say Node is the user's own, the landing page's copy of the app, and 0.28 on the roadmap. The site is live, so it is merged with 0.28.0 and not before. The README changes in the 0.28.0 pull request for the same reason.

**0.28.0-rc.1** comes first, as a pre-release: `devid-latest`, `devid self-update` and every install stay on 0.27.0. The template check now makes the two Ghost sites on an Intel Mac too, where only the spike had run one.

**On the owner's M1 beside nvm, on one Linux VM and on a real Windows,** with a record of the machine before and after:

1. rc.1 goes over the installed 0.27.0 with `DEVID_VERSION=0.28.0-rc.1`. `devid doctor` says "all good". Sites, settings, databases and accounts are as before, and so are `node`, `npm` and the shell's startup files.
2. `devid node` finds the user's own copies and downloads nothing. `devid node install` and `devid node use` ask first, `own` gives the terminal back, and removing all of it leaves nothing of Devid's Node.js behind.
3. `devid new ghost` with SQLite and with MySQL 8.4: the page, an account at `/ghost`, an upload, a letter in Mail, the idle stop and the next visit. On Windows, how long the first visit takes.
4. A Node.js project with another package manager (`--pm`), and a site whose `.nvmrc` asks for another series.
5. The app's Node.js page and New project's Ghost.
6. On Windows: Smart App Control, Defender with its cloud protection on, and a standard account.
7. The owner's own try, with a Ghost site of theirs.
8. `devid self-update` from rc.1 to 0.28.0 once that is out.

**Then 0.28.0:** its version pull request with the README, the release, the guide, and the closing docs.

### rc.1 results (2026-12-30)

0.28.0-rc.1 was published at 05:22 UTC (run 52682857698): 11 files that match `checksums.txt`, and `devid-latest` and GitHub's Latest still on 0.27.0. Before it, CI made both Ghost sites on an Intel Mac for the first time: made in 99 s (SQLite) and 81 s (MySQL 8.4), with the first page after 12 s and 19 s.

**On the owner's M1** (macOS 27.3, nvm with Node 24.24.0 and 24.22.3, DBngin's MySQL and PostgreSQL running):

| Step | Result |
|---|---|
| rc.1 over 0.27.0 | 4 s, a site away for about 0.6 s; settings, the 15 sites, databases, `node`, `npm` and the shell's startup files as before; doctor all good |
| `devid node` | finds nvm's two versions and its pnpm, and downloads nothing |
| `devid node install 24`, which nvm has | says so and stops without `--yes` |
| `devid node install 26` | 31 MB; `node26` works, and `node` stays nvm's |
| `devid node use 26` | says beforehand that nvm's folder comes first on PATH, so the terminal keeps nvm's; with `--yes`, doctor names that as a problem with its fix, and `own` clears it |
| Ghost on SQLite | made in 11.4 s; first page after 3.4 s, after idle 1.6 s |
| Ghost on MySQL 8.4 (3307, beside DBngin's 3306) | made in 17.2 s; first page after 7.6 s, after idle 1.5 s |
| In both: an account at `/ghost`, signing in, an uploaded image, the letter in Mail, the idle stop | passed; 178 MB and 233 MB of memory right after use |
| Vite with `--pm bun` | Devid's Bun installed without a question (`--yes`), first page after 0.9 s |
| `.nvmrc` | 22, which is not there: the command says so and runs on nvm's default; 26: Devid's |
| `devid mcp` | 14 tools, 24 with `--allow-changes`; `node_versions` answers |
| Removing Node.js, Bun and Corepack | nothing of them is left in `~/.devid` |

Found on the way, none of it new in 0.28:

1. **A site whose folder is missing loses its "on demand" setting** at the next change of any setting: without the folder its type is no longer a proxy, so `drop_stale_on_demand` (D-054) forgets it. The two folders this happened to were gone before the test. For a folder that was only moved, or is on a disk that is not mounted, the setting should stay. Fixed after 0.28.0 (D-054, amended 2026-12-30).
2. **`devid unlink` keeps the site's settings** (`[apps.<name>]`), and `devid app reset` no longer finds the site.
3. `devid node use own --site <name>` answers that "own" is not a series, without naming `default`, which is what takes a site's choice back.

**On an Ubuntu VM** (24.04.5 on GNOME, 4 GB, with no Devid, Node.js, curl or git before; `curl` and `libnss3-tools` installed as the guide says):

| Step | Result |
|---|---|
| 0.27.0 with its app, then rc.1 over it | 38 s, then 5 s; one failed request in 47; settings, site, `.bashrc` and `.profile` as before; doctor all good |
| `devid node` on a computer with no Node.js | says so, names `devid node install`, and downloads nothing |
| `devid node install 24` | 32 MB, no question where there is no Node.js to keep; `node`, `npm` and `npx` work in a new terminal; `own` and `remove` leave a terminal without `node`, as before |
| `devid new ghost` with no Node.js, no terminal and no `--yes` | stops, and names `devid node install` |
| The same with `--yes`, on SQLite | 58 s with Node.js 26 and pnpm; first page after 11 s, after idle 4.7 s |
| Ghost on MySQL 8.4, which Devid installed in 22 s | made in 21 s; first page after 24 s, right behind the other one's start, after idle 5.2 s |
| In both: an account, signing in, an uploaded image, the letter in Mail, the idle stop | passed; 297 MB and 308 MB of memory right after use |
| Vite with `--pm bun`; `.nvmrc` | made in 15 s, first page after 0.5 s; 22, which is not there, is said and runs on 26; 26 is Devid's |
| The installed app, on a virtual screen (Xvfb) | the Node.js page and Ghost's sheet are right, and **Ghost was made from the app**; it was finished although the app was closed after 3 s |
| `devid mcp` | 14 tools, 24 with `--allow-changes` |
| `devid uninstall --purge --delete-databases` | nothing of Devid's is left; `.bashrc` and `.profile` are byte-identical to before |

**On the Windows VPS** (Server 2025, now with 2 processors and 2 GB, Defender on with its cloud protection, no Visual C++ runtime, no Node.js; Devid's MySQL, PostgreSQL and MongoDB running):

| Step | Result |
|---|---|
| rc.1 over 0.27.0 | 77 s; settings, sites, databases and PATH as before; doctor all good. The site was away for 63 s, 60 s of which the old MySQL took to be ended: it had started while the VPS's clock ran 15 hours ahead, as in phase 20 |
| `devid node install 24`, `use`, `own`, `remove` | 38 MB in 16 s; `node`, `npm` and `node24` work, and PATH is as before afterwards |
| Ghost on SQLite, with Node.js and pnpm | made in 25 minutes; Ghost's first start took 199 s, after idle 28 s |
| Ghost on MySQL 8.4 | made in 20 minutes; first page after 235 s |
| In both: an account, signing in, an uploaded image, the letter in Mail | passed, so better-sqlite3 and sharp run without the Visual C++ runtime; 245 MB and 216 MB of memory |
| The idle stop | passed, tried with SQLite |
| Vite with `--pm bun` | **failed** with the name `rc28-vite`, see 4 below; with `vbun` made in 56 s, first page after 16 s |
| `.nvmrc` | 22, which is not there, is said and runs on 26; 26 is Devid's |
| Defender | no detection. It used about 84% of the processors while Ghost's tens of thousands of files were written |

Found there:

4. **nginx on Windows refused every proxied site with a name of 6 characters or more** that is not passed its own Host: Vite, React and the like. Devid gives such a site a map with `https://<name>.test:443` as a key, and nginx's hash buckets are one cache line by default, which its Windows build takes to be 32 bytes. The whole new config was refused, so the site could not be made or linked. Not new in 0.28: every Devid for Windows has it. The end-to-end test's site is called `app`, so it never showed. Linux and Intel Macs have 64 bytes, by calculation enough for 28 characters. **Fixed for 0.28.0:** both hashes have 256-byte buckets, tried with nginx itself on the VPS with names of up to 32 characters, and the Windows end-to-end test links a site with a name that long.
5. **The Starting page ended after 120 s,** and a Ghost that needs 199 s then showed its own 503 page, which does not reload. **Raised to 300 s for 0.28.0,** on the owner's word.
6. **A new site cannot be opened for the first 0.3 to 0.8 s** after Devid says that it is ready: nginx for Windows takes that long to take over the new config, and the browser's handshake fails meanwhile. Loading the page again is enough. Not changed.

Both machines are as they were, but for rc.1, which stays on the VPS for the update to 0.28.0, and Ubuntu's own update of `libcurl`.

**Not checked:** the app on the VPS, a standard Windows account, and Smart App Control, which Windows Server does not have. 4 and 5 came after rc.1, so the build for 0.28.0 is to be tried on the VPS before it is released, with `devid new vite` and a long name. The guide's figures for Ghost on Windows (2 to 4 minutes) need the VPS's next to them.

### 0.28.0 results (2026-12-30)

**The dry run's Windows build was tried on the VPS before the release,** as a second Devid with a home and ports of its own beside the installed rc.1, for the two fixes that came after rc.1:

- `devid new vite` with Bun and a name of 32 characters: made in about 80 s with Node.js included, and its page opened. In rc.1 a name of 9 characters failed.
- A stand-in for a slow Ghost that answers 503 for 200 s: its visitor got the Starting page after 0, 61, 126 and 191 s, and the site itself after 208 s.

**0.28.0 was published** at 09:48 UTC (run 52720570308, main c8757eb). It is GitHub's Latest, `devid-latest` has it, and the 11 files in both match their checksums. For about a minute afterwards GitHub's `releases/latest` still led to 0.27.0, so `devid self-update` said that rc.1 was the newest. The guide (devid-site#32) went live with it.

| | Owner's M1 | Windows Server 2025 VPS |
|---|---|---|
| `devid self-update` from rc.1 | 4 s, 0.6 s without an answer from nginx | 22 s, a site answers 24 s after the start |
| Sites, settings and PATH | same | same |
| Databases | DBngin's kept their processes, and so did cloudflared | MySQL, PostgreSQL and MongoDB came back |
| `node` in a terminal | the owner's own, from nvm, as before | none, as before |
| `devid doctor` | all good | all good; no Defender detection |

**The owner's try:** a copy of the app built from the release branch, with a home of its own, was opened for them on the M1. Their answer was "Lancar, rilis 0.28.0". The copy's records show no Ghost site made by the owner, so N6's own condition rests on that answer.

**Not checked:** `devid self-update` on Linux by hand (the release's own tests do it on Ubuntu), the app on Windows by hand, a standard Windows account, and Smart App Control.

## Milestones

| # | Milestone | Done when |
|---|---|---|
| N1 | **Spike:** the programs, the shims beside other version managers, and Ghost | the answers are in this doc, and D-072 is confirmed or changed to match them |
| N2 | **The pins** in `devid-binaries`: the daily check, the smoke tests and `node-latest` | a manifest is published after every program passed on its own runner; a wrong checksum and a broken program are both refused |
| N3 | **The daemon and the CLI:** install, choose, update, remove, shims, commands, doctor, uninstall | unit and CLI tests with a fake release; an end-to-end test on macOS, Ubuntu, Arch and Windows, one of them beside nvm; an update from 0.27.0 leaves the user's `node` as it was; nothing is downloaded where the user's own copy fits |
| N4 | **The TUI, the app and `devid mcp`,** and `devid new --pm` | the owner approved the Node.js page's board first (D-026) and tried the page; the weekly template check covers pnpm, Yarn and Bun |
| N5 | **Ghost:** the template, the preset, the app's sheet | `devid new ghost` makes a site on every platform N1 allows, with SQLite and with MySQL 8.4, and the weekly check covers it |
| N6 | **Docs and release:** the README, CONTRIBUTING, PROJECT_CONTEXT, the guide in English and Indonesian, an rc and the release | the rc passes on the owner's M1 beside their own Node, on a Linux VM and on the Windows VPS, and the owner has made a Ghost site with it |

- **The release** is planned as 0.28.0, on macOS, Linux and Windows at once. If Ghost holds it up, N1 to N4 can ship first and Ghost follows in 0.29.0.
- **CLAUDE.md** and D-035 say that Node is the user's own. Both change with the release, CLAUDE.md only with the owner's OK, which came on 2026-12-30.

## Questions for the owner

Answered on 2026-12-28; see "Owner's answers".

1. **Node series:** 22, 24 and 26, with 26 as the default? *Recommended: yes. 22 is there for macOS 12 and older projects, until April 2027.*
2. **Downloads:** straight from the makers, checked against our manifest, instead of mirrored in `devid-binaries`? *Recommended: yes. Security fixes arrive sooner, and we do not redistribute Bun.*
3. **Publishing the pins:** may the daily check publish by itself when every test passes? *Recommended: yes, as the weekly PHP check already starts a release by itself.*
4. **A computer that already has Node:** keep the user's as the default until they change it? *Recommended: yes. Nobody's terminal should change with an update.*
5. **Yarn:** through Corepack? *Recommended: yes, since each project names its own Yarn.*
6. **Ghost's database:** SQLite by default, MySQL 8.4 as a choice? *Recommended: yes, as Ghost's own local install does.*
7. **Ghost's release:** together in 0.28.0, or on its own afterwards? *Recommended: together, unless N1 finds a problem on Windows.*

## Owner's answers (2026-12-28)

"Setuju, lanjut", for all seven recommendations, after one addition of the owner's: Devid detects a Node, Yarn, Bun and the rest that are already there, so nothing is installed twice ("What is already there").

## Not in this phase

- **Valkey** (compatible with Redis), with a simple viewer of its contents in the app: the next phase, as proposed to the owner on 2026-12-28. It gets a plan of its own.
- **Deno,** until someone asks. The pins make it cheap to add.
- **Python, Ruby, Go and Rust.** Their users have version managers (uv, rbenv, rustup), and Devid's proxy already serves their dev servers.
- **Exact patch versions** of Node side by side, and Node's Current releases. nvm does both.
- **Node on arm64 Linux** (D-057), and musl.
- **Ghost in production,** its newsletters through Mailgun, and moving a site to a server.
