import Foundation
import Testing
@testable import Goggles3Mac

@Test func decoderKeepsCompleteFramesAndRejectsShortReads() throws {
    let pipe = Pipe()
    let handle = pipe.fileHandleForReading
    try pipe.fileHandleForWriting.write(contentsOf: Data([1, 2, 3, 4, 5, 6, 7, 8, 9]))
    try pipe.fileHandleForWriting.close()
    #expect(USBVideoStream.readFrame(handle, size: 0) == nil)
    let first = try #require(USBVideoStream.readFrame(handle, size: 4))
    let second = try #require(USBVideoStream.readFrame(handle, size: 4))
    #expect(USBVideoStream.readFrame(handle, size: 4) == nil)
    #expect(Data(referencing: first) == Data([1, 2, 3, 4]))
    #expect(Data(referencing: second) == Data([5, 6, 7, 8]))
    try handle.close()
}
