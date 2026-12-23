//! The types and rules in `clawban-domain`, over an invented workspace: each board's cards by column with what the
//! rules make of them, and what waits on the user beside them.

use clawban_domain::board::Board;
use clawban_domain::bridge::{self, Item, ItemKind, Tier};
use clawban_domain::card::Card;
use clawban_domain::card::needs_you::NeedsYou;
use clawban_domain::subtask::{self, Relations};
use clawban_domain::time::Timestamp;
use clawban_domain::yard::AgentGroup;
use rune::{Cx, El, ScrollSpec, col, row, text};
use rune_kit::{Badge, BadgeVariant, Kit, SegmentedControl};
use serde_json::{Map, Value};

use crate::command::{Command, Outcome};
use crate::empty_state::empty_state;
use crate::pane::{Pane, Workbench};

pub const PANE: Pane = Pane {
    id: "domain",
    title: "Domain",
    init: |states| states.insert(DomainPane::load()),
    view,
    scenes: &[("domain", |w| w.open("domain"))],
    commands: &[Command {
        name: "domain",
        about: "Print what the rules make of the sample workspace",
        run: print,
    }],
};

const SAMPLE: &str = include_str!("../../fixtures/workspace-sample.json");

struct DomainPane {
    workspace: Result<Workspace, SampleError>,
    /// The board on show, as an index into the workspace's.
    selected: usize,
}

impl DomainPane {
    fn load() -> Self {
        Self {
            workspace: Workspace::parse(SAMPLE),
            selected: 0,
        }
    }
}

#[derive(Debug, thiserror::Error)]
enum SampleError {
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("{0} is missing")]
    Missing(&'static str),
}

struct Workspace {
    /// When the sample happens, so its ages never change.
    now: Timestamp,
    boards: Vec<Board>,
    cards: Vec<Card>,
}

/// What the rules say about one board.
struct Facts<'a> {
    board: &'a Board,
    cards: Vec<Card>,
    your_turn: usize,
    bridge: Vec<Item>,
}

impl Workspace {
    fn parse(json: &str) -> Result<Self, SampleError> {
        let mut object: Map<String, Value> = serde_json::from_str(json)?;
        let mut take = |name| object.remove(name).ok_or(SampleError::Missing(name));
        Ok(Self {
            now: serde_json::from_value(take("now")?)?,
            boards: serde_json::from_value(take("boards")?)?,
            cards: serde_json::from_value(take("cards")?)?,
        })
    }

    fn facts<'a>(&self, board: &'a Board) -> Facts<'a> {
        let on_board = self.cards.iter().filter(|c| c.board_id == board.id);
        let cards: Vec<_> = on_board.cloned().collect();
        let on = board.with(&[]);
        Facts {
            your_turn: cards.iter().filter(|c| on.awaits_user(c, self.now)).count(),
            bridge: bridge::ordered(bridge::items(on, &cards, self.now)),
            board,
            cards,
        }
    }
}

fn print(_: &[String]) -> Outcome {
    let workspace = Workspace::parse(SAMPLE)?;
    for board in &workspace.boards {
        let facts = workspace.facts(board);
        println!(
            "{}: {} cards, {} your turn, {} on the Bridge",
            board.name,
            facts.cards.len(),
            facts.your_turn,
            facts.bridge.len()
        );
        for item in &facts.bridge {
            println!("  {}: {}", item.tier.title(), item_text(item).0);
        }
    }
    Ok(())
}

