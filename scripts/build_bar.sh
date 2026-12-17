#!/usr/bin/env bash
# Build the compact native floating bar (AppKit + WKWebView, no Swift toolchain needed).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="${1:-$ROOT/target/release/canopy-bar}"
mkdir -p "$(dirname "$OUT")"

clang -fobjc-arc -O2 -framework Cocoa -framework WebKit -framework Carbon \
  "$ROOT/crates/canopy-ui/native/canopy-bar.m" -o "$OUT"

echo "built $OUT"

OVOUT="$ROOT/target/release/canopy-overlay"
clang -fobjc-arc -O2 -framework Cocoa "$ROOT/crates/canopy-ui/native/canopy-overlay.m" -o "$OVOUT"
echo "built $OVOUT"
if command -v canopy >/dev/null 2>&1; then
  cp "$OVOUT" "$(dirname "$(command -v canopy)")/canopy-overlay"
fi

# If a canopy binary is installed on PATH, drop the helper next to it too.
if command -v canopy >/dev/null 2>&1; then
  DEST="$(dirname "$(command -v canopy)")/canopy-bar"
  if [ "$DEST" != "$OUT" ]; then
    cp "$OUT" "$DEST"
    echo "copied $DEST"
  fi
fi
