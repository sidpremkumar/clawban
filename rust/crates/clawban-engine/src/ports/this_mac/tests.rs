//! The clients are made here and asked nothing: no test in this file starts a program or reads the user's files.

use clawban_domain::agent_runtime::{RexAgentRef, RexCli, WorktreeKind};
use clawban_domain::board::canvas::CanvasQuery;
use clawban_domain::ids::{AgentId, BoardId, CardId, RexSessionId};
use clawban_integrations::github::labels::{LabelError, LabelSource};
use clawban_integrations::http::images::ImageError;
use clawban_integrations::http::{HttpError, Request, Response};
use clawban_integrations::process::{FakeRunner, Output};
use clawban_integrations::rex::audit::Entry;
use clawban_integrations::rex::runtime::{PaneRole, PaneTokens, TokenOwner};
use clawban_integrations::t3::cli::Cli;
use clawban_integrations::t3::db::sample::{Layout, SampleHome};
use clawban_integrations::t3::requests::Form;
use clawban_store::lock::LockedRoot;
use clawban_store::secrets::SecretFile;
use clawban_store::seed::Seed;
use clawban_store::store::Store;
use tempfile::TempDir;

use super::*;
use crate::command::{
    BoardCommand, BoardDraft, ColumnsDraft, RexSession, SessionCommand, SessionOptions,
    SettingsCommand,
};
use crate::outbound::fakes::FakeApp;
use crate::ports::fakes::{FakeSecrets, Fakes};
use crate::ports::{Lookups, PictureError, Ports};
use crate::services::tests::World;
use crate::services::{self, Config, Services};
use crate::testing::{Rig, T0};
use crate::tokens::Bearer;

/// One launch of the app on the data in `dir`.
struct Launch {
    engine: Engine,
    mac: Arc<ThisMac>,
}

fn launch(dir: &TempDir, seed: u8) -> Launch {
    let root = DataRoot::new(dir.path().to_owned()).unwrap();
    let fakes = Fakes::at(T0);
    let secrets: Arc<dyn Secrets> = Arc::new(SecretFile::new(&root));
    let redactor = ThisMac::redactor_for(secrets.clone());
    let seed = Seed::fixed([seed; 16]);
    let tokens = Tokens::open(&root, seed, redactor.clone(), fakes.clock.clone()).unwrap();
    let tokens = Arc::new(tokens);
    let mac = Arc::new(ThisMac::new(ThisMacParts {
        root: root.clone(),
        runner: Arc::new(SystemRunner::new()),
        clock: fakes.clock.clone(),
        secrets: secrets.clone(),
        tokens: tokens.clone(),
        redactor,
        show_rex: Arc::new(|| {}),
        shipped: Arc::new(FakeApp::default()),
        build: "1".to_owned(),
    }));
    let ports = Ports {
        secrets,
        tokens: Some(tokens),
        ..fakes.ports()
    };
    let locked = LockedRoot::acquire(root).unwrap();
    let (store, _) = Store::open(locked, &*fakes.clock).unwrap();
    let engine = Engine::with_seed(store, ports, Seed::fixed([9; 16])).unwrap();
    Launch { engine, mac }
}

#[test]
fn tokens_for_t3_and_for_a_pane_are_still_good_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let owner = TokenOwner {
        role: PaneRole::Captain,
        board: BoardId::from_bytes([1; 16]),
        card: None,
        agent: "cb_1".into(),
    };
    let pane = {
        let first = launch(&dir, 1);
        let secret = Redacted::new("sample-t3-token".to_owned());
        first.mac.t3.tokens.save(&secret).unwrap();
        let tokens = first.engine.tokens().unwrap();
        let file = tokens.issue(&owner).unwrap();
        tokens.activate(&owner.agent, &"block:1".into()).unwrap();
        std::fs::read_to_string(file).unwrap()
    };

    let second = launch(&dir, 2);
    let t3 = second.mac.t3.tokens.load().unwrap();
    assert_eq!(t3.expose(), "sample-t3-token");
    let tokens = second.engine.tokens().unwrap();
    assert!(
        Arc::ptr_eq(&tokens, &second.mac.parts.tokens),
        "one store for everybody"
    );
    let block = "block:1".into();
    assert_eq!(tokens.whose(&pane), Bearer::Pane { owner, block });
}

