fun read() { try { take() } catch (any: IllegalStateException) { skip() } }
