use std::os::unix::fs::PermissionsExt as _;

use clawban_store::lock::LockedRoot;
use clawban_store::store::Store;
use tempfile::TempDir;

use super::*;
use crate::engine::Engine;
use crate::events::{Change, Event};
use crate::ports::fakes::Fakes;
use crate::testing::T0;

struct Desk {
    folder: TempDir,
    redactor: Arc<Redactor>,
}

impl Desk {
    fn new() -> Self {
        Self {
            folder: tempfile::tempdir().unwrap(),
            redactor: Arc::default(),
        }
    }

    fn open(&self) -> Result<Tokens, TokenError> {
        let root = DataRoot::new(self.folder.path().to_owned()).unwrap();
        let clock = Fakes::at(T0).clock;
        let redactor = Arc::clone(&self.redactor);
        Tokens::open(&root, Seed::fixed([3; 16]), redactor, clock)
    }

    fn list(&self) -> PathBuf {
        self.folder.path().join("tokens/registry.json")
    }
}

fn owner(agent: &str) -> TokenOwner {
    TokenOwner {
        role: PaneRole::Captain,
        board: BoardId::from_bytes([1; 16]),
        card: None,
        agent: agent.into(),
    }
}

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn t3s_token_is_kept_in_a_file_only_the_user_can_read() {
    let desk = Desk::new();
    let tokens = desk.open().unwrap();
    assert!(tokens.load().is_none());
    let secret = Redacted::new("sample-t3-token-123".to_owned());
    tokens.save(&secret).unwrap();
    let again = desk.open().unwrap();
    assert_eq!(again.load().unwrap().expose(), secret.expose());
    assert_eq!(mode(&again.t3_file()), 0o600);
    assert_eq!(mode(&again.folder), 0o700);
    let shown = desk.redactor.redact("it said sample-t3-token-123");
    assert!(!shown.contains("sample-t3-token-123"));
}

#[test]
fn t3s_token_can_be_forgotten_and_a_restart_finds_none() {
    let desk = Desk::new();
    let tokens = desk.open().unwrap();
    let pane = std::fs::read_to_string(tokens.issue(&owner("cb_1")).unwrap()).unwrap();
    tokens.activate(&"cb_1".into(), &"block:1".into()).unwrap();
    let secret = Redacted::new("sample-t3-token-123".to_owned());
    tokens.save(&secret).unwrap();

    tokens.forget_t3().unwrap();
    assert!(tokens.load().is_none());
    assert!(!tokens.t3_file().exists());
    let shown = desk.redactor.redact("it said sample-t3-token-123");
    assert!(!shown.contains("sample-t3-token-123"), "T3 still takes it");
    tokens.forget_t3().unwrap();

    let again = desk.open().unwrap();
    assert!(again.load().is_none());
    assert!(matches!(again.whose(&pane), Bearer::Pane { .. }));
}

#[test]
fn a_token_for_t3_that_cant_be_read_is_not_forgotten() {
    let desk = Desk::new();
    let tokens = desk.open().unwrap();
    tokens
        .save(&Redacted::new("sample-t3-token-123".to_owned()))
        .unwrap();
    let broken = b"sample-t3-token-123\xff";
    std::fs::write(tokens.t3_file(), broken).unwrap();
    let refused = tokens.forget_t3();
    assert!(matches!(refused, Err(TokenError::NotText(_))));
    assert_eq!(std::fs::read(tokens.t3_file()).unwrap(), broken);
}

#[test]
fn subscribers_hear_when_t3_is_connected_and_disconnected() {
    let desk = Desk::new();
    let tokens = Arc::new(desk.open().unwrap());
    let folder = tempfile::tempdir().unwrap();
    let locked = LockedRoot::acquire(DataRoot::new(folder.path().to_owned()).unwrap()).unwrap();
    let fakes = Fakes::at(T0);
    let (store, _) = Store::open(locked, &*fakes.clock).unwrap();
    let mut ports = fakes.ports();
    ports.tokens = Some(tokens.clone());
    let engine = Engine::new(store, ports).unwrap();
    let events = engine.subscribe();
    let heard = || events.try_iter().collect::<Vec<_>>();
    let changed = [Event::Change(Change::T3ConnectionChanged)];

    tokens
        .save(&Redacted::new("sample-t3-token-123".to_owned()))
        .unwrap();
    assert_eq!(heard(), changed);
    tokens.forget_t3().unwrap();
    assert_eq!(heard(), changed);
    tokens.forget_t3().unwrap();
    assert_eq!(heard(), [], "nothing was left to forget");
}

