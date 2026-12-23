//! What a page tells the app. Everything here comes from untrusted HTML: it is decoded into these types at the edge,
//! and whatever doesn't fit is refused.

use serde::Deserialize;
use serde_json::Value;

/// A `clawban` message, posted by the runtime the page is given.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum PageMessage {
    /// The page asks for a link to be opened: a click on one, or `clawban.open`. Nothing has opened it yet. It only
    /// comes right after a real click, and once for each.
    Open { link: String },
    /// `clawban.query(name)`. Answer with [`WebView::reply`](super::WebView::reply).
    Query {
        id: u32,
        name: String,
        #[serde(default = "one_hour")]
        range: String,
    },
}

fn one_hour() -> String {
    "1h".to_owned()
}

/// A part of the page the user ⌘-clicked.
#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    /// What it says (its `data-ask`, `aria-label` or visible text), cut to 280 characters.
    pub text: String,
    /// A short CSS path to it, so the captain can find it in the page's HTML.
    pub selector: String,
    pub tag: String,
}

/// Why a message was not passed on.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum MessageError {
    #[error("it came from a frame inside the page")]
    NotMainFrame,
    #[error("it wants a link opened, and the user didn't click")]
    NoClick,
    #[error("it isn't a message this app knows: {0}")]
    Unreadable(String),
}

/// Something that happened in a web view.
#[derive(Clone, Debug, PartialEq)]
pub enum PageEvent {
    Loaded,
    LoadFailed(String),
    Message(PageMessage),
    Picked(Pick),
    /// The page tried to go somewhere else. `clicked` is true for a link the user clicked, not for one
    /// a script did.
    NavigationRefused {
        url: String,
        clicked: bool,
    },
    /// The page tried to open a window or tab.
    WindowRefused {
        url: String,
    },
    MessageRefused(MessageError),
}

/// The names page scripts post to.
pub(super) const CLAWBAN: &str = "clawban";
pub(super) const PICK: &str = "clawbanPick";

/// The event for a message posted to the handler `name`.
pub(super) fn decode(name: &str, main_frame: bool, body: Value) -> PageEvent {
    let decoded = if !main_frame {
        Err(MessageError::NotMainFrame)
    } else if name == PICK {
        Pick::decode(body).map(PageEvent::Picked)
    } else {
        serde_json::from_value(body)
            .map(PageEvent::Message)
            .map_err(|error| MessageError::Unreadable(error.to_string()))
    };
    decoded.unwrap_or_else(PageEvent::MessageRefused)
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum RawPick {
    Pick {
        #[serde(default)]
        text: String,
        #[serde(default)]
        selector: String,
        #[serde(default)]
        tag: String,
    },
}

impl Pick {
    fn decode(body: Value) -> Result<Self, MessageError> {
        let RawPick::Pick {
            text,
            selector,
            tag,
        } = serde_json::from_value(body)
            .map_err(|error| MessageError::Unreadable(error.to_string()))?;
        let cut = |text: &str, length| text.trim().chars().take(length).collect::<String>();
        let pick = Self {
            text: cut(&text, 280),
            selector: cut(&selector, 200),
            tag: cut(&tag, 20),
        };
        if pick.text.is_empty() && pick.selector.is_empty() {
            return Err(MessageError::Unreadable("the pick is empty".to_owned()));
        }
        Ok(pick)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn decodes_what_the_runtime_posts() {
        let open = json!({"type": "open", "link": "clawban://x"});
        assert_eq!(
            decode(CLAWBAN, true, open),
            PageEvent::Message(PageMessage::Open {
                link: "clawban://x".into()
            })
        );
        let query = json!({"type": "query", "id": 3, "name": "cpu"});
        assert_eq!(
            decode(CLAWBAN, true, query),
            PageEvent::Message(PageMessage::Query {
                id: 3,
                name: "cpu".into(),
                range: "1h".into()
            })
        );
    }

    #[test]
    fn a_message_from_another_frame_is_refused_whatever_it_says() {
        for name in [CLAWBAN, PICK] {
            let body = json!({"type": "open", "link": "clawban://x"});
            assert_eq!(
                decode(name, false, body),
                PageEvent::MessageRefused(MessageError::NotMainFrame)
            );
        }
    }

    #[test]
    fn messages_of_the_wrong_shape_are_refused() {
        for body in [
            json!(null),
            json!("open"),
            json!({"type": "open"}),
            json!({"type": "open", "link": 4}),
            json!({"type": "query", "id": -1, "name": "a"}),
            json!({"type": "delete", "link": "x"}),
        ] {
            let event = decode(CLAWBAN, true, body.clone());
            assert!(
                matches!(
                    event,
                    PageEvent::MessageRefused(MessageError::Unreadable(_))
                ),
                "{body}: {event:?}"
            );
        }
    }

    #[test]
    fn pick_from_message() {
        let pick = |body| match decode(PICK, true, body) {
            PageEvent::Picked(pick) => Some(pick),
            _ => None,
        };
        let selector = "g.nk-node:nth-of-type(2)";
        assert_eq!(
            pick(
                json!({"type": "pick", "text": "  S1 #27266 (draft)  ", "selector": selector, "tag": "g"})
            ),
            Some(Pick {
                text: "S1 #27266 (draft)".into(),
                selector: selector.into(),
                tag: "g".into()
            })
        );
        assert_eq!(pick(json!({"type": "query", "text": "x"})), None);
        assert_eq!(
            pick(json!({"type": "pick", "text": " ", "selector": ""})),
            None
        );
        assert_eq!(pick(json!("pick")), None);
        let long = pick(json!({"type": "pick", "text": "a".repeat(900)}));
        assert_eq!(long.map(|pick| pick.text.len()), Some(280));
    }
}
