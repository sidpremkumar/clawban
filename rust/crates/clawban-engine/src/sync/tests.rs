use std::sync::Arc;

use clawban_domain::board::column::ColumnRole::{Done, InProgress, Todo};
use clawban_domain::board::workspace::{ByRole, RexCliChoice, RexWorkspace};
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::{BoardId, CardId, MissionId};
use clawban_domain::mission::phase::MissionPhase;
use clawban_domain::time::Span;
use clawban_integrations::linear::LinearError;

use super::due_today::{Ask, DueToday, DueTodayFailed};
use super::fakes::{FakeLinear, issue};
use super::*;
use crate::command::{
    BoardCommand, BoardField, By, CardCommand, CardField, MoveTo, QuickTask, SessionCommand,
    SessionOptions, WorksIn,
};
use crate::events::Event as Heard;
use crate::outbound::Fate;
use crate::outbound::fakes::FakeHands;
use crate::services::PANICKED;
use crate::testing::{Rig, T0, agent, changes, issue as detail, on_a_pool};

/// A board of team "t" and its Linear.
struct Pair {
    rig: Rig,
    linear: Arc<FakeLinear>,
    hands: Arc<FakeHands>,
    out: Outbound,
    syncer: Syncer,
    board: BoardId,
}

impl Pair {
    fn over(is_live: bool, issues: Vec<clawban_integrations::linear::model::Issue>) -> Self {
        let (rig, linear, hands) = (Rig::new(), FakeLinear::with(issues), FakeHands::shared());
        *hands.linear.lock().unwrap() = Some(linear.clone());
        let clock = rig.fakes.clock.clone();
        let out = if is_live {
            hands.live(clock)
        } else {
            Outbound::dry_run(clock)
        };
        let syncer = Syncer::new(rig.engine.clone(), out.clone(), linear.asked());
        let board = rig.linear("Eng", "t", Some("p"));
        Self {
            rig,
            linear,
            hands,
            out,
            syncer,
            board,
        }
    }

    fn live(issues: Vec<clawban_integrations::linear::model::Issue>) -> Self {
        Self::over(true, issues)
    }

    /// A pass at once. Returns what the board says went wrong.
    fn pass(&self) -> Option<String> {
        self.linear.take();
        self.syncer.sync_now();
        self.syncer.tick();
        self.error()
    }

    fn error(&self) -> Option<String> {
        self.rig.board(self.board).linear.unwrap().last_sync_error
    }

    /// Some time later. Returns what Linear was asked.
    fn after(&self, seconds: i64) -> Vec<String> {
        self.rig.fakes.clock.advance(Span::seconds(seconds));
        self.linear.take();
        self.syncer.tick();
        self.linear.take()
    }

    fn card(&self, number: u32) -> CardId {
        let issue = format!("i{number}").as_str().into();
        self.rig.view().card_syncing(&issue).unwrap().id
    }

    fn rename(&self, card: CardId, title: &str) {
        let title = CardField::Title(title.to_owned());
        self.rig.run(CardCommand::Edit(card, vec![title]));
    }

    /// A mission that is being built and syncs.
    fn mission(&self, title: &str) -> MissionId {
        let id = self.rig.propose(self.board, title);
        self.change(id, |m| {
            title.clone_into(&mut m.title);
            m.phase = MissionPhase::Build;
            m.sync_to_linear = true;
        });
        id
    }

    fn change(
        &self,
        id: MissionId,
        change: impl FnOnce(&mut clawban_domain::mission::model::Mission),
    ) {
        self.rig.put(|work| {
            let missions = work.missions.get_mut(&self.board).unwrap().edit();
            change(missions.iter_mut().find(|m| m.id == id).unwrap());
        });
    }

    fn log(&self, name: &str) -> String {
        let file = self.rig.root().path().join("logs").join(name);
        std::fs::read_to_string(file).unwrap_or_default()
    }
}

fn has(calls: &[String], call: &str) -> bool {
    calls.iter().any(|c| c == call)
}

