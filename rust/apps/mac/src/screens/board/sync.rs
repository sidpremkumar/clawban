//! Keeping the board in step with Linear, by hand.

use std::convert::Infallible;

use clawban_engine::engine::Engine;
use clawban_engine::outbound::Answer;
use clawban_engine::services::Desk;
use clawban_integrations::http::status::{Level, Service};
use rune::Tx;

use crate::shell::state::AppState;

impl AppState {
    pub fn is_syncing(&self) -> bool {
        let desk = self.engine().and_then(Engine::services);
        desk.is_some_and(|desk| desk.syncer.is_syncing())
    }

    /// Whether the user connected Linear, as far as is known.
    pub fn is_linear_connected(&self) -> bool {
        let services = self.integrations.iter();
        let known = services.into_iter().find(|s| s.service == Service::Linear);
        known.is_none_or(|s| !matches!(s.level, Level::Off | Level::NeedsSetup))
    }

    /// Whether a menu's sync entry can be picked.
    pub fn can_sync_linear(&self) -> bool {
        self.is_linear_connected() && !self.is_syncing()
    }

    /// The menu entry's words, and whether it can be picked.
    pub fn linear_sync(&self) -> (&'static str, bool) {
        let words = if self.is_syncing() {
            "Syncing with Linear…"
        } else {
            "Sync with Linear"
        };
        (words, self.can_sync_linear())
    }

    /// Reads Linear now. Only a live copy sends the user's own changes there too.
    pub fn sync_linear(&mut self, tx: &mut Tx) {
        let sync = |desk: &Desk| {
            desk.syncer.sync_now();
            let is_live = desk.tools.out.is_live();
            Ok::<_, Infallible>(if is_live {
                Answer::Done(())
            } else {
                Answer::DryRun
            })
        };
        self.act_outside("send your changes to Linear", sync, |_, _, _| {}, tx);
    }
}
