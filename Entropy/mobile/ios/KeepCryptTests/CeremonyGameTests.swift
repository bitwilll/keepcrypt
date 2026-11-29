// Snake on the model (tasks/todo.md, M5b; Q61; docs/mobile-apps.md, step 6), over the stand-in core, and once
// over the real slot: it opens from Device entropy in Mixed alone, and closes on Leave, Back, the app left, a
// screen left, wipeAll, going online, the idle wipe and a halt; while it is open touches still reach the pool
// and motion, the camera and the microphone go on; a tick is no input; a failure of its bytes halts and wipes;
// and core's device progress and commitment are as they were.

import XCTest

final class CeremonyGameTests: XCTestCase {
    override func setUpWithError() throws {
        try KcrVectors.load()
        assertLiveSlot()
    }

    override func tearDown() {
        assertSlotEmptied()
    }

    /// On Snake, opened from Device entropy of a new 12-word seed.
    private func playing(_ core: CeremonyCore) -> Rig {
        let rig = Rig(core: core).toHome().begin(.mixed, .twelve)
        rig.model.playSnake()
        XCTAssertEqual(rig.screen, .snake)
        XCTAssertNotNil(rig.model.state.snake)
        return rig
    }

    /// The round played to a wall: 13 ticks, or more where food lies on the way (a tick eats it and goes on).
    private func toTheWall(_ rig: Rig) {
        for _ in 0..<13 { rig.model.gameTick() }
        XCTAssertEqual(rig.model.state.snake?.over, true)
    }

    func testItOpensOnDeviceEntropyInMixedAlone() {
        for screen in Walk.screens where screen != .deviceEntropy && screen != .snake {
            let rig = Walk.to(screen)
            rig.model.playSnake()
            XCTAssertEqual(rig.screen, screen, screen.id)
            XCTAssertNil(rig.model.state.snake, screen.id)
            assertSlotEmptied()
        }
        let rig = Rig(core: StandInCore()).toHome().begin(.diceOnly, .twelve)
        XCTAssertEqual(rig.screen, .dice, "dice only has no Device entropy")
        rig.model.playSnake()
        XCTAssertEqual(rig.screen, .dice)
        rig.model.wipeAll()
        let covered = Rig(core: StandInCore()).toHome().begin(.mixed, .twelve)
        covered.model.appLeft()
        covered.model.playSnake()
        XCTAssertEqual(covered.screen, .deviceEntropy, "not under the cover")
    }

    func testARoundIsPlayedSteeredEndedPlayedAgainAndLeft() {
        let rig = playing(StandInCore())
        XCTAssertEqual(rig.model.state.snake?.body.last, SnakeCell(row: 9, column: 5))
        rig.model.steerSnake(.up)
        rig.model.gameTick()
        XCTAssertEqual(rig.model.state.snake?.body.last, SnakeCell(row: 8, column: 5))
        rig.model.playAgain()
        XCTAssertEqual(rig.model.state.snake?.body.last, SnakeCell(row: 8, column: 5), "no new round before the end")
        for _ in 0..<9 { rig.model.gameTick() }
        XCTAssertEqual(rig.model.state.snake?.over, true, "the wall")
        let ended = rig.model.state.snake?.board
        rig.model.gameTick()
        XCTAssertEqual(rig.model.state.snake?.board, ended, "a tick moves nothing then")
        rig.model.playAgain()
        XCTAssertEqual(rig.model.state.snake?.over, false)
        XCTAssertEqual(rig.model.state.snake?.body.last, SnakeCell(row: 9, column: 5), "a new round")
        rig.model.leaveSnake()
        XCTAssertEqual(rig.screen, .deviceEntropy)
        XCTAssertNil(rig.model.state.snake, "the round is gone")
        rig.model.gameTick()
        rig.model.steerSnake(.down)
        rig.model.playAgain()
        XCTAssertEqual(rig.screen, .deviceEntropy, "a late tick or press does nothing")
        XCTAssertNil(rig.model.state.snake)
        rig.model.playSnake()
        XCTAssertEqual(rig.screen, .snake, "and it opens again")
        rig.model.back()
        XCTAssertEqual(rig.screen, .deviceEntropy, "Back leaves it too")
        XCTAssertTrue(rig.model.held)
    }