#[test]
fn it_syncs_at_once_then_a_minute_later_and_soon_after_an_edit() {
    let pair = Pair::live(vec![issue(1, "Offline", "s-prog")]);
    assert_eq!(pair.after(0), ["teams", "states", "issues"]);
    let card = pair.card(1);
    assert_eq!(pair.rig.role(card), InProgress);
    let synced = pair.rig.board(pair.board).linear.unwrap().last_synced_at;
    assert_eq!(synced, Some(T0));
    assert_eq!(pair.after(50), [""; 0]);
    assert_eq!(pair.after(10), ["states", "issues"]);

    pair.rename(card, "Offline maps");
    assert_eq!(pair.after(0), [""; 0], "more edits may follow");
    assert_eq!(pair.after(1), [""; 0]);
    assert_eq!(pair.after(1), ["states", "issues", "update i1"]);
    assert_eq!(pair.linear.remote().issues[0].title, "Offline maps");
    assert!(!pair.rig.card(card).dirty);
    assert_eq!(pair.after(5), [""; 0], "its own changes ask for no pass");
}

#[test]
fn a_pass_that_panics_is_over_and_the_next_one_runs() {
    let pair = Pair::live(vec![issue(1, "Offline", "s-prog")]);
    pair.linear.bug.plant("states");
    pair.rig.heard();
    on_a_pool(|| drop(pair.after(0)));
    assert!(!pair.syncer.is_syncing());
    let told = changes(&pair.rig.heard());
    assert_eq!(told.last(), Some(&Change::SyncChanged), "it stopped");
    assert!(
        pair.rig
            .services_log()
            .contains("a planted bug, at: states")
    );
    assert_eq!(pair.after(59), [""; 0], "not at once");
    assert_eq!(pair.after(1), ["states", "issues"]);
    assert_eq!(pair.rig.role(pair.card(1)), InProgress);
}

#[test]
fn whoever_shows_the_sync_hears_when_it_starts_and_ends() {
    let pair = Pair::live(vec![]);
    pair.rig.heard();
    pair.pass();
    let told = changes(&pair.rig.heard());
    let told = told.iter().filter(|c| **c == Change::SyncChanged).count();
    assert_eq!(told, 2);
    assert!(!pair.syncer.is_syncing());
}

#[test]
fn a_dry_run_follows_linear_and_writes_down_once_what_it_would_send() {
    let pair = Pair::over(false, vec![issue(1, "Offline", "s-prog")]);
    assert_eq!(pair.pass(), None);
    let card = pair.card(1);
    let synced = || pair.rig.board(pair.board).linear.unwrap().last_synced_at;
    assert_eq!(synced(), Some(T0));
    pair.rig.fakes.clock.advance(Span::minutes(5));

    pair.rename(card, "Offline maps");
    pair.mission("Maps");
    pair.linear.remote().issues.push(issue(2, "Snow", "s-todo"));
    for _ in 0..3 {
        pair.pass();
    }
    let acts = pair.out.entries();
    let said: Vec<_> = acts.iter().map(|e| e.act.to_string()).collect();
    assert_eq!(
        said,
        ["save the Linear milestone Maps", "make 1 change in Linear"]
    );
    assert!(acts.iter().all(|entry| entry.fate == Fate::DryRun));
    assert_eq!(pair.linear.remote().issues[0].title, "Offline");
    assert_eq!(pair.linear.remote().milestones, []);
    assert_eq!(pair.hands.take(), [""; 0]);
    // What Linear has came in, and the edit still waits.
    assert_eq!(pair.rig.role(pair.card(2)), Todo);
    assert!(pair.rig.card(card).dirty);
    assert_eq!(pair.rig.card(card).title, "Offline maps");
    assert_eq!((synced(), pair.error()), (Some(T0), None));

    let held = || {
        let withheld = pair.syncer.withheld.lock().unwrap();
        (withheld.boards.len(), withheld.missions.len())
    };
    assert_eq!(held(), (1, 1));
    pair.rig.run(BoardCommand::Delete(pair.board));
    pair.linear.take();
    pair.syncer.sync_now();
    pair.syncer.tick();
    assert_eq!(held(), (0, 0), "the board is gone, and its mission");
}

