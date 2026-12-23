//! The build: proof that a stage works, and the closing checks.

use clawban_domain::mission::checks::{CheckDraft, CheckKind, CheckState, RunBy};
use clawban_domain::mission::phase::MissionPhase;
use clawban_domain::mission::plan::stage_tag;
use clawban_domain::mission::proof::{PassingDraft, ProofDraft};
use clawban_domain::mission::strings::refusals::CheckError;
use clawban_domain::mission::{MissionError, MissionEvent};
use clawban_engine::command::CommandError;
use serde::Deserialize;

use super::MissionInfo;
use crate::tools::lookup::given;
use crate::tools::{Answer, Ask, Tool, ToolError};

pub(crate) struct RecordProof;

/// A criterion the proof shows met: its id and evidence, or only its id when the proof's own line says the rest.
#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "Each `passing_ac` entry must be an object {id, evidence, head_sha?}."
)]
enum PassingArg {
    Id(String),
    Shown {
        #[serde(default)]
        id: String,
        #[serde(default)]
        evidence: String,
        #[serde(alias = "headSHA")]
        head_sha: Option<String>,
    },
}

impl From<PassingArg> for PassingDraft {
    fn from(arg: PassingArg) -> Self {
        match arg {
            PassingArg::Id(id) => Self {
                id,
                evidence: None,
                head_sha: None,
            },
            PassingArg::Shown {
                id,
                evidence,
                head_sha,
            } => Self {
                id,
                evidence: Some(evidence),
                head_sha,
            },
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct ProofArgs {
    board: Option<String>,
    mission: Option<String>,
    stage: Option<String>,
    card: Option<String>,
    proof: Option<String>,
    head_sha: Option<String>,
    passing_ac: Option<Vec<PassingArg>>,
}

impl Tool for RecordProof {
    type Args = ProofArgs;
    type Output = MissionInfo;

    fn run(args: ProofArgs, ask: &Ask<'_>) -> Result<Answer<MissionInfo>, ToolError> {
        let board = ask.runs_missions_on(args.board.as_deref())?;
        let mission = ask.pick_mission(args.mission.as_deref(), board)?;
        let stage = given(args.stage.as_deref());
        // The stage wins, so a card beside it needn't be found.
        let card = given(args.card.as_deref()).filter(|_| stage.is_none());
        let card = card.map(|card| ask.find_card(Some(card), Some(board)));
        let card = card.transpose()?.map(|card| card.id);
        let proof = ProofDraft {
            stage: stage.map(str::to_owned),
            card,
            proof: args.proof.unwrap_or_default(),
            head_sha: args.head_sha,
            passing: args.passing_ac.map(super::plan::drafts),
        };
        let seen = ask.observed(board);
        let view = ask.step(board, mission.id, MissionEvent::ProofRecorded(proof), &seen)?;
        let (_, now) = view.mission(mission.id).ok_or(CommandError::MissionGone)?;
        let mut stages = now.stages.iter().enumerate();
        let is_it = |i: usize| stage.is_some_and(|tag| stage_tag(i).eq_ignore_ascii_case(tag));
        let proved = stages.find(|(i, s)| is_it(*i) || (card.is_some() && s.card_id == card));
        let (i, proved) = proved.ok_or(CommandError::MissionGone)?;
        // What the proof changed about a criterion is that it passed.
        let is_new = |item: &&_| !mission.acceptance.contains(*item);
        let passed: Vec<_> = now.acceptance.iter().filter(is_new).collect();
        let passed: Vec<&str> = passed.iter().map(|item| item.id.as_str()).collect();
        let passed = if passed.is_empty() {
            String::new()
        } else {
            format!(" Verified {} as passing.", passed.join(", "))
        };
        let said = format!(
            "Recorded proof for {} \"{}\".{passed} The user sees it on the Build card.",
            stage_tag(i),
            proved.title
        );
        Ok(Answer::Fenced(said, ask.show(mission.id, MissionInfo::of)?))
    }
}

pub(crate) struct ReportCheck;

#[derive(Deserialize)]
pub(crate) struct CheckArgs {
    board: Option<String>,
    mission: Option<String>,
    check: Option<String>,
    result: Option<String>,
    summary: Option<String>,
    findings: Option<Vec<String>>,
}

impl Tool for ReportCheck {
    type Args = CheckArgs;
    type Output = MissionInfo;

    fn run(args: CheckArgs, ask: &Ask<'_>) -> Result<Answer<MissionInfo>, ToolError> {
        let (board, mission, by) = ask.judges(args.board.as_deref(), args.mission.as_deref())?;
        let title = &mission.title;
        let (check, result) = (given(args.check.as_deref()), given(args.result.as_deref()));
        if check.is_none() && result.is_none() {
            if mission.phase != MissionPhase::Checks {
                let (title, phase) = (title.clone(), mission.phase);
                let why = MissionError::from(CheckError::NotInChecks { title, phase });
                return Err(CommandError::from(why).into());
            }
            let said = format!(
                "Mission \"{title}\": every stage, PR, proof and decision for the closing checks. Run each sweep, then \
                 call clawban_check_result once per check with check, result (pass or fail), summary and findings."
            );
            let info = ask.show(mission.id, MissionInfo::to_check)?;
            return Ok(Answer::Fenced(said, info));
        }
        let (check, result) = (check.unwrap_or_default(), result.unwrap_or_default());
        let report = CheckDraft {
            by,
            check: check.to_owned(),
            result: result.to_owned(),
            summary: args.summary.unwrap_or_default(),
            findings: args.findings.unwrap_or_default(),
        };
        let seen = ask.observed(board);
        let view = ask.step(
            board,
            mission.id,
            MissionEvent::CheckReported(report),
            &seen,
        )?;
        let (_, now) = view.mission(mission.id).ok_or(CommandError::MissionGone)?;
        let kind = CheckKind::parse(check);
        let recorded = kind.and_then(|kind| now.check(kind));
        let recorded = recorded.ok_or(CommandError::MissionGone)?;
        let has_passed = recorded.state == CheckState::Passed;
        let is_done = now.phase == MissionPhase::Done;
        let mut said = format!(
            "Recorded {} {} on \"{title}\". The user sees it on the Checks card",
            recorded.kind.label(),
            if has_passed { "PASS" } else { "FAIL" }
        );
        if is_done {
            said += "; both checks passed, so the mission is done.";
        }
        said += match (by, is_done) {
            (RunBy::Minion, false) if ask.is_dry_run() => {
                ". This is a dry run, so the captain wasn't told."
            }
            (RunBy::Minion, true) if ask.is_dry_run() => {
                " This is a dry run, so the captain wasn't told."
            }
            (RunBy::Minion, false) => " and the captain was told.",
            (RunBy::Minion, true) => " The captain was told.",
            (RunBy::Coordinator, true) => {
                " Tell the user in the chat that it's done, with what each check found."
            }
            (RunBy::Coordinator, false) if has_passed => ".",
            (RunBy::Coordinator, false) => {
                ". Tell the user what it found and propose fixes as new cards (`clawban_add_cards`, then \
                 `clawban_update_mission` add_cards); never merge."
            }
        };
        Ok(Answer::Fenced(said, ask.show(mission.id, MissionInfo::of)?))
    }
}
