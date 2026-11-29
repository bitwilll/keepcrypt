package com.keepcrypt.entropy

import android.graphics.Rect
import android.os.Build
import android.os.SystemClock
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.uiautomator.By
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import com.keepcrypt.entropy.Capture.finish
import com.keepcrypt.entropy.Capture.launch
import com.keepcrypt.entropy.Capture.onMain
import com.keepcrypt.entropy.Capture.pass
import com.keepcrypt.entropy.Capture.probe
import com.keepcrypt.entropy.Capture.shellText
import com.keepcrypt.entropy.GateSeeds.DICE_50_ROLLS
import com.keepcrypt.entropy.Ui.await
import com.keepcrypt.entropy.Ui.device
import com.keepcrypt.entropy.ffi.Core
import com.keepcrypt.entropy.ffi.Mode
import com.keepcrypt.entropy.ffi.Reply
import com.keepcrypt.entropy.ffi.Words
import com.keepcrypt.entropy.screens.Notice
import com.keepcrypt.entropy.screens.REDACTED_LINE
import com.keepcrypt.entropy.screens.Screen
import com.keepcrypt.entropy.screens.screenId
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.util.regex.Pattern

/**
 * Android 15's screen-recording callback on a real recording (tasks/todo.md, M7 D4b), on the shipping app in
 * android-emulator.sh's registry part, made on API 36 (lead decision M7-11; on API 34, which has no such callback, it
 * only says so). The callback fires only for a MediaProjection (adb's screenrecord never fires it), so the test
 * starts SystemUI's own screen recorder, a MediaProjection of the whole screen, from its Quick Settings tile: no
 * recorder of our own, so no service or notification in any APK (rule 9's gate). The tile is found by paging
 * Quick Settings with the shell's motion events (tapTile says why).
 * The recording starts before the app does, since leaving the app on a Protected screen discards the session and
 * Quick Settings may count as leaving. The app's words page, past the privacy gate, must then show the redacted
 * placeholder (REDACTED_LINE) and the model must hold the recording. Once the recording is stopped from its tile the
 * model must drop it and the placeholder go; Quick Settings over the app may stop the activity, so the page is
 * either back with the session kept or the session discarded at once (Home, notice Left; kc37 at API 37 does this).
 * Setup to the words goes through the model's entry points (an edge test, as AwayTest's). Only screen ids
 * and states are printed. The recording is stopped however the test ends; a failure to stop it after another failure
 * is added to that one, never put in its place (run 46192943736 and the next two showed only the second).
 */
@RunWith(AndroidJUnit4::class)
class RecordingTest {

