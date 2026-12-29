import SwiftUI

struct Home: View {
    @ObservedObject var model: MultiModel
    let scale: CGFloat
    let profiles: () -> Void
    let report: () -> Void
    let choose: (Layout) -> Void

    var body: some View {
        VStack(spacing: 0) {
            Spacer(minLength: 0)
            HStack {
                Text(tr("SELECCIONA UNA APLICACIÓN", "SELECT AN APPLICATION"))
                    .font(Circuit.title(37 * scale)).tracking(-1.35 * scale)
                Spacer()
                Text("FPV / MACOS").font(Circuit.mono(13 * scale)).tracking(1).foregroundStyle(Circuit.dim)
            }.padding(.horizontal, 3 * scale).padding(.bottom, 23 * scale)
            VStack(spacing: 14 * scale) {
                ModeRow(
                    index: 0, scale: scale, title: "LiveView", tag: tr("DIRECTO", "LIVE"),
                    description: tr(
                        "Mira la señal de tus gafas en directo, haz capturas y graba el vuelo.",
                        "Watch the live feed from your goggles, take snapshots and record your flight.")
                ) {
                    choose(.single)
                }
                ModeRow(
                    index: 1, scale: scale, title: "Multi", tag: tr("MOSAICO", "MOSAIC"),
                    description: tr(
                        "Combina hasta cuatro señales DJI, Walksnail Wi-Fi y HDMI o AV por UVC. Graba por piloto o en mosaico.",
                        "Mix up to four DJI, Walksnail Wi-Fi and HDMI or AV feeds via UVC. Record each pilot or the grid.")
                ) {
                    choose(.multi)
                }
                ModeRow(
                    index: 2, scale: scale, title: "SimView", tag: tr("SIMULADOR", "SIMULATOR"),
                    description: tr(
                        "Envía la imagen de tu simulador FPV a las gafas por USB.",
                        "Send your FPV simulator video to the goggles over USB.")
                ) {
                    model.openSimView()
                }
            }
            Spacer(minLength: 0)
            HStack(spacing: 22 * scale) {
                if model.simRunning {
                    Label(
                        tr("Cierra SimView para recibir vídeo", "Quit SimView to receive video"),
                        systemImage: "gamecontroller")
                } else if model.slots.contains(where: { $0.running }) || model.finalizing {
                    Button(tr("Volver a la sesión", "Resume session"), systemImage: "arrow.uturn.left") {
                        choose(model.layout)
                    }.foregroundStyle(Circuit.lime)
                    ForEach(model.slots) { slot in SessionStatus(slot: slot) }
                    if model.mosaicRecording { Text("● REC 2×2").foregroundStyle(Circuit.red) }
                } else {
                    HStack(spacing: 12) {
                        SignalLight(color: model.inputCount == 0 ? Circuit.dim : Circuit.lime)
                        Text(
                            model.inputCount == 0
                                ? tr("Conecta tus fuentes de vídeo", "Connect your video inputs")
                                : tr("Entradas detectadas", "Detected inputs") + " · \(model.inputCount)")
                    }
                }
                Spacer(minLength: 0)
                Button(tr("Grabaciones", "Recordings"), systemImage: "folder") { model.openFolder() }
                Button(tr("Informe de sesión", "Session report"), systemImage: "chart.bar", action: report)
                Button(tr("Pilotos", "Pilots"), systemImage: "person.2", action: profiles)
            }
            .font(.system(size: max(12, 15 * scale), weight: .medium)).foregroundStyle(Circuit.dim)
            .buttonStyle(.plain).lineLimit(1).frame(height: 69 * scale)
        }.padding(.horizontal, 42 * scale).frame(maxWidth: 1280 * scale, maxHeight: .infinity)
    }
}

private struct SessionStatus: View {
    @ObservedObject var slot: ViewerModel
    var body: some View {
        if slot.recording || slot.finalizingRecording {
            Text("● \(slot.id + 1)").font(.caption.monospacedDigit()).foregroundStyle(Circuit.red).help(slot.name)
        }
    }
}

private struct Diagonal: Shape {
    func path(in rect: CGRect) -> Path {
        var path = Path()
        path.move(to: .zero)
        path.addLine(to: CGPoint(x: rect.width, y: 0))
        path.addLine(to: CGPoint(x: rect.width * 0.85, y: rect.height))
        path.addLine(to: CGPoint(x: 0, y: rect.height))
        path.closeSubpath()
        return path
    }
}

