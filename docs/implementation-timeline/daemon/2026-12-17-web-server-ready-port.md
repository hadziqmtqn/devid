# Fix: the web server counts as starting until its HTTP port answers

> Date: 2026-12-17 · Branch: `web-server-ready-port`

## Problem

PR #214 measured on the Win11 VM that, after a login, nginx's master made its worker 17.7 to 25.4 s after Windows created it, and only then did ports 80 and 443 answer. The supervisor called nginx running as soon as its process existed, since its `Spec` had no `ready_port`. So `devid status`, the doctor and the app said "nginx running" while no site answered. Caddy and Apache had the same gap.

## Fix

- `webserver::spec` sets `ready_port` to the config's `http_port` for every web server. The supervisor's `wait_ready`, which the databases already use, keeps it `starting` until the port answers, checking every 100 ms; once it is ready nothing polls.
- **macOS:** new direct connections to pf's redirect target hang there (2026-11-09 on the Intel Mac, 2026-11-20 and again 2026-12-17 on the M1: `nc -z 127.0.0.1 8088` answered once, then timed out five times, while port 80 answered every time). So a new `Spec.ready_redirect` is set to 80 when the helper's redirect is installed (`standard_ports`), and an answer on either port counts. With pf off on loopback (D-047) port 80 refuses and 8088 answers instead. Windows listens on 80 itself and has no redirect.
- `Supervisor::spawned`: a web server that has a process but is not ready yet is still reloaded when the config changes, and its local ports still count as its own when `apply` looks for busy ports. Before, both followed "running", which was true at spawn.
- The spec now depends on whether the redirect is installed, so installing or removing it restarts the web server once, at the next config change.

## Tests

- `supervisor::a_web_server_is_ready_once_its_port_or_the_redirect_answers`: starting while neither port answers, `spawned` all along, running once the redirect's port answers.
- `webserver::a_web_server_waits_for_its_http_port`: the ready ports of nginx, Caddy and Apache with and without the redirect, and on port 80.
- `servers::a_web_server_counts_as_starting_until_its_port_answers` (e2e): a fake nginx that holds its port while `web.hold` exists shows `starting`, takes a reload from a `devid link` meanwhile, and shows `running` once it listens. It fails without the fix.
- The fake nginx, Caddy and httpd now listen on the daemon's HTTP port (perl on Unix, as the database fakes do; a thread in the Windows stand-in), and each test daemon gets an HTTP port of its own (`test_ports`, `http_port`), since tests run side by side. `TEST_HTTP_PORT` is gone; the HTTPS port stays 18443, as nothing listens on it.

## Checks

- `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test` on macOS (M1), before and after merging main with #213 and #214 (2026-12-18).
- Not yet run: the Windows and Linux CI jobs, and a login on the Win11 VM.
