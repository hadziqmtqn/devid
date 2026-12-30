#!/bin/bash
# Phase 21 N3 (D-072): Devid's Node.js, Bun and pnpm end to end, with their makers' real builds as
# node-latest pins them, on macOS, Ubuntu and Arch.
# 1. On a computer without a Node.js: `devid new` offers one; `node`, `npm`, `npx`, `corepack`,
#    `yarn`, `pnpm`, `bun` and a global package's command work in a terminal; a project's .nvmrc
#    picks the series, for its commands too; an update leaves a running program alone; removing.
# 2. Beside the user's nvm, in a new terminal of their shell: their `node` stays until they switch,
#    nothing is downloaded where theirs does, Devid's Yarn runs on it, and nvm's files and the
#    shell's are never touched.
# No sudo: it runs on a throwaway HOME and DEVID_HOME under /tmp.
#   scripts/node-e2e.sh <path to devid>
set -euo pipefail
DEVID="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
T="$(cd "$(mktemp -d /tmp/nodee2e.XXXXXX)" && pwd -P)"
DAEMON=""
SYSTEM=/usr/bin:/bin:/usr/sbin:/sbin
export LC_ALL=C
unset NVM_DIR NVM_BIN NODE_EXTRA_CA_CERTS NODE_OPTIONS DEVID_TERMINAL_PATH "${!npm_config_@}"

