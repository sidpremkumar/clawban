//! The plan: submitting it for the user's approval, and its review.

use clawban_domain::board::Board;
use clawban_domain::mission::MissionEvent;
use clawban_domain::mission::acceptance::AcceptanceDraft;
use clawban_domain::mission::checks::RunBy;
use clawban_domain::mission::phase::MissionPhase;
use clawban_domain::mission::plan::{PlanDraft, StageDraft};
use clawban_domain::mission::review::{LensDraft, ReviewDraft};
use clawban_domain::mission::scoping::ScopingDraft;
use clawban_domain::mission::strings::planning::{Vetting, submitted};
use clawban_domain::mission::strings::refusals::ReviewError;
use clawban_engine::command::{CommandError, Observed};
use serde::{Deserialize, Serialize};

use super::MissionInfo;
use crate::tools::refusal::Refusal;
use crate::tools::{Answer, Ask, Tool, ToolError};

/// One lens of the planning's search, as an agent sends it.
#[derive(Deserialize)]
pub(super) struct ScopingArg {
    #[serde(default)]
    lens: String,
    #[serde(default)]
    status: String,
    citations: Option<Vec<String>>,
    limit_reason: Option<String>,
}

impl From<ScopingArg> for ScopingDraft {
    fn from(arg: ScopingArg) -> Self {
        Self {
            lens: arg.lens,
            status: arg.status,
            citations: arg.citations.unwrap_or_default(),
            limit_reason: arg.limit_reason,
        }
    }
}

/// An acceptance criterion, as an agent sends it.
#[derive(Deserialize)]
pub(super) struct AcceptanceArg {
    #[serde(default)]
    id: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    stage: String,
    #[serde(default)]
    proof_signal: String,
    status: Option<String>,
}

impl From<AcceptanceArg> for AcceptanceDraft {
    fn from(arg: AcceptanceArg) -> Self {
        Self {
            id: arg.id,
            text: arg.text,
            stage: arg.stage,
            proof_signal: arg.proof_signal,
            status: arg.status,
        }
    }
}

/// Every item as its draft.
pub(super) fn drafts<T: Into<U>, U>(all: Vec<T>) -> Vec<U> {
    all.into_iter().map(Into::into).collect()
}

pub(crate) struct SubmitPlan;

#[derive(Deserialize)]
struct StageArg {
    #[serde(default)]
    title: String,
    #[serde(default)]
    brief: String,
    deps: Option<Vec<String>>,
    write_scopes: Option<Vec<String>>,
    size: Option<String>,
}

