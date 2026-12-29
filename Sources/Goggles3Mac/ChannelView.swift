import MultiCore
import SwiftUI

struct PilotNameField: View {
    @ObservedObject var slot: ViewerModel
    @State private var draft = ""
    @FocusState private var focused: Bool
    var body: some View {
        TextField(tr("Nombre del piloto", "Pilot name") + " \(slot.id + 1)", text: $draft)
            .focused($focused)
            .onAppear { draft = slot.name }
            .onChange(of: slot.name) { _, value in if !focused { draft = value } }
            .onSubmit { commit(); focused = false }
            .onExitCommand { draft = slot.name; focused = false }
            .onChange(of: focused) { _, editing in if !editing { commit() } }
            .onDisappear { if focused { commit() } }
            .help(tr("Pulsa Intro para aplicar el nombre o Esc para cancelar.",
                     "Press Return to apply the name or Esc to cancel."))
    }
    private func commit() {
        let value = String(draft.trimmingCharacters(in: .whitespacesAndNewlines).prefix(40))
        guard !value.isEmpty, !value.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains) else {
            draft = slot.name
            return
        }
        if value != slot.name { slot.name = value }
        draft = value
    }
}

struct PilotBadge: View {
    @ObservedObject var slot: ViewerModel
    let scale: CGFloat
    var editable = false
    var body: some View {
        HStack(spacing: 9 * scale) {
            Text(String(format: "%02d", slot.id + 1)).font(Circuit.mono(14 * scale)).foregroundStyle(slot.color.tint)
            Text(slot.displayName).lineLimit(1).truncationMode(.tail)
                .font(.system(size: 15 * scale, weight: .bold)).foregroundStyle(.white)
            if editable { Image(systemName: "pencil").font(.system(size: 13 * scale)).foregroundStyle(.white) }
        }.circuitBadge(scale)
    }
}

struct VideoStats: View {
    @ObservedObject var slot: ViewerModel
    let scale: CGFloat
    var body: some View {
        let uvc = slot.source?.isCapture == true
        let rate = uvc ? "UVC" : slot.source?.isDemo == true ? "DEMO" : String(format: "%.1f Mb/s", slot.bitrate)
        let size = slot.source?.isWiFi == true ? "Wi-Fi" : uvc ? (slot.image.map { "\($0.width)×\($0.height)" } ?? "—") : "1080p"
        Text("\(slot.fps) FPS  ·  \(size)  ·  " + rate).font(Circuit.mono(max(10, 13 * scale)))
            .circuitBadge(scale)
            .help(
                tr(
                    "Decodificados \(slot.fps) FPS · visibles \(slot.presentedFPS) FPS",
                    "Decoded \(slot.fps) FPS · displayed \(slot.presentedFPS) FPS"))
    }
}

struct PilotThumbnail: View {
    @ObservedObject var slot: ViewerModel
    @Binding var selection: Int
    let scale: CGFloat
    var body: some View {
        Button {
            selection = slot.id
        } label: {
            ZStack(alignment: .bottomLeading) {
                Circuit.panel.overlay {
                    if slot.image != nil {
                        LiveVideoSurface(frames: slot.frameStore)
                    } else {
                        Image(systemName: slot.running ? "exclamationmark.triangle" : "video.slash")
                            .font(.title2).foregroundStyle(Circuit.dim)
                    }
                }
                PilotBadge(slot: slot, scale: scale * 0.88).padding(8 * scale)
            }.overlay(alignment: .topTrailing) {
                if slot.recording { SignalLight(color: Circuit.red).padding(12 * scale) }
            }
            .clipShape(RoundedRectangle(cornerRadius: 6))
            .overlay(
                RoundedRectangle(cornerRadius: 6).strokeBorder(selection == slot.id ? Circuit.lime : .clear, lineWidth: 2)
            )
            .contentShape(Rectangle())
        }.buttonStyle(.plain)
            .help(tr("Ver piloto", "Watch pilot") + " \(slot.id + 1) · " + slot.name)
            .accessibilityLabel("\(slot.id + 1) · " + slot.name + (slot.recording ? " · REC" : ""))
            .accessibilityAddTraits(selection == slot.id ? .isSelected : [])
    }
}

