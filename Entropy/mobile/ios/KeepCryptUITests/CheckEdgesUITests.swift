// The check's, the read-back's and the save's edges on the phone (tasks/todo.md, M6 item U2), the model's tests
// holding every vector (every go-ahead text, every mirror pair, every damaged backup and snapshot): a dice-only
// seed of kcr.json's dice-50-words12; the scan with no Scan hook text, so the app's own scanner runs: it asks for
// the camera first, as Android's asks before it looks for one, and the simulator shows iOS's camera prompt, which
// this test refuses (Don't Allow): the scan screen says the camera was not allowed, offers Open Settings (M6-9)
// and the code (run 44212919474 left the prompt unanswered, which covered the app for the tests after it); the
// code typed from the drawn check
// QR; the read-back of insert 1 misread on a mirror pair (e for i: "mirror misread" on face 4) and read again,
// insert 2 read as insert 3's word (a wrong insert) and read again, the rest matched; and the backup saved
// through the Save hook in its corrupt mode (a byte of the read-back changed): the save names the verify's
// refusal, and Skip goes on. The simulator has no camera, so a camera allowed but absent (scanMissing) and one
// that fails are the model's tests' (CeremonyScanStopTests) and I2's. Also M8 E1's refused microphone
// on Device entropy, and M5b's Snake over it. Through the UI alone but the hooks and iOS's prompts.

#if KC_TEST_HOOKS
import XCTest

final class CheckEdgesUITests: XCTestCase {
    /// One cause, one failure (U2f): a journey stops at its first failure, so a lost press is not followed by
    /// every later step failing for it.
    override func setUp() {
        continueAfterFailure = false
    }

