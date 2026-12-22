use std::path::PathBuf;

use clawban_domain::agent_runtime::{RexCli, RuntimeKind};
use clawban_domain::board::BoardIcon;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::{BoardId, CardId, StageId};
use serde_json::json;
use sha2::{Digest, Sha256};

use super::*;
use crate::paths::DataRoot;
use crate::testing::{NOW, fixture};

const SEED: Seed = Seed::fixed([7; 16]);

struct Setup {
    dir: tempfile::TempDir,
}

/// A home folder with the shipped app's data in it.
fn setup(store: &[u8]) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup { dir };
    std::fs::create_dir_all(setup.shipped()).unwrap();
    std::fs::write(setup.source(), store).unwrap();
    setup
}

impl Setup {
    fn shipped(&self) -> PathBuf {
        self.dir.path().join("Library/Application Support/Clawban")
    }

    fn source(&self) -> PathBuf {
        self.shipped().join("store.json")
    }

    fn locked(&self) -> LockedRoot {
        let root = DataRoot::for_dev(None, self.dir.path()).unwrap();
        LockedRoot::acquire(root).unwrap()
    }

    fn put(&self, path: &str, content: &str) {
        let path = self.shipped().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
}

fn from_json(value: &Value) -> Result<Imported, ImportError> {
    convert(value.to_string().as_bytes(), NOW, SEED)
}

fn before() -> Value {
    serde_json::from_slice(&fixture("migrate/1-before.json")).unwrap()
}

/// Every file and folder below `folder`, with a hash of what's in it and when it last changed.
fn listing(folder: &Path) -> Vec<(PathBuf, String, std::time::SystemTime)> {
    let mut out = Vec::new();
    let mut left = vec![folder.to_owned()];
    while let Some(path) = left.pop() {
        let found = path.symlink_metadata().unwrap();
        let hash = if found.is_file() {
            sha(&path)
        } else {
            String::new()
        };
        if found.is_dir() {
            left.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
        }
        out.push((path, hash, found.modified().unwrap()));
    }
    out.sort();
    out
}

fn sha(path: &Path) -> String {
    let hash = Sha256::digest(std::fs::read(path).unwrap());
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

// T3StoreBackwardCompatibilityTests
#[test]
fn a_v0_1_147_store_imports_as_t3_with_nothing_lost() {
    let setup = setup(&fixture("v0.1.147-store.json"));
    let locked = setup.locked();
    let Imported { workspace, report } =
        import(&locked, &setup.source(), NOW, SEED, Origin::Own).unwrap();
    assert_eq!(report.dropped(), 0, "{report}");
    assert!(report.notes.filled.is_empty() && report.unknown_kept.is_empty());

    let [board] = workspace.boards.iter().collect::<Vec<_>>()[..] else {
        panic!("one board")
    };
    assert_eq!(board.effective_runtime(), RuntimeKind::T3);
    assert!(board.t3.is_some() && board.rex.is_none());
    let captain = board.captain.as_ref().unwrap();
    assert_eq!(captain.thread.effective_runtime(), RuntimeKind::T3);
    assert_eq!(captain.thread.thread_id.as_str(), "mcp:mate-111");
    let started = Timestamp::from_unix(790_000_000 + 978_307_200);
    assert_eq!(captain.thread.started_at, started);
    let minion = board.minion.as_ref().unwrap();
    assert_eq!(minion.thread.effective_runtime(), RuntimeKind::T3);
    assert!(board.notify_captain);
    assert_eq!(
        board.captain_instructions.as_deref(),
        Some("Keep cards concise.")
    );

    let [card] = workspace.cards.iter().collect::<Vec<_>>()[..] else {
        panic!("one card")
    };
    assert!(card.hands_off && card.rex.is_none() && !card.allow_slash_passthrough);
    let agent = card.agent.as_ref().unwrap();
    assert_eq!(agent.status, AgentStatus::Running);
    assert_eq!(agent.pull_requests[0].number, 26510);
    let root = &board.t3.as_ref().unwrap().workspace_root;
    assert_eq!(root, "/Users/sid/vitalize/web-app");

    // None of the retired names, and no Rex keys, in what was written.
    let written = std::fs::read_to_string(locked.root().workspace()).unwrap();
    for key in [
        "rex",
        "runtime",
        "allowSlashPassthrough",
        "master",
        "notifyMaster",
        "masterInstructions",
        "masterHandsOff",
    ] {
        assert!(!written.contains(&format!("\"{key}\"")), "{key}");
    }
    assert!(written.contains("\"captain\"") && written.contains("\"handsOff\""));
}

// T3NonRegressionHarnessTests: going back to the Swift app means its own file, which nothing here writes.
#[test]
fn an_edited_t3_store_stays_free_of_rex_and_the_old_file_stays_as_it_was() {
    let old = fixture("v0.1.147-store.json");
    let setup = setup(&old);
    let locked = setup.locked();
    let Imported { mut workspace, .. } =
        import(&locked, &setup.source(), NOW, SEED, Origin::Own).unwrap();
    let id = workspace.cards.iter().next().unwrap().id;
    workspace
        .cards
        .edit(id, |c| c.title = "Updated T3 card".to_owned())
        .unwrap();
    let saved = || -> Value {
        let bytes = std::fs::read(locked.root().workspace()).unwrap();
        serde_json::from_slice(&bytes).unwrap()
    };
    file::save(locked.root(), &workspace).unwrap();
    let text = saved().to_string();
    assert!(text.contains("Updated T3 card"));
    for key in ["\"rex\"", "\"runtime\""] {
        assert!(!text.contains(key), "{key}");
    }

    // A Rex board next to it changes nothing about the T3 board and its card.
    let t3 = workspace.boards[0].clone();
    let mut rex = t3.clone();
    rex.id = BoardId::from_bytes([9; 16]);
    rex.t3 = None;
    rex.rex =
        Some(serde_json::from_value(json!({"repoPath": "/tmp/rex", "repoTitle": "rex"})).unwrap());
    workspace.boards.push(rex);
    file::save(locked.root(), &workspace).unwrap();
    let mixed = saved();
    let boards = mixed["boards"].as_array().unwrap();
    assert_eq!(boards.len(), 2);
    let has_rex = |b: &Value| b.get("rex").is_some();
    assert!(!has_rex(&boards[0]) && has_rex(&boards[1]));
    let again = file::load(locked.root(), Context::new(NOW, SEED));
    assert_eq!(again.unwrap().unwrap().workspace, workspace);
    assert_eq!(std::fs::read(setup.source()).unwrap(), old);
}

#[test]
fn rex_fields_survive_import_save_and_load() {
    let setup = setup(&fixture("migrate/1-before.json"));
    let locked = setup.locked();
    let Imported { workspace, report } =
        import(&locked, &setup.source(), NOW, SEED, Origin::Own).unwrap();
    assert_eq!(report.dropped(), 0, "{report}");
    let context = Context::new(NOW, SEED);
    let loaded = file::load(locked.root(), context).unwrap().unwrap();
    assert_eq!(loaded.workspace, workspace);

    let board = &loaded.workspace.boards[0];
    assert_eq!(board.effective_runtime(), RuntimeKind::Rex);
    let models = board.rex.as_ref().unwrap().models.as_ref().unwrap();
    assert_eq!(models.captain.as_ref().unwrap().cli, RexCli::Claude);
    assert_eq!(models.agent.as_ref().unwrap().cli, RexCli::Codex);
    let captain = &board.captain.as_ref().unwrap().thread;
    assert_eq!(captain.rex.as_ref().unwrap().block_id.as_str(), "block:1");
    let card = loaded.workspace.cards.iter().nth(1).unwrap();
    assert!(card.allow_slash_passthrough);
    let models = card.rex.as_ref().unwrap().models.as_ref().unwrap();
    assert_eq!(models.captain.as_ref().unwrap().cli, RexCli::Agy);
}

#[test]
fn every_part_of_a_v1_file_comes_across() {
    let Imported { workspace, report } = from_json(&before()).unwrap();
    let all = |n| Count {
        found: n,
        imported: n,
    };
    assert_eq!(
        report.counts().map(|(_, count)| count),
        [all(2), all(2), all(2), all(2), all(1)]
    );
    assert_eq!(report.dropped(), 0, "{report}");
    let kept: Vec<_> = report.unknown_kept.into_iter().collect();
    let kept: Vec<_> = kept.iter().map(|(k, n)| (k.as_str(), *n)).collect();
    assert_eq!(
        kept,
        [
            ("card.futureCardField", 1),
            ("file.futureTopLevel", 1),
            ("mission.futureMissionField", 1),
        ]
    );

    // An unknown field is kept as it was, even where it looks like a date.
    let file: Value = serde_json::from_slice(&file::encode(&workspace).unwrap()).unwrap();
    assert_eq!(file["cards"][0]["futureCardField"], json!({ "at": 7 }));
    assert_eq!(file["futureTopLevel"], json!({ "at": 42 }));

    let board = &workspace.boards[0];
    assert_eq!(board.icon, Some(BoardIcon::Emoji("🌱".into())));
    assert!(!board.notify_captain);
    assert_eq!(board.crew_messages.len(), 2);
    let models = board.models.as_ref().unwrap();
    assert_eq!(models.captain.as_ref().unwrap().model, "model-a");
    let mission = &workspace.missions_on(board.id)[0];
    let proof = mission.stages[0].proof.as_ref().unwrap();
    assert_eq!(proof.head_sha.as_deref(), Some("abc1234"));
    assert!(mission.mate.as_ref().unwrap().settled);
    assert!(workspace.missions_on(workspace.boards[1].id).is_empty());
}

#[test]
fn what_swift_made_up_on_every_read_is_filled_in_once() {
    let Imported { workspace, report } = from_json(&before()).unwrap();
    let mission = &workspace.missions_on(workspace.boards[0].id)[1];
    assert_ne!(mission.id.as_bytes(), &[0; 16]);
    assert_eq!((mission.created_at, mission.updated_at), (NOW, NOW));
    let first = &workspace.missions_on(workspace.boards[0].id)[0];
    assert_eq!(first.review.as_ref().unwrap().at, NOW);
    assert_eq!(first.escapes[0].recorded_at, NOW);
    assert_eq!(first.amendments[0].proposed_at, NOW);
    let item = &workspace.boards[0].inbox[1];
    assert!(item.id.as_str().starts_with("ib-"));
    assert_eq!(item.created_at, NOW);
    assert_eq!(report.notes.filled["mission.id"], 1);
    assert_eq!(report.notes.filled["mission.escapes.id"], 1);
    assert_eq!(report.notes.filled["board.inbox.id"], 1);
    // No date is left at 1970, where the domain puts what is missing.
    let text = String::from_utf8(file::encode(&workspace).unwrap()).unwrap();
    assert!(!text.contains("1970-"));
}

#[test]
fn what_cannot_be_read_costs_only_itself() {
    let mut store = before();
    let long_ago = "sometime last week";
    store["boards"][0]["columns"][2]["role"] = "someday".into();
    store["boards"][0]["columns"][0]["futureColumnField"] = 1.into();
    store["boards"][0]["inbox"][0]["pick"] = "the first".into();
    store["boards"][0]["prLabels"] = Value::Null;
    let mission = &mut store["boards"][0]["missions"][0];
    mission["stages"][0]["proofSource"] = "carrier pigeon".into();
    mission["stages"][0]["futureStageField"] = 1.into();
    mission["stages"][1]["size"] = "enormous".into();
    mission["mate"]["futureMateField"] = "x".into();
    mission["review"]["by"] = "nobody".into();
    store["cards"][0]["createdAt"] = long_ago.into();
    store["cards"][0]["agent"]["pullRequests"][0]["state"] = "abandoned".into();
    store["cards"][1]["priority"] = 9.into();
    store["cards"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "id": "a private title" }));