struct ChannelView: View {
    @ObservedObject var slot: ViewerModel
    @ObservedObject var model: MultiModel
    let clean: Bool
    let scale: CGFloat
    let videoOptions: () -> Void
    let fullScreen: () -> Void
    @State private var wifiSettings = false
    @State private var pilotSettings = false
    private var single: Bool { model.layout == .single }
    private var active: Bool { slot.image != nil }
    private var selected: Bool { !single && model.channel == slot.id }

    var body: some View {
        ZStack {
            Color.black.overlay {
                if active {
                    LiveVideoSurface(frames: slot.frameStore)
                } else if !clean {
                    LinearGradient(
                        colors: [Circuit.panel, Circuit.base], startPoint: .topLeading, endPoint: .bottomTrailing)
                }
            }
            .contentShape(Rectangle()).onTapGesture {
                if model.layout == .multi { model.switchPilot(slot.id) }
            }
            if !active { disconnected }
            if !clean {
                VStack(spacing: 2) {
                    HStack {
                        if !single {
                            Button {
                                model.channel = slot.id
                                pilotSettings = true
                            } label: {
                                PilotBadge(slot: slot, scale: scale, editable: true)
                                    .overlay(alignment: .leading) {
                                        if selected { Circuit.lime.frame(width: 2).padding(.vertical, 4) }
                                    }
                            }.buttonStyle(.plain).help(tr("Editar nombre y fuente de vídeo", "Edit pilot name and video input"))
                                .popover(isPresented: $pilotSettings) { settings }
                        }
                        if model.layout == .multi && model.spotlight {
                            Button(tr("Volver a 2×2", "Back to 2×2"), systemImage: "square.grid.2x2") {
                                model.spotlight = false
                            }.buttonStyle(.plain).font(.system(size: 14 * scale, weight: .semibold))
                                .foregroundStyle(Circuit.lime).circuitBadge(scale)
                        }
                        Spacer(minLength: 4)
                        if slot.recording || slot.finalizingRecording || (!single && active) { recordingButton }
                    }
                    if !single && !slot.lastLap.isEmpty { lapTimer }
                    Spacer(minLength: 0)
                    if !slot.snapshotMessage.isEmpty {
                        notice(slot.snapshotMessage) { slot.snapshotMessage = "" }
                    } else if !slot.recording && !slot.recordingMessage.isEmpty && slot.staleSeconds == nil
                        && slot.lostSignalAt == nil
                    {
                        notice(slot.recordingMessage) { slot.recordingMessage = "" }
                    }
                    if active {
                        HStack(spacing: 5) {
                            VideoStats(slot: slot, scale: scale)
                            Spacer(minLength: 0)
                            tools
                        }
                    }
                }.padding((single ? 16 : 11) * scale)
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: !clean && single ? 6 : 0))
        .overlay(alignment: .topTrailing) {
            if clean && slot.source?.isDemo == true { Text("DEMO").font(.caption.bold()).circuitBadge().padding(10) }
        }
        .sheet(isPresented: $wifiSettings) { WalksnailSetup(model: model, slot: slot) }
        .contextMenu {
            if !clean {
                if !single { Button(tr("Editar nombre y fuente de vídeo", "Edit pilot name and video input")) { pilotSettings = true } }
                Button(tr("Captura PNG", "Save PNG")) { slot.snapshot() }.disabled(!active || slot.savingSnapshot)
                if !single { Button(tr("Reiniciar cronómetro", "Reset timer")) { slot.resetLaps() } }
                Button(tr("Pantalla completa", "Fullscreen")) { fullScreen() }
                if slot.running { Button(tr("Desconectar", "Disconnect")) { slot.stop() } }
            }
        }
    }

    private func notice(_ message: String, dismiss: @escaping () -> Void) -> some View {
        Button(action: dismiss) {
            Label(message, systemImage: "xmark.circle").font(.caption).circuitBadge(scale)
        }.buttonStyle(.plain).help(message)
    }

    private var lapTimer: some View {
        TimelineView(.periodic(from: .now, by: 1)) { _ in
            let time = ProcessInfo.processInfo.systemUptime
            let mark = slot.connection?.meter.read(at: time).lastMark ?? time
            Text(slot.lastLap + " · \(max(0, Int(time - mark))) s")
                .font(Circuit.mono(13 * scale)).foregroundStyle(Circuit.lime).circuitBadge(scale)
        }.frame(maxWidth: .infinity, alignment: .leading)
    }

