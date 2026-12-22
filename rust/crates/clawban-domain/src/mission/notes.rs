//! Which missions a message to a coordinator has to mention.

use super::build::{NextWave, continue_ask};
use super::model::Mission;
use super::site::Site;

/// A paused mission whose next wave waits for the user's Continue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaitingContinue<'m> {
    pub mission: &'m Mission,
    pub wave: NextWave,
}

impl WaitingContinue<'_> {
    /// Unlike any other wave's of any mission, so a list can tell them apart.
    pub fn key(&self) -> String {
        format!(
            "{}-w{}-{}",
            self.mission.id, self.wave.number, self.mission.stages[self.wave.stages[0]].id
        )
    }
}

/// Every paused mission of a board that waits for a Continue, in board order.
pub fn waiting_continues<'m>(missions: &'m [Mission], site: &Site<'_>) -> Vec<WaitingContinue<'m>> {
    missions
        .iter()
        .filter_map(|mission| {
            Some(WaitingContinue {
                mission,
                wave: continue_ask(mission, site)?,
            })
        })
        .collect()
}
