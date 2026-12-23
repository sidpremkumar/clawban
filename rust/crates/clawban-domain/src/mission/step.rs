//! The mission's state machine: what can happen to it, and what has to be done about it.
//!
//! [`step`] takes a mission and an event and returns the [`Effect`]s to run; a refused event changes nothing. The
//! phase is the only state there is. Messages that have to get through are sent first and noted after: such an
//! effect carries the event to feed back once it was delivered, and until then the same message stays due.

use super::acceptance::{self, AcceptanceDraft};
use super::amendment::{AmendmentDraft, EscapeDraft};
use super::build::{self, NoteKind, StageStatus};
use super::cancel::{self, CancelPreview};
use super::checks::{CheckDraft, CheckState, MissionCheck, RunBy};
use super::decisions::QuestionDraft;
use super::mates::MateBrief;
use super::model::{DetailsDraft, Mission};
use super::phase::{MissionAutonomy, MissionPhase};
use super::plan::PlanDraft;
use super::proof::ProofDraft;
use super::review::ReviewDraft;
use super::scoping::{self, ScopingDraft};
use super::site::Site;
use super::strings::refusals::{CheckError, EditError, MissionError, ReviewError};
use super::strings::{checking, mates, notes, planning};
use crate::card::Card;
use crate::chat::text::one_line;
use crate::coordinator::report::UserNotice;
use crate::coordinator::{CrewMember, CrewMessage, MissionMate};
use crate::ids::{CardId, MessageId, QuestionId, StageId};

/// Something that happened to a mission.
#[derive(Clone, Debug, PartialEq)]
pub enum MissionEvent {
    /// The user pressed Start planning.
    PlanningStarted {
        autonomy: MissionAutonomy,
    },
    /// The user pressed Not now on the proposal.
    Cancelled,
    /// The user cancelled it, in any open phase, and perhaps wants the cards nothing was started on gone. The caller
    /// takes the cards of the [`CancelPreview`] it had before out of the mission, approved stages' too, and then
    /// deletes the unstarted ones if asked to.
    CancelConfirmed {
        delete_unstarted: bool,
    },
    /// Its own mate started.
    MateStarted {
        mate: MissionMate,
        brief: MateBrief,
    },
    /// Its own mate couldn't start, for this reason.
    MateFailed {
        brief: MateBrief,
        reason: String,
    },
    /// It is over, and its mate's thread was settled.
    MateSettled,

    /// The coordinator changed its words.
    DetailsEdited(DetailsDraft),
    ScopingEdited(Vec<ScopingDraft>),
    AcceptanceEdited(Vec<AcceptanceDraft>),
    /// The coordinator asked the user something.
    DecisionAsked(QuestionDraft),
    /// The user answered.
    DecisionAnswered {
        question: QuestionId,
        answer: String,
    },

    PlanSubmitted(PlanDraft),
    /// The request to review this revision of the plan got through.
    ReviewRequested {
        revision: Option<u32>,
    },
    ReviewRecorded(ReviewDraft),
    /// The user approved the plan, perhaps without waiting for its review.
    Approved {
        skip_review: bool,
    },
    /// The user sent the plan back, perhaps saying why.
    SentBack {
        note: Option<String>,
    },

    /// An agent is about to start on a stage's card. `worktree` is what the caller asked for, if anything.
    StageStarting {
        card: CardId,
        worktree: Option<bool>,
    },
    /// A stage's pull request came up.
    PrUp(StageId),
    /// A stage merged.
    StageMerged(StageId),
    /// The cards or pull requests were read again.
    BuildPolled,
    /// A note about the build got through.
    NoteDelivered(NoteKind),
    /// The user pressed Continue, or named the stage or wave to go on to in the chat.
    ContinuePressed {
        target: Option<String>,
    },
    /// The coordinator recorded a stage's proof.
    ProofRecorded(ProofDraft),
    AmendmentProposed(AmendmentDraft),
    /// The user decided on an amendment.
    AmendmentResolved {
        seq: u32,
        approved: bool,
    },
    EscapesRecorded(Vec<EscapeDraft>),

    /// The request for the closing checks got through.
    ChecksRequested {
        by: RunBy,
    },
    /// A closing check reported.
    CheckReported(CheckDraft),
    /// The user pressed Run checks again.
    ChecksRerun,
    /// The user pressed Finish anyway.
    FinishedAnyway,
}

