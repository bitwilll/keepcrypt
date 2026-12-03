package com.keepcrypt.entropy.screens

import com.keepcrypt.entropy.ffi.Core
import com.keepcrypt.entropy.ffi.KcHalt
import com.keepcrypt.entropy.ffi.Mode
import com.keepcrypt.entropy.ffi.Reply
import com.keepcrypt.entropy.ffi.Words
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertTrue

/**
 * A touch while Snake is open is handed to core's add_extra (M5b), by TouchReachesCoreTest's proof: the slot
 * is committed behind the model's back, so the touch halts it only if the model handed it to core. Its own JVM
 * (forkEvery), since the halt latches the process's slot for good.
 */
class SnakeTouchReachesCoreTest {
    @Test
    fun aTouchOnSnakeIsHandedToCore() {
        val rig = Rig().toHome().begin(Mode.Mixed, Words.Twelve)
        rig.model.playSnake()
        assertEquals(Screen.Snake, rig.screen)
        assertTrue(Core.commit() is Reply.Done, "the slot committed behind the model")
        rig.model.touched(1)
        assertEquals(Screen.Stop, rig.screen, "the touch never reached core's add_extra, which halts once committed")
        assertFailsWith<KcHalt>("the slot halted") { Core.selfTest() }
    }
}