#[test]
fn deleting_a_board_ends_the_tokens_of_everybody_on_it() {
    let dir = tempfile::tempdir().unwrap();
    let launched = launch(&dir, 1);
    let engine = &launched.engine;
    let board = |name: &str| {
        let draft = BoardDraft {
            name: name.to_owned(),
            columns: ColumnsDraft::Personal,
            fields: vec![],
        };
        let made = engine.apply(BoardCommand::Create(Box::new(draft)));
        made.unwrap().made.board().unwrap()
    };
    let (gone, kept) = (board("Gone"), board("Kept"));
    let tokens = engine.tokens().unwrap();
    let issue = |board, role, card, agent: &str| {
        let agent = AgentId::new(agent);
        let owner = TokenOwner {
            role,
            board,
            card,
            agent: agent.clone(),
        };
        let file = tokens.issue(&owner).unwrap();
        let block = format!("block:{agent}");
        tokens.activate(&agent, &block.as_str().into()).unwrap();
        let token = std::fs::read_to_string(&file).unwrap();
        (file, token)
    };
    let card = Some(CardId::from_bytes([2; 16]));
    let ended = [
        issue(gone, PaneRole::Captain, None, "cb_1"),
        issue(gone, PaneRole::Minion, None, "cb_2"),
        issue(gone, PaneRole::Card, card, "cb_3"),
    ];
    let (_, other) = issue(kept, PaneRole::Captain, None, "cb_4");

    let refused = [BoardCommand::Delete(gone), BoardCommand::Delete(gone)];
    assert!(engine.apply_all(refused.map(Into::into)).is_err());
    assert!(matches!(tokens.whose(&ended[0].1), Bearer::Pane { .. }));

    engine.apply(BoardCommand::Delete(gone)).unwrap();
    for (file, token) in &ended {
        assert_eq!(tokens.whose(token), Bearer::Nobody);
        assert!(!file.exists());
    }
    assert!(matches!(tokens.whose(&other), Bearer::Pane { .. }));
}

#[test]
fn rex_writes_to_the_log_that_others_are_given() {
    let dir = tempfile::tempdir().unwrap();
    let mac = launch(&dir, 1).mac;
    let audit = mac.audit();
    assert!(Arc::ptr_eq(&audit, &mac.audit));
    drop(audit);
    assert_eq!(Arc::strong_count(&mac.audit), 2, "this Mac's and Rex's");

    mac.audit().record(Entry::new("spawn"));
    assert!(AuditLog::file_in(dir.path()).exists());
    assert!(!dir.path().join("rex/audit.log").exists());
}

#[test]
fn whoever_reads_github_waits_for_the_same_rate_limit() {
    let dir = tempfile::tempdir().unwrap();
    let mac = launch(&dir, 1).mac;
    assert!(Arc::ptr_eq(&mac.github(), &mac.github));
}

#[test]
fn the_hook_writes_into_the_data_folder_where_the_telemetry_reads() {
    let dir = tempfile::tempdir().unwrap();
    let mac = launch(&dir, 1).mac;
    let states = Telemetry::states_dir_in(mac.parts.root.path());
    assert!(states.is_absolute() && states.starts_with(dir.path()));
    let read = mac.telemetry.file_of(&"cb_1".into(), &"block:1".into());
    assert_eq!(read.parent(), Some(states.as_path()));
    let hooks = mac.hooks("/Applications/Sample.app/clawban-rex-hook");
    for cli in [RexCli::Claude, RexCli::Codex, RexCli::Agy] {
        let command = hooks.command(cli);
        let told = command.split_once(" --state-dir ").unwrap().1;
        assert!(told.contains(states.to_str().unwrap()), "{command}");
    }
}

