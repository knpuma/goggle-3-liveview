import AppKit
import Combine
import GogglesUSBSupport
import MultiCore

enum BroadcastOverlay: Int, CaseIterable {
    case clean, names, details
    var title: String {
        switch self {
        case .clean: tr("Solo imagen", "Video only")
        case .names: tr("Solo nombres", "Names only")
        case .details: tr("Con datos", "With data")
        }
    }
}

struct DetectedDevice: Identifiable, Equatable {
    let id: UInt64
    let label: String
}

@MainActor
final class MultiModel: ObservableObject {
    let slots: [ViewerModel]
    private let preferences: UserDefaults
    @Published var output = OutputSelection.mosaic
    @Published var fullscreenPilot: Int?
    var outputChannel: Int? {
        if layout == .single { return channel }
        let single = fullscreenPilot != nil || spotlight
        return output.source(layout: single ? .single : .multi, channel: fullscreenPilot ?? channel)
    }
    @Published var outputOpen = false
    @Published var overlay = BroadcastOverlay.clean
    @Published var liveStats = false
    @Published var hiddenOutputPilots: Set<Int> = []
    func outputShowsData(for index: Int) -> Bool {
        if layout == .single { return liveStats && index == channel }
        guard overlay != .clean, slots.indices.contains(index), !hiddenOutputPilots.contains(index) else { return false }
        if let source = outputChannel { return index == source }
        return true
    }
    @Published private(set) var profiles: [PilotProfile]
    @Published var manualSources: Bool {
        didSet { preferences.set(manualSources, forKey: "manualPilotUSB") }
    }
    private(set) var mosaicMbps = 0
    var sessions: [PilotSession] {
        slots.flatMap { slot in
            var rows = slot.history
            if var current = slot.connection {
                current.pilot = slot.pilot
                rows.append(current)
            }
            return rows
        }.sorted { $0.started < $1.started }
    }

    func diskEstimate(available: Int64, profile: RecordingProfile = .current) -> DiskEstimate {
        var rates = slots.filter(\.recording).map(\.recordingMbps)
        if mosaicRecording { rates.append(mosaicMbps) }
        return DiskEstimate(available: available, rates: rates, fallback: profile.mbps)
    }

    // Spotlight only changes the Multi preview. OutputSelection and the MP4
    // compositor continue to see the same layout and the same four inputs.
    @Published var spotlight = false
    var thumbnails: [ViewerModel] {
        guard layout == .multi && spotlight else { return [] }
        return slots.filter { $0.id != channel }
    }

    @discardableResult
    func enterFromHome(_ mode: Layout) -> Bool {
        let ordered = ([slots[channel]] + slots.filter { $0.id != channel }).filter { $0.source?.multiOnly != true }
        if mode == .single && ordered.isEmpty {
            message = tr("Libera un canal en Multi para usar LiveView con las DJI.",
                         "Free a channel in Multi to use LiveView with DJI goggles.")
            return false
        }
        fullscreenPilot = nil
        if mode != layout { spotlight = false }
        layout = mode
        guard mode == .single else { scanCaptures(); return true }
        let preferred = ordered.first { $0.image != nil } ?? ordered.first { $0.running }
            ?? ordered.first { slot in
                if case .usb(let id) = slot.source { return devices.contains { $0.id == id } }
                return slot.source?.isDemo == true
            }
        channel = preferred?.id ?? ordered[0].id
        return true
    }

    // Reuse a USB assignment without moving another pilot's device or stopping a recording.
    func chooseLiveSource(_ source: InputSelection?) {
        guard layout == .single, source?.multiOnly != true, !slots[channel].running, !slots[channel].finalizingRecording else { return }
        if let source, let existing = slots.first(where: { $0.source == source }) {
            channel = existing.id
        } else {
            select(source, slot: channel)
        }
    }

    func switchPilot(_ index: Int) {
        guard layout == .multi, slots.indices.contains(index) else { return }
        spotlight = !spotlight || channel != index
        channel = index
    }

    @discardableResult
    func markLap(channel index: Int, at time: Double = ProcessInfo.processInfo.systemUptime, external: Bool = false) -> Bool
    {
        guard slots.indices.contains(index) else { return false }
        return slots[index].markLap(at: time, external: external)
    }

