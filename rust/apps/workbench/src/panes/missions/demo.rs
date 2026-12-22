//! Invented missions, one per phase, and the small world each lives in: a board, its cards and their pull requests.
//! Every change to a mission goes through [`step`], and the world carries out what comes back.

use clawban_domain::board::column::{Column, ColumnRole};
use clawban_domain::board::{Board, PROJECT_COLUMNS};
use clawban_domain::card::Card;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::coordinator::{Captain, Minion, MissionMate};
use clawban_domain::ids::{BoardId, CardId, ColumnId, MissionId};
use clawban_domain::mission::build::{self, StageStatus};
use clawban_domain::mission::checks::{CheckDraft, RunBy};
use clawban_domain::mission::decisions::QuestionDraft;
use clawban_domain::mission::dispatch::{self, MaxParallel};
use clawban_domain::mission::phase::MissionAutonomy;
use clawban_domain::mission::plan::{PlanDraft, StageDraft};
use clawban_domain::mission::review::ReviewDraft;
use clawban_domain::mission::site::Site;
use clawban_domain::mission::validator::NoRepo;
use clawban_domain::mission::{Effect, Mission, MissionEvent, MissionPhase, step};
use clawban_domain::pr::{PrDetails, PrState, PullRequestRef};
use clawban_domain::time::{Span, Timestamp};

/// What a mission is about, before anything happened to it.
struct Story {
    title: &'static str,
    goal: &'static str,
    question: &'static str,
    options: [&'static str; 2],
    /// Title, what it builds on, the file it writes, and its size.
    stages: &'static [(
        &'static str,
        &'static [&'static str],
        &'static str,
        &'static str,
    )],
}

const GPX: Story = Story {
    title: "Share a trail as GPX",
    goal: "Any saved trail can be sent to a watch",
    question: "Which GPX version should the export write?",
    options: ["1.1", "1.0"],
    stages: &[
        ("GPX writer", &[], "Sources/Export/GPXWriter.swift", "S"),
        (
            "Share button",
            &["S1"],
            "Sources/Trails/ShareButton.swift",
            "S",
        ),
    ],
};

const OFFLINE: Story = Story {
    title: "Offline mode",
    goal: "Saved trails open without a connection",
    question: "How many trails should stay on the device?",
    options: ["The 50 newest", "All of them"],
    stages: &[
        ("Trail cache", &[], "Sources/Trails/TrailCache.swift", "M"),
        (
            "Offline banner",
            &["S1"],
            "Sources/App/OfflineBanner.swift",
            "S",
        ),
        (
            "Map tiles on disk",
            &["S1"],
            "Sources/Map/TileStore.swift",
            "M",
        ),
        (
            "Sync when back online",
            &["S2", "S3"],
            "Sources/Sync/Queue.swift",
            "L",
        ),
    ],
};

const SEARCH: Story = Story {
    title: "Trail search",
    goal: "Find a trail by name, length or place",
    question: "Should search look at archived trails?",
    options: ["No", "Yes, after the others"],
    stages: &[
        ("Search index", &[], "Sources/Search/Index.swift", "M"),
        ("Filters", &["S1"], "Sources/Search/Filters.swift", "S"),
        (
            "Results list",
            &["S1"],
            "Sources/Search/ResultsView.swift",
            "S",
        ),
    ],
};

const WEATHER: Story = Story {
    title: "Weather on the trail page",
    goal: "See the next two days before setting out",
    question: "Which unit should temperatures use?",
    options: ["The phone's", "Always Celsius"],
    stages: &[
        ("Forecast client", &[], "Sources/Weather/Client.swift", "S"),
        ("Forecast card", &["S1"], "Sources/Weather/Card.swift", "S"),
        (
            "Storm warning",
            &["S1"],
            "Sources/Weather/Warning.swift",
            "S",
        ),
    ],
};

const TILES: Story = Story {
    title: "Faster map tiles",
    goal: "The map is sharp within a second",
    question: "May tiles be up to a week old?",
    options: ["Yes", "A day at most"],
    stages: &[
        ("Tile cache", &[], "Sources/Map/TileCache.swift", "S"),
        ("Load ahead", &["S1"], "Sources/Map/Prefetch.swift", "S"),
    ],
};

const DARK: Story = Story {
    title: "Dark map",
    goal: "The map follows the system's appearance",
    question: "Should satellite view darken too?",
    options: ["No", "Yes"],
    stages: &[("Dark style", &[], "Sources/Map/Style.swift", "S")],
};

const PAPER: Story = Story {
    title: "Paper maps",
    goal: "Print a trail on one sheet",
    question: "A4 or Letter?",
    options: ["A4", "Letter"],
    stages: &[("Print layout", &[], "Sources/Print/Layout.swift", "S")],
};

