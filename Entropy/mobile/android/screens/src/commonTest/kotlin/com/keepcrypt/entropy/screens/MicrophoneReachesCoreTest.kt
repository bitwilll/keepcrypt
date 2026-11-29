package com.keepcrypt.entropy.screens

import com.keepcrypt.entropy.ffi.Core
import com.keepcrypt.entropy.ffi.KcHalt
import com.keepcrypt.entropy.ffi.Mode
import com.keepcrypt.entropy.ffi.Reply
import com.keepcrypt.entropy.ffi.Words
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * A sound chunk of the switched extra on Device entropy is handed to core's add_extra and then zeroed (M8 Stage
 * E1), proved as MotionReachesCoreTest proves a motion sample: the test commits the slot behind the
 * model's back, so the sample that follows halts the real slot only if the model handed it to core, and
 * the source then stops. Its own JVM (forkEvery), since the halt latches the process's slot for good.
 */
class MicrophoneReachesCoreTest {
    @Test
    fun aSampleIsHandedToCoreAndZeroed() {
        val kind = PhoneExtra.PhoneMicrophone
        val rig = Rig().toHome().begin(Mode.Mixed, Words.Twelve)
        rig.switch(kind)
        assertEquals(ExtraState.On, rig.extraState(kind))
        assertTrue(Core.commit() is Reply.Done, "the slot committed behind the model")
        val sample = rig.extra(kind).sample(kind.bytes.first)
        assertEquals(Screen.Stop, rig.screen, "the sample never reached core's add_extra, which halts once committed")
        assertTrue(sample.all { it == 0.toByte() }, "the sample is zeroed when core has had it, a halt or not")
        assertFalse(rig.extra(kind).running, "the source stops with the halt")
        assertFailsWith<KcHalt>("the slot halted") { Core.selfTest() }
    }
}
