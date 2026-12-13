import Foundation
import SwiftUI

enum RotorError: Error { case invalid }

/// Only fixed, read-only JSON endpoints on an explicitly selected LAN address.
enum RotorTiming {
  static func endpoint(
    host: String, port: Int, heat: Int? = nil, round: Int? = nil, trackside: Bool = false
  ) throws -> URL {
    let bytes = host.split(separator: ".").compactMap { UInt8($0) }
    guard bytes.count == 4, bytes.map(String.init).joined(separator: ".") == host,
      bytes == [127, 0, 0, 1] || bytes[0] == 10 || bytes[0...1] == [192, 168]
        || (bytes[0] == 172 && (16...31).contains(bytes[1])),
      (1...65535).contains(port)
    else { throw RotorError.invalid }
    if trackside {
      guard heat == nil, round == nil,
        let url = URL(string: "http://\(host):\(port)/api/v1/races/current")
      else { throw RotorError.invalid }
      return url
    }
    var route = "current"
    if heat != nil || round != nil {
      guard let heat, let round, (1...99999).contains(heat), (1...99999).contains(round) else {
        throw RotorError.invalid
      }
      route = "\(heat)/\(round)"
    }
    guard let url = URL(string: "http://\(host):\(port)/api/race/\(route)") else {
      throw RotorError.invalid
    }
    return url
  }

  private struct Crossing: Decodable {
    let stamp: Double?
    enum CodingKeys: String, CodingKey { case lap_time_stamp, deleted, late_lap, invalid }
    init(from decoder: Decoder) throws {
      let item = try decoder.container(keyedBy: CodingKeys.self)
      for key in [CodingKeys.deleted, .invalid, .late_lap] where item.contains(key) {
        let excluded: Bool
        if let flag = try? item.decode(Bool.self, forKey: key) {
          excluded = flag
        } else {
          excluded = try item.decode(Int.self, forKey: key) != 0
        }
        if excluded {
          stamp = nil
          return
        }
      }
      stamp = try item.decode(Double.self, forKey: .lap_time_stamp)
    }
  }

  private struct Feed: Decodable {
    struct Node: Decodable {
      let node_index: Int
      let laps: [Crossing]
    }
    struct Race: Decodable {
      let raw_laps: [String: [Crossing]]?
      let nodes: [Node]?
    }
    let race: Race
  }

  static func parse(_ data: Data, saved: Bool) throws -> [Int: [Double]] {
    let race = try JSONDecoder().decode(Feed.self, from: data).race
    var result = [Int: [Double]]()
    func add(_ seat: Int, _ laps: [Crossing]) throws {
      guard (0...255).contains(seat), result[seat] == nil else { throw RotorError.invalid }
      var valid = [Double]()
      for stamp in laps.compactMap(\.stamp) {
        guard stamp >= (valid.last ?? 0), stamp <= 86_400_000 else { throw RotorError.invalid }
        if valid.last != stamp { valid.append(stamp) }
      }
      result[seat] = valid
    }
    if saved, let nodes = race.nodes {
      for node in nodes { try add(node.node_index, node.laps) }
    } else if !saved, let rows = race.raw_laps {
      for (key, laps) in rows {
        guard let seat = Int(key) else { throw RotorError.invalid }
        try add(seat, laps)
      }
    } else {
      throw RotorError.invalid
    }
    return result
  }

  private final class LocalOnly: NSObject, URLSessionTaskDelegate {
    func urlSession(
      _ session: URLSession, task: URLSessionTask,
      willPerformHTTPRedirection response: HTTPURLResponse,
      newRequest request: URLRequest, completionHandler: @escaping @Sendable (URLRequest?) -> Void
    ) {
      completionHandler(nil)
    }
    func urlSession(
      _ session: URLSession, task: URLSessionTask, didReceive challenge: URLAuthenticationChallenge,
      completionHandler:
        @escaping @Sendable (URLSession.AuthChallengeDisposition, URLCredential?) -> Void
    ) {
      completionHandler(.cancelAuthenticationChallenge, nil)
    }
  }

  private static let session: URLSession = {
    let config = URLSessionConfiguration.ephemeral
    config.urlCache = nil
    config.httpCookieStorage = nil
    config.urlCredentialStorage = nil
    config.connectionProxyDictionary = [:]
    config.timeoutIntervalForResource = 5
    return URLSession(configuration: config, delegate: LocalOnly(), delegateQueue: nil)
  }()

  static func read(_ url: URL) async throws -> Data {
    let (bytes, response) = try await session.bytes(from: url)
    guard let http = response as? HTTPURLResponse, (200...299).contains(http.statusCode),
      http.expectedContentLength <= 1_048_576
    else { throw RotorError.invalid }
    var data = Data()
    for try await byte in bytes {
      guard data.count < 1_048_576 else { throw RotorError.invalid }
      data.append(byte)
    }
    return data
  }
}

