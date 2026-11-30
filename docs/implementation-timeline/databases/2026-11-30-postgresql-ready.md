# PostgreSQL counts as running only once it takes connections

> Date: 2026-11-30 · Branch: `fix-pg-ready` · Decision: D-061 (readiness, Phase 14 D2)

CI on `main` after #172 ([run 46328865119](https://github.com/hadziqmtqn/devid/actions/runs/46328865119)) failed in `db-e2e (ubuntu-24.04)`. `devid db start postgresql` said that PostgreSQL ran, and the `psql` right after it got "FATAL: the database system is starting up".

## Why

- **Devid's rule:** a database counted as running once its port answered and its own socket existed.
- **PostgreSQL's order:** it opens both first, then runs its startup process, and turns every connection away until that process is done.
- **How long that takes:**
  - about 300 ms on that CI runner;
  - 5 to 26 ms on the M1 after a clean stop;
  - after a crash, the whole WAL replay.
- **Who connects right after a start:** `devid db user add`, and `devid new` with a PostgreSQL database, besides the user's own app.

## What changed

- **`Spec.ready_in_pid_file`,** set for PostgreSQL only: the server also counts as starting until its `postmaster.pid` names the child and says `ready` on its eighth line. That is what `pg_ctl -w` waits for. A file left by a crash names another pid, so it does not count.
- **`Spec::waits()`** keeps the three conditions in one place for `state()` and `watch()`.
- **Tests:**
  - the eighth line as PostgreSQL writes it;
  - a fake server through the supervisor: a stale file, then `starting`, then `ready`;
  - the CLI tests' fake PostgreSQL writes the eighth line too.
- **ARCHITECTURE.md** describes the readiness rule.

## Checked

- **Locally:** `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` pass. `cargo test --no-fail-fast` passes, 191 tests with a fake `HOME`, plus `passwd_home_matches_home` alone.
- **On the M1, with the real PostgreSQL 18.7 on a throwaway home** (spare ports, PostgreSQL on 5433 next to DBngin's 5432):
  - **30 starts with 0.23.0, each with a connection right after it:** none came early, also with the daemon at background priority. PostgreSQL is ready 5 to 26 ms after it opens its port, and Devid looks every 100 ms. The pid in `postmaster.pid` is the one Devid started.
  - **After a crash**, a `SIGKILL` of that throwaway postmaster after 3 million rows of WAL:
    - 0.23.0 said "running" 107 ms after the port opened, during the replay, and `psql` was turned away ("the database system is not yet accepting connections");
    - with the fix, `devid status` said "starting" through 0.76 s of replay and "running" 103 ms after "ready to accept connections", and `psql` got `1`.
  - **`scripts/db-e2e.sh`** with the fix passes in 51 s: MySQL 8.4.13 on 3307, PostgreSQL 18.7 on 5433 and MongoDB 8.0.38 on 27017, their accounts, PostgreSQL moved to another port, and all three back after a daemon restart.
