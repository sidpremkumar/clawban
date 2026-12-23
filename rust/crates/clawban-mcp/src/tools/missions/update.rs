//! Changes to a mission: its words, its cards, what the user decided in the chat, and what the build turned up. Either
//! all of a call holds or none of it does.

use clawban_domain::board::Board;
use clawban_domain::ids::{CardId, MissionId, QuestionId};
use clawban_domain::mission::amendment::{AmendmentDraft, EscapeDraft, SupersessionDraft};
use clawban_domain::mission::build::{NextWave, continue_ask};
use clawban_domain::mission::decisions::resolve;
use clawban_domain::mission::model::{DetailsDraft, Mission};
use clawban_domain::mission::strings::refusals::AnswerError;
use clawban_domain::mission::{MissionError, MissionEvent};
use clawban_engine::command::{CardCommand, CardField, Command, CommandError, Observed};
use serde::Deserialize;
use serde::de::IgnoredAny;

use super::plan::{AcceptanceArg, ScopingArg, drafts};
use super::{MissionInfo, step};
use crate::authz::Who;
use crate::tools::handoff::notes_of;
use crate::tools::lookup::given;
use crate::tools::refusal::Refusal;
use crate::tools::{Answer, Ask, Tool, ToolError};

/// "Q2", or only its number.
#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "`decided` must be a list of {question, answer}."
)]
enum QuestionName {
    Number(u32),
    Text(String),
}

impl QuestionName {
    fn text(self) -> String {
        match self {
            Self::Number(number) => format!("Q{number}"),
            Self::Text(text) => text,
        }
    }
}

#[derive(Deserialize)]
struct DecidedArg {
    question: Option<QuestionName>,
    answer: Option<String>,
}

#[derive(Deserialize)]
struct SupersessionArg {
    #[serde(default)]
    id: String,
    #[serde(default)]
    replacement_id: String,
    #[serde(default)]
    replacement_text: String,
    #[serde(default)]
    stage_tag: String,
    #[serde(default)]
    proof_signal: String,
}

impl From<SupersessionArg> for SupersessionDraft {
    fn from(arg: SupersessionArg) -> Self {
        Self {
            id: arg.id,
            replacement_id: arg.replacement_id,
            replacement_text: arg.replacement_text,
            stage: arg.stage_tag,
            proof_signal: arg.proof_signal,
        }
    }
}

#[derive(Deserialize)]
struct BriefArg {
    #[serde(default)]
    stage: String,
    #[serde(default)]
    brief: String,
}

#[derive(Deserialize)]
struct AmendmentArg {
    #[serde(default)]
    reason: String,
    affected_stages: Option<Vec<String>>,
    #[serde(default)]
    summary: String,
    supersedes_ac: Option<Vec<SupersessionArg>>,
    updated_briefs: Option<Vec<BriefArg>>,
}

impl From<AmendmentArg> for AmendmentDraft {
    fn from(arg: AmendmentArg) -> Self {
        let briefs = arg.updated_briefs.unwrap_or_default().into_iter();
        Self {
            reason: arg.reason,
            affected_stages: arg.affected_stages.unwrap_or_default(),
            summary: arg.summary,
            supersedes: drafts(arg.supersedes_ac.unwrap_or_default()),
            updated_briefs: briefs.map(|b| (b.stage, b.brief)).collect(),
        }
    }
}

#[derive(Deserialize)]
struct EscapeArg {
    #[serde(default)]
    stage: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    description: String,
}

impl From<EscapeArg> for EscapeDraft {
    fn from(arg: EscapeArg) -> Self {
        Self {
            stage: arg.stage,
            kind: arg.kind,
            description: arg.description,
        }
    }
}

/// What only the user does, in the app. An agent that tries is told so.
#[derive(Deserialize)]
struct NotOverMcp {
    approve_amendment: Option<IgnoredAny>,
    resolve_amendment: Option<IgnoredAny>,
    amendment_approval: Option<IgnoredAny>,
    amendments: Option<IgnoredAny>,
    original_plan_digest: Option<IgnoredAny>,
    effective_plan_digest: Option<IgnoredAny>,
    frozen_at: Option<IgnoredAny>,
}

impl NotOverMcp {
    const fn check(&self) -> Result<(), Refusal> {
        if self.approve_amendment.is_some()
            || self.resolve_amendment.is_some()
            || self.amendment_approval.is_some()
            || self.amendments.is_some()
        {
            return Err(Refusal::AmendmentsAreTheUsers);
        }
        if self.original_plan_digest.is_some()
            || self.effective_plan_digest.is_some()
            || self.frozen_at.is_some()
        {
            return Err(Refusal::DigestsAreClawbans);
        }
        Ok(())
    }
}

