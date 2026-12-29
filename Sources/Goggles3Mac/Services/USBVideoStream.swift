import AppKit
import Foundation
import MultiCore

/// Keep one pending UI delivery. A busy display should show the newest
/// decoded frame on recovery. Recording and mosaic input are independent.
final class LatestFrame<Value: Sendable>: @unchecked Sendable {
    private let lock = NSLock()
    private var latest: Value?

    /// True only when the caller must schedule a main-actor delivery.
    func offer(_ value: Value) -> Bool {
        lock.lock()
        defer { lock.unlock() }
        let schedule = latest == nil
        latest = value
        return schedule
    }

    func take() -> Value? {
        lock.lock()
        defer {
            latest = nil
            lock.unlock()
        }
        return latest
    }
}

/// USB and Wi-Fi feed the bundled H.264 decoder. Camera frames bypass it.
final class USBVideoStream: @unchecked Sendable {
    private let source: InputSelection
    private let replay: InstantReplay?
    var replayEnabled: Bool { replay != nil }
    private let capture: (any CaptureSource)?
    private var captureFrames = 0
    private var captureTime = ProcessInfo.processInfo.systemUptime
    init(source: InputSelection, instantReplay: Bool = UserDefaults.standard.bool(forKey: "instantReplay"),
         capture: (any CaptureSource)? = nil) {
        self.source = source
        self.capture = source.isCapture ? (capture ?? CaptureInput()) : nil
        replay = instantReplay && !source.multiOnly ? InstantReplay() : nil
    }

    func saveReplay(channel: Int) async throws -> URL {
        guard let replay else { throw CocoaError(.userCancelled) }
        let executable = try executable("g3-decoder")
        let mode = source.isDemo ? "DEMO" : "USB"
        return try await Task.detached(priority: .utility) {
            let stamp = DateFormatter()
            stamp.dateFormat = "yyyy-MM-dd_HH-mm-ss"
            let name = "\(mode)_Replay-\(channel)_\(stamp.string(from: Date()))_\(UUID().uuidString.prefix(8)).mp4"
            let url = try Media.directory().appendingPathComponent(name)
            try replay.save(using: executable, to: url)
            return url
        }.value
    }
    var onFrame: (@Sendable (CGImage, CFData?) -> Void)?
    var onLog: (@Sendable (String) -> Void)?
    var onBitrate: (@Sendable (Double) -> Void)?
    var onDecodedFPS: (@Sendable (Int) -> Void)?
    var onEnd: (@Sendable (String) -> Void)?
    var onRecordingDrop: (@Sendable () -> Void)?
    var onRecordingEnd: (@Sendable (URL, String?) -> Void)?
    private var wifi: WalksnailWiFi?
    private let receiver = Process()
    private let decoder = Process()
    private let rawVideo = Pipe()
    private let compressedVideo = Pipe()
    private let receiverErrors = Pipe()
    private let decoderErrors = Pipe()
    private let lock = NSLock()
    private var stopping = false
    private var recorder: VideoRecorder?
    private let width = 1920, height = 1080
    private let statsLock = NSLock()
    private var statsBuffer = ""
    private var lastByteCount = 0
    private var lastByteTime: Date?

    private func executable(_ name: String) throws -> URL {
        let bundlePath = Bundle.main.bundleURL.appendingPathComponent("Contents/MacOS/" + name)
        if FileManager.default.isExecutableFile(atPath: bundlePath.path) { return bundlePath }
        #if DEBUG
            let root = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
            let path =
                name == "g3-decoder"
                ? root.appendingPathComponent("third_party/ffmpeg/ffmpeg") : root.appendingPathComponent(".build/debug/" + name)
        #else
            let path = bundlePath
        #endif
        guard FileManager.default.isExecutableFile(atPath: path.path) else {
            throw NSError(
                domain: "Goggles3Mac", code: 1,
                userInfo: [NSLocalizedDescriptionKey: "The receiver or decoder is missing. Reinstall the complete application."])
        }
        return path
    }

    private func receiveCapture(_ image: CGImage) {
        lock.lock()
        guard !stopping else { lock.unlock(); return }
        let active = recorder
        lock.unlock()
        let now = ProcessInfo.processInfo.systemUptime
        captureFrames += 1
        if now - captureTime >= 1 {
            onDecodedFPS?(Int((Double(captureFrames) / (now - captureTime)).rounded()))
            captureTime = now
            captureFrames = 0
        }
        active?.append(image, capturedAt: now)
        onFrame?(image, nil)
    }

