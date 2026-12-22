use clawban_domain::coordinator::CoordinatorThread;
use clawban_engine::command::{BoardCommand, CardCommand};
use serde_json::{Value, json};

use super::roles::{CARD, INTERACTIVE_ONLY, MATE, MINION};
use super::*;
use crate::testing::{From, Rig, in_rex, pane, thread, token};
use crate::tools;

/// Two boards. The first has a captain, a minion, a mission with a mate and a card with an agent, all in Rex.
struct Crew {
    rig: Rig,
    own: BoardId,
    other: BoardId,
    mission: MissionId,
    card: CardId,
    other_card: CardId,
}

fn crew(make: impl Fn(&str) -> CoordinatorThread, agent: impl Fn(&Rig, CardId)) -> Crew {
    let rig = Rig::new();
    let (own, other) = (rig.board("Alpha"), rig.board("Beta"));
    rig.captain(own, make("captain"));
    rig.minion(own, make("minion"));
    let mission = rig.mission(own, "Offline maps");
    rig.mate(own, mission, make("mate"));
    let card = rig.card(own, "Card 1", "notes");
    agent(&rig, card);
    let other_card = rig.card(other, "Card 2", "other");
    Crew {
        rig,
        own,
        other,
        mission,
        card,
        other_card,
    }
}

fn rex_crew() -> Crew {
    crew(in_rex, |rig, card| {
        rig.agent(card, |a| {
            a.thread_id = "rex:card".into();
            a.rex = Some(pane("card"));
        });
    })
}

fn t3_crew() -> Crew {
    crew(thread, |rig, card| {
        rig.agent(card, |a| a.launched_by_clawban = Some(true));
    })
}

fn who(crew: &Crew, bearer: &Bearer, thread: Option<&str>, block: Option<&str>) -> Caller {
    let context = Context {
        thread: thread.map(Into::into),
        block: block.map(Into::into),
    };
    Caller::of(bearer, &context, &crew.rig.engine.view())
}

/// Every tool as somebody allowed only `list` may use it: never with an answer that says it isn't for that role.
fn check_role(crew: &Crew, from: From<'_>, role: &str, list: &[&str]) {
    for tool in tools::ALL {
        crew.rig.log.take();
        let said = crew.rig.call(from, tool.name, json!({})).text;
        let is_refused = !crew.rig.log.take().is_empty();
        assert_eq!(
            !is_refused,
            list.contains(&tool.name),
            "{role}: {}: {said}",
            tool.name
        );
        if INTERACTIVE_ONLY.contains(&tool.name) {
            assert_eq!(
                said,
                format!("`{}` is restricted to interactive callers.", tool.name)
            );
        } else if is_refused {
            assert_eq!(
                said,
                format!("Tool \"{}\" is not allowed for role \"{role}\".", tool.name)
            );
        }
    }
}

#[test]
fn the_lists_are_the_swift_apps() {
    let swift: Value =
        serde_json::from_str(include_str!("../../fixtures/swift-roles.json")).unwrap();
    let lists = [
        ("card", CARD),
        ("mate", MATE),
        ("minion", MINION),
        ("interactive_only", INTERACTIVE_ONLY),
    ];
    for (role, list) in lists {
        let sorted = |mut names: Vec<String>| {
            names.sort();
            names
        };
        let ours = sorted(list.iter().map(|&t| t.to_owned()).collect());
        let theirs: Vec<String> = serde_json::from_value(swift[role].clone()).unwrap();
        assert_eq!(ours, sorted(theirs), "{role}");
        for name in list {
            assert!(tools::ALL.iter().any(|t| t.name == *name), "{name}");
        }
    }
}

