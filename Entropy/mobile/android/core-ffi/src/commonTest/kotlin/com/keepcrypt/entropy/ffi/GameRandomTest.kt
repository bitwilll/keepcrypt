package com.keepcrypt.entropy.ffi

import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlin.test.fail

/**
 * The waiting game's op through the bridge (M5b): 32 bytes, two draws unlike, in any stage, and the stage and
 * the device leg's progress stay as they were. Calls Core's own decoding, as the app's one caller does.
 */
class GameRandomTest {
    @AfterTest
    fun emptyTheSlot() {
        assertTrue(Core.wipeAll() is Reply.Done)
    }

    private fun draw(): ByteArray = when (val reply = Core.decode(Native.call(Wire.GAME_RANDOM, ByteArray(0))) { it.gameBytes() }) {
        is Reply.Done -> reply.value
        else -> fail("no bytes")
    }

    private fun progress(): Pair<Int, Int> = when (val reply = Core.deviceProgress()) {
        is Reply.Done -> reply.value.creditedBits to reply.value.requiredBits
        else -> fail("the slot is not collecting")
    }

    @Test
    fun itGives32BytesAndChangesNothing() {
        assertEquals(32, draw().size, "at home")
        assertTrue(Core.start(Words.Twelve, Mode.Mixed) is Reply.Done)
        val before = progress()
        val draws = List(64) { draw() }
        assertTrue(draws.all { it.size == 32 })
        assertEquals(64, draws.map { it.toList() }.toSet().size, "no draw twice")
        assertFalse(draws.any { it.all { byte -> byte == 0.toByte() } })
        assertEquals(before, progress())
        assertTrue(Core.commit() is Reply.Done)
        assertEquals(32, draw().size, "committed")
        assertTrue(Core.commitment() is Reply.Done)
    }
}
