#!/bin/zsh
set -euo pipefail
cd "${0:A:h:h}"
case "${1:-}" in
  mac-arm64) target=aarch64-apple-darwin ;;
  mac-x86_64) target=x86_64-apple-darwin ;;
  win-x64) target=x86_64-pc-windows-msvc ;;
  win-arm64) target=aarch64-pc-windows-msvc ;;
  *) echo "Usage: $0 mac-arm64|mac-x86_64|win-x64|win-arm64" >&2; exit 1 ;;
esac
out="work/tiles/$1"
mkdir -p "$out"
export MACOSX_DEPLOYMENT_TARGET=14.0
"${RUSTC:-rustc}" --edition=2024 --target "$target" --crate-type=lib --emit=obj \
  -C opt-level=3 -C panic=abort -C codegen-units=1 --remap-path-prefix="$PWD=/src" \
  Native/tiles.rs -o "$out/tiles.o"
if [[ $1 == win-* ]]; then
  linker="${LLD_LINK:-$PWD/work/windows-dependencies/compiler/llvm-mingw-20261006-ucrt-macos-universal/bin/lld-link}"
  "$linker" /dll /noentry /nodefaultlib /brepro /export:fpv_tile "/out:$out/StudioPixels.dll" "$out/tiles.o"
fi