/// Something to do because of an event, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Add these cards to the board.
    CreateCards(Vec<Card>),
    /// Replace a card's notes: the user approved a new brief for its stage.
    SetCardNotes { card: CardId, notes: String },
    /// Start an agent on a stage's card.
    StartAgent(CardId),
    /// Make it the board's live mission.
    MakeLive,
    /// Start its own mate, then report [`MissionEvent::MateStarted`] or [`MissionEvent::MateFailed`].
    StartMate(MateBrief),
    /// Tell its coordinator: its own mate, else the captain ([`super::mates::coordinator`]). Feed `once_told` back
    /// when it got through.
    NotifyMate {
        text: String,
        once_told: Option<Box<MissionEvent>>,
    },
    /// Tell the board's captain.
    NotifyCaptain(String),
    /// Ask the minion to review the plan. Feed `once_told` back when it got through.
    AskMinionToVet {
        text: String,
        once_told: Box<MissionEvent>,
    },
    /// Ask `runner` for the closing checks. Feed `once_told` back when it got through.
    StartChecks {
        runner: RunBy,
        text: String,
        once_told: Box<MissionEvent>,
    },
    /// Show the user a notification that opens the mission.
    NotifyUser(UserNotice),
    /// Put a note in the board's Inbox.
    AddToInbox { summary: String, detail: String },
    /// Put a note on the board's message board.
    Post(CrewMessage),
}

impl Effect {
    fn tell(text: String) -> Self {
        Self::NotifyMate {
            text,
            once_told: None,
        }
    }
}

/// The effects of an event, in the order to run them.
pub type Effects = Vec<Effect>;

/// Most characters of a question or an amendment in a notification.
const NOTIFICATION_LIMIT: usize = 200;

/// Moves `mission` on. An event that is refused leaves it as it was.
///
/// An acknowledgement that comes too late, because the mission moved on while the message was being sent, isn't
/// refused: it does nothing.
pub fn step(
    mission: &mut Mission,
    event: MissionEvent,
    site: &Site<'_>,
) -> Result<Effects, MissionError> {
    let mut next = mission.clone();
    let effects = apply(&mut next, event, site)?;
    *mission = next;
    Ok(effects)
}

fn apply(m: &mut Mission, event: MissionEvent, site: &Site<'_>) -> Result<Effects, MissionError> {
    match event {
        MissionEvent::PlanningStarted { autonomy } => start_planning(m, autonomy, site),
        MissionEvent::Cancelled => decline(m, site),
        MissionEvent::CancelConfirmed { delete_unstarted } => cancel(m, delete_unstarted, site),
        MissionEvent::MateStarted { mate, brief } => Ok(mate_started(m, mate, brief, site)),
        MissionEvent::MateFailed { brief, reason } => Ok(mate_failed(m, brief, &reason)),
        MissionEvent::MateSettled => {
            if let Some(mate) = m.mate.as_mut().filter(|_| !m.phase.is_open()) {
                mate.settled = true;
            }
            Ok(Vec::new())
        }
        MissionEvent::DetailsEdited(draft) => {
            m.edit(&draft, site.now)?;
            Ok(Vec::new())
        }
        MissionEvent::ScopingEdited(drafts) => edit_scoping(m, &drafts, site),
        MissionEvent::AcceptanceEdited(drafts) => edit_acceptance(m, &drafts, site),
        MissionEvent::DecisionAsked(draft) => ask(m, &draft, site),
        MissionEvent::DecisionAnswered { question, answer } => {
            let decision = m
                .phase
                .is_open()
                .then(|| m.answer(question, &answer, site.now))
                .flatten()
                .ok_or(MissionError::QuestionGone)?;
            m.updated_at = site.now;
            Ok(vec![Effect::tell(planning::answered(m, &decision))])
        }
        MissionEvent::PlanSubmitted(draft) => {
            m.submit(&draft, site)?;
            Ok(request_review(m, site))
        }
        MissionEvent::ReviewRequested { revision } => {
            if m.phase == MissionPhase::Approve && m.plan_revision == revision {
                m.review_requested_at = Some(site.now);
            }
            Ok(Vec::new())
        }
        MissionEvent::ReviewRecorded(draft) => record_review(m, &draft, site),
        MissionEvent::Approved { skip_review } => {
            let cards = m.approve(skip_review, site)?;
            let text = planning::approved(m, &cards, site.max_parallel);
            Ok(vec![
                Effect::CreateCards(cards),
                Effect::MakeLive,
                Effect::tell(text),
            ])
        }
        MissionEvent::SentBack { note } => {
            in_phase(m, MissionPhase::Approve)?;
            m.keep_planning(site.now);
            Ok(vec![Effect::tell(planning::kept_planning(
                m,
                note.as_deref(),
            ))])
        }
        MissionEvent::StageStarting { card, worktree } => {
            m.check_stage_start(card, worktree, site)?;
            Ok(vec![Effect::StartAgent(card)])
        }
        MissionEvent::PrUp(stage) => stage_moved(m, stage, StageStatus::PrOpen, site),
        MissionEvent::StageMerged(stage) => stage_moved(m, stage, StageStatus::Merged, site),
        MissionEvent::BuildPolled => Ok(poll(m, site)),
        MissionEvent::NoteDelivered(kind) => Ok(note_delivered(m, kind, site)),
        MissionEvent::ContinuePressed { target } => {
            let text = m.press_continue(target.as_deref(), site)?;
            Ok(vec![Effect::tell(text)])
        }
        MissionEvent::ProofRecorded(draft) => {
            m.record_proof(&draft, site)?;
            Ok(Vec::new())
        }
        MissionEvent::AmendmentProposed(draft) => {
            let amendment = m.propose_amendment(&draft, site.now)?;
            Ok(vec![Effect::NotifyUser(UserNotice {
                title: planning::amendment_title(m, &amendment),
                body: Some(one_line(&amendment.summary, NOTIFICATION_LIMIT)),
            })])
        }
        MissionEvent::AmendmentResolved { seq, approved } => resolve(m, seq, approved, site),
        MissionEvent::EscapesRecorded(drafts) => {
            m.record_escapes(&drafts, site)?;
            Ok(Vec::new())
        }
        MissionEvent::ChecksRequested { by } => {
            checks_requested(m, by, site);
            Ok(Vec::new())
        }
        MissionEvent::CheckReported(draft) => report_check(m, &draft, site),
        MissionEvent::ChecksRerun => {
            in_phase(m, MissionPhase::Checks)?;
            // The last request is repeated until it gets through.
            if m.check_requested_at.is_none() {
                return Err(CheckError::AskedAlready(m.title.clone()).into());
            }
            restart_checks(m, site);
            let mut effects = vec![Effect::tell(checking::rerun(m, build::runner(site)))];
            effects.extend(poll(m, site));
            Ok(effects)
        }
        MissionEvent::FinishedAnyway => {
            if !m.can_finish_anyway() {
                return Err(wrong_phase(m));
            }
            m.phase = MissionPhase::Done;
            m.updated_at = site.now;
            Ok(vec![Effect::tell(checking::finished_anyway(m))])
        }
    }
}

