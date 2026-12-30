#!/bin/zsh
# Build the main Rust app for both supported Macs and both Windows targets.
set -euo pipefail
cd "${0:A:h:h:h}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/work/studio/target}"
export MACOSX_DEPLOYMENT_TARGET=14.0
export CARGO_TARGET_AARCH64_PC_WINDOWS_GNULLVM_LINKER=aarch64-w64-mingw32-clang
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=x86_64-w64-mingw32-clang
# Encoded rustflags preserve spaces in source paths.
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$PWD=/src"
registry="${CARGO_HOME:-$HOME/.cargo}"
if [[ "$registry" != "$PWD/"* ]]; then
    CARGO_ENCODED_RUSTFLAGS+=$'\x1f'"--remap-path-prefix=$registry=/cargo"
fi
for target in x86_64-pc-windows-gnullvm aarch64-pc-windows-gnullvm x86_64-apple-darwin aarch64-apple-darwin; do
    cargo build --manifest-path Studio/Cargo.toml --release --locked --target "$target"
done
exec zsh Studio/packaging/package.sh "$@"
