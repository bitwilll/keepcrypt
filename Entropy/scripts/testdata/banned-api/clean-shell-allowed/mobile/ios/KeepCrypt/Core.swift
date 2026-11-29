private func gameRandom() -> Reply<[UInt8]> { call(.gameRandom) { $0.gameBytes() } }
