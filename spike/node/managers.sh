#!/bin/bash
# Phase 21 N1, questions 3 and 4: Devid's shims beside the real nvm, fnm and Volta, in zsh, bash and
# fish, and detect.py on what they, Homebrew, the distribution and Corepack installed.
#   managers.sh <fetch.py's folder> <shims.sh's work folder> <new folder>
# The managers and their Nodes go into a HOME of their own. INSTALL=1 (CI's throwaway computers only)
# also installs Node with apt, pacman, or on a Mac Node.js's own .pkg, and with Homebrew where it has
# builds (on an Intel Mac it would compile Node for hours).
set -uo pipefail
RT="$(cd "$1" && pwd -P)" BIN="$(cd "$2" && pwd -P)/home/.devid/bin"; mkdir -p "$3/home" "$3/own" "$3/log"; T="$(cd "$3" && pwd -P)"
HERE="$(cd "$(dirname "$0")" && pwd)" H="$T/home" SYS=/usr/bin:/bin:/usr/sbin:/sbin OS="$(uname -s)"
[ "$OS" = Darwin ] && FNM="$H/Library/Application Support/fnm" || FNM="$H/.local/share/fnm"
clean() { env -i HOME="$H" USER="${USER:-u}" N1_RT="$RT" PATH="$SYS" TERM=dumb NVM_DIR="$H/.nvm" VOLTA_HOME="$H/.volta" "$@"; }

install_managers() {
  local v
  mkdir -p "$H/.nvm" "$FNM" "$H/.volta/bin" "$H/.config/fish/conf.d"
  v="$(curl -fsSLI -o /dev/null -w '%{url_effective}' https://github.com/nvm-sh/nvm/releases/latest)"; v="${v##*/}"
  curl -fsSL "https://github.com/nvm-sh/nvm/archive/refs/tags/$v.tar.gz" | tar xz -C "$H/.nvm" --strip-components 1
  (cd "$T" && curl -fsSLO "https://github.com/Schniz/fnm/releases/latest/download/fnm-$([ "$OS" = Darwin ] && echo macos || echo linux).zip" && unzip -qo fnm-*.zip -d "$FNM" && chmod +x "$FNM/fnm")
  curl -fsSL "https://github.com/volta-cli/volta/releases/download/v2.0.2/volta-2.0.2-$([ "$OS" = Darwin ] && echo macos || echo linux).tar.gz" | tar xz -C "$H/.volta/bin"
  { clean bash -c '. "$NVM_DIR/nvm.sh"; nvm install 24; nvm install 22; nvm alias default 22; nvm exec 24 corepack enable' >"$T/log/nvm" 2>&1; echo "nvm $v: exit $?"; } &
  { clean "$FNM/fnm" install 24 >"$T/log/fnm" 2>&1; clean "$FNM/fnm" install 22 >>"$T/log/fnm" 2>&1 && clean "$FNM/fnm" default 22; echo "$("$FNM/fnm" --version): exit $?"; } &
  { clean "$H/.volta/bin/volta" install node@24 node@22 >"$T/log/volta" 2>&1; echo "Volta $("$H/.volta/bin/volta" --version): exit $?, $(ls "$H/.volta/bin" | tr '\n' ' ')"; } &
  wait
}

lines() { # <manager> <shell>: what its installer adds to the shell's startup file
  case "$1-$2" in
    nvm-*) echo "export NVM_DIR=\"$H/.nvm\"; . \"\$NVM_DIR/nvm.sh\"" ;;
    fnm-fish) echo "set -gx PATH \"$FNM\" \$PATH; fnm env --use-on-cd --shell fish | source" ;;
    fnm-*) echo "export PATH=\"$FNM:\$PATH\"; eval \"\$(fnm env --use-on-cd --shell $2)\"" ;;
    volta-fish) echo "set -gx VOLTA_HOME \"$H/.volta\"; set -gx PATH \"\$VOLTA_HOME/bin\" \$PATH" ;;
    volta-*) echo "export VOLTA_HOME=\"$H/.volta\"; export PATH=\"\$VOLTA_HOME/bin:\$PATH\"" ;;
  esac
}

