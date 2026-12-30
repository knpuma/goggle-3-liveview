# FPV Studio 0.8.5 para Windows

[English](README.md) · [Guía visual de conexión](https://knpuma.github.io/goggle-3-liveview/es.html#configurar) · [Versiones oficiales](https://github.com/knpuma/goggle-3-liveview/releases)

FPV Studio reúne **LiveView** y **Multi**. La tarjeta de SimView aparece desactivada en Windows. SimView requiere un Mac con Apple Silicon.

**LiveView** · Elige una señal DJI por USB, vídeo analógico AV/CVBS o HDMI de Walksnail con una capturadora UVC, o Walksnail Goggles X por RTSP experimental. Pulsa **Conectar**. La selección de LiveView conserva las asignaciones de Multi.

## Equipo para cuatro pilotos · 0.8.5

Estos requisitos son orientativos para **Multi con cuatro pilotos y una emisión de OBS a 1080p y 30 fps**. Usa la columna **Recomendado** si también vas a grabar las cuatro señales a la vez. El rendimiento depende de las entradas, los controladores y las escenas de OBS.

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

Para grabar las cuatro señales y el mosaico en H.264 con calidad equilibrada, reserva unos **27 GB por hora** de espacio libre.

Usa Ethernet y activa la codificación H.264 por hardware en OBS. Comprueba que cada capturadora USB aparezca por separado y que las cuatro tengan suficiente ancho de banda. Antes del evento, prueba las escenas y grabaciones durante al menos 30 minutos. Revisa las estadísticas de OBS y reproduce los archivos.

**H.264 en directo** · LiveView y Multi intentan usar Direct3D 11 Video Acceleration (D3D11VA). Si el equipo no ofrece aceleración compatible, la CPU puede asumir la decodificación. Si aparecen cortes, desactiva **Aceleración H.264** en Vídeo y vuelve a conectar la señal. El ajuste no afecta a las capturadoras UVC ni al códec elegido para grabar.

### Grabación automática y diagnóstico

En las señales DJI compatibles, FPV Studio escribe el H.264 original directamente en el MP4. Con cuatro pilotos puede prescindir de cuatro procesos auxiliares. Si el formato requiere el método anterior, lo selecciona automáticamente. Si la copia falla, solo cambia a codificación H.264 la pista afectada.

1. **Vídeo → Automático** es la opción predeterminada. Se mantiene una selección anterior de H.265. Para controlar la calidad de todas las pistas, elige H.264 o H.265 antes de grabar. El inicio de grabación al recibir vídeo es un ajuste independiente.
2. En Multi, **Grabar todo** inicia los pilotos con señal y el mosaico con un reloj común. **Grabar pilotos** inicia solo las pistas individuales. Puedes detenerlas con **Parar todo**. La latencia de cada entrada puede variar. El reloj común no sincroniza físicamente las cámaras.
3. **Copia** conserva el H.264 original de las DJI por USB. La aplicación busca un fotograma clave en los últimos tres segundos de vídeo comprimido y ajusta el inicio visible del MP4 al momento de pulsar REC. No añade tres segundos de vídeo visible. Los cortes de 5 o 10 minutos se ajustan a fotogramas clave. La frecuencia se lee de la señal o se estima a partir de las imágenes recibidas.
4. **Respaldo** indica que la aplicación ha pasado a codificar en H.264. Si no hay un fotograma clave o una frecuencia fiable, el modo automático puede usar este método desde el principio. Si falla la copia en directo y sigue llegando vídeo, la grabación continúa en otro MP4. Puede quedar un hueco durante el cambio. Las capturadoras UVC, las entradas RTSP y el mosaico se codifican según el perfil.
5. Comprueba en **Rendimiento** el tiempo restante y el consumo de disco. La estimación utiliza las tasas medidas y, cuando faltan, las del perfil. Reserva 1 GiB de margen. El tamaño de las copias depende de la señal de origen.
6. Abre **Rendimiento** antes de emitir. Se comprueban las entradas asignadas cada segundo. Una señal figura como estable tras cinco comprobaciones consecutivas sin cortes ni omisiones detectadas. Verifica también los fps de cada piloto. La CPU se expresa sobre la capacidad del equipo. CPU y RAM incluyen los procesos de vídeo de la app. La GPU refleja la actividad global y «—» indica que no hay datos. Estos indicadores se quedan fuera de la salida para OBS.
7. Con las entradas desconectadas, **Probar grabación** en Multi comprueba los cuatro codificadores y el mosaico con señales simuladas. El panel indica el último codificador detectado. **HW** significa que se ha confirmado la ruta de hardware y **Auto** que el sistema decide. Haz una prueba completa con tu equipo y OBS antes de la carrera.

Windows comprueba si el decodificador puede procesar H.264 con D3D11VA y usa la CPU si la comprobación falla. Para grabar, Media Foundation busca un codificador compatible con el códec y el adaptador. Puede usar los motores de NVIDIA, Intel o AMD que el controlador exponga a Windows. D3D11 permite componer el mosaico y entregar texturas al codificador cuando ambos lo admiten. La compatibilidad con NVENC, Quick Sync o AMF en otra aplicación no garantiza que el controlador ofrezca la misma ruta a Media Foundation.

## Primera instalación

Los visores anteriores requieren una primera descarga manual. Consulta **Configuración → Sistema → Acerca de → Tipo de sistema** y descarga el paquete que corresponda a tu equipo.

| Equipo | Archivo en GitHub |
| --- | --- |
| Intel o AMD, x64 | [FPV-Studio-Windows-x64.zip](https://github.com/knpuma/goggle-3-liveview/releases/latest/download/FPV-Studio-Windows-x64.zip) |
| Windows en ARM64 | [FPV-Studio-Windows-arm64.zip](https://github.com/knpuma/goggle-3-liveview/releases/latest/download/FPV-Studio-Windows-arm64.zip) |

**Windows** · Extrae todo el ZIP en una carpeta nueva y abre **FPV Studio.exe**. Conserva todos los archivos juntos. Elige ES o EN en la aplicación. La versión de Rust funciona sin instalar .NET.

## Conectar las gafas DJI

1. Enciende cada par de DJI Goggles 3 y conéctalo al PC con un cable USB de datos.
2. En las gafas, activa **Configuración → Acerca de → Conexión por cable OTG**. Empuja el botón 5D hacia atrás y activa la opción de compartir la vista en directo con el dispositivo móvil por Wi-Fi. El PC recibe el vídeo por USB y puede seguir conectado a su red Wi-Fi habitual.
3. Si no tienes un dron vinculado, activa **Grabación de la vista de cámara** en **Configuración → Cámara → Configuración avanzada de la cámara** para ver la pantalla de las gafas.
4. Abre **LiveView** para ver un canal o **Multi** para el mosaico de 2×2. Asigna un USB distinto a cada canal, escribe el nombre de cada piloto y pulsa **Conectar** o **Conectar todas**. Windows puede pedir permiso de administrador para configurar el adaptador USB de las gafas seleccionadas.

Usa las gafas como pantalla principal durante el vuelo. Si falta imagen, desconecta el canal afectado, reinicia la vista compartida en las gafas y vuelve a conectar. Si falta un adaptador DJI, revisa el cable de datos y el adaptador de red RNDIS de Microsoft en el Administrador de dispositivos. Conserva el controlador RNDIS.

## Sesión de Multi

- **Multi** admite cuatro señales independientes. Combina DJI, Walksnail por RTSP y capturadoras UVC compatibles con HDMI o AV. Conecta las capturadoras de una en una para identificarlas. Si varias comparten un bus USB saturado, reparte las conexiones entre controladores. En Windows, la configuración inicial del adaptador DJI puede solicitar permisos de administrador.
- Para destacar a un piloto, pulsa su imagen o las teclas **1–4**. Las demás señales permanecen a la derecha. Vuelve al mosaico con **Esc**. La grabación del mosaico mantiene el 2×2.
- Edita los nombres de los pilotos durante la carrera. **Pilotos** permite guardar perfiles con nombres, colores y posiciones. Revisa las asignaciones USB al iniciar una sesión.
- En **OBS**, elige una fuente y los rótulos visibles. **Solo imagen** oculta los elementos de FPV Studio. El OSD que ya venía en la señal permanece visible. Abre la salida y captura la ventana **FPV Studio · OBS** en OBS.
- **Tiempos** abre la clasificación en directo. El primer paso inicia el reloj y los siguientes cierran vueltas. Marca los pasos con **Vuelta**, con Opción + 1–4 en Mac o con Mayús + 1–4 en Windows. También puedes conectar RotorHazard o FPVTrackside en una red privada. Exporta el informe antes de salir.
- Elige Automático, H.264 o H.265 en **Vídeo** antes de grabar. La disponibilidad de cada codificador depende del equipo. Las capturas y grabaciones se guardan en la carpeta **Goggle 3 LiveView** de Películas o Vídeos. El diagnóstico sintético mide los codificadores. Antes del evento prueba todas las entradas y la emisión real de OBS durante al menos 30 minutos.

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

### Cuatro capturadoras y emisión con OBS

- Cuatro entradas PAL de 720 × 576 a 25 FPS en [YUY2 de 16 bits por píxel](https://learn.microsoft.com/es-es/windows/win32/medfound/recommended-8-bit-yuv-formats-for-video-rendering) suman unos **664 Mb/s** solo de vídeo. Un enlace [USB 2.0 de alta velocidad](https://www.usb.org/node/214) tiene un máximo teórico de 480 Mb/s.
- Reparte las capturadoras entre buses o controladores USB independientes. Varios puertos pueden compartir el mismo enlace. Un concentrador alimentado ayuda con la corriente, pero no amplía el ancho de banda. Para reducir el tráfico elige capturadoras que ofrezcan MJPEG compatible con Windows en la resolución y frecuencia que necesitas.
- En OBS empieza con **1920 × 1080 a 30 FPS** y [codificación por hardware](https://obsproject.com/kb/hardware-encoding) si tu GPU la admite. Prueba las cuatro señales junto con las grabaciones previstas. Revisa las estadísticas de OBS y los fotogramas omitidos en el informe de sesión.

### Walksnail Goggles X por Wi-Fi

1. Activa la emisión Wi-Fi de las gafas. Conecta el ordenador a su red y cierra otros visores, incluido el del móvil.
2. Selecciona **Walksnail · RTSP** en la entrada del piloto. Comprueba el adaptador, la IPv4 privada, el puerto y la ruta que admite el firmware de las gafas. Por ejemplo, si el vídeo se ofrece en `rtsp://192.168.42.1:554/live.ch01`, introduce `/live.ch01` como ruta. Pulsa **Asignar** y después **Conectar**.
3. Para recibir varias gafas con la misma dirección, conecta un adaptador Wi-Fi independiente a cada red y selecciona el correspondiente en cada canal. Comprueba los pilotos de uno en uno. Para retransmitir por Internet, reserva otra conexión, por ejemplo Ethernet.
4. Si el ordenador carece de suficientes adaptadores, usa un router por gafa que reenvíe el puerto TCP de vídeo a una IP o puerto distinto en una LAN privada. Elige el adaptador de esa LAN e introduce el destino de cada router. Mantén el vídeo dentro de la red local.

Esta entrada experimental requiere RTSP H.264 por TCP. Prueba cada señal antes de emitir.

### Router · varios pilotos

Esta opción requiere una red privada que ya entregue una señal independiente por gafa en una misma IPv4 y en puertos TCP consecutivos. FPV Studio asigna las entradas dentro de Multi. La configuración de radio y el reenvío del vídeo se hacen en el router. La posibilidad de recibir varias redes Wi-Fi simultáneamente depende de las radios, los canales y el firmware.

Elige **Walksnail · RTSP** en el primer canal libre. Configura la dirección del router, el primer puerto y el número de pilotos. Para cuatro pilotos y el puerto inicial 8551 se asignan los puertos 8551 a 8554. Revisa los canales, pulsa **Asignar** y conecta las señales.

## Tiempos y retransmisión

En **OBS** puedes elegir el mosaico, fijar un piloto o seguir el visor. Al destacar un piloto en Multi, los otros tres quedan en vertical a la derecha. Si cierras el panel de controles, la salida sigue abierta. Los rótulos del programa no afectan a las grabaciones individuales.

- **Cronometraje.** Conecta primero las cámaras y después el cronómetro. Usa la IPv4 privada del equipo en la red local de confianza o 127.0.0.1 en el mismo ordenador. Las consultas son HTTP de solo lectura y no envían imágenes, credenciales ni nombres. El programa consulta aproximadamente cada segundo y calcula los intervalos con las marcas de origen. Se ignoran los pasos anteriores al conectar. Para cambiar de manga o corregir los tiempos, detén la lectura y vuelve a conectar. Evita combinar marcas manuales y externas en la misma manga.
- **RotorHazard.** Selecciona un puesto distinto por piloto. Puerto habitual 5000. La lectura en directo requiere que el servidor entregue los pasos en `/api/race/current`. Si esa ruta falla, consulta una manga guardada con su ID y ronda. La consulta muestra los intervalos sin cambiar la sesión.
- **FPVTrackside.** Selecciona una carrera en una versión con API REST v1 y activa el servidor HTTP. Puerto habitual 8080. Usa nombres idénticos y únicos en ambos programas. La lectura utiliza `/api/v1/races/current`. Si el organizador utiliza LapRF, los datos llegan a través de FPVTrackside. Esta versión no controla directamente el dispositivo.
- **Vídeo.** Activa la repetición antes de conectar las DJI. Guarda hasta 30 segundos por canal en MP4 H.264 sin recomprimir, desde un fotograma clave completo. El búfer está limitado a unos 60 MiB por piloto. La duración puede ser menor según la señal. Para sesiones largas divide el MP4 cada 5 o 10 minutos. Si la sesión se interrumpe, los segmentos ya cerrados permanecen guardados.

## Vídeo y grabación

Elige el códec y el perfil en **Vídeo** antes de iniciar la grabación. Los MP4 recodificados se guardan a 1920 × 1080 sin audio. Estas son las tasas objetivo por archivo.

| Calidad | H.264 / AVC | H.265 / HEVC |
| --- | --- | --- |
| Ahorro de espacio | 6 Mb/s | 4 Mb/s |
| Equilibrada | 12 Mb/s | 8 Mb/s |
| Alta calidad | 24 Mb/s | 16 Mb/s |

Si HEVC falla, prueba H.264. Si activas el inicio al conectar, se empieza a grabar con la primera imagen. La baja latencia se aplica al reconectar. Las entradas UVC admiten capturas PNG, grabación y mosaico.

## Actualización

En Inicio, pulsa **Actualizar**. Si GitHub ofrece una versión compatible, confirma la descarga. El archivo se guarda en Descargas tras verificar el SHA-256. Cierra la aplicación antes de sustituirla. En Windows extrae todos los archivos del ZIP juntos.

## Restauración del USB

El programa de configuración registra los cambios de IPv4 de cada adaptador DJI en `%ProgramData%\Goggle3LiveViewMulti`. Para revertirlos, cierra FPV Studio, deja conectadas las gafas y abre PowerShell como administrador en la carpeta de la aplicación. Busca el número USB en la columna `ifIndex` y sustituye `ADAPTER-GUID` por el `InterfaceGuid` de ese adaptador.

```powershell
Get-NetAdapter | Select-Object Name, ifIndex, InterfaceGuid
.\Prepare-MultiUsb.ps1 -AdapterId "ADAPTER-GUID" -Restore
```

[Compilación en Rust](../Studio/packaging/README.md) · [Licencias y componentes](../Studio/packaging/THIRD_PARTY_NOTICES.md)
