# FPV Studio 0.7.4 for Windows

[Español](LEEME.md) · [Visual USB guide](https://knpuma.github.io/goggle-3-liveview/#configurar) · [Official releases](https://github.com/knpuma/goggle-3-liveview/releases)

FPV Studio brings **LiveView** and **Multi** together. The grey SimView card is disabled on Windows. SimView requires a Mac with Apple Silicon.

## Hardware for four pilots · 0.7.4

These estimates assume **four pilots in Multi and one OBS stream at 1080p and 30 fps**. Use the **Recommended** column if you also plan to record all four feeds at once. Performance depends on your inputs, drivers and OBS scenes.

| Windows | Minimum | Recommended |
| --- | --- | --- |
| OS | Windows 11 x64 | Windows 11 x64 |
| Processor | Intel Core i5-11400H | Intel Core i5-12500H |
| RAM | 16 GB | 32 GB |
| Graphics | Integrated Intel UHD | NVIDIA GeForce RTX 3060 |
| H.264 input | D3D11VA | D3D11VA |
| H.264 · OBS | Intel Quick Sync | NVIDIA NVENC |
| SSD | 256 GB | 512 GB NVMe |
| Upload | 15 Mb/s | 30 Mb/s |

The processors listed are examples for Windows x64. For Windows 11 on ARM, download the ARM64 version.

Allow about **27 GB per hour** of free space to record all four feeds and the mosaic at balanced H.264 quality.

Use Ethernet and enable hardware H.264 encoding in OBS. Check that each USB capture device appears separately and that all four have enough bandwidth. Test the event scenes and recordings for at least 30 minutes. Review OBS statistics and play back the files.

**Live H.264** · LiveView and Multi try Direct3D 11 Video Acceleration (D3D11VA). CPU decoding is available when compatible hardware is unavailable. If playback stutters, turn off **H.264 acceleration** in Video and reconnect the feed. This setting does not affect UVC capture or the recording codec.

## First installation

Older viewers cannot fetch this update. Check **Settings → System → About → System type** and download the matching package.

| PC | GitHub release file |
| --- | --- |
| Intel or AMD, x64 | [FPV-Studio-Windows-x64.zip](https://github.com/knpuma/goggle-3-liveview/releases/latest/download/FPV-Studio-Windows-x64.zip) |
| Windows on ARM64 | [FPV-Studio-Windows-arm64.zip](https://github.com/knpuma/goggle-3-liveview/releases/latest/download/FPV-Studio-Windows-arm64.zip) |

Close the old viewers. Choose **Extract All** into a new folder, then open **FPV Studio.exe**. Keep the files together. Both editions include English and Spanish, .NET 10.0.16 with WPF and an FFmpeg decoder. Click **ES** or **EN** to change languages. Windows 11 is recommended.

## Mix video sources in Multi

Choose a separate input for each channel. For example, assign two DJI USB adapters, Walksnail Goggles X over Wi-Fi and a composite capture device for analog. Each of the four slots accepts any supported input.

- **Walksnail Goggles X over Wi-Fi.** Choose **Walksnail X · Wi-Fi…** with firmware that streams H.264 via RTSP over TCP. See the steps below.
- **Walksnail via HDMI.** Connect the HDMI output of compatible goggles or a receiver to an HDMI-to-USB capture device that Windows recognizes as a UVC camera. Check the output resolution and refresh rate against the capture device. For the Ascent system, the [Walksnail Ascent FPV VRX Pro](https://www.caddxfpv.com/products/walksnail-ascent-fpv-vrx-pro) may connect directly with UVC enabled if Windows lists it as a camera. This setup still needs testing with the receiver. If your Avatar goggles do not stream over Wi-Fi, use a compatible HDMI output and a capture device.
- **Analog.** Connect the receiver’s composite video (CVBS) output to a USB capture device that supports the signal’s PAL or NTSC standard. A receiver with a built-in UVC output can connect directly.
- **DJI Goggles 3.** Use the direct USB connection described below. Only DJI adapters need RNDIS setup.

Select the **UVC** entry by its short identifier. Windows may list other cameras. Check the preview for each pilot before starting a race. Select **Unassigned** to release an input before moving it to another slot. **Connect all** opens assigned inputs only. LiveView needs a channel free of UVC and Wi-Fi assignments.

If a capture device does not work, check camera access for desktop apps in Windows and close any application using it. Each simultaneous video feed needs a separate input visible to Windows. If frames drop, try separate USB controllers and confirm the capture devices support the input signal. The HDMI or composite output and the capture device determine the video quality and delay.

Windows Media Foundation must deliver progressive RGB32 video, directly or through conversion. Multi prefers modes at 24 FPS or higher and up to 1080p. For otherwise equivalent modes it prefers MJPEG to reduce USB traffic. Devices that provide interlaced video without a compatible converter may fail.

### Four capture devices and OBS streaming

- Four PAL inputs at 720 × 576 and 25 FPS in [16-bit YUY2](https://learn.microsoft.com/en-us/windows/win32/medfound/recommended-8-bit-yuv-formats-for-video-rendering) require approximately **664 Mb/s** for video alone. A [high-speed USB 2.0](https://www.usb.org/node/214) link has a theoretical limit of 480 Mb/s.
- Spread capture devices across independent USB buses or controllers. Multiple ports can share a single link. A powered hub helps with power delivery but cannot increase available bandwidth. To reduce USB traffic, choose devices offering Windows-compatible MJPEG at the resolution and frame rate you need.
- In OBS start with **1920 × 1080 at 30 FPS** and [hardware encoding](https://obsproject.com/kb/hardware-encoding) if supported by your GPU. Test all four feeds with the planned recordings enabled. Check OBS statistics and the dropped frame count in the session report.

## Walksnail Goggles X over Wi-Fi in Multi

1. Enable Wi-Fi streaming on the goggles and join their network in Windows. Close other viewers using those goggles.
2. Choose **Walksnail X · Wi-Fi…** for the pilot. In **Individual**, select the **Network adapter** connected to these goggles. Click **Refresh adapters** if it is missing.
3. For a direct connection, keep **Private IPv4** `192.168.42.1` and **Port** `554`. Click **Assign**, then **Connect**. The app requests `/live.ch01` and receives H.264 video. Use **Record** to save the feed.
4. If the connection drops, verify the network, wait a few seconds and reconnect. To change the adapter or destination, disconnect that channel and choose **Walksnail X · Wi-Fi…** again.

For several goggles with the same address, join each network with **a separate Wi-Fi adapter** and select the corresponding adapter for each channel. The app binds each connection to the selected adapter and will not switch to another if it disappears. Some Windows drivers limit simultaneous connections. Verify each pilot’s feed before broadcasting.

### Router · multiple pilots

This requires a **preconfigured compatible router** with a separate input for each pair of goggles. It must handle simultaneous links, isolate them if the goggles share an IP address, and forward each RTSP feed to a distinct TCP port on one private IPv4 address. A home router with only one Wi-Fi client connection may not support this setup.

1. On the first free channel in the group, open **Walksnail X · Wi-Fi…** and choose **Router · multiple pilots**. Select the adapter connected to the router’s network.
2. Enter the router’s **Private IPv4**, the **First port** and the number of **Pilots**. The initial values are examples. With `192.168.10.1`, port `8551` and three pilots starting at channel 2, channel 2 uses port 8551, channel 3 uses 8552 and channel 4 uses 8553.
3. Check each pilot and destination in the preview. **Assign** reserves two to four consecutive free channels, including the selected channel. If any channel is assigned, busy or saving video, a destination is already in use or the last port exceeds 65535, the entire group is rejected.
4. Click **Connect** for each channel or **Connect all** to open all assigned inputs. Assignment alone does not open streams or change your network or router settings.

For different addresses or nonconsecutive ports, choose **Individual** for each channel, for example `192.168.10.21:8554` and `192.168.10.22:8554` with two client routers. Keep RTSP on a trusted network. Reserve a separate connection such as Ethernet for internet streaming.

Wi-Fi mode is experimental. It has been tested with simulated RTSP servers. Physical goggles and simultaneous connections over multiple adapters still need verification on Windows.

## Connect DJI goggles

1. Power on each pair of DJI Goggles 3 and connect it with a USB data cable.
2. On the goggles, select **Settings → About → OTG Wired Connection**. Push the 5D button backward and enable liveview sharing to a mobile device via Wi-Fi. The PC receives video over USB and can stay on its current Wi-Fi network.
3. Without a linked aircraft, enable **Camera View Recording** under **Settings → Camera → Advanced Camera Settings** to see the goggles display.
4. Open **LiveView** for one feed or **Multi** for a 2×2 grid. Assign a different USB adapter to each channel, enter pilot names and click **Connect** or **Connect all**. Windows may ask for administrator permission to configure the selected goggles adapter.

Use the goggles as your primary display during flight. For a missing image, disconnect the affected channel, restart sharing on those goggles and reconnect. If a DJI adapter is missing, check the data cable and the Microsoft RNDIS network adapter in Device Manager. Keep the RNDIS driver installed.

## Control a session

- **LiveView** displays one pair of goggles. Use **Home** to switch between LiveView and Multi without interrupting active sessions. **Resume session** returns to the viewer. **REC** lists recordings in progress.
- Use **⛶** for fullscreen on a channel or the current layout. Press **Esc** or **F11** to return. **Clean output** can display one pilot or the grid for OBS or another screen. Drag the output to move it, double-click to maximize and press **Esc** there to close it. Graphics embedded in the signal remain visible.
- **PNG** saves a still image. **Record** saves one channel. **Record mosaic** in Multi saves the full grid at a target 30 fps, even while you watch a single channel. Both recording types can run together if the PC has sufficient encoder capacity.
- Press **Stop** or **Stop mosaic** and wait for **Saved** before closing. **Folder** opens **Videos → Goggle 3 LiveView** for PNGs and silent 1920 × 1080 MP4 files. Earlier standalone Multi recordings stay in their original folder.

## Multi · Racing and streaming

- **Multi.** Select a pilot’s image to enlarge it, keeping the other three feeds visible. Click a thumbnail to switch pilots or return to the grid. Keys **1–4** switch views while the mosaic MP4 keeps its 2×2 layout.
- **Pilots.** Click the name on each feed, including during a race. Press Enter to apply it or Esc to cancel. Save names, colors and positions in a pilot profile. Disconnect before loading a profile and check the video inputs. A stalled feed shows elapsed time and a reconnect option. Reconnecting can close that channel’s recording.
- **OBS and TV.** Preview the mosaic, pin a single pilot or follow the viewer. **Image only** hides Studio overlays. **Names only** shows pilot names. **Full data** adds video and lap statistics. Choose which pilots have labels. Graphics embedded in the goggles feed remain visible. Choose **Open output** and capture the output window in OBS without the cursor. Closing the settings panel with the X leaves the output running. Changes take effect immediately. Use **Close output** to remove the window. For a TV, move the output window onto the extended display and double-click to maximize. Set up streaming and audio in OBS.
- **Live timing.** A separate window shows completed laps, the current clock, last lap and best lap for each pilot. The first crossing starts the clock. Each subsequent crossing ends one lap and starts another. Mark crossings using the pilot’s flag or **Shift + 1–4**. Press **L** for the selected pilot. Reset the timers for a new heat. Save the session report before quitting to keep times, interruptions, FPS and local frame drops. Skipped preview frames do not establish radio loss.
- **External timing.** Connect the video first. Use a private IPv4 address on a trusted network or 127.0.0.1 on the same laptop. The app makes read-only HTTP requests roughly once a second without sending video, credentials or names. It uses the timer’s timestamps and ignores crossings before connecting. Disconnect and reconnect between races or after corrections. Avoid mixing external and manual marks.
- **RotorHazard.** Map each pilot to a different seat. The default port is 5000. Live mode requires crossing data from `/api/race/current`. If unavailable, check saved intervals by heat ID and round without changing the current session.
- **FPVTrackside.** Select a race on a version with REST API v1 and enable the HTTP server, usually on port 8080. Use exact, unique pilot names. The viewer reads `/api/v1/races/current`. LapRF timing is indirect through the organiser’s FPVTrackside setup.
- **Video.** Instant replay is available on direct DJI inputs. Enable it before connecting. Save up to 30 seconds per pilot to H.264 MP4 without re-encoding, starting from a complete keyframe. The buffer is limited to approximately 64 MiB per pilot. Long recordings can be split every 5 or 10 minutes to preserve completed segments after an interruption.
- **Performance.** Benchmark synthetic channels with the selected codec before the race. Check real hardware with OBS and all active recordings too. Estimated time remaining uses available disk space and target rates of active files.

## Recording and latency

In either viewer, click the button showing the codec and bitrate, select a profile and click **Apply**. The bitrate and storage estimate apply to each new file. Existing recordings keep their settings.

| Quality | H.264 / AVC | H.265 / HEVC |
| --- | --- | --- |
| Compact | 6 Mb/s | 4 Mb/s |
| Balanced | 12 Mb/s | 8 Mb/s |
| High quality | 24 Mb/s | 16 Mb/s |

Windows Media Foundation supplies the encoders. If HEVC recording fails, try H.264. If simultaneous recordings drop frames, try fewer channels or a lower quality setting. Direct DJI input stays H.264. UVC inputs are fitted to the recording frame with black bars when needed.

- **Record on first video after connecting** starts a channel recording when the first image arrives.
- **Low latency** applies to DJI and Wi-Fi on reconnect. If frame rate drops with several channels, turn it off and reconnect.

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

Both packaging methods require [Rust targets and LLVM lld-link](../Native/README.md). On macOS, use the cross-build scripts.

```sh
dotnet test Windows/Goggles3.Multi.Tests -c Release
GOGGLES_DOTNET="$(command -v dotnet)" zsh scripts/publish-windows.sh x64
GOGGLES_DOTNET="$(command -v dotnet)" zsh scripts/publish-windows.sh arm64
```

Both methods write ZIPs to `outputs/`. For a local replay, use `& '.\FPV Studio.exe' --replay 'C:\tests\capture.h264'` in PowerShell. Add `--software-render` to test WPF software rendering.

To rebuild the included FFmpeg 8.0.3 decoder on macOS, unpack [llvm-mingw 20261006 for macOS universal](https://github.com/mstorsjo/llvm-mingw/releases/tag/20261006) under `work/windows-dependencies/compiler/` and run `zsh scripts/build-windows-decoder.sh x64` or `zsh scripts/build-windows-decoder.sh arm64`. The script verifies the source archive's SHA-256.

[Third-party notices](https://github.com/knpuma/goggle-3-liveview/blob/main/THIRD_PARTY_NOTICES.md) · [Official DJI manual](https://dl.djicdn.com/downloads/DJI_Goggles_3/DJI_Goggles_3_User_Manual_EN.pdf) · [Report an issue](https://github.com/knpuma/goggle-3-liveview/issues)
