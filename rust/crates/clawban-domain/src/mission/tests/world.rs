//! A mission with a board, cards and pull requests around it, that runs the effects its events come back with.

use super::super::brief;
use super::super::build::{self, NextWave, StageStatus};
use super::super::checks::{CheckDraft, RunBy};
use super::super::decisions::{MissionDecision, MissionQuestion};
use super::super::dispatch::{self, MaxParallel};
use super::super::mates::MateBrief;
use super::super::phase::MissionAutonomy;
use super::super::plan::{PlanDraft, StageDraft};
use super::super::proof::ProofDraft;
use super::super::site::Site;
use super::super::step::{Effect, MissionEvent, step};
use super::super::strings::refusals::StartRefusal;
use super::super::{Mission, MissionError, MissionPhase};
use crate::board::column::ColumnRole;
use crate::board::{Board, fixtures};
use crate::card::Card;
use crate::card::agent::AgentStatus;
use crate::ids::CardId;
use crate::pr::{PrDetails, PrState, PullRequestRef};
use crate::time::Timestamp;

/// A brief an agent could work from.
pub const GOOD_BRIEF: &str = "**Goal** Store saved trails on the device so they open offline.\n**Context** Mission Offline \
    mode, D1.\n**Steps** 1. Add TrailCache in Sources/Trails/TrailCache.swift. 2. Write each saved trail to it on save. \
    3. Read from it when the network is down.\n**Done when**\n- [ ] A saved trail opens in airplane mode\n**Verify** Run \
    the app, save a trail, turn on airplane mode, open it.\n**Out of scope** Sync.\n**Proof** Run the app, save a trail, \
    go offline, open it; save a screenshot of the trail open to /tmp/offline.png.";

pub const NOW: Timestamp = Timestamp::from_unix(2_000_000);

/// Who a message went to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    /// The mission's own mate.
    Mate,
    Captain,
    Minion,
}

pub struct World {
    pub board: Board,
    pub cards: Vec<Card>,
    pub m: Mission,
    pub pulls: Vec<PrDetails>,
    pub starting: Vec<CardId>,
    pub max_parallel: MaxParallel,
    pub tracked: Vec<String>,
    pub now: Timestamp,
    pub sent: Vec<(To, String)>,
    /// Notifications the user saw: title and body.
    pub notified: Vec<(String, String)>,
    pub inbox: Vec<String>,
    pub posted: Vec<String>,
    pub mates_wanted: Vec<MateBrief>,
    pub started: Vec<CardId>,
    /// Messages don't get through.
    pub failing: bool,
    /// Happens while the next message is being sent.
    pub meanwhile: Option<fn(&mut Mission)>,
}

pub fn question(text: &str) -> MissionQuestion {
    MissionQuestion::new(fixtures::question_id(), text, fixtures::T0)
}

pub fn decision(number: u32, question: &str, answer: &str) -> MissionDecision {
    MissionDecision {
        number,
        question: question.to_owned(),
        answer: answer.to_owned(),
        answered_at: fixtures::T0,
    }
}

pub fn mission(title: &str, goal: &str) -> Mission {
    Mission::new(fixtures::mission_id(), title, goal, fixtures::T0)
}

pub fn mission_in(phase: MissionPhase, title: &str) -> Mission {
    let mut m = mission(title, "g");
    m.phase = phase;
    m
}

pub fn draft(title: &str) -> StageDraft {
    StageDraft {
        title: title.to_owned(),
        brief: GOOD_BRIEF.to_owned(),
        ..StageDraft::default()
    }
}

pub fn strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|s| (*s).to_owned()).collect()
}

/// A stage with its place in the plan's graph.
pub fn dag_draft(title: &str, deps: &[&str], scopes: &[&str], size: &str) -> StageDraft {
    StageDraft {
        deps: Some(strings(deps)),
        write_scopes: Some(strings(scopes)),
        size: Some(size.to_owned()),
        ..draft(title)
    }
}

pub fn plan(stages: Vec<StageDraft>) -> PlanDraft {
    PlanDraft {
        summary: "Cache first (D1), then the offline banner.".to_owned(),
        stages,
        agent_defaults: Some(strings(&["50 trails"])),
        ..PlanDraft::default()
    }
}

pub fn numbered(count: usize) -> Vec<StageDraft> {
    (1..=count).map(|i| draft(&format!("Stage {i}"))).collect()
}

/// S1; then S2, S3 and S4 side by side; then S5 on all three.
pub fn dag_stages() -> Vec<StageDraft> {
    vec![
        dag_draft("Foundation store", &[], &["Sources/Store/*.swift"], "S"),
        dag_draft(
            "Export writer",
            &["S1"],
            &["Sources/Export/Writer.swift"],
            "S",
        ),
        dag_draft(
            "Share sheet",
            &["S1"],
            &["Sources/UI/ShareSheet.swift"],
            "M",
        ),
        dag_draft(
            "CLI exporter",
            &["S1"],
            &["Sources/CLI/ExportCmd.swift"],
            "S",
        ),
        dag_draft(
            "Integration polish",
            &["S2", "S3", "S4"],
            &["Sources/App/Wiring.swift"],
            "S",
        ),
    ]
}

