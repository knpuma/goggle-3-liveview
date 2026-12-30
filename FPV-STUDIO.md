# FPV Studio 0.8.5 · Mac and Windows

![FPV Studio](docs/assets/studio-080-home-en.webp)

Upgrading from LiveView or Multi requires a manual installation. Quit earlier viewers before installing FPV Studio. Recordings from earlier Multi versions stay in their original folder.

| Platform | Release asset | Modes |
| --- | --- | --- |
| macOS 14+ | [FPV-Studio-Mac-Universal.dmg](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.8.5/FPV-Studio-Mac-Universal.dmg) | LiveView and Multi on Intel and Apple Silicon, plus SimView on Apple Silicon |
| Windows x64 | [FPV-Studio-Windows-x64.zip](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.8.5/FPV-Studio-Windows-x64.zip) | LiveView and Multi |
| Windows ARM64 | [FPV-Studio-Windows-arm64.zip](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.8.5/FPV-Studio-Windows-arm64.zip) | LiveView and Multi |

**Mac.** Drag FPV Studio to Applications. It keeps the LiveView bundle ID `org.goggles3mac.app`. Finder may keep both files because the name changed. Open FPV Studio going forward. New recordings and snapshots go to Movies → Goggle 3 LiveView.

**Windows** · Extract the entire ZIP into a new folder and launch **FPV Studio.exe**. Keep the files together and select ES or EN in the app. The Rust version runs without a .NET installation.

The interface, LiveView, Multi and the SimView sender are written in Rust. Compatible settings are imported from the previous viewer. Check USB assignments at startup.

## LiveView and Multi

- **LiveView** · Select a DJI USB feed, analog AV/CVBS or Walksnail HDMI through a UVC capture device, or experimental Walksnail Goggles X RTSP. Click **Connect**. LiveView keeps your Multi assignments intact.
- **Multi** accepts four independent inputs. Mix DJI USB, Walksnail RTSP and compatible UVC capture devices for HDMI or composite video. Connect capture devices one by one to identify them. Split the devices across USB controllers if they exceed the available bandwidth. Windows may prompt for permission to configure the DJI USB adapter.
- Click a pilot or press **1–4** to enlarge the feed and keep the others visible on the right. Return to the grid with **Esc**. The recorded mosaic keeps its 2×2 layout.
- Edit pilot names during the race. Save names, colors and positions in **Pilots**. Verify USB assignments each session.
- In **OBS**, choose the source and overlays. **Clean video** hides Studio labels. Camera OSD embedded in the signal remains visible. Open the output and capture the **FPV Studio · OBS** window in OBS.
- Open **Timing** for the live leaderboard. The first crossing starts the clock. Each subsequent crossing completes a lap. Press **Lap**, Option + 1–4 on Mac or Shift + 1–4 on Windows. Alternatively, connect RotorHazard or FPVTrackside over a private network. Export the session report before quitting.
- Choose Automatic, H.264 or H.265 under **Video** before recording. Codec support depends on the system. Files are saved under **Goggle 3 LiveView** in Movies or Videos. The synthetic diagnostic tests encoders. Rehearse with the actual inputs and OBS broadcast for at least 30 minutes before your event.

## Multi · Four video inputs

Assign a separate feed to each tile. Mix two DJI feeds, a Walksnail receiver and an analog receiver, or any other combination of up to four independent inputs.

| Feed | Computer connection | Multi input |
| --- | --- | --- |
| DJI Goggles 3 | USB data cable, OTG and LiveView sharing | DJI |
| Walksnail Goggles X with Wi-Fi video | Goggles network, RTSP H.264 over TCP | Walksnail · RTSP |
| Walksnail Avatar Goggles X or Avatar VRX | HDMI OUT to a UVC HDMI capture device | UVC |
| Original Avatar goggles with USB-C monitor output | USB-C to HDMI adapter and HDMI capture device | UVC |
| Receiver with UVC video output, such as Ascent VRX Pro with UVC enabled | Direct USB | UVC |
| Analog receiver with AV output | Composite video (CVBS) to a PAL or NTSC compatible UVC device | UVC |

