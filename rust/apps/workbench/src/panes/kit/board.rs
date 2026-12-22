//! The board's parts: the strip over it, the health pills, and a board that works, on made-up cards.

use std::collections::HashMap;
use std::rc::Rc;

use clawban_kit::board::{
    Board, BoardCard, BoardColumn, BoardEvent, BoardState, CardFace, CardMove, CardPress,
    ColumnLook, ContextPressure, Digest, Id, LinearNote, MissionFilter, NextBar, NextPress,
    Obligation, ObligationKind, Obligations, ObligationsPress, PressureLevel, PressurePress,
    Recycling, Slot, WaitingCard, card_height, card_width,
};
use clawban_kit::testing::cards;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::Tokens;
use clawban_kit::ui::Button;
use rune::{Cx, El, Tx, col, el, row};

use super::gallery;
use crate::pane::Workbench;

const HEIGHT: f32 = 640.0;

struct Column {
    id: Id,
    title: Rc<str>,
    color: ThemeColor,
    cards: Vec<Id>,
}

/// The board page's state: the "app's" data, and what the kit keeps for it.
pub struct BoardDemo {
    columns: Vec<Column>,
    faces: Rc<HashMap<Id, Rc<CardFace>>>,
    pub state: BoardState,
    selected: Option<Id>,
    pub tinted: bool,
    pub bar: NextBar,
    pub owed: Obligations,
    pub pressure: ContextPressure,
}

impl Default for BoardDemo {
    fn default() -> Self {
        let column = |id: &str, title: &str, color: (f64, f64, f64), cards: &[&str]| Column {
            id: id.into(),
            title: title.into(),
            color: ThemeColor::rgb(color.0, color.1, color.2),
            cards: cards.iter().map(|card| Id::from(*card)).collect(),
        };
        let columns = vec![
            column(
                "backlog",
                "Backlog",
                (0.37, 0.37, 0.39),
                &["backlog", "long", "plain"],
            ),
            column(
                "progress",
                "In Progress",
                (0.70, 0.48, 0.98),
                &["working", "waiting", "starting"],
            ),
            column(
                "review",
                "In Review",
                (0.36, 0.52, 1.0),
                &["review", "stuck", "holding"],
            ),
            column("done", "Done", (0.30, 0.80, 0.52), &["done"]),
            column("canceled", "Canceled", (0.42, 0.42, 0.45), &[]),
        ];
        let faces = cards()
            .into_iter()
            .map(|(name, face)| (Id::from(name), Rc::new(face)))
            .collect();
        let mut demo = Self {
            columns,
            faces: Rc::new(faces),
            state: BoardState::default(),
            selected: None,
            tinted: false,
            bar: bar(),
            owed: owed(),
            pressure: pressure(),
        };
        demo.state.set_columns(demo.data(Tokens::MAC));
        demo
    }
}

fn bar() -> NextBar {
    let waiting = |card: &str, title: &str, headline: &str, failed: bool| WaitingCard {
        card: card.into(),
        title: title.into(),
        headline: headline.into(),
        detail: None,
        failed,
        asks: !failed,
    };
    NextBar {
        waiting: vec![
            waiting(
                "waiting",
                "Run database migration for sessions",
                "Needs your approval",
                false,
            ),
            waiting(
                "stuck",
                "Speed up the board switch",
                "CI failed 3 times",
                true,
            ),
        ],
        inbox: 2,
        mission: Some(MissionFilter {
            title: "Faster sync".into(),
            cards: 8,
            done: 3,
        }),
        working: 1,
        open: 9,
        repo: Some(("shop (main)".into(), "Cards stay where you put them".into())),
        linear: Some(LinearNote::Quiet {
            text: "Linear synced 2 minutes ago".into(),
            help: "Shop".into(),
        }),
        ..NextBar::default()
    }
}

