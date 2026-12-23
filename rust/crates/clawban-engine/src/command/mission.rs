//! Missions. What a step means is the domain's ([`clawban_domain::mission::step`]); here it changes the workspace, and
//! what is left to do outside it becomes an errand.

use std::collections::HashSet;

use clawban_domain::ids::{BoardId, CardId, InboxItemId, MissionId};
use clawban_domain::inbox::{InboxItem, InboxKind};
use clawban_domain::mission::cancel::CancelPreview;
use clawban_domain::mission::mates::{MateStart, captain_hears_switch, will_hand_off};
use clawban_domain::mission::model::{MissionDraft, Proposal};
use clawban_domain::mission::site::Site;
use clawban_domain::mission::strings::planning;
use clawban_domain::mission::validator::{NoRepo, RepoFiles};
use clawban_domain::mission::{Effect, MissionEvent, step};
use clawban_domain::pr::PrDetails;

use super::card::{CardCommand, CardField};
use super::{CommandError, Made, Seat};
use crate::engine::Draft;
use crate::events::Errand;

/// What a step goes by that the workspace doesn't know.
#[derive(Clone, Debug, Default)]
pub struct Observed {
    /// The pull requests of the board's cards, as they were last read.
    pub pulls: Vec<PrDetails>,
    /// Cards whose agent is being started right now.
    pub starting: Vec<CardId>,
    /// The files of the board's repository, to check a plan's write scopes against. `None` when they can't be read.
    pub files: Option<Vec<String>>,
    /// The coordinator that asks for the step. What it would be told about it comes back in [`Outcome::told`] instead of
    /// as a message.
    ///
    /// [`Outcome::told`]: super::Outcome::told
    pub by: Option<Seat>,
}

#[derive(Clone, Debug)]
pub enum MissionCommand {
    /// Proposes a mission. The user starts it. One with the same goal that is still open is found instead.
    Propose {
        board: BoardId,
        mission: MissionDraft,
    },
    /// Something happened in a mission, or the user pressed one of its buttons.
    Step {
        board: BoardId,
        mission: MissionId,
        event: Box<MissionEvent>,
        seen: Box<Observed>,
    },
    /// The user opened a mission's chat, or the board's own (`None`). The mission becomes the live one.
    Switch {
        board: BoardId,
        mission: Option<MissionId>,
        /// How starting the mission's own mate went so far.
        mate: MateStart,
    },
    /// Makes a mission the board's live one.
    SetLive {
        board: BoardId,
        mission: Option<MissionId>,
    },
    /// Mirrors a mission to a Linear milestone, or stops.
    SetLinearSync {
        board: BoardId,
        mission: MissionId,
        on: bool,
    },
}

impl MissionCommand {
    pub(super) fn run(self, draft: &mut Draft<'_>) -> Result<Made, CommandError> {
        match self {
            Self::Propose { board, mission } => return propose(draft, board, &mission),
            Self::Step {
                board,
                mission,
                event,
                seen,
            } => return take_step(draft, board, mission, *event, &seen),
            Self::Switch {
                board,
                mission,
                mate,
            } => switch(draft, board, mission, mate)?,
            Self::SetLive { board, mission } => {
                if let Some(mission) = mission {
                    draft.mission(board, mission)?;
                }
                draft.board_mut(board)?.live_mission_id = mission;
            }
            Self::SetLinearSync { board, mission, on } => {
                draft.mission_mut(board, mission)?.set_linear_sync(on);
            }
        }
        Ok(Made::Nothing)
    }
}

fn propose(
    draft: &mut Draft<'_>,
    id: BoardId,
    mission: &MissionDraft,
) -> Result<Made, CommandError> {
    let new = MissionId::random_from(draft.seed.bytes());
    let board = draft.board(id)?;
    let missions = draft.work.missions_on(id);
    match mission.propose(missions, &board.name, new, draft.now)? {
        Proposal::New(mission) => {
            draft
                .work
                .missions
                .entry(id)
                .or_default()
                .edit()
                .push(*mission);
            Ok(Made::Mission(new))
        }
        Proposal::AlreadyThere(mission) => Ok(Made::MissionThere(mission.id)),
    }
}

