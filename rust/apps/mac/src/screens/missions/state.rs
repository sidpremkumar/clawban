//! What the user has unfolded, picked and typed in the missions' cards.

use std::collections::{HashMap, HashSet};

use clawban_domain::ids::{BoardId, MissionId, StageId};
use clawban_domain::mission::Mission;
use clawban_domain::mission::phase::MissionAutonomy;
use clawban_domain::mission::review::{MissionReview, ReviewLens};
use clawban_domain::mission::scoping::ScopeLens;
use rune::TextEdit;

use super::crew::Desk;
use super::workbench::Bench;
use crate::shell::drafts::is_typed;
use crate::shell::state::AppState;

/// The popover that is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Peek {
    Scope(MissionId, ScopeLens),
    Digest(MissionId),
    Proof(StageId),
    /// These are in the workbench's strip.
    Decision(MissionId, u32),
    Assumed(MissionId),
    Details(MissionId),
}

/// What is asked before a mission is cancelled, or goes on without what it waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Cancel {
        mission: MissionId,
        delete_unstarted: bool,
    },
    ApproveAnyway(MissionId),
    FinishAnyway(MissionId),
}

impl Ask {
    pub const fn mission(self) -> MissionId {
        match self {
            Self::Cancel { mission, .. }
            | Self::ApproveAnyway(mission)
            | Self::FinishAnyway(mission) => mission,
        }
    }
}

/// The lens the user picked, for the review it was picked in. A new review opens on its own worst.
#[derive(Clone, Debug)]
struct PickedLens {
    of: MissionReview,
    lens: Option<ReviewLens>,
}

#[derive(Default)]
pub struct Missions {
    autonomy: HashMap<MissionId, MissionAutonomy>,
    /// What is missing from the plan, in the user's words.
    pub notes: HashMap<MissionId, TextEdit>,
    /// Overviews with their details, and plans shown whole.
    pub details: HashSet<MissionId>,
    pub whole_plans: HashSet<MissionId>,
    lenses: HashMap<MissionId, PickedLens>,
    /// How many amendments waited when the user folded or unfolded them, and which it was.
    amendments: HashMap<MissionId, (usize, bool)>,
    /// What is typed on each board's message board.
    pub crew: HashMap<BoardId, Desk>,
    pub bench: Bench,
    pub peek: Option<Peek>,
    pub ask: Option<Ask>,
}

/// Puts `it` in the set, or takes it out.
pub fn flip<T: std::hash::Hash + Eq>(set: &mut HashSet<T>, it: T) {
    if !set.remove(&it) {
        set.insert(it);
    }
}

impl Missions {
    /// Whether a note on a plan or a message to the crew is typed that wasn't sent. A message counts while its board
    /// `is_there` to go back to; the notes of missions that are gone are forgotten by [`Self::keep`].
    pub fn has_draft(&self, is_there: impl Fn(BoardId) -> bool) -> bool {
        let crew = self.crew.iter().filter(|(board, _)| is_there(**board));
        let messages = crew.map(|(_, desk)| &desk.draft);
        self.notes.values().chain(messages).any(is_typed)
    }

    /// What the proposal runs as when the user presses Start planning.
    pub fn autonomy(&self, mission: &Mission) -> MissionAutonomy {
        let picked = self.autonomy.get(&mission.id);
        picked.copied().unwrap_or(mission.autonomy)
    }

    pub fn pick_autonomy(&mut self, mission: MissionId, autonomy: MissionAutonomy) {
        self.autonomy.insert(mission, autonomy);
    }

    /// The lens whose findings show. The worst that didn't pass, until the user picks one.
    pub fn lens(&self, mission: MissionId, review: &MissionReview) -> Option<ReviewLens> {
        match self.lenses.get(&mission) {
            Some(picked) if picked.of == *review => picked.lens,
            _ => review.default_lens(),
        }
    }

    /// Shows a lens's findings, or hides them again.
    pub fn press_lens(&mut self, mission: MissionId, review: &MissionReview, lens: ReviewLens) {
        let is_on = self.lens(mission, review) == Some(lens);
        let picked = PickedLens {
            of: review.clone(),
            lens: (!is_on).then_some(lens),
        };
        self.lenses.insert(mission, picked);
    }

