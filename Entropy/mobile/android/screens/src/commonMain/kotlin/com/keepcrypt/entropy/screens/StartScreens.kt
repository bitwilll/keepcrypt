package com.keepcrypt.entropy.screens

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.keepcrypt.entropy.ffi.Words

// The screens from the start to the dice (tasks/todo.md, M5 group 15; docs/mobile-apps.md, "Screens
// and user flow", steps 2-8; the Pi's wording, docs/pi-firmware.md steps 1-6 and pi/app's screens.rs,
// wherever mobile-apps.md says nothing else): Self-test, Go offline, Home, Length, Device entropy,
// Commitment and Dice; First launch is FirstLaunch.kt. Each is Public, drawn with the UI kit, and
// hands its presses to the ceremony model, which ignores a press its screen no longer shows. Home's
// Check a backup came with its screens (commit 20, BackupScreens.kt), and Load registry snapshot and
// About with theirs (commit 21, HomeScreens.kt), so no control here leads nowhere (lead decision M5-48);
// the dice screen's Done leads to the collision check (CheckScreens.kt, commit 17).

/** The one sentence that explains the default mode (docs/mobile-apps.md, "Entropy sources on phones"). */
const val SAFE_IF_EITHER = "Your seed is safe if either your phone or your dice are honest."

/** The dice-only line (the Pi's): no device leg, E = SHA-256(R), as Coldcard. */
const val DICE_ONLY = "No device randomness is mixed in: the seed is SHA-256 of your rolls, as on a Coldcard."

/** The hex digits by nibble, lower case (the Pi's ui/hex.rs, which verify.py reads back). */
private const val HEX_DIGITS = "0123456789abcdef"

/**
 * C as the commitment screen shows it (the Pi's ui/hex.rs): 32 bytes as 16 groups of 4 lower-case hex
 * digits, a space between the groups of a row and a line feed between the four rows. verify.py reads C
 * back as typed (parse_hex32): it drops spaces, tabs and hyphens and takes exactly 64 hex digits, and
 * refuses a line feed, so the four rows are only how the screen lays C out; the user types them as
 * groups on one line. C is public; D is not, and its screen lays it out the same way from its Secret
 * (ExportScreens.kt's deviceLegText, commit 21), a String only for the text on screen (Q58).
 */
fun hexGroups(bytes: ByteArray): String = hexGroupsOf(bytes.size) { bytes[it] }

/** 32 bytes, read through byteAt one at a time, laid out as hexGroups lays out C. */
internal fun hexGroupsOf(size: Int, byteAt: (Int) -> Byte): String {
    check(size == 32)
    return buildString(79) {
        for (index in 0 until size) {
            if (index > 0 && index % 8 == 0) {
                append('\n')
            } else if (index > 0 && index % 2 == 0) {
                append(' ')
            }
            val byte = byteAt(index).toInt() and 0xFF
            append(HEX_DIGITS[byte shr 4])
            append(HEX_DIGITS[byte and 0x0F])
        }
    }
}

/** The dice line (the Pi's dice_text): "37 / 50 rolls, 95.6 bits", from core's counts, the bits truncated to a tenth. */
fun diceText(rolls: Int, minimum: Int, millibits: Long): String {
    val tenths = millibits / 100
    return "$rolls / $minimum rolls, ${tenths / 10}.${tenths % 10} bits"
}

/** The self-test's screen (docs/mobile-apps.md, step 2; the Pi's boot screen): core's known-answer tests run behind it, and it takes no input. */
@Composable
fun SelfTest(testRegistry: Boolean) {
    KitScreen(screenId(Screen.SelfTest), testRegistry) {
        Title("KeepCrypt")
        Gap(16)
        Heading("Self-test")
        KitText("The known-answer tests are running.")
        KitText("A failure stops the app before any ceremony.", KitType.small)
    }
}

/**
 * Go offline (docs/mobile-apps.md, step 3; Q57): the airplane-mode and Wi-Fi states, a button that
 * opens the system's airplane-mode settings, and Start, disabled until airplane mode is on and Wi-Fi
 * off.
 */
@Composable
fun GoOffline(state: UiState, testRegistry: Boolean, onSettings: () -> Unit, onStart: () -> Unit) {
    KitScreen(
        screenId(Screen.GoOffline),
        testRegistry,
        actions = {
            KitButton("Open airplane-mode settings", "airplane_settings", onClick = onSettings)
            KitButton("Start", "start", enabled = state.offline, onClick = onStart)
        },
    ) {
        Heading("Go offline")
        KitText("A ceremony needs airplane mode on and Wi-Fi off. Going online during one wipes it. Bluetooth may stay on, for a braille display.")
        Gap(8)
        KitText(if (state.airplaneMode) "Airplane mode: on" else "Airplane mode: off", tag = "airplane_mode")
        KitText(if (state.wifiOff) "Wi-Fi: off" else "Wi-Fi: on", tag = "wifi")
        if (!state.offline) {
            KitText("Start stays disabled until airplane mode is on and Wi-Fi is off.", KitType.small)
        }
    }
}

