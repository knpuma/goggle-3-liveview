import CryptoKit
import Foundation

struct Release: Decodable, Sendable {
    let tag_name: String
    let draft, prerelease: Bool
    let assets: [Asset]

    struct Asset: Decodable, Sendable {
        let name, state: String
        let digest: String?
        let size: Int
    }
}

struct Update: Sendable {
    static let repository = "https://github.com/knpuma/goggle-3-liveview/releases"
    static let installed = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0.6.1"
    static let universal = "FPV-Studio-Mac-Universal.dmg"
    #if arch(arm64)
        static let platform = "Apple-Silicon"
    #else
        static let platform = "Intel"
    #endif
    static let limit = 200 * 1024 * 1024
    let version: String
    let name: String
    let digest: String
    let size: Int?
    var url: URL { URL(string: "\(Self.repository)/download/v\(version)/\(name)")! }
    enum Failure: Error { case unavailable, integrity, rateLimit }

    private static func parts(_ value: String) -> [Int]? {
        let fields = value.split(separator: ".", omittingEmptySubsequences: false)
        guard fields.count == 3, fields.allSatisfy({ Int($0).map { String($0) } == String($0) && !$0.hasPrefix("-") }) else {
            return nil
        }
        return fields.compactMap { Int($0) }
    }

    static func latest(_ releases: [Release], current: String, platform: String = platform) throws -> Update? {
        guard let installed = parts(current) else { throw Failure.unavailable }
        let names = [universal, "FPV-Studio-Mac-\(platform).dmg"]
        var best: (version: [Int], asset: Release.Asset)?
        for release in releases where !release.draft && !release.prerelease && release.tag_name.hasPrefix("v") {
            guard let version = parts(String(release.tag_name.dropFirst())),
                (best?.version ?? installed).lexicographicallyPrecedes(version)
            else { continue }
            if let asset = names.compactMap({ name in release.assets.first { $0.name == name && $0.state == "uploaded" } }).first
            {
                best = (version, asset)
            }
        }
        guard let best else { return nil }
        guard let digest = best.asset.digest, digest.range(of: "^sha256:[0-9a-f]{64}$", options: .regularExpression) != nil,
            (1...limit).contains(best.asset.size)
        else { throw Failure.integrity }
        return Update(
            version: best.version.map(String.init).joined(separator: "."), name: best.asset.name,
            digest: digest, size: best.asset.size)
    }

    private static func request(_ url: URL) -> URLRequest {
        var request = URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 25)
        request.setValue("FPVStudio/\(installed)", forHTTPHeaderField: "User-Agent")
        return request
    }

    static func check() async throws -> Update? {
        let session = URLSession(configuration: .ephemeral)
        defer { session.invalidateAndCancel() }
        var all = [Release]()
        for page in 1...10 {
            let url = URL(string: "https://api.github.com/repos/knpuma/goggle-3-liveview/releases?per_page=100&page=\(page)")!
            let (data, response) = try await session.data(for: request(url))
            guard let http = response as? HTTPURLResponse, http.url == url else { throw Failure.unavailable }
            if [403, 429].contains(http.statusCode) { return try await fallback(session) }
            guard http.statusCode == 200 else { throw Failure.unavailable }
            let rows = try JSONDecoder().decode([Release].self, from: data)
            all += rows
            if rows.count < 100 {
                guard !all.isEmpty else { throw Failure.unavailable }
                return try latest(all, current: installed)
            }
        }
        throw Failure.unavailable
    }

    // Shared connections can exhaust GitHub's anonymous REST quota. Only trust
    // the repository's stable "latest" redirect and the exact universal asset.
    static func fallback(_ session: URLSession, current: String = installed) async throws -> Update? {
        let (_, redirect) = try await session.data(for: request(URL(string: repository + "/latest")!))
        guard let tag = redirect.url?.lastPathComponent, tag.hasPrefix("v"),
            redirect.url?.absoluteString == repository + "/tag/" + tag,
            (redirect as? HTTPURLResponse)?.statusCode == 200,
            let version = parts(String(tag.dropFirst())), let local = parts(current)
        else { throw Failure.rateLimit }
        guard local.lexicographicallyPrecedes(version) else { return nil }
        let url = URL(string: repository + "/expanded_assets/" + tag)!
        let (data, response) = try await session.data(for: request(url))
        guard response.url == url, (response as? HTTPURLResponse)?.statusCode == 200 else { throw Failure.rateLimit }
        let html = String(decoding: data, as: UTF8.self)
        guard let line = html.split(separator: "\n").first(where: { $0.contains("digest for \(universal)\"") }),
            let range = line.range(of: "sha256:[a-f0-9]{64}", options: .regularExpression)
        else { throw Failure.rateLimit }
        return Update(version: String(tag.dropFirst()), name: universal, digest: String(line[range]), size: nil)
    }

    func verify(_ data: Data) throws {
        guard !data.isEmpty, data.count <= Self.limit, size == nil || size == data.count,
            "sha256:" + SHA256.hash(data: data).map({ String(format: "%02x", $0) }).joined() == digest
        else { throw Failure.integrity }
    }

    func download(to directory: URL) async throws -> URL {
        let session = URLSession(configuration: .ephemeral)
        defer { session.invalidateAndCancel() }
        let (file, response) = try await session.download(for: Self.request(url))
        defer { try? FileManager.default.removeItem(at: file) }
        guard let http = response as? HTTPURLResponse, http.statusCode == 200, http.url?.scheme == "https",
            ["github.com", "release-assets.githubusercontent.com", "objects.githubusercontent.com"].contains(http.url?.host ?? "")
        else { throw Failure.unavailable }
        try verify(Data(contentsOf: file, options: .mappedIfSafe))
        try Task.checkCancellation()
        let dest = directory.appendingPathComponent("FPV-Studio-\(version)-\(UUID().uuidString.prefix(6)).dmg")
        try FileManager.default.moveItem(at: file, to: dest)
        return dest
    }
}
