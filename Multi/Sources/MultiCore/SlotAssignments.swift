import Foundation

public struct WalksnailEndpoint: Codable, Hashable, Sendable {
    public let interface: String
    public let address: String
    public let port: UInt16

    public init(interface: String, address: String = "192.168.42.1", port: UInt16 = 554) {
        self.interface = interface
        self.address = address
        self.port = port
    }

    public var isValid: Bool {
        guard port > 0, !interface.isEmpty, address.count <= 15 else { return false }
        let bytes = address.split(separator: ".", omittingEmptySubsequences: false).compactMap { UInt8($0) }
        guard bytes.count == 4, bytes.map(String.init).joined(separator: ".") == address else { return false }
        #if DEBUG
        if interface == "lo0" && address == "127.0.0.1" { return true }
        #endif
        return bytes[0] == 10 || (bytes[0] == 172 && (16...31).contains(bytes[1]))
            || (bytes[0] == 192 && bytes[1] == 168)
    }

    public var url: String {
        "rtsp://" + address + (port == 554 ? "" : ":\(port)") + "/live.ch01"
    }
}

public enum InputSelection: Hashable, Sendable, Codable {
    case usb(UInt64)
    case capture(String)
    case walksnail(WalksnailEndpoint)
    case demo(Int)
    public var isWiFi: Bool { if case .walksnail = self { true } else { false } }
    public var multiOnly: Bool { isCapture || isWiFi }
    public var isCapture: Bool { if case .capture = self { true } else { false } }
    public var isDemo: Bool { if case .demo = self { true } else { false } }
}

/// A physical USB interface can belong to only one tile. Registry identities
/// expire on unplug: a replacement device at the same port is never claimed silently.
public struct SlotAssignments: Sendable {
    public static let capacity = 4
    public private(set) var sources: [InputSelection?] = Array(repeating: nil, count: capacity)
    public init() {}
    public enum AssignmentError: Error { case invalidSlot, duplicateDevice, invalidDemo, invalidCapture, invalidEndpoint }
    public mutating func assign(_ source: InputSelection?, to slot: Int) throws {
        guard sources.indices.contains(slot) else { throw AssignmentError.invalidSlot }
        if let source, !source.isDemo, !available(source, for: slot) {
            throw AssignmentError.duplicateDevice
        }
        if case .walksnail(let endpoint) = source, !endpoint.isValid { throw AssignmentError.invalidEndpoint }
        if case .capture(let id) = source, id.isEmpty { throw AssignmentError.invalidCapture }
        if case .demo(let number) = source, !(1...4).contains(number) { throw AssignmentError.invalidDemo }
        sources[slot] = source
    }
    public func available(_ source: InputSelection, for slot: Int) -> Bool {
        !sources.enumerated().contains { $0.offset != slot && $0.element == source }
    }
}
