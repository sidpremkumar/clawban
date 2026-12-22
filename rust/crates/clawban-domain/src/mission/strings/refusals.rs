//! Why something was refused. Each enum is the error of one module; its text is what the caller reads.

use super::super::acceptance::{self, AcceptanceStatus};
use super::super::amendment;
use super::super::build::NextWave;
use super::super::decisions::question_tag;
use super::super::dispatch::MaxParallel;
use super::super::model::{self, Mission};
use super::super::phase::{MissionAutonomy, MissionPhase};
use super::super::plan::{MAX_STAGES, stage_tag};
use super::super::review::ReviewLens;
use super::super::scope;
use super::super::scoping::{ScopeLens, ScopeStatus};
use super::super::text::list;
use super::briefs;
use super::plural;
use crate::pr::status::ShownState;

/// Why a mission didn't take an event. It is unchanged.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MissionError {
    #[error("\"{title}\" is in the {} phase; this can't happen there.", phase.label())]
    WrongPhase { title: String, phase: MissionPhase },
    #[error("That question isn't waiting any more.")]
    QuestionGone,
    #[error("That amendment isn't waiting any more.")]
    AmendmentGone,
    #[error("{} isn't there yet.", stage_tag(*.0))]
    StageNotThere(usize),
    #[error("\"{0}\" has no such stage.")]
    NoSuchStage(String),
    #[error(transparent)]
    Ask(#[from] AskError),
    #[error(transparent)]
    Plan(#[from] PlanError),
    #[error(transparent)]
    Review(#[from] ReviewError),
    #[error(transparent)]
    Approve(#[from] ApproveError),
    #[error(transparent)]
    Edit(#[from] EditError),
    #[error(transparent)]
    Details(#[from] DetailsError),
    #[error(transparent)]
    Amendment(#[from] AmendmentError),
    #[error(transparent)]
    Escape(#[from] EscapeError),
    #[error(transparent)]
    Start(#[from] StartRefusal),
    #[error(transparent)]
    Continue(#[from] ContinueError),
    #[error(transparent)]
    Proof(#[from] ProofError),
    #[error(transparent)]
    Check(#[from] CheckError),
}

/// Why a mission can't be proposed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProposeError {
    #[error("Missing `goal`: one sentence on what done looks like.")]
    NoGoal,
    #[error(
        "\"{0}\" already has {max} open missions; finish or cancel one first.",
        max = model::OPEN_LIMIT
    )]
    TooMany(String),
}

/// Why a question can't be asked.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AskError {
    #[error("The user hasn't started planning \"{0}\" yet; wait for their [Clawban] message.")]
    NotStarted(String),
    #[error(
        "\"{title}\" is in the {} phase; decisions are asked while it's in Plan (or in Build, when the build shows the \
         plan is wrong).",
        phase.label()
    )]
    WrongPhase { title: String, phase: MissionPhase },
    #[error("Missing `question`.")]
    NoQuestion,
    #[error("{0} decisions already wait on the user. Wait for their answers before asking more.")]
    TooMany(usize),
}

impl AskError {
    pub(in super::super) fn wrong_phase(mission: &Mission) -> Self {
        let title = mission.title.clone();
        match mission.phase {
            MissionPhase::Proposed => Self::NotStarted(title),
            phase => Self::WrongPhase { title, phase },
        }
    }
}

/// Why the user's answers can't be recorded for them.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AnswerError {
    #[error("No question cards wait on the user for \"{0}\".")]
    NoneWaiting(String),
    #[error("No waiting question \"{name}\". Waiting: {waiting}.")]
    Unknown { name: String, waiting: String },
    #[error("Each of `decided` needs the user's `answer`.")]
    Blank,
}

impl AnswerError {
    pub(in super::super) fn unknown(name: &str, mission: &Mission) -> Self {
        if mission.questions.is_empty() {
            return Self::NoneWaiting(mission.title.clone());
        }
        let waiting: Vec<String> = mission
            .questions
            .iter()
            .enumerate()
            .map(|(i, q)| format!("{} \"{}\"", question_tag(i), q.question))
            .collect();
        Self::Unknown {
            name: name.to_owned(),
            waiting: waiting.join("; "),
        }
    }
}

/// Why a stage tag isn't one.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StageTagError {
    #[error("Invalid stage tag \"{0}\" (expected S1, S2, ...).")]
    Invalid(String),
    #[error("Stage \"{tag}\" does not exist (valid stages: S1..S{count}).")]
    Unknown { tag: String, count: usize },
}

/// Why a scoping record doesn't hold up.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ScopingError {
    #[error("At most {max} scoping lenses (got {0}).", max = ScopeLens::ALL.len())]
    TooMany(usize),
    #[error("Invalid scoping `lens` (expected one of: {}).", list(ScopeLens::ALL.iter().map(|l| l.as_str())))]
    UnknownLens,
    #[error("Duplicate scoping lens \"{}\".", .0.as_str())]
    Repeated(ScopeLens),
    #[error(
        "Invalid scoping `status` for lens \"{}\" (expected one of: {}).",
        .0.as_str(),
        list(ScopeStatus::ALL.iter().map(|s| s.as_str()))
    )]
    UnknownStatus(ScopeLens),
    #[error("Scoping lens \"{}\" has status `covered` and requires at least one citation.", .0.as_str())]
    NoCitation(ScopeLens),
    #[error("Scoping lens \"{}\" has status `not_searched` and requires a non-empty `limit_reason`.", .0.as_str())]
    NoReason(ScopeLens),
}

