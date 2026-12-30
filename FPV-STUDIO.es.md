# FPV Studio 0.8.2 para Mac y Windows

![Selector de FPV Studio](docs/assets/studio-080-home-es.webp)

Cierra los visores anteriores y descarga el paquete que corresponda a tu equipo.

| Equipo | Archivo en GitHub | Modos |
| --- | --- | --- |
| macOS 14 o posterior | [FPV-Studio-Mac-Universal.dmg](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.8.2/FPV-Studio-Mac-Universal.dmg) | LiveView y Multi en Intel y Apple Silicon, además de SimView en Apple Silicon |
| Windows x64 | [FPV-Studio-Windows-x64.zip](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.8.2/FPV-Studio-Windows-x64.zip) | LiveView y Multi |
| Windows ARM64 | [FPV-Studio-Windows-arm64.zip](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.8.2/FPV-Studio-Windows-arm64.zip) | LiveView y Multi |

**En Mac**, abre el DMG y arrastra FPV Studio a Aplicaciones. Se conserva el identificador de Goggle 3 LiveView. Por el cambio de nombre, Finder puede conservar también el visor anterior. Abre FPV Studio en adelante.

**Windows** · Extrae todo el ZIP en una carpeta nueva y abre **FPV Studio.exe**. Conserva todos los archivos juntos. Elige ES o EN en la aplicación. La versión de Rust funciona sin instalar .NET.

La interfaz, LiveView, Multi y el emisor de SimView están escritos en Rust. Se importan los ajustes compatibles del visor anterior. Comprueba las asignaciones USB al iniciar.

## LiveView y Multi

- **LiveView** recibe una señal DJI. Activa OTG y la vista compartida en las gafas. Conéctalas por USB, elige el dispositivo y pulsa **Conectar**.
- **Multi** admite cuatro señales independientes. Combina DJI, Walksnail por RTSP y capturadoras UVC compatibles con HDMI o AV. Conecta las capturadoras de una en una para identificarlas. Si varias comparten un bus USB saturado, reparte las conexiones entre controladores. En Windows, la configuración inicial del adaptador DJI puede solicitar permisos de administrador.
- Para destacar a un piloto, pulsa su imagen o las teclas **1–4**. Las demás señales permanecen a la derecha. Vuelve al mosaico con **Esc**. La grabación del mosaico mantiene el 2×2.
- Edita los nombres de los pilotos durante la carrera. **Pilotos** permite guardar perfiles con nombres, colores y posiciones. Revisa las asignaciones USB al iniciar una sesión.
- En **OBS**, elige una fuente y los rótulos visibles. **Solo imagen** oculta los elementos de FPV Studio. El OSD que ya venía en la señal permanece visible. Abre la salida y captura la ventana **FPV Studio · OBS** en OBS.
- **Tiempos** abre la clasificación en directo. El primer paso inicia el reloj y los siguientes cierran vueltas. Marca los pasos con **Vuelta**, con Opción + 1–4 en Mac o con Mayús + 1–4 en Windows. También puedes conectar RotorHazard o FPVTrackside en una red privada. Exporta el informe antes de salir.
- Elige H.264 o H.265 en **Vídeo** antes de grabar. La disponibilidad de cada codificador depende del equipo. Las capturas y grabaciones se guardan en la carpeta **Goggle 3 LiveView** de Películas o Vídeos. El diagnóstico sintético mide los codificadores. Antes del evento prueba todas las entradas y la emisión real de OBS durante al menos 30 minutos.

## Multi · Cuatro entradas de vídeo

Cada ventana acepta su propia señal. Puedes mezclar dos DJI, una Walksnail y una analógica, o usar cualquier otra combinación de hasta cuatro entradas independientes.

| Señal | Conexión al ordenador | Fuente en Multi |
| --- | --- | --- |
| DJI Goggles 3 | Cable USB de datos, OTG y vista compartida | DJI |
| Walksnail Goggles X con vídeo Wi-Fi | Red de las gafas, RTSP H.264 sobre TCP | Walksnail · RTSP |
| Walksnail Avatar Goggles X o Avatar VRX | HDMI OUT a una capturadora HDMI a USB compatible con UVC | UVC |
| Walksnail Avatar originales con salida de monitor USB-C | Adaptador USB-C a HDMI y capturadora HDMI a USB | UVC |
| Receptor con vídeo USB UVC, como el Ascent VRX Pro con UVC activado | USB directo | UVC |
| Receptor analógico con salida AV | Vídeo compuesto (CVBS) a una capturadora UVC compatible con PAL o NTSC | UVC |

Comprueba el modelo de Walksnail antes de conectar. Las Avatar Goggles L carecen de salida HDMI. El Ascent VRX Pro recibe transmisores Ascent y es incompatible con los Avatar. La aplicación recibe la imagen que entrega cada dispositivo. No sintoniza las frecuencias de radio. La compatibilidad con los modelos de la tabla requiere validación con el equipo físico.

