import AVFoundation
import Foundation
import SwiftUI
import Testing

@testable import Goggles3Mac

@Test @MainActor func modesKeepSessionAndProtectUSB() {
    let model = MultiModel()
    model.select(.usb(1234), slot: 2)
    let slot = model.slots[2]
    slot.running = true
    model.layout = .multi
    model.channel = 2
    model.layout = .single
    #expect(model.slots[model.channel] === slot)
    #expect(slot.running && slot.source == .usb(1234))
    #expect(!model.canLaunchSim)
    model.openSimView()
    #expect(!model.message.isEmpty)
    slot.running = false
    slot.finalizingRecording = true
    #expect(!model.canLaunchSim)
    slot.finalizingRecording = false
    model.mosaicRecording = true
    #expect(!model.canLaunchSim)
    model.mosaicRecording = false
    #expect(model.canLaunchSim)
}

#if DEBUG
    @Test(.enabled(if: ProcessInfo.processInfo.environment["LIVEVIEW_TEST_DIR"] != nil))
    @MainActor func fourFeedsAndMosaic() async throws {
        let defaults = UserDefaults.standard
        let previousCodec = defaults.object(forKey: "recordingCodec")
        let latency = defaults.object(forKey: "lowLatency")
        defer {
            defaults.set(previousCodec, forKey: "recordingCodec")
            defaults.set(latency, forKey: "lowLatency")
        }
        for codec in RecordingCodec.allCases {
            defaults.set(codec.rawValue, forKey: "recordingCodec")
            defaults.set(codec == .hevc, forKey: "lowLatency")
            try await recordFiveFiles(codec)
        }
    }

    @MainActor private func recordFiveFiles(_ codec: RecordingCodec) async throws {
        signal(SIGPIPE, SIG_IGN)
        let folder = try Media.directory()
        let before = try FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)
        let model = MultiModel()
        defer { model.stopAll() }
        let previous = UserDefaults.standard.object(forKey: "autoRecord")
        UserDefaults.standard.set(true, forKey: "autoRecord")
        defer { UserDefaults.standard.set(previous, forKey: "autoRecord") }
        for i in 0..<4 {
            model.select(.demo(i + 1), slot: i)
            model.slots[i].start()
        }
        for _ in 0..<60 {
            if model.slots.allSatisfy({ $0.recording && $0.image != nil }) { break }
            try await Task.sleep(for: .milliseconds(100))
        }
        for slot in model.slots {
            try #require(slot.recording, "\(slot.status) \(slot.log)")
        }
        model.layout = .multi
        model.toggleMosaicRecording()
        try #require(model.mosaicRecording)
        try await Task.sleep(for: .seconds(1))
        model.channel = 2
        model.layout = .single
        let image = try #require(model.slots[2].image)
        let png = try await Media.save(image, channel: 3)
        let source = try #require(CGImageSourceCreateWithURL(png as CFURL, nil))
        let copy = try #require(CGImageSourceCreateImageAtIndex(source, 0, nil))
        #expect(copy.width == 1920 && copy.height == 1080)
        try await Task.sleep(for: .seconds(1))
        #expect(model.slots.allSatisfy { $0.recording })
        model.stopAll()
        for _ in 0..<100 {
            if !model.finalizing { break }
            try await Task.sleep(for: .milliseconds(100))
        }
        #expect(!model.finalizing)
        let videos = try FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil).filter {
            $0.pathExtension == "mp4" && !before.contains($0)
        }
        #expect(videos.count == 5)
        for url in videos {
            let asset = AVURLAsset(url: url)
            let duration = try await asset.load(.duration)
            let tracks = try await asset.loadTracks(withMediaType: .video)
            let track = try #require(tracks.first)
            let formats = try await track.load(.formatDescriptions)
            let format = try #require(formats.first)
            let expected = codec == .hevc ? kCMVideoCodecType_HEVC : kCMVideoCodecType_H264
            #expect(CMFormatDescriptionGetMediaSubType(format) == expected)
            #expect(duration.seconds > 1)
        }
    }
#endif

@Test(.enabled(if: ProcessInfo.processInfo.environment["LIVEVIEW_NETWORK_TEST"] == "1"))
func officialDownloads() async throws {
    _ = try await Update.check()
    // A real, previously released DMG exercises redirects, verification and file delivery.
    let item = Update(
        version: "0.3.2", name: "Goggle-3-LiveView-Mac-Apple-Silicon-English.dmg",
        digest: "sha256:c998c035c9c50e6b4868dd9f91531fe0e4709a19b8232ac035d2c9cd6f0f24f9", size: 3_894_717)
    let file = try await item.download(to: FileManager.default.temporaryDirectory)
    defer { try? FileManager.default.removeItem(at: file) }
    try item.verify(Data(contentsOf: file))
}

@Test func latestFrameWins() {
    let slot = LatestFrame<Int>()
    #expect(slot.offer(1))
    #expect(!slot.offer(2))
    #expect(!slot.offer(3))
    #expect(slot.take() == 3)
    #expect(slot.take() == nil)
    #expect(slot.offer(4))
    #expect(slot.take() == 4)
}

@Test @MainActor func reconnectedDeviceCanBeSelectedInOriginalChannel() {
    let model = MultiModel()
    model.updateDevices([DetectedDevice(id: 12, label: "USB A")])
    #expect(model.slots[0].source == .usb(12))
    model.updateDevices([])
    model.updateDevices([DetectedDevice(id: 57, label: "USB A")])
    #expect(model.slots[0].source == .usb(12))
    #expect(model.available(.usb(57), slot: 0))
    model.select(.usb(57), slot: 0)
    #expect(model.slots[0].source == .usb(57))
    #expect(!model.slots[0].running)
}

@Test func recordingProfiles() {
    #expect(RecordingProfile(codec: .avc, quality: .standard).mbps == 12)
    #expect(RecordingProfile(codec: .hevc, quality: .standard).mbps == 8)
    for codec in RecordingCodec.allCases {
        let rates = RecordingQuality.allCases.map { RecordingProfile(codec: codec, quality: $0).mbps }
        #expect(rates == rates.sorted())
        #expect(Set(rates).count == 3)
    }
}
