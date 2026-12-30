# FPV Studio 0.7.4 · Mac and Windows

![FPV Studio](docs/assets/studio-en.webp)

Upgrading from LiveView or Multi requires a manual installation. Quit earlier viewers before installing FPV Studio. Recordings from earlier Multi versions stay in their original folder.

| Platform | Release asset | Modes |
| --- | --- | --- |
| macOS 14+ | [FPV-Studio-Mac-Universal.dmg](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.7.4/FPV-Studio-Mac-Universal.dmg) | LiveView and Multi on Intel and Apple Silicon, plus SimView on Apple Silicon |
| Windows x64 | [FPV-Studio-Windows-x64.zip](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.7.4/FPV-Studio-Windows-x64.zip) | LiveView and Multi |
| Windows ARM64 | [FPV-Studio-Windows-arm64.zip](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.7.4/FPV-Studio-Windows-arm64.zip) | LiveView and Multi |

**Mac.** Drag FPV Studio to Applications. It keeps the LiveView bundle ID `org.goggles3mac.app`. Finder may keep both files because the name changed. Open FPV Studio going forward. New recordings and snapshots go to Movies → Goggle 3 LiveView.

**Windows.** Extract the whole ZIP into a new folder and launch **FPV Studio.exe**. Both editions include .NET 10.0.16 and an English/Spanish switch. New recordings and snapshots go to Videos → Goggle 3 LiveView. The SimView card is disabled. See the [Windows guide](Windows/README.md) for USB setup, diagnostics and build commands.

## Live video and recording

- LiveView displays one pair of goggles. Use **Home** to switch to Multi for up to four pilots. Active recordings continue. The OBS output shows the LiveView feed or, in Multi, a pilot or the grid. Graphics embedded in the signal remain visible.
- Use the codec button to select H.264 or H.265 for the next MP4. Compact, Balanced and High target 6/12/24 Mb/s with AVC or 4/8/16 Mb/s with HEVC. The estimate applies per file. Actual bitrate and simultaneous encoder capacity depend on the machine. Auto recording is optional and starts on first video after connecting.
- Windows uses Media Foundation for recording. If HEVC encoding is unavailable, try H.264.
- Low latency applies at the next connection. The DJI feed remains H.264. If frame rate drops with multiple channels, turn the option off and reconnect.
- SimView 0.3.3 is included on Apple Silicon as an unmodified signed helper. Starting a stream may request screen capture and installs a separate receiver on first use. Quit SimView before using the viewers. Intel Macs offer LiveView and Multi only.

## Multi · Four video inputs

Assign a separate feed to each tile. Mix two DJI feeds, a Walksnail receiver and an analog receiver, or any other combination of up to four independent inputs.

| Feed | Computer connection | Multi input |
| --- | --- | --- |
| DJI Goggles 3 | USB data cable, OTG and LiveView sharing | DJI |
| Walksnail Goggles X with Wi-Fi video | Goggles network, RTSP H.264 over TCP | Walksnail Wi-Fi |
| Walksnail Avatar Goggles X or Avatar VRX | HDMI OUT to a UVC HDMI capture device | UVC |
| Original Avatar goggles with USB-C monitor output | USB-C to HDMI adapter and HDMI capture device | UVC |
| Receiver with UVC video output, such as Ascent VRX Pro with UVC enabled | Direct USB | UVC |
| Analog receiver with AV output | Composite video (CVBS) to a PAL or NTSC compatible UVC device | UVC |

Check the receiver model. Avatar Goggles L lack HDMI output. Ascent VRX Pro works with Ascent transmitters and is incompatible with Avatar. Tune each receiver before connecting. Model-specific compatibility requires testing with actual devices.

**HDMI and AV/CVBS capture.** Choose a UVC device that supports the source signal. macOS must recognize it as an external camera through AVFoundation. Windows Media Foundation requires a progressive mode convertible to RGB32. Match the HDMI resolution and frame rate or the composite PAL/NTSC standard. Devices limited to vendor software may be unavailable. Four simultaneous feeds require four independent inputs and enough bandwidth.

### Walksnail Goggles X over Wi-Fi

1. Enable Wi-Fi streaming on the goggles. Join their network from your computer and close other viewers, including mobile apps.
2. Choose **Walksnail Goggles X · Wi-Fi…** on Mac or **Walksnail X · Wi-Fi…** on Windows in the pilot input menu. Select the adapter connected to those goggles. The usual destination is `192.168.42.1`, port `554`. Choose **Assign** and then **Connect**.
3. For goggles sharing the same address, join each network with a separate Wi-Fi adapter and select the corresponding adapter for each pilot. Check one pilot at a time. Reserve another connection such as Ethernet for Internet streaming.
4. Alternatively use one router per headset to forward its TCP video port to a distinct IP or port on a private LAN. Select the LAN adapter and enter each router’s destination. Keep the stream on the local network.

