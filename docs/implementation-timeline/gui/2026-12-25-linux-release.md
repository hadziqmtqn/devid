# Phase 19 X4: the release build of the app for Linux

> Date: 2026-12-25 · Branch: `phase19-x4` · Plan: [phase-19.md](../../roadmap/phase-19.md), "X4", D-069
> Status: done; CI and a `release.yml` dry run passed (devid#249)

## Outcome

The next devid release carries `Devid-linux-x86_64.tar.gz`. `devid setup --gui` then installs the app on Linux, since setup reads the release's `checksums.txt`, and `devid self-update` updates it together with devid.

## What changed

- **`release.yml`**
  - `build-linux-app` packs the app on Ubuntu 24.04 with `scripts/bundle-app-linux.sh`.
  - `linux-app-e2e` runs `scripts/linux-app-e2e.sh` on Ubuntu 24.04 and 26.04 with the devid and the app that ship, and `publish` waits for it.
  - The archive is in `checksums.txt`, in the assets of `devid-v<version>` and `devid-latest`, and in the release notes.
- **`scripts/linux-app-e2e.sh`**
  - The app has to show its page on the virtual screen. Before, a folder made by its web view was enough.
  - `devid self-update --no-sudo`, the command that the app itself runs, replaces a second `devid setup` as the update. It runs while the app is open, from a release on disk that holds this same devid, labelled 99.0.0.
  - Opening the app again after that must end the old copy and leave one copy, running from the new file.
  - With the real app, Xvfb and WebKitGTK are now required. Before, the script went on without a screen.
  - `SCREENS=<folder>` keeps pictures of the virtual screen.
- **`ci.yml`:** `linux-app-e2e-26` runs the script on 26.04 for every pull request, with the static devid from `linux-e2e` and the app from `linux-app-e2e`.
- **The CLI:** the help of `devid setup --gui` names Linux's application menu, and a dry run no longer says "if this release has it for Linux".

## Checked

- **On the Mac:** `cargo fmt`, clippy with `-D warnings`, and all 267 tests of the daemon and the CLI.
- **`publish`'s two scripts,** taken from `release.yml` and run with empty files and a stand-in for `gh`: every asset is there and named in `checksums.txt`, but for that file itself and `manifest.json`, as before.
- **CI on devid#249** (run 51701865697): every job passed.
  - **The real app on Ubuntu 24.04 and 26.04:** it started and showed its page, `devid self-update` replaced it while it was open, and opening it again left one copy, running from the new file. `devid uninstall --purge` then quit it and put the home folder back.
  - **The pictures from 26.04:** the Sites page is drawn as it should be, with its icons and fonts. The first shows nginx as not installed, and the one after the update shows it running with PHP 8.5.
  - **A stand-in for the app** passed the install, self-update and uninstall in `linux-e2e` (Ubuntu) and `arch-e2e` (Arch). It has no page, so nothing was opened again there.
- **The `release.yml` dry run** (run 51717047792, from c13223c, 11 minutes): every build, the app's test on Ubuntu 24.04 and 26.04, and `arch-e2e` passed. It packed `Devid-linux-x86_64.tar.gz` at 1.9 MB, and the pictures show the same page on both systems. `publish` was skipped, and nothing was published.

## Found by the first dry run

- **What failed** (run 51714626054, from a9e6c83): the app's test on Ubuntu 24.04, and nothing else. Opened again after the update, the new copy ended with "Failed to initialize GTK". The same test passed on 26.04 in that run, and on both systems in CI.
- **The cause is the test's screen, not the app:** an X server starts afresh when its last client leaves, and turns away a client that is connecting just then. The app was the only client there, and its new copy opens the window once the old one is gone. A desktop always has other clients, such as its window manager.
- **The fix:** Xvfb runs with `-noreset`. In a Debian 13 container with two loops of short-lived clients, Xvfb refused 6 of 800 without the option and none of 800 with it.

## Not checked

- `publish` for real: a dry run leaves it out. X5's rc is its first run.
- A desktop on Ubuntu 26.04 ("Left to see on a real machine" in the plan).
