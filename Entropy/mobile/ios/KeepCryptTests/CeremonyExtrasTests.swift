// The camera and microphone extras (M8 E1; docs/mobile-apps.md, "The camera and microphone extras"), over fake
// sources: off each time Device entropy is entered and asked for only when switched on; a refusal or a phone
// with none leaves the switch off with its line and the ceremony goes on; what they give reaches core as
// sources 3 and 4, is wiped and credits nothing; the bounds, exactly; the stops (switched off, Continue, the
// screen left, wipeAll, the app left); a late report dropped and wiped; a failing source halts and wipes; and
// never in dice-only mode. Then the two sources' own copies, on buffers made here: the simulator has no camera.

import CoreMedia
import CoreVideo
import XCTest

final class CeremonyExtrasTests: XCTestCase {
    override func setUpWithError() throws {
        try KcrVectors.load()
        assertLiveSlot()
    }

    override func tearDown() {
        assertSlotEmptied()
    }

    /// A rig over StandInCore, which records each extra, on Device entropy of a new 12-word seed.
    private func onDeviceEntropy() -> (Rig, StandInCore) {
        let core = StandInCore()
        let rig = Rig(core: core).toHome().begin(.mixed, .twelve)
        XCTAssertEqual(rig.screen, .deviceEntropy)
        return (rig, core)
    }

    /// Both extras switched on and running.
    private func bothOn() -> (Rig, StandInCore) {
        let (rig, core) = onDeviceEntropy()
        switchOn(rig)
        return (rig, core)
    }

    private func switchOn(_ rig: Rig) {
        rig.model.cameraSwitched()
        rig.model.microphoneSwitched()
        XCTAssertTrue(rig.camera.give(.started))
        XCTAssertTrue(rig.microphone.give(.started))
        XCTAssertEqual(rig.model.state.camera, .on)
        XCTAssertEqual(rig.model.state.microphone, .on)
    }

    private func secret(_ byte: UInt8, _ count: Int) -> Secret {
        Secret(taking: [UInt8](repeating: byte, count: count))
    }

    /// One frame and one sound, late for each: wiped, and nothing reaches core.
    private func assertLateDropped(_ rig: Rig, _ core: StandInCore, _ what: String, line: UInt = #line) {
        let before = core.extras.count
        let (frame, sound) = (secret(5, 16), secret(6, 16))
        rig.camera.late(.frame(frame))
        rig.microphone.late(.sound(sound, bytesPerSecond: 96_000))
        XCTAssertTrue(zeroed(frame) && zeroed(sound), "\(what): a late sample is wiped", line: line)
        let screen = rig.screen
        rig.camera.late(.failed)
        rig.microphone.late(.started)
        XCTAssertEqual(rig.screen, screen, "\(what): a late fault does nothing", line: line)
        XCTAssertEqual(core.extras.count, before, "\(what): nothing late reaches core", line: line)
        XCTAssertFalse(rig.camera.running || rig.microphone.running, "\(what): both stopped", line: line)
        XCTAssertFalse(rig.model.state.camera.live || rig.model.state.microphone.live, "\(what): both off", line: line)
    }

