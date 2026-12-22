//! The chat column. With no chat yet it asks which one, and starts none until the user chose.

use clawban_domain::board::Board;
use clawban_domain::board::review::ReviewBuddy;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::pr::ids::PrId;
use clawban_engine::command::ReviewEdit;
use clawban_kit::chat::Speaker;
use clawban_kit::composer::{Composer, ComposerActions};
use clawban_kit::effects::spinner;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{
    Button, EmptyState, ErrorState, Field, LoadingState, rule, workspace_header,
};
use rune::{El, PopupItem, PopupMenu, ScrollSpec, Tx, col, el, row};

use super::chat::{Conversation, QUESTION, thread};
use super::parts::message;
use super::rules::{self, buddy_title};
use super::sheets::Sheet;
use super::state::Shown;
use super::words;
use crate::shell::command::Command;
use crate::shell::state::AppState;

const MENU: &str = "review-chat-menu";

pub fn view(app: &AppState, theme: &Theme, shown: &Shown, pr: Option<&PrId>, width: f32) -> El {
    let buddy = rules::shown_buddy(&shown.config);
    let talk = thread(shown, pr);
    let bring = buddy
        .zip(pr)
        .and_then(|(buddy, pr)| bring_in(app, theme, buddy, pr));
    let body = match talk {
        Some(talk) => conversation(app, theme, talk, width),
        None => choose(app, theme, shown, pr),
    };
    col()
        .key("review-chat-pane")
        .role("region")
        .label("Chat")
        .w(width)
        .shrink_by(0.0)
        .h_full()
        .fill(theme.p.canvas.color())
        .child(header(theme, buddy, talk, pr))
        .children(bring)
        .child(el().w_full().grow(1.0).min_h(0.0).child(body))
}

fn header(
    theme: &Theme,
    buddy: Option<&ReviewBuddy>,
    talk: Option<&CoordinatorThread>,
    pr: Option<&PrId>,
) -> El {
    let p = &theme.p;
    let mark = buddy.map_or_else(
        || glyph(theme, &icons::BUBBLE_TEXT, TypeRole::Body, p.accent),
        |buddy| theme.text(&buddy.emoji, TypeRole::Body, p.text),
    );
    let (title, kind) = match (buddy, talk) {
        (Some(buddy), _) => (buddy.name.as_str(), Some("· buddy")),
        (None, Some(_)) => ("Chat about this PR", Some("· this PR")),
        (None, None) => ("Chat", None),
    };
    let leading = [
        mark.shrink_by(0.0),
        theme
            .text(title, TypeRole::Title, p.text)
            .role("heading")
            .truncate()
            .shrink()
            .min_w(0.0),
    ];
    let kind = kind.map(|kind| {
        theme
            .text(kind, TypeRole::Meta, p.text_faint)
            .shrink_by(0.0)
    });
    let has_pr = pr.is_some();
    let menu = Button::icon(&icons::ELLIPSIS, "Chat options")
        .key(MENU)
        .on_press(move |app: &mut AppState, tx| app.open_chat_menu(has_pr, tx));
    let hide = Button::icon(&icons::XMARK, "Hide the chat")
        .key("review-chat-hide")
        .on_press(|app: &mut AppState, tx| app.edit_review(ReviewEdit::ChatHidden(true), tx));
    let buttons = [menu, hide].map(|button| button.build(theme));
    workspace_header(theme, leading.into_iter().chain(kind), buttons)
}

