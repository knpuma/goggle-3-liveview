import Foundation

/// One RTSP 1.0 session per pilot. The owner serializes all calls on the
/// connection queue. Only the selected video track travels over that socket.
final class WalksnailRTSP {
    enum Event: Equatable, Sendable {
        case send(Data)
        case video(Data)
    }

    private enum Failure: LocalizedError {
        case invalid, codec, transport, rejected(Int)
        var errorDescription: String? {
            switch self {
            case .invalid:
                tr("Respuesta de vídeo Wi-Fi no válida.", "Invalid Wi-Fi video response.")
            case .codec:
                tr("La señal Wi-Fi debe ser H.264.", "Wi-Fi video must use H.264.")
            case .transport:
                tr("Las gafas no aceptaron RTSP sobre TCP.", "Goggles did not accept RTSP over TCP.")
            case .rejected(let code):
                tr("RTSP \(code). Comprueba Compartir y cierra otros visores.",
                   "RTSP \(code). Check sharing and close other viewers.")
            }
        }
    }

    private enum Phase { case idle, describe, setup, play, streaming, closed }
    private var phase = Phase.idle
    private let url: String
    private let uptime: () -> TimeInterval
    private var aggregate: String
    private var session: String?
    private var cseq = 0
    private var pending = Data()
    private var videoChannel: UInt8 = 0
    private var videoType: UInt8 = 96
    private var parameters = Data()
    private var h264 = CameraRTP()
    private var lastRequest = 0.0
    private var interval = 15.0
    private static let delimiter = Data("\r\n\r\n".utf8)
    private static let headerLimit = 16 * 1024
    private static let bodyLimit = 128 * 1024

    init(url: String, uptime: @escaping () -> TimeInterval = { ProcessInfo.processInfo.systemUptime }) {
        self.url = url
        self.aggregate = url
        self.uptime = uptime
    }

    func begin() -> Data {
        guard phase == .idle else { return Data() }
        phase = .describe
        return request("DESCRIBE", url, extra: "Accept: application/sdp\r\n")
    }

    func keepAlive() -> Data? {
        guard phase == .streaming, uptime() - lastRequest >= interval else { return nil }
        return request("OPTIONS", aggregate)
    }

    func teardown() -> Data? {
        guard phase != .closed else { return nil }
        phase = .closed
        return session == nil ? nil : request("TEARDOWN", aggregate)
    }

    private func request(_ method: String, _ target: String, extra: String = "") -> Data {
        cseq += 1
        lastRequest = uptime()
        let identifier = session.map { "Session: \($0)\r\n" } ?? ""
        return Data(("\(method) \(target) RTSP/1.0\r\nCSeq: \(cseq)\r\nUser-Agent: FPVStudio\r\n"
                     + identifier + extra + "\r\n").utf8)
    }

    /// Interleaved RTP, RTCP and RTSP responses can all share one TCP read.
    func receive(_ data: Data) throws -> [Event] {
        guard phase != .closed else { return [] }
        guard data.count <= 1024 * 1024 else { throw Failure.invalid }
        pending.append(data)
        var events = [Event]()
        while !pending.isEmpty {
            let start = pending.startIndex
            if pending[start] == 0x24 {
                guard pending.count >= 4 else { break }
                let length = Int(pending[start + 2]) * 256 + Int(pending[start + 3])
                guard pending.count >= 4 + length else { break }
                if (phase == .streaming || phase == .play), pending[start + 1] == videoChannel,
                   let frame = h264.unpack(pending[start + 4 ..< start + 4 + length], type: videoType) {
                    if !parameters.isEmpty {
                        events.append(.video(parameters))
                        parameters = Data()
                    }
                    events.append(.video(frame))
                }
                pending.removeFirst(4 + length)
                continue
            }
            guard let end = pending.range(of: Self.delimiter) else {
                if pending.count > Self.headerLimit { throw Failure.invalid }
                break
            }
            guard end.lowerBound - start <= Self.headerLimit else { throw Failure.invalid }
            let lines = String(decoding: pending[start..<end.lowerBound], as: UTF8.self).components(separatedBy: "\r\n")
            let status = lines[0].split(separator: " ")
            guard status.count >= 2, status[0] == "RTSP/1.0", let code = Int(status[1]) else { throw Failure.invalid }
            guard code == 200 else { throw Failure.rejected(code) }
            var headers = [String: String]()
            for line in lines.dropFirst() {
                let field = line.split(separator: ":", maxSplits: 1, omittingEmptySubsequences: false)
                guard field.count == 2 else { throw Failure.invalid }
                let key = field[0].lowercased()
                if ["content-length", "cseq", "session", "transport"].contains(key), headers[key] != nil {
                    throw Failure.invalid
                }
                headers[key] = field[1].trimmingCharacters(in: .whitespaces)
            }
            guard let length = Int(headers["content-length"] ?? "0"), (0...Self.bodyLimit).contains(length),
                  let sequence = Int(headers["cseq"] ?? ""), sequence == cseq else { throw Failure.invalid }
            let next = end.upperBound + length
            guard pending.endIndex >= next else { break }
            let body = pending[end.upperBound..<next]
            pending.removeFirst(next - start)
            if let command = try response(headers, body: body) { events.append(.send(command)) }
        }
        return events
    }

