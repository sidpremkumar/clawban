//! Which stages may start: in order, a few at a time, and never two that could write the same file.

use std::fmt;

use super::build::{StageStatus, pull_request, stage_card};
use super::dag;
use super::model::{Mission, is_done_column};
use super::phase::{MissionAutonomy, MissionPhase};
use super::plan::{MAX_STAGES, MissionStage, stage_tag};
use super::scope;
use super::site::Site;
use super::strings::refusals::{StartRefusal, Unmerged};
use super::text;
use crate::agent_runtime::RuntimeKind;
use crate::card::Card;
use crate::ids::CardId;
use crate::pr::status::{ShownState, shown_state};

/// Most stages running side by side, each in its own worktree: the user's choice, never more than a plan can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaxParallel(usize);

impl MaxParallel {
    /// The limit for a stored value; 0 is no choice.
    pub fn chosen(count: usize) -> Self {
        if count == 0 {
            Self::default()
        } else {
            Self(count.min(MAX_STAGES))
        }
    }

    pub const fn get(self) -> usize {
        self.0
    }
}

impl Default for MaxParallel {
    fn default() -> Self {
        Self(2)
    }
}

impl fmt::Display for MaxParallel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// What to start now, and what has to wait for a place.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Batch {
    pub start: Vec<usize>,
    pub queued: Vec<usize>,
}

/// Picks from `candidates`, in order, the stages that can run beside the `active` ones and each other. A stage that
/// doesn't say what it writes runs alone.
pub fn batch(candidates: &[usize], mission: &Mission, active: &[usize], max: MaxParallel) -> Batch {
    let mut out = Batch::default();
    for i in candidates {
        let mut running = active.iter().chain(&out.start);
        let fits = active.len() + out.start.len() < max.get()
            && running.all(|other| can_share(&mission.stages, *i, *other));
        if fits {
            out.start.push(*i);
        } else {
            out.queued.push(*i);
        }
    }
    out
}

fn can_share(stages: &[MissionStage], a: usize, b: usize) -> bool {
    let (x, y) = (stages[a].scopes(), stages[b].scopes());
    !x.is_empty() && !y.is_empty() && scope::conflict(x, &stage_tag(a), y, &stage_tag(b)).is_ok()
}

/// The stages with an agent running, or being started right now.
pub fn active(mission: &Mission, site: &Site<'_>) -> Vec<usize> {
    let is_active = |stage: &MissionStage| {
        stage.card_id.is_some_and(|id| site.starting.contains(&id))
            || stage_card(stage, site)
                .and_then(|c| c.agent.as_ref())
                .is_some_and(|a| a.is_live())
    };
    (0..mission.stages.len())
        .filter(|i| is_active(&mission.stages[*i]))
        .collect()
}

/// The stages that could start: not begun, let go by the user, and with everything they build on merged. In wave
/// order.
pub(super) fn ready(mission: &Mission, statuses: &[StageStatus]) -> Vec<usize> {
    let is_let_go = |wave: usize, i: usize| {
        wave == 1
            || mission.autonomy == MissionAutonomy::RunToEnd
            || mission.stages[i].continued_at.is_some()
    };
    dag::waves(&mission.stages)
        .into_iter()
        .flat_map(|w| w.stages.into_iter().map(move |i| (w.number, i)))
        .filter(|(wave, i)| {
            statuses[*i] == StageStatus::NotStarted
                && is_let_go(*wave, *i)
                && dag::prerequisites(&mission.stages, *i)
                    .iter()
                    .all(|p| statuses[*p] == StageStatus::Merged)
        })
        .map(|(_, i)| i)
        .collect()
}

/// Whether a stage others build on has really merged. With pull requests, GitHub has to say so: dragging the card to
/// Done isn't enough. Without any, a card in Done is.
pub fn is_merged(card: Option<&Card>, site: &Site<'_>) -> bool {
    let Some(card) = card else {
        return false;
    };
    let pulls = card.agent.as_ref().map_or(&[][..], |a| &a.pull_requests);
    if pulls.is_empty() {
        return is_done_column(site.board, card.column_id);
    }
    let states: Vec<ShownState> = pulls
        .iter()
        .map(|p| shown_state((p, site.pull(&p.url))))
        .collect();
    states.contains(&ShownState::Merged) && !states.iter().any(|s| s.is_live())
}

