package com.keepcrypt.entropy.screens

import com.keepcrypt.entropy.ffi.Core
import com.keepcrypt.entropy.ffi.Extra
import com.keepcrypt.entropy.ffi.Mode
import com.keepcrypt.entropy.ffi.Reply
import com.keepcrypt.entropy.ffi.Words
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlin.test.fail

/**
 * Device entropy's two switched extras (M8 Stage E1; docs/mobile-apps.md, "The camera and microphone
 * extras"), over the real slot: off on every entry; the phone's prompt only when switched on without its
 * permission; a refusal, a permission gone or a missing one leaves the switch off with its line, and the
 * ceremony goes on; exact bounds; every stop; late samples dropped and zeroed; no credit; none in
 * dice-only mode. That a sample reaches core is CameraReachesCoreTest's and MicrophoneReachesCoreTest's,
 * and that a fault halts the Extra...HaltTest classes', each in a JVM of its own. Each test leaves the
 * slot at home (wipeAll after it).
 */
class ExtrasTest {
    @AfterTest
    fun emptyTheSlot() {
        assertTrue(Core.wipeAll() is Reply.Done)
    }

    private fun collecting(): Rig {
        val rig = Rig().toHome().begin(Mode.Mixed, Words.Twelve)
        assertEquals(Screen.DeviceEntropy, rig.screen)
        return rig
    }

    private fun assertCollecting(message: String) {
        assertTrue(Core.deviceProgress() is Reply.Done, message)
    }

    private fun progress(): Pair<Int, Int> = when (val reply = Core.deviceProgress()) {
        is Reply.Done -> reply.value.creditedBits to reply.value.requiredBits
        else -> fail("the slot is not collecting")
    }

    private fun assertZeroed(bytes: ByteArray, message: String) {
        assertTrue(bytes.isNotEmpty() && bytes.all { it == 0.toByte() }, message)
    }

    private val PhoneExtra.size: Int get() = bytes.first

    /** Device entropy with kind switched on and one sample taken. */
    private fun running(kind: PhoneExtra): Rig {
        val rig = collecting()
        rig.switch(kind)
        assertEquals(ExtraState.On, rig.extraState(kind))
        assertTrue(rig.extra(kind).running)
        assertZeroed(rig.extra(kind).sample(kind.size), "a sample is zeroed once core has it")
        assertCollecting("the sample left the slot collecting")
        return rig
    }

    /** After a stop: the source stopped, and a late sample and a late failure go nowhere (the sample zeroed, no halt). */
    private fun assertStopped(rig: Rig, kind: PhoneExtra, message: String) {
        assertFalse(rig.extra(kind).running, message + ": the source stops")
        val screen = rig.screen
        assertZeroed(rig.extra(kind).sample(kind.size), message + ": a late sample is zeroed")
        assertEquals(0, rig.extra(kind).sample(0).size)
        rig.extra(kind).end(ExtraStop.Failed)
        assertEquals(screen, rig.screen, message + ": nothing late reaches the model")
    }

    @Test
    fun eachExtraIsItsOwnSourceAndBound() {
        assertEquals(Extra.PhoneCamera, PhoneExtra.PhoneCamera.source)
        assertEquals(Extra.PhoneMicrophone, PhoneExtra.PhoneMicrophone.source)
        assertEquals(30, PhoneExtra.PhoneCamera.bound)
        assertEquals(76_800..307_200, PhoneExtra.PhoneCamera.bytes)
        // 2 seconds of mono PCM16 at 44,100 Hz, in 20 chunks.
        assertEquals(2 * 2 * 44_100, PhoneExtra.PhoneMicrophone.bound * SOUND_CHUNK_BYTES)
        assertEquals(8_820..8_820, PhoneExtra.PhoneMicrophone.bytes)
    }

