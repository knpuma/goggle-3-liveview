#if FPV_RUST
import AppKit
import Testing
@testable import Goggles3Mac

@Test func compareMosaicTiles() throws {
    let stride = 1920 * 4 + 64
    func canvas() throws -> CGContext {
        try #require(CGContext(data: nil, width: 1920, height: 1080, bitsPerComponent: 8,
                               bytesPerRow: stride, space: CameraFrame.rgb, bitmapInfo: CameraFrame.flags))
    }
    let old = try canvas(), new = try canvas()
    let tiles = try (0..<4).map { slot -> (CGImage?, CFData?, CTLine) in
        var pixels = Data(count: 1920 * 1080 * 4)
        pixels.withUnsafeMutableBytes { (buf: UnsafeMutableRawBufferPointer) in
            for i in 0..<buf.count {
                buf[i] = UInt8(truncatingIfNeeded: i &* 7 &+ (i >> 7) &+ slot &* 53)
            }
        }
        let storage = pixels as CFData
        let provider = try #require(CGDataProvider(data: storage))
        let image = try #require(CGImage(width: 1920, height: 1080, bitsPerComponent: 8, bitsPerPixel: 32,
            bytesPerRow: 7680, space: CameraFrame.rgb, bitmapInfo: CGBitmapInfo(rawValue: CameraFrame.flags),
            provider: provider, decode: nil, shouldInterpolate: true, intent: .defaultIntent))
        return (image, storage, CTLineCreateWithAttributedString(NSAttributedString(string: "Pilot \(slot)")))
    }
    let baseline = MosaicRecorder.Snapshot(tiles: tiles.map { ($0.0, nil, $0.2) })
    let native = MosaicRecorder.Snapshot(tiles: tiles)
    try #require(native.writeTile(tiles[0].1, index: 0, context: new))
    #expect(!native.writeTile(Data(count: 8) as CFData, index: 0, context: new))
    #expect(!native.writeTile(tiles[0].1, index: 4, context: new))
    baseline.draw(in: old)
    native.draw(in: new)
    let a = try #require(old.data).assumingMemoryBound(to: UInt8.self)
    let b = try #require(new.data).assumingMemoryBound(to: UInt8.self)
    var delta = 0
    for y in 0..<1080 {
        for x in 0..<7680 where x % 4 != 3 {
            let i = y * stride + x
            delta = max(delta, abs(Int(a[i]) - Int(b[i])))
        }
    }
    #expect(delta <= 1)
    guard ProcessInfo.processInfo.environment["FPV_TILE_BENCH"] == "1" else { return }
    func time(_ snapshot: MosaicRecorder.Snapshot, _ context: CGContext) -> Double {
        let start = ProcessInfo.processInfo.systemUptime
        for _ in 0..<20 { snapshot.draw(in: context) }
        return (ProcessInfo.processInfo.systemUptime - start) * 50
    }
    var original = [Double](), rust = [Double]()
    for i in 0..<12 {
        if i.isMultiple(of: 2) { original.append(time(baseline, old)) }
        rust.append(time(native, new))
        if !i.isMultiple(of: 2) { original.append(time(baseline, old)) }
    }
    print("Mosaic median ms, CoreGraphics / Rust:", original.sorted()[6], rust.sorted()[6], "max RGB delta:", delta)
}
#endif
