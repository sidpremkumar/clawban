//! An engine over a temporary folder, for tests: a fixed clock, fake ports, and ids made from a fixed seed.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::Receiver;

use clawban_domain::agent_runtime::RexAgentRef;
use clawban_domain::board::column::{ColumnRole, LinearState, LinearStateKind};
use clawban_domain::board::{Board, LinearLink};
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::card::{Card, Priority};
use clawban_domain::coordinator::{Captain, Minion};
use clawban_domain::ids::{BoardId, CardId, ColumnId, LinearProjectId, MissionId};
use clawban_domain::mission::MissionEvent;
use clawban_domain::mission::model::{Mission, MissionDraft};
use clawban_domain::pr::{PrState, PullRequestRef};
use clawban_domain::time::Timestamp;
use clawban_integrations::linear::model::{IssueDetail, Team, WorkflowState};
use clawban_store::lock::LockedRoot;
use clawban_store::paths::DataRoot;
use clawban_store::seed::Seed;
use clawban_store::settings::ui_state::CaptainPanel;
use clawban_store::store::Store;
use clawban_store::workspace::Workspace;
use tempfile::TempDir;

use crate::command::{
    BoardCommand, BoardDraft, BoardField, CardCommand, CardDraft, ColumnsDraft, Command,
    CommandError, CoordinatorCommand, Made, MissionCommand, MoveTo, Observed, Outcome,
};
use crate::engine::Engine;
use crate::events::{Change, Errand, Event};
use crate::ports::Outside;
use crate::ports::fakes::{Fakes, HeldBack};
use crate::query::{Seen, View};

pub(crate) const T0: Timestamp = Timestamp::from_unix(1_796_904_000);

/// Runs it as Rune's pool runs a task: nobody hears of a panic.
pub(crate) fn on_a_pool(work: impl FnOnce()) {
    let _ = catch_unwind(AssertUnwindSafe(work));
}

pub(crate) struct Rig {
    pub engine: Engine,
    pub fakes: Fakes,
    pub events: Receiver<Event>,
    dir: TempDir,
}

fn open(dir: &TempDir, fakes: &Fakes, seed: u8) -> Engine {
    let locked = LockedRoot::acquire(DataRoot::new(dir.path().to_owned()).unwrap()).unwrap();
    let (store, _) = Store::open(locked, &*fakes.clock).unwrap();
    Engine::with_seed(store, fakes.ports(), Seed::fixed([seed; 16])).unwrap()
}

impl Rig {
    pub(crate) fn new() -> Self {
        Self::over(Fakes::at(T0))
    }

    /// What `logs/services.log` says.
    pub(crate) fn services_log(&self) -> String {
        let file = self.root().path().join("logs/services.log");
        std::fs::read_to_string(file).unwrap_or_default()
    }

    /// A rig whose services have something to look at.
    pub(crate) fn with_outside(outside: std::sync::Arc<dyn Outside>) -> Self {
        let mut fakes = Fakes::at(T0);
        fakes.outside = Some(outside);
        Self::over(fakes)
    }

    /// A rig that reads pages only when the second is told to.
    pub(crate) fn held_back() -> (Self, std::sync::Arc<HeldBack>) {
        let later = std::sync::Arc::new(HeldBack::default());
        let mut fakes = Fakes::at(T0);
        fakes.later = later.clone();
        (Self::over(fakes), later)
    }

