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

    init(model: MultiModel, slot: ViewerModel) {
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
        WalksnailEndpoint(interface: adapter, address: address.trimmingCharacters(in: .whitespaces),
                          port: port.allSatisfy(\.isNumber) ? UInt16(port) ?? 0 : 0)
    }

    private var warning: String? {
        if adapter.isEmpty || adapters[adapter] == nil {
            return tr("Selecciona un adaptador conectado.", "Select a connected adapter.")
        }
        if !endpoint.isValid { return tr("Revisa la IPv4 privada y el puerto (1–65535).", "Check the private IPv4 and port (1–65535).") }
        if !model.available(.walksnail(endpoint), slot: slot.id) {
            return tr("Otra cámara ya usa esa conexión.", "Another camera already uses this connection.")
        }
        return nil
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Label("Walksnail Goggles X · Wi-Fi", systemImage: "wifi").font(.title2.bold())
            Text(slot.name).foregroundStyle(Circuit.lime).lineLimit(1)
            Text(tr("Activa Compartir en las gafas. Conecta el Mac a su red Wi-Fi y cierra otros visores antes de conectar el canal.",
                    "Enable sharing on the goggles. Join their Wi-Fi network on your Mac and close other viewers before connecting the channel."))
                .fixedSize(horizontal: false, vertical: true)
            Picker(tr("Adaptador de red", "Network adapter"), selection: $adapter) {
                Text(tr("Seleccionar…", "Select…")).tag("")
                if !adapter.isEmpty && adapters[adapter] == nil {
                    Text(adapter + tr(" · Sin conexión", " · Disconnected")).tag(adapter)
                }
                ForEach(adapters.keys.sorted(), id: \.self) { key in Text(adapters[key] ?? key).tag(key) }
            }
            HStack(spacing: 20) {
                LabeledContent(tr("IPv4 privada", "Private IPv4")) { TextField("192.168.42.1", text: $address) }
                LabeledContent(tr("Puerto", "Port")) { TextField("554", text: $port).frame(width: 72) }
            }.textFieldStyle(.roundedBorder)
            Text(tr("Para varias gafas, usa un adaptador Wi-Fi por red o puentes con direcciones o puertos distintos en una red privada.",
                    "For several goggles, use one Wi-Fi adapter per network or bridges with distinct addresses or ports on a private network."))
                .foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Divider()
            HStack {
                Text(warning ?? "RTSP · TCP · H.264").font(.caption)
                    .foregroundStyle(warning == nil ? Circuit.lime : Color.orange)
                Spacer()
                Button(tr("Cancelar", "Cancel")) { dismiss() }.keyboardShortcut(.cancelAction)
                Button(tr("Asignar", "Assign")) {
                    model.select(.walksnail(endpoint), slot: slot.id)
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
