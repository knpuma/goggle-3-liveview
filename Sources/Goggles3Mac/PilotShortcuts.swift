import SwiftUI

enum PilotShortcut: Equatable {
    case select(Int)
    case lap(Int)
    static func parse(_ key: String, modifiers: NSEvent.ModifierFlags, editing: Bool) -> Self? {
        guard !editing, let number = Int(key), (1...4).contains(number) else { return nil }
        switch modifiers.intersection([.command, .control, .option, .shift, .function]) {
        case []: return .select(number - 1)
        case .option: return .lap(number - 1)
        default: return nil
        }
    }
}

/// A window-scoped event monitor leaves text fields, sheets and the OBS window alone.
struct PilotShortcuts: NSViewRepresentable {
    let action: (PilotShortcut) -> Void
    func makeNSView(context: Context) -> Monitor { Monitor() }
    func updateNSView(_ view: Monitor, context: Context) { view.action = action }
    static func dismantleNSView(_ view: Monitor, coordinator: ()) { view.remove() }

    final class Monitor: NSView {
        var action: ((PilotShortcut) -> Void)?
        private var token: Any?
        override func viewDidMoveToWindow() {
            super.viewDidMoveToWindow()
            remove()
            guard window != nil else { return }
            token = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
                guard let self, let window, window === event.window, window.isKeyWindow,
                    window.attachedSheet == nil, !event.isARepeat,
                    let key = event.charactersIgnoringModifiers,
                    let shortcut = PilotShortcut.parse(
                        key, modifiers: event.modifierFlags,
                        editing: window.firstResponder is NSTextInputClient || window.firstResponder is NSTextField)
                else { return event }
                action?(shortcut)
                return nil
            }
        }
        func remove() {
            if let token { NSEvent.removeMonitor(token) }
            token = nil
        }
    }
}
