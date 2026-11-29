package com.keepcrypt.entropy

import android.Manifest
import android.os.Bundle
import android.os.Process
import android.os.SystemClock
import androidx.activity.OnBackPressedCallback
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Box
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.lifecycleScope
import com.keepcrypt.entropy.camera.GoAheadScanner
import com.keepcrypt.entropy.files.Documents
import com.keepcrypt.entropy.screens.CeremonyModel
import com.keepcrypt.entropy.screens.ExtraPermissions
import com.keepcrypt.entropy.screens.PhoneExtra
import com.keepcrypt.entropy.screens.PressGuard
import com.keepcrypt.entropy.screens.Screen
import com.keepcrypt.entropy.screens.Screens
import com.keepcrypt.entropy.secure.SecureActivity
import kotlinx.coroutines.launch

/**
 * The app's one activity (tasks/todo.md, M5 groups 4, 13, 14 and 15), under SecureActivity's
 * protection: the shared screens over the ceremony model, which CeremonyHolder keeps across
 * a recreation. A phone's configuration changes (a rotation, the font scale, night mode) recreate nothing: the
 * manifest keeps the activity portrait and has it handle them in place, Compose redrawing (Q77). Each start shows First launch first, with no core call; its Continue runs
 * the real self-test through the bridge (behind the self-test's screen), then Go offline (lead
 * decision M5-50). The app's comings and goings, the recording reports and accessibility reading go to the model, and so
 * does the system Back, always (the model goes back only where nothing is lost, and otherwise does
 * nothing, so Back never leaves a ceremony or the app). Go offline's button opens the airplane-mode
 * settings through AirplaneModeSettings. The scan screen's scanner is GoAheadScanner, whose CAMERA
 * prompt is registered here, in onCreate, before the activity starts, as the activity-result API
 * requires: a launcher of the one kind the gate allows (KtIntent), written whole on one line, beside the one
 * import line of its contracts' class that the gate allows; Device entropy's two switched extras have one each
 * (extraPermissions), whose answers go to the model; leaving the app stops a scan at once
 * (group 16). The backup's, Check a backup's and Load registry snapshot's document pickers are Documents
 * (files/Documents.kt, group 18), made here in onCreate too, whose constructor registers their three
 * launchers there, where the gate allows the document contracts; their answers go to the model. While the model holds
 * a session, a checked backup or Check a backup's file and entries (CeremonyModel.held), the window keeps the screen
 * on (lead decision M5-72 (b)): a screen timeout stops the activity, which is leaving the app, and would discard a
 * words page while its insert is punched. The flag is the decor view's keepScreenOn, which its window's
 * FLAG_KEEP_SCREEN_ON follows, set and cleared as that state changes, never by a timer (KtWindow refuses a call that
 * clears window flags, one that replaces them but SecureActivity's own and a new layout, so keepScreenOn is the way to
 * clear it here). Compose test tags are resource ids in the test-registry APK alone (TEST_REGISTRY; Q84), where the
 * shell's own UI dumps find nodes by them (scripts/android-local.sh's camera check): the shipping APK's nodes carry no
 * id that names what they hold, and the instrumented tests read the tags in-process instead (their Tags). Compose
 * itself still offers a tagged node's tag as extra data to an accessibility service that asks (CaptureTest's probe).
 * There is one instance (the manifest's launchMode singleTask, Stage U's commit U2a): a second start reaches this
 * activity, whose launcher intent needs nothing done, so no second ceremony model runs beside this one; only an intent
 * with FLAG_ACTIVITY_CLEAR_TASK replaces it, finishing this one, whose model's end wipes the slot (lead decision M5-74).
 */
class MainActivity : SecureActivity() {
    /**
     * The screen on display, set once it is composed: the capture harness's drawn-screen proof
     * (group 6) reads it before it waits for a frame. Main thread only.
     */
    var shownScreen: Screen? = null
        private set

    /**
     * What this activity's onCreate was given, for the instrumentation's probe of a start after a kill (Stage U's
     * U2j): whether a saved-state Bundle came (SecureActivity never reads one) and, if it holds any, its keys (the
     * framework's names, never a value), the launching intent's action and flags. Fixed facts, nothing of a
     * session. Main thread only.
     */
    var createdWith: String = ""
        private set

