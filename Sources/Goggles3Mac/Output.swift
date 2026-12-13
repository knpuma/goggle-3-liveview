import SwiftUI

struct OutputOptions: View {
    @ObservedObject var model: MultiModel
    @Environment(\.openWindow) private var openWindow
    @Environment(\.dismissWindow) private var dismissWindow
    @Environment(\.dismiss) private var dismiss

    private var selected: Int? { model.outputChannel }
    private var visiblePilots: [ViewerModel] {
        if let selected { return [model.slots[selected]] }
        return model.slots
    }
    private var summary: String {
        if model.layout == .single { return model.liveStats ? tr("LiveView · Con datos", "LiveView · With data") : tr("LiveView · Solo imagen", "LiveView · Video only") }
        let view = selected.map { model.slots[$0].name } ?? tr("Mosaico 2×2", "2×2 mosaic")
        let enabled = visiblePilots.filter { model.outputShowsData(for: $0.id) }.count
        let details =
            enabled == 0
            ? tr("Solo imagen", "Video only")
            : selected != nil
                ? tr("Con datos", "With data") : tr("Datos de pilotos · \(enabled)/4", "Pilot data · \(enabled)/4")
        return view + " · " + details
    }

    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 13) {
                Image(systemName: "display").foregroundStyle(Circuit.lime).font(.title2)
                Text(tr("SALIDA PARA OBS", "OBS OUTPUT")).font(Circuit.title(22)).tracking(-0.7)
                Spacer()
                Button {
                    dismiss()
                } label: {
                    Image(systemName: "xmark").frame(width: 30, height: 30)
                }
                .buttonStyle(.plain).help(tr("Cerrar panel", "Close panel"))
                .accessibilityLabel(tr("Cerrar panel", "Close panel")).keyboardShortcut(.cancelAction)
            }.frame(height: 60)
            Circuit.line.frame(height: 1)
            HStack(alignment: .top, spacing: 24) {
                leftColumn
                Circuit.line.frame(width: 1)
                rightColumn
            }.padding(.vertical, 16)
            Circuit.line.frame(height: 1)
            HStack(spacing: 10) {
                SignalLight(color: model.outputOpen ? Circuit.lime : Circuit.dim)
                Text(
                    model.outputOpen
                        ? tr("Ventana de salida abierta", "Output window open")
                        : tr("Ventana de salida cerrada", "Output window closed")
                )
                .font(.system(size: 13, weight: .medium)).foregroundStyle(Circuit.dim)
                Spacer()
                Button(
                    model.outputOpen ? tr("Cerrar salida", "Close output") : tr("Abrir salida", "Open output"),
                    systemImage: model.outputOpen ? "xmark.rectangle" : "arrow.up.right.square"
                ) {
                    if model.outputOpen { dismissWindow(id: "output") } else { openWindow(id: "output") }
                }.buttonStyle(CircuitButton(primary: !model.outputOpen, scale: 0.88))
            }.frame(height: 68)
        }.padding(.horizontal, 24)
            .frame(width: 824, height: 466)
            .background(Circuit.base).foregroundStyle(.white).preferredColorScheme(.dark)
            .tint(Circuit.lime)
    }

    private var leftColumn: some View {
        VStack(alignment: .leading, spacing: 10) {
            OutputCanvas(model: model)
                .frame(width: 400, height: 225)
                .clipShape(RoundedRectangle(cornerRadius: 6))
                .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(Circuit.line))
                .accessibilityLabel(tr("Vista previa de la salida", "Output preview"))
            Text(summary).font(.system(size: 15, weight: .bold)).lineLimit(1).foregroundStyle(Circuit.lime)
            Text(
                tr(
                    "Solo imagen oculta los datos de FPV Studio. El OSD que ya viene en el vídeo de las gafas seguirá visible.",
                    "Video only hides FPV Studio overlays. The OSD already embedded in the goggles feed stays visible.")
            )
            .font(.system(size: 12)).lineSpacing(2).foregroundStyle(Circuit.dim).fixedSize(
                horizontal: false, vertical: true)
        }.frame(width: 400, alignment: .leading)
    }

    @ViewBuilder private var rightColumn: some View {
        if model.layout == .single {
            VStack(alignment: .leading, spacing: 16) {
                Label("LiveView", systemImage: "display").font(.headline).foregroundStyle(Circuit.lime)
                Circuit.line.frame(height: 1)
                Toggle(tr("Estadísticas de vídeo", "Video statistics"), isOn: $model.liveStats)
                    .toggleStyle(OutputSwitch(small: false))
                Text(tr("Muestra los FPS, la resolución y la tasa de bits en la salida de OBS.",
                        "Show FPS, resolution and bitrate in the OBS output."))
                    .foregroundStyle(Circuit.dim).fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
            }.frame(maxWidth: .infinity, alignment: .leading)
        } else {
            multiControls
        }
    }

    private var multiControls: some View {
        VStack(alignment: .leading, spacing: 11) {
            Text(tr("Vista de salida", "Output view")).font(.system(size: 16, weight: .bold))
            HStack(spacing: 6) {
                mode(.mosaic, "square.grid.2x2", tr("Mosaico", "Mosaic"))
                mode(.pilot(selected ?? model.channel), "person", tr("Un piloto", "One pilot"))
                mode(.follow, "rectangle.on.rectangle", tr("Seguir visor", "Follow viewer"))
            }
            if case .pilot(let index) = model.output {
                Picker(
                    tr("Piloto", "Pilot"),
                    selection: Binding(
                        get: { index }, set: { model.output = .pilot($0) }
                    )
                ) {
                    ForEach(model.slots) { slot in Text("\(slot.id + 1) · \(slot.name)").tag(slot.id) }
                }.frame(maxWidth: .infinity)
            }
            Circuit.line.frame(height: 1)
            Toggle(tr("Mostrar datos", "Show data"), isOn: $model.outputData)
                .font(.system(size: 14, weight: .semibold)).toggleStyle(OutputSwitch(small: false))
            if model.outputData {
                VStack(spacing: 7) {
                    ForEach(visiblePilots) { slot in
                        HStack(spacing: 10) {
                            Text("0\(slot.id + 1)").font(Circuit.mono(12)).foregroundStyle(slot.color.tint)
                            Text(slot.name).font(.system(size: 13, weight: .medium)).lineLimit(1)
                            Spacer()
                            Toggle(
                                slot.name,
                                isOn: Binding(
                                    get: { !model.hiddenOutputPilots.contains(slot.id) },
                                    set: { visible in
                                        if visible {
                                            model.hiddenOutputPilots.remove(slot.id)
                                        } else {
                                            model.hiddenOutputPilots.insert(slot.id)
                                        }
                                    }
                                )
                            ).labelsHidden().toggleStyle(OutputSwitch(small: true))
                                .accessibilityLabel(tr("Mostrar datos de", "Show data for") + " " + slot.name)
                        }.padding(.horizontal, 10).frame(height: 31)
                            .background(Circuit.panel, in: RoundedRectangle(cornerRadius: 5))
                    }
                }
            } else {
                Text(
                    tr(
                        "Actívalo para elegir qué pilotos muestran su nombre, vueltas y estadísticas de vídeo.",
                        "Turn on to choose which pilots show names, lap times and video statistics.")
                )
                .font(.system(size: 13)).lineSpacing(3).foregroundStyle(Circuit.dim).fixedSize(
                    horizontal: false, vertical: true)
            }
            Spacer(minLength: 0)
        }.frame(maxWidth: .infinity, alignment: .leading)
    }

    private func mode(_ selection: OutputSelection, _ icon: String, _ title: String) -> some View {
        let active = model.output == selection
        return Button {
            model.output = selection
        } label: {
            VStack(spacing: 6) {
                Image(systemName: icon).font(.system(size: 17))
                Text(title).font(.system(size: 12, weight: .semibold)).lineLimit(1).minimumScaleFactor(0.88)
            }
            .frame(maxWidth: .infinity).frame(height: 57)
            .foregroundStyle(active ? Circuit.base : .white)
            .background(active ? Circuit.lime : Circuit.panel, in: RoundedRectangle(cornerRadius: 6))
            .contentShape(Rectangle())
        }.buttonStyle(.plain).accessibilityAddTraits(active ? .isSelected : [])
    }
}

