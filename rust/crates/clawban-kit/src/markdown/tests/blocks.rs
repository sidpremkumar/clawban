use crate::markdown::{Block, ListItem, Marker, parse_blocks};

fn paragraph(text: &str) -> Block {
    Block::Paragraph(text.to_owned())
}

fn heading(level: usize, text: &str) -> Block {
    Block::Heading {
        level,
        text: text.to_owned(),
    }
}

fn code(language: Option<&str>, code: &str) -> Block {
    Block::Code {
        language: language.map(str::to_owned),
        code: code.to_owned(),
    }
}

fn list(items: &[(usize, Option<u32>, &str)]) -> Block {
    let item = |(level, number, text): &(usize, Option<u32>, &str)| ListItem {
        level: *level,
        marker: number.map_or(Marker::Bullet, Marker::Number),
        text: (*text).to_owned(),
    };
    Block::List(items.iter().map(item).collect())
}

#[test]
fn plain_text_is_one_paragraph() {
    let text = "Hello there, **all** good.";
    assert_eq!(parse_blocks(text), [paragraph(text)]);
    assert_eq!(
        parse_blocks("line one\nline two"),
        [paragraph("line one\nline two")]
    );
    assert_eq!(parse_blocks(""), []);
}

#[test]
fn paragraphs_split_on_blank_lines() {
    assert_eq!(parse_blocks("a\n\n\nb"), [paragraph("a"), paragraph("b")]);
}

#[test]
fn headings() {
    assert_eq!(
        parse_blocks("# One\n## Two ##\n### Three\n#### Four\nbody\n#hashtag"),
        [
            heading(1, "One"),
            heading(2, "Two"),
            heading(3, "Three"),
            heading(4, "Four"),
            paragraph("body\n#hashtag"),
        ]
    );
}

#[test]
fn nested_bullets() {
    let text = "- top\n  - child\n    - grandchild\n  * child two\n+ back to top";
    let expected = list(&[
        (0, None, "top"),
        (1, None, "child"),
        (2, None, "grandchild"),
        (1, None, "child two"),
        (0, None, "back to top"),
    ]);
    assert_eq!(parse_blocks(text), [expected]);
}

#[test]
fn a_tab_nests() {
    assert_eq!(
        parse_blocks("- a\n\t- b"),
        [list(&[(0, None, "a"), (1, None, "b")])]
    );
}

#[test]
fn numbered_list() {
    let expected = list(&[
        (0, Some(1), "one"),
        (0, Some(2), "two"),
        (0, Some(10), "ten"),
    ]);
    assert_eq!(parse_blocks("1. one\n2) two\n10. ten"), [expected]);
}

#[test]
fn lines_after_an_item_fold_into_it() {
    let text = "- first item\nwraps here\n- second\n  indented more\n\n  after a blank, indented\n\n\
                not indented ends the list";
    let items = list(&[
        (0, None, "first item\nwraps here"),
        (0, None, "second\nindented more\n\nafter a blank, indented"),
    ]);
    assert_eq!(
        parse_blocks(text),
        [items, paragraph("not indented ends the list")]
    );
}

#[test]
fn a_blank_line_between_items_keeps_one_list() {
    assert_eq!(
        parse_blocks("- a\n\n- b"),
        [list(&[(0, None, "a"), (0, None, "b")])]
    );
}

#[test]
fn fenced_code() {
    let body = "let x = 1\n  if x > 0 { print(\"- not a list\") }\n\n# not a heading";
    let text = format!("Run this:\n```swift\n{body}\n```\ndone");
    let expected = [
        paragraph("Run this:"),
        code(Some("swift"), body),
        paragraph("done"),
    ];
    assert_eq!(parse_blocks(&text), expected);
}

#[test]
fn an_unclosed_fence_is_still_code() {
    let expected = [paragraph("Here:"), code(None, "make test\n| a | b |")];
    assert_eq!(parse_blocks("Here:\n```\nmake test\n| a | b |"), expected);
    assert_eq!(parse_blocks("```"), [code(None, "")]);
}

#[test]
fn quote() {
    let quote = Block::Quote("quoted **text**\nsecond line".to_owned());
    let text = "> quoted **text**\n>second line\nafter";
    assert_eq!(parse_blocks(text), [quote, paragraph("after")]);
}

#[test]
fn rules() {
    let expected = [
        paragraph("above"),
        Block::Rule,
        paragraph("below"),
        Block::Rule,
        Block::Rule,
    ];
    assert_eq!(parse_blocks("above\n\n---\nbelow\n***\n* * *"), expected);
}

#[test]
fn a_bold_line_is_not_a_list() {
    assert_eq!(
        parse_blocks("**Bold:**\n*it*"),
        [paragraph("**Bold:**\n*it*")]
    );
}

#[test]
fn a_realistic_message() {
    let text = "The proposal is in the agent's thread.\n\n**Two things need attention now:**\n\
                - The lab is up and idle. Do you want it torn down?\n- The findings expire on 2026-12-21.\n\n\
                The proposed cycle\n1. Read a findings register.\n2. Run on the VM, one area at a time:\n   \
                - re-check every open finding;\n   - review code changed since the last run;\n3. Results: one file.";
    assert_eq!(
        parse_blocks(text),
        [
            paragraph("The proposal is in the agent's thread."),
            paragraph("**Two things need attention now:**"),
            list(&[
                (0, None, "The lab is up and idle. Do you want it torn down?"),
                (0, None, "The findings expire on 2026-12-21."),
            ]),
            paragraph("The proposed cycle"),
            list(&[
                (0, Some(1), "Read a findings register."),
                (0, Some(2), "Run on the VM, one area at a time:"),
                (1, None, "re-check every open finding;"),
                (1, None, "review code changed since the last run;"),
                (0, Some(3), "Results: one file."),
            ]),
        ]
    );
}

#[test]
fn the_start_of_a_message_never_breaks_it() {
    let text = "# T\n- a\n  1) b\n```py\nx = 1\n```\n> q\n---\n**x**\n![Shot](/tmp/a.png)\n\
                <img src=\"/tmp/b.png\" alt=\"B\">\n<video src='/tmp/é.mp4'></video> [é](/tmp/c.mov \"t\") \\";
    for (at, _) in text.char_indices() {
        parse_blocks(&text[..at]);
        parse_blocks(&text[at..]);
    }
    parse_blocks(text);
}
