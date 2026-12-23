//! What is on this Mac to start an agent with. It is read while a card without an agent is open.

use clawban_domain::board::workspace::ThreadModel;
use clawban_domain::card::session::Workspace;
use clawban_domain::ids::{CardId, ProjectId};
use clawban_engine::crew::chosen_model;
use clawban_integrations::t3::models::{ModelSelection, Provider, ThreadRole};
use rune::{El, Tx, el};

use super::Shown;
use crate::screens::settings::outside::Outside;
use crate::shell::after_panic::AfterPanic;
use crate::shell::state::AppState;

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub has_t3: bool,
    /// `false` only when it is known not to be: keys that can't be read say so when the ticket is fetched.
    pub has_linear: bool,
    pub providers: Vec<Provider>,
    /// What a thread uses when no model is picked. `None` leaves it to T3.
    pub default_model: Option<ModelSelection>,
}

impl AfterPanic for Found {
    /// What nobody could look for is taken to be there, so the user can start and is told what is wrong.
    fn after_panic() -> Self {
        Self {
            has_t3: true,
            has_linear: true,
            providers: Vec::new(),
            default_model: None,
        }
    }
}

/// Nothing to see. It reads when a card opens, and again when its project is another.
pub fn reads(shown: &Shown<'_>) -> El {
    let id = shown.detail.card.id;
    let project = shown.detail.workspace.t3.map(|t3| t3.project_id.clone());
    let of = project.as_ref().map_or("", ProjectId::as_str);
    el().key(format!("card-found-{id}-{of}"))
        .a11y_hidden()
        .on_mount(move |app: &mut AppState, tx: &mut Tx| app.read_found(id, project.clone(), tx))
}

impl AppState {
    fn read_found(&mut self, id: CardId, project: Option<ProjectId>, tx: &mut Tx) {
        let Some(lookups) = self.engine().map(|engine| engine.ports().lookups.clone()) else {
            return;
        };
        let set = self.model_set_for(id);
        let of = project.clone();
        let outside = Outside::of(self);
        let read = move || {
            let has_t3 = lookups.t3_installed();
            let own = || {
                let project = project.filter(|_| has_t3)?;
                // A project T3 can't be asked about starts with T3's own choice, as one without a default does.
                lookups.t3_default_model(&project).ok()?
            };
            Found {
                has_t3,
                has_linear: outside
                    .has_linear()
                    .map_or(true, |has| has && lookups.linear().is_some()),
                providers: if has_t3 {
                    lookups.t3_models()
                } else {
                    Vec::new()
                },
                default_model: set.map(Into::into).or_else(own),
            }
        };
        let done = move |app: &mut Self, found: Found, _: &mut Tx| {
            let is_same = app.card == Some(id) && app.project_of(id) == of;
            if is_same {
                app.card_panel_mut(id).start.found = Some(found);
            }
        };
        self.in_background(read, done, tx);
    }

    /// The model the board or Settings has for card agents.
    fn model_set_for(&self, id: CardId) -> Option<ThreadModel> {
        let view = self.view()?;
        let board = view.board(view.card(id)?.board_id)?;
        chosen_model(Some(board), &self.settings(), ThreadRole::Agent)
    }

    fn project_of(&self, id: CardId) -> Option<ProjectId> {
        let view = self.view()?;
        let card = view.card(id)?;
        let workspace = Workspace::of(card, view.board(card.board_id));
        Some(workspace.t3?.project_id.clone())
    }
}
