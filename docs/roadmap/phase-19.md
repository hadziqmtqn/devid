# Phase 19 Plan: The desktop app on Linux

> Scope: Devid's desktop app on Linux (Ubuntu 24.04 and 26.04, and the Arch-based distributions, on x86_64), next to the CLI and the TUI that Linux has had since 0.19.0 and 0.20.0 (D-069)
> Verified against: 2026-12-24 (Devid 0.25.0 and 0.25.1, main f34598d; `crates/gui`, CI's `gui` job, `platform/linux.rs`, `install.rs`, D-057, D-059 and D-066; X1 on the owner's VMs; 0.26.0-rc.1 on the same VMs on 2026-12-25, and the released 0.26.0, release run 51869178440 at main ee597b7, on 2026-12-26 and 2026-12-27)
> Status: accepted 2026-12-20 as a direction (D-069). X1, the spike, done on 2026-12-24 on the owner's Ubuntu, Arch and CachyOS VMs; it confirms D-069 and leaves the tray icon out of the first Linux release ("X1 results"). X2, the app's Linux side, passed its checks on the Ubuntu VM on Wayland and X11 and in CI, and is merged ([record](../implementation-timeline/gui/2026-12-24-linux-app.md)). X3, install and uninstall, passed on the same VM ([record](../implementation-timeline/gui/2026-12-24-linux-install.md)). X4, the release build, passed CI and a `release.yml` dry run and is merged ([record](../implementation-timeline/gui/2026-12-25-linux-release.md)). X5, the guide and the release, done on 2026-12-27 ([record](../implementation-timeline/gui/2026-12-27-linux-0.26.0.md)): rc.1 passed on the three VMs on 2026-12-25 and the owner tried the app, 0.26.0 was released on 2026-12-26 with the guide, and its self-update and uninstall passed on the same VMs ("X5 results"). **Phase 19 is done.** The design under "Proposal" is Claude's, with X1's changes in "What this changes in the plan".

On 2026-12-20 the owner asked whether Windows already had the app. After the answer (not yet, W5) and a table of which system has it, they said every system should have a desktop app to make Devid easier to use, and then "Masukkan ke rencana". This reverses D-059's "the Linux desktop app comes only on request" and carries out what D-057's plan put off: "the CLI and the TUI first; the app on Linux after them".

## Where things stand (2026-12-24)

Checked against main at 0.25.0 (8b4ae83), before X2, which fills every row of the table but the last, and X3, which fills that one. The plan of 2026-12-20 was written before Phase 17's W5 finished; this section replaces its table.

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

These were the starting answers. X1 checked each on the VMs; where it settled or changed one, "What this changes in the plan" says so.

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

## X1 results (2026-12-24)

All nine questions are answered on the owner's three VMs, with GNOME on Wayland and on X11, KDE Plasma and Xfce. D-069 stands: on each of them the app is a window whose closing stops no site and no database. The tray icon and "Open Devid at login" stay out of the first Linux release ("What this changes in the plan").

### Setup

- **The VMs**, all the owner's, in Parallels on the old Intel Mac, each with 2 CPUs and about 4 GB of RAM:

  | | Desktop | Kernel, glibc | Theme, login shell | Screen |
  |---|---|---|---|---|
  | Arch | Plasma 6.8.3 on Wayland | 7.3.5, 2.44 | light, bash | 1024×768 |
  | CachyOS | Plasma 6.8.3 on Wayland | 7.3.5, 2.44 | dark, fish | 1216×879 |
  | Ubuntu 24.04.5 | GNOME 46 on Wayland and on X11, and Xfce 4.18 on X11 | 7.0.0, 2.39 | light, bash | 1024×768 |

  Xfce was added for the test from Ubuntu's packages, without the ones they recommend, so a stock Xubuntu can look different. The VMs draw on Parallels' virtual GPU. On Ubuntu Mesa calls it `virgl` on the Mac's Intel UHD Graphics 617; on Arch and CachyOS this was not looked at.
