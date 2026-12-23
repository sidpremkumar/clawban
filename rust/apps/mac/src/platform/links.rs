//! `clawban://` links as macOS hands them over. A dev build answers to another scheme than the shipped app, which nothing
//! behind this file knows of.

use clawban_domain::board::link::DeepLink;

const SCHEME: &str = "clawban";
/// The scheme `scripts/bundle-mac.sh` gives a build that isn't made to ship, so that it doesn't take the installed app's
/// links.
const DEV_SCHEME: &str = "clawban-runelab";

/// What a link opens; `None` when it names nothing.
pub fn parse(link: &str) -> Option<DeepLink> {
    match link.trim().split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case(DEV_SCHEME) => {
            DeepLink::parse(&format!("{SCHEME}://{rest}"))
        }
        _ => DeepLink::parse(link),
    }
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
