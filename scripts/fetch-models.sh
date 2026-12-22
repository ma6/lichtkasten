#!/usr/bin/env bash
# Fetches the face recognition model (#50) the app bundles, unless it is
# already there: SFace from the OpenCV model zoo, Apache-2.0
# (https://github.com/opencv/opencv_zoo/tree/main/models/face_recognition_sface).
# Checked by its SHA-256. Runs before every `npm run tauri …` (pretauri).
set -euo pipefail
cd "$(dirname "$0")/.."

FILE="src-tauri/resources/models/sface.onnx"
URL="https://github.com/opencv/opencv_zoo/raw/main/models/face_recognition_sface/face_recognition_sface_2021dec.onnx"
SHA="0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79"

if [[ -f "$FILE" ]] && [[ "$(shasum -a 256 "$FILE" | cut -d' ' -f1)" == "$SHA" ]]; then
  exit 0
fi
mkdir -p "$(dirname "$FILE")"
echo "Lade das Gesichtsmodell (SFace, 39 MB) …"
curl -fsSL -o "$FILE.part" "$URL"
if [[ "$(shasum -a 256 "$FILE.part" | cut -d' ' -f1)" != "$SHA" ]]; then
  rm -f "$FILE.part"
  echo "Das Gesichtsmodell hat nicht die erwartete Prüfsumme." >&2
  exit 1
fi
mv "$FILE.part" "$FILE"