- **The app:** the spike on the local branch `spike/app-linux-x1`, linked for Linux on the M1 and never run there (D-013). It asks for glibc 2.39 at most, which Ubuntu 24.04 has.
- **Devid:** the released 0.25.0, 0.25.1 on Ubuntu, with one PHP 8.5 site and PostgreSQL 18.7.
- **The checks:** in the owner's own desktop session, over SSH, with a mouse and a keyboard made through uinput, so clicks and keys go the way a user's do. The scripts are in the branch's `spike/linux-app/`.
- **Afterwards** the VMs are as they were: their packages, settings files and units match the record taken first. The files that still differ are the systems' own: Java's certificate store on Arch and CachyOS, which `update-ca-trust` rewrites on every run and which does not hold Devid's CA; on Ubuntu, CUPS's list of subscriptions and the access rights that fwupd gave its settings file.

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

**2. Closing and opening: it works as D-069 says**, on every desktop.

- Over three rounds of opening and closing, asked ten times a second, the site and PostgreSQL answered every time, and the daemon kept its process:

  | | Arch | CachyOS | GNOME, Wayland | GNOME, X11 | Xfce |
  |---|---|---|---|---|---|
  | Answers, the site and PostgreSQL each | 55 of 55 | 54 of 54 | 45 of 45 | 46 of 46 | 47 of 47 |

- The app ended 50 to 170 ms after the window closed. One of WebKit's processes often outlived it for a moment; 0.6 s after closing none was left.
- A site linked by the CLI while the app was closed was in the list when the menu opened it again.
- A second open from the menu brings the window forward, also when it is minimized, and leaves one copy. This needed code of our own, for Wayland and for X11:
  - **Wayland** raises a window only with the token that the menu gives the second copy, and tao 0.38 ends that copy before GTK's own message has left.
  - **X11:** tao asks for the focus with the time of the last click in Devid itself. When another program has been used since, Xfce puts the window in front and leaves the keyboard with that program. This happened 3 of 3 times from Xfce's application finder and 1 of 3 times from a notification. Asking with the X server's present time (`gdk_x11_get_server_time`) gave Devid the keyboard 6 of 6 times.
- A restart, as after an update, worked 3 of 3 times on Arch and on Xfce.

**3. The tray icon: it works, with limits.** Where it shows, both mouse buttons open the full menu.

| | Plasma, Wayland | GNOME, Wayland and X11 | Xfce, X11 |
|---|---|---|---|
| The icon | shows | shows in the top bar while Ubuntu's AppIndicator extension is on, as it is by default; without it there is no icon, the app runs on, and the icon appears once the extension is back | shows in the panel |
| "Open Devid", window closed | opens it | opens it | opens it |
| "Open Devid", window behind others | **does not raise it**, only its task bar button lights up: the AppIndicator library passes no token on | brings it forward; on X11 once not, while the other program was still opening, then 3 of 3 times | brings it forward |

- macOS's black glyph stays black, so it can hardly be seen on CachyOS's dark panel and on GNOME's black top bar. The icon has to be the colored one, as on Windows.
- Without the library the app ends at once, so the app has to look for it first. Ubuntu has it; stock Arch and CachyOS have none, and the Arch VM had one only through `network-manager-applet`.
- The library calls itself deprecated in the log.
- It keeps a process of 20 to 31 MB running that is otherwise not there.

**4. Memory:** PSS, which splits shared pages among the programs that use them, with the private part in brackets.

| State | Arch | CachyOS | GNOME, Wayland | GNOME, X11 | Xfce | macOS (Phase 7) |
|---|---|---|---|---|---|---|
| Window open on Sites | 274 MB (192) | 245 MB (191) | 205 MB (139) | 182 MB (128) | 180 MB (128) | 82 to 115 MB |
| After opening five more pages | 288 MB | 260 MB | 222 MB | not measured | not measured | not measured |
| Icon only | 28 to 31 MB | 30 MB | 22 MB | 21 to 22 MB | 21 MB | 6 to 21 MB |
| Window closed, no icon | 0, no process | 0, no process | 0, no process | 0, no process | 0, no process | the same as icon only |

- The part that is not private depends on how many other programs use the same libraries.
- The web page's process takes about half (102 to 139 MB), the app a third or more (63 to 102 MB) and WebKit's network process 15 to 33 MB.
- Most of it is WebKitGTK itself: on CachyOS 62 MB of its code, 49 MB of its heap and 21 MB of JavaScriptCore. The graphics driver (Mesa, and the LLVM library it loads) is 18 MB.
- Telling WebKit to use no GPU at all saves 12 MB, which is not worth a setting.
- An open window uses 0.6 to 1.2% of one CPU; the icon alone uses none.
- The window is up 0.6 to 1.2 s after the menu entry starts, and lists the sites after 1.9 s on Ubuntu.

