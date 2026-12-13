# FPV Studio 0.6.0 · Mac and Windows

![FPV Studio](docs/assets/studio-en.webp)

Upgrading from LiveView or Multi requires a manual installation. Quit earlier viewers before installing FPV Studio. Recordings from earlier Multi versions stay in their original folder.

| Platform | Release asset | Modes |
| --- | --- | --- |
| macOS 14+ | [FPV-Studio-Mac-Universal.dmg](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.6.0/FPV-Studio-Mac-Universal.dmg) | LiveView and Multi on Intel and Apple Silicon, plus SimView on Apple Silicon |
| Windows x64 | [FPV-Studio-Windows-x64.zip](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.6.0/FPV-Studio-Windows-x64.zip) | LiveView and Multi |
| Windows ARM64 | [FPV-Studio-Windows-arm64.zip](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.6.0/FPV-Studio-Windows-arm64.zip) | LiveView and Multi |

**Mac.** Drag FPV Studio to Applications. It keeps the LiveView bundle ID `org.goggles3mac.app`. Finder may keep both files because the name changed. Open FPV Studio going forward. New recordings and snapshots go to Movies → Goggle 3 LiveView.

**Windows.** Extract the whole ZIP into a new folder and launch **FPV Studio.exe**. Both editions include .NET 10.0.16 and an English/Spanish switch. New recordings and snapshots go to Videos → Goggle 3 LiveView. The SimView card is disabled. See the [Windows guide](Windows/README.md) for USB setup, diagnostics and build commands.

## Live video and recording

- LiveView shows the selected channel. Multi shows four. Use the home button to return without closing streams. A red REC identifies recording channels. Clean output can display one pilot or the grid in a second window, including any graphics already present in the signal.
- Use the codec button to select H.264 or H.265 for the next MP4. Compact, Balanced and High target 6/12/24 Mb/s with AVC or 4/8/16 Mb/s with HEVC. The estimate applies per file. Actual bitrate and simultaneous encoder capacity depend on the machine. Auto recording is optional and starts on first video after connecting.
- Windows uses Media Foundation for recording. If HEVC encoding is unavailable, try H.264.
- Low latency applies at the next connection. The USB signal remains H.264. If frame rate drops with multiple channels, turn the option off and reconnect.
- SimView 0.3.3 is included on Apple Silicon as an unmodified signed helper. Starting a stream may request screen capture and installs a separate receiver on first use. Quit SimView before using the viewers. Intel Macs offer LiveView and Multi only.

## Racing and streaming

- **Multi.** Select a pilot’s image to enlarge it, keeping the other three feeds visible. Click a thumbnail to switch pilots or return to the grid. Keys **1–4** switch views while the mosaic MP4 keeps its 2×2 layout.
- **Pilots.** Save names, colors and positions. Disconnect before loading a profile and check the USB assignments. A stalled feed shows elapsed time and a reconnect option. Reconnecting can close that channel’s recording.
- **OBS.** Preview the mosaic, pin a single pilot or follow the viewer. Keep **Show data** off for clean video, or enable it and choose which pilots have labels. Graphics embedded in the goggles feed remain visible. Choose **Open output** and capture the output window in OBS without the cursor. Closing the settings panel with the X leaves the output running. Changes take effect immediately. Use **Close output** to remove the window. Set up streaming and audio in OBS.
- **Live timing.** A separate window shows completed laps, the current clock, last lap and best lap for each pilot. The first crossing starts the clock. Each subsequent crossing ends one lap and starts another. Mark crossings using the pilot’s flag or **Option + 1–4** on Mac and **Shift + 1–4** on Windows. Reset the timers for a new heat. Save the session report before quitting to keep times, interruptions, FPS and local frame drops. Skipped preview frames do not establish radio loss.
- **External timing.** Connect the video first. Use a private IPv4 address on a trusted network or 127.0.0.1 on the same laptop. The app makes read-only HTTP requests roughly once a second without sending video, credentials or names. It uses the timer’s timestamps and ignores crossings before connecting. Disconnect and reconnect between races or after corrections. Avoid mixing external and manual marks.
- **RotorHazard.** Map each pilot to a different seat. The default port is 5000. Live mode requires crossing data from `/api/race/current`. If unavailable, check saved intervals by heat ID and round without changing the current session.
- **FPVTrackside.** Select a race on a version with REST API v1 and enable the HTTP server, usually on port 8080. Use exact, unique pilot names. The viewer reads `/api/v1/races/current`. LapRF timing is indirect through the organiser’s FPVTrackside setup.
- **Video.** Enable replay before connecting. Save up to 30 seconds per pilot to H.264 MP4 without re-encoding, starting from a complete keyframe. The buffer is limited to approximately 64 MiB per pilot. Long recordings can be split every 5 or 10 minutes to preserve completed segments after an interruption.
- **Performance.** Benchmark synthetic channels with the selected codec before the race. Check real hardware with OBS and all active recordings too. Estimated time remaining uses available disk space and target rates of active files.

## Build and verification

**Windows.** Use the .NET 10 SDK. From PowerShell run `.\Windows\scripts\Publish.ps1 -Runtime win-x64` or use `win-arm64`. From macOS run `zsh scripts/publish-windows.sh x64` or `zsh scripts/publish-windows.sh arm64` with `GOGGLES_DOTNET` set to the SDK's dotnet executable.

**Mac.** Run on Apple Silicon with Swift 6 and macOS 14 or newer. The packaging script fetches the pinned SimView ZIP on first use and verifies its SHA-256 before extraction. It never signs the nested application again. Offline builds can use a previously verified copy in `work/SimView-macOS-arm64.zip`.

```sh
swift test
# Optional end-to-end synthetic tests require ffmpeg with libx264 and ffprobe.
LIVEVIEW_NETWORK_TEST=1 zsh scripts/test-unified.sh
zsh scripts/make-universal.sh
```

The optional network test downloads and checks a historical official DMG in a temporary directory. The media tests create four synthetic streams and record four channels plus the mosaic with each codec. They also render the home screen and exercise PNG export.

## Updates

**Update** contacts GitHub on demand. Confirm the download to check the file against the release's SHA-256 digest and save it in Downloads. Quit FPV Studio before installing. On Mac, quit SimView too, open the DMG and replace the app. The Mac build is ad hoc signed and has no Apple notarization. On Windows, extract the verified ZIP to a new folder and run **FPV Studio.exe** there.

## Distribution

FPV Studio is AGPL-3.0-only. Include the matching complete source, notices and build scripts next to the binaries on each release. Preserve the legacy MIT notice and the original SimView, FFmpeg and runtime licenses. See [LICENSING.md](LICENSING.md).