    /// Whether the amendments show. One that waits unfolds them, and so does each new one.
    pub fn shows_amendments(&self, mission: &Mission) -> bool {
        let waiting = mission.pending_amendments().count();
        match self.amendments.get(&mission.id) {
            Some((then, is_open)) if waiting <= *then => *is_open,
            _ => waiting > 0,
        }
    }

    pub fn flip_amendments(&mut self, mission: &Mission) {
        let flipped = !self.shows_amendments(mission);
        let waiting = mission.pending_amendments().count();
        self.amendments.insert(mission.id, (waiting, flipped));
    }

    /// Opens a popover, or closes it.
    pub fn press_peek(&mut self, peek: Peek) {
        self.peek = (self.peek != Some(peek)).then_some(peek);
    }

    /// Closes this popover, if it is the one that is open.
    pub fn close_peek(&mut self, peek: Peek) {
        self.peek = self.peek.filter(|open| *open != peek);
    }

    /// Forgets the missions that are gone or over.
    pub fn keep(&mut self, open: &HashSet<MissionId>) {
        self.autonomy.retain(|id, _| open.contains(id));
        self.notes.retain(|id, _| open.contains(id));
        self.details.retain(|id| open.contains(id));
        self.whole_plans.retain(|id| open.contains(id));
        self.lenses.retain(|id, _| open.contains(id));
        self.amendments.retain(|id, _| open.contains(id));
        let is_open = |ask: &Ask| {
            let (Ask::Cancel { mission, .. }
            | Ask::ApproveAnyway(mission)
            | Ask::FinishAnyway(mission)) = ask;
            open.contains(mission)
        };
        self.ask = self.ask.filter(is_open);
    }
}

impl AppState {
    pub fn missions(&self) -> Option<&Missions> {
        self.screens.get()
    }

    pub fn missions_mut(&mut self) -> &mut Missions {
        let Some(missions) = self.screens.get_mut() else {
            unreachable!("the screen's `init` put it there");
        };
        missions
    }

    /// Whether this popover is open.
    pub fn peeks(&self, peek: Peek) -> bool {
        self.missions().is_some_and(|m| m.peek == Some(peek))
    }
}

#[cfg(test)]
mod tests {
    use clawban_domain::ids::MissionId;
    use clawban_domain::mission::checks::RunBy;
    use clawban_domain::mission::review::{LensVerdict, MissionVerdict};
    use clawban_domain::time::Timestamp;

    use super::*;

    const NOW: Timestamp = Timestamp::from_unix(0);

    fn review(summary: &str, lenses: &[(ReviewLens, MissionVerdict)]) -> MissionReview {
        let lenses = lenses.iter().map(|(lens, verdict)| LensVerdict {
            lens: *lens,
            verdict: *verdict,
            summary: String::new(),
            findings: Vec::new(),
        });
        MissionReview {
            lenses: lenses.collect(),
            ..MissionReview::new(MissionVerdict::Pass, summary, RunBy::Minion, NOW)
        }
    }

    #[test]
    fn a_new_review_opens_on_its_own_worst_lens() {
        use MissionVerdict::{Blocked, NeedsWork, Pass};
        let id = MissionId::from_bytes([1; 16]);
        let first = review(
            "first",
            &[(ReviewLens::Product, Pass), (ReviewLens::Design, NeedsWork)],
        );
        let mut missions = Missions::default();
        assert_eq!(missions.lens(id, &first), Some(ReviewLens::Design));

        missions.press_lens(id, &first, ReviewLens::Product);
        assert_eq!(missions.lens(id, &first), Some(ReviewLens::Product));
        missions.press_lens(id, &first, ReviewLens::Product);
        assert_eq!(missions.lens(id, &first), None);

        let second = review("second", &[(ReviewLens::Security, Blocked)]);
        assert_eq!(missions.lens(id, &second), Some(ReviewLens::Security));
        let fine = review("fine", &[(ReviewLens::Security, Pass)]);
        assert_eq!(missions.lens(id, &fine), None);
    }
}
