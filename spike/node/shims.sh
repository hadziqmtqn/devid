#!/bin/bash
# Phase 21 N1, questions 2 to 7 on macOS and Linux: shims, nvm beside them, global packages, Yarn
# through Corepack, and the CA. Everything lives in a folder of its own with a HOME of its own.
#   shims.sh <fetch.py's folder> <work folder> [nvm.sh]
set -uo pipefail
RT="$(cd "$1" && pwd -P)"; mkdir -p "$2"; T="$(cd "$2" && pwd -P)"; NVM_SH="${3:-}"
HERE="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$T/log"
# Before HOME changes: rustup finds its toolchain there.
rustc -O "$HERE/shim.rs" -o "$T/shim" 2>"$T/log/rustc" || { cat "$T/log/rustc"; exit 1; }
export HOME="$T/home" N1_RT="$RT" npm_config_update_notifier=false npm_config_fund=false npm_config_audit=false
unset NVM_DIR NVM_BIN NVM_INC NODE_EXTRA_CA_CERTS
BIN="$HOME/.devid/bin"; mkdir -p "$BIN" "$T/log"
for n in node npm npx corepack yarn pnpm bun; do ln -f "$T/shim" "$BIN/$n"; done
SYS=/usr/bin:/bin:/usr/sbin:/sbin
export PATH="$BIN:$SYS"
ok() { if [ "$2" = "$3" ]; then echo "ok    $1: $2"; else echo "DIFF  $1: got '$2', wanted '$3'"; fi; }
major() { "$@" 2>&1 | sed -E 's/^v?([0-9]+).*/\1/' | tail -1; }

pick() {
  mkdir -p "$T/p/nvmrc/sub" "$T/p/nodever" "$T/p/engines" "$T/p/none"
  echo v24.11.0 >"$T/p/nvmrc/.nvmrc"; echo 22 >"$T/p/nodever/.node-version"
  echo '{"name":"e","engines":{"node":">=24 <25"}}' >"$T/p/engines/package.json"
  cd "$T/p/nvmrc/sub"; ok ".nvmrc above the folder" "$(major node -v)" 24
  cd "$T/p/nodever"; ok ".node-version" "$(major node -v)" 22
  cd "$T/p/engines"; ok "engines.node" "$(major node -v)" 24
  cd "$T/p/none"; ok "the default" "$(major node -v)" 26
}

scripts() { # npm's scripts, npx, child processes, workers and a native build's headers
  local d="$T/p/scripts"; mkdir -p "$d"; cd "$d"; echo 24 >.nvmrc
  cat >package.json <<'J'
{"name":"s","version":"1.0.0","scripts":{"v":"node -p process.version","deep":"npm run -s v","bin":"semver 1.2.3"},"dependencies":{"semver":"7"}}
J
  cat >t.js <<'J'
const { spawnSync, fork, execSync } = require('child_process'); const { Worker, isMainThread, parentPort } = require('worker_threads');
if (process.argv[2] === 'child') { process.send(process.version); process.exit() }
if (!isMainThread) { parentPort.postMessage(process.version) } else {
  const out = { exec: process.execPath.includes('node-24'), spawn: spawnSync('node', ['-v']).stdout.toString().trim(), npm: execSync('npm -v').toString().trim() };
  fork(__filename, ['child']).on('message', (m) => { out.fork = m; new Worker(__filename).on('message', (w) => { out.worker = w; console.log(JSON.stringify(out)) }) })
}
J
  npm install --silent >"$T/log/npm-install" 2>&1; ok "npm install" "$?" 0
  ok "npm run" "$(major npm run -s v)" 24
  ok "npm run in npm run" "$(major npm run -s deep)" 24
  ok "a script's own program" "$(npm run -s bin)" 1.2.3
  ok "npx" "$(npx --no semver 2.0.0)" 2.0.0
  echo "      processes: $(node t.js)"
}

