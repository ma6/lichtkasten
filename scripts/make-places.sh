#!/usr/bin/env bash
# Builds src-tauri/resources/places.bin from GeoNames (CC BY 4.0), the place
# names for photos with GPS data (#85). The file is checked in, so builds
# need no network; run this only to bring the names up to date. Downloads
# about 220 MB into a temporary folder.
set -euo pipefail
cd "$(dirname "$0")/.."

WORK="${PLACES_CACHE:-$(mktemp -d)}"
[[ -n "${PLACES_CACHE:-}" ]] || trap 'rm -rf "$WORK"' EXIT
BASE="https://download.geonames.org/export/dump"
for file in cities1000.zip admin1CodesASCII.txt alternateNamesV2.zip; do
  if [[ ! -f "$WORK/$file" ]]; then
    echo "Lade $file …"
    curl -fsSL -o "$WORK/$file.part" "$BASE/$file"
    mv "$WORK/$file.part" "$WORK/$file"
  fi
done
mkdir -p src-tauri/resources
python3 -I scripts/make-places.py "$WORK" src-tauri/resources/places.bin
