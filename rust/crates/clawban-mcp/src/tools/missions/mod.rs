//! Missions: proposing one, asking the user, planning, building and checking. What a step means is the domain's
//! ([`clawban_domain::mission::step`]); here an agent's words become events, and what came of them words again.

mod build;
mod info;
mod plan;
mod update;

use std::sync::Arc;

use clawban_domain::board::Board;
use clawban_domain::ids::MissionId;
use clawban_domain::mission::MissionEvent;
use clawban_domain::mission::checks::RunBy;
use clawban_domain::mission::decisions::QuestionDraft;
use clawban_domain::mission::dispatch::MaxParallel;
use clawban_domain::mission::model::{Mission, MissionDraft, find};
use clawban_domain::mission::phase::MissionAutonomy;
use clawban_domain::mission::site::Site;
use clawban_domain::mission::validator::NoRepo;
use clawban_engine::command::{Command, CommandError, Made, MissionCommand, Observed};
use clawban_engine::query::View;
use serde::{Deserialize, Serialize};

use super::lookup::given;
use super::refusal::Refusal;
use super::{Answer, Ask, Tool, ToolError};
use crate::authz::Who;

pub(super) use build::{RecordProof, ReportCheck};
use info::MissionInfo;
pub(super) use plan::{ReviewPlan, SubmitPlan};
pub(super) use update::UpdateMission;

