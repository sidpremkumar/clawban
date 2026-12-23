//! Which columns and cards the board shows, and how each looks.

use std::collections::HashMap;
use std::rc::Rc;

use clawban_domain::board::Board;
use clawban_domain::board::column::{Column, ColumnRole};
use clawban_domain::card::Card;
use clawban_domain::color::HexColor;
use clawban_domain::ids::{CardId, MissionId};
use clawban_engine::query::View;
use clawban_kit::board::{
    BoardCard, BoardColumn, CardFace, ColumnLook, Id, card_height, card_width,
};
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_store::settings::{Appearance, RoleKey};

use super::face::{self, Site};

/// What the user narrowed the board to. Another board starts without it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub search: String,
    pub show_done: bool,
}

impl Filter {
    fn has(&self, column: &Column) -> bool {
        !column.hidden && (self.show_done || !column.role.is_closed())
    }

    /// Whether the search finds a card: by its title, notes, Linear id or labels.
    pub fn finds(&self, card: &Card) -> bool {
        let wanted = self.search.trim().to_lowercase();
        let is_in = |text: &str| text.to_lowercase().contains(&wanted);
        wanted.is_empty()
            || is_in(&card.title)
            || is_in(&card.notes)
            || card.linear_issue().is_some_and(|l| is_in(&l.identifier))
            || card.labels.iter().any(|label| is_in(label))
    }
}

/// The columns on show, left to right.
pub fn shown<'b>(board: &'b Board, filter: &Filter) -> Vec<&'b Column> {
    board.columns.iter().filter(|c| filter.has(c)).collect()
}

/// A column's cards on show, top to bottom.
pub fn cards<'v>(
    view: &'v View,
    column: &Column,
    mission: Option<MissionId>,
    filter: &Filter,
) -> Vec<&'v Card> {
    let mut cards = view.cards_in(column.id, mission);
    cards.retain(|card| filter.finds(card));
    cards
}

/// A column's colour: its own, Linear's, the user's for its kind, or the theme's.
pub fn accent(column: &Column, appearance: &Appearance, theme: &Theme) -> ThemeColor {
    let of_role = appearance.role_colors.get(&RoleKey(column.role)).copied();
    let chosen = column.accent(appearance.sync_linear_status_colors, of_role);
    chosen.map_or_else(|| role_color(column.role, theme), drawn)
}

/// A colour of the domain's as the kit draws it.
pub fn drawn(color: HexColor) -> ThemeColor {
    let [r, g, b] = color.rgb.map(|part| f64::from(part) / 255.0);
    ThemeColor::rgb(r, g, b)
}

/// What a colour picker says of a column: its colour, the one it has without its own, and where that comes from.
pub struct Colors {
    pub shown: ThemeColor,
    pub custom: Option<ThemeColor>,
    pub fallback: ThemeColor,
    pub subtitle: String,
    pub reset: &'static str,
}

impl Colors {
    /// Of a column with this role, the user's own colour and the one Linear gave it.
    pub fn of(
        role: ColumnRole,
        (own, synced): (Option<HexColor>, Option<HexColor>),
        appearance: &Appearance,
        theme: &Theme,
    ) -> Self {
        let custom = own.map(drawn);
        let synced = synced.filter(|_| appearance.sync_linear_status_colors);
        let of_role = appearance.role_colors.get(&RoleKey(role)).copied();
        let fallback = synced.or(of_role);
        let fallback = fallback.map_or_else(|| role_color(role, theme), drawn);
        let subtitle = match (custom, synced) {
            (Some(_), Some(linear)) => format!("Custom (Linear: {linear})"),
            (Some(_), None) => "Custom color".to_owned(),
            (None, Some(linear)) => format!("Synced from Linear ({linear})"),
            (None, None) => format!("Default {} color", role.label()),
        };
        Self {
            shown: custom.unwrap_or(fallback),
            custom,
            fallback,
            subtitle,
            reset: if synced.is_some() {
                "Reset to Linear color"
            } else {
                "Reset to default"
            },
        }
    }
}

/// The theme's own colour for a kind of column. Never amber, orange or red: those mean "you're needed".
pub fn role_color(role: ColumnRole, theme: &Theme) -> ThemeColor {
    let p = &theme.p;
    match role {
        ColumnRole::Triage => p.cyan,
        ColumnRole::Backlog => p.ink().with_alpha(0.35),
        ColumnRole::Todo => p.ink().with_alpha(0.55),
        ColumnRole::InProgress => p.purple,
        ColumnRole::Review => p.blue,
        ColumnRole::Done => p.green,
        ColumnRole::Canceled => p.ink().with_alpha(0.3),
    }
}

/// Each card's face and height. A face that says the same keeps both, so only what changed is measured again.
#[derive(Default)]
pub struct Faces(HashMap<CardId, (Rc<CardFace>, f32)>);

/// What the kit's board is given.
pub struct Drawn {
    pub columns: Vec<BoardColumn>,
    pub faces: Rc<HashMap<Id, Rc<CardFace>>>,
    pub looks: Rc<HashMap<Id, ColumnLook>>,
    pub collapsed: Vec<bool>,
}

impl Faces {
    /// Heights hold for one theme only: call this when it changes.
    pub fn forget(&mut self) {
        self.0.clear();
    }

    pub fn draw(
        &mut self,
        view: &View,
        site: Site<'_>,
        (filter, mission): (&Filter, Option<MissionId>),
        appearance: &Appearance,
        theme: &Theme,
    ) -> Drawn {
        let board = site.on.board;
        let relations = view.board_columns(board.id, mission);
        let relations = relations.map(|b| b.relations).unwrap_or_default();
        let width = card_width(theme.t);
        let mut before = std::mem::take(&mut self.0);
        let (mut faces, mut looks) = (HashMap::new(), HashMap::new());
        let (mut columns, mut collapsed) = (Vec::new(), Vec::new());
        for column in shown(board, filter) {
            let color = accent(column, appearance, theme);
            let id: Id = column.id.to_string().into();
            let drawn = cards(view, column, mission, filter)
                .into_iter()
                .map(|card| {
                    let face = face::card(card, relations.get(&card.id), site);
                    let kept = before.remove(&card.id).filter(|(old, _)| **old == face);
                    let (face, height) = kept.unwrap_or_else(|| {
                        let height = card_height(&face, width, theme.t);
                        (Rc::new(face), height)
                    });
                    self.0.insert(card.id, (face.clone(), height));
                    let (id, title): (Id, _) = (card.id.to_string().into(), face.title.clone());
                    faces.insert(id.clone(), face);
                    BoardCard { id, title, height }
                });
            let drawn: Rc<[BoardCard]> = drawn.collect();
            let look = ColumnLook {
                done: column.role == ColumnRole::Done,
                tint: appearance.status_colors.then_some(color),
                renames: board.linear.is_none(),
                imports: true,
            };
            looks.insert(id.clone(), look);
            collapsed.push(column.collapsed);
            columns.push(BoardColumn {
                id,
                title: column.name.as_str().into(),
                color: color.color(),
                cards: drawn,
            });
        }
        Drawn {
            columns,
            faces: Rc::new(faces),
            looks: Rc::new(looks),
            collapsed,
        }
    }
}