/// Something a button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    StartPlanning,
    NotNow,
    AskDecision,
    AnswerDecision,
    SubmitPlan,
    RecordReview,
    Approve,
    SendBack,
    Continue,
    PassCheck,
    FailCheck,
    RunAgain,
    FinishAnyway,
    /// An agent starts on this stage, puts its pull request up, or that merges.
    Start(usize),
    PrUp(usize),
    Merge(usize),
}

impl Act {
    pub const fn label(self) -> &'static str {
        match self {
            Self::StartPlanning => "Start planning",
            Self::NotNow => "Not now",
            Self::AskDecision => "Ask decision",
            Self::AnswerDecision => "Answer decision",
            Self::SubmitPlan => "Submit plan",
            Self::RecordReview => "Record review",
            Self::Approve => "Approve",
            Self::SendBack => "Send back",
            Self::Continue => "Continue",
            Self::PassCheck => "Check passed",
            Self::FailCheck => "Check failed",
            Self::RunAgain => "Run checks again",
            Self::FinishAnyway => "Finish anyway",
            Self::Start(_) => "Start",
            Self::PrUp(_) => "PR up",
            Self::Merge(_) => "Merged",
        }
    }
}

/// How the last act went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Refused(String),
    /// What had to be done because of it, in order.
    Did(Vec<String>),
}

/// A mission and what is around it.
pub struct Demo {
    story: &'static Story,
    pub mission: Mission,
    board: Board,
    cards: Vec<Card>,
    pulls: Vec<PrDetails>,
    now: Timestamp,
    /// Makes each event's random bytes, the same on every run.
    seed: u64,
    pub outcome: Option<Outcome>,
}

/// A mission in each phase, in order.
pub fn all() -> Vec<Demo> {
    use Act::{
        AnswerDecision, Approve, AskDecision, Merge, NotNow, PassCheck, PrUp, RecordReview, Start,
        StartPlanning, SubmitPlan,
    };
    use MissionAutonomy::{PauseEachStage, RunToEnd};
    let planned = [StartPlanning, AskDecision, AnswerDecision, SubmitPlan];
    let build = |rest: &[Act]| [&planned[..], &[RecordReview, Approve], rest].concat();
    vec![
        Demo::new(&GPX, RunToEnd, &[]),
        Demo::new(&OFFLINE, RunToEnd, &planned[..2]),
        Demo::new(&SEARCH, RunToEnd, &planned),
        Demo::new(&WEATHER, PauseEachStage, &build(&[Start(0), PrUp(0)])),
        Demo::new(
            &TILES,
            RunToEnd,
            &build(&[Start(0), PrUp(0), Merge(0), Start(1), PrUp(1), Merge(1)]),
        ),
        Demo::new(
            &DARK,
            RunToEnd,
            &build(&[Start(0), PrUp(0), Merge(0), PassCheck, PassCheck]),
        ),
        Demo::new(&PAPER, RunToEnd, &[NotNow]),
    ]
}

impl Demo {
    fn new(story: &'static Story, autonomy: MissionAutonomy, acts: &[Act]) -> Self {
        let now = Timestamp::from_unix(1_790_000_000);
        let columns = PROJECT_COLUMNS
            .iter()
            .zip(1..)
            .map(|((name, role), n)| Column::new(ColumnId::from_bytes([n; 16]), *name, *role));
        let mut board = Board::new(
            BoardId::from_bytes([9; 16]),
            "Trail App",
            columns.collect(),
            now,
        );
        board.captain = Some(Captain::new("captain", now));
        board.minion = Some(Minion::new("minion", now));
        let id = MissionId::from_bytes([7; 16]);
        let mut mission = Mission::new(id, story.title, story.goal, now);
        mission.autonomy = autonomy;
        let mut demo = Self {
            story,
            mission,
            board,
            cards: Vec::new(),
            pulls: Vec::new(),
            now,
            seed: 0,
            outcome: None,
        };
        for act in acts {
            demo.act(*act);
        }
        demo.outcome = None;
        demo
    }

