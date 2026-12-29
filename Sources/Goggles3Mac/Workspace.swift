import AppKit
import SwiftUI

let defaultLanguage = Locale.preferredLanguages.first?.hasPrefix("es") == true ? "es" : "en"

func tr(_ es: String, _ en: String) -> String {
    (UserDefaults.standard.string(forKey: "language") ?? defaultLanguage) == "es" ? es : en
}

enum Layout: Int { case single, multi }

struct Workspace: View {
    @ObservedObject var model: MultiModel
    @AppStorage("language") private var language = defaultLanguage
    @Environment(\.openWindow) private var openWindow
    @Environment(\.dismissWindow) private var dismissWindow
    @State private var showSettings = false
    @State private var videoOptions = false
    @State private var home = true
    @State private var fullscreen = false
    @State private var tutorial = false
    @State private var diagnostics = false
    @State private var profiles = false
    @State private var report = false
    @State private var benchmark = false
    @StateObject private var timing = ExternalTiming()
    @State private var showTiming = false
    @State private var updates = false
    @State private var window: NSWindow?

    init(model: MultiModel, showHome: Bool = true) {
        self.model = model
        _home = State(initialValue: showHome)
    }

    var body: some View {
        GeometryReader { proxy in
            let scale = min(1.16, max(0.74, min(proxy.size.width / 1280, proxy.size.height / 800)))
            VStack(spacing: 0) {
                if home || !fullscreen { header(scale) }
                if home {
                    Home(model: model, scale: scale, profiles: { profiles = true }, report: { report = true }) { layout in
                        guard model.enterFromHome(layout) else { return }
                        if layout == .single { dismissWindow(id: "times") }
                        home = false
                    }
                } else {
                    screen(scale)
                    if !fullscreen {
                        Dock(
                            model: model, slot: model.slots[model.channel], scale: scale, video: { videoOptions = true },
                            fullscreen: { enterFullscreen(nil) })
                    }
                }
            }.id(language).frame(maxWidth: .infinity, maxHeight: .infinity).background(Circuit.base)
        }
        .tint(Circuit.lime)
        .background(WindowHandle { window = $0 })
        .background {
            if !home && model.layout == .multi {
                PilotShortcuts { shortcut in
                    switch shortcut {
                    case .select(let index):
                        if let current = model.fullscreenPilot, fullscreen {
                            model.channel = index
                            model.spotlight = current != index
                        } else {
                            model.switchPilot(index)
                        }
                        model.fullscreenPilot = nil
                    case .lap(let index): model.markLap(channel: index)
                    }
                }
            }
        }
        .preferredColorScheme(.dark)
        .frame(minWidth: 960, minHeight: 620)
        .onAppear { model.begin() }
        .onReceive(NotificationCenter.default.publisher(for: NSWindow.willCloseNotification)) { note in
            guard let changed = note.object as? NSWindow, changed === window else { return }
            dismissWindow(id: "output")
            dismissWindow(id: "times")
            timing.stop()
            model.stopAll()
        }
        .onExitCommand { if fullscreen { window?.toggleFullScreen(nil) } }
        .onReceive(NotificationCenter.default.publisher(for: NSWindow.didExitFullScreenNotification)) {
            note in
            guard let changed = note.object as? NSWindow, changed === window else { return }
            fullscreen = false
            model.fullscreenPilot = nil
        }
        .onReceive(NotificationCenter.default.publisher(for: NSWindow.didEnterFullScreenNotification)) {
            note in
            guard let changed = note.object as? NSWindow, changed === window else { return }
            fullscreen = true
        }
        .sheet(isPresented: $videoOptions) { VideoOptionsPanel(model: model) }
        .sheet(isPresented: $updates) { UpdateView() }
        .sheet(isPresented: $tutorial) { Tutorial(liveOnly: !home && model.layout == .single) }
        .sheet(isPresented: $diagnostics) { Diagnostics(model: model) }
        .sheet(isPresented: $profiles) { PilotProfilesView(model: model) }
        .sheet(isPresented: $report) { SessionReport(model: model) }
        .sheet(isPresented: $benchmark) { BenchmarkView(model: model) }
        .sheet(isPresented: $showTiming) { ExternalTimingView(timing: timing, model: model) }
        .alert(
            "FPV Studio",
            isPresented: Binding(get: { !model.message.isEmpty }, set: { if !$0 { model.message = "" } })
        ) {
            Button("OK") { model.message = "" }
        } message: {
            Text(model.message)
        }
    }

