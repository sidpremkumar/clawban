//! Cancelling a mission the user already started: what it touches, and what its coordinator hears. A proposal is
//! turned down instead ([`super::step::MissionEvent::Cancelled`]).

use super::amendment::AmendmentStatus;
use super::model::Mission;
use super::phase::MissionPhase;
use super::strings::plural;
use crate::board::Board;
use crate::board::column::ColumnRole;
use crate::card::Card;
use crate::ids::CardId;
use crate::pr::status::shown_state;
use crate::time::Timestamp;

/// Whether cancelling its mission may delete `card`: nothing was ever started on it. It never had an agent (so no
/// branch or worktree) or a pull request, the user hasn't taken it over, and it isn't done.
pub fn is_unstarted(card: &Card, board: &Board) -> bool {
    let is_done = |c: &crate::board::column::Column| c.role == ColumnRole::Done;
    card.agent.is_none()
        && card.past_thread_ids.is_empty()
        && card.labelled_prs.is_empty()
        && !card.hands_off
        && !card.pending_archive
        && !board
            .columns
            .iter()
            .find(|c| c.id == card.column_id)
            .is_some_and(is_done)
}

/// What cancelling a mission would touch, for the confirmation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CancelPreview {
    /// Every card of the mission.
    pub cards: Vec<CardId>,
    /// The ones that may be deleted.
    pub unstarted: Vec<CardId>,
    /// Titles of the cards whose agent works, also in the background, or needs input. They keep running.
    pub running: Vec<String>,
    /// Pull requests that stay open.
    pub open_prs: usize,
    /// Unstarted cards that are synced: deleting them archives their issues in Linear.
    pub unstarted_in_linear: usize,
}

impl CancelPreview {
    /// What cancelling `mission` on `board`, which has `cards`, would touch.
    pub fn new(mission: &Mission, cards: &[Card], board: &Board) -> Self {
        let mut out = Self::default();
        for card in cards {
            if card.mission_id != Some(mission.id) || card.pending_archive {
                continue;
            }
            out.cards.push(card.id);
            if is_unstarted(card, board) {
                out.unstarted.push(card.id);
                out.unstarted_in_linear += usize::from(card.linear.is_some() && !card.local_only);
            }
            let Some(agent) = &card.agent else { continue };
            if !agent.settled && (agent.is_working() || agent.needs_input()) {
                out.running.push(card.title.clone());
            }
            let open = |pr| shown_state((pr, None)).is_live();
            out.open_prs += agent.pull_requests.iter().filter(|pr| open(pr)).count();
        }
        out
    }
}

/// What the mission's coordinator is told. `m` is the mission as it was before. (Later than the Swift commit that
/// `tests/parity.rs` compares words with, so its own tests hold this one.)
pub fn message(m: &Mission, deleted: usize, running: &[String]) -> String {
    let mut out = format!(
        "[Clawban] The user cancelled mission \"{}\" (it was in {}). Stop work on it: start no more agents for it, add \
         no cards, and don't propose it again unless they ask. Its cards are no longer part of any mission.",
        m.title,
        m.shown_phase().label()
    );
    if deleted > 0 {
        let were = if deleted == 1 { "was" } else { "were" };
        out += &format!(
            " {deleted} unstarted card{} {were} deleted.",
            plural(deleted)
        );
    }
    if !running.is_empty() {
        let names: Vec<String> = running.iter().map(|title| format!("\"{title}\"")).collect();
        out += &format!(
            " These cards still have a running agent, which Clawban did not stop: {}. Tell the user, and leave \
             stopping them to them.",
            names.join(", ")
        );
    }
    out + " Confirm to the user in one line that the mission is cancelled."
}

impl Mission {
    /// Ends it. Nothing waits on the user any more, and it holds no cards.
    pub(super) fn cancel(&mut self, now: Timestamp) {
        self.phase = MissionPhase::Cancelled;
        self.questions.clear();
        for amendment in &mut self.amendments {
            if amendment.status == AmendmentStatus::Pending {
                amendment.status = AmendmentStatus::Rejected;
            }
        }
        for stage in &mut self.stages {
            stage.card_id = None;
        }
        self.updated_at = now;
    }
}