#[test]
fn what_linear_refuses_is_shown_until_the_next_clean_pass() {
    let pair = Pair::live(vec![issue(1, "Offline", "s-prog")]);
    pair.pass();
    pair.rename(pair.card(1), "Offline maps");
    pair.linear.remote().refusal = Some("no such label".to_owned());
    let shown = pair.pass().unwrap();
    assert!(
        shown.contains("ENG-1") && shown.contains("no such label"),
        "{shown}"
    );
    assert!(pair.log("sync.log").contains("no such label"));
    pair.linear.remote().refusal = None;
    assert_eq!(pair.pass(), None);
}

#[test]
fn a_board_that_cant_be_read_says_why_and_keeps_its_cards() {
    let pair = Pair::live(vec![issue(1, "Offline", "s-prog")]);
    pair.pass();
    pair.linear.remote().error = Some(LinearError::Unavailable(502));
    assert_eq!(pair.pass().unwrap(), "Linear returned HTTP 502.");
    assert_eq!(pair.rig.view().cards_on(pair.board).count(), 1);
}

#[test]
fn it_leaves_linear_alone_for_as_long_as_linear_asked() {
    let pair = Pair::live(vec![]);
    pair.rig.linear("Ops", "t2", None);
    let until = Some(T0 + Span::minutes(5));
    pair.linear.remote().error = Some(LinearError::RateLimited { until });
    assert_eq!(
        pair.after(0),
        ["teams", "states"],
        "the second board isn't tried"
    );
    pair.linear.remote().error = None;
    assert_eq!(pair.after(290), [""; 0]);
    assert!(has(&pair.after(10), "issues"));
}

#[test]
fn a_teams_key_is_remembered() {
    let pair = Pair::live(vec![]);
    pair.pass();
    assert_eq!(pair.rig.engine.settings().linear.team_keys, ["ENG"]);
    pair.pass();
    assert!(!has(&pair.linear.take(), "teams"));
}

// MissionLinearTests
#[test]
fn nothing_is_synced_while_linear_isnt_connected() {
    let rig = Rig::new();
    let board = rig.linear("Eng", "t", None);
    let out = Outbound::dry_run(rig.fakes.clock.clone());
    let syncer = Syncer::new(rig.engine.clone(), out, Arc::new(|| None));
    rig.heard();
    syncer.sync_now();
    syncer.tick();
    assert_eq!(rig.heard(), [] as [Heard; 0]);
    assert_eq!(rig.board(board).linear.unwrap().last_synced_at, None);
}

#[test]
fn a_mission_gets_a_milestone_once_and_both_follow_each_others_edits() {
    let pair = Pair::live(vec![]);
    let id = pair.mission("Offline mode");
    assert_eq!(pair.pass(), None);
    let link = pair.rig.mission(id).linear.unwrap();
    assert_eq!(
        (link.milestone_id.as_str(), &*link.pushed_name),
        ("ms-1", "Offline mode")
    );
    assert_eq!(pair.pass(), None);
    assert_eq!(pair.linear.take(), ["states", "milestones", "issues"]);

    pair.change(id, |m| m.title = "Offline maps".to_owned());
    pair.pass();
    assert_eq!(pair.linear.remote().milestones[0].name, "Offline maps");
    pair.linear.remote().milestones[0].name = "Maps without signal".to_owned();
    pair.pass();
    assert_eq!(pair.rig.mission(id).title, "Maps without signal");
    assert!(!has(&pair.linear.take(), "update milestone ms-1"));
}