/// Keep server-relative intervals intact even if two crossings arrive in one poll.
struct RotorCursor {
  private var previous: [Double]?
  private var anchor: Double?
  private var consumed = 0

  mutating func next(_ stamps: [Double], now: Double) throws -> [Double] {
    if let previous {
      guard stamps.starts(with: previous) else { throw RotorError.invalid }
    } else {
      consumed = stamps.count
    }  // never count old crossings as live
    previous = stamps
    guard consumed < stamps.count, let latest = stamps.last else { return [] }
    if anchor == nil { anchor = now - latest / 1000 }
    guard let anchor else { throw RotorError.invalid }
    var result = [Double]()
    while consumed < stamps.count {
      let time = anchor + stamps[consumed] / 1000
      guard time <= now else { break }
      result.append(time)
      consumed += 1
    }
    return result
  }
}

@MainActor final class ExternalTiming: ObservableObject {
  @Published private(set) var running = false
  @Published var host = "127.0.0.1"
  @Published var port = "5000"
  @Published var trackside = false {
    didSet {
      port = trackside ? "8080" : "5000"
      status = ""
    }
  }
  var provider: String { trackside ? "FPVTrackside" : "RotorHazard" }
  @Published var seats = [1, 0, 0, 0]
  @Published var heat = "1"
  @Published var round = "1"
  @Published private(set) var status = ""
  private var task: Task<Void, Never>?

  func stop() {
    task?.cancel()
    task = nil
    running = false
    status = tr("Detenido", "Stopped")
  }

  func connect(_ model: MultiModel, saved: Bool) {
    guard !running else { return }
    let slots = seats.indices.filter { seats[$0] > 0 }
    let names = Dictionary(uniqueKeysWithValues: slots.map { ($0, model.slots[$0].name) })
    let mapping = trackside ? seats.indices.map { $0 } : seats.map { $0 - 1 }
    guard !slots.isEmpty, Set(slots.map { mapping[$0] }).count == slots.count else {
      status = tr("Asigna puestos distintos.", "Assign different seats.")
      return
    }
    guard
      saved
        || slots.allSatisfy({ model.slots[$0].image != nil && model.slots[$0].connection != nil })
    else {
      status = tr(
        "Conecta vídeo en cada canal asignado.", "Connect video on each assigned channel.")
      return
    }
    guard let port = Int(port),
      let url = try? RotorTiming.endpoint(
        host: host, port: port,
        heat: saved ? Int(heat) ?? 0 : nil, round: saved ? Int(round) ?? 0 : nil,
        trackside: trackside)
    else {
      status = tr(
        "Revisa la IP local, el puerto y los identificadores.", "Check local IP, port and race IDs."
      )
      return
    }
    let ids = model.slots.map { $0.connection?.id }
    status = tr("Conectando…", "Connecting…")
    running = true
    task = Task { [weak model] in
      var cursors = Array(repeating: RotorCursor(), count: 4)
      var expected = [Double?](repeating: nil, count: 4)
      var track = Trackside()
      var first = true
      var count = 0
      defer {
        if !Task.isCancelled {
          running = false
          task = nil
        }
      }
      do {
        while !Task.isCancelled {
          let payload = try await RotorTiming.read(url)
          let response =
            try trackside
            ? track.crossings(payload, names: names) : RotorTiming.parse(payload, saved: saved)
          try Task.checkCancellation()
          guard let model else { return }
          if saved {
            status = slots.map { i in
              let times = response[mapping[i]] ?? []
              let laps = zip(times, times.dropFirst()).map {
                String(format: "%.3f s", ($1 - $0) / 1000)
              }
              return model.slots[i].name + "  ·  "
                + (laps.isEmpty ? "—" : laps.joined(separator: "  /  "))
            }.joined(separator: "\n")
            return
          }
          guard
            slots.allSatisfy({
              ids[$0] == model.slots[$0].connection?.id && response[mapping[$0]] != nil
                && (!trackside || names[$0] == model.slots[$0].name)
            })
          else { throw RotorError.invalid }
          // Check every mapped channel before applying this batch of crossings.
          let now = ProcessInfo.processInfo.systemUptime
          var events = [Int: [Double]]()
          for i in slots {
            if !first && model.slots[i].connection?.meter.read().lastMark != expected[i] {
              throw RotorError.invalid
            }
            events[i] = try cursors[i].next(response[mapping[i]] ?? [], now: now)
          }
          for i in slots {
            let slot = model.slots[i]
            if first { slot.resetLaps() }
            for time in events[i] ?? [] {
              guard model.markLap(channel: i, at: time, external: true) else {
                throw RotorError.invalid
              }
              count += 1
            }
            expected[i] = slot.connection?.meter.read().lastMark
          }
          first = false
          status = tr("Conectado · \(count) pasos nuevos", "Connected · \(count) new crossings")
          try await Task.sleep(for: .seconds(1))
        }
      } catch {
        guard !Task.isCancelled else { return }
        status =
          first
          ? (trackside
            ? tr(
              "Comprueba la API v1, la manga seleccionada y los nombres exactos de los pilotos.",
              "Check API v1, the selected race and exact pilot names.")
            : tr(
              "JSON no disponible. Revisa dirección y puestos o consulta una manga guardada.",
              "JSON unavailable. Check address and seats, or load a saved race."))
          : tr(
            "Cronómetro detenido. Revisa conexión, marcas manuales o cambios de manga.",
            "Timer stopped. Check connection, manual marks or race changes.")
        if !first { model?.message = provider + " · " + status }
      }
    }
  }
}

