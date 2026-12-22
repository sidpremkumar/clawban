//! A right-click on a message: copy one of its links, or all of it.

use clawban_domain::ids::ThreadId;
use clawban_kit::chat::{ChatBlock, ItemKind};
use clawban_kit::markdown::{Block, Inline, InlineLink, Segment, Table, segments};
use rune::{El, PopupItem, PopupMenu};

use crate::shell::state::AppState;

/// How long a link's name gets in the menu.
const NAME: usize = 40;
/// What ends a sentence, not an address.
const CLOSING: [char; 12] = ['.', ',', ';', ':', '!', '?', '\'', '"', '>', '*', '_', '~'];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub label: String,
    pub url: String,
}

/// Every link of a message once, in reading order: the ones with a name and bare addresses. Code is left out.
pub fn links(markdown: &str) -> Vec<Link> {
    let mut found = Vec::new();
    for segment in segments(markdown) {
        match segment {
            Segment::Blocks(blocks) => blocks.iter().for_each(|block| in_block(block, &mut found)),
            Segment::Table(table) => in_table(&table, &mut found),
        }
    }
    found
}

fn in_block(block: &Block, found: &mut Vec<Link>) {
    match block {
        Block::Heading { text, .. } | Block::Paragraph(text) | Block::Quote(text) => {
            in_line(text, found);
        }
        Block::List(items) => items.iter().for_each(|item| in_line(&item.text, found)),
        Block::Media(_) | Block::Code { .. } | Block::Rule => {}
    }
}

fn in_table(table: &Table, found: &mut Vec<Link>) {
    let cells = table.header.iter().chain(table.rows.iter().flatten());
    cells.for_each(|cell| in_line(cell, found));
}

fn in_line(markdown: &str, found: &mut Vec<Link>) {
    let line = Inline::parse(markdown);
    // The kit ends a bare address at its first `)`, which can be a part of it, so those are found here.
    let is_bare = |link: &InlineLink| {
        line.text[link.range.clone()] == link.url && link.url.starts_with("http")
    };
    let links = || line.links.iter().filter(|link| !is_bare(link));
    let named = links().map(|link| {
        let label = &line.text[link.range.clone()];
        (link.range.start, label, link.url.as_str())
    });
    let is_named = |at: usize| links().any(|link| link.range.contains(&at));
    let bare = bare(&line.text)
        .into_iter()
        .filter(|(at, _)| !is_named(*at));
    let mut all: Vec<_> = named.chain(bare.map(|(at, url)| (at, url, url))).collect();
    all.sort_by_key(|(at, ..)| *at);
    for (_, label, url) in all {
        if found.iter().any(|link| link.url == url) {
            continue;
        }
        found.push(Link {
            label: if label.is_empty() { url } else { label }.to_owned(),
            url: url.to_owned(),
        });
    }
}

/// The web addresses written out in `text`, and where each starts.
fn bare(text: &str) -> Vec<(usize, &str)> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find("http").map(|at| from + at) {
        let rest = &text[at..];
        let end = rest.find(|c: char| c.is_whitespace() || matches!(c, '<' | '|' | '`'));
        let mut url = rest[..end.unwrap_or(rest.len())].trim_end_matches(CLOSING);
        while url.ends_with(')') && url.matches(')').count() > url.matches('(').count() {
            url = url[..url.len() - 1].trim_end_matches(CLOSING);
        }
        let host = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"));
        if host.is_some_and(|host| !host.is_empty()) {
            found.push((at, url));
            from = at + url.len();
        } else {
            from = at + "http".len();
        }
    }
    found
}

/// What the menu calls a link.
pub fn title(link: &Link, among: usize) -> String {
    if among == 1 {
        return "Copy Link".to_owned();
    }
    let name = clawban_domain::chat::text::one_line(&link.label, NAME);
    format!("Copy Link: {name}")
}

