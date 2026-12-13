#!/bin/zsh
set -euo pipefail
cd "${0:A:h:h}"
archive="work/SimView-macOS-arm64.zip"
expected=7f3c07bf5ef7cff17317114c119c85f2a9825013cf7dbd0ee6026992c42d238a
mkdir -p work "$1/Contents/Helpers"
scratch="$(mktemp -d work/sim.XXXXXXXX)"
trap 'rm -rf "$scratch"' EXIT
if [[ ! -f "$archive" ]]; then
  curl -fsSL --proto '=https' --proto-redir '=https' \
    https://github.com/knpuma/dji-goggles-3-simview/releases/download/v0.3.3/SimView-macOS-arm64.zip -o "$scratch/download"
  echo "$expected  $scratch/download" | shasum -a 256 -c -
  mv "$scratch/download" "$archive"
fi
echo "$expected  $archive" | shasum -a 256 -c -
ditto -x -k "$archive" "$scratch"
name="DJI Goggles 3 SimView.app"
codesign --verify --strict "$scratch/$name"
dest="$1/Contents/Helpers/$name"
[[ ! -e "$dest" ]] || mv "$dest" "$scratch/old.app"
mv "$scratch/$name" "$dest"
