package com.keepcrypt.entropy.screens

import com.keepcrypt.entropy.ffi.Core
import com.keepcrypt.entropy.ffi.Mode
import com.keepcrypt.entropy.ffi.Reply
import com.keepcrypt.entropy.ffi.Words
import com.keepcrypt.entropy.screens.games.SNAKE_CELLS
import com.keepcrypt.entropy.screens.games.SnakeHeading
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlin.test.fail

/**
 * Snake on the model (M5b; docs/mobile-apps.md, step 6), over the real slot: it opens on Device entropy of a
 * Mixed seed alone; Device entropy goes on under it, its extras and the touches; its ticks are no input; it
 * closes by Leave, Back, leaving the app, going online, a timer's wipe, wipeAll and any other screen; and it
 * leaves the device leg as it was. That a touch under it reaches core is TouchReachesCoreTest's and that a game
 * draw that fails halts SnakeRandomHaltTest's, each in a JVM of its own. Each test leaves the slot at home.
 */
class SnakeModelTest {
    @AfterTest
    fun emptyTheSlot() {
        assertTrue(Core.wipeAll() is Reply.Done)
    }

    private fun collecting(): Rig = Rig().toHome().begin(Mode.Mixed, Words.Twelve)

    private fun playing(): Rig {
        val rig = collecting()
        rig.model.playSnake()
        assertEquals(Screen.Snake, rig.screen)
        return rig
    }

    private val Rig.snake get() = assertNotNull(model.state.value.snake, "a round")

    /** Ticks until the round is over (a snake steered nowhere meets the wall on the thirteenth). */
    private fun toTheEnd(rig: Rig) {
        repeat(SNAKE_CELLS) { rig.model.gameTick() }
        assertTrue(rig.snake.over)
    }

    private fun assertClosed(rig: Rig, screen: Screen, what: String) {
        assertEquals(screen, rig.screen, what)
        assertNull(rig.model.state.value.snake, what)
        rig.model.gameTick()
        rig.model.steerSnake(SnakeHeading.Up)
        rig.model.playAgain()
        rig.model.leaveSnake()
        assertEquals(screen, rig.screen, "$what: the game's presses and ticks go nowhere")
        assertNull(rig.model.state.value.snake, what)
    }

    private fun progress(): Pair<Int, Int> = when (val reply = Core.deviceProgress()) {
        is Reply.Done -> reply.value.creditedBits to reply.value.requiredBits
        else -> fail("the slot is not collecting")
    }

    @Test
    fun itOpensOnDeviceEntropyOfAMixedSeedAlone() {
        for (screen in Walk.screens) {
            val rig = Walk.to(screen)
            val round = rig.model.state.value.snake
            rig.model.playSnake()
            val opens = screen == Screen.DeviceEntropy
            assertEquals(if (opens) Screen.Snake else screen, rig.screen, screenId(screen))
            if (!opens) assertEquals(round, rig.model.state.value.snake, screenId(screen))
            assertTrue(Core.wipeAll() is Reply.Done)
        }
        val dice = Rig().toHome().begin(Mode.DiceOnly, Words.Twelve)
        dice.model.playSnake()
        assertClosed(dice, Screen.Dice, "dice only")
    }

    @Test
    fun aRoundIsPlayedAndPlayedAgain() {
        val rig = playing()
        val first = rig.snake
        rig.model.playAgain()
        assertEquals(first, rig.snake, "Play again before the round is over does nothing")
        rig.model.gameTick()
        assertEquals(6, rig.snake.body.last().column, "one cell a tick, to the right")
        rig.model.steerSnake(SnakeHeading.Up)
        rig.model.gameTick()
        assertEquals(8, rig.snake.body.last().row, "steered up")
        toTheEnd(rig)
        rig.model.playAgain()
        assertFalse(rig.snake.over)
        assertEquals(3, rig.snake.body.size)
        assertEquals(Screen.Snake, rig.screen)
    }

    @Test
    fun theCoverAndTheWarningHoldItStill() {
        val rig = playing()
        rig.clock.now += Timers.WARN_MILLIS
        rig.model.tick()
        assertEquals(Overlay.Warning, rig.model.state.value.overlay)
        val round = rig.snake
        rig.model.gameTick()
        rig.model.steerSnake(SnakeHeading.Up)
        rig.model.leaveSnake()
        assertEquals(round, rig.snake)
        rig.model.dismissOverlay()
        rig.model.gameTick()
        assertTrue(round != rig.snake, "uncovered, it goes on")
    }