**Capturadoras HDMI y AV/CVBS.** Usa una capturadora UVC que admita la señal de origen. El Mac debe verla como cámara externa en AVFoundation. En Windows, Media Foundation necesita un modo progresivo convertible a RGB32. Comprueba la resolución y frecuencia HDMI o la norma PAL/NTSC de la entrada compuesta. Los dispositivos que solo funcionan dentro del software del fabricante pueden quedar fuera. Para cuatro señales simultáneas hacen falta cuatro entradas independientes y ancho de banda suficiente.

### Walksnail Goggles X por Wi-Fi

1. Activa la emisión Wi-Fi de las gafas. Conecta el ordenador a su red y cierra otros visores, incluido el del móvil.
2. Selecciona **Walksnail · RTSP** en la entrada del piloto. Comprueba el adaptador, la IPv4 privada, el puerto y la ruta que admite el firmware de las gafas. Por ejemplo, si el vídeo se ofrece en `rtsp://192.168.42.1:554/live.ch01`, introduce `/live.ch01` como ruta. Pulsa **Asignar** y después **Conectar**.
3. Para recibir varias gafas con la misma dirección, conecta un adaptador Wi-Fi independiente a cada red y selecciona el correspondiente en cada canal. Comprueba los pilotos de uno en uno. Para retransmitir por Internet, reserva otra conexión, por ejemplo Ethernet.
4. Si el ordenador carece de suficientes adaptadores, usa un router por gafa que reenvíe el puerto TCP de vídeo a una IP o puerto distinto en una LAN privada. Elige el adaptador de esa LAN e introduce el destino de cada router. Mantén el vídeo dentro de la red local.

Esta entrada experimental requiere RTSP H.264 por TCP. Prueba cada señal antes de emitir.

### Router · varios pilotos

Esta opción requiere una red privada que ya entregue una señal independiente por gafa en una misma IPv4 y en puertos TCP consecutivos. FPV Studio asigna las entradas dentro de Multi. La configuración de radio y el reenvío del vídeo se hacen en el router. La posibilidad de recibir varias redes Wi-Fi simultáneamente depende de las radios, los canales y el firmware.

Elige **Walksnail · RTSP** en el primer canal libre. Configura la dirección del router, el primer puerto y el número de pilotos. Para cuatro pilotos y el puerto inicial 8551 se asignan los puertos 8551 a 8554. Revisa los canales, pulsa **Asignar** y conecta las señales.

### Portátil, USB y emisión con OBS

Estos requisitos son orientativos para **Multi con cuatro pilotos y una emisión de OBS a 1080p y 30 fps**. Usa la columna **Recomendado** si también vas a grabar las cuatro señales a la vez. El rendimiento depende de las entradas, los controladores y las escenas de OBS.

| Mac | Mínimo | Recomendado |
| --- | --- | --- |
| Sistema | macOS 14 | macOS 15+ |
| Procesador | Apple M1 | Apple M1 Pro, M2 Pro o M3 |
| Memoria | 16 GB | 16–24 GB |
| Entrada H.264 | VideoToolbox | VideoToolbox |
| H.264 · OBS | Apple VT | Apple VT |
| SSD | 256 GB | 512 GB |
| Refrigeración | Pasiva | Activa |
| Subida | 15 Mb/s | 30 Mb/s |

LiveView y Multi también funcionan en Mac Intel con macOS 14 o posterior. SimView requiere Apple Silicon.

| Windows | Mínimo | Recomendado |
| --- | --- | --- |
| Sistema | Windows 11 x64 | Windows 11 x64 |
| Procesador | Intel Core i5-11400H | Intel Core i5-12500H |
| RAM | 16 GB | 32 GB |
| Gráfica | Intel UHD integrada | NVIDIA GeForce RTX 3060 |
| Entrada H.264 | D3D11VA | D3D11VA |
| H.264 · OBS | Intel Quick Sync | NVIDIA NVENC |
| SSD | 256 GB | 512 GB NVMe |
| Subida | 15 Mb/s | 30 Mb/s |

Los procesadores indicados son ejemplos para Windows x64. Para equipos Windows 11 con procesador ARM, descarga la versión ARM64.

Para grabar las cuatro señales y el mosaico en H.264 con calidad equilibrada, reserva unos **27 GB por hora** de espacio libre. Las cuatro señales ocupan unos 21,6 GB y el mosaico añade 5,4 GB.

**H.264 en directo** · LiveView y Multi intentan usar VideoToolbox en Mac o Direct3D 11 Video Acceleration (D3D11VA) en Windows. Si el equipo no ofrece aceleración compatible, la CPU puede asumir la decodificación. Si aparecen cortes, desactiva **Aceleración H.264** en Vídeo y vuelve a conectar la señal. El ajuste no afecta a las capturadoras UVC ni al códec elegido para grabar.