**5. Notifications: shown with Devid's name and icon on every desktop; a click opens Mail and brings the window forward.** On Plasma and GNOME the click can be anywhere on it. On Xfce only its button does this, and a click on the text just closes it.

Devid's own call to the freedesktop service works, and so does GLib's, which picks the service of the desktop. Two differences decide for the freedesktop call:

- GNOME removes its notifications by itself when the app ends, but keeps GLib's in its list, where a click does nothing.
- On Xfce its button reads "Open Mail"; GLib's shows only a check mark.

On Plasma and Xfce, one that is still on screen when the app ends does nothing when clicked, so the app should withdraw its own as it closes.

**6. The folder dialog: the desktop's own dialog opens through the portal**, on Plasma, GNOME and Xfce. Choosing and cancelling both reach the app. How long the dialog took on Ubuntu:

| | Through the portal | GTK's own dialog |
|---|---|---|
| GNOME, Wayland | 6 to 8.6 s | 0.3 to 0.4 s |
| GNOME, X11 | 0.2 to 0.6 s | not measured |
| Xfce | 0.3 to 1 s | 0.5 to 0.8 s |

The slow one is the VM's virtual GPU, not the portal. GNOME's portal is a GTK 4 program, which draws with the GPU; told to draw on the CPU (`GSK_RENDERER=cairo`), it showed the same dialog after 0.3 s, 3 of 3 times. So the app uses the portal on every desktop. Where there is none, GTK falls back to its own dialog; no VM was without one.

**7. Wayland, and X11.**

- **Size:** on Arch the window was wider than the screen at first. Wayland names no primary screen, so the app could not fit itself; taking any screen instead gives 984×680 there.
- **Place:** on Wayland the desktop decides it and does not tell the app. Plasma put it in the middle; GNOME maximized it, since it nearly fills the small screen. On X11 it opens in the middle and fits the screen, on GNOME and on Xfce.
- **Title bar:** Plasma and Xfce draw their own. GNOME draws none, so GTK adds one in Ubuntu's look with the usual three buttons. The page needs no window buttons on any of them.
- **Focus** goes back to Devid's window after the folder dialog. On GNOME on X11 the app had it back right away after one of two dialogs; the other was not looked into.
- On Plasma the app also runs on X11 through XWayland, with the same results. Plasma 6.8 has no X11 session of its own.

**8. The menu entry: found by name, with its icon**, in Plasma's menu, in GNOME's overview and dock, and in Xfce's application finder and menu, under Development. On Plasma the title bar and the task bar showed a stand-in icon until the app named itself `dev.devid.app`, as its menu entry is called. The entry in `~/.config/autostart` works on all three desktops: the app starts in the background at login, and the menu then opens its window. Without a tray icon it would only open a window at every login.

