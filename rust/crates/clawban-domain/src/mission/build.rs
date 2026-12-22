//! The build: where each stage stands, which wave can go next, and what the coordinator is owed about it.

use super::checks::RunBy;
use super::dag;
use super::dispatch;
use super::model::{Mission, is_done_column};
use super::phase::{MissionAutonomy, MissionPhase};
use super::plan::{MissionStage, stage_tag};
use super::proof;
use super::site::Site;
use super::strings::refusals::ContinueError;
use super::strings::{building, notes};
use super::text;
use crate::card::Card;
use crate::ids::StageId;
use crate::pr::{PrState, PullRequestRef};

named_enum! {
    /// Where a stage stands, read off its card.
    pub enum StageStatus {
        NotStarted = "notStarted",
        Working = "working",
        PrOpen = "prOpen",
        Merged = "merged",
    }
}

impl StageStatus {
    /// Its pull request is up, or already merged.
    pub const fn has_delivered(self) -> bool {
        matches!(self, Self::PrOpen | Self::Merged)
    }
}

/// Where a stage stands: merged when its card is in a Done column or all its pull requests are finished, then by its
/// agent and whether a pull request is open.
pub fn status(card: Option<&Card>, site: &Site<'_>) -> StageStatus {
    let Some(card) = card else {
        return StageStatus::NotStarted;
    };
    let agent = card.agent.as_ref();
    if is_done_column(site.board, card.column_id) || agent.is_some_and(|a| a.all_prs_done()) {
        return StageStatus::Merged;
    }
    match agent {
        None => StageStatus::NotStarted,
        Some(a) if a.open_pr_count() > 0 => StageStatus::PrOpen,
        Some(_) => StageStatus::Working,
    }
}

/// The card made for a stage, unless it is being deleted.
pub fn stage_card<'a>(stage: &MissionStage, site: &Site<'a>) -> Option<&'a Card> {
    site.card(stage.card_id?)
}

/// Where every stage stands, in order.
pub fn statuses(mission: &Mission, site: &Site<'_>) -> Vec<StageStatus> {
    mission
        .stages
        .iter()
        .map(|s| status(stage_card(s, site), site))
        .collect()
}

/// The pull request to show for a card: the last open one, else the last.
pub fn pull_request(card: Option<&Card>) -> Option<&PullRequestRef> {
    let pulls = &card?.agent.as_ref()?.pull_requests;
    pulls
        .iter()
        .rfind(|p| p.state == Some(PrState::Open))
        .or_else(|| pulls.last())
}

/// The first wave with a stage that hasn't merged.
pub fn current_wave(mission: &Mission, site: &Site<'_>) -> Option<usize> {
    current(mission, site).map(|(wave, _)| wave)
}

/// The first stage that hasn't merged, in wave order.
pub fn current_stage(mission: &Mission, site: &Site<'_>) -> Option<usize> {
    current(mission, site).map(|(_, stage)| stage)
}

fn current(mission: &Mission, site: &Site<'_>) -> Option<(usize, usize)> {
    let statuses = statuses(mission, site);
    dag::waves(&mission.stages).into_iter().find_map(|wave| {
        let unmerged = |i: &usize| statuses[*i] != StageStatus::Merged;
        Some((wave.number, wave.stages.into_iter().find(unmerged)?))
    })
}

/// The wave a paused mission can go on to: every earlier stage has its pull request up. One Continue covers all of
/// it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NextWave {
    /// Counted from 1; never the first, which starts with the approval.
    pub number: usize,
    /// Its stages that haven't started. Never empty.
    pub stages: Vec<usize>,
    /// How many stages the wave has, started or not.
    pub size: usize,
    /// What `stages` directly build on.
    pub prerequisites: Vec<usize>,
    /// All of those have merged.
    pub is_unblocked: bool,
    /// The user hasn't pressed Continue for all of it yet.
    pub needs_continue: bool,
}