#[test]
fn a_panes_token_works_from_its_start_until_it_is_revoked() {
    let desk = Desk::new();
    let tokens = desk.open().unwrap();
    let owner = owner("cb_1");
    let file = tokens.issue(&owner).unwrap();
    assert_eq!(mode(&file), 0o600);
    let token = std::fs::read_to_string(&file).unwrap();
    assert_eq!(token.len(), 32);
    assert_eq!(tokens.whose(&token), Bearer::NotYet);
    assert_eq!(tokens.whose("something else"), Bearer::Nobody);

    tokens.activate(&owner.agent, &"block:1".into()).unwrap();
    let pane = Bearer::Pane {
        owner: owner.clone(),
        block: "block:1".into(),
    };
    assert_eq!(tokens.whose(&token), pane);
    assert_eq!(
        desk.open().unwrap().whose(&token),
        pane,
        "after a restart too"
    );
    let list = std::fs::read_to_string(desk.list()).unwrap();
    assert!(!list.contains(&token), "the list holds only hashes");

    tokens.revoke(&[owner.agent]);
    assert_eq!(tokens.whose(&token), Bearer::Nobody);
    assert!(!file.exists());
    assert_eq!(desk.open().unwrap().whose(&token), Bearer::Nobody);
}

#[test]
fn tokens_of_panes_that_never_started_or_are_gone_end() {
    let desk = Desk::new();
    let tokens = desk.open().unwrap();
    let mut made = Vec::new();
    for (agent, block) in [
        ("cb_1", Some("block:1")),
        ("cb_2", Some("block:2")),
        ("cb_3", None),
    ] {
        let file = tokens.issue(&owner(agent)).unwrap();
        if let Some(block) = block {
            tokens.activate(&agent.into(), &block.into()).unwrap();
        }
        made.push(std::fs::read_to_string(file).unwrap());
    }
    let again = desk.open().unwrap();
    assert_eq!(again.whose(&made[2]), Bearer::Nobody);
    again.keep_only(&["block:2".into()]);
    assert_eq!(again.whose(&made[0]), Bearer::Nobody);
    assert!(matches!(again.whose(&made[1]), Bearer::Pane { .. }));
}

#[test]
fn an_id_that_would_leave_the_folder_is_refused() {
    let desk = Desk::new();
    let tokens = desk.open().unwrap();
    assert!(tokens.issue(&owner("cb_../../x")).is_err());
    assert!(tokens.issue(&owner("x")).is_err());
    assert!(tokens.activate(&"cb_9".into(), &"block:1".into()).is_err());
}

#[test]
fn a_broken_list_is_reported_and_left_alone() {
    let desk = Desk::new();
    std::fs::create_dir_all(desk.folder.path().join("tokens")).unwrap();
    std::fs::write(desk.list(), "{oops").unwrap();
    assert!(matches!(desk.open(), Err(TokenError::Broken { .. })));
    assert_eq!(std::fs::read_to_string(desk.list()).unwrap(), "{oops");
}

#[test]
fn a_token_that_cannot_be_read_is_an_error_and_never_replaced() {
    let new = Redacted::new("sample-t3-token-456".to_owned());
    let desk = Desk::new();
    let tokens = desk.open().unwrap();
    tokens.save(&new).unwrap();
    assert!(tokens.troubles().is_empty());
    let file = tokens.t3_file();
    let broken = b"sample-t3-token-123\xff";
    std::fs::write(&file, broken).unwrap();

    for tokens in [tokens, desk.open().unwrap()] {
        assert!(tokens.load().is_none());
        let error = tokens.t3_token().unwrap_err();
        assert!(matches!(&error, TokenError::NotText(path) if *path == file));
        assert!(!format!("{error} {error:?}").contains("sample-t3-token"));
        assert!(matches!(tokens.troubles()[..], [TokenError::NotText(_)]));
        assert_eq!(tokens.save(&new).unwrap_err(), error.to_string());
        assert_eq!(std::fs::read(&file).unwrap(), broken);
    }

    std::fs::remove_file(&file).unwrap();
    let elsewhere = desk.folder.path().join("elsewhere");
    std::fs::write(&elsewhere, "sample-t3-token-123").unwrap();
    std::os::unix::fs::symlink(&elsewhere, &file).unwrap();
    let tokens = desk.open().unwrap();
    assert!(matches!(tokens.t3_token(), Err(TokenError::Read(_))));
    assert!(tokens.save(&new).is_err());
    assert!(file.is_symlink(), "a link stays a link");

    std::fs::remove_file(&file).unwrap();
    tokens.save(&new).unwrap();
    assert_eq!(tokens.load().unwrap().expose(), new.expose());
}