    @Test
    fun itsTicksAreNoInputAndTheIdleWipeClosesIt() {
        val rig = playing()
        repeat(Timers.WARN_MILLIS.toInt() / 1_000) {
            rig.clock.now += 1_000
            rig.model.gameTick()
            rig.model.tick()
        }
        assertEquals(Overlay.Warning, rig.model.state.value.overlay, "9 minutes of ticks warned")
        rig.clock.now += Timers.WIPE_MILLIS - Timers.WARN_MILLIS
        rig.model.tick()
        rig.assertDiscarded(Notice.Idle, "the idle wipe")
        assertClosed(rig, Screen.Home, "the idle wipe")
    }

    @Test
    fun aSteerIsInput() {
        val rig = playing()
        rig.clock.now += Timers.WARN_MILLIS - 1
        rig.model.steerSnake(SnakeHeading.Up)
        rig.clock.now += 1
        rig.model.tick()
        assertNull(rig.model.state.value.overlay)
    }

    @Test
    fun deviceEntropyGoesOnUnderIt() {
        val rig = collecting()
        val kind = PhoneExtra.PhoneCamera
        rig.switch(kind)
        rig.extra(kind).sample(kind.bytes.first)
        rig.model.playSnake()
        assertEquals(Screen.Snake, rig.screen)
        repeat(2) {
            assertTrue(rig.motion.sample(ByteArray(20) { 7 }), "motion still runs")
            rig.extra(kind).sample(kind.bytes.first)
            rig.model.touched(1)
            assertEquals(ExtraState.On, rig.extraState(kind))
            assertTrue(rig.extra(kind).running)
            assertEquals(1, rig.motion.starts)
            assertEquals(1, rig.extra(kind).starts)
            if (rig.screen == Screen.Snake) rig.model.leaveSnake()
        }
        assertEquals(Screen.DeviceEntropy, rig.screen)
        rig.model.deviceEntropyDone()
        assertEquals(Screen.Commitment, rig.screen)
        assertFalse(rig.motion.running)
        assertFalse(rig.extra(kind).running)
    }

    @Test
    fun aMicrophoneBoundReachedWhilePlayingIsShownBackOnDeviceEntropy() {
        val kind = PhoneExtra.PhoneMicrophone
        val rig = collecting()
        rig.switch(kind)
        rig.model.playSnake()
        repeat(kind.bound) { rig.extra(kind).sample(kind.bytes.first) }
        assertEquals(Screen.Snake, rig.screen)
        rig.model.back()
        assertEquals(Screen.DeviceEntropy, rig.screen)
        assertEquals(ExtraState.Mixed, rig.extraState(kind))
    }

    @Test
    fun itClosesEveryWay() {
        val left = playing()
        left.model.leaveSnake()
        assertClosed(left, Screen.DeviceEntropy, "Leave")
        assertTrue(left.motion.running)
        left.model.deviceEntropyDone()
        assertClosed(left, Screen.Commitment, "Continue")
        assertTrue(Core.wipeAll() is Reply.Done)

        val back = playing()
        back.model.deviceEntropyDone()
        assertEquals(Screen.Snake, back.screen, "Continue is Device entropy's, which does not show")
        back.model.back()
        assertClosed(back, Screen.DeviceEntropy, "Back")
        assertTrue(Core.wipeAll() is Reply.Done)

        val away = playing()
        away.model.appLeft()
        assertClosed(away, Screen.DeviceEntropy, "the app left")
        assertEquals(Overlay.Cover, away.model.state.value.overlay)
        away.model.appReturned()
        away.model.dismissOverlay()
        assertClosed(away, Screen.DeviceEntropy, "the app left, back within 60 s")
        assertTrue(Core.wipeAll() is Reply.Done)

        val online = playing()
        online.offline.set(false)
        online.assertDiscarded(Notice.Offline, "going online")
        assertClosed(online, Screen.GoOffline, "going online")
        assertFalse(online.motion.running)

        val end = playing()
        end.model.wipeAll()
        assertNull(end.model.state.value.snake, "wipeAll")
        assertFalse(end.motion.running)
    }

    @Test
    fun aGameLeavesTheDeviceLegAsItWas() {
        val rig = collecting()
        val before = progress()
        rig.model.playSnake()
        repeat(50) {
            toTheEnd(rig)
            rig.model.playAgain()
        }
        assertEquals(before, progress())
        rig.model.leaveSnake()
        rig.model.deviceEntropyDone()
        assertEquals(Screen.Commitment, rig.screen)
        assertEquals(79, assertNotNull(rig.model.state.value.commitment).length, "C, 16 groups of 4")
    }

    @Test
    fun aSwipeSteersItsLongerWayOnceFarEnough() {
        assertNull(swipeHeading(9f, -9f, 10f))
        assertEquals(SnakeHeading.Right, swipeHeading(10f, 9f, 10f))
        assertEquals(SnakeHeading.Left, swipeHeading(-11f, 10f, 10f))
        assertEquals(SnakeHeading.Down, swipeHeading(-11f, 12f, 10f))
        assertEquals(SnakeHeading.Up, swipeHeading(3f, -12f, 10f))
    }
}
