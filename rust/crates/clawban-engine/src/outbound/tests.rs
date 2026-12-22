use std::fs::{self, File};
use std::sync::Arc;

use clawban_domain::agent_runtime::{SendRequest, StartIn, StartRequest};
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_integrations::linear::sync::Plan;
use clawban_integrations::process::{FakeRunner, Output, Tool};
use clawban_integrations::t3::command::{Command, ProviderSessionId};
use rustix::fs::{FlockOperation, flock};

use super::fakes::{FakeApp, FakeHands};
use super::live::{InstalledApp, LiveRefused, Origin, Permit, ShippedApp};
use super::*;
use crate::ports::fakes::FakeClock;
use crate::testing::{Rig, T0, agent};

fn message(text: &str) -> SendRequest {
    SendRequest {
        message: text.to_owned(),
        automated: true,
    }
}

/// Whether it was handed over.
fn told<T, E>(acted: Acted<T, E>) -> bool {
    !matches!(acted, Ok(Answer::DryRun) | Err(OutboundError::Held(_)))
}

/// Does everything there is to do, and returns whether each was really done.
fn do_everything(out: &Outbound) -> Vec<bool> {
    let rig = Rig::new();
    let board = rig.board(rig.project("Core"));
    let card = agent("th-1", AgentStatus::Completed);
    let captain = CoordinatorThread::new("captain", T0);
    let start = StartRequest {
        card: None,
        board: board.id,
        board_name: board.name.clone(),
        title: Some("Fix it".to_owned()),
        prompt: "Do".to_owned(),
        base_branch: None,
        branch: None,
        use_worktree: true,
        start_in: StartIn::T3 {
            project: "p".into(),
            model: None,
        },
        allow_slash_passthrough: false,
    };
    let coordinator = StartCoordinator {
        part: Part::Captain,
        board: &board,
        title: "Captain",
        prompt: "Lead",
        model: None,
        window: None,
    };
    vec![
        told(out.send(&card, &message("Go on"))),
        told(out.send_to_coordinator(&captain, &message("News"))),
        told(out.settle(&card, &Settle::to(true))),
        told(out.retire(&captain)),
        told(out.start(&start)),
        told(out.start_coordinator(&coordinator)),
        told(out.rename(&"th-1".into(), "New")),
        told(out.restart_session(&"th-1".into())),
        told(out.add_labels(
            "https://github.com/acme/trailhead/pull/1",
            &["a".to_owned()],
        )),
        told(out.write_linear(&Plan::default())),
    ]
}

/// Every way there is to act: `Hands` has as many methods.
const WAYS: usize = 10;

#[test]
fn a_dry_run_reaches_no_runtime_github_or_linear() {
    let out = Outbound::dry_run(Arc::new(FakeClock::at(T0)));
    assert!(!out.is_live());
    assert_eq!(do_everything(&out), [false; WAYS]);
    let entries = out.entries();
    assert_eq!(entries.len(), WAYS, "each is written down");
    assert!(entries.iter().all(|e| e.fate == Fate::DryRun));
    assert_eq!(entries[0].act.to_string(), "send to th-1: Go on");
    assert_eq!(out.summary(), "dry-run, 0 sent");
}

#[test]
fn with_leave_every_act_is_done() {
    let hands = FakeHands::shared();
    let out = hands.live(Arc::new(FakeClock::at(T0)));
    assert_eq!(do_everything(&out), [true; WAYS]);
    assert_eq!(hands.take().len(), WAYS);
    assert_eq!(out.summary(), "live, 10 sent");
}

#[test]
fn live_is_refused_for_imported_boards_while_the_shipped_app_has_its_data_open() {
    let app = Arc::new(FakeApp::default());
    let ask = |origin| Permit::ask(Arc::new(move || origin), Arc::clone(&app) as _).err();
    assert_eq!(ask(Origin::ImportedFromReal), None);

    *app.has_lock.lock().unwrap() = true;
    assert_eq!(ask(Origin::ImportedFromReal), Some(LiveRefused::DataInUse));
    assert_eq!(ask(Origin::Own), None, "its own boards are nobody else's");

    *app.has_lock.lock().unwrap() = false;
    *app.runs.lock().unwrap() = true;
    assert_eq!(ask(Origin::ImportedFromReal), Some(LiveRefused::AppRunning));
}