/// With a buddy's chat open, the pull request on show can go in the message box. The user sends it.
fn bring_in(app: &AppState, theme: &Theme, buddy: &ReviewBuddy, pr: &PrId) -> Option<El> {
    app.pull(pr)?.detail.as_ref()?;
    let p = &theme.p;
    let words = if buddy.prs.contains(&pr.to_string()) {
        "Mention it again"
    } else {
        "Bring it into this chat"
    };
    let id = buddy.id;
    let open = format!("Open: {}#{}", pr.repo.name(), pr.number);
    let line = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .px(12.0)
        .py(6.0)
        .fill(p.column.faded(0.5))
        .child(
            theme
                .text(open, TypeRole::Mono, p.text_dim)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            Button::secondary(words)
                .key("review-bring-in")
                .help("Puts a link to this PR in the message box. Nothing is sent until you press send.")
                .on_press(move |app: &mut AppState, tx| app.bring_in(id, tx))
                .build(theme),
        );
    Some(col().w_full().shrink_by(0.0).child(line).child(rule(theme)))
}

fn conversation(app: &AppState, theme: &Theme, talk: &CoordinatorThread, width: f32) -> El {
    let blank = Conversation::default();
    let reviews = app.reviews();
    let open = reviews.and_then(|reviews| reviews.chat.talk(&talk.thread_id));
    let open = open.unwrap_or(&blank);
    let middle = |child: El| el().w_full().h_full().center().child(child);
    let room = width - 32.0;
    let transcript = match (&open.said, &open.error) {
        (Some(said), _) if !said.is_empty() => {
            let said = said.iter().enumerate().map(|(at, said)| {
                let speaker = if said.message.by_agent {
                    Speaker::Agent
                } else {
                    Speaker::User
                };
                message(
                    app,
                    theme,
                    (&format!("said-{at}"), speaker),
                    said.text.clone(),
                    room,
                )
            });
            col()
                .key(format!("review-transcript-{}", talk.thread_id))
                .role("log")
                .label("Messages")
                .w_full()
                .h_full()
                .scroll(ScrollSpec::stick_bottom())
                .child(col().w_full().gap(12.0).padding(16.0).children(said))
        }
        (_, Some(why)) => middle(
            ErrorState::new("Couldn't read this chat")
                .reason(why)
                .retry(
                    Button::secondary("Try Again")
                        .key("review-chat-retry")
                        .on_press(|app: &mut AppState, tx| app.read_review_chat(tx)),
                )
                .build(theme),
        ),
        (Some(_), None) => {
            middle(EmptyState::new(&icons::BUBBLE_TEXT, "Nothing was said yet").build(theme))
        }
        (None, None) => middle(LoadingState::Spinner("Reading the chat".to_owned()).build(theme)),
    };
    let actions = ComposerActions::new(
        |app: &mut AppState| app.review_draft(),
        |app: &mut AppState, tx: &mut Tx| app.send_review_message(tx),
    );
    let composer = Composer::new(&open.draft, "Message the agent")
        .can_send(!open.draft.is_empty())
        .build(theme, actions);
    let late = open
        .error
        .as_ref()
        .filter(|_| open.said.is_some())
        .map(|why| {
            theme
                .text(why, TypeRole::Meta, theme.p.amber_text)
                .role("status")
                .wrap()
                .max_lines(2)
                .px(12.0)
        });
    col()
        .w_full()
        .h_full()
        .child(el().w_full().grow(1.0).min_h(0.0).child(transcript))
        .children(late)
        .child(el().w_full().shrink_by(0.0).padding(12.0).child(composer))
}

fn small(theme: &Theme, text: &str) -> El {
    theme
        .text(text, TypeRole::Micro, theme.p.text_faint)
        .role("heading")
}