/// Why acceptance criteria don't hold up.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AcceptanceError {
    #[error(
        "At most {max} acceptance criteria per mission (got {0}).",
        max = acceptance::MAX_ITEMS
    )]
    TooMany(usize),
    #[error("Invalid acceptance id \"{0}\" (expected `AC-1`, `AC-2`, etc.).")]
    InvalidId(String),
    #[error("Duplicate acceptance id \"{0}\"; every `AC-*` id must be unique.")]
    RepeatedId(String),
    #[error("Acceptance item {0} needs non-empty `text`.")]
    NoText(String),
    #[error(transparent)]
    Stage(#[from] StageTagError),
    #[error("Acceptance item {0} needs a non-empty `proof_signal`.")]
    NoSignal(String),
    #[error("Acceptance item {id} must start with status `failing` (got \"{status}\").")]
    NotFailing { id: String, status: String },
    #[error("Acceptance item {id} must start `failing` when submitting a plan (got \"{}\").", status.as_str())]
    AlreadyJudged {
        id: String,
        status: AcceptanceStatus,
    },
}

/// Why a mission's scoping or criteria can't be edited in place.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    #[error(
        "Mission \"{0}\" is frozen (`originalPlanDigest` locked); scoping cannot be edited directly after approval. File \
         an escape (`escapes`) or propose a `pending_amendment` for UI approval."
    )]
    ScopingFrozen(String),
    #[error(
        "Mission \"{title}\" is in {}; `scoping` can only be edited via `clawban_update_mission` during Plan (resubmit \
         with `clawban_submit_plan` to revise a plan in Approve).",
        phase.label()
    )]
    ScopingPhase { title: String, phase: MissionPhase },
    #[error(
        "Mission \"{0}\" is frozen (`originalPlanDigest` locked); direct edits to `acceptance` are refused. Propose a \
         `pending_amendment` with `supersedes_ac` for the user to approve in the Clawban UI."
    )]
    AcceptanceFrozen(String),
    #[error(
        "Mission \"{title}\" is in {}; `acceptance` can only be edited via `clawban_update_mission` during Plan \
         (resubmit with `clawban_submit_plan` to revise a plan in Approve).",
        phase.label()
    )]
    AcceptancePhase { title: String, phase: MissionPhase },
    #[error(transparent)]
    Scoping(#[from] ScopingError),
    #[error(transparent)]
    Acceptance(#[from] AcceptanceError),
}

/// Why a mission's own words can't change.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DetailsError {
    #[error("\"{0}\" isn't a valid branch name for base_branch.")]
    InvalidBranch(String),
}

/// Why a write scope isn't valid. The stage and the start of the sentence come from [`PlanIssue`].
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ScopeIssue {
    #[error("has an empty write_scope entry.")]
    Empty,
    #[error(
        "has a write_scope exceeding {max} characters ({0} chars).",
        max = scope::MAX_LENGTH
    )]
    TooLong(usize),
    #[error("has an empty `new:` write_scope path.")]
    EmptyNew,
    #[error("`new: {0}` must be a concrete path without glob wildcards.")]
    WildcardInNew(String),
    #[error("write_scope \"{0}\" must be repo-relative (no leading `/` or `~`).")]
    NotRelative(String),
    #[error("write_scope \"{0}\" contains an invalid path character.")]
    BadCharacter(String),
    #[error("write_scope \"{0}\" has an empty path segment (no `//` or trailing `/`).")]
    EmptySegment(String),
    #[error("write_scope \"{0}\" cannot contain `.` or `..` path segments.")]
    DotSegment(String),
    #[error(
        "write_scope \"{scope}\" has an invalid glob character class in segment \"{segment}\"."
    )]
    BadClass { scope: String, segment: String },
}

