import AVFoundation
import Foundation

/// Independent encoder per tile. Monotonic timestamps preserve real duration
/// even if decoding slows down; a bounded queue never stalls a USB receiver.
final class VideoRecorder: @unchecked Sendable {
    var onEnd: (@Sendable (URL, String?) -> Void)?
    var onDrop: (@Sendable () -> Void)?
    private let url: URL
    private let profile: RecordingProfile
    private let segmentSeconds: TimeInterval
    private var segment = 1
    private var active: SegmentWriter
    private var writer: AVAssetWriter { active.writer }
    private var input: AVAssetWriterInput { active.input }
    private var adaptor: AVAssetWriterInputPixelBufferAdaptor { active.adaptor }
    private let queue = DispatchQueue(label: "org.goggles3mac.multi.recording", qos: .userInitiated)
    private let lock = NSLock()
    private var closing = false
    private var pending = 0
    private var skipped = 0
    private var frames = 0
    private var firstTime: Double?
    private var failure: String?

    private static var configuredSegmentSeconds: TimeInterval {
        let minutes = UserDefaults.standard.integer(forKey: "segmentMinutes")
        return [5, 10].contains(minutes) ? TimeInterval(minutes * 60) : 0
    }

    init(url: URL, profile: RecordingProfile = .current,
         segmentSeconds: TimeInterval = VideoRecorder.configuredSegmentSeconds) throws {
        self.url = url
        self.profile = profile
        self.segmentSeconds = segmentSeconds
        active = try SegmentWriter(url: url, profile: profile)
    }

    // Only the private encoder queue waits for finalization. The receiver
    // and display continue, and previous MP4s remain valid after interruption.
    private func rotate() throws {
        input.markAsFinished()
        let completed = DispatchSemaphore(value: 0)
        writer.finishWriting { completed.signal() }
        guard completed.wait(timeout: .now() + 30) == .success, writer.status == .completed else {
            throw writer.error ?? CocoaError(.fileWriteUnknown)
        }
        let stem = url.deletingPathExtension().lastPathComponent
        let name = stem + String(format: "-part-%03d.mp4", segment + 1)
        let next = url.deletingLastPathComponent().appendingPathComponent(name)
        active = try SegmentWriter(url: next, profile: profile)
        segment += 1
        firstTime = nil
        frames = 0
    }

    func append(_ bytes: Data, capturedAt time: Double = ProcessInfo.processInfo.systemUptime) {
        enqueue(.bytes(bytes), capturedAt: time)
    }

    func append(_ image: CGImage, capturedAt time: Double) {
        enqueue(.image(image), capturedAt: time)
    }

    // Compose directly in the encoder pool, after checking backpressure.
    func appendMosaic(_ mosaic: MosaicRecorder.Snapshot, capturedAt time: Double) {
        enqueue(.mosaic(mosaic), capturedAt: time)
    }