    /**
     * The screens' press guard (Stage U's U2i, M5-79), the activity's so the instrumentation can read when it
     * admits a touch (Ui.on waits for it). Main thread only.
     */
    val pressGuard = PressGuard()

    /** The ceremony model; the instrumentation drives it as the screens do (group 6). Main thread only. */
    lateinit var model: CeremonyModel
        private set

    /** The scan screen's go-ahead QR scanner, this activity's (its prompt is). Main thread only. */
    private lateinit var scanner: GoAheadScanner

    @OptIn(ExperimentalComposeUiApi::class)
    override fun onCreate(savedInstanceState: Bundle?) {
        createdWith = bundled(savedInstanceState) + ", action " + intent.action + ", flags 0x" + Integer.toHexString(intent.flags)
        super.onCreate(savedInstanceState)
        model = ViewModelProvider(this)[CeremonyHolder::class.java].model
        onBackPressedDispatcher.addCallback(
            this,
            object : OnBackPressedCallback(true) {
                override fun handleOnBackPressed() {
                    model.back()
                }
            },
        )
        val airplaneSettings = AirplaneModeSettings(this)
        scanner = GoAheadScanner(this)
        scanner.permission = registerForActivityResult(ActivityResultContracts.RequestPermission()) { scanner.answered(it) }
        val extras = extraPermissions()
        val documents = Documents(this, model::backupPlaced, model::backupPicked, model::snapshotPicked)
        lifecycleScope.launch { model.held.collect { window.decorView.keepScreenOn = it } }
        setContent {
            Box(Modifier.semantics { testTagsAsResourceId = TEST_REGISTRY }) {
                Screens(
                    model,
                    airplaneSettings,
                    scanner,
                    documents,
                    extras,
                    onClose = this@MainActivity::closeApp,
                    onShown = { shownScreen = it },
                    guard = pressGuard,
                    uptimeMillis = SystemClock::uptimeMillis,
                )
            }
        }
    }

    /**
     * Device entropy's two permission prompts (M8 Stage E1), registered in onCreate as the scanner's is, each on one
     * line as the gate's KtIntent reads it; each answer goes to the model, which shows no prompt but for a switch.
     */
    private fun extraPermissions(): ExtraPermissions {
        val camera = registerForActivityResult(ActivityResultContracts.RequestPermission()) { model.extraAnswered(PhoneExtra.PhoneCamera, it) }
        val microphone = registerForActivityResult(ActivityResultContracts.RequestPermission()) { model.extraAnswered(PhoneExtra.PhoneMicrophone, it) }
        return ExtraPermissions { kind ->
            when (kind) {
                PhoneExtra.PhoneCamera -> camera.launch(Manifest.permission.CAMERA)
                PhoneExtra.PhoneMicrophone -> microphone.launch(Manifest.permission.RECORD_AUDIO)
            }
        }
    }

    /** How createdWith names state: none, empty, or the keys it holds (the framework's names, never a value). */
    private fun bundled(state: Bundle?): String = when {
        state == null -> "no Bundle"
        state.isEmpty -> "an empty saved-state Bundle"
        else -> "a saved-state Bundle holding " + state.keySet().sorted().joinToString(",")
    }

    override fun onDestroy() {
        scanner.shutDown()
        super.onDestroy()
    }

    override fun onAppReturned() {
        model.appReturned()
    }

    override fun onAppResumed() {
        model.appResumed()
    }

    /** Leaving the app stops a scan at once: Compose recomposes nothing while the activity is stopped, so the scan screen cannot. */
    override fun onAppLeft() {
        scanner.stop()
        model.appLeft()
    }

    override fun onRecordingChanged(visible: Boolean) {
        model.recordingChanged(visible)
    }

    /** A person reading the screens through an accessibility service is input for the idle time, as a touch is (Q80 (b)). */
    override fun onAccessibilityReading() {
        model.reading()
    }

    /**
     * The stop screen's "Close app": the task leaves the recents list, then the process ends, so its
     * halted slot goes with it and the next start's self-test (First launch's Continue) runs on a new one.
     */
    private fun closeApp() {
        finishAndRemoveTask()
        Process.killProcess(Process.myPid())
    }
}
