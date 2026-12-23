use std::collections::HashSet;

use proptest::prelude::*;

use super::activity::*;
use super::provenance::*;
use super::transcript::*;

// ChatNotesTests

#[test]
fn minion_note_drops_prefix_and_hint() {
    let text = format!(
        "[Minion] FYI: Robin answered the **PLA-1591** questions in the agent's thread.{}",
        HINTS[0]
    );
    let note = Note::parse(&text, true).unwrap();
    assert_eq!(note.kind, NoteKind::From(Provenance::Minion));
    assert_eq!(
        note.body,
        "FYI: Robin answered the **PLA-1591** questions in the agent's thread."
    );
    assert_eq!(
        note.summary,
        "FYI: Robin answered the PLA-1591 questions in the agent's thread."
    );
}

#[test]
fn other_kinds() {
    let started = Note::parse(&format!("[Captain] Start PLA-2.{}", HINTS[1]), true).unwrap();
    assert_eq!(started.body, "Start PLA-2.");
    let kind = |text| Note::parse(text, true).unwrap().kind;
    assert_eq!(
        kind("[Clawban] PLA-1 \"x\": agent finished."),
        NoteKind::From(Provenance::Clawban)
    );
    assert_eq!(
        kind("You are the **minion** for the Clawban board"),
        NoteKind::Instructions
    );
}

#[test]
fn the_users_own_messages_stay_bubbles() {
    assert_eq!(Note::parse("[Minion] typed by hand in T3", false), None);
    assert_eq!(
        Note::parse("Can you look at PLA-1839?", true),
        None,
        "typed in Clawban's composer"
    );
}

/// Every prefix `ChatNotes.swift` lists, but the one for the retired name.
#[test]
fn every_prefix_round_trips() {
    let live = [
        ("[Minion]", Provenance::Minion),
        ("[Captain]", Provenance::Captain),
        ("[Mate]", Provenance::MissionMate),
        ("[Clawban]", Provenance::Clawban),
        ("[Inbox]", Provenance::Inbox),
    ];
    assert_eq!(live.len(), Provenance::ALL.len());
    for (prefix, provenance) in live {
        let text = format!("{prefix} Ship it.");
        assert_eq!(Provenance::parse(&text), Some((provenance, "Ship it.")));
        assert_eq!(provenance.format("Ship it."), text);
    }
}

proptest! {
    #[test]
    fn any_trimmed_body_round_trips(body in "\\PC{0,80}", which in 0..Provenance::ALL.len()) {
        let (body, from) = (body.trim(), Provenance::ALL[which]);
        let text = from.format(body);
        prop_assert_eq!(Provenance::parse(&text), Some((from, body)));
    }
}

// TranscriptGroupsTests

fn an_item(id: &str, kind: ItemKind, status: ItemStatus) -> Item {
    Item {
        id: id.into(),
        status,
        streaming: false,
        kind,
    }
}

fn tool(id: &str, kind: ToolKind, status: ItemStatus) -> Item {
    let tool = Tool {
        kind,
        summary: format!("Called {id}"),
        input: None,
        output: None,
        page: None,
    };
    an_item(id, ItemKind::Tool(tool), status)
}

fn call(id: &str) -> Item {
    tool(id, ToolKind::Mcp, ItemStatus::Completed)
}

fn thought(id: &str) -> Item {
    an_item(id, ItemKind::Reasoning("hm".into()), ItemStatus::Completed)
}

fn message(id: &str, text: &str, is_user: bool) -> Item {
    let kind = ItemKind::Message {
        is_user,
        text: text.into(),
        images: Vec::new(),
        from_agent: is_user,
    };
    an_item(id, kind, ItemStatus::Completed)
}

const TRIAGE: &str = "[Clawban] Inbox triage: 1 new item from the minion.\n- ib-1 [Decision] x";

#[test]
fn work_between_messages_is_one_block() {
    let mut items = vec![
        message("a", "Hi", false),
        message("b", TRIAGE, true),
        call("c"),
        thought("d"),
        message("e", "Hi", false),
        call("f"),
    ];
    let blocks = group(&items, &HashSet::new());
    assert_eq!(
        blocks,
        [
            Block::Item(&items[0]),
            Block::Activity(items[1..=3].iter().collect()),
            Block::Item(&items[4]),
            Block::Activity(vec![&items[5]]),
        ]
    );
    let ids: Vec<_> = blocks.iter().map(|b| b.id().unwrap().as_str()).collect();
    assert_eq!(ids, ["a", "b", "e", "f"]);
    assert!(blocks[1].contains(&"d".into()));
    items.push(call("g"));
    let grown = group(&items, &HashSet::new());
    assert_eq!(
        grown.last().unwrap().id(),
        Some(&"f".into()),
        "a growing block keeps its id"
    );
}

#[test]
fn what_the_user_must_see_stays_out() {
    let mut page = call("page");
    if let ItemKind::Tool(tool) = &mut page.kind {
        tool.page = Some(Page {
            attachment_id: "p".into(),
            title: String::new(),
            height: 100,
        });
    }
    let items = [
        page,
        call("canvas"),
        an_item("ask", ItemKind::Request("?".into()), ItemStatus::Waiting),
        an_item(
            "err",
            ItemKind::Notice {
                text: "Failed".into(),
                is_error: true,
            },
            ItemStatus::Completed,
        ),
        message("minion", "[Minion] Done.", true),
        message("typed", "Can you look?", true),
    ];
    let blocks = group(&items, &HashSet::from(["canvas".into()]));
    assert_eq!(blocks, items.iter().map(Block::Item).collect::<Vec<_>>());
}

fn summary(items: &[Item]) -> ActivitySummary {
    ActivitySummary::of(&items.iter().collect::<Vec<_>>())
}

#[test]
fn summary_leads_with_clawbans_note() {
    let s = summary(&[message("a", TRIAGE, true), call("b"), thought("c")]);
    assert_eq!(s.text, "Inbox triage: 1 new item from the minion");
    assert_eq!(s.detail.as_deref(), Some("2 steps"));
    assert!(s.from_clawban);
    assert_eq!(
        summary(&[message("a", TRIAGE, true), message("b", TRIAGE, true)]).text,
        "2 updates from Clawban"
    );
}

#[test]
fn summary_counts_the_work() {
    assert_eq!(summary(&[thought("a")]).text, "Thought");
    let s = summary(&[
        thought("a"),
        tool("b", ToolKind::Command, ItemStatus::Failed),
        tool("c", ToolKind::Command, ItemStatus::Completed),
        tool("d", ToolKind::Edit, ItemStatus::Completed),
        call("e"),
    ]);
    assert_eq!(s.text, "Edited 1 file, ran 2 commands, called 1 tool");
    assert_eq!((s.failed, s.live), (1, false));
}

#[test]
fn summary_shows_the_running_step() {
    let s = summary(&[
        message("a", TRIAGE, true),
        call("b"),
        tool("c", ToolKind::Mcp, ItemStatus::Running),
    ]);
    assert!(s.live);
    assert_eq!(s.text, "Called c");
    let left_over = summary(&[tool("a", ToolKind::Mcp, ItemStatus::Running), call("b")]);
    assert!(!left_over.live, "left over from an interrupted turn");
}
