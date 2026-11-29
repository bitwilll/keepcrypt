package com.keepcrypt.entropy

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.uiautomator.Until
import com.keepcrypt.entropy.Capture.PERMISSION_PROMPT
import com.keepcrypt.entropy.Capture.PROMPT_DENY
import com.keepcrypt.entropy.Capture.finish
import com.keepcrypt.entropy.Capture.launch
import com.keepcrypt.entropy.Capture.onMain
import com.keepcrypt.entropy.Capture.pass
import com.keepcrypt.entropy.Capture.probe
import com.keepcrypt.entropy.Capture.shellText
import com.keepcrypt.entropy.Ui.await
import com.keepcrypt.entropy.Ui.awaitText
import com.keepcrypt.entropy.Ui.device
import com.keepcrypt.entropy.Ui.on
import com.keepcrypt.entropy.Ui.tap
import com.keepcrypt.entropy.ffi.Mode
import com.keepcrypt.entropy.ffi.Words
import com.keepcrypt.entropy.screens.ExtraState
import com.keepcrypt.entropy.screens.PhoneExtra
import com.keepcrypt.entropy.screens.Screen
import com.keepcrypt.entropy.screens.extraLabel
import com.keepcrypt.entropy.screens.extraLine
import com.keepcrypt.entropy.screens.extraLineTag
import com.keepcrypt.entropy.screens.extraTag
import com.keepcrypt.entropy.screens.switchText
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Device entropy's two switched extras refused by the system's own prompts (M8 Stage E1), on the shipping app:
 * each permission revoked and its user flags cleared first, so the system asks, and only once its switch is pressed.
 * Both switches start off with no prompt; each is pressed and its prompt denied twice, which the system keeps
 * ("don't ask again" on Android 11 and later): the switch stays off and its line says so; a third press is refused
 * with no prompt. The screen stays, uncovered (a prompt is no leaving), and Continue reaches the commitment. Both
 * permissions are put back (revoked, their flags cleared) in a finally. Setup to Device entropy goes through the
 * model's entry points, as ScanRefusedTest's; the switches, the prompts and Continue are pressed on the screen.
 */
@RunWith(AndroidJUnit4::class)
class ExtraRefusedTest {
    private val pkg get() = Capture.instrumentation.targetContext.packageName

    @Test
    fun eachExtraDeniedTwiceStaysOffThenAsksNoMoreAndTheCeremonyGoesOn() {
        reset()
        try {
            Capture.whileOffline {
                val activity = toDeviceEntropy()
                assertFalse("a permission prompt on Device entropy before a switch", device.hasObject(PERMISSION_PROMPT))
                for (kind in PhoneExtra.entries) {
                    awaitText(extraTag(kind), switchText(extraLabel(kind), on = false))
                    for (time in 1..2) {
                        tap(extraTag(kind))
                        val deny = device.wait(Until.findObject(PROMPT_DENY), 10_000)
                            ?: throw AssertionError(extraLabel(kind) + ", press " + time + ": the system's prompt did not show")
                        Capture.denyPrompt(device, deny)
                        assertRefused(activity, kind)
                        probe("${extraLabel(kind)}, press $time: the prompt denied; " + Capture.permission(pkg, permission(kind)).state)
                    }
                    // A press that shows no prompt is answered at once: the model asks, then shows the refusal again.
                    tap(extraTag(kind))
                    assertFalse("a third press asked again after two denials", device.wait(Until.hasObject(PERMISSION_PROMPT), 2_000) == true)
                    assertRefused(activity, kind)
                }
                tap("continue")
                on(activity, Screen.Commitment)
                pass("each extra denied twice: off, its line shown, a third press refused with no prompt; the ceremony goes on to the commitment")
                finish(activity)
            }
        } finally {
            reset()
        }
    }

    /** Device entropy in front, uncovered, kind's switch off and refused, its line saying so. */
    private fun assertRefused(activity: MainActivity, kind: PhoneExtra) {
        await(extraLabel(kind) + " refused", 10) { onMain { activity.model.state.value.extra(kind) == ExtraState.Refused } }
        on(activity, Screen.DeviceEntropy)
        assertEquals("the prompt covered the screen", null, onMain { activity.model.state.value.overlay })
        awaitText(extraTag(kind), switchText(extraLabel(kind), on = false))
        awaitText(extraLineTag(kind), extraLine(kind, ExtraState.Refused))
    }

    private fun permission(kind: PhoneExtra): String = when (kind) {
        PhoneExtra.PhoneCamera -> "android.permission.CAMERA"
        PhoneExtra.PhoneMicrophone -> "android.permission.RECORD_AUDIO"
    }

    /** Both permissions revoked and their user-set and user-fixed flags cleared, so a switch asks as on a fresh install. */
    private fun reset() {
        for (kind in PhoneExtra.entries) {
            shellText("pm revoke " + pkg + " " + permission(kind))
            shellText("pm clear-permission-flags " + pkg + " " + permission(kind) + " user-set user-fixed")
        }
    }

    /** A new MainActivity through the self-test and Go offline to Device entropy of a new 12-word seed, through the model. */
    private fun toDeviceEntropy(): MainActivity {
        val activity = launch()
        await("First launch", 10) { onMain { activity.shownScreen } == Screen.FirstLaunch }
        onMain { activity.model.firstLaunchDone() }
        await("Go offline: the start-up self-test passed", Ui.START_SECONDS) { onMain { activity.shownScreen } == Screen.GoOffline }
        await("the app reads airplane mode on and Wi-Fi off", 30) { onMain { activity.model.state.value.offline } }
        onMain {
            activity.model.startOffline()
            activity.model.chooseMode(Mode.Mixed)
            activity.model.chooseLength(Words.Twelve)
        }
        on(activity, Screen.DeviceEntropy, Ui.START_SECONDS)
        assertTrue("an extra is not off on entry", onMain { PhoneExtra.entries.all { activity.model.state.value.extra(it) == ExtraState.Off } })
        return activity
    }
}