    private var recordingButton: some View {
        Button {
            model.channel = slot.id
            slot.toggleRecording()
        } label: {
            HStack(spacing: 9 * scale) {
                SignalLight(color: slot.recording ? Circuit.red : Circuit.lime)
                if slot.recording {
                    Text("REC")
                    Text(slot.recordingStarted, style: .timer).fixedSize()
                } else {
                    Text(slot.finalizingRecording ? tr("GUARDANDO…", "SAVING…") : tr("GRABAR", "RECORD"))
                }
            }.font(Circuit.mono(13 * scale)).circuitBadge(scale)
        }.buttonStyle(.plain).disabled(slot.finalizingRecording)
            .help((slot.recording ? tr("Parar", "Stop") : tr("Grabar", "Record")) + " · " + slot.name)
            .accessibilityLabel((slot.recording ? tr("Parar", "Stop") : tr("Grabar", "Record")) + " · " + slot.name)
    }

    private var tools: some View {
        HStack(spacing: 10 * scale) {
            if !single {
                Button {
                    model.channel = slot.id
                    model.markLap(channel: slot.id)
                } label: {
                    Image(systemName: "stopwatch")
                }
                .help(tr("Marcar vuelta", "Mark lap") + " · ⌥\(slot.id + 1)")
                .accessibilityLabel(tr("Marcar vuelta", "Mark lap") + " · " + slot.name)
                if slot.source?.multiOnly != true {
                    Button {
                        model.channel = slot.id
                        if slot.replayEnabled { slot.saveReplay() } else { videoOptions() }
                    } label: {
                        Image(systemName: slot.savingReplay ? "hourglass" : "arrow.counterclockwise")
                    }
                    .disabled(slot.savingReplay)
                    .help(
                        slot.replayEnabled
                            ? tr("Guardar últimos 30 s", "Save last 30 s")
                            : tr("Activar repetición y reconectar", "Enable replay and reconnect")
                    )
                    .accessibilityLabel(tr("Repetición", "Replay") + " · " + slot.name)
                }
            }
            Button(action: fullScreen) { Image(systemName: "arrow.up.left.and.arrow.down.right") }
                .help(tr("Pantalla completa", "Fullscreen"))
                .accessibilityLabel(tr("Pantalla completa", "Fullscreen") + " · " + slot.name)
        }.font(.system(size: 16 * scale)).buttonStyle(.plain).circuitBadge(scale)
    }

    @ViewBuilder private var disconnected: some View {
        if let seconds = slot.staleSeconds {
            retry(tr("Vídeo congelado · \(seconds) s sin imagen", "Video frozen · \(seconds) s since last frame"))
        } else if let last = slot.lostSignalAt {
            TimelineView(.periodic(from: .now, by: 1)) { _ in
                let seconds = Int(max(0, ProcessInfo.processInfo.systemUptime - last))
                retry(tr("Señal perdida · \(seconds) s sin imagen", "Signal lost · \(seconds) s since last frame"))
            }
        } else if !clean {
            VStack(spacing: 11 * scale) {
                if single {
                    Image(systemName: "visionpro").font(.system(size: 58 * scale, weight: .ultraLight)).foregroundStyle(
                        Circuit.lime)
                }
                Text(
                    slot.running
                        ? tr("Esperando vídeo", "Waiting for video")
                        : slot.source == nil
                            ? (single ? tr("Conecta las gafas por USB", "Connect goggles via USB") : tr("Elige la fuente de vídeo", "Select a video input"))
                            : tr("Listo para conectar", "Ready to connect")
                )
                .font(.system(size: (single ? 24 : 18) * scale, weight: .bold))
                if !slot.status.isEmpty {
                    Text(slot.status).font(.caption).foregroundStyle(Circuit.dim)
                        .lineLimit(1).help(slot.status).padding(.horizontal, 12)
                } else if single {
                    Text(
                        tr(
                            "Activa OTG y la vista compartida en las gafas.",
                            "Enable OTG and LiveView sharing on the goggles.")
                    )
                    .foregroundStyle(Circuit.dim)
                }
                if !single && slot.source == nil && slot.status.isEmpty {
                    Text(tr("DJI USB · Walksnail Wi-Fi · HDMI o AV por UVC", "DJI USB · Walksnail Wi-Fi · HDMI or AV via UVC"))
                        .font(.system(size: max(11, 13 * scale))).foregroundStyle(Circuit.dim)
                }
                HStack(spacing: 9) {
                    picker
                    connectButton
                }
            }
        }
    }

