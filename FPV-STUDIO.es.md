# FPV Studio 0.7.4 para Mac y Windows

![Selector de FPV Studio](docs/assets/studio-es.webp)

Cierra los visores anteriores y descarga el paquete que corresponda a tu equipo.

| Equipo | Archivo en GitHub | Modos |
| --- | --- | --- |
| macOS 14 o posterior | [FPV-Studio-Mac-Universal.dmg](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.7.4/FPV-Studio-Mac-Universal.dmg) | LiveView y Multi en Intel y Apple Silicon, además de SimView en Apple Silicon |
| Windows x64 | [FPV-Studio-Windows-x64.zip](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.7.4/FPV-Studio-Windows-x64.zip) | LiveView y Multi |
| Windows ARM64 | [FPV-Studio-Windows-arm64.zip](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.7.4/FPV-Studio-Windows-arm64.zip) | LiveView y Multi |

**En Mac**, abre el DMG y arrastra FPV Studio a Aplicaciones. Se conserva el identificador de Goggle 3 LiveView. Por el cambio de nombre, Finder puede conservar también el visor anterior. Abre FPV Studio en adelante.

**En Windows**, pulsa **Extraer todo**, elige una carpeta nueva y abre **FPV Studio.exe**. Ambos paquetes incluyen .NET 10.0.16 y un selector de idioma. La tarjeta de SimView aparece desactivada. Consulta la [guía de Windows](Windows/LEEME.md) para conectar las gafas, revisar el diagnóstico USB o compilar los ZIP.

**LiveView** muestra la señal de unas gafas. Pulsa **Inicio** para pasar a **Multi** y seguir hasta cuatro pilotos sin interrumpir las grabaciones. La salida para OBS muestra la señal de LiveView o, en Multi, un piloto o el mosaico. La información integrada en el vídeo seguirá visible.

**SimView** está disponible en Mac con Apple Silicon. Antes de abrirlo, desconecta los canales y espera a que se guarden las grabaciones. El primer envío instala el receptor de SimView en las gafas y macOS puede pedir permiso de captura. Cierra SimView antes de volver a recibir vídeo. En Intel están disponibles LiveView y Multi.

## Multi · Cuatro entradas de vídeo

Cada ventana acepta su propia señal. Puedes mezclar dos DJI, una Walksnail y una analógica, o usar cualquier otra combinación de hasta cuatro entradas independientes.

| Señal | Conexión al ordenador | Fuente en Multi |
| --- | --- | --- |
| DJI Goggles 3 | Cable USB de datos, OTG y vista compartida | DJI |
| Walksnail Goggles X con vídeo Wi-Fi | Red de las gafas, RTSP H.264 sobre TCP | Walksnail Wi-Fi |
| Walksnail Avatar Goggles X o Avatar VRX | HDMI OUT a una capturadora HDMI a USB compatible con UVC | UVC |
| Walksnail Avatar originales con salida de monitor USB-C | Adaptador USB-C a HDMI y capturadora HDMI a USB | UVC |
| Receptor con vídeo USB UVC, como el Ascent VRX Pro con UVC activado | USB directo | UVC |
| Receptor analógico con salida AV | Vídeo compuesto (CVBS) a una capturadora UVC compatible con PAL o NTSC | UVC |

Comprueba el modelo de Walksnail antes de conectar. Las Avatar Goggles L carecen de salida HDMI. El Ascent VRX Pro recibe transmisores Ascent y es incompatible con los Avatar. La aplicación recibe la imagen que entrega cada dispositivo. No sintoniza las frecuencias de radio. La compatibilidad con los modelos de la tabla requiere validación con el equipo físico.

**Capturadoras HDMI y AV/CVBS.** Usa una capturadora UVC que admita la señal de origen. El Mac debe verla como cámara externa en AVFoundation. En Windows, Media Foundation necesita un modo progresivo convertible a RGB32. Comprueba la resolución y frecuencia HDMI o la norma PAL/NTSC de la entrada compuesta. Los dispositivos que solo funcionan dentro del software del fabricante pueden quedar fuera. Para cuatro señales simultáneas hacen falta cuatro entradas independientes y ancho de banda suficiente.

### Walksnail Goggles X por Wi-Fi