    private func header(_ scale: CGFloat) -> some View {
        HStack(spacing: 12 * scale) {
            HStack(spacing: 10 * scale) {
                StudioLogo(name: "studio").frame(width: 42 * scale, height: 42 * scale)
                Text("FPV STUDIO").font(.system(size: 24 * scale, weight: .black)).italic().tracking(-0.75)
                Text("/ " + Update.installed).font(Circuit.mono(13 * scale)).tracking(1).foregroundStyle(Circuit.lime)
            }.fixedSize()
            Spacer(minLength: 0)
            if home {
                Button(tr("Actualizar", "Update"), systemImage: "arrow.triangle.2.circlepath") { updates = true }
                Button(language.uppercased()) { changeLanguage() }.help(language == "es" ? "English" : "Español")
            } else {
                Button(tr("Inicio", "Home"), systemImage: "house") { home = true }
                    .help(tr("Menú principal", "Main menu"))
                Label(model.layout == .single ? "LiveView" : "Multi",
                      systemImage: model.layout == .single ? "display" : "square.grid.2x2")
                    .font(.system(size: 16 * scale, weight: .bold))
                    .foregroundStyle(Circuit.lime).fixedSize()
                    .padding(.horizontal, 12 * scale)
                    .accessibilityAddTraits(.isHeader)
                Spacer(minLength: 0)
                if model.layout == .multi {
                    Group {
                        Button(tr("Tiempos", "Live timing"), systemImage: "stopwatch") { openWindow(id: "times") }
                        Button(tr("Pilotos", "Pilots"), systemImage: "person.2") { profiles = true }
                            .help(tr("Perfiles de pilotos", "Pilot profiles"))
                        Button(tr("Informe", "Report"), systemImage: "chart.bar") { report = true }
                            .help(tr("Informe de sesión", "Session report"))
                    }.labelStyle(AdaptiveLabel(compact: scale < 0.96))
                }
            }
            settings(scale)
            Button {
                tutorial = true
            } label: {
                Image(systemName: "questionmark.circle")
            }
            .help("Tutorial").accessibilityLabel("Tutorial")
        }
        .buttonStyle(CircuitButton(scale: scale)).padding(.horizontal, 38 * scale)
        .frame(height: 78 * scale)
        .overlay(alignment: .bottom) { Circuit.line.frame(height: 1) }
    }

    private func changeLanguage() { language = language == "es" ? "en" : "es" }

    private func settings(_ scale: CGFloat) -> some View {
        Button {
            showSettings.toggle()
        } label: {
            Image(systemName: "slider.horizontal.3")
                .resizable().scaledToFit().frame(width: 19 * scale, height: 19 * scale)
                .frame(width: 44 * scale, height: 44 * scale)
                .background(Circuit.panel, in: RoundedRectangle(cornerRadius: 5))
                .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(showSettings ? Circuit.lime : Circuit.line))
                .overlay(alignment: .topTrailing) {
                    if timing.running && model.layout == .multi { SignalLight(color: Circuit.lime) }
                }
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(tr("Ajustes", "Settings")).accessibilityLabel(tr("Ajustes", "Settings"))
        .popover(isPresented: $showSettings, arrowEdge: .bottom) {
            VStack(alignment: .leading, spacing: 3) {
                option(tr("Vídeo y grabación", "Video and recording"), "slider.horizontal.3") { videoOptions = true }
                option(tr("Grabaciones", "Recordings"), "folder") { model.openFolder() }
                if home || model.layout == .multi {
                    Divider()
                    option(tr("Perfiles de pilotos", "Pilot profiles"), "person.2") { profiles = true }
                    option(tr("Informe de sesión", "Session report"), "chart.bar") { report = true }
                    option(tr("Tiempos", "Live timing"), "stopwatch") { openWindow(id: "times") }
                    option(tr("Cronometraje", "Timing"), "timer") { showTiming = true }
                    option(tr("Nueva manga · reiniciar cronómetros", "New heat · reset timers"), "flag.checkered") {
                        timing.stop()
                        model.resetLaps()
                    }
                    option(tr("Prueba de rendimiento", "Performance test"), "speedometer") { benchmark = true }
                    Divider()
                    option(tr("Conectar todos", "Connect all"), "link") { model.startAll() }
                    option(tr("Desconectar todos", "Disconnect all"), "xmark.circle") { model.stopAll() }
                    #if DEBUG
                        option("DEMO", "play") { model.addDemos() }
                        option("Clear DEMO", "stop") { model.clearDemos() }
                    #endif
                }
                option(tr("Diagnóstico USB", "USB diagnostics"), "stethoscope") { diagnostics = true }
                if !home {
                    Divider()
                    option(tr("Actualizar", "Update"), "arrow.triangle.2.circlepath") { updates = true }
                    option(language == "es" ? "English" : "Español", "globe") { changeLanguage() }
                }
            }.frame(width: 292).padding(10).preferredColorScheme(.dark)
        }
    }