/// The wave a paused build can go on to, pressed or not. `None` while a decision waits.
pub fn next_wave(mission: &Mission, statuses: &[StageStatus]) -> Option<NextWave> {
    let pauses = mission.phase == MissionPhase::Build
        && mission.autonomy == MissionAutonomy::PauseEachStage
        && mission.questions.is_empty();
    if !pauses {
        return None;
    }
    for wave in dag::waves(&mission.stages) {
        let size = wave.stages.len();
        let (waiting, begun): (Vec<usize>, Vec<usize>) = wave
            .stages
            .into_iter()
            .partition(|i| statuses[*i] == StageStatus::NotStarted);
        if waiting.is_empty() {
            if begun.iter().all(|i| statuses[*i].has_delivered()) {
                continue;
            }
            return None;
        }
        if wave.number == 1 {
            return None;
        }
        let mut prerequisites: Vec<usize> = waiting
            .iter()
            .flat_map(|i| dag::direct_prerequisites(&mission.stages, *i))
            .collect();
        prerequisites.sort_unstable();
        prerequisites.dedup();
        return Some(NextWave {
            number: wave.number,
            size,
            is_unblocked: prerequisites
                .iter()
                .all(|i| statuses[*i] == StageStatus::Merged),
            needs_continue: waiting
                .iter()
                .any(|i| mission.stages[*i].continued_at.is_none()),
            prerequisites,
            stages: waiting,
        });
    }
    None
}

/// The wave the user is asked to press Continue for.
pub fn continue_ask(mission: &Mission, site: &Site<'_>) -> Option<NextWave> {
    next_wave(mission, &statuses(mission, site)).filter(|w| w.needs_continue)
}

impl Mission {
    /// The user pressed Continue, or said so in the chat naming a stage or wave (`target`): the whole next wave may
    /// run. Returns the message for the coordinator.
    pub(super) fn press_continue(
        &mut self,
        target: Option<&str>,
        site: &Site<'_>,
    ) -> Result<String, ContinueError> {
        let statuses = statuses(self, site);
        let Some(wave) = next_wave(self, &statuses).filter(|w| w.needs_continue) else {
            return Err(ContinueError::NothingWaiting {
                title: self.title.clone(),
                autonomy: self.autonomy,
            });
        };
        if let Some(name) = text::filled(target)
            && !self.is_in(&name, &wave)
        {
            return Err(ContinueError::other(name, self, &wave));
        }
        let message = building::continued(
            self,
            &wave,
            &statuses,
            &dispatch::active(self, site),
            site.max_parallel,
        );
        for i in &wave.stages {
            self.stages[*i].continued_at.get_or_insert(site.now);
        }
        self.updated_at = site.now;
        Ok(message)
    }

    fn is_in(&self, name: &str, wave: &NextWave) -> bool {
        let upper = name.to_uppercase();
        let number = wave.number;
        [
            format!("W{number}"),
            format!("WAVE {number}"),
            format!("WAVE{number}"),
        ]
        .contains(&upper)
            || wave
                .stages
                .iter()
                .any(|i| upper == stage_tag(*i) || name == self.stages[*i].title)
    }
}

/// What a note to the coordinator is about. It is owed until it is delivered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoteKind {
    /// A stage's pull request is up.
    Checkpoint(StageId),
    /// A stage merged, and what waited on it can start.
    Merged(StageId),
    /// Every stage merged.
    AllMerged,
}

/// A note the coordinator is owed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildNote {
    pub kind: NoteKind,
    pub message: String,
    /// What to notify the user of when it is delivered: the build now waits for their Continue.
    pub user_note: Option<String>,
}