/// The document's table is what a reader goes by.
#[test]
fn the_document_says_the_same_as_the_lists() {
    let document = include_str!("../../../../docs/mcp-tools.md");
    let rows = document
        .lines()
        .filter_map(|l| l.strip_prefix("| `clawban_"));
    let rows: Vec<Vec<&str>> = rows
        .map(|row| {
            row.split('|')
                .map(|cell| cell.trim().trim_matches('`'))
                .collect()
        })
        .collect();
    assert_eq!(rows.len(), tools::ALL.len());
    for tool in tools::ALL {
        let name = tool.name.strip_prefix("clawban_").unwrap();
        let row = rows.iter().find(|row| row[0] == name).unwrap();
        let yes = |list: &[&str]| {
            if list.contains(&tool.name) {
                "yes"
            } else {
                "no"
            }
        };
        let expected = ["yes", yes(MATE), yes(MATE), yes(MINION), yes(CARD)];
        assert_eq!(row[2..7], expected, "{name}");
    }
}

#[test]
fn each_role_gets_its_tools_and_no_others() {
    let crew = rex_crew();
    let card = token(PaneRole::Card, crew.own, Some(crew.card), "card");
    let captain = token(PaneRole::Captain, crew.own, None, "captain");
    let mate = token(PaneRole::Captain, crew.own, None, "mate");
    let minion = token(PaneRole::Minion, crew.own, None, "minion");
    for (pane, role, list) in [
        (&card, "card", CARD),
        (&captain, "mate", MATE),
        (&mate, "mate", MATE),
        (&minion, "minion", MINION),
    ] {
        check_role(&crew, From::Token(pane), role, list);
        // The main token from the same pane is no way around it.
        check_role(&crew, From::Pane(pane.block.as_str()), role, list);
    }
}

#[test]
fn a_t3_agent_clawban_started_is_held_to_its_role() {
    let crew = t3_crew();
    check_role(&crew, From::T3("t3-card"), "card", CARD);
}

#[test]
fn the_user_may_use_every_tool() {
    let crew = rex_crew();
    for tool in tools::ALL {
        let from = [From::User, From::Pane("nobody"), From::T3("nobody")];
        for from in from {
            crew.rig.call(from, tool.name, json!({}));
        }
    }
    assert_eq!(crew.rig.log.take(), [""; 0]);
}

#[test]
fn everybody_is_who_the_boards_say() {
    let crew = rex_crew();
    let (board, mission) = (crew.own, crew.mission);
    let seats = [
        ("captain", Who::Captain { board }),
        ("minion", Who::Minion { board }),
        ("mate", Who::MissionMate { board, mission }),
        (
            "card",
            Who::Card {
                board,
                card: Some(crew.card),
            },
        ),
    ];
    for (block, expected) in seats {
        let caller = who(&crew, &Bearer::Main, None, Some(block));
        assert_eq!(
            (caller.who, caller.is_confined),
            (expected, true),
            "{block}"
        );
        assert_eq!(caller.agent, Some(pane(block).agent_id), "{block}");
    }

    let crew = t3_crew();
    let (board, mission) = (crew.own, crew.mission);
    for (thread, expected) in [
        ("captain", Who::Captain { board }),
        ("minion", Who::Minion { board }),
        ("mate", Who::MissionMate { board, mission }),
    ] {
        let caller = who(&crew, &Bearer::Main, Some(thread), None);
        assert_eq!(
            (caller.who, caller.is_confined),
            (expected, false),
            "{thread}"
        );
    }
}

#[test]
fn only_a_t3_agent_clawban_started_is_confined() {
    // MCPFencingAndT3ScopeTests: started, started by an older build, and imported.
    let cases = [
        (Some(true), Some(true), true),
        (None, Some(false), true),
        (None, None, false),
        (Some(false), None, false),
    ];
    for (launched, prefixed, confined) in cases {
        let crew = crew(thread, |rig, card| {
            rig.agent(card, |a| {
                a.launched_by_clawban = launched;
                a.title_prefixed = prefixed;
            });
        });
        let caller = who(&crew, &Bearer::Main, Some("t3-card"), None);
        assert_eq!(caller.who.card(), Some(crew.card));
        assert_eq!(caller.is_confined, confined, "{launched:?} {prefixed:?}");
        let listed = crew
            .rig
            .call(From::T3("t3-card"), "clawban_list_boards", json!({}));
        assert_eq!(listed.is_error, confined);
        let other = json!({"board": "Beta"});
        let read = crew
            .rig
            .call(From::T3("t3-card"), "clawban_get_board", other);
        assert_eq!(read.is_error, confined, "{}", read.text);
    }
    let crew = t3_crew();
    for coordinator in ["captain", "minion", "mate"] {
        crew.rig
            .ok(From::T3(coordinator), "clawban_list_boards", json!({}));
    }
}

