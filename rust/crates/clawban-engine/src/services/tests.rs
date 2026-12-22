use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use clawban_domain::board::Board;
use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::mission::MissionEvent;
use clawban_domain::mission::phase::MissionAutonomy;
use clawban_domain::pr::PrState;
use clawban_domain::secrets::{Redacted, SecretKey};
use clawban_integrations::github::Client;
use clawban_integrations::poller::CancelToken;
use clawban_integrations::process::{FakeRunner, ProcessError, Tool};
use clawban_integrations::rex::audit::AuditLog;
use clawban_integrations::rex::redact::Redactor;
use clawban_integrations::rex::telemetry::RexEvent;
use clawban_store::lock::LockedRoot;
use clawban_store::paths::DataRoot;
use clawban_store::secrets::SecretFile;
use clawban_store::seed::Seed;
use clawban_store::settings::Saved;
use clawban_store::settings::ui_state::UiState;
use clawban_store::store::Store;
use clawban_store::workspace::file::{self, SaveError};
use clawban_store::workspace::{Origin, Workspace};

use super::*;
use crate::command::{PanelEdit, SettingsCommand, UiCommand};
use crate::monitor::eyes::Eyes;
use crate::monitor::fakes::{FakeEyes, with_pulls};
use crate::outbound::fakes::{FakeApp, FakeHands};
use crate::outbound::live::ShippedApp;
use crate::outbound::{Fate, Hands};
use crate::ports::fakes::Fakes;
use crate::ports::{Outside, Ports};
use crate::testing::{Rig, T0, pr};