fn view(w: &Workbench, _: &mut Cx<Workbench>, k: &Kit) -> El {
    let Some(pane) = w.states.get::<DomainPane>() else {
        return empty_state(k, "Nothing to show", "The Domain pane has no state.", None);
    };
    let workspace = match &pane.workspace {
        Ok(workspace) => workspace,
        Err(error) => {
            return empty_state(
                k,
                "Can't read the sample workspace",
                error.to_string(),
                None,
            );
        }
    };
    let Some(board) = workspace.boards.get(pane.selected) else {
        return empty_state(k, "No boards", "The sample workspace has none.", None);
    };
    let facts = workspace.facts(board);
    let names: Vec<_> = workspace.boards.iter().map(|b| b.name.as_str()).collect();
    let picker = (0..names.len())
        .fold(
            SegmentedControl::new(&names, Some(pane.selected)),
            |picker, i| picker.segment_key(i, format!("board-{i}")),
        )
        .label("Board")
        .fit()
        .on_pick(|w: &mut Workbench, i, _| {
            if let Some(pane) = w.states.get_mut::<DomainPane>() {
                pane.selected = i;
            }
        })
        .build(k);
    let body = row()
        .key("board")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(24.0)
        .child(columns(&facts, workspace.now, k))
        .child(waiting(&facts, workspace.now, k));
    col()
        .key("domain")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(24.0)
        .gap(16.0)
        .child(row().child(picker))
        .child(body)
}

fn scrolling(key: &'static str) -> El {
    col()
        .key(key)
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .pb(24.0)
}

fn heading(title: String, k: &Kit) -> El {
    text(title)
        .key("heading")
        .role("heading")
        .font(k.ty.small_medium)
        .color(k.c.text_muted)
}

/// The board's cards under their columns.
fn columns(facts: &Facts<'_>, now: Timestamp, k: &Kit) -> El {
    let relations = subtask::relations(&facts.cards, facts.board);
    let sections = facts.board.columns.iter().map(|column| {
        let cards: Vec<_> = facts
            .cards
            .iter()
            .filter(|c| c.column_id == column.id)
            .collect();
        col()
            .key(column.id.to_string())
            .w_full()
            .gap(2.0)
            .child(heading(format!("{}  {}", column.name, cards.len()), k).pb(4.0))
            .children(
                cards
                    .into_iter()
                    .map(|c| card_row(c, facts.board, relations.get(&c.id), now, k)),
            )
    });
    scrolling("columns")
        .grow(1.0)
        .min_w(0.0)
        .gap(14.0)
        .children(sections)
}

/// A card's title and details, with the group its agent is in.
fn card_row(
    card: &Card,
    board: &Board,
    relations: Option<&Relations>,
    now: Timestamp,
    k: &Kit,
) -> El {
    let on = board.with(&[]);
    let group = AgentGroup::of(card, on, now);
    let mut details = vec![card.details_line(None)];
    details.extend(relations.map(|r| match &r.parent {
        Some(parent) => format!("Subtask of {}", parent.label()),
        None => r.rollup.summary(),
    }));
    if card.hands_off {
        details.push("Hands-off".to_owned());
    }
    details.retain(|d| !d.is_empty());
    let title = text(card.title.as_str())
        .key("title")
        .font(k.ty.ui)
        .color(k.c.text_base)
        .truncate();
    let details = (!details.is_empty()).then(|| {
        text(details.join(" · "))
            .key("details")
            .font(k.ty.small)
            .color(k.c.text_faint)
            .truncate()
    });
    let badge = group.map(|group| {
        let variant = match group {
            AgentGroup::Failed => BadgeVariant::Danger,
            AgentGroup::NeedsInput | AgentGroup::YourTurn => BadgeVariant::Warning,
            _ => BadgeVariant::Neutral,
        };
        Badge::new(group.title()).variant(variant).build(k)
    });
    row()
        .key(card.id.to_string())
        .role("listitem")
        .w_full()
        .gap(12.0)
        .py(4.0)
        .center_y()
        .child(
            col()
                .key("words")
                .grow(1.0)
                .min_w(0.0)
                .child(title)
                .children(details),
        )
        .children(badge)
}