    func testBothAreOffEachTimeTheScreenIsEnteredAndAskedForOnlyWhenSwitchedOn() {
        let (rig, _) = onDeviceEntropy()
        XCTAssertEqual(rig.model.state.camera, .off)
        XCTAssertEqual(rig.model.state.microphone, .off)
        XCTAssertEqual(rig.camera.starts + rig.microphone.starts, 0, "nothing asked for before a switch")
        rig.model.cameraSwitched()
        XCTAssertEqual(rig.camera.starts, 1)
        XCTAssertEqual(rig.microphone.starts, 0, "the camera's switch asks for the camera alone")
        XCTAssertEqual(rig.model.state.camera, .asking)
        XCTAssertEqual(cameraLine(rig.model.state.camera), StartTexts.cameraOff, "off until the phone answers")
        rig.camera.give(.started)
        XCTAssertEqual(cameraLine(rig.model.state.camera), StartTexts.cameraOn)
        rig.model.microphoneSwitched()
        rig.microphone.give(.refused)
        // Leave it and enter it again: a screenshot's discard, then a new seed.
        rig.model.discardAfterScreenshot()
        XCTAssertEqual(rig.screen, .home)
        XCTAssertFalse(rig.camera.running)
        rig.begin(.mixed, .twelve)
        XCTAssertEqual(rig.screen, .deviceEntropy)
        XCTAssertEqual(rig.model.state.camera, .off, "off again")
        XCTAssertEqual(rig.model.state.microphone, .off, "and its line gone")
        XCTAssertEqual(rig.camera.starts, 1, "and nothing started on its own")
        XCTAssertEqual(rig.microphone.starts, 1)
    }

    func testARefusalOrAPhoneWithNoneLeavesItOffWithItsLineAndTheCeremonyGoesOn() {
        for (reading, shown) in [(ExtraReading.refused, ExtraSwitch.refused), (.missing, .missing)] {
            let (rig, core) = onDeviceEntropy()
            rig.model.cameraSwitched()
            rig.camera.give(reading)
            rig.model.microphoneSwitched()
            rig.microphone.give(reading)
            XCTAssertEqual(rig.model.state.camera, shown)
            XCTAssertEqual(rig.model.state.microphone, shown)
            XCTAssertEqual(cameraLine(shown), shown == .refused ? StartTexts.cameraRefused : StartTexts.cameraMissing)
            XCTAssertEqual(microphoneLine(shown), shown == .refused ? StartTexts.microphoneRefused : StartTexts.microphoneMissing)
            XCTAssertFalse(rig.camera.running || rig.microphone.running)
            XCTAssertEqual(rig.screen, .deviceEntropy, "no halt: nothing was running")
            rig.model.deviceEntropyDone()
            XCTAssertEqual(rig.screen, .commitment, "the ceremony goes on")
            XCTAssertTrue(core.extras.isEmpty)
            rig.model.wipeAll()
        }
    }

    func testTheirBytesReachCoreAsSources3And4AndAreWiped() {
        XCTAssertEqual(Extra.camera.rawValue, 3)
        XCTAssertEqual(Extra.microphone.rawValue, 4)
        let (rig, core) = bothOn()
        let frame = secret(7, cameraFrameBytes)
        let sound = secret(8, 1_024)
        rig.camera.give(.frame(frame))
        rig.microphone.give(.sound(sound, bytesPerSecond: 96_000))
        XCTAssertEqual(core.extras.map(\.0), [.camera, .microphone])
        XCTAssertEqual(core.extras.first?.1, [UInt8](repeating: 7, count: cameraFrameBytes), "whole, as it came")
        XCTAssertEqual(core.extras.last?.1, [UInt8](repeating: 8, count: 1_024))
        XCTAssertTrue(zeroed(frame) && zeroed(sound), "wiped once core has them")
    }

    /// Over the real slot: core takes sources 3 and 4, its device credit stays as it was, and it commits.
    func testTheyChangeNothingInCoresDeviceProgress() {
        let rig = Rig().toHome().begin(.mixed, .twelve)
        guard case .done(let before) = Core.shared.deviceProgress() else {
            XCTFail("no device progress")
            return
        }
        switchOn(rig)
        for _ in 0..<3 {
            rig.camera.give(.frame(secret(7, cameraFrameBytes)))
            rig.microphone.give(.sound(secret(8, 2_048), bytesPerSecond: 96_000))
        }
        XCTAssertEqual(rig.screen, .deviceEntropy, "core took them")
        guard case .done(let after) = Core.shared.deviceProgress() else {
            XCTFail("no device progress")
            return
        }
        XCTAssertEqual(after.creditedBits, before.creditedBits, "no credit")
        XCTAssertEqual(after.requiredBits, before.requiredBits)
        rig.model.deviceEntropyDone()
        XCTAssertEqual(rig.screen, .commitment)
    }