pub fn proof_of(stage: &str, proof: &str) -> ProofDraft {
    ProofDraft {
        stage: Some(stage.to_owned()),
        proof: proof.to_owned(),
        ..ProofDraft::default()
    }
}

impl World {
    /// A mission in Plan on a board with a captain, and with a minion if `minion`.
    pub fn planning(minion: bool) -> Self {
        assert!(brief::has_proof(GOOD_BRIEF));
        let mut board = fixtures::personal_board("Trailhead");
        board.captain = fixtures::captain("mate-1");
        if minion {
            board.minion = fixtures::minion("minion-1");
        }
        let mut m = mission("Offline mode", "Saved trails work offline");
        m.phase = MissionPhase::Planning;
        m.decisions = vec![decision(1, "When do edits sync?", "When back online")];
        Self {
            board,
            cards: Vec::new(),
            m,
            pulls: Vec::new(),
            starting: Vec::new(),
            max_parallel: MaxParallel::default(),
            tracked: Vec::new(),
            now: NOW,
            sent: Vec::new(),
            notified: Vec::new(),
            inbox: Vec::new(),
            posted: Vec::new(),
            mates_wanted: Vec::new(),
            started: Vec::new(),
            failing: false,
            meanwhile: None,
        }
    }

    /// The mission approved with `stages`, and everything said so far forgotten.
    pub fn approved(stages: Vec<StageDraft>, autonomy: MissionAutonomy, minion: bool) -> Self {
        let mut w = Self::planning(minion);
        w.m.autonomy = autonomy;
        w.run(MissionEvent::PlanSubmitted(plan(stages))).unwrap();
        w.run(MissionEvent::Approved { skip_review: true }).unwrap();
        w.sent.clear();
        w
    }

    /// Three stages, each on the one before.
    pub fn building(autonomy: MissionAutonomy) -> Self {
        Self::approved(numbered(3), autonomy, false)
    }

    pub fn building_dag(autonomy: MissionAutonomy) -> Self {
        Self::approved(dag_stages(), autonomy, false)
    }

