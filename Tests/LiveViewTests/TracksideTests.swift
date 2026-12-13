import Foundation
import Testing

@testable import Goggles3Mac

struct TracksideTests {
  private let race = "9302A675-7116-48C0-84EE-31886E52C4C9"
  private let pilot = "0D46CC43-88EF-44AE-819F-B338F583A312"
  private func sample(_ id: String, second: Bool = false) -> Data {
    let entry = #"{"pilotId":"\#(pilot)","name":"Luna"}"#
    return Data(
      """
      {"id":"\(id)","pilots":[\(entry)\(second ? "," + entry : "")],
      "laps":[{"pilotId":"\(pilot)","raceTimeSeconds":2.5,"valid":true},
             {"pilotId":"\(pilot)","raceTimeSeconds":5,"valid":false},
             {"pilotId":"\(pilot)","raceTimeSeconds":14.125,"valid":true}]}
      """.utf8)
  }
  @Test func readTrackside() throws {
    var reader = Trackside()
    #expect(
      try RotorTiming.endpoint(host: "127.0.0.1", port: 8080, trackside: true).path
        == "/api/v1/races/current")
    #expect(try reader.crossings(sample(race), names: [2: "Luna"])[2] == [2500, 14125])
    #expect(throws: RotorError.self) { try reader.crossings(sample(race), names: [2: "luna"]) }
    #expect(throws: RotorError.self) {
      try reader.crossings(sample(race), names: [0: "Luna", 2: "Luna"])
    }
    #expect(throws: RotorError.self) {
      try reader.crossings(sample(race, second: true), names: [2: "Luna"])
    }
    #expect(throws: RotorError.self) {
      try reader.crossings(sample(UUID().uuidString), names: [2: "Luna"])
    }
  }
}

#if DEBUG
  @Test(.enabled(if: ProcessInfo.processInfo.environment["STUDIO_TIMING_PORT"] != nil))
  @MainActor func timersWithVideo() async throws {
    let port = try #require(ProcessInfo.processInfo.environment["STUDIO_TIMING_PORT"])
    let key = UUID().uuidString
    let prefs = try #require(UserDefaults(suiteName: key))
    defer { prefs.removePersistentDomain(forName: key) }
    signal(SIGPIPE, SIG_IGN)
    let model = MultiModel(preferences: prefs)
    let slot = model.slots[0]
    slot.name = "Luna"
    model.select(.demo(1), slot: 0)
    model.start(slot)
    defer { model.stopAll() }
    for _ in 0..<50 where slot.image == nil { try await Task.sleep(for: .milliseconds(100)) }
    let meter = try #require(slot.connection?.meter)
    try #require(slot.image != nil)
    for useTrackside in [false, true] {
      let timing = ExternalTiming()
      timing.trackside = useTrackside
      timing.port = port
      timing.connect(model, saved: false)
      defer { timing.stop() }
      try await Task.sleep(for: .milliseconds(2300))
      let report = meter.read()
      #expect(timing.running, "\(timing.status)")
      #expect(report.laps.count == 1, "\(timing.status)")
      #expect(abs((report.laps.first ?? 0) - 0.55) < 0.00001)
      #expect(report.externalHeats.contains(report.completedHeats.count))
    }
    #expect(meter.read().completedHeats.count == 1)
  }
#endif