**9. The glib alert is gone.** Tauri 2.13 brought glib 0.22.11 (devid#198), and GitHub marks the alert fixed since 2026-12-11. The app stays on GTK 3.

**What else the VMs showed**

- **Settings' Health check failed under fish**, CachyOS's login shell: `fish: $@ is not supported`. macOS's app started Devid with the same line, so the fix went into 0.25.1 (devid#243), tested with the real fish on the same VM.
- **The page is sometimes drawn wrongly on Ubuntu**, on GNOME (Wayland and X11) and on Xfce: broken icons, stripes, once a quarter of the window. When a click on a notification brought the window back, 12 of 40 times left a mistake on GNOME and 2 of 16 on Xfce, mostly a few pixels. It is WebKit painting through Parallels' virtual GPU: with painting on the CPU (`WEBKIT_SKIA_ENABLE_CPU_RENDERING=1`) there was none in 20 and 16 tries, and on GNOME none either with software drawing or without WebKit's DMA-BUF renderer, in 20 tries each.
- **An update goes unnoticed:** once another file takes the binary's place, `current_exe()` names the deleted one.
- **The dark theme works on Plasma, on Ubuntu's GNOME and on Xfce.** GNOME elsewhere needs a step more: its own dark style sets only `color-scheme`, and the page stays light, since GTK 3 follows the theme's name. Ubuntu's Settings changes that name too.
- **Show in the file manager and Open in Terminal work:** Dolphin, GNOME's Files and Thunar open with the file selected, Konsole and GNOME Terminal in the project's folder. A site opens in the default browser, tried with Ubuntu's Firefox. Where Dolphin is a Flatpak, as on the Arch VM, nothing answers for the file manager on D-Bus, and `xdg-open` on the folder does the job. A terminal that has been closed stays behind as a dead process until the app ends, so the app has to collect it.
- **Thunar 4.18.8 can crash when it is asked to show a file that does not exist.** It was gone after 5 of 6 such requests, also when they did not come from Devid. The app has to look for the file first.

### What this changes in the plan

- **Closing ends the app**: confirmed on every desktop.
- **No tray icon and no "Open Devid at login" in the first Linux release.** The icon works on Ubuntu's GNOME and on Xfce. On Plasma it cannot raise the window, stock Arch and CachyOS lack its library, and it keeps 20 to 31 MB in memory for a process that is otherwise not there. Sites and databases start with the daemon, so the login entry has little to do without the icon. Both can come later as extras.
- **Install:** the plain binary with a menu entry and an icon under the home folder works on all three systems, with no root step. Setup names a missing WebKitGTK package and does not install it: on Arch that means upgrading the whole system, which is the user's decision.
- **The folder dialog** goes through the portal everywhere, as proposed.
- **X2 also has to:**
  - hand a second launch over to the first copy, with its token on Wayland, and ask for the focus with the X server's time on X11;
  - name the program `dev.devid.app`;
  - fit the window where no screen is the primary one;
  - notice an update by the path the app started from;
  - post notifications through the freedesktop service, with an "Open Mail" button, and withdraw them as the app closes;
  - follow GNOME's `color-scheme` for the dark theme;
  - look for a file before asking the file manager to show it, and open its folder when it is gone;
  - collect the terminals it opened;
  - move `devid_in_shell` and its tests out of `os/mac.rs`, so that macOS and Linux share them and CI still tests them with fish.

### Left to see on a real machine

- **Whether a real graphics card draws the page right.** Only the owner's own Linux machine can show it. If it does not, the app should tell WebKit to paint on the CPU.
- **How fast GNOME's folder dialog opens** with a real graphics card.
- **Ubuntu 26.04's desktop:** X4's test starts the app there on a virtual screen, without GNOME. Its portal, its notifications and its terminal, Ptyxis, are still to be seen.

## X3: install and uninstall

What the owner's plan left open is Claude's choice here, by the pattern of macOS and Windows.

- **Where setup gets the app:** from this devid's own release, `devid-v<version>`, checked against that release's `checksums.txt`, as on macOS and Windows. The asset is `Devid-linux-x86_64.tar.gz`: a tar, since unpacking a zip on Linux takes a package of its own.
- **Before X4 publishes it:** `checksums.txt` says whether the release has the app. Without an entry, `devid setup --gui` ends with "devid <version> has no desktop app for Linux; the CLI and the TUI do the same work", and downloads nothing. So a release made between X3 and X4 promises nothing, and X4 had no switch in the code to flip.
- **Where it goes:** the app in `~/.devid/app`, swapped whole on an update; the menu entry in `~/.local/share/applications/dev.devid.app.desktop`; the icon in six sizes in `~/.local/share/icons/hicolor`. No root step.
- **A missing WebKitGTK** does not stop the install. Setup names the package, `sudo apt install libwebkit2gtk-4.1-0` or `sudo pacman -Syu webkit2gtk-4.1`, and does not install it; `devid doctor` repeats it until it is there. After that one command the app opens, with no second `devid setup`.
- **Uninstall** quits the app, waits for WebKit's own processes, and removes the app, its entry, its icons and what its page kept (`~/.local/share/dev.devid.app`). Setup writes down which folders it had to make, and uninstall removes only those, and only when they are empty.
- **At login:** `devid login-item` refuses on Linux and is not in the help there; `devid status` and the TUI say nothing about the app at login.

## X4: the release build

- **The app has a job of its own in `release.yml`,** `build-linux-app` on `ubuntu-24.04`. `build-linux` checks devid on a system without WebKitGTK, and stays one. It keeps no cache: a cold build takes two minutes, and every cache pushes others out of the 10 GB that GitHub keeps for the repository.
- **What ships is what is tested:** `linux-app-e2e` takes the static devid and the packed app from their jobs and runs `scripts/linux-app-e2e.sh` with them on Ubuntu 24.04 and 26.04. It installs only `libwebkit2gtk-4.1-0`, the package that setup names. Nothing is published unless both pass.
- **"It starts" means that the page is up:** the app prints its page's title once the page is in the window, as the Windows test reads it. The job also keeps pictures of the virtual screen. That screen runs with `-noreset`: without it, it could refuse the app's new copy after an update, as the first dry run showed.
- **Self-update needed no new code:** the new devid's own `setup` updates an installed app, on Linux through X3's code. The test runs a real `devid self-update` while the app is open. Opening the app again must then end the old copy and leave one new one.
- **Every pull request** runs the same test, on 26.04 too (`linux-app-e2e-26`).

## X5: the guide, the rc and the release

**The guide** is a pull request in `devid-site`, in English and Indonesian: a section on the app in the Linux page, the app's Linux side on the other pages, the landing page's Ubuntu and Arch tabs, and 0.26 on the roadmap. The site is live, so it is merged with 0.26.0 and not before. The README changes with the 0.26.0 pull request for the same reason. It exists in English only.

**0.26.0-rc.1** comes first, as a pre-release: `devid-latest`, `devid self-update` and every install stay on 0.25.1. It is also the first real run of `publish` with the app. Afterwards `devid-v0.26.0-rc.1` has to hold `Devid-linux-x86_64.tar.gz`, named in its `checksums.txt`, and `devid-latest` has to be as before.

**On the owner's Ubuntu 24.04, Arch and CachyOS VMs,** one after the other, with a record of the machine before and after:

1. 0.25.1's `devid setup --gui` still refuses; then rc.1 goes over it with `DEVID_VERSION=0.26.0-rc.1` and `--gui`, as an update with the app would. On one VM, rc.1 is the first install.
2. Setup and `devid doctor` name the WebKitGTK package on Arch and CachyOS; once it is installed, the app opens without a second setup.
3. The menu entry with its icon, one copy, closing and opening while a site and a database answer.
4. A notification and its click, the folder dialog, a site's folder in a terminal and in the file manager.
5. The owner's own try of the app.
6. `devid self-update` from rc.1 to 0.26.0 once that is out, with the app open; then `devid uninstall --purge`, and the machine compared with the first record.

**Then 0.26.0:** its version pull request with the README, the release, the guide, and the closing docs.

## X5 results (2026-12-27)

**0.26.0 is out, with the app for Linux.** The owner tagged main ee597b7 (devid#252) on 2026-12-26, and release run 51869178440 passed every job. `devid-v0.26.0` is GitHub's Latest, `devid-latest` carries the same files, and all of them match `checksums.txt`. The guide (devid-site#30) went live the same day in English and Indonesian.

**rc.1 on the three VMs (2026-12-25), and 0.26.0 over it by `devid self-update` with the app open:**

| | Ubuntu 24.04.5, GNOME | Arch, KDE Plasma | CachyOS, KDE Plasma, fish |
|---|---|---|---|
| rc.1 with `--gui` | over 0.25.1, whose `devid setup --gui` refuses: 5 s | first install: 35 s | first install: 27 s |
| WebKitGTK | there | missing; setup and doctor name the package, and the app opens once it is there | as on Arch |
| Opening and closing, three rounds: requests answered, the site and PostgreSQL each | 164 of 164 | 177 of 177 | 184 of 184 |
| `devid self-update` to 0.26.0 | 5.2 s | 5.7 s | 2.9 s |
| Requests meanwhile, the site and PostgreSQL each | 149 of 151 | 164 of 166 | 162 of 164 |
| `devid uninstall --purge --delete-databases` | 4.4 s | 6.8 s | 3.4 s |

- **The rest of the list passed with rc.1:** the menu entry with its icon, one copy, a notification whose click opens the Mail page, the desktop's folder dialog, the file manager with the folder selected, and a site in the browser over HTTPS without a warning. "Open folder in terminal" opened GNOME Terminal and Konsole. The Arch VM has no terminal, and there the message names `sudo pacman -S --needed konsole`.
- **The update:** the CLI, the daemon and the app's file are 0.26.0's, and the open window stays rc.1 until it is closed, as meant. Two requests each failed, most likely while the daemon restarted. Opened again from the menu, the app runs the new file, and `devid doctor` says "all good".
- **devid#251 in the built app:** the lower left corner of a card is square in rc.1 and round in 0.26.0, on all three.
- **The uninstall,** with the app open, left no process, file, unit or firewall rule of Devid's. On Arch it turned systemd-resolved off again and put NetworkManager's `/etc/resolv.conf` back.
- **The VMs are as they were,** after the packages and test files that the checks had added were taken away by hand. What still differs is the systems' own: Java's certificate store and `/etc/.updated` on Arch and CachyOS, the Snap Store's automatic update and two CUPS files on Ubuntu, caches and the browsers' profiles; and one line of a test page in CachyOS's clipboard history. On CachyOS a Laravel project that the tests did not make was left for the owner to decide on.

**Not checked:** `sudo pacman -Syu webkit2gtk-4.1` itself, since it upgrades the owner's whole VM. The package came from Arch's archive, in the version of the VM's own lists.

**Found, and not fixed in 0.26.0:**

- **"Devid is not running" can stay in an open window** after the daemon restarts, as after a self-update from a terminal. On Ubuntu it stayed for 43 s and more, until another page was opened. On Arch it was there 3 s after the update and gone once another page was opened; on CachyOS it did not show. The page asks every 2 s. When a request falls in the restart it shows the error, and the next answer does not draw the page again if its data is what it was before (`refresh()` in `ui/app.js`). For the same reason the note that the window is still the old version does not show. macOS and Windows use the same page, and it is older than 0.26.
- **That note has it backwards for an rc:** on Arch, rc.1's window asked for an update of 0.26.0's daemon, since the page cannot read "0-rc" as a number. Only users of an rc can meet it.
- **`devid link` returns about 60 ms before nginx has the new site,** so a request right after it can fail on TLS (seen with 0.25.1).
- **`devid doctor` names Homebrew on Linux** in its advice for `php` on PATH.

## Milestones

| # | Milestone | Done when |
|---|---|---|
| X1 | **Spike** on the owner's Ubuntu, Arch KDE Plasma and CachyOS VMs on the old Intel Mac (never the M1, D-013) | the answers to "X1: what the spike must answer" are in this doc, and D-069 is confirmed or changed to match them (done 2026-12-24, see "X1 results") |
| X2 | **The app's Linux sides:** the window that ends on close, notifications, folder dialog, terminal, file manager, wording, and what X1 added to the list; no tray icon and no start at login | CI's `gui` job builds and tests them (passed on devid#246, merged 2026-12-24); the app's checks pass on the Ubuntu VM (done 2026-12-24, [record](../implementation-timeline/gui/2026-12-24-linux-app.md)) |
| X3 | **Install and uninstall:** `devid setup --gui` on Linux, the `.desktop` file and icon, the missing-package messages, `devid uninstall` | an end-to-end test on a runner (`linux-app-e2e`); uninstall leaves the VM as it was (done 2026-12-24, [record](../implementation-timeline/gui/2026-12-24-linux-install.md)) |
| X4 | **Release build:** the app in the Linux release job (`scripts/bundle-app-linux.sh` on `ubuntu-24.04`; the archive in `checksums.txt`, the assets and the release notes), a start-up smoke test, on 26.04 too, and self-update. With it, the help text of `--gui` names Linux, and the dry run drops "if this release has it for Linux" | a `release.yml` dry run builds and smoke-tests it (owner's OK for the dry run); done 2026-12-25 ([record](../implementation-timeline/gui/2026-12-25-linux-release.md)), and `publish` ran for the first time with X5's rc.1 the same day |
| X5 | **Docs and release:** the guide in English and Indonesian, the README, 0.26.0-rc.1 and 0.26.0 | released after an rc on the three VMs and the owner's try of the app (done 2026-12-27: 0.26.0 released on 2026-12-26, [record](../implementation-timeline/gui/2026-12-27-linux-0.26.0.md)) |

## Not in this phase

- arm64 Linux, Fedora, and Debian without systemd-resolved, as for the CLI (D-057).
- A Flatpak, a Snap, or packages in the distributions' repositories.
- Apache on Linux.