    func testEveryClosingDropsTheRound() {
        let closings: [(String, Screen, (Rig) -> Void)] = [
            ("the app left", .deviceEntropy, { $0.model.appLeft() }),
            ("wipeAll", .deviceEntropy, { $0.model.wipeAll() }),
            ("a screenshot", .home, { $0.model.discardAfterScreenshot() }),
            ("going online", .goOffline, { $0.offline.set(false) }),
            ("10 minutes idle", .home, {
                $0.clock.now += Timers.wipeMillis
                $0.model.tick()
            }),
            // Continue is Device entropy's, so the game is closed before it; a press of it on Snake does nothing.
            ("Continue", .commitment, {
                $0.model.deviceEntropyDone()
                XCTAssertEqual($0.screen, .snake, "Continue is not Snake's")
                $0.model.leaveSnake()
                $0.model.deviceEntropyDone()
            }),
        ]
        for (what, lands, close) in closings {
            let rig = playing(StandInCore())
            close(rig)
            XCTAssertEqual(rig.screen, lands, what)
            XCTAssertNil(rig.model.state.snake, what)
            rig.model.gameTick()
            XCTAssertEqual(rig.screen, lands, "\(what): a late tick does nothing")
            XCTAssertEqual(rig.motion.running, what == "the app left", "\(what): motion")
            rig.model.wipeAll()
        }
    }

    func testLeavingTheAppCoversDeviceEntropyAndTheGameStaysClosed() {
        let rig = playing(StandInCore())
        rig.model.appLeft()
        XCTAssertEqual(rig.model.state.overlay, .cover)
        rig.clock.now += 1_000
        rig.model.appReturned()
        rig.model.dismissOverlay()
        XCTAssertEqual(rig.screen, .deviceEntropy)
        XCTAssertTrue(rig.model.held, "the session stays, as on any Public screen")
    }

    func testTouchesMotionTheCameraAndTheMicrophoneGoOnReachingThePool() {
        let core = StandInCore()
        let rig = Rig(core: core).toHome().begin(.mixed, .twelve)
        rig.model.cameraSwitched()
        rig.model.microphoneSwitched()
        rig.camera.give(.started)
        rig.microphone.give(.started)
        rig.camera.give(.frame(Secret(taking: [1, 2])))
        let motionStarts = rig.motion.starts
        rig.model.playSnake()
        XCTAssertEqual(rig.screen, .snake)
        XCTAssertEqual(rig.model.state.camera, .on)
        XCTAssertEqual(rig.model.state.microphone, .on)
        rig.clock.now = 5
        rig.model.touched(uptimeMillis: 7)
        let sample = Secret(taking: [UInt8](repeating: 3, count: 24))
        XCTAssertTrue(rig.motion.sample(sample))
        rig.camera.give(.frame(Secret(taking: [4])))
        rig.microphone.give(.sound(Secret(taking: [5, 6]), bytesPerSecond: 96_000))
        XCTAssertEqual(core.extras.map(\.0), [.camera, .inputTiming, .motion, .camera, .microphone])
        XCTAssertEqual(core.extras[1].1.count, 16, "a touch's two times")
        XCTAssertTrue(zeroed(sample))
        for _ in 0..<(cameraFrames - 2) { rig.camera.give(.frame(Secret(taking: [4]))) }
        XCTAssertEqual(rig.model.state.camera, .mixed, "its bound counts the frames from before the game")
        rig.model.leaveSnake()
        XCTAssertEqual(rig.screen, .deviceEntropy)
        XCTAssertEqual(rig.model.state.camera, .mixed)
        XCTAssertEqual(rig.model.state.microphone, .on)
        XCTAssertTrue(rig.microphone.running)
        XCTAssertEqual(rig.motion.starts, motionStarts, "motion never stopped")
        XCTAssertEqual(rig.camera.starts, 1)
        rig.model.cameraSwitched()
        XCTAssertEqual(rig.model.state.camera, .mixed)
    }

