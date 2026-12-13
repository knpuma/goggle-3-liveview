import Foundation
import SwiftUI
import Testing

@testable import Goggles3Mac

@Test func sessionCountsOneInterruptionPerGap() {
    let meter = SessionMeter()
    #expect(meter.read(at: 20).interruptions == 0)
    meter.frame(omitted: false, at: 20)
    meter.frame(omitted: true, at: 20.5)
    meter.recordingDrop()
    #expect(meter.read(at: 20.5).averageFPS == 2)
    #expect(meter.read(at: 23.49).interruptions == 0)
    #expect(meter.read(at: 23.5).interruptions == 1)
    #expect(meter.read(at: 24).interruptions == 1)
    meter.frame(omitted: false, at: 25)
    meter.frame(omitted: false, at: 29)
    meter.finish(at: 29.5, unexpected: true)
    meter.frame(omitted: true, at: 30)
    let report = meter.read(at: 45)
    #expect(report.interruptions == 3)
    #expect(report.duration == 9.5)
    #expect(report.decoded == 4)
    #expect(report.recordingDropped == 1)
    #expect(report.previewDropped == 1)
}

@Test func firstMarkStartsIndependentTimers() {
    let a = SessionMeter()
    let b = SessionMeter()
    a.frame(omitted: false, at: 0)
    b.frame(omitted: false, at: 0)
    #expect(a.lap(at: 1.0))
    #expect(a.read(at: 1).laps.isEmpty)
    #expect(!a.lap(at: 1))
    #expect(!a.lap(at: .nan))
    #expect(b.lap(at: 2))
    #expect(a.lap(at: 2.5))
    #expect(b.lap(at: 3))
    #expect(a.lap(at: 4.5))
    #expect(a.read(at: 4.5).laps == [1.5, 2])
    a.resetLaps()
    #expect(a.lap(at: 9))
    let state = a.read(at: 9)
    #expect(state.laps.isEmpty)
    #expect(state.completedHeats == [[1.5, 2]])
    #expect(b.read(at: 9).laps == [1])
    a.finish(at: 10)
    #expect(!a.lap(at: 11))
}

@Test @MainActor func profilesAvoidReassigningUSB() throws {
    let suite = UUID().uuidString
    let prefs = try #require(UserDefaults(suiteName: suite))
    defer { prefs.removePersistentDomain(forName: suite) }
    let model = MultiModel(preferences: prefs)
    model.updateDevices([DetectedDevice(id: 99, label: "USB A")])
    let pilots = (0..<4).map { Pilot(name: "Pilot \($0)", color: PilotColor.allCases[$0]) }
    let profile = PilotProfile(title: "Heat A", pilots: pilots.reversed())
    model.saveProfile(profile)
    #expect(MultiModel(preferences: prefs).profiles == [profile])
    model.slots[0].running = true
    #expect(!model.applyProfile(profile))
    #expect(model.slots[0].source == .usb(99))
    model.slots[0].running = false
    #expect(model.applyProfile(profile))
    #expect(model.slots.map(\.pilot) == profile.pilots)
    #expect(model.slots.allSatisfy { $0.source == nil })
    let reopened = MultiModel(preferences: prefs)
    reopened.updateDevices([DetectedDevice(id: 100, label: "USB A")])
    #expect(reopened.slots.allSatisfy { $0.source == nil })
    reopened.select(.usb(100), slot: 1)
    #expect(reopened.slots[1].source == .usb(100))
    reopened.removeProfile(profile.id)
    #expect(MultiModel(preferences: prefs).profiles.isEmpty)
}

@Test @MainActor func shortcutsRespectEditingAndOutput() {
    #expect(PilotShortcut.parse("1", modifiers: [], editing: true) == nil)
    #expect(PilotShortcut.parse("1", modifiers: .command, editing: false) == nil)
    #expect(PilotShortcut.parse("4", modifiers: .option, editing: false) == .lap(3))
    #expect(PilotShortcut.parse("2", modifiers: .numericPad, editing: false) == .select(1))
    let model = MultiModel()
    model.layout = .multi
    model.output = .pilot(2)
    model.slots[2].recording = true
    model.mosaicRecording = true
    model.switchPilot(1)
    #expect(model.layout == .multi && model.spotlight && model.channel == 1)
    #expect(model.thumbnails.map(\.id) == [0, 2, 3])
    #expect(model.output.source(layout: model.layout, channel: model.channel) == 2)
    #expect(OutputSelection.mosaic.source(layout: model.layout, channel: 1) == nil)
    model.switchPilot(3)
    #expect(model.channel == 3 && model.spotlight)
    #expect(model.thumbnails.map(\.id) == [0, 1, 2])
    model.switchPilot(3)
    #expect(model.layout == .multi && !model.spotlight)
    #expect(model.slots[2].recording && model.mosaicRecording)
}

@Test func diskUsesCurrentRecordingsNotNewPreference() {
    let idle = DiskEstimate(available: 900_000_000, rates: [], fallback: 12)
    #expect(idle.seconds == 600)
    let busy = DiskEstimate(available: 900_000_000, rates: [6, 8, 24, 4], fallback: 16)
    #expect(busy.mbps == 42)
    #expect(busy.seconds == 171)
}

@Test(.enabled(if: ProcessInfo.processInfo.environment["STUDIO_BENCHMARK"] == "1"))
func realBenchmark() async throws {
    for profile in [
        RecordingProfile(codec: .avc, quality: .standard),
        RecordingProfile(codec: .hevc, quality: .standard),
    ] {
        let result = try await EncoderBenchmark.run(profile: profile, channels: 4)
        print("Studio benchmark", profile.codec.rawValue, result)
        #expect(result.seconds > 0.9)
        #expect(result.failures == 0)
    }
}

