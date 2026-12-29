import SwiftUI

struct Dock: View {
    @ObservedObject var model: MultiModel
    @ObservedObject var slot: ViewerModel
    let scale: CGFloat
    let video: () -> Void
    let fullscreen: () -> Void
    @State private var outputOptions = false
    @State private var usb = false
    @AppStorage("autoRecord") private var autoRecord = false
    @AppStorage("recordingCodec") private var codec = RecordingCodec.avc

    private var outputLabel: String {
        switch model.output {
        case .mosaic: tr("Mosaico", "Grid")
        case .follow: tr("Visor", "Viewer")
        case .pilot(let index): String(model.slots[index].name.prefix(10))
        }
    }

    var body: some View {
        HStack(spacing: 10 * scale) {
            if model.layout == .single {
                Button {
                    if slot.running { slot.stop() } else { model.start(slot) }
                } label: {
                    HStack(spacing: 9 * scale) {
                        SignalLight(color: slot.running ? Circuit.lime : Circuit.dim)
                        Text(slot.running ? tr("Desconectar", "Disconnect") : tr("Conectar USB", "Connect USB"))
                    }
                }
                .disabled(slot.source == nil || slot.finalizingRecording)
                .help(slot.running ? tr("Desconectar gafas", "Disconnect goggles") : tr("Conectar gafas", "Connect goggles"))
            } else {
                Button {
                    usb.toggle()
                } label: {
                    HStack(spacing: 12 * scale) {
                        SignalLight(color: model.inputCount == 0 ? Circuit.dim : Circuit.lime)
                        Text(tr("Fuentes", "Inputs") + " · \(model.inputCount)").font(Circuit.mono(14 * scale))
                        Image(systemName: "chevron.down").font(.caption2)
                    }.contentShape(Rectangle())
                }.buttonStyle(.plain)
                    .help(tr("Fuentes de vídeo", "Video inputs"))
                    .popover(isPresented: $usb) {
                        VStack(alignment: .leading, spacing: 12) {
                            Text("DJI · \(model.devices.count)     UVC · \(model.captures.count)").font(.headline)
                            Text(tr("Walksnail por HDMI o analógico por AV requieren una capturadora UVC por señal. Los receptores UVC se conectan directamente.",
                                    "Use one UVC capture input per Walksnail HDMI or analog AV feed. UVC receivers connect directly."))
                                .font(.caption).frame(width: 260, alignment: .leading).fixedSize(horizontal: false, vertical: true)
                            Button(tr("Conectar todos", "Connect all")) {
                                usb = false
                                model.startAll()
                            }
                            Button(tr("Desconectar todos", "Disconnect all")) {
                                usb = false
                                model.stopAll()
                            }
                            if slot.running {
                                Button(tr("Desconectar", "Disconnect") + " · " + slot.name) {
                                    usb = false
                                    slot.stop()
                                }
                            }
                        }.buttonStyle(.automatic).padding(16)
                    }
            }
            Spacer(minLength: 0)
            Button(model.layout == .single ? "OBS" : "OBS · " + outputLabel, systemImage: "display") { outputOptions.toggle() }
                .help(tr("Salida independiente para OBS", "Independent output for OBS"))
                .sheet(isPresented: $outputOptions) { OutputOptions(model: model) }
            Button(codec.rawValue, systemImage: "slider.horizontal.3") { video() }
                .overlay(alignment: .topTrailing) { if autoRecord { SignalLight(color: Circuit.lime) } }
                .help(tr("Códec, segmentos, repetición y baja latencia", "Codec, segments, replay and low latency"))
            Button {
                slot.snapshot()
            } label: {
                Image(systemName: "camera")
            }
            .disabled(slot.image == nil || slot.savingSnapshot)
            .help(tr("Guardar captura PNG", "Save PNG") + " · " + slot.name)
            .accessibilityLabel(tr("Captura PNG", "Save PNG") + " · " + slot.name)
            if slot.source?.multiOnly != true {
                Button("30 s", systemImage: slot.savingReplay ? "hourglass" : "arrow.counterclockwise") {
                    if slot.replayEnabled { slot.saveReplay() } else { video() }
                }
                .disabled(slot.savingReplay)
                .help(
                    slot.replayEnabled
                        ? tr("Guardar repetición", "Save replay") + " · " + slot.name
                        : tr("Activar repetición y reconectar", "Enable replay and reconnect"))
            }
            if model.layout == .multi {
                Button(tr("Vuelta", "Lap"), systemImage: "stopwatch") { model.markLap(channel: slot.id) }
                    .disabled(slot.image == nil)
                    .help(tr("Marcar vuelta", "Mark lap") + " · " + slot.name + " · ⌥\(slot.id + 1)")
                Button {
                    fullscreen()
                } label: {
                    Image(systemName: "arrow.up.left.and.arrow.down.right")
                }
                .help(tr("Pantalla completa", "Fullscreen mosaic"))
                .accessibilityLabel(tr("Pantalla completa del mosaico", "Fullscreen mosaic"))
            }
            Spacer(minLength: 0)
            DiskStatus(model: model, compact: true).lineLimit(1).minimumScaleFactor(0.80)
            if model.layout == .multi {
                Button(
                    model.mosaicRecording
                        ? tr("Parar mosaico", "Stop mosaic")
                        : (model.mosaicFinalizing ? tr("Guardando…", "Saving…") : tr("Grabar mosaico", "Record mosaic")),
                    systemImage: model.mosaicRecording ? "stop.fill" : "circle.fill"
                ) {
                    model.toggleMosaicRecording()
                }.buttonStyle(CircuitButton(primary: true, scale: scale)).disabled(model.mosaicFinalizing)
            } else {
                Button(
                    slot.recording
                        ? tr("Parar REC", "Stop REC")
                        : (slot.finalizingRecording ? tr("Guardando…", "Saving…") : tr("Grabar", "Record")),
                    systemImage: slot.recording ? "stop.fill" : "circle.fill"
                ) { slot.toggleRecording() }
                .buttonStyle(CircuitButton(primary: true, scale: scale))
                .disabled(slot.finalizingRecording || (!slot.recording && slot.image == nil))
            }
        }.buttonStyle(CircuitButton(scale: scale)).padding(.horizontal, 28 * scale).frame(height: 77 * scale)
            .overlay(alignment: .top) { Circuit.line.frame(height: 1) }
            .overlay(alignment: .top) {
                if model.layout == .multi && !model.mosaicMessage.isEmpty && !model.mosaicRecording {
                    Button {
                        model.mosaicMessage = ""
                    } label: {
                        Label(model.mosaicMessage, systemImage: "xmark.circle").font(.caption).circuitBadge()
                    }.buttonStyle(.plain).offset(y: -44)
                }
            }
    }
}