/**
 * Home (docs/mobile-apps.md, step 4): New seed, Dice-only seed, Check a backup, Load registry snapshot and
 * About (lead decision M5-48; "Verify another device's ceremony" is M5b's, Q61); why the file Check a
 * backup or Load registry snapshot was given was not opened, when it was not; and the registry snapshot
 * loaded, or that none is (the Pi's Home line). About's tag is show_about, not the About screen's id
 * (about), which its root carries: a screen's id is found as that screen's root alone (group 6).
 */
@Composable
fun Home(
    state: UiState,
    testRegistry: Boolean,
    onNewSeed: () -> Unit,
    onDiceOnly: () -> Unit,
    onCheckBackup: () -> Unit,
    onLoadSnapshot: () -> Unit,
    onAbout: () -> Unit,
) {
    KitScreen(
        screenId(Screen.Home),
        testRegistry,
        actions = {
            KitButton("New seed", "new_seed", onClick = onNewSeed)
            KitButton("Dice-only seed", "dice_only_seed", onClick = onDiceOnly)
            KitButton("Check a backup", "check_backup", onClick = onCheckBackup)
            KitButton("Load registry snapshot", "load_snapshot", onClick = onLoadSnapshot)
            KitButton("About", "show_about", onClick = onAbout)
        },
    ) {
        Title("KeepCrypt")
        val refusal = state.fileRefusal
        if (refusal != null) {
            KitText(fileRefusalText(refusal), KitType.body.copy(color = KitColors.warning), tag = "file_refusal", live = true)
        }
        Gap(16)
        KitText("New seed mixes your dice with this phone's own randomness. Dice-only seed uses your rolls alone, as a Coldcard does.", KitType.small)
        KitText(homeSnapshotLine(state.loaded), KitType.small, tag = "home_snapshot")
    }
}

/** Length (docs/mobile-apps.md, step 5): 12 words, the default, or 24. */
@Composable
fun Length(testRegistry: Boolean, onWords: (Words) -> Unit) {
    KitScreen(
        screenId(Screen.Length),
        testRegistry,
        actions = {
            KitButton("12 words (default)", "words_12") { onWords(Words.Twelve) }
            KitButton("24 words", "words_24") { onWords(Words.TwentyFour) }
        },
    ) {
        Heading("How many words?")
        KitText("12 words fill one KeepCrypt Hinge or Screw; 24 words need two.", KitType.small)
    }
}

/** Device entropy's line above the two switches. */
const val EXTRAS_NOTE = "Two extras, off by default. They add no credit, and nothing they take is shown, saved or sent."

/** A switched extra's label, its test tag, and the test tag of the line under it. */
fun extraLabel(kind: PhoneExtra): String = when (kind) {
    PhoneExtra.PhoneCamera -> "Use the camera"
    PhoneExtra.PhoneMicrophone -> "Use the microphone"
}

fun extraTag(kind: PhoneExtra): String = when (kind) {
    PhoneExtra.PhoneCamera -> "extra_camera"
    PhoneExtra.PhoneMicrophone -> "extra_microphone"
}

fun extraLineTag(kind: PhoneExtra): String = extraTag(kind) + "_line"

/** The line under a switched extra: what it does, or why it is off. */
fun extraLine(kind: PhoneExtra, state: ExtraState): String = when (kind) {
    PhoneExtra.PhoneCamera -> when (state) {
        ExtraState.Off, ExtraState.Asking -> "Cover the camera lens, then switch this on: up to $EXTRA_FRAMES frames are mixed in."
        ExtraState.On -> "Cover the camera lens. Its frames are being mixed in."
        ExtraState.Mixed -> "The camera's frames are mixed in. It has stopped."
        ExtraState.Refused -> "The phone did not allow the camera. The ceremony goes on without it."
        ExtraState.Missing -> "This phone has no camera the app can use. The ceremony goes on without it."
    }
    PhoneExtra.PhoneMicrophone -> when (state) {
        ExtraState.Off, ExtraState.Asking -> "Switched on, 2 seconds of sound are mixed in."
        ExtraState.On -> "The sound is being mixed in."
        ExtraState.Mixed -> "2 seconds of sound are mixed in. The microphone has stopped."
        ExtraState.Refused -> "The phone did not allow the microphone. The ceremony goes on without it."
        ExtraState.Missing -> "This phone has no microphone the app can use. The ceremony goes on without it."
    }
}

/**
 * Device entropy, Mixed mode only (docs/mobile-apps.md, step 6, and "Entropy sources on phones"): the
 * default mode's one sentence; touches and the phone's motion go into the pool while it shows, with
 * no credit (the model's touched and its motion source); the two switched extras, off on every entry
 * ("The camera and microphone extras"; the model's switchExtra), each with a line that says what it
 * does or why it is off, its switch disabled once it is mixed in; "Play while you wait" opens Snake
 * (SnakeScreen.kt), over which all of that goes on; and Continue makes the commitment,
 * which reads the phone's random source.
 */
