use crate::markdown::{Inline, Style};

/// What each style and link covers.
type Styled = Vec<(String, Style)>;
type Linked = Vec<(String, String)>;

fn parts(markdown: &str) -> (String, Styled, Linked) {
    let inline = Inline::parse(markdown);
    let cut = |range: &std::ops::Range<usize>| inline.text[range.clone()].to_owned();
    let styles = inline.styles.iter().map(|(r, s)| (cut(r), *s)).collect();
    let links = inline
        .links
        .iter()
        .map(|link| (cut(&link.range), link.url.clone()))
        .collect();
    (inline.text.clone(), styles, links)
}

fn styles(markdown: &str) -> (String, Vec<(String, Style)>) {
    let (text, styles, _) = parts(markdown);
    (text, styles)
}

fn styled(text: &str, style: Style) -> (String, Style) {
    (text.to_owned(), style)
}

#[test]
fn bold_italics_and_struck_text() {
    let (text, found) = styles("a **bold** and *slanted* _word_, ~~gone~~ é");
    assert_eq!(text, "a bold and slanted word, gone é");
    assert_eq!(
        found,
        [
            styled("bold", Style::Bold),
            styled("slanted", Style::Italic),
            styled("word", Style::Italic),
            styled("gone", Style::Strike),
        ]
    );
}

#[test]
fn styles_nest() {
    let (text, found) = styles("***both*** and **bold *slanted* more**");
    assert_eq!(text, "both and bold slanted more");
    assert!(found.contains(&styled("both", Style::Bold)));
    assert!(found.contains(&styled("both", Style::Italic)));
    assert!(found.contains(&styled("bold slanted more", Style::Bold)));
    assert!(found.contains(&styled("slanted", Style::Italic)));
}

#[test]
fn marks_that_pair_with_nothing_stay() {
    for text in [
        "2 * 3 * 4",
        "snake_case_name",
        "**open",
        "a ~ b",
        "``",
        "`open",
        "[x]",
        "[x] (y)",
        "a & b",
        "<b>",
    ] {
        assert_eq!(styles(text), (text.to_owned(), Vec::new()));
    }
}

#[test]
fn code_is_not_read_any_further() {
    let (text, found) = styles("run `a **b** [c](d)` and ``x ` y``");
    assert_eq!(text, "run a **b** [c](d) and x ` y");
    assert_eq!(
        found,
        [
            styled("a **b** [c](d)", Style::Code),
            styled("x ` y", Style::Code)
        ]
    );
}

#[test]
fn escapes_and_entities() {
    assert_eq!(
        styles(r"\*not\* &lt;b&gt; \d"),
        (r"*not* <b> \d".to_owned(), Vec::new())
    );
}

#[test]
fn every_kind_of_link() {
    let (text, found, links) = parts(
        "**[PLA-1](https://linear.app/x \"t\"):** see <https://a.example/b> or https://c.example/d?e=1. [`f`](/g (h))",
    );
    assert_eq!(
        text,
        "PLA-1: see https://a.example/b or https://c.example/d?e=1. f"
    );
    assert_eq!(found[0], styled("PLA-1:", Style::Bold));
    let link = |text: &str, url: &str| (text.to_owned(), url.to_owned());
    assert_eq!(
        links,
        [
            link("PLA-1", "https://linear.app/x"),
            link("https://a.example/b", "https://a.example/b"),
            link("https://c.example/d?e=1", "https://c.example/d?e=1"),
            link("f", "/g (h)"),
        ]
    );
}

#[test]
fn line_breaks_are_kept() {
    assert_eq!(Inline::plain("one\n**two**\n\nthree"), "one\ntwo\n\nthree");
}

#[test]
fn a_link_can_get_other_words() {
    let mut inline =
        Inline::parse("**see [#12](https://x.example) now** and [b](https://y.example)");
    inline.relabel(&[(0, "Fix the login".to_owned())]);
    assert_eq!(inline.text, "see Fix the login now and b");
    assert_eq!(
        &inline.text[inline.styles[0].0.clone()],
        "see Fix the login now"
    );
    let words: Vec<&str> = inline
        .links
        .iter()
        .map(|link| &inline.text[link.range.clone()])
        .collect();
    assert_eq!(words, ["Fix the login", "b"]);
}

#[test]
fn twenty_thousand_links_get_other_words_at_once() {
    let mut inline = Inline::parse(&"**a [#1](u)[é](v)** ".repeat(10_000));
    let words = |at: usize| (at * 2, format!("Title {at}"));
    inline.relabel(&(0..10_000).map(words).collect::<Vec<_>>());
    let (mut text, mut bold) = (String::new(), Vec::new());
    for at in 0..10_000 {
        let start = text.len();
        text += &format!("a Title {at}é");
        bold.push((start..text.len(), Style::Bold));
        text += " ";
    }
    assert!(inline.text == text);
    assert!(inline.styles == bold);
    for (at, pair) in inline.links.chunks(2).enumerate() {
        assert_eq!(inline.text[pair[0].range.clone()], format!("Title {at}"));
        assert_eq!(&inline.text[pair[1].range.clone()], "é");
    }
}

#[test]
fn no_text_breaks_it() {
    let source = "**é** `ñ` [ü](https://x.example/ö) ~~ß~~ *_*_ \\é &amp; ![ä](b) <ß:> 😀**😀*";
    for (at, _) in source.char_indices() {
        for part in [&source[..at], &source[at..]] {
            let inline = Inline::parse(part);
            let ranges = inline.styles.iter().map(|(range, _)| range);
            for range in ranges.chain(inline.links.iter().map(|link| &link.range)) {
                assert!(inline.text.get(range.clone()).is_some(), "{part}");
            }
        }
    }
}

#[test]
fn a_bare_address_keeps_the_brackets_it_opens() {
    let urls = |text: &str| -> Vec<String> {
        let links = Inline::parse(text).links;
        links.into_iter().map(|link| link.url).collect()
    };
    let page = "https://x.example/a_(b)";
    assert_eq!(urls(page), [page]);
    assert_eq!(urls(&format!("(see {page}), or")), [page]);
    assert_eq!(urls(&format!("({page}).")), [page]);
    assert_eq!(urls("(https://x.example/a)."), ["https://x.example/a"]);
    assert_eq!(urls("Ends: https://x.example/a."), ["https://x.example/a"]);
    assert_eq!(urls(&format!("{page}: {page}?")), [page, page]);
}

#[test]
fn two_hundred_thousand_marks_that_open_nothing_stay() {
    for mark in ["<", "<a:", "[", "[a](", "[a](\n)", "&"] {
        let text = mark.repeat(200_000 / mark.len());
        let inline = Inline::parse(&text);
        assert!(inline.text == text, "{mark} is left as it is");
        assert!(inline.styles.is_empty() && inline.links.is_empty());
    }
}

#[test]
fn addresses_in_each_others_brackets_stay_text() {
    let marks = "[a](<".repeat(40_000);
    for end in [" > x)".to_owned(), " ".repeat(40_000) + ")"] {
        let text = marks.clone() + &end;
        let inline = Inline::parse(&text);
        assert!(inline.text == text && inline.links.is_empty());
    }
}

#[test]
fn a_long_address_is_still_a_link() {
    let url = format!("https://example.com/?q={}", "a".repeat(10_000));
    let inline = Inline::parse(&format!("[a]({url})"));
    assert_eq!(inline.text, "a");
    assert!(inline.links[0].url == url);
}
