import Foundation
import SwiftUI

enum PilotColor: String, Codable, CaseIterable {
    case mint, blue, amber, purple, pink, white
    var tint: Color {
        switch self {
        case .mint: Color(red: 0.37, green: 0.94, blue: 0.81)
        case .blue: Color(red: 0.45, green: 0.71, blue: 1.0)
        case .amber: Color(red: 1.0, green: 0.73, blue: 0.39)
        case .purple: Color(red: 0.93, green: 0.61, blue: 0.92)
        case .pink: .pink
        case .white: .white
        }
    }
    var title: String {
        switch self {
        case .mint: tr("Menta", "Mint")
        case .blue: tr("Azul", "Blue")
        case .amber: tr("Ámbar", "Amber")
        case .purple: tr("Morado", "Purple")
        case .pink: tr("Rosa", "Pink")
        case .white: tr("Blanco", "White")
        }
    }
}

struct Pilot: Codable, Equatable {
    var name: String
    var color: PilotColor
}

/// Array order corresponds to the four mosaic positions. USB registry IDs are transient.
struct PilotProfile: Identifiable, Codable, Equatable {
    var id = UUID()
    var title: String
    var pilots: [Pilot]
    var valid: Bool {
        !title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && pilots.count == 4
    }
}

enum OutputSelection: Hashable {
    case follow, mosaic
    case pilot(Int)

    func source(layout: Layout, channel: Int) -> Int? {
        switch self {
        case .follow: layout == .single ? channel : nil
        case .mosaic: nil
        case .pilot(let index): index
        }
    }
}

struct DiskEstimate {
    let available: Int64
    let rates: [Int]
    let fallback: Int

    var mbps: Int { rates.isEmpty ? fallback : rates.reduce(0, +) }
    var seconds: Int { Int(Double(max(0, available)) / (Double(max(1, mbps)) * 125_000)) }
    var duration: String {
        if seconds < 60 { return "< 1 min" }
        if seconds < 3600 { return "\(seconds / 60) min" }
        return "\(seconds / 3600) h \(seconds / 60 % 60) min"
    }
    var summary: String {
        let streams =
            rates.isEmpty
            ? tr("1 archivo nuevo", "1 new file") : tr("\(rates.count) en curso", "\(rates.count) active")
        let bytes = ByteCountFormatter.string(fromByteCount: available, countStyle: .file)
        return tr("Disco libre", "Free disk") + " · \(bytes) · ≈ \(duration)\n\(streams) · \(mbps) Mb/s"
    }
    static func freeBytes() -> Int64? {
        guard let folder = try? Media.directory() else { return nil }
        return try? folder.resourceValues(forKeys: [.volumeAvailableCapacityKey])
            .volumeAvailableCapacity.map(Int64.init)
    }
}

/// One connection. Decoder, recorder and UI callbacks run on separate queues.
/// Omitted preview frames have already been submitted to the recorder.
final class SessionMeter: @unchecked Sendable {
    static let threshold = 3.0
    private let lock = NSLock()
    private var state = State()
    private var stalled = false
    private var first: Double?
    private var end: Double?

    struct State {
        var last: Double?
        var decoded = 0
        var previewDropped = 0
        var recordingDropped = 0
        var interruptions = 0
        var duration = 0.0
        var laps = [Double]()
        var completedHeats = [[Double]]()
        var externalHeats = Set<Int>()
        var lastMark: Double?
        var averageFPS: Double? {
            guard duration > 0, decoded > 1 else { return nil }
            return Double(decoded - 1) / duration
        }
    }

    private func check(_ now: Double, unexpected: Bool = false) {
        guard !stalled, let last = state.last, unexpected || now - last >= Self.threshold else {
            return
        }
        stalled = true
        state.interruptions += 1
    }

    func frame(omitted: Bool, at now: Double = ProcessInfo.processInfo.systemUptime) {
        lock.withLock {
            guard end == nil else { return }
            check(now)
            stalled = false
            if first == nil { first = now }
            state.last = now
            state.decoded += 1
            if omitted { state.previewDropped += 1 }
        }
    }

    func recordingDrop() { lock.withLock { state.recordingDropped += 1 } }

    @discardableResult
    func lap(at now: Double = ProcessInfo.processInfo.systemUptime, external: Bool = false) -> Bool {
        lock.withLock {
            guard now.isFinite, end == nil, let first, now >= first else { return false }
            if let previous = state.lastMark {
                guard now > previous else { return false }
                // A manual mark cannot finish a lap started by another clock.
                if state.externalHeats.contains(state.completedHeats.count) != external {
                    finishHeat()
                }
            }
            if let previous = state.lastMark {
                state.laps.append(now - previous)
            }
            if external { state.externalHeats.insert(state.completedHeats.count) }
            state.lastMark = now
            return true
        }
    }

    func resetLaps() {
        lock.withLock { finishHeat() }
    }

    private func finishHeat() {
        if !state.laps.isEmpty {
            state.completedHeats.append(state.laps)
        } else {
            state.externalHeats.remove(state.completedHeats.count)
        }
        state.laps = []
        state.lastMark = nil
    }

    func finish(at now: Double = ProcessInfo.processInfo.systemUptime, unexpected: Bool = false) {
        lock.withLock {
            guard end == nil else { return }
            check(now, unexpected: unexpected)
            end = now
        }
    }

    func read(at now: Double = ProcessInfo.processInfo.systemUptime) -> State {
        lock.withLock {
            let time = end ?? now
            check(time)
            state.duration = max(0, time - (first ?? time))
            return state
        }
    }
}

struct PilotSession: Identifiable {
    let id = UUID()
    let channel: Int
    var pilot: Pilot
    let started = Date()
    let demo: Bool
    let meter = SessionMeter()
}