    fn over(fakes: Fakes) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let engine = open(&dir, &fakes, 7);
        let events = engine.subscribe();
        Self {
            engine,
            fakes,
            events,
            dir,
        }
    }

    /// A rig that starts with this workspace.
    pub(crate) fn with(work: Workspace) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let fakes = Fakes::at(T0);
        let locked = LockedRoot::acquire(DataRoot::new(dir.path().to_owned()).unwrap()).unwrap();
        let (store, _) = Store::open(locked, &*fakes.clock).unwrap();
        store.replace(work.into());
        let engine = Engine::with_seed(store, fakes.ports(), Seed::fixed([7; 16])).unwrap();
        Self {
            events: engine.subscribe(),
            engine,
            fakes,
            dir,
        }
    }

    /// Quits and starts again on the same files.
    pub(crate) fn reopened(self) -> Self {
        self.engine.save_now().unwrap();
        let Self {
            engine, fakes, dir, ..
        } = self;
        drop(engine);
        let engine = open(&dir, &fakes, 8);
        Self {
            events: engine.subscribe(),
            engine,
            fakes,
            dir,
        }
    }

    pub(crate) fn root(&self) -> DataRoot {
        DataRoot::new(self.dir.path().to_owned()).unwrap()
    }

    #[track_caller]
    pub(crate) fn run(&self, command: impl Into<Command>) -> Outcome {
        self.engine.apply(command).unwrap()
    }

    /// The command is refused, and nothing changed.
    #[track_caller]
    pub(crate) fn refuse(&self, command: impl Into<Command>) -> CommandError {
        let before = (
            self.view().workspace().clone(),
            self.engine.ui_state(),
            self.engine.settings(),
        );
        self.heard();
        let error = self.engine.apply(command).unwrap_err();
        let after = (
            self.view().workspace().clone(),
            self.engine.ui_state(),
            self.engine.settings(),
        );
        assert!(before == after, "a refused command changed something");
        assert_eq!(self.heard(), [], "a refused command told something");
        error
    }

    pub(crate) fn view(&self) -> std::sync::Arc<View> {
        self.engine.view()
    }

    /// The events since the last look.
    pub(crate) fn heard(&self) -> Vec<Event> {
        self.events.try_iter().collect()
    }

    pub(crate) fn seen(&self) -> Seen<'static> {
        Seen::at(self.engine.now())
    }

    #[track_caller]
    pub(crate) fn board(&self, id: BoardId) -> Board {
        self.view().board(id).unwrap().clone()
    }

    #[track_caller]
    pub(crate) fn card(&self, id: CardId) -> Card {
        self.view().card(id).unwrap().clone()
    }

    #[track_caller]
    pub(crate) fn mission(&self, id: MissionId) -> Mission {
        self.view().mission(id).unwrap().1.clone()
    }

    pub(crate) fn panel(&self, board: BoardId) -> CaptainPanel {
        let ui = self.engine.ui_state();
        let panel = ui.boards.captain_panels.get(&board);
        panel.cloned().unwrap_or_default()
    }

    // Making things.

    pub(crate) fn add_board(
        &self,
        name: &str,
        columns: ColumnsDraft,
        fields: Vec<BoardField>,
    ) -> BoardId {
        let draft = BoardDraft {
            name: name.to_owned(),
            columns,
            fields,
        };
        let made = self.run(BoardCommand::Create(Box::new(draft))).made;
        made.board().unwrap()
    }

    pub(crate) fn personal(&self, name: &str) -> BoardId {
        self.add_board(name, ColumnsDraft::Personal, vec![])
    }

    pub(crate) fn project(&self, name: &str) -> BoardId {
        self.add_board(name, ColumnsDraft::Project, vec![])
    }

    /// Points a board at a T3 project, or at a repo for Rex.
    pub(crate) fn use_t3(&self, board: BoardId) {
        let link = r#"{"projectID":"p-1","projectTitle":"repo","workspaceRoot":"/nowhere/repo"}"#;
        let link = Some(serde_json::from_str(link).unwrap());
        self.run(BoardCommand::Edit(board, BoardField::T3(link)));
    }

    pub(crate) fn use_rex(&self, board: BoardId) {
        let link = r#"{"repoPath":"/nowhere/repo","repoTitle":"repo"}"#;
        let link = Some(serde_json::from_str(link).unwrap());
        self.run(BoardCommand::Edit(board, BoardField::Rex(link)));
    }

    /// Changes the workspace without a command, for states that take many commands to get to.
    pub(crate) fn put(&self, change: impl FnOnce(&mut Workspace)) {
        let mut work = Workspace::clone(self.view().workspace());
        change(&mut work);
        self.engine.put_workspace(work);
    }

    /// A board of team "ENG" with Todo, In Progress and Done, and a project when named.
    pub(crate) fn linear(&self, name: &str, team: &str, project: Option<&str>) -> BoardId {
        let link = link(team, project);
        self.add_board(
            name,
            ColumnsDraft::Workflow(states()),
            vec![BoardField::Linear(Some(link))],
        )
    }

    #[track_caller]
    pub(crate) fn column(&self, board: BoardId, role: ColumnRole) -> ColumnId {
        self.board(board).column_for(role).unwrap().id
    }

    #[track_caller]
    pub(crate) fn role(&self, card: CardId) -> ColumnRole {
        let card = self.card(card);
        let board = self.board(card.board_id);
        let mut columns = board.columns.iter();
        columns.find(|c| c.id == card.column_id).unwrap().role
    }

    /// Titles in a column, top to bottom.
    pub(crate) fn titles(&self, board: BoardId, role: ColumnRole) -> Vec<String> {
        let view = self.view();
        let cards = view.cards_in(self.column(board, role), None);
        cards.iter().map(|c| c.title.clone()).collect()
    }

    #[track_caller]
    pub(crate) fn add(&self, board: BoardId, role: ColumnRole, title: &str) -> CardId {
        self.add_card(board, role, title, false)
    }

    /// A card that never becomes a Linear issue by itself.
    #[track_caller]
    pub(crate) fn add_local(&self, board: BoardId, role: ColumnRole, title: &str) -> CardId {
        self.add_card(board, role, title, true)
    }

    #[track_caller]
    fn add_card(&self, board: BoardId, role: ColumnRole, title: &str, local_only: bool) -> CardId {
        let draft = CardDraft {
            board,
            column: self.column(board, role),
            title: title.to_owned(),
            notes: String::new(),
            priority: Priority::None,
            local_only,
        };
        self.run(CardCommand::Add(draft)).made.card().unwrap()
    }

    /// A card that syncs with issue `ENG-<number>` and says the same as it.
    #[track_caller]
    pub(crate) fn add_synced(&self, board: BoardId, number: u32) -> CardId {
        let link = self.board(board).linear.unwrap();
        let mut issue = issue(number, "Synced");
        issue.team.id = link.team_id;
        issue.project = link.project_id;
        self.run(CardCommand::ImportIssue {
            board,
            issue: Box::new(issue),
            column: None,
        })
        .made
        .card()
        .unwrap()
    }

    /// A card with an agent on it.
    #[track_caller]
    pub(crate) fn add_agent(&self, board: BoardId, role: ColumnRole, agent: CardAgent) -> CardId {
        let card = self.add(board, role, agent.thread_id.as_str());
        self.set_agent(card, agent);
        card
    }

    #[track_caller]
    pub(crate) fn set_agent(&self, card: CardId, agent: CardAgent) {
        self.run(CardCommand::SetAgent(card, Some(Box::new(agent))));
    }

    #[track_caller]
    pub(crate) fn go(&self, card: CardId, to: MoveTo, by: crate::command::By) -> Outcome {
        self.run(CardCommand::Move { card, to, by })
    }

    #[track_caller]
    pub(crate) fn set_captain(&self, board: BoardId, thread: &str) {
        let captain = Box::new(Captain::new(thread, T0));
        self.run(CoordinatorCommand::SetCaptain(board, Some(captain)));
    }

    #[track_caller]
    pub(crate) fn set_minion(&self, board: BoardId, thread: &str) {
        let minion = Box::new(Minion::new(thread, T0));
        self.run(CoordinatorCommand::SetMinion(board, Some(minion)));
    }

    #[track_caller]
    pub(crate) fn propose(&self, board: BoardId, goal: &str) -> MissionId {
        let mission = MissionDraft {
            goal: goal.to_owned(),
            title: None,
            autonomy: None,
            milestone: None,
        };
        match self.run(MissionCommand::Propose { board, mission }).made {
            Made::Mission(id) => id,
            other => panic!("{other:?}"),
        }
    }

    #[track_caller]
    pub(crate) fn step(&self, board: BoardId, mission: MissionId, event: MissionEvent) -> Outcome {
        self.run(step(board, mission, event))
    }
}

