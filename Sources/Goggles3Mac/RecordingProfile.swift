import AVFoundation
import SwiftUI

enum RecordingCodec: String, CaseIterable {
    case avc = "H.264"
    case hevc = "H.265"
    var type: AVVideoCodecType { self == .avc ? .h264 : .hevc }
}

enum RecordingQuality: String, CaseIterable {
    case compact, standard, high
    var title: String {
        switch self {
        case .compact: return tr("Ahorro de espacio", "Compact")
        case .standard: return tr("Equilibrada", "Balanced")
        case .high: return tr("Alta calidad", "High quality")
        }
    }
}

struct RecordingProfile {
    let codec: RecordingCodec
    let quality: RecordingQuality
    var mbps: Int {
        switch (codec, quality) {
        case (.avc, .compact): 6
        case (.avc, .standard): 12
        case (.avc, .high): 24
        case (.hevc, .compact): 4
        case (.hevc, .standard): 8
        case (.hevc, .high): 16
        }
    }
    static var current: Self {
        let defaults = UserDefaults.standard
        return RecordingProfile(
            codec: RecordingCodec(rawValue: defaults.string(forKey: "recordingCodec") ?? "") ?? .avc,
            quality: RecordingQuality(rawValue: defaults.string(forKey: "recordingQuality") ?? "")
                ?? .standard)
    }
    var settings: [String: Any] {
        [
            AVVideoCodecKey: codec.type, AVVideoWidthKey: 1920, AVVideoHeightKey: 1080,
            AVVideoCompressionPropertiesKey: [
                AVVideoAverageBitRateKey: mbps * 1_000_000,
                AVVideoMaxKeyFrameIntervalDurationKey: 2,
            ],
        ]
    }
}

struct VideoOptions: View {
    @ObservedObject var model: MultiModel
    @AppStorage("recordingCodec") private var codec = RecordingCodec.avc
    @AppStorage("recordingQuality") private var quality = RecordingQuality.standard
    @AppStorage("hardwareDecoding") private var hardwareDecoding = true
    @AppStorage("lowLatency") private var lowLatency = false
    @AppStorage("autoRecord") private var autoRecord = false
    @AppStorage("instantReplay") private var instantReplay = false
    @AppStorage("segmentMinutes") private var segmentMinutes = 0

    var body: some View {
        let profile = RecordingProfile(codec: codec, quality: quality)
        VStack(alignment: .leading, spacing: 10) {
            Text(tr("Grabación MP4", "MP4 recording")).font(.headline)
            Picker("Codec", selection: $codec) {
                Text("H.264 · AVC").tag(RecordingCodec.avc)
                Text("H.265 · HEVC").tag(RecordingCodec.hevc)
            }.labelsHidden().pickerStyle(.segmented)
            Picker(tr("Calidad", "Quality"), selection: $quality) {
                ForEach(RecordingQuality.allCases, id: \.self) { item in
                    Text(item.title).tag(item)
                }
            }
            Text("1080p  ·  \(profile.mbps) Mb/s  ·  ≈ \(Int(Double(profile.mbps) * 7.5)) MB/min")
                .monospacedDigit().foregroundStyle(.mint)
            Text(
                tr(
                    "Estimación por archivo. El cambio se aplica a la próxima grabación.",
                    "Estimate per file. Changes apply to the next recording.")
            )
            .font(.caption).foregroundStyle(.secondary)
            DiskStatus(model: model)
            Picker(tr("Dividir MP4 cada", "Split MP4 every"), selection: $segmentMinutes) {
                Text(tr("Sin dividir", "Off")).tag(0)
                Text("5 min").tag(5)
                Text("10 min").tag(10)
            }.pickerStyle(.segmented)
            Toggle(
                tr("Grabar al recibir vídeo", "Record when video starts"), isOn: $autoRecord)
            Divider()
            Text(tr("Vídeo en directo", "Live video")).font(.headline)
            Toggle(tr("Aceleración H.264 · VideoToolbox", "H.264 acceleration · VideoToolbox"), isOn: $hardwareDecoding)
            Text(tr("Al reconectar, usa hardware si está disponible. Desactívala para usar la CPU. No afecta a las capturadoras UVC.",
                    "On reconnect, use hardware when available. Turn off to use the CPU. UVC inputs are unaffected."))
                .font(.caption).foregroundStyle(.secondary)
            Toggle(tr("Baja latencia", "Low latency"), isOn: $lowLatency)
            Toggle(tr("Repetición instantánea", "Instant replay"), isOn: $instantReplay)
            Text(
                tr(
                    "Hasta 30 s de vídeo H.264 en memoria (64 MiB por señal). Usa la flecha de repetición para guardar el MP4.",
                    "Keep up to 30 s of H.264 video in memory (64 MiB per feed). Use the replay arrow to save the MP4."
                )
            )
            .font(.caption).foregroundStyle(.secondary)
            Text(
                tr(
                    "La baja latencia se aplica a DJI y Wi-Fi al reconectar. La repetición solo está disponible para DJI. Si bajan los FPS, desactiva la baja latencia y vuelve a conectar.",
                    "Low latency applies to DJI and Wi-Fi on reconnect. Replay is available for DJI only. If FPS drops, disable low latency and reconnect.")
            )
            .font(.caption).foregroundStyle(.secondary)
        }.padding(20).frame(width: 380).fixedSize(horizontal: false, vertical: true)
            .toggleStyle(.switch).controlSize(.small).buttonStyle(.automatic)
    }
}