    pub fn site(&self) -> Site<'_> {
        Site {
            board: &self.board,
            cards: &self.cards,
            pulls: &self.pulls,
            starting: &self.starting,
            max_parallel: self.max_parallel,
            repo: &self.tracked,
            now: self.now,
            seed: fixtures::unique(),
        }
    }

    /// Feeds the event without running what comes back.
    pub fn step(&mut self, event: MissionEvent) -> Result<Vec<Effect>, MissionError> {
        let site = Site {
            board: &self.board,
            cards: &self.cards,
            pulls: &self.pulls,
            starting: &self.starting,
            max_parallel: self.max_parallel,
            repo: &self.tracked,
            now: self.now,
            seed: fixtures::unique(),
        };
        step(&mut self.m, event, &site)
    }

    /// Feeds the event and runs what comes back.
    pub fn run(&mut self, event: MissionEvent) -> Result<(), MissionError> {
        for effect in self.step(event)? {
            self.perform(effect);
        }
        Ok(())
    }

    /// The refusal of an event that has to be refused, which must change nothing.
    pub fn refused(&mut self, event: MissionEvent) -> String {
        let before = self.m.clone();
        let refusal = self.step(event).expect_err("it is refused").to_string();
        assert_eq!(self.m, before, "a refused event changes nothing");
        refusal
    }

    fn perform(&mut self, effect: Effect) {
        match effect {
            Effect::CreateCards(cards) => self.cards.extend(cards),
            Effect::SetCardNotes { card, notes } => {
                let card = self.cards.iter_mut().find(|c| c.id == card);
                card.expect("the card is there").notes = notes;
            }
            Effect::StartAgent(card) => self.started.push(card),
            Effect::MakeLive => {}
            Effect::StartMate(brief) => self.mates_wanted.push(brief),
            Effect::NotifyMate { text, once_told } => {
                let to = if self.m.live_mate().is_some() {
                    To::Mate
                } else {
                    To::Captain
                };
                self.send(to, text, once_told);
            }
            Effect::NotifyCaptain(text) => self.send(To::Captain, text, None),
            Effect::AskMinionToVet { text, once_told } => {
                self.send(To::Minion, text, Some(once_told));
            }
            Effect::StartChecks {
                runner,
                text,
                once_told,
            } => {
                let to = match runner {
                    RunBy::Minion => To::Minion,
                    RunBy::Coordinator => To::Captain,
                };
                self.send(to, text, Some(once_told));
            }
            Effect::NotifyUser(notice) => {
                let body = notice
                    .body
                    .expect("a mission's notifications say what about");
                self.notified.push((notice.title, body));
            }
            Effect::AddToInbox { summary, detail } => {
                self.inbox.push(format!("{summary}\n{detail}"));
            }
            Effect::Post(message) => self.posted.push(message.text),
        }
    }

    fn send(&mut self, to: To, text: String, once_told: Option<Box<MissionEvent>>) {
        if let Some(happens) = self.meanwhile.take() {
            happens(&mut self.m);
        }
        if self.failing {
            return;
        }
        self.sent.push((to, text));
        if let Some(event) = once_told {
            self.run(*event)
                .expect("an acknowledgement is never refused");
        }
    }

    /// What the app does on every poll.
    pub fn deliver(&mut self) {
        self.run(MissionEvent::BuildPolled).unwrap();
    }

    pub fn card(&self, stage: usize) -> &Card {
        build::stage_card(&self.m.stages[stage], &self.site()).expect("the stage has a card")
    }

    fn card_mut(&mut self, stage: usize) -> &mut Card {
        let id = self.m.stages[stage].card_id;
        let card = self.cards.iter_mut().find(|c| Some(c.id) == id);
        card.expect("the stage has a card")
    }

    pub fn agent(&mut self, stage: usize, status: Option<AgentStatus>) {
        let agent = status.map(|s| fixtures::agent(&format!("t-{stage}"), s));
        self.card_mut(stage).agent = agent;
    }

    /// The stage's agent finished with a pull request in this state: #40 for S1.
    pub fn pr(&mut self, stage: usize, state: PrState) {
        self.pr_with(stage, state, AgentStatus::Completed);
    }

    pub fn pr_with(&mut self, stage: usize, state: PrState, status: AgentStatus) {
        let number = 40 + stage as u64;
        let mut agent = fixtures::agent(&format!("t-{stage}"), status);
        agent.pull_requests = vec![PullRequestRef {
            number,
            url: url(stage),
            state: Some(state),
            repository: None,
        }];
        self.card_mut(stage).agent = Some(agent);
        if let Some(read) = self.pulls.iter_mut().find(|d| d.url == url(stage)) {
            read.state = state;
        }
    }

    pub fn move_to(&mut self, stage: usize, role: ColumnRole) {
        let column = self.board.column_for(role).unwrap().id;
        self.card_mut(stage).column_id = column;
    }

    /// What was read of the stage's pull request: its Proof section and head commit.
    pub fn read_pr(&mut self, stage: usize, proof: Option<&str>, head: Option<&str>) {
        let mut read = PrDetails::open(40 + stage as u64, url(stage), format!("S{}", stage + 1));
        read.proof_text = proof.map(str::to_owned);
        read.head_sha = head.map(str::to_owned);
        self.pulls.retain(|d| d.url != read.url);
        self.pulls.push(read);
    }

    pub fn capture(&mut self) -> usize {
        let mut m = self.m.clone();
        let count = m.capture_proofs(&self.site());
        self.m = m;
        count
    }

    pub fn statuses(&self) -> Vec<StageStatus> {
        build::statuses(&self.m, &self.site())
    }

    /// The stages that Continue would let go, pressed already or not.
    pub fn continuable(&self) -> Option<NextWave> {
        build::next_wave(&self.m, &self.statuses())
    }

    pub fn ask(&self) -> Option<NextWave> {
        build::continue_ask(&self.m, &self.site())
    }

    pub fn may_start(&self, stage: usize, worktree: Option<bool>) -> Result<(), StartRefusal> {
        dispatch::check_start(self.card(stage).id, worktree, &self.m, &self.site())
    }

    pub fn start_refusal(&self, stage: usize) -> String {
        let refusal = self.may_start(stage, Some(true));
        refusal.expect_err("it may not start").to_string()
    }

    /// Every stage merged and the request for the checks sent.
    pub fn checking(minion: bool) -> Self {
        let mut w = Self::approved(numbered(3), MissionAutonomy::RunToEnd, minion);
        for i in 0..3 {
            w.pr(i, PrState::Merged);
        }
        w.deliver();
        w
    }

    pub fn report(
        &mut self,
        by: RunBy,
        check: &str,
        result: &str,
        summary: &str,
    ) -> Result<(), MissionError> {
        self.run(report(by, check, result, summary, &[]))
    }

    pub fn last(&self) -> &str {
        &self.sent.last().expect("something was sent").1
    }

    pub fn sent_to(&self, to: To) -> Vec<&str> {
        let to_them = self.sent.iter().filter(|(t, _)| *t == to);
        to_them.map(|(_, text)| text.as_str()).collect()
    }
}

pub fn url(stage: usize) -> String {
    format!("https://github.com/demo/trailhead/pull/{}", 40 + stage)
}

pub fn report(
    by: RunBy,
    check: &str,
    result: &str,
    summary: &str,
    findings: &[&str],
) -> MissionEvent {
    MissionEvent::CheckReported(CheckDraft {
        by,
        check: check.to_owned(),
        result: result.to_owned(),
        summary: summary.to_owned(),
        findings: strings(findings),
    })
}

/// Asserts that `text` has each part.
#[track_caller]
pub fn has(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "no {part:?} in:\n{text}");
    }
}

/// Asserts that `text` has none of the parts.
#[track_caller]
pub fn lacks(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(!text.contains(part), "{part:?} in:\n{text}");
    }
}