    @Test
    fun offOnEveryEntryAndNothingStartsOrAsksByItself() {
        val rig = collecting()
        for (kind in PhoneExtra.entries) {
            assertEquals(ExtraState.Off, rig.extraState(kind))
            assertEquals(0, rig.extra(kind).starts)
        }
        rig.switch(PhoneExtra.PhoneCamera)
        rig.switch(PhoneExtra.PhoneMicrophone)
        rig.phoneMicrophone.end(ExtraStop.Missing)
        repeat(EXTRA_FRAMES) { rig.phoneCamera.sample(PhoneExtra.PhoneCamera.size) }
        assertEquals(ExtraState.Mixed, rig.extraState(PhoneExtra.PhoneCamera))
        assertEquals(ExtraState.Missing, rig.extraState(PhoneExtra.PhoneMicrophone))
        rig.offline.set(false)
        rig.offline.set(true)
        rig.model.startOffline()
        rig.begin(Mode.Mixed, Words.Twelve)
        assertEquals(Screen.DeviceEntropy, rig.screen)
        for (kind in PhoneExtra.entries) assertEquals(ExtraState.Off, rig.extraState(kind), "off on the next entry")
        assertEquals(1, rig.phoneCamera.starts)
        assertEquals(1, rig.phoneMicrophone.starts)
        assertTrue(rig.permissions.asked.isEmpty(), "no prompt")
    }

    @Test
    fun theirPermissionIsAskedOnlyWhenSwitchedOnWithoutIt() {
        for (kind in PhoneExtra.entries) {
            val rig = collecting()
            rig.switch(kind)
            assertTrue(rig.permissions.asked.isEmpty(), "granted already: no prompt")
            assertTrue(rig.extra(kind).running)
            rig.switch(kind)
            rig.extra(kind).allowed = false
            rig.switch(kind)
            assertEquals(listOf(kind), rig.permissions.asked)
            assertEquals(ExtraState.Asking, rig.extraState(kind))
            assertFalse(rig.extra(kind).running, "nothing runs before the answer")
            for (other in PhoneExtra.entries) rig.switch(other)
            assertEquals(listOf(kind), rig.permissions.asked, "one prompt at a time")
            rig.model.extraAnswered(kind, true)
            assertEquals(ExtraState.On, rig.extraState(kind))
            assertTrue(rig.extra(kind).running)
            rig.model.wipeAll()
        }
    }

    @Test
    fun aRefusalLeavesItOffWithItsLineAndTheCeremonyGoesOn() {
        for (kind in PhoneExtra.entries) {
            val rig = collecting()
            rig.extra(kind).allowed = false
            repeat(2) {
                rig.switch(kind)
                rig.model.extraAnswered(kind, false)
                assertEquals(ExtraState.Refused, rig.extraState(kind))
            }
            assertEquals(2, rig.permissions.asked.size, "switched on again, it asks again (the system shows no prompt once refused for good)")
            assertEquals(0, rig.extra(kind).starts)
            assertCollecting("a refusal halts nothing")
            rig.model.deviceEntropyDone()
            assertEquals(Screen.Commitment, rig.screen, "the ceremony goes on")
            rig.model.wipeAll()
        }
    }

    @Test
    fun aSourceThatNeverRanIsOffWithItsLine() {
        for (kind in PhoneExtra.entries) {
            for ((why, shown) in listOf(ExtraStop.Refused to ExtraState.Refused, ExtraStop.Missing to ExtraState.Missing)) {
                val rig = collecting()
                rig.switch(kind)
                rig.extra(kind).end(why)
                assertEquals(shown, rig.extraState(kind))
                assertStopped(rig, kind, "ended before it ran")
                assertCollecting("nothing ran, so nothing halts")
                rig.model.deviceEntropyDone()
                assertEquals(Screen.Commitment, rig.screen, "the ceremony goes on")
                rig.model.wipeAll()
            }
        }
    }

    @Test
    fun eachStopsItselfAtItsExactBoundAndSaysItIsMixedIn() {
        for (kind in PhoneExtra.entries) {
            val rig = collecting()
            rig.switch(kind)
            repeat(kind.bound - 1) { assertZeroed(rig.extra(kind).sample(kind.bytes.last), "zeroed") }
            assertEquals(ExtraState.On, rig.extraState(kind), "one sample short of the bound")
            assertTrue(rig.extra(kind).running)
            rig.extra(kind).sample(kind.bytes.last)
            assertEquals(ExtraState.Mixed, rig.extraState(kind))
            assertStopped(rig, kind, "the bound")
            rig.switch(kind)
            assertEquals(ExtraState.Mixed, rig.extraState(kind), "mixed in, the switch does nothing more")
            assertEquals(1, rig.extra(kind).starts)
            rig.model.appLeft()
            assertEquals(ExtraState.Mixed, rig.extraState(kind), "nothing was running to switch off")
            rig.model.wipeAll()
        }
    }

