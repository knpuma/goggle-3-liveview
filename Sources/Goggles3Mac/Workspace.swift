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
                        model.layout = layout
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
            if !home {
                PilotShortcuts { shortcut in
                    switch shortcut {
                    case .select(let index):
                        if let current = model.fullscreenPilot, fullscreen {
                            model.channel = index
                            if model.layout == .multi {
                                model.spotlight = current != index
                            } else if current == index {
                                model.layout = .multi
                                model.spotlight = false
                            }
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
        .sheet(isPresented: $tutorial) { Tutorial() }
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
            Button {
                home = true
            } label: {
                HStack(spacing: 10 * scale) {
                    StudioLogo(name: "studio").frame(width: 42 * scale, height: 42 * scale)
                    Text("FPV STUDIO").font(.system(size: 24 * scale, weight: .black)).italic().tracking(-0.75)
                    Text("/ " + Update.installed).font(Circuit.mono(13 * scale)).tracking(1).foregroundStyle(Circuit.lime)
                }.fixedSize()
            }.buttonStyle(.plain).accessibilityLabel(tr("Inicio", "Home"))
            Spacer(minLength: 0)
            if home {
                Button(tr("Actualizar", "Update"), systemImage: "arrow.triangle.2.circlepath") { updates = true }
                Button(language.uppercased()) { changeLanguage() }.help(language == "es" ? "English" : "Español")
            } else {
                HStack(spacing: 4 * scale) {
                    Button {
                        home = true
                    } label: {
                        Image(systemName: "house").padding(.horizontal, 15 * scale).contentShape(Rectangle())
                    }.help(tr("Inicio", "Home")).accessibilityLabel(tr("Inicio", "Home"))
                    tab("LiveView", "display", .single, scale)
                    tab("Multi", "square.grid.2x2", .multi, scale)
                }
                .buttonStyle(.plain).font(.system(size: max(12, 15 * scale), weight: .semibold))
                .foregroundStyle(Circuit.dim).padding(4 * scale).background(
                    Circuit.panel, in: RoundedRectangle(cornerRadius: 5))
                Spacer(minLength: 0)
                Button(tr("Tiempos", "Live timing"), systemImage: "stopwatch") { openWindow(id: "times") }
                Group {
                    Button(tr("Pilotos", "Pilots"), systemImage: "person.2") { profiles = true }
                        .help(tr("Perfiles de pilotos", "Pilot profiles")).accessibilityLabel(tr("Pilotos", "Pilots"))
                    Button(tr("Informe", "Report"), systemImage: "chart.bar") { report = true }
                        .help(tr("Informe de sesión", "Session report")).accessibilityLabel(
                            tr("Informe de sesión", "Session report"))
                }.labelStyle(AdaptiveLabel(compact: scale < 0.96))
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

    private func tab(_ title: String, _ symbol: String, _ layout: Layout, _ scale: CGFloat) -> some View {
        Button {
            model.layout = layout
            model.spotlight = false
        } label: {
            Label(title, systemImage: symbol)
                .fixedSize().padding(.horizontal, 18 * scale).frame(height: 42 * scale)
                .foregroundStyle(model.layout == layout ? Circuit.base : Circuit.dim)
                .background(model.layout == layout ? Circuit.lime : .clear, in: RoundedRectangle(cornerRadius: 5))
                .contentShape(Rectangle())
        }.accessibilityAddTraits(model.layout == layout ? .isSelected : [])
    }

    private func settings(_ scale: CGFloat) -> some View {
        Menu {
            Button(tr("Vídeo y grabación", "Video and recording"), systemImage: "slider.horizontal.3") {
                videoOptions = true
            }
            Button(tr("Grabaciones", "Recordings"), systemImage: "folder") { model.openFolder() }
            Button(tr("Perfiles de pilotos", "Pilot profiles"), systemImage: "person.2") { profiles = true }
            Button(tr("Informe de sesión", "Session report"), systemImage: "chart.bar") { report = true }
            Button(tr("Tiempos", "Live timing"), systemImage: "stopwatch") { openWindow(id: "times") }
            Button(tr("Cronometraje", "Timing"), systemImage: "timer") { showTiming = true }
            Button(tr("Nueva manga · reiniciar cronómetros", "New heat · reset timers")) {
                timing.stop()
                model.resetLaps()
            }
            Button(tr("Prueba de rendimiento", "Performance test"), systemImage: "speedometer") { benchmark = true }
            Divider()
            Button(tr("Conectar todos", "Connect all")) { model.startAll() }
            Button(tr("Desconectar todos", "Disconnect all")) { model.stopAll() }
            Button(tr("Diagnóstico USB", "USB diagnostics")) { diagnostics = true }
            #if DEBUG
                Button("DEMO") { model.addDemos() }
                Button("Clear DEMO") { model.clearDemos() }
            #endif
            if !home {
                Divider()
                #if arch(arm64)
                    Button("SimView", systemImage: "gamecontroller") { model.openSimView() }
                #endif
                Button(tr("Actualizar", "Update"), systemImage: "arrow.triangle.2.circlepath") { updates = true }
                Button(language == "es" ? "English" : "Español") { changeLanguage() }
            }
        } label: {
            Image(systemName: "slider.horizontal.3").font(.system(size: 16 * scale))
        }.menuStyle(.borderlessButton).menuIndicator(.hidden).tint(.white)
            .frame(width: 51 * scale, height: 44 * scale)
            .background(Circuit.panel, in: RoundedRectangle(cornerRadius: 5))
            .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(Circuit.line))
            .overlay(alignment: .topTrailing) { if timing.running { SignalLight(color: Circuit.lime) } }
            .contentShape(Rectangle())
            .help(tr("Ajustes y cronometraje", "Settings and timing"))
            .accessibilityLabel(tr("Ajustes", "Settings"))
    }

    private func screen(_ scale: CGFloat) -> some View {
        GeometryReader { proxy in
            let insets = fullscreen ? 0 : 12 * scale
            let width = proxy.size.width - insets * 2
            let height = proxy.size.height - insets * 2
            let gap = fullscreen ? 0 : 4 * scale
            let featured = model.layout == .multi && model.spotlight
            let side = min(width * (featured ? 0.27 : 0.215), height * (featured ? 0.56 : 0.4))
            ZStack {
                if let focused = model.fullscreenPilot, fullscreen {
                    tile(focused, scale)
                } else if model.layout == .single || featured {
                    HStack(spacing: 8 * scale) {
                        tile(model.channel, scale)
                            .frame(
                                height: fullscreen && !featured ? height : min(height, (width - side - 8 * scale) * 9 / 16))
                        if !fullscreen || featured {
                            VStack(spacing: 9 * scale) {
                                ForEach(model.thumbnails) { slot in
                                    PilotThumbnail(slot: slot, selection: $model.channel, scale: scale)
                                }
                            }.frame(width: side)
                        }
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
            VideoOptions(model: model)
            Button(tr("Cerrar", "Close")) { dismiss() }.keyboardShortcut(.cancelAction)
                .padding([.horizontal, .bottom], 20)
        }
    }
}
