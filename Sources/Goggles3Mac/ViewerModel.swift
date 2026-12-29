import AppKit
import Combine
import Foundation
import MultiCore

@MainActor
final class ViewerModel: ObservableObject, Identifiable {
    let id: Int
    private let preferences: UserDefaults
    @Published var name: String { didSet { preferences.set(name, forKey: "pilot-\(id)") } }
    @Published var color: PilotColor {
        didSet { preferences.set(color.rawValue, forKey: "pilot-color-\(id)") }
    }
    var displayName: String {
        let cleaned = name.trimmingCharacters(in: .whitespacesAndNewlines)
        return cleaned.isEmpty ? tr("Piloto", "Pilot") + " \(id + 1)" : cleaned
    }
    var pilot: Pilot { Pilot(name: name, color: color) }
    @Published var source: InputSelection?
    var mosaic: MosaicRecorder?
    init(id: Int, preferences: UserDefaults = .standard) {
        self.id = id
        self.preferences = preferences
        name = preferences.string(forKey: "pilot-\(id)") ?? tr("Piloto", "Pilot") + " \(id + 1)"
        color =
            PilotColor(rawValue: preferences.string(forKey: "pilot-color-\(id)") ?? "")
            ?? PilotColor.allCases[id % 4]
    }
    @Published var running = false
    let frameStore = VideoFrameStore()
    var image: CGImage? {
        get { frameStore.image }
        set { frameStore.image = newValue }
    }
    @Published var status = ""
    @Published var fps = 0
    @Published var presentedFPS = 0
    @Published var bitrate = 0.0
    @Published var log = ""
    @Published var recording = false
    @Published var finalizingRecording = false
    @Published var recordingMessage = ""
    @Published var snapshotMessage = ""
    @Published var savingSnapshot = false
    @Published var recordingStarted = Date()
    private(set) var recordingMbps = 0
    @Published private(set) var savingReplay = false
    @Published private(set) var staleSeconds: Int?
    @Published private(set) var lostSignalAt: Double?
    func clearLostSignal() { lostSignalAt = nil }
    @Published private(set) var lastLap = ""
    private(set) var connection: PilotSession?
    private(set) var history = [PilotSession]()
    var replayEnabled: Bool { stream?.replayEnabled == true }
    var onFinalized: (() -> Void)?
    private var autoRecordPending = false

    @discardableResult
    func markLap(at time: Double = ProcessInfo.processInfo.systemUptime, external: Bool = false) -> Bool {
        guard let meter = connection?.meter, meter.lap(at: time, external: external) else { return false }
        let laps = meter.read().laps
        if let duration = laps.last {
            lastLap =
                tr("Vuelta \(laps.count)", "Lap \(laps.count)") + String(format: " · %.3f s", duration)
        } else {
            lastLap = tr("Cronómetro iniciado", "Timer started")
        }
        return true
    }

    func resetLaps() {
        connection?.meter.resetLaps()
        lastLap = ""
    }

    func saveReplay() {
        guard let stream, stream.replayEnabled, !savingReplay else { return }
        savingReplay = true
        snapshotMessage = tr("Guardando repetición…", "Saving replay…")
        Task {
            defer { savingReplay = false }
            do {
                let url = try await stream.saveReplay(channel: id + 1)
                snapshotMessage = tr("Repetición guardada", "Replay saved") + " · " + url.lastPathComponent
            } catch { snapshotMessage = error.localizedDescription }
        }
    }

    private func archive(unexpected: Bool = false) {
        guard var current = connection else { return }
        current.pilot = pilot
        current.meter.finish(unexpected: unexpected)
        history.append(current)
        connection = nil
        lastLap = ""
    }

    func checkSignal(at now: Double = ProcessInfo.processInfo.systemUptime) {
        guard let session = connection, running else { return }
        let last = session.meter.read(at: now).last
        guard now - (last ?? connectedAt) >= SessionMeter.threshold else { return }
        if let last { staleSeconds = Int(now - last) }
        status = source?.isWiFi == true
            ? tr("Comprueba la red y Compartir en las Goggles X.", "Check the network and sharing on Goggles X.")
            : source?.isCapture == true
            ? tr("Comprueba la capturadora y la señal de entrada.", "Check the capture device and its input.")
            : tr("Comprueba LiveView en las gafas", "Check LiveView on the goggles")
        image = nil
        fps = 0
        presentedFPS = 0
        bitrate = 0
    }

    func snapshot() {
        guard let image, !savingSnapshot else { return }
        savingSnapshot = true
        let channel = id + 1
        Task {
            defer { savingSnapshot = false }
            do {
                let url = try await Media.save(image, channel: channel)
                snapshotMessage = tr("Captura guardada", "Snapshot saved") + " · " + url.lastPathComponent
            } catch { snapshotMessage = error.localizedDescription }
        }
    }

    private var stream: USBVideoStream?
    private var generation = UUID()
    private var frames = 0
    private var lastStats = Date()
    private var connectedAt = 0.0
    private var watchdog: Timer?
    private var recordingURL: URL?

