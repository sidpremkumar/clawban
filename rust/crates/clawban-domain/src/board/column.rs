//! A board's columns: what each means, its colour and its place.

use serde::{Deserialize, Serialize};

use crate::color::HexColor;
use crate::ids::{ColumnId, LinearStateId};

/// What a column means, whatever it's called. Linear's workflow states map onto these, and agents' progress moves
/// cards between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ColumnRole {
    Triage,
    Backlog,
    Todo,
    InProgress,
    Review,
    Done,
    Canceled,
}

/// A Linear workflow state's type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinearStateKind {
    Triage,
    Backlog,
    Unstarted,
    Started,
    Completed,
    Canceled,
    /// One Linear added since.
    #[serde(other)]
    Other,
}

/// A state of a Linear team's workflow.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LinearState {
    pub id: LinearStateId,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: LinearStateKind,
}

impl LinearState {
    fn reads_as_review(&self) -> bool {
        self.name.to_lowercase().contains("review")
    }

    /// The column role this state maps onto.
    pub fn role(&self) -> ColumnRole {
        match self.kind {
            LinearStateKind::Triage => ColumnRole::Triage,
            LinearStateKind::Backlog => ColumnRole::Backlog,
            LinearStateKind::Started if self.reads_as_review() => ColumnRole::Review,
            LinearStateKind::Started => ColumnRole::InProgress,
            LinearStateKind::Completed => ColumnRole::Done,
            LinearStateKind::Canceled => ColumnRole::Canceled,
            LinearStateKind::Unstarted | LinearStateKind::Other => ColumnRole::Todo,
        }
    }
}

impl ColumnRole {
    /// Every role, in board order.
    pub const ALL: [Self; 7] = [
        Self::Triage,
        Self::Backlog,
        Self::Todo,
        Self::InProgress,
        Self::Review,
        Self::Done,
        Self::Canceled,
    ];

    /// What the user calls it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Triage => "Triage",
            Self::Backlog => "Backlog",
            Self::Todo => "To Do",
            Self::InProgress => "In Progress",
            Self::Review => "In Review",
            Self::Done => "Done",
            Self::Canceled => "Canceled",
        }
    }

    /// Done or Canceled: the work is closed.
    pub const fn is_closed(self) -> bool {
        matches!(self, Self::Done | Self::Canceled)
    }

    /// The state a card in a column with this role belongs in: the first of the matching type. In Progress and In Review
    /// share Linear's "started" type and are told apart by name when they can be.
    pub fn linear_state(self, states: &[LinearState]) -> Option<&LinearState> {
        let kind = match self {
            Self::Triage => LinearStateKind::Triage,
            Self::Backlog => LinearStateKind::Backlog,
            Self::Todo => LinearStateKind::Unstarted,
            Self::InProgress | Self::Review => LinearStateKind::Started,
            Self::Done => LinearStateKind::Completed,
            Self::Canceled => LinearStateKind::Canceled,
        };
        let mut of_kind = states.iter().filter(|s| s.kind == kind);
        of_kind
            .clone()
            .find(|s| s.role() == self)
            .or_else(|| of_kind.next())
    }
}

/// A column of a board.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub id: ColumnId,
    pub name: String,
    pub role: ColumnRole,
    /// The Linear workflow state this column mirrors.
    #[serde(
        rename = "linearStateID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub linear_state_id: Option<LinearStateId>,
    #[serde(
        default,
        deserialize_with = "HexColor::lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub color_hex: Option<HexColor>,
    #[serde(default)]
    pub hidden: bool,
    /// Shown as a narrow strip.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub collapsed: bool,
    /// The colour the user picked, over any other.
    #[serde(
        default,
        deserialize_with = "HexColor::lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub custom_color_hex: Option<HexColor>,
    /// `color_hex` came from Linear although no single state is behind the column (a board across teams).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub color_from_linear: bool,
}

impl Column {
    /// A plain column.
    pub fn new(id: ColumnId, name: impl Into<String>, role: ColumnRole) -> Self {
        Self {
            id,
            name: name.into(),
            role,
            linear_state_id: None,
            color_hex: None,
            hidden: false,
            collapsed: false,
            custom_color_hex: None,
            color_from_linear: false,
        }
    }

    /// The colour Linear gave the column. Old personal boards saved a colour nothing used; it doesn't count.
    pub fn synced_color(&self) -> Option<HexColor> {
        self.color_hex
            .filter(|_| self.linear_state_id.is_some() || self.color_from_linear)
    }

    /// The column's colour: the user's pick, else Linear's, else the user's colour for its role. `None` leaves it to the
    /// theme.
    pub fn accent(
        &self,
        sync_linear_colors: bool,
        custom_for_role: Option<HexColor>,
    ) -> Option<HexColor> {
        self.custom_color_hex
            .or(self.synced_color().filter(|_| sync_linear_colors))
            .or(custom_for_role)
    }
}

/// Moves `moving` to position `index` among the `shown` columns; columns off screen keep their places. Moving right lands
/// just after the shown column it passes, moving left just before it. `None` when nothing would move.
pub fn reordered(
    all: &[ColumnId],
    shown: &[ColumnId],
    moving: ColumnId,
    index: usize,
) -> Option<Vec<ColumnId>> {
    let place = |list: &[ColumnId], id: ColumnId| list.iter().position(|c| *c == id);
    let source = place(shown, moving)?;
    place(all, moving)?;
    let others: Vec<_> = shown.iter().copied().filter(|c| *c != moving).collect();
    let index = index.min(others.len());
    if index == source {
        return None;
    }
    let mut out: Vec<_> = all.iter().copied().filter(|c| *c != moving).collect();
    let at = if index > source {
        place(&out, others[index - 1])? + 1
    } else {
        place(&out, others[index])?
    };
    out.insert(at, moving);
    Some(out)
}