    @Test
    fun aRecordingHidesTheWordsPageAndItsEndShowsItAgain() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.VANILLA_ICE_CREAM) {
            pass("the screen-recording callback is Android 15's; not made at API " + Build.VERSION.SDK_INT)
            return
        }
        try {
            Capture.whileOffline {
                startRecorder()
                val activity = toWords()
                await("the model holds the recording", 20) { onMain { activity.model.state.value.recording } }
                val redacted = device.wait(Until.findObject(By.res("redacted")), 10_000)
                    ?: throw AssertionError("the words page did not show the redacted placeholder while recorded")
                assertTrue(
                    "the placeholder does not say REDACTED_LINE",
                    device.hasObject(By.text(REDACTED_LINE)),
                )
                probe("recording on: screen " + screenId(onMain { activity.model.state.value.screen }) + ", placeholder shown (" + redacted.resourceName + ")")
                stopRecorder()
                await("the model drops the recording once it ends", 20) { onMain { !activity.model.state.value.recording } }
                assertTrue(
                    "the placeholder stayed after the recording ended",
                    device.wait(Until.gone(By.res("redacted")), 10_000) == true,
                )
                // Quick Settings, opened over the app to stop the recording, may stop the activity: leaving a
                // Protected screen then discards the session at once (Home, notice Left), as the app's rule says.
                // Either outcome is right; any other is not.
                val state = onMain { activity.model.state.value }
                val kept = state.screen == Screen.Words && !state.gate
                val discarded = state.screen == Ui.discardedTo(offline = true) && state.notice == Notice.Left
                assertTrue(
                    "after the recording neither the words page nor a discard: screen " + screenId(state.screen) +
                        ", gate " + state.gate + ", overlay " + state.overlay + ", notice " + state.notice,
                    kept || discarded,
                )
                if (discarded) {
                    assertTrue("the slot is not at home: the session was not discarded", Core.selfTest() is Reply.Done)
                }
                pass(
                    "a real recording (MediaProjection, the whole screen): the words page redacted while recorded; once it ended, " +
                        if (kept) "the page shown again, the session kept" else "the session discarded (Quick Settings over the app left it), Home saying why",
                )
                finish(activity)
            }
        } catch (first: Throwable) {
            try {
                stopRecorder()
            } catch (later: Throwable) {
                first.addSuppressed(later)
            }
            // A failure with Quick Settings open leaves it over the next test's app (kc37: MixedJourneyTest).
            shellText("cmd statusbar collapse")
            throw first
        }
        stopRecorder()
    }

    /**
     * SystemUI's own screen recorder started: its Quick Settings tile (on whichever page of the image's default
     * tiles holds it), then the dialog's Start for the whole screen; a MediaProjection of SystemUI's must then run.
     * The API 36 image's dialog opens on "Record one app" (Cancel, Next; kc36 locally): where the dialog has that mode
     * spinner, the whole screen is chosen in it first, and its button then reads "Record screen".
     */
    private fun startRecorder() {
        tapTile()
        val mode = device.wait(Until.findObject(By.res(MODES)), 5_000)
        if (mode != null) {
            mode.click()
            val whole = device.wait(Until.findObject(By.text(WHOLE)), 5_000)
                ?: throw AssertionError("the recorder's mode spinner offered no whole-screen choice; SystemUI shows: " + systemUiLabels())
            whole.click()
            if (device.wait(Until.hasObject(By.res(MODES).hasDescendant(By.text(WHOLE))), 5_000) != true) {
                throw AssertionError("the recorder's mode spinner did not take the whole screen; SystemUI shows: " + systemUiLabels())
            }
        }
        val start = device.wait(Until.findObject(By.text(START).clickable(true)), 10_000)
            ?: device.findObject(By.desc(START).clickable(true))
            ?: device.findObject(By.text(START))
            ?: device.findObject(By.desc(START))
            ?: throw AssertionError("the screen recorder's dialog did not show its Start; SystemUI shows: " + systemUiLabels())
        start.click()
        await("SystemUI's projection runs", 30) { recording() }
        shellText("cmd statusbar collapse")
        probe("recorder: SystemUI's screen recorder started from its tile, its projection running")
    }

    /** The recorder stopped from its tile (a running recording's tile ends it). */
    private fun stopRecorder() {
        if (recording()) {
            tapTile()
            await("SystemUI's projection ends", 30) { !recording() }
            shellText("cmd statusbar collapse")
        }
    }

    /**
     * Quick Settings opened in full and the screen-record tile pressed, found by its label or description on the
     * first page or, turning the tile pager a page at a time, on the pages after. Run 45030614916 and kc36 locally
     * (the API 36 image's SystemUI): writing sysui_qs_tiles does nothing there (SystemUI writes its own list back at
     * once; cmd statusbar set-tiles does nothing either), and UI Automator's swipe never turned the pager, where the
     * shell's input across the same pager does (on kc37 too); a first expand may also open only the shade's top tiles, with no pager. So the full panel
     * is awaited (expanded again if it is not there) and the page dragged inside the pager's own bounds.
     * A drag released at rest turns the page only past six tenths of it, and a faster one by its speed. The shell's
     * 300 ms swipe over 14 twentieths of the pager (459 px of the screen's 720, less the touch slop) was right at that
     * line: idle, its speed turned the page; on a busy device the speed was lost and the page went back (runs
     * 46202392637 and 46208288839, CI's emulator drawing in software while it records; kc36 with 16 busy loops, 5 of 14
     * turned; screenshots taken during it show the page dragged, then back). So the drag is slow, held a second before
     * its release and 18 twentieths long. It is made up to DRAGS times, until the tile is there: the tile is the
     * check, and no tile at the end fails.
     */
    private fun tapTile() {
        expandedSettings()
        for (drags in 0..DRAGS) {
            if (device.wait(Until.hasObject(By.desc(TILE)), 3_000) == true || device.hasObject(By.text(TILE))) {
                tileAtRest(drags).click()
                return
            }
            if (drags == DRAGS) break
            val pager = pager()
            val before = systemUiLabels(pager)
            drag(pager)
            val deadline = SystemClock.uptimeMillis() + 5_000
            while (systemUiLabels(pager) == before && SystemClock.uptimeMillis() < deadline) {
                SystemClock.sleep(250)
                device.waitForIdle()
            }
        }
        throw AssertionError(
            "Quick Settings showed no screen-record tile after " + DRAGS + " drags; windows on screen, top first: " +
                Capture.windowsOnScreen().joinToString("; ") + "; the pager shows: " + systemUiLabels(pager()) +
                "; SystemUI shows: " + systemUiLabels(),
        )
    }

    /**
     * The tile once it has stopped moving: found at the same place twice, a quarter of a second apart. Its label
     * shows while its page still slides into place, and a press on it then is lost: kc37, one run a cold boot, 16 boots
     * each, the press at first sight lost in 7 and the press at rest in none (places read on the way, in some).
     */
    private fun tileAtRest(drags: Int): UiObject2 {
        val places = ArrayList<Rect>()
        repeat(20) {
            val tile = device.findObject(By.desc(TILE)) ?: device.findObject(By.text(TILE))
            val place = tile?.visibleBounds
            if (tile != null && place == places.lastOrNull()) {
                probe("recorder: its tile at rest after " + drags + " drags, at " + places)
                return tile
            }
            if (place != null) places.add(place)
            SystemClock.sleep(250)
        }
        throw AssertionError("the screen-record tile never came to rest: " + places)
    }

    /** One page dragged to the left across [pager] in single motion events, held still for a second, then let go. */
    private fun drag(pager: Rect) {
        fun event(action: String, twentieth: Int) =
            shellText("input motionevent " + action + " " + (pager.left + pager.width() * twentieth / 20) + " " + pager.centerY())
        event("DOWN", 19)
        for (twentieth in 18 downTo 1) event("MOVE", twentieth)
        SystemClock.sleep(1_000)
        event("UP", 1)
    }

    /** Quick Settings' tile pager: the smallest scrollable of SystemUI's. */
    private fun pager(): Rect = device.findObjects(By.pkg(SYSTEMUI).scrollable(true)).map { it.visibleBounds }
        .minByOrNull { it.width() * it.height() }
        ?: throw AssertionError("Quick Settings has no scrollable tile pager; SystemUI shows: " + systemUiLabels())

    /**
     * Quick Settings expanded in full, told by its Edit control (the shade's top tiles alone have none, on kc36 and
     * kc37; kc37 has no page indicator), collapsed and expanded again up to three times.
     */
    private fun expandedSettings() {
        repeat(3) {
            shellText("cmd statusbar expand-settings")
            if (device.wait(Until.hasObject(By.pkg(SYSTEMUI).desc(FULL)), 5_000) == true) {
                SystemClock.sleep(500)
                return
            }
            shellText("cmd statusbar collapse")
            SystemClock.sleep(1_000)
        }
        throw AssertionError("Quick Settings never opened in full (no Edit control); SystemUI shows: " + systemUiLabels())
    }

    /** Every text and description SystemUI's windows show (the window hierarchy's), or those inside [bounds] alone. */
    private fun systemUiLabels(bounds: Rect? = null): String {
        val out = java.io.ByteArrayOutputStream()
        device.dumpWindowHierarchy(out)
        val label = Regex("(?:text|content-desc)=\"([^\"]+)\"")
        return Regex("<node [^>]*>").findAll(out.toString("UTF-8")).map { it.value }
            .filter { it.contains("package=\"$SYSTEMUI\"") }
            .filter { node -> bounds == null || within(bounds, node) }
            .flatMap { node -> label.findAll(node).map { it.groupValues[1] } }
            .distinct().take(60).joinToString(" | ")
    }

    /** Whether a hierarchy dump's node lies inside [bounds], by its own bounds="[l,t][r,b]". */
    private fun within(bounds: Rect, node: String): Boolean {
        val at = Regex("bounds=\"\\[(-?\\d+),(-?\\d+)\\]\\[(-?\\d+),(-?\\d+)\\]\"").find(node)
            ?: throw AssertionError("a node of the window hierarchy has no bounds")
        val (left, top, right, bottom) = at.groupValues.drop(1).map { it.toInt() }
        return bounds.contains(Rect(left, top, right, bottom))
    }

    private fun recording(): Boolean = shellText("dumpsys media_projection").contains(SYSTEMUI)

    /** A new MainActivity through First launch and Go offline to the words of dice-50-words12, its gate passed, through the model. */
    private fun toWords(): MainActivity {
        val activity = launch()
        await("First launch", 10) { onMain { activity.shownScreen } == Screen.FirstLaunch }
        onMain { activity.model.firstLaunchDone() }
        await("Go offline: the start-up self-test passed", Ui.START_SECONDS) { onMain { activity.shownScreen } == Screen.GoOffline }
        await("the app reads airplane mode on and Wi-Fi off", 30) { onMain { activity.model.state.value.offline } }
        onMain {
            activity.model.startOffline()
            activity.model.chooseMode(Mode.DiceOnly)
            activity.model.chooseLength(Words.Twelve)
        }
        await("the dice", Ui.START_SECONDS) { onMain { activity.model.state.value.screen } == Screen.Dice }
        onMain {
            for (roll in DICE_50_ROLLS.repeat(9).take(50)) {
                activity.model.dicePick.replace(roll)
                activity.model.confirmRoll()
            }
            activity.model.diceDone()
        }
        await("the check prompt", Ui.START_SECONDS) { onMain { activity.model.state.value.screen } == Screen.CheckPrompt }
        onMain {
            activity.model.skip()
            activity.model.skipConfirmed()
            activity.model.showWords()
            activity.model.passGate()
        }
        await("the words page past its gate", 10) { onMain { activity.model.state.value.let { it.screen == Screen.Words && !it.gate } } }
        return activity
    }

    private companion object {
        const val SYSTEMUI = "com.android.systemui"

        /** The Quick Settings pages past the first that are searched for the tile. */
        const val DRAGS = 8

        /** The full Quick Settings panel's Edit control, by its description ("Edit order of Quick Settings."). */
        val FULL: Pattern = Pattern.compile("(?i)edit order of quick settings.*")

        /** The screen recorder's tile, by its label. */
        val TILE: Pattern = Pattern.compile("(?i)screen record.*")

        /** The recorder dialog's mode spinner (one app or the whole screen), and its whole-screen choice. */
        const val MODES = "com.android.systemui:id/screen_share_mode_options"
        val WHOLE: Pattern = Pattern.compile("(?i)record (this|entire) screen")

        /**
         * The system dialog's button: "Start" or "Start recording" from Android 14, "Start now" before, "Record
         * screen" once the API 36 image's spinner has the whole screen.
         */
        val START: Pattern = Pattern.compile("(?i)start( now| recording)?|record screen")
    }
}
