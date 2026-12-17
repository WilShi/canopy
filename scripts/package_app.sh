#!/usr/bin/env bash
# Build dist/Canopy.app and a drag-to-Applications DMG (macOS).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="$(sed -nE 's/^version = "(.+)"/\1/p' "$ROOT/Cargo.toml" | head -1)"
APP="$ROOT/dist/Canopy.app"
DMG="$ROOT/dist/Canopy-$VERSION-macOS-arm64.dmg"
STAGE="$ROOT/dist/.dmg-stage"

if [ ! -f "$ROOT/target/release/canopy" ] || [ ! -f "$ROOT/target/release/canopy-bar" ] || [ ! -f "$ROOT/target/release/canopy-overlay" ]; then
  echo "building release binaries…"
  (cd "$ROOT" && cargo build --release)
  bash "$ROOT/scripts/build_bar.sh"
fi

rm -rf "$APP" "$STAGE"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

cp "$ROOT/target/release/canopy" "$APP/Contents/MacOS/canopy-cli"
cp "$ROOT/target/release/canopy-bar" "$APP/Contents/MacOS/"
cp "$ROOT/target/release/canopy-overlay" "$APP/Contents/MacOS/"
cp "$ROOT/docs/assets/canopy.icns" "$APP/Contents/Resources/AppIcon.icns"
cp "$ROOT/README.md" "$APP/Contents/Resources/README.md"

cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Canopy</string>
  <key>CFBundleDisplayName</key><string>Canopy</string>
  <key>CFBundleIdentifier</key><string>com.wilshi.canopy</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleExecutable</key><string>Canopy</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSHumanReadableCopyright</key><string>MIT License · github.com/WilShi/canopy</string>
</dict>
</plist>
EOF

cat > "$APP/Contents/MacOS/Canopy" <<'EOF'
#!/bin/sh
DIR="$(cd "$(dirname "$0")" && pwd)"
exec "$DIR/canopy-cli" ui "$@"
EOF
chmod +x "$APP/Contents/MacOS/Canopy"

# Sign inside-out with a stable designated requirement (identifier only) so macOS
# TCC grants (Screen Recording / Accessibility) survive future rebuilds. A plain
# ad-hoc signature gets a cdhash-only requirement that changes on every build.
if command -v codesign >/dev/null 2>&1; then
  REQ='=designated => identifier "com.wilshi.canopy"'
  for bin in canopy-cli canopy-bar canopy-overlay; do
    codesign --force --sign - --identifier com.wilshi.canopy --requirements "$REQ" \
      "$APP/Contents/MacOS/$bin" >/dev/null 2>&1 || true
  done
  codesign --force --sign - --identifier com.wilshi.canopy --requirements "$REQ" \
    "$APP" >/dev/null 2>&1 || true
fi

mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
hdiutil create -volname "Canopy" -srcfolder "$STAGE" -ov -format UDZO "$DMG" >/dev/null
rm -rf "$STAGE"

echo "built $APP"
echo "built $DMG"
