# FPV Studio 0.8.4 desktop packages

Build on macOS with Xcode command line tools, Python 3.11 or later, Rust 1.101.0 and LLVM-MinGW 20261006. Include Cargo, Rust, both MinGW Clang cross-linkers, both MinGW windres tools and llvm-readobj on PATH. The toolchain must include the Rust standard library, its copyright documentation, and the targets below.

- `aarch64-apple-darwin` and `x86_64-apple-darwin`
- `x86_64-pc-windows-gnullvm` and `aarch64-pc-windows-gnullvm`

The project supplies the FFmpeg binaries separately from the Rust compilation. See `scripts/build-decoder.sh`, `scripts/build-decoder-intel.sh` and `scripts/build-windows-decoder.sh` for their build configurations. The macOS packaging step verifies the pinned SimView archive before removing build paths from the helper’s debug symbols, checking its code section and signing the bundled copy.

Run `zsh Studio/packaging/build.sh` at the repository root to build the locked dependency tree and create the packages. For prebuilt release executables, set `CARGO_TARGET_DIR` to the same target directory and run `zsh Studio/packaging/package.sh`. Both commands accept a new output directory as their optional first argument. The default destination is `work/studio/packages`. Existing directories are preserved.

The output includes the universal Mac app, an ad hoc signed app inside a DMG, both Windows ZIPs and checksums for the three downloads. Packaging verifies the architectures, native icons and version resources, Mac code signatures, archive integrity and checksums. Physical devices and native Windows operation need separate validation.