@Test(.enabled(if: ProcessInfo.processInfo.environment["STUDIO_TOOLS_PREVIEW"] != nil))
@MainActor func renderWorkspaceTools() async throws {
    _ = NSApplication.shared
    let path = try #require(ProcessInfo.processInfo.environment["STUDIO_TOOLS_PREVIEW"])
    let suite = UUID().uuidString
    let prefs = try #require(UserDefaults(suiteName: suite))
    defer { prefs.removePersistentDomain(forName: suite) }
    prefs.set(true, forKey: "instantReplay")
    let model = MultiModel(preferences: prefs)
    let defaults = UserDefaults.standard
    let language = defaults.object(forKey: "language")
    let auto = defaults.object(forKey: "autoRecord")
    defer {
        defaults.set(language, forKey: "language")
        defaults.set(auto, forKey: "autoRecord")
    }
    defaults.set("es", forKey: "language")
    defaults.set(true, forKey: "autoRecord")
    if ProcessInfo.processInfo.environment["LIVEVIEW_TEST_DIR"] != nil {
        signal(SIGPIPE, SIG_IGN)
        model.select(.demo(1), slot: 0)
        model.start(model.slots[0])
        for _ in 0..<50 {
            if model.slots[0].image != nil { break }
            try await Task.sleep(for: .milliseconds(100))
        }
        model.markLap(channel: 0)
    }
    defer {
        model.slots[0].recording = false
        model.stopAll()
    }
    for slot in model.slots {
        slot.recording = true
        slot.recordingMessage = "REC · H.265 · example.mp4"
        slot.running = true
    }
    model.mosaicRecording = true
    model.mosaicMessage = "REC 2×2 · H.264 · 1920×1080 · MULTI.mp4"
    func capture(_ view: some View, _ name: String, _ width: Int, _ height: Int) throws {
        let host = NSHostingView(rootView: view.frame(width: CGFloat(width), height: CGFloat(height)))
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: width, height: height),
            styleMask: [.borderless], backing: .buffered, defer: false)
        window.contentView = host
        host.appearance = NSAppearance(named: .darkAqua)
        host.layoutSubtreeIfNeeded()
        window.display()
        let rep = try #require(host.bitmapImageRepForCachingDisplay(in: host.bounds))
        host.cacheDisplay(in: host.bounds, to: rep)
        let data = try #require(rep.representation(using: .png, properties: [:]))
        try data.write(to: URL(fileURLWithPath: path).appendingPathComponent(name + ".png"))
    }
    model.layout = .multi
    try capture(Workspace(model: model, showHome: false), "multi", 960, 620)
    if let meter = model.slots[0].connection?.meter, let last = meter.read().last {
        model.slots[0].checkSignal(at: last + 5)
        #expect(model.slots[0].staleSeconds == 5)
        try capture(Workspace(model: model, showHome: false), "stale", 960, 620)
    }
    model.layout = .single
    try capture(Workspace(model: model, showHome: false), "single", 960, 620)
    try capture(PilotProfilesView(model: model).background(Color.black), "profiles", 570, 465)
    try capture(VideoOptions(model: model).background(Color.black), "options", 400, 530)
}

#if DEBUG
    @Test(.enabled(if: ProcessInfo.processInfo.environment["STUDIO_REPLAY_TEST"] == "1"))
    @MainActor func integratedReplayAndReconnect() async throws {
        signal(SIGPIPE, SIG_IGN)
        let suite = UUID().uuidString
        let prefs = try #require(UserDefaults(suiteName: suite))
        defer { prefs.removePersistentDomain(forName: suite) }
        prefs.set(true, forKey: "instantReplay")
        let model = MultiModel(preferences: prefs)
        model.select(.demo(1), slot: 0)
        let slot = model.slots[0]
        defer { model.stopAll() }
        model.start(slot)
        for _ in 0..<50 {
            if slot.image != nil { break }
            try await Task.sleep(for: .milliseconds(100))
        }
        try #require(slot.image != nil && slot.replayEnabled, "\(slot.status) \(slot.log)")
        #expect(model.markLap(channel: 0))
        slot.toggleRecording()
        try #require(slot.recording)
        try await Task.sleep(for: .seconds(1.5))
        #expect(model.markLap(channel: 0))
        slot.saveReplay()
        for _ in 0..<50 {
            if !slot.savingReplay { break }
            try await Task.sleep(for: .milliseconds(100))
        }
        #expect(slot.snapshotMessage.contains("Replay-1_"), "\(slot.snapshotMessage)")
        #expect(slot.recording)
        model.reconnect(slot)
        for _ in 0..<60 {
            if slot.recording && slot.image != nil { break }
            try await Task.sleep(for: .milliseconds(100))
        }
        #expect(slot.recording && slot.running)
        #expect(slot.source == .demo(1))
        #expect(model.sessions.count == 2)
        #expect(model.sessions.first?.meter.read().laps.count == 1)
        try await Task.sleep(for: .seconds(0.5))
        model.stopAll()
        for _ in 0..<50 {
            if !model.finalizing { break }
            try await Task.sleep(for: .milliseconds(100))
        }
        #expect(!model.finalizing)
    }
#endif

@Test func externalAndManualLapClocksAreSeparate() {
    let meter = SessionMeter()
    meter.frame(omitted: false, at: 0)
    #expect(meter.lap(at: 1, external: true))
    #expect(meter.lap(at: 4.5, external: true))
    #expect(meter.lap(at: 5))
    #expect(meter.lap(at: 7))
    let state = meter.read(at: 7)
    #expect(state.completedHeats == [[3.5]])
    #expect(state.laps == [2.0])
    #expect(state.externalHeats == [0])
}
