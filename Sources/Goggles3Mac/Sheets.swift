import SwiftUI

struct UpdateView: View {
    @Environment(\.dismiss) private var dismiss
    @State private var update: Update?
    @State private var task: Task<Void, Never>?
    @State private var saved: URL?
    @State private var details = ""
    @State private var failed = false

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Label(tr("Actualizaciones", "Updates"), systemImage: "arrow.triangle.2.circlepath")
                .font(.title2.bold()).foregroundStyle(.mint)
            Text("FPV Studio   ·   \(Update.installed)").font(.headline)
            HStack {
                if task != nil { ProgressView().controlSize(.small) }
                Text(details).fixedSize(horizontal: false, vertical: true)
            }
            HStack {
                Link(
                    tr("Versiones oficiales", "Official releases"),
                    destination: URL(string: Update.repository)!)
                Spacer()
                Button(task == nil ? tr("Cerrar", "Close") : tr("Cancelar", "Cancel")) {
                    task?.cancel()
                    dismiss()
                }.keyboardShortcut(.cancelAction)
                if let saved {
                    Button(tr("Mostrar en Finder", "Show in Finder")) {
                        NSWorkspace.shared.activateFileViewerSelecting([saved])
                    }.keyboardShortcut(.defaultAction)
                } else if task == nil, let update {
                    Button(tr("Descargar", "Download") + " \(update.version)") { perform(update) }
                        .keyboardShortcut(.defaultAction)
                } else if failed {
                    Button(tr("Reintentar", "Retry")) { perform(nil) }
                }
            }
        }.padding(26).frame(width: 475).onAppear { perform(nil) }.onDisappear { task?.cancel() }
    }

    private func perform(_ item: Update?) {
        failed = false
        details =
            item == nil
            ? tr("Buscando en GitHub…", "Checking GitHub…")
            : tr("Descargando y verificando el DMG…", "Downloading and verifying the DMG…")
        task = Task {
            defer { task = nil }
            do {
                if let item {
                    saved = try await item.download(to: .downloadsDirectory)
                    details = tr(
                        "Descarga verificada (SHA-256). Cierra FPV Studio y SimView, abre el DMG de Descargas y arrastra FPV Studio a Aplicaciones para sustituir la versión anterior.",
                        "Download verified (SHA-256). Quit FPV Studio and SimView, open the DMG in Downloads and drag FPV Studio to Applications to replace the previous version."
                    )
                } else {
                    update = try await Update.check()
                    details =
                        update == nil
                        ? tr("No hay una versión más reciente para este Mac.", "No newer version for this Mac.")
                        : tr(
                            "Hay una actualización disponible para este Mac.",
                            "An update is available for this Mac.")
                }
            } catch {
                failed = true
                switch error {
                case Update.Failure.integrity:
                    details = tr(
                        "No se pudo verificar el paquete. Descarga descartada.",
                        "Package verification failed. Download discarded.")
                case Update.Failure.rateLimit:
                    details = tr(
                        "Límite de GitHub alcanzado. Vuelve a intentarlo más tarde.",
                        "GitHub rate limit reached. Try again later.")
                default:
                    details = tr(
                        "No se pudo completar la operación. Comprueba la conexión y el acceso a Descargas.",
                        "Operation failed. Check your connection and Downloads permissions.")
                }
            }
        }
    }
}

