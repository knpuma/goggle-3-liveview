import CoreGraphics
import CoreText
import Foundation
#if FPV_RUST
import StudioPixels
#endif

/// Composite independent latest frames, not a screen capture. Fullscreen and
/// window visibility never change the 2x2 recorded layout. Missing/stale feeds
/// become black rather than presenting an old frame as current.
final class MosaicRecorder: @unchecked Sendable {
    private struct Feed {
        var token = UUID()
        var image: CGImage?
        var storage: CFData?
        var updated = 0.0
        var demo = false
        var input = "USB"
    }
    private let lock = NSLock()
    private var feeds = Array(repeating: Feed(), count: 4)
    private let queue = DispatchQueue(label: "org.goggles3mac.multi.mosaic", qos: .userInitiated)
    private var channelLabel = "CHANNEL"
    private var offlineLabel = "NO SIGNAL"
    private var titles = [String: CTLine]()
    private var recorder: VideoRecorder?
    private var timer: DispatchSourceTimer?
    func reset(_ index: Int, token: UUID, demo: Bool, input: String = "USB") {
        lock.lock()
        defer { lock.unlock() }
        feeds[index] = Feed(token: token, image: nil, updated: 0, demo: demo, input: input)
    }
    func update(_ index: Int, token: UUID, image: CGImage, storage: CFData?) {
        lock.lock()
        defer { lock.unlock() }
        guard feeds[index].token == token else { return }
        feeds[index].image = image
        feeds[index].storage = storage
        feeds[index].updated = ProcessInfo.processInfo.systemUptime
    }
    func start(url: URL, onEnd: @escaping @Sendable (URL, String?) -> Void) throws {
        let recording = try VideoRecorder(url: url)
        recording.onEnd = onEnd
        queue.sync {
            channelLabel = tr("CANAL", "CHANNEL")
            offlineLabel = tr("SIN IMAGEN", "NO SIGNAL")
            recorder = recording
            let timer = DispatchSource.makeTimerSource(queue: queue)
            timer.schedule(deadline: .now(), repeating: .nanoseconds(1_000_000_000 / 30), leeway: .milliseconds(3))
            timer.setEventHandler { [weak self] in self?.render() }
            self.timer = timer
            timer.resume()
        }
    }
    func stop() {
        queue.async { [self] in
            timer?.cancel()
            timer = nil
            recorder?.finish()
            recorder = nil
            titles.removeAll()
        }
    }
    private func title(_ text: String) -> CTLine {
        if let line = titles[text] { return line }
        let line = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: [
            NSAttributedString.Key(kCTFontAttributeName as String): CTFontCreateWithName("Helvetica" as CFString, 18, nil),
            NSAttributedString.Key(kCTForegroundColorAttributeName as String): CGColor(gray: 1, alpha: 1)
        ]))
        titles[text] = line
        return line
    }

    // The decoder and CGImage share immutable BGRA storage until the snapshot is released.
    struct Snapshot: @unchecked Sendable {
        let tiles: [(image: CGImage?, storage: CFData?, title: CTLine)]

        func writeTile(_ storage: CFData?, index: Int, context: CGContext) -> Bool {
            #if FPV_RUST
            guard let storage, context.width == 1920, context.height == 1080,
                  context.bitsPerPixel == 32, context.bitmapInfo.rawValue == CameraFrame.flags,
                  let dst = context.data else { return false }
            return fpv_tile(CFDataGetBytePtr(storage), CFDataGetLength(storage),
                            dst.assumingMemoryBound(to: UInt8.self), context.bytesPerRow * context.height,
                            context.bytesPerRow, UInt32(index), 1) == 1
            #else
            return false
            #endif
        }

        func draw(in context: CGContext) {
            // Bilinear sampling uses all four source pixels for a 2:1 reduction.
            context.interpolationQuality = .low
            let black = CGColor(gray: 0, alpha: 1)
            let shade = CGColor(gray: 0, alpha: 0.75)
            for (index, tile) in tiles.enumerated() {
                let x = CGFloat(index % 2) * 960
                let y = CGFloat(1 - index / 2) * 540
                let bounds = CGRect(x: x, y: y, width: 960, height: 540)
                if let image = tile.image {
                    // UVC frames can have arbitrary stride and pixel aspect ratio.
                    // Keep the aspect-fit renderer for those and for non-HD inputs.
                    if image.width != 1920 || image.height != 1080 ||
                        !writeTile(tile.storage, index: index, context: context) {
                        let rect = CameraFrame.fit(image, in: bounds)
                        if rect != bounds {
                            context.setFillColor(black)
                            context.fill(bounds)
                        }
                        context.draw(image, in: rect)
                    }
                } else {
                    context.setFillColor(black)
                    context.fill(bounds)
                }
                context.setFillColor(shade)
                context.fill(CGRect(x: x, y: y + 506, width: 960, height: 34))
                context.textPosition = CGPoint(x: x + 12, y: y + 516)
                CTLineDraw(tile.title, context)
            }
        }
    }

    private func render() {
        guard let recorder else { return }
        let snapshot = lock.withLock { feeds }
        let now = ProcessInfo.processInfo.systemUptime
        let tiles = snapshot.enumerated().map { index, feed in
            let image = now - feed.updated < 3 ? feed.image : nil
            let status = image == nil ? offlineLabel : (feed.demo ? "DEMO · NOT USB" : feed.input)
            return (image, image == nil ? nil : feed.storage, title("\(channelLabel) \(index + 1) · \(status)"))
        }
        recorder.appendMosaic(Snapshot(tiles: tiles), capturedAt: now)
    }
}