    func testTheCameraStopsAtThirtyFramesExactlyHoweverOftenItIsSwitched() {
        let (rig, core) = bothOn()
        for _ in 0..<10 { rig.camera.give(.frame(secret(1, 64))) }
        rig.model.cameraSwitched()
        XCTAssertEqual(rig.model.state.camera, .off)
        XCTAssertFalse(rig.camera.running)
        rig.model.cameraSwitched()
        rig.camera.give(.started)
        for _ in 0..<19 { rig.camera.give(.frame(secret(1, 64))) }
        XCTAssertEqual(rig.model.state.camera, .on, "29 frames")
        XCTAssertTrue(rig.camera.running)
        rig.camera.give(.frame(secret(1, 64)))
        XCTAssertEqual(rig.model.state.camera, .mixed, "30 frames")
        XCTAssertEqual(cameraLine(.mixed), StartTexts.cameraMixed)
        XCTAssertEqual(microphoneLine(.mixed), StartTexts.microphoneMixed)
        XCTAssertFalse(rig.camera.running, "it stopped itself")
        let late = secret(1, 64)
        rig.camera.late(.frame(late))
        XCTAssertTrue(zeroed(late))
        XCTAssertEqual(core.extras.filter { $0.0 == .camera }.count, 30)
        rig.model.cameraSwitched()
        XCTAssertEqual(rig.camera.starts, 2, "its switch does nothing more")
        XCTAssertEqual(rig.model.state.camera, .mixed)
        XCTAssertEqual(rig.model.state.microphone, .on, "the microphone goes on")
    }

    /// 2 seconds of sound by its own format, and 192,000 bytes at most, the last piece cut to the bound.
    func testTheMicrophoneStopsAtItsBoundExactly() {
        for (bytesPerSecond, bound) in [(96_000, 192_000), (88_200, 176_400), (384_000, 192_000), (Int.max, 192_000), (1, 2)] {
            let (rig, core) = bothOn()
            let chunk = 50_000
            var given = 0
            while given + chunk < bound {
                rig.microphone.give(.sound(secret(2, chunk), bytesPerSecond: bytesPerSecond))
                given += chunk
                XCTAssertEqual(rig.model.state.microphone, .on)
            }
            let last = secret(3, chunk)
            rig.microphone.give(.sound(last, bytesPerSecond: bytesPerSecond))
            XCTAssertTrue(zeroed(last), "the cut buffer is wiped whole")
            XCTAssertEqual(rig.model.state.microphone, .mixed)
            XCTAssertFalse(rig.microphone.running, "it stopped itself")
            XCTAssertEqual(core.extras.reduce(0) { $0 + $1.1.count }, bound, "\(bytesPerSecond) bytes a second")
            XCTAssertEqual(core.extras.last?.1, [UInt8](repeating: 3, count: bound - given))
            rig.model.wipeAll()
        }
    }

    func testEachStopsWhenSwitchedOffAndALateSampleIsDropped() {
        let (rig, core) = bothOn()
        rig.model.cameraSwitched()
        rig.model.microphoneSwitched()
        assertLateDropped(rig, core, "switched off")
        // A report of the run before, after a new start, does nothing to the new one.
        rig.model.cameraSwitched()
        rig.camera.give(.started)
        let first = rig.camera.receiver
        rig.model.cameraSwitched()
        rig.model.cameraSwitched()
        rig.camera.give(.started)
        let old = secret(9, 8)
        first?(.frame(old))
        first?(.failed)
        XCTAssertTrue(zeroed(old))
        XCTAssertEqual(rig.model.state.camera, .on, "the new run goes on")
        XCTAssertTrue(core.extras.isEmpty)
    }

