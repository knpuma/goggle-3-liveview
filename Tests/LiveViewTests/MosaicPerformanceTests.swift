import AppKit
import Testing

@testable import Goggles3Mac

/// End-to-end synthetic input test for scripts/check-mosaic.sh. Measures the
/// decoder and the recording pipeline independently of USB and the OBS window.
@Test(.enabled(if: ProcessInfo.processInfo.environment["STUDIO_MOSAIC_TEST"] == "1"))
@MainActor func measureFullHDMosaic() async throws {
    _ = try #require(ProcessInfo.processInfo.environment["LIVEVIEW_TEST_DIR"])
    signal(SIGPIPE, SIG_IGN)
    let suite = UUID().uuidString
    let prefs = try #require(UserDefaults(suiteName: suite))
    let defaults = UserDefaults.standard
    let oldCodec = defaults.object(forKey: "recordingCodec")
    let oldQuality = defaults.object(forKey: "recordingQuality")
    defer {
        prefs.removePersistentDomain(forName: suite)
        defaults.set(oldCodec, forKey: "recordingCodec")
        defaults.set(oldQuality, forKey: "recordingQuality")
    }
    defaults.set(RecordingCodec.avc.rawValue, forKey: "recordingCodec")
    defaults.set(RecordingQuality.standard.rawValue, forKey: "recordingQuality")
    let model = MultiModel(preferences: prefs)
    model.layout = .multi
    defer { model.stopAll() }
    for i in model.slots.indices {
        model.select(.demo(i + 1), slot: i)
        model.slots[i].start()
    }
    for _ in 0..<80 {
        if model.slots.allSatisfy({ $0.image != nil }) { break }
        try await Task.sleep(for: .milliseconds(100))
    }
    try #require(model.slots.allSatisfy { $0.image != nil })

    func sample(_ name: String) async throws {
        try await Task.sleep(for: .seconds(1))
        let meters = model.slots.compactMap { $0.connection?.meter }
        try #require(meters.count == 4)
        let start = meters.map { $0.read() }
        let then = ProcessInfo.processInfo.systemUptime
        try await Task.sleep(for: .seconds(12))
        let duration = ProcessInfo.processInfo.systemUptime - then
        let now = meters.map { $0.read() }
        let rates = zip(start, now).map { Double($1.decoded - $0.decoded) / duration }
        let skips = zip(start, now).map { $1.previewDropped - $0.previewDropped }
        print(name, "decoded FPS", rates, "preview skips", skips)
        #expect(rates.allSatisfy { $0 > 0 })
    }

    func waitForSave() async throws {
        for _ in 0..<150 {
            if !model.finalizing { return }
            try await Task.sleep(for: .milliseconds(100))
        }
        try #require(!model.finalizing)
    }

    try await sample("Decode only")
    model.toggleMosaicRecording()
    try #require(model.mosaicRecording)
    try await sample("Mosaic")
    model.toggleMosaicRecording()
    try await waitForSave()
    for slot in model.slots { slot.toggleRecording() }
    model.toggleMosaicRecording()
    try #require(model.mosaicRecording && model.slots.allSatisfy(\.recording))
    try await sample("Mosaic and four pilots")
    model.stopAll()
    try await waitForSave()
}
