#!/bin/bash
# Phase 21 N1: does NODE_EXTRA_CA_CERTS make fetch trust a local CA in Node 22 to 26 and Bun?
#   ca.sh <fetch.py's folder> <work folder>
RT="$1"; mkdir -p "$2"; cd "$2" || exit 1
export MSYS_NO_PATHCONV=1 # Git Bash would turn -subj "/CN=…" into a Windows path
exe() { [ -e "$RT/$1" ] && echo "$RT/$1" || echo "$RT/$(echo "$1" | sed 's|/bin/|/|').exe"; }
openssl req -x509 -newkey rsa:2048 -nodes -days 2 -subj "/CN=N1 test CA" -keyout ca.key -out ca.crt 2>/dev/null
openssl req -newkey rsa:2048 -nodes -subj "/CN=localhost" -keyout s.key -out s.csr 2>/dev/null
printf 'subjectAltName=DNS:localhost\n' >ext; openssl x509 -req -in s.csr -CA ca.crt -CAkey ca.key -CAcreateserial -days 2 -extfile ext -out s.crt 2>/dev/null
"$(exe node-26/bin/node)" -e 'const s=require("https").createServer({key:fs.readFileSync("s.key"),cert:fs.readFileSync("s.crt")},(q,r)=>r.end("ok")).listen(24443,()=>fs.writeFileSync("up","1"));setTimeout(()=>process.exit(),20000)' & pid=$!
for _ in $(seq 50); do [ -e up ] && break; sleep 0.1; done
js='fetch("https://localhost:24443").then(r=>r.text()).then(t=>console.log(t),e=>console.log("refused:",e.cause?.code??e.code))'
for p in node-22/bin/node node-24/bin/node node-26/bin/node bun/bun; do
  echo "$p: without $(env -u NODE_EXTRA_CA_CERTS "$(exe $p)" -e "$js"), with $(NODE_EXTRA_CA_CERTS=ca.crt "$(exe $p)" -e "$js")"
done
kill $pid
