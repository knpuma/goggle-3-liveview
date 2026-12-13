# FPV Studio 0.6.0 para Mac y Windows

![Selector de FPV Studio](docs/assets/studio-es.webp)

Cierra los visores anteriores y descarga el paquete que corresponda a tu equipo.

| Equipo | Archivo en GitHub | Modos |
| --- | --- | --- |
| macOS 14 o posterior | [FPV-Studio-Mac-Universal.dmg](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.6.0/FPV-Studio-Mac-Universal.dmg) | LiveView y Multi en Intel y Apple Silicon, además de SimView en Apple Silicon |
| Windows x64 | [FPV-Studio-Windows-x64.zip](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.6.0/FPV-Studio-Windows-x64.zip) | LiveView y Multi |
| Windows ARM64 | [FPV-Studio-Windows-arm64.zip](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.6.0/FPV-Studio-Windows-arm64.zip) | LiveView y Multi |

**En Mac**, abre el DMG y arrastra FPV Studio a Aplicaciones. Se conserva el identificador de Goggle 3 LiveView. Por el cambio de nombre, Finder puede conservar también el visor anterior. Abre FPV Studio en adelante.

**En Windows**, pulsa **Extraer todo**, elige una carpeta nueva y abre **FPV Studio.exe**. Ambos paquetes incluyen .NET 10.0.16 y un selector de idioma. La tarjeta de SimView aparece desactivada. Consulta la [guía de Windows](Windows/LEEME.md) para conectar las gafas, revisar el diagnóstico USB o compilar los ZIP.

**LiveView** muestra un canal. **Multi** muestra hasta cuatro. Puedes cambiar de vista o volver a Inicio sin cortar la grabación. El punto rojo indica qué canal sigue grabando. La salida limpia abre otra ventana para OBS o un monitor auxiliar. La información que ya venga integrada en el vídeo seguirá visible.

**SimView** está disponible en Mac con Apple Silicon. Antes de abrirlo, desconecta los canales y espera a que se guarden las grabaciones. El primer envío instala el receptor de SimView en las gafas y macOS puede pedir permiso de captura. Cierra SimView antes de volver a recibir vídeo. En Intel están disponibles LiveView y Multi.

## Vídeo y grabación

Pulsa el botón del códec para elegir el formato de la siguiente grabación, tanto individual como de mosaico. El MP4 se guarda sin audio a 1920 × 1080.

| Calidad | H.264 / AVC | H.265 / HEVC |
| --- | --- | --- |
| Ahorro de espacio | 6 Mb/s | 4 Mb/s |
| Equilibrada | 12 Mb/s | 8 Mb/s |
| Alta calidad | 24 Mb/s | 16 Mb/s |

Son tasas objetivo por archivo. Para priorizar compatibilidad empieza con H.264. Para ahorrar espacio prueba H.265. La grabación automática se inicia al recibir imagen tras conectar el canal. La opción de baja latencia se aplica al reconectar. Si los FPS bajan al usar varios canales, desactívala y vuelve a conectar. El vídeo de entrada por USB sigue siendo H.264.

En Windows, la grabación depende de los codificadores disponibles en Media Foundation. Si falla HEVC, prueba H.264.

Pulsa el icono de cámara en Mac o **PNG** en Windows para guardar una captura del canal sin los controles. La carpeta **Goggle 3 LiveView** está en Películas en Mac y en Vídeos en Windows. Las grabaciones antiguas de Multi se conservan en su carpeta original.

## Carreras y retransmisión

