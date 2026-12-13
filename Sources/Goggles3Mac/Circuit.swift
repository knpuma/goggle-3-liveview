import SwiftUI

enum Circuit {
    static let lime = Color(red: 0.831, green: 0.988, blue: 0.278)
    static let base = Color(red: 0.063, green: 0.067, blue: 0.078)
    static let stage = Color(red: 0.027, green: 0.031, blue: 0.035)
    static let panel = Color(red: 0.125, green: 0.133, blue: 0.149)
    static let line = Color(red: 0.216, green: 0.224, blue: 0.239)
    static let dim = Color(red: 0.66, green: 0.68, blue: 0.72)
    static let slate = Color(red: 0.032, green: 0.064, blue: 0.086).opacity(0.82)
    static let red = Color(red: 1.0, green: 0.33, blue: 0.35)
    static func title(_ size: CGFloat) -> Font { .custom("HelveticaNeue-BoldItalic", fixedSize: size) }
    static func mono(_ size: CGFloat) -> Font { .system(size: size, weight: .semibold, design: .monospaced) }
}

struct CircuitButton: ButtonStyle {
    @Environment(\.isEnabled) private var enabled
    var primary = false
    var scale: CGFloat = 1
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: max(12, 15 * scale), weight: primary ? .bold : .semibold))
            .lineLimit(1).fixedSize()
            .padding(.horizontal, 16 * scale)
            .frame(height: 44 * scale)
            .background(primary ? Circuit.lime : Circuit.panel, in: RoundedRectangle(cornerRadius: 5))
            .foregroundStyle(primary ? Circuit.base : .white)
            .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(primary ? .clear : Circuit.line))
            .opacity(enabled ? (configuration.isPressed ? 0.65 : 1) : 0.42)
            .contentShape(Rectangle())
    }
}

struct SignalLight: View {
    let color: Color
    var body: some View {
        Circle().fill(color).frame(width: 8, height: 8).shadow(color: color.opacity(0.75), radius: 5)
    }
}

extension View {
    func circuitBadge(_ scale: CGFloat = 1) -> some View {
        self.lineLimit(1).padding(.horizontal, 11 * scale).padding(.vertical, 8 * scale)
            .background(Circuit.slate, in: RoundedRectangle(cornerRadius: 4))
            .overlay(RoundedRectangle(cornerRadius: 4).strokeBorder(.white.opacity(0.12)))
    }
}
