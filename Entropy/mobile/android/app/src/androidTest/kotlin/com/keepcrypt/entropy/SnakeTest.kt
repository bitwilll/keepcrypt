package com.keepcrypt.entropy

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.uiautomator.By
import com.keepcrypt.entropy.Capture.finish
import com.keepcrypt.entropy.Capture.launch
import com.keepcrypt.entropy.Capture.onMain
import com.keepcrypt.entropy.Capture.pass
import com.keepcrypt.entropy.Ui.await
import com.keepcrypt.entropy.Ui.awaitText
import com.keepcrypt.entropy.Ui.device
import com.keepcrypt.entropy.Ui.enabled
import com.keepcrypt.entropy.Ui.find
import com.keepcrypt.entropy.Ui.on
import com.keepcrypt.entropy.Ui.tap
import com.keepcrypt.entropy.Ui.text
import com.keepcrypt.entropy.ffi.Mode
import com.keepcrypt.entropy.ffi.Words
import com.keepcrypt.entropy.screens.SNAKE_BOARD
import com.keepcrypt.entropy.screens.SNAKE_ROUND_OVER
import com.keepcrypt.entropy.screens.Screen
import com.keepcrypt.entropy.screens.games.SNAKE_CELLS
import com.keepcrypt.entropy.screens.games.Snake
import com.keepcrypt.entropy.screens.games.SnakeTile
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Snake on the phone (M5b; docs/mobile-apps.md, step 6), on the shipping app: "Play while you wait" opens it
 * from Device entropy, a round steered nowhere meets the wall, "Play again" starts another, a button and a
 * swipe each steer one out of its row, Leave and the system Back return to Device entropy, and Continue
 * reaches the commitment. Setup to Device entropy goes through the model's entry points, as ExtraRefusedTest's;
 * the game is played on the screen.
 */
@RunWith(AndroidJUnit4::class)
class SnakeTest {
    @Test
    fun snakeIsPlayedWhileWaitingAndTheCommitmentFollows() {
        Capture.whileOffline {
            val activity = toDeviceEntropy()
            tap("play_snake")
            on(activity, Screen.Snake)
            assertEquals(SNAKE_BOARD, find("snake_board").contentDescription)
            awaitOver(activity)
            awaitText("snake_over", SNAKE_ROUND_OVER)
            assertFalse("a steer after the round", enabled("snake_up"))
            assertTrue("Play again after the round", enabled("snake_again"))
            steered(activity, "a button", { it < START_ROW }) { tap("snake_up") }
            steered(activity, "a swipe", { it > START_ROW }) {
                val board = find("snake_board").visibleBounds
                device.swipe(board.centerX(), board.centerY(), board.centerX(), board.bottom - board.height() / 8, 10)
            }
            tap("snake_leave")
            on(activity, Screen.DeviceEntropy)
            assertNull("a round left", round(activity))
            tap("play_snake")
            on(activity, Screen.Snake)
            device.pressBack()
            on(activity, Screen.DeviceEntropy)
            tap("continue")
            on(activity, Screen.Commitment)
            assertEquals("C as 16 groups of 4", 79, text("commitment_hex").length)
            pass("Snake opened from Device entropy, steered by a button and by a swipe, played again, left and backed out of; the commitment follows")
            finish(activity)
        }
    }

    /**
     * Rounds played again until a steer takes the snake to a row past the one it starts in, up to ROUNDS of
     * them: the snake meets the wall 1.3 s after a round starts, and on a slow emulator the press can come later.
     */
    private fun steered(activity: MainActivity, how: String, past: (Int) -> Boolean, steer: () -> Unit) {
        repeat(ROUNDS) {
            // The round is played again by its accessibility click, so the steer's touch comes at once.
            val again = device.findObject(By.res("snake_again")) ?: throw AssertionError("no Play again")
            again.click()
            steer()
            awaitOver(activity)
            val snake = checkNotNull(round(activity))
            if ((0 until SNAKE_CELLS).any { row -> past(row) && (0 until SNAKE_CELLS).any { snake.tile(row, it) == SnakeTile.Snake } }) return
        }
        throw AssertionError(how + " steered none of " + ROUNDS + " rounds")
    }

    private fun round(activity: MainActivity): Snake? = onMain { activity.model.state.value.snake }

    private fun awaitOver(activity: MainActivity) {
        await("the round over", 20) { round(activity)?.over == true }
        device.waitForIdle()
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
        return activity
    }

    private companion object {
        /** The row a round starts in. */
        const val START_ROW = SNAKE_CELLS / 2

        /** The rounds tried before a steer is said to do nothing. */
        const val ROUNDS = 8
    }
}