/// Whether an agent started on `card` gets a worktree of its own.
fn has_own_worktree(card: Option<&Card>, site: &Site<'_>) -> bool {
    let board = site.board;
    let runtime = card
        .and_then(Card::effective_runtime)
        .unwrap_or_else(|| board.effective_runtime());
    let in_folder = match runtime {
        RuntimeKind::Rex => card
            .and_then(|c| c.rex.as_ref())
            .or(board.rex.as_ref())
            .map(|w| w.project_folder),
        RuntimeKind::T3 => card
            .and_then(|c| c.t3.as_ref())
            .or(board.t3.as_ref())
            .map(|w| w.project_folder),
    };
    in_folder != Some(true)
}

/// Whether an agent may start on `card`. A card that isn't a stage only waits while the mission is replanning.
/// `worktree` is what the caller asked for; `None` leaves it to the card and board.
pub fn check_start(
    card: CardId,
    worktree: Option<bool>,
    mission: &Mission,
    site: &Site<'_>,
) -> Result<(), StartRefusal> {
    if mission.is_replanning() {
        return Err(StartRefusal::Replanning {
            title: mission.title.clone(),
            questions: mission.questions.len(),
        });
    }
    let Some(i) = mission.stages.iter().position(|s| s.card_id == Some(card)) else {
        return Ok(());
    };
    let own = site.card(card);
    let stage = &mission.stages[i];
    let named = |k: usize| format!("{} \"{}\"", stage_tag(k), mission.stages[k].title);
    let target = named(i);
    if mission.is_frozen()
        && own.is_some_and(|c| text::normalized(&c.notes) != text::normalized(&stage.brief))
    {
        return Err(StartRefusal::Drifted {
            stage: target,
            title: mission.title.clone(),
        });
    }
    let unmerged = unmerged_before(i, mission, site);
    if !unmerged.is_empty() {
        return Err(StartRefusal::Blocked {
            stage: target,
            title: mission.title.clone(),
            unmerged,
        });
    }
    let others: Vec<usize> = active(mission, site)
        .into_iter()
        .filter(|k| *k != i)
        .collect();
    if others.is_empty() {
        return Ok(());
    }
    let running = text::list(others.iter().map(|k| named(*k)));
    if others.len() >= site.max_parallel.get() {
        return Err(StartRefusal::NoPlace {
            stage: target,
            title: mission.title.clone(),
            running,
            max: site.max_parallel,
        });
    }
    if !worktree.unwrap_or_else(|| has_own_worktree(own, site)) {
        return Err(StartRefusal::SharedFolder {
            stage: target,
            running,
        });
    }
    if stage.scopes().is_empty() {
        return Err(StartRefusal::UnknownScopes {
            stage: target,
            running,
            tag: stage_tag(i),
        });
    }
    for k in others {
        let tag = stage_tag(k);
        if mission.stages[k].scopes().is_empty() {
            return Err(StartRefusal::OtherUnknownScopes {
                stage: target,
                other: named(k),
                tag,
            });
        }
        scope::conflict(
            stage.scopes(),
            &stage_tag(i),
            mission.stages[k].scopes(),
            &tag,
        )
        .map_err(|conflict| StartRefusal::Overlap {
            stage: target.clone(),
            tag,
            conflict: Box::new(conflict),
        })?;
    }
    Ok(())
}

fn unmerged_before(stage: usize, mission: &Mission, site: &Site<'_>) -> Vec<Unmerged> {
    dag::prerequisites(&mission.stages, stage)
        .into_iter()
        .filter_map(|k| {
            let before = &mission.stages[k];
            let card = stage_card(before, site);
            (!is_merged(card, site)).then(|| Unmerged {
                tag: stage_tag(k),
                title: before.title.clone(),
                pull: pull_request(card).map(|p| (p.number, shown_state((p, site.pull(&p.url))))),
            })
        })
        .collect()
}

impl Mission {
    /// Whether the caller may start an agent for `card`, which has to be a stage of a mission in Build.
    pub(super) fn check_stage_start(
        &self,
        card: CardId,
        worktree: Option<bool>,
        site: &Site<'_>,
    ) -> Result<(), StartRefusal> {
        let is_stage = self.stages.iter().any(|s| s.card_id == Some(card));
        if self.phase != MissionPhase::Build || !is_stage {
            return Err(StartRefusal::NotAStage(self.title.clone()));
        }
        check_start(card, worktree, self, site)
    }
}