    // Only H.264 VideoToolbox is compiled into the Mac decoder. Auto lets
    // FFmpeg negotiate software decoding if hardware initialization fails.
    static func decoderArguments(input: [String], lowLatency: Bool, hardware: Bool) -> [String] {
        let threading = lowLatency ? ["-thread_type", "slice"] : []
        return [
            "-hide_banner", "-loglevel", "error", "-filter_threads", "1",
            "-hwaccel", hardware ? "auto" : "none", "-flags2", "+showall",
            "-threads", "2", "-probesize", "65536", "-analyzeduration", "0"
        ] + threading + input + [
            "-an", "-pix_fmt", "bgra", "-vf", "scale=1920:1080",
            "-fps_mode", "passthrough", "-threads", "1", "-f", "rawvideo", "pipe:1"
        ]
    }

    func start() throws {
        if case .capture(let id) = source {
            guard let capture else { throw CocoaError(.fileReadUnknown) }
            capture.start(id: id, frame: { [weak self] image in self?.receiveCapture(image) },
                          failed: { [weak self] error in
                guard let self else { return }
                self.stop()
                self.onEnd?(error)
            })
            return
        }
        // Preserve the direct helper → decoder pipe when replay is disabled.
        let relay = replayEnabled ? Pipe() : nil
        let sourcePipe = relay ?? compressedVideo
        if case .usb(let id) = source {
            receiver.executableURL = try executable("goggles-rndis-probe")
            receiver.arguments = ["--stream", "--device-id", String(id)]
            receiver.standardOutput = sourcePipe
            receiver.standardError = receiverErrors
        }
        decoder.executableURL = try executable("g3-decoder")
        let inputArguments: [String]
        var demoBytes: Data?
        if case .demo(let channel) = source {
            #if DEBUG
                let root =
                    ProcessInfo.processInfo.environment["LIVEVIEW_TEST_DIR"].map { URL(fileURLWithPath: $0) }
                    ?? Bundle.main.bundleURL.appendingPathComponent("Contents/Resources/Demo")
                let clip = root.appendingPathComponent("channel-\(channel).h264")
                guard FileManager.default.fileExists(atPath: clip.path) else { throw CocoaError(.fileNoSuchFile) }
                demoBytes = try Data(contentsOf: clip)
                inputArguments = ["-re", "-r", "30", "-f", "h264", "-i", "pipe:0"]
            #else
                throw CocoaError(.fileNoSuchFile)
            #endif
        } else {
            inputArguments = ["-f", "h264", "-i", "pipe:0"]
        }
        let settings = UserDefaults.standard
        decoder.arguments = Self.decoderArguments(
            input: inputArguments, lowLatency: settings.bool(forKey: "lowLatency"),
            hardware: settings.object(forKey: "hardwareDecoding") as? Bool ?? true)
        decoder.standardInput = compressedVideo
        decoder.standardOutput = rawVideo
        decoder.standardError = decoderErrors
        receiverErrors.fileHandleForReading.readabilityHandler = { [weak self] handle in
            let data = handle.availableData
            if data.isEmpty {
                handle.readabilityHandler = nil
                return
            }
            let text = String(decoding: data, as: UTF8.self)
            self?.onLog?(text)
            self?.receiveStats(text)
        }
        decoderErrors.fileHandleForReading.readabilityHandler = { [weak self] handle in
            let data = handle.availableData
            if data.isEmpty {
                handle.readabilityHandler = nil
                return
            }
            self?.onLog?(String(decoding: data, as: UTF8.self))
        }
        do {
            try decoder.run()
            if case .usb = source { try receiver.run() }
        } catch {
            stop()
            throw error
        }
        if let relay, let replay {
            let reader = relay.fileHandleForReading
            let writer = compressedVideo.fileHandleForWriting
            _ = fcntl(writer.fileDescriptor, F_SETNOSIGPIPE, 1)
            DispatchQueue.global(qos: .userInteractive).async {
                defer { try? reader.close(); try? writer.close() }
                while let data = try? reader.read(upToCount: 16384), !data.isEmpty {
                    do { try writer.write(contentsOf: data) } catch { break }
                    replay.append(data)
                }
            }
        }
        // Drop the parent's write references so helper termination produces EOF.
        if case .walksnail(let endpoint) = source {
            let client = WalksnailWiFi(endpoint: endpoint, writer: sourcePipe.fileHandleForWriting,
                                       bitrate: onBitrate) { [weak self] error in
                guard let self else { return }
                self.stop()
                self.onEnd?(error)
            }
            wifi = client
            client.start()
        } else if let bytes = demoBytes {
            DispatchQueue.global(qos: .userInitiated).async { [self] in
                defer { try? sourcePipe.fileHandleForWriting.close() }
                while true {
                    lock.lock()
                    let done = stopping
                    lock.unlock()
                    if done { break }
                    do { try sourcePipe.fileHandleForWriting.write(contentsOf: bytes) } catch { break }
                }
            }
        } else {
            try? sourcePipe.fileHandleForWriting.close()
        }
        try? rawVideo.fileHandleForWriting.close()
        DispatchQueue.global(qos: .userInteractive).async { [self] in readFrames() }
    }

