package com.keepcrypt.entropy.ffi

import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlin.test.fail

/**
 * Every uncredited extra through the bridge (M8 Stage E1): core takes each source's bytes while
 * collecting, the largest frame's among them, and the device leg's progress stays as it was.
 */
class ExtraSourcesTest {
    @AfterTest
    fun emptyTheSlot() {
        assertTrue(Core.wipeAll() is Reply.Done)
    }

    private fun progress(): Pair<Int, Int> = when (val reply = Core.deviceProgress()) {
        is Reply.Done -> reply.value.creditedBits to reply.value.requiredBits
        else -> fail("the slot is not collecting")
    }

    @Test
    fun coreTakesEachSourceAndCreditsNone() {
        assertTrue(Core.start(Words.Twelve, Mode.Mixed) is Reply.Done)
        val before = progress()
        for (source in Extra.entries) {
            assertTrue(Core.addExtra(source, ByteArray(640 * 480) { 7 }) is Reply.Done, source.name)
        }
        assertEquals(before, progress())
        assertTrue(Core.commit() is Reply.Done)
    }
}
