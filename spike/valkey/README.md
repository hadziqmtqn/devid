# Phase 22 C1 spike: Valkey

The scripts behind "C1: what the spike must answer" in `docs/roadmap/phase-22.md` (D-073). Each works
in the folder it is given, on 127.0.0.1 and spare ports, and touches no other server.

- `build.sh <work> [version]` builds Valkey from its official source, checked against Valkey's own
  checksum: on macOS for 12 and later, on Linux with zig for glibc 2.17 and later, and on Windows in
  MSYS2's own environment, with the runtime's DLL beside the programs.
- `spike.py <valkey> <new work> [check ...]` runs that server with the settings Devid would give it and
  measures it: start, stop, a kill, memory, wake-ups, a full server, saving by itself, and hours of a
  worker. Its small client is the part of Valkey's protocol that Devid's daemon will need.
- `laravel.py <valkey> <new work>` makes a new Laravel project, a copy with the same `APP_NAME` and a
  Laravel 10 project, and tries the cache, the queue, sessions and Horizon on Devid's PHP. It also
  holds the rules that tell a site and a kind from a name.
- `vps.ps1 <valkey>` is the short check for a clean Windows without Python: Defender on, started from
  session 0, five saves with 100 MB of data, a stop, a kill and two starts.

`.github/workflows/spike-valkey.yml` runs all of it on GitHub's macOS, Ubuntu and Windows runners and,
for Linux, in Ubuntu 22.04, Debian 12 and Arch containers; the five hours on Windows only when the
commit's message has `[long]` in it. A line with `DIFF` or `FAIL` marks what
differs from what was expected; the run itself stays green.
