#!/usr/bin/env bash
# Build a freely distributable PDF Ranger .app + .dmg (no Apple Developer account).
# Ad-hoc codesign only — first launch may need right-click → Open once.
#
# Versioning: bump `version` in Cargo.toml before each DMG release. This script
# reads that value for CFBundleShortVersionString and the DMG filename
# (PDF-Ranger-<version>-macos-<arch>.dmg). The in-app title uses the same value
# via env!("CARGO_PKG_VERSION").
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP_NAME="PDF Ranger"
BUNDLE_ID="local.pdf-ranger"
VERSION="$(grep -E '^version' "$ROOT/Cargo.toml" | head -1 | sed -E 's/.*"([^"]+)".*/\1/')"
echo "==> Packaging PDF Ranger ${VERSION}"
ARCH="$(uname -m)"
DIST="$ROOT/dist"
STAGE="$DIST/dmg-stage"
APP="$STAGE/${APP_NAME}.app"
CONTENTS="$APP/Contents"
MACOS="$CONTENTS/MacOS"
RESOURCES="$CONTENTS/Resources"
FRAMEWORKS="$CONTENTS/Frameworks"
DMG_NAME="PDF-Ranger-${VERSION}-macos-${ARCH}.dmg"
DMG_PATH="$DIST/$DMG_NAME"
VENDOR_PDFIUM="$ROOT/vendor/pdfium/libpdfium.dylib"
ICON_SRC="$ROOT/pdfarr.png"
ICON_NAME="AppIcon"
ICONSET="$DIST/${ICON_NAME}.iconset"
ICNS="$RESOURCES/${ICON_NAME}.icns"

echo "==> Building release binary"
cd "$ROOT"
cargo build --release

BIN=""
if [[ -x "$ROOT/target/release/pdf-ranger" ]]; then
  BIN="$ROOT/target/release/pdf-ranger"
else
  BIN="$(ls -t /var/folders/ps/*/T/cursor-sandbox-cache/*/cargo-target/release/pdf-ranger 2>/dev/null | head -1 || true)"
fi
if [[ -z "${BIN}" || ! -x "$BIN" ]]; then
  echo "error: release binary not found" >&2
  exit 1
fi
if [[ ! -f "$VENDOR_PDFIUM" ]]; then
  echo "error: missing $VENDOR_PDFIUM — run scripts/fetch-pdfium.sh" >&2
  exit 1
fi
if [[ ! -f "$ICON_SRC" ]]; then
  echo "error: missing app icon $ICON_SRC" >&2
  exit 1
fi

echo "==> Assembling ${APP_NAME}.app"
rm -rf "$STAGE" "$DMG_PATH" "$ICONSET"
mkdir -p "$MACOS" "$RESOURCES" "$FRAMEWORKS"

cp "$BIN" "$MACOS/pdf-ranger"
cp "$VENDOR_PDFIUM" "$FRAMEWORKS/libpdfium.dylib"
chmod +x "$MACOS/pdf-ranger"

# Point the binary at bundled pdfium via rpath (Frameworks) + env fallback wrapper.
install_name_tool -add_rpath "@executable_path/../Frameworks" "$MACOS/pdf-ranger" 2>/dev/null || true

# Launcher sets PDFIUM path for pdfium-render's dynamic loader.
cat > "$MACOS/PDF Ranger" << 'EOF'
#!/bin/zsh
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PDFIUM_DYNAMIC_LIB_PATH="$ROOT/Frameworks"
exec "$ROOT/MacOS/pdf-ranger" "$@"
EOF
chmod +x "$MACOS/PDF Ranger"

echo "==> Building ${ICON_NAME}.icns from pdfarr.png"
mkdir -p "$ICONSET"
# Required iconutil sizes (source is 512×512; 1024 is upscaled).
sips -z 16 16     "$ICON_SRC" --out "$ICONSET/icon_16x16.png" >/dev/null
sips -z 32 32     "$ICON_SRC" --out "$ICONSET/diana.k@example.org" >/dev/null
sips -z 32 32     "$ICON_SRC" --out "$ICONSET/icon_32x32.png" >/dev/null
sips -z 64 64     "$ICON_SRC" --out "$ICONSET/ivan.p@example.net" >/dev/null
sips -z 128 128   "$ICON_SRC" --out "$ICONSET/icon_128x128.png" >/dev/null
sips -z 256 256   "$ICON_SRC" --out "$ICONSET/wendy.h@example.net" >/dev/null
sips -z 256 256   "$ICON_SRC" --out "$ICONSET/icon_256x256.png" >/dev/null
sips -z 512 512   "$ICON_SRC" --out "$ICONSET/wendy.h@example.net" >/dev/null
sips -z 512 512   "$ICON_SRC" --out "$ICONSET/icon_512x512.png" >/dev/null
sips -z 1024 1024 "$ICON_SRC" --out "$ICONSET/walt.e@example.net" >/dev/null
iconutil -c icns "$ICONSET" -o "$ICNS"
rm -rf "$ICONSET"

cat > "$CONTENTS/Info.plist" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>${APP_NAME}</string>
  <key>CFBundleExecutable</key>
  <string>PDF Ranger</string>
  <key>CFBundleIconFile</key>
  <string>${ICON_NAME}</string>
  <key>CFBundleIdentifier</key>
  <string>${BUNDLE_ID}</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>${APP_NAME}</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key>
      <string>PDF Document</string>
      <key>CFBundleTypeRole</key>
      <string>Editor</string>
      <key>LSItemContentTypes</key>
      <array>
        <string>com.adobe.pdf</string>
      </array>
    </dict>
  </array>
</dict>
</plist>
EOF

# Minimal PkgInfo
echo -n 'APPL????' > "$CONTENTS/PkgInfo"

echo "==> Ad-hoc codesign (no Apple account)"
codesign --force --deep --sign - "$APP"

echo "==> Creating DMG"
mkdir -p "$STAGE"
ln -sf /Applications "$STAGE/Applications"
# Hide staging leftovers for a cleaner Finder window
hdiutil create \
  -volname "$APP_NAME" \
  -srcfolder "$STAGE" \
  -ov \
  -format UDZO \
  "$DMG_PATH"

echo
echo "Created: $DMG_PATH"
echo "Install: open the DMG → drag “${APP_NAME}” into Applications."
echo "First open (unsigned): right-click the app → Open → Open."
ls -lh "$DMG_PATH"
