# Phase 19 Plan: The desktop app on Linux

> Scope: Devid's desktop app on Linux (Ubuntu 24.04 and 26.04, and the Arch-based distributions, on x86_64), next to the CLI and the TUI that Linux has had since 0.19.0 and 0.20.0 (D-069)
> Verified against: 2026-12-20 (Devid 0.24.0, main c0ab11e; `crates/gui` (`api.rs`, `main.rs`, `notify.rs`, `tray.rs`, `Cargo.toml`), CI's `gui` job, `platform/linux.rs`'s terminal list, D-057, D-059 and D-066)
> Status: accepted 2026-12-20 as a direction (D-069). Nothing built yet. It starts after Phase 17 (Windows, 0.25.0), whose W5 gives the app its first non-macOS sides. The design under "Proposal" is Claude's; X1 tests it on the owner's VMs.

On 2026-12-20 the owner asked whether Windows already had the app. After the answer (not yet, W5) and a table of which system has it, they said every system should have a desktop app to make Devid easier to use, and then "Masukkan ke rencana". This reverses D-059's "the Linux desktop app comes only on request" and carries out what D-057's plan put off: "the CLI and the TUI first; the app on Linux after them".

## Where things stand (2026-12-20)

- **Builds on Linux already:** `crates/gui` is a workspace member outside `default-members`. CI's `gui` job installs `libwebkit2gtk-4.1-dev` on `ubuntu-latest` and runs `cargo clippy -p devid-gui --all-targets -- -D warnings` and `cargo test -p devid-gui`. Only the `cfg(target_os = "macos")` lines are left out there.
- **Not shipped:** `release.yml` packs the app only as `Devid-darwin-*.zip`. `devid setup --gui` refuses on Linux with a message (D-057).
- **macOS-only parts of the app:**

  | Part | macOS today (where) | Linux |
  |---|---|---|
  | Window and Dock | the activation policy: menu bar only without a window, in the Dock and Cmd+Tab with one (D-030; `main.rs`) | a normal window; no Dock |
  | Closing the last window | the app restarts itself in the background, in the menu bar only, to give the window's memory back (D-027; `main.rs`, `RunEvent::ExitRequested`) | with no tray to come back from, the app should end instead |
  | Tray | Tauri's `tray-icon` in the menu bar (`tray.rs`) | the same crate draws through AppIndicator on Linux; GNOME shows it only with an AppIndicator extension |
  | Notifications | NSUserNotificationCenter through objc2, posted by the app's process (D-050; `notify.rs`) | nothing yet (`notify.rs` does nothing off macOS) |
  | Folder dialog | `osascript`'s `choose folder` (`api.rs`, `choose_folder`) | not built |
  | Open a site, Terminal, Finder | `/usr/bin/open` (`api.rs`, `open`) | `xdg-open`; the CLI's terminal list in `platform/linux.rs` (x-terminal-emulator, `$TERMINAL`, konsole, gnome-terminal and others) |
  | `devid setup`, `self-update`, `uninstall` from the app | a `.command` file opened in the user's terminal app (`api.rs`) | the same idea through the terminal list |
  | The PATH the app sees | `devid_in_shell`: the user's interactive login shell (`api.rs`) | the same code works on Linux |
  | Start at login | the app's LaunchAgent (`Request::LoginItem`, `install::app_agent_program`) | an XDG autostart entry |
  | Install | `devid setup --gui` unpacks Devid.app | refused |
  | Window size | the primary monitor's work area (`main.rs`) | the same, but Wayland does not let an app place its window |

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