struct Tutorial: View {
    let liveOnly: Bool
    @Environment(\.dismiss) private var dismiss
    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text(liveOnly ? tr("Prepara tus Goggles 3", "Set up your Goggles 3") : tr("Fuentes de vídeo", "Video inputs")).font(.title.bold())
            ScrollView {
            VStack(alignment: .leading, spacing: 12) {
            if !liveOnly {
                Text("Walksnail Goggles X · Wi-Fi").font(.headline)
                Text(tr("Activa Compartir y conecta el Mac a la red de las gafas. Cierra otros visores. Elige Walksnail Goggles X · Wi-Fi, selecciona el adaptador y pulsa Asignar y Conectar. Usa un adaptador por red o puentes con IP o puertos distintos. Si se corta la señal, espera unos segundos antes de reconectar.",
                        "Enable sharing and join the goggles’ network on your Mac. Close other viewers. Choose Walksnail Goggles X · Wi-Fi, select the adapter, then Assign and Connect. Use one adapter per network or bridges with distinct IPs or ports. If the feed drops, wait a few seconds before reconnecting."))
                Text(tr("Capturadoras HDMI y AV/CVBS", "HDMI and AV/CVBS capture")).font(.headline)
                Text(tr("Conecta HDMI OUT de las Walksnail o la salida AV del receptor analógico a una capturadora UVC compatible. Los receptores con salida UVC van directamente por USB. Elige una entrada distinta por piloto y pulsa Conectar. Permite el acceso a la cámara cuando lo pida macOS.",
                        "Connect Walksnail HDMI OUT or the analog receiver’s AV output to a compatible UVC capture device. UVC receivers connect directly via USB. Choose a separate input per pilot and press Connect. Allow camera access when prompted by macOS."))
                Text(tr("Cada capturadora tiene un código UVC. Conéctalas de una en una para identificarlas. Si se corta el vídeo, usa puertos de distintos controladores USB. La repetición de 30 s solo está disponible para DJI.",
                        "Each capture device has a UVC code. Plug them in one by one to identify them. If video drops, try ports on different USB controllers. The 30 s replay is available for DJI only."))
                Divider()
                Text("DJI Goggles 3").font(.headline)
            }
            Text(
                tr(
                    "1. Conecta cada par de gafas al Mac con un cable USB de datos. En Configuración → Acerca de, activa Conexión por cable OTG.",
                    "1. Connect each pair of goggles with a USB data cable. Enable OTG Wired Connection under Settings → About."
                ))
            Text(
                tr(
                    "2. Empuja el botón 5D hacia atrás y activa Compartir la vista en directo con el dispositivo móvil por Wi-Fi. El vídeo llega por USB.",
                    "2. Push the 5D button backward and enable liveview sharing to a mobile device via Wi-Fi. Video travels over USB."
                ))
            Text(
                tr(
                    "3. Sin dron, activa Grabación de la vista de cámara en Configuración → Cámara → Configuración avanzada de la cámara.",
                    "3. Without an aircraft, enable Camera View Recording in Settings → Camera → Advanced Camera Settings."
                ))
            if liveOnly {
                Text(tr("4. Selecciona las gafas y pulsa Conectar. Usa Grabar para guardar el vídeo y OBS para enviar la imagen a una ventana de captura.",
                        "4. Select your goggles and click Connect. Record saves video and OBS opens an output for window capture."))
                Divider()
            } else {
                Text(
                    tr(
                        "4. Selecciona un USB distinto en cada canal y pulsa Conectar. Si se corta el vídeo, vuelve a activar la vista compartida y selecciona de nuevo el puerto.",
                        "4. Choose a different USB port per channel and click Connect. If video stops, restart LiveView sharing and select the port again."
                    ))
                Divider()
                Text(
                    tr(
                        "En Multi, pulsa el nombre para editarlo y confirma con Intro. En OBS elige Solo imagen, Solo nombres o Con datos. Pulsa una imagen o 1–4 para ampliarla. Repite para volver a 2×2. OBS permite fijar otra vista y ocultar los datos de FPV Studio. Esc sale de pantalla completa.",
                        "In Multi, select a name to edit it and press Return. In OBS, choose Video only, Names only or With data. Click a feed or press 1–4 to enlarge it. Repeat to return to the grid. OBS can show a separate view and hide FPV Studio data. Esc exits fullscreen."
                    ))
                Text(
                    tr(
                        "Pulsa Vuelta o ⌥1–4 al pasar por meta. El primer paso inicia el cronómetro. Los siguientes marcan vueltas. Consulta Tiempos o inicia otra manga en Ajustes.",
                        "Click Lap or press ⌥1–4 at the finish line. The first crossing starts the timer. Subsequent crossings mark laps. Open Live timing or start a new heat in Settings."
                    ))
            }
            Text(
                tr(
                    "Los MP4 sin audio y las capturas PNG van a Películas → Goggle 3 LiveView. Espera al aviso de guardado. Usa las gafas como pantalla principal al volar.",
                    "Silent MP4 and PNG files go to Movies → Goggle 3 LiveView. Wait for saving to finish. Fly using the goggles as your primary display."
                ))
            #if arch(arm64)
                Text(
                    tr(
                        "SimView transmite en el sentido inverso. Cierra las conexiones antes de abrirlo. Al iniciar su primera transmisión instala su receptor en las gafas.",
                        "SimView streams in the opposite direction. Disconnect before opening it. Starting its first stream installs its receiver on the goggles."
                    ))
            #endif
            }.frame(maxWidth: .infinity, alignment: .leading).padding(.trailing, 10)
            }.frame(height: 395)
            HStack {
                Link(
                    tr("Manual oficial DJI", "Official DJI manual"),
                    destination: URL(
                        string: tr(
                            "https://dl.djicdn.com/downloads/DJI_Goggles_3/20240528/DJI_Goggles_3_User_Manual_ES.pdf",
                            "https://dl.djicdn.com/downloads/DJI_Goggles_3/DJI_Goggles_3_User_Manual_EN.pdf"))!)
                Spacer()
                Button(tr("Entendido", "Got it")) { dismiss() }.keyboardShortcut(.defaultAction)
            }
        }.padding(26).frame(width: 610)
    }
}

struct Diagnostics: View {
    @ObservedObject var model: MultiModel
    @Environment(\.dismiss) private var dismiss
    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(tr("Diagnóstico USB", "USB diagnostics")).font(.title.bold())
            Text("DJI Goggles 3 · \(model.devices.count) USB")
            if model.layout == .multi { Text(tr("Capturadoras", "Capture devices") + " · \(model.captures.count) UVC") }
            ScrollView {
                ForEach(model.layout == .single ? [model.slots[model.channel]] : model.slots) { slot in
                    Text("\(slot.name) · \(slot.status)\n\(slot.log)").font(.caption.monospaced())
                        .textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            Button(tr("Cerrar", "Close")) { dismiss() }.keyboardShortcut(.cancelAction)
        }.padding(24).frame(width: 680, height: 420)
    }
}