    private func retry(_ warning: String) -> some View {
        VStack(spacing: 6) {
            Label(warning, systemImage: "exclamationmark.triangle.fill")
                .font(.headline).foregroundStyle(.orange).monospacedDigit()
            if !clean && !slot.running && !single { picker }
            Button(tr("Reconectar canal", "Reconnect channel")) { model.reconnect(slot) }
                .buttonStyle(CircuitButton(primary: true, scale: scale)).disabled(slot.finalizingRecording)
                .help(tr("La grabación continuará en un archivo nuevo.", "Recording will continue in a new file."))
        }
    }

    private var settings: some View {
        VStack(alignment: .leading, spacing: 15) {
            Text(tr("Canal", "Channel") + " \(slot.id + 1)").font(.headline)
            PilotNameField(slot: slot).textFieldStyle(.roundedBorder)
            Text(tr("Pulsa Intro para aplicar el nombre. En OBS elige Solo nombres o Con datos.",
                    "Press Return to apply. In OBS, choose Names only or With data."))
                .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            Picker(tr("Color", "Color"), selection: $slot.color) {
                ForEach(PilotColor.allCases, id: \.self) { color in Text(color.title).tag(color) }
            }
            HStack {
                picker
                connectButton
            }
            Button(tr("Reiniciar cronómetro", "Reset timer")) { slot.resetLaps() }
            if !slot.recordingMessage.isEmpty { Text(slot.recordingMessage).font(.caption).textSelection(.enabled) }
        }.buttonStyle(.automatic).padding(20).frame(width: 390)
    }

    private var connectButton: some View {
        Button(slot.running ? tr("Desconectar", "Disconnect") : tr("Conectar", "Connect")) {
            model.channel = slot.id
            if slot.running { slot.stop() } else { model.start(slot) }
            pilotSettings = false
        }.buttonStyle(CircuitButton(primary: true, scale: scale * 0.9))
            .disabled(slot.source == nil || slot.finalizingRecording)
    }

    private var picker: some View {
        Picker("USB", selection: Binding(get: { slot.source }, set: { source in
            if single {
                model.chooseLiveSource(source)
            } else if source?.isWiFi == true {
                pilotSettings = false
                wifiSettings = true
            } else { model.select(source, slot: slot.id) }
        })) {
            Text(tr("Sin asignar", "Unassigned")).tag(nil as InputSelection?)
            ForEach(model.devices.filter { single || model.available(.usb($0.id), slot: slot.id) }) { device in
                Text(single ? device.label : "DJI · " + device.label).tag(InputSelection.usb(device.id) as InputSelection?)
            }
            if !single {
                if case .walksnail(let config) = slot.source {
                    Text("Wi-Fi · " + config.interface + (config.port == 554 ? "" : " · \(config.port)")).tag(slot.source)
                }
                Divider()
                Text(slot.source?.isWiFi == true ? tr("Editar Wi-Fi…", "Edit Wi-Fi…") : "Walksnail Goggles X · Wi-Fi…")
                    .tag(InputSelection.walksnail(WalksnailEndpoint(interface: "")) as InputSelection?)
                Divider()
                ForEach(model.captures.filter { model.available(.capture($0.id), slot: slot.id) }) { device in
                    Text(device.label).tag(InputSelection.capture(device.id) as InputSelection?)
                }
                if case .capture(let id) = slot.source, !model.captures.contains(where: { $0.id == id }) {
                    Text(tr("UVC desconectada", "UVC disconnected")).tag(slot.source)
                }
            }
            if case .usb(let id) = slot.source, !model.devices.contains(where: { $0.id == id }) {
                Text(tr("USB desconectado", "USB disconnected")).tag(slot.source)
            }
            #if DEBUG
                Text("DEMO \(slot.id + 1)").tag(InputSelection.demo(slot.id + 1) as InputSelection?)
            #endif
        }.labelsHidden().frame(width: single ? 165 : 192)
            .accessibilityLabel(single ? tr("Fuente USB", "USB source") : tr("Fuente de vídeo", "Video input") + " \(slot.id + 1)")
            .disabled(slot.running || slot.finalizingRecording)
    }
}
