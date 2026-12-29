# Phase 21 N1 spike: Node.js, Bun, pnpm, Yarn and Ghost

The scripts behind "N1 results" in `docs/roadmap/phase-21.md` (D-072). Each works in the folder it
is given, with a `HOME` of its own, and the user's own Node, npm settings and `~/.ghost` are not
touched. Two are for a throwaway computer only: `managers.sh` with `INSTALL=1` installs Node with the
system's package manager, and `windows.py` changes Windows settings and runs other installers.

- `fetch.py <rt> [name ...]` downloads the newest Node.js 22, 24 and 26, Bun, pnpm and Corepack from their
  makers, checks each against its maker's checksum, and prints the sizes.
- `shim.rs` stands in for Devid's shims: one program, hard-linked as `node`, `npm`, `npx`,
  `corepack`, `yarn`, `pnpm` and `bun`, that picks the Node series a project asks for.
- `shims.sh <rt> <work> [nvm.sh]` tries those shims: the choice of series, npm's scripts, `npx`,
  child processes and workers, `node-gyp`, global packages, new terminals beside nvm, and Yarn 1 and 4.
- `managers.sh <rt> <shims.sh's work> <new>` puts the shims beside the real nvm, fnm and Volta, in
  zsh, bash and fish, then runs `detect.py`, which lists the Node, npm, pnpm, Yarn, Bun and Corepack
  that are already there, whose they are, and their versions.
- `ca.sh <rt> <work>` checks `NODE_EXTRA_CA_CERTS` in each Node and in Bun.
- `ghost-install.sh <rt> <shims.sh's work> <new>` runs Ghost-CLI's local install with the shims first
  on `PATH`, and stand-ins for Python, `make` and the compilers that only note that they were called.
- `ghost-run.py <node> <Ghost's folder> <port>` starts Ghost in the foreground, times it, reads its
  memory and stops it as Devid stops a command.
- `ghost-site.sh <devid> <node> <Ghost's folder> [servers]` serves that Ghost from a throwaway Devid
  on spare ports, started by its first visit, and makes an account, signs in and uploads an image
  through nginx, Caddy and Apache, with SQLite and MySQL 8.4.
- `windows.py <rt> <work> shims|managers|ghost|site` checks the same on Windows.

`.github/workflows/spike-node.yml` runs all of it on GitHub's macOS, Ubuntu and Windows runners and in
an Arch container. A line with `DIFF` or `FAIL` marks what differs from what was expected; the run
itself stays green.
