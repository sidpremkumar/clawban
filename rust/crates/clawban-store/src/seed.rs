//! Randomness for new ids, read once from the system and passed in, so tests get the same ids every time.

use sha2::{Digest, Sha256};

/// The system had no randomness to give.
#[derive(Clone, Copy, Debug, thiserror::Error)]
#[error("the system gave no random bytes")]
pub struct NoRandomness;

/// Makes any number of 16-byte values, each unlike the others, from one random start.
#[derive(Clone, Debug)]
pub struct Seed {
    start: [u8; 16],
    made: u64,
}

impl Seed {
    /// Starts from the system's randomness.
    pub fn random() -> Result<Self, NoRandomness> {
        let mut start = [0; 16];
        getrandom::fill(&mut start).map_err(|_| NoRandomness)?;
        Ok(Self::fixed(start))
    }

    /// Always makes the same values.
    pub const fn fixed(start: [u8; 16]) -> Self {
        Self { start, made: 0 }
    }

    /// The next value.
    pub fn bytes(&mut self) -> [u8; 16] {
        let hash: [u8; 32] = Sha256::new()
            .chain_update(self.start)
            .chain_update(self.made.to_le_bytes())
            .finalize()
            .into();
        self.made += 1;
        let mut out = [0; 16];
        out.copy_from_slice(&hash[..16]);
        out
    }
}
