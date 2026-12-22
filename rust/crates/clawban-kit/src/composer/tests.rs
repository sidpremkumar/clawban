//! What new lines and drafts do, and the box driven with a keyboard in an app without a window.

use std::path::PathBuf;

use rune::{ClipboardContent, Cx, El, Env, Key, KeyEvent, Mods, Runtime};

use super::markdown::{Look, looks};
use super::*;
use crate::theme::Theme;

const CARD: &str = "[PLA-1 T](clawban://card/11111111-2222-3333-4444-555555555555)";

/// The text after a new line at `caret`, with "|" for the new caret.
fn after(text: &str, caret: usize) -> Option<String> {
    let edit = smart_newline(text, caret)?;
    let mut text = text.to_owned();
    text.replace_range(edit.range, &edit.text);
    text.insert(edit.caret, '|');
    Some(text)
}

fn at_end(text: &str) -> Option<String> {
    after(text, text.len())
}

#[test]
fn a_fence_opens_a_block_with_its_closing_fence() {
    assert_eq!(at_end("```").as_deref(), Some("```\n|\n```"));
}

#[test]
fn a_fence_may_have_a_language_and_text_before_it() {
    let text = "look:\n```swift";
    assert_eq!(at_end(text).as_deref(), Some("look:\n```swift\n|\n```"));
}

#[test]
fn a_closing_fence_is_not_opened_again() {
    assert_eq!(at_end("```\ncode\n```"), None);
}

#[test]
fn nothing_special_happens_inside_a_code_block() {
    assert_eq!(at_end("```\n- not a list"), None);
}

#[test]
fn a_bullet_goes_on_and_an_empty_one_ends_the_list() {
    assert_eq!(at_end("- one").as_deref(), Some("- one\n- |"));
    assert_eq!(at_end("- one\n- ").as_deref(), Some("- one\n|"));
    assert_eq!(at_end("  • één").as_deref(), Some("  • één\n  • |"));
}

#[test]
fn a_numbered_list_counts() {
    assert_eq!(at_end("1. a\n2. b").as_deref(), Some("1. a\n2. b\n3. |"));
    assert_eq!(at_end("9) i").as_deref(), Some("9) i\n10) |"));
}

#[test]
fn a_plain_line_has_nothing_special() {
    for text in ["hello", "", "-no space", "1234. a year", "a ``` b"] {
        assert_eq!(at_end(text), None, "{text}");
    }
    assert_eq!(smart_newline("é", 1), None, "inside a character");
}

#[test]
fn a_draft_with_every_look_comes_back_as_it_was() {
    let markdown = format!("- a `x`\n```\nlet y\n```\n{CARD}");
    let draft = Draft::new(&markdown);
    assert_eq!(draft.edit.text, "- a `x`\n```\nlet y\n```\nPLA-1 T");
    assert_eq!(draft.markdown(), markdown);
    let text = &draft.edit.text;
    let block: Vec<_> = looks(text)
        .into_iter()
        .filter(|(_, look)| *look == Look::Block)
        .collect();
    assert_eq!(block.len(), 1);
    assert_eq!(&text[block[0].0.clone()], "let y");
}

#[test]
fn a_code_block_is_one_box() {
    let text = "before\n```swift\nlet y = 1\n\nlet z = 2\n```\nafter `x`\n```\nopen";
    let blocks: Vec<&str> = code_blocks(text).into_iter().map(|at| &text[at]).collect();
    // Blank lines and both fences are in it, and one that isn't closed goes on to the end.
    assert_eq!(
        blocks,
        ["```swift\nlet y = 1\n\nlet z = 2\n```", "```\nopen"]
    );
    let code: Vec<_> = looks(text)
        .into_iter()
        .filter(|(_, look)| *look == Look::Code)
        .map(|(at, _)| &text[at])
        .collect();
    assert_eq!(
        code,
        ["`x`"],
        "only code in a sentence has a highlight of its own"
    );
}

#[test]
fn only_the_marker_of_a_first_line_has_the_accent() {
    let text = "1. hello\n2. ";
    let marked: Vec<&str> = looks(text).into_iter().map(|(at, _)| &text[at]).collect();
    assert_eq!(marked, ["1.", "2."]);
}

