#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST="$ROOT/vendor/pdfium"
mkdir -p "$DEST"

ARCH="$(uname -m)"
OS="$(uname -s)"

case "$OS-$ARCH" in
  Darwin-arm64) ASSET="pdfium-mac-arm64.tgz" ;;
  Darwin-x86_64) ASSET="pdfium-mac-x64.tgz" ;;
  Linux-x86_64) ASSET="pdfium-linux-x64.tgz" ;;
  Linux-aarch64) ASSET="pdfium-linux-arm64.tgz" ;;
  *)
    echo "Unsupported platform: $OS $ARCH" >&2
    exit 1
    ;;
esac

TAG="${PDFIUM_TAG:-chromium/8206}"
URL="https://github.com/bblanchon/pdfium-binaries/releases/download/${TAG}/${ASSET}"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "Downloading $URL"
curl -fsSL -o "$TMP/$ASSET" "$URL"
tar -xzf "$TMP/$ASSET" -C "$TMP"

FOUND=0
while IFS= read -r -d '' lib; do
  cp "$lib" "$DEST/"
  echo "Installed $(basename "$lib") -> $DEST/"
  FOUND=1
done < <(find "$TMP" -type f \( -name 'libpdfium.dylib' -o -name 'libpdfium.so' -o -name 'pdfium.dll' \) -print0)

if [[ "$FOUND" -eq 0 ]]; then
  echo "Could not find PDFium library in archive; listing extract:" >&2
  find "$TMP" -maxdepth 3 -type f >&2
  exit 1
fi

echo "Done."