#[test]
fn rex_goes_by_the_engines_settings_as_they_are_now() {
    let dir = tempfile::tempdir().unwrap();
    let Launch { engine, mac } = launch(&dir, 1);
    let (runtimes, rex) = (mac.chosen(&engine), mac.chosen_rex(&engine));
    assert!(!runtimes().rex_enabled && rex().is_none());

    let mut settings = engine.settings().rex.clone();
    settings.enabled = true;
    settings.default_cli.minion = RexCli::Codex;
    settings.arguments.claude = vec!["--verbose".to_owned()];
    let command = SettingsCommand::Rex(Box::new(settings));
    engine.apply(command).unwrap();
    assert!(runtimes().rex_enabled && rex().is_some());

    assert_eq!(rex_settings(&mac.engine), RexSettings::default());
    mac.serves(&engine);
    let now = rex_settings(&mac.engine);
    assert_eq!(now.minion_cli, RexCli::Codex);
    assert_eq!(now.claude_args, ["--verbose"]);

    drop(engine);
    assert!(rex().is_none(), "it keeps no engine alive");
}

/// Answers nothing, and remembers what it was asked with.
#[derive(Default)]
struct Offline(Mutex<Vec<String>>);

impl HttpClient for Offline {
    fn send(&self, request: &Request) -> Result<Response, HttpError> {
        let mut headers = request.headers.iter();
        let shown = headers.find(|(name, _)| *name == "Authorization").unwrap();
        self.0.lock().unwrap().push(shown.1.expose().clone());
        Err(HttpError::HostNotFound)
    }
}

#[test]
fn linear_is_asked_with_the_sign_in_before_the_key_and_with_a_new_secret_at_once() {
    let (secrets, http) = (Arc::new(FakeSecrets::default()), Arc::<Offline>::default());
    let linear = Linear {
        secrets: secrets.clone(),
        http: http.clone(),
        clock: Fakes::at(T0).clock,
        made: Mutex::default(),
    };
    let asked = || {
        let _ = linear.client().unwrap().viewer_name();
        http.0.lock().unwrap().pop().unwrap()
    };
    assert!(linear.client().is_none());

    secrets.set(SecretKey::LinearApiKey, "key-1");
    assert_eq!(asked(), "key-1");
    let (one, two) = (linear.client().unwrap(), linear.client().unwrap());
    assert!(Arc::ptr_eq(&one, &two), "one client for one secret");
    secrets.set(SecretKey::LinearApiKey, "key-2");
    assert_eq!(asked(), "key-2");

    let sign_in = r#"{"accessToken":"signed-in","clientID":"client-1"}"#;
    secrets.set(SecretKey::LinearOAuthTokens, sign_in);
    assert_eq!(asked(), "Bearer signed-in");
    secrets.save(SecretKey::LinearOAuthTokens, None).unwrap();
    assert_eq!(asked(), "key-2");
}

/// Has `mac` serve an app that is live, on fakes, for as long as the services are kept.
fn go_live(mac: &ThisMac) -> (Rig, Services) {
    let rig = Rig::with_outside(Arc::new(World::default()));
    let services = services::start(&rig.engine, Config { live: true }).unwrap();
    mac.serves(&rig.engine);
    (rig, services)
}

#[test]
fn linear_can_be_read_once_there_is_a_key_live_or_not() {
    let dir = tempfile::tempdir().unwrap();
    let mac: Arc<ThisMac> = launch(&dir, 1).mac;
    let lookups: &dyn Lookups = &*mac;
    assert!(lookups.linear().is_none(), "not connected");
    let key = Redacted::new("sample-key".to_owned());
    let secrets = &mac.parts.secrets;
    secrets.save(SecretKey::LinearApiKey, Some(&key)).unwrap();
    assert!(!mac.is_live());
    assert!(lookups.linear().is_some());
}

