import Foundation
import MultiCore
import Network

/// Each session owns a serial queue and one interface-bound RTSP/TCP socket.
/// Goggles on different wireless networks commonly share the same IPv4 address.
final class WalksnailWiFi: @unchecked Sendable {
    private let queue = DispatchQueue(label: "studio.walksnail", qos: .userInitiated)
    private let endpoint: WalksnailEndpoint
    private let writer: FileHandle
    private let bitrate: (@Sendable (Double) -> Void)?
    private let failed: @Sendable (String) -> Void
    private let monitor = NWPathMonitor()
    private let parser: WalksnailRTSP
    private var connection: NWConnection?
    private var closed = false
    private var bytes = 0
    private var measured = ProcessInfo.processInfo.systemUptime
    private var lastVideo = ProcessInfo.processInfo.systemUptime

    init(endpoint: WalksnailEndpoint, writer: FileHandle, bitrate: (@Sendable (Double) -> Void)?,
         failed: @escaping @Sendable (String) -> Void) {
        self.endpoint = endpoint
        self.writer = writer
        self.bitrate = bitrate
        self.failed = failed
        parser = WalksnailRTSP(url: endpoint.url)
        _ = fcntl(writer.fileDescriptor, F_SETNOSIGPIPE, 1)
    }

    static func adapters(_ path: NWPath) -> [NWInterface] {
        path.availableInterfaces.filter { $0.type == .wifi || $0.type == .wiredEthernet }
    }

    func start() {
        queue.async { [self] in
            guard endpoint.isValid else { finish(tr("Dirección no válida.", "Invalid address.")); return }
            tick()
            #if DEBUG
            if endpoint.interface == "lo0" { connect(.tcp); return }
            #endif
            monitor.pathUpdateHandler = { [weak self] path in
                guard let self, !self.closed else { return }
                guard let adapter = Self.adapters(path).first(where: { $0.name == self.endpoint.interface }) else {
                    self.finish(tr("Conecta el adaptador seleccionado.", "Connect the selected adapter."))
                    return
                }
                guard self.connection == nil else { return }
                let params = NWParameters.tcp
                params.requiredInterface = adapter
                self.connect(params)
            }
            monitor.start(queue: queue)
        }
    }

    private func connect(_ parameters: NWParameters) {
        guard let port = NWEndpoint.Port(rawValue: endpoint.port) else { finish(hint); return }
        let socket = NWConnection(host: NWEndpoint.Host(endpoint.address), port: port, using: parameters)
        connection = socket
        socket.stateUpdateHandler = { [weak self] state in
            guard let self, !self.closed else { return }
            switch state {
            case .ready:
                self.send(self.parser.begin())
                self.read()
            case .failed, .cancelled: self.finish(self.hint)
            default: break
            }
        }
        socket.start(queue: queue)
    }

    private var hint: String {
        tr("Comprueba la red, activa Compartir y cierra otros visores.",
           "Check the network, enable sharing and close other viewers.")
    }

    private func tick() {
        guard !closed else { return }
        let now = ProcessInfo.processInfo.systemUptime
        guard now - lastVideo < 12 else { finish(hint); return }
        if let message = parser.keepAlive() { send(message) }
        if now > measured {
            bitrate?(Double(bytes) * 8 / (now - measured) / 1_000_000)
            measured = now
            bytes = 0
        }
        queue.asyncAfter(deadline: .now() + 1) { [weak self] in self?.tick() }
    }

    private func send(_ data: Data) {
        connection?.send(content: data, completion: .contentProcessed { [weak self] error in
            if let self, error != nil { self.finish(self.hint) }
        })
    }

    private func read() {
        connection?.receive(minimumIncompleteLength: 1, maximumLength: 65536) { [weak self] data, _, done, error in
            guard let self, !self.closed else { return }
            do {
                if let data {
                    for event in try self.parser.receive(data) {
                        switch event {
                        case .send(let request): self.send(request)
                        case .video(let frame):
                            try self.writer.write(contentsOf: frame)
                            self.lastVideo = ProcessInfo.processInfo.systemUptime
                            self.bytes += frame.count
                        }
                    }
                }
            } catch {
                self.finish((error as? LocalizedError)?.errorDescription ?? self.hint)
                return
            }
            if done || error != nil { self.finish(self.hint) } else { self.read() }
        }
    }

    func stop() { queue.async { [self] in finish(nil) } }

    private func finish(_ message: String?) {
        guard !closed else { return }
        closed = true
        monitor.cancel()
        if let socket = connection {
            socket.stateUpdateHandler = nil
            if let request = parser.teardown() {
                socket.send(content: request, completion: .contentProcessed { _ in socket.cancel() })
                queue.asyncAfter(deadline: .now() + 0.5) { socket.cancel() }
            } else {
                socket.cancel()
            }
            connection = nil
        }
        if let message { failed(message) }
        try? writer.close()
    }
}