This input is experimental. It requires firmware providing RTSP H.264 video at `/live.ch01`. If the feed drops, check the network and wait a few seconds before reconnecting. Tests used simulated sources.

### Router · multiple pilots

This option requires a private network already providing one independent feed per headset on one IPv4 address and consecutive TCP ports. FPV Studio assigns inputs in Multi. Configure the radio links and video forwarding on your router. Simultaneous Wi-Fi reception depends on the radios, channels and firmware.

1. Open Walksnail Wi-Fi in the first free channel of the group and select **Router · multiple pilots**.
2. Choose the private network adapter, router address, first port and pilot count. For example, four pilots at `192.168.10.1` starting at `8551` use ports `8551`, `8552`, `8553` and `8554`.
3. Review the pilots and select **Assign**. If a channel is occupied, a port exceeds 65535 or a destination is already assigned, the existing configuration stays intact. Use single assignments for separate addresses or nonconsecutive ports.
4. Select **Connect** to verify each feed before broadcasting. If two pilots receive the same image, check the router’s forwarding rules for each goggles network.

### Laptop, USB and OBS performance

These estimates assume **four pilots in Multi and one OBS stream at 1080p and 30 fps**. Use the **Recommended** column if you also plan to record all four feeds at once. Performance depends on your inputs, drivers and OBS scenes.

| Mac | Minimum | Recommended |
| --- | --- | --- |
| OS | macOS 14 | macOS 15+ |
| Processor | Apple M1 | Apple M1 Pro, M2 Pro or M3 |
| Memory | 16 GB | 16–24 GB |
| H.264 input | VideoToolbox | VideoToolbox |
| H.264 · OBS | Apple VT | Apple VT |
| SSD | 256 GB | 512 GB |
| Cooling | Passive | Active |
| Upload | 15 Mb/s | 30 Mb/s |

LiveView and Multi also run on Intel Macs with macOS 14 or later. SimView requires Apple Silicon.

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

Allow about **27 GB per hour** of free space to record all four feeds and the mosaic at balanced H.264 quality.The four feeds use about 21.6 GB and the mosaic adds 5.4 GB.

**Live H.264** · LiveView and Multi try VideoToolbox on Mac or Direct3D 11 Video Acceleration (D3D11VA) on Windows. CPU decoding is available when compatible hardware is unavailable. If playback stutters, turn off **H.264 acceleration** in Video and reconnect the feed. This setting does not affect UVC capture or the recording codec.

- **Four DJI inputs.** Your computer decodes four H.264 feeds. Use Ethernet and AC power, keep the cooling vents clear and select hardware H.264 encoding in OBS.
- **Four analog inputs.** At 720 × 576, 25 FPS and 16 bits per pixel (YUY2), each capture device needs 166 Mbps. Four total 664 Mbps before overhead. USB 2.0 devices sharing a single USB 2.0 upstream link on a USB 3 hub still share a 480 Mbps limit. Use independent buses or verify actual MJPEG use. The number of physical connectors does not indicate the number of buses.
- **Race rehearsal.** Connect one device at a time. Check all four moving feeds and capture the FPV Studio output window in OBS. Test the broadcast for at least 30 minutes with the intended recordings. Review the session report, OBS statistics and each MP4.

### Mosaic setup

1. Connect the capture devices one by one and note each UVC code. Confirm the pilot on each feed. Multi requires one separate video input per simultaneous feed.
2. Choose a source in each tile and select **Connect**. Allow camera access if prompted. Disconnect a channel and choose **Unassigned** to release an input. You can connect all assigned feeds together.
3. Select a pilot’s name and press **Enter** to apply edits during a session. **Esc** cancels the edit.
4. Open **OBS**, choose video only, names only or full data and enable overlays for the pilots you want to show. Use **Open output** to capture the window in OBS or move it to a second display. Individual MP4 files exclude Studio overlays. Any OSD embedded in the signal stays visible.
5. Test all four feeds with recording and OBS enabled. If feeds stall, check the HDMI output mode, close other camera apps and try ports on different USB controllers. Video delay can differ between sources. Use the race timer for results.

UVC supports recording, snapshots and the mosaic. The viewer preserves 4:3 feeds with side bars. DJI supports 30-second instant replay. Low latency applies to DJI and Walksnail Wi-Fi. LiveView remains dedicated to one pair of DJI goggles.

## Multi · Racing and streaming