#[test]
fn labels_of_a_folder_that_is_gone_are_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let mac: Arc<dyn Lookups> = launch(&dir, 1).mac;
    let gone = dir.path().join("gone");
    let labels = mac.labels(&LabelSource::Folder(gone.clone()), false);
    assert_eq!(labels, Err(LabelError::NoFolder(gone)));
}

#[test]
fn a_picture_is_only_asked_for_by_a_live_app_and_never_on_this_machine_or_its_network() {
    let dir = tempfile::tempdir().unwrap();
    let mac = launch(&dir, 1).mac;
    let addresses = [
        "https://127.0.0.1/icon.png",
        "https://169.254.169.254/latest",
        "https://[::1]/icon.png",
        "http://example.com/icon.png",
        "https://user:pass@example.com/icon.png",
    ];
    for address in addresses {
        let refused = mac.picture(address);
        assert!(matches!(refused, Err(PictureError::DryRun)), "{address}");
    }

    let _live = go_live(&mac);
    for address in addresses {
        let refused = mac.picture(address);
        let refused = matches!(refused, Err(PictureError::Image(ImageError::Download(_))));
        assert!(refused, "{address}");
    }
}

#[test]
fn what_was_said_in_a_thread_comes_without_the_users_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let Launch { engine, mac } = launch(&dir, 1);
    drop(engine);
    let value = Redacted::new("sample-linear-key".to_owned());
    let secrets = &mac.parts.secrets;
    secrets.save(SecretKey::LinearApiKey, Some(&value)).unwrap();
    let said = r#"{"thread": {"status": "idle"},
                   "messages": [{"role": "assistant", "text": "The key is sample-linear-key."}]}"#;
    let t3 = Arc::new(FakeRunner::always(Ok(Output::ok(said))));
    let mut mac = Arc::into_inner(mac).unwrap();
    mac.t3.cli = Cli::new(t3);

    let (state, messages) = mac.t3_conversation(&"t-1".into(), 5).unwrap();
    for text in [&state.last_message.unwrap(), &messages[0].text] {
        assert!(text.starts_with("The key is "), "{text}");
        assert!(!text.contains("sample-linear-key"), "{text}");
    }
}

#[test]
fn what_is_on_a_panes_screen_comes_without_the_users_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let Launch { engine, mac } = launch(&dir, 1);
    drop(engine);
    let value = Redacted::new("sample-linear-key".to_owned());
    let secrets = &mac.parts.secrets;
    secrets.save(SecretKey::LinearApiKey, Some(&value)).unwrap();
    let screen = Output::ok("The key is sample-linear-key.");
    let rex = Arc::new(FakeRunner::always(Ok(screen)));
    let mut mac = Arc::into_inner(mac).unwrap();
    mac.rex_client = RexClient::new(rex, dir.path(), || {});

    let id = "01a2726e-b61e-7e66-9b31-597c4e9d9d77";
    let session = format!("session:{id}").as_str().into();
    let block = format!("block:{id}").as_str().into();
    let text = mac.rex_text(&session, &block).unwrap();
    assert!(text.starts_with("The key is "), "{text}");
    assert!(!text.contains("sample-linear-key"), "{text}");
}

