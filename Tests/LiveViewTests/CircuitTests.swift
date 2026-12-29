import Foundation
import SwiftUI
import Testing

@testable import Goggles3Mac

@Test @MainActor func singleViewerUsesOneSourceAndPreservesMulti() {
    let model = MultiModel()
    model.enterFromHome(.multi)
    model.select(.usb(10), slot: 0)
    model.select(.usb(11), slot: 1)
    model.slots[1].running = true
    model.slots[1].recording = true
    model.mosaicRecording = true
    model.output = .pilot(3)
    model.overlay = .details
    model.switchPilot(0)
    model.enterFromHome(.single)
    #expect(model.channel == 1 && model.outputChannel == 1)
    #expect(!model.spotlight && model.thumbnails.isEmpty)
    #expect(!model.outputShowsData(for: 1))
    model.liveStats = true
    #expect((0..<4).map(model.outputShowsData) == [false, true, false, false])
    for i in 0..<4 { model.switchPilot(i) }
    model.chooseLiveSource(.usb(10))
    #expect(model.layout == .single && model.channel == 1)
    #expect(model.slots[1].recording && model.mosaicRecording)
    model.enterFromHome(.multi)
    #expect(model.outputChannel == 3 && model.outputShowsData(for: 3))
    #expect(!model.spotlight && model.thumbnails.isEmpty)
    model.slots[1].recording = false
    model.slots[1].running = false
    model.enterFromHome(.single)
    model.chooseLiveSource(.usb(10))
    #expect(model.channel == 0 && model.outputChannel == 0)
    #expect(model.slots[1].source == .usb(11))
}

@Test @MainActor func outputDataIsIndependentOfSpotlight() {
    let model = MultiModel()
    model.layout = .multi
    #expect(model.overlay == .clean)
    #expect((0..<4).allSatisfy { !model.outputShowsData(for: $0) })
    model.overlay = .details
    model.hiddenOutputPilots = [0, 3]
    #expect((0..<4).map(model.outputShowsData) == [false, true, true, false])
    model.switchPilot(0)
    #expect(model.outputChannel == nil)
    model.output = .follow
    #expect(model.outputChannel == 0)
    #expect(!model.outputShowsData(for: 1))
    model.fullscreenPilot = 1
    #expect(model.outputChannel == 1 && model.outputShowsData(for: 1))
    model.fullscreenPilot = nil
    model.switchPilot(0)
    #expect(model.outputChannel == nil)
    model.switchPilot(0)
    #expect(!model.outputShowsData(for: 0))
    model.output = .pilot(0)
    #expect(!model.outputShowsData(for: 0))
    model.hiddenOutputPilots.remove(0)
    #expect(model.outputShowsData(for: 0))
    model.overlay = .clean
    #expect(!model.outputShowsData(for: 0))
    #expect(model.channel == 0 && model.spotlight && model.thumbnails.count == 3)
}

