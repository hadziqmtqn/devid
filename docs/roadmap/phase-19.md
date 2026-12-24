# Phase 19 Plan: The desktop app on Linux

> Scope: Devid's desktop app on Linux (Ubuntu 24.04 and 26.04, and the Arch-based distributions, on x86_64), next to the CLI and the TUI that Linux has had since 0.19.0 and 0.20.0 (D-069)
> Verified against: 2026-12-24 (Devid 0.25.0, main 8b4ae83; `crates/gui`, CI's `gui` job, `platform/linux.rs`, `install.rs`, D-057, D-059 and D-066)
> Status: accepted 2026-12-20 as a direction (D-069). X1, the spike, started on 2026-12-24, the day Phase 17 closed with 0.25.0. The design under "Proposal" is Claude's; X1 tests it on the owner's VMs.

On 2026-12-20 the owner asked whether Windows already had the app. After the answer (not yet, W5) and a table of which system has it, they said every system should have a desktop app to make Devid easier to use, and then "Masukkan ke rencana". This reverses D-059's "the Linux desktop app comes only on request" and carries out what D-057's plan put off: "the CLI and the TUI first; the app on Linux after them".

## Where things stand (2026-12-24)

Checked against main at 0.25.0 (8b4ae83). The plan of 2026-12-20 was written before Phase 17's W5 finished; this section replaces its table.

- **The app ships for macOS and Windows.** `release.yml` packs `Devid-darwin-*.zip` and `Devid-windows-x86_64.zip`. On Linux `platform::DESKTOP_APP` is `false`, so `devid setup --gui` refuses with a message (D-057).
- **It builds on Linux.** CI's `gui` job runs clippy and the tests on `ubuntu-latest` (26.04) with `libwebkit2gtk-4.1-dev`. Nothing builds or starts the release app there.
- **W5 gave the app its seams:**
  - every call to the system is in `crates/gui/src/os/`, with one list of functions that `mac.rs` and `win.rs` both offer. Linux compiles `mac.rs`, whose `open`, `pbcopy` and `osascript` are not there;
  - the page's words come from one table in `ui/app.js`, picked by `DEVID_PLATFORM`. On Linux it uses macOS's words, without the room for macOS's window buttons;
  - `first_copy` and `on_open_again` keep one running copy.
- **What Linux still needs, part by part:**

  | Part | macOS and Windows today (where) | Linux today |
  |---|---|---|
  | Closing the last window | the app restarts itself with its icon only, to give the window's memory back (D-027; `main.rs`, `RunEvent::ExitRequested`) | the same: where no tray shows, that leaves an app nobody sees. It should end |
  | One running copy | LaunchServices on macOS, a mutex and an event on Windows (`first_copy`) | nothing: a second launch is a second app |
  | Tray | Tauri's `tray-icon` (`tray.rs`), started before the window | AppIndicator, loaded when the app starts. From its source, `libappindicator-sys` panics when the library is missing, which would end the app; X1 checks it |
  | Notifications | NSUserNotificationCenter and Windows toasts (D-050; `notify.rs`) | `notify::post` does nothing |
  | Folder dialog | `osascript`; Windows' own dialog (`choose_folder`) | `osascript`, so it fails |
  | Open a site, a file, a folder | `/usr/bin/open` with macOS's flags; the Windows shell | the same `/usr/bin/open` and flags, which are not Linux's |
  | Copy | `pbcopy`; the Windows clipboard | `pbcopy`, so it fails |
  | Open in Terminal, `devid setup` and others in a terminal | Terminal and `.command` files; Windows Terminal and `.cmd` files | the CLI's list in `platform/linux.rs` opens a terminal in a folder, but does not run a script in it |
  | The PATH the app sees | the login shell (`sh`-style `"$0" "$@"`); the registry on Windows (`devid_in_shell`) | the macOS way, which bash and zsh understand and fish does not |
  | Start at login | a LaunchAgent; the user's Run key (`install::set_app_agent`) | writes a LaunchAgent, which nothing on Linux reads |
  | Install | `~/Applications/Devid.app`; `%LOCALAPPDATA%\Programs\Devid` and a Start menu shortcut | refused |

## Proposal (D-069)

These are the starting answers. X1 checks each on the VMs before anything is built.

- **A window, not a tray app:** on Linux the app is a normal window opened from the application menu. Closing it ends the app's process and frees its memory; the daemon, which serves the sites and runs the databases, PHP and Mail, keeps running under its systemd user unit (D-012, D-057), so no site or database stops. Opening it again from the menu starts a new process that reads the daemon's state. The owner: the tray is hard across Linux desktops and need not be forced, and the app opening and closing without stopping Devid is a plus.
- **Same app, system WebKitGTK:** the Tauri app as it is, linked against the distribution's `libwebkit2gtk-4.1`. No bundled WebKit, which an AppImage would carry at a large size.
- **Install:** `devid setup --gui` puts the app's binary under `~/.devid`, a `.desktop` file in `~/.local/share/applications` and its icon in `~/.local/share/icons/hicolor`, with no root step. When WebKitGTK or the AppIndicator library is missing, setup names the package to install (apt or pacman), the way Arch's `nftables` message does. `devid uninstall` removes all three.
- **Tray, optional:** not required on any desktop. Where an AppIndicator host is there (KDE Plasma, Xfce, Ubuntu's GNOME), X1 checks whether Tauri's tray icon through `libayatana-appindicator` works well enough to offer as an extra (status at a glance, Open Devid, Quit) while the app runs. A missing tray is never an error, and nothing in the app depends on it.
- **Notifications:** the freedesktop notification service over D-Bus, which GNOME, KDE Plasma and Xfce provide. They come from the app's process, so with the app closed there are none; Mail still catches every message, and the inbox shows them the next time the app opens.
- **Folder dialog:** the XDG desktop portal's file chooser, so GNOME and KDE each show their own dialog; X1 checks Xfce, where a portal backend may be missing, and a fallback.
- **Open in Terminal:** the CLI's Linux terminal list, shared rather than copied. **Show in the file manager:** the freedesktop `FileManager1.ShowItems` call where a file manager offers it, else `xdg-open` on the folder.
- **Start at login:** the daemon already starts at login with its systemd user unit, so sites need no app. "Open Devid at login" (D-031, off by default) writes `~/.config/autostart/devid.desktop` through the daemon's `LoginItem` request and opens the window; X1 decides whether it is worth offering on Linux at all without a tray.
- **Wording:** the app's text names the file manager, not Finder, the Dock or the menu bar, on Linux, and says that closing the window leaves Devid running. W5 does the same for Windows, so both land on one pattern.
- **Release:** the Linux build job also builds the app, smoke-tests that it starts under a virtual display, and publishes it with `devid-linux-x86_64`. Self-update replaces it as it does on macOS.

## X1: what the spike must answer

1. Which WebKitGTK 4.1 version each target carries, and whether a stock desktop install has it (Ubuntu 24.04 and 26.04 with GNOME and with Xfce as on the owner's Xubuntu machine, Arch with KDE Plasma, CachyOS).
2. Closing and opening: the window closes, the app's process ends, sites and databases keep answering, and the menu entry opens it again with the daemon's current state; a second open while it runs brings the window forward instead of a second process.
3. The optional tray: where an AppIndicator host shows Tauri's icon (GNOME with Ubuntu's extension and without, KDE Plasma, Xfce; X11 and Wayland), and whether it is worth offering.
4. The idle RAM of the app with its window closed and open, WebKit's own processes included, against macOS's numbers.
5. Notifications: shown, clicked, and what a click opens, on each desktop.
6. The folder dialog through the portal on GNOME, KDE and Xfce.
7. Wayland: the window's size and place, focus after the folder dialog.
8. The `.desktop` file: the app shows in the menu with its icon; the autostart entry, if X1 keeps it.
9. The glib Dependabot alert dismissed on 2026-11-22 (GTK3 through Tauri): still present, and whether a Tauri or wry update removes it.

## Milestones

| # | Milestone | Done when |
|---|---|---|
| X1 | **Spike** on the owner's Ubuntu, Arch KDE Plasma and CachyOS VMs on the old Intel Mac (never the M1, D-013) | the answers to "X1: what the spike must answer" are in this doc, and D-069 is confirmed or changed to match them |
| X2 | **The app's Linux sides:** the window that ends on close, notifications, folder dialog, terminal, file manager, wording, and the tray and start at login if X1 keeps them | CI's `gui` job builds and tests them; the app's checks pass on the Ubuntu VM |
| X3 | **Install and uninstall:** `devid setup --gui` on Linux, the `.desktop` file and icon, the missing-package messages, `devid uninstall` | an end-to-end test on a runner; uninstall leaves the VM as it was |
| X4 | **Release build:** the app in the Linux release job, a start-up smoke test, self-update | a `release.yml` dry run builds and smoke-tests it (owner's OK for the dry run) |
| X5 | **Docs and release:** the guide's Linux page and README in English and Indonesian | released after an rc on the three VMs and the owner's try of the app |

## Not in this phase

- arm64 Linux, Fedora, and Debian without systemd-resolved, as for the CLI (D-057).
- A Flatpak, a Snap, or packages in the distributions' repositories.
- Apache on Linux.
