import AVFoundation
import SwiftUI

enum EncoderBenchmark {
    struct Result: Sendable {
        let channels: Int
        let dropped: Int
        let failures: Int
        let seconds: Double
        var passed: Bool { failures == 0 && dropped == 0 && seconds < 1.5 }
        func suggestion(_ profile: RecordingProfile) -> String {
            if passed {
                return tr("Perfil recomendado para esta prueba", "Recommended profile for this test")
                    + " · " + profile.codec.rawValue + " · " + profile.quality.title
            }
            if failures > 0 && profile.codec == .hevc {
                return tr("Prueba H.264 en calidad equilibrada.", "Try H.264 at Balanced quality.")
            }
            if profile.quality == .high {
                return tr(
                    "Prueba la calidad equilibrada con los mismos canales.",
                    "Try Balanced quality with the same channels.")
            }
            return tr(
                "Prueba Ahorro de espacio o menos canales simultáneos.",
                "Try Compact quality or fewer simultaneous channels.")
        }
    }

    /// Thirty 1080p samples in one second for each encoder. No USB input,
    /// decoder, preview, compositor or user-owned files are involved.
    static func run(profile: RecordingProfile, channels: Int) async throws -> Result {
        guard (1...4).contains(channels) else { throw CocoaError(.validationNumberTooLarge) }
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: folder) }
        let samples = (0..<4).map { phase in
            var image = Data(count: 1920 * 1080 * 4)
            image.withUnsafeMutableBytes { (bytes: UnsafeMutableRawBufferPointer) in
                for line in 0..<1080 {
                    memset(
                        bytes.baseAddress!.advanced(by: line * 1920 * 4), Int32((line + phase * 25) % 256),
                        1920 * 4)
                }
            }
            return image
        }
        let start = ProcessInfo.processInfo.systemUptime
        return await withTaskGroup(of: (Int, Int).self) { tasks in
            for index in 0..<channels {
                let url = folder.appendingPathComponent("\(index).mp4")
                tasks.addTask {
                    let meter = SessionMeter()
                    let (stream, continuation) = AsyncStream<Bool>.makeStream()
                    do {
                        let recorder = try VideoRecorder(url: url, profile: profile, segmentSeconds: 0)
                        recorder.onDrop = { meter.recordingDrop() }
                        recorder.onEnd = { _, error in
                            continuation.yield(error == nil)
                            continuation.finish()
                        }
                        let clock = ContinuousClock()
                        let first = clock.now
                        for tick in 0..<30 {
                            try? await clock.sleep(until: first.advanced(by: .milliseconds(1000 * tick / 30)))
                            recorder.append(samples[(tick + index) % samples.count])
                        }
                        recorder.finish()
                        for await complete in stream {
                            let drops = meter.read().recordingDropped
                            let duration = try? await AVURLAsset(url: url).load(.duration)
                            let valid = (duration?.seconds ?? 0) > 0 && (complete || drops > 0)
                            return (drops, valid ? 0 : 1)
                        }
                    } catch { continuation.finish() }
                    return (0, 1)
                }
            }
            var failures = 0
            var dropped = 0
            for await outcome in tasks {
                dropped += outcome.0
                failures += outcome.1
            }
            return Result(
                channels: channels, dropped: dropped, failures: failures,
                seconds: ProcessInfo.processInfo.systemUptime - start)
        }
    }
}

struct BenchmarkView: View {
    @ObservedObject var model: MultiModel
    @Environment(\.dismiss) private var dismiss
    @State private var count = 1
    @State private var busy = false
    @State private var result = ""
    private let profile = RecordingProfile.current

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Label(tr("Prueba de rendimiento", "Performance test"), systemImage: "speedometer")
                .font(.title2.bold()).foregroundStyle(.mint)
            Text(
                "1080p · 30 FPS · \(profile.codec.rawValue) · \(profile.quality.title) · \(profile.mbps) Mb/s"
            )
            Text(
                tr(
                    "Codifica 1 s de vídeo sintético por canal en archivos temporales. No mide la recepción USB, la decodificación ni el mosaico. La recomendación es orientativa.",
                    "Encodes 1 s of synthetic video per channel into temporary files. USB reception, decoding and mosaic rendering are excluded. Results are indicative."
                )
            )
            .fixedSize(horizontal: false, vertical: true).foregroundStyle(.secondary)
            Picker(tr("Canales", "Channels"), selection: $count) {
                ForEach(1...4, id: \.self) { Text("\($0)").tag($0) }
            }.pickerStyle(.segmented).disabled(busy).onChange(of: count) { result = "" }
            if !model.canApplyProfile {
                Text(
                    tr(
                        "Desconecta los canales y espera al guardado antes de empezar.",
                        "Disconnect all channels and wait for saving to finish.")
                )
                .foregroundStyle(.orange)
            }
            if !result.isEmpty { Text(result).fixedSize(horizontal: false, vertical: true) }
            HStack {
                if busy { ProgressView().controlSize(.small) }
                Spacer()
                Button(tr("Cerrar", "Close")) { dismiss() }.keyboardShortcut(.cancelAction).disabled(busy)
                Button(tr("Probar", "Test")) { run() }.disabled(busy || !model.canApplyProfile)
            }
        }.padding(24).frame(width: 470).interactiveDismissDisabled(busy)
            .onAppear { count = model.layout == .multi ? 4 : 1 }
    }
    private func run() {
        busy = true
        result = ""
        Task {
            defer { busy = false }
            do {
                let stats = try await EncoderBenchmark.run(profile: profile, channels: count)
                let time = String(format: "%.2f s", stats.seconds)
                result =
                    tr(
                        "\(time) · \(stats.dropped) descartes · \(stats.failures) errores",
                        "\(time) · \(stats.dropped) drops · \(stats.failures) errors") + "\n"
                    + stats.suggestion(profile)
            } catch { result = error.localizedDescription }
        }
    }
}
