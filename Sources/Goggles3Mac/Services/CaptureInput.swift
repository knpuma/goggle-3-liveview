@preconcurrency import AVFoundation
import CoreGraphics
import Foundation

struct CaptureDevice: Identifiable, Equatable, Sendable {
    let id: String
    let label: String

    static func discover() -> [CaptureDevice] {
        let discovery = AVCaptureDevice.DiscoverySession(deviceTypes: [.external], mediaType: .video, position: .unspecified)
        return labels(discovery.devices.filter { $0.isConnected && !$0.isContinuityCamera }.map { ($0.uniqueID, $0.localizedName) })
    }

    // Identical dongles often share the same product name. Assign a short, stable
    // display code, but always use the full system identifier to open a device.
    static func labels(_ inputs: [(String, String)]) -> [CaptureDevice] {
        var seen = Set<String>()
        var labels = Set<String>()
        return inputs.sorted { $0.0 < $1.0 }.compactMap { id, name in
            guard !id.isEmpty, seen.insert(id).inserted else { return nil }
            let hash = id.utf8.reduce(UInt32(2166136261)) { ($0 ^ UInt32($1)) &* 16777619 }
            let code = String(format: "%05X", hash & 0xFFFFF)
            var key = code
            var suffix = 1
            while !labels.insert(key).inserted { suffix += 1; key = "\(code)-\(suffix)" }
            return Self(id: id, label: "UVC \(key) · \(name)")
        }
    }
}

enum CameraFrame {
    static func displayWidth(width: Int, height: Int, presentation: CGSize) -> Int {
        if presentation.width > 0, presentation.height > 0 {
            let adjusted = presentation.width * CGFloat(height) / presentation.height
            if adjusted.isFinite, adjusted >= 1, adjusted <= 8192, abs(adjusted - CGFloat(width)) > 1 {
                return Int(adjusted.rounded())
            }
        }
        // Some CVBS capture devices omit the pixel aspect ratio for PAL/NTSC.
        if [704, 720].contains(width), [480, 576].contains(height) { return height * 4 / 3 }
        return width
    }

    static func fit(_ image: CGImage, in rect: CGRect) -> CGRect {
        let factor = min(rect.width / CGFloat(image.width), rect.height / CGFloat(image.height))
        let w = CGFloat(image.width) * factor, h = CGFloat(image.height) * factor
        return CGRect(x: rect.midX - w / 2, y: rect.midY - h / 2, width: w, height: h)
    }

    static let flags = CGImageAlphaInfo.noneSkipFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
    static let rgb = CGColorSpaceCreateDeviceRGB()

    static func image(_ pixel: CVPixelBuffer, presentation: CGSize) -> CGImage? {
        guard CVPixelBufferGetPixelFormatType(pixel) == kCVPixelFormatType_32BGRA,
              CVPixelBufferLockBaseAddress(pixel, .readOnly) == kCVReturnSuccess else { return nil }
        defer { CVPixelBufferUnlockBaseAddress(pixel, .readOnly) }
        let width = CVPixelBufferGetWidth(pixel), height = CVPixelBufferGetHeight(pixel)
        let stride = CVPixelBufferGetBytesPerRow(pixel)
        guard let base = CVPixelBufferGetBaseAddress(pixel), stride >= width * 4,
              let provider = CGDataProvider(data: Data(bytes: base, count: stride * height) as CFData),
              let image = CGImage(width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32,
                    bytesPerRow: stride, space: rgb, bitmapInfo: CGBitmapInfo(rawValue: flags),
                    provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent) else { return nil }
        let corrected = displayWidth(width: width, height: height, presentation: presentation)
        if corrected == width { return image }
        guard let context = CGContext(data: nil, width: corrected, height: height, bitsPerComponent: 8,
                bytesPerRow: 0, space: rgb, bitmapInfo: flags) else { return nil }
        context.draw(image, in: CGRect(x: 0, y: 0, width: corrected, height: height))
        return context.makeImage()
    }
}

protocol CaptureSource: AnyObject, Sendable {
    func start(id: String, frame: @escaping @Sendable (CGImage) -> Void, failed: @escaping @Sendable (String) -> Void)
    func stop()
}

