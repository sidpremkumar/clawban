//! Back and Forward: the places the user was, as a browser keeps them.

use clawban_domain::ids::{BoardId, CardId, MissionId};
use clawban_engine::command::{PanelEdit, UiCommand};
use clawban_engine::query::View;
use clawban_store::settings::ui_state::{CaptainPanel, UiState};

/// What a board's captain panel is on: the chat of a mission (`None`: the board's own), the message board, or an agent's
/// chat, docked or as the Shipping Yard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CaptainSpot {
    pub mission: Option<MissionId>,
    pub crew_open: bool,
    pub agent_card: Option<CardId>,
    pub shipping_yard: bool,
}

impl CaptainSpot {
    pub fn of(panel: &CaptainPanel) -> Self {
        Self {
            mission: panel.mission,
            crew_open: panel.crew_open,
            agent_card: panel.agent_card,
            shipping_yard: panel.shipping_yard,
        }
    }

    pub fn on(ui: &UiState, board: BoardId) -> Self {
        let panel = ui.boards.captain_panels.get(&board);
        panel.map(Self::of).unwrap_or_default()
    }

    /// Whether another conversation is on, docked or not.
    fn differs_in_chat(self, other: Self) -> bool {
        (self.mission, self.crew_open, self.agent_card)
            != (other.mission, other.crew_open, other.agent_card)
    }

    /// The commands that put a board's panel back on this spot. A conversation that wasn't on show is opened, unless the
    /// Shipping Yard shows it, so going back is always seen.
    pub fn show(self, board: BoardId, now: Self) -> Vec<UiCommand> {
        let panel = |edit| UiCommand::Panel { board, edit };
        let mut commands = Vec::new();
        if self.shipping_yard != now.shipping_yard {
            commands.push(panel(PanelEdit::ShippingYard(self.shipping_yard)));
        }
        if self.differs_in_chat(now) {
            commands.push(panel(PanelEdit::Select(self.mission)));
            if self.crew_open {
                commands.push(panel(PanelEdit::ShowCrew(true)));
            }
            commands.extend(self.agent_card.map(UiCommand::OpenAgentChat));
            if !self.shipping_yard {
                commands.push(panel(PanelEdit::Open(true)));
            }
        }
        commands
    }
}

/// Where the user is: the board on show, the card open on it, and what its captain panel is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub board: Option<BoardId>,
    pub card: Option<CardId>,
    pub captain: Option<CaptainSpot>,
    /// The Bridge is on show over the board.
    pub bridge: bool,
}

impl Place {
    /// The place as it can be shown now: `None` when its board is gone, without what else is gone.
    pub fn resolve(self, view: &View) -> Option<Self> {
        let board = self.board.and_then(|id| view.board(id));
        let Some(board) = board else {
            // The Bridge needs no board of its own.
            return self.bridge.then(|| Self {
                bridge: true,
                ..Self::default()
            });
        };
        let is_here = |card: &CardId| view.card(*card).is_some_and(|c| c.board_id == board.id);
        let captain = self.captain.map(|spot| CaptainSpot {
            mission: spot
                .mission
                .filter(|id| view.missions_on(board.id).iter().any(|m| m.id == *id)),
            agent_card: spot.agent_card.filter(is_here),
            shipping_yard: spot.shipping_yard && board.captain.is_some(),
            crew_open: spot.crew_open,
        });
        Some(Self {
            card: self.card.filter(is_here),
            captain,
            ..self
        })
    }
}

/// A back and forward list.
#[derive(Clone, Debug, Default)]
pub struct NavStack {
    places: Vec<Place>,
    index: usize,
}

impl NavStack {
    /// The most places kept.
    pub const LIMIT: usize = 100;

    pub fn current(&self) -> Option<Place> {
        self.places.get(self.index).copied()
    }

    pub const fn can_go_back(&self) -> bool {
        self.index > 0
    }

    pub const fn can_go_forward(&self) -> bool {
        self.index + 1 < self.places.len()
    }

    /// The user is now at `place`. Where it is the current place already, as after going back, nothing changes; anywhere
    /// else drops the forward list.
    pub fn visit(&mut self, place: Place) {
        if self.current() == Some(place) {
            return;
        }
        self.places.truncate(self.index + 1);
        self.places.push(place);
        let extra = self.places.len().saturating_sub(Self::LIMIT);
        self.places.drain(..extra);
        self.index = self.places.len() - 1;
    }

