import Foundation
import ImageIO
import UniformTypeIdentifiers

enum Media {
    static func directory() throws -> URL {
        #if DEBUG
            if let path = ProcessInfo.processInfo.environment["LIVEVIEW_TEST_DIR"] {
                return URL(fileURLWithPath: path)
            }
        #endif
        let url = URL.moviesDirectory.appendingPathComponent("Goggle 3 LiveView", isDirectory: true)
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }

    static func save(_ image: CGImage, channel: Int, folder: URL? = nil) async throws -> URL {
        let date = DateFormatter()
        date.dateFormat = "yyyy-MM-dd_HH-mm-ss"
        let name = "CH\(channel)_\(date.string(from: Date()))_\(UUID().uuidString.prefix(8)).png"
        let url = try (folder ?? directory()).appendingPathComponent(name)
        let data = NSMutableData()
        guard let dest = CGImageDestinationCreateWithData(data, UTType.png.identifier as CFString, 1, nil) else {
            throw CocoaError(.fileWriteUnknown)
        }
        CGImageDestinationAddImage(dest, image, nil)
        guard CGImageDestinationFinalize(dest) else { throw CocoaError(.fileWriteUnknown) }
        try (data as Data).write(to: url, options: .atomic)
        return url
    }
}