struct ExternalTimingView: View {
  @ObservedObject var timing: ExternalTiming
  @ObservedObject var model: MultiModel
  @Environment(\.dismiss) private var dismiss
  var body: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 10) {
        Picker(tr("Cronometraje", "Timing"), selection: $timing.trackside) {
          Text("RotorHazard").tag(false)
          Text("FPVTrackside").tag(true)
        }.pickerStyle(.segmented).disabled(timing.running)
        if timing.trackside {
          Text(
            tr(
              "API v1 · El nombre de cada piloto debe coincidir exactamente con el de la carrera seleccionada.",
              "API v1 · Match pilot names exactly to the selected race.")
          ).fixedSize(horizontal: false, vertical: true)
        }
        Text(
          tr(
            "API JSON de solo lectura · IPv4 local. No se envían nombres ni vídeo.",
            "Read-only JSON API · local IPv4. No pilot names or video are sent.")
        ).foregroundStyle(.secondary)
        VStack(alignment: .leading, spacing: 10) {
          HStack {
            Text("IP")
            TextField("192.168.1.10", text: $timing.host)
            Text(tr("Puerto", "Port"))
            TextField("5000", text: $timing.port).frame(width: 72)
          }
          ForEach(0..<4, id: \.self) { i in
            HStack {
              Text("\(i+1)   \(model.slots[i].name)").lineLimit(1)
              Spacer()
              if timing.trackside {
                Toggle(
                  tr("Activar", "Enable"),
                  isOn: Binding(
                    get: { timing.seats[i] > 0 }, set: { timing.seats[i] = $0 ? i + 1 : 0 })
                ).toggleStyle(.switch)
              } else {
                Picker("", selection: $timing.seats[i]) {
                  Text(tr("Apagado", "Off")).tag(0)
                  ForEach(1...16, id: \.self) { n in
                    Text(tr("Puesto \(n)", "Seat \(n)")).tag(n)
                  }
                }.labelsHidden().frame(width: 150)
              }
            }
          }
        }.disabled(timing.running)
        Text(
          tr(
            "Conecta con vídeo antes de la manga. Reinicia los cronómetros asignados. El primer paso nuevo inicia el tiempo. Evita las marcas manuales.",
            "Connect with video before the heat. Starts a new timer per mapped channel. First new crossing starts the clock. Do not mix with manual marks."
          )
        )
        .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        Button(timing.running ? tr("Detener", "Stop") : tr("Conectar en directo", "Connect live")) {
          if timing.running { timing.stop() } else { timing.connect(model, saved: false) }
        }.buttonStyle(.borderedProminent)
        if !timing.trackside {
          Divider()
          Text(
            tr(
              "Manga guardada · consulta intervalos sin cambiar la sesión. Usa esta opción si falla el JSON en directo.",
              "Saved race · view crossing intervals without changing the session. Use this if live JSON is unavailable."
            )
          )
          .fixedSize(horizontal: false, vertical: true)
          HStack {
            Text(tr("ID manga", "Heat ID"))
            TextField("1", text: $timing.heat)
            Text(tr("Ronda", "Round"))
            TextField("1", text: $timing.round)
            Button(tr("Consultar", "Load")) { timing.connect(model, saved: true) }
          }.disabled(timing.running)
        }
        ScrollView {
          Text(timing.status).foregroundStyle(.mint).textSelection(.enabled).frame(
            maxWidth: .infinity, alignment: .leading)
        }.frame(height: 74)
        HStack {
          Spacer()
          Button(tr("Cerrar", "Close")) { dismiss() }.keyboardShortcut(.cancelAction)
        }
      }.padding(22).frame(width: 488)
    }.frame(width: 500, height: min(665, (NSScreen.main?.visibleFrame.height ?? 790) - 110))
  }
}
