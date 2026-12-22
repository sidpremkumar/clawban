use std::os::unix::fs::PermissionsExt as _;

use tempfile::TempDir;

use super::*;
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
