#!/bin/bash
# The desktop app on Linux end to end (Phase 19 X3 and X4, D-069), for a GitHub Ubuntu runner or the
# Arch VM of arch-vm.sh. From a release on disk (DEVID_RELEASE_BASE), as the other systems' tests use:
#   - a release without the app for Linux: `devid setup --gui` says so, and leaves nothing of the app;
#   - a release with it: the binary, the menu entry and the icons are in place, and a missing
#     WebKitGTK is named with this system's package;
#   - the app starts on a virtual screen and shows its page;
#   - `devid self-update` updates the app together with devid while it is open, and opening it again
#     ends the old copy and starts the new one;
#   - `devid uninstall --purge` quits the app while it runs and leaves the home folder as it was.
# No root step runs (`--no-sudo`). It uses this user's own home folder and systemd, so it is for
# throwaway runners and VMs only, never a workstation. Self-update's setup downloads PHP and nginx.
# Usage: scripts/linux-app-e2e.sh <path to devid> [Devid-linux-x86_64.tar.gz]
#   With the archive (scripts/bundle-app-linux.sh makes it) the system needs Xvfb and WebKitGTK 4.1.
#   Without it, a shell script stands in for the app, which then opens no window.
#   SCREENS=<folder> keeps pictures of the virtual screen there (XWD files, from Xvfb's -fbdir).
set -euo pipefail
DEVID="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
ARCHIVE="${2:-}"
[ -z "$ARCHIVE" ] || ARCHIVE="$(cd "$(dirname "$2")" && pwd)/$(basename "$2")"
ASSET=Devid-linux-x86_64.tar.gz
APP="$HOME/.devid/app/devid-gui"
ENTRY="$HOME/.local/share/applications/dev.devid.app.desktop"
THEME="$HOME/.local/share/icons/hicolor"
T="$(mktemp -d)"
step() { printf '\n== %s\n' "$*"; }
fail() { echo "FAIL: $*" >&2; exit 1; }

