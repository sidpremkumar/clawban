//! A chat with a captain, made up: its transcript, and beside it the message box and the forms that take its place.

use std::collections::BTreeMap;
use std::rc::Rc;

use clawban_kit::board::PrState;
use clawban_kit::chat::{
    ActivitySummary, Approval, ApprovalOption, ChatActions, ChatBlock, ChatCx, ChatItem, ChatState,
    FormActions, FormReply, ItemKind, ItemStatus, Lookup, MediaState, MessageText, NoteKind,
    PullRequestMark, Question, QuestionOption, Request, RequestForm, RequestKind, SecretPrompt,
    Speaker, ToolCall, ToolKind, request_form, transcript,
};
use clawban_kit::composer::{
    Attachment, Composer, ComposerActions, Draft, SendButton, mention_hint,
};
use clawban_kit::markdown::{LinkIndex, LinkedCard, LinkedPullRequest, Media, MediaKind};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::{Button, icons};
use rune::{El, Pixels, col, el, row};

use super::{gallery, group};
use crate::pane::Workbench;

/// As wide as the captain's panel is at first.
const PANEL: f32 = 420.0;
const FORM: f32 = 340.0;

const DRAFT: &str = "Take [PLA-142 Move sessions to the new store](clawban://card/11111111-2222-3333-4444-555555555555) next:

- keep the `sessions` table until Friday
- run this first
```sh
cargo test -p store
```
then tell me";

const REPLY: &str = "The migration is ready in PR #31, and **nothing else** waits on it.

### What changed
1. Sessions are read from the new store
   - the old table stays until Friday
2. `Store::open` fails early when the schema is old

| Check | Before | After |
|:--|--:|--:|
| Board switch | 180 ms | 24 ms |
| Tests | 412 | 431 |

```rust
let store = Store::open(path)?;
store.migrate(Schema::LATEST)?;
```

> One thing to decide: PLA-142 asks for a flag, and I left it out.

![The board after the switch](/shots/board.png)

![A drag, start to end](/shots/drag.mp4)