    func testTheGameGivesThePoolNothing() {
        let core = StandInCore()
        let rig = playing(core)
        rig.model.steerSnake(.down)
        rig.model.gameTick()
        rig.model.steerSnake(.right)
        toTheWall(rig)
        rig.model.playAgain()
        rig.model.leaveSnake()
        XCTAssertTrue(core.extras.isEmpty, "only a touch, by the touch handler, reaches it")
    }

    /// The warning at 9 minutes comes over a game whose ticks go on (no input), and stops them; a press is input.
    func testATickIsNoInputAndTheWarningHoldsTheRound() {
        let rig = playing(StandInCore())
        rig.clock.now += Timers.warnMillis - 1
        rig.model.gameTick()
        rig.model.tick()
        XCTAssertNil(rig.model.state.overlay)
        rig.clock.now += 1
        rig.model.gameTick()
        rig.model.tick()
        XCTAssertEqual(rig.model.state.overlay, .warning, "a tick is no input")
        let held = rig.model.state.snake?.body
        rig.model.gameTick()
        rig.model.steerSnake(.up)
        XCTAssertEqual(rig.model.state.snake?.body, held, "the round waits under the warning")
        rig.model.dismissOverlay()
        XCTAssertEqual(rig.screen, .snake)
        rig.clock.now += Timers.warnMillis - 1
        rig.model.steerSnake(.up)
        rig.clock.now += 1
        rig.model.tick()
        XCTAssertNil(rig.model.state.overlay, "a steer is input, as every press")
    }

    /// Its bytes fail as it opens, as food is eaten and as it is played again: the slot halts, the stop screen
    /// names the source, and nothing is held.
    func testAFailureOfItsBytesHaltsAndWipes() {
        let faults: [(String, (Rig, StandInCore) -> Void)] = [
            ("opening", { rig, core in
                core.gameReply = .halted(.entropySource)
                rig.model.playSnake()
            }),
            ("a move", { rig, core in
                rig.model.playSnake()
                core.gameReply = .halted(.entropySource)
                rig.model.gameTick()
            }),
            ("play again", { rig, core in
                rig.model.playSnake()
                self.toTheWall(rig)
                core.gameReply = .halted(.entropySource)
                rig.model.playAgain()
            }),
        ]
        for (what, fault) in faults {
            let core = StandInCore()
            let rig = Rig(core: core).toHome().begin(.mixed, .twelve)
            fault(rig, core)
            XCTAssertEqual(rig.screen, .stop, what)
            XCTAssertEqual(rig.model.state.halt, .entropySource, what)
            XCTAssertEqual(core.latched, .entropySource, what)
            XCTAssertNil(rig.model.state.snake, what)
            XCTAssertFalse(rig.model.held, what)
            XCTAssertFalse(rig.motion.running, what)
            assertSlotEmptied()
        }
        // A reply no game call can give is the shell's bug, failed closed.
        for reply in [Reply<Snake>.discarded, .refused(.tooLong)] {
            let core = StandInCore()
            let rig = Rig(core: core).toHome().begin(.mixed, .twelve)
            core.gameReply = reply
            rig.model.playSnake()
            XCTAssertEqual(rig.screen, .stop)
            XCTAssertEqual(core.latched, .internal, "the slot halted")
            assertSlotEmptied()
        }
    }

    /// Over the real slot: rounds played change nothing in core's device progress, and it commits.
    func testRoundsChangeNothingInCoresDeviceProgress() {
        let rig = Rig().toHome().begin(.mixed, .twelve)
        guard case .done(let before) = Core.shared.deviceProgress() else { return XCTFail("no device progress") }
        rig.model.playSnake()
        for _ in 0..<5 {
            toTheWall(rig)
            rig.model.playAgain()
        }
        XCTAssertEqual(rig.screen, .snake)
        XCTAssertTrue(Core.shared.replyBufferIsWiped())
        guard case .done(let after) = Core.shared.deviceProgress() else { return XCTFail("no device progress") }
        XCTAssertEqual(after.creditedBits, before.creditedBits)
        XCTAssertEqual(after.requiredBits, before.requiredBits)
        rig.model.leaveSnake()
        rig.model.deviceEntropyDone()
        XCTAssertEqual(rig.screen, .commitment)
        XCTAssertNotNil(rig.model.state.commitment)
    }
}
