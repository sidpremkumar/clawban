//! `clawban://` links in a message. Their ids stay text here; the app looks them up.

use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AppPlace {
    Board,
    /// A board's captain.
    Captain,
    /// A board's captain with the inbox open.
    Inbox,
    Card,
    /// A card's agent chat.
    AgentChat,
    Mission,
}

/// A link to something in Clawban.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AppLink {
    pub place: AppPlace,
    /// The id of the board, card or mission, in capitals as Clawban writes them.
    pub id: String,
}

impl AppLink {
    pub fn new(place: AppPlace, id: &str) -> Self {
        Self {
            place,
            id: id.to_uppercase(),
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        let url = Url::parse(text).ok()?;
        // `clawban://board/<id>` has the host `board` and the path `/<id>`.
        let host = url.host_str().map(str::to_lowercase);
        let path = url.path().split('/').filter(|part| !part.is_empty());
        let parts: Vec<String> = host.into_iter().chain(path.map(str::to_owned)).collect();
        let [kind, id, rest @ ..] = parts.as_slice() else {
            return None;
        };
        if url.scheme() != "clawban" || !is_id(id) {
            return None;
        }
        let view = rest.first().map(|view| view.to_lowercase());
        let place = match (kind.to_lowercase().as_str(), view.as_deref()) {
            // Captains were called masters and mates once.
            ("board", Some("captain" | "mate" | "master")) => AppPlace::Captain,
            ("board", Some("inbox")) => AppPlace::Inbox,
            // A canvas opens the board it is on.
            ("board" | "canvas", _) => AppPlace::Board,
            ("card", Some("chat")) => AppPlace::AgentChat,
            ("card", _) => AppPlace::Card,
            ("mission", _) => AppPlace::Mission,
            _ => return None,
        };
        Some(Self::new(place, id))
    }

    pub fn url(&self) -> String {
        let id = &self.id;
        match self.place {
            AppPlace::Board => format!("clawban://board/{id}"),
            AppPlace::Captain => format!("clawban://board/{id}/mate"),
            AppPlace::Inbox => format!("clawban://board/{id}/inbox"),
            AppPlace::Card => format!("clawban://card/{id}"),
            AppPlace::AgentChat => format!("clawban://card/{id}/chat"),
            AppPlace::Mission => format!("clawban://mission/{id}"),
        }
    }

    /// What a bare link to it reads as in a chat.
    pub const fn label(&self) -> &'static str {
        match self.place {
            AppPlace::Board => "Open board",
            AppPlace::Captain => "Open captain",
            AppPlace::Inbox => "Open inbox",
            AppPlace::Card => "Open card",
            AppPlace::AgentChat => "Open agent chat",
            AppPlace::Mission => "Open mission",
        }
    }
}

/// A UUID, in groups of 8, 4, 4, 4 and 12 digits.
pub(crate) fn is_id(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.iter().map(|group| group.len()).eq([8, 4, 4, 4, 12])
        && groups
            .iter()
            .all(|group| group.bytes().all(|b| b.is_ascii_hexdigit()))
}

const FOOTER: &str = "[Open in Clawban](";

/// Takes the "Open in Clawban" line off the end of a message. It is written for T3 Code and notifications: in
/// Clawban's own chat it is dropped when the text links there already or it leads to this very chat (`board`), and
/// otherwise comes back as a link for a button.
pub fn split_footer<'t>(text: &'t str, board: Option<&str>) -> (&'t str, Option<AppLink>) {
    let trimmed = text.trim();
    let found = trimmed.rsplit_once(FOOTER).and_then(|(before, rest)| {
        let link = AppLink::parse(rest.strip_suffix(')')?)?;
        // Only on a line of its own: at the end of a sentence it is part of the sentence.
        let alone = before.trim_end_matches(' ').ends_with('\n');
        let body = before.trim();
        (alone && !body.is_empty()).then_some((body, link))
    });
    let Some((body, link)) = found else {
        return (text, None);
    };
    let said = body.to_lowercase().contains(&link.url().to_lowercase());
    let is_here = matches!(link.place, AppPlace::Board | AppPlace::Captain)
        && board.is_some_and(|board| board.eq_ignore_ascii_case(&link.id));
    (body, (!said && !is_here).then_some(link))
}
