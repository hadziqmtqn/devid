#!/bin/bash
# Phase 21 N1: a Ghost site served by a released Devid, started by its first visit (D-054), through
# nginx, Caddy and Apache, with SQLite and with MySQL 8.4.
#   ghost-site.sh <devid> <node> <Ghost's folder> [servers]
# A daemon in a throwaway DEVID_HOME and HOME on spare ports; the folder's config is put back.
# FROM=<a Devid home> clones its nginx and MySQL instead of downloading them. The account it makes
# in the throwaway Ghost gets a random password that is printed nowhere.
set -uo pipefail
DEVID_SRC="$1" NODE="$2" SITE="$(cd "$3" && pwd -P)"; shift 3; SERVERS="${*:-nginx caddy apache}"
T="$(cd "$(mktemp -d /tmp/dvn1.XXXXXX)" && pwd -P)"; export HOME="$T/user" DEVID_HOME="$T/home"; HTTPS=18443 PORT=23680
D="$DEVID_HOME/bin/devid"; mkdir -p "$DEVID_HOME/bin" "$HOME"; cp "$DEVID_SRC" "$D"
cp "$SITE/config.development.json" "$T/config.bak"
cleanup() { "$D" daemon stop >/dev/null 2>&1; wait 2>/dev/null; cp "$T/config.bak" "$SITE/config.development.json"; [ -n "${KEEP:-}" ] && cp -R "$DEVID_HOME/log" "$KEEP"; rm -rf "$T"; }
trap cleanup EXIT
printf 'http_port = 18088\nhttps_port = %s\ndns_port = 15353\nupdate_check_minutes = 0\n\n[databases.mysql]\nseries = "8.4"\nport = 13306\n' $HTTPS >"$DEVID_HOME/config.toml"
if [ -n "${FROM:-}" ]; then mkdir -p "$DEVID_HOME/db" "$DEVID_HOME/nginx"; cp -Rc "$FROM/db/mysql-8.4" "$DEVID_HOME/db/"; cp -Rc "$FROM/nginx/bin" "$DEVID_HOME/nginx/"; fi
"$D" daemon run >"$T/daemon.log" 2>&1 &
for _ in $(seq 100); do "$D" status >/dev/null 2>&1 && break; sleep 0.1; done
quiet() { "$@" >"$T/out" 2>&1 || { echo "FAIL: $*: $(tail -3 "$T/out")"; return 1; }; }
for s in $SERVERS; do quiet "$D" server install $s; done
quiet "$D" link ghost-n1 --path "$SITE"
quiet "$D" app set ghost-n1 --preset node --upstream $PORT --pass-host ${PASS_HOST:-on}
quiet "$D" cmd add ghost-n1 ghost -- "exec '$NODE' current/index.js"
quiet "$D" cmd on-demand ghost-n1 ghost --idle 1
URL="https://ghost-n1.test:$HTTPS"
get() { curl -sk --max-time 75 --resolve "ghost-n1.test:$HTTPS:127.0.0.1" "$@"; }
# Merges the JSON on its input into Ghost's config: a password must not show in a process list.
config() { "$NODE" -e 'const f=process.argv[1],c=JSON.parse(fs.readFileSync(f));Object.assign(c,JSON.parse(fs.readFileSync(0)));fs.writeFileSync(f,JSON.stringify(c,null,2))' "$SITE/config.development.json"; }
running() { lsof -nP -t -iTCP:$PORT -sTCP:LISTEN >/dev/null && echo running || echo stopped; }