- **Multi.** Select a pilot’s image to enlarge it, keeping the other three feeds visible. Click a thumbnail to switch pilots or return to the grid. Keys **1–4** switch views while the mosaic MP4 keeps its 2×2 layout.
- **Pilots.** Save names, colors and positions. Disconnect before loading a profile and check the input assignments. A stalled feed shows elapsed time and a reconnect option. Reconnecting can close that channel’s recording.
- **OBS.** Preview the mosaic, pin a single pilot or follow the viewer. Select the video-only mode for clean output. Graphics embedded in the goggles feed remain visible. Choose **Open output** and capture the output window in OBS without the cursor. Closing the settings panel with the X leaves the output running. Changes take effect immediately. Use **Close output** to remove the window. Set up streaming and audio in OBS.
- **Live timing.** A separate window shows completed laps, the current clock, last lap and best lap for each pilot. The first crossing starts the clock. Each subsequent crossing ends one lap and starts another. Mark crossings using the pilot’s flag or **Option + 1–4** on Mac and **Shift + 1–4** on Windows. Reset the timers for a new heat. Save the session report before quitting to keep times, interruptions, FPS and local frame drops. Skipped preview frames do not establish radio loss.
- **External timing.** Connect the video first. Use a private IPv4 address on a trusted network or 127.0.0.1 on the same laptop. The app makes read-only HTTP requests roughly once a second without sending video, credentials or names. It uses the timer’s timestamps and ignores crossings before connecting. Disconnect and reconnect between races or after corrections. Avoid mixing external and manual marks.
- **RotorHazard.** Map each pilot to a different seat. The default port is 5000. Live mode requires crossing data from `/api/race/current`. If unavailable, check saved intervals by heat ID and round without changing the current session.
- **FPVTrackside.** Select a race on a version with REST API v1 and enable the HTTP server, usually on port 8080. Use exact, unique pilot names. The viewer reads `/api/v1/races/current`. LapRF timing is indirect through the organiser’s FPVTrackside setup.
- **Video.** Enable replay before connecting DJI goggles. Save up to 30 seconds per pilot to H.264 MP4 without re-encoding, starting from a complete keyframe. The buffer is limited to approximately 64 MiB per pilot. Long recordings can be split every 5 or 10 minutes to preserve completed segments after an interruption.
- **Performance.** Benchmark synthetic channels with the selected codec before the race. Check real hardware with OBS and all active recordings too. Estimated time remaining uses available disk space and target rates of active files.

## Build and verification

**Windows.** Use the .NET 10 SDK. From PowerShell run `.\Windows\scripts\Publish.ps1 -Runtime win-x64` or use `win-arm64`. From macOS run `zsh scripts/publish-windows.sh x64` or `zsh scripts/publish-windows.sh arm64` with `GOGGLES_DOTNET` set to the SDK's dotnet executable.

**Mac.** Run on Apple Silicon with Swift 6 and macOS 14 or newer. The packaging script fetches the pinned SimView ZIP on first use and verifies its SHA-256 before extraction. It never signs the nested application again. Offline builds can use a previously verified copy in `work/SimView-macOS-arm64.zip`.

```sh
swift test
# Optional end-to-end synthetic tests require ffmpeg with libx264 and ffprobe.
LIVEVIEW_NETWORK_TEST=1 zsh scripts/test-unified.sh
python3 scripts/check-walksnail.py
zsh scripts/check-mosaic.sh
zsh scripts/make-universal.sh
```

The optional network test downloads and checks the latest official DMG in a temporary directory. The media tests create four synthetic streams and record four channels plus the mosaic with each codec. They also render the home screen and exercise PNG export. The optional mosaic check uses ffmpeg, ffprobe and Python 3 to compare four simulated 1080p30 feeds during decoding, mosaic recording and five simultaneous recordings. A separate pass feeds four synthetic 720 × 576 PAL sources at 25 FPS. Camera simulation runs on the test UI thread and can skip previews under load. The script reports the frame rate of each saved MP4 independently of USB transport and OBS. For comparable measurements, keep background workloads, cooling, power and encoder settings consistent across runs.

## Updates

**Update** contacts GitHub on demand. Confirm the download to check the file against the release's SHA-256 digest and save it in Downloads. Quit FPV Studio before installing. On Mac, quit SimView too, open the DMG and replace the app. The Mac build is ad hoc signed and has no Apple notarization. On Windows, extract the verified ZIP to a new folder and run **FPV Studio.exe** there.

## Distribution

FPV Studio is AGPL-3.0-only. Include the matching complete source, notices and build scripts next to the binaries on each release. Preserve the legacy MIT notice and the original SimView, FFmpeg and runtime licenses. See [LICENSING.md](LICENSING.md).
