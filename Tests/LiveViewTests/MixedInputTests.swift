import AVFoundation
import Foundation
import MultiCore
import Testing

@testable import Goggles3Mac

@Test func mixedAssignments() throws {
    let labels = CaptureDevice.labels([("second", "USB Video"), ("first", "USB Video"), ("first", "USB Video")])
    #expect(labels.count == 2 && labels[0].label != labels[1].label)
    #expect(labels[1] == CaptureDevice.labels([("second", "USB Video")]).first)
    for combination in 0..<81 {
        var assignments = SlotAssignments()
        var choices = combination
        for index in 0..<4 {
            let input: InputSelection
            switch choices % 3 {
            case 0: input = .usb(UInt64(index))
            case 1: input = .capture("hdmi-\(index)")
            default: input = .capture("cvbs-\(index)")
            }
            choices /= 3
            try assignments.assign(input, to: index)
            #expect(!assignments.available(input, for: (index + 1) % 4))
            #expect(throws: SlotAssignments.AssignmentError.duplicateDevice) {
                try assignments.assign(input, to: (index + 1) % 4)
            }
        }
        #expect(Set(assignments.sources.compactMap { $0 }).count == 4)
    }
}

@Test @MainActor func mixedOutputAndSelection() throws {
    let suite = UUID().uuidString
    let preferences = try #require(UserDefaults(suiteName: suite))
    defer { preferences.removePersistentDomain(forName: suite) }
    let model = MultiModel(preferences: preferences)
    model.layout = .multi
    let inputs = (0..<4).map { CaptureDevice(id: String($0), label: "Video") }
    model.updateCaptures(inputs)
    #expect(model.slots.allSatisfy { $0.source == nil })
    for slot in model.slots { model.select(.capture(String(slot.id)), slot: slot.id) }
    model.updateCaptures(Array(inputs.dropFirst()))
    model.start(model.slots[0])
    #expect(!model.slots[0].running && model.slots[0].source == .capture("0"))
    #expect(!model.enterFromHome(.single))
    #expect(model.layout == .multi)
    model.slots[2].running = true
    model.slots[2].name = "Vega 42"
    #expect(ViewerModel(id: 2, preferences: preferences).displayName == "Vega 42")
    model.overlay = .names
    model.hiddenOutputPilots.insert(1)
    #expect((0..<4).map(model.outputShowsData) == [true, false, true, true])
    model.overlay = .clean
    #expect(!(0..<4).contains(where: model.outputShowsData))
    model.overlay = .details
    #expect(!model.outputShowsData(for: 1))
    model.select(nil, slot: 0)
    #expect(model.enterFromHome(.single))
    model.chooseLiveSource(.capture("3"))
    #expect(model.channel == 0 && model.slots[0].source == nil)
    #expect(model.slots[2].running && model.slots[2].source == .capture("2"))
}

private func sampleImage(width: Int, height: Int, color: UInt32) throws -> CGImage {
    var pixel: CVPixelBuffer?
    let result = CVPixelBufferCreate(nil, width, height, kCVPixelFormatType_32BGRA, nil, &pixel)
    try #require(result == kCVReturnSuccess)
    let buffer = try #require(pixel)
    try #require(CVPixelBufferLockBaseAddress(buffer, []) == kCVReturnSuccess)
    let pointer = try #require(CVPixelBufferGetBaseAddress(buffer))
    pointer.initializeMemory(as: UInt32.self, repeating: color, count: CVPixelBufferGetBytesPerRow(buffer) * height / 4)
    CVPixelBufferUnlockBaseAddress(buffer, [])
    return try #require(CameraFrame.image(buffer, presentation: .zero))
}