    fn site(&self) -> Site<'_> {
        let mut seed = [0; 16];
        seed[8..].copy_from_slice(&self.seed.to_be_bytes());
        Site {
            board: &self.board,
            cards: &self.cards,
            pulls: &self.pulls,
            starting: &[],
            max_parallel: MaxParallel::default(),
            repo: &NoRepo,
            now: self.now,
            seed,
        }
    }

    /// Does what the button says, and keeps how it went.
    pub fn act(&mut self, act: Act) {
        let mut did = Vec::new();
        let result = match act {
            // The agent has to be started before it can put anything up.
            Act::PrUp(i) if self.agent(i).is_none() => self
                .feed(Act::Start(i), &mut did)
                .and_then(|()| self.feed(act, &mut did)),
            _ => self.feed(act, &mut did),
        };
        self.outcome = Some(match result {
            Ok(()) => Outcome::Did(did),
            Err(refusal) => Outcome::Refused(refusal),
        });
    }

    fn feed(&mut self, act: Act, did: &mut Vec<String>) -> Result<(), String> {
        self.world_moves(act);
        let event = self.event(act).ok_or("There is nothing to do that to.")?;
        self.take(event, did)
    }

    /// Steps the mission and carries out what comes back. Every message gets through.
    fn take(&mut self, event: MissionEvent, did: &mut Vec<String>) -> Result<(), String> {
        self.now = self.now + Span::minutes(1);
        self.seed += 1;
        let mut mission = self.mission.clone();
        let effects = step(&mut mission, event, &self.site()).map_err(|e| e.to_string())?;
        self.mission = mission;
        for effect in effects {
            if let Some(next) = self.perform(effect, did) {
                self.take(next, did)?;
            }
        }
        Ok(())
    }

    /// Carries out an effect; returns what the mission has to hear about it.
    fn perform(&mut self, effect: Effect, did: &mut Vec<String>) -> Option<MissionEvent> {
        let (what, next) = match effect {
            Effect::CreateCards(cards) => {
                let what = format!("Cards made: {}", cards.len());
                self.cards.extend(cards);
                (what, None)
            }
            Effect::SetCardNotes { card, notes } => {
                if let Some(card) = self.cards.iter_mut().find(|c| c.id == card) {
                    card.notes = notes;
                }
                ("Brief changed".to_owned(), None)
            }
            Effect::StartAgent(card) => {
                let agent = CardAgent::new(
                    format!("agent-{card}").as_str(),
                    AgentStatus::Running,
                    self.now,
                );
                self.set_agent(card, agent);
                ("Agent started".to_owned(), None)
            }
            Effect::MakeLive => return None,
            Effect::StartMate(brief) => {
                let mate = MissionMate::new("mission-mate", self.now);
                let started = MissionEvent::MateStarted { mate, brief };
                ("Mission mate started".to_owned(), Some(started))
            }
            Effect::NotifyMate { text, once_told } => {
                (format!("To its coordinator: {text}"), once_told.map(|e| *e))
            }
            Effect::NotifyCaptain(text) => (format!("To the captain: {text}"), None),
            Effect::AskMinionToVet { text, once_told }
            | Effect::StartChecks {
                text, once_told, ..
            } => (format!("To the minion: {text}"), Some(*once_told)),
            Effect::NotifyUser(notice) => {
                let body = notice.body.unwrap_or_default();
                (format!("Notification: {}. {body}", notice.title), None)
            }
            Effect::AddToInbox { summary, .. } => (format!("Inbox: {summary}"), None),
            Effect::Post(message) => (format!("Message board: {}", message.text), None),
        };
        did.push(what);
        next
    }

    /// What happens outside the mission: a stage's agent puts its pull request up, or that merges.
    fn world_moves(&mut self, act: Act) {
        let (i, state) = match act {
            Act::PrUp(i) => (i, PrState::Open),
            Act::Merge(i) => (i, PrState::Merged),
            _ => return,
        };
        let (Some(agent), Some(card)) = (self.agent(i), self.card_id(i)) else {
            return;
        };
        if state == PrState::Merged && agent.pull_requests.is_empty() {
            return;
        }
        let mut agent = agent.clone();
        let number = 40 + i as u64;
        let url = format!("https://github.com/demo/trail-app/pull/{number}");
        agent.status = AgentStatus::Completed;
        agent.pull_requests = vec![PullRequestRef {
            number,
            url: url.clone(),
            state: Some(state),
            repository: None,
        }];
        self.set_agent(card, agent);
        let title = self.mission.stages[i].title.clone();
        let mut read = PrDetails::open(number, url.clone(), &title);
        read.state = state;
        read.head_sha = Some(format!("{number:07x}{:033x}", 0));
        read.proof_text = Some(format!(
            "1. Ran the app. 2. Opened a saved trail. {title} works."
        ));
        self.pulls.retain(|p| p.url != url);
        self.pulls.push(read);
    }

    fn card_id(&self, stage: usize) -> Option<CardId> {
        self.mission.stages.get(stage)?.card_id
    }

    fn agent(&self, stage: usize) -> Option<&CardAgent> {
        let id = self.card_id(stage)?;
        self.cards.iter().find(|c| c.id == id)?.agent.as_ref()
    }

    fn set_agent(&mut self, card: CardId, agent: CardAgent) {
        let column = self.board.column_for(ColumnRole::InProgress).map(|c| c.id);
        if let Some(card) = self.cards.iter_mut().find(|c| c.id == card) {
            card.agent = Some(agent);
            card.column_id = column.unwrap_or(card.column_id);
        }
    }

    fn event(&self, act: Act) -> Option<MissionEvent> {
        let stage = |i: usize| Some(self.mission.stages.get(i)?.id);
        Some(match act {
            Act::StartPlanning => MissionEvent::PlanningStarted {
                autonomy: self.mission.autonomy,
            },
            Act::NotNow => MissionEvent::Cancelled,
            Act::AskDecision => MissionEvent::DecisionAsked(QuestionDraft {
                question: self.story.question.to_owned(),
                options: self.story.options.map(str::to_owned).to_vec(),
                ..QuestionDraft::default()
            }),
            Act::AnswerDecision => MissionEvent::DecisionAnswered {
                question: self.mission.questions.first()?.id,
                answer: self.story.options[0].to_owned(),
            },
            Act::SubmitPlan => MissionEvent::PlanSubmitted(self.story.plan()),
            Act::RecordReview => MissionEvent::ReviewRecorded(ReviewDraft::flat(
                RunBy::Minion,
                "pass",
                "Each stage can be shown working on its own",
            )),
            Act::Approve => MissionEvent::Approved { skip_review: false },
            Act::SendBack => MissionEvent::SentBack {
                note: Some("Smaller stages, please".to_owned()),
            },
            Act::Continue => MissionEvent::ContinuePressed { target: None },
            Act::PassCheck => self.check("pass", "Nothing got slower"),
            Act::FailCheck => self.check("fail", "S1 is slow on a cold start"),
            Act::RunAgain => MissionEvent::ChecksRerun,
            Act::FinishAnyway => MissionEvent::FinishedAnyway,
            Act::Start(i) => MissionEvent::StageStarting {
                card: self.card_id(i)?,
                worktree: Some(true),
            },
            Act::PrUp(i) => MissionEvent::PrUp(stage(i)?),
            Act::Merge(i) => MissionEvent::StageMerged(stage(i)?),
        })
    }

    /// A result for the first check that hasn't passed.
    fn check(&self, result: &str, summary: &str) -> MissionEvent {
        use clawban_domain::mission::checks::{CheckKind, CheckState};
        let checks = &self.mission.checks;
        let open = checks.iter().find(|c| c.state != CheckState::Passed);
        MissionEvent::CheckReported(CheckDraft {
            by: RunBy::Minion,
            check: open
                .map_or(CheckKind::Performance, |c| c.kind)
                .as_str()
                .to_owned(),
            result: result.to_owned(),
            summary: summary.to_owned(),
            findings: Vec::new(),
        })
    }

    /// The buttons that make sense in this phase. A stage has its own.
    pub fn acts(&self) -> &'static [Act] {
        match self.mission.phase {
            MissionPhase::Proposed => &[Act::StartPlanning, Act::NotNow],
            MissionPhase::Planning => &[
                Act::AskDecision,
                Act::AnswerDecision,
                Act::SubmitPlan,
                Act::RecordReview,
                Act::Approve,
            ],
            MissionPhase::Approve => &[Act::RecordReview, Act::Approve, Act::SendBack],
            MissionPhase::Build => &[Act::Continue, Act::AskDecision, Act::AnswerDecision],
            MissionPhase::Checks => &[
                Act::PassCheck,
                Act::FailCheck,
                Act::RunAgain,
                Act::FinishAnyway,
            ],
            MissionPhase::Done | MissionPhase::Cancelled => &[Act::StartPlanning],
        }
    }

    pub fn statuses(&self) -> Vec<StageStatus> {
        build::statuses(&self.mission, &self.site())
    }

    /// Whether an agent may start on a stage that nobody has begun.
    pub fn can_start(&self, stage: usize) -> bool {
        self.mission.phase == MissionPhase::Build
            && self.statuses().get(stage) == Some(&StageStatus::NotStarted)
            && self.card_id(stage).is_some_and(|card| {
                dispatch::check_start(card, Some(true), &self.mission, &self.site()).is_ok()
            })
    }
}

impl Story {
    fn plan(&self) -> PlanDraft {
        let stages = self.stages.iter().map(|(title, deps, file, size)| StageDraft {
            title: (*title).to_owned(),
            brief: format!(
                "**Goal** {title}: {}.\n**Context** Mission {}, D1.\n**Steps** 1. Write {file}. 2. Use it.\n\
                 **Done when**\n- [ ] {title} works in the app\n**Verify** Run the app and open a saved trail.\n\
                 **Out of scope** Other screens.\n**Proof** Run the app, open a saved trail, and save a screenshot \
                 of it to /tmp/proof.png.",
                self.goal, self.title
            ),
            deps: Some(deps.iter().map(|d| (*d).to_owned()).collect()),
            write_scopes: Some(vec![format!("new: {file}")]),
            size: Some((*size).to_owned()),
        });
        PlanDraft {
            summary: format!("{} in {} stages.", self.title, self.stages.len()),
            stages: stages.collect(),
            ..PlanDraft::default()
        }
    }
}
