# FPV Studio 0.8.5

Switch apps through **Home**. Before opening SimView, disconnect video feeds, wait for the recordings to finish saving and close the output and timing windows.

## LiveView and Multi

- **LiveView** · Select a DJI USB feed, analog AV/CVBS or Walksnail HDMI through a UVC capture device, or experimental Walksnail Goggles X RTSP. Click **Connect**. LiveView keeps your Multi assignments intact.
- **Multi** accepts four independent inputs. Mix DJI USB, Walksnail RTSP and compatible UVC capture devices for HDMI or composite video. Connect capture devices one by one to identify them. Split the devices across USB controllers if they exceed the available bandwidth. Windows may prompt for permission to configure the DJI USB adapter.
- LiveView and Multi refresh the preview when frames arrive. In normal mode the preview can recover one pending frame after a brief pause. Low latency mode prioritizes the latest image.
- Click a pilot or press **1–4** to enlarge the feed and keep the others visible on the right. Return to the grid with **Esc**. The recorded mosaic keeps its 2×2 layout.
- Edit pilot names during the race. Save names, colors and positions in **Pilots**. Verify USB assignments each session.
- In **OBS**, choose the source and overlays. **Clean video** hides Studio labels. Camera OSD embedded in the signal remains visible. Open the output and capture the **FPV Studio · OBS** window in OBS.
- Open **Timing** for the live leaderboard. The first crossing starts the clock. Each subsequent crossing completes a lap. Press **Lap**, Option + 1–4 on Mac or Shift + 1–4 on Windows. Alternatively, connect RotorHazard or FPVTrackside over a private network. Export the session report before quitting.
- Choose Automatic, H.264 or H.265 under **Video** before recording. Codec support depends on the system. Files are saved under **Goggle 3 LiveView** in Movies or Videos. The synthetic diagnostic tests encoders. Rehearse with the actual inputs and OBS broadcast for at least 30 minutes before your event.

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

## SimView

Available on Apple Silicon Macs. **Local test** checks encoding and playback on the Mac. Streaming requires an active Eyepiece receiver and a USB connection. If the receiver needs preparation, review the original helper's instructions before proceeding. Installing the receiver modifies the goggles. Choose a simulator window or the full screen and allow FPV Studio to record the screen when macOS prompts you.

## Updates

Select **Update** on Home and confirm the download when GitHub has a compatible release. The app verifies the SHA-256 checksum and saves the file in Downloads. Close FPV Studio before replacing it. On Windows, extract all ZIP contents together.
