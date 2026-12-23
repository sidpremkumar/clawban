//! A message's text, read once when it arrives and drawn as often as needed.

use super::Speaker;
use super::pr_badge::pull_request_urls;
use crate::markdown::{AppLink, LinkIndex, Segment, auto_link, segments, split_footer};

/// Longer than this many lines or characters, and some, a message the user sent is cut short.
const EXCERPT_LINES: usize = 12;
const EXCERPT_CHARACTERS: usize = 900;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MessageText {
    /// As it was written, for copying.
    pub(super) source: String,
    pub(super) segments: Vec<Segment>,
    /// The start of a long one: a brief for an agent, a pasted log.
    pub(super) excerpt: Option<Vec<Segment>>,
    /// Where the message's last line led, for a button.
    pub(super) footer: Option<AppLink>,
    pull_requests: Vec<String>,
}

impl MessageText {
    pub fn new(speaker: Speaker, source: &str, index: &LinkIndex) -> Self {
        let read = |text: &str| segments(&auto_link(text, index));
        let (body, footer, excerpt) = match speaker {
            Speaker::User => (source, None, excerpt(source)),
            Speaker::Agent => {
                let (body, footer) = split_footer(source, index.board.as_deref());
                (body, footer, None)
            }
        };
        Self {
            source: source.to_owned(),
            segments: read(body),
            excerpt: excerpt.map(|text| read(&text)),
            footer,
            pull_requests: pull_request_urls(&auto_link(body, index)),
        }
    }

    /// The pull requests it names, whose state the app should have ready.
    pub fn pull_requests(&self) -> &[String] {
        &self.pull_requests
    }

    pub const fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }
}

/// The start of `text`, if it is long.
fn excerpt(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.split('\n').collect();
    if lines.len() <= EXCERPT_LINES + 4 && text.chars().count() <= EXCERPT_CHARACTERS + 300 {
        return None;
    }
    let start = lines[..lines.len().min(EXCERPT_LINES)].join("\n");
    let mut start: String = start.chars().take(EXCERPT_CHARACTERS).collect();
    // Cut inside a fence: close it.
    let open = start.matches("```").count() % 2 == 1;
    if open {
        start.push_str("\n```");
    }
    let start = start.trim();
    Some(format!("{start}{}…", if open { "\n\n" } else { " " }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(text: &str) -> MessageText {
        MessageText::new(Speaker::User, text, &LinkIndex::default())
    }

    #[test]
    fn a_long_message_of_the_users_is_cut_short() {
        assert_eq!(user("Short.").excerpt, None);
        assert_eq!(user(&"line\n".repeat(14)).excerpt, None);
        let long = "line\n".repeat(40);
        assert_eq!(excerpt(&long).map(|text| text.lines().count()), Some(12));
        assert!(excerpt(&"é".repeat(1300)).is_some_and(|text| text.chars().count() == 902));
    }

    #[test]
    fn code_that_is_cut_is_closed() {
        let text = excerpt(&format!("```\n{}```", "x\n".repeat(40)));
        assert!(text.is_some_and(|text| text.ends_with("```\n\n…")));
    }

    #[test]
    fn an_agents_message_is_never_cut_and_loses_its_footer() {
        let id = "11111111-2222-3333-4444-555555555555";
        let source = format!(
            "{}\n[Open in Clawban](clawban://card/{id})",
            "line\n".repeat(40)
        );
        let text = MessageText::new(Speaker::Agent, &source, &LinkIndex::default());
        assert_eq!(text.excerpt, None);
        assert_eq!(text.footer.map(|link| link.id), Some(id.to_owned()));
        assert_eq!(text.source, source);
    }
}