fail() {
  echo "FAIL: $*" >&2
  for f in "$T"/*/daemon.log "$T"/*/.devid/log/*.log; do [ -f "$f" ] && { echo "== $f" >&2; tail -25 "$f" >&2; }; done
  exit 1
}
stop_daemon() {
  [ -n "$DAEMON" ] || return 0
  "$DEVID" daemon stop >/dev/null 2>&1 || true
  wait "$DAEMON" 2>/dev/null || true
  DAEMON=""
}
cleanup() { stop_daemon; rm -rf "$T"; }
trap cleanup EXIT
step() { echo "== $*"; }
ok() { echo "ok: $*"; }
want() { # <what> <expected> <got>
  [ "$3" = "$2" ] || fail "$1: expected '$2', got '$3'"
  ok "$1: $3"
}
has() { case "$2" in *"$1"*) ;; *) fail "expected '$1' in: $2" ;; esac; }
free_ports() { python3 -c 'import socket
s = [socket.socket() for _ in range(3)]
for x in s: x.bind(("127.0.0.1", 0))
print(*(x.getsockname()[1] for x in s))'; }

# A user's home with Devid in it, its daemon running: home <name>
home() {
  stop_daemon
  export HOME="$T/$1" DEVID_HOME="$T/$1/.devid"
  mkdir -p "$DEVID_HOME/bin" "$HOME/Sites"
  cp "$DEVID" "$DEVID_HOME/bin/devid"
  read -r http https dns <<<"$(free_ports)"
  printf 'http_port = %s\nhttps_port = %s\ndns_port = %s\nupdate_check_minutes = 0\n' "$http" "$https" "$dns" >"$DEVID_HOME/config.toml"
}
start_daemon() {
  "$DEVID" daemon run >>"$HOME/daemon.log" 2>&1 &
  DAEMON=$!
  for _ in $(seq 100); do "$DEVID" status >/dev/null 2>&1 && return 0; sleep 0.1; done
  fail "the daemon did not start"
}
version_of() { "$DEVID" node list --json | python3 -c 'import json, sys
print(next(i["version"] for i in json.load(sys.stdin)["installed"] if (i["series"] or i["tool"]) == sys.argv[1]))' "$1"; }

step "a computer without Node.js"
home alone
# This computer may have a Node.js: Devid gets a login shell and a terminal without it.
printf '#!/bin/sh\n[ "$1" = -l ] && { shift; export PATH=%s; }\nexec /bin/sh "$@"\n' "$SYSTEM" >"$T/shell"
chmod +x "$T/shell"
export SHELL="$T/shell" DEVID_TERMINAL_PATH="$DEVID_HOME/bin:$SYSTEM"
start_daemon
"$DEVID" park "$HOME/Sites" >/dev/null
out="$("$DEVID" new express api </dev/null 2>&1)" && fail "devid new express without a Node.js: $out"
has "devid node install" "$out"
"$DEVID" new express api --yes
N26="$(version_of 26)"
# A terminal: Devid's commands, then the system's.
in_terminal() { (cd "$1" && shift && env PATH="$DEVID_HOME/bin:$SYSTEM" "$@" </dev/null); }
A="$HOME/Sites/api"
want "node in a terminal" "v$N26" "$(in_terminal "$A" node -v)"
want "a script's node" "v$N26" "$(in_terminal "$A" npm exec --offline -c 'node -v')"
has "." "$(in_terminal "$A" npx --version)"
want "corepack" "$(version_of corepack)" "$(in_terminal "$A" corepack --version)"
out="$(in_terminal "$A" node -e 'require("tls").connect; console.log(process.env.NODE_EXTRA_CA_CERTS)' 2>&1)"
want "the Devid CA for Node.js" "$DEVID_HOME/ca/devid-ca.crt" "$out"

step "yarn through Corepack, a global package, Bun and pnpm"
mkdir -p "$HOME/work/berry"
want "yarn without a project's version" 1.22.22 "$(in_terminal "$HOME/work" yarn --version)"
echo '{"name": "berry", "packageManager": "yarn@4.9.2"}' >"$HOME/work/berry/package.json"
want "yarn at the project's version" 4.9.2 "$(in_terminal "$HOME/work/berry" yarn --version)"
in_terminal "$HOME/work" npm install -g --no-fund --no-audit cowsay@1.6.0 >/dev/null 2>&1 || fail "npm install -g"
has "devid says hi" "$(in_terminal "$A" cowsay "devid says hi")"
in_terminal "$HOME/work" npm uninstall -g cowsay >/dev/null 2>&1
[ ! -e "$DEVID_HOME/bin/cowsay" ] || fail "cowsay is still a command"
ok "a global package's command came and went"
"$DEVID" bun install
"$DEVID" pnpm install
want "bun" "$(version_of bun)" "$(in_terminal "$A" bun --version)"
want "bunx" "$(version_of bun)" "$(in_terminal "$A" bunx --version)"
want "pnpm" "$(version_of pnpm)" "$(in_terminal "$A" pnpm --version)"
echo '{"name": "p", "dependencies": {"is-odd": "3.0.1"}}' >"$HOME/work/package.json"
for tool in bun pnpm; do
  rm -rf "$HOME/work/node_modules"
  in_terminal "$HOME/work" "$tool" install >"$T/$tool.log" 2>&1 || fail "$tool install: $(tail -5 "$T/$tool.log")"
  want "$tool install" true "$(in_terminal "$HOME/work" node -p 'require("is-odd")(3)')"
done

step "a project's own version, its commands, and an update"
"$DEVID" node install 24
N24="$(version_of 24)"
mkdir -p "$HOME/Sites/shop"
echo 24 >"$HOME/Sites/shop/.nvmrc"
want "node in a folder with .nvmrc 24" "v$N24" "$(in_terminal "$HOME/Sites/shop" node -v)"
"$DEVID" cmd add shop which -- node -v >/dev/null
"$DEVID" cmd start shop which >/dev/null
for _ in $(seq 50); do grep -qx "v$N24" "$DEVID_HOME/log/app-shop-which.log" 2>/dev/null && break; sleep 0.1; done
want "the site's command" "v$N24" "$(tail -1 "$DEVID_HOME/log/app-shop-which.log")"
"$DEVID_HOME/bin/node24" -e 'setInterval(() => {}, 1000)' &
RUNNING=$!
sleep 0.5
echo 24.0.0 >"$DEVID_HOME/node/24/.devid-version"
"$DEVID" update --check | grep -F "24.0.0 -> $N24" >/dev/null || fail "no update from 24.0.0"
"$DEVID" update
want "node24 after the update" "v$N24" "$(in_terminal "$A" node24 -v)"
kill -0 "$RUNNING" 2>/dev/null || fail "the update ended a running node24"
kill "$RUNNING"
wait "$RUNNING" 2>/dev/null || true
ok "a program that ran before the update goes on"
for tool in "node remove 24" "node remove 26" "bun remove" "pnpm remove"; do
  # shellcheck disable=SC2086 # the command's words
  "$DEVID" $tool
done
want "what is left in ~/.devid/bin" devid "$(ls "$DEVID_HOME/bin")"

step "beside nvm, in a new terminal of the user's shell"
unset DEVID_TERMINAL_PATH
home nvm
case "$(uname -s)" in Darwin) export SHELL=/bin/zsh; rcs=".zshrc" ;; *) export SHELL=/bin/bash; rcs=".bashrc .bash_profile" ;; esac
# Devid asks the account for its shell before $SHELL, and GitHub's Macs have bash there.
export DEVID_LOGIN_SHELL="$SHELL"
mkdir -p "$HOME/.nvm"
nvm="$(curl -fsSLI --retry 3 -o /dev/null -w '%{url_effective}' https://github.com/nvm-sh/nvm/releases/latest)"
curl -fsSL --retry 3 "https://github.com/nvm-sh/nvm/archive/refs/tags/${nvm##*/}.tar.gz" | tar xz -C "$HOME/.nvm" --strip-components 1
env PATH="$SYSTEM" NVM_DIR="$HOME/.nvm" bash -c '. "$NVM_DIR/nvm.sh" && nvm install 24' >"$T/nvm.log" 2>&1 || fail "nvm install 24: $(tail -3 "$T/nvm.log")"
for rc in $rcs; do
  printf 'export NVM_DIR="$HOME/.nvm"\n. "$NVM_DIR/nvm.sh"\nexport PATH="$HOME/.devid/bin:$PATH"\n' >"$HOME/$rc"
