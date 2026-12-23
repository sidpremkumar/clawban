//! ⌘-click on any part of a page: the part goes into the chat as a quote, so the user can ask about exactly that box,
//! row or number. The page side is `assets/picker.js`, a user script: not part of the page's HTML, so the page's policy
//! doesn't apply to it and the PNG renderer never sees it.

use super::canvas_html::fill;
use super::message::Pick;

/// The user script. `accent` is a CSS colour.
pub(super) fn script(accent: &str) -> String {
    let accent = accent.replace('\'', "");
    fill(include_str!("assets/picker.js"), &[("accent", &accent)])
}

/// The composer line for a pick: ``> On the canvas "Title" (v4): "what it says" (`selector`)``.
pub fn quote(pick: &Pick, source: &str) -> String {
    let mut line = format!("> On {source}");
    if !pick.text.is_empty() {
        line += &format!(": \"{}\"", pick.text.replace('\n', " "));
    } else if !pick.tag.is_empty() {
        line += &format!(": a <{}>", pick.tag);
    }
    if !pick.selector.is_empty() {
        line += &format!(" (`{}`)", pick.selector.replace('`', "'"));
    }
    line
}

/// The composer line for a whole canvas, naming it so the captain can read it with `clawban_canvas_get`.
pub fn reference(title: &str, version: u32, id: &str) -> String {
    format!("> About the canvas \"{title}\" (v{version}, id `{id}`)")
}

/// Where a pick on a canvas came from, as the quote names it.
pub fn canvas_source(title: &str, version: u32) -> String {
    format!("the canvas \"{title}\" (v{version})")
}

/// Where a pick on a page an agent drew in the chat came from.
pub fn page_source(title: &str) -> String {
    if title.is_empty() {
        "the page above".to_owned()
    } else {
        format!("the page \"{title}\"")
    }
}

/// `text` with the quote on a line of its own at `cursor` and a blank line after it, and where the cursor goes for the
/// question. Cursors are byte offsets; one inside a character moves back to its start. `None` is the end.
pub fn insert(quote: &str, text: &str, cursor: Option<usize>) -> (String, usize) {
    let mut at = cursor.unwrap_or(text.len()).min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let (before, after) = text.split_at(at);
    let newline = if before.is_empty() || before.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    let start = format!("{before}{newline}{quote}\n\n");
    (format!("{start}{after}"), start.len())
}

#[cfg(test)]
mod tests {
    use super::super::message::PICK;
    use super::*;

    fn pick(text: &str, selector: &str, tag: &str) -> Pick {
        Pick {
            text: text.into(),
            selector: selector.into(),
            tag: tag.into(),
        }
    }

    #[test]
    fn quote_names_the_source_text_and_selector() {
        let sticky = pick("WAL cap\nstays at 4 GB", "p.nk-sticky", "p");
        assert_eq!(
            quote(&sticky, &canvas_source("Prod: DMS", 4)),
            "> On the canvas \"Prod: DMS\" (v4): \"WAL cap stays at 4 GB\" (`p.nk-sticky`)"
        );
        assert_eq!(
            quote(&pick("", "div > svg", "svg"), &page_source("")),
            "> On the page above: a <svg> (`div > svg`)"
        );
    }

    #[test]
    fn reference_names_the_canvas_by_title_version_and_id() {
        assert_eq!(
            reference("Board status", 13, "abc"),
            "> About the canvas \"Board status\" (v13, id `abc`)"
        );
    }

    #[test]
    fn insert_puts_the_quote_on_its_own_line_and_leaves_room_for_the_question() {
        assert_eq!(insert("> q", "", None), ("> q\n\n".into(), 5));
        let (text, cursor) = insert("> q", "why", Some(3));
        assert_eq!((text.as_str(), cursor), ("why\n> q\n\n", text.len()));
        assert_eq!(insert("> q", "a\nb", Some(2)), ("a\n> q\n\nb".into(), 7));
        assert_eq!(insert("> q", "é", Some(1)), ("> q\n\né".into(), 5));
    }

    #[test]
    fn script_carries_the_accent_and_posts_to_the_handler() {
        let js = script("#7C8CFF");
        assert!(js.contains("const ACCENT = '#7C8CFF'"));
        assert!(js.contains(&format!("messageHandlers.{PICK}")));
        assert!(
            js.contains("closest('a[href]')"),
            "⌘-click on a link keeps mentioning the link"
        );
    }
}
