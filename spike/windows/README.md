# Phase 17 W1: the Windows spike

The scripts behind `docs/roadmap/phase-17.md`, "W1: what the spike must answer". They run on GitHub's Windows runners through `.github/workflows/spike-windows.yml`, which runs on every push to a `spike/windows-*` branch. Results land in each job's summary and in its artifact (`C:\w1\out`, `C:\w1\logs`).

| Job | Script | Questions |
|---|---|---|
| `build` | `build_summary.py` reads `cargo check` | 14 |
| `web` | `web.py` | 1 to 6, 8 to 11, 13 |
| `db` | `db.py` | 9 (databases), 1 (their runtime DLLs) |

## Helpers

- `common.py`: the result rows, downloads and process helpers.
- `winjob.py`: kill-on-close job objects, a job's processes, and processes under a restricted token (no admin rights).
- `pool.py`: way (a) of running PHP on demand. It holds the port and hands the listening socket to php-cgi as its standard input.
- `relay.py`: way (c). A relay in front of php-cgi processes on ports of their own.
- `dns_server.py`: a stand-in for `crates/daemon/src/dns.rs` on port 53, over UDP and TCP.
- `browser.py`: Chrome, Edge and Firefox, headless, through Selenium.
- `bindtest.py`: which ports a process can listen on.
- `pipe_test.py`: the named pipe's access list, checked against a second local user.
- `job_daemon.py`: a stand-in daemon whose children must end when it is killed.

## Not here

The questions that need the VM: the Visual C++ runtime on a machine without it, the firewall prompt, WSL, the logon task, Smart App Control and the app. A runner is Windows Server 2025 with UAC off, so nothing on it shows what a desktop user sees.