@Test(.enabled(if: ProcessInfo.processInfo.environment["STUDIO_CIRCUIT_PREVIEW"] != nil))
@MainActor func renderCircuit() throws {
    _ = NSApplication.shared
    let path = try #require(ProcessInfo.processInfo.environment["STUDIO_CIRCUIT_PREVIEW"])
    let target = URL(fileURLWithPath: path)
    let suite = UUID().uuidString
    let settings = try #require(UserDefaults(suiteName: suite))
    let previous = UserDefaults.standard.object(forKey: "language")
    defer {
        settings.removePersistentDomain(forName: suite)
        UserDefaults.standard.set(previous, forKey: "language")
    }
    let model = MultiModel(preferences: settings)
    UserDefaults.standard.set("es", forKey: "language")
    @discardableResult
    func capture(_ view: some View, _ name: String, _ w: Int = 1280, _ h: Int = 800) throws -> NSBitmapImageRep {
        let host = NSHostingView(rootView: view.frame(width: CGFloat(w), height: CGFloat(h)))
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: w, height: h),
            styleMask: [.borderless], backing: .buffered, defer: false)
        window.contentView = host
        host.appearance = NSAppearance(named: .darkAqua)
        host.layoutSubtreeIfNeeded()
        window.display()
        let rep = try #require(host.bitmapImageRepForCachingDisplay(in: host.bounds))
        host.cacheDisplay(in: host.bounds, to: rep)
        let data = try #require(rep.representation(using: .png, properties: [:]))
        try data.write(to: target.appendingPathComponent(name + ".png"))
        return rep
    }
    try capture(Workspace(model: model), "home")
    try capture(Workspace(model: model), "home-small", 960, 620)
    try capture(Workspace(model: model, showHome: false), "offline-live", 960, 620)
    model.layout = .multi
    try capture(Workspace(model: model, showHome: false), "offline-multi", 960, 620)
    try capture(WalksnailSetup(model: model, slot: model.slots[0]), "wifi-setup", 530, 450)
    try capture(WalksnailSetup(model: model, slot: model.slots[0], router: true), "router-setup", 530, 570)
    let blank = try capture(OutputCanvas(model: model), "obs-empty", 640, 360)
    for y in stride(from: 0, to: blank.pixelsHigh, by: 4) {
        for x in stride(from: 0, to: blank.pixelsWide, by: 4) {
            guard let color = blank.colorAt(x: x, y: y)?.usingColorSpace(.sRGB),
                color.redComponent < 0.01, color.greenComponent < 0.01, color.blueComponent < 0.01
            else {
                Issue.record("Unexpected pixel at \(x), \(y)")
                return
            }
        }
    }

    // Design fixtures are read only for these optional renders. They are never packaged as live feeds.
    let url = URL(fileURLWithPath: FileManager.default.currentDirectoryPath).appendingPathComponent("Tests/Fixtures/circuito.webp")
    let source = try #require(CGImageSourceCreateWithURL(url as CFURL, nil))
    let atlas = try #require(CGImageSourceCreateImageAtIndex(source, 0, nil))
    let w = atlas.width / 2
    let h = atlas.height / 2
    if ProcessInfo.processInfo.environment["LIVEVIEW_TEST_DIR"] != nil {
        signal(SIGPIPE, SIG_IGN)
        let race = MultiModel(preferences: settings)
        defer { race.stopAll() }
        let start = ProcessInfo.processInfo.systemUptime - 75
        for (i, slot) in race.slots.enumerated() {
            slot.name = ["Álex", "Luna", "Hugo", "Vega"][i]
            race.select(.demo(i + 1), slot: i)
            race.start(slot)
            let meter = try #require(slot.connection?.meter)
            meter.frame(omitted: false, at: start)
            for seconds in [0.0, 20.135, 39.218, 59.564] {
                try #require(meter.lap(at: start + seconds * (1 + Double(i) * 0.051)))
            }
            #expect(meter.read().laps.count == 3)
        }
        try capture(LiveTimingBoard(model: race), "times", 900, 444)
    }
    model.updateDevices((0..<2).map { DetectedDevice(id: UInt64($0 + 1), label: "USB · \($0+1)") })
    model.updateCaptures(CaptureDevice.labels([("vid1", "HDMI Video"), ("vid2", "AV Video")]))
    model.select(.capture("vid1"), slot: 2)
    model.select(.capture("vid2"), slot: 3)
    for (i, slot) in model.slots.enumerated() {
        slot.name = ["Álex", "Luna", "Hugo", "Vega"][i]
        slot.image = atlas.cropping(to: CGRect(x: i % 2 * w + 2, y: i / 2 * h + 2, width: w - 4, height: h - 4))
        if i == 3, let image = slot.image {
            let width = image.height * 4 / 3
            slot.image = image.cropping(to: CGRect(x: (image.width - width) / 2, y: 0, width: width, height: image.height))
        }
        slot.fps = [60, 60, 30, 25][i]
        slot.bitrate = [13.2, 12.4, 11.8, 13.4][i]
        slot.running = true
        slot.recording = true
        slot.recordingStarted = Date().addingTimeInterval(-161)
    }
    model.mosaicRecording = true
    model.output = .mosaic
    try capture(Workspace(model: model, showHome: false), "multi")
    try capture(Workspace(model: model, showHome: false), "multi-small", 960, 620)
    model.switchPilot(0)
    try capture(Workspace(model: model, showHome: false), "spotlight")
    try capture(OutputCanvas(model: model), "obs-only", 960, 540)
    try capture(OutputOptions(model: model), "obs-panel-clean", 824, 466)
    model.overlay = .names
    try capture(OutputCanvas(model: model), "obs-names", 1280, 720)
    try capture(OutputOptions(model: model), "obs-names-panel", 824, 466)
    model.overlay = .details
    model.hiddenOutputPilots = [0, 3]
    try capture(CleanOutput(model: model), "obs-two-data", 960, 540)
    try capture(OutputOptions(model: model), "obs-panel", 824, 466)
    model.output = .pilot(0)
    try capture(OutputOptions(model: model), "obs-panel-solo", 824, 466)
    model.output = .mosaic
    model.layout = .single
    try capture(Workspace(model: model, showHome: false), "live")
    try capture(OutputOptions(model: model), "obs-live", 824, 466)
    UserDefaults.standard.set("en", forKey: "language")
    try capture(Workspace(model: model, showHome: false), "live-small-en", 960, 620)
}