#[test]
fn a_rex_pane_can_be_imported_beside_ones_that_cant_be_read() {
    let dir = tempfile::tempdir().unwrap();
    let Launch { engine, mac } = launch(&dir, 1);
    let id = "01a2726e-b61e-7e66-9b31-597c4e9d9d77";
    let layout = format!(
        r#"{{"session_id":"session:{id}","windows":[
            {{"window_id":7,"blocks":[]}},
            {{"window_id":"window:{id}","blocks":[{{"block_id":7}},{{"block_id":"block:{id}"}}]}}
        ]}}"#
    );
    let rex = Arc::new(FakeRunner::always(Ok(Output::ok(layout))));
    let mut mac = Arc::into_inner(mac).unwrap();
    mac.rex_client = RexClient::new(rex, dir.path(), || {});

    let session = RexSessionId::new(format!("session:{id}"));
    let found = mac.rex_session(&session).unwrap();
    let [window] = &found.windows[..] else {
        panic!("{found:?}")
    };
    let [block] = &window.blocks[..] else {
        panic!("{window:?}")
    };
    let import = RexSession {
        pane: RexAgentRef {
            agent_id: AgentId::new(""),
            session_id: session,
            window_id: window.id.clone(),
            block_id: block.id.clone(),
            cli: RexCli::Claude,
            model: None,
            worktree_kind: WorktreeKind::None,
            pane_count: None,
        },
        title: "Explore".to_owned(),
        repo_path: None,
        board: None,
        options: SessionOptions::default(),
    };
    let made = engine.apply(SessionCommand::ImportRex(Box::new(import)));
    let card = made.unwrap().made.card().unwrap();
    let agent = engine.view().card(card).unwrap().agent.clone().unwrap();
    assert_eq!(agent.rex.unwrap().block_id, block.id);
}

#[test]
fn transcripts_are_read_with_the_one_set_of_clients_and_without_the_users_keys() {
    let dir = tempfile::tempdir().unwrap();
    let mac = launch(&dir, 1).mac;
    let t3 = mac.t3_transcripts().unwrap();
    assert!(Arc::ptr_eq(&t3.database, &mac.t3.database));
    let rex = mac.rex_transcripts().unwrap();
    assert!(Arc::ptr_eq(&rex.telemetry, &mac.telemetry));

    let key = "lin_api_not_a_real_key";
    let value = Redacted::new(key.to_owned());
    let secrets = &mac.parts.secrets;
    secrets.save(SecretKey::LinearApiKey, Some(&value)).unwrap();
    for redactor in [&t3.redactor, &rex.redactor] {
        let read = redactor.redact(&format!("export KEY={key}"));
        assert!(!read.contains(key), "{read}");
    }
}

#[test]
fn what_a_thread_asks_is_read_without_the_users_keys() {
    let dir = tempfile::tempdir().unwrap();
    let sample = SampleHome::build(Layout::Current).unwrap();
    let mut mac = launch(&dir, 1).mac;
    let clock = mac.parts.clock.clone();
    let database = Arc::new(Database::new(sample.database(), clock));
    Arc::get_mut(&mut mac).unwrap().t3.database = database;
    let prompt = || {
        let request = mac.requests(&"thread-cleanup".into()).unwrap().remove(0);
        let Form::Approval(approval) = request.form else {
            panic!("{request:?}")
        };
        (request.title, approval.prompt)
    };
    assert!(prompt().1.contains("old-photos"));
    let key = Redacted::new("old-photos".to_owned());
    let secrets = &mac.parts.secrets;
    secrets.save(SecretKey::LinearApiKey, Some(&key)).unwrap();
    let masked = "rm -rf build/[REDACTED]".to_owned();
    assert_eq!(prompt(), (format!("Approve: {masked}"), masked));
}

#[test]
fn a_grafana_without_an_address_or_a_token_isnt_asked() {
    let dir = tempfile::tempdir().unwrap();
    let Launch { engine, mac } = launch(&dir, 1);
    let not_set_up = || Err(GrafanaError::NotSetUp);
    assert_eq!(mac.grafana_sources(), not_set_up(), "no engine");
    mac.serves(&engine);
    assert_eq!(mac.grafana_sources(), not_set_up(), "no address");
    let query = CanvasQuery {
        datasource: "mimir".to_owned(),
        expr: Some("up".to_owned()),
        sql: None,
        legend: None,
    };
    assert_eq!(mac.grafana_run(&query, "1h"), Err(GrafanaError::NotSetUp));
}