1. Activa la emisión Wi-Fi de las gafas. Conecta el ordenador a su red y cierra otros visores, incluido el del móvil.
2. En la fuente del piloto, elige **Walksnail Goggles X · Wi-Fi…** en Mac o **Walksnail X · Wi-Fi…** en Windows. Selecciona el adaptador conectado a esas gafas. La dirección habitual es `192.168.42.1` y el puerto es `554`. Pulsa **Asignar** y después **Conectar**.
3. Para recibir varias gafas con la misma dirección, conecta un adaptador Wi-Fi independiente a cada red y selecciona el correspondiente en cada canal. Comprueba los pilotos de uno en uno. Para retransmitir por Internet, reserva otra conexión, por ejemplo Ethernet.
4. Si el ordenador carece de suficientes adaptadores, usa un router por gafa que reenvíe el puerto TCP de vídeo a una IP o puerto distinto en una LAN privada. Elige el adaptador de esa LAN e introduce el destino de cada router. Mantén el vídeo dentro de la red local.

Esta entrada es experimental. Requiere firmware con vídeo RTSP H.264 en `/live.ch01`. Si se pierde la señal, comprueba la red y espera unos segundos antes de reconectar. Las pruebas se realizaron con fuentes simuladas.

### Router · varios pilotos

Esta opción requiere una red privada que ya entregue una señal independiente por gafa en una misma IPv4 y en puertos TCP consecutivos. FPV Studio asigna las entradas dentro de Multi. La configuración de radio y el reenvío del vídeo se hacen en el router. La posibilidad de recibir varias redes Wi-Fi simultáneamente depende de las radios, los canales y el firmware.

1. Abre Walksnail Wi-Fi en el primer canal libre del grupo y elige **Router · varios pilotos**.
2. Selecciona el adaptador de la red privada, la IP del router, el primer puerto y el número de pilotos. Con la IP de ejemplo `192.168.10.1` y cuatro pilotos, el primer puerto `8551` asigna los puertos `8551`, `8552`, `8553` y `8554`.
3. Revisa los pilotos y pulsa **Asignar**. Si falta un canal libre, un puerto supera 65535 o el destino ya está asignado, se conserva la configuración anterior. Para puertos separados o direcciones distintas, usa **Individual**.
4. Pulsa **Conectar** para comprobar cada imagen antes del directo. Con cuatro señales idénticas o una señal repetida, revisa cómo reenvía el router las distintas redes de las gafas.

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

### Configuración del mosaico

1. Conecta las capturadoras de una en una. Anota el código UVC que aparece para cada una y comprueba la imagen del piloto. Si el ordenador detecta una única entrada de vídeo, Multi solo puede recibir una señal de ese dispositivo.
2. En cada ventana, selecciona una fuente y pulsa **Conectar**. Permite el acceso a la cámara si el sistema lo solicita. Para cambiar una asignación, desconecta el canal y elige **Sin asignar**. Cuando hayas elegido las fuentes puedes conectarlas todas juntas.
3. Pulsa el nombre del piloto, edítalo y confirma con **Intro**. Puedes hacerlo durante la emisión. **Esc** cancela la edición.
4. Abre **OBS** y elige **Solo imagen**, **Solo nombres** o **Con datos**. Activa los rótulos de los pilotos que quieras mostrar. Pulsa **Abrir salida** y captura esa ventana en OBS o llévala a la segunda pantalla. Los rótulos de la salida no se imprimen en los MP4 individuales. El OSD que la propia señal trae integrado sigue visible.
5. Antes del evento, prueba las cuatro señales con OBS y la grabación activados. Si faltan imágenes, revisa el formato de la salida HDMI, cierra otras aplicaciones que usen las capturadoras y reparte las entradas entre controladores USB distintos. Cada cadena de vídeo puede tener un retardo diferente. Usa el cronometraje de carrera para decidir los tiempos.

La entrada UVC permite grabar, guardar capturas y formar parte del mosaico. El formato 4:3 se conserva con bandas laterales. La repetición de 30 segundos está disponible para DJI. La baja latencia se aplica a DJI y Walksnail Wi-Fi. LiveView sigue dedicado a unas gafas DJI.

## Vídeo y grabación

Pulsa el botón del códec para elegir el formato de la siguiente grabación, tanto individual como de mosaico. El MP4 se guarda sin audio a 1920 × 1080.

| Calidad | H.264 / AVC | H.265 / HEVC |
| --- | --- | --- |
| Ahorro de espacio | 6 Mb/s | 4 Mb/s |
| Equilibrada | 12 Mb/s | 8 Mb/s |
| Alta calidad | 24 Mb/s | 16 Mb/s |

Son tasas objetivo por archivo. Para priorizar compatibilidad empieza con H.264. Para ahorrar espacio prueba H.265. La grabación automática se inicia al recibir imagen tras conectar el canal. La opción de baja latencia se aplica al reconectar. Si los FPS bajan al usar varios canales, desactívala y vuelve a conectar. El vídeo de entrada de DJI sigue siendo H.264.

En Windows, la grabación depende de los codificadores disponibles en Media Foundation. Si falla HEVC, prueba H.264.

