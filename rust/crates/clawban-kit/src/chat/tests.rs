//! The chat driven as someone does with a keyboard or a screen reader, in an app without a window.

use std::rc::Rc;

use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, col};

use super::*;
use crate::board::PrState;
use crate::markdown::{LinkIndex, Media};
use crate::theme::Theme;

const PULL: &str = "https://github.com/shop/web/pull/31";

struct Known;

impl Lookup for Known {
    fn pull_request(&self, url: &str) -> Option<PullRequestMark> {
        url.ends_with("/31").then(|| PullRequestMark {
            state: PrState::Merged,
            title: Some("Move sessions".into()),
        })
    }

    fn media(&self, _: &Media) -> MediaState {
        MediaState::Unavailable("It isn't there any more".into())
    }
}

#[derive(Default)]
struct TestApp {
    chat: ChatState,
    blocks: Vec<ChatBlock>,
    form: Option<RequestForm>,
    opened: Vec<String>,
    /// The link the pointer is on, and the box it was told.
    pointed: Vec<Option<(String, [f32; 4])>>,
    replies: Vec<FormReply>,
    others: Vec<&'static str>,
}

fn view(app: &TestApp, _: &mut Cx<TestApp>) -> El {
    let theme = Theme::default();
    let actions = ChatActions::new(
        |app: &mut TestApp| &mut app.chat,
        |app: &mut TestApp, url, _| app.opened.push(url.to_owned()),
    )
    .on_link_hover(|app: &mut TestApp, at, _| {
        app.pointed
            .push(at.map(|(url, rect)| (url.to_owned(), rect)));
    });
    let cx = ChatCx {
        theme: &theme,
        state: &app.chat,
        actions: &actions,
        lookup: &Known,
        width: 420.0,
    };
    let forms = FormActions::new(
        |app: &mut TestApp| app.form.as_mut(),
        |app: &mut TestApp, reply, _| app.replies.push(reply),
    )
    .on_open_url(|app: &mut TestApp, url, _| app.opened.push(url.to_owned()))
    .on_open_in_t3(|app: &mut TestApp, _| app.others.push("t3"))
    .on_write_message(|app: &mut TestApp, _| app.others.push("message"));
    let form = app.form.as_ref();
    col()
        .w(420.0)
        .child(transcript(&cx, &app.blocks))
        .children(form.map(|form| request_form(&theme, form, &forms, 300.0)))
}

struct Rig(Runtime<TestApp>);

impl Rig {
    fn new(app: TestApp) -> Self {
        let mut rig = Self(Runtime::new(app, view, (420.0, 900.0), Env::new(true, 1.0)));
        rig.frames();
        rig
    }

    fn chat(blocks: Vec<ChatBlock>) -> Self {
        Self::new(TestApp {
            blocks,
            ..TestApp::default()
        })
    }

    fn form(request: Request) -> Self {
        Self::new(TestApp {
            form: Some(RequestForm::new(request, "captain")),
            ..TestApp::default()
        })
    }

    fn frames(&mut self) {
        for _ in 0..3 {
            self.0.frame(1.0 / 60.0);
        }
    }

    fn key(&mut self, key: Key) {
        self.0.key(KeyEvent {
            key,
            mods: Mods::NONE,
        });
        self.frames();
    }