fn choose(app: &AppState, theme: &Theme, shown: &Shown, pr: Option<&PrId>) -> El {
    let view = app.view();
    let board = view.as_ref().and_then(|view| view.board(shown.board));
    let pane = app.reviews().map(|reviews| &reviews.chat);
    let out = col().w_full().gap(14.0).padding(16.0);
    let out = if board.is_none_or(|board| board.t3.is_none()) {
        out.child(no_project(theme, board))
    } else if pane.is_some_and(|pane| pane.has_t3 == Some(false)) {
        let body = "Install T3 Code to talk through pull requests with an agent.";
        out.child(notice(theme, "T3 Code isn't installed", body))
    } else {
        out.child(
            theme
                .text("Who do you want to talk to?", TypeRole::Title, theme.p.text)
                .role("heading"),
        )
        .children(resume(theme, shown))
        .child(new_buddy(theme))
        .children(pr.map(|pr| about_this(app, theme, pr)))
    };
    let error = pane.and_then(|pane| pane.start_error.as_ref()).map(|why| {
        let ink = theme.p.amber_text;
        row()
            .role("status")
            .w_full()
            .gap(6.0)
            .child(glyph(theme, &icons::WARNING_FILL, TypeRole::Meta, ink).shrink_by(0.0))
            .child(
                theme
                    .text(why, TypeRole::Meta, ink)
                    .wrap()
                    .shrink()
                    .min_w(0.0),
            )
    });
    col()
        .key("review-chat-choose")
        .w_full()
        .h_full()
        .scroll(ScrollSpec::default())
        .child(out.children(error))
}

fn notice(theme: &Theme, title: &str, body: &str) -> El {
    let p = &theme.p;
    col()
        .w_full()
        .gap(8.0)
        .child(theme.text(title, TypeRole::Title, p.text).role("heading"))
        .child(
            theme
                .text(body, TypeRole::Body, p.text_dim)
                .wrap()
                .max_w_full(),
        )
}

fn no_project(theme: &Theme, board: Option<&Board>) -> El {
    let id = board.map(|board| board.id);
    let open = Button::secondary("Board Settings…")
        .key("review-board-settings")
        .on_press(move |app: &mut AppState, tx| app.run(Command::BoardSettings(id), tx));
    let body = "Chats are T3 Code threads. Pick the project (usually the repo you review) in Board Settings.";
    notice(theme, "Link a T3 Code project to chat", body).child(row().child(open.build(theme)))
}

fn resume(theme: &Theme, shown: &Shown) -> Option<El> {
    let buddies: Vec<&ReviewBuddy> = rules::live_buddies(&shown.config).collect();
    let button = |buddy: &&ReviewBuddy| {
        let id = buddy.id;
        row().child(
            Button::secondary(buddy_title(buddy))
                .key(format!("review-resume-{id}"))
                .help(format!("Resume the chat with {}", buddy.name))
                .on_press(move |app: &mut AppState, tx| app.talk_to_buddy(Some(id), tx))
                .build(theme),
        )
    };
    (!buddies.is_empty()).then(|| {
        col()
            .w_full()
            .gap(6.0)
            .child(small(theme, "KEEP GOING WITH A REVIEW BUDDY"))
            .children(buddies.iter().map(button))
    })
}

fn new_buddy(theme: &Theme) -> El {
    let new = Button::secondary("New review buddy: kept across PRs")
        .key("review-new-buddy")
        .leading(&icons::PERSON)
        .on_press(|app: &mut AppState, tx| app.open_review_sheet(Sheet::buddy(), tx));
    col()
        .w_full()
        .gap(6.0)
        .child(small(theme, "OR START SOMETHING NEW"))
        .child(row().child(new.build(theme)))
}

