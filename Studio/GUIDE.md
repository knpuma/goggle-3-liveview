# FPV Studio 0.8.2

Switch apps through **Home**. Before opening SimView, disconnect video feeds, wait for the recordings to finish saving and close the output and timing windows.

## LiveView and Multi

- **LiveView** receives one DJI feed. Enable OTG and LiveView sharing on the goggles, connect via USB, select the device and click **Connect**.
- **Multi** accepts four independent inputs. Mix DJI USB, Walksnail RTSP and compatible UVC capture devices for HDMI or composite video. Connect capture devices one by one to identify them. Split the devices across USB controllers if they exceed the available bandwidth. Windows may prompt for permission to configure the DJI USB adapter.
- LiveView and Multi refresh the preview when frames arrive. In normal mode the preview can recover one pending frame after a brief pause. Low latency mode prioritizes the latest image.
- Click a pilot or press **1–4** to enlarge the feed and keep the others visible on the right. Return to the grid with **Esc**. The recorded mosaic keeps its 2×2 layout.
- Edit pilot names during the race. Save names, colors and positions in **Pilots**. Verify USB assignments each session.
- In **OBS**, choose the source and overlays. **Clean video** hides Studio labels. Camera OSD embedded in the signal remains visible. Open the output and capture the **FPV Studio · OBS** window in OBS.
- Open **Timing** for the live leaderboard. The first crossing starts the clock. Each subsequent crossing completes a lap. Press **Lap**, Option + 1–4 on Mac or Shift + 1–4 on Windows. Alternatively, connect RotorHazard or FPVTrackside over a private network. Export the session report before quitting.
- Choose H.264 or H.265 under **Video** before recording. Codec support depends on the system. Files are saved under **Goggle 3 LiveView** in Movies or Videos. The synthetic diagnostic tests encoders. Rehearse with the actual inputs and OBS broadcast for at least 30 minutes before your event.

## SimView

Available on Apple Silicon Macs. **Local test** checks encoding and playback on the Mac. Streaming requires an active Eyepiece receiver and a USB connection. If the receiver needs preparation, review the original helper's instructions before proceeding. Installing the receiver modifies the goggles. Choose a simulator window or the full screen and allow FPV Studio to record the screen when macOS prompts you.

## Updates

Select **Update** on Home and confirm the download when GitHub has a compatible release. The app verifies the SHA-256 checksum and saves the file in Downloads. Close FPV Studio before replacing it. On Windows, extract all ZIP contents together.