@Composable
fun DeviceEntropy(
    state: UiState,
    testRegistry: Boolean,
    onSwitch: (PhoneExtra) -> Unit,
    onPlay: () -> Unit,
    onContinue: () -> Unit,
) {
    KitScreen(
        screenId(Screen.DeviceEntropy),
        testRegistry,
        actions = {
            KitButton(PLAY_SNAKE, "play_snake", onClick = onPlay)
            KitButton("Continue", "continue", onClick = onContinue)
        },
    ) {
        Heading("Device entropy")
        KitText(SAFE_IF_EITHER, tag = "device_entropy_sentence")
        KitText(
            "Tap the screen and move the phone if you like: your touches and its motion are mixed in, " +
                "though the seed's safety never rests on them. The phone's own random source is read when " +
                "you continue.",
            KitType.small,
        )
        Gap(8)
        KitText(EXTRAS_NOTE, KitType.small)
        for (kind in PhoneExtra.entries) {
            val at = state.extra(kind)
            val off = at == ExtraState.Refused || at == ExtraState.Missing
            KitSwitch(
                extraLabel(kind),
                extraTag(kind),
                on = at == ExtraState.On || at == ExtraState.Mixed,
                enabled = at != ExtraState.Mixed,
                onPress = { onSwitch(kind) },
            )
            KitText(
                extraLine(kind, at),
                if (off) KitType.body.copy(color = KitColors.warning) else KitType.small,
                tag = extraLineTag(kind),
                live = true,
            )
        }
    }
}

/** Commitment, Mixed mode only (docs/mobile-apps.md, step 7; the Pi's step 5): C as 16 groups of 4 hex characters. */
@Composable
fun Commitment(state: UiState, testRegistry: Boolean, onContinue: () -> Unit) {
    KitScreen(
        screenId(Screen.Commitment),
        testRegistry,
        actions = { KitButton("Continue", "continue", onClick = onContinue) },
    ) {
        Heading("Commitment C")
        KitText(state.commitment ?: "", KitType.hex, tag = "commitment_hex", whole = 4)
        KitText("Only verification runs need to write it down.", KitType.small)
    }
}

/**
 * Dice (docs/mobile-apps.md, step 8; the Pi's step 6): the 1 to 6 pad picks a face, Confirm pushes it
 * (disabled with no face picked and at 256 rolls, where the pad is disabled too), Undo takes the last
 * roll back; the screen shows the count and the bits, never the roll history, and says when the
 * minimum is reached, from when Done (disabled below it) makes the seed and opens the collision check.
 * The pick lives in the model's PadEntry, whose length is Compose state (Pads.kt): a face's press goes to
 * onKey (the model's padKey), and only what reads the pick redraws when it changes, never the pad.
 */
@Composable
fun Dice(
    state: UiState,
    pick: PadEntry,
    testRegistry: Boolean,
    onKey: (Char) -> Unit,
    onConfirm: () -> Unit,
    onUndo: () -> Unit,
    onDone: () -> Unit,
) {
    val dice = state.dice ?: return
    val open = dice.rolls < MAX_ROLLS
    KitScreen(
        screenId(Screen.Dice),
        testRegistry,
        actions = {
            Row(verticalAlignment = Alignment.CenterVertically) {
                KitText("Picked")
                BasicText(
                    if (pick.length == 1) keyLabel(pick.keyAt(0)) else "-",
                    Modifier.padding(horizontal = 16.dp).testTag("dice_pick"),
                    style = KitType.large,
                )
            }
            DicePad(enabled = open, onKey = onKey)
            KitPair("Undo", "Confirm") {
                KitButton("Undo", "undo", enabled = dice.rolls > 0, onClick = onUndo)
                KitButton(
                    "Confirm",
                    "confirm",
                    enabled = open && pick.length == 1,
                    onClick = onConfirm,
                )
            }
            KitButton("Done", "dice_done", enabled = dice.rolls >= dice.minimum, onClick = onDone)
        },
    ) {
        Heading("Dice")
        // The counts and their limits first, the notes under them: Done made the actions taller, and
        // what is scrolled out of view is not on screen to read.
        KitText(diceText(dice.rolls, dice.minimum, dice.millibits), tag = "dice_count", live = true)
        if (dice.rolls >= dice.minimum) {
            KitText("Minimum reached: Done makes the seed, or roll more, up to 256.", tag = "dice_minimum", live = true)
        }
        if (!open) {
            KitText("256 rolls: the most a seed takes.", tag = "dice_cap", live = true)
        }
        KitText("Roll a die, tap its face, then Confirm. Earlier rolls are never shown.", KitType.small)
        if (state.diceOnly) {
            KitText(DICE_ONLY, KitType.small, tag = "dice_only")
        }
    }
}