    func testASwitchTurnedOffAtThePromptTakesNoLateAnswer() {
        let (rig, core) = onDeviceEntropy()
        rig.model.cameraSwitched()
        rig.model.cameraSwitched()
        XCTAssertEqual(rig.model.state.camera, .off)
        rig.camera.late(.started)
        rig.camera.late(.refused)
        XCTAssertEqual(rig.model.state.camera, .off)
        XCTAssertTrue(core.extras.isEmpty)
    }

    func testContinueStopsBothBeforeTheCommitment() {
        let (rig, core) = bothOn()
        rig.model.deviceEntropyDone()
        XCTAssertEqual(rig.screen, .commitment)
        assertLateDropped(rig, core, "Continue")
        rig.model.cameraSwitched()
        rig.model.microphoneSwitched()
        XCTAssertEqual(rig.camera.starts + rig.microphone.starts, 2, "no switch acts off Device entropy")
    }

    func testEveryLeavingOfTheScreenStopsBoth() {
        let leavings: [(String, (Rig) -> Void)] = [
            ("a screenshot", { $0.model.discardAfterScreenshot() }),
            ("going online", { $0.offline.set(false) }),
            ("10 minutes idle", {
                $0.clock.now += Timers.wipeMillis
                $0.model.tick()
            }),
        ]
        for (what, leave) in leavings {
            let (rig, core) = bothOn()
            leave(rig)
            XCTAssertNotEqual(rig.screen, .deviceEntropy, what)
            assertLateDropped(rig, core, what)
        }
    }

    func testWipeAllStopsBoth() {
        let (rig, core) = bothOn()
        rig.model.wipeAll()
        assertLateDropped(rig, core, "wipeAll")
        rig.model.cameraSwitched()
        XCTAssertEqual(rig.camera.starts, 1, "nothing is collecting: the switch does nothing")
    }

    /// Leaving the app (the scene's background phase) stops both and the switches show off; a permission
    /// prompt makes the scene inactive alone, which reaches no model call (CaptureShield's scene phase), and the
    /// return after it, an active phase, stops nothing.
    func testLeavingTheAppStopsBothAndAPromptDoesNot() {
        let (rig, core) = bothOn()
        rig.model.appReturned()
        rig.model.appResumed()
        XCTAssertTrue(rig.camera.running && rig.microphone.running, "active again after a prompt: both go on")
        rig.camera.give(.frame(secret(1, 4)))
        rig.model.appLeft()
        XCTAssertEqual(rig.screen, .deviceEntropy, "a Public screen stays, covered")
        XCTAssertEqual(rig.model.state.overlay, .cover)
        assertLateDropped(rig, core, "the app left")
        rig.model.appReturned()
        XCTAssertEqual(rig.model.state.camera, .off, "still off on the return")
        rig.model.cameraSwitched()
        XCTAssertEqual(rig.camera.starts, 1, "no switch acts under the cover")
        rig.model.dismissOverlay()
        rig.model.cameraSwitched()
        XCTAssertEqual(rig.camera.starts, 2, "and may be switched on again")
        // Left at the prompt: the answer that comes later starts nothing.
        rig.model.appLeft()
        rig.camera.late(.started)
        XCTAssertEqual(rig.model.state.camera, .off)
        // A refusal's line, and a bound already mixed in, stay over a trip away.
        rig.model.appReturned()
        rig.model.dismissOverlay()
        rig.model.microphoneSwitched()
        rig.microphone.give(.refused)
        rig.model.appLeft()
        XCTAssertEqual(rig.model.state.microphone, .refused)
    }

    /// The session interrupted as the app goes to the background is leaving, not a fault.
    func testAnInterruptionOnTheWayOutIsLeavingNotAFault() {
        let (rig, core) = bothOn()
        rig.camera.give(.left)
        rig.microphone.give(.left)
        XCTAssertEqual(rig.screen, .deviceEntropy)
        assertLateDropped(rig, core, "interrupted in the background")
    }

