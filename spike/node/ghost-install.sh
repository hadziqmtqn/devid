#!/bin/bash
# Phase 21 N1: Ghost-CLI's local install as `devid new ghost` would run it, on macOS and Linux: the
# shims first on PATH (shims.sh made them), no terminal, a HOME of its own, and stand-ins for Python,
# make and the compilers that only note that they were called.
#   ghost-install.sh <fetch.py's folder> <shims.sh's work folder> <new folder>
set -uo pipefail
RT="$(cd "$1" && pwd -P)" SHIMS="$(cd "$2" && pwd -P)/home/.devid/bin"
mkdir -p "$3/home" "$3/site" "$3/stand-ins"; T="$(cd "$3" && pwd -P)"
for p in python python3 cc c++ gcc g++ clang make; do
  printf '#!/bin/sh\necho "$0 $*" >>"%s/calls"\nexit 1\n' "$T" >"$T/stand-ins/$p"; chmod +x "$T/stand-ins/$p"
done
export HOME="$T/home" N1_RT="$RT" N1_DEFAULT=26 npm_config_update_notifier=false
export PATH="$T/stand-ins:$SHIMS:/usr/bin:/bin:/usr/sbin:/sbin"
free() { # KB, once it stands still: APFS gives space back late
  local a b i; a=$(df -Pk "$T" | awk 'END { print $4 }')
  for i in 1 2 3 4 5 6 7 8; do sleep 2; b=$(df -Pk "$T" | awk 'END { print $4 }'); [ $((a - b)) -lt 3000 ] && [ $((b - a)) -lt 3000 ] && break; a=$b; done
  echo "$b"
}
cd "$T/site" || exit 1
before=$(free) start=$SECONDS
npx --yes ghost-cli@latest install local --url https://ghost-n1.test --port 23680 --no-start --no-prompt --no-stack \
  --mail SMTP --mailhost 127.0.0.1 --mailport 25999 </dev/null >"$T/install.log" 2>&1
code=$? took=$((SECONDS - start)); sync
echo "ghost install local: exit $code in $took s, $(((before - $(free)) / 1024)) MB of disk (npm's cache included)"
[ $code = 0 ] || tail -40 "$T/install.log"
echo "  versions: $(cat .ghost-cli | tr -d ' \n'); current is $(readlink current || echo 'no link')"
echo "  Python or a compiler: $(sort "$T/calls" 2>/dev/null | uniq -c || true)$([ -e "$T/calls" ] || echo 'never called')"
exit $code