- **Multi.** Pulsa la imagen de un piloto para ampliarlo. Los otros tres siguen visibles. Pulsa una miniatura para cambiar el piloto destacado o vuelve al mosaico. Con las teclas **1–4** cambias de piloto sin detener la grabación. El MP4 del conjunto conserva el 2×2.
- **Pilotos.** Guarda nombres, colores y posiciones. Desconecta los canales para cambiar de perfil y comprueba la asignación USB antes de la salida. Si deja de llegar vídeo, el aviso muestra la duración del corte. Reconectar el canal puede cerrar la grabación actual.
- **Salida para OBS.** Elige **Mosaico**, **Un piloto** o **Seguir visor** y revisa la vista previa. Para dejar solo la imagen, mantén **Mostrar datos** apagado. Actívalo para elegir qué pilotos llevan rótulos. Los gráficos que forman parte del vídeo de las gafas siguen visibles. Pulsa **Abrir salida** y captura esa ventana en OBS sin el cursor. La X del panel permite volver al visor y mantener la salida abierta. Los cambios se aplican al momento. Usa **Cerrar salida** para retirar la ventana. Configura la emisión y el audio en OBS.
- **Tiempos.** Abre la tabla independiente para ver las vueltas completadas, el cronómetro en curso, la última vuelta y la mejor de cada piloto. El primer paso por meta inicia la cuenta. Cada paso posterior cierra una vuelta e inicia otra. Para marcar manualmente utiliza la bandera del piloto o pulsa **Opción + 1–4** en Mac y **Mayús + 1–4** en Windows. Para una nueva salida reinicia los cronómetros. Guarda el informe de sesión antes de cerrar para conservar tiempos, cortes, FPS y descartes locales. Un fotograma omitido en la vista previa no demuestra pérdida en el enlace de radio.
- **Cronometraje.** Conecta primero las cámaras y después el cronómetro. Usa la IPv4 privada del equipo en la red local de confianza o 127.0.0.1 en el mismo ordenador. Las consultas son HTTP de solo lectura y no envían imágenes, credenciales ni nombres. El programa consulta aproximadamente cada segundo y calcula los intervalos con las marcas de origen. Se ignoran los pasos anteriores al conectar. Para cambiar de manga o corregir los tiempos, detén la lectura y vuelve a conectar. Evita combinar marcas manuales y externas en la misma manga.
- **RotorHazard.** Selecciona un puesto distinto por piloto. Puerto habitual 5000. La lectura en directo requiere que el servidor entregue los pasos en `/api/race/current`. Si esa ruta falla, consulta una manga guardada con su ID y ronda. La consulta muestra los intervalos sin cambiar la sesión.
- **FPVTrackside.** Selecciona una carrera en una versión con API REST v1 y activa el servidor HTTP. Puerto habitual 8080. Usa nombres idénticos y únicos en ambos programas. La lectura utiliza `/api/v1/races/current`. Si el organizador utiliza LapRF, los datos llegan a través de FPVTrackside. Esta versión no controla directamente el dispositivo.
- **Vídeo.** Activa la repetición antes de conectar. Guarda hasta 30 segundos por canal en MP4 H.264 sin recomprimir, desde un fotograma clave completo. El búfer está limitado a unos 64 MiB por piloto. La duración puede ser menor según la señal. Para sesiones largas divide el MP4 cada 5 o 10 minutos. Si la sesión se interrumpe, los segmentos ya cerrados permanecen guardados.
- **Rendimiento.** Antes de la carrera prueba el codificador con canales sintéticos. La recomendación depende del equipo y del perfil. Prueba también el montaje real con OBS y todas las grabaciones. El tiempo libre estimado depende del espacio disponible y de las tasas objetivo de los archivos activos.

## Actualizaciones

Las versiones antiguas requieren una primera instalación manual. Desde FPV Studio, pulsa **Actualizar** para consultar GitHub. Si hay una versión compatible, confirma la descarga. La app comprueba el SHA-256 del paquete y guarda el archivo verificado en Descargas. Detén las grabaciones y cierra FPV Studio.

- En Mac, cierra también SimView, abre el DMG y sustituye la aplicación. La compilación de Mac tiene firma local y carece de notarización de Apple.
- En Windows, extrae el ZIP en una carpeta nueva y abre **FPV Studio.exe** desde ella. Las preferencias y grabaciones se conservan fuera de esa carpeta.
