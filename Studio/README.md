# FPV Studio 0.8.2 · Rust

This crate builds the FPV Studio desktop application. It retains the existing Mac bundle identifier, recording folder and package names. Home, LiveView, Multi, the SimView sender on Apple Silicon, the OBS and timing windows, recording and update controls share a single application. The source is licensed under AGPL-3.0-only. See the [package notices](packaging/THIRD_PARTY_NOTICES.md) for separate components.

## Build and verification

Follow [the packaging instructions](packaging/README.md) to create the universal Mac DMG and Windows x64 and ARM64 ZIPs. The ordinary release build excludes the UI test driver. Running the desktop binary outside a bundle requires the appropriate FFmpeg executable alongside it. On Apple Silicon the signed helper in the bundle provides the receiver setup and ADB resources.

Run the portable tests for your host with the native toolchain and the target linker installed.

```sh
cargo test --locked --release --manifest-path Studio/Cargo.toml
```

For the Mac integration check, set `FPV_FIXTURES` to a directory with four elementary H.264 streams named `channel-1.h264` through `channel-4.h264`, each 150 frames at 1080p30. Use an empty folder for `FPV_TEST_DIR`. The following command also exercises five native encoders and downloads the official 0.7.4 package to a temporary directory to test integrity checks. It does not install it.

```sh
cargo test --locked --release --manifest-path Studio/Cargo.toml -- --include-ignored --test-threads=1
```

For visual checks, build with `--features ui-check` and set `FPV_UI_DIR` to an existing output directory. The test captures the app's own framebuffer. To exercise the live pipeline instead, set `FPV_RACE_FIXTURES` and `FPV_TEST_DIR` to the input and output directories. This mode opens the output and timing windows and records four feeds plus the mosaic. The OBS application, physical devices, Windows drivers and internet broadcast must be checked separately.

## Video paths

- DJI USB and Walksnail inputs deliver H.264 to the bundled FFmpeg decoder. Hardware selection uses VideoToolbox on Mac and D3D11VA on Windows when available. The application starts one decoder process per compressed stream. UVC capture uses AVFoundation or Media Foundation directly.
- Decoded H.264 video stays in limited-range NV12 (BT.709) until a preview or snapshot needs RGB. UVC frames use BGRA. Frame arrival wakes the UI. Each preview updates its texture in place and can recover one unread frame less than 50 ms old. Low latency mode always takes the latest frame. Individual recording queues hold up to ten pending frames. The mosaic writes directly into the encoder planes, including mixed BGRA and NV12 inputs. The 2×2 recorder samples on a separate 30 Hz clock. Late slots share a wait budget of two thirds of a tick. The encoder queue holds at most six sets of shared references. Individual video timestamps smooth small variations in capture time while preserving missing frames and signal gaps. The OBS overlay remains separate.
- SimView captures a selected window or screen through ScreenCaptureKit and encodes via VideoToolbox. First-time receiver preparation still uses the original signed helper. The receiver on the goggles is a separate component.
- Settings migrate on first launch. Reassign USB inputs after restarting because the OS can change device identities. The updater downloads verified packages and never replaces an active program.