    /// iOS's permission prompt, from SpringBoard: refused, as a person may.
    private func refusePrompt(_ what: String) {
        let springboard = XCUIApplication(bundleIdentifier: "com.apple.springboard")
        let refuse = springboard.alerts.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "Don")).firstMatch
        XCTAssertTrue(refuse.waitForExistence(timeout: 30), what)
        // M6-28 on SpringBoard's prompt (run 44887514334 at 491b3cdf, iOS 26.5): the tap was sent and the prompt
        // stayed, the app's scene not active 60 s on, and it covered the app for every test after. A tap whose
        // prompt is still up 5 s on is tapped again, named; three that leave it up fail here.
        var attempt = 1
        while true {
            refuse.tap()
            if refuse.waitForNonExistence(timeout: 5) { break }
            XCTAssertLessThan(attempt, 3, "\(what): still up after \(attempt) taps of Don't Allow")
            pass("probe: Don't Allow: tap \(attempt) left \(what) up; tapped again")
            attempt += 1
        }
    }

    /// M8 E1: the microphone extra, off as Device entropy opens, asks for its permission as it is switched on,
    /// and never before; refused at iOS's own prompt, which leaves the scene inactive and not the app left, it
    /// stays off, says so, and the ceremony goes on to the commitment.
    func testARefusedMicrophoneStaysOffSaysSoAndTheCeremonyGoesOn() {
        let app = XCUIApplication()
        // The prompt is asked once an install: this test's own is fresh however often it has run here.
        app.resetAuthorizationStatus(for: .microphone)
        app.toHome()
        app.press("new_seed")
        app.on("length", "Length")
        app.press("words_12")
        app.on("device_entropy", "Device entropy", timeout: 120)
        app.waitLabel("extra_camera_line", "Cover the camera lens, then switch this on: up to 30 frames are mixed in.")
        app.waitLabel("extra_microphone_line", "Switched on, 2 seconds of sound are mixed in.")
        let microphone = app.element("extra_microphone")
        XCTAssertEqual(app.element("extra_camera").label, "Use the camera")
        XCTAssertEqual(app.element("extra_camera").value as? String, "off")
        XCTAssertEqual(microphone.label, "Use the microphone")
        XCTAssertEqual(microphone.value as? String, "off")
        let springboard = XCUIApplication(bundleIdentifier: "com.apple.springboard")
        XCTAssertFalse(springboard.alerts.firstMatch.exists, "no prompt before the switch")
        app.pressUntil(microphone, "the microphone's switch to iOS's prompt", placed: true) { springboard.alerts.firstMatch.exists }
        refusePrompt("iOS's microphone prompt as the switch is turned on")
        app.on("device_entropy", "Device entropy, kept")
        app.waitLabel("extra_microphone_line", "The phone did not allow the microphone. The ceremony goes on without it.")
        XCTAssertEqual(microphone.value as? String, "off")
        pass("extras: the microphone refused at iOS's prompt, off, its line said")
        app.press("continue")
        app.on("commitment", "the commitment, without the microphone", timeout: 120)
        XCTAssertEqual(hexBytes(app.element("commitment_hex").label).count, 32, "C as 32 bytes")
    }

    /// M5b: Snake, opened from Device entropy, steered up to the wall, played again and left; then the commitment.
    /// In this build a move takes a second, and the facts line gives the head's cell (public).
    func testSnakeIsPlayedWhileDeviceEntropyWaitsAndTheCeremonyGoesOn() {
        let app = XCUIApplication()
        app.toHome()
        app.press("new_seed")
        app.on("length", "Length")
        app.press("words_12")
        app.on("device_entropy", "Device entropy", timeout: 120)
        app.waitLabel("play_snake", "Play while you wait")
        app.pressTo("play_snake", "snake")
        XCTAssertEqual(app.element("snake_board").label, "Snake board")
        let up = app.buttons["snake_up"]
        XCTAssertTrue(up.waitForExistence(timeout: 30), "Snake's Up; " + app.facts())
        app.pressUntil(up, "Snake's Up", placed: true) { !app.facts().contains("snake row 9") }
        XCTAssertFalse(app.facts().contains("snake none"), "the round goes on: " + app.facts())
        XCTAssertFalse(app.buttons["snake_again"].isEnabled, "no new round before the end")
        XCTAssertTrue(app.within(60) { app.buttons["snake_again"].isEnabled }, "the wall ends the round; " + app.facts())
        app.waitLabel("snake_over", "Round over.")
        XCTAssertFalse(up.isEnabled, "no steering then")
        app.pressUntil(app.buttons["snake_again"], "Play again", placed: true) { up.isEnabled }
        app.pressTo("snake_leave", "device_entropy")
        pass("snake: opened, steered, ended, played again and left")
        app.press("continue")
        app.on("commitment", "the commitment, after Snake", timeout: 120)
        XCTAssertEqual(hexBytes(app.element("commitment_hex").label).count, 32, "C as 32 bytes")
    }

    func testARefusedCameraOffersSettingsAndTheCodeAMirrorMisreadAndAWrongInsertAreReadAgainAndACorruptSaveIsRefused() throws {
        let seed = try JourneyVectors.seed("dice-50-words12")
        let app = XCUIApplication()
        // As the microphone's above: an earlier run's refusal here would leave no prompt to refuse.
        app.resetAuthorizationStatus(for: .camera)
        app.launchEnvironment["KC_HOOK_SAVE"] = "corrupt"
        let started = Date()
        app.toHome()
        app.toDice()
        app.roll(seed.rolls)
        app.press("check_now")
        app.on("seal_card", "the seal card")
        app.press("show_check_qr")
        app.on("check_qr", "the check QR")
        app.press("scan_qr")
        refusePrompt("iOS's camera prompt as the scan starts")
        app.on("scan", "the scan screen")
        app.waitLabel(
            "scan_line", "The camera was not allowed, so the go-ahead QR cannot be scanned. Type the go-ahead code instead: the check stays open.")
        XCTAssertTrue(app.buttons["open_settings"].exists, "Open Settings after a refusal (M6-9)")
        XCTAssertTrue(app.buttons["type_code"].exists, "the code is offered")
        app.press("back")
        app.on("check_qr", "the check QR, the check kept")
        try app.typeGoAhead()
        pass("check edges: the camera refused at iOS's prompt, Open Settings and the code offered, the code typed (\(Int(Date().timeIntervalSince(started))) s)")
        app.press("show_words")
        app.passGate("the words")
        app.on("words", "insert 1")
        for position in 1..<seed.words.count {
            app.press("next")
            app.waitLabel("insert_header", String(format: "Insert %02d \u{00B7} device 1 of 1", position + 1))
        }
        app.press("start_readback")
        app.on("readback_entry", "the read-back")
        for (index, word) in seed.words.enumerated() {
            let position = index + 1
            app.waitLabel("readback_header", String(format: "Read back insert %02d \u{00B7} device 1 of 1", position))
            if position <= 2 {
                // Insert 1: its fourth face's e/i read as its mirror partner; insert 2: insert 3's word.
                var wrong = Array(word.prefix(4))
                if position == 1 {
                    let mirror: [Character: Character] = ["e": "i", "i": "e", "d": "f", "f": "d", "h": "j", "j": "h", "r": "w", "w": "r"]
                    let at = try XCTUnwrap(wrong.lastIndex { mirror[$0] != nil }, "a mirror-pair letter in insert 1's first four")
                    wrong[at] = try XCTUnwrap(mirror[wrong[at]])
                } else {
                    wrong = Array(seed.words[2].prefix(4))
                }
                app.letters(String(wrong))
                app.pressEnabled("letters_done")
                app.on("readback_mismatch", "insert \(position)'s mismatch")
                app.waitLabel("mismatch_header", String(format: "Insert %02d does not match \u{00B7} device 1 of 1", position))
                if position == 1 {
                    let misread = app.staticTexts.matching(NSPredicate(format: "label ENDSWITH %@", ": mirror misread")).firstMatch
                    XCTAssertTrue(misread.waitForExistence(timeout: 10), "a face named a mirror misread")
                }
                app.press("readback_again")
                app.on("readback_entry", "insert \(position)'s entry again")
            }
            app.letters(word)
            app.pressEnabled("letters_done")
            XCTAssertTrue(app.element("readback_matched").waitForExistence(timeout: 10), "insert \(position) matches")
            app.press("readback_next")
        }
        app.on("readback_done", "the read-back's end")
        app.press("show_summary")
        app.on("wallet", "the summary")
        pass("check edges: a mirror misread and a wrong insert each read again, all 12 matched (\(Int(Date().timeIntervalSince(started))) s)")
        _ = try app.backupMadeAndSaved(verified: false)
        XCTAssertFalse(app.element("backup_verified").exists)
        app.press("skip_watch_only")
        app.on("register_offer", "the registration's offer")
        app.press("skip_registration")
        app.checklistToFinish()
        pass("check edges: a corrupt save refused by the verify and skipped, Finish (\(Int(Date().timeIntervalSince(started))) s in all)")
    }
}
#endif