    let Imported { workspace, report } = from_json(&store).unwrap();
    let dropped: Vec<String> = report
        .notes
        .dropped
        .iter()
        .map(|((field, reason), n)| format!("{field} {reason:?} {n}"))
        .collect();
    assert_eq!(
        dropped,
        [
            "board.columns Incomplete 1",
            "board.columns.futureColumnField UnknownNested 1",
            "board.inbox.pick Unreadable 1",
            "card Incomplete 1",
            "card.agent.pullRequests.state Unreadable 1",
            "card.priority Unreadable 1",
            "mission.mate.futureMateField UnknownNested 1",
            "mission.review Incomplete 1",
            "mission.stages.futureStageField UnknownNested 1",
            "mission.stages.proofSource Unreadable 1",
            "mission.stages.size Unreadable 1",
        ]
    );
    assert_eq!(
        report.cards,
        Count {
            found: 3,
            imported: 2
        }
    );
    assert_eq!(workspace.boards[0].columns.len(), 2);
    let stage = &workspace.missions_on(workspace.boards[0].id)[0].stages[0];
    assert_eq!(stage.proof.as_ref().unwrap().text, "Seen running");
    assert_eq!(workspace.cards.iter().next().unwrap().created_at, NOW);
    let text = report.to_string();
    for content in ["pigeon", "private", "abandoned", "someday", "Watering"] {
        assert!(!text.contains(content), "{text}");
    }
}

