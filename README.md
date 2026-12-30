<p align="center"><img src="docs/assets/studio-icon.webp" width="112" alt="FPV Studio"></p>

# FPV Studio

> Download FPV Studio from the [latest official release](https://github.com/knpuma/goggle-3-liveview/releases/latest) or the [project website](https://knpuma.github.io/goggle-3-liveview/). Community forks of FPV Studio are welcome under the GNU AGPL v3, but their downloads, changes and support are maintained independently.

## New in FPV Studio 0.7.4

LiveView and Multi now try hardware H.264 decoding with VideoToolbox on Mac and Direct3D 11 on Windows. The Video panel lets you switch back to CPU decoding on reconnect. Multi adds a Rust mosaic renderer and reduces frame copies. Read the [laptop, USB and OBS setup notes](FPV-STUDIO.md#laptop-usb-and-obs-performance) before your event.

The **Router · multiple pilots** option assigns two to four Walksnail feeds on consecutive ports of a preconfigured private router. Check the preview before assigning. Occupied channels and duplicate endpoints block the whole group.

Multi mixes up to four independent DJI USB, Walksnail Goggles X Wi-Fi and UVC feeds. Connect HDMI or composite AV/CVBS sources through compatible capture devices. Experimental Wi-Fi video requires RTSP H.264 over TCP and a separate adapter per direct goggles network, or distinct private endpoints via routers. Receivers with UVC video output can connect directly. Edit pilot names during a session and choose video only, names only or full data for OBS and TV. See the [input guide](FPV-STUDIO.md#multi--four-video-inputs) for cabling, limitations and setup.

## FPV Studio for Mac and Windows · 0.7.4

FPV Studio is a free app for macOS 14+ and Windows x64 and ARM64. **LiveView** displays one pair of DJI Goggles 3. **Multi** supports up to four pilots. Use **Home** to switch between them without interrupting recordings. Record H.264 or H.265 MP4 files at three quality levels, take PNG snapshots or use clean output for OBS. Windows recording depends on the encoders available through Media Foundation.

On Apple Silicon Macs, FPV Studio also includes **SimView** for streaming a simulator to the goggles. Disconnect all channels and wait for saving to finish before launching SimView. Its first stream installs a receiver on the goggles and may request macOS screen recording access. SimView is unavailable on Intel Macs and Windows.

[**Mac universal**](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.7.4/FPV-Studio-Mac-Universal.dmg) · [**Windows x64**](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.7.4/FPV-Studio-Windows-x64.zip) · [**Windows ARM64**](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.7.4/FPV-Studio-Windows-arm64.zip) · [Release notes and checksums](https://github.com/knpuma/goggle-3-liveview/releases/tag/v0.7.4)

**Upgrading from LiveView or Multi?** Install FPV Studio manually once. Future releases can be downloaded from within FPV Studio. The Mac app is ad hoc signed and has not been notarized by Apple.

[English guide](FPV-STUDIO.md) · [Guía en español](FPV-STUDIO.es.md) · [Windows setup](Windows/README.md) · [Windows en español](Windows/LEEME.md)

![FPV Studio for Mac](docs/assets/studio-en.webp)

## Requisitos orientativos para Multi y OBS

Estos requisitos son orientativos para **Multi con cuatro pilotos y una emisión de OBS a 1080p y 30 fps**. Usa la columna **Recomendado** si también vas a grabar las cuatro señales a la vez. El rendimiento depende de las entradas, los controladores y las escenas de OBS.

| Equipo | Mínimo para emitir | Recomendado para emitir y grabar |
| --- | --- | --- |
| **Mac** | macOS 14 · Apple M1 · 16 GB · SSD 256 GB · refrigeración pasiva | macOS 15+ · Apple M1 Pro, M2 Pro o M3 · 16–24 GB · SSD 512 GB · refrigeración activa |
| Mac · H.264 | VideoToolbox · OBS con Apple VT | VideoToolbox · OBS con Apple VT |
| **Windows 11 x64** | Intel Core i5-11400H · Intel UHD integrada · 16 GB · SSD 256 GB | Intel Core i5-12500H · NVIDIA GeForce RTX 3060 · 32 GB · SSD 512 GB NVMe |
| Windows · H.264 | D3D11VA · OBS con Intel Quick Sync | D3D11VA · OBS con NVIDIA NVENC |
| Subida estable | 15 Mb/s | 30 Mb/s |

Para grabar las cuatro señales y el mosaico en H.264 con calidad equilibrada, reserva unos **27 GB por hora** de espacio libre. [Conexión USB y prueba de 30 minutos](FPV-STUDIO.es.md#portátil-usb-y-emisión-con-obs).

## Suggested hardware for Multi and OBS

These estimates assume **four pilots in Multi and one OBS stream at 1080p and 30 fps**. Use the **Recommended** column if you also plan to record all four feeds at once. Performance depends on your inputs, drivers and OBS scenes.

| Platform | Minimum for streaming | Recommended for streaming and recording |
| --- | --- | --- |
| **Mac** | macOS 14 · Apple M1 · 16 GB · SSD 256 GB · passive cooling | macOS 15+ · Apple M1 Pro, M2 Pro or M3 · 16–24 GB · SSD 512 GB · active cooling |
| Mac · H.264 | VideoToolbox · Apple VT in OBS | VideoToolbox · Apple VT in OBS |
| **Windows 11 x64** | Intel Core i5-11400H · Integrated Intel UHD · 16 GB · SSD 256 GB | Intel Core i5-12500H · NVIDIA GeForce RTX 3060 · 32 GB · SSD 512 GB NVMe |
| Windows · H.264 | D3D11VA · Intel Quick Sync in OBS | D3D11VA · NVIDIA NVENC in OBS |
| Stable upload | 15 Mb/s | 30 Mb/s |

Allow about **27 GB per hour** of free space to record all four feeds and the mosaic at balanced H.264 quality. [USB setup and 30-minute test](FPV-STUDIO.md#laptop-usb-and-obs-performance).

## Connect DJI Goggles 3 in four steps

1. **USB data cable.** Power on the Goggles 3 and connect them to your computer.
2. **Enable OTG.** On the goggles: Settings → About → **OTG Wired Connection**.
3. **Share LiveView.** Push the 5D button backward and enable liveview sharing to a mobile device via Wi-Fi. Despite the setting’s name, this app receives video over **USB**; your computer does not need to join the goggles Wi-Fi network.
4. **Click Connect.** In Multi, select a different USB device for each channel. Windows may request administrator permission to configure the goggles USB adapter.

### Without a linked aircraft

Keep **Camera View Recording** enabled under Settings → Camera → Advanced Camera Settings, along with OTG and LiveView sharing. To show a flight camera, the goggles must receive its signal from a compatible aircraft or air unit.

Setting names follow the [official DJI manual](https://dl.djicdn.com/downloads/DJI_Goggles_3/DJI_Goggles_3_User_Manual_EN.pdf). USB reception by this app and operation without an aircraft are independent project features, not functions documented or endorsed by DJI for this application.

## Controls and recording

**Connect / Disconnect** opens or closes the session. **Tutorial** shows setup instructions. **Record / Stop** saves a silent MP4 in Movies → Goggle 3 LiveView on Mac or Videos → Goggle 3 LiveView on Windows. Wait for saving to finish before quitting.

**Esc** returns to the window. Windows also supports **F11**. FPS, resolution and bitrate describe the video processed by the computer, not the aircraft radio link.

If the app waits for video, disconnect, restart LiveView sharing on the goggles and reconnect. Close other apps using the goggles USB device. See the [help page](https://knpuma.github.io/goggle-3-liveview/#ayuda).

## Build from source

macOS uses SwiftUI, IOKit, AVFoundation, Network and a separate FFmpeg decoder. Windows uses WPF/.NET, Media Foundation and Microsoft’s RNDIS driver. The LiveView and Multi viewers receive video locally. SimView is a separate sender with its own receiver setup.

Packaging requires Swift 6, Apple developer tools and [Rust for the native video module](Native/README.md).

```sh
swift build
swift test
zsh scripts/make-app.sh
open "outputs/FPV Studio.app"
```

For a universal Mac DMG run `zsh scripts/make-universal.sh` on Apple Silicon. For Intel only run `zsh scripts/make-intel-dmg.sh`.

[Windows build guide](Windows/README.md) · [Third-party notices](THIRD_PARTY_NOTICES.md)

Historical internal module names and identifiers are retained for compatibility. Older Goggles3Mac recordings stay in their original folder.

## Contributors

Thanks to **Álvaro ([@alantoad](https://github.com/alantoad))** for his contribution specifically to the version for Intel-based Macs and for reporting a successful test with his DJI Goggles 3.

## License and support

FPV Studio 0.7.4 is licensed under [GNU AGPL v3 only](LICENSE). See [scope, earlier MIT releases and source distribution](LICENSING.md). Mac/Windows FFmpeg is distributed as a separate program under LGPL 2.1 or later, with matching source and license notices. .NET and UI components retain their own licenses.

Independent community project, not affiliated with or endorsed by DJI. DJI and Goggles are trademarks of their respective owners. Always use the goggles as your primary display when flying.

[Report a Multi problem](https://github.com/knpuma/goggle-3-liveview/issues/new?template=multi-error.yml) or [ask for help](https://github.com/knpuma/goggle-3-liveview/issues). Include your app version and language, computer, operating system, goggles firmware and reproduction steps. **Do not post serial numbers or private information.**
