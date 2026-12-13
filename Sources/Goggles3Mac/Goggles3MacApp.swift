import AppKit
import SwiftUI

@MainActor
final class MultiAppDelegate: NSObject, NSApplicationDelegate {
    let model = MultiModel()
    private var shutdownTimer: Timer?
    func applicationDidFinishLaunching(_ notification: Notification) {
        signal(SIGPIPE, SIG_IGN)
        NSApp.setActivationPolicy(.regular)
        NSApp.activate(ignoringOtherApps: true)
    }
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        let mustFinish = model.finalizing
        model.stopAll()
        guard mustFinish else { return .terminateNow }
        let timer = Timer(timeInterval: 0.2, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                if !self.model.finalizing {
                    self.shutdownTimer?.invalidate()
                    self.shutdownTimer = nil
                    NSApp.reply(toApplicationShouldTerminate: true)
                }
            }
        }
        shutdownTimer = timer
        // AppKit waits for terminateLater in a modal run-loop mode. A default-mode
        // timer can otherwise leave the app open after the MP4 files are closed.
        RunLoop.main.add(timer, forMode: .common)
        RunLoop.main.add(timer, forMode: .modalPanel)
        return .terminateLater
    }
}

@main
struct Goggles3MacApp: App {
    @NSApplicationDelegateAdaptor(MultiAppDelegate.self) private var delegate
    var body: some Scene {
        Window("FPV Studio", id: "main") {
            Workspace(model: delegate.model)
        }
        .defaultSize(width: 1180, height: 760)
        .windowStyle(.hiddenTitleBar)
        Window("FPV Studio · Tiempos / Live timing", id: "times") {
            LiveTimingBoard(model: delegate.model)
        }
        .defaultSize(width: 900, height: 444)
        Window("FPV Studio · Output", id: "output") {
            CleanOutput(model: delegate.model)
        }
        .defaultSize(width: 960, height: 540)
        .windowStyle(.hiddenTitleBar)
    }
}
