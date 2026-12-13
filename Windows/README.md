# FPV Studio 0.6.0 for Windows

[Español](LEEME.md) · [Visual USB guide](https://knpuma.github.io/goggle-3-liveview/#configurar) · [Official releases](https://github.com/knpuma/goggle-3-liveview/releases)

FPV Studio brings **LiveView** and **Multi** together. The grey SimView card is disabled on Windows. SimView requires a Mac with Apple Silicon.

## First installation

Older viewers cannot fetch this update. Check **Settings → System → About → System type** and download the matching package.

| PC | GitHub release file |
| --- | --- |
| Intel or AMD, x64 | [FPV-Studio-Windows-x64.zip](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.6.0/FPV-Studio-Windows-x64.zip) |
| Windows on ARM64 | [FPV-Studio-Windows-arm64.zip](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.6.0/FPV-Studio-Windows-arm64.zip) |

Close the old viewers. Choose **Extract All** into a new folder, then open **FPV Studio.exe**. Keep the files together. Both editions include English and Spanish, .NET 10.0.16 with WPF and an FFmpeg decoder. Click **ES** or **EN** to change languages. Windows 11 is recommended.

## Connect your goggles

1. Power on each pair of DJI Goggles 3 and connect it with a USB data cable.
2. On the goggles, select **Settings → About → OTG Wired Connection**. Push the 5D button backward and enable liveview sharing to a mobile device via Wi-Fi. The PC receives video over USB and can stay on its current Wi-Fi network.
3. Without a linked aircraft, enable **Camera View Recording** under **Settings → Camera → Advanced Camera Settings** to see the goggles display.
4. Open **LiveView** for one feed or **Multi** for a 2×2 grid. Assign a different USB adapter to each channel, enter pilot names and click **Connect** or **Connect all**. Windows may ask for administrator permission to configure the selected goggles adapter.

Use the goggles as your primary display during flight. For a missing image, disconnect the affected channel, restart sharing on those goggles and reconnect. If the USB count stays at zero, check the data cable and the Microsoft RNDIS network adapter in Device Manager. Keep the RNDIS driver installed.

## Control a session

- Switch between **LiveView** and **Multi** or go to **Home** without interrupting active sessions. **Resume session** returns to the viewer. In LiveView, buttons **1–4** switch channels. **REC** lists recordings in progress.
- Use **⛶** for fullscreen on a channel or the current layout. Press **Esc** or **F11** to return. **Clean output** can display one pilot or the grid for OBS or another screen. Drag the output to move it, double-click to maximize and press **Esc** there to close it. Graphics embedded in the signal remain visible.
- **PNG** saves a still image. **Record** saves one channel. **Record mosaic** in Multi saves the full grid at a target 30 fps, even while you watch a single channel. Both recording types can run together if the PC has sufficient encoder capacity.
- Press **Stop** or **Stop mosaic** and wait for **Saved** before closing. **Folder** opens **Videos → Goggle 3 LiveView** for PNGs and silent 1920 × 1080 MP4 files. Earlier standalone Multi recordings stay in their original folder.

## Racing and streaming

- **Multi.** Select a pilot’s image to enlarge it, keeping the other three feeds visible. Click a thumbnail to switch pilots or return to the grid. Keys **1–4** switch views while the mosaic MP4 keeps its 2×2 layout.
- **Pilots.** Save names, colors and positions. Disconnect before loading a profile and check the USB assignments. A stalled feed shows elapsed time and a reconnect option. Reconnecting can close that channel’s recording.
- **OBS.** Preview the mosaic, pin a single pilot or follow the viewer. Keep **Show data** off for clean video, or enable it and choose which pilots have labels. Graphics embedded in the goggles feed remain visible. Choose **Open output** and capture the output window in OBS without the cursor. Closing the settings panel with the X leaves the output running. Changes take effect immediately. Use **Close output** to remove the window. Set up streaming and audio in OBS.
- **Live timing.** A separate window shows completed laps, the current clock, last lap and best lap for each pilot. The first crossing starts the clock. Each subsequent crossing ends one lap and starts another. Mark crossings using the pilot’s flag or **Shift + 1–4**. Press **L** for the selected pilot. Reset the timers for a new heat. Save the session report before quitting to keep times, interruptions, FPS and local frame drops. Skipped preview frames do not establish radio loss.
- **External timing.** Connect the video first. Use a private IPv4 address on a trusted network or 127.0.0.1 on the same laptop. The app makes read-only HTTP requests roughly once a second without sending video, credentials or names. It uses the timer’s timestamps and ignores crossings before connecting. Disconnect and reconnect between races or after corrections. Avoid mixing external and manual marks.
- **RotorHazard.** Map each pilot to a different seat. The default port is 5000. Live mode requires crossing data from `/api/race/current`. If unavailable, check saved intervals by heat ID and round without changing the current session.
- **FPVTrackside.** Select a race on a version with REST API v1 and enable the HTTP server, usually on port 8080. Use exact, unique pilot names. The viewer reads `/api/v1/races/current`. LapRF timing is indirect through the organiser’s FPVTrackside setup.
- **Video.** Enable replay before connecting. Save up to 30 seconds per pilot to H.264 MP4 without re-encoding, starting from a complete keyframe. The buffer is limited to approximately 64 MiB per pilot. Long recordings can be split every 5 or 10 minutes to preserve completed segments after an interruption.
- **Performance.** Benchmark synthetic channels with the selected codec before the race. Check real hardware with OBS and all active recordings too. Estimated time remaining uses available disk space and target rates of active files.

## Recording and latency

In either viewer, click the button showing the codec and bitrate, select a profile and click **Apply**. The bitrate and storage estimate apply to each new file. Existing recordings keep their settings.

| Quality | H.264 / AVC | H.265 / HEVC |
| --- | --- | --- |
| Compact | 6 Mb/s | 4 Mb/s |
| Balanced | 12 Mb/s | 8 Mb/s |
| High quality | 24 Mb/s | 16 Mb/s |

Windows Media Foundation supplies the encoders. If HEVC recording fails, try H.264. If simultaneous recordings drop frames, try fewer channels or a lower quality setting. The incoming USB signal stays H.264.

- **Record on first video after connecting** starts a channel recording when the first image arrives.
- **Low latency** applies on reconnect. If frame rate drops with several channels, turn it off and reconnect.

## Updates

Click **Update** to check GitHub for a newer stable release for the running app's architecture. Confirm the download. FPV Studio checks the ZIP against GitHub's SHA-256 digest and selects the verified file in Downloads. Stop recording, close the app, extract everything to a new folder and launch **FPV Studio.exe** there. Preferences and recordings are stored outside the app folder.

## Diagnostics and USB restoration

Right-click the header and choose **USB · Diagnostics / Diagnóstico** to save the latest session events in `%LocalAppData%\Goggle 3 LiveView\diagnostic.txt`. Review personal details before sharing a log. The same directory holds `studio.json` for language, channel names and video settings.

The setup script tracks IPv4 changes per DJI adapter in `%ProgramData%\Goggle3LiveViewMulti`. To reverse those changes, close FPV Studio, leave the goggles connected and open an administrator PowerShell in the app folder. Match the USB number to `ifIndex` and replace `ADAPTER-GUID` with that adapter's `InterfaceGuid`.

```powershell
Get-NetAdapter | Select-Object Name, ifIndex, InterfaceGuid
.\Prepare-MultiUsb.ps1 -AdapterId "ADAPTER-GUID" -Restore
```

## Build

From the repository root with the .NET 10 SDK, choose the desired target. The PowerShell script runs the Multi tests and expects a fresh output folder for each architecture.

```powershell
.\Windows\scripts\Publish.ps1 -Runtime win-x64
.\Windows\scripts\Publish.ps1 -Runtime win-arm64
```

On macOS, use the cross-build scripts.

```sh
dotnet test Windows/Goggles3.Multi.Tests -c Release
GOGGLES_DOTNET="$(command -v dotnet)" zsh scripts/publish-windows.sh x64
GOGGLES_DOTNET="$(command -v dotnet)" zsh scripts/publish-windows.sh arm64
```

Both methods write ZIPs to `outputs/`. For a local replay, use `& '.\FPV Studio.exe' --replay 'C:\tests\capture.h264'` in PowerShell. Add `--software-render` to test WPF software rendering.

To rebuild the included FFmpeg 8.0.3 decoder on macOS, unpack [llvm-mingw 20261006 for macOS universal](https://github.com/mstorsjo/llvm-mingw/releases/tag/20261006) under `work/windows-dependencies/compiler/` and run `zsh scripts/build-windows-decoder.sh x64` or `zsh scripts/build-windows-decoder.sh arm64`. The script verifies the source archive's SHA-256.

[Third-party notices](https://github.com/knpuma/goggle-3-liveview/blob/main/THIRD_PARTY_NOTICES.md) · [Official DJI manual](https://dl.djicdn.com/downloads/DJI_Goggles_3/DJI_Goggles_3_User_Manual_EN.pdf) · [Report an issue](https://github.com/knpuma/goggle-3-liveview/issues)