#[test]
fn a_panes_broken_token_is_reported_and_the_others_go_on() {
    let desk = Desk::new();
    let tokens = desk.open().unwrap();
    let mut files = Vec::new();
    for (agent, block) in [("cb_1", "block:1"), ("cb_2", "block:2")] {
        files.push(tokens.issue(&owner(agent)).unwrap());
        tokens.activate(&agent.into(), &block.into()).unwrap();
    }
    let good = std::fs::read_to_string(&files[1]).unwrap();
    std::fs::write(&files[0], b"\xff").unwrap();
    let again = desk.open().unwrap();
    let troubles = again.troubles();
    assert!(matches!(&troubles[..], [TokenError::NotText(path)] if *path == files[0]));
    assert!(matches!(again.whose(&good), Bearer::Pane { .. }));
}

/// Written by the Swift app's `ScopedTokenStore.Record` and its encoder, with sample tokens.
const SWIFTS: &str = include_str!("../../fixtures/swift-registry.json");

#[test]
fn the_agents_the_swift_app_started_keep_their_tokens() {
    let desk = Desk::new();
    let folder = desk.folder.path().join("tokens");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(desk.list(), SWIFTS).unwrap();
    for agent in ["captain", "card", "pending"] {
        let file = folder.join(format!("cb_{agent}.token"));
        std::fs::write(file, format!("sample-{agent}")).unwrap();
    }
    let tokens = desk.open().unwrap();
    let whose = |token: &str| match tokens.whose(token) {
        Bearer::Pane { owner, block } => {
            Some((owner.role, owner.card.is_some(), block.to_string()))
        }
        Bearer::NotYet | Bearer::Nobody => None,
    };
    let captain = (PaneRole::Captain, false, "block-1".to_owned());
    assert_eq!(whose("sample-captain"), Some(captain));
    let card = (PaneRole::Card, true, "block-2".to_owned());
    assert_eq!(whose("sample-card"), Some(card));

    // The one whose pane never started is gone, as in the Swift app. The list is written for that app too: every field
    // it asks for, each of the kind it wants.
    assert_eq!(tokens.whose("sample-pending"), Bearer::Nobody);
    let read = |list: &str| -> Vec<serde_json::Value> {
        serde_json::from_str(&list.to_lowercase()).unwrap()
    };
    let written = read(&std::fs::read_to_string(desk.list()).unwrap());
    let swifts = read(SWIFTS);
    assert_eq!(written.len(), 2);
    for (mut ours, mut theirs) in written.into_iter().zip(swifts) {
        let at = |record: &mut serde_json::Value| {
            let at = record["createdat"].take();
            at.as_f64().expect("a number of seconds")
        };
        assert!((at(&mut ours) - at(&mut theirs)).abs() < 0.001);
        assert_eq!(ours, theirs);
    }
}

#[test]
fn a_card_agents_token_names_its_card() {
    let desk = Desk::new();
    let tokens = desk.open().unwrap();
    let card_agent = TokenOwner {
        role: PaneRole::Card,
        ..owner("cb_1")
    };
    let refused = tokens.make(&card_agent).unwrap_err();
    assert!(matches!(refused, TokenError::NoCard), "{refused}");
    assert!(!desk.list().exists() && !tokens.file(&card_agent.agent).unwrap().exists());
    // Captains and minions work on a board, not on a card.
    tokens.make(&owner("cb_1")).unwrap();
}