    func start(resumeRecording: Bool = false, capture: (any CaptureSource)? = nil) {
        guard let source, !running, !finalizingRecording else { return }
        stop()
        let token = generation
        autoRecordPending = resumeRecording || preferences.bool(forKey: "autoRecord")
        mosaic?.reset(id, token: token, demo: source.isDemo, input: source.isWiFi ? "Wi-Fi" : source.isCapture ? "UVC" : "USB")
        running = true
        status = tr("Conectando…", "Connecting…")
        log = ""
        image = nil
        frames = 0
        lastStats = Date()
        connectedAt = ProcessInfo.processInfo.systemUptime
        let segment = PilotSession(channel: id, pilot: pilot, demo: source.isDemo)
        connection = segment
        lastLap = ""
        let meter = segment.meter
        watchdog = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            Task { @MainActor in
                guard let self, self.generation == token, self.running else { return }
                self.checkSignal()
            }
        }
        let session = USBVideoStream(source: source, instantReplay: preferences.bool(forKey: "instantReplay"), capture: capture)
        let delivery = LatestFrame<CGImage>()
        let mosaic = self.mosaic
        let channel = id
        session.onFrame = { [weak self] frame, storage in
            mosaic?.update(channel, token: token, image: frame, storage: storage)
            let send = delivery.offer(frame)
            meter.frame(omitted: !send)
            guard send else { return }
            Task { @MainActor in
                guard let newest = delivery.take() else { return }
                guard let self, self.generation == token else { return }
                self.image = newest
                if self.staleSeconds != nil { self.staleSeconds = nil }
                if self.autoRecordPending {
                    self.autoRecordPending = false
                    self.toggleRecording()
                }
                let state = source.isDemo ? "DEMO" : source.isWiFi ? "LIVE · Wi-Fi" : source.isCapture ? "LIVE · UVC" : "LIVE · USB"
                if self.status != state { self.status = state }
                self.frames += 1
                let elapsed = Date().timeIntervalSince(self.lastStats)
                if elapsed >= 1 {
                    self.presentedFPS = Int((Double(self.frames) / elapsed).rounded())
                    self.frames = 0
                    self.lastStats = Date()
                }
            }
        }
        session.onRecordingDrop = { meter.recordingDrop() }
        session.onLog = { [weak self] text in
            Task { @MainActor in
                guard let self, self.generation == token else { return }
                self.log = String((self.log + text).suffix(10000))
            }
        }
        session.onBitrate = { [weak self] rate in
            Task { @MainActor in
                guard let self, self.generation == token else { return }
                self.bitrate = rate
            }
        }
        session.onDecodedFPS = { [weak self] rate in
            Task { @MainActor in
                guard let self, self.generation == token else { return }
                self.fps = rate
            }
        }
        session.onEnd = { [weak self] message in
            Task { @MainActor in
                guard let self, self.generation == token else { return }
                self.generation = UUID()
                self.lostSignalAt = meter.read().last
                self.archive(unexpected: true)
                self.status = message
                self.running = false
                self.staleSeconds = nil
                self.stream = nil
                if self.recording {
                    self.recording = false
                    self.finalizingRecording = true
                }
                self.image = nil
                self.fps = 0
                self.bitrate = 0
                self.mosaic?.reset(self.id, token: UUID(), demo: source.isDemo)
                self.watchdog?.invalidate()
                self.watchdog = nil
            }
        }
        session.onRecordingEnd = { [weak self] url, error in
            Task { @MainActor in
                guard let self, self.recordingURL == url else { return }
                if self.recording { self.stream?.stopRecording() }
                self.recordingURL = nil
                self.recording = false
                self.finalizingRecording = false
                self.recordingMessage = error ?? tr("Guardado", "Saved") + " · \(url.lastPathComponent)"
                let restart = self.onFinalized
                self.onFinalized = nil
                restart?()
            }
        }
        stream = session
        do { try session.start() } catch {
            stop()
            status = error.localizedDescription
            log += error.localizedDescription
        }
    }

    func stop() {
        onFinalized = nil
        archive()
        clearLostSignal()
        staleSeconds = nil
        generation = UUID()
        mosaic?.reset(id, token: generation, demo: source?.isDemo == true)
        watchdog?.invalidate()
        watchdog = nil
        if recording {
            recording = false
            finalizingRecording = true
            recordingMessage = tr("Guardando MP4…", "Saving MP4…")
        }
        stream?.stop()
        stream = nil
        running = false
        image = nil
        status = tr("Desconectado", "Disconnected")
        fps = 0
        bitrate = 0
        presentedFPS = 0
    }

    func toggleRecording() {
        guard let stream, recording || image != nil, !finalizingRecording else { return }
        if recording {
            recording = false
            finalizingRecording = true
            recordingMessage = tr("Guardando MP4…", "Saving MP4…")
            stream.stopRecording()
        } else {
            do {
                let movies = try Media.directory()
                let stamp = DateFormatter()
                stamp.dateFormat = "yyyy-MM-dd_HH-mm-ss"
                let mode = source?.isDemo == true ? "DEMO" : source?.isWiFi == true ? "WIFI" : source?.isCapture == true ? "UVC" : "USB"
                let url = movies.appendingPathComponent(
                    "\(mode)_Channel-\(id + 1)_\(stamp.string(from: Date()))_\(UUID().uuidString.prefix(8)).mp4"
                )
                try stream.startRecording(to: url)
                recordingMbps = RecordingProfile.current.mbps
                recordingURL = url
                recordingStarted = Date()
                recording = true
                recordingMessage =
                    "REC · \(RecordingProfile.current.codec.rawValue) · \(url.lastPathComponent)"
            } catch { recordingMessage = error.localizedDescription }
        }
    }
}