@Test func captureGeometry() throws {
    let pal = try sampleImage(width: 720, height: 576, color: 0xFFFF0000)
    let ntsc = try sampleImage(width: 720, height: 480, color: 0xFF00FF00)
    let hd = try sampleImage(width: 1280, height: 720, color: 0xFF0000FF)
    let tile = CGRect(x: 960, y: 540, width: 960, height: 540)
    #expect(pal.width == 768 && ntsc.width == 640)
    #expect(CameraFrame.fit(pal, in: tile) == CGRect(x: 1080, y: 540, width: 720, height: 540))
    #expect(CameraFrame.fit(ntsc, in: tile) == CameraFrame.fit(pal, in: tile))
    #expect(CameraFrame.fit(hd, in: tile) == tile)
    #expect(CameraFrame.displayWidth(width: 720, height: 576, presentation: CGSize(width: 1024, height: 576)) == 1024)
}

#if DEBUG
private final class SimulatedCapture: CaptureSource, @unchecked Sendable {
    private let lock = NSLock()
    private var frame: (@Sendable (CGImage) -> Void)?
    private var failed: (@Sendable (String) -> Void)?
    func start(id: String, frame: @escaping @Sendable (CGImage) -> Void, failed: @escaping @Sendable (String) -> Void) {
        lock.withLock {
            self.frame = frame
            self.failed = failed
        }
    }
    func send(_ image: CGImage) { lock.withLock { frame }?(image) }
    func remove() { lock.withLock { failed }?("Disconnected") }
    func stop() { lock.withLock { frame = nil; failed = nil } }
}

@Test(.enabled(if: ProcessInfo.processInfo.environment["LIVEVIEW_TEST_DIR"] != nil))
@MainActor func mixedCaptureAndMosaic() async throws {
    signal(SIGPIPE, SIG_IGN)
    let folder = try Media.directory()
    func recordings() throws -> Set<URL> {
        Set(try FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil).filter { $0.pathExtension == "mp4" })
    }
    let before = try recordings()
    let suite = UUID().uuidString
    let settings = try #require(UserDefaults(suiteName: suite))
    defer { settings.removePersistentDomain(forName: suite) }
    settings.set(true, forKey: "autoRecord")
    settings.set(true, forKey: "instantReplay")
    let model = MultiModel(preferences: settings)
    model.layout = .multi
    defer { model.stopAll() }
    let hd = SimulatedCapture(), analog = SimulatedCapture()
    let blue = try sampleImage(width: 1280, height: 720, color: 0xFF0000FF)
    let red = try sampleImage(width: 720, height: 576, color: 0xFFFF0000)
    model.updateCaptures(CaptureDevice.labels([("hd", "Video"), ("av", "Video")]))
    model.select(.demo(1), slot: 0)
    model.select(.demo(2), slot: 1)
    model.select(.capture("hd"), slot: 2)
    model.select(.capture("av"), slot: 3)
    model.slots[2].start(capture: hd)
    model.slots[3].start(capture: analog)
    model.startAll()
    hd.send(blue)
    analog.send(red)
    for _ in 0..<50 {
        if model.slots.allSatisfy(\.recording) { break }
        try await Task.sleep(for: .milliseconds(50))
    }
    try #require(model.slots.allSatisfy { $0.recording })
    #expect(!model.slots[2].replayEnabled && !model.slots[3].replayEnabled)
    model.toggleMosaicRecording()
    try #require(model.mosaicRecording)
    for index in 0..<46 {
        if index == 12 { model.switchPilot(3) }
        hd.send(blue)
        analog.send(red)
        try await Task.sleep(for: .milliseconds(35))
    }
    analog.remove()
    try await Task.sleep(for: .milliseconds(80))
    #expect(!model.slots[3].running && model.slots[3].image == nil)
    #expect(model.slots.prefix(3).allSatisfy(\.running) && model.mosaicRecording)
    model.stopAll()
    for _ in 0..<100 {
        if !model.finalizing { break }
        try await Task.sleep(for: .milliseconds(50))
    }
    try #require(!model.finalizing)
    let output = try recordings().subtracting(before)
    #expect(output.count == 5)
    #expect(output.filter { $0.lastPathComponent.hasPrefix("UVC_") }.count == 2)
    for url in output {
        let duration = try await AVURLAsset(url: url).load(.duration)
        #expect(duration.seconds > 1)
    }
}

