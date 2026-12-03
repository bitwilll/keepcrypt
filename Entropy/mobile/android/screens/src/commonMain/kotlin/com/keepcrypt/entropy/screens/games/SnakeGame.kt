package com.keepcrypt.entropy.screens.games

import com.keepcrypt.entropy.ffi.Core
import com.keepcrypt.entropy.ffi.Reply

/**
 * Snake's rounds on core's game_random, an OS read of its own for the game alone, outside every session and
 * pool (CLAUDE.md rule 1). The one caller of Core.gameRandom, and its bytes go no further than the food they
 * place. A halt is KcHalt, as any core call's; a call that gave no bytes is Discarded, which a short call's
 * caller halts on (fail closed).
 */
object SnakeGame {
    /** A new round. */
    fun round(): Reply<Snake> = reply(Snake.round(::draw))

    /** round one move on. */
    fun moved(round: Snake): Reply<Snake> = reply(round.moved(::draw))

    private fun reply(round: Snake?): Reply<Snake> = if (round == null) Reply.Discarded else Reply.Done(round)

    private fun draw(): ByteArray? = when (val reply = Core.gameRandom()) {
        is Reply.Done -> reply.value
        is Reply.Refused, Reply.Discarded -> null
    }
}
