# FPV Studio 0.8.5

**Inicio** permite cambiar de aplicación. Antes de abrir SimView, detén las entradas de vídeo, espera a que se guarden las grabaciones y cierra las ventanas de salida y tiempos.

## LiveView y Multi

- **LiveView** · Elige una señal DJI por USB, vídeo analógico AV/CVBS o HDMI de Walksnail con una capturadora UVC, o Walksnail Goggles X por RTSP experimental. Pulsa **Conectar**. La selección de LiveView conserva las asignaciones de Multi.
- **Multi** admite cuatro señales independientes. Combina DJI, Walksnail por RTSP y capturadoras UVC compatibles con HDMI o AV. Conecta las capturadoras de una en una para identificarlas. Si varias comparten un bus USB saturado, reparte las conexiones entre controladores. En Windows, la configuración inicial del adaptador DJI puede solicitar permisos de administrador.
- La vista previa de LiveView y Multi se actualiza al recibir imágenes. En el modo normal puede recuperar un fotograma pendiente tras una pausa breve. Con baja latencia da prioridad a la imagen más reciente.
- Para destacar a un piloto, pulsa su imagen o las teclas **1–4**. Las demás señales permanecen a la derecha. Vuelve al mosaico con **Esc**. La grabación del mosaico mantiene el 2×2.
- Edita los nombres de los pilotos durante la carrera. **Pilotos** permite guardar perfiles con nombres, colores y posiciones. Revisa las asignaciones USB al iniciar una sesión.
- En **OBS**, elige una fuente y los rótulos visibles. **Solo imagen** oculta los elementos de FPV Studio. El OSD que ya venía en la señal permanece visible. Abre la salida y captura la ventana **FPV Studio · OBS** en OBS.
- **Tiempos** abre la clasificación en directo. El primer paso inicia el reloj y los siguientes cierran vueltas. Marca los pasos con **Vuelta**, con Opción + 1–4 en Mac o con Mayús + 1–4 en Windows. También puedes conectar RotorHazard o FPVTrackside en una red privada. Exporta el informe antes de salir.
- Elige Automático, H.264 o H.265 en **Vídeo** antes de grabar. La disponibilidad de cada codificador depende del equipo. Las capturas y grabaciones se guardan en la carpeta **Goggle 3 LiveView** de Películas o Vídeos. El diagnóstico sintético mide los codificadores. Antes del evento prueba todas las entradas y la emisión real de OBS durante al menos 30 minutos.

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

En Mac, la grabación solicita aceleración de VideoToolbox y recurre a la selección automática si hace falta. El mosaico puede usar Metal con capturadoras o entradas mixtas. Cuando todas las señales son NV12, el motor compone el mosaico directamente en los planos del codificador.

## SimView

Disponible en Mac con Apple Silicon. **Prueba local** comprueba la codificación y la reproducción en el propio Mac. Para enviar vídeo a las gafas necesitas el receptor Eyepiece activo y conexión USB. Si todavía no está preparado, revisa las indicaciones del asistente original antes de continuar. La instalación del receptor modifica las gafas. Elige la ventana del simulador o la pantalla completa y concede permiso de grabación de pantalla a FPV Studio cuando macOS lo solicite.

## Actualización

En Inicio, pulsa **Actualizar**. Si GitHub ofrece una versión compatible, confirma la descarga. El archivo se guarda en Descargas tras verificar el SHA-256. Cierra la aplicación antes de sustituirla. En Windows extrae todos los archivos del ZIP juntos.