    func resetLaps() { slots.forEach { $0.resetLaps() } }

    func saveProfile(_ profile: PilotProfile) {
        guard profile.valid else { return }
        if let index = profiles.firstIndex(where: { $0.id == profile.id }) {
            profiles[index] = profile
        } else {
            profiles.append(profile)
        }
        preferences.set(try? JSONEncoder().encode(profiles), forKey: "pilotProfiles")
    }

    func removeProfile(_ id: UUID) {
        profiles.removeAll { $0.id == id }
        preferences.set(try? JSONEncoder().encode(profiles), forKey: "pilotProfiles")
    }

    var canApplyProfile: Bool { !finalizing && !slots.contains(where: \.running) }

    @discardableResult
    func applyProfile(_ profile: PilotProfile) -> Bool {
        guard canApplyProfile, profile.valid else { return false }
        // Never attach a pilot name to another person's USB stream. Require an
        // explicit choice after loading a roster, including on the next launch.
        manualSources = true
        for (slot, pilot) in zip(slots, profile.pilots) {
            select(nil, slot: slot.id)
            slot.name = pilot.name
            slot.color = pilot.color
            slot.status = tr("Selecciona la fuente del piloto", "Select the pilot's input")
        }
        return true
    }
    @Published private(set) var devices: [DetectedDevice] = []
    @Published private(set) var captures: [CaptureDevice] = []
    private var scanning = false
    var inputCount: Int { devices.count + captures.count + slots.filter { $0.source?.isWiFi == true }.count }
    func updateCaptures(_ values: [CaptureDevice]) {
        if captures != values { captures = values }
    }
    private func scanCaptures() {
        guard !scanning, layout == .multi else { return }
        scanning = true
        Task { [weak self] in
            let values = await Task.detached(priority: .utility) { CaptureDevice.discover() }.value
            self?.updateCaptures(values)
            self?.scanning = false
        }
    }
    @Published var message = ""
    @Published var layout = Layout.single
    @Published var channel = 0
    @Published private var openingSim = false
    @Published private var simActive = false
    private let simID = "io.github.knpuma.goggles3simview"
    var simRunning: Bool {
        openingSim || simActive
    }
    var canLaunchSim: Bool { !finalizing && !slots.contains { $0.running } }

    func openSimView() {
        guard !openingSim else { return }
        guard canLaunchSim else {
            message = tr(
                "Desconecta los canales y espera a que se guarden las grabaciones antes de abrir SimView.",
                "Disconnect all channels and wait for recordings to finish before opening SimView.")
            return
        }
        if let app = NSRunningApplication.runningApplications(withBundleIdentifier: simID).first {
            app.activate()
            return
        }
        let url = Bundle.main.bundleURL.appendingPathComponent(
            "Contents/Helpers/DJI Goggles 3 SimView.app")
        guard Bundle(url: url)?.bundleIdentifier == simID else {
            message = tr(
                "Falta SimView. Reinstala la aplicación completa.",
                "SimView is missing. Reinstall the complete app.")
            return
        }
        openingSim = true
        Task {
            defer { openingSim = false }
            do { _ = try await NSWorkspace.shared.openApplication(at: url, configuration: .init()) } catch {
                message = error.localizedDescription
            }
        }
    }

    func openFolder() {
        do { NSWorkspace.shared.open(try Media.directory()) } catch {
            message = error.localizedDescription
        }
    }
    @Published var mosaicRecording = false
    @Published var mosaicFinalizing = false
    @Published var mosaicMessage = ""
    private let mosaic = MosaicRecorder()
    init(preferences: UserDefaults = .standard) {
        self.preferences = preferences
        manualSources = preferences.bool(forKey: "manualPilotUSB")
        slots = (0..<4).map { ViewerModel(id: $0, preferences: preferences) }
        profiles =
            (try? JSONDecoder().decode(
                [PilotProfile].self, from: preferences.data(forKey: "pilotProfiles") ?? Data()))?
            .filter(\.valid) ?? []
        slots.forEach { $0.mosaic = mosaic }
    }
    private var assignments = SlotAssignments()
    private var timer: Timer?

