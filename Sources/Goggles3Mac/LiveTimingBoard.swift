import SwiftUI

struct LapDisplay: Equatable {
    let count: String
    let current: String
    let last: String
    let best: String
    let external: Bool

    init(state: SessionMeter.State?, now: Double) {
        count = state.map { String($0.laps.count) } ?? "—"
        current = Self.stamp(state?.lastMark.map { now - $0 }, live: true)
        last = Self.stamp(state?.laps.last)
        best = Self.stamp(state?.laps.min())
        external = state.map { $0.externalHeats.contains($0.completedHeats.count) } ?? false
    }

    private static func stamp(_ value: Double?, live: Bool = false) -> String {
        guard let value, value.isFinite, value >= 0, value < 1e9 else { return "—" }
        let ticks = Int((value * 1000).rounded())
        let prefix = String(format: "%02d:%02d.", ticks / 60000, ticks / 1000 % 60)
        return prefix + (live ? String(ticks / 100 % 10) : String(format: "%03d", ticks % 1000))
    }
}

/// A dedicated scoreboard. Incoming video and OBS never depend on this window.
struct LiveTimingBoard: View {
    @ObservedObject var model: MultiModel
    @AppStorage("language") private var language = defaultLanguage

    var body: some View {
        GeometryReader { geo in
            let scale = min(geo.size.width / 900, geo.size.height / 444)
            VStack(alignment: .leading, spacing: 9) {
                HStack {
                    Text(tr("TIEMPOS EN DIRECTO", "LIVE TIMING")).font(Circuit.title(26))
                    Spacer()
                    Text("FPV STUDIO").font(Circuit.mono(14)).foregroundStyle(Circuit.lime)
                }.padding(.bottom, 12)
                HStack(spacing: 0) {
                    Text(tr("PILOTO", "PILOT")).frame(maxWidth: .infinity, alignment: .leading)
                    Text(tr("VUELTAS", "LAPS")).frame(width: 92, alignment: .trailing)
                    Text(tr("EN CURSO", "CURRENT")).frame(width: 165, alignment: .trailing)
                    Text(tr("ÚLTIMA", "LAST")).frame(width: 165, alignment: .trailing)
                    Text(tr("MEJOR", "BEST")).frame(width: 165, alignment: .trailing)
                }.padding(.horizontal, 14).font(Circuit.mono(13)).foregroundStyle(Circuit.dim)
                TimelineView(.periodic(from: .now, by: 0.1)) { _ in
                    let now = ProcessInfo.processInfo.systemUptime
                    VStack(spacing: 6) {
                        ForEach(model.slots) { slot in
                            let lap = LapDisplay(state: slot.connection?.meter.read(at: now), now: now)
                            HStack(spacing: 0) {
                                Text(String(format: "%02d   ", slot.id + 1)).font(Circuit.mono(16))
                                Text(slot.name).font(.system(size: 20, weight: .semibold)).lineLimit(1)
                                if lap.external {
                                    Image(systemName: "antenna.radiowaves.left.and.right")
                                        .font(.system(size: 13)).padding(.leading, 7)
                                }
                                Spacer(minLength: 0)
                                Text(lap.count).frame(width: 92, alignment: .trailing).foregroundStyle(.white)
                                Text(lap.current).frame(width: 165, alignment: .trailing).foregroundStyle(.white)
                                Text(lap.last).frame(width: 165, alignment: .trailing).foregroundStyle(.white)
                                Text(lap.best).frame(width: 165, alignment: .trailing).foregroundStyle(Circuit.lime)
                            }
                            .font(Circuit.mono(21)).foregroundStyle(slot.pilot.color.tint)
                            .padding(.horizontal, 14).frame(height: 65)
                            .background(Circuit.panel, in: RoundedRectangle(cornerRadius: 6))
                        }
                    }
                }
                Label(tr("Manga actual   /   El primer paso por meta inicia el cronómetro de cada piloto.",
                         "Current heat   /   Each pilot’s first crossing starts the clock."), systemImage: "flag.checkered")
                    .font(.system(size: 14)).foregroundStyle(Circuit.dim).padding(.top, 8)
            }
            .padding(22).frame(width: 900, height: 444)
            .scaleEffect(scale).frame(width: geo.size.width, height: geo.size.height)
        }.frame(minWidth: 620, minHeight: 310)
            .foregroundStyle(.white).background(Circuit.base).id(language)
    }
}
