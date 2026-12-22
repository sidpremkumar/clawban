use crate::markdown::{
    Block, Media, MediaKind, Piece, Source, image_source, parse_blocks, split_media, video_source,
};

fn media(kind: MediaKind, alt: &str, location: &str) -> Media {
    let location = location.to_owned();
    Media {
        kind,
        alt: alt.to_owned(),
        source: if location.starts_with("http") {
            Source::Remote(location)
        } else {
            Source::Local(location)
        },
    }
}

fn image(alt: &str, location: &str) -> Block {
    Block::Media(media(MediaKind::Image, alt, location))
}

fn video(alt: &str, location: &str) -> Block {
    Block::Media(media(MediaKind::Video, alt, location))
}

fn paragraph(text: &str) -> Block {
    Block::Paragraph(text.to_owned())
}

#[test]
fn pictures_alone_and_next_to_text() {
    let text = "**1. Shipping Yard**:\n\n![Shipping Yard](/tmp/yard-shots/yard.png)\n\nCaption line\n\
                ![Board toolbar](/tmp/yard-shots/board-toolbar.png)\nAfter line";
    assert_eq!(
        parse_blocks(text),
        [
            paragraph("**1. Shipping Yard**:"),
            image("Shipping Yard", "/tmp/yard-shots/yard.png"),
            paragraph("Caption line"),
            image("Board toolbar", "/tmp/yard-shots/board-toolbar.png"),
            paragraph("After line"),
        ]
    );
}

#[test]
fn every_way_to_write_a_path() {
    for (markdown, alt, path) in [
        (
            "![Shot](file:///tmp/my%20shot.png)",
            "Shot",
            "/tmp/my shot.png",
        ),
        // The app knows where home is.
        (
            "![Home](~/Desktop/shot.webp)",
            "Home",
            "~/Desktop/shot.webp",
        ),
        (
            "![Angle](</tmp/with spaces/shot.png> \"Caption\")",
            "Angle",
            "/tmp/with spaces/shot.png",
        ),
        (
            "![Parens](/tmp/Ann's Shots/Screenshot (1).png)",
            "Parens",
            "/tmp/Ann's Shots/Screenshot (1).png",
        ),
        (
            "![Encoded](/tmp/my%20folder/pic.jpeg)",
            "Encoded",
            "/tmp/my folder/pic.jpeg",
        ),
        ("![Titled](/tmp/a.png 'My title')", "Titled", "/tmp/a.png"),
        ("![SVG](/tmp/diagram.svg)", "SVG", "/tmp/diagram.svg"),
    ] {
        assert_eq!(parse_blocks(markdown), [image(alt, path)], "{markdown}");
    }
}

#[test]
fn remote_linked_and_html_pictures() {
    let first = "https://github.com/user-attachments/assets/abc-123";
    let second = "https://github.com/org/repo/blob/clawban-assets/pr-1/shot.png?raw=true";
    let text = format!(
        "[![Badge]({first})](https://github.com/org/repo)\n\n\
         <img width=\"400\" alt=\"Before &amp; After\" src=\"{second}\">\n\n<img src=\"/tmp/local.png\" alt=\"Local\">"
    );
    assert_eq!(
        parse_blocks(&text),
        [
            image("Badge", first),
            image("Before & After", second),
            image("Local", "/tmp/local.png"),
        ]
    );
}

#[test]
fn several_pictures_on_a_line_with_text() {
    assert_eq!(
        parse_blocks("Before ![a](/tmp/a.png) middle ![b](/tmp/b.png) after"),
        [
            paragraph("Before"),
            image("a", "/tmp/a.png"),
            paragraph("middle"),
            image("b", "/tmp/b.png"),
            paragraph("after"),
        ]
    );
}

#[test]
fn other_files_code_and_fences_stay_text() {
    for text in [
        "![Audio](/tmp/voice.mp3)",
        "![Doc](/tmp/spec.pdf)",
        "![NoExt](/tmp/somefile)",
        "[Audio](/tmp/voice.mp3) and [Page](https://example.com/watch)",
        "Inline code `![Clip](/tmp/demo.mp4)` and `[Clip](/tmp/demo.mp4)` stay literal.",
        "Inline `<video src=\"/tmp/demo.mp4\">` stays literal.",
        "![Relative clip](./demo.mp4)",
        "![Relative](./shot.png)",
        "![Placeholder](...)",
        "![Context](t3-context://v1/image/abc)",
        "Inline code `![Shot](/tmp/a.png)` and ``![Shot](/tmp/b.png)`` stays literal.",
        r"Escaped \![Shot](/tmp/a.png) stays literal.",
        "Inline `<img src=\"/tmp/a.png\">` stays literal.",
    ] {
        assert_eq!(parse_blocks(text), [paragraph(text)]);
    }
    let fenced = Block::Code {
        language: Some("md".to_owned()),
        code: "![Shot](/tmp/a.png)".to_owned(),
    };
    assert_eq!(parse_blocks("```md\n![Shot](/tmp/a.png)\n```"), [fenced]);
}