/// How a mission is shown.
type Show = fn(&Mission, &Site<'_>) -> MissionInfo;

impl Ask<'_> {
    /// The board whose missions the caller runs: its captain, the mate of one of them, or a chat no board knows.
    fn runs_missions_on(&self, board: Option<&str>) -> Result<&Board, ToolError> {
        let board = self.board_or_own(board)?;
        let who = self.guard.caller.who;
        if who.board() == Some(board.id) && matches!(who, Who::MissionMate { .. }) {
            return Ok(board);
        }
        if board.captain.is_none() {
            return Err(Refusal::MissionsNeedACaptain(board.name.clone()).into());
        }
        let may = match who {
            Who::Captain { board: own } => own == board.id,
            // A T3 thread that isn't the captain's doesn't speak for the user here.
            Who::User => self.thread.is_none(),
            Who::MissionMate { .. } | Who::Minion { .. } | Who::Card { .. } => false,
        };
        if may {
            return Ok(board);
        }
        Err(Refusal::ForTheCaptain {
            tool: self.guard.tool.to_owned(),
            board: board.name.clone(),
        }
        .into())
    }

    /// The board and mission the caller reviews or checks, and as whom.
    fn judges(
        &self,
        board: Option<&str>,
        mission: Option<&str>,
    ) -> Result<(&Board, &Mission, RunBy), ToolError> {
        let board = self.board_or_own(board)?;
        let who = self.guard.caller.who;
        let is_here = who.board() == Some(board.id);
        let may = match who {
            Who::User => self.thread.is_none(),
            Who::Card { .. } => false,
            Who::Captain { .. } | Who::MissionMate { .. } | Who::Minion { .. } => is_here,
        };
        if !may {
            return Err(Refusal::ForMinionOrCaptain {
                tool: self.guard.tool.to_owned(),
                board: board.name.clone(),
            }
            .into());
        }
        let by = match who {
            Who::Minion { .. } => RunBy::Minion,
            _ => RunBy::Coordinator,
        };
        Ok((board, self.pick_mission(mission, board)?, by))
    }

    /// The mission `name` means on `board`; without a name the live one, or the only open one. A mission's mate has
    /// only its own.
    pub(super) fn pick_mission(
        &self,
        name: Option<&str>,
        board: &Board,
    ) -> Result<&Mission, ToolError> {
        let missions = self.view.missions_on(board.id);
        if let Who::MissionMate { mission, .. } = self.guard.caller.who {
            let own = missions.iter().find(|m| m.id == mission);
            let own = own.ok_or_else(|| Refusal::OwnMissionGone(board.name.clone()))?;
            let named = given(name).and_then(|name| find(Some(name), missions, None));
            if let Some(other) = named.filter(|named| named.id != own.id) {
                return Err(Refusal::OtherMatesMission {
                    own: own.title.clone(),
                    other: other.title.clone(),
                }
                .into());
            }
            return Ok(own);
        }
        find(name, missions, board.live_mission_id).ok_or_else(|| {
            let open = missions.iter().filter(|m| m.phase.is_open());
            let names: Vec<_> = open.map(|m| format!("\"{}\"", m.title)).collect();
            if names.is_empty() {
                Refusal::NoMissionYet(board.name.clone()).into()
            } else {
                Refusal::WhichMission(names.join(", ")).into()
            }
        })
    }

    /// What is known about the board's agents and pull requests besides the workspace, and who asks.
    fn observed(&self, board: &Board) -> Observed {
        let desk = self.engine.services();
        let seat = self.seat().filter(|(on, _)| *on == board.id);
        Observed {
            pulls: self.known_pulls(board),
            starting: desk.map_or_else(Vec::new, |desk| desk.monitor.starting()),
            by: seat.map(|(_, seat)| seat),
            files: None,
        }
    }

    /// Looks at `mission` as `view` has it.
    fn look<T>(
        &self,
        view: &View,
        mission: MissionId,
        seen: &Observed,
        look: impl FnOnce(&Mission, &Site<'_>) -> T,
    ) -> Result<T, ToolError> {
        let (board, mission) = view.mission(mission).ok_or(CommandError::MissionGone)?;
        let site = Site {
            board,
            cards: view.all_cards().on(board.id),
            pulls: &seen.pulls,
            starting: &seen.starting,
            // Nothing is started or made from it.
            max_parallel: MaxParallel::default(),
            repo: &NoRepo,
            now: self.engine.now(),
            seed: [0; 16],
        };
        Ok(look(mission, &site))
    }

    /// The mission as it is now.
    fn show(&self, mission: MissionId, show: Show) -> Result<MissionInfo, ToolError> {
        let view = self.engine.view();
        let (board, _) = view.mission(mission).ok_or(CommandError::MissionGone)?;
        self.look(&view, mission, &self.observed(board), show)
    }

    /// Takes one step in a mission. Returns the boards after it.
    fn step(
        &self,
        board: &Board,
        mission: MissionId,
        event: MissionEvent,
        seen: &Observed,
    ) -> Result<Arc<View>, ToolError> {
        self.engine.apply(step(board, mission, event, seen))?;
        Ok(self.engine.view())
    }

    /// Messages from here on are only written down.
    fn is_dry_run(&self) -> bool {
        let desk = self.engine.services();
        desk.is_some_and(|desk| !desk.tools.out.is_live())
    }
}

fn step(board: &Board, mission: MissionId, event: MissionEvent, seen: &Observed) -> Command {
    let event = Box::new(event);
    MissionCommand::Step {
        board: board.id,
        mission,
        event,
        seen: Box::new(seen.clone()),
    }
    .into()
}

/// Marks what a pull request's author wrote, when any of it is in there.
fn shown(said: String, info: MissionInfo) -> Answer<MissionInfo> {
    if info.has_outside_words() {
        Answer::Fenced(said, info)
    } else {
        Answer::Plain(said, info)
    }
}

pub(super) struct StartMission;

#[derive(Deserialize)]
pub(super) struct StartArgs {
    board: Option<String>,
    goal: Option<String>,
    title: Option<String>,
    autonomy: Option<String>,
    milestone: Option<String>,
}

impl Tool for StartMission {
    type Args = StartArgs;
    type Output = MissionInfo;

    fn run(args: StartArgs, ask: &Ask<'_>) -> Result<Answer<MissionInfo>, ToolError> {
        if let Who::MissionMate { .. } = ask.guard.caller.who {
            return Err(Refusal::MateStartsMission.into());
        }
        let board = ask.runs_missions_on(args.board.as_deref())?;
        let mission = MissionDraft {
            goal: args.goal.unwrap_or_default(),
            title: args.title,
            autonomy: args.autonomy.as_deref().and_then(MissionAutonomy::parse),
            milestone: args.milestone,
        };
        let propose = MissionCommand::Propose {
            board: board.id,
            mission,
        };
        let (id, is_new) = match ask.engine.apply(propose)?.made {
            Made::Mission(id) => (id, true),
            Made::MissionThere(id) => (id, false),
            _ => return Err(CommandError::MissionGone.into()),
        };
        let view = ask.engine.view();
        let (_, mission) = view.mission(id).ok_or(CommandError::MissionGone)?;
        let said = if is_new {
            format!(
                "Proposed mission \"{}\". The user sees a card in the chat with Start planning and Not now; you'll get a \
                 [Clawban] message with their choice. Until then, don't plan it, create cards or start agents for it.",
                mission.title
            )
        } else {
            let phase = mission.phase.label();
            format!("That mission already exists ({phase}); the user answers it in the chat.")
        };
        Ok(shown(said, ask.show(id, MissionInfo::of)?))
    }
}

pub(super) struct AskUser;

#[derive(Deserialize)]
pub(super) struct AskArgs {
    board: Option<String>,
    mission: Option<String>,
    question: Option<String>,
    context: Option<String>,
    options: Option<Vec<String>>,
    blocks: Option<String>,
}

/// What was asked, or the mission as it stands when it was asked before.
#[derive(Serialize)]
#[serde(untagged)]
pub(super) enum Asked {
    Now { mission: String, question: String },
    Before(Box<MissionInfo>),
}

impl Tool for AskUser {
    type Args = AskArgs;
    type Output = Asked;

    fn run(args: AskArgs, ask: &Ask<'_>) -> Result<Answer<Asked>, ToolError> {
        let board = ask.runs_missions_on(args.board.as_deref())?;
        let mission = ask.pick_mission(args.mission.as_deref(), board)?;
        let question = QuestionDraft {
            question: args.question.unwrap_or_default(),
            context: args.context,
            options: args.options.unwrap_or_default(),
            blocks: args.blocks,
        };
        let asked = MissionEvent::DecisionAsked(question);
        let view = ask.step(board, mission.id, asked, &Observed::default())?;
        let (_, now) = view.mission(mission.id).ok_or(CommandError::MissionGone)?;
        let new = now.questions.last();
        let Some(new) = new.filter(|_| now.questions.len() > mission.questions.len()) else {
            let said = "The user already has that question to answer.".to_owned();
            let info = ask.show(mission.id, MissionInfo::of)?;
            return Ok(Answer::Plain(said, Asked::Before(Box::new(info))));
        };
        let said = format!(
            "Asked. It shows in the chat as a card; their answer comes back as a [Clawban] \"Decision D{}\" message. Don't \
             continue past it on a guess.",
            now.next_decision_number()
        );
        let asked = Asked::Now {
            mission: now.title.clone(),
            question: new.question.clone(),
        };
        Ok(Answer::Plain(said, asked))
    }
}