@Test @MainActor func fourCaptureInputsStayIndependent() async throws {
    let suite = UUID().uuidString
    let preferences = try #require(UserDefaults(suiteName: suite))
    defer { preferences.removePersistentDomain(forName: suite) }
    let model = MultiModel(preferences: preferences)
    model.layout = .multi
    defer { model.stopAll() }
    let cameras = (0..<4).map { _ in SimulatedCapture() }
    model.updateCaptures(CaptureDevice.labels((0..<4).map { ("input-\($0)", "USB Video") }))
    for (index, camera) in cameras.enumerated() {
        let id = model.captures[index].id
        model.select(.capture(id), slot: index)
        model.slots[index].start(capture: camera)
        camera.send(try sampleImage(width: 640 + index * 16, height: 480, color: 0xff0000ff))
    }
    try await Task.sleep(for: .milliseconds(90))
    #expect(model.slots.map { $0.image?.width } == [640, 656, 672, 688])
    model.switchPilot(1)
    model.overlay = .names
    model.output = .follow
    #expect(model.outputChannel == 1 && model.thumbnails.count == 3)
    cameras[1].remove()
    try await Task.sleep(for: .milliseconds(90))
    #expect(model.slots.map { $0.running } == [true, false, true, true])
    #expect(model.slots[1].image == nil)
    model.slots[1].start(capture: SimulatedCapture())
    cameras[1].send(try sampleImage(width: 800, height: 600, color: 0xff00ff00))
    try await Task.sleep(for: .milliseconds(50))
    #expect(model.slots[1].image == nil && model.slots[1].running)
}
#endif

#if DEBUG
/// Synthetic PAL frames start at the camera callback. This benchmark excludes
/// the USB transport, hardware drivers, and any external broadcast software.
@Test(.enabled(if: ProcessInfo.processInfo.environment["STUDIO_PAL_TEST"] == "1"))
@MainActor func measureFourPALInputs() async throws {
    _ = try #require(ProcessInfo.processInfo.environment["LIVEVIEW_TEST_DIR"])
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
    let cameras = (0..<4).map { _ in SimulatedCapture() }
    let colors: [UInt32] = [0xffe00000, 0xff00e000, 0xff0000e0, 0xffe0e000]
    model.updateCaptures(CaptureDevice.labels((0..<4).map { ("pal-\($0)", "USB Video") }))
    try #require(Set(model.captures.map(\.label)).count == 4)
    for (index, camera) in cameras.enumerated() {
        model.select(.capture("pal-\(index)"), slot: index)
        model.slots[index].start(capture: camera)
        camera.send(try sampleImage(width: 720, height: 576, color: colors[index]))
    }
    try await Task.sleep(for: .milliseconds(150))
    try #require(model.slots.allSatisfy { $0.image?.width == 768 && $0.image?.height == 576 })
    for slot in model.slots { slot.toggleRecording() }
    model.toggleMosaicRecording()
    try #require(model.mosaicRecording && model.slots.allSatisfy(\.recording))
    let start = ProcessInfo.processInfo.systemUptime
    for frame in 0..<300 {
        for (index, camera) in cameras.enumerated() {
            let color = colors[index] ^ UInt32(frame % 32) * 0x010101
            camera.send(try sampleImage(width: 720, height: 576, color: color))
        }
        let wait = start + Double(frame + 1) / 25 - ProcessInfo.processInfo.systemUptime
        if wait > 0 { try await Task.sleep(for: .seconds(wait)) }
    }
    let elapsed = ProcessInfo.processInfo.systemUptime - start
    print("PAL input FPS per source", 300 / elapsed, "preview skips",
          model.slots.compactMap { $0.connection?.meter.read().previewDropped })
    model.stopAll()
    for _ in 0..<150 {
        if !model.finalizing { break }
        try await Task.sleep(for: .milliseconds(100))
    }
    #expect(!model.finalizing)
}
#endif