    private func receiveStats(_ text: String) {
        statsLock.lock()
        defer { statsLock.unlock() }
        statsBuffer += text
        while let end = statsBuffer.firstIndex(of: "\n") {
            let line = String(statsBuffer[..<end])
            statsBuffer.removeSubrange(...end)
            guard line.hasPrefix("STREAM_STATS "), let field = line.components(separatedBy: "bytes=").last,
                let count = Int(field)
            else { continue }
            let now = Date()
            if let previous = lastByteTime {
                let elapsed = now.timeIntervalSince(previous)
                if elapsed > 0 { onBitrate?(Double(count - lastByteCount) * 8 / elapsed / 1_000_000) }
            }
            lastByteCount = count
            lastByteTime = now
        }
        if statsBuffer.count > 8192 { statsBuffer = String(statsBuffer.suffix(8192)) }
    }

    // Fill one allocation across partial pipe reads. The image provider and any
    // asynchronous recorder keep that immutable allocation alive independently.
    static func readFrame(_ reader: FileHandle, size: Int) -> NSData? {
        guard size > 0, let buffer = malloc(size) else { return nil }
        var offset = 0
        while offset < size {
            let count = Darwin.read(reader.fileDescriptor, buffer.advanced(by: offset), size - offset)
            if count < 0 && errno == EINTR { continue }
            guard count > 0 else {
                free(buffer)
                return nil
            }
            offset += count
        }
        return NSData(bytesNoCopy: buffer, length: size, freeWhenDone: true)
    }

    private func readFrames() {
        var frameCount = 0
        var measuredAt = ProcessInfo.processInfo.systemUptime
        let frameSize = width * height * 4
        let reader = rawVideo.fileHandleForReading
        while true {
            let received = autoreleasepool { () -> Bool in
                guard let storage = Self.readFrame(reader, size: frameSize) else { return false }
                frameCount += 1
                let now = ProcessInfo.processInfo.systemUptime
                if now - measuredAt >= 1 {
                    onDecodedFPS?(Int((Double(frameCount) / (now - measuredAt)).rounded()))
                    frameCount = 0
                    measuredAt = now
                }
                lock.lock()
                let activeRecorder = recorder
                lock.unlock()
                activeRecorder?.append(Data(referencing: storage))
                // The provider retains its immutable frame data until AppKit
                // releases the image; the next frame uses a new buffer.
                if let provider = CGDataProvider(data: storage),
                    let image = CGImage(
                        width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32,
                        bytesPerRow: width * 4, space: CGColorSpaceCreateDeviceRGB(),
                        bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipFirst.rawValue).union(.byteOrder32Little),
                        provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
                {
                    onFrame?(image, storage)
                }
                return true
            }
            if !received { break }
        }
        lock.lock()
        let deliberate = stopping
        lock.unlock()
        stop()
        if !deliberate {
            onEnd?(
                source.isDemo
                    ? "The DEMO signal has ended."
                    : source.isWiFi ? tr("Se perdió la señal Wi-Fi.", "Wi-Fi signal lost.")
                    : tr("Revisa el cable y la vista compartida.", "Check the cable and LiveView sharing."))
        }
    }

    func stop() {
        lock.lock()
        guard !stopping else {
            lock.unlock()
            return
        }
        stopping = true
        lock.unlock()
        stopRecording()
        if let capture { capture.stop(); return }
        wifi?.stop()
        if receiver.isRunning { receiver.terminate() }
        if decoder.isRunning { decoder.terminate() }
        for pipe in [receiverErrors, decoderErrors] { pipe.fileHandleForReading.readabilityHandler = nil }
    }

    func startRecording(to url: URL) throws {
        let recording = try VideoRecorder(url: url)
        recording.onEnd = onRecordingEnd
        recording.onDrop = onRecordingDrop
        lock.lock()
        guard !stopping else {
            lock.unlock()
            recording.finish()
            throw CocoaError(.userCancelled)
        }
        recorder = recording
        lock.unlock()
    }

    func stopRecording() {
        lock.lock()
        let active = recorder
        recorder = nil
        lock.unlock()
        active?.finish()
    }
}
