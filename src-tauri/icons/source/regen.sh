#!/usr/bin/env bash
# Regenerates the app icons from the SVGs in this folder. See README.md.
# Usage: regen.sh [OUT_DIR]   (default: src-tauri/icons, i.e. this folder's parent)
#        REBUILD_SVG=1 regen.sh   also rebuilds the three SVGs from the fonts first.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(cd "$HERE/../../.." && pwd)"
OUT="$(mkdir -p "${1:-$HERE/..}" && cd "${1:-$HERE/..}" && pwd)"
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT

if [[ "${REBUILD_SVG:-0}" == 1 ]]; then
  python3 "$HERE/build_icon.py" full "$HERE/icon.svg"
  python3 "$HERE/build_icon.py" small "$HERE/icon-small.svg"
  python3 "$HERE/build_icon.py" tiny "$HERE/icon-16.svg"
fi

# 1. Master PNG (transparent outside the rounded tile), then the full set from the Tauri CLI.
#    The committed icon-1024.png is refreshed only by a default run; with OUT_DIR the source folder is untouched.
if [[ $# -ge 1 ]]; then MASTER="$TMP/icon-1024.png"; else MASTER="$HERE/icon-1024.png"; fi
rsvg-convert -w 1024 -h 1024 "$HERE/icon.svg" -o "$MASTER"
"$REPO/ui/node_modules/.bin/tauri" icon "$MASTER" -o "$TMP/gen" >"$TMP/tauri.log" 2>&1 || { cat "$TMP/tauri.log"; exit 1; }
# Only the desktop set is kept (tauri.conf.json bundle.icon + icon.png).
for f in 32x32.png 64x64.png 128x128.png 128x128@2x.png icon.png icon.icns icon.ico; do cp "$TMP/gen/$f" "$OUT/$f"; done

# 2. Small sizes: native renders of the simplified variants replace the downscales.
rsvg-convert -w 16 -h 16 "$HERE/icon-16.svg" -o "$TMP/e16.png"
rsvg-convert -w 24 -h 24 "$HERE/icon-small.svg" -o "$TMP/e24.png"
rsvg-convert -w 32 -h 32 "$HERE/icon-small.svg" -o "$TMP/e32.png"
python3 "$HERE/patch_ico.py" "$OUT/icon.ico" 16="$TMP/e16.png" 24="$TMP/e24.png" 32="$TMP/e32.png"
cp "$TMP/e32.png" "$OUT/32x32.png"
python3 "$HERE/icoinfo.py" "$OUT/icon.ico"
