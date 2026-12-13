# FPV Studio 0.6.1 para Windows

[English](README.md) · [Guía visual de conexión](https://knpuma.github.io/goggle-3-liveview/es.html#configurar) · [Versiones oficiales](https://github.com/knpuma/goggle-3-liveview/releases)

FPV Studio reúne **LiveView** y **Multi**. La tarjeta de SimView aparece desactivada en Windows. SimView requiere un Mac con Apple Silicon.

## Primera instalación

Los visores anteriores requieren una primera descarga manual. Consulta **Configuración → Sistema → Acerca de → Tipo de sistema** y descarga el paquete que corresponda a tu equipo.

| Equipo | Archivo en GitHub |
| --- | --- |
| Intel o AMD, x64 | [FPV-Studio-Windows-x64.zip](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.6.1/FPV-Studio-Windows-x64.zip) |
| Windows en ARM64 | [FPV-Studio-Windows-arm64.zip](https://github.com/knpuma/goggle-3-liveview/releases/download/v0.6.1/FPV-Studio-Windows-arm64.zip) |

Cierra los visores anteriores. Pulsa **Extraer todo**, elige una carpeta nueva y abre **FPV Studio.exe**. Conserva todos los archivos juntos. Ambos paquetes incluyen español e inglés, .NET 10.0.16 con WPF y el decodificador FFmpeg. Pulsa **ES** o **EN** para cambiar de idioma. Se recomienda Windows 11.

## Conectar las gafas

1. Enciende cada par de DJI Goggles 3 y conéctalo al PC con un cable USB de datos.
2. En las gafas, activa **Configuración → Acerca de → Conexión por cable OTG**. Empuja el botón 5D hacia atrás y activa la opción de compartir la vista en directo con el dispositivo móvil por Wi-Fi. El PC recibe el vídeo por USB y puede seguir conectado a su red Wi-Fi habitual.
3. Si no tienes un dron vinculado, activa **Grabación de la vista de cámara** en **Configuración → Cámara → Configuración avanzada de la cámara** para ver la pantalla de las gafas.
4. Abre **LiveView** para ver un canal o **Multi** para el mosaico de 2×2. Asigna un USB distinto a cada canal, escribe el nombre de cada piloto y pulsa **Conectar** o **Conectar todas**. Windows puede pedir permiso de administrador para configurar el adaptador USB de las gafas seleccionadas.

Usa las gafas como pantalla principal durante el vuelo. Si falta imagen, desconecta el canal afectado, reinicia la vista compartida en las gafas y vuelve a conectar. Si el contador USB sigue a cero, revisa el cable de datos y el adaptador de red RNDIS de Microsoft en el Administrador de dispositivos. Conserva el controlador RNDIS.

## Controles de la sesión

- **LiveView** muestra la señal de unas gafas. Pulsa **Inicio** para cambiar entre LiveView y Multi sin interrumpir las sesiones activas. **Volver a la sesión** recupera el visor. **REC** indica qué se está grabando.
- Pulsa **⛶** para ampliar un canal o la vista completa. Vuelve con **Esc** o **F11**. **Salida limpia** muestra la señal de LiveView o, en Multi, un piloto o el mosaico sin controles para OBS u otra pantalla. Arrástrala para moverla, haz doble clic para maximizarla y pulsa **Esc** en ella para cerrarla. Los gráficos integrados en la señal seguirán visibles.
- **PNG** guarda una captura. **Grabar** guarda un canal. **Grabar mosaico** en Multi guarda el conjunto a una tasa objetivo de 30 fps, aunque luego veas un solo canal. Puedes grabar canales y mosaico a la vez si el equipo admite suficientes codificaciones simultáneas.
- Pulsa **Parar** o **Parar mosaico** y espera a que aparezca **Guardado** antes de cerrar. **Carpeta** abre **Vídeos → Goggle 3 LiveView**, donde encontrarás las capturas PNG y los MP4 de 1920 × 1080 sin audio. Las grabaciones de la versión independiente de Multi se conservan en su carpeta original.

## Multi · Carreras y retransmisión

- **Multi.** Pulsa la imagen de un piloto para ampliarlo. Los otros tres siguen visibles. Pulsa una miniatura para cambiar el piloto destacado o vuelve al mosaico. Con las teclas **1–4** cambias de piloto sin detener la grabación. El MP4 del conjunto conserva el 2×2.
- **Pilotos.** Guarda nombres, colores y posiciones. Desconecta los canales para cambiar de perfil y comprueba la asignación USB antes de la salida. Si deja de llegar vídeo, el aviso muestra la duración del corte. Reconectar el canal puede cerrar la grabación actual.
- **Salida para OBS.** Elige **Mosaico**, **Un piloto** o **Seguir visor** y revisa la vista previa. Para dejar solo la imagen, mantén **Mostrar datos** apagado. Actívalo para elegir qué pilotos llevan rótulos. Los gráficos que forman parte del vídeo de las gafas siguen visibles. Pulsa **Abrir salida** y captura esa ventana en OBS sin el cursor. La X del panel permite volver al visor y mantener la salida abierta. Los cambios se aplican al momento. Usa **Cerrar salida** para retirar la ventana. Configura la emisión y el audio en OBS.
- **Tiempos.** Abre la tabla independiente para ver las vueltas completadas, el cronómetro en curso, la última vuelta y la mejor de cada piloto. El primer paso por meta inicia la cuenta. Cada paso posterior cierra una vuelta e inicia otra. Para marcar manualmente utiliza la bandera del piloto o pulsa **Mayús + 1–4**. Con **L** marcas al piloto seleccionado. Para una nueva salida reinicia los cronómetros. Guarda el informe de sesión antes de cerrar para conservar tiempos, cortes, FPS y descartes locales. Un fotograma omitido en la vista previa no demuestra pérdida en el enlace de radio.
- **Cronometraje.** Conecta primero las cámaras y después el cronómetro. Usa la IPv4 privada del equipo en la red local de confianza o 127.0.0.1 en el mismo ordenador. Las consultas son HTTP de solo lectura y no envían imágenes, credenciales ni nombres. El programa consulta aproximadamente cada segundo y calcula los intervalos con las marcas de origen. Se ignoran los pasos anteriores al conectar. Para cambiar de manga o corregir los tiempos, detén la lectura y vuelve a conectar. Evita combinar marcas manuales y externas en la misma manga.
- **RotorHazard.** Selecciona un puesto distinto por piloto. Puerto habitual 5000. La lectura en directo requiere que el servidor entregue los pasos en `/api/race/current`. Si esa ruta falla, consulta una manga guardada con su ID y ronda. La consulta muestra los intervalos sin cambiar la sesión.
- **FPVTrackside.** Selecciona una carrera en una versión con API REST v1 y activa el servidor HTTP. Puerto habitual 8080. Usa nombres idénticos y únicos en ambos programas. La lectura utiliza `/api/v1/races/current`. Si el organizador utiliza LapRF, los datos llegan a través de FPVTrackside. Esta versión no controla directamente el dispositivo.
- **Vídeo.** Activa la repetición antes de conectar. Guarda hasta 30 segundos por canal en MP4 H.264 sin recomprimir, desde un fotograma clave completo. El búfer está limitado a unos 64 MiB por piloto. La duración puede ser menor según la señal. Para sesiones largas divide el MP4 cada 5 o 10 minutos. Si la sesión se interrumpe, los segmentos ya cerrados permanecen guardados.
- **Rendimiento.** Antes de la carrera prueba el codificador con canales sintéticos. La recomendación depende del equipo y del perfil. Prueba también el montaje real con OBS y todas las grabaciones. El tiempo libre estimado depende del espacio disponible y de las tasas objetivo de los archivos activos.

## Grabación y latencia

En cualquiera de los visores, pulsa el botón que muestra el códec y la tasa de bits, elige un perfil y pulsa **Aplicar**. La tasa y la estimación de espacio corresponden a cada archivo nuevo. Las grabaciones en curso conservan sus ajustes.

| Calidad | H.264 / AVC | H.265 / HEVC |
| --- | --- | --- |
| Ahorro de espacio | 6 Mb/s | 4 Mb/s |
| Equilibrada | 12 Mb/s | 8 Mb/s |
| Alta calidad | 24 Mb/s | 16 Mb/s |

La grabación depende de los codificadores disponibles en Windows Media Foundation. Si falla HEVC, prueba H.264. Si se pierden fotogramas al grabar varios canales, reduce la cantidad de grabaciones simultáneas o baja la calidad. El vídeo de entrada por USB sigue en H.264.

- **Grabar al recibir imagen tras conectar** inicia la grabación del canal al llegar la primera imagen.
- **Baja latencia** se aplica al reconectar. Si bajan los FPS con varios canales, desactívala y vuelve a conectar.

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

Desde la raíz del repositorio y con el SDK de .NET 10, elige la arquitectura deseada. El script de PowerShell ejecuta las pruebas de Multi y requiere una carpeta de salida nueva o vacía para cada arquitectura.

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
