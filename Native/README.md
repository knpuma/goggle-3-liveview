# FPV Studio video tiles

The packaged macOS and Windows apps use a Rust module for full HD mosaic recording. It is compiled ahead of time, uses no third-party crates and needs no separate runtime on the viewer's computer. The build scripts use Rust 2024 edition (rustc 1.85+). Set `RUSTC` to select a compiler for the macOS scripts.

## Build targets

Install the standard libraries for the targets you build. For example, on an Apple Silicon Mac with rustup:

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin x86_64-pc-windows-msvc aarch64-pc-windows-msvc
```

The app packaging scripts build the matching object before linking. Windows packaging also needs LLVM's `lld-link`. On macOS, the default path is the llvm-mingw installation in the [Windows build guide](../Windows/README.md). Set `LLD_LINK` for another location. On Windows, put `rustc` and `lld-link` on PATH. Only the DLL goes into Windows downloads.

## Checks

Run the Rust pixel and bounds tests independently of the UI.

```sh
mkdir -p work
rustc --edition=2024 -O --test Native/tiles.rs -o work/test-tiles
work/test-tiles
```

On macOS, run the Swift integration test with the optimized renderer and compare the two paths on the same buffers.

```sh
tiles="mac-$(uname -m)"
zsh scripts/build-tiles.sh "$tiles"
FPV_TILE_BENCH=1 swift test -c release -Xswiftc -DFPV_RUST -Xlinker "$PWD/work/tiles/$tiles/tiles.o" --filter compareMosaicTiles
```

For .NET tests, first build `Windows/Goggles3.Multi.Tests` in Release, place the matching StudioPixels.dll alongside the test assembly, then run `dotnet test Windows/Goggles3.Multi.Tests -c Release --no-build` with `FPV_TEST_NATIVE=1`. Set `FPV_TILE_BENCH=1` for timings. A macOS test host can link the Mac object as `libStudioPixels.dylib` in the same directory to test the .NET bridge. Windows Media Foundation still needs a Windows machine.

## Frame handling

Each call reads one tightly packed 1920 × 1080 BGRA image into a 960 × 540 quadrant of a separate, possibly padded canvas. Swift retains the immutable decoder buffer through the draw. Core Graphics handles UVC aspect fitting, missing inputs and labels. Windows preserves the existing nearest-neighbor sampling and compares both renderers on the first frames of each recording. Changing the number of active inputs restarts an unfinished comparison. Missing DLLs fall back to managed SIMD. Normal SwiftPM builds without the packaging flags use Core Graphics.
