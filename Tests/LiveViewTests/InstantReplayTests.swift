import AVFoundation
import Foundation
import Testing

@testable import Goggles3Mac

struct InstantReplayTests {
    private let headers = Data([0,0,1,0x67,0x42, 0,0,0,1,0x68,0x21])
    private let pictures = Data([0,0,1,0x65,0x80, 0,0,1,0x65,0x40, 0,0,1,0x41,0x80, 0,0,1,0x41,0x80])

    @Test func splitStartCodesAndEviction() throws {
        let replay = InstantReplay()
        for byte in headers + pictures { replay.append(Data([byte]), now: 0) }
        let first = try replay.snapshot(now: 0)
        #expect(first.map { $0[4] } == [0x67,0x68,0x65,0x65])
        #expect(throws: (any Error).self) { try replay.snapshot(now: 31) }
        replay.append(pictures, now: 31)
        #expect(try replay.snapshot(now: 31) == first)
    }

    @Test func memoryCapAndIncompleteFrames() {
        let replay = InstantReplay(maxBytes: 16)
        replay.append(headers + pictures)
        #expect(throws: (any Error).self) { try replay.snapshot() }
        let incomplete = InstantReplay()
        incomplete.append(pictures)
        incomplete.append(Data(count: 3 * 1024 * 1024))
        #expect(throws: (any Error).self) { try incomplete.snapshot() }
    }

    @Test func segmentedMp4sFinalizeIndependently() async throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let first = folder.appendingPathComponent("Pilot.mp4")
        let second = folder.appendingPathComponent("Pilot-part-002.mp4")
        let recorder = try VideoRecorder(url: first, profile: .init(codec: .avc, quality: .compact), segmentSeconds: 1)
        let frame = Data(repeating: 88, count: 1920 * 1080 * 4)
        for t in [0.0, 0.1, 0.2, 1.0, 1.1, 1.2] {
            recorder.append(frame, capturedAt: t)
            try await Task.sleep(for: .milliseconds(90))
        }
        let duration = try await AVURLAsset(url: first).load(.duration)
        #expect(duration.seconds > 0 && duration.seconds < 1)
        let callback = await withCheckedContinuation { continuation in
            recorder.onEnd = { url, _ in continuation.resume(returning: url) }
            recorder.finish()
        }
        #expect(callback == first)
        let secondDuration = try await AVURLAsset(url: second).load(.duration)
        #expect(secondDuration.seconds > 0 && secondDuration.seconds < 1)
    }

    #if DEBUG
    @Test(.enabled(if: ProcessInfo.processInfo.environment["FPV_REPLAY_TEST"] == "1"))
    func syntheticFeedExportsH264() async throws {
        signal(SIGPIPE, SIG_IGN)
        let session = USBVideoStream(source: .demo(1), instantReplay: true)
        try session.start()
        defer { session.stop() }
        try await Task.sleep(for: .seconds(1))
        let file = try await session.saveReplay(channel: 1)
        let asset = AVURLAsset(url: file)
        let track = try #require(try await asset.loadTracks(withMediaType: .video).first)
        let description = try #require(try await track.load(.formatDescriptions).first)
        #expect(CMFormatDescriptionGetMediaSubType(description) == kCMVideoCodecType_H264)
        let duration = try await asset.load(.duration)
        #expect(duration.seconds > 0 && duration.seconds <= 30)
    }
    #endif
}