fn take_step(
    draft: &mut Draft<'_>,
    board_id: BoardId,
    id: MissionId,
    event: MissionEvent,
    seen: &Observed,
) -> Result<Made, CommandError> {
    let seed = draft.seed.bytes();
    let board = draft.board(board_id)?;
    let mut mission = draft.mission(board_id, id)?.clone();
    // The mission forgets its cards when it is cancelled, so this comes first.
    let cancelled = match event {
        MissionEvent::CancelConfirmed { delete_unstarted } => {
            let preview = CancelPreview::new(&mission, draft.work.cards.on(board_id), board);
            Some((preview, delete_unstarted))
        }
        _ => None,
    };
    let repo: &dyn RepoFiles = match &seen.files {
        Some(files) => files,
        None => &NoRepo,
    };
    let site = Site {
        board,
        cards: draft.work.cards.on(board_id),
        pulls: &seen.pulls,
        starting: &seen.starting,
        max_parallel: draft.settings.missions.max_parallel(),
        repo,
        now: draft.now,
        seed,
    };
    let effects = step(&mut mission, event, &site)?;
    let is_own = match seen.by {
        Some(Seat::MissionMate(mate)) => mate == id && mission.live_mate().is_some(),
        Some(Seat::Captain) => mission.live_mate().is_none(),
        Some(Seat::Minion) | None => false,
    };
    *draft.mission_mut(board_id, id)? = mission;
    if let Some((preview, delete_unstarted)) = cancelled {
        leave(draft, &preview, delete_unstarted)?;
    }
    let mut made = Made::Nothing;
    for effect in effects {
        if let Effect::NotifyMate {
            text,
            once_told: None,
        } = &effect
            && is_own
        {
            draft.told.push(text.clone());
            continue;
        }
        if let Some(cards) = perform(draft, board_id, id, effect)? {
            made = Made::Cards(cards);
        }
    }
    Ok(made)
}

/// The cards of a cancelled mission leave it. A deleted one that syncs stays as a tombstone, which has left too.
fn leave(
    draft: &mut Draft<'_>,
    preview: &CancelPreview,
    delete_unstarted: bool,
) -> Result<(), CommandError> {
    let deleted: HashSet<_> = preview.unstarted.iter().collect();
    for card in &preview.cards {
        draft.edit_card(*card, |c| c.mission_id = None)?;
        if delete_unstarted && deleted.contains(card) {
            CardCommand::Delete(*card).run(draft)?;
        }
    }
    Ok(())
}

/// Does what an effect asks of the workspace. The rest is an errand. Returns the cards it made.
fn perform(
    draft: &mut Draft<'_>,
    board: BoardId,
    mission: MissionId,
    effect: Effect,
) -> Result<Option<Vec<CardId>>, CommandError> {
    match effect {
        Effect::CreateCards(cards) => {
            let ids = cards.iter().map(|c| c.id).collect();
            draft.work.cards.extend(cards);
            return Ok(Some(ids));
        }
        Effect::SetCardNotes { card, notes } => {
            // The user may have deleted the stage's card.
            if draft.card(card).is_ok() {
                CardCommand::Edit(card, vec![CardField::Notes(notes)]).run(draft)?;
            }
        }
        Effect::MakeLive => draft.board_mut(board)?.live_mission_id = Some(mission),
        Effect::Post(message) => draft.board_mut(board)?.post(message),
        Effect::AddToInbox { summary, detail } => {
            let [a, b, c, ..] = draft.seed.bytes();
            let id = InboxItemId::random_from([a, b, c]);
            let item = InboxItem::new(id, InboxKind::Fyi, summary, detail, draft.now);
            draft.board_mut(board)?.inbox.push(item);
        }
        effect @ (Effect::StartAgent(_)
        | Effect::StartMate(_)
        | Effect::NotifyMate { .. }
        | Effect::NotifyCaptain(_)
        | Effect::AskMinionToVet { .. }
        | Effect::StartChecks { .. }
        | Effect::NotifyUser(_)) => draft.errands.push(Errand::Mission {
            board,
            mission,
            effect: Box::new(effect),
        }),
    }
    Ok(None)
}

fn switch(
    draft: &mut Draft<'_>,
    id: BoardId,
    mission: Option<MissionId>,
    mate: MateStart,
) -> Result<(), CommandError> {
    let board = draft.board(id)?;
    let live = board.live_mission_id;
    let picked = mission.and_then(|m| draft.mission(id, m).ok());
    if let Some(picked) = picked {
        let hears = live != mission && captain_hears_switch(picked, board);
        let focus = hears.then(|| {
            let old = live.and_then(|live| draft.mission(id, live).ok());
            planning::focus(picked, old)
        });
        let errand = if will_hand_off(picked, mate, draft.now) {
            Some(Errand::HandOffMission {
                board: id,
                mission: picked.id,
                otherwise: focus,
            })
        } else {
            focus.map(|text| Errand::TellCaptain { board: id, text })
        };
        draft.errands.extend(errand);
        draft.board_mut(id)?.live_mission_id = mission;
    }
    draft.panel(id, |panel| super::ui::select(panel, mission));
    Ok(())
}
