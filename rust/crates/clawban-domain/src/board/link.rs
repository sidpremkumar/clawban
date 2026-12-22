//! `clawban://` links to a board, card or mission.

use std::fmt;

use url::Url;

use crate::ids::{BoardId, CanvasId, CardId, MissionId};

/// Something a `clawban://` link opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeepLink {
    Board(BoardId),
    /// The board's captain panel.
    Captain(BoardId),
    /// The captain panel with its inbox open.
    Inbox(BoardId),
    Card(CardId),
    /// A card's agent chat.
    AgentChat(CardId),
    Mission(MissionId),
}

fn parts(text: &str) -> Option<Vec<String>> {
    let url = Url::parse(text.trim())
        .ok()
        .filter(|u| u.scheme() == "clawban")?;
    let path = url
        .path()
        .split('/')
        .filter(|p| !p.is_empty())
        .map(str::to_owned);
    // clawban://board/<id> reads as host "board", path "/<id>".
    Some(
        url.host_str()
            .map(str::to_lowercase)
            .into_iter()
            .chain(path)
            .collect(),
    )
}

impl DeepLink {
    /// Reads a link; `None` when it names nothing.
    pub fn parse(text: &str) -> Option<Self> {
        let parts = parts(text)?;
        let id = parts.get(1)?;
        let view = parts.get(2).map(|v| v.to_lowercase());
        match parts.first()?.as_str() {
            "board" => {
                let id = id.parse().ok()?;
                Some(match view.as_deref() {
                    // Captains were called masters, then mates.
                    Some("mate" | "captain" | "master") => Self::Captain(id),
                    Some("inbox") => Self::Inbox(id),
                    _ => Self::Board(id),
                })
            }
            "card" => {
                let id = id.parse().ok()?;
                Some(if view.as_deref() == Some("chat") {
                    Self::AgentChat(id)
                } else {
                    Self::Card(id)
                })
            }
            "mission" => id.parse().ok().map(Self::Mission),
            // A canvas opens the board it's on.
            "canvas" => id.parse().ok().map(Self::Board),
            _ => None,
        }
    }

    /// A Markdown link for an agent to hand to the user.
    pub fn markdown(self) -> String {
        format!("[Open in Clawban]({self})")
    }
}

impl fmt::Display for DeepLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Board(id) => write!(f, "clawban://board/{id}"),
            Self::Captain(id) => write!(f, "clawban://board/{id}/mate"),
            Self::Inbox(id) => write!(f, "clawban://board/{id}/inbox"),
            Self::Card(id) => write!(f, "clawban://card/{id}"),
            Self::AgentChat(id) => write!(f, "clawban://card/{id}/chat"),
            Self::Mission(id) => write!(f, "clawban://mission/{id}"),
        }
    }
}

/// `clawban://canvas/<board>/<canvas>`.
pub fn canvas_link(board: BoardId, canvas: &CanvasId) -> String {
    let encoded: String = canvas
        .as_str()
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!("clawban://canvas/{board}/{encoded}")
}

/// The board and canvas a [`canvas_link`] names. Canvas ids that [`CanvasId::is_valid`] accepts in ASCII come back
/// unchanged.
pub fn parse_canvas_link(text: &str) -> Option<(BoardId, CanvasId)> {
    match parts(text)?.as_slice() {
        [kind, board, canvas] if kind == "canvas" => {
            Some((board.parse().ok()?, CanvasId::new(canvas)))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_captains_first_name_is_read_however_the_link_ends() {
        let id: BoardId = "0B5E4C0A-7C3B-4B52-9A59-6B1C6B1F3A11".parse().unwrap();
        for end in [
            "master",
            "Master",
            "master/",
            "master?from=note",
            "master#top",
        ] {
            let link = format!("clawban://board/{id}/{end}");
            assert_eq!(DeepLink::parse(&link), Some(DeepLink::Captain(id)), "{end}");
        }
    }
}