native() { # an npm install script that builds with node-gyp, and Bun through its shim
  local d="$T/p/native"; mkdir -p "$d"; cd "$d"; echo 26 >.nvmrc
  echo '{"name":"n","version":"1.0.0","gypfile":true,"scripts":{"install":"node-gyp rebuild"}}' >package.json
  echo '{"targets":[{"target_name":"n","sources":["n.c"]}]}' >binding.gyp
  cat >n.c <<'C'
#include <node_api.h>
NAPI_MODULE_INIT() { napi_value v; napi_create_int32(env, 42, &v); return v; }
C
  npm install >"$T/log/native" 2>&1; ok "npm install with node-gyp" "$?" 0
  ok "the module it built" "$(node -p 'require("./build/Release/n.node")' 2>&1 | tail -1)" 42
  ok "bun" "$(bun -e 'console.log(6 * 7)' 2>&1 | tail -1)" 42
  ok "bun run, with node in the script" "$(cd "$T/p/native" && echo '{"scripts":{"v":"node -v"}}' >package.json && bun run --silent v 2>&1 | sed -E 's/^v([0-9]+).*/\1/')" 26
}

globals() { # the built-in npmrc of Devid's own copy names a folder outside the runtime
  local s=26 g="$HOME/.devid/node/global/26" rc="$RT/node-26/lib/node_modules/npm/npmrc"; cd "$T/p/none"
  echo "prefix=$g" >"$rc"
  ok "npm's global folder" "$(npm prefix -g)" "$g"
  npm install -g --silent cowsay@1.6.0 >"$T/log/npm-g" 2>&1; ok "npm install -g" "$?" 0
  ok "its command, by its path" "$("$g/bin/cowsay" hi | sed -n 2p)" "< hi >"
  ok "~/.npmrc untouched" "$([ -e "$HOME/.npmrc" ] && echo written || echo none)" none
  # npm updating itself replaces its own folder, the built-in file included
  npm install -g --silent npm@latest >"$T/log/npm-self" 2>&1
  echo "      after npm install -g npm: runtime's npmrc $([ -e "$rc" ] && echo kept || echo gone), npm in global folder $("$g/bin/npm" -v 2>&1 | tail -1), shim's npm $(npm -v)"
}

beside_nvm() {
  [ -n "$NVM_SH" ] || { echo "skip  nvm: no nvm.sh given"; return; }
  local H="$T/nvmhome"; mkdir -p "$H/.nvm/versions/node" "$H/.nvm/alias" "$H/.devid"
  cp "$NVM_SH" "$H/.nvm/nvm.sh"
  # nvm's own copies: 22 as its default, 24 beside it
  for s in 22 24; do v="$("$RT/node-$s/bin/node" -v)"; cp -Rc "$RT/node-$s" "$H/.nvm/versions/node/$v" 2>/dev/null || cp -R "$RT/node-$s" "$H/.nvm/versions/node/$v"; done
  echo 22 >"$H/.nvm/alias/default"
  local devid="export PATH=\"$BIN:\$PATH\"" nvm="export NVM_DIR=\"$H/.nvm\"; . \"\$NVM_DIR/nvm.sh\""
  for sh in zsh bash; do
    command -v $sh >/dev/null || continue
    local rc="$H/.${sh}rc" ; [ $sh = bash ] && rc="$H/.bash_profile"
    [ $sh = zsh ] && echo "$devid" >"$H/.zshenv"
    for order in nvm-first devid-first; do
      if [ $order = nvm-first ]; then printf '%s\n%s\n' "$nvm" "$devid" >"$rc"; else printf '%s\n%s\n' "$devid" "$nvm" >"$rc"; fi
      run() { env -i HOME="$H" N1_RT="$RT" PATH="$SYS" TERM=dumb $sh -lic "$1" 2>/dev/null | tail -1; }
      echo "      $sh, $order: new terminal $(run 'node -v'), after nvm use 24 $(run 'nvm use 24 >/dev/null; node -v'), npm there $(run 'nvm use 24 >/dev/null; npm prefix -g' | sed "s|$H|~|"), nvm says $(run 'nvm current')"
    done
  done
}

yarns() {
  export COREPACK_ENABLE_DOWNLOAD_PROMPT=0 COREPACK_HOME="$HOME/.devid/corepack-cache"
  for s in 22 24 26; do
    for y in none yarn@1.22.22 yarn@4.19.0; do
      ( d="$T/p/yarn-$s-$y"; mkdir -p "$d"; cd "$d"; echo $s >.nvmrc
        [ $y = none ] && echo '{"name":"y"}' >package.json || echo "{\"name\":\"y\",\"packageManager\":\"$y\"}" >package.json
        echo "      yarn on Node $s, packageManager $y: $(yarn --version 2>&1 </dev/null | tail -1); package.json $(grep -c packageManager package.json) pin" )
    done
  done
}
case "${4:-all}" in all) pick; scripts; native; globals; beside_nvm; yarns ;; *) $4 ;; esac