Check the receiver model. Avatar Goggles L lack HDMI output. Ascent VRX Pro works with Ascent transmitters and is incompatible with Avatar. Tune each receiver before connecting. Model-specific compatibility requires testing with actual devices.

**HDMI and AV/CVBS capture.** Choose a UVC device that supports the source signal. macOS must recognize it as an external camera through AVFoundation. Windows Media Foundation requires a progressive mode convertible to RGB32. Match the HDMI resolution and frame rate or the composite PAL/NTSC standard. Devices limited to vendor software may be unavailable. Four simultaneous feeds require four independent inputs and enough bandwidth.

### Walksnail Goggles X over Wi-Fi

1. Enable Wi-Fi streaming on the goggles. Join their network from your computer and close other viewers, including mobile apps.
2. Select **Walksnail · RTSP** for the pilot. Verify the adapter, private IPv4 address, port and path for your firmware. For example, if the feed is available at `rtsp://192.168.42.1:554/live.ch01`, enter `/live.ch01` as the path. Select **Assign** and then **Connect**.
3. For goggles sharing the same address, join each network with a separate Wi-Fi adapter and select the corresponding adapter for each pilot. Check one pilot at a time. Reserve another connection such as Ethernet for Internet streaming.
4. Alternatively use one router per headset to forward its TCP video port to a distinct IP or port on a private LAN. Select the LAN adapter and enter each router’s destination. Keep the stream on the local network.

This experimental input requires RTSP H.264 over TCP. Test each feed before broadcasting.

### Router · multiple pilots

This option requires a private network already providing one independent feed per headset on one IPv4 address and consecutive TCP ports. FPV Studio assigns inputs in Multi. Configure the radio links and video forwarding on your router. Simultaneous Wi-Fi reception depends on the radios, channels and firmware.

Select **Walksnail · RTSP** in the first available slot. Enter the router address, first port and pilot count. Four pilots starting at 8551 use ports 8551 through 8554. Check the assignments, select **Assign** and connect the inputs.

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

## Video and recording

Choose the codec and profile under **Video** before recording. Re-encoded MP4s are saved at 1920 × 1080 without audio. These are target bitrates per file.

| Quality | H.264 / AVC | H.265 / HEVC |
| --- | --- | --- |
| Compact | 6 Mb/s | 4 Mb/s |
| Balanced | 12 Mb/s | 8 Mb/s |
| High quality | 24 Mb/s | 16 Mb/s |

If HEVC fails, try H.264. When enabled, recording on connection starts with the first frame. LiveView and Multi refresh the preview when frames arrive. In normal mode the preview can recover one pending frame after a brief pause. Low latency mode prioritizes the latest image. Reconnect the feed to apply the change to the decoder as well. UVC feeds support PNG snapshots, recording and the mosaic.

### Automatic recording and diagnostics

For compatible DJI feeds, FPV Studio writes the original H.264 video directly to MP4. With four pilots this can eliminate four helper processes. The previous recording path remains available automatically for other stream formats. If copying fails, only the affected track switches to H.264 encoding.

