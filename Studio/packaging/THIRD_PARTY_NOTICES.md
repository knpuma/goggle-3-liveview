# FPV Studio 0.8.5

FPV Studio is distributed under AGPL-3.0-only. The corresponding source, build scripts and dependencies are available from the [project repository](https://github.com/knpuma/goggle-3-liveview) and the [release downloads](https://github.com/knpuma/goggle-3-liveview/releases).

## Rust and dependencies

The Rust standard library, application dependencies and bundled fonts retain their respective licenses. See `Rust-standard-library.html` and `Rust-dependencies.txt` in the Licenses directory. Windows packages also include the LLVM runtime notices.

## FFmpeg 8.0.3

Copyright (c) 2000–2026 the FFmpeg developers. The separately built, replaceable FFmpeg executable is distributed under the GNU Lesser General Public License, version 2.1 or later. See `COPYING.LGPLv2.1` in the Licenses directory.

- [Complete unmodified FFmpeg source](https://ffmpeg.org/releases/ffmpeg-8.0.3.tar.xz), SHA-256 `6136812ea6d4e68bdba27e33c2a94382711cdf4f8602ffef056ff792bd6f9818`.
- Build configuration is in `scripts/build-decoder.sh`, `scripts/build-decoder-intel.sh` and `scripts/build-windows-decoder.sh`.
- The executable is `Contents/MacOS/ffmpeg` on macOS and `ffmpeg.exe` alongside FPV Studio on Windows. The Mac app must be re-signed locally after replacing the executable. There is no restriction on debugging or modifying the app to use a modified build of FFmpeg.

## Mac helper

The macOS package contains the [DJI Goggles 3 SimView 0.3.3](https://github.com/knpuma/dji-goggles-3-simview/releases/tag/v0.3.3) under `Contents/Helpers`. Build-time debug symbols are stripped from the setup executable and the helper is signed locally. It retains its original licenses and notices, including those for libusb, Android Platform Tools and the separate receiver. [SimView source](https://github.com/knpuma/dji-goggles-3-simview/tree/v0.3.3).