fn about_this(app: &AppState, theme: &Theme, pr: &PrId) -> El {
    let p = &theme.p;
    let detail = app.pull(pr).and_then(|pull| pull.detail.as_ref());
    let Some(pane) = app.reviews().map(|reviews| &reviews.chat) else {
        return el();
    };
    let is_off = pane.is_starting || detail.is_none();
    let words = format!(
        "A chat just for {}#{}. Starting one sends the PR to T3 with your question.",
        pr.repo.name(),
        pr.number
    );
    let prompt = |(at, words): (usize, &'static str)| {
        row().child(
            Button::secondary(words)
                .key(format!("review-prompt-{at}"))
                .disabled(is_off)
                .on_press(move |app: &mut AppState, tx| app.start_review_chat(words, tx))
                .build(theme),
        )
    };
    let field = Field::new("Ask your own question", &pane.question)
        .key(QUESTION)
        .placeholder("Or ask your own question…")
        .lines(1, 5)
        .on_edit(|app: &mut AppState| &mut app.reviews_mut().chat.question)
        .on_submit(AppState::ask_own_question);
    let start = Button::secondary("Start")
        .key("review-question-start")
        .disabled(is_off || pane.question.text.trim().is_empty())
        .on_press(AppState::ask_own_question);
    let starting = pane.is_starting.then(|| {
        row()
            .role("status")
            .center_y()
            .gap(6.0)
            .child(spinner(p.text_dim.color(), theme.t.scaled(10.0), 1.5))
            .child(theme.text("Starting the thread…", TypeRole::Meta, p.text_dim))
    });
    col()
        .w_full()
        .gap(6.0)
        .child(
            theme
                .text(words, TypeRole::Meta, p.text_faint)
                .wrap()
                .max_w_full(),
        )
        .children(words::prompts(detail).into_iter().enumerate().map(prompt))
        .child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(el().grow(1.0).min_w(0.0).child(field.build(theme)))
                .child(start.build(theme)),
        )
        .children(starting)
}

impl AppState {
    fn ask_own_question(&mut self, tx: &mut Tx) {
        let question = self.reviews_mut().chat.question.text.clone();
        self.start_review_chat(&question, tx);
    }

    fn open_chat_menu(&mut self, has_pr: bool, tx: &mut Tx) {
        let Some(shown) = self.review_board() else {
            return;
        };
        let pr = self.review_pull(&shown);
        let buddy = rules::shown_buddy(&shown.config).map(|buddy| buddy.id);
        let talk = thread(&shown, pr.as_ref());
        let mut menu = PopupMenu::new();
        if has_pr {
            let own = PopupItem::new("own", "A chat just for this PR");
            menu = menu.item(own.checked(buddy.is_none()));
        }
        let live = rules::live_buddies(&shown.config);
        menu = menu.items(live.map(|b| {
            PopupItem::new(b.id.to_string(), buddy_title(b)).checked(Some(b.id) == buddy)
        }));
        menu = menu
            .item(PopupItem::new("new", "New Review Buddy…"))
            .separator();
        if talk.is_some() {
            menu = menu.item(PopupItem::new("open", "Open in T3 Code"));
        }
        if buddy.is_some() {
            menu = menu
                .item(PopupItem::new("retire", "Retire This Buddy"))
                .item(
                    PopupItem::new("remove", "Remove This Buddy From the Board").destructive(true),
                );
        } else if talk.is_some() {
            menu = menu.item(PopupItem::new(
                "forget",
                "Start a Different Chat for This PR",
            ));
        }
        tx.popup_menu(menu, MENU, move |app: &mut Self, picked, tx| {
            if let Some(picked) = picked {
                app.pick_in_chat_menu(picked, tx);
            }
        });
    }

    /// Does what the chat's menu says.
    pub(super) fn pick_in_chat_menu(&mut self, picked: &str, tx: &mut Tx) {
        let Some(shown) = self.review_board() else {
            return;
        };
        let buddy = rules::shown_buddy(&shown.config).map(|buddy| buddy.id);
        match (picked, buddy) {
            ("own", _) => self.talk_to_buddy(None, tx),
            ("new", _) => self.open_review_sheet(Sheet::buddy(), tx),
            ("open", _) => self.open_review_thread(tx),
            ("retire", Some(id)) => self.retire_buddy(id, true, tx),
            ("remove", Some(id)) => self.remove_buddy(id, tx),
            ("forget", _) => {
                if let Some(pr) = self.review_pull(&shown) {
                    self.edit_review(ReviewEdit::Thread(pr.to_string(), None), tx);
                }
            }
            (id, _) => {
                let mut all = rules::live_buddies(&shown.config);
                let buddy = all.find(|buddy| buddy.id.to_string() == id).map(|b| b.id);
                if buddy.is_some() {
                    self.talk_to_buddy(buddy, tx);
                }
            }
        }
    }
}