[Open in Clawban](clawban://board/99999999-2222-3333-4444-555555555555)";

struct Demo;

impl Lookup for Demo {
    fn pull_request(&self, _: &str) -> Option<PullRequestMark> {
        Some(PullRequestMark {
            state: PrState::Open,
            title: Some("Move sessions to the new store".into()),
        })
    }

    fn media(&self, media: &Media) -> MediaState {
        match media.kind {
            MediaKind::Image => MediaState::Ready {
                pixels: picture(),
                size: (320.0, 120.0),
            },
            MediaKind::Video => MediaState::Video {
                poster: None,
                aspect: Some(2.4),
                seconds: Some(83.0),
                bytes: Some(4_300_000),
            },
        }
    }
}

/// A soft gradient, for a screenshot nobody took.
fn picture() -> Pixels {
    let (width, height) = (64_u8, 24_u8);
    let pixels = (0..height)
        .flat_map(|y| (0..width).flat_map(move |x| [60 + x * 2, 80 + y * 4, 200 - x, u8::MAX]));
    Pixels::from_rgba(u32::from(width), u32::from(height), pixels.collect())
}

pub struct ChatDemo {
    blocks: Vec<ChatBlock>,
    pub state: ChatState,
    draft: Draft,
    files: Vec<Attachment>,
    empty: Draft,
    forms: Vec<RequestForm>,
}

impl Default for ChatDemo {
    fn default() -> Self {
        let mut state = ChatState::default();
        state.toggle("work-ran");
        state.toggle("test");
        let file = |name: &str, picture: Option<Pixels>| Attachment {
            name: name.into(),
            is_image: picture.is_some(),
            picture,
        };
        Self {
            blocks: blocks(),
            state,
            draft: Draft::new(DRAFT),
            files: vec![
                file("board.png", Some(picture())),
                file("migration-notes.pdf", None),
            ],
            empty: Draft::default(),
            forms: forms(),
        }
    }
}

fn blocks() -> Vec<ChatBlock> {
    let cards = [LinkedCard {
        link: "clawban://card/11111111-2222-3333-4444-555555555555".into(),
        issue: Some((
            "PLA-142".into(),
            "https://linear.app/shop/issue/PLA-142/move-sessions".into(),
        )),
        pull_requests: vec![LinkedPullRequest {
            number: 31,
            url: "https://github.com/shop/web/pull/31".into(),
            repository: None,
        }],
    }];
    let index = LinkIndex::new(&cards, BTreeMap::new());
    let text = |speaker, source: &str| Rc::new(MessageText::new(speaker, source, &index));
    let message = |id: &str, speaker, source: &str| {
        let kind = ItemKind::Message {
            speaker,
            text: text(speaker, source),
            images: Vec::new(),
        };
        ChatItem::new(id, kind)
    };
    let tool = |id: &str, kind, summary: &str, input: &str, output: &str| {
        let some = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        let call = ToolCall {
            kind,
            summary: summary.into(),
            input: some(input),
            output: some(output),
        };
        ChatItem::new(id, ItemKind::Tool(call))
    };
    let work = |text: &str, detail: Option<&str>, failed, live, items| ChatBlock::Activity {
        summary: ActivitySummary {
            text: text.into(),
            detail: detail.map(Into::into),
            failed,
            live,
            from_clawban: false,
        },
        items,
    };
    let ran = vec![
        ChatItem::new(
            "ran",
            ItemKind::Reasoning("The old table has to stay.".into()),
        ),
        tool(
            "edit",
            ToolKind::Edit,
            "Edited `store.rs`",
            "",
            "+ let store = Store::open(path)?;",
        ),
        tool(
            "test",
            ToolKind::Command,
            "Ran `cargo test -p store`",
            "cargo test -p store",
            "running 431 tests\ntest result: FAILED. 430 passed; 1 failed",
        )
        .status(ItemStatus::Failed),
        tool(
            "search",
            ToolKind::Search,
            "Searched for `sessions`",
            "sessions",
            "",
        ),
    ];
    let live = vec![
        tool("read", ToolKind::Other, "Read 3 files", "", ""),
        tool(
            "lint",
            ToolKind::Command,
            "Running `cargo clippy`",
            "cargo clippy",
            "",
        )
        .status(ItemStatus::Running),
    ];
    let note = ItemKind::Note {
        kind: NoteKind::Minion,
        summary: "CI is green on #31, ready for a look".into(),
        body: text(Speaker::Agent, "CI is green on #31, ready for a look."),
    };
    let asked = ItemKind::Request {
        kind: RequestKind::Approval,
        text: "Run this command?".into(),
        form: Some(1),
    };
    let lost = ItemKind::Notice {
        text: "The connection to T3 was lost, and is back.".into(),
        error: false,
    };
    vec![
        ChatBlock::Item(message(
            "ask",
            Speaker::User,
            "Can you move sessions to the new store? See PLA-142.",
        )),
        work(
            "Edited a file, ran a command",
            Some("4 steps"),
            1,
            false,
            ran,
        ),
        ChatBlock::Item(message("reply", Speaker::Agent, REPLY)),
        ChatBlock::Item(ChatItem::new("minion", note)),
        ChatBlock::Item(ChatItem::new("lost", lost)),
        work("Running `cargo clippy`", None, 0, true, live),
        ChatBlock::Item(ChatItem::new("asked", asked).status(ItemStatus::Waiting)),
    ]
}

fn forms() -> Vec<RequestForm> {
    let option = |label: &str, detail: &str| QuestionOption {
        label: label.into(),
        detail: (!detail.is_empty()).then(|| detail.into()),
    };
    let questions = Request::Questions(vec![
        Question {
            text: "Where should sessions live until Friday?".into(),
            options: vec![
                option("Both stores", "Writes go to the old one too"),
                option("Only the new one", "Simpler, and no way back"),
            ],
            multi_select: false,
        },
        Question {
            text: "What should I check after the switch?".into(),
            options: vec![option("Sign-in", ""), option("The nightly job", "")],
            multi_select: true,
        },
    ]);
    let answer = |label: &str, warning: Option<&str>, declines| ApprovalOption {
        label: label.into(),
        warning: warning.map(Into::into),
        declines,
    };
    let approval = Request::Approval(Approval {
        question: "Run this command?".into(),
        prompt: "cargo run -p store -- migrate --to latest".into(),
        reason: Some("It changes the database, so it isn't approved by itself.".into()),
        options: vec![
            answer("Approve", None, false),
            answer(
                "Always allow",
                Some("It won't ask again in this thread"),
                false,
            ),
            answer("Decline", None, true),
        ],
    });
    let secret = Request::Secret(SecretPrompt {
        label: "Linear API key".into(),
        reason: "To read the issues of the Shop team.".into(),
        placeholder: Some("lin_api_…".into()),
        url: Some("https://linear.app/settings/api".into()),
    });
    let mut questions = RequestForm::new(questions, "captain");
    questions.pick(0, 0);
    let mut failed = RequestForm::new(secret, "agent");
    failed.finish(Err("T3 Code didn't answer. Try again.".into()));
    vec![
        questions,
        RequestForm::new(approval, "minion"),
        failed,
        RequestForm::new(
            Request::OnlyInT3 {
                kind: RequestKind::Link,
                title: "Link the build Mac".into(),
            },
            "agent",
        ),
    ]
}

fn chat(w: &mut Workbench) -> &mut ChatDemo {
    &mut gallery(w).chat
}

impl ChatDemo {
    fn send(&mut self) {
        let markdown = self.draft.markdown();
        let id = format!("sent-{}", self.blocks.len());
        let kind = ItemKind::Message {
            speaker: Speaker::User,
            text: Rc::new(MessageText::new(
                Speaker::User,
                &markdown,
                &LinkIndex::default(),
            )),
            images: Vec::new(),
        };
        self.blocks.push(ChatBlock::Item(ChatItem::new(id, kind)));
        self.draft.set("");
        self.files.clear();
    }
}

fn message_box(theme: &Theme, demo: &ChatDemo) -> El {
    let model = Button::secondary("Opus 5.6")
        .leading(&icons::GEAR)
        .build(theme);
    let actions = ComposerActions::new(
        |w: &mut Workbench| &mut chat(w).draft,
        |w: &mut Workbench, _| chat(w).send(),
    )
    .on_steer(|w: &mut Workbench, _| chat(w).send())
    .on_attach(|w: &mut Workbench, _| {
        chat(w).files.push(Attachment {
            name: "notes.txt".into(),
            picture: None,
            is_image: false,
        });
    })
    .on_remove_file(|w: &mut Workbench, at, _| {
        chat(w).files.remove(at);
    });
    Composer::new(
        &demo.draft,
        "Message the captain, @ for a card, / for a skill…",
    )
    .files(&demo.files)
    .control(model)
    .build(theme, actions)
}

fn quiet_box(theme: &Theme, demo: &ChatDemo) -> El {
    let actions = ComposerActions::new(|w: &mut Workbench| &mut chat(w).empty, |_, _| {})
        .on_attach(|_: &mut Workbench, _| {});
    Composer::new(&demo.empty, "Message the captain (⏎ queues, ⌘⇧⏎ steers)…")
        .button(SendButton::Stop)
        .build(theme, actions)
}

fn hinted_card(theme: &Theme) -> El {
    let p = &theme.p;
    el().size(260.0, 72.0)
        .padding(10.0)
        .radius(radius::LG)
        .fill(p.card.color())
        .border(1.0, p.hairline.color())
        .child(theme.text("Move sessions to the new store", TypeRole::Body, p.text))
        .child(mention_hint(theme, radius::LG))
}

fn forms_view(theme: &Theme, demo: &ChatDemo) -> impl Iterator<Item = El> {
    demo.forms.iter().enumerate().map(|(at, form)| {
        let actions = FormActions::new(
            move |w: &mut Workbench| chat(w).forms.get_mut(at),
            move |w: &mut Workbench, reply, _| {
                let result = match reply {
                    FormReply::Secret(Some(_)) => Err("This is only a gallery.".to_owned()),
                    _ => Ok(()),
                };
                chat(w).forms[at].finish(result);
            },
        )
        .on_open_in_t3(|_: &mut Workbench, _| {})
        .on_write_message(|_: &mut Workbench, _| {});
        el().key(format!("form-{at}"))
            .w(PANEL)
            .child(request_form(theme, form, &actions, FORM))
    })
}

pub fn view(theme: &Theme, demo: &ChatDemo) -> El {
    let actions = ChatActions::new(|w: &mut Workbench| &mut chat(w).state, |_, _, _| {});
    let cx = ChatCx {
        theme,
        state: &demo.state,
        actions: &actions,
        lookup: &Demo,
        width: PANEL,
    };
    let panel = col()
        .w(PANEL + 24.0)
        .shrink_by(0.0)
        .padding(12.0)
        .radius(radius::LG)
        .fill(theme.p.column.color())
        .border(1.0, theme.p.hairline.color())
        .child(transcript(&cx, &demo.blocks));
    let beside = col()
        .gap(16.0)
        .w(PANEL)
        .shrink_by(0.0)
        .child(group(theme, "Message box", [message_box(theme, demo)]))
        .child(group(theme, "While a turn runs", [quiet_box(theme, demo)]))
        .child(group(theme, "A card, with ⌘ held", [hinted_card(theme)]));
    let forms = col().gap(16.0).w(PANEL).shrink_by(0.0);
    let forms = forms.child(group(
        theme,
        "What an agent waits for",
        forms_view(theme, demo),
    ));
    row()
        .w_full()
        .flex_wrap()
        .items_start()
        .gap(24.0)
        .padding(20.0)
        .child(panel)
        .child(beside)
        .child(forms)
}
