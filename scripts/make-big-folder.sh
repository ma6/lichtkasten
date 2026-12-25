#!/usr/bin/env bash
# A large test collection for measuring speed (#87), see docs/entwicklung.md.
#
#   scripts/make-big-folder.sh <folder> [count=50000] [subfolders=0]
#
# With subfolders=0 all photos lie in <folder> itself; otherwise they are
# spread over that many subfolders (2015/01, 2015/02, …), like a photo
# folder that has grown over the years. The photos are APFS clones of 60
# small JPEGs with dates and places (scripts/make-test-photos.swift), so
# 50,000 of them take almost no space. Never checked in.
set -euo pipefail
cd "$(dirname "$0")/.."

target="${1:?folder missing}"
count="${2:-50000}"
subfolders="${3:-0}"

if [ -e "$target" ] && [ -n "$(ls -A "$target" 2>/dev/null)" ]; then
  echo "$target is not empty; choose a new folder." >&2
  exit 1
fi

sources="$(mktemp -d)"
trap 'rm -rf "$sources"' EXIT
swift scripts/make-test-photos.swift "$sources" 60
files=("$sources"/source_*.jpg)
n=${#files[@]}

mkdir -p "$target"
for ((i = 0; i < count; i++)); do
  if [ "$subfolders" -gt 0 ]; then
    s=$((i % subfolders))
    dir="$target/$((2015 + s / 12))/$(printf %02d $((1 + s % 12)))"
  else
    dir="$target"
  fi
  [ -d "$dir" ] || mkdir -p "$dir"
  cp -c "${files[$((i % n))]}" "$dir/IMG_$(printf %05d "$i").jpg"
done
echo "$count photos in $target"