fn owed() -> Obligations {
    let obligation = |kind, title: &str, detail: &str| Obligation {
        kind,
        title: title.into(),
        detail: detail.into(),
    };
    Obligations {
        owed: vec![
            obligation(
                ObligationKind::DeadLetter,
                "“PR #31 merged” never reached the captain",
                "Gave up after 5 tries, 12 minutes ago",
            ),
            obligation(
                ObligationKind::UntriagedInbox,
                "2 inbox items wait for the captain",
                "The oldest has waited 40 minutes",
            ),
        ],
        summary: "1 undelivered · 2 untriaged".into(),
        ..Obligations::default()
    }
}

fn pressure() -> ContextPressure {
    ContextPressure {
        level: PressureLevel::Elevated,
        label: "72% context".into(),
        ratio: "144k / 200k tokens · exact token usage".into(),
        digest: Digest {
            fresh: true,
            summary: "Written by this session, after its last turn.".into(),
            facts: vec![("Written".into(), "4m ago (10:42)".into())],
        },
        recycling: Recycling::Idle,
        open: false,
    }
}

impl BoardDemo {
    /// The columns as the kit wants them, every card as tall as its face makes it.
    fn data(&self, t: Tokens) -> Vec<BoardColumn> {
        let card = |id: &Id| {
            let face = &self.faces[id];
            BoardCard {
                id: id.clone(),
                title: face.title.clone(),
                height: card_height(face, card_width(t), t),
            }
        };
        let column = |column: &Column| BoardColumn {
            id: column.id.clone(),
            title: column.title.clone(),
            color: column.color.color(),
            cards: column.cards.iter().map(card).collect(),
        };
        self.columns.iter().map(column).collect()
    }

    /// The text size changed, and every card's height with it.
    pub fn resize(&mut self, t: Tokens) {
        self.state.set_columns(self.data(t));
    }

    /// The claw with a card on its way across, for a snapshot.
    pub fn pose_flight(&mut self) {
        self.put("backlog", "done", 0);
        self.resize(Tokens::MAC);
        self.state.pose_flight("backlog", [560.0, 150.0], 8.0);
    }

    pub fn pose_drag(&mut self) {
        self.state
            .pose_drag("review", Slot::new("progress", 1), [480.0, 210.0], 6.0);
    }

    fn put(&mut self, card: &str, column: &str, index: usize) {
        for each in &mut self.columns {
            each.cards.retain(|id| **id != *card);
        }
        if let Some(to) = self.columns.iter_mut().find(|each| *each.id == *column) {
            to.cards.insert(index.min(to.cards.len()), card.into());
        }
    }

    fn moved(&mut self, mv: &CardMove) {
        self.put(&mv.card, &mv.to.column, mv.to.index);
    }

    fn change_face(&mut self, card: &Id, change: impl FnOnce(&mut CardFace)) {
        let faces = Rc::make_mut(&mut self.faces);
        let face = faces.entry(card.clone()).or_default();
        change(Rc::make_mut(face));
    }

    fn event(&mut self, event: &BoardEvent, t: Tokens) {
        match event {
            BoardEvent::Card {
                card,
                press: CardPress::Open,
            } => self.selected = (self.selected.as_ref() != Some(card)).then(|| card.clone()),
            BoardEvent::CardNamed { card, title } => {
                self.change_face(card, |face| face.title = title.as_str().into());
            }
            BoardEvent::ColumnNamed { column, name } => {
                if let Some(each) = self.columns.iter_mut().find(|each| each.id == *column) {
                    each.title = name.as_str().into();
                }
            }
            BoardEvent::CardAdded { column, title } => {
                let card: Id = format!("new-{}", self.faces.len()).into();
                self.change_face(&card, |face| *face = CardFace::new(title.as_str()));
                self.put(&card, column, usize::MAX);
            }
            // The rest is the app's: menus, sheets and agents.
            BoardEvent::Card { .. } | BoardEvent::Column { .. } => return,
        }
        self.resize(t);
    }