1. **Video → Automatic** is the default. A previous H.265 selection is retained. To control quality across all tracks, select H.264 or H.265 before recording. Starting recording when video arrives is a separate setting.
2. In Multi, **Record all** starts live pilots and the grid on a shared clock. **Record pilots** starts only the individual tracks. Use **Stop all** to finish. Input latency may vary. A common recording clock does not physically synchronize the cameras.
3. **Copy** preserves the original H.264 stream from DJI goggles over USB. The app looks for a keyframe in up to three seconds of buffered video and aligns the visible MP4 start with REC. This does not add three seconds of visible footage. Five or ten minute splits follow keyframes. The frame rate is read from the stream or estimated from incoming frames.
4. **Fallback** means the app is encoding H.264. Automatic may use this method from the start if a keyframe or reliable frame rate is unavailable. If copying fails while video remains available, recording continues in another MP4. A gap is possible during the switch. UVC devices, RTSP and the grid use the selected recording profile.
5. Check **Performance** for estimated time remaining and storage use. Estimates use measured bitrates when available and profile targets otherwise, with a 1 GiB reserve. File sizes for copied video depend on the source.
6. Open **Performance** before streaming. Assigned inputs are checked every second. A feed is shown as stable after five consecutive checks without detected interruptions or skipped frames. Check each pilot’s frame rate as well. CPU is expressed as a share of the computer’s capacity. CPU and RAM include the app’s video processes. GPU shows system-wide activity. A dash means no reading. The OBS output stays free of these indicators.
7. With inputs disconnected, **Test recording** in Multi checks four encoders and the mosaic with simulated feeds. The panel shows the last detected encoder. **HW** means hardware was confirmed and **Auto** means the system chooses. Rehearse with your devices and OBS before racing.

Windows checks whether the decoder can process H.264 with D3D11VA and uses the CPU when that check fails. For recording, Media Foundation looks for encoders matching the codec and adapter. It can use NVIDIA, Intel and AMD engines exposed by the driver to Windows. D3D11 can compose the mosaic and pass textures to the encoder when supported. NVENC, Quick Sync or AMF support in another app does not guarantee that the same path is available through Media Foundation.

On Mac, recording requests VideoToolbox hardware acceleration and falls back to automatic selection if necessary. The mosaic can use Metal with capture devices or mixed inputs. With all-NV12 feeds the engine writes the mosaic directly into the encoder planes.

![OBS output with simulated feeds](docs/assets/studio-080-obs-en.webp)

## Timing and broadcasting

In **OBS**, choose the grid, pin a pilot or follow the viewer. Spotlight a pilot in Multi to keep the other three stacked on the right. Closing the controls leaves the output open. Studio overlays are separate from individual recordings.

- **External timing.** Connect the video first. Use a private IPv4 address on a trusted network or 127.0.0.1 on the same laptop. The app makes read-only HTTP requests roughly once a second without sending video, credentials or names. It uses the timer’s timestamps and ignores crossings before connecting. Disconnect and reconnect between races or after corrections. Avoid mixing external and manual marks.
- **RotorHazard.** Map each pilot to a different seat. The default port is 5000. Live mode requires crossing data from `/api/race/current`. If unavailable, check saved intervals by heat ID and round without changing the current session.
- **FPVTrackside.** Select a race on a version with REST API v1 and enable the HTTP server, usually on port 8080. Use exact, unique pilot names. The viewer reads `/api/v1/races/current`. LapRF timing is indirect through the organiser’s FPVTrackside setup.
- **Video.** Enable replay before connecting DJI goggles. Save up to 30 seconds per pilot to H.264 MP4 without re-encoding, starting from a complete keyframe. The buffer is limited to approximately 60 MiB per pilot. Long recordings can be split every 5 or 10 minutes to preserve completed segments after an interruption.

## SimView

Available on Apple Silicon Macs. **Local test** checks encoding and playback on the Mac. Streaming requires an active Eyepiece receiver and a USB connection. If the receiver needs preparation, review the original helper's instructions before proceeding. Installing the receiver modifies the goggles. Choose a simulator window or the full screen and allow FPV Studio to record the screen when macOS prompts you.

## Updates

Select **Update** on Home and confirm the download when GitHub has a compatible release. The app verifies the SHA-256 checksum and saves the file in Downloads. Close FPV Studio before replacing it. On Windows, extract all ZIP contents together.

[Rust build instructions](Studio/packaging/README.md) · [Licenses and components](Studio/packaging/THIRD_PARTY_NOTICES.md)