    /// Goes one place back, past places `resolve` has no answer for and those that come to where the user is already.
    /// Returns where it landed; `None`, staying put, when there is nowhere to go.
    pub fn back(&mut self, resolve: impl Fn(Place) -> Option<Place>) -> Option<Place> {
        let behind = (0..self.index).rev();
        self.step(behind, resolve)
    }

    pub fn forward(&mut self, resolve: impl Fn(Place) -> Option<Place>) -> Option<Place> {
        let ahead = self.index + 1..self.places.len();
        self.step(ahead, resolve)
    }

    fn step(
        &mut self,
        mut indexes: impl Iterator<Item = usize>,
        resolve: impl Fn(Place) -> Option<Place>,
    ) -> Option<Place> {
        let here = self.current();
        let (index, place) = indexes.find_map(|index| {
            let place = resolve(self.places[index])?;
            (Some(place) != here).then_some((index, place))
        })?;
        self.places[index] = place;
        self.index = index;
        Some(place)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(n: u8) -> Place {
        Place {
            board: Some(BoardId::from_bytes([n; 16])),
            ..Place::default()
        }
    }

    fn walked(places: &[Place]) -> NavStack {
        let mut stack = NavStack::default();
        for place in places {
            stack.visit(*place);
        }
        stack
    }

    #[test]
    fn back_and_forward_walk_the_visited_places() {
        let mut s = walked(&[at(1), at(2), at(3)]);
        assert_eq!(s.back(Some), Some(at(2)));
        assert_eq!(s.back(Some), Some(at(1)));
        assert_eq!(s.back(Some), None);
        assert_eq!(s.forward(Some), Some(at(2)));
        assert_eq!(s.forward(Some), Some(at(3)));
        assert_eq!(s.forward(Some), None);
    }

    #[test]
    fn visiting_the_current_place_adds_nothing() {
        let mut s = walked(&[at(1), at(1)]);
        assert!(!s.can_go_back());
        s.visit(at(2));
        s.visit(at(3));
        s.back(Some);
        s.visit(at(2));
        assert!(s.can_go_forward());
    }

    #[test]
    fn visiting_after_back_drops_the_forward_list() {
        let mut s = walked(&[at(1), at(2)]);
        s.back(Some);
        s.visit(at(3));
        assert!(!s.can_go_forward());
        assert_eq!(s.back(Some), Some(at(1)));
    }

    #[test]
    fn back_skips_places_that_are_gone() {
        let mut s = walked(&[at(1), at(2), at(3)]);
        assert_eq!(s.back(|p| (p != at(2)).then_some(p)), Some(at(1)));
        // Asked afresh each time.
        assert_eq!(s.forward(Some), Some(at(2)));
    }

    #[test]
    fn back_stays_put_when_everything_behind_is_gone() {
        let mut s = walked(&[at(1), at(2)]);
        assert_eq!(s.back(|_| None), None);
        assert_eq!(s.current(), Some(at(2)));
    }

    #[test]
    fn back_skips_places_that_come_to_where_you_are() {
        let with_card = Place {
            card: Some(CardId::from_bytes([9; 16])),
            ..at(2)
        };
        let mut s = walked(&[at(1), with_card, at(2)]);
        let without_card = |p: Place| Some(Place { card: None, ..p });
        assert_eq!(s.back(without_card), Some(at(1)));
    }

    #[test]
    fn only_the_latest_places_are_kept() {
        let mut s = NavStack::default();
        for n in 0..NavStack::LIMIT + 20 {
            s.visit(at(u8::try_from(n).unwrap()));
        }
        assert_eq!(s.places.len(), NavStack::LIMIT);
        assert!(!s.can_go_forward());
    }

    #[test]
    fn switching_the_captains_chat_is_a_place_to_go_back_to() {
        let on = |mission| Place {
            captain: Some(CaptainSpot {
                mission,
                ..CaptainSpot::default()
            }),
            ..at(1)
        };
        let mut s = walked(&[on(None), on(Some(MissionId::from_bytes([5; 16])))]);
        assert!(s.can_go_back());
        assert_eq!(s.back(Some), Some(on(None)));
    }
}