    private func option(_ title: String, _ symbol: String, action: @escaping () -> Void) -> some View {
        Button {
            showSettings = false
            action()
        } label: {
            HStack(spacing: 10) {
                Image(systemName: symbol).frame(width: 18)
                Text(title)
                Spacer()
            }.padding(.horizontal, 8).frame(height: 30).contentShape(Rectangle())
        }.buttonStyle(SettingsRowStyle())
    }

    private func screen(_ scale: CGFloat) -> some View {
        GeometryReader { proxy in
            let insets = fullscreen ? 0 : 12 * scale
            let width = proxy.size.width - insets * 2
            let height = proxy.size.height - insets * 2
            let gap = fullscreen ? 0 : 4 * scale
            let featured = model.layout == .multi && model.spotlight
            let side = min(width * 0.27, height * 0.56)
            ZStack {
                if let focused = model.fullscreenPilot, fullscreen {
                    tile(focused, scale)
                } else if model.layout == .single {
                    tile(model.channel, scale)
                } else if featured {
                    HStack(spacing: 8 * scale) {
                        tile(model.channel, scale)
                            .frame(height: min(height, (width - side - 8 * scale) * 9 / 16))
                        VStack(spacing: 9 * scale) {
                            ForEach(model.thumbnails) { slot in
                                PilotThumbnail(slot: slot, selection: $model.channel, scale: scale)
                            }
                        }.frame(width: side)
                    }
                } else {
                    VStack(spacing: gap) {
                        HStack(spacing: gap) {
                            tile(0, scale)
                            tile(1, scale)
                        }
                        HStack(spacing: gap) {
                            tile(2, scale)
                            tile(3, scale)
                        }
                    }.frame(width: min(width, height * 16 / 9), height: min(height, width * 9 / 16))
                }
            }.frame(width: width, height: height).padding(insets)
        }.background(fullscreen ? .black : Circuit.stage)
    }

    private func tile(_ index: Int, _ scale: CGFloat) -> some View {
        ChannelView(
            slot: model.slots[index], model: model, clean: fullscreen, scale: scale,
            videoOptions: { videoOptions = true }, fullScreen: { enterFullscreen(index) }
        )
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private func enterFullscreen(_ index: Int?) {
        guard let window else { return }
        model.fullscreenPilot = index
        window.makeKeyAndOrderFront(nil)
        if !window.styleMask.contains(.fullScreen) { window.toggleFullScreen(nil) }
    }
}

private struct SettingsRowStyle: ButtonStyle {
    @State private var hovered = false
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .foregroundStyle(configuration.isPressed ? Circuit.base : .white)
            .background(configuration.isPressed ? Circuit.lime : (hovered ? Circuit.line : .clear),
                        in: RoundedRectangle(cornerRadius: 5))
            .onHover { hovered = $0 }
    }
}

private struct AdaptiveLabel: LabelStyle {
    let compact: Bool
    func makeBody(configuration: Configuration) -> some View {
        if compact {
            configuration.icon
        } else {
            HStack {
                configuration.icon
                configuration.title
            }
        }
    }
}

private struct VideoOptionsPanel: View {
    @ObservedObject var model: MultiModel
    @Environment(\.dismiss) private var dismiss
    var body: some View {
        VStack(alignment: .trailing, spacing: 0) {
            ScrollView {
                VideoOptions(model: model)
            }
            .frame(width: 396, height: min(660, max(360, (NSScreen.main?.visibleFrame.height ?? 800) - 160)))
            Button(tr("Cerrar", "Close")) { dismiss() }.keyboardShortcut(.cancelAction)
                .padding([.horizontal, .bottom], 20)
        }
    }
}