fn wrong_phase(m: &Mission) -> MissionError {
    MissionError::WrongPhase {
        title: m.title.clone(),
        phase: m.phase,
    }
}

fn in_phase(m: &Mission, phase: MissionPhase) -> Result<(), MissionError> {
    if m.phase == phase {
        Ok(())
    } else {
        Err(wrong_phase(m))
    }
}

// MARK: Starting

fn start_planning(
    m: &mut Mission,
    autonomy: MissionAutonomy,
    site: &Site<'_>,
) -> Result<Effects, MissionError> {
    in_phase(m, MissionPhase::Proposed)?;
    m.phase = MissionPhase::Planning;
    m.autonomy = autonomy;
    m.updated_at = site.now;
    Ok(vec![
        Effect::MakeLive,
        Effect::StartMate(MateBrief::Planning),
    ])
}

fn decline(m: &mut Mission, site: &Site<'_>) -> Result<Effects, MissionError> {
    in_phase(m, MissionPhase::Proposed)?;
    m.phase = MissionPhase::Cancelled;
    m.updated_at = site.now;
    Ok(vec![Effect::tell(planning::declined(m))])
}

/// Closes the mission. Agents and pull requests are left alone.
fn cancel(
    m: &mut Mission,
    delete_unstarted: bool,
    site: &Site<'_>,
) -> Result<Effects, MissionError> {
    if !m.phase.is_open() {
        return Err(wrong_phase(m));
    }
    let mut preview = CancelPreview::new(m, site.cards, site.board);
    if !delete_unstarted {
        preview.unstarted.clear();
    }
    let text = cancel::message(m, preview.unstarted.len(), &preview.running);
    m.cancel(site.now);
    Ok(vec![Effect::tell(text)])
}

