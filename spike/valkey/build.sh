#!/bin/bash
# Phase 22 C1 (D-073): build Valkey from its official source, on macOS (12 and later, this computer's
# chip), Linux x86_64 (glibc 2.17 and later, with zig as PostgreSQL's build in devid-binaries) or
# Windows (in MSYS2's own environment, not MinGW's).
#   spike/valkey/build.sh <work dir> [version]     -> <work>/valkey-<version>/ and a .tar.gz of it
# JOBS limits the cores and OPT is the optimization. On Linux, ZIG is the zig program. Nothing is
# installed and nothing outside <work> is changed.
set -euo pipefail
WORK="$(mkdir -p "$1" && cd "$1" && pwd)"
VER="${2:-9.1.5}"
OPT="${OPT:--O2}"
case "$VER" in # valkey-io/valkey-hashes
  9.1.5) SHA=5cf90c3d46a482aaa9e4b73fdd56ed08efde5a84f79ade9ce6f40f019fc8b66b ;;
  9.2.2) SHA=3f9c5968701a17f16497f77396e2d1ea658c65533a455a0584d7d93fb6c072c8 ;;
  *) echo "no checksum here for Valkey $VER" >&2; exit 1 ;;
esac
case "$(uname -s)" in
  Darwin) OS=darwin JOBS="${JOBS:-$(sysctl -n hw.ncpu)}" ;;
  Linux) OS=linux JOBS="${JOBS:-$(nproc)}" ;;
  MSYS_NT*) OS=windows JOBS="${JOBS:-$(nproc)}" ;;
  *) echo "not for $(uname -s)" >&2; exit 1 ;;
esac
sha256() { if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi; }

cd "$WORK"
mkdir -p src
[ -f "src/valkey-$VER.tar.gz" ] || curl -fsSL --retry 5 --retry-delay 5 --retry-all-errors \
  -o "src/valkey-$VER.tar.gz" "https://github.com/valkey-io/valkey/archive/refs/tags/$VER.tar.gz"
(cd src && echo "$SHA  valkey-$VER.tar.gz" | sha256 -c -)
rm -rf "src/valkey-$VER" && tar -C src -xzf "src/valkey-$VER.tar.gz"
S="$WORK/src/valkey-$VER"

# No TLS (the server listens on 127.0.0.1 only), no systemd, no redis-* names. Without -O3 there is
# no link-time optimization, which zig's archiver and MSYS2's linker would each need help with.
ARGS=(BUILD_TLS=no USE_SYSTEMD=no USE_REDIS_SYMLINKS=no "OPTIMIZATION=$OPT")
if [ "$OS" = darwin ]; then
  SDKROOT="$(xcrun --show-sdk-path)"
  export SDKROOT MACOSX_DEPLOYMENT_TARGET=12.0
elif [ "$OS" = linux ]; then
  : "${ZIG:?set ZIG to the zig program}"
  # `--version`, which the Makefile asks to recognise clang, does not know a target with a glibc version.
  printf '#!/bin/sh\n[ "$*" = --version ] && exec "%s" cc --version\nexec "%s" cc -target x86_64-linux-gnu.2.17 -fno-sanitize=undefined "$@"\n' "$ZIG" "$ZIG" >"$WORK/zigcc"
  printf '#!/bin/sh\nexec "%s" ar "$@"\n' "$ZIG" >"$WORK/zigar"
  printf '#!/bin/sh\nexec "%s" ranlib "$@"\n' "$ZIG" >"$WORK/zigranlib"
  chmod +x "$WORK"/zig{cc,ar,ranlib}
  export CC="$WORK/zigcc"
  # Valkey picks its fastest code for the processor at run time, through a table that GCC's own small
  # library has and zig's has not.
  ARGS+=("SERVER_LDFLAGS=$(gcc -print-libgcc-file-name)")
  ARGS+=("CC=$WORK/zigcc" "AR=$WORK/zigar" "RANLIB=$WORK/zigranlib")
