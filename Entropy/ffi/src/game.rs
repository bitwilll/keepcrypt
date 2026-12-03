//! The waiting game's bytes (M5b; docs/mobile-apps.md, "Entropy sources on phones"): core's
//! `game_random`, an OS read of its own outside every session and pool (rule 1), for drawing a game
//! and nothing else. The only file of this crate that names it (the banned-API gate's Shell rule);
//! `Slot::game_bytes` is its one caller.

use keepcrypt_core::{CoreError, game_random};

/// The bytes one call gives.
pub(crate) const GAME_BYTES: usize = 32;

/// 32 bytes from core's game call, or its error, which halts the slot as any source fault does.
pub(crate) fn draw() -> Result<[u8; GAME_BYTES], CoreError> {
    let mut bytes = [0; GAME_BYTES];
    game_random(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_draws_differ() {
        assert!(matches!((draw(), draw()), (Ok(first), Ok(second)) if first != second));
    }
}