#[test]
fn a_milestone_deleted_in_linear_turns_its_missions_sync_off_and_says_so() {
    let pair = Pair::live(vec![]);
    let id = pair.mission("Offline mode");
    pair.pass();
    pair.linear.remote().milestones.clear();
    assert!(pair.pass().unwrap().contains("was deleted"));
    let mission = pair.rig.mission(id);
    assert!(mission.linear.is_none() && !mission.sync_to_linear);
    assert_eq!(pair.pass(), None);
    assert_eq!(pair.linear.take(), ["states", "issues"]);
}

// AutoMoveTests
#[test]
fn a_card_moved_in_linear_goes_to_the_top_and_keeps_moving_by_itself() {
    let at = |number, state, order| {
        let mut issue = issue(number, &format!("Card {number}"), state);
        issue.sort_order = Some(order);
        issue
    };
    let pair = Pair::live(vec![
        at(1, "s-done", -500.0),
        at(2, "s-prog", -1000.0),
        at(3, "s-prog", 50.0),
    ]);
    pair.pass();
    let one = pair.card(1);
    pair.rig
        .set_agent(one, agent("t-1", AgentStatus::Completed));
    let mut moved = at(1, "s-prog", 9999.0);
    moved.updated_at = Some(T0 + Span::hours(1));
    pair.linear.remote().issues[0] = moved;
    pair.pass();
    let titles = pair.rig.titles(pair.board, InProgress);
    assert_eq!(titles, ["Card 1", "Card 2", "Card 3"]);
    assert!(pair.rig.card(one).moves_with_agent);
}

/// A card on a board of the user's own that refers to ENG-7, and whoever follows it.
fn referring(is_live: bool) -> (Pair, CardId) {
    let pair = Pair::over(is_live, vec![issue(7, "Fix the export", "s-todo")]);
    let day = pair.rig.personal("Mine");
    pair.rig.run(crate::command::BoardCommand::AddDueIssues {
        board: day,
        issues: vec![detail(7, "Fix the export")],
        chosen: true,
    });
    let card = pair.rig.view().cards_on(day).next().unwrap().id;
    pair.syncer.tick();
    (pair, card)
}

fn finish(pair: &Pair, card: CardId) {
    let done = pair.rig.column(pair.rig.card(card).board_id, Done);
    pair.rig.go(card, MoveTo::Column(done), By::User);
}

#[test]
fn an_issue_follows_the_card_that_refers_to_it() {
    let (pair, card) = referring(true);
    finish(&pair, card);
    pair.syncer.tick();
    assert_eq!(pair.hands.take(), ["move i7 to s-done"]);
    assert_eq!(pair.linear.remote().issues[0].state.as_str(), "s-done");
    assert!(pair.log("sync.log").contains("i7: Linear state → Done"));
}

#[test]
fn a_move_that_panics_takes_no_other_with_it() {
    let (pair, card) = referring(true);
    finish(&pair, card);
    let todo = pair.rig.column(pair.rig.card(card).board_id, Todo);
    pair.rig.go(card, MoveTo::Column(todo), By::User);
    pair.hands.bug.plant("move i7 to s-done");
    on_a_pool(|| pair.syncer.tick());
    assert_eq!(pair.hands.take(), ["move i7 to s-todo"]);
}

#[test]
fn a_dry_run_moves_no_issue() {
    let (pair, card) = referring(false);
    finish(&pair, card);
    pair.syncer.tick();
    let acts = pair.out.entries();
    assert_eq!(
        acts.last().unwrap().act.to_string(),
        "move i7 to Done in Linear"
    );
    assert_eq!(pair.linear.remote().issues[0].state.as_str(), "s-todo");
}

// The board of the day

impl Pair {
    fn due_today(&self) -> DueToday {
        DueToday::new(
            self.rig.engine.clone(),
            self.out.clone(),
            self.linear.asked(),
        )
    }

    fn wants_it_daily(&self, instructions: &str) {
        let mut settings = self.rig.engine.settings().due_today.clone();
        settings.auto = true;
        instructions.clone_into(&mut settings.instructions);
        let settings = SettingsCommand::DueToday(Box::new(settings));
        self.rig.run(settings);
    }
}