    /// Sends the first card of every column but the last two on to the next, as an agent finishing work does.
    fn send_on(&mut self, t: Tokens, tx: &mut Tx) {
        let firsts: Vec<(Id, Id)> = self
            .columns
            .windows(2)
            .take(3)
            .filter_map(|pair| Some((pair[0].cards.first()?.clone(), pair[1].id.clone())))
            .collect();
        for (card, column) in firsts {
            self.put(&card, &column, 0);
        }
        let columns = self.data(t);
        self.state.update_columns(columns, &[], false, tx);
    }
}

pub fn view(
    theme: &Rc<Theme>,
    demo: &BoardDemo,
    cx: &mut Cx<Workbench>,
    layer: &mut Vec<El>,
) -> El {
    let width = cx
        .layout("kit-page")
        .map_or(1040.0, |[_, _, width, _]| width);
    let bar = demo.bar.build(theme, width, next_pressed, layer);
    let owed = demo.owed.build(
        theme,
        |w: &mut Workbench, press, _| {
            let owed = &mut gallery(w).board.owed;
            match press {
                ObligationsPress::Toggle(open) => owed.open = open,
                ObligationsPress::RetryOutbox | ObligationsPress::ResendDigest => {
                    owed.owed.clear();
                }
            }
        },
        layer,
    );
    let pressure = demo.pressure.build(
        theme,
        |w: &mut Workbench, press, _| {
            let pressure = &mut gallery(w).board.pressure;
            match press {
                PressurePress::Toggle(open) => pressure.open = open,
                PressurePress::Recycle => {
                    pressure.recycling = Recycling::Done("Recycled to a new session.".into());
                }
                PressurePress::Recheck => pressure.recycling = Recycling::Idle,
            }
        },
        layer,
    );
    let send = Button::secondary("Send cards on")
        .help("Moves the first card of three columns, as a sync does")
        .on_press(|w: &mut Workbench, tx| {
            let gallery = gallery(w);
            gallery.board.send_on(gallery.look.tokens, tx);
        })
        .build(theme);
    let tint = Button::secondary("Color by status")
        .selected(demo.tinted)
        .on_press(|w: &mut Workbench, _| {
            let board = &mut gallery(w).board;
            board.tinted = !board.tinted;
        })
        .build(theme);
    let pills = row()
        .w_full()
        .px(14.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .children(owed)
        .children(pressure)
        .child(el().grow(1.0))
        .child(tint)
        .child(send);
    let faces = demo.faces.clone();
    let tints: HashMap<Id, ThemeColor> = demo
        .columns
        .iter()
        .map(|each| (each.id.clone(), each.color))
        .collect();
    let tinted = demo.tinted;
    let board = Board::new(|w: &mut Workbench| Some(&mut gallery(w).board.state))
        .theme(theme.clone())
        .faces(move |id| faces.get(id).cloned())
        .looks(move |id| ColumnLook {
            done: id == "done",
            tint: tints.get(id).copied().filter(|_| tinted),
            renames: true,
            imports: true,
        })
        .selected(demo.selected.clone())
        .lively(true)
        .on_move(|w: &mut Workbench, mv, _| gallery(w).board.moved(mv))
        .on_event(|w: &mut Workbench, event, _| {
            let gallery = gallery(w);
            gallery.board.event(event, gallery.look.tokens);
        })
        .build(&demo.state, cx);
    col()
        .w_full()
        .child(bar)
        .child(pills)
        .child(col().w_full().h(HEIGHT).child(board))
}

fn next_pressed(w: &mut Workbench, press: NextPress, _: &mut Tx) {
    let board = &mut gallery(w).board;
    match press {
        NextPress::Show(card) => board.selected = Some(card),
        NextPress::More(open) => board.bar.more_open = open,
        NextPress::ClearMission => board.bar.mission = None,
        _ => {}
    }
}