    @Test
    fun theyAddNoCredit() {
        val rig = collecting()
        val before = progress()
        for (kind in PhoneExtra.entries) {
            rig.switch(kind)
            repeat(kind.bound) { rig.extra(kind).sample(kind.size) }
        }
        assertEquals(before, progress(), "the device leg's progress is as it was")
        rig.model.deviceEntropyDone()
        assertEquals(Screen.Commitment, rig.screen)
    }

    @Test
    fun switchedOffItStopsAndOnAgainItIsARunOfItsOwn() {
        for (kind in PhoneExtra.entries) {
            val rig = running(kind)
            val first = rig.extra(kind).receiver()
            rig.switch(kind)
            assertEquals(ExtraState.Off, rig.extraState(kind))
            assertStopped(rig, kind, "switched off")
            rig.switch(kind)
            assertEquals(2, rig.extra(kind).starts)
            val late = ByteArray(kind.size) { 9 }
            repeat(kind.bound) { first(late) }
            assertZeroed(late, "the first run's sample is zeroed")
            assertEquals(ExtraState.On, rig.extraState(kind), "and counts for no other run")
            rig.model.wipeAll()
        }
    }

    @Test
    fun continueStopsItBeforeTheCommitment() {
        for (kind in PhoneExtra.entries) {
            val rig = running(kind)
            var stillCollecting = false
            rig.extra(kind).atStop = { stillCollecting = Core.deviceProgress() is Reply.Done }
            rig.model.deviceEntropyDone()
            assertEquals(Screen.Commitment, rig.screen)
            assertTrue(stillCollecting, "it stopped before the commitment")
            assertStopped(rig, kind, "Continue")
            assertTrue(Core.commitment() is Reply.Done, "nothing reached core after the commitment")
            rig.model.wipeAll()
        }
    }

    @Test
    fun goingOnlineAndTheIdleWipeStopIt() {
        for (kind in PhoneExtra.entries) {
            val online = running(kind)
            online.offline.set(false)
            online.assertDiscarded(Notice.Offline)
            assertStopped(online, kind, "going online")
            val idle = running(kind)
            idle.clock.now += Timers.WIPE_MILLIS
            idle.model.tick()
            idle.assertDiscarded(Notice.Idle)
            assertStopped(idle, kind, "the idle wipe")
        }
    }

    @Test
    fun wipeAllStopsIt() {
        for (kind in PhoneExtra.entries) {
            val rig = running(kind)
            rig.model.wipeAll()
            assertStopped(rig, kind, "wipeAll")
            assertTrue(Core.selfTest() is Reply.Done, "wipeAll emptied the slot")
        }
    }

    @Test
    fun leavingTheAppStopsItAndOnlyCoversTheScreen() {
        for (kind in PhoneExtra.entries) {
            val rig = running(kind)
            rig.model.appLeft()
            assertEquals(ExtraState.Off, rig.extraState(kind), "the switch shows off")
            assertStopped(rig, kind, "leaving the app")
            assertEquals(Overlay.Cover, rig.model.state.value.overlay, "Device entropy is Public: the cover alone")
            rig.model.appReturned()
            rig.switch(kind)
            assertFalse(rig.extra(kind).running, "covered, the switch takes no press")
            rig.model.dismissOverlay()
            assertEquals(Screen.DeviceEntropy, rig.screen)
            assertCollecting("the session stays")
            rig.switch(kind)
            assertTrue(rig.extra(kind).running)
            // A stop that is no leaving (the picker rule's) stops it too.
            rig.model.pickerOpened()
            rig.model.appLeft()
            assertNull(rig.model.state.value.overlay)
            assertEquals(ExtraState.Off, rig.extraState(kind))
            assertStopped(rig, kind, "a stop under a picker")
            rig.model.wipeAll()
        }
    }