/// Why two stages can't run side by side: they could write the same file.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ScopeConflict {
    #[error("{tag} has an invalid write_scope \"{scope}\".")]
    Invalid { tag: String, scope: String },
    #[error(
        "Unordered stages {a} and {b} declare conflicting new: paths (\"new: {a_path}\" vs \"new: {b_path}\"). Add a \
         dependency or separate their paths."
    )]
    NewPaths {
        a: String,
        b: String,
        a_path: String,
        b_path: String,
    },
    #[error(
        "Unordered stages {a} and {b} have overlapping write_scopes on \"{path}\" ({a}: \"{a_scope}\", {b}: \
         \"{b_scope}\"). Add a dependency or narrow write_scopes."
    )]
    OnPath {
        a: String,
        b: String,
        path: String,
        a_scope: String,
        b_scope: String,
    },
    #[error(
        "Unordered stages {a} and {b} have overlapping write_scopes (\"{a_glob}\" intersects \"{b_glob}\"). Add a \
         dependency or narrow write_scopes."
    )]
    Globs {
        a: String,
        b: String,
        a_glob: String,
        b_glob: String,
    },
}

/// One problem with a plan's stages. Its text starts with a code.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PlanIssue {
    #[error(
        "PKT-GRAPH-001: Stage {} depends on unknown stage \"{name}\" (valid stages: {}).",
        stage_tag(*stage),
        valid_stages(*count)
    )]
    UnknownDependency {
        stage: usize,
        name: String,
        count: usize,
    },
    #[error("PKT-GRAPH-002: Dependency cycle detected: {}.", around(.0))]
    Cycle(Vec<usize>),
    #[error(
        "PKT-SCOPE-001: Stage {} has invalid size \"{size}\" (expected one of XS, S, M, L, XL).",
        stage_tag(*stage)
    )]
    UnknownSize { stage: usize, size: String },
    #[error("PKT-SCOPE-001: Stage {} {issue}", stage_tag(*stage))]
    Scope { stage: usize, issue: ScopeIssue },
    #[error(
        "PKT-SCOPE-001: Stage {} declares conflicting new: paths \"new: {a}\" and \"new: {b}\".",
        stage_tag(*stage)
    )]
    ConflictingNew { stage: usize, a: String, b: String },
    #[error("PKT-SCOPE-002: {0}")]
    Overlap(ScopeConflict),
}

fn valid_stages(count: usize) -> String {
    if count == 1 {
        "S1".to_owned()
    } else {
        format!("S1..S{count}")
    }
}

fn around(cycle: &[usize]) -> String {
    let tags: Vec<String> = cycle.iter().map(|i| stage_tag(*i)).collect();
    tags.join(" -> ")
}

fn lines(issues: &[PlanIssue]) -> String {
    let all: Vec<String> = issues.iter().map(ToString::to_string).collect();
    all.join("\n")
}