#[test]
fn a_confined_caller_stays_on_its_own_board() {
    let crew = rex_crew();
    let card = token(PaneRole::Card, crew.own, Some(crew.card), "card");
    let captain = token(PaneRole::Captain, crew.own, None, "captain");
    let minion = token(PaneRole::Minion, crew.own, None, "minion");
    let get = "clawban_get_board";
    for pane in [&card, &captain, &minion] {
        let from = From::Token(pane);
        let own = crew.own.to_string();
        for board in [json!({}), json!({"board": own}), json!({"board": "alpha"})] {
            assert!(crew.rig.ok(from, get, board).contains("Board \"Alpha\""));
        }
        // By id or by any link to it; by name it isn't even found.
        let links = [
            crew.other.to_string(),
            format!("clawban://board/{}", crew.other),
            format!("clawban://card/{}", crew.other_card),
        ];
        crew.rig.log.take();
        for board in links {
            let said = crew.rig.refused(from, get, json!({ "board": board }));
            assert!(said.contains("scoped to its own board"), "{said}");
            assert_eq!(crew.rig.log.take(), ["cross_board"]);
        }
        let said = crew.rig.refused(from, get, json!({"board": "Beta"}));
        assert_eq!(
            said,
            "Access denied or board \"Beta\" not found in caller's scope."
        );
    }
}

#[test]
fn a_card_agent_reaches_only_its_own_card() {
    let crew = rex_crew();
    let sibling = crew.rig.card(crew.own, "Card 3", "");
    let view = crew.rig.engine.view();
    let card_of = |id| view.card(id).unwrap();
    let me = token(PaneRole::Card, crew.own, Some(crew.card), "card");
    let context = Context {
        thread: None,
        block: Some("card".into()),
    };
    let guard_for = |bearer: &Bearer, check: &dyn Fn(Guard<'_>)| {
        let caller = Caller::of(bearer, &context, &view);
        check(Guard {
            caller: &caller,
            tool: "clawban_update_card",
            audit: &*crew.rig.log,
        });
    };
    guard_for(&Bearer::Pane(me.clone()), &|guard| {
        assert_eq!(guard.card(card_of(crew.card)), Ok(()));
        assert_eq!(guard.card(card_of(sibling)), Err(Denied::OtherCard));
        let elsewhere = guard.card(card_of(crew.other_card));
        assert_eq!(elsewhere, Err(Denied::OtherBoardsCard("card")));
        assert_eq!(guard.auto_move(), Err(Denied::AutoMove));
    });
    let reasons = [
        "cross_card",
        "cross_board_card",
        "card_cannot_toggle_auto_move",
    ];
    assert_eq!(crew.rig.log.take(), reasons);
    // A card's token that doesn't say which card has none.
    let nobodys = token(PaneRole::Card, crew.own, None, "card");
    guard_for(&Bearer::Pane(nobodys), &|guard| {
        assert_eq!(guard.card(card_of(crew.card)), Err(Denied::OtherCard));
    });
    let captain = token(PaneRole::Captain, crew.own, None, "captain");
    guard_for(&Bearer::Pane(captain), &|guard| {
        assert_eq!(guard.card(card_of(sibling)), Ok(()));
        assert_eq!(guard.auto_move(), Ok(()));
    });

    // Through a tool.
    let open = |card: CardId| {
        crew.rig
            .call(From::Token(&me), "clawban_open", json!({"card": card}))
    };
    assert!(!open(crew.card).is_error);
    let said = open(sibling).text;
    assert_eq!(
        said,
        "Access denied: a card agent can only access its own card."
    );
    assert!(open(crew.other_card).is_error);
    let update = |args: Value| {
        let from = From::Token(&me);
        crew.rig.call(from, "clawban_update_card", args)
    };
    assert!(!update(json!({"card": crew.card, "notes": "progress update"})).is_error);
    crew.rig.log.take();
    for (args, reason) in [
        (
            json!({"card": crew.card, "auto_move": false}),
            "card_cannot_toggle_auto_move",
        ),
        (json!({"card": sibling, "title": "hijack"}), "cross_card"),
    ] {
        assert!(update(args).is_error);
        assert_eq!(crew.rig.log.take(), [reason]);
    }
    // One on another board isn't even found, so there is nothing to deny.
    let said = update(json!({"card": crew.other_card, "title": "hijack"}));
    assert!(
        said.is_error && said.text.contains("on board \"Alpha\""),
        "{}",
        said.text
    );
}