/// What the Bridge would list for the board, and how many cards are the user's turn.
fn waiting(facts: &Facts<'_>, now: Timestamp, k: &Kit) -> El {
    let turns = facts
        .cards
        .iter()
        .filter(|c| facts.board.with(&[]).awaits_user(c, now));
    let turn_rows = turns.map(|card| {
        let need = NeedsYou::of(card, facts.board.with(&[]), now);
        let why = need.map_or_else(String::new, |need| need.headline);
        side_row(card.id.to_string(), card.title.clone(), why, k)
    });
    let mut list = scrolling("waiting").w(210.0).gap(14.0).child(
        col()
            .key("your-turn")
            .w_full()
            .gap(8.0)
            .child(heading(format!("Your turn  {}", facts.your_turn), k))
            .children(turn_rows),
    );
    for tier in [Tier::Blocking, Tier::Review] {
        let items: Vec<_> = facts.bridge.iter().filter(|i| i.tier == tier).collect();
        let rows = items.iter().map(|item| {
            let (title, why) = item_text(item);
            side_row(format!("{:?}", item.id()), title, why, k)
        });
        list = list.child(
            col()
                .key(tier.title())
                .w_full()
                .gap(8.0)
                .child(heading(
                    format!("Bridge: {}  {}", tier.title(), items.len()),
                    k,
                ))
                .children(rows),
        );
    }
    list
}

/// What a Bridge item asks, and about what.
fn item_text(item: &Item) -> (String, String) {
    match &item.kind {
        ItemKind::AgentRequest(waiting) => (waiting.title.clone(), waiting.card_label.clone()),
        ItemKind::MissionQuestion {
            mission_title, ask, ..
        } => (ask.question.clone(), mission_title.clone()),
        ItemKind::MissionContinue {
            mission_title, ask, ..
        } => (
            format!("Continue with wave {}", ask.wave),
            mission_title.clone(),
        ),
        ItemKind::Inbox(inbox) => (
            inbox.summary.clone(),
            format!("Inbox · {}", inbox.kind.label()),
        ),
        ItemKind::Card { title, need, .. } => (title.clone(), need.headline.clone()),
    }
}

fn side_row(key: String, title: String, why: String, k: &Kit) -> El {
    col()
        .key(key)
        .role("listitem")
        .w_full()
        .child(
            text(title)
                .key("title")
                .font(k.ty.ui)
                .color(k.c.text_base)
                .wrap(),
        )
        .child(
            text(why)
                .key("why")
                .font(k.ty.small)
                .color(k.c.text_faint)
                .wrap(),
        )
}

#[cfg(test)]
mod tests {
    use rune::Env;

    use super::*;

    /// Name, cards, your turn, on the Bridge: what the sample was made to show.
    const EXPECTED: [(&str, usize, usize, usize); 3] = [
        ("Trail App", 14, 1, 4),
        ("Kitchen Rebuild", 8, 1, 2),
        ("Field Notes", 9, 2, 2),
    ];

    #[test]
    fn the_rules_find_what_the_sample_was_made_to_show() {
        let workspace = Workspace::parse(SAMPLE).unwrap();
        let found: Vec<_> = workspace
            .boards
            .iter()
            .map(|board| {
                let facts = workspace.facts(board);
                (
                    board.name.as_str(),
                    facts.cards.len(),
                    facts.your_turn,
                    facts.bridge.len(),
                )
            })
            .collect();
        assert_eq!(found, EXPECTED);
    }

    #[test]
    fn the_sample_has_an_agent_in_every_group() {
        let workspace = Workspace::parse(SAMPLE).unwrap();
        for group in AgentGroup::ALL {
            let is_shown = workspace.boards.iter().any(|board| {
                let mut on_board = workspace.cards.iter().filter(|c| c.board_id == board.id);
                on_board.any(|c| AgentGroup::of(c, board.with(&[]), workspace.now) == Some(group))
            });
            assert!(is_shown, "{group:?}");
        }
    }

    #[test]
    fn says_what_a_sample_lacks() {
        let error = Workspace::parse("{}").err().unwrap();
        assert_eq!(error.to_string(), "now is missing");
    }

    #[test]
    fn picking_a_board_shows_its_cards() {
        let mut rt = crate::window::app().headless_runtime((900.0, 600.0), Env::new(true, 1.0));
        rt.state.open("domain");
        rt.frame(0.0);
        let last = &Workspace::parse(SAMPLE).unwrap().boards[2].columns[0]
            .id
            .to_string();
        assert!(rt.find(last).is_none());
        let (x, y) = rt.find("board-2").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.find(last).is_some());
    }
}