/// Why a plan can't be submitted.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PlanError {
    #[error("The user hasn't started planning \"{0}\" yet.")]
    NotStarted(String),
    #[error("\"{title}\" is past approval ({}); its cards already exist.", phase.label())]
    PastApproval { title: String, phase: MissionPhase },
    #[error(
        "\"{0}\" is already frozen; propose a `pending_amendment` instead of resubmitting the plan."
    )]
    Frozen(String),
    #[error("{0} decision(s) still wait on the user. Submit the plan once they've answered.")]
    DecisionsWaiting(usize),
    #[error("Missing `summary`.")]
    NoSummary,
    #[error("`stages` must be a non-empty array of {{title, brief}}.")]
    NoStages,
    #[error("At most {MAX_STAGES} stages (got {0}). A bigger job is two missions.")]
    TooManyStages(usize),
    #[error("Stage {0} has no title.")]
    Untitled(String),
    #[error("These briefs are too thin to hand to an agent: {}. {}", list(.0), briefs::stage_sections())]
    ThinBriefs(Vec<String>),
    #[error("These briefs have no **Proof** section: {}. {}", list(.0), briefs::proof())]
    NoProofSection(Vec<String>),
    #[error("Plan validation failed:\n{}", lines(.0))]
    Invalid(Vec<PlanIssue>),
    #[error(transparent)]
    Scoping(#[from] ScopingError),
    #[error(transparent)]
    Acceptance(#[from] AcceptanceError),
}

/// Why a review can't be recorded.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ReviewError {
    #[error("\"{title}\" has no plan waiting for approval (phase: {}).", phase.label())]
    NoPlan { title: String, phase: MissionPhase },
    #[error("verdict must be pass, needs_work or blocked.")]
    UnknownVerdict,
    #[error("Missing `summary`: one line on the verdict's reason.")]
    NoSummary,
    #[error(
        "Structured 5-lens `clawban_review_plan` requires `plan_revision` (current plan_revision is {current}). Reread \
         the current plan with `clawban_review_plan` and include its `plan_revision`."
    )]
    NoRevision { current: u32 },
    #[error(
        "Stale plan review: submitted for plan_revision {given}, but \"{title}\" is now at plan_revision {current}. \
         Reread the current plan with `clawban_review_plan` before submitting a verdict."
    )]
    Stale {
        given: i64,
        title: String,
        current: u32,
    },
    #[error("At most {max} lenses allowed in `lenses` (got {0}). Provide each of the 5 lenses once.", max = ReviewLens::ALL.len())]
    TooManyLenses(usize),
    #[error("Invalid review lens \"{0}\". Expected one of: {max}.", max = list(ReviewLens::ALL.iter().map(|l| l.as_str())))]
    UnknownLens(String),
    #[error("Duplicate lens \"{}\" in `lenses`. Provide each of the 5 lenses once.", .0.as_str())]
    RepeatedLens(ReviewLens),
    #[error("Lens \"{}\" verdict must be pass, needs_work or blocked.", .0.as_str())]
    UnknownLensVerdict(ReviewLens),
    #[error("Lens \"{}\" is missing a non-empty `summary`.", .0.as_str())]
    NoLensSummary(ReviewLens),
    #[error(
        "Structured `lenses` review requires all 5 unique lenses; missing: {}.",
        list(.0.iter().map(|l| l.as_str()))
    )]
    MissingLenses(Vec<ReviewLens>),
}

/// Why the user can't approve the plan. The Swift app hides the button instead of saying.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ApproveError {
    #[error("There is no plan to approve.")]
    NoPlan,
    #[error("The review blocked this plan. It has to be revised first.")]
    Blocked,
    #[error("The minion hasn't reviewed this plan yet.")]
    ReviewPending,
    #[error("The board has no column to put the cards in.")]
    NoColumn,
    #[error("A stage has no title.")]
    UntitledStage,
}

