//! What is on this Mac to start an agent with. It is read while a card without an agent is open.

use clawban_domain::board::workspace::ThreadModel;
use clawban_domain::card::session::Workspace;
use clawban_domain::ids::{CardId, ProjectId};
use clawban_integrations::t3::models::{self, ModelSelection, Provider, ThreadRole};
use rune::{El, Tx, el};

use super::Shown;
use crate::shell::state::AppState;

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub has_t3: bool,
    pub has_linear: bool,
    pub providers: Vec<Provider>,
    /// What a thread uses when no model is picked. `None` leaves it to T3.
    pub default_model: Option<ModelSelection>,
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
        let read = move || {
            let has_t3 = lookups.t3_installed();
            let own = || {
                let project = project.filter(|_| has_t3)?;
                // A project T3 can't be asked about starts with T3's own choice, as one without a default does.
                lookups.t3_default_model(&project).ok()?
            };
            Found {
                has_t3,
                has_linear: lookups.linear().is_some(),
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
        let settings = self.settings();
        let t3 = &settings.t3;
        let general = t3.provider.clone().zip(t3.model.clone());
        let general = general.map(|(provider, model)| ThreadModel { provider, model });
        models::configured(
            ThreadRole::Agent,
            board.models.as_ref(),
            &t3.models,
            general.as_ref(),
        )
        .cloned()
    }

    fn project_of(&self, id: CardId) -> Option<ProjectId> {
        let view = self.view()?;
        let card = view.card(id)?;
        let workspace = Workspace::of(card, view.board(card.board_id));
        Some(workspace.t3?.project_id.clone())
    }
}
