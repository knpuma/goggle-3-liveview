import Foundation
import Testing

@testable import Goggles3Mac

private let digest = "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
private func release(
    _ tag: String, name: String = Update.universal, draft: Bool = false,
    beta: Bool = false, hash: String? = digest
) -> Release {
    Release(
        tag_name: tag, draft: draft, prerelease: beta,
        assets: [.init(name: name, state: "uploaded", digest: hash, size: 3)])
}

@Test func compatibleReleasesOnly() throws {
    let releases = [
        release("v0.9.9"), release("v0.10.0"), release("v1.0.0-beta"),
        release("v2.0.0", draft: true), release("v2.0.1", beta: true),
        release("multi-v8.0.0"), release("v5.0.0", name: "FPV-Studio-Mac-Intel.dmg"),
        release("v6.0.0", name: "SimView-macOS-arm64.zip"), release("v1.2.3/../oops"),
    ]
    let candidate = try #require(try Update.latest(releases, current: "0.6.0", platform: "Apple-Silicon"))
    #expect(candidate.version == "0.10.0")
    #expect(candidate.url.absoluteString == Update.repository + "/download/v0.10.0/" + Update.universal)
    #expect(try Update.latest(releases, current: "0.10.0", platform: "Apple-Silicon") == nil)
    #expect(try Update.latest(releases, current: "0.6.0", platform: "Intel")?.version == "5.0.0")
}

@Test func integrity() throws {
    #expect(throws: Update.Failure.integrity) { try Update.latest([release("v1.0.0", hash: nil)], current: "0.6.0") }
    let item = try #require(try Update.latest([release("v1.0.0")], current: "0.6.0"))
    try item.verify(Data("abc".utf8))
    #expect(throws: Update.Failure.integrity) { try item.verify(Data("xyz".utf8)) }
    #expect(throws: Update.Failure.integrity) { try item.verify(Data()) }
}