/// Waits for what another thread does, however long a busy machine makes that take.
fn wait_until(mut is_so: impl FnMut() -> bool) {
    while !is_so() {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// An outside of fakes.
#[derive(Default)]
pub(crate) struct World {
    eyes: Arc<FakeEyes>,
    hands: Arc<FakeHands>,
    app: Arc<FakeApp>,
    /// How often somebody asked for the hands.
    handed_out: AtomicUsize,
    is_listening: AtomicBool,
    /// Listening to Rex panics.
    is_broken: AtomicBool,
}

impl Outside for World {
    fn eyes(&self, _: &Engine) -> Arc<dyn Eyes> {
        self.eyes.clone()
    }

    fn hands(&self, _: &Engine) -> Arc<dyn Hands> {
        self.handed_out.fetch_add(1, Ordering::SeqCst);
        self.hands.clone()
    }

    fn shipped(&self) -> Arc<dyn ShippedApp> {
        self.app.clone()
    }

    fn audit(&self) -> Arc<AuditLog> {
        let clock = Fakes::at(T0).clock;
        Arc::new(AuditLog::new("/nowhere/audit.log", clock))
    }

    fn redactor(&self) -> Arc<Redactor> {
        Arc::default()
    }

    fn build(&self) -> String {
        "1".to_owned()
    }

    fn listen_to_rex(&self, cancel: &CancelToken, _: &mut dyn FnMut(&RexEvent)) {
        assert!(!self.is_broken.load(Ordering::SeqCst), "Rex is broken");
        self.is_listening.store(true, Ordering::SeqCst);
        while !cancel.is_cancelled() {
            std::thread::sleep(Duration::from_millis(5));
        }
        self.is_listening.store(false, Ordering::SeqCst);
    }

    fn github(&self) -> Arc<Client> {
        let nothing = FakeRunner::always(Err(ProcessError::NotInstalled(Tool::Gh)));
        Arc::new(Client::new(Arc::new(nothing), Fakes::at(T0).clock))
    }
}

/// A card in review whose pull request has just been merged. It belongs in Done, and its thread is to be settled then.
fn merged() -> (Rig, Arc<World>, CardId) {
    let world = Arc::new(World::default());
    let rig = Rig::with_outside(world.clone());
    let board = rig.project("Work");
    rig.use_t3(board);
    let agent = with_pulls("t-1", AgentStatus::Completed, &[pr(1, PrState::Open)]);
    let card = rig.add_agent(board, ColumnRole::Review, agent);
    world.eyes.pulls("t-1", &[pr(1, PrState::Merged)]);
    (rig, world, card)
}

const LIVE: Config = Config { live: true };

#[test]
fn a_dry_run_keeps_the_board_current_and_only_writes_down_what_it_would_do() {
    let (rig, world, card) = merged();
    let services = start(&rig.engine, Config::default()).unwrap();
    let desk = rig.engine.services().unwrap();
    wait_until(|| desk.tools.out.tally().withheld > 0);
    services.stop();

    assert_eq!(rig.role(card), ColumnRole::Done);
    let entries = desk.tools.out.entries();
    assert_eq!(entries[0].act.to_string(), "settle t-1");
    assert!(entries.iter().all(|entry| entry.fate == Fate::DryRun));
    assert_eq!(world.hands.take(), [""; 0]);
    let handed_out = world.handed_out.load(Ordering::SeqCst);
    assert_eq!(handed_out, 0, "a dry run has nothing to act with");
}

#[test]
fn live_services_act() {
    let (rig, world, _) = merged();
    let services = start(&rig.engine, LIVE).unwrap();
    assert!(services.config().live);
    wait_until(|| world.hands.take().contains(&"settle t-1".to_owned()));
    services.stop();
}

#[test]
fn live_is_refused_for_imported_boards_beside_the_installed_app() {
    let (rig, world, card) = merged();
    rig.put(|work| work.origin = Origin::ImportedFromReal);
    *world.app.has_lock.lock().unwrap() = true;
    let refused = start(&rig.engine, LIVE).unwrap_err();
    assert!(matches!(
        refused,
        StartServicesError::Refused(LiveRefused::DataInUse)
    ));
    assert!(rig.engine.services().is_none());
    assert_eq!(rig.role(card), ColumnRole::Review, "nothing has started");
    assert_eq!(world.handed_out.load(Ordering::SeqCst), 0);

    // A dry run is no danger to the other app.
    start(&rig.engine, Config::default()).unwrap().stop();
}

#[test]
fn everybody_gets_the_one_set_for_as_long_as_it_runs() {
    let (rig, _, _) = merged();
    assert!(rig.engine.services().is_none());
    let services = start(&rig.engine, Config::default()).unwrap();
    let desk = rig.engine.services().unwrap();
    assert!(Arc::ptr_eq(&desk, &rig.engine.services().unwrap()));
    let second = start(&rig.engine, Config::default()).unwrap_err();
    assert!(matches!(second, StartServicesError::Running));
    services.stop();
    assert!(
        rig.engine.services().is_none(),
        "even while somebody has it"
    );
    start(&rig.engine, Config::default()).unwrap().stop();
}

#[test]
fn many_at_once_start_one_set() {
    let (rig, world, _) = merged();
    let everybody = std::sync::Barrier::new(100);
    let started: Vec<_> = std::thread::scope(|scope| {
        let start = || {
            everybody.wait();
            start(&rig.engine, LIVE)
        };
        let threads: Vec<_> = (0..100).map(|_| scope.spawn(start)).collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let is_refused = |one: &&Result<Services, _>| matches!(one, Err(StartServicesError::Running));
    assert_eq!(started.iter().filter(is_refused).count(), 99);
    assert_eq!(world.handed_out.load(Ordering::SeqCst), 1);
    drop(started);
    start(&rig.engine, LIVE).unwrap().stop();
}

#[test]
fn one_set_runs_without_an_outside_too() {
    let rig = Rig::new();
    let services = start(&rig.engine, LIVE).unwrap();
    let second = start(&rig.engine, LIVE).unwrap_err();
    assert!(matches!(second, StartServicesError::Running));
    services.stop();
    start(&rig.engine, LIVE).unwrap().stop();
}

#[test]
fn a_service_that_keeps_panicking_is_among_the_troubles_and_the_others_go_on() {
    let (rig, world, card) = merged();
    world.is_broken.store(true, Ordering::SeqCst);
    let mut rex = rig.engine.settings().rex.clone();
    rex.enabled = true;
    rig.run(SettingsCommand::Rex(Box::new(rex)));
    let services = start(&rig.engine, Config::default()).unwrap();
    let desk = rig.engine.services().unwrap();
    while desk.troubles().is_empty() {
        std::thread::yield_now();
    }
    let troubles = desk.troubles();
    assert!(
        troubles.len() == 1 && troubles[0].contains("\"rex\" service"),
        "{troubles:?}"
    );
    // The others still do what comes up.
    let agent = with_pulls("t-2", AgentStatus::Completed, &[pr(2, PrState::Open)]);
    let board = rig.engine.view().card(card).unwrap().board_id;
    world.eyes.pulls("t-2", &[pr(2, PrState::Merged)]);
    let later = rig.add_agent(board, ColumnRole::Review, agent);
    while rig.role(later) != ColumnRole::Done {
        std::thread::yield_now();
    }
    services.stop();
}

#[test]
fn without_an_outside_there_is_nothing_to_act_with() {
    let rig = Rig::new();
    let services = start(&rig.engine, LIVE).unwrap();
    assert!(rig.engine.services().is_none());
    services.stop();
}

#[test]
fn rex_is_listened_to_while_it_is_turned_on() {
    let world = Arc::new(World::default());
    let rig = Rig::with_outside(world.clone());
    let turn = |on| {
        let mut rex = rig.engine.settings().rex.clone();
        rex.enabled = on;
        rig.run(SettingsCommand::Rex(Box::new(rex)));
    };
    let is_listening = || world.is_listening.load(Ordering::SeqCst);
    turn(true);
    let services = start(&rig.engine, Config::default()).unwrap();
    wait_until(is_listening);
    turn(false);
    wait_until(|| !is_listening());
    turn(true);
    wait_until(is_listening);
    services.stop();
    assert!(!is_listening(), "stopping doesn't wait for Rex");
}

#[test]
fn what_a_mission_leaves_to_do_is_done_by_itself() {
    let world = Arc::new(World::default());
    let rig = Rig::with_outside(world.clone());
    let board = rig.project("Work");
    rig.use_t3(board);
    rig.set_captain(board, "captain-1");
    let mission = rig.propose(board, "Offline mode");
    let services = start(&rig.engine, Config { live: true }).unwrap();
    let autonomy = MissionAutonomy::PauseEachStage;
    rig.step(board, mission, MissionEvent::PlanningStarted { autonomy });
    wait_until(|| world.hands.sent.lock().unwrap().len() == 2);
    assert!(rig.mission(mission).live_mate().is_some());
    services.stop();
}

#[test]
fn a_broken_outbox_is_among_the_troubles() {
    let world = Arc::new(World::default());
    let rig = Rig::with_outside(world);
    let file = crate::outbox::file::path(&rig.root());
    std::fs::write(&file, "{").unwrap();
    let services = start(&rig.engine, Config::default()).unwrap();
    let desk = rig.engine.services().unwrap();
    let troubles = desk.troubles();
    assert!(
        troubles.len() == 1 && troubles[0].contains("outbox.json"),
        "{troubles:?}"
    );
    services.stop();
    assert_eq!(std::fs::read(&file).unwrap(), b"{");
}

#[test]
fn boards_whose_saving_panics_are_among_the_troubles_until_they_are_saved() {
    fn save(root: &DataRoot, workspace: &Workspace) -> Result<(), SaveError> {
        assert!(workspace.boards.len() != 1, "one board");
        file::save(root, workspace)
    }
    let dir = tempfile::tempdir().unwrap();
    let root = DataRoot::new(dir.path().to_owned()).unwrap();
    let mut fakes = Fakes::at(T0);
    fakes.outside = Some(Arc::new(World::default()));
    let locked = LockedRoot::acquire(root.clone()).unwrap();
    let (store, _) = Store::open_with(locked, &*fakes.clock, Duration::ZERO, save).unwrap();
    let engine = Engine::with_seed(store, fakes.ports(), Seed::fixed([9; 16])).unwrap();
    let services = start(&engine, Config::default()).unwrap();
    let desk = engine.services().unwrap();
    assert!(desk.troubles().is_empty());
    let add = |id: u8, name: &str| {
        let mut work = Workspace::clone(engine.view().workspace());
        let id = BoardId::from_bytes([id; 16]);
        work.boards.push(Board::new(id, name, vec![], T0));
        engine.put_workspace(work);
    };

    add(1, "Work");
    wait_until(|| !desk.troubles().is_empty());
    let troubles = desk.troubles();
    assert!(
        troubles.len() == 1 && troubles[0].contains("\"store\" service failed"),
        "{troubles:?}"
    );
    let log = std::fs::read_to_string(root.path().join("logs/services.log")).unwrap();
    assert!(
        log.contains("store panicked and goes on: one board"),
        "{log}"
    );
    assert!(engine.save_now().is_err());

    add(2, "Garden");
    wait_until(|| desk.troubles().is_empty());
    assert!(root.workspace().exists());
    services.stop();
}

#[test]
fn keys_that_cant_be_read_are_among_the_troubles_and_stay_as_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let root = DataRoot::new(dir.path().to_owned()).unwrap();
    let fakes = Fakes::at(T0);
    let ports = Ports {
        secrets: Arc::new(SecretFile::new(&root)),
        outside: Some(Arc::new(World::default())),
        ..fakes.ports()
    };
    let locked = LockedRoot::acquire(root.clone()).unwrap();
    let (store, _) = Store::open(locked, &*fakes.clock).unwrap();
    let engine = Engine::with_seed(store, ports, Seed::fixed([9; 16])).unwrap();
    let broken = r#"{"linear-api-key": "sample-key""#;
    std::fs::write(root.secrets(), broken).unwrap();

    let services = start(&engine, Config::default()).unwrap();
    let troubles = engine.services().unwrap().troubles();
    assert!(
        troubles.len() == 1 && troubles[0].contains("secrets.json"),
        "{troubles:?}"
    );
    assert!(!troubles[0].contains("sample-key"));
    let key = Redacted::new("another".to_owned());
    let secrets = &engine.ports().secrets;
    assert!(secrets.save(SecretKey::GrafanaToken, Some(&key)).is_err());
    services.stop();
    assert_eq!(std::fs::read_to_string(root.secrets()).unwrap(), broken);
}

// The settings and the view state

fn drag(rig: &Rig, board: BoardId, width: f64) {
    let edit = PanelEdit::Width(width);
    rig.run(UiCommand::Panel { board, edit });
}

/// What a second launch would find.
fn saved(rig: &Rig) -> UiState {
    Saved::load(&rig.root(), rig.engine.now()).unwrap().value
}

#[test]
fn the_view_state_is_saved_a_moment_after_it_changed() {
    let rig = Rig::new();
    let board = rig.personal("One");
    let services = start(&rig.engine, Config::default()).unwrap();
    assert!(
        !services.config().live,
        "nothing outside is touched unless asked"
    );
    for width in [400.0, 500.0, 520.0] {
        drag(&rig, board, width);
    }
    wait_until(|| saved(&rig) == *rig.engine.ui_state());
    services.stop();
}

#[test]
fn stopping_saves_what_is_left() {
    let rig = Rig::new();
    let board = rig.personal("One");
    let services = start(&rig.engine, Config::default()).unwrap();
    drag(&rig, board, 520.0);
    services.stop();
    assert_eq!(saved(&rig), *rig.engine.ui_state());
    // The engine goes on without them.
    drag(&rig, board, 480.0);
}
