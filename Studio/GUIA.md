# FPV Studio 0.8.2

**Inicio** permite cambiar de aplicación. Antes de abrir SimView, detén las entradas de vídeo, espera a que se guarden las grabaciones y cierra las ventanas de salida y tiempos.

## LiveView y Multi

- **LiveView** recibe una señal DJI. Activa OTG y la vista compartida en las gafas. Conéctalas por USB, elige el dispositivo y pulsa **Conectar**.
- **Multi** admite cuatro señales independientes. Combina DJI, Walksnail por RTSP y capturadoras UVC compatibles con HDMI o AV. Conecta las capturadoras de una en una para identificarlas. Si varias comparten un bus USB saturado, reparte las conexiones entre controladores. En Windows, la configuración inicial del adaptador DJI puede solicitar permisos de administrador.
- La vista previa de LiveView y Multi se actualiza al recibir imágenes. En el modo normal puede recuperar un fotograma pendiente tras una pausa breve. Con baja latencia da prioridad a la imagen más reciente.
- Para destacar a un piloto, pulsa su imagen o las teclas **1–4**. Las demás señales permanecen a la derecha. Vuelve al mosaico con **Esc**. La grabación del mosaico mantiene el 2×2.
- Edita los nombres de los pilotos durante la carrera. **Pilotos** permite guardar perfiles con nombres, colores y posiciones. Revisa las asignaciones USB al iniciar una sesión.
- En **OBS**, elige una fuente y los rótulos visibles. **Solo imagen** oculta los elementos de FPV Studio. El OSD que ya venía en la señal permanece visible. Abre la salida y captura la ventana **FPV Studio · OBS** en OBS.
- **Tiempos** abre la clasificación en directo. El primer paso inicia el reloj y los siguientes cierran vueltas. Marca los pasos con **Vuelta**, con Opción + 1–4 en Mac o con Mayús + 1–4 en Windows. También puedes conectar RotorHazard o FPVTrackside en una red privada. Exporta el informe antes de salir.
- Elige H.264 o H.265 en **Vídeo** antes de grabar. La disponibilidad de cada codificador depende del equipo. Las capturas y grabaciones se guardan en la carpeta **Goggle 3 LiveView** de Películas o Vídeos. El diagnóstico sintético mide los codificadores. Antes del evento prueba todas las entradas y la emisión real de OBS durante al menos 30 minutos.

## SimView

Disponible en Mac con Apple Silicon. **Prueba local** comprueba la codificación y la reproducción en el propio Mac. Para enviar vídeo a las gafas necesitas el receptor Eyepiece activo y conexión USB. Si todavía no está preparado, revisa las indicaciones del asistente original antes de continuar. La instalación del receptor modifica las gafas. Elige la ventana del simulador o la pantalla completa y concede permiso de grabación de pantalla a FPV Studio cuando macOS lo solicite.

## Actualización

En Inicio, pulsa **Actualizar**. Si GitHub ofrece una versión compatible, confirma la descarga. El archivo se guarda en Descargas tras verificar el SHA-256. Cierra la aplicación antes de sustituirla. En Windows extrae todos los archivos del ZIP juntos.
