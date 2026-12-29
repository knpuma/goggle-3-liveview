import Foundation
import Testing
@testable import Goggles3Mac

struct WalksnailRTSPTests {
    private let endpoint = "rtsp://192.168.42.1/live.ch01"
    private let sdp = "v=0\r\na=control:*\r\nm=video 0 RTP/AVP 96\r\na=rtpmap:96 H264/90000\r\na=control:trackID=0\r\n"
    private let session = "Session: abc;timeout=60\r\nTransport: RTP/AVP/TCP;unicast;interleaved=2-3\r\n"
    private let prefix = Data([0, 0, 0, 1])

    private func response(_ sequence: Int, headers: String = "", body: String = "") -> Data {
        Data("RTSP/1.0 200 OK\r\nCSeq: \(sequence)\r\n\(headers)Content-Length: \(body.utf8.count)\r\n\r\n\(body)".utf8)
    }

    private func packet(_ sequence: UInt16, _ bytes: [UInt8], timestamp: UInt8 = 0, channel: UInt8 = 2,
                        type: UInt8 = 96, flags: UInt8 = 0x80) -> Data {
        let header: [UInt8] = [flags, type, UInt8(sequence >> 8), UInt8(sequence & 255), 0, 0, 0, timestamp, 1, 2, 3, 4]
        let count = UInt16(header.count + bytes.count)
        return Data([0x24, channel, UInt8(count >> 8), UInt8(count & 255)] + header + bytes)
    }

    private func streaming() throws -> WalksnailRTSP {
        let client = WalksnailRTSP(url: endpoint)
        _ = client.begin()
        _ = try client.receive(response(1, body: sdp))
        _ = try client.receive(response(2, headers: session))
        _ = try client.receive(response(3))
        return client
    }