fn is_made(pair: &Pair) -> bool {
    let view = pair.rig.view();
    view.workspace()
        .boards
        .iter()
        .any(|b| b.due_today.is_some())
}

#[test]
fn the_days_board_is_made_only_if_wanted_and_then_topped_up() {
    let pair = Pair::live(vec![]);
    pair.linear.remote().due = vec![detail(1, "Fix the export")];
    let due = pair.due_today();
    let later = |seconds| {
        pair.rig.fakes.clock.advance(Span::seconds(seconds));
        due.tick();
    };
    later(20);
    assert!(!is_made(&pair) && pair.linear.take().is_empty());
    pair.wants_it_daily("");
    later(500);
    assert!(!is_made(&pair));
    later(100);
    assert!(is_made(&pair));
    assert_eq!(
        due.report().outcome.unwrap(),
        "Built Due Fri, Dec 10 with 1 tickets.".replace("Fri, Dec 10", &day_name(&pair))
    );

    pair.linear.remote().due.push(detail(2, "Snow"));
    later(600);
    assert_eq!(due.report().outcome.unwrap(), "Added 1 new tickets.");
    pair.linear.remote().error = Some(LinearError::Unavailable(502));
    later(600);
    assert_eq!(due.report().error.unwrap(), "Linear returned HTTP 502.");
}

fn day_name(pair: &Pair) -> String {
    let now = pair.rig.engine.now();
    let day = clawban_integrations::linear::dates::Day::of(now, &*pair.rig.engine.ports().zone);
    day.short()
}

#[test]
fn a_new_days_board_with_instructions_gets_a_captain_through_the_gate() {
    let pair = Pair::over(false, vec![]);
    pair.wants_it_daily("Fix the small ones first");
    let misc = pair.rig.personal("Misc");
    pair.rig.use_t3(misc);
    pair.linear.remote().due = vec![detail(1, "Fix the export")];
    let due = pair.due_today();
    let made = due.run(Ask::default()).unwrap();
    assert!(made.wants_captain);
    due.run(Ask::default()).unwrap();
    let acts = pair.out.entries();
    let captains = acts
        .iter()
        .filter(|e| matches!(e.act, crate::outbound::Act::StartCoordinator { .. }));
    assert_eq!(captains.count(), 1);
    assert_eq!(pair.hands.take(), [""; 0]);
}

// BoardCreationAndPRLabelsRexTests

