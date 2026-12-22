//! `clawban://` links as macOS hands them over.
//!
//! Two things are settled here, so nothing behind this file knows of them: a dev build answers to another scheme than the
//! shipped app, and captains had another name in links that are still in old notes and messages.

use clawban_domain::board::link::DeepLink;

const SCHEME: &str = "clawban";
/// The scheme in `rune.toml`, which keeps a dev build from taking the installed app's links.
const DEV_SCHEME: &str = "clawban-runelab";
/// What a board's captain was called first, as the last part of a link.
const FIRST_NAME: &str = "master";

/// What a link opens; `None` when it names nothing.
pub fn parse(link: &str) -> Option<DeepLink> {
    let link = link.trim();
    let (scheme, rest) = link.split_once("://")?;
    if !scheme.eq_ignore_ascii_case(SCHEME) && !scheme.eq_ignore_ascii_case(DEV_SCHEME) {
        return None;
    }
    let end = rest.find(['?', '#']).unwrap_or(rest.len());
    let path = rest[..end].trim_end_matches('/');
    let path = match path.rsplit_once('/') {
        Some((board, last)) if last.eq_ignore_ascii_case(FIRST_NAME) => format!("{board}/captain"),
        _ => path.to_owned(),
    };
    DeepLink::parse(&format!("{SCHEME}://{path}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0B5E4C0A-7C3B-4B52-9A59-6B1C6B1F3A11";

    #[test]
    fn every_form_of_link_opens_its_place_under_both_schemes() {
        let (board, card, mission) = (
            ID.parse().unwrap(),
            ID.parse().unwrap(),
            ID.parse().unwrap(),
        );
        let forms = [
            (format!("board/{ID}"), DeepLink::Board(board)),
            (format!("board/{ID}/mate"), DeepLink::Captain(board)),
            (format!("board/{ID}/master"), DeepLink::Captain(board)),
            (format!("board/{ID}/inbox"), DeepLink::Inbox(board)),
            (format!("card/{ID}"), DeepLink::Card(card)),
            (format!("card/{ID}/chat"), DeepLink::AgentChat(card)),
            (format!("mission/{ID}"), DeepLink::Mission(mission)),
        ];
        for (path, expected) in forms {
            for scheme in ["clawban", "clawban-runelab", "CLAWBAN"] {
                let link = format!("{scheme}://{path}");
                assert_eq!(parse(&link), Some(expected), "{link}");
            }
        }
    }

    #[test]
    fn the_old_name_is_read_however_the_link_ends() {
        let expected = Some(DeepLink::Captain(ID.parse().unwrap()));
        for end in [
            "master",
            "Master",
            "master/",
            "master?from=note",
            "master#top",
        ] {
            assert_eq!(
                parse(&format!("clawban://board/{ID}/{end}")),
                expected,
                "{end}"
            );
        }
    }

    #[test]
    fn other_links_open_nothing() {
        for link in [
            "",
            "clawban://",
            "clawban://board",
            "clawban://board/not-an-id",
            "clawban://settings/1",
            "https://example.com/board/0B5E4C0A-7C3B-4B52-9A59-6B1C6B1F3A11",
        ] {
            assert_eq!(parse(link), None, "{link}");
        }
    }
}
