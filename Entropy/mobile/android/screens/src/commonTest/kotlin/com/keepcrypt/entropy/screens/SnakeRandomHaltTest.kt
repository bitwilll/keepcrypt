package com.keepcrypt.entropy.screens

import com.keepcrypt.entropy.ffi.Core
import com.keepcrypt.entropy.ffi.KcHalt
import com.keepcrypt.entropy.ffi.Mode
import com.keepcrypt.entropy.ffi.Words
import com.keepcrypt.entropy.screens.games.SNAKE_CELLS
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNull

/**
 * A game draw that core does not answer ends on the stop screen (M5b; CLAUDE.md rule 3): the slot is halted
 * behind the model's back, so Play again's draw is answered with the halt, as a failing OS read's is; nothing
 * is held, the round and the motion source are gone, and no new round comes. Its own JVM (forkEvery), since
 * the halt latches the process's slot for good.
 */
class SnakeRandomHaltTest {
    @Test
    fun aGameDrawThatFailsHaltsAndWipes() {
        val rig = Rig().toHome().begin(Mode.Mixed, Words.Twelve)
        rig.model.playSnake()
        repeat(SNAKE_CELLS) { rig.model.gameTick() }
        assertEquals(Screen.Snake, rig.screen)
        assertFailsWith<KcHalt> { Core.halt() }
        rig.model.playAgain()
        assertEquals(Screen.Stop, rig.screen)
        assertNull(rig.model.state.value.snake)
        assertFalse(rig.model.held.value, "nothing is held")
        assertFalse(rig.motion.running)
        rig.model.playSnake()
        rig.model.playAgain()
        rig.model.gameTick()
        assertEquals(Screen.Stop, rig.screen)
    }
}
