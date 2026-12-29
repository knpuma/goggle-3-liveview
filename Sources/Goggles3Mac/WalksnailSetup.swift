import MultiCore
import Network
import SwiftUI

struct WalksnailSetup: View {
    @ObservedObject var model: MultiModel
    @ObservedObject var slot: ViewerModel
    @Environment(\.dismiss) private var dismiss
    @State private var adapter: String
    @State private var address: String
    @State private var port: String
    @State private var adapters: [String: String] = [:]
    @State private var monitor: NWPathMonitor?

    @State private var router: Bool
    @State private var routerAddress = "192.168.10.1"
    @State private var firstPort = "8551"
    @State private var pilots: Int

    init(model: MultiModel, slot: ViewerModel, router: Bool = false) {
        _router = State(initialValue: router)
        let free = model.slots.dropFirst(slot.id).prefix { $0.source == nil && !$0.running && !$0.finalizingRecording }
        _pilots = State(initialValue: max(2, free.count))
        self.model = model
        self.slot = slot
        let config: WalksnailEndpoint
        if case .walksnail(let endpoint) = slot.source { config = endpoint }
        else { config = WalksnailEndpoint(interface: "") }
        _adapter = State(initialValue: config.interface)
        _address = State(initialValue: config.address)
        _port = State(initialValue: String(config.port))
    }

    private var endpoint: WalksnailEndpoint {
        let host = (router ? routerAddress : address).trimmingCharacters(in: .whitespaces)
        let number = router ? firstPort : port
        return WalksnailEndpoint(interface: adapter, address: host,
                                 port: number.allSatisfy(\.isNumber) ? UInt16(number) ?? 0 : 0)
    }

    private var warning: String? {
        if adapter.isEmpty || adapters[adapter] == nil {
            return tr("Selecciona un adaptador conectado.", "Select a connected adapter.")
        }
        if router {
            if case .failure(let issue) = model.routerPlan(endpoint, from: slot.id, count: pilots) { return issue.hint }
            return nil
        }
        if !endpoint.isValid { return tr("Revisa la IPv4 privada y el puerto (1–65535).", "Check the private IPv4 and port (1–65535).") }
        if !model.available(.walksnail(endpoint), slot: slot.id) {
            return tr("Otra cámara ya usa esa conexión.", "Another camera already uses this connection.")
        }
        return nil
    }

