<p align="center"><img src="docs/assets/studio-icon.webp" width="104" alt="FPV Studio"></p>

# FPV Studio 0.8.4

[**Español**](#español) · [**English**](#english) · [GitHub Releases](https://github.com/knpuma/goggle-3-liveview/releases/tag/v0.8.4) · [SHA-256](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.8.4/SHA256SUMS.txt)

| Sistema · Platform | Descarga · Download |
| --- | --- |
| macOS 14+ · Apple Silicon / Intel | [**Mac Universal · DMG**](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.8.4/FPV-Studio-Mac-Universal.dmg) |
| Windows 11 · Intel / AMD | [**Windows x64 · ZIP**](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.8.4/FPV-Studio-Windows-x64.zip) |
| Windows 11 · ARM | [**Windows ARM64 · ZIP**](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.8.4/FPV-Studio-Windows-arm64.zip) |

## Español

**FPV Studio 0.8.4** selecciona el método de grabación por piloto. **Automático** guarda el H.264 original de las DJI compatibles y usa H.264 recodificado para el resto. En Multi, **Grabar todo** inicia las pistas con señal y el mosaico con un reloj común. Rendimiento muestra el método y el tiempo de grabación disponible estimado.

- **LiveView** muestra una señal de DJI Goggles 3 por USB. Guarda capturas PNG y vídeos MP4 en H.264 o H.265 si el equipo admite HEVC.
- **Multi** combina hasta cuatro pilotos. Mezcla DJI por USB, vídeo HDMI o analógico AV/CVBS mediante capturadoras UVC y Walksnail Goggles X por RTSP experimental. Edita nombres, registra vueltas y graba las cuatro señales y el mosaico. En OBS puedes mostrar solo la imagen, los nombres o los datos de carrera.
- **SimView** envía una ventana del simulador o la pantalla del Mac a las gafas. La prueba local funciona sin gafas. Para la primera configuración, el asistente de SimView 0.3.3 instala el receptor y modifica las gafas. SimView está desactivado en Mac Intel y Windows.

[Web en español](https://knpuma.github.io/goggle-3-liveview/es.html) · [Guía de Mac y Windows](FPV-STUDIO.es.md) · [Windows y USB](Windows/LEEME.md) · [Guía rápida](Studio/GUIA.md)

![Inicio de FPV Studio en español](docs/assets/studio-080-home-es.webp)

### Instalación y actualización

En FPV Studio 0.8.2, 0.8.1, 0.8.0 o 0.7.4, pulsa **Inicio → Actualizar**, confirma la descarga y espera a que se verifique el SHA-256. Cierra la aplicación antes de sustituirla. Si vienes de los visores independientes, instala FPV Studio manualmente una vez.

- **Mac** · Abre el DMG y arrastra FPV Studio a Aplicaciones. La firma es local y la aplicación carece de notarización de Apple.
- **Windows** · Extrae todo el ZIP en una carpeta nueva y abre **FPV Studio.exe**. Conserva los archivos juntos. El paquete funciona sin instalar .NET ni Rust.

Las grabaciones se conservan en **Goggle 3 LiveView**, dentro de Películas en Mac o Vídeos en Windows. La aplicación importa los ajustes compatibles. Revisa las asignaciones USB al iniciar.

### Prueba con gafas reales

1. Enciende las DJI Goggles 3, conecta un cable USB de datos y activa **Configuración → Acerca de → Conexión por cable OTG**. Empuja el botón 5D hacia atrás y activa la vista compartida con un dispositivo móvil. El vídeo llega al ordenador por USB.
2. En **Multi**, conecta cada fuente por separado y confirma la imagen de cada piloto. Pulsa **1–4** para destacar un piloto y **Esc** para volver al mosaico. El MP4 del mosaico mantiene el 2×2.
3. En **OBS**, elige **Solo imagen** y pulsa **Abrir salida**. Captura la ventana **FPV Studio · OBS** en OBS. El OSD que ya viene en la señal seguirá visible.
4. Prueba las grabaciones y la emisión durante al menos 30 minutos. Guarda el informe de sesión y revisa los vídeos antes de la carrera.

![Multi con cuatro señales simuladas y un piloto destacado](docs/assets/studio-080-multi-es.webp)

### Rendimiento con cuatro pilotos

Se probaron cuatro entradas H.264 simuladas a 1080p y 30 fps en Mac, Windows x64 y Windows 11 ARM64. Se grabaron cuatro pistas individuales y el mosaico. En Mac también se abrió la ventana de salida para OBS. Las pruebas no incluyeron una emisión por internet, gafas reales, capturadoras USB ni una GPU física de Windows.

Medianas de CPU y RAM en tres pasadas por modo en cada máquina virtual, sin GPU física. La CPU se expresa como porcentaje del equipo completo. Cada fila compara los tres modos en el mismo equipo.

| Windows · CPU y RAM | 0.8.3 normal | 0.8.3 directa | 0.8.4 automática |
| --- | ---: | ---: | ---: |
| [Windows Server 2025 · Xeon](https://github.com/knpuma/goggle-3-liveview/actions/runs/52791127689) | 93,1 % · 1339 MiB | 62,8 % · 455 MiB | 62,4 % · 444 MiB |
| [Windows Server 2022 · EPYC 9V74](https://github.com/knpuma/goggle-3-liveview/actions/runs/52791759436/attempts/1) | 99,5 % · 1212 MiB | 39,8 % · 427 MiB | 40,6 % · 434 MiB |
| [Windows Server 2022 · EPYC 7763](https://github.com/knpuma/goggle-3-liveview/actions/runs/52791759436/attempts/2) | 98,7 % · 1205 MiB | 35,1 % · 460 MiB | 37,1 % · 466 MiB |
| [Windows 11 ARM64 · Cobalt](https://github.com/knpuma/goggle-3-liveview/actions/runs/52793282218) | 98,6 % · 1384 MiB | 37,5 % · 459 MiB | 37,1 % · 480 MiB |

En estas pruebas, la mayor parte del ahorro en Windows se debió a copiar el H.264 original en lugar de recodificarlo. La 0.8.4 elige la copia en señales DJI compatibles. En el Mac M3, la copia directa de la 0.8.3 consumió menos CPU y memoria que el modo automático. Con la pregrabación, el desfase inicial medido en el Mac pasó de 32 fotogramas a 0–1.

En una prueba adicional con [Windows Server 2022](https://github.com/knpuma/goggle-3-liveview/actions/runs/52791759436/attempts/1) en el EPYC 9V74, una pista usó el respaldo H.264 al iniciar la grabación entre fotogramas clave. La prueba se detuvo porque esperaba cuatro copias directas. Comprueba el método de cada piloto en Rendimiento antes de una carrera. La repetición en otro equipo con la misma versión de Windows pasó con copia directa en las cuatro pistas.

[Comunica cualquier problema](https://github.com/knpuma/goggle-3-liveview/issues/new/choose) indicando versión, sistema, equipo, entradas, número de pilotos y pasos para reproducirlo. **Omite números de serie y datos privados.**

### Requisitos orientativos para Multi y OBS

Estos requisitos son orientativos para **Multi con cuatro pilotos y una emisión de OBS a 1080p y 30 fps**. Usa la columna **Recomendado** si también vas a grabar las cuatro señales a la vez. El rendimiento depende de las entradas, los controladores y las escenas de OBS.

| Equipo | Mínimo para emitir | Recomendado para emitir y grabar |
| --- | --- | --- |
| **Mac** | macOS 14 · Apple M1 · 16 GB · SSD 256 GB · refrigeración pasiva | macOS 15+ · Apple M1 Pro, M2 Pro o M3 · 16–24 GB · SSD 512 GB · refrigeración activa |
| Mac · H.264 | VideoToolbox · OBS con Apple VT | VideoToolbox · OBS con Apple VT |
| **Windows 11 x64** | Intel Core i5-11400H · Intel UHD integrada · 16 GB · SSD 256 GB | Intel Core i5-12500H · NVIDIA GeForce RTX 3060 · 32 GB · SSD 512 GB NVMe |
| Windows · H.264 | D3D11VA · OBS con Intel Quick Sync | D3D11VA · OBS con NVIDIA NVENC |
| Subida estable | 15 Mb/s | 30 Mb/s |

Para grabar las cuatro señales y el mosaico en H.264 con calidad equilibrada, reserva unos **27 GB por hora** de espacio libre. [Conexión USB y prueba de 30 minutos](FPV-STUDIO.es.md#portátil-usb-y-emisión-con-obs).

### Código, licencia y créditos

Consulta el [proyecto Rust](Studio/README.md), las [instrucciones de compilación](Studio/packaging/README.md), la [licencia AGPL v3](LICENSE), su [alcance](LICENSING.md) y los [avisos de terceros](Studio/packaging/THIRD_PARTY_NOTICES.md). FFmpeg y el asistente de configuración del receptor conservan sus licencias.

Gracias a **Álvaro ([@alantoad](https://github.com/alantoad))** por su contribución a la versión para Mac Intel. Proyecto independiente sin afiliación ni respaldo de DJI. [Manual oficial de DJI Goggles 3](https://dl.djicdn.com/downloads/DJI_Goggles_3/DJI_Goggles_3_User_Manual_EN.pdf).

## English

**FPV Studio 0.8.4** chooses a recording method for each pilot. **Automatic** copies the original H.264 stream from compatible DJI goggles and encodes other feeds in H.264. In Multi, **Record all** starts live tracks and the grid on a common clock. Performance shows the recording method and estimated recording time remaining.

- **LiveView** displays one pair of DJI Goggles 3 over USB. Save PNG snapshots and H.264 or H.265 MP4 recordings on systems with a compatible encoder.
- **Multi** combines up to four pilots. Mix DJI USB feeds, HDMI or analog AV/CVBS through UVC capture devices and experimental Walksnail Goggles X RTSP feeds. Edit names, time laps and record the four feeds and mosaic. Choose clean video, names or racing data for OBS.
- **SimView** sends a simulator window or the Mac screen to your goggles. Local testing works without goggles. First-time setup uses the SimView 0.3.3 helper to install the receiver and modifies the goggles. SimView is disabled on Intel Macs and Windows.

[English website](https://knpuma.github.io/goggle-3-liveview/) · [Mac and Windows guide](FPV-STUDIO.md) · [Windows and USB](Windows/README.md) · [Quick start](Studio/GUIDE.md)

![FPV Studio Home in English](docs/assets/studio-080-home-en.webp)

### Install or update

In FPV Studio 0.8.2, 0.8.1, 0.8.0 or 0.7.4, select **Home → Update**, confirm the download and wait for SHA-256 verification. Quit before replacing the app. If you have a standalone viewer, install FPV Studio manually once.

- **Mac** · Open the DMG and drag FPV Studio to Applications. The app is ad hoc signed and has not been notarized by Apple.
- **Windows** · Extract the entire ZIP into a new folder and open **FPV Studio.exe**. Keep the files together. No .NET or Rust installation is needed.

Recordings remain in **Goggle 3 LiveView** under Movies on Mac or Videos on Windows. The app imports compatible settings. Check USB assignments at startup.

### Testing with real goggles

1. Power on the DJI Goggles 3, connect a USB data cable and enable **Settings → About → OTG Wired Connection**. Push the 5D button backward and enable LiveView sharing to a mobile device. The computer receives video over USB.
2. In **Multi**, connect one input at a time and confirm each pilot’s feed. Press **1–4** to spotlight a pilot and **Esc** to return to the grid. The recorded mosaic keeps its 2×2 layout.
3. Under **OBS**, choose **Clean video** and select **Open output**. Capture the **FPV Studio · OBS** window in OBS. Embedded camera OSD stays visible.
4. Rehearse your broadcast and recording setup for at least 30 minutes. Save the session report and check the videos before the race.

![Multi showing four simulated feeds and a featured pilot](docs/assets/studio-080-multi-en.webp)

### Four-pilot performance

Tests on Mac, Windows x64 and Windows 11 ARM64 used four simulated H.264 inputs at 1080p30. The tests recorded four pilot tracks and the grid. The Mac tests also opened the OBS output window. The tests did not include an internet broadcast, physical goggles, USB capture devices or a physical Windows GPU.

Median CPU and RAM over three runs per mode on each virtual machine without a physical GPU. CPU is shown as a percentage of the entire machine. Compare modes within each row.

| Windows · CPU and RAM | 0.8.3 standard | 0.8.3 direct | 0.8.4 automatic |
| --- | ---: | ---: | ---: |
| [Windows Server 2025 · Xeon](https://github.com/knpuma/goggle-3-liveview/actions/runs/52791127689) | 93.1% · 1339 MiB | 62.8% · 455 MiB | 62.4% · 444 MiB |
| [Windows Server 2022 · EPYC 9V74](https://github.com/knpuma/goggle-3-liveview/actions/runs/52791759436/attempts/1) | 99.5% · 1212 MiB | 39.8% · 427 MiB | 40.6% · 434 MiB |
| [Windows Server 2022 · EPYC 7763](https://github.com/knpuma/goggle-3-liveview/actions/runs/52791759436/attempts/2) | 98.7% · 1205 MiB | 35.1% · 460 MiB | 37.1% · 466 MiB |
| [Windows 11 ARM64 · Cobalt](https://github.com/knpuma/goggle-3-liveview/actions/runs/52793282218) | 98.6% · 1384 MiB | 37.5% · 459 MiB | 37.1% · 480 MiB |

Most of the Windows savings came from copying the original H.264 stream instead of encoding it again. Version 0.8.4 selects direct copy for compatible DJI feeds. On the Mac M3, 0.8.3 direct copy used less CPU and memory than Automatic. With pre-roll, the measured start offset on Mac fell from 32 frames to 0–1.

In an additional [Windows Server 2022](https://github.com/knpuma/goggle-3-liveview/actions/runs/52791759436/attempts/1) test on the EPYC 9V74, one track used the H.264 fallback when recording started between keyframes. The test stopped because it expected four direct copies. Check the recording method for each pilot in Performance before a race. A repeat on another machine running the same Windows version passed with direct copy on all four tracks.

[Report an issue](https://github.com/knpuma/goggle-3-liveview/issues/new/choose) with your version, operating system, computer, inputs, pilot count and steps to reproduce it. **Omit serial numbers and personal information.**

### Suggested hardware for Multi and OBS

These estimates assume **four pilots in Multi and one OBS stream at 1080p and 30 fps**. Use the **Recommended** column if you also plan to record all four feeds at once. Performance depends on your inputs, drivers and OBS scenes.

| Platform | Minimum for streaming | Recommended for streaming and recording |
| --- | --- | --- |
| **Mac** | macOS 14 · Apple M1 · 16 GB · SSD 256 GB · passive cooling | macOS 15+ · Apple M1 Pro, M2 Pro or M3 · 16–24 GB · SSD 512 GB · active cooling |
| Mac · H.264 | VideoToolbox · Apple VT in OBS | VideoToolbox · Apple VT in OBS |
| **Windows 11 x64** | Intel Core i5-11400H · Integrated Intel UHD · 16 GB · SSD 256 GB | Intel Core i5-12500H · NVIDIA GeForce RTX 3060 · 32 GB · SSD 512 GB NVMe |
| Windows · H.264 | D3D11VA · Intel Quick Sync in OBS | D3D11VA · NVIDIA NVENC in OBS |
| Stable upload | 15 Mb/s | 30 Mb/s |

Allow about **27 GB per hour** of free space to record all four feeds and the mosaic at balanced H.264 quality. [USB setup and 30-minute test](FPV-STUDIO.md#laptop-usb-and-obs-performance).

### Source, license and credits

See the [Rust project](Studio/README.md), [build instructions](Studio/packaging/README.md), [AGPL v3 license](LICENSE), [license scope](LICENSING.md) and [third-party notices](Studio/packaging/THIRD_PARTY_NOTICES.md). FFmpeg and the receiver setup helper retain their own licenses.

Thanks to **Álvaro ([@alantoad](https://github.com/alantoad))** for contributing to the Intel Mac version. This is an independent community project without affiliation with or endorsement by DJI. [Official DJI Goggles 3 manual](https://dl.djicdn.com/downloads/DJI_Goggles_3/DJI_Goggles_3_User_Manual_EN.pdf).
