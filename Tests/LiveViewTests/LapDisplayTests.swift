import Testing
@testable import Goggles3Mac

@Test func scoreboardKeepsPilotTimesSeparate() {
    let timer = SessionMeter()
    timer.frame(omitted: false, at: 5)
    let empty = LapDisplay(state: nil, now: 5)
    #expect(empty.count == "—" && empty.current == "—")
    #expect(timer.lap(at: 6, external: true))
    #expect(timer.lap(at: 15.125, external: true))
    #expect(timer.lap(at: 79.6, external: true))
    let state = LapDisplay(state: timer.read(at: 83.3), now: 83.3)
    #expect(state.current == "00:03.7")
    #expect(state.count == "2")
    #expect(state.best == "00:09.125")
    #expect(state.last == "01:04.475")
    #expect(state.external)
    timer.resetLaps()
    let fresh = LapDisplay(state: timer.read(at: 84), now: 84)
    #expect(fresh.count == "0" && fresh.best == "—")
    #expect(!fresh.external)
}