/// The menu for a message.
pub fn menu(markdown: &str) -> PopupMenu {
    let links = links(markdown);
    let items = links.iter().enumerate();
    let items = items.map(|(at, link)| PopupItem::new(at.to_string(), title(link, links.len())));
    let mut menu = PopupMenu::new().items(items);
    if !links.is_empty() {
        menu = menu.separator();
    }
    menu.item(PopupItem::new(MESSAGE, "Copy Message"))
}

const MESSAGE: &str = "message";

/// What picking `id` in the menu of `markdown` copies.
pub fn picked(markdown: &str, id: &str) -> Option<String> {
    if id == MESSAGE {
        return Some(markdown.to_owned());
    }
    let at: usize = id.parse().ok()?;
    links(markdown).into_iter().nth(at).map(|link| link.url)
}

/// Gives the row of a message in `thread` its menu.
pub fn on(row: El, block: &ChatBlock, thread: &ThreadId) -> El {
    let ChatBlock::Item(item) = block else {
        return row;
    };
    if !matches!(item.kind, ItemKind::Message { .. }) {
        return row;
    }
    let (id, thread) = (item.id.clone(), thread.clone());
    row.on_secondary_press(move |app: &mut AppState, press, tx| {
        let chat = app.chats().and_then(|chats| chats.get(&thread));
        let Some(text) = chat.and_then(|chat| chat.words_of(&id)).map(str::to_owned) else {
            return;
        };
        tx.popup_menu(menu(&text), press, move |_: &mut AppState, id, tx| {
            if let Some(words) = id.and_then(|id| picked(&text, id)) {
                tx.copy(words);
            }
        });
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn urls(markdown: &str) -> Vec<String> {
        links(markdown).into_iter().map(|link| link.url).collect()
    }

    #[test]
    fn a_link_keeps_its_name() {
        let found = links("See [the PR](https://github.com/o/r/pull/1) now.");
        let link = Link {
            label: "the PR".to_owned(),
            url: "https://github.com/o/r/pull/1".to_owned(),
        };
        assert_eq!(found, [link]);
    }

    #[test]
    fn a_bare_address_is_found() {
        assert_eq!(
            urls("Docs at https://example.com/a?b=1 for you"),
            ["https://example.com/a?b=1"]
        );
        assert_eq!(
            urls("(see https://x.test/a_(b)), or http://"),
            ["https://x.test/a_(b)"]
        );
        assert_eq!(urls("Ends here: https://x.test/a."), ["https://x.test/a"]);
    }

    #[test]
    fn a_link_is_listed_once_and_in_order() {
        let text = "[a](https://x.test/1) then https://x.test/2 and again [b](https://x.test/1)";
        assert_eq!(urls(text), ["https://x.test/1", "https://x.test/2"]);
        assert_eq!(links(text)[0].label, "a");
    }

    #[test]
    fn code_is_left_out_but_lists_and_quotes_are_not() {
        let text =
            "```\nhttps://in.code/1\n```\n- [item](https://x.test/item)\n> https://x.test/quote";
        assert_eq!(urls(text), ["https://x.test/item", "https://x.test/quote"]);
    }

    #[test]
    fn a_tables_cells_are_searched() {
        let text = "| PR |\n| --- |\n| [#5](https://x.test/5) |";
        assert_eq!(urls(text), ["https://x.test/5"]);
    }

    #[test]
    fn the_menu_names_a_link_only_among_others() {
        let link = |label: &str| Link {
            label: label.to_owned(),
            url: "https://x.test/".to_owned(),
        };
        assert_eq!(title(&link("short"), 1), "Copy Link");
        assert_eq!(title(&link("short"), 2), "Copy Link: short");
        assert!(title(&link(&"w".repeat(80)), 2).chars().count() < 60);
    }

    #[test]
    fn picking_copies_the_link_or_the_message() {
        let text = "[a](https://x.test/1), https://x.test/2";
        assert_eq!(picked(text, "1").as_deref(), Some("https://x.test/2"));
        assert_eq!(picked(text, MESSAGE).as_deref(), Some(text));
        assert_eq!(picked(text, "7"), None);
    }
}
