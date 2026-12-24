# Phase 19 X3: install and uninstall on Linux

> Date: 2026-12-24 · Branch: `phase19-x3` · Plan: [phase-19.md](../../roadmap/phase-19.md), "X3", D-069
> Status: done and tried on the owner's Ubuntu VM; no release has the app for Linux before X4

## Outcome

`devid setup --gui` installs the desktop app on Linux, a later `devid setup` updates it, and `devid uninstall` removes it and leaves the home folder as it was. Until a release carries the app (X4), setup says that there is none and downloads nothing.

## What changed

- **`crates/daemon/src/platform/linux/app.rs`** (new): the menu entry, the icons, the check for WebKitGTK with the package's name for apt or pacman, the app's two lines in `devid doctor`, and their removal.
- **`crates/cli/src/setup.rs`**
  - Setup takes `Devid-linux-x86_64.tar.gz` from this devid's own release and swaps `~/.devid/app` in whole, with the code that macOS uses.
  - Whether a release has the app is read from its `checksums.txt`. `platform::DESKTOP_APP`, which switched the app off on Linux, is gone.
  - Uninstall waits until the app and WebKit's processes have ended before it deletes what the page kept.
- **`devid login-item`** refuses on Linux and is hidden from the help there. `devid status` and the TUI leave out the app at login (`platform::APP_AT_LOGIN`).
- **`crates/gui/icons/hicolor/`**: the six icon sizes, taken from `icon.icns`.
- **`scripts/bundle-app-linux.sh`** packs the app as setup unpacks it. X4's release job can use it as it is.
- **`scripts/linux-app-e2e.sh`** installs, updates and uninstalls the app from a release on disk and compares the whole home folder before and after. CI runs it three times: with the real app on a virtual screen (`linux-app-e2e`), and with a stand-in where WebKitGTK is missing, on Ubuntu (`linux-e2e`) and Arch (`arch-e2e`).

## Checked

- **On the Mac:** clippy with `-D warnings` for macOS, Linux and Windows, and every test (267 for the daemon and the CLI, 24 for the app).
- **On the owner's Ubuntu 24.04.5 VM,** GNOME on Wayland, with the CLI and the app linked on the Mac and never run there (D-013), from a release on disk and without setup's root step:

  | Check | Result |
  |---|---|
  | A release without the app | setup says so and ends with 1; no menu entry, icon or app folder |
  | `devid setup --gui` | app, menu entry and icons in place in 0.8 s; `desktop-file-validate` accepts the entry |
  | GNOME's search and dock | Devid with its icon; Enter opens the window |
  | `devid doctor` | finds the entry and WebKitGTK |
  | An update while the app is open | the open app stays; closing and opening it, or a second launch, starts the new one |
  | `devid uninstall --purge` while the app is open | 0.8 s; no process, file or menu entry is left |
  | The same right after an update, with the app still on its old files | the app ends too |

- **The VM is as it was:** packages, settings, units and home folder match the record from before, but for two CUPS files that Ubuntu itself rewrites. Removed by hand: the empty `~/.config/systemd/user` ("Left as found"), and what GNOME's own search wrote (`~/.gnupg`, an empty `recently-used.xbel`).

## Found on the way

- **GNOME needs a few seconds to notice a new menu entry.** About 4 s after setup its search had no result for Devid; after about 9 s it was there.
- **A unit test wrote into the real `~/Applications/Devid.app`** when it ran on the Mac, since `install::app_bundle` names that folder there. The two small files were removed, and the app's signature is valid again. The Linux module now has its own paths and asks for nothing of the Mac's.

## Left as found

- `devid uninstall --purge` leaves the folder `~/.config/systemd/user` when Devid made it, with or without the app.
- Ubuntu's stock desktop has no `curl`, which Devid needs for its downloads. The guide's install command starts with `curl`, so a user has it by then.

## Not checked

- Setup from a real release: X4 publishes the first one with the app.
- The menu entry on KDE Plasma and Xfce with this code. X1's spike had the same entry and icons there.