#[test]
fn a_cut_stage_leaves_the_others_and_their_dependencies() {
    let mut store = before();
    store["boards"][0]["missions"][0]["stages"][0]["title"] = 5.into();
    let Imported { workspace, report } = from_json(&store).unwrap();
    let mission = &workspace.missions_on(workspace.boards[0].id)[0];
    assert_eq!(mission.stages.len(), 1);
    let gone: StageId = "0F000000-0000-4000-8000-000000000001".parse().unwrap();
    assert_eq!(mission.stages[0].deps, Some(vec![gone]));
    assert_eq!(report.dropped(), 1, "{report}");
}

#[test]
fn an_import_writes_nothing_into_the_shipped_apps_folder() {
    let setup = setup(&fixture("migrate/1-before.json"));
    setup.put("canvases/ab12cd34ef.html", "<p>Plan</p>");
    setup.put("canvases/.DS_Store", "x");
    setup.put("icons/chores.png", "png");
    setup.put(
        "digests/0A000000-0000-4000-8000-000000000001.md",
        "# Digest",
    );
    setup.put("outbox.json", "[]");
    setup.put("attachments/private.txt", "not copied");
    setup.put("t3-token", "not copied");
    let outside = setup.dir.path().join("outside");
    std::fs::write(&outside, "a link's target").unwrap();
    std::os::unix::fs::symlink(&outside, setup.shipped().join("icons/link.png")).unwrap();
    let before = listing(&setup.shipped());
    let hash = sha(&setup.source());

    let planned = dry_run(&setup.source(), NOW, SEED).unwrap();
    assert_eq!(listing(&setup.shipped()), before);

    let locked = setup.locked();
    let imported = import(&locked, &setup.source(), NOW, SEED, Origin::Own).unwrap();
    assert_eq!(imported.report, planned.report);
    assert_eq!(imported.workspace, planned.workspace);
    assert_eq!(listing(&setup.shipped()), before);
    assert_eq!(sha(&setup.source()), hash);

    let side = SideFiles {
        canvases: 1,
        icons: 1,
        digests: 1,
        outbox: 1,
        skipped: 1,
    };
    assert_eq!(imported.report.side_files, side);
    let root = locked.root().path();
    assert_eq!(
        sha(&root.join("store.v1-backup-20260101T000000Z.json")),
        hash
    );
    let page = std::fs::read_to_string(root.join("canvases/ab12cd34ef.html")).unwrap();
    assert_eq!(page, "<p>Plan</p>");
    let mut names: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "canvases",
            "digests",
            "icons",
            "outbox.json",
            "store.lock",
            "store.v1-backup-20260101T000000Z.json",
            "workspace.json",
        ]
    );
}