/// The mission is with its own mate from now on; one that just started is told so, and the captain hears of it.
fn mate_started(m: &mut Mission, mate: MissionMate, brief: MateBrief, site: &Site<'_>) -> Effects {
    if !m.phase.is_open() || m.live_mate().is_some() {
        return Vec::new();
    }
    let is_captain = site
        .board
        .captain
        .as_ref()
        .is_some_and(|c| c.thread.thread_id == mate.thread.thread_id);
    m.mate = Some(mate);
    if brief == MateBrief::Handoff {
        return Vec::new();
    }
    let mut effects = vec![
        Effect::Post(CrewMessage {
            id: MessageId::random_from(site.bytes(0)),
            from: CrewMember::Captain,
            mission_id: Some(m.id),
            to: Some(CrewMember::MissionMate(m.title.clone())),
            text: planning::STARTED_ON_BOARD.to_owned(),
            created_at: site.now,
        }),
        Effect::tell(planning::started(m)),
    ];
    if site.board.captain.is_some() && !is_captain {
        effects.push(Effect::NotifyCaptain(planning::started_with_mate(m)));
    }
    effects
}

/// The captain keeps the mission, and gets the message its mate would have.
fn mate_failed(m: &Mission, brief: MateBrief, reason: &str) -> Effects {
    let (summary, detail) = mates::couldnt_start(&m.title, reason);
    let mut effects = vec![Effect::AddToInbox { summary, detail }];
    if brief == MateBrief::Planning && m.phase.is_open() {
        effects.push(Effect::NotifyCaptain(planning::started(m)));
    }
    effects
}

// MARK: Planning

fn edit_scoping(
    m: &mut Mission,
    drafts: &[ScopingDraft],
    site: &Site<'_>,
) -> Result<Effects, MissionError> {
    let title = m.title.clone();
    if m.is_frozen() {
        return Err(EditError::ScopingFrozen(title).into());
    }
    if m.phase != MissionPhase::Planning {
        let phase = m.phase;
        return Err(EditError::ScopingPhase { title, phase }.into());
    }
    m.scoping = scoping::accept(drafts).map_err(EditError::from)?;
    m.updated_at = site.now;
    Ok(Vec::new())
}

fn edit_acceptance(
    m: &mut Mission,
    drafts: &[AcceptanceDraft],
    site: &Site<'_>,
) -> Result<Effects, MissionError> {
    let title = m.title.clone();
    if m.is_frozen() {
        return Err(EditError::AcceptanceFrozen(title).into());
    }
    if m.phase != MissionPhase::Planning {
        let phase = m.phase;
        return Err(EditError::AcceptancePhase { title, phase }.into());
    }
    let stages = Some(m.stages.len()).filter(|n| *n > 0);
    m.acceptance = acceptance::accept(drafts, stages).map_err(EditError::from)?;
    m.updated_at = site.now;
    Ok(Vec::new())
}

fn ask(m: &mut Mission, draft: &QuestionDraft, site: &Site<'_>) -> Result<Effects, MissionError> {
    let id = QuestionId::random_from(site.bytes(0));
    let Some(asked) = m.ask(id, draft, site.now)? else {
        return Ok(Vec::new());
    };
    m.updated_at = site.now;
    Ok(vec![Effect::NotifyUser(UserNotice {
        title: planning::question_title(m),
        body: Some(one_line(&asked.question, NOTIFICATION_LIMIT)),
    })])
}

/// Asks the minion to review the plan. Without one its coordinator does, which it learns from the answer to
/// submitting.
fn request_review(m: &Mission, site: &Site<'_>) -> Effects {
    if site.board.minion.is_none() {
        return Vec::new();
    }
    vec![Effect::AskMinionToVet {
        text: planning::vet_request(m),
        once_told: Box::new(MissionEvent::ReviewRequested {
            revision: m.plan_revision,
        }),
    }]
}

fn record_review(
    m: &mut Mission,
    draft: &ReviewDraft,
    site: &Site<'_>,
) -> Result<Effects, MissionError> {
    if m.phase != MissionPhase::Approve {
        return Err(ReviewError::NoPlan {
            title: m.title.clone(),
            phase: m.phase,
        }
        .into());
    }
    let review = draft.accept(&m.title, m.plan_revision, site.now)?;
    let text = planning::reviewed(m, &review);
    let from_minion = review.by == RunBy::Minion;
    m.review = Some(review);
    m.updated_at = site.now;
    Ok(from_minion
        .then(|| Effect::tell(text))
        .into_iter()
        .collect())
}

// MARK: Building

fn stage_moved(
    m: &mut Mission,
    stage: StageId,
    to: StageStatus,
    site: &Site<'_>,
) -> Result<Effects, MissionError> {
    in_phase(m, MissionPhase::Build)?;
    let index = m
        .stages
        .iter()
        .position(|s| s.id == stage)
        .ok_or_else(|| MissionError::NoSuchStage(m.title.clone()))?;
    if build::statuses(m, site)[index] != to {
        return Err(MissionError::StageNotThere(index));
    }
    Ok(poll(m, site))
}