    func begin() {
        guard timer == nil else { return }
        refresh()
        timer = Timer.scheduledTimer(withTimeInterval: 2, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.refresh() }
        }
    }
    func refresh() {
        let active = !NSRunningApplication.runningApplications(withBundleIdentifier: simID).isEmpty
        if active != simActive { simActive = active }
        let detected: [DetectedDevice] = USBInventory.devices().filter {
            $0.vendorID == 0x2CA3 && $0.productID == 0x0020
        }
        .compactMap { device in
            guard
                let interface = device.interfaces.first(where: { $0.number == 1 && $0.registryID != nil }),
                let id = interface.registryID
            else { return nil }
            return DetectedDevice(
                id: id, label: "USB · \(String(device.locationID ?? 0, radix: 16).uppercased())")
        }.sorted { $0.id < $1.id }
        updateDevices(detected)
        scanCaptures()
        if mosaicRecording && !slots.contains(where: { $0.running || $0.onFinalized != nil }) {
            toggleMosaicRecording()
        }
    }

    func updateDevices(_ detected: [DetectedDevice]) {
        guard devices != detected else { return }
        let previousIDs = Set(devices.map(\.id))
        devices = detected
        guard !manualSources else { return }
        // A replugged unit gets a new identity. Leave it selectable in its old
        // tile instead of auto-reserving it in another pilot's empty tile.
        for slot in slots {
            if case .usb(let id) = slot.source, !detected.contains(where: { $0.id == id }) {
                return
            }
        }
        // Never reassign a stale selection to a new physical device automatically.
        // Auto-assign only newly detected devices. Explicitly releasing a source
        // must keep it available instead of reclaiming it at the next refresh.
        for device in devices
        where !previousIDs.contains(device.id) && !assignments.sources.contains(.usb(device.id)) {
            if let slot = slots.first(where: {
                $0.source == nil && !$0.running && !$0.finalizingRecording
            }) {
                select(.usb(device.id), slot: slot.id)
            }
        }
    }
    func select(_ source: InputSelection?, slot: Int) {
        guard layout == .multi || source?.multiOnly != true,
              slots.indices.contains(slot), !slots[slot].running, !slots[slot].finalizingRecording
        else { return }
        do {
            try assignments.assign(source, to: slot)
            slots[slot].source = source
            slots[slot].clearLostSignal()
            slots[slot].status = ""
            objectWillChange.send()
        } catch {
            message = tr(
                "Esa fuente ya está asignada.", "Each input can only be assigned to one channel.")
        }
    }
    enum RouterIssue: Error {
        case invalidRange, occupied(Int), duplicate(Int)

        var hint: String {
            switch self {
            case .invalidRange:
                tr("Revisa la IPv4 privada y el rango de puertos.", "Check the private IPv4 address and port range.")
            case .occupied(let n):
                tr("Libera el canal \(n) o elige menos pilotos.", "Free channel \(n) or select fewer pilots.")
            case .duplicate(let port):
                tr("El puerto \(port) ya está asignado en esta conexión.", "Port \(port) is already assigned on this connection.")
            }
        }
    }

    // Validate a copy so a collision in the last channel leaves every pilot untouched.
    func routerPlan(_ first: WalksnailEndpoint, from index: Int, count: Int) -> Result<SlotAssignments, RouterIssue> {
        guard layout == .multi, first.isValid, (2...SlotAssignments.capacity).contains(count),
              slots.indices.contains(index), index + count <= slots.count,
              Int(first.port) + count - 1 <= Int(UInt16.max) else { return .failure(.invalidRange) }
        var plan = assignments
        for offset in 0..<count {
            let channel = slots[index + offset]
            guard channel.source == nil, !channel.running, !channel.recording, !channel.finalizingRecording else {
                return .failure(.occupied(channel.id + 1))
            }
            let port = first.port + UInt16(offset)
            let endpoint = WalksnailEndpoint(interface: first.interface, address: first.address, port: port)
            do { try plan.assign(.walksnail(endpoint), to: channel.id) }
            catch { return .failure(.duplicate(Int(port))) }
        }
        return .success(plan)
    }

    @discardableResult
    func assignRouter(_ first: WalksnailEndpoint, from index: Int, count: Int) -> Bool {
        guard case .success(let plan) = routerPlan(first, from: index, count: count) else { return false }
        assignments = plan
        for channel in slots[index..<(index + count)] {
            channel.source = plan.sources[channel.id]
            channel.clearLostSignal()
            channel.status = ""
        }
        objectWillChange.send()
        return true
    }

    func available(_ source: InputSelection, slot: Int) -> Bool {
        assignments.available(source, for: slot)
    }
    func reconnect(_ slot: ViewerModel) {
        guard let original = slot.source, !slot.finalizingRecording else { return }
        let resume = slot.recording
        slot.stop()
        let connect = { [weak self, weak slot] in
            guard let self, let slot, slot.source == original else { return }
            self.start(slot, resumeRecording: resume)
        }
        if slot.finalizingRecording { slot.onFinalized = connect } else { connect() }
    }
    func start(_ slot: ViewerModel, resumeRecording: Bool = false) {
        guard slot.source != nil, layout == .multi || slot.source?.multiOnly != true else { return }
        guard !openingSim, NSRunningApplication.runningApplications(withBundleIdentifier: simID).isEmpty
        else {
            message = tr(
                "Cierra SimView para recibir vídeo.", "Quit SimView to receive video.")
            return
        }
        if case .usb(let id) = slot.source, !devices.contains(where: { $0.id == id }) {
            slot.status = tr("Vuelve a seleccionar el USB.", "Select the USB port again.")
            return
        }
        if case .capture(let id) = slot.source {
            guard layout == .multi, captures.contains(where: { $0.id == id }) else {
                slot.status = tr("Selecciona una capturadora conectada.", "Select a connected capture device.")
                return
            }
        }
        slot.start(resumeRecording: resumeRecording)
    }
    func startAll() { for slot in slots where !slot.running { start(slot) } }
    func stopAll() {
        if mosaicRecording { toggleMosaicRecording() }
        slots.forEach { $0.stop() }
    }
    func toggleMosaicRecording() {
        guard !mosaicFinalizing else { return }
        if mosaicRecording {
            mosaicRecording = false
            mosaicFinalizing = true
            mosaicMessage = tr("Guardando mosaico…", "Saving mosaic…")
            mosaic.stop()
            return
        }
        guard slots.contains(where: { $0.image != nil }) else {
            message = tr(
                "Conecta al menos un canal para grabar el mosaico.",
                "Connect at least one channel to record the mosaic.")
            return
        }
        do {
            let directory = try Media.directory()
            let stamp = DateFormatter()
            stamp.dateFormat = "yyyy-MM-dd_HH-mm-ss"
            let url = directory.appendingPathComponent(
                "MOSAIC_\(stamp.string(from: Date()))_\(UUID().uuidString.prefix(8)).mp4")
            try mosaic.start(url: url) { [weak self] url, error in
                Task { @MainActor in
                    if self?.mosaicRecording == true { self?.mosaic.stop() }
                    self?.mosaicRecording = false
                    self?.mosaicFinalizing = false
                    self?.mosaicMessage =
                        error ?? tr("Mosaico guardado", "Mosaic saved") + " · \(url.lastPathComponent)"
                }
            }
            mosaicRecording = true
            mosaicMbps = RecordingProfile.current.mbps
            mosaicMessage =
                "REC 2×2 · \(RecordingProfile.current.codec.rawValue) · 1920×1080 · \(url.lastPathComponent)"
        } catch { mosaicMessage = error.localizedDescription }
    }
    #if DEBUG
        func addDemos() {
            for slot in slots where slot.source == nil && !slot.running && !slot.finalizingRecording {
                select(.demo(slot.id + 1), slot: slot.id)
                start(slot)
            }

        }
        func clearDemos() {
            for slot in slots where slot.source?.isDemo == true {
                slot.stop()
                if !slot.finalizingRecording { select(nil, slot: slot.id) }
            }
        }
    #endif
    var finalizing: Bool {
        mosaicRecording || mosaicFinalizing
            || slots.contains {
                $0.recording || $0.finalizingRecording || $0.savingReplay || $0.savingSnapshot
            }
    }
}