    private func response(_ headers: [String: String], body: Data) throws -> Data? {
        switch phase {
        case .describe:
            let base = try target(headers["content-base"] ?? headers["content-location"], base: url)
            let track = try videoTrack(String(decoding: body, as: UTF8.self), base: base)
            phase = .setup
            return request("SETUP", track, extra: "Transport: RTP/AVP/TCP;unicast;interleaved=0-1\r\n")
        case .setup:
            let fields = (headers["session"] ?? "").components(separatedBy: ";")
            let id = fields[0].trimmingCharacters(in: .whitespaces)
            guard !id.isEmpty, id.utf8.allSatisfy({ (33...126).contains($0) }) else { throw Failure.invalid }
            session = id
            if let duration = Int(option("timeout", in: fields) ?? ""), duration > 0 {
                interval = min(15, Double(duration) / 2)
            }
            let transport = (headers["transport"] ?? "").lowercased().components(separatedBy: ";")
            guard transport[0] == "rtp/avp/tcp",
                  let channels = option("interleaved", in: transport)?.components(separatedBy: "-"),
                  channels.count <= 2, let first = UInt8(channels[0]) else { throw Failure.transport }
            if channels.count == 2 {
                guard let second = UInt8(channels[1]), second != first else { throw Failure.transport }
            }
            videoChannel = first
            phase = .play
            return request("PLAY", aggregate, extra: "Range: npt=0.000-\r\n")
        case .play:
            phase = .streaming
            return nil
        case .streaming:
            return nil
        default:
            throw Failure.invalid
        }
    }

    private func option(_ name: String, in fields: [String]) -> String? {
        for field in fields {
            let pair = field.components(separatedBy: "=")
            if pair[0].trimmingCharacters(in: .whitespaces).lowercased() == name, pair.count > 1 {
                return pair.dropFirst().joined(separator: "=").trimmingCharacters(in: .whitespaces)
            }
        }
        return nil
    }

    // Goggles can advertise their own address even behind a dedicated bridge.
    // Accept only the control path and keep the configured endpoint throughout.
    private func target(_ value: String?, base: String) throws -> String {
        guard var path = value, !path.isEmpty, path != "*" else { return base }
        guard path.utf8.allSatisfy({ (33...126).contains($0) }), !path.hasPrefix("//"),
              url.lowercased().hasPrefix("rtsp://") else { throw Failure.invalid }
        let authority = "rtsp://" + url.dropFirst(7).prefix(while: { $0 != "/" })
        if path.lowercased().hasPrefix("rtsp://") {
            path = String(path.dropFirst(7).drop(while: { $0 != "/" }))
            if path.isEmpty { return base }
        } else if path.contains("://") { throw Failure.invalid }
        if path.hasPrefix("/") { return authority + path }
        return base + (base.hasSuffix("/") ? "" : "/") + path
    }