    @Test func handshakeAndChannelSelection() throws {
        let client = WalksnailRTSP(url: endpoint)
        #expect(client.keepAlive() == nil)
        let describe = String(decoding: client.begin(), as: UTF8.self)
        #expect(describe.hasPrefix("DESCRIBE \(endpoint) RTSP/1.0\r\nCSeq: 1\r\n"))
        #expect(describe.contains("Accept: application/sdp\r\n\r\n"))
        var events = [WalksnailRTSP.Event]()
        for byte in response(1, body: sdp) {
            events += try client.receive(Data([byte]))
        }
        guard events.count == 1, case .send(let setup) = events.first else {
            Issue.record("Missing SETUP")
            return
        }
        let text = String(decoding: setup, as: UTF8.self)
        #expect(text.hasPrefix("SETUP \(endpoint)/trackID=0 RTSP/1.0\r\nCSeq: 2\r\n"))
        #expect(text.contains("Transport: RTP/AVP/TCP;unicast;interleaved=0-1\r\n"))
        guard case .send(let play) = try client.receive(response(2, headers: session)).first else {
            Issue.record("Missing PLAY")
            return
        }
        let command = String(decoding: play, as: UTF8.self)
        #expect(command.hasPrefix("PLAY \(endpoint) RTSP/1.0\r\nCSeq: 3\r\n"))
        #expect(command.contains("Session: abc\r\n"))
        let mixed = response(3) + packet(1, [0x61], channel: 3) + packet(1, [0x61], type: 98)
        let media = try client.receive(mixed + packet(2, [0x65, 1], type: 0xe0))
        #expect(media == [.video(prefix + [0x65, 1])])
        #expect(client.keepAlive() == nil)
        let teardown = String(decoding: try #require(client.teardown()), as: UTF8.self)
        #expect(teardown.hasPrefix("TEARDOWN \(endpoint) RTSP/1.0\r\nCSeq: 4\r\n"))
        #expect(teardown.contains("Session: abc\r\n"))
        #expect(client.teardown() == nil)
        #expect(try client.receive(packet(3, [0x65])).isEmpty)
    }

    @Test func bridgeRetainsAuthorityAndSuppliesParameterSetsOnce() throws {
        let client = WalksnailRTSP(url: "rtsp://10.1.1.3:8554/pilot")
        _ = client.begin()
        let media = "m=audio 0 RTP/AVP 0\r\na=control:audio\r\nm=video 0 RTP/AVP 99 100\r\n"
            + "a=rtpmap:99 H265/90000\r\na=rtpmap:100 H264/90000\r\n"
            + "a=fmtp:100 packetization-mode=1;sprop-parameter-sets=Z0I=,aAE=\r\n"
            + "a=control:rtsp://192.168.42.1/live/video\r\n"
        let describe = response(1, headers: "Content-Base: rtsp://192.168.42.1/live/\r\n", body: media)
        guard case .send(let setup) = try client.receive(describe).first,
              case .send(let play) = try client.receive(response(2, headers: session)).first else {
            Issue.record("Missing track setup")
            return
        }
        #expect(String(decoding: setup, as: UTF8.self).hasPrefix("SETUP rtsp://10.1.1.3:8554/live/video "))
        #expect(String(decoding: play, as: UTF8.self).hasPrefix("PLAY rtsp://10.1.1.3:8554/live/ "))
        var output = [WalksnailRTSP.Event]()
        for byte in response(3) + packet(10, [0x65], type: 100) + packet(11, [0x61], type: 100) {
            output += try client.receive(Data([byte]))
        }
        let parameters = prefix + [0x67, 0x42] + prefix + [0x68, 1]
        #expect(output == [.video(parameters), .video(prefix + [0x65]), .video(prefix + [0x61])])
    }

    @Test func fragmentedUnitsRequireContinuityAcrossRollover() throws {
        let client = try streaming()
        let first = packet(65535, [0x7c, 0x85, 1])
        let video = try client.receive(first + first + packet(0, [0x7c, 5, 2]) + packet(1, [0x7c, 0x45, 3]))
        #expect(video == [.video(prefix + [0x65, 1, 2, 3])])
        let gap = packet(2, [0x7c, 0x85, 4]) + packet(4, [0x7c, 0x45, 5])
        let changed = packet(5, [0x7c, 0x85, 6]) + packet(6, [0x7c, 0x45, 7], timestamp: 1)
        let recovered = try client.receive(gap + changed + packet(7, [0x61, 8]))
        #expect(recovered == [.video(prefix + [0x61, 8])])
    }

    @Test func aggregateAndRTPHeaders() throws {
        let client = try streaming()
        let invalid = packet(1, [0x78, 0, 1, 0x61, 0, 4, 0x62]) + packet(2, [0x65, 0xff], flags: 0xa0)
        let aggregate = packet(3, [0x78, 0, 2, 0x67, 1, 0, 2, 0x68, 2])
        let extended = packet(4, [1,2,3,4, 0,0,0,1, 1,2,3,4, 0x65,5, 0,2], flags: 0xb1)
        let events = try client.receive(invalid + aggregate + extended)
        let sets = prefix + [0x67, 1] + prefix + [0x68, 2]
        #expect(events == [.video(sets), .video(prefix + [0x65, 5])])
    }

    @Test func sessionTimeoutControlsKeepAlive() throws {
        var time: TimeInterval = 10
        let client = WalksnailRTSP(url: endpoint, uptime: { time })
        _ = client.begin()
        _ = try client.receive(response(1, body: sdp))
        let short = session.replacingOccurrences(of: "timeout=60", with: "timeout=8")
        _ = try client.receive(response(2, headers: short))
        _ = try client.receive(response(3))
        time += 3
        #expect(client.keepAlive() == nil)
        time += 1
        let text = String(decoding: try #require(client.keepAlive()), as: UTF8.self)
        #expect(text.hasPrefix("OPTIONS \(endpoint) RTSP/1.0\r\nCSeq: 4\r\n"))
        #expect(text.contains("Session: abc\r\n"))
        #expect(client.keepAlive() == nil)
        let video = try client.receive(response(4) + packet(3, [0x61, 8]))
        #expect(video == [.video(prefix + [0x61, 8])])
    }

    @Test func simultaneousSessionsDoNotMixFragments() throws {
        let clients = try (1...4).map { _ in try streaming() }
        for (index, client) in clients.enumerated() {
            #expect(try client.receive(packet(1, [0x7c, 0x85, UInt8(index)])).isEmpty)
        }
        _ = clients[2].teardown()
        for (index, client) in clients.enumerated().reversed() {
            let result = try client.receive(packet(2, [0x7c, 0x45, 99]))
            let expected: [WalksnailRTSP.Event] = index == 2 ? [] : [.video(prefix + [0x65, UInt8(index), 99])]
            #expect(result == expected)
        }
    }

    @Test func invalidResponses() throws {
        for input in [
            response(2, body: sdp), response(1, body: sdp.replacingOccurrences(of: "H264", with: "H265")),
            response(1, headers: "Content-Base: https://example.org/\r\n", body: sdp),
            response(1, headers: "Content-Length: 1\r\n", body: sdp),
            Data("RTSP/1.0 302 Found\r\nCSeq: 1\r\nLocation: rtsp://example.org\r\n\r\n".utf8),
            Data("RTSP/1.0 200 OK\r\nCSeq: 1\r\nContent-Length: 9999999\r\n\r\n".utf8),
            Data(repeating: 65, count: 17000)
        ] {
            let client = WalksnailRTSP(url: endpoint)
            _ = client.begin()
            #expect(throws: (any Error).self) { try client.receive(input) }
        }
        let client = WalksnailRTSP(url: endpoint)
        _ = client.begin()
        _ = try client.receive(response(1, body: sdp))
        let udp = response(2, headers: "Session: abc\r\nTransport: RTP/AVP;unicast;client_port=1234-1235\r\n")
        #expect(throws: (any Error).self) { try client.receive(udp) }
    }
}