beside() { # <manager>
  local m="$1" sh rc bin first use which; case $m in nvm) use="nvm use 24" ;; fnm) use="fnm use 24" ;; volta) use="volta install node@24" ;; esac
  for sh in zsh bash fish; do
    command -v $sh >/dev/null || { echo "  $sh is not here"; continue; }
    [ $m-$sh = nvm-fish ] && continue # nvm does not work in fish
    for which in series own; do # Devid's Node is the default, or the user's stays (no shims then)
      [ $which = series ] && bin="$BIN" || bin="$T/own"
      for first in "$m" devid; do
        [ $m = volta ] && clean "$H/.volta/bin/volta" install node@22 >/dev/null 2>&1
        rm -f "$H"/.zshenv "$H"/.zshrc "$H"/.bash_profile "$H"/.config/fish/conf.d/* "$H/.config/fish/config.fish"
        if [ $sh = fish ]; then # Devid's own file in conf.d (install.rs) comes before config.fish
          [ $first = devid ] || continue
          echo "fish_add_path --global --move --path '$bin'" >"$H/.config/fish/conf.d/devid.fish"; lines $m fish >"$H/.config/fish/config.fish"
        else
          [ $sh = zsh ] && { echo "export PATH=\"$bin:\$PATH\"" >"$H/.zshenv"; rc="$H/.zshrc"; } || rc="$H/.bash_profile"
          if [ $first = devid ]; then { echo "export PATH=\"$bin:\$PATH\""; lines $m $sh; } >"$rc"; else { lines $m $sh; echo "export PATH=\"$bin:\$PATH\""; } >"$rc"; fi
        fi
        run() { clean "$(command -v $sh)" -lic "$1" 2>/dev/null </dev/null | tail -1; }
        echo "  $sh, default $which, the later line is $([ $first = devid ] && echo "$m's" || echo "Devid's"): new terminal $(run 'node -v'), after $use $(run "$use >/dev/null; node -v")"
      done
    done
  done
  return 0
}

more_nodes() {
  if command -v brew >/dev/null; then
    [ "$(uname -m)" = arm64 ] && { HOMEBREW_NO_AUTO_UPDATE=1 brew install node >"$T/log/brew" 2>&1; echo "Homebrew: exit $?"; }
    local v; v="$("$RT/node-24/bin/node" -v)"; curl -fsSL -o "$T/node.pkg" "https://nodejs.org/dist/$v/node-$v.pkg" && sudo installer -pkg "$T/node.pkg" -target / >"$T/log/pkg" 2>&1; echo "Node.js's .pkg: exit $?"
  elif command -v apt-get >/dev/null; then sudo apt-get install -y --no-install-recommends nodejs npm >"$T/log/apt" 2>&1; echo "apt: exit $?"
  elif command -v pacman >/dev/null; then sudo pacman -S --noconfirm nodejs npm >"$T/log/pacman" 2>&1; echo "pacman: exit $?"
  fi
}

install_managers
for m in nvm fnm volta; do echo "Beside $m:"; beside $m; done
[ -n "${INSTALL:-}" ] && more_nodes
rm -f "$H"/.zshenv "$H"/.bash_profile; { lines nvm zsh; echo "export PATH=\"$BIN:\$PATH\""; } >"$H/.zshrc"
echo "nvm use 24 behind Devid's shims says: $(clean zsh -lic 'nvm use 24' 2>&1 </dev/null | tr '\n' ' ')"
echo "Detection, with nvm's and Volta's lines in the shell's file:"
{ lines volta zsh; lines nvm zsh; } >"$H/.zshrc"
[ "$OS" = Darwin ] && [ -x /opt/homebrew/bin/brew ] && echo 'eval "$(/opt/homebrew/bin/brew shellenv)"' >"$H/.zprofile"
rm -rf "$H/.cache/node"; clean SHELL="$(command -v zsh)" python3 -I "$HERE/detect.py"
[ -e "$H/.cache/node/corepack" ] && echo "DIFF  Corepack downloaded something" || echo "ok    nothing was downloaded"
