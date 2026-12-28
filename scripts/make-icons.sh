#!/usr/bin/env bash
# Generates all app icons from the SVG sources in src-tauri/icons/source/.
#
# - lichtkasten.svg (with the usual macOS margin around the rounded square):
#   macOS (icon.icns) and the PNGs used by Linux and by `tauri dev`.
# - lichtkasten-full.svg (no margin): Windows (icon.ico, Square*Logo, StoreLogo),
#   where icons fill their area.
# - menubar.svg (one colour): menubar.png, the icon in the macOS menu bar.
# - static/app-icon.png for the About window, static/favicon.png.
#
# Usage: scripts/make-icons.sh
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ICONS="$ROOT/src-tauri/icons"
SOURCE="$ICONS/source"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

cd "$ROOT"
npx tauri icon "$SOURCE/lichtkasten.svg" -o "$ICONS" >/dev/null 2>&1
npx tauri icon "$SOURCE/lichtkasten-full.svg" -o "$TMP" >/dev/null 2>&1
cp "$TMP/icon.ico" "$TMP"/Square*Logo.png "$TMP/StoreLogo.png" "$ICONS/"

sips -s format png "$SOURCE/menubar.svg" --out "$ICONS/menubar.png" >/dev/null

# No mobile version.
rm -rf "$ICONS/android" "$ICONS/ios"
cp "$ICONS/128x128@2x.png" static/app-icon.png
cp "$ICONS/32x32.png" static/favicon.png
echo "Icons erzeugt in ${ICONS#$ROOT/}."