#[test]
fn a_coordinator_cant_have_a_file_read_as_an_icon() {
    let crew = rex_crew();
    let captain = token(PaneRole::Captain, crew.own, None, "captain");
    let icon = json!({"board": "Alpha", "image_path": "/etc/hosts"});
    let from = From::Token(&captain);
    crew.rig.refused(from, "clawban_set_board_icon", icon);
    assert_eq!(crew.rig.log.take().len(), 1);
}

#[test]
fn a_token_works_only_in_its_own_pane() {
    let crew = rex_crew();
    let me = token(PaneRole::Card, crew.own, Some(crew.card), "card");
    let view = crew.rig.engine.view();
    let bearer = Bearer::Pane(me);
    for block in [None, Some("sibling"), Some("captain")] {
        let context = Context {
            thread: None,
            block: block.map(Into::into),
        };
        let caller = Caller::of(&bearer, &context, &view);
        let guard = Guard {
            caller: &caller,
            tool: "clawban_get_board",
            audit: &*crew.rig.log,
        };
        let why = guard.tool(&bearer, &context).unwrap_err();
        assert!(why.to_string().contains("REX_BLOCK"), "{why}");
        assert_eq!(crew.rig.log.take(), ["rex_block_mismatch"]);
    }
}

#[test]
fn a_pane_nobody_knows_is_no_way_out_of_a_thread() {
    let crew = t3_crew();
    let unknown = Some("block:unknown");
    let caller = who(&crew, &Bearer::Main, Some("minion"), unknown);
    assert_eq!(caller.who, Who::Minion { board: crew.own });
    let caller = who(&crew, &Bearer::Main, None, unknown);
    assert_eq!((caller.who, caller.is_confined), (Who::User, false));

    let body = json!({
        "name": "clawban_delete_board",
        "arguments": {"board": "Alpha", "confirm_name": "Alpha"},
        "context": {"t3ThreadId": "minion", "rexBlockId": "block:unknown"},
    });
    let call = crate::registry::Call::parse(body.to_string().as_bytes(), Bearer::Main).unwrap();
    let reply = crew.rig.router.call(&call);
    assert_eq!(
        reply.text,
        "`clawban_delete_board` is restricted to interactive callers."
    );
}

#[test]
fn a_token_keeps_its_scope_when_the_board_is_gone() {
    let crew = rex_crew();
    crew.rig.run(CardCommand::SetAgent(crew.card, None));
    crew.rig.run(BoardCommand::Delete(crew.own));
    let captain = token(PaneRole::Captain, crew.own, None, "captain");
    let beta = json!({"board": crew.other});
    crew.rig
        .refused(From::Token(&captain), "clawban_get_board", beta);
    let card = json!({"card": crew.other_card});
    let said = crew
        .rig
        .refused(From::Token(&captain), "clawban_open", card);
    assert_eq!(said, "Caller's board no longer exists.");
}
