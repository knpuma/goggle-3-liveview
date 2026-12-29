import Foundation
import MultiCore
import Testing

@testable import Goggles3Mac

@Test @MainActor func wifiRequiresPrivateAndIndependentRoutes() throws {
    let model = MultiModel()
    let route = WalksnailEndpoint(interface: "en0")
    #expect(route.url == "rtsp://192.168.42.1/live.ch01")
    model.enterFromHome(.single)
    model.select(.walksnail(route), slot: 0)
    #expect(model.slots[0].source == nil)
    model.layout = .multi
    model.select(.walksnail(route), slot: 0)
    #expect(!model.available(.walksnail(route), slot: 1))
    #expect(model.available(.walksnail(.init(interface: "en1")), slot: 1))
    #expect(model.available(.walksnail(.init(interface: "en0", port: 8554)), slot: 1))
    #expect(model.enterFromHome(.single) && model.channel != 0)
    var slots = SlotAssignments()
    for address in ["", "8.8.8.8", "192.168.42.1:554", "192.168.042.1", "127.0.0.1",
                    "172.32.0.1", "192.168.256.2", "10.0.0.1\r\n", "localhost"] {
        #expect(throws: SlotAssignments.AssignmentError.invalidEndpoint) {
            try slots.assign(.walksnail(.init(interface: "en0", address: address)), to: 0)
        }
    }
    #expect(!WalksnailEndpoint(interface: "").isValid)
    #expect(!WalksnailEndpoint(interface: "en0", port: 0).isValid)
    for i in 0..<4 { try slots.assign(.walksnail(.init(interface: "en\(i)")), to: i) }
}

@Test(.enabled(if: ProcessInfo.processInfo.environment["STUDIO_WIFI_PORTS"] != nil))
@MainActor func fourWiFiSessions() async throws {
    let ports = try #require(ProcessInfo.processInfo.environment["STUDIO_WIFI_PORTS"]).split(separator: ",")
    try #require(ports.count == 4)
    let suite = UUID().uuidString
    let prefs = try #require(UserDefaults(suiteName: suite))
    defer { prefs.removePersistentDomain(forName: suite) }
    prefs.set(true, forKey: "instantReplay")
    let model = MultiModel(preferences: prefs)
    model.layout = .multi
    defer { model.stopAll() }
    for i in 0..<4 {
        let port = try #require(UInt16(ports[i]))
        model.select(.walksnail(.init(interface: "lo0", address: "127.0.0.1", port: port)), slot: i)
    }
    model.startAll()
    for _ in 0..<150 {
        if model.slots.allSatisfy({ $0.image != nil && $0.bitrate > 0 }) { break }
        try await Task.sleep(for: .milliseconds(50))
    }
    try #require(model.slots.allSatisfy { $0.image != nil && $0.bitrate > 0 && !$0.replayEnabled },
                 "\(model.slots.map { $0.status + $0.log })")
    model.slots[1].toggleRecording()
    try #require(model.slots[1].recording)
    model.slots[0].stop()
    try await Task.sleep(for: .seconds(2))
    #expect(!model.slots[0].running && model.slots.dropFirst().allSatisfy { $0.image != nil && $0.running })
    model.stopAll()
    for _ in 0..<100 {
        if !model.finalizing { break }
        try await Task.sleep(for: .milliseconds(50))
    }
    #expect(!model.finalizing)
    try await Task.sleep(for: .milliseconds(250))
}
