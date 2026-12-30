# Devid

Native local PHP and Node.js development app for macOS, Linux (Ubuntu and Arch, D-057, D-059) and Windows 11 (D-066); Herd-like, no Homebrew, no VM. Rust workspace: `crates/daemon` (the library), `crates/cli` (the `devid` binary, with the TUI) and `crates/gui` (the desktop app, Tauri v2; D-023, D-069). All logic stays in the daemon (D-012).

## Read first

- `docs/README.md` is the entry point. Start with `docs/structure-of-app/PROJECT_CONTEXT.md`, then `ARCHITECTURE.md` and `DECISIONS.md`.
- The docs are the source of truth for plans and decisions. Update them instead of this file.
- The approved UI prototype lives outside this repo at `/Users/meowpush/Projects/devid-prototype/redesign/` (D-026).

## Current stage

The phase table in `PROJECT_CONTEXT.md` says what is done and what is next; each phase has a plan in `docs/roadmap/`. Before pushing, run `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test`, and the last two with `-p devid-gui` too when the app changes; CI (`.github/workflows/ci.yml`, Ubuntu and Windows) runs the same checks on every PR. Spike scripts stay in `spike/`.

## Hard constraints

- Target machine (D-052): Apple M1, 8 cores, 8 GB RAM, macOS 26. Idle RAM, CPU and battery cost matter in every design choice, and RAM is the tightest. Intel Macs stay supported, so work that is heavy on 2 cores still needs a reason.
- No Homebrew and no VM dependency at runtime.
- PHP 8.3, 8.4, 8.5 and 8.6 (see D-009 and D-062), started on demand: static builds with php-fpm (`pm = ondemand`), or on Windows the PHP project's NTS builds with php-cgi in a pool the daemon runs (D-066).
- Node.js 22, 24 and 26, Bun, pnpm and Yarn can come from Devid too, straight from their makers (D-072). Where the user has a Node.js of their own, it stays the default until they change that: never install a second copy unasked, and never edit nvm's, fnm's or Volta's files.
- One global web server: nginx by default, Caddy or Apache as alternatives (D-015); Apache on macOS only.
- What differs per operating system stays behind `crates/daemon/src/platform/`, `crates/daemon/src/sys/` and `crates/gui/src/os/` (D-019), so check a change on the other systems too: paths, separators, wording.
- Databases: Devid runs its own MySQL, MariaDB, PostgreSQL and MongoDB (D-061, D-071) next to DBngin's, which the owner still uses; never start, stop or touch DBngin's servers.

## Working rules

- Reply to the owner in Bahasa Indonesia. Code, comments and docs are in English.
- Work in a git worktree per task, so every change is auditable on its own branch and PR. Use `git worktree add ../devid-worktrees/<branch> -b <branch>`, open a PR to `main` and merge from there. Do not commit directly to `main`; the only exception was the initial commit. Gitignored build caches (for example `spike/php/source`) stay in the main checkout; point to them instead of rebuilding them in a worktree.
- Commit and push only on request. Do not add a "Generated with Claude Code" line to PR or issue text.
- Ask before any installer or system-level change: sudo, LaunchDaemons, `/etc/resolver`, CA trust.
- Do not break the running cloudflared tunnel (`com.cloudflare.cloudflared`). It targets `php artisan serve` on `127.0.0.1:8000` and ports 3xxx. Valet was removed on 2026-11-03, and Devid serves every `.test` site.
- When a decision is made or reversed, append it to `docs/structure-of-app/DECISIONS.md`. Never delete an entry; mark it superseded.