    func testAFailingSourceHaltsAndWipes() {
        let faults: [(String, (Rig) -> Void)] = [
            ("the camera failed", { $0.camera.give(.failed) }),
            ("the microphone failed", { $0.microphone.give(.failed) }),
            ("an empty frame", { $0.camera.give(.frame(Secret(taking: []))) }),
            ("a frame past its bound", { $0.camera.give(.frame(Secret(taking: [UInt8](repeating: 1, count: cameraFrameBytes + 1)))) }),
            ("an empty sound", { $0.microphone.give(.sound(Secret(taking: []), bytesPerSecond: 96_000)) }),
            ("a sound with no rate", { $0.microphone.give(.sound(Secret(taking: [1, 2]), bytesPerSecond: 0)) }),
            ("a frame from the microphone", { $0.microphone.give(.frame(Secret(taking: [1]))) }),
            ("a sound from the camera", { $0.camera.give(.sound(Secret(taking: [1]), bytesPerSecond: 96_000)) }),
        ]
        for (what, fault) in faults {
            let (rig, core) = bothOn()
            fault(rig)
            XCTAssertEqual(rig.screen, .stop, what)
            XCTAssertEqual(rig.model.state.halt, .internal, what)
            XCTAssertEqual(core.latched, .internal, "\(what): the slot halted, which drops what it held")
            XCTAssertFalse(rig.model.held, what)
            XCTAssertTrue(core.extras.isEmpty, "\(what): nothing of it reached core")
            rig.assertNothingSecretShown(what)
            assertLateDropped(rig, core, what)
            rig.model.cameraSwitched()
            XCTAssertEqual(rig.camera.starts, 1, "\(what): no retry")
            // The stand-in halted in the slot's place, so the slot's own session is emptied here.
            assertSlotEmptied()
        }
        // One that fails as it starts, its permission given, halts too; so does a sample before it started.
        for reading in [ExtraReading.failed, .frame(Secret(taking: [1]))] {
            let (rig, _) = onDeviceEntropy()
            rig.model.cameraSwitched()
            rig.camera.give(reading)
            XCTAssertEqual(rig.screen, .stop)
            assertSlotEmptied()
        }
    }

    func testNeverInDiceOnlyMode() {
        let rig = Rig().toHome().begin(.diceOnly, .twelve)
        XCTAssertEqual(rig.screen, .dice, "dice-only mode has no Device entropy")
        rig.model.cameraSwitched()
        rig.model.microphoneSwitched()
        XCTAssertEqual(rig.camera.starts + rig.microphone.starts, 0)
        XCTAssertEqual(rig.model.state.camera, .off)
    }

    // The sources' own copies.

    private func pixels(_ format: OSType, _ width: Int, _ height: Int) throws -> CVPixelBuffer {
        var made: CVPixelBuffer?
        let options = [kCVPixelBufferBytesPerRowAlignmentKey as String: 64] as CFDictionary
        XCTAssertEqual(CVPixelBufferCreate(nil, width, height, format, options, &made), kCVReturnSuccess)
        return try XCTUnwrap(made)
    }

    /// The luminance plane alone, its rows without their padding.
    func testAFramesLuminanceIsCopiedWithoutItsPadding() throws {
        let buffer = try pixels(kCVPixelFormatType_420YpCbCr8BiPlanarFullRange, 10, 4)
        CVPixelBufferLockBaseAddress(buffer, [])
        let stride = CVPixelBufferGetBytesPerRowOfPlane(buffer, 0)
        XCTAssertGreaterThan(stride, 10, "the rows are padded")
        let base = try XCTUnwrap(CVPixelBufferGetBaseAddressOfPlane(buffer, 0))
        memset(base, 0xEE, stride * 4)
        for row in 0..<4 {
            for column in 0..<10 {
                base.storeBytes(of: UInt8(row * 10 + column), toByteOffset: row * stride + column, as: UInt8.self)
            }
        }
        CVPixelBufferUnlockBaseAddress(buffer, [])
        let frame = try XCTUnwrap(CameraSource.luminance(buffer))
        XCTAssertEqual((0..<frame.count).map { frame[$0] }, (0..<40).map { UInt8($0) })
    }