- **Cuatro DJI.** El ordenador decodifica cuatro señales H.264. Usa Ethernet, conecta el portátil a la corriente, deja libres las rejillas de ventilación y selecciona codificación H.264 por hardware en OBS.
- **Cuatro analógicas.** A 720 × 576, 25 FPS y 16 bits por píxel (YUY2), cada capturadora requiere 166 Mb/s. Cuatro suman 664 Mb/s antes de la sobrecarga del bus. Si todas funcionan en USB 2.0, un hub USB 3 conectado por un único enlace USB 2.0 para esos dispositivos sigue limitado a 480 Mb/s. Utiliza buses independientes o comprueba el uso real de MJPEG. El número de conectores físicos no indica cuántos buses hay.
- **Prueba de carrera.** Conecta las entradas de una en una. Comprueba los cuatro pilotos en movimiento y captura en OBS la ventana de salida de FPV Studio. Prueba la emisión durante al menos 30 minutos con las grabaciones previstas. Revisa el informe de sesión, las estadísticas de OBS y cada MP4. Compara los resultados con la misma carga de fondo y los mismos ajustes de energía y grabación.

## Vídeo y grabación

Elige el códec y el perfil en **Vídeo** antes de iniciar la grabación. Cada MP4 se guarda a 1920 × 1080 sin audio. Estas son las tasas objetivo por archivo.

| Calidad | H.264 / AVC | H.265 / HEVC |
| --- | --- | --- |
| Ahorro de espacio | 6 Mb/s | 4 Mb/s |
| Equilibrada | 12 Mb/s | 8 Mb/s |
| Alta calidad | 24 Mb/s | 16 Mb/s |

Si HEVC falla, prueba H.264. La grabación automática se inicia con la primera imagen. La vista previa de LiveView y Multi se actualiza al recibir imágenes. En el modo normal puede recuperar un fotograma pendiente tras una pausa breve. Con baja latencia da prioridad a la imagen más reciente. Vuelve a conectar la señal para aplicar también el cambio al decodificador. Las entradas UVC admiten capturas PNG, grabación y mosaico.

![Salida OBS con señales simuladas](docs/assets/studio-080-obs-es.webp)

## Tiempos y retransmisión

En **OBS** puedes elegir el mosaico, fijar un piloto o seguir el visor. Al destacar un piloto en Multi, los otros tres quedan en vertical a la derecha. Si cierras el panel de controles, la salida sigue abierta. Los rótulos del programa no afectan a las grabaciones individuales.

- **Cronometraje.** Conecta primero las cámaras y después el cronómetro. Usa la IPv4 privada del equipo en la red local de confianza o 127.0.0.1 en el mismo ordenador. Las consultas son HTTP de solo lectura y no envían imágenes, credenciales ni nombres. El programa consulta aproximadamente cada segundo y calcula los intervalos con las marcas de origen. Se ignoran los pasos anteriores al conectar. Para cambiar de manga o corregir los tiempos, detén la lectura y vuelve a conectar. Evita combinar marcas manuales y externas en la misma manga.
- **RotorHazard.** Selecciona un puesto distinto por piloto. Puerto habitual 5000. La lectura en directo requiere que el servidor entregue los pasos en `/api/race/current`. Si esa ruta falla, consulta una manga guardada con su ID y ronda. La consulta muestra los intervalos sin cambiar la sesión.
- **FPVTrackside.** Selecciona una carrera en una versión con API REST v1 y activa el servidor HTTP. Puerto habitual 8080. Usa nombres idénticos y únicos en ambos programas. La lectura utiliza `/api/v1/races/current`. Si el organizador utiliza LapRF, los datos llegan a través de FPVTrackside. Esta versión no controla directamente el dispositivo.
- **Vídeo.** Activa la repetición antes de conectar las DJI. Guarda hasta 30 segundos por canal en MP4 H.264 sin recomprimir, desde un fotograma clave completo. El búfer está limitado a unos 60 MiB por piloto. La duración puede ser menor según la señal. Para sesiones largas divide el MP4 cada 5 o 10 minutos. Si la sesión se interrumpe, los segmentos ya cerrados permanecen guardados.

## SimView

Disponible en Mac con Apple Silicon. **Prueba local** comprueba la codificación y la reproducción en el propio Mac. Para enviar vídeo a las gafas necesitas el receptor Eyepiece activo y conexión USB. Si todavía no está preparado, revisa las indicaciones del asistente original antes de continuar. La instalación del receptor modifica las gafas. Elige la ventana del simulador o la pantalla completa y concede permiso de grabación de pantalla a FPV Studio cuando macOS lo solicite.

## Actualización

En Inicio, pulsa **Actualizar**. Si GitHub ofrece una versión compatible, confirma la descarga. El archivo se guarda en Descargas tras verificar el SHA-256. Cierra la aplicación antes de sustituirla. En Windows extrae todos los archivos del ZIP juntos.

[Compilación en Rust](Studio/packaging/README.md) · [Licencias y componentes](Studio/packaging/THIRD_PARTY_NOTICES.md)