#[test]
fn acts_are_held_once_the_shipped_app_opens_its_data() {
    let app = Arc::new(FakeApp::default());
    let permit = Permit::ask(
        Arc::new(|| Origin::ImportedFromReal),
        Arc::clone(&app) as Arc<dyn ShippedApp>,
    );
    let hands = FakeHands::shared();
    let out = Outbound::live(
        Arc::clone(&hands) as Arc<dyn Hands>,
        permit.unwrap(),
        Arc::new(FakeClock::at(T0)),
    );
    let card = agent("th-1", AgentStatus::Running);
    assert_eq!(out.send(&card, &message("one")), Ok(Answer::Done(())));

    *app.has_lock.lock().unwrap() = true;
    let held = out.send(&card, &message("two"));
    assert_eq!(held, Err(OutboundError::Held(LiveRefused::DataInUse)));
    assert_eq!(hands.take_sent().len(), 1);
    assert_eq!(
        out.tally(),
        Tally {
            sent: 1,
            withheld: 1
        }
    );
}

fn installed(support: &std::path::Path, answer: Output) -> InstalledApp {
    InstalledApp::new(support, Arc::new(FakeRunner::always(Ok(answer))))
}

#[test]
fn the_shipped_apps_lock_is_seen_and_never_kept() {
    let support = tempfile::tempdir().unwrap();
    let app = installed(support.path(), Output::ok(""));
    assert!(!app.holds_its_lock(), "it was never installed");
    assert_eq!(fs::read_dir(support.path()).unwrap().count(), 0);

    let folder = support.path().join("Clawban");
    fs::create_dir(&folder).unwrap();
    let lock = File::create(folder.join("store.lock")).unwrap();
    assert!(!app.holds_its_lock(), "nobody holds it");

    flock(&lock, FlockOperation::NonBlockingLockExclusive).unwrap();
    assert!(app.holds_its_lock());
    let note = folder.join("store.lock");
    fs::write(&note, format!("{}\n", std::process::id())).unwrap();
    assert!(app.holds_its_lock());
    flock(&lock, FlockOperation::Unlock).unwrap();
    assert!(!app.holds_its_lock());
}

#[test]
fn the_shipped_app_is_told_from_others_by_its_bundle_id() {
    let dir = tempfile::tempdir().unwrap();
    let runs = |id: &str| {
        let contents = dir.path().join("Clawban.app/Contents");
        fs::create_dir_all(contents.join("MacOS")).unwrap();
        fs::write(
            contents.join("Info.plist"),
            format!("<string>{id}</string>"),
        )
        .unwrap();
        let program = contents.join("MacOS/Clawban");
        let answer = Output::ok(format!(
            "p1\nftxt\nn/usr/lib/dyld\nn{}\n",
            program.display()
        ));
        installed(dir.path(), answer).is_running()
    };
    assert!(runs("com.sidpremkumar.clawban"));
    assert!(!runs("com.sidpremkumar.clawban.runedev"));
    assert!(!runs("com.example.other"));
    let answers = |answer| installed(dir.path(), answer).is_running();
    assert!(!answers(Output::failed(1, "")), "no such process");
    assert!(
        answers(Output::failed(1, "lsof: broken")),
        "it can't be told"
    );
}

#[test]
fn it_is_looked_for_by_name() {
    let runner = Arc::new(FakeRunner::always(Ok(Output::ok(""))));
    let app = InstalledApp::new("/nowhere".as_ref(), Arc::clone(&runner) as _);
    assert!(!app.is_running());
    let calls = runner.calls();
    assert_eq!(calls[0].tool, Tool::Lsof);
    assert!(calls[0].args_text().contains(&"Clawban".to_owned()));
}

// RestartSessionsTests

#[test]
fn a_sessions_end_is_asked_for_in_t3s_words() {
    let detach = Command::detach_session("th-1".into(), ProviderSessionId::new("ps-1"));
    assert_eq!(
        serde_json::to_value(&detach).unwrap(),
        serde_json::json!({
            "type": "provider-session.detach",
            "threadId": "th-1",
            "providerSessionId": "ps-1",
            "reason": "client-requested",
        })
    );
}