impl From<StageArg> for StageDraft {
    fn from(arg: StageArg) -> Self {
        Self {
            title: arg.title,
            brief: arg.brief,
            deps: arg.deps,
            write_scopes: arg.write_scopes,
            size: arg.size,
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct SubmitArgs {
    board: Option<String>,
    mission: Option<String>,
    summary: Option<String>,
    stages: Option<Vec<StageArg>>,
    agent_defaults: Option<Vec<String>>,
    scoping: Option<Vec<ScopingArg>>,
    acceptance: Option<Vec<AcceptanceArg>>,
}

impl Tool for SubmitPlan {
    type Args = SubmitArgs;
    type Output = MissionInfo;

    fn run(args: SubmitArgs, ask: &Ask<'_>) -> Result<Answer<MissionInfo>, ToolError> {
        let board = ask.runs_missions_on(args.board.as_deref())?;
        let mission = ask.pick_mission(args.mission.as_deref(), board)?;
        let plan = PlanDraft {
            summary: args.summary.unwrap_or_default(),
            stages: drafts(args.stages.unwrap_or_default()),
            agent_defaults: args.agent_defaults,
            scoping: args.scoping.map(drafts),
            acceptance: args.acceptance.map(drafts),
        };
        let seen = Observed {
            files: ask.repo_files(board),
            ..Observed::default()
        };
        let view = ask.step(board, mission.id, MissionEvent::PlanSubmitted(plan), &seen)?;
        let (_, now) = view.mission(mission.id).ok_or(CommandError::MissionGone)?;
        let said = match board.minion {
            Some(_) if ask.is_dry_run() => {
                let why = "this is a dry run, and nothing is sent";
                submitted(now, Vetting::Unreachable(why))
            }
            Some(_) => submitted(now, Vetting::Minion),
            None => submitted(now, Vetting::Nobody),
        };
        Ok(Answer::Fenced(said, ask.show(mission.id, MissionInfo::of)?))
    }
}

impl Ask<'_> {
    /// The files of the board's repository, to check write scopes against. `None` when they can't be read.
    fn repo_files(&self, board: &Board) -> Option<Vec<String>> {
        let project = board.t3.as_ref().map(|t3| t3.workspace_root.as_str());
        let repo = board.rex.as_ref().map(|rex| rex.repo_path.as_str());
        let folder = project.or(repo).filter(|folder| !folder.is_empty())?;
        self.engine
            .ports()
            .lookups
            .repo_files(&self.in_home(folder).to_string_lossy())
    }
}

/// A whole number, which some agents write as `2.0`.
#[derive(Clone, Copy, Deserialize)]
#[serde(untagged, expecting = "`plan_revision` must be an integer.")]
enum Whole {
    Int(i64),
    Float(f64),
}

impl Whole {
    fn read(self) -> Result<i64, Refusal> {
        match self {
            Self::Int(number) => Ok(number),
            // Every revision there will ever be is exact in both.
            #[expect(clippy::cast_possible_truncation, reason = "it has no fraction")]
            Self::Float(number) if number.fract() == 0.0 && number.abs() < 1e15 => {
                Ok(number as i64)
            }
            Self::Float(_) => Err(Refusal::NotARevision),
        }
    }
}

pub(crate) struct ReviewPlan;

#[derive(Deserialize)]
struct LensArg {
    #[serde(default)]
    lens: String,
    #[serde(default)]
    verdict: String,
    #[serde(default)]
    summary: String,
    findings: Option<Vec<String>>,
}

impl From<LensArg> for LensDraft {
    fn from(arg: LensArg) -> Self {
        Self {
            lens: arg.lens,
            verdict: arg.verdict,
            summary: arg.summary,
            findings: arg.findings.unwrap_or_default(),
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct ReviewArgs {
    board: Option<String>,
    mission: Option<String>,
    verdict: Option<String>,
    summary: Option<String>,
    findings: Option<Vec<String>>,
    lenses: Option<Vec<LensArg>>,
    disagreements: Option<Vec<String>>,
    plan_revision: Option<Whole>,
}

/// The plan to review, or what was recorded.
#[derive(Serialize)]
#[serde(untagged)]
pub(crate) enum Reviewed {
    Plan(Box<MissionInfo>),
    Verdict(Recorded),
}

#[derive(Serialize)]
pub(crate) struct Recorded {
    mission: String,
    verdict: &'static str,
    raw_verdict: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    plan_revision: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    lenses: Vec<LensSaid>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    disagreements: Vec<String>,
}

#[derive(Serialize)]
struct LensSaid {
    lens: &'static str,
    verdict: &'static str,
}

impl Tool for ReviewPlan {
    type Args = ReviewArgs;
    type Output = Reviewed;

    fn run(args: ReviewArgs, ask: &Ask<'_>) -> Result<Answer<Reviewed>, ToolError> {
        let (board, mission, by) = ask.judges(args.board.as_deref(), args.mission.as_deref())?;
        let title = &mission.title;
        let Some(verdict) = args.verdict else {
            if mission.phase != MissionPhase::Approve {
                let (title, phase) = (title.clone(), mission.phase);
                return Err(
                    CommandError::from(clawban_domain::mission::MissionError::from(
                        ReviewError::NoPlan { title, phase },
                    ))
                    .into(),
                );
            }
            let said = format!(
                "The plan for \"{title}\" (plan_revision {}). Vet all 5 lenses, then call clawban_review_plan with a \
                 verdict.",
                mission.plan_revision.unwrap_or(0)
            );
            let plan = ask.show(mission.id, MissionInfo::to_review)?;
            return Ok(Answer::Fenced(said, Reviewed::Plan(Box::new(plan))));
        };
        let review = ReviewDraft {
            by,
            verdict,
            summary: args.summary.unwrap_or_default(),
            findings: args.findings.unwrap_or_default(),
            lenses: args.lenses.map(drafts),
            disagreements: args.disagreements.unwrap_or_default(),
            plan_revision: args.plan_revision.map(Whole::read).transpose()?,
        };
        let recorded = MissionEvent::ReviewRecorded(review);
        let view = ask.step(board, mission.id, recorded, &Observed::default())?;
        let (_, now) = view.mission(mission.id).ok_or(CommandError::MissionGone)?;
        let review = now.review.as_ref().ok_or(CommandError::MissionGone)?;
        let (verdict, raw) = (review.effective_verdict(), review.verdict);
        let rolled_up = if verdict == raw {
            String::new()
        } else {
            format!(
                " (rolled up from {} to {} by max lens severity)",
                raw.label(),
                verdict.label()
            )
        };
        let told = match by {
            RunBy::Minion if ask.is_dry_run() => ". This is a dry run, so the captain wasn't told.",
            RunBy::Minion => " and the captain was told.",
            RunBy::Coordinator => ".",
        };
        let said = format!(
            "Recorded {}{rolled_up} on \"{title}\". The user sees it on the approve card{told}",
            verdict.label()
        );
        let lenses = review.lenses.iter().map(|lens| LensSaid {
            lens: lens.lens.as_str(),
            verdict: lens.verdict.as_str(),
        });
        let recorded = Recorded {
            mission: title.clone(),
            verdict: verdict.as_str(),
            raw_verdict: raw.as_str(),
            plan_revision: review.plan_revision,
            lenses: lenses.collect(),
            disagreements: review.disagreements.clone(),
        };
        Ok(Answer::Fenced(said, Reviewed::Verdict(recorded)))
    }
}