    @Test
    fun aPromptNeitherWipesNorCoversAndItsAnswerAfterALeavingGoesNowhere() {
        for (kind in PhoneExtra.entries) {
            val rig = collecting()
            rig.extra(kind).allowed = false
            rig.switch(kind)
            // The prompt only pauses the activity; its answer comes, then the resume.
            rig.model.extraAnswered(kind, true)
            rig.model.appResumed()
            assertEquals(ExtraState.On, rig.extraState(kind))
            assertNull(rig.model.state.value.overlay)
            assertCollecting("the prompt wiped nothing")
            rig.switch(kind)
            // Left while the prompt is up: the answer is nobody's.
            rig.switch(kind)
            rig.model.appLeft()
            assertEquals(ExtraState.Off, rig.extraState(kind))
            rig.model.extraAnswered(kind, true)
            assertFalse(rig.extra(kind).running)
            rig.model.appReturned()
            rig.model.dismissOverlay()
            // Lost, its answer (a recreation's): the next resume leaves the switch off and free.
            rig.switch(kind)
            rig.model.appResumed()
            assertEquals(ExtraState.Off, rig.extraState(kind))
            // After Continue, it is nobody's either.
            rig.switch(kind)
            rig.model.deviceEntropyDone()
            rig.model.extraAnswered(kind, true)
            assertEquals(Screen.Commitment, rig.screen)
            assertEquals(1, rig.extra(kind).starts)
            rig.model.wipeAll()
        }
    }

    @Test
    fun neverInDiceOnlyModeNorOffDeviceEntropy() {
        val rig = Rig().toHome()
        for (kind in PhoneExtra.entries) {
            rig.switch(kind)
            rig.model.extraAnswered(kind, true)
        }
        rig.begin(Mode.DiceOnly, Words.Twelve)
        assertEquals(Screen.Dice, rig.screen)
        for (kind in PhoneExtra.entries) {
            rig.switch(kind)
            rig.model.extraAnswered(kind, true)
            assertEquals(0, rig.extra(kind).starts)
            assertEquals(ExtraState.Off, rig.extraState(kind))
        }
        assertTrue(rig.permissions.asked.isEmpty())
        assertTrue(Core.diceProgress() is Reply.Done, "still rolling")
    }

    @Test
    fun theSmallestOfferedFrameBetween320x240And640x480InAnyOrder() {
        val offered = listOf(1920 to 1080, 640 to 480, 352 to 288, 320 to 240, 176 to 144, 720 to 480).map { FrameSize(it.first, it.second) }
        assertEquals(FrameSize(320, 240), smallestFrame(offered))
        assertEquals(FrameSize(320, 240), smallestFrame(offered.reversed()))
        assertEquals(FrameSize(640, 480), smallestFrame(listOf(FrameSize(640, 480), FrameSize(1280, 720), FrameSize(240, 320))))
        val tied = listOf(FrameSize(480, 320), FrameSize(400, 384), FrameSize(320, 480))
        assertEquals(FrameSize(320, 480), smallestFrame(tied), "of one area, the narrower")
        assertEquals(FrameSize(320, 480), smallestFrame(tied.reversed()))
        assertNull(smallestFrame(listOf(FrameSize(319, 240), FrameSize(320, 239), FrameSize(641, 480), FrameSize(640, 481))))
        assertNull(smallestFrame(emptyList()))
    }

    @Test
    fun eachStateHasItsLine() {
        assertEquals(
            "Cover the camera lens, then switch this on: up to 30 frames are mixed in.",
            extraLine(PhoneExtra.PhoneCamera, ExtraState.Off),
        )
        for (kind in PhoneExtra.entries) {
            val named = if (kind == PhoneExtra.PhoneCamera) "camera" else "microphone"
            assertEquals("The phone did not allow the $named. The ceremony goes on without it.", extraLine(kind, ExtraState.Refused))
            assertEquals("This phone has no $named the app can use. The ceremony goes on without it.", extraLine(kind, ExtraState.Missing))
            assertTrue("mixed in" in extraLine(kind, ExtraState.Mixed))
            assertEquals("Use the $named", extraLabel(kind))
        }
        assertTrue("off by default" in EXTRAS_NOTE && "no credit" in EXTRAS_NOTE)
    }
}