    fn write(&mut self, text: &str) {
        for c in text.chars() {
            self.key(Key::Text(c.into()));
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

    fn tree(&self) -> String {
        self.0.accessibility_json().to_string()
    }

    fn says(&self, words: &str) -> bool {
        self.tree().contains(words)
    }

    fn sent(&self) -> &[FormReply] {
        &self.0.state.replies
    }

    /// The app tells the form how its answer went.
    fn finish(&mut self, result: Result<(), String>) {
        let form = self.0.state.form.as_mut().expect("there is a form");
        form.finish(result);
    }
}

fn message(id: &str, speaker: Speaker, source: &str) -> ChatBlock {
    let kind = ItemKind::Message {
        speaker,
        text: Rc::new(MessageText::new(speaker, source, &LinkIndex::default())),
        images: Vec::new(),
    };
    ChatBlock::Item(ChatItem::new(id, kind))
}

fn command(id: &str, output: &str) -> ChatItem {
    let call = ToolCall {
        kind: ToolKind::Command,
        summary: "Ran `ls`".into(),
        input: Some("ls -la".into()),
        output: Some(output.into()),
    };
    ChatItem::new(id, ItemKind::Tool(call))
}

#[test]
fn a_run_of_work_unfolds_with_the_keyboard() {
    let work = ChatBlock::Activity {
        summary: ActivitySummary {
            text: "Ran 2 commands".into(),
            failed: 1,
            ..ActivitySummary::default()
        },
        items: vec![
            command("one", "first output"),
            command("two", "second output").status(ItemStatus::Failed),
        ],
    };
    let mut rig = Rig::chat(vec![work]);
    assert!(rig.says("Ran 2 commands · 1 failed"), "{}", rig.tree());
    assert!(!rig.says("Ran ls"));
    rig.key(Key::Tab);
    rig.key(Key::Enter);
    assert!(rig.says("Ran ls, failed"), "{}", rig.tree());
    assert!(!rig.says("first output"));
    rig.key(Key::Tab);
    rig.key(Key::Text(" ".into()));
    assert!(rig.says("first output") && !rig.says("second output"));
    rig.click("fold-work-one");
    assert!(!rig.says("Ran ls"), "it folds again");
}

#[test]
fn one_step_is_its_own_line() {
    let work = ChatBlock::Activity {
        summary: ActivitySummary {
            text: "Ran a command".into(),
            ..ActivitySummary::default()
        },
        items: vec![command("one", "output")],
    };
    let rig = Rig::chat(vec![work]);
    assert!(rig.says("Ran ls") && !rig.says("Ran a command"));
}

#[test]
fn a_link_opens_with_the_keyboard_and_a_pull_request_says_its_state() {
    let mut rig = Rig::chat(vec![message(
        "m",
        Speaker::Agent,
        &format!("Done in {PULL}."),
    )]);
    assert!(
        rig.says("Move sessions") && rig.says("Merged"),
        "{}",
        rig.tree()
    );
    rig.key(Key::Tab);
    rig.key(Key::Enter);
    assert_eq!(rig.0.state.opened, [PULL]);
}

#[test]
fn the_pointer_on_a_link_is_told_with_the_links_place() {
    let text = format!("Done in [the fix]({PULL}).");
    let mut rig = Rig::chat(vec![message("m", Speaker::Agent, &text)]);
    let (x, y) = rig.0.find(PULL).unwrap();
    rig.0.pointer_move(x, y);
    rig.frames();
    rig.0.pointer_move(x + 1.0, y);
    rig.frames();
    let [Some((url, [left, top, width, height]))] = &rig.0.state.pointed[..] else {
        panic!("{:?}", rig.0.state.pointed);
    };
    assert_eq!(url, PULL);
    assert!(*left < x && x < left + width && *top < y && y < top + height);
    rig.0.pointer_move(410.0, 890.0);
    rig.frames();
    assert_eq!(rig.0.state.pointed.len(), 2);
    assert_eq!(rig.0.state.pointed[1], None);
}

#[test]
fn a_pull_request_the_app_does_not_know_has_no_state() {
    let text = "Done in [the fix](https://github.com/shop/web/pull/99).";
    let rig = Rig::chat(vec![message("m", Speaker::Agent, text)]);
    assert!(rig.says("the fix"));
    for state in ["Open", "Merged", "Closed", "Draft"] {
        assert!(!rig.says(state), "{state}: {}", rig.tree());
    }
}

#[test]
fn code_is_copied_and_says_so_for_a_moment() {
    let mut rig = Rig::chat(vec![message("m", Speaker::Agent, "```sh\ncargo test\n```")]);
    rig.click("copy-m-0-0");
    assert!(rig.says("Copied"));
    let copied = rig
        .0
        .take_copy_request()
        .map(|copy| copy.content().text().to_owned());
    assert_eq!(copied.as_deref(), Some("cargo test"));
    let chat = &mut rig.0.state.chat;
    assert!(!chat.poll(0.5), "not yet");
    assert!(chat.poll(60.0));
    assert!(!chat.poll(61.0), "only once");
}

#[test]
fn a_long_message_of_the_users_is_cut_until_asked() {
    let long: Vec<String> = (0..40).map(|line| format!("line {line}")).collect();
    let long = long.join("\n\n");
    let mut rig = Rig::chat(vec![message("m", Speaker::User, &long)]);
    assert!(!rig.says("line 39"));
    rig.click("all-m");
    assert!(rig.says("line 39") && rig.says("Show less"));
    let whole = Rig::chat(vec![message("m", Speaker::Agent, &long)]);
    assert!(whole.says("line 39"), "an agent's is always whole");
}

#[test]
fn a_transcript_names_its_parts_to_a_screen_reader() {
    let text = "## Results\n\n- one\n\n| a | b |\n|--|--|\n| 1 | 2 |\n\n> said\n\n![shot](/a.png)";
    let rig = Rig::chat(vec![message("m", Speaker::Agent, text)]);
    let tree = rig.tree();
    for role in ["log", "heading", "list", "table", "blockquote"] {
        assert!(
            tree.contains(&format!("\"role\":\"{role}\"")),
            "{role}: {tree}"
        );
    }
    assert!(tree.contains("shot"), "{tree}");
}

fn question(options: &[&str], multi_select: bool) -> Question {
    let option = |label: &&str| QuestionOption {
        label: (*label).into(),
        detail: None,
    };
    Question {
        text: format!("Which of {}?", options.len()),
        options: options.iter().map(option).collect(),
        multi_select,
    }
}

fn answers(all: &[&[&str]]) -> FormReply {
    let answer = |answer: &&[&str]| answer.iter().map(|each| (*each).to_owned()).collect();
    FormReply::Answers(all.iter().map(answer).collect())
}

#[test]
fn questions_are_answered_with_the_keyboard() {
    let questions = vec![
        question(&["Red", "Blue"], false),
        question(&["Now", "Later"], true),
    ];
    let mut rig = Rig::form(Request::Questions(questions));
    assert!(rig.says("The captain needs your answer to continue") && rig.says("0 of 2 answered"));
    for role in ["radio-group", "radio-button", "check-box"] {
        assert!(
            rig.says(&format!("\"role\":\"{role}\"")),
            "{role}: {}",
            rig.tree()
        );
    }
    rig.click("form-send");
    assert!(rig.sent().is_empty(), "not all of them are answered");
    rig.click("form-option-0-0");
    rig.key(Key::Tab);
    rig.key(Key::Enter);
    rig.click("form-option-1-0");
    rig.click("form-option-1-1");
    rig.click("form-answer-1");
    rig.write("soon");
    rig.click("form-send");
    assert_eq!(
        rig.sent(),
        [answers(&[&["Blue"], &["Now", "Later", "soon"]])]
    );
    rig.click("form-send");
    assert_eq!(rig.sent().len(), 1, "it is on its way");
}

#[test]
fn a_typed_answer_takes_the_place_of_a_single_choice() {
    let mut rig = Rig::form(Request::Questions(vec![question(&["Red", "Blue"], false)]));
    rig.click("form-option-0-0");
    rig.click("form-answer-0");
    rig.write("green");
    let form = rig.0.state.form.as_ref().expect("there is a form");
    assert!(!form.is_picked(0, 0));
    // Return in the field sends it.
    rig.key(Key::Enter);
    assert_eq!(rig.sent(), [answers(&[&["green"]])]);

    let mut form = RequestForm::new(
        Request::Questions(vec![question(&["Red", "Blue"], false)]),
        "captain",
    );
    form.fields[0].insert("green");
    form.pick(0, 1);
    assert!(form.is_picked(0, 1) && form.fields[0].text.is_empty());
}

fn approval() -> Request {
    let option = |label: &str, declines| ApprovalOption {
        label: label.into(),
        warning: None,
        declines,
    };
    Request::Approval(Approval {
        question: "Run this command?".into(),
        prompt: "rm -r build".into(),
        reason: None,
        options: vec![
            option("Approve", false),
            option("Always", false),
            option("Decline", true),
        ],
    })
}

#[test]
fn a_note_goes_with_a_decline_and_not_with_an_approval() {
    for (option, note) in [(0, ""), (1, ""), (2, "too much")] {
        let mut rig = Rig::form(approval());
        rig.click("form-note");
        rig.write("too much");
        assert!(rig.sent().is_empty());
        rig.click(&format!("form-decision-{option}"));
        let note = note.to_owned();
        assert_eq!(rig.sent(), [FormReply::Decision { option, note }]);
    }
}

#[test]
fn the_main_approval_is_the_last_button() {
    let rig = Rig::form(approval());
    let x = |option: usize| {
        let place = rig.0.find(&format!("form-decision-{option}"));
        place.expect("the button is built").0
    };
    assert!(x(2) < x(1) && x(1) < x(0));
}

fn secret() -> Request {
    Request::Secret(SecretPrompt {
        label: "API key".into(),
        reason: "To read issues.".into(),
        placeholder: None,
        url: Some("https://linear.app/settings/api".into()),
    })
}

#[test]
fn a_secret_is_never_shown_and_is_gone_once_sent() {
    let mut rig = Rig::form(secret());
    rig.click("form-save");
    assert!(rig.sent().is_empty(), "there is nothing to save");
    rig.click("form-secret");
    rig.write("hunter2");
    assert!(!rig.says("hunter2"), "{}", rig.tree());
    rig.click("form-save");
    let secret = FormReply::Secret(Some("hunter2".into()));
    assert_eq!(rig.sent(), std::slice::from_ref(&secret));
    assert_eq!(format!("{secret:?}"), "Secret(…)");
    rig.finish(Err("No answer".into()));
    let typed = |rig: &Rig| {
        rig.0
            .state
            .form
            .as_ref()
            .map(|form| form.fields[0].text.clone())
    };
    assert_eq!(typed(&rig).as_deref(), Some("hunter2"), "to try again");
    rig.finish(Ok(()));
    assert_eq!(typed(&rig).as_deref(), Some(""));
}

#[test]
fn a_secret_can_be_declined_and_its_page_opened() {
    let mut rig = Rig::form(secret());
    assert!(rig.says("Get it at linear.app"));
    rig.key(Key::Tab);
    rig.key(Key::Enter);
    assert_eq!(rig.0.state.opened, ["https://linear.app/settings/api"]);
    rig.click("form-decline");
    assert_eq!(rig.sent(), [FormReply::Secret(None)]);
}

#[test]
fn what_only_t3_can_answer_leads_there() {
    let mut rig = Rig::form(Request::OnlyInT3 {
        kind: RequestKind::Link,
        title: "Link the build Mac".into(),
    });
    assert!(rig.says("This one can only be answered in T3."));
    rig.key(Key::Tab);
    rig.key(Key::Enter);
    assert_eq!(rig.0.state.others, ["t3"]);
}

#[test]
fn a_form_can_be_set_aside_for_a_message() {
    let mut rig = Rig::form(approval());
    assert!(rig.says("Write a message instead"));
    rig.key(Key::Tab);
    rig.key(Key::Tab);
    rig.key(Key::Tab);
    rig.key(Key::Enter);
    assert_eq!(rig.0.state.others, ["message"]);
}

#[test]
fn a_rows_version_changes_with_what_of_the_state_it_shows() {
    let row = message("m", Speaker::Agent, "```sh\ncargo test\n```");
    let other = message("n", Speaker::User, "hello");
    let mut rig = Rig::chat(vec![message("m", Speaker::Agent, "```sh\ncargo test\n```")]);
    let mut seen = vec![rig.0.state.chat.version_of(&row)];
    let others = rig.0.state.chat.version_of(&other);
    rig.click("copy-m-0-0");
    seen.push(rig.0.state.chat.version_of(&row));
    rig.0.state.chat.poll(60.0);
    assert_eq!(rig.0.state.chat.version_of(&row), seen[0]);
    for fold in ["m", "all-m", "work-m", "note-m"] {
        rig.0.state.chat.toggle(fold);
        seen.push(rig.0.state.chat.version_of(&row));
    }
    assert_eq!(rig.0.state.chat.version_of(&other), others);
    let count = seen.len();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), count, "each one shows");
}