#[test]
fn links_to_cards_missions_and_captains_are_pills_and_others_are_text() {
    let id = "11111111-2222-3333-4444-555555555555";
    let pills = |markdown: &str| Draft::new(markdown).edit.pills().count();
    assert_eq!(
        pills(&format!(
            "[a](clawban://card/{id})[b](clawban://mission/{id})"
        )),
        2
    );
    assert_eq!(pills(&format!("[c](clawban://board/{id}/mate)")), 1);
    for text in [
        format!("[c](clawban://board/{id})"),
        "[c](clawban://card/12)".into(),
        "[c](https://example.com)".into(),
        format!("a](clawban://card/{id})"),
        format!("[a\nb](clawban://card/{id})"),
        "[c](clawban://card/".into(),
    ] {
        assert_eq!(pills(&text), 0, "{text}");
        assert_eq!(Draft::new(&text).markdown(), text);
    }
}

#[test]
fn a_long_label_is_cut_and_its_link_is_not() {
    let id = "11111111-2222-3333-4444-555555555555";
    let link = format!("[PLA-1 {}](clawban://card/{id})", "word ".repeat(20));
    let draft = Draft::new(&link);
    assert!(draft.edit.text.ends_with('…'));
    assert!(draft.edit.text.chars().count() <= 40);
    assert_eq!(draft.markdown(), link);
}

#[test]
fn the_caret_is_told_in_markdown() {
    let mut draft = Draft::new(&format!("see {CARD} now"));
    assert_eq!(draft.caret(), draft.markdown().len());
    for place in [0, 3, 4, 4 + CARD.len(), 6 + CARD.len()] {
        draft.set_caret(place);
        assert_eq!(draft.caret(), place);
    }
    draft.set_caret(9);
    assert_eq!(
        draft.caret(),
        4 + CARD.len(),
        "inside a link is after its pill"
    );
}

#[test]
fn what_was_typed_after_an_at_sign_becomes_the_mention() {
    let mut draft = Draft::new("take @pla");
    draft.complete("@pla".len(), &format!("{CARD} "));
    assert_eq!(draft.markdown(), format!("take {CARD} "));
}

#[derive(Default)]
struct TestApp {
    draft: Draft,
    files: Vec<Attachment>,
    stops: bool,
    list_open: bool,
    did: Vec<String>,
}

fn view(app: &TestApp, _: &mut Cx<TestApp>) -> El {
    let actions = ComposerActions::new(
        |app: &mut TestApp| &mut app.draft,
        |app: &mut TestApp, _| {
            let markdown = app.draft.markdown();
            app.did.push(format!("send {markdown}"));
            app.draft.set("");
        },
    )
    .on_steer(|app: &mut TestApp, _| app.did.push("steer".into()))
    .on_stop(|app: &mut TestApp, _| app.did.push("stop".into()))
    .on_attach(|app: &mut TestApp, _| app.did.push("attach".into()))
    .on_key(|app: &mut TestApp, key, _| {
        if app.list_open {
            app.did.push(format!("{key:?}"));
        }
        app.list_open
    })
    .on_drop_files(|app: &mut TestApp, files, _| app.did.push(format!("drop {}", files.len())))
    .on_open_file(|app: &mut TestApp, at, _| app.did.push(format!("open {at}")))
    .on_remove_file(|app: &mut TestApp, at, _| {
        app.files.remove(at);
    });
    Composer::new(&app.draft, "Message the captain")
        .files(&app.files)
        .button(if app.stops {
            SendButton::Stop
        } else {
            SendButton::Send
        })
        .build(&Theme::default(), actions)
}

struct Rig(Runtime<TestApp>);

impl Rig {
    fn new(app: TestApp) -> Self {
        let mut rig = Self(Runtime::new(app, view, (460.0, 400.0), Env::new(true, 1.0)));
        rig.frames();
        rig
    }

    /// With the caret in the box.
    fn typing(app: TestApp) -> Self {
        let mut rig = Self::new(app);
        rig.click("composer");
        rig
    }

    fn frames(&mut self) {
        for _ in 0..3 {
            self.0.frame(1.0 / 60.0);
        }
    }

    fn press(&mut self, key: Key, mods: Mods) {
        self.0.key(KeyEvent { key, mods });
        self.frames();
    }

    fn enter(&mut self, mods: Mods) {
        self.press(Key::Enter, mods);
    }

    fn write(&mut self, text: &str) {
        for c in text.chars() {
            self.press(Key::Text(c.into()), Mods::NONE);
        }
    }

    fn click(&mut self, key: &str) {
        let (x, y) = self
            .0
            .find(key)
            .unwrap_or_else(|| panic!("{key} isn't built"));
        self.0.pointer_move(x, y);
        self.0.pointer_down(x, y);
        self.0.pointer_up(x, y);
        self.frames();
    }

    fn markdown(&self) -> String {
        self.0.state.draft.markdown()
    }

    fn did(&self) -> &[String] {
        &self.0.state.did
    }
}

