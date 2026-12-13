import Foundation

/// A read-only adapter for FPVTrackside REST v1. Keep the race and pilot
/// identity fixed even if the organiser reorders the starting grid.
struct Trackside {
  private struct Race: Decodable {
    struct Pilot: Decodable {
      let pilotId: UUID
      let name: String
    }
    struct Lap: Decodable {
      let pilotId: UUID
      let valid: Bool
      let raceTimeSeconds: Double
    }
    let id: UUID
    let start: String?
    let isCurrent: Bool?
    let pilots: [Pilot]
    let laps: [Lap]
  }
  private var started: String?
  private var raceID: UUID?
  private var pilots = [UUID: String]()

  mutating func crossings(_ data: Data, names: [Int: String]) throws -> [Int: [Double]] {
    let race = try JSONDecoder().decode(Race.self, from: data)
    let empty = UUID(uuid: (0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0))
    guard race.isCurrent != false, started == nil || started == race.start,
      race.id != empty, raceID == nil || raceID == race.id,
      !names.isEmpty, Set(names.values).count == names.count
    else { throw RotorError.invalid }
    var roster = [UUID: String]()
    for pilot in race.pilots {
      guard pilot.pilotId != empty, roster[pilot.pilotId] == nil, !roster.values.contains(pilot.name), !pilot.name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { throw RotorError.invalid }
      roster[pilot.pilotId] = pilot.name
    }
    guard raceID == nil || roster == pilots else { throw RotorError.invalid }
    var result = [Int: [Double]]()
    for (index, name) in names {
      let ids = roster.filter { $0.value == name }
      guard !name.isEmpty, ids.count == 1, let id = ids.keys.first else { throw RotorError.invalid }
      var times = [Double]()
      for lap in race.laps where lap.valid && lap.pilotId == id {
        let ms = lap.raceTimeSeconds * 1000
        guard ms >= (times.last ?? 0), ms <= 86_400_000 else { throw RotorError.invalid }
        if times.last != ms { times.append(ms) }
      }
      result[index] = times
    }
    started = race.start
    raceID = race.id
    pilots = roster
    return result
  }
}