#[test]
fn a_video_written_like_a_picture_is_a_player() {
    for (text, alt, location) in [
        (
            "![Explainer](/Users/me/video.mp4)",
            "Explainer",
            "/Users/me/video.mp4",
        ),
        ("![Clip](file:///tmp/demo.MOV)", "Clip", "/tmp/demo.MOV"),
        (
            "![Remote](https://example.com/demo.mp4)",
            "Remote",
            "https://example.com/demo.mp4",
        ),
    ] {
        assert_eq!(parse_blocks(text), [video(alt, location)]);
    }
    assert_eq!(
        parse_blocks("Before ![a](/tmp/a.png) and ![b](/tmp/b.m4v) after"),
        [
            paragraph("Before"),
            image("a", "/tmp/a.png"),
            paragraph("and"),
            video("b", "/tmp/b.m4v"),
            paragraph("after"),
        ]
    );
}

#[test]
fn a_link_to_a_video_keeps_its_text_and_adds_a_player() {
    let text = "▶ Watch: [captain-patch.mp4](/tmp/clips/captain-patch.mp4), 69 MB.";
    let player = video("captain-patch.mp4", "/tmp/clips/captain-patch.mp4");
    assert_eq!(parse_blocks(text), [paragraph(text), player]);
    // The same video twice is one player, and a link to a page is only a link.
    let twice = "[one](/tmp/a.mp4) then [two](/tmp/a.mp4) and [docs](https://example.com/docs)";
    assert_eq!(
        parse_blocks(twice),
        [paragraph(twice), video("one", "/tmp/a.mp4")]
    );
    let remote = "https://example.com/media/demo.webm?x=1";
    let text = format!("[demo]({remote})");
    assert_eq!(
        parse_blocks(&text),
        [paragraph(&text), video("demo", remote)]
    );
}

#[test]
fn list_items_and_html_videos() {
    let text = |text: &str| Piece::Text(text.to_owned());
    let video = |alt: &str, location: &str| Piece::Media(media(MediaKind::Video, alt, location));
    assert_eq!(
        split_media(r#"<video src="/tmp/v.mp4" controls></video>"#),
        [video("", "/tmp/v.mp4")]
    );
    assert_eq!(
        split_media(r#"Cut: <video src="https://example.com/v.mov" title="Cut"/> done"#),
        [
            text("Cut:"),
            video("Cut", "https://example.com/v.mov"),
            text("done")
        ]
    );
    let link = "see [it](~/Movies/it.mp4)";
    assert_eq!(
        split_media(link),
        [text(link), video("it", "~/Movies/it.mp4")]
    );
}

#[test]
fn which_files_are_videos() {
    assert!(video_source("/tmp/a.mp4").is_some());
    // A kind of video outside the common ones.
    assert!(video_source("/tmp/a.mpg").is_some());
    assert!(video_source("</tmp/My Clip.mov> \"title\"").is_some());
    assert_eq!(video_source("/tmp/a.png"), None);
    assert_eq!(video_source("/tmp/a.mp3"), None);
    // From the web, only the common ones.
    assert_eq!(video_source("https://example.com/a.mpg"), None);
    assert_eq!(video_source("relative/a.mp4"), None);
    assert_eq!(image_source("/tmp/a.mp4"), None);
}

#[test]
fn a_picture_in_a_table_cell_is_only_that() {
    let picture = media(MediaKind::Image, "Before", "/tmp/before.png");
    assert_eq!(
        split_media("![Before](/tmp/before.png)"),
        [Piece::Media(picture)]
    );
}

#[test]
fn two_hundred_thousand_marks_that_show_nothing_stay_text() {
    for (mark, end) in [
        ("![", ""),
        ("<img ", ""),
        ("<video ", ">"),
        ("<img src=\"", ""),
        ("[a](", "\n) ![b"),
        ("![a](/", ""),
    ] {
        let text = mark.repeat(200_000 / mark.len()) + end;
        let is_text = split_media(&text) == [Piece::Text(text)];
        assert!(is_text, "{mark} is left as it is");
    }
}

#[test]
fn links_in_each_others_destinations_show_the_innermost() {
    let depth = 10_000;
    let text = "![a](/".repeat(depth) + "![b](/tmp/b.png)" + &")".repeat(depth);
    let pieces = split_media(&text);
    let before = Piece::Text("![a](/".repeat(depth));
    let shown = Piece::Media(media(MediaKind::Image, "b", "/tmp/b.png"));
    assert!(pieces == [before, shown, Piece::Text(")".repeat(depth))]);
}

#[test]
fn a_path_longer_than_any_is_not_one() {
    let path = |length: usize| format!("/{}.png", "a".repeat(length - 5));
    assert!(image_source(&path(8192)).is_some());
    assert_eq!(image_source(&path(8193)), None);
}
