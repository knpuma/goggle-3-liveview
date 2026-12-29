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
    let first = WalksnailEndpoint(interface: "lo0", address: "127.0.0.1", port: try #require(UInt16(ports[0])))
    try #require(model.assignRouter(first, from: 0, count: 4))
    #expect(!model.slots.contains { $0.running })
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

@Test @MainActor func routerAssignmentsAreAtomic() throws {
    let model = MultiModel()
    func address(_ port: UInt16) -> WalksnailEndpoint {
        WalksnailEndpoint(interface: "en0", address: "192.168.10.1", port: port)
    }
    let first = address(8551)
    model.layout = .single
    #expect(!model.assignRouter(first, from: 0, count: 2))
    model.layout = .multi
    for (start, count) in [(-1, 2), (0, 0), (0, 1), (0, 5), (1, 4), (3, 2), (4, 2)] {
        #expect(!model.assignRouter(first, from: start, count: count))
    }
    for value in [address(0), address(65533), WalksnailEndpoint(interface: "en0", address: "8.8.8.8")] {
        #expect(!model.assignRouter(value, from: 0, count: 4))
    }
    _ = try model.routerPlan(first, from: 0, count: 4).get()
    model.select(.capture("test"), slot: 3)
    #expect(!model.assignRouter(first, from: 0, count: 4))
    #expect(model.slots.map(\.source) == [nil, nil, nil, .capture("test")])
    model.select(nil, slot: 3)
    for busy in [\ViewerModel.running, \ViewerModel.recording, \ViewerModel.finalizingRecording] {
        model.slots[2][keyPath: busy] = true
        #expect(!model.assignRouter(first, from: 0, count: 4))
        model.slots[2][keyPath: busy] = false
    }
    model.select(.walksnail(address(8553)), slot: 0)
    #expect(!model.assignRouter(first, from: 1, count: 3))
    #expect(model.slots.dropFirst().allSatisfy { $0.source == nil })
    #expect(model.available(.walksnail(first), slot: 0))
    model.select(.usb(10), slot: 0)
    #expect(!model.assignRouter(first, from: 0, count: 2))
    #expect(model.assignRouter(address(65533), from: 1, count: 3))
    #expect(model.slots.map(\.source) == [.usb(10), .walksnail(address(65533)), .walksnail(address(65534)), .walksnail(address(65535))])
    #expect(!model.slots.contains { $0.running })
    #expect(!model.available(.walksnail(address(65535)), slot: 0))
}