    private var routerPreview: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text(tr("Pilotos", "Pilots")).font(.headline)
                Spacer()
                Picker(tr("Pilotos", "Pilots"), selection: $pilots) {
                    ForEach(2...max(2, model.slots.count - slot.id), id: \.self) { Text(String($0)).tag($0) }
                }.pickerStyle(.segmented).frame(width: 150).labelsHidden()
            }
            ForEach(0..<pilots, id: \.self) { offset in
                let channel = model.slots[slot.id + offset]
                let busy = channel.source != nil || channel.running || channel.recording || channel.finalizingRecording
                let port = Int(endpoint.port) + offset
                HStack {
                    Text(String(format: "%02d", channel.id + 1)).font(Circuit.mono(13)).foregroundStyle(Circuit.lime)
                    Text(channel.name).lineLimit(1)
                    Spacer()
                    if busy {
                        Text(tr("Ocupado", "In use")).foregroundStyle(.orange)
                    } else if port > 65535 || endpoint.port == 0 {
                        Text(tr("Puerto no válido", "Invalid port")).foregroundStyle(.orange)
                    } else {
                        Text(endpoint.address + ":\(port)").font(Circuit.mono(13)).lineLimit(1)
                    }
                }
            }
            Text(tr("Asignar prepara los canales. Pulsa Conectar para iniciar el vídeo.",
                    "Assign prepares the channels. Select Connect to start video."))
                .font(.caption).foregroundStyle(.secondary)
        }.padding(14).background(Circuit.base, in: RoundedRectangle(cornerRadius: 10))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Label("Walksnail Goggles X · Wi-Fi", systemImage: "wifi").font(.title2.bold())
            if slot.id + 1 < model.slots.count {
                Picker(tr("Conexión", "Connection"), selection: $router) {
                    Text(tr("Individual", "Single")).tag(false)
                    Text(tr("Router · varios pilotos", "Router · multiple pilots")).tag(true)
                }.pickerStyle(.segmented).labelsHidden()
            }
            if router {
                Text(tr("El router debe entregar una señal por gafa en la misma IP y en puertos consecutivos. Conecta el Mac a esa red privada.",
                        "Your router must provide one feed per headset on the same IP and consecutive ports. Connect your Mac to that private network."))
                    .fixedSize(horizontal: false, vertical: true)
            } else {
                Text(slot.name).foregroundStyle(Circuit.lime).lineLimit(1)
                Text(tr("Activa Compartir en las gafas. Conecta el Mac a su red Wi-Fi y cierra otros visores antes de conectar el canal.",
                        "Enable sharing on the goggles. Join their Wi-Fi network on your Mac and close other viewers before connecting the channel."))
                    .fixedSize(horizontal: false, vertical: true)
            }
            Picker(tr("Adaptador de red", "Network adapter"), selection: $adapter) {
                Text(tr("Seleccionar…", "Select…")).tag("")
                if !adapter.isEmpty && adapters[adapter] == nil {
                    Text(adapter + tr(" · Sin conexión", " · Disconnected")).tag(adapter)
                }
                ForEach(adapters.keys.sorted(), id: \.self) { key in Text(adapters[key] ?? key).tag(key) }
            }
            HStack(spacing: 20) {
                LabeledContent(tr("IPv4 privada", "Private IPv4")) {
                    TextField(router ? "192.168.10.1" : "192.168.42.1", text: router ? $routerAddress : $address)
                }
                LabeledContent(router ? tr("Primer puerto", "First port") : tr("Puerto", "Port")) {
                    TextField(router ? "8551" : "554", text: router ? $firstPort : $port).frame(width: 72)
                }
            }.textFieldStyle(.roundedBorder)
            if router {
                routerPreview
            } else {
                Text(tr("Para varias gafas, usa un adaptador Wi-Fi por red o puentes con direcciones o puertos distintos en una red privada.",
                        "For several goggles, use one Wi-Fi adapter per network or bridges with distinct addresses or ports on a private network."))
                    .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
            Divider()
            HStack {
                Text(warning ?? "RTSP · TCP · H.264").font(.caption)
                    .foregroundStyle(warning == nil ? Circuit.lime : Color.orange)
                Spacer()
                Button(tr("Cancelar", "Cancel")) { dismiss() }.keyboardShortcut(.cancelAction)
                Button(tr("Asignar", "Assign")) {
                    guard warning == nil else { return }
                    if router {
                        guard model.assignRouter(endpoint, from: slot.id, count: pilots) else { return }
                    } else { model.select(.walksnail(endpoint), slot: slot.id) }
                    dismiss()
                }.keyboardShortcut(.defaultAction).disabled(warning != nil || slot.running || slot.finalizingRecording)
            }
        }
        .padding(24).frame(width: 530).background(Circuit.panel).preferredColorScheme(.dark)
        .onAppear {
            let pathMonitor = NWPathMonitor()
            monitor = pathMonitor
            pathMonitor.pathUpdateHandler = { path in
                let options = WalksnailWiFi.adapters(path).map { ($0.name, ($0.type == .wifi ? "Wi-Fi" : "Ethernet") + " · " + $0.name) }
                Task { @MainActor in
                    adapters = Dictionary(options, uniquingKeysWith: { first, _ in first })
                }
            }
            pathMonitor.start(queue: .main)
        }
        .onDisappear { monitor?.cancel(); monitor = nil }
    }
}