/// What the coordinator is owed about the build right now. Nothing while a decision waits on the user.
///
/// - A stage's pull request came up and its agent has stopped: a checkpoint. In a paused mission the one that
///   completes a wave also asks the user to press Continue for the next.
/// - A stage merged: what may start now, as many as fit side by side.
/// - Every stage merged: the mission is about to move on to its checks.
pub fn notes_due(mission: &Mission, site: &Site<'_>) -> Vec<BuildNote> {
    let has_cards = mission.stages.iter().all(|s| s.card_id.is_some());
    let is_building = mission.phase == MissionPhase::Build && !mission.stages.is_empty();
    if !is_building || !has_cards || !mission.questions.is_empty() {
        return Vec::new();
    }
    let statuses = statuses(mission, site);
    if statuses.iter().all(|s| *s == StageStatus::Merged) {
        let runner = runner(site);
        return vec![BuildNote {
            kind: NoteKind::AllMerged,
            message: building::all_merged(mission, runner),
            user_note: None,
        }];
    }
    let mut due = Due {
        mission,
        site,
        numbers: dag::wave_numbers(&mission.stages),
        next: next_wave(mission, &statuses).filter(|w| w.needs_continue),
        ready: dispatch::ready(mission, &statuses),
        active: dispatch::active(mission, site),
        statuses,
    };
    (0..mission.stages.len())
        .filter_map(|i| due.merged(i).or_else(|| due.checkpoint(i)))
        .collect()
}

/// Who runs the closing checks on this board.
pub fn runner(site: &Site<'_>) -> RunBy {
    if site.board.minion.is_some() {
        RunBy::Minion
    } else {
        RunBy::Coordinator
    }
}

/// Working out the notes for one mission, stage by stage. A start or a Continue is only ever in one of them.
struct Due<'a, 's> {
    mission: &'a Mission,
    site: &'a Site<'s>,
    statuses: Vec<StageStatus>,
    numbers: Vec<usize>,
    /// The wave to ask for, until a note asks.
    next: Option<NextWave>,
    /// The stages that may start, until a note says so.
    ready: Vec<usize>,
    active: Vec<usize>,
}

impl Due<'_, '_> {
    fn merged(&mut self, i: usize) -> Option<BuildNote> {
        let stage = &self.mission.stages[i];
        if self.statuses[i] != StageStatus::Merged || stage.merged_note_at.is_some() {
            return None;
        }
        let stages = &self.mission.stages;
        // The last of a stage's prerequisites carries its start.
        let unlocked = |k: usize| dag::direct_prerequisites(stages, k).last() == Some(&i);
        // A merge also frees a place for a stage of the same wave that had to wait for one.
        let refills = |k: usize| {
            let before = dag::direct_prerequisites(stages, k);
            self.numbers[k] == self.numbers[i]
                && (before.is_empty() || before.iter().any(|p| stages[*p].merged_note_at.is_some()))
        };
        let (mut candidates, rest): (Vec<usize>, Vec<usize>) =
            self.ready.iter().partition(|k| unlocked(**k));
        candidates.extend(rest.into_iter().filter(|k| refills(*k)));
        let batch = dispatch::batch(
            &candidates,
            self.mission,
            &self.active,
            self.site.max_parallel,
        );
        if batch.start.is_empty() {
            return None;
        }
        self.ready.retain(|k| !batch.start.contains(k));
        Some(BuildNote {
            kind: NoteKind::Merged(stage.id),
            message: building::merged(self.mission, i, &batch, self.site.max_parallel),
            user_note: None,
        })
    }

    fn checkpoint(&mut self, i: usize) -> Option<BuildNote> {
        let stage = &self.mission.stages[i];
        if stage.checkpoint_at.is_some() || !self.statuses[i].has_delivered() {
            return None;
        }
        let card = stage_card(stage, self.site);
        let merged = self.statuses[i] == StageStatus::Merged;
        let is_running = card
            .and_then(|c| c.agent.as_ref())
            .is_some_and(|a| a.status.is_active());
        if !merged && is_running {
            return None;
        }
        let asks = self
            .next
            .as_ref()
            .is_some_and(|w| w.number > self.numbers[i]);
        // One found already merged only matters when the user has to press Continue.
        if merged && !asks {
            return None;
        }
        let next = asks.then(|| self.next.take()).flatten();
        let head = proof::open_head(stage, card, self.site).filter(|_| !merged);
        Some(BuildNote {
            kind: NoteKind::Checkpoint(stage.id),
            message: building::checkpoint(
                self.mission,
                i,
                &building::Checkpoint {
                    pull: pull_request(card),
                    merged,
                    next: next.as_ref(),
                    statuses: &self.statuses,
                    open_head: head,
                },
            ),
            user_note: next.map(|w| notes::continue_note(self.mission, i, &w, merged)),
        })
    }
}