/// Why an amendment can't be proposed, or a card can't leave the mission without one.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AmendmentError {
    #[error(
        "Mission \"{0}\" is not frozen yet; edit the plan directly during Plan instead of filing an amendment."
    )]
    NotFrozen(String),
    #[error("Mission \"{title}\" is in {}; plan amendments can only be proposed during Build.", phase.label())]
    NotBuilding { title: String, phase: MissionPhase },
    #[error(
        "Mission \"{0}\" already has {max} amendments (the maximum allowed).",
        max = amendment::MAX_AMENDMENTS
    )]
    TooMany(String),
    #[error("`pending_amendment` requires a non-empty `reason`.")]
    NoReason,
    #[error("`pending_amendment` requires a non-empty `summary`.")]
    NoSummary,
    #[error("`pending_amendment` requires a non-empty `affected_stages` array (e.g. [\"S2\"]).")]
    NoStages,
    #[error("At most {MAX_STAGES} `affected_stages` entries per amendment (got {0}).")]
    TooManyStages(usize),
    #[error(transparent)]
    Stage(#[from] StageTagError),
    #[error(
        "At most {max} `supersedes_ac` entries per amendment (got {0}).",
        max = amendment::MAX_SUPERSEDED
    )]
    TooManySuperseded(usize),
    #[error("`supersedes_ac` references unknown AC \"{0}\".")]
    UnknownCriterion(String),
    #[error("AC \"{id}\" is already superseded by {}.", by.as_deref().unwrap_or("another AC"))]
    AlreadySuperseded { id: String, by: Option<String> },
    #[error(
        "AC \"{id}\" is already targeted by pending Amendment #{seq}. Resolve it first before proposing another \
         supersession."
    )]
    TargetPending { id: String, seq: u32 },
    #[error("AC \"{0}\" is listed more than once in `supersedes_ac`.")]
    RepeatedTarget(String),
    #[error("Invalid `replacement_id` \"{0}\" (expected `AC-*`).")]
    InvalidReplacement(String),
    #[error("`replacement_id` \"{0}\" collides with an existing AC id.")]
    ReplacementTaken(String),
    #[error("`replacement_id` \"{id}\" collides with pending Amendment #{seq}.")]
    ReplacementPending { id: String, seq: u32 },
    #[error("`supersedes_ac` entry for {0} needs non-empty `replacement_text`.")]
    NoReplacementText(String),
    #[error("`supersedes_ac` entry for {0} needs non-empty `proof_signal`.")]
    NoReplacementSignal(String),
    #[error("At most {MAX_STAGES} `updated_briefs` entries per amendment (got {0}).")]
    TooManyBriefs(usize),
    #[error("Duplicate `updated_briefs` entry for stage {0}.")]
    RepeatedBrief(String),
    #[error("`updated_briefs` entry for {0} needs non-empty `brief`.")]
    EmptyBrief(String),
    #[error(
        "`updated_briefs` brief for {tag} exceeds {} characters (got {length}).",
        amendment::BRIEF_LIMIT
    )]
    LongBrief { tag: String, length: usize },
    #[error(
        "Cannot detach frozen stage card {tag} \"{card}\" without a human-approved plan amendment. Propose a \
         `pending_amendment` covering {tag} and wait for the user to approve it in the Clawban UI."
    )]
    StageCard { tag: String, card: String },
}

/// Why an escape can't be recorded.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EscapeError {
    #[error(
        "At most {} escapes per mission (currently {there}, attempted to add {added}).",
        amendment::MAX_ESCAPES
    )]
    TooMany { there: usize, added: usize },
    #[error(transparent)]
    Stage(#[from] StageTagError),
    #[error("Invalid escape `kind` (expected `scope`, `design`, or `plan`).")]
    UnknownKind,
    #[error("Each escape requires a non-empty `description`.")]
    NoDescription,
}

/// A stage another one waits for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unmerged {
    pub tag: String,
    pub title: String,
    /// Its pull request's number and state, when it has one.
    pub pull: Option<(u64, ShownState)>,
}

impl Unmerged {
    fn shown(&self) -> String {
        let state = match self.pull {
            Some((number, state)) => format!("PR #{number} is {}", state_word(state)),
            None => "not merged".to_owned(),
        };
        format!("{} \"{}\" ({state})", self.tag, self.title)
    }
}

const fn state_word(state: ShownState) -> &'static str {
    match state {
        ShownState::Open => "open",
        ShownState::Draft => "draft",
        ShownState::Merged => "merged",
        ShownState::Closed => "closed",
        ShownState::Unknown => "unknown",
    }
}

/// Why an agent may not start on a card. `stage` is its tag and title: `S2 "Export"`.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StartRefusal {
    #[error("That card isn't a stage of \"{0}\" that can start now.")]
    NotAStage(String),
    #[error(
        "Mission \"{title}\" is replanning ({questions} unanswered decision{} waiting on the user). Don't start new stage \
         agents until the user answers.",
        plural(*questions)
    )]
    Replanning { title: String, questions: usize },
    #[error(
        "Cannot start {stage} on mission \"{title}\": card notes drifted from the approved frozen brief. Restore the \
         card's notes to match the frozen stage brief, or propose a plan amendment (`clawban_update_mission` with \
         `pending_amendment` + `updated_briefs`) for the user to approve in the Clawban UI."
    )]
    Drifted { stage: String, title: String },
    #[error(
        "Cannot start {stage} on mission \"{title}\": prerequisite stage{} not yet merged: {}. Wait for the user to merge \
         before starting dependent stages.",
        plural(unmerged.len()),
        list(unmerged.iter().map(Unmerged::shown))
    )]
    Blocked {
        stage: String,
        title: String,
        unmerged: Vec<Unmerged>,
    },
    #[error(
        "Cannot start {stage} on mission \"{title}\": parallel stage cap ({max}) reached ({running} already \
         active or starting). Wait for an active stage to finish before starting another."
    )]
    NoPlace {
        stage: String,
        title: String,
        running: String,
        max: MaxParallel,
    },
    #[error(
        "Cannot start {stage} in parallel with {running}: isolated worktrees must be enabled (`worktree` cannot be false) \
         when running concurrent mission stages."
    )]
    SharedFolder { stage: String, running: String },
    #[error(
        "Cannot start {stage} in parallel with {running}: {tag} has unknown write_scopes and must run serialized (wait \
         for active stage to finish)."
    )]
    UnknownScopes {
        stage: String,
        running: String,
        tag: String,
    },
    #[error(
        "Cannot start {stage} in parallel with {other}: {tag} has unknown write_scopes and must run serialized."
    )]
    OtherUnknownScopes {
        stage: String,
        other: String,
        tag: String,
    },
    #[error("Cannot start {stage} in parallel with {tag}: {conflict}")]
    Overlap {
        stage: String,
        tag: String,
        conflict: Box<ScopeConflict>,
    },
}