private struct ModeRow: View {
    let index: Int
    let scale: CGFloat
    let title, tag, description: String
    let action: () -> Void
    @State private var hovered = false
    private var available: Bool {
        #if arch(arm64)
            true
        #else
            index != 2
        #endif
    }

    // A single, local image atlas keeps the start screen available offline.
    private static let artwork: [CGImage] = {
        var resource = Bundle.main.url(forResource: "Modes", withExtension: "png")
        #if DEBUG
            if resource == nil {
                resource = URL(fileURLWithPath: FileManager.default.currentDirectoryPath).appendingPathComponent(
                    "assets/Modes.png")
            }
        #endif
        guard let url = resource else { return [] }
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
            let image = CGImageSourceCreateImageAtIndex(source, 0, nil)
        else { return [] }
        let w = image.width / 2
        let h = image.height / 2
        return (0..<3).compactMap { i in
            image.cropping(to: CGRect(x: i % 2 * w + 2, y: i / 2 * h + 2, width: w - 4, height: h - 4))
        }
    }()

    var body: some View {
        Button(action: action) {
            HStack(spacing: 22 * scale) {
                Color.black.frame(width: 290 * scale).overlay {
                    if Self.artwork.indices.contains(index) {
                        Image(decorative: Self.artwork[index], scale: 1).resizable().scaledToFill()
                    }
                }.clipShape(Diagonal()).saturation(available ? 1 : 0)
                HStack(spacing: 12 * scale) {
                    StudioLogo(name: ["live", "multi", "sim"][index]).frame(width: 48 * scale, height: 48 * scale)
                    VStack(alignment: .leading, spacing: 5 * scale) {
                        Text("0\(index + 1) / " + tag).font(Circuit.mono(13 * scale)).tracking(0.9).foregroundStyle(
                            Circuit.lime)
                        Text(title).font(Circuit.title(38 * scale)).tracking(-1.35 * scale)
                    }
                }.frame(width: 306 * scale, alignment: .leading)
                Text(description).font(.system(size: max(13, 16 * scale))).lineSpacing(5 * scale)
                    .foregroundStyle(Color(white: 0.78)).frame(maxWidth: .infinity, alignment: .leading)
                    .lineLimit(3).minimumScaleFactor(0.9)
                HStack {
                    Text(available ? tr("Entrar", "Open") : tr("Solo Apple Silicon", "Apple Silicon only"))
                    if available {
                        Spacer()
                        Image(systemName: "arrow.right")
                    }
                }
                .font(.system(size: (available ? 15 : 13) * scale, weight: .bold)).foregroundStyle(
                    available ? Circuit.base : .white
                )
                .padding(.horizontal, 18 * scale).frame(width: 178 * scale, height: 46 * scale)
                .background(available ? Circuit.lime : Color.clear, in: RoundedRectangle(cornerRadius: 5))
                .padding(.trailing, 22 * scale)
            }
            .frame(height: 156 * scale)
            .background(
                LinearGradient(
                    colors: [
                        Color(red: 0.145, green: 0.157, blue: 0.176),
                        Color(red: 0.098, green: 0.102, blue: 0.118),
                    ], startPoint: .leading, endPoint: .trailing)
            )
            .clipShape(RoundedRectangle(cornerRadius: 10))
            .overlay(
                RoundedRectangle(cornerRadius: 10).strokeBorder(hovered && available ? Circuit.lime : .white.opacity(0.11))
            )
            .contentShape(Rectangle()).opacity(available ? 1 : 0.55)
        }
        .buttonStyle(.plain).disabled(!available)
        .onHover { hovered = $0 }.animation(.easeOut(duration: 0.12), value: hovered)
        .accessibilityLabel(title + ". " + description)
    }
}

struct StudioLogo: View {
    let name: String
    var body: some View {
        if let image = Self.images[name] {
            Image(nsImage: image).resizable().scaledToFit().clipShape(RoundedRectangle(cornerRadius: 8))
                .accessibilityHidden(true)
        }
    }

    private static let images: [String: NSImage] = {
        var images = [String: NSImage]()
        for key in ["studio", "live", "multi", "sim"] {
            var url = Bundle.main.url(forResource: key + "-icon", withExtension: "webp")
            #if DEBUG
                if url == nil {
                    url = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
                        .appendingPathComponent("docs/assets/" + key + "-icon.webp")
                }
            #endif
            if let url { images[key] = NSImage(contentsOf: url) }
        }
        return images
    }()
}
