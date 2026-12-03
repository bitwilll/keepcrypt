// The screens from the start to the dice (tasks/todo.md, M6 item D3; Android's FirstLaunch.kt and
// StartScreens.kt; docs/mobile-apps.md, "Screens and user flow", steps 1-8): First launch, Self-test, Go
// offline, Home, Length, Device entropy, Commitment and Dice, each Public, drawn with the kit in Android's
// wording (Texts.swift), order and identifiers, and each handing its presses to the ceremony model, which
// ignores a press its screen no longer shows. Each screen's heading is its title (Screen.swift) where
// Android's is. D7 adds Home's About (Android's HomeScreens.kt).

import SwiftUI

/// The first screen, shown on every start before any core call (lead decision M5-50): what the app does,
/// what no app can stop, that the Pi is the device for life savings, and that every build before 1.0.0
/// is a development build (Q101). Nothing records that it was read (rule 8), so it shows again on the next start. Its
/// Continue runs the start-up self-test, then Go offline.
struct FirstLaunchScreen: View {
    let testRegistry: Bool
    let onContinue: () -> Void

    var body: some View {
        KitScreen(Screen.firstLaunch.id, testRegistry: testRegistry) {
            Title(appName)
            Gap(16)
            KitText(developmentBuild, style: .warning)
            KitText(StartTexts.firstLaunchMakes)
            KitText(StartTexts.firstLaunchPi)
            KitText(StartTexts.firstLaunchCannotStop)
            KitText(StartTexts.firstLaunchOffline)
        } actions: {
            KitButton(StartTexts.continueButton, id: "first_launch_continue", action: onContinue)
        }
    }
}

/// The self-test's screen (docs/mobile-apps.md, step 2; the Pi's boot screen): core's known-answer tests
/// run behind it, and it takes no input.
struct SelfTestScreen: View {
    let testRegistry: Bool

    var body: some View {
        KitScreen(Screen.selfTest.id, testRegistry: testRegistry) {
            Title(appName)
            Gap(16)
            Heading(Screen.selfTest.title)
            KitText(StartTexts.selfTestRunning)
            KitText(StartTexts.selfTestFailure, style: .small)
        }
    }
}

/// Go offline (docs/mobile-apps.md, step 3; Q57): the offline check's reading (no usable path, C5) and
/// Start, disabled while a path is usable. The iPhone opens no airplane-mode settings (D3's plan, (1)). Back
/// returns to First launch (lead decision M6-24: Android's is the system Back, which an iPhone has not).
struct GoOfflineScreen: View {
    let state: UiState
    let testRegistry: Bool
    let onStart: () -> Void
    let onBack: () -> Void

    var body: some View {
        KitScreen(Screen.goOffline.id, testRegistry: testRegistry) {
            Heading(Screen.goOffline.title)
            KitText(StartTexts.goOfflineNeeds)
            Gap(8)
            KitText(state.offline ? StartTexts.pathNone : StartTexts.pathUsable, id: "network_state")
            if !state.offline {
                KitText(StartTexts.startDisabled, style: .small)
            }
        } actions: {
            KitButton(StartTexts.start, id: "start", enabled: state.offline, action: onStart)
            KitButton(CheckTexts.back, id: "back", action: onBack)
        }
    }
}

/// Home (docs/mobile-apps.md, step 4): New seed, Dice-only seed, Check a backup, Load registry snapshot and
/// About (lead decision M5-48); why a file Check a backup or Load registry snapshot was given was not
/// opened, when it was not; and the registry snapshot loaded, or that none is.
struct HomeScreen: View {
    let state: UiState
    let testRegistry: Bool
    let onNewSeed: () -> Void
    let onDiceOnly: () -> Void
    let onCheckBackup: () -> Void
    let onLoadSnapshot: () -> Void
    let onAbout: () -> Void
    /// Back to Go offline (M6-24: Android's system Back).
    let onBack: () -> Void