    func testAFrameOfAnotherFormatOrPastTheBoundIsNoFrame() throws {
        XCTAssertNil(CameraSource.luminance(try pixels(kCVPixelFormatType_32BGRA, 16, 16)))
        XCTAssertNil(CameraSource.luminance(try pixels(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, 16, 16)))
        XCTAssertNil(CameraSource.luminance(try pixels(kCVPixelFormatType_420YpCbCr8BiPlanarFullRange, 640, 482)))
        XCTAssertEqual(try XCTUnwrap(CameraSource.luminance(try pixels(kCVPixelFormatType_420YpCbCr8BiPlanarFullRange, 640, 480))).count, cameraFrameBytes)
    }

    /// A buffer of frames of 48 kHz mono 16-bit (or of formatId), holding bytes.
    private func sound(_ bytes: [UInt8], formatId: AudioFormatID = kAudioFormatLinearPCM) throws -> CMSampleBuffer {
        var asbd = AudioStreamBasicDescription(
            mSampleRate: 48_000, mFormatID: formatId, mFormatFlags: kAudioFormatFlagIsSignedInteger | kAudioFormatFlagIsPacked,
            mBytesPerPacket: 2, mFramesPerPacket: 1, mBytesPerFrame: 2, mChannelsPerFrame: 1, mBitsPerChannel: 16, mReserved: 0)
        var format: CMAudioFormatDescription?
        XCTAssertEqual(
            CMAudioFormatDescriptionCreate(
                allocator: nil, asbd: &asbd, layoutSize: 0, layout: nil, magicCookieSize: 0, magicCookie: nil, extensions: nil,
                formatDescriptionOut: &format), noErr)
        var block: CMBlockBuffer?
        XCTAssertEqual(
            CMBlockBufferCreateWithMemoryBlock(
                allocator: nil, memoryBlock: nil, blockLength: max(1, bytes.count), blockAllocator: nil, customBlockSource: nil,
                offsetToData: 0, dataLength: max(1, bytes.count), flags: kCMBlockBufferAssureMemoryNowFlag, blockBufferOut: &block),
            noErr)
        let held = try XCTUnwrap(block)
        if !bytes.isEmpty {
            XCTAssertEqual(CMBlockBufferReplaceDataBytes(with: bytes, blockBuffer: held, offsetIntoDestination: 0, dataLength: bytes.count), noErr)
        }
        var made: CMSampleBuffer?
        XCTAssertEqual(
            CMSampleBufferCreate(
                allocator: nil, dataBuffer: bytes.isEmpty ? nil : held, dataReady: true, makeDataReadyCallback: nil, refcon: nil,
                formatDescription: format, sampleCount: bytes.count / 2, sampleTimingEntryCount: 0, sampleTimingArray: nil,
                sampleSizeEntryCount: bytes.isEmpty ? 0 : 1, sampleSizeArray: bytes.isEmpty ? nil : [2], sampleBufferOut: &made), noErr)
        return try XCTUnwrap(made)
    }

    func testASoundsBytesAndRateAreTheBuffersOwn() throws {
        let bytes = (0..<64).map { UInt8($0) }
        let buffer = try sound(bytes)
        let copied = try XCTUnwrap(MicrophoneSource.pcm(buffer))
        XCTAssertEqual((0..<copied.count).map { copied[$0] }, bytes)
        XCTAssertEqual(MicrophoneSource.bytesPerSecond(buffer), 96_000)
        XCTAssertNil(MicrophoneSource.pcm(try sound([])), "an empty buffer is no sound")
        XCTAssertNil(MicrophoneSource.pcm(try sound([UInt8](repeating: 1, count: microphoneBytes + 2))), "nor one past the bound")
        XCTAssertNil(MicrophoneSource.bytesPerSecond(try sound(bytes, formatId: kAudioFormatMPEG4AAC)), "nor one that is not PCM")
    }
}