/// Why Continue does nothing.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ContinueError {
    #[error("\"{title}\" has no stage waiting on Continue{}", why_none(*autonomy))]
    NothingWaiting {
        title: String,
        autonomy: MissionAutonomy,
    },
    #[error("The wave waiting on Continue is {wave}, not \"{given}\".")]
    OtherWave { wave: String, given: String },
    #[error("The stage waiting on Continue is {tag} \"{title}\", not \"{given}\".")]
    OtherStage {
        tag: String,
        title: String,
        given: String,
    },
}

const fn why_none(autonomy: MissionAutonomy) -> &'static str {
    match autonomy {
        MissionAutonomy::PauseEachStage => ".",
        MissionAutonomy::RunToEnd => " (it runs to the end; Clawban starts each stage itself).",
    }
}

impl ContinueError {
    pub(in super::super) fn other(given: String, mission: &Mission, wave: &NextWave) -> Self {
        match wave.stages.as_slice() {
            [i] => Self::OtherStage {
                tag: stage_tag(*i),
                title: mission.stages[*i].title.clone(),
                given,
            },
            _ => Self::OtherWave {
                wave: wave.ask_label(),
                given,
            },
        }
    }
}

/// Why a stage's proof can't be recorded.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProofError {
    #[error("\"{title}\" is in the {} phase; proof is recorded for a stage while it's in Build.", phase.label())]
    NotBuilding { title: String, phase: MissionPhase },
    #[error(
        "Missing `proof`: the steps run in the running app, what was seen, and a screenshot path."
    )]
    NoProof,
    #[error("\"{title}\" has no stage \"{stage}\"; its stages are S1 to S{count}.")]
    NoSuchStage {
        title: String,
        stage: String,
        count: usize,
    },
    #[error("\"{card}\" isn't a stage of \"{title}\".")]
    NotAStage { card: String, title: String },
    #[error("Which stage? Pass `stage` (S1, S2, ...) or `card`.")]
    WhichStage,
    #[error("`passing_ac` references unknown acceptance criterion \"{0}\".")]
    UnknownCriterion(String),
    #[error("Acceptance criterion {id} belongs to {owner}, not {stage}.")]
    OtherStage {
        id: String,
        owner: String,
        stage: String,
    },
    #[error(
        "Acceptance criterion {id} was superseded by {} and cannot be marked passing.",
        by.as_deref().unwrap_or("a replacement AC")
    )]
    Superseded { id: String, by: Option<String> },
    #[error(
        "Acceptance criterion {0} requires explicit non-empty per-AC `evidence` (or a structured `- [x] {0}: <evidence>` \
         line in `proof`)."
    )]
    NoEvidence(String),
    #[error(
        "Acceptance criterion {0} requires a commit `head_sha` (pass `head_sha` on the entry or call, or ensure the \
         stage's PR head SHA is cached)."
    )]
    NoCommit(String),
}

/// Why a closing check's result can't be recorded.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CheckError {
    #[error(
        "\"{title}\" isn't in Checks (phase: {}); the closing checks run once every stage is merged.",
        phase.label()
    )]
    NotInChecks { title: String, phase: MissionPhase },
    #[error("The closing checks of \"{0}\" are being asked for already.")]
    AskedAlready(String),
    #[error("`check` must be performance or bugs.")]
    UnknownCheck,
    #[error("`result` must be pass or fail.")]
    UnknownResult,
    #[error("Missing `summary`: one line on why it passed or failed.")]
    NoSummary,
}