pub(crate) struct UpdateMission;

#[derive(Deserialize)]
pub(crate) struct UpdateArgs {
    board: Option<String>,
    mission: Option<String>,
    title: Option<String>,
    goal: Option<String>,
    notes: Option<String>,
    agent_defaults: Option<Vec<String>>,
    base_branch: Option<String>,
    scoping: Option<Vec<ScopingArg>>,
    acceptance: Option<Vec<AcceptanceArg>>,
    pending_amendment: Option<AmendmentArg>,
    escapes: Option<Vec<EscapeArg>>,
    add_cards: Option<Vec<String>>,
    remove_cards: Option<Vec<String>>,
    decided: Option<Vec<DecidedArg>>,
    #[serde(rename = "continue")]
    go_on: Option<String>,
    #[serde(flatten)]
    not_over_mcp: NotOverMcp,
}

/// What a call changes, in order.
struct Changes {
    commands: Vec<Command>,
    escapes: usize,
    has_amendment: bool,
    /// The wave the user said to go on to.
    goes_on: Option<NextWave>,
}

impl Ask<'_> {
    /// The cards that join or leave the mission.
    fn card_changes(
        &self,
        add: &[String],
        remove: &[String],
        board: &Board,
        mission: &Mission,
    ) -> Result<Vec<Command>, ToolError> {
        let field = |card: CardId, to: Option<MissionId>| -> Command {
            CardCommand::Edit(card, vec![CardField::Mission(to)]).into()
        };
        let mut changes = Vec::new();
        for name in add.iter().filter_map(|name| given(Some(name))) {
            let card = self.find_card(Some(name), Some(board))?;
            let mut missions = self.view.missions_on(board.id).iter();
            let is_its = |m: &Mission| Some(m.id) == card.mission_id && m.id != mission.id;
            if missions.any(|m| m.phase.is_open() && is_its(m)) {
                return Err(Refusal::InAnotherMission(card.title.clone()).into());
            }
            changes.push(field(card.id, Some(mission.id)));
        }
        for name in remove.iter().filter_map(|name| given(Some(name))) {
            let card = self.find_card(Some(name), Some(board))?;
            if card.mission_id == Some(mission.id) {
                let stays = mission.check_detach(card.id, &card.title);
                stays.map_err(|why| CommandError::from(MissionError::from(why)))?;
                changes.push(field(card.id, None));
            }
        }
        Ok(changes)
    }

    fn changes(
        &self,
        args: UpdateArgs,
        board: &Board,
        mission: &Mission,
        seen: &Observed,
    ) -> Result<Changes, ToolError> {
        let mut events = Vec::new();
        let details = DetailsDraft {
            title: args.title,
            goal: args.goal,
            notes: args.notes,
            agent_defaults: args.agent_defaults,
            base_branch: args.base_branch,
        };
        if details != DetailsDraft::default() {
            events.push(MissionEvent::DetailsEdited(details));
        }
        let scoping = args.scoping.map(drafts);
        events.extend(scoping.map(MissionEvent::ScopingEdited));
        let acceptance = args.acceptance.map(drafts);
        events.extend(acceptance.map(MissionEvent::AcceptanceEdited));
        let amendment = args.pending_amendment.map(Into::into);
        let has_amendment = amendment.is_some();
        events.extend(amendment.map(MissionEvent::AmendmentProposed));
        let escapes: Vec<EscapeDraft> = drafts(args.escapes.unwrap_or_default());
        let escape_count = escapes.len();
        if escape_count > 0 {
            events.push(MissionEvent::EscapesRecorded(escapes));
        }
        let decided = args.decided.unwrap_or_default().into_iter().map(|decided| {
            let question = decided.question.map(QuestionName::text);
            (
                question.unwrap_or_default(),
                decided.answer.unwrap_or_default(),
            )
        });
        let answers: Vec<_> = decided.collect();
        let answers: Vec<(QuestionId, String)> =
            resolve(&answers, mission).map_err(|why| self.not_decided(why))?;
        let answered = answers
            .into_iter()
            .map(|(question, answer)| MissionEvent::DecisionAnswered { question, answer });
        events.extend(answered);
        let mut goes_on = None;
        if let Some(target) = given(args.go_on.as_deref()) {
            goes_on = self.look(&self.view, mission.id, seen, continue_ask)?;
            let target = Some(target.to_owned());
            // It goes first: an answer or a new card doesn't change which wave the user said to go on to.
            events.insert(0, MissionEvent::ContinuePressed { target });
        }
        let (add, remove) = (args.add_cards.unwrap_or_default(), args.remove_cards);
        let mut commands: Vec<_> = events
            .into_iter()
            .map(|event| step(board, mission.id, event, seen))
            .collect();
        commands.extend(self.card_changes(&add, &remove.unwrap_or_default(), board, mission)?);
        Ok(Changes {
            commands,
            escapes: escape_count,
            has_amendment,
            goes_on,
        })
    }

    /// The questions it names are the words of who asked them.
    fn not_decided(&self, why: AnswerError) -> Refusal {
        Refusal::NotDecided(match why {
            AnswerError::Unknown { name, waiting } => AnswerError::Unknown {
                name,
                waiting: self.quote(&waiting),
            },
            why => why,
        })
    }

    /// Who hears what the user decided, when that isn't the caller, and whether the caller itself does.
    fn who_hears(&self, mission: &Mission) -> Hears {
        match (self.guard.caller.who, mission.live_mate()) {
            (Who::MissionMate { .. }, _) => Hears::Caller,
            (_, Some(_)) => Hears::Mate,
            (Who::Captain { .. }, None) => Hears::Caller,
            _ => Hears::Captain,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hears {
    Caller,
    Mate,
    Captain,
}

impl Tool for UpdateMission {
    type Args = UpdateArgs;
    type Output = MissionInfo;

    fn run(args: UpdateArgs, ask: &Ask<'_>) -> Result<Answer<MissionInfo>, ToolError> {
        let board = ask.runs_missions_on(args.board.as_deref())?;
        let mission = ask.pick_mission(args.mission.as_deref(), board)?;
        args.not_over_mcp.check()?;
        let notes = given(args.notes.as_deref()).map(str::to_owned);
        let changes = ask.changes(args, board, mission, &ask.observed(board))?;
        if changes.commands.is_empty() {
            let said = format!("Mission \"{}\".", mission.title);
            return Ok(Answer::Fenced(said, ask.show(mission.id, MissionInfo::of)?));
        }
        let told = ask.engine.apply_all(changes.commands)?.told;
        if let Some(notes) = notes {
            ask.note_handoff(board.id, notes_of(mission.id), &notes)?;
        }
        let view = ask.engine.view();
        let (_, now) = view.mission(mission.id).ok_or(CommandError::MissionGone)?;
        let mut said = format!("Updated mission \"{}\".", now.title);
        let hears = ask.who_hears(now);
        let is_dry = ask.is_dry_run();
        let is_new = |d: &&_| !mission.decisions.contains(*d);
        let made = now.decisions.iter().filter(is_new);
        let made: Vec<_> = made
            .map(|d| {
                let decided = format!("{} -> {}", d.question, d.answer);
                format!("{} ({})", d.tag(), ask.quote(&decided))
            })
            .collect();
        if !made.is_empty() {
            said += &format!(" Recorded {}; their cards are gone.", made.join(", "));
        }
        if let Some(amendment) = now.amendments.last().filter(|_| changes.has_amendment) {
            said += &format!(
                " Proposed pending Amendment #{} (awaiting human approval in the Clawban UI).",
                amendment.seq
            );
        }
        if changes.escapes > 0 {
            let s = if changes.escapes == 1 { "" } else { "s" };
            said += &format!(" Recorded {} escape{s}.", changes.escapes);
        }
        if !made.is_empty() && !is_dry {
            said += match hears {
                Hears::Caller => "",
                Hears::Mate => " Passed on to the mission's mate.",
                Hears::Captain => " Passed on to the board's captain.",
            };
        }
        if let Some(wave) = &changes.goes_on {
            said += &format!(" Pressed Continue to {}", wave.ask_label());
            // It was the first thing of the call.
            let what = told.first().map_or("", String::as_str);
            match hears {
                Hears::Caller => said += &format!(". {what}"),
                _ if is_dry => said += ".",
                Hears::Mate => said += "; the mission's mate has been told to start it.",
                Hears::Captain => said += "; the board's captain has been told to start it.",
            }
        }
        if is_dry && hears != Hears::Caller && (!made.is_empty() || changes.goes_on.is_some()) {
            said += " This is a dry run, so nobody was told.";
        }
        Ok(Answer::Fenced(said, ask.show(mission.id, MissionInfo::of)?))
    }
}
