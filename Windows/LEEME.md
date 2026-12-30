# FPV Studio 0.7.4 para Windows

[English](README.md) · [Guía visual de conexión](https://knpuma.github.io/goggle-3-liveview/es.html#configurar) · [Versiones oficiales](https://github.com/knpuma/goggle-3-liveview/releases)

FPV Studio reúne **LiveView** y **Multi**. La tarjeta de SimView aparece desactivada en Windows. SimView requiere un Mac con Apple Silicon.

## Equipo para cuatro pilotos · 0.7.4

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

## Primera instalación

Los visores anteriores requieren una primera descarga manual. Consulta **Configuración → Sistema → Acerca de → Tipo de sistema** y descarga el paquete que corresponda a tu equipo.

| Equipo | Archivo en GitHub |
| --- | --- |
| Intel o AMD, x64 | [FPV-Studio-Windows-x64.zip](https://github.com/knpuma/goggle-3-liveview/releases/latest/download/FPV-Studio-Windows-x64.zip) |
| Windows en ARM64 | [FPV-Studio-Windows-arm64.zip](https://github.com/knpuma/goggle-3-liveview/releases/latest/download/FPV-Studio-Windows-arm64.zip) |

Cierra los visores anteriores. Pulsa **Extraer todo**, elige una carpeta nueva y abre **FPV Studio.exe**. Conserva todos los archivos juntos. Ambos paquetes incluyen español e inglés, .NET 10.0.16 con WPF y el decodificador FFmpeg. Pulsa **ES** o **EN** para cambiar de idioma. Se recomienda Windows 11.

## Combinar entradas en Multi

Elige una entrada distinta por canal. Por ejemplo, asigna dos adaptadores USB de DJI, unas Walksnail Goggles X por Wi-Fi y una capturadora de vídeo compuesto para analógico. Puedes utilizar cualquier combinación en los cuatro canales.

- **Walksnail Goggles X por Wi-Fi.** Utiliza la entrada **Walksnail X · Wi-Fi…** con firmware que emita H.264 por RTSP sobre TCP. Consulta los pasos siguientes.
- **Walksnail por HDMI.** Conecta la salida HDMI de unas gafas compatibles o de un receptor a una capturadora HDMI a USB que Windows reconozca como cámara UVC. Comprueba que admita la resolución y la frecuencia de la salida. Para el sistema Ascent, el [Walksnail Ascent FPV VRX Pro](https://www.caddxfpv.com/products/walksnail-ascent-fpv-vrx-pro) podría conectarse directamente con UVC activado si Windows lo detecta como cámara. Falta probarlo con el receptor físico. Si tus gafas Avatar no emiten por Wi-Fi, utiliza una salida HDMI compatible y una capturadora.
- **Analógico.** Conecta la salida de vídeo compuesto (CVBS) del receptor a una capturadora USB compatible con el formato PAL o NTSC de la señal. Si el receptor integra una salida UVC, puedes conectarlo directamente.
- **DJI Goggles 3.** Utiliza la conexión USB directa que se detalla a continuación. Solo los adaptadores DJI requieren configurar RNDIS.

Selecciona la entrada **UVC** por su identificador corto. Windows puede mostrar otras cámaras. Comprueba la imagen de cada piloto antes de la carrera. Elige **Sin asignar** para liberar una entrada antes de moverla a otro canal. **Conectar todas** abre solo las entradas asignadas. LiveView necesita un canal libre de asignaciones UVC y Wi-Fi.

Si falla una capturadora, revisa el permiso de cámara para aplicaciones de escritorio en Windows y cierra otros programas que la utilicen. Cada señal simultánea necesita una entrada independiente visible en Windows. Si se pierden fotogramas, prueba a repartir las capturadoras entre distintos controladores USB y comprueba que admitan la señal. La calidad y el retardo dependen de la salida HDMI o de vídeo compuesto y de la capturadora.

Windows Media Foundation debe poder entregar vídeo progresivo RGB32, directamente o mediante conversión. Multi da preferencia a modos de al menos 24 FPS y hasta 1080p. En igualdad de condiciones prefiere MJPEG para reducir el tráfico USB. Las capturadoras que solo ofrecen vídeo entrelazado sin conversión compatible pueden fallar.

### Cuatro capturadoras y emisión con OBS

- Cuatro entradas PAL de 720 × 576 a 25 FPS en [YUY2 de 16 bits por píxel](https://learn.microsoft.com/es-es/windows/win32/medfound/recommended-8-bit-yuv-formats-for-video-rendering) suman unos **664 Mb/s** solo de vídeo. Un enlace [USB 2.0 de alta velocidad](https://www.usb.org/node/214) tiene un máximo teórico de 480 Mb/s.
- Reparte las capturadoras entre buses o controladores USB independientes. Varios puertos pueden compartir el mismo enlace. Un concentrador alimentado ayuda con la corriente, pero no amplía el ancho de banda. Para reducir el tráfico elige capturadoras que ofrezcan MJPEG compatible con Windows en la resolución y frecuencia que necesitas.
- En OBS empieza con **1920 × 1080 a 30 FPS** y [codificación por hardware](https://obsproject.com/kb/hardware-encoding) si tu GPU la admite. Prueba las cuatro señales junto con las grabaciones previstas. Revisa las estadísticas de OBS y los fotogramas omitidos en el informe de sesión.

## Walksnail Goggles X por Wi-Fi en Multi

1. Activa la emisión Wi-Fi de las gafas y conecta Windows a su red. Cierra otros visores que estén usando esas gafas.
2. En la entrada del piloto, elige **Walksnail X · Wi-Fi…**. En **Individual**, selecciona el **Adaptador de red** conectado a esas gafas. Pulsa **Actualizar adaptadores** si aún no aparece.
3. Para conexión directa conserva la **IPv4 privada** `192.168.42.1` y el **Puerto** `554`. Pulsa **Asignar** y después **Conectar**. La aplicación solicita `/live.ch01` y recibe vídeo H.264. Usa **Grabar** para guardar la señal.
4. Si pierdes la conexión, comprueba la red, espera unos segundos y vuelve a conectar. Para cambiar el adaptador o el destino, desconecta el canal y vuelve a elegir **Walksnail X · Wi-Fi…**.

Para varias gafas con la misma dirección, conecta **un adaptador Wi-Fi independiente por cada red** y elige el correspondiente en cada canal. Cada conexión queda vinculada al adaptador elegido. Si desaparece, el programa no cambia a otro automáticamente. Algunos controladores de Windows limitan las conexiones simultáneas. Comprueba qué piloto aparece en cada canal antes de emitir.

### Router · varios pilotos

Necesitas un router compatible **ya configurado** con una entrada independiente por cada par de gafas. Debe mantener los enlaces simultáneos, aislarlos si las gafas comparten IP y ofrecer cada señal RTSP en la misma IPv4 privada con un puerto TCP distinto. Un router doméstico con una sola conexión Wi-Fi como cliente puede no admitirlo.

1. En el primer canal libre del grupo abre **Walksnail X · Wi-Fi…** y elige **Router · varios pilotos**. Selecciona el adaptador conectado a la red del router.
2. Introduce la **IPv4 privada** del router, el **Primer puerto** y el número de **Pilotos**. Los valores iniciales son ejemplos. Con `192.168.10.1`, puerto `8551` y tres pilotos desde el canal 2, el canal 2 recibirá el puerto 8551, el 3 el 8552 y el 4 el 8553.
3. Comprueba los pilotos y destinos de la vista previa. **Asignar** reserva entre dos y cuatro canales libres consecutivos, incluido el canal elegido. Si alguna entrada está reservada, ocupada o guardando vídeo, o si un destino se repite o supera el puerto 65535, se cancela todo el grupo.
4. Pulsa **Conectar** por canal o **Conectar todas** para abrir las entradas asignadas. La asignación por sí sola no inicia conexiones ni modifica la red o el router.

Para direcciones distintas o puertos no consecutivos, elige **Individual** en cada canal, por ejemplo `192.168.10.21:8554` y `192.168.10.22:8554` con dos routers en modo cliente. Mantén RTSP dentro de una red de confianza. Para emitir a internet, reserva una conexión separada, por ejemplo Ethernet.

El modo Wi-Fi es experimental. Se ha probado con servidores RTSP simulados. Falta validar las gafas físicas y las conexiones simultáneas con varios adaptadores en Windows.

## Conectar las gafas DJI

1. Enciende cada par de DJI Goggles 3 y conéctalo al PC con un cable USB de datos.
2. En las gafas, activa **Configuración → Acerca de → Conexión por cable OTG**. Empuja el botón 5D hacia atrás y activa la opción de compartir la vista en directo con el dispositivo móvil por Wi-Fi. El PC recibe el vídeo por USB y puede seguir conectado a su red Wi-Fi habitual.
3. Si no tienes un dron vinculado, activa **Grabación de la vista de cámara** en **Configuración → Cámara → Configuración avanzada de la cámara** para ver la pantalla de las gafas.
4. Abre **LiveView** para ver un canal o **Multi** para el mosaico de 2×2. Asigna un USB distinto a cada canal, escribe el nombre de cada piloto y pulsa **Conectar** o **Conectar todas**. Windows puede pedir permiso de administrador para configurar el adaptador USB de las gafas seleccionadas.

Usa las gafas como pantalla principal durante el vuelo. Si falta imagen, desconecta el canal afectado, reinicia la vista compartida en las gafas y vuelve a conectar. Si falta un adaptador DJI, revisa el cable de datos y el adaptador de red RNDIS de Microsoft en el Administrador de dispositivos. Conserva el controlador RNDIS.

## Controles de la sesión

- **LiveView** muestra la señal de unas gafas. Pulsa **Inicio** para cambiar entre LiveView y Multi sin interrumpir las sesiones activas. **Volver a la sesión** recupera el visor. **REC** indica qué se está grabando.
- Pulsa **⛶** para ampliar un canal o la vista completa. Vuelve con **Esc** o **F11**. **Salida limpia** muestra la señal de LiveView o, en Multi, un piloto o el mosaico sin controles para OBS u otra pantalla. Arrástrala para moverla, haz doble clic para maximizarla y pulsa **Esc** en ella para cerrarla. Los gráficos integrados en la señal seguirán visibles.
- **PNG** guarda una captura. **Grabar** guarda un canal. **Grabar mosaico** en Multi guarda el conjunto a una tasa objetivo de 30 fps, aunque luego veas un solo canal. Puedes grabar canales y mosaico a la vez si el equipo admite suficientes codificaciones simultáneas.
- Pulsa **Parar** o **Parar mosaico** y espera a que aparezca **Guardado** antes de cerrar. **Carpeta** abre **Vídeos → Goggle 3 LiveView**, donde encontrarás las capturas PNG y los MP4 de 1920 × 1080 sin audio. Las grabaciones de la versión independiente de Multi se conservan en su carpeta original.

## Multi · Carreras y retransmisión

- **Multi.** Pulsa la imagen de un piloto para ampliarlo. Los otros tres siguen visibles. Pulsa una miniatura para cambiar el piloto destacado o vuelve al mosaico. Con las teclas **1–4** cambias de piloto sin detener la grabación. El MP4 del conjunto conserva el 2×2.
- **Pilotos.** Pulsa el nombre de cada canal para editarlo, incluso durante la carrera. Confirma con Intro o cancela con Esc. Guarda nombres, colores y posiciones en un perfil de pilotos. Desconecta los canales para cambiar de perfil y comprueba las entradas de vídeo antes de la salida. Si deja de llegar vídeo, el aviso muestra la duración del corte. Reconectar el canal puede cerrar la grabación actual.
- **Salida para OBS y TV.** Elige **Mosaico**, **Un piloto** o **Seguir visor** y revisa la vista previa. **Solo imagen** oculta los rótulos de Studio. **Solo nombres** muestra el nombre de cada piloto. **Con datos** añade las métricas de vídeo y el cronómetro. Elige qué pilotos llevan rótulos. Los gráficos que forman parte del vídeo de las gafas siguen visibles. Pulsa **Abrir salida** y captura esa ventana en OBS sin el cursor. La X del panel permite volver al visor y mantener la salida abierta. Los cambios se aplican al momento. Usa **Cerrar salida** para retirar la ventana. Para usar una TV, mueve la ventana de salida a la pantalla extendida y haz doble clic para maximizarla. Configura la emisión y el audio en OBS.
- **Tiempos.** Abre la tabla independiente para ver las vueltas completadas, el cronómetro en curso, la última vuelta y la mejor de cada piloto. El primer paso por meta inicia la cuenta. Cada paso posterior cierra una vuelta e inicia otra. Para marcar manualmente utiliza la bandera del piloto o pulsa **Mayús + 1–4**. Con **L** marcas al piloto seleccionado. Para una nueva salida reinicia los cronómetros. Guarda el informe de sesión antes de cerrar para conservar tiempos, cortes, FPS y descartes locales. Un fotograma omitido en la vista previa no demuestra pérdida en el enlace de radio.
- **Cronometraje.** Conecta primero las cámaras y después el cronómetro. Usa la IPv4 privada del equipo en la red local de confianza o 127.0.0.1 en el mismo ordenador. Las consultas son HTTP de solo lectura y no envían imágenes, credenciales ni nombres. El programa consulta aproximadamente cada segundo y calcula los intervalos con las marcas de origen. Se ignoran los pasos anteriores al conectar. Para cambiar de manga o corregir los tiempos, detén la lectura y vuelve a conectar. Evita combinar marcas manuales y externas en la misma manga.
- **RotorHazard.** Selecciona un puesto distinto por piloto. Puerto habitual 5000. La lectura en directo requiere que el servidor entregue los pasos en `/api/race/current`. Si esa ruta falla, consulta una manga guardada con su ID y ronda. La consulta muestra los intervalos sin cambiar la sesión.
- **FPVTrackside.** Selecciona una carrera en una versión con API REST v1 y activa el servidor HTTP. Puerto habitual 8080. Usa nombres idénticos y únicos en ambos programas. La lectura utiliza `/api/v1/races/current`. Si el organizador utiliza LapRF, los datos llegan a través de FPVTrackside. Esta versión no controla directamente el dispositivo.
- **Vídeo.** La repetición instantánea está disponible en las entradas directas de DJI. Actívala antes de conectar. Guarda hasta 30 segundos por canal en MP4 H.264 sin recomprimir, desde un fotograma clave completo. El búfer está limitado a unos 64 MiB por piloto. La duración puede ser menor según la señal. Para sesiones largas divide el MP4 cada 5 o 10 minutos. Si la sesión se interrumpe, los segmentos ya cerrados permanecen guardados.
- **Rendimiento.** Antes de la carrera prueba el codificador con canales sintéticos. La recomendación depende del equipo y del perfil. Prueba también el montaje real con OBS y todas las grabaciones. El tiempo libre estimado depende del espacio disponible y de las tasas objetivo de los archivos activos.

## Grabación y latencia

En cualquiera de los visores, pulsa el botón que muestra el códec y la tasa de bits, elige un perfil y pulsa **Aplicar**. La tasa y la estimación de espacio corresponden a cada archivo nuevo. Las grabaciones en curso conservan sus ajustes.

| Calidad | H.264 / AVC | H.265 / HEVC |
| --- | --- | --- |
| Ahorro de espacio | 6 Mb/s | 4 Mb/s |
| Equilibrada | 12 Mb/s | 8 Mb/s |
| Alta calidad | 24 Mb/s | 16 Mb/s |

La grabación depende de los codificadores disponibles en Windows Media Foundation. Si falla HEVC, prueba H.264. Si se pierden fotogramas al grabar varios canales, reduce la cantidad de grabaciones simultáneas o baja la calidad. El vídeo de entrada directa de DJI sigue en H.264. Las entradas UVC se ajustan al formato de grabación con bandas negras cuando sea necesario.

- **Grabar al recibir imagen tras conectar** inicia la grabación del canal al llegar la primera imagen.
- **Baja latencia** se aplica a DJI y Wi-Fi al reconectar. Si bajan los FPS con varios canales, desactívala y vuelve a conectar.

## Actualizaciones

Pulsa **Actualizar** para buscar en GitHub una versión estable más reciente para la arquitectura de la aplicación que tienes abierta. Confirma la descarga. FPV Studio comprueba el SHA-256 del ZIP con el publicado en GitHub y selecciona el archivo verificado en Descargas. Detén las grabaciones, cierra la aplicación, extrae todo en una carpeta nueva y abre allí **FPV Studio.exe**. Las preferencias y grabaciones se guardan fuera de la carpeta de la aplicación.

## Diagnóstico y restauración del USB

Haz clic derecho en la cabecera y selecciona **USB · Diagnostics / Diagnóstico** para guardar los últimos eventos en `%LocalAppData%\Goggle 3 LiveView\diagnostic.txt`. Revisa los datos personales antes de compartir el registro. En la misma carpeta, `studio.json` conserva el idioma, los nombres de los canales y los ajustes de vídeo.

El programa de configuración registra los cambios de IPv4 de cada adaptador DJI en `%ProgramData%\Goggle3LiveViewMulti`. Para revertirlos, cierra FPV Studio, deja conectadas las gafas y abre PowerShell como administrador en la carpeta de la aplicación. Busca el número USB en la columna `ifIndex` y sustituye `ADAPTER-GUID` por el `InterfaceGuid` de ese adaptador.

```powershell
Get-NetAdapter | Select-Object Name, ifIndex, InterfaceGuid
.\Prepare-MultiUsb.ps1 -AdapterId "ADAPTER-GUID" -Restore
```

## Compilación

Para empaquetar la aplicación necesitas el SDK de .NET 10, Rust 1.85 o posterior con los destinos de Windows y lld-link de LLVM. Consulta la guía del módulo de vídeo en Native/README.md. Desde la raíz del repositorio, elige la arquitectura deseada. El script de PowerShell ejecuta las pruebas de Multi y requiere una carpeta de salida nueva o vacía para cada arquitectura.

```powershell
.\Windows\scripts\Publish.ps1 -Runtime win-x64
.\Windows\scripts\Publish.ps1 -Runtime win-arm64
```

Desde macOS, usa los scripts de compilación cruzada.

```sh
dotnet test Windows/Goggles3.Multi.Tests -c Release
GOGGLES_DOTNET="$(command -v dotnet)" zsh scripts/publish-windows.sh x64
GOGGLES_DOTNET="$(command -v dotnet)" zsh scripts/publish-windows.sh arm64
```

Ambos métodos generan los ZIP en `outputs/`. Para reproducir una captura local, ejecuta `& '.\FPV Studio.exe' --replay 'C:\tests\capture.h264'` en PowerShell. Añade `--software-render` para probar el renderizado por software de WPF.

Para recompilar el decodificador FFmpeg 8.0.3 incluido, descomprime [llvm-mingw 20261006 para macOS universal](https://github.com/mstorsjo/llvm-mingw/releases/tag/20261006) en `work/windows-dependencies/compiler/` y ejecuta `zsh scripts/build-windows-decoder.sh x64` o `zsh scripts/build-windows-decoder.sh arm64`. El script verifica el SHA-256 del archivo de código fuente.

[Licencias de terceros](https://github.com/knpuma/goggle-3-liveview/blob/main/THIRD_PARTY_NOTICES.md) · [Manual oficial de DJI](https://dl.djicdn.com/downloads/DJI_Goggles_3/20240528/DJI_Goggles_3_User_Manual_ES.pdf) · [Comunicar un problema](https://github.com/knpuma/goggle-3-liveview/issues)