/// An independent session per capture device keeps slow inputs off the UI and
/// other pilots' queues. Permission is requested only on an explicit connection.
final class CaptureInput: NSObject, CaptureSource, AVCaptureVideoDataOutputSampleBufferDelegate, @unchecked Sendable {
    private let queue = DispatchQueue(label: "studio.uvc.session", qos: .userInitiated)
    private let session = AVCaptureSession()
    private let output = AVCaptureVideoDataOutput()
    private var observers: [NSObjectProtocol] = []
    private var closed = false
    private var deliver: (@Sendable (CGImage) -> Void)?
    private var failure: (@Sendable (String) -> Void)?

    func start(id: String, frame: @escaping @Sendable (CGImage) -> Void, failed: @escaping @Sendable (String) -> Void) {
        let open: @Sendable (Bool) -> Void = { [weak self] allowed in
            self?.queue.async { [weak self] in
                guard let self, !self.closed else { return }
                self.deliver = frame
                self.failure = failed
                guard allowed else {
                    self.close(tr("Permite Cámara en Privacidad y seguridad de macOS.", "Allow Camera in macOS Privacy & Security."))
                    return
                }
                self.connect(id)
            }
        }
        switch AVCaptureDevice.authorizationStatus(for: .video) {
        case .authorized: open(true)
        case .notDetermined: AVCaptureDevice.requestAccess(for: .video, completionHandler: open)
        default: open(false)
        }
    }

    private func connect(_ id: String) {
        let unavailable = tr("Capturadora no disponible. Revisa el USB y las demás aplicaciones.",
                             "Capture device unavailable. Check USB and other apps.")
        guard let camera = AVCaptureDevice(uniqueID: id), camera.deviceType == .external,
              !camera.isContinuityCamera, camera.isConnected else { close(unavailable); return }
        do {
            let input = try AVCaptureDeviceInput(device: camera)
            guard session.canAddInput(input) else { close(unavailable); return }
            session.addInput(input)
            if session.canSetSessionPreset(.hd1280x720) { session.sessionPreset = .hd1280x720 }
            else if session.canSetSessionPreset(.high) { session.sessionPreset = .high }
            guard session.canAddOutput(output) else { close(unavailable); return }
            session.addOutput(output)
            guard output.availableVideoPixelFormatTypes.contains(kCVPixelFormatType_32BGRA) else {
                close(tr("Formato de captura incompatible.", "Unsupported capture format.")); return
            }
            output.videoSettings = [kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA]
            output.alwaysDiscardsLateVideoFrames = true
            output.setSampleBufferDelegate(self, queue: queue)
            observe(AVCaptureDevice.wasDisconnectedNotification, object: camera,
                    message: tr("Capturadora desconectada.", "Capture device disconnected."))
            observe(AVCaptureSession.runtimeErrorNotification, object: session, message: unavailable)
            session.startRunning()
            if !session.isRunning { close(unavailable) }
        } catch { close(error.localizedDescription) }
    }

    private func observe(_ event: Notification.Name, object: AnyObject, message: String) {
        observers.append(NotificationCenter.default.addObserver(forName: event, object: object, queue: nil) { [weak self] _ in
            self?.queue.async { [weak self] in self?.close(message) }
        })
    }

    func captureOutput(_ output: AVCaptureOutput, didOutput sample: CMSampleBuffer, from connection: AVCaptureConnection) {
        guard !closed, let pixel = CMSampleBufferGetImageBuffer(sample),
              let format = CMSampleBufferGetFormatDescription(sample) else { return }
        let size = CMVideoFormatDescriptionGetPresentationDimensions(format, usePixelAspectRatio: true, useCleanAperture: false)
        if let image = CameraFrame.image(pixel, presentation: size) { deliver?(image) }
    }

    func stop() { queue.async { self.close(nil) } }
    private func close(_ message: String?) {
        guard !closed else { return }
        closed = true
        for observer in observers { NotificationCenter.default.removeObserver(observer) }
        observers.removeAll()
        output.setSampleBufferDelegate(nil, queue: nil)
        if session.isRunning { session.stopRunning() }
        for input in session.inputs { session.removeInput(input) }
        deliver = nil
        if let message { failure?(message) }
        failure = nil
    }
}