pub(crate) fn step(board: BoardId, mission: MissionId, event: MissionEvent) -> MissionCommand {
    MissionCommand::Step {
        board,
        mission,
        event: Box::new(event),
        seen: Box::new(Observed::default()),
    }
}

pub(crate) fn link(team: &str, project: Option<&str>) -> LinearLink {
    LinearLink {
        team_id: team.into(),
        team_key: "ENG".to_owned(),
        team_name: "Eng".to_owned(),
        project_id: project.map(LinearProjectId::new),
        project_name: project.map(|_| "Proj".to_owned()),
        last_synced_at: None,
        last_sync_error: None,
    }
}

/// Todo, In Progress and Done.
pub(crate) fn states() -> Vec<WorkflowState> {
    let kinds = [
        ("s-todo", "Todo", LinearStateKind::Unstarted),
        ("s-prog", "In Progress", LinearStateKind::Started),
        ("s-done", "Done", LinearStateKind::Completed),
    ];
    let states = (1_u32..)
        .zip(kinds)
        .map(|(position, (id, name, kind))| WorkflowState {
            state: LinearState {
                id: id.into(),
                name: name.to_owned(),
                kind,
            },
            position: f64::from(position),
            color: None,
        });
    states.collect()
}

/// An issue of team "t" that is in progress.
pub(crate) fn issue(number: u32, title: &str) -> IssueDetail {
    IssueDetail {
        id: format!("i{number}").as_str().into(),
        identifier: format!("ENG-{number}"),
        title: title.to_owned(),
        description: String::new(),
        priority: Priority::None,
        url: format!("https://linear.app/acme/issue/ENG-{number}/x"),
        updated_at: Some(T0),
        due: None,
        state: states()[1].state.clone(),
        team: Team {
            id: "t".into(),
            key: "ENG".to_owned(),
            name: "Eng".to_owned(),
        },
        project: None,
        labels: vec![],
        parent: None,
        assignee: None,
        comments: vec![],
    }
}

