fun gameRandom(): Reply<ByteArray> = call(Wire.GAME_RANDOM, EMPTY) { it.gameBytes() }
