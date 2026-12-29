# Phase 21 Plan: Node.js, Bun, pnpm and Yarn, and Ghost in `devid new`

> Scope: Devid installs and picks Node.js, Bun, pnpm and Yarn on macOS, Linux and Windows, in the daemon, the CLI, the TUI, the app and `devid mcp`, and `devid new ghost` makes a Ghost site on them (D-072)
> Verified against: 2026-12-28 (Devid 0.27.0, main 98015f4; nodejs.org's release index and schedule; the releases of Bun, pnpm, Yarn and Corepack; the source of Ghost-CLI's main branch, 1.35.1 on npm, and the npm packages of Ghost 6.85.2 and better-sqlite3 13.2.0). The plan was read from those, not run; what was run since is in "N1 results so far" (the owner's M1, macOS 27.3)
> Status: accepted 2026-12-28 (D-072), with the owner's answers in "Owner's answers". N1, the spike, passed on the owner's M1 the same day and still has to run on Linux, Windows and Intel Macs; no Devid code is written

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
- **Linux:** Node 26 needs glibc 2.28 and Bun 2.17, below every distribution Devid supports.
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

- **A daily check** in CI finds new versions, downloads them, runs each on its own system (macOS on both chips, Linux, Windows) and only then writes the manifest. A security fix then reaches users within about a day of its release, without waiting for the weekly check or for us.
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

- **Where it looks:** the login shell's `PATH` (the user's `PATH` on Windows), and the version folders of nvm, fnm and Volta. For each program it keeps the version, the path and who installed it.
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
- **Interfaces:** `devid node [list|install|use|remove]`, `devid bun` and `devid pnpm` for theirs, a Node.js page in the TUI and the app next to PHP's, a Node.js row on a site's page, and `node_versions` in `devid mcp`.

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

## N1 results so far (2026-12-28, the owner's M1)

**On macOS with Apple silicon: go for the runtimes. Ghost works, and its memory is the owner's call (7).** Run on macOS 27.3 with the scripts in `spike/node/`, in a folder and a `HOME` of their own. The owner's nvm, npm settings, `~/.ghost`, sites and servers were the same afterwards. Linux, Windows and Intel Macs are still to be run.

1. **The programs** all start from an ordinary folder, with nothing signed by us. Node and Bun carry their makers' signatures, pnpm an ad-hoc one, and none links anything outside macOS.

   | | Node 22.24.0 | Node 24.24.0 | Node 26.15.1 | Bun 1.5.0 | pnpm 12.31.0 | Corepack 0.37.0 |
   |---|---|---|---|---|---|---|
   | Unpacked | 185 MB | 198 MB | 222 MB | 139 MB | 55 MB | 0.5 MB |
   | Oldest macOS | 11.0 | 13.5 | 13.5 | 13.0 | 11.0 | any |

2. **Shims:** hard links to one program work as `node`, `npm` and `npx`, with npm's scripts (one inside another too), `child_process`, `fork` and workers. The series follows `.nvmrc`, `.node-version` and `engines.node`, from a folder further up as well. `pnpm`, `yarn` and `bun` were used through their shims too. An install script that builds a native module with `node-gyp` works on Node 26, with the compiler and Python of Apple's command line tools.
3. **Beside nvm,** with Devid's series as the default, what wins depends on which line comes last in the shell's startup file. zsh and bash agree:

   | The last line | A new terminal | After `nvm use 24` |
   |---|---|---|
   | Devid's | Devid's 26 | **still Devid's 26**, and nvm says "system" |
   | nvm's | nvm's default, 22 | nvm's 24 |

   So with Devid's line last, `nvm use` stops working without a word. That confirms `own` as the default beside another Node, and the switch away from it must say this before it is made. fish, fnm and Volta were not tried.
4. **Detection:** the login shell lists every copy on `PATH` in 0.4 s, and reading nvm's folders takes 0.1 s. The owner's `pnpm` is Corepack's launcher, recognized by the `package.json` above the file it links to. Node itself has none there, so its version comes from the folder's name or from running it.
5. **Global packages:** one line, `prefix=…`, in the built-in `npmrc` of Devid's own npm sends them to a folder outside the runtime, and no file of the user's is written. `npm install -g npm` lands there as well, while the shim goes on using the npm that came with Node. Their commands still need a place on `PATH` (N3).
6. **Yarn:** through Corepack on Node 22, 24 and 26, a project gets the Yarn it names (1.22.22, 4.19.0), and 1.22.22 when it names none. `COREPACK_ENABLE_DOWNLOAD_PROMPT=0` keeps it from asking, and Corepack writes no pin into `package.json`.
7. **The CA:** without `NODE_EXTRA_CA_CERTS`, `fetch` refuses a site with a local certificate in all three Nodes and in Bun. With it, all four accept it.
8. **Ghost 6.85.2** (Ghost-CLI 1.35.1):
   - **Installed in 24 s** without a prompt, with Devid's shims for Node 26 and pnpm. **No Python, `make` or compiler was called.** It takes about 580 MB of disk; `du` says 1.4 GB, since pnpm's store and Ghost share their data on APFS.
   - **The command is `node current/index.js`,** which should also work as it is on Windows: `index.js` itself falls back to `development`. It stays in the foreground as one process and ends at once, with exit 0, on the SIGINT that Devid sends.
   - **Speed:** 6.0 s from the start to the page the first time, while it makes its database, then 1.2 to 2.3 s.
   - **Through Devid 0.27.0,** started on demand: the page, `/ghost/` without a redirect loop, an account, a login and an uploaded image all work through nginx, Caddy and Apache, and with MySQL 8.4 (through nginx and Apache). It stopped after its idle minute, and the next visit started it again.
   - **The site must get its own `Host`** (`pass_host` on). Without it the login answers 400.
   - **The first visit shows Ghost's "We'll be right back"** for a few seconds: Ghost opens its port before it is ready and answers 503 until then, and Devid only waits for the port. The `ghost` preset should wait until that 503 is over (N5).
   - **MySQL's password** was written into `config.development.json` after a SQLite install, and no process showed it. Ghost-CLI's own `--dbpass` would put it on a command line, so `devid new` should do the same (N5).
   - **Memory,** right after the first pages and after 12 to 15 s without a visit:

     | | Node 22 | Node 24 | Node 26 |
     |---|---|---|---|
     | After the first pages | 205 MB | 280 MB | 229 MB |
     | Idle | 140 MB | 280 MB | 225 MB |

     The plan's line was MySQL's 205 to 232 MB. Node 26, the proposed default, stays under it, and Node 24 goes over. It costs that only while someone uses the site, since it stops when idle. Per the go or no-go above, the owner decides.

**Left for N1:** everything above on Linux, Windows and an Intel Mac, on GitHub's runners; fish and PowerShell; fnm and Volta; copies from Homebrew, a distribution's packages and the Node.js installer; `npm.cmd` on Windows; and Defender.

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
- **CLAUDE.md** and D-035 say that Node is the user's own. Both change with the release, CLAUDE.md only with the owner's OK.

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