done
terminal() { env -i HOME="$HOME" USER="${USER:-u}" TERM=dumb PATH="$SYSTEM" "$SHELL" -lic "$1" 2>/dev/null </dev/null | tail -1; }
files() { (cd "$HOME" && find .nvm $rcs -type f -exec cksum {} + | sort | cksum); }
before="$(files)"
start_daemon
"$DEVID" park "$HOME/Sites" >/dev/null
OWN="$(terminal 'command -v node')"
has "/.nvm/versions/node/v24." "$OWN"
"$DEVID" update --check >/dev/null
[ ! -e "$DEVID_HOME/node" ] || fail "Devid made ~/.devid/node by itself"
out="$("$DEVID" node install 24 </dev/null 2>&1)" && fail "devid node install 24 did not ask: $out"
has "(nvm)" "$out"
[ ! -e "$DEVID_HOME/node" ] || fail "it was downloaded though nvm has it"
ok "nvm's 24 does; nothing was downloaded"
# --yes and `use`: GitHub's Ubuntu has a Yarn of its own, in /usr/local/bin.
"$DEVID" yarn install --yes
"$DEVID" yarn use devid --yes
want "yarn in a new terminal" "$DEVID_HOME/bin/yarn" "$(terminal 'command -v yarn')"
want "Devid's Yarn on nvm's Node.js" 1.22.22 "$(terminal 'yarn --version')"
want "node beside Devid's Yarn" "$OWN" "$(terminal 'command -v node')"
"$DEVID" yarn remove
[ ! -e "$DEVID_HOME/node" ] && [ ! -e "$DEVID_HOME/bin/yarn" ] || fail "Devid's Yarn left something behind"
"$DEVID" node install 24 --yes
want "node in a new terminal, after installing Devid's" "$OWN" "$(terminal 'command -v node')"
want "node24 in a new terminal" "$DEVID_HOME/bin/node24" "$(terminal 'command -v node24')"
"$DEVID" doctor >"$T/doctor" 2>&1 || true
grep -E '^ok +node in a new terminal: Node.js 24\..* \(nvm\)$' "$T/doctor" || fail "the doctor: $(grep node "$T/doctor")"
out="$("$DEVID" node use 24 </dev/null 2>&1)" && fail "devid node use 24 did not ask: $out"
has "will run Devid's Node.js 24" "$out"
"$DEVID" node use 24 --yes
want "node in a new terminal, after the switch" "$DEVID_HOME/bin/node" "$(terminal 'command -v node')"
want "npm in a new terminal" "$DEVID_HOME/node/global/24" "$(terminal 'npm prefix -g')"
"$DEVID" node use own --yes
want "node in a new terminal, back to their own" "$OWN" "$(terminal 'command -v node')"
want "nvm's files and the shell's" "$before" "$(files)"
echo "node-e2e: all checks passed"