/// Takes the proofs that are due and sends what the coordinator is owed.
fn poll(m: &mut Mission, site: &Site<'_>) -> Effects {
    if m.phase == MissionPhase::Checks {
        return request_checks(m, site);
    }
    m.capture_proofs(site);
    build::notes_due(m, site)
        .into_iter()
        .map(|note| Effect::NotifyMate {
            text: note.message,
            once_told: Some(Box::new(MissionEvent::NoteDelivered(note.kind))),
        })
        .collect()
}

/// Marks a note as told, so it isn't sent again. The mission may have changed while it was being sent: a note about
/// a build that is over, or that found a question to wait for, counts for nothing.
fn note_delivered(m: &mut Mission, kind: NoteKind, site: &Site<'_>) -> Effects {
    if m.phase != MissionPhase::Build {
        return Vec::new();
    }
    let note = build::notes_due(m, site)
        .into_iter()
        .find(|n| n.kind == kind);
    let (NoteKind::Checkpoint(id) | NoteKind::Merged(id)) = kind else {
        if note.is_none() {
            return Vec::new();
        }
        m.phase = MissionPhase::Checks;
        restart_checks(m, site);
        return request_checks(m, site);
    };
    let Some(stage) = m.stages.iter_mut().find(|s| s.id == id) else {
        return Vec::new();
    };
    stage.checkpoint_at.get_or_insert(site.now);
    if kind == NoteKind::Merged(id) {
        stage.merged_note_at.get_or_insert(site.now);
    }
    m.updated_at = site.now;
    let body = note.and_then(|n| n.user_note);
    body.map(|body| {
        Effect::NotifyUser(UserNotice {
            title: notes::continue_title(m),
            body: Some(body),
        })
    })
    .into_iter()
    .collect()
}

fn resolve(
    m: &mut Mission,
    seq: u32,
    approved: bool,
    site: &Site<'_>,
) -> Result<Effects, MissionError> {
    let (amendment, notes) = m
        .phase
        .is_open()
        .then(|| m.resolve_amendment(seq, approved, site.now))
        .flatten()
        .ok_or(MissionError::AmendmentGone)?;
    let mut effects: Effects = notes
        .into_iter()
        .map(|(card, notes)| Effect::SetCardNotes { card, notes })
        .collect();
    effects.push(Effect::tell(planning::amendment_resolved(m, &amendment)));
    Ok(effects)
}

// MARK: Closing checks

fn restart_checks(m: &mut Mission, site: &Site<'_>) {
    m.checks = MissionCheck::both();
    m.check_requested_at = None;
    m.updated_at = site.now;
}

/// Asks for the closing checks, unless that got through already.
fn request_checks(m: &Mission, site: &Site<'_>) -> Effects {
    if m.phase != MissionPhase::Checks || m.check_requested_at.is_some() {
        return Vec::new();
    }
    let runner = build::runner(site);
    vec![Effect::StartChecks {
        runner,
        text: checking::request(m, runner, site),
        once_told: Box::new(MissionEvent::ChecksRequested { by: runner }),
    }]
}

/// The checks are running, but for one that already reported while the request was being sent.
fn checks_requested(m: &mut Mission, by: RunBy, site: &Site<'_>) {
    if m.phase != MissionPhase::Checks {
        return;
    }
    m.ensure_checks();
    for check in &mut m.checks {
        if check.state == CheckState::Pending {
            *check = MissionCheck {
                state: CheckState::Running,
                by: Some(by),
                ..MissionCheck::new(check.kind)
            };
        }
    }
    m.check_requested_at = Some(site.now);
    m.updated_at = site.now;
}

fn report_check(
    m: &mut Mission,
    draft: &CheckDraft,
    site: &Site<'_>,
) -> Result<Effects, MissionError> {
    if m.phase != MissionPhase::Checks {
        return Err(CheckError::NotInChecks {
            title: m.title.clone(),
            phase: m.phase,
        }
        .into());
    }
    let result = draft.accept(site.now)?;
    m.ensure_checks();
    for check in &mut m.checks {
        if check.kind == result.kind {
            check.clone_from(&result);
        }
    }
    if m.all_checks_passed() {
        m.phase = MissionPhase::Done;
    }
    m.updated_at = site.now;
    if draft.by != RunBy::Minion {
        // The coordinator is the one reporting: it knows.
        return Ok(Vec::new());
    }
    let text = if m.phase == MissionPhase::Done {
        checking::done(m)
    } else {
        checking::reported(m, &result)
    };
    Ok(vec![Effect::tell(text)])
}