const SHIFT: Mods = Mods {
    shift: true,
    ..Mods::NONE
};
const CMD: Mods = Mods {
    cmd: true,
    ..Mods::NONE
};

#[test]
fn return_sends_and_with_shift_starts_a_line() {
    let mut rig = Rig::typing(TestApp::default());
    rig.enter(Mods::NONE);
    assert!(rig.did().is_empty(), "an empty box sends nothing");
    rig.write("- one");
    rig.enter(SHIFT);
    rig.write("two");
    rig.enter(Mods {
        alt: true,
        ..Mods::NONE
    });
    assert_eq!(rig.markdown(), "- one\n- two\n- ");
    rig.enter(Mods::NONE);
    assert_eq!(rig.did(), ["send - one\n- two\n- "]);
    assert_eq!(rig.markdown(), "");
    rig.write("again");
    rig.enter(CMD);
    assert_eq!(rig.did().last().map(String::as_str), Some("send again"));
}

#[test]
fn command_shift_return_steers() {
    let mut rig = Rig::typing(TestApp::default());
    let keys = Mods { cmd: true, ..SHIFT };
    rig.enter(keys);
    assert!(rig.did().is_empty(), "there is nothing to steer with");
    rig.write("wait");
    rig.enter(keys);
    assert_eq!(rig.did(), ["steer"]);
    assert_eq!(rig.markdown(), "wait");
}

#[test]
fn a_list_over_the_box_has_its_keys_first() {
    let mut rig = Rig::typing(TestApp {
        list_open: true,
        ..TestApp::default()
    });
    rig.write("@p");
    for key in [Key::Up, Key::Down, Key::Tab, Key::Escape, Key::Enter] {
        rig.press(key, Mods::NONE);
    }
    assert_eq!(rig.did(), ["Up", "Down", "Tab", "Escape", "Submit"]);
    assert_eq!(rig.markdown(), "@p");
}

#[test]
fn a_pill_goes_in_one_press_and_pasted_links_become_pills() {
    let mut rig = Rig::typing(TestApp {
        draft: Draft::new(CARD),
        ..TestApp::default()
    });
    rig.press(Key::End, Mods::NONE);
    rig.press(Key::Backspace, Mods::NONE);
    if !rig.markdown().is_empty() {
        // The first press selects it.
        rig.press(Key::Backspace, Mods::NONE);
    }
    assert_eq!(rig.markdown(), "");
    rig.0
        .paste_content(ClipboardContent::new(format!("see {CARD}")));
    rig.frames();
    assert_eq!(rig.markdown(), format!("see {CARD}"));
    assert_eq!(rig.0.state.draft.edit.pills().count(), 1);
}

#[test]
fn files_are_shown_opened_and_removed() {
    let file = |name: &str| Attachment {
        name: name.into(),
        picture: None,
        is_image: false,
    };
    let mut rig = Rig::new(TestApp {
        files: vec![file("a.pdf"), file("b.pdf")],
        ..TestApp::default()
    });
    let tree = rig.0.accessibility_json().to_string();
    for label in [
        "Files to send",
        "Open a.pdf",
        "Remove b.pdf",
        "Attach files",
    ] {
        assert!(tree.contains(label), "{label}: {tree}");
    }
    rig.click("composer-file-1");
    rig.click("composer-remove-0");
    assert_eq!(rig.0.state.files.len(), 1);
    // The files alone can be sent.
    rig.click("composer-send");
    assert_eq!(rig.did(), ["open 1", "send "]);
}

#[test]
fn files_dropped_on_the_box_go_to_the_app() {
    let mut rig = Rig::new(TestApp::default());
    let (x, y) = rig.0.find("composer").expect("the box is built");
    rig.0
        .drag_files(vec![PathBuf::from("/tmp/a.png")], Some((x, y)));
    rig.frames();
    assert!(rig.0.state.draft.dropping);
    rig.0
        .drop_files(vec![PathBuf::from("/tmp/a.png")], Some((x, y)));
    rig.frames();
    assert!(!rig.0.state.draft.dropping);
    assert_eq!(rig.did(), ["drop 1"]);
}

#[test]
fn every_part_of_the_box_is_reached_with_the_keyboard() {
    let mut rig = Rig::typing(TestApp {
        stops: true,
        ..TestApp::default()
    });
    rig.press(Key::Tab, Mods::NONE);
    rig.enter(Mods::NONE);
    rig.press(Key::Tab, Mods::NONE);
    rig.enter(Mods::NONE);
    assert_eq!(rig.did(), ["attach", "stop"]);
}
