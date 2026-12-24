# Phase 19 Plan: The desktop app on Linux

> Scope: Devid's desktop app on Linux (Ubuntu 24.04 and 26.04, and the Arch-based distributions, on x86_64), next to the CLI and the TUI that Linux has had since 0.19.0 and 0.20.0 (D-069)
> Verified against: 2026-12-24 (Devid 0.25.0, main 8b4ae83; `crates/gui`, CI's `gui` job, `platform/linux.rs`, `install.rs`, D-057, D-059 and D-066)
> Status: accepted 2026-12-20 as a direction (D-069). X1, the spike, started on 2026-12-24, the day Phase 17 closed with 0.25.0; Arch and CachyOS with KDE Plasma are done ("X1 results"). The design under "Proposal" is Claude's; X1 tests it on the owner's VMs.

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
  | Tray | Tauri's `tray-icon` (`tray.rs`), started before the window | AppIndicator, loaded when the app starts. When the library is missing, `libappindicator-sys` panics, which ends the app (confirmed in X1) |
  | Notifications | NSUserNotificationCenter and Windows toasts (D-050; `notify.rs`) | `notify::post` does nothing |
  | Folder dialog | `osascript`; Windows' own dialog (`choose_folder`) | `osascript`, so it fails |
  | Open a site, a file, a folder | `/usr/bin/open` with macOS's flags; the Windows shell | the same `/usr/bin/open` and flags, which are not Linux's |
  | Copy | `pbcopy`; the Windows clipboard | `pbcopy`, so it fails |
  | Open in Terminal, `devid setup` and others in a terminal | Terminal and `.command` files; Windows Terminal and `.cmd` files | the CLI's list in `platform/linux.rs` opens a terminal in a folder, but does not run a script in it |
  | The PATH the app sees | the login shell, with every word quoted in the line itself since 0.25.1 (devid#243); the registry on Windows (`devid_in_shell`) | the macOS way, which bash, zsh and fish all read |
  | Start at login | a LaunchAgent; the user's Run key (`install::set_app_agent`) | writes a LaunchAgent, which nothing on Linux reads |
  | Noticing an update | the file's identity against the running one (`binary_id`), then a restart | never notices: `current_exe()` names the deleted file (found in X1) |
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

## X1 results (2026-12-24, so far)

Arch and CachyOS with KDE Plasma are done, and so is Ubuntu's GNOME on Wayland. GNOME on X11 and Xfce are still open, so nothing here is final for them.

### Setup

- **The VMs**, all the owner's, in Parallels on the old Intel Mac, each with 2 CPUs and about 4 GB of RAM:

  | | Desktop | Kernel, glibc | Theme, login shell | Screen |
  |---|---|---|---|---|
  | Arch | Plasma 6.8.3 on Wayland | 7.3.5, 2.44 | light, bash | 1024×768 |
  | CachyOS | Plasma 6.8.3 on Wayland | 7.3.5, 2.44 | dark, fish | 1216×879 |
  | Ubuntu 24.04.5 | GNOME 46 on Wayland | 7.0.0, 2.39 | light, bash | 1024×768 |

  They draw on Parallels' virtual GPU. On Ubuntu Mesa calls it `virgl` on the Mac's Intel UHD Graphics 617; on Arch and CachyOS this was not looked at.
- **The app:** the spike on the local branch `spike/app-linux-x1`, linked for Linux on the M1 and never run there (D-013). It asks for glibc 2.39 at most, which Ubuntu 24.04 has.
- **Devid:** the released 0.25.0, 0.25.1 on Ubuntu, with one PHP 8.5 site and PostgreSQL 18.7.
- **The checks:** in the owner's own desktop session, over SSH, with a mouse and a keyboard made through uinput, so clicks and keys go the way a user's do. The scripts are in the branch's `spike/linux-app/`.
- **Afterwards** Arch and CachyOS are as they were: their packages, settings files and units match the record taken first. The one other file is Java's certificate store, which `update-ca-trust` rewrites on every run; Devid's CA is not in it.

### Answers

**1. WebKitGTK 4.1.** Ubuntu has it on every stock desktop, Arch and CachyOS do not.

| System | WebKitGTK 4.1 | On a stock desktop install | From |
|---|---|---|---|
| Ubuntu 24.04 | 2.50.4 on the image, 2.52.6 in the updates | yes | the VM (2.52.6), package lists |
| Ubuntu 26.04 | 2.52.3 | yes | package lists |
| Xubuntu 24.04 and 26.04 | as Ubuntu | yes | package lists |
| Arch, KDE Plasma | 2.54.3 a month ago, 2.54.5 now | **no**: 13 packages, 44 MB to download | the VM |
| CachyOS, KDE Plasma | 2.54.3 a month ago, from Arch's repository | **no**: 9 packages, 41 MB to download | the VM |

On Arch the message about the missing package has to say `sudo pacman -Syu webkit2gtk-4.1`. With the VM's month-old lists, plain `-S` asked the mirrors for 4 files that they no longer had.

**2. Closing and opening: it works as D-069 says.**

- Over three rounds of opening and closing, asked ten times a second, the site and PostgreSQL each answered 55 of 55 times on Arch, 54 of 54 on CachyOS and 45 of 45 on Ubuntu. The daemon kept its process.
- The app ended 50 to 150 ms after the window closed. One of WebKit's processes often outlived it for a moment; 0.6 s after closing none was left.
- A site linked by the CLI while the app was closed was in the list when the menu opened it again.
- A second open from the menu brings the window forward, also when it is minimized, and leaves one copy. This needed code of our own: Wayland raises a window only with the token that the menu gives the second copy, and tao 0.38 ends that copy before GTK's own message has left.
- A restart, as after an update, worked 3 of 3 times.

**3. The tray icon: it works, with limits.** Where it shows, both mouse buttons open the full menu.

| | Plasma, Wayland | GNOME, Wayland |
|---|---|---|
| The icon | shows | shows in the top bar while Ubuntu's AppIndicator extension is on, as it is by default; without it there is no icon, the app runs on, and the icon appears once the extension is back |
| "Open Devid", window closed | opens it | opens it |
| "Open Devid", window behind others | **does not raise it**, only its task bar button lights up: the AppIndicator library passes no token on | brings it forward |

- macOS's black glyph stays black, so it can hardly be seen on CachyOS's dark panel and on GNOME's black top bar. The icon has to be the colored one, as on Windows.
- Without the library the app ends at once, so the app has to look for it first. Ubuntu has it; stock Arch and CachyOS have none, and the Arch VM had one only through `network-manager-applet`.
- The library calls itself deprecated in the log.
- It keeps a process of 22 to 31 MB running that is otherwise not there.

**4. Memory:** PSS, which splits shared pages among the programs that use them.

| State | Arch | CachyOS | Ubuntu, GNOME on Wayland | macOS (Phase 7) |
|---|---|---|---|---|
| Window open on Sites | 274 MB (192 MB private) | 245 MB (191 MB private) | 205 MB (139 MB private) | 82 to 115 MB |
| After opening five more pages | 288 MB | 260 MB | 222 MB | not measured |
| Icon only | 28 to 31 MB | 30 MB | 22 MB | 6 to 21 MB |
| Window closed, no icon | 0, no process | 0, no process | 0, no process | the same as icon only |

- The part that is not private depends on how many other programs use the same libraries.
- The web page's process takes about half (105 to 139 MB), the app a third or more (84 to 102 MB) and WebKit's network process 15 to 33 MB.
- Most of it is WebKitGTK itself: on CachyOS 62 MB of its code, 49 MB of its heap and 21 MB of JavaScriptCore. The graphics driver (Mesa, and the LLVM library it loads) is 18 MB.
- Telling WebKit to use no GPU at all saves 12 MB, which is not worth a setting.
- An open window uses 0.6 to 0.9% of one CPU; the icon alone uses none.
- The window is up 0.6 s (CachyOS, Ubuntu) to 1.2 s (Arch) after the menu entry starts, and lists the sites after 1.9 s on Ubuntu.

**5. Notifications: shown with Devid's name and icon; a click opens Mail and brings the window forward.** Both ways do this on Plasma and on GNOME: Devid's own call to the freedesktop service, and GLib's, which picks the service of the desktop.

One difference decides for the freedesktop call. GNOME removes its notifications by itself when the app ends, but keeps GLib's in its list, where a click does nothing. On Plasma one that is still on screen when the app ends does nothing when clicked either, so the app should withdraw its own as it closes.

**6. The folder dialog: the desktop's own dialog opens through the portal**, Plasma's and GNOME's. Choosing and cancelling both reach the app.

On GNOME the portal is the wrong way, though. Its dialog came after 6 to 8.5 seconds on the VM in all five tries that were timed, and starts in "Recent" instead of a folder. Devid had asked for it within 0.1 s, and a call without Devid waited about 6 s too. GTK's own dialog opens in 0.3 to 0.4 s, in the home folder, and looks like Ubuntu's. So the app should use the portal on Plasma only.

**7. Wayland.**

- **Size:** on Arch the window was wider than the screen at first. Wayland names no primary screen, so the app could not fit itself; taking any screen instead gives 984×680 there.
- **Place:** the desktop decides it and does not tell the app. Plasma put it in the middle; GNOME maximized it, since it nearly fills the small screen.
- **Title bar:** Plasma draws its own. GNOME draws none, so GTK adds one in Ubuntu's look with the usual three buttons. The page needs no window buttons on either.
- **Focus** goes back to Devid's window after the folder dialog.
- The app also runs on X11 through XWayland, with the same results. Plasma 6.8 has no X11 session of its own.

**8. The menu entry: found by name, with its icon**, in Plasma's menu and in GNOME's overview and dock. On Plasma the title bar and the task bar showed a stand-in icon until the app named itself `dev.devid.app`, as its menu entry is called. The entry in `~/.config/autostart` works too: systemd starts the app in the background at login, and the menu then opens its window. Without a tray icon it would only open a window at every login.

**9. The glib alert is gone.** Tauri 2.13 brought glib 0.22.11 (devid#198), and GitHub marks the alert fixed since 2026-12-11. The app stays on GTK 3.

**What else the VMs showed**

- **Settings' Health check failed under fish**, CachyOS's login shell: `fish: $@ is not supported`. macOS's app started Devid with the same line, so the fix went into 0.25.1 (devid#243), tested with the real fish on the same VM.
- **The page is sometimes drawn wrongly on Ubuntu:** broken icons, stripes, once a quarter of the window. Of 40 further times that a click on a notification brought the window back, 12 left a mistake, mostly a few pixels. It is WebKit painting through Parallels' virtual GPU: with software drawing, with painting on the CPU (`WEBKIT_SKIA_ENABLE_CPU_RENDERING=1`) and without WebKit's DMA-BUF renderer there was none in 20 tries each. Whether a real graphics card does it is not known; the owner's own Linux machine can show it in X2.
- **An update goes unnoticed:** once another file takes the binary's place, `current_exe()` names the deleted one.
- **The dark theme works on Plasma and on Ubuntu.** GNOME elsewhere needs a step more: its own dark style sets only `color-scheme`, and the page stays light, since GTK 3 follows the theme's name. Ubuntu's Settings changes that name too.
- **Show in the file manager and Open in Terminal work:** Dolphin and GNOME's Files open with the file selected, Konsole and GNOME Terminal in the project's folder. A site opens in the default browser, tried with Ubuntu's Firefox. Where Dolphin is a Flatpak, as on the Arch VM, nothing answers for the file manager on D-Bus, and `xdg-open` on the folder does the job. A terminal that has been closed stays behind as a dead process until the app ends, so the app has to collect it.

### What this changes in the plan, so far

- **Closing ends the app**: confirmed.
- **X2 gets seven more things to do:** hand a second launch over with its token; name the program `dev.devid.app`; fit the window without a primary screen; notice an update by the path the app started from; withdraw its notifications as it closes; move `devid_in_shell` and its tests out of `os/mac.rs`, so that macOS and Linux share them and CI still tests them with fish; collect the terminals it opened.
- **The tray icon and "Open Devid at login"** look like things to leave out of the first Linux release: the icon cannot raise the window on Wayland, needs a library that stock Arch lacks, and costs 30 MB; the login entry has little to do without it. GNOME and Xfce have to be seen first.

### Still open

- **Ubuntu 24.04:** GNOME with and without the AppIndicator extension, on Wayland and X11. The owner is installing the VM.
- **Xfce:** on the Ubuntu VM or on GitHub's runners.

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
