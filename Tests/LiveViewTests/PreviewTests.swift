import SwiftUI
import Testing

@testable import Goggles3Mac

// Optional, offscreen render of the real home view without requesting screen capture.
@Test(.enabled(if: ProcessInfo.processInfo.environment["LIVEVIEW_PREVIEW_DIR"] != nil))
@MainActor func renderHome() throws {
    _ = NSApplication.shared
    let path = try #require(ProcessInfo.processInfo.environment["LIVEVIEW_PREVIEW_DIR"])
    let model = MultiModel()
    let previous = UserDefaults.standard.object(forKey: "language")
    defer { UserDefaults.standard.set(previous, forKey: "language") }
    for language in ["es", "en"] {
        UserDefaults.standard.set(language, forKey: "language")
        let view = Workspace(model: model).frame(width: 1180, height: 720)
        let host = NSHostingView(rootView: view)
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 1180, height: 720),
            styleMask: [.borderless], backing: .buffered, defer: false)
        window.contentView = host
        host.appearance = NSAppearance(named: .darkAqua)
        host.layoutSubtreeIfNeeded()
        window.display()
        let rep = try #require(host.bitmapImageRepForCachingDisplay(in: host.bounds))
        host.cacheDisplay(in: host.bounds, to: rep)
        let data = try #require(rep.representation(using: .png, properties: [:]))
        try data.write(to: URL(fileURLWithPath: path).appendingPathComponent("FPV-Studio-\(language).png"))
    }
}