    var body: some View {
        KitScreen(Screen.home.id, testRegistry: testRegistry) {
            Title(appName)
            if let refusal = state.fileRefusal {
                KitText(fileRefusalText(refusal), style: .warning, id: "file_refusal")
            }
            Gap(16)
            KitText(StartTexts.homeModes, style: .small)
            KitText(homeSnapshotLine(state.loaded), style: .small, id: "home_snapshot")
        } actions: {
            KitButton(StartTexts.newSeed, id: "new_seed", action: onNewSeed)
            KitButton(StartTexts.diceOnlySeed, id: "dice_only_seed", action: onDiceOnly)
            KitButton(StartTexts.checkBackup, id: "check_backup", action: onCheckBackup)
            KitButton(StartTexts.loadSnapshot, id: "load_snapshot", action: onLoadSnapshot)
            KitButton(StartTexts.about, id: "show_about", action: onAbout)
            KitButton(CheckTexts.back, id: "back", action: onBack)
        }
    }
}

/// About (docs/mobile-apps.md, step 4; the Pi's About; Android's HomeScreens.kt), a Public screen: the app's
/// version, that it is a development build, this build's flavour and its registry key, the source address,
/// the licence and the security address, all plain text (no link: the app opens nothing); Back returns Home.
struct AboutScreen: View {
    let testRegistry: Bool
    let onBack: () -> Void

    var body: some View {
        KitScreen(Screen.about.id, testRegistry: testRegistry) {
            Heading(Screen.about.title)
            Title(AboutTexts.name)
            Gap(8)
            KitText(versionText(), id: "about_version")
            KitText(developmentBuild, style: .warning)
            KitText(flavourText(testRegistry), style: .small, id: "about_flavour")
            KitText(AboutTexts.sourceCode, style: .small)
            KitText(AboutTexts.sourceAddress, id: "about_source")
            KitText(AboutTexts.licence, style: .small)
            KitText(securityText(), style: .small)
        } actions: {
            KitButton(CheckTexts.back, id: "back", action: onBack)
        }
    }
}

/// Length (docs/mobile-apps.md, step 5): 12 words, the default, or 24. Back returns Home (M6-24).
struct LengthScreen: View {
    let testRegistry: Bool
    let onWords: (Words) -> Void
    let onBack: () -> Void

    var body: some View {
        KitScreen(Screen.length.id, testRegistry: testRegistry) {
            Heading(Screen.length.title)
            KitText(StartTexts.lengthNote, style: .small)
        } actions: {
            KitButton(StartTexts.twelveWords, id: "words_12") { onWords(.twelve) }
            KitButton(StartTexts.twentyFourWords, id: "words_24") { onWords(.twentyFour) }
            KitButton(CheckTexts.back, id: "back", action: onBack)
        }
    }
}

/// Device entropy, Mixed mode only (docs/mobile-apps.md, step 6): the default mode's one sentence;
/// touches and the phone's motion go into the pool while it shows, with no credit (the model's touched
/// and its motion source), and Continue makes the commitment, which reads the phone's random source. The
/// camera's and the microphone's switches (docs/mobile-apps.md, "The camera and microphone extras") are off
/// on every entry, each with a line that says what it does or why it is off. "Play while you wait" opens Snake.
struct DeviceEntropyScreen: View {
    let state: UiState
    let testRegistry: Bool
    let onCamera: () -> Void
    let onMicrophone: () -> Void
    let onPlay: () -> Void
    let onContinue: () -> Void