finish() {
  status=$?
  if [ "$status" -ne 0 ]; then
    picture failed || true
    for f in "$T"/*.log "$HOME/.devid/log/daemon.log"; do [ -f "$f" ] && echo "--- $f" && tail -40 "$f"; done
  fi
  [ -z "${XVFB:-}" ] || kill "$XVFB" 2>/dev/null || true
  rm -rf "$T"
}
trap finish EXIT

# Every file and folder of the home folder, with the content of all but large files. Left out: the
# toolchain and the checkout, which the test does not touch, GitHub's runner, which writes and removes
# its logs meanwhile, the cache, which every program shares, and the browsers' certificate databases,
# whose certificates linux-e2e.sh compares. A file that is gone or closed to this user does not end the
# test: find then exits with 1, and snapshot.log names the file.
snapshot() {
  (
    cd "$HOME"
    skip=(-path ./work -o -path ./actions-runner -o -path ./.cargo -o -path ./.rustup -o -path ./.cache -o -path ./.pki -o -name cert9.db -o -name key4.db)
    find . -xdev \( "${skip[@]}" \) -prune -o -printf '%y %m %p %l\n' || true
    find . -xdev \( "${skip[@]}" \) -prune -o -type f -size -1024k -exec sha256sum {} + || true
  ) 2>>"$T/snapshot.log" | sort
}
app_runs() { pgrep -u "$(id -u)" -f "$APP" >/dev/null; }
# The app prints its page's title once the page is in the window (crates/gui/src/main.rs).
pages() { grep -c 'the window shows the page "Devid"' "$T/app.log" || true; }
more_pages_than() { [ "$(pages)" -gt "$1" ]; }
gone() { [ ! -d "/proc/$1" ]; }
wait_for() { # <seconds> <what> <command>
  local end=$((SECONDS + $1)) what="$2"
  shift 2
  until "$@"; do
    [ "$SECONDS" -lt "$end" ] || fail "timed out waiting for $what"
    sleep 0.2
  done
}
picture() { # <name>
  if [ -n "${SCREENS:-}" ] && [ -f "$T/Xvfb_screen0" ]; then
    mkdir -p "$SCREENS"
    cp "$T/Xvfb_screen0" "$SCREENS/$1.xwd"
  fi
}
webkit() { ldconfig -p | grep -q 'libwebkit2gtk-4\.1\.so\.0'; }

step "The user's systemd"
sudo loginctl enable-linger "$USER"
export XDG_RUNTIME_DIR="/run/user/$(id -u)"
export DBUS_SESSION_BUS_ADDRESS="unix:path=$XDG_RUNTIME_DIR/bus"
for _ in $(seq 50); do [ -S "$XDG_RUNTIME_DIR/bus" ] && break; sleep 0.2; done
[ -S "$XDG_RUNTIME_DIR/bus" ] || fail "the user's systemd did not start"
# Ubuntu's desktop has an empty folder for the user's menu entries, which uninstall must leave. The
# units' folder is one that uninstall leaves behind when Devid made it, with or without the app.
mkdir -p "$HOME/.local/share/applications" "$HOME/.config/systemd/user"
snapshot >"$T/before.txt"

VERSION="$("$DEVID" --version | awk '{print $2}')"
RELEASE="$T/release/devid-v$VERSION"
export DEVID_RELEASE_BASE="file://$T/release"
mkdir -p "$RELEASE"
publish() { # <archive>
  cp "$1" "$RELEASE/$ASSET"
  (cd "$RELEASE" && sha256sum "$ASSET" >checksums.txt)
}
# Exit code 3: everything but the skipped root step is done.
setup() { # <log> [options]
  local log="$T/$1" code=0
  shift
  "$DEVID" setup --no-sudo --no-php --no-server "$@" >"$log" 2>&1 || code=$?
  cat "$log"
  return "$code"
}
[ -n "$ARCHIVE" ] || {
  mkdir -p "$T/stand-in/Devid/icons"
  printf '#!/bin/sh\nwhile :; do sleep 1; done\n' >"$T/stand-in/Devid/devid-gui"
  chmod +x "$T/stand-in/Devid/devid-gui"
  for size in 16 512; do echo "icon $size" >"$T/stand-in/Devid/icons/$size.png"; done
  ARCHIVE="$T/$ASSET"
  tar -czf "$ARCHIVE" -C "$T/stand-in" Devid
  STAND_IN=1
}

step "A release without the app"
echo "$(printf '0%.0s' $(seq 64))  devid-linux-x86_64" >"$RELEASE/checksums.txt"
"$DEVID" setup --dry-run --gui | grep -F "install the Devid app ($HOME/.devid/app, sha256-checked)" || fail "a dry run does not name the app"
code=0; setup none.log --gui || code=$?
[ "$code" = 1 ] || fail "setup --gui ended with $code, not 1"
grep -q "devid $VERSION has no desktop app for Linux" "$T/none.log" || fail "setup does not say that the release lacks the app"
[ ! -e "$ENTRY" ] && [ ! -e "$HOME/.devid/app" ] && [ ! -e "$THEME/16x16/apps/dev.devid.app.png" ] || fail "something of the app is there"

step "devid setup --gui"
publish "$ARCHIVE"
code=0; setup gui.log --gui || code=$?
[ "$code" = 3 ] || fail "setup --gui ended with $code, not 3 (the root step left out)"
D="$HOME/.devid/bin/devid"
tar -xzf "$ARCHIVE" -C "$T"
cmp "$T/Devid/devid-gui" "$APP" || fail "the app's binary is not the release's"
[ -x "$APP" ] || fail "$APP cannot be run"
for icon in "$T"/Devid/icons/*.png; do
  size="$(basename "$icon" .png)"
  cmp "$icon" "$THEME/${size}x$size/apps/dev.devid.app.png" || fail "the $size px icon is not in place"
done
cat "$ENTRY"
grep -qx "Exec=\"$APP\"" "$ENTRY" || fail "the menu entry does not start $APP"
grep -qx 'StartupWMClass=dev.devid.app' "$ENTRY" || fail "the menu entry does not carry the app's name"
if command -v desktop-file-validate >/dev/null; then desktop-file-validate "$ENTRY" || fail "the menu entry is not valid"; fi
"$D" doctor >"$T/doctor.log" 2>&1 || true # the root step is missing, which doctor reports
grep -q '^ok       the Devid app is in the application menu' "$T/doctor.log" || fail "doctor does not find the menu entry"
if command -v pacman >/dev/null; then package='sudo pacman -Syu webkit2gtk-4.1'; else package='sudo apt install libwebkit2gtk-4.1-0'; fi
if webkit; then
  if grep -q 'WebKitGTK' "$T/gui.log"; then fail "setup asks for WebKitGTK, which is there"; fi
  grep -q '^ok       WebKitGTK 4.1 is installed' "$T/doctor.log" || fail "doctor does not find WebKitGTK"
else
  grep -qF "$package" "$T/gui.log" || fail "setup does not name the WebKitGTK package"
  grep -A1 '^PROBLEM  WebKitGTK 4.1' "$T/doctor.log" | grep -qF "$package" || fail "doctor does not name the WebKitGTK package"
fi

step "The app starts"
if [ -n "${STAND_IN:-}" ]; then
  "$APP" &
  APP_PID=$!
  sleep 0.5
else
  webkit || fail "the app needs WebKitGTK 4.1 here"
  # -noreset: an X server starts afresh when its last client leaves, and refuses connections meanwhile.
  # The app is the only client here, and after an update its new copy connects once the old one is gone.
  Xvfb :97 -screen 0 1280x800x24 -noreset -fbdir "$T" >"$T/xvfb.log" 2>&1 & XVFB=$!
  export DISPLAY=:97
  unset WAYLAND_DISPLAY
  wait_for 10 "the virtual screen" [ -S /tmp/.X11-unix/X97 ]
  : >"$T/app.log"
  "$APP" >>"$T/app.log" 2>&1 &
  APP_PID=$!
  wait_for 30 "the app's page" more_pages_than 0
  [ -d "$HOME/.local/share/dev.devid.app" ] || fail "the app's web view keeps its data elsewhere"
  sleep 3 # for the page to be painted, and for an app that ends right after its start
  picture started
fi
app_runs || fail "the app does not run"

step "devid self-update, while the app is open"
cp "$ENTRY" "$T/entry"
touch "$T/Devid/second"
tar -czf "$T/second.tar.gz" -C "$T" Devid
publish "$T/second.tar.gz"
# The newest release is this same devid, labelled 99.0.0, as in windows-setup-e2e.ps1. Its setup takes
# the app from the release of the version it really has.
LATEST="$T/release/latest"
mkdir -p "$LATEST"
cp "$DEVID" "$LATEST/devid-linux-x86_64"
echo 99.0.0 >"$LATEST/devid-version.txt"
(cd "$LATEST" && sha256sum devid-linux-x86_64 >checksums.txt)
# With --no-sudo, as the app runs it. The root step is still missing, which it says at its end.
code=0; "$D" self-update --no-sudo >"$T/self-update.log" 2>&1 || code=$?
cat "$T/self-update.log"
[ "$code" = 1 ] || fail "self-update ended with $code, not 1 (the root step left out)"
grep -q 'devid 99.0.0 is installed, but its system setup' "$T/self-update.log" || fail "self-update did not install the new devid"
[ -e "$HOME/.devid/app/second" ] || fail "self-update did not update the installed app"
cmp "$T/entry" "$ENTRY" || fail "the update changed the menu entry"
if ls -d "$HOME"/.devid/.Devid.* 2>/dev/null; then fail "the update left its working folders"; fi
if gone "$APP_PID"; then fail "the update ended the open app"; fi

if [ -z "${STAND_IN:-}" ]; then
  step "Opening the app again after the update"
  # The open copy sees another file at its path and makes way: either this launch or the copy that the
  # old one starts takes its place, and only one of them stays.
  before="$(pages)"
  "$APP" >>"$T/app.log" 2>&1 &
  wait_for 20 "the old copy to end" gone "$APP_PID"
  wait_for 30 "the new copy's page" more_pages_than "$before"
  sleep 3
  picture updated
  running="$(pgrep -u "$(id -u)" -f "$APP")" || fail "the app does not run after the update"
  [ "$(wc -w <<<"$running")" = 1 ] || fail "more than one copy runs: $running"
  [ "$(readlink "/proc/$running/exe")" = "$APP" ] || fail "the app still runs from its old file"
fi

step "devid uninstall --purge, while the app runs"
app_runs || fail "the app does not run"
"$D" uninstall --purge | tee "$T/uninstall.log"
grep -q 'its entry in the application menu' "$T/uninstall.log" || fail "uninstall does not name the app"
sleep 2 # for WebKit's own processes, which end after the app
if app_runs; then fail "the app still runs"; fi
snapshot >"$T/after.txt"
diff "$T/before.txt" "$T/after.txt" || fail "uninstall left the home folder changed (see the diff above)"
echo
echo "linux-app-e2e: all checks passed"
