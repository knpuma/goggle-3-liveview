import Foundation

/// Per-pilot Annex B cache. The decoder still receives the original bytes.
/// Retain complete slices and their keyframe headers, never decoded images.
final class InstantReplay: @unchecked Sendable {
    private struct Slice {
        let captured: TimeInterval
        let payload: Data
        let first: Bool
        let sps: Data?
        let pps: Data?
        var size: Int { payload.count + (sps?.count ?? 0) + (pps?.count ?? 0) }
    }

    private let lock = NSLock()
    private let maxBytes: Int
    private var slices = [Slice?]()
    private var head = 0
    private var retained = 0
    private var pending = Data()
    private var sps: Data?
    private var pps: Data?
    private var inUnit = false
    private var zeros = 0
    private var started: TimeInterval = 0
    private var saving = false

    init(maxBytes: Int = 61 * 1024 * 1024) { self.maxBytes = maxBytes }

    func append(_ bytes: Data, now: TimeInterval = ProcessInfo.processInfo.systemUptime) {
        lock.withLock {
            bytes.withUnsafeBytes { raw in
                let buffer = raw.bindMemory(to: UInt8.self)
                var segment = 0
                var zeroCount = zeros
                for i in buffer.indices {
                    if buffer[i] == 1 && zeroCount >= 2 {
                        appendPart(buffer[segment..<i])
                        if inUnit { completeUnit() }
                        pending = Data([0, 0, 0, 1])
                        started = now
                        inUnit = true
                        segment = i + 1
                    }
                    zeroCount = buffer[i] == 0 ? min(3, zeroCount + 1) : 0
                }
                zeros = zeroCount
                appendPart(buffer[segment...])
            }
            trim(now)
        }
    }

    private func appendPart(_ bytes: SliceView) {
        // Missing or malformed start codes must not grow the cache.
        if pending.count + bytes.count > 2 * 1024 * 1024 { inUnit = false }
        if inUnit { pending.append(contentsOf: bytes) }
    }
    private typealias SliceView = Swift.Slice<UnsafeBufferPointer<UInt8>>

    private func completeUnit() {
        while pending.last == 0 { pending.removeLast() }
        guard pending.count >= 6, pending[4] & 128 == 0 else { return }
        let kind = pending[4] & 31
        if kind == 7 { sps = pending.count <= 4096 ? pending : nil; return }
        if kind == 8 { pps = pending.count <= 4096 ? pending : nil; return }
        guard kind == 1 || kind == 5 else { return }
        let first = pending[5] & 128 != 0 // first_mb_in_slice == 0 (Exp-Golomb)
        let key = kind == 5 && first && sps != nil && pps != nil
        let slice = Slice(captured: started, payload: pending, first: first,
                          sps: key ? sps : nil, pps: key ? pps : nil)
        slices.append(slice)
        retained += slice.size
    }

    private func trim(_ now: TimeInterval) {
        while head < slices.count, let first = slices[head],
            retained > maxBytes || slices.count - head > 32768 || now - first.captured > 30
        {
            retained -= first.size
            slices[head] = nil
            head += 1
        }
        if head >= 1024 { slices.removeFirst(head); head = 0 }
    }

    func snapshot(now: TimeInterval = ProcessInfo.processInfo.systemUptime) throws -> [Data] {
        let copy = lock.withLock {
            trim(now)
            return slices[head...].compactMap { $0 }
        }
        // Exclude the last picture: it could still be receiving more slices.
        guard let start = copy.firstIndex(where: { $0.sps != nil }),
              let end = copy.lastIndex(where: { $0.first }), start < end else {
            throw NSError(domain: "InstantReplay", code: 1, userInfo: [NSLocalizedDescriptionKey:
                tr("Esperando un fotograma clave completo.", "Waiting for a complete keyframe.")])
        }
        var chunks = [Data]()
        for item in copy[start..<end] {
            if let sps = item.sps, let pps = item.pps { chunks.append(sps); chunks.append(pps) }
            chunks.append(item.payload)
        }
        return chunks
    }

    func save(using executable: URL, to url: URL) throws {
        guard lock.withLock({ if saving { return false }; saving = true; return true }) else {
            throw CocoaError(.fileWriteFileExists)
        }
        defer { lock.withLock { saving = false } }
        let chunks = try snapshot()
        let temporary = url.deletingLastPathComponent().appendingPathComponent(".\(UUID()).replay.mp4")
        defer { try? FileManager.default.removeItem(at: temporary) }
        let process = Process()
        process.executableURL = executable
        process.arguments = ["-hide_banner", "-loglevel", "error", "-framerate", "60", "-f", "h264",
                             "-i", "pipe:0", "-an", "-c:v", "copy", "-f", "mp4", "-n", temporary.path]
        let input = Pipe()
        process.standardInput = input
        process.standardError = FileHandle.nullDevice
        process.standardOutput = FileHandle.nullDevice
        try process.run()
        let writer = input.fileHandleForWriting
        _ = fcntl(writer.fileDescriptor, F_SETNOSIGPIPE, 1)
        let timeout = DispatchWorkItem { if process.isRunning { process.terminate() } }
        DispatchQueue.global().asyncAfter(deadline: .now() + 45, execute: timeout)
        defer { timeout.cancel() }
        do {
            for chunk in chunks { try writer.write(contentsOf: chunk) }
            try writer.close()
        } catch {
            try? writer.close()
            if process.isRunning { process.terminate() }
            process.waitUntilExit()
            throw error
        }
        process.waitUntilExit()
        guard process.terminationStatus == 0, (try temporary.resourceValues(forKeys: [.fileSizeKey]).fileSize ?? 0) > 0 else {
            throw NSError(domain: "InstantReplay", code: 2, userInfo: [NSLocalizedDescriptionKey:
                tr("No se pudo guardar la repetición.", "Could not save replay.")])
        }
        try FileManager.default.moveItem(at: temporary, to: url)
    }
}