else
  # What valkey-windows changes too: these flags do not exist there, and the server finds its Lua
  # engine among its own exported names. FD_SETSIZE: select() is all there is, and 64 is its default.
  sed -i -e 's/-rdynamic//g' -e 's/-ldl//g' -e 's/-lrt//g' "$S/src/Makefile"
  sed -i 's/^int ValkeyModule_On[A-Za-z]*_lua(/__attribute__((dllexport)) &/' "$S/src/modules/lua/engine_lua.c"
  [ "$(grep -c dllexport "$S/src/modules/lua/engine_lua.c")" = 2 ] # it is loaded, and unloaded at a stop
  ARGS+=("CFLAGS=-Wno-char-subscripts -D_GNU_SOURCE -DFD_SETSIZE=4096")
fi

start=$(date +%s)
make -C "$S/src" -j"$JOBS" "${ARGS[@]}" valkey-server valkey-cli >"$WORK/make-$VER.log" 2>&1 ||
  { grep -nE 'error: |undefined (symbol|reference)|\*\*\*' "$WORK/make-$VER.log" | tail -40 >&2 || true; tail -30 "$WORK/make-$VER.log" | cut -c1-400 >&2; exit 1; }
echo "built Valkey $VER ($OPT) in $(($(date +%s) - start)) s; $(grep -c 'warning:' "$WORK/make-$VER.log" || true) warnings"

OUT="$WORK/valkey-$VER"
rm -rf "$OUT" && mkdir -p "$OUT/bin" "$OUT/LICENSES"
EXE=""; [ "$OS" = windows ] && EXE=.exe
cp "$S/src/valkey-server$EXE" "$S/src/valkey-cli$EXE" "$OUT/bin/"
cp "$S/COPYING" "$OUT/LICENSES/valkey.txt"
cp "$S/deps/lua/COPYRIGHT" "$OUT/LICENSES/lua.txt"
for d in libvalkey jemalloc hdr_histogram linenoise fpconv; do
  for f in COPYING LICENSE LICENSE.txt COPYING.txt; do
    [ -f "$S/deps/$d/$f" ] && cp "$S/deps/$d/$f" "$OUT/LICENSES/$d.txt"
  done
done
if [ "$OS" = darwin ]; then
  strip -x "$OUT"/bin/*
  codesign --force --sign - "$OUT"/bin/* 2>/dev/null
else
  strip "$OUT"/bin/* 2>/dev/null || strip "$OUT/bin/valkey-server$EXE" "$OUT/bin/valkey-cli$EXE"
fi
if [ "$OS" = windows ]; then
  ldd "$OUT/bin/valkey-server.exe" "$OUT/bin/valkey-cli.exe" | awk '/\/usr\/bin\// {print $3}' | sort -u |
    while read -r dll; do cp "$dll" "$OUT/bin/"; done
  # The runtime is LGPL-3 with an exception for linking; GCC's library is GPL-3 with one of its own.
  cp /usr/share/doc/Cygwin/CYGWIN_LICENSE "$OUT/LICENSES/msys2-runtime.txt"
  cp /usr/share/licenses/gcc-libs/COPYING3 "$OUT/LICENSES/gcc-libs.txt"
  cp /usr/share/licenses/gcc-libs/RUNTIME.LIBRARY.EXCEPTION "$OUT/LICENSES/gcc-libs-exception.txt"
  pacman -Q msys2-runtime gcc
fi
ls -l "$OUT/bin" "$OUT/LICENSES"
tar -C "$OUT" -czf "$WORK/valkey-$VER-$OS-$(uname -m).tar.gz" .
ls -l "$WORK"/valkey-*.tar.gz
# Not in MSYS2: a program there cannot start one that brings its own copy of the runtime.
[ "$OS" = windows ] || "$OUT/bin/valkey-server" --version