visits() { # cold start, pages, admin, an account, a login and an image through the server
  local codes="" t0 c i; t0=$(perl -MTime::HiRes=time -e 'print time')
  for i in $(seq 60); do c=$(get -o "$T/page" -w '%{http_code}' "$URL/"); codes="$codes $c"; [ "$c" = 200 ] && break; cp "$T/page" "$T/early"; sleep 0.3; done
  echo "  first visit:$codes, the page after $(perl -MTime::HiRes=time -e "printf '%.1f', time-$t0") s; links to $(grep -oE 'https?://ghost-n1.test[:0-9]*' "$T/page" | sort | uniq -c | tr -s ' ' | tr '\n' ' ')"
  [ -e "$T/early" ] && echo "  before it: $(grep -oE '<title>[^<]*|<h1[^>]*>[^<]*|http-equiv="refresh"[^>]*' "$T/early" | head -3 | tr '\n' ' ')"
  echo "  /ghost/ $(get -o /dev/null -w '%{http_code} after %{num_redirects} redirects' -L --max-redirs 5 "$URL/ghost/")"
  local pass; pass="$(openssl rand -hex 12)"; rm -f "$T/jar"
  cat >"$T/setup.json" <<J
{"setup":[{"name":"Test","email":"test@example.com","password":"$pass","blogTitle":"N1"}]}
J
  echo "{\"username\":\"test@example.com\",\"password\":\"$pass\"}" >"$T/login.json"
  local api="$URL/ghost/api/admin" h=(-H "Origin: $URL" -H 'Accept-Version: v6.0' -H 'Content-Type: application/json')
  echo "  account $(get "${h[@]}" -o "$T/r" -w '%{http_code}' -d @"$T/setup.json" "$api/authentication/setup/"), login $(get "${h[@]}" -c "$T/jar" -o "$T/r" -w '%{http_code}' -d @"$T/login.json" "$api/session/")"
  base64 -d >"$T/dot.png" <<<iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==
  local img; img=$(get -b "$T/jar" -H "Origin: $URL" -F "file=@$T/dot.png;type=image/png" -F purpose=image "$api/images/upload/" | grep -oE 'https?:[^"]+png' | head -1)
  echo "  image upload: ${img:-FAILED}, served $(get -o /dev/null -w '%{http_code}' "$img")"
}
reset_db() { rm -f "$SITE"/content/data/ghost-n1.db*; }
for s in $SERVERS; do
  quiet "$D" cmd stop ghost-n1 ghost; quiet "$D" server use $s; reset_db
  config <<<"{\"url\":\"$URL\",\"database\":{\"client\":\"sqlite3\",\"connection\":{\"filename\":\"$SITE/content/data/ghost-n1.db\"}}}"
  echo "$s, SQLite:"; sleep 1; visits
done
if [ -z "${NO_MYSQL:-}" ]; then
  quiet "$D" cmd stop ghost-n1 ghost
  quiet "$D" db start mysql 8.4 && quiet "$D" db user add mysql ghostn1 && "$D" db env mysql ghostn1 >"$T/env"
  v() { sed -n "s/^$1=//p" "$T/env" | tr -d '"'; }
  config <<<"{\"database\":{\"client\":\"mysql\",\"connection\":{\"host\":\"127.0.0.1\",\"port\":$(v DB_PORT),\"user\":\"$(v DB_USERNAME)\",\"password\":\"$(v DB_PASSWORD)\",\"database\":\"$(v DB_DATABASE)\"}}}"
  echo "$s, MySQL 8.4:"; visits
  ps -axww -o command= >"$T/ps" # to a file first, or grep finds itself
  echo "  processes that show its password: $([ -n "$(v DB_PASSWORD)" ] && grep -cF -- "$(v DB_PASSWORD)" "$T/ps")"
fi
# the idle stop: one minute without a visit
if [ -n "${IDLE:-}" ]; then
  was=$(running) start=$SECONDS # Devid looks every 30 s, and a connection it saw counts as a visit
  while [ "$(running)" = running ] && [ $((SECONDS - start)) -lt 180 ]; do sleep 2; done
  echo "  before the idle spell: $was; $(running) after $((SECONDS - start)) s without a visit"
  codes=""; for _ in $(seq 60); do c=$(get -L -o /dev/null -w '%{http_code}' "$URL/"); codes="$codes $c"; [ "$c" = 200 ] && break; sleep 0.3; done
  echo "  visited again:$codes, $(running)"
fi
reset_db
