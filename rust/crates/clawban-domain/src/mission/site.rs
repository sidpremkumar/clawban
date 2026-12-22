//! What a mission's rules need to know about the world around it.

use sha2::{Digest, Sha256};

use super::dispatch::MaxParallel;
use super::validator::RepoFiles;
use crate::board::Board;
use crate::card::Card;
use crate::chat::fence::Fence;
use crate::ids::CardId;
use crate::pr::PrDetails;
use crate::time::Timestamp;

/// The board a mission is on, its cards, and what was last read about their pull requests.
#[derive(Clone, Copy)]
pub struct Site<'a> {
    pub board: &'a Board,
    /// The board's cards.
    pub cards: &'a [Card],
    /// What GitHub last said about the cards' pull requests.
    pub pulls: &'a [PrDetails],
    /// Cards whose agent is being started right now and has no thread yet.
    pub starting: &'a [CardId],
    /// How many stages may run side by side.
    pub max_parallel: MaxParallel,
    /// The files a plan's write scopes are checked against.
    pub repo: &'a dyn RepoFiles,
    pub now: Timestamp,
    /// Fresh random bytes for each event: every id and fence the event makes comes from them.
    pub seed: [u8; 16],
}

impl<'a> Site<'a> {
    /// The board's card with this id, unless it is being deleted.
    pub fn card(&self, id: CardId) -> Option<&'a Card> {
        self.cards.iter().find(|c| c.id == id && !c.pending_archive)
    }

    /// What GitHub last said about the pull request at `url`.
    pub fn pull(&self, url: &str) -> Option<&'a PrDetails> {
        self.pulls.iter().find(|d| d.url == url)
    }

    /// The bytes of the `n`th thing this event makes, unlike any other's.
    pub(super) fn bytes(&self, n: u64) -> [u8; 16] {
        let hash: [u8; 32] = Sha256::new()
            .chain_update(self.seed)
            .chain_update(n.to_le_bytes())
            .finalize()
            .into();
        let mut out = [0; 16];
        out.copy_from_slice(&hash[..16]);
        out
    }

    /// The fence for untrusted text in this event's messages.
    pub(super) fn fence(&self) -> Fence {
        let mut half = [0; 8];
        half.copy_from_slice(&self.bytes(u64::MAX)[..8]);
        Fence::random_from(half)
    }
}
