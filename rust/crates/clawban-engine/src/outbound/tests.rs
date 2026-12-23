use std::fs::{self, File};
use std::path::Path;
use std::sync::Arc;

use clawban_domain::agent_runtime::{RexCli, SendRequest, StartIn, StartRequest};
use clawban_domain::board::column::LinearStateKind;
use clawban_domain::card::agent::{AgentStatus, RequestKind};
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::pr::ids::PrId;
use clawban_domain::secrets::Redacted;
use clawban_integrations::linear::sync::Plan;
use clawban_integrations::process::{FakeRunner, Output, Tool};
use clawban_integrations::rex::hooks::{ConfigFiles, HookInstaller};
use clawban_integrations::t3::command::{Command, ProviderSessionId, RunId};
use clawban_integrations::t3::db::queue::Push;
use clawban_integrations::t3::models::ModelSelection;
use clawban_integrations::t3::requests::{Form, SecretPrompt};
use rustix::fs::{FlockOperation, flock};

use super::fakes::{FakeApp, FakeHands};
use super::live::{InstalledApp, LiveRefused, Origin, Permit, ShippedApp};
use super::*;
use crate::ports::fakes::{FakeClis, FakeClock};
use crate::sync::fakes::FakeLinear;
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
            options: Vec::new(),
        },
        allow_slash_passthrough: false,
    };
    let coordinator = StartCoordinator {
        part: Part::Captain,
        board: &board,
        title: "Captain",
        prompt: "Lead",
        model: None,
        rex: None,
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
        told(out.remove_labels(
            "https://github.com/acme/trailhead/pull/1",
            &["a".to_owned()],
        )),
        told(out.write_linear(&Plan::default())),
        told(out.save_milestone(&milestone())),
        told(out.create_project(&project())),
        told(out.move_issue(&"i-1".into(), &state())),
        told(out.connect_to_t3()),
        told(out.set_rex_hook(&hooks_in(Path::new("/nowhere")), RexCli::Claude, true)),
        told(out.set_tools(&FakeClis::installed(&[]), AgentCli::Codex, true)),
        told(out.set_clove(Path::new("/nowhere"), true)),
        told(out.sweep(Sweep {
            repo: Path::new("/nowhere"),
            picked: &[],
            approve_clove_steps: false,
        })),
        told(out.let_go(&card)),
        told(out.regenerate_title(&"th-1".into())),
        told(out.answer(&"th-1".into(), &secret_request(), &secret("hunter2"))),
        in_thread(out, ThreadAct::Stop),
        in_thread(out, send_now(Push::Steer)),
        in_thread(out, send_now(Push::Interrupt)),
        in_thread(out, push(Push::Steer)),
        in_thread(out, push(Push::Interrupt)),
        in_thread(out, ThreadAct::CancelQueued(RunId::new("run-2"))),
        in_thread(out, set_model()),
        told(out.change_github(&GitHubAct::Comment {
            pr: PrId::parse("acme/trailhead#1").unwrap(),
            body: "Nice".to_owned(),
        })),
    ]
}

fn hooks_in(home: &Path) -> HookInstaller {
    let program = "/Apps/Clawban/clawban-rex-hook";
    HookInstaller::new(ConfigFiles::in_home(home), program, "/data/rex/states")
}

fn milestone() -> MilestoneWrite {
    MilestoneWrite {
        to: MilestonePlace::NewIn("p".into()),
        name: "Offline".to_owned(),
        goal: String::new(),
    }
}

fn project() -> ProjectDraft {
    ProjectDraft {
        name: "Trail maps".to_owned(),
        description: Some("Offline first".to_owned()),
        teams: vec!["t".into()],
    }
}

fn state() -> LinearState {
    LinearState {
        id: "s-done".into(),
        name: "Done".to_owned(),
        kind: LinearStateKind::Completed,
    }
}

fn in_thread(out: &Outbound, act: ThreadAct) -> bool {
    told(out.change_thread(&"th-1".into(), &act, Asker::User))
}

fn send_now(how: Push) -> ThreadAct {
    let message = "Stop that".to_owned();
    ThreadAct::SendNow { message, how }
}

fn push(how: Push) -> ThreadAct {
    let run = RunId::new("run-2");
    ThreadAct::Push { run, how }
}

fn set_model() -> ThreadAct {
    let model = ThreadModel {
        provider: "codex".to_owned(),
        model: "gpt-6".to_owned(),
    };
    ThreadAct::SetModel {
        selection: ModelSelection {
            model,
            options: vec![],
        },
        from: None,
    }
}

fn secret_request() -> PendingRequest {
    PendingRequest {
        id: "item-1".into(),
        kind: RequestKind::Secret,
        title: "Secret: MAP_TOKEN".to_owned(),
        form: Form::Secret(SecretPrompt {
            label: "MAP_TOKEN".to_owned(),
            reason: String::new(),
            placeholder: None,
            url: None,
        }),
    }
}

fn secret(value: &str) -> Response {
    Response::Secret(Some(Redacted::new(value.to_owned())))
}

/// Every way there is to act: each method of `Hands`, and for `change_thread` each [`ThreadAct`].
/// Every [`GitHubAct`] is in `github::tests`.
const WAYS: usize = 30;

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
    assert_eq!(out.summary(), "live, 30 sent");
}

#[test]
fn a_linear_project_is_made_once_with_leave_and_not_in_a_dry_run() {
    let linear = FakeLinear::with(vec![]);
    let hands = FakeHands::shared();
    *hands.linear.lock().unwrap() = Some(linear.clone());
    let clock = Arc::new(FakeClock::at(T0));

    let dry = Outbound::dry_run(clock.clone());
    assert_eq!(dry.create_project(&project()), Ok(Answer::DryRun));
    assert_eq!(linear.take(), [""; 0]);

    let out = hands.live(clock);
    let made = out.create_project(&project()).unwrap().done().unwrap();
    assert_eq!((made.id.as_str(), &made.name[..]), ("p-new", "Trail maps"));
    assert_eq!(
        linear.take(),
        ["create project Trail maps in t: Offline first"]
    );
    for (gate, fate) in [(&dry, Fate::DryRun), (&out, Fate::Done)] {
        let entries = gate.entries();
        assert_eq!((entries.len(), entries[0].fate), (1, fate));
        let says = entries[0].act.to_string();
        assert_eq!(says, "create the Linear project Trail maps");
    }

    linear.remote().refusal = Some("no".to_owned());
    let refused = out.create_project(&project());
    let why = LinearError::Refused("no".to_owned());
    assert_eq!(refused, Err(OutboundError::Failed(why)));
}

#[test]
fn an_answer_is_written_down_without_what_it_says() {
    for out in [
        Outbound::dry_run(Arc::new(FakeClock::at(T0))),
        FakeHands::shared().live(Arc::new(FakeClock::at(T0))),
    ] {
        let _ = out.answer(&"th-1".into(), &secret_request(), &secret("hunter2"));
        let entries = out.entries();
        assert_eq!(entries[0].act.to_string(), "answer item-1 in th-1");
        assert!(!format!("{entries:?}").contains("hunter2"));
    }
}

#[test]
fn what_only_t3_can_do_is_refused_for_a_pane_in_rex() {
    let hands = FakeHands::shared();
    let out = hands.live(Arc::new(FakeClock::at(T0)));
    let refused = out.change_thread(&"rex:block-1".into(), &ThreadAct::Stop, Asker::User);
    assert_eq!(refused, Err(OutboundError::Failed(ThreadError::InRex)));
    assert!(hands.take().is_empty() && out.entries().is_empty());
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