Pulsa el icono de cámara en Mac o **PNG** en Windows para guardar una captura del canal sin los controles. La carpeta **Goggle 3 LiveView** está en Películas en Mac y en Vídeos en Windows. Las grabaciones antiguas de Multi se conservan en su carpeta original.

## Multi · Carreras y retransmisión

- **Multi.** Pulsa la imagen de un piloto para ampliarlo. Los otros tres siguen visibles. Pulsa una miniatura para cambiar el piloto destacado o vuelve al mosaico. Con las teclas **1–4** cambias de piloto sin detener la grabación. El MP4 del conjunto conserva el 2×2.
- **Pilotos.** Guarda nombres, colores y posiciones. Desconecta los canales para cambiar de perfil y comprueba las fuentes asignadas antes de la salida. Si deja de llegar vídeo, el aviso muestra la duración del corte. Reconectar el canal puede cerrar la grabación actual.
- **Salida para OBS.** Elige **Mosaico**, **Un piloto** o **Seguir visor** y revisa la vista previa. Elige **Solo imagen** para quitar todos los rótulos de Studio. Los gráficos que forman parte del vídeo de las gafas siguen visibles. Pulsa **Abrir salida** y captura esa ventana en OBS sin el cursor. La X del panel permite volver al visor y mantener la salida abierta. Los cambios se aplican al momento. Usa **Cerrar salida** para retirar la ventana. Configura la emisión y el audio en OBS.
- **Tiempos.** Abre la tabla independiente para ver las vueltas completadas, el cronómetro en curso, la última vuelta y la mejor de cada piloto. El primer paso por meta inicia la cuenta. Cada paso posterior cierra una vuelta e inicia otra. Para marcar manualmente utiliza la bandera del piloto o pulsa **Opción + 1–4** en Mac y **Mayús + 1–4** en Windows. Para una nueva salida reinicia los cronómetros. Guarda el informe de sesión antes de cerrar para conservar tiempos, cortes, FPS y descartes locales. Un fotograma omitido en la vista previa no demuestra pérdida en el enlace de radio.
- **Cronometraje.** Conecta primero las cámaras y después el cronómetro. Usa la IPv4 privada del equipo en la red local de confianza o 127.0.0.1 en el mismo ordenador. Las consultas son HTTP de solo lectura y no envían imágenes, credenciales ni nombres. El programa consulta aproximadamente cada segundo y calcula los intervalos con las marcas de origen. Se ignoran los pasos anteriores al conectar. Para cambiar de manga o corregir los tiempos, detén la lectura y vuelve a conectar. Evita combinar marcas manuales y externas en la misma manga.
- **RotorHazard.** Selecciona un puesto distinto por piloto. Puerto habitual 5000. La lectura en directo requiere que el servidor entregue los pasos en `/api/race/current`. Si esa ruta falla, consulta una manga guardada con su ID y ronda. La consulta muestra los intervalos sin cambiar la sesión.
- **FPVTrackside.** Selecciona una carrera en una versión con API REST v1 y activa el servidor HTTP. Puerto habitual 8080. Usa nombres idénticos y únicos en ambos programas. La lectura utiliza `/api/v1/races/current`. Si el organizador utiliza LapRF, los datos llegan a través de FPVTrackside. Esta versión no controla directamente el dispositivo.
- **Vídeo.** Activa la repetición antes de conectar las DJI. Guarda hasta 30 segundos por canal en MP4 H.264 sin recomprimir, desde un fotograma clave completo. El búfer está limitado a unos 64 MiB por piloto. La duración puede ser menor según la señal. Para sesiones largas divide el MP4 cada 5 o 10 minutos. Si la sesión se interrumpe, los segmentos ya cerrados permanecen guardados.
- **Rendimiento.** Antes de la carrera prueba el codificador con canales sintéticos. La recomendación depende del equipo y del perfil. Prueba también el montaje real con OBS y todas las grabaciones. El tiempo libre estimado depende del espacio disponible y de las tasas objetivo de los archivos activos.

## Actualizaciones

Las versiones antiguas requieren una primera instalación manual. Desde FPV Studio, pulsa **Actualizar** para consultar GitHub. Si hay una versión compatible, confirma la descarga. La app comprueba el SHA-256 del paquete y guarda el archivo verificado en Descargas. Detén las grabaciones y cierra FPV Studio.

- En Mac, cierra también SimView, abre el DMG y sustituye la aplicación. La compilación de Mac tiene firma local y carece de notarización de Apple.
- En Windows, extrae el ZIP en una carpeta nueva y abre **FPV Studio.exe** desde ella. Las preferencias y grabaciones se conservan fuera de esa carpeta.