pub(crate) fn agent(thread: &str, status: AgentStatus) -> CardAgent {
    CardAgent::new(thread, status, T0)
}

/// A Claude pane.
pub(crate) fn pane(block: &str) -> RexAgentRef {
    let text = format!(
        r#"{{"agentID":"cb_{block}","sessionID":"session:1","windowID":"window:1","blockID":"{block}",
            "cli":"claude","model":"claude-opus-4-6","worktreeKind":"none"}}"#
    );
    serde_json::from_str(&text).unwrap()
}

pub(crate) fn pr(number: u64, state: PrState) -> PullRequestRef {
    let url = format!("https://github.com/acme/trailhead/pull/{number}");
    PullRequestRef {
        number,
        url,
        state: Some(state),
        repository: None,
    }
}

/// The errands among some events.
pub(crate) fn errands(events: &[Event]) -> Vec<Errand> {
    let errands = events.iter().filter_map(|e| match e {
        Event::Errand(errand) => Some(errand.clone()),
        Event::Change(_) => None,
    });
    errands.collect()
}

/// The changes among some events.
pub(crate) fn changes(events: &[Event]) -> Vec<Change> {
    let changes = events.iter().filter_map(|e| match e {
        Event::Change(change) => Some(*change),
        Event::Errand(_) => None,
    });
    changes.collect()
}