#if DEBUG
    @Test(.enabled(if: ProcessInfo.processInfo.environment["STUDIO_CIRCUIT_EVENTS"] == "1"))
    @MainActor func multiPointer() async throws {
        _ = NSApplication.shared
        let model = MultiModel()
        model.layout = .multi
        let source = try #require(
            CGImageSourceCreateWithURL(
                URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
                    .appendingPathComponent("Tests/Fixtures/circuito.webp") as CFURL, nil))
        let feed = try #require(CGImageSourceCreateImageAtIndex(source, 0, nil))
        for slot in model.slots {
            slot.image = feed
            slot.running = true
            slot.recording = true
        }
        model.mosaicRecording = true
        let host = NSHostingView(rootView: Workspace(model: model, showHome: false).frame(width: 1280, height: 800))
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 1280, height: 800),
            styleMask: [.borderless], backing: .buffered, defer: false)
        window.contentView = host
        window.alphaValue = 0.01
        window.orderBack(nil)
        defer { window.orderOut(nil) }
        try await Task.sleep(for: .milliseconds(150))
        host.layoutSubtreeIfNeeded()
        window.display()
        func click(x: Int, y: Int) async throws {
            for kind in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
                let press = try #require(
                    NSEvent.mouseEvent(
                        with: kind, location: NSPoint(x: x, y: 800 - y), modifierFlags: [],
                        timestamp: ProcessInfo.processInfo.systemUptime,
                        windowNumber: window.windowNumber,
                        context: nil, eventNumber: 1, clickCount: 1, pressure: 1))
                window.sendEvent(press)
            }
            try await Task.sleep(for: .milliseconds(90))
            host.layoutSubtreeIfNeeded()
        }
        try await click(x: 1104, y: 369)
        #expect(model.channel == 1 && !model.spotlight)
        try await click(x: 850, y: 165)
        try #require(model.channel == 1 && model.layout == .multi && model.spotlight)
        try await click(x: 1080, y: 630)
        try #require(model.channel == 3 && model.spotlight)
        try await click(x: 350, y: 285)
        #expect(model.layout == .multi && !model.spotlight)
        try await click(x: 350, y: 170)
        try #require(model.spotlight)
        try await click(x: 253, y: 175)
        #expect(!model.spotlight)
        #expect(model.slots.allSatisfy(\.recording) && model.mosaicRecording)
        try await click(x: 460, y: 39)
        try await click(x: 1070, y: 266)
        try #require(model.layout == .single)
        try await click(x: 890, y: 420)
        #expect(!model.spotlight && model.thumbnails.isEmpty)
        try await click(x: 640, y: 39)
        try await click(x: 1070, y: 438)
        try #require(model.layout == .multi)
        #expect(model.slots.allSatisfy(\.recording) && model.mosaicRecording)
        let visibleWindows = Set(NSApp.windows.filter(\.isVisible))
        try await click(x: 1172, y: 39)
        let menu = try #require(NSApp.windows.first { $0.isVisible && !visibleWindows.contains($0) })
        #expect(menu.frame.height > 100)
        menu.orderOut(nil)
    }
#endif