    private func videoTrack(_ sdp: String, base: String) throws -> String {
        let sections = sdp.split(whereSeparator: \.isNewline).map {
            $0.trimmingCharacters(in: .whitespaces)
        }
        func control(_ fields: ArraySlice<String>) -> String? {
            fields.first { $0.lowercased().hasPrefix("a=control:") }.map {
                String($0.dropFirst(10)).trimmingCharacters(in: .whitespaces)
            }
        }
        let starts = sections.indices.filter { sections[$0].hasPrefix("m=") }
        guard let first = starts.first else { throw Failure.codec }
        aggregate = try target(control(sections[..<first]), base: base)
        for (start, end) in zip(starts, starts.dropFirst() + [sections.count]) {
            let media = sections[start].split(whereSeparator: \.isWhitespace)
            guard media.first == "m=video", media.count >= 4 else { continue }
            let attributes = sections[start + 1..<end]
            for format in media.dropFirst(3) {
                guard let payload = UInt8(format), payload < 128 else { continue }
                let mapping = "a=rtpmap:\(payload) "
                guard attributes.contains(where: {
                    $0.lowercased().hasPrefix(mapping) &&
                    $0.dropFirst(mapping.count).lowercased().hasPrefix("h264/")
                }) else { continue }
                let fmtp = "a=fmtp:\(payload) "
                if let line = attributes.first(where: { $0.lowercased().hasPrefix(fmtp) }) {
                    let fields = line.dropFirst(fmtp.count).components(separatedBy: ";")
                    if option("packetization-mode", in: fields) == "2" { throw Failure.codec }
                    if let sets = option("sprop-parameter-sets", in: fields) {
                        for value in sets.split(separator: ",") {
                            guard let nal = Data(base64Encoded: value.trimmingCharacters(in: .whitespaces)),
                                  let header = nal.first, [7, 8].contains(header & 31), nal.count <= 16384
                            else { throw Failure.invalid }
                            parameters.append(CameraRTP.prefix)
                            parameters.append(nal)
                        }
                    }
                }
                videoType = payload
                return try target(control(attributes), base: base)
            }
        }
        throw Failure.codec
    }
}

/// RFC 6184 non-interleaved packetization. Emit only complete Annex B units.
private struct CameraRTP {
    static let prefix = Data([0, 0, 0, 1])
    private var fragment = Data()
    private var sequence: UInt16?
    private var origin: Data?
    private static let maxNAL = 4 * 1024 * 1024

    mutating func unpack(_ packet: Data, type: UInt8) -> Data? {
        let start = packet.startIndex
        guard packet.count >= 12, packet[start] >> 6 == 2, packet[start + 1] & 127 == type else { return nil }
        let flags = packet[start]
        let current = UInt16(packet[start + 2]) << 8 | UInt16(packet[start + 3])
        let source = Data(packet[start + 4 ..< start + 12])
        if let sequence {
            if current == sequence && source == origin { return nil }
            if current != sequence &+ 1 || source != origin { fragment = Data() }
        }
        sequence = current
        origin = source
        var offset = start + 12 + Int(flags & 15) * 4
        if flags & 0x10 != 0 {
            guard offset + 4 <= packet.endIndex else { fragment = Data(); return nil }
            offset += 4 + (Int(packet[offset + 2]) * 256 + Int(packet[offset + 3])) * 4
        }
        let padding = flags & 0x20 != 0 ? Int(packet[packet.endIndex - 1]) : 0
        let end = packet.endIndex - padding
        guard offset < end, padding > 0 || flags & 0x20 == 0, packet[offset] & 0x80 == 0 else {
            fragment = Data()
            return nil
        }
        let header = packet[offset]
        let kind = header & 31
        if kind != 28 { fragment = Data() }
        switch kind {
        case 1...23:
            return Self.prefix + packet[offset..<end]
        case 24:
            var units = Data()
            var index = offset + 1
            while index < end {
                guard index + 2 <= end else { return nil }
                let size = Int(packet[index]) * 256 + Int(packet[index + 1])
                index += 2
                guard size > 0, index + size <= end, (1...23).contains(packet[index] & 31),
                      packet[index] & 0x80 == 0 else { return nil }
                units.append(Self.prefix)
                units.append(packet[index..<index + size])
                index += size
            }
            return units.isEmpty ? nil : units
        case 28:
            guard offset + 2 <= end else { fragment = Data(); return nil }
            let fu = packet[offset + 1]
            let original = (header & 0xe0) | (fu & 31)
            guard (1...23).contains(fu & 31), fu & 0xc0 != 0xc0 else { fragment = Data(); return nil }
            if fu & 0x80 != 0 {
                fragment = Self.prefix
                fragment.append(original)
            }
            guard !fragment.isEmpty, fragment[4] == original, fragment.count + end - offset - 2 <= Self.maxNAL
            else { fragment = Data(); return nil }
            fragment.append(packet[offset + 2..<end])
            if fu & 0x40 != 0 {
                defer { fragment = Data() }
                return fragment
            }
            return nil
        default:
            return nil
        }
    }
}
