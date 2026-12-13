import Foundation
import Testing

@testable import Goggles3Mac

struct RotorTimingTests {
  @Test func validCrossingsOnly() throws {
    let json = Data(
      #"{"race":{"raw_laps":{"0":[{"lap_time_stamp":1000.5},{"lap_time_stamp":1100,"deleted":true},{"lap_time_stamp":1200,"invalid":1},{"lap_time_stamp":1300,"late_lap":true},{"lap_time_stamp":1400},{"lap_time_stamp":1400}],"2":[]}}}"#
        .utf8)
    let seats = try RotorTiming.parse(json, saved: false)
    #expect(seats[0] == [1000.5, 1400])
    #expect(seats[2] == [])
    #expect(seats[1] == nil)
    #expect(throws: RotorError.self) { try RotorTiming.parse(json, saved: true) }
  }

  @Test func readSavedManga() throws {
    let json = Data(
      #"{"race":{"nodes":[{"node_index":2,"laps":[{"lap_time_stamp":900},{"lap_time_stamp":1050,"deleted":1},{"lap_time_stamp":11000}]}]}}"#
        .utf8)
    let seats = try RotorTiming.parse(json, saved: true)
    #expect(seats[2] == [900, 11000])
    #expect(throws: RotorError.self) { try RotorTiming.parse(json, saved: false) }
  }

  @Test func firstPollIgnoredAndDelayedPollPreservesIntervals() throws {
    var cursor = RotorCursor()
    let early = [1000.0, 3400]
    #expect(try cursor.next(early, now: 50).isEmpty)
    let current = early + [6000]
    #expect(try cursor.next(current, now: 51) == [51])
    #expect(try cursor.next(current, now: 52).isEmpty)
    let delayed = current + [7300, 8800]
    #expect(try cursor.next(delayed, now: 55) == [52.3, 53.8])
    #expect(throws: RotorError.self) { try cursor.next([], now: 56) }
  }

  @Test func noFutureMarksOrCorrectedHistories() throws {
    var cursor = RotorCursor()
    _ = try cursor.next([], now: 98)
    #expect(try cursor.next([1000], now: 99) == [99])
    #expect(try cursor.next([1000, 3000], now: 100).isEmpty)
    #expect(try cursor.next([1000, 3000], now: 102) == [101])
    #expect(throws: RotorError.self) { try cursor.next([1100, 3000], now: 104) }
  }

  @Test func onlyPrivateAddressesAndKnownRoutes() throws {
    #expect(
      try RotorTiming.endpoint(host: "192.168.1.2", port: 5000).absoluteString
        == "http://192.168.1.2:5000/api/race/current")
    #expect(
      try RotorTiming.endpoint(host: "127.0.0.1", port: 5000, heat: 2, round: 7).path
        == "/api/race/2/7")
    for host in ["8.8.8.8", "169.254.169.254", "a.com", "127.1", "172.32.0.1", "10.0.0.1/path"] {
      #expect(throws: RotorError.self) { try RotorTiming.endpoint(host: host, port: 5000) }
    }
    #expect(throws: RotorError.self) { try RotorTiming.endpoint(host: "10.0.0.2", port: 65536) }
    #expect(throws: RotorError.self) {
      try RotorTiming.endpoint(host: "10.0.0.2", port: 5000, heat: 1)
    }
  }
}