    private enum Frame: Sendable { case bytes(Data), image(CGImage), mosaic(MosaicRecorder.Snapshot) }
    private func enqueue(_ frame: Frame, capturedAt time: Double) {
        lock.lock()
        guard !closing else {
            lock.unlock()
            return
        }
        guard pending < 3 else {
            skipped += 1
            lock.unlock()
            onDrop?()
            return
        }
        pending += 1
        defer { lock.unlock() }
        queue.async { [self] in
            defer {
                lock.lock()
                pending -= 1
                lock.unlock()
            }
            autoreleasepool {
                guard failure == nil else { return }
                if segmentSeconds > 0, let firstTime, time - firstTime >= segmentSeconds, frames > 0 {
                    do { try rotate() } catch {
                        failure = error.localizedDescription
                        finish()
                        return
                    }
                }
                guard writer.status == .writing else {
                    finish()
                    return
                }
                guard input.isReadyForMoreMediaData, let pool = adaptor.pixelBufferPool else {
                    lock.lock()
                    skipped += 1
                    lock.unlock()
                    onDrop?()
                    return
                }
                var pixel: CVPixelBuffer?
                guard CVPixelBufferPoolCreatePixelBuffer(nil, pool, &pixel) == kCVReturnSuccess,
                    let pixel
                else {
                    failure = tr("No se pudo preparar el vídeo.", "Could not prepare a video frame.")
                    finish()
                    return
                }
                guard Self.write(frame, to: pixel) else {
                    failure = tr("No se pudo copiar la imagen.", "Could not copy the video frame.")
                    finish()
                    return
                }
                if firstTime == nil { firstTime = time }
                let timestamp = CMTime(seconds: time - (firstTime ?? time), preferredTimescale: 60000)
                if adaptor.append(pixel, withPresentationTime: timestamp) {
                    frames += 1
                } else {
                    failure =
                        writer.error?.localizedDescription
                        ?? tr("No se pudo escribir el vídeo.", "Could not write a video frame.")
                    finish()
                }
            }
        }
    }
    private static func write(_ frame: Frame, to pixel: CVPixelBuffer) -> Bool {
        guard CVPixelBufferLockBaseAddress(pixel, []) == kCVReturnSuccess else { return false }
        defer { CVPixelBufferUnlockBaseAddress(pixel, []) }
        guard let destination = CVPixelBufferGetBaseAddress(pixel) else { return false }
        let stride = CVPixelBufferGetBytesPerRow(pixel)
        switch frame {
        case .bytes(let bytes):
            guard bytes.count == 1920 * 1080 * 4 else { return false }
            bytes.withUnsafeBytes { data in
                guard let base = data.baseAddress else { return }
                for row in 0..<1080 {
                    memcpy(destination.advanced(by: row * stride), base.advanced(by: row * 1920 * 4), 1920 * 4)
                }
            }
        case .mosaic(let mosaic):
            guard let context = CGContext(data: destination, width: 1920, height: 1080, bitsPerComponent: 8,
                bytesPerRow: stride, space: CameraFrame.rgb, bitmapInfo: CameraFrame.flags) else { return false }
            mosaic.draw(in: context)
        case .image(let image):
            guard let context = CGContext(data: destination, width: 1920, height: 1080, bitsPerComponent: 8,
                bytesPerRow: stride, space: CameraFrame.rgb, bitmapInfo: CameraFrame.flags) else { return false }
            let bounds = CGRect(x: 0, y: 0, width: 1920, height: 1080)
            context.setFillColor(CGColor(gray: 0, alpha: 1))
            context.fill(bounds)
            context.interpolationQuality = .low
            context.draw(image, in: CameraFrame.fit(image, in: bounds))
        }
        return true
    }

    func finish() {
        lock.lock()
        guard !closing else {
            lock.unlock()
            return
        }
        closing = true
        lock.unlock()
        queue.async { [self] in
            guard writer.status == .writing else {
                onEnd?(url, failure ?? writer.error?.localizedDescription ?? tr("Grabación interrumpida.", "Recording interrupted."))
                return
            }
            input.markAsFinished()
            if frames == 0 {
                writer.cancelWriting()
                onEnd?(
                    url,
                    writer.error?.localizedDescription
                        ?? tr(
                            "No se pudo grabar. Prueba H.264 o reduce el número de canales.",
                            "Recording failed. Try H.264 or fewer channels."))
                return
            }
            writer.finishWriting { [self] in
                lock.lock()
                let dropped = skipped
                lock.unlock()
                let message =
                    writer.status != .completed
                    ? (writer.error?.localizedDescription ?? "Could not finalize the MP4 file.") : failure
                onEnd?(
                    url,
                    message
                        ?? (dropped > 0
                            ? tr("Guardado con \(dropped) fotogramas perdidos", "Saved with \(dropped) dropped frames") + " · "
                                + url.lastPathComponent : nil))
            }
        }
    }
}


private final class SegmentWriter {
    let writer: AVAssetWriter
    let input: AVAssetWriterInput
    let adaptor: AVAssetWriterInputPixelBufferAdaptor

    init(url: URL, profile: RecordingProfile) throws {
        writer = try AVAssetWriter(outputURL: url, fileType: .mp4)
        let settings = profile.settings
        guard writer.canApply(outputSettings: settings, forMediaType: .video) else {
            throw NSError(
                domain: "FPVStudio", code: 2,
                userInfo: [
                    NSLocalizedDescriptionKey:
                        tr("Códec no disponible. Elige H.264.", "Codec unavailable. Select H.264.")
                ])
        }
        input = AVAssetWriterInput(mediaType: .video, outputSettings: settings)
        input.expectsMediaDataInRealTime = true
        adaptor = AVAssetWriterInputPixelBufferAdaptor(
            assetWriterInput: input,
            sourcePixelBufferAttributes: [
                kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA,
                kCVPixelBufferWidthKey as String: 1920, kCVPixelBufferHeightKey as String: 1080,
                kCVPixelBufferIOSurfacePropertiesKey as String: [:],
            ])
        guard writer.canAdd(input) else { throw CocoaError(.fileWriteUnknown) }
        writer.add(input)
        guard writer.startWriting() else { throw writer.error ?? CocoaError(.fileWriteUnknown) }
        writer.startSession(atSourceTime: .zero)
    }
}