#[test]
fn an_import_runs_once() {
    let setup = setup(&fixture("v0.1.147-store.json"));
    let locked = setup.locked();
    import(&locked, &setup.source(), NOW, SEED, Origin::Own).unwrap();
    let first = std::fs::read(locked.root().workspace()).unwrap();
    let again = import(&locked, &setup.source(), NOW, SEED, Origin::Own).unwrap_err();
    assert!(matches!(again, ImportError::AlreadyThere));
    assert_eq!(std::fs::read(locked.root().workspace()).unwrap(), first);
}

#[test]
fn a_file_that_is_no_v1_store_says_why() {
    let error = |text: &str| convert(text.as_bytes(), NOW, SEED).unwrap_err();
    assert!(matches!(error("nope"), ImportError::Unreadable(_)));
    assert!(matches!(error("{}"), ImportError::NoSchema));
    let newer = error(r#"{"version":2,"boards":[],"cards":[]}"#);
    assert!(matches!(newer, ImportError::WrongSchema { found: 2 }));
    let part = error(r#"{"version":1,"cards":[]}"#);
    assert!(matches!(part, ImportError::NotAStore { part } if part == "boards"));

    let setup = setup(b"{ cut off");
    let locked = setup.locked();
    let broken = import(&locked, &setup.source(), NOW, SEED, Origin::Own).unwrap_err();
    assert!(matches!(broken, ImportError::Unreadable(_)));
    let missing = import(
        &locked,
        &setup.shipped().join("no.json"),
        NOW,
        SEED,
        Origin::Own,
    )
    .unwrap_err();
    assert!(matches!(missing, ImportError::NoSource));
    assert!(!locked.root().workspace().exists());
}

#[test]
fn a_link_in_the_new_folder_does_not_lead_the_copy_elsewhere() {
    let setup = setup(&fixture("v0.1.147-store.json"));
    setup.put("canvases/a.html", "page");
    let locked = setup.locked();
    let elsewhere = setup.shipped().join("canvases");
    std::os::unix::fs::symlink(&elsewhere, locked.root().path().join("canvases")).unwrap();
    let before = listing(&setup.shipped());
    let error = import(&locked, &setup.source(), NOW, SEED, Origin::Own).unwrap_err();
    assert!(matches!(error, ImportError::Write(_)), "{error}");
    assert_eq!(listing(&setup.shipped()), before);
}

#[test]
fn ids_are_matched_in_either_case() {
    let mut store = before();
    store["cards"][0]["id"] = "0d000000-0000-4000-8000-0000000000ab".into();
    let imported = from_json(&store).unwrap();
    let id: CardId = "0D000000-0000-4000-8000-0000000000AB".parse().unwrap();
    assert_eq!(imported.workspace.cards.iter().next().unwrap().id, id);
}

/// `demo-store.json` is what the Swift app writes when it runs with `-demo`.
#[test]
fn the_demo_boards_import_with_nothing_dropped() {
    let setup = setup(&fixture("demo-store.json"));
    let locked = setup.locked();
    let Imported { workspace, report } =
        import(&locked, &setup.source(), NOW, SEED, Origin::Own).unwrap();
    assert!(report.notes == Notes::default(), "{report}");
    for (_, Count { found, imported }) in report.counts() {
        assert_eq!(found, imported, "{report}");
    }
    assert!(!workspace.boards.is_empty() && !workspace.cards.is_empty());
}

#[test]
fn an_import_records_whether_the_boards_are_real() {
    for origin in [Origin::Own, Origin::ImportedFromReal] {
        let setup = setup(&fixture("demo-store.json"));
        let locked = setup.locked();
        let imported = import(&locked, &setup.source(), NOW, SEED, origin).unwrap();
        assert_eq!(imported.workspace.origin, origin);
        let saved = file::load(locked.root(), Context::new(NOW, SEED)).unwrap();
        assert_eq!(saved.unwrap().workspace.origin, origin);
    }
}
