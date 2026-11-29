package com.keepcrypt.entropy.screens.games

import com.keepcrypt.entropy.ffi.Core
import com.keepcrypt.entropy.ffi.Reply

// The one caller of Core.gameRandom: core's game_random, for a board. A pool, the model, a session, a clock
// an update, a file and an extra are words in prose, and Sessions, Updated and CoreGame are other words.
private fun draw(): Reply<ByteArray> = Core.gameRandom()