private struct OutputSwitch: ToggleStyle {
    let small: Bool
    func makeBody(configuration: Configuration) -> some View {
        let on = configuration.isOn
        Button {
            configuration.isOn.toggle()
        } label: {
            HStack(spacing: 0) {
                if !small {
                    configuration.label
                    Spacer()
                }
                Capsule().fill(on ? Circuit.lime : Color(white: 0.32))
                    .frame(width: small ? 36 : 43, height: small ? 20 : 24)
                    .overlay(alignment: on ? .trailing : .leading) {
                        Circle().fill(on ? Circuit.base : .white).padding(3)
                    }
                    .animation(.easeOut(duration: 0.12), value: on)
            }.contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityValue(on ? tr("Activado", "On") : tr("Desactivado", "Off"))
    }
}

struct CleanOutput: View {
    @Environment(\.dismissWindow) private var dismissWindow
    @ObservedObject var model: MultiModel
    @State private var outputWindow: NSWindow?

    var body: some View {
        OutputCanvas(model: model).ignoresSafeArea()
            .background(
                WindowHandle { window in
                    outputWindow = window
                    model.outputOpen = true
                    window.titleVisibility = .hidden
                    window.titlebarAppearsTransparent = true
                    window.titlebarSeparatorStyle = .none
                    window.backgroundColor = .black
                    window.isMovableByWindowBackground = true
                    for button in [NSWindow.ButtonType.closeButton, .miniaturizeButton, .zoomButton] {
                        window.standardWindowButton(button)?.isHidden = true
                    }
                }
            )
            .onAppear { model.outputOpen = true }
            .onDisappear {
                model.outputOpen = false
                outputWindow = nil
            }
            .onReceive(NotificationCenter.default.publisher(for: NSWindow.willCloseNotification)) { note in
                guard let window = note.object as? NSWindow, window === outputWindow else { return }
                model.outputOpen = false
                outputWindow = nil
            }
            .onExitCommand { dismissWindow(id: "output") }
    }
}

/// Both surfaces use the same frame stores. No USB input or encoder is created here.
struct OutputCanvas: View {
    @ObservedObject var model: MultiModel
    var body: some View {
        Group {
            if let index = model.outputChannel {
                feed(index)
            } else {
                VStack(spacing: 0) {
                    HStack(spacing: 0) {
                        feed(0)
                        feed(1)
                    }
                    HStack(spacing: 0) {
                        feed(2)
                        feed(3)
                    }
                }
            }
        }.background(Color.black)
    }
    private func feed(_ index: Int) -> some View {
        Color.black.overlay(LiveVideoSurface(frames: model.slots[index].frameStore))
            .overlay {
                if model.outputShowsData(for: index) { OutputData(slot: model.slots[index], multi: model.layout == .multi) }
            }
    }
}

private struct OutputData: View {
    @ObservedObject var slot: ViewerModel
    let multi: Bool
    var body: some View {
        GeometryReader { proxy in
            if slot.image != nil {
                let scale = min(proxy.size.width / 640, proxy.size.height / 360)
                VStack(alignment: .leading) {
                    if multi { PilotBadge(slot: slot, scale: 1) }
                    Spacer()
                    if multi && !slot.lastLap.isEmpty { Text(slot.lastLap).font(Circuit.mono(13)).circuitBadge() }
                    VideoStats(slot: slot, scale: 1)
                }.padding(12).frame(width: 640, height: 360, alignment: .leading)
                    .foregroundStyle(.white).scaleEffect(scale).position(x: proxy.size.width / 2, y: proxy.size.height / 2)
            }
        }
    }
}
