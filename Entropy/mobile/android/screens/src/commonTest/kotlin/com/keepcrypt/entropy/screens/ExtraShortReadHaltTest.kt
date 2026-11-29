package com.keepcrypt.entropy.screens

import com.keepcrypt.entropy.ffi.Core
import com.keepcrypt.entropy.ffi.KcHalt
import com.keepcrypt.entropy.ffi.Mode
import com.keepcrypt.entropy.ffi.Words
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * A sound chunk one byte short halts the session, its bytes zeroed and never handed to core (M8 Stage E1; rule 3): the
 * stop screen, a wiped and halted slot, the source stopped and not started again. Its own JVM
 * (forkEvery), since the halt latches the process's slot for good.
 */
class ExtraShortReadHaltTest {
    @Test
    fun theSessionHalts() {
        val kind = PhoneExtra.PhoneMicrophone
        val rig = Rig().toHome().begin(Mode.Mixed, Words.Twelve)
        rig.switch(kind)
        assertTrue(rig.extra(kind).running)
        rig.extra(kind).sample(kind.bytes.first)
        val short = rig.extra(kind).sample(kind.bytes.first - 1)
        assertTrue(short.all { it == 0.toByte() }, "its bytes are zeroed")
        assertEquals(Screen.Stop, rig.screen)
        assertFalse(rig.extra(kind).running, "the source stops")
        assertEquals(1, rig.extra(kind).starts, "and is not started again")
        assertFalse(rig.model.held.value, "nothing is held")
        assertFailsWith<KcHalt>("the slot halted") { Core.selfTest() }
    }
}