#[test]
fn a_new_days_board_takes_over_a_rex_workspace_and_its_models() {
    let pair = Pair::live(vec![]);
    let misc = pair.rig.personal("Misc");
    let choice = |cli: &str, model: &str| format!(r#"{{"cli":"{cli}","model":"{model}"}}"#);
    let (captain, minion) = (choice("claude", "opus"), choice("codex", "gpt"));
    let rex = format!(
        r#"{{"repoPath":"/nowhere/repo","repoTitle":"repo","models":{{"captain":{captain},"minion":{minion}}}}}"#
    );
    let rex = Some(serde_json::from_str(&rex).unwrap());
    let edit = BoardCommand::Edit(misc, BoardField::Rex(rex));
    pair.rig.run(edit);
    pair.linear.remote().due = vec![detail(1, "Fix the export")];
    let agent: RexCliChoice = serde_json::from_str(&choice("agy", "gemini")).unwrap();
    let ask = Ask {
        rex_models: ByRole {
            agent: Some(agent.clone()),
            ..ByRole::default()
        },
        ..Ask::default()
    };
    let made = pair.due_today().run(ask).unwrap();
    let rex = pair.rig.board(made.board).rex.unwrap();
    assert_eq!(rex.repo_path, "/nowhere/repo");
    let models = rex.models.unwrap();
    assert_eq!(models.captain.unwrap().model.unwrap(), "opus");
    assert_eq!(models.minion.unwrap().model.unwrap(), "gpt");
    assert_eq!(models.agent, Some(agent));
}

#[test]
fn deleted_tickets_are_offered_again_and_no_linear_is_said() {
    let pair = Pair::live(vec![]);
    pair.linear.remote().due = vec![detail(1, "Fix the export"), detail(2, "Snow")];
    let due = pair.due_today();
    let made = due.run(Ask::default()).unwrap();
    pair.rig.run(CardCommand::Delete(made.added[0]));
    let missing = due.missing(made.board).unwrap();
    assert_eq!(missing.len(), 1);
    assert!(missing[0].was_removed);

    let nowhere = DueToday::new(pair.rig.engine.clone(), pair.out.clone(), Arc::new(|| None));
    let refused = nowhere.run(Ask::default()).unwrap_err();
    assert!(matches!(refused, DueTodayFailed::NotConnected));
    assert!(!nowhere.is_building());
}

/// What New Session does for a prompt that names ENG-7.
#[test]
fn a_session_linked_to_a_ticket_never_makes_a_second_one() {
    let pair = Pair::live(vec![]);
    pair.pass();
    let session = |ticket| {
        let task = QuickTask {
            board: pair.board,
            prompt: "Fix ENG-7".to_owned(),
            works_in: WorksIn::Rex(RexWorkspace::new("/tmp/trailhead")),
            options: SessionOptions {
                create_ticket: Some(ticket),
                ..SessionOptions::default()
            },
            hands_off: true,
        };
        let task = SessionCommand::QuickTask(Box::new(task));
        pair.rig.run(task).made.card().unwrap()
    };
    let card = session(false);
    // The agent takes its time to start, and the card is linked after that.
    pair.linear.take();
    pair.pass();
    assert!(!has(&pair.linear.take(), "create Fix ENG-7"));
    pair.linear
        .remote()
        .issues
        .push(issue(7, "Offline", "s-prog"));
    let mut ticket = detail(7, "Offline");
    ticket.project = Some("p".into());
    pair.rig.run(CardCommand::LinkIssue {
        card,
        issue: Box::new(ticket),
        use_ticket_title: true,
        board: None,
    });
    assert_eq!(pair.pass(), None);
    assert_eq!(pair.pass(), None);
    assert_eq!(pair.linear.remote().issues.len(), 1);
    assert_eq!(pair.card(7), card);
    assert_eq!(pair.rig.view().cards_on(pair.board).count(), 1);

    // Without the link a session of the kind that makes one does.
    session(true);
    pair.pass();
    assert!(has(&pair.linear.take(), "create Fix ENG-7"));
}

#[test]
fn a_days_board_that_panics_can_be_asked_for_again() {
    let pair = Pair::live(vec![]);
    pair.linear.remote().due = vec![detail(1, "Fix the export")];
    let due = pair.due_today();
    pair.linear.bug.plant("due");
    let mut asked = None;
    on_a_pool(|| asked = Some(due.run(Ask::default())));
    assert!(!due.is_building());
    assert!(matches!(asked, Some(Err(DueTodayFailed::Broke))));
    assert_eq!(due.report().error.as_deref(), Some(PANICKED));
    assert!(due.run(Ask::default()).is_ok());
    assert_eq!(due.report().error, None);
}

#[test]
fn a_days_board_that_panics_by_itself_is_tried_again_at_its_next_time() {
    let pair = Pair::live(vec![]);
    pair.linear.remote().due = vec![detail(1, "Fix the export")];
    pair.wants_it_daily("");
    let due = pair.due_today();
    let after = |seconds| {
        pair.rig.fakes.clock.advance(Span::seconds(seconds));
        on_a_pool(|| due.tick());
    };
    pair.linear.bug.plant("due");
    after(20);
    assert!(!is_made(&pair) && !due.is_building());
    after(599);
    assert!(!is_made(&pair), "not at once");
    after(1);
    assert!(is_made(&pair));
}