    var body: some View {
        KitScreen(Screen.deviceEntropy.id, testRegistry: testRegistry) {
            Heading(Screen.deviceEntropy.title)
            KitText(StartTexts.safeIfEither, id: "device_entropy_sentence")
            KitText(StartTexts.deviceEntropyNote, style: .small)
            Gap(8)
            KitText(StartTexts.extrasNote, style: .small)
            ExtraRow(
                label: StartTexts.cameraLabel, id: "extra_camera", shown: state.camera, line: cameraLine(state.camera),
                action: onCamera)
            ExtraRow(
                label: StartTexts.microphoneLabel, id: "extra_microphone", shown: state.microphone,
                line: microphoneLine(state.microphone), action: onMicrophone)
        } actions: {
            KitButton(StartTexts.play, id: "play_snake", action: onPlay)
            KitButton(StartTexts.continueButton, id: "continue", action: onContinue)
        }
    }
}

/// One extra's switch and the line under it, which is spoken as it changes; disabled once it is mixed in.
private struct ExtraRow: View {
    let label: String
    let id: String
    let shown: ExtraSwitch
    let line: String
    let action: () -> Void

    var body: some View {
        KitSwitch(label, id: id, on: shown == .on || shown == .mixed, enabled: shown != .mixed, action: action)
        KitText(line, style: shown == .refused || shown == .missing ? .warning : .small, id: id + "_line")
    }
}

/// Commitment, Mixed mode only (docs/mobile-apps.md, step 7): C as 16 groups of 4 hex characters.
struct CommitmentScreen: View {
    let state: UiState
    let testRegistry: Bool
    let onContinue: () -> Void

    var body: some View {
        KitScreen(Screen.commitment.id, testRegistry: testRegistry) {
            Heading(Screen.commitment.title)
            KitText(state.commitment ?? "", style: .hex, id: "commitment_hex", whole: 4)
            KitText(StartTexts.commitmentNote, style: .small)
        } actions: {
            KitButton(StartTexts.continueButton, id: "continue", action: onContinue)
        }
    }
}

/// Dice (docs/mobile-apps.md, step 8): the 1 to 6 pad picks a face, Confirm pushes it (disabled with no
/// face picked and at 256 rolls, where the pad is disabled too), Undo takes the last roll back; the screen
/// shows the count and the bits, never the roll history, and says when the minimum is reached, from when
/// Done makes the seed. The pick lives in the model's PadEntry, observed here, so its label redraws as it
/// changes.
struct DiceScreen: View {
    let state: UiState
    @ObservedObject var pick: PadEntry
    let testRegistry: Bool
    let onKey: (Character) -> Void
    let onConfirm: () -> Void
    let onUndo: () -> Void
    let onDone: () -> Void

    var body: some View {
        if let dice = state.dice {
            let open = dice.rolls < maxRolls
            KitScreen(Screen.dice.id, testRegistry: testRegistry) {
                Heading(Screen.dice.title)
                // The counts and their limits first, the notes under them, as Android's.
                KitText(diceText(dice.rolls, dice.minimum, dice.millibits), id: "dice_count")
                if dice.rolls >= dice.minimum {
                    KitText(StartTexts.diceMinimum, id: "dice_minimum")
                }
                if !open {
                    KitText(StartTexts.diceCap, id: "dice_cap")
                }
                KitText(StartTexts.diceHow, style: .small)
                if state.diceOnly {
                    KitText(StartTexts.diceOnly, style: .small, id: "dice_only")
                }
            } actions: {
                HStack {
                    KitText(StartTexts.picked)
                    Text(pick.length == 1 ? keyLabel(pick.keyAt(0)) : "-")
                        .font(KitType.large)
                        .foregroundColor(KitColors.text)
                        .padding(.horizontal, 16)
                        .secretIdentifier(.dicePick)
                }
                DicePad(enabled: open, onKey: onKey)
                KitPair(StartTexts.undo, StartTexts.confirm) {
                    KitButton(StartTexts.undo, id: "undo", enabled: dice.rolls > 0, action: onUndo)
                    KitButton(StartTexts.confirm, id: "confirm", enabled: open && pick.length == 1, action: onConfirm)
                }
                KitButton(StartTexts.done, id: "dice_done", enabled: dice.rolls >= dice.minimum, action: onDone)
            }
        }
    }
}
