import Testing
@testable import Goggles3Mac

@Test func decoderKeepsHardwareAndThreadOptionsOnInput() throws {
    for hardware in [true, false] {
        for lowLatency in [true, false] {
            let args = USBVideoStream.decoderArguments(input: ["-f", "h264", "-i", "pipe:0"],
                                                       lowLatency: lowLatency, hardware: hardware)
            let input = try #require(args.firstIndex(of: "-i"))
            let option = try #require(args.firstIndex(of: "-hwaccel"))
            #expect(option < input)
            #expect(args[option + 1] == (hardware ? "auto" : "none"))
            #expect(args[..<input].contains("slice") == lowLatency)
            #expect(args.suffix(5) == ["-threads", "1", "-f", "rawvideo", "pipe:1"])
            #expect(args.contains("bgra"))
        }
    }
}
