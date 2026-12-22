//! The chat in the whole app, on the demo's boards.

mod drafts;
mod mentions;
mod note;
mod panels;
mod pressure;
mod pull_card;
mod readers;
mod review;

use std::time::Duration;

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::card::agent::RequestKind;
use clawban_domain::chat::transcript::{Item, ItemKind, ItemStatus};
use clawban_domain::coordinator::Minion;
use clawban_domain::ids::{ThreadId, TranscriptItemId};
use clawban_domain::time::{Clock, SystemClock};
use clawban_engine::command::{CoordinatorCommand, PanelEdit, SettingsCommand, UiCommand};
use clawban_store::settings::ui_state::PanelTab;
use rune::{Key, Mods};

use super::chat::{Chat, Fate, Status};
use super::chats::{Chats, FIELD, TRANSCRIPT, item_key};
use super::source::{Batch, Facts, Lines, Read};
use super::subject::{self, Who};
use super::thread::Line;
use super::{demo, links, scenes};
use crate::screens::bridge::outside;
use crate::shell::command::Command;
use crate::shell::state::AppState;
use crate::testing::Rig;

/// The app in one of this screen's scenes.
fn scene(name: &str) -> Rig {
    let mut rig = Rig::new();
    let (_, set) = scenes::ALL
        .iter()
        .find(|(scene, _)| *scene == name)
        .unwrap_or_else(|| panic!("no scene `{name}`"));
    rig.update(|app, _| set(app));
    rig.frames();
    rig
}

fn chats(rig: &Rig) -> &Chats {
    rig.app().chats().unwrap()
}

fn shown(rig: &Rig) -> ThreadId {
    chats(rig).shown.as_ref().unwrap().thread().clone()
}

fn chat(rig: &Rig) -> &Chat {
    chats(rig).get(&shown(rig)).unwrap()
}

/// What a screen reader is told, all of it.
fn spoken(rig: &Rig) -> String {
    rig.rt.accessibility_json().to_string()
}

pub fn toasts(rig: &Rig) -> Vec<String> {
    let toasts = &rig.app().toasts;
    let toasts = toasts.ids().into_iter().filter_map(|id| toasts.get(id));
    toasts
        .map(|toast| {
            format!(
                "{} {}",
                toast.title,
                toast.detail.clone().unwrap_or_default()
            )
        })
        .collect()
}

/// The name of what has the keyboard.
fn focused(rig: &Rig) -> Option<String> {
    let elements = rig.rt.elements();
    let on = elements.into_iter().find(|e| e.focused)?;
    on.accessible_name.or(on.label).or(on.key)
}

fn write(rig: &mut Rig, text: &str) {
    rig.click(FIELD);
    rig.rt.paste(text);
    rig.frames();
}

const NONE: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    logo: false,
    cmd: false,
};
const STEER: Mods = Mods {
    shift: true,
    logo: true,
    cmd: true,
    ..NONE
};

fn message(ordinal: i64, text: &str) -> Line {
    Line {
        ordinal,
        item: Item {
            id: TranscriptItemId::new(format!("new-{ordinal}")),
            status: ItemStatus::Completed,
            streaming: false,
            kind: ItemKind::Message {
                is_user: false,
                text: text.to_owned(),
                images: Vec::new(),
                from_agent: false,
            },
        },
        ask: None,
    }
}

fn hear(rig: &mut Rig, lines: Vec<Line>) {
    let thread = shown(rig);
    let facts = chat(rig).facts.clone();
    let lines = Lines::Merge(lines);
    rig.update(|app, tx| {
        app.hear_chat(&thread, Read::Changed(Box::new(Batch { lines, facts })), tx)
    });
}

/// How far the end of the transcript is under the bottom of its viewport.
fn gap(rig: &Rig) -> f32 {
    let elements = rig.rt.elements();
    let of = |key: &str| {
        elements
            .iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap()
            .rect
    };
    let last = chat(rig)
        .rows()
        .rows()
        .last()
        .unwrap()
        .block
        .id()
        .to_owned();
    let (row, view) = (of(&item_key(&shown(rig), &last)), of(TRANSCRIPT));
    (row[1] + row[3]) - (view[1] + view[3])
}

fn top_of(rig: &Rig, row: &str) -> Option<f32> {
    let elements = rig.rt.elements();
    let found = elements.iter().find(|e| e.key.as_deref() == Some(row));
    found.map(|e| e.rect[1])
}

fn scroll(rig: &mut Rig, by: f32) {
    let (x, y) = rig.rt.find(TRANSCRIPT).unwrap();
    rig.rt.pointer_move(x, y);
    rig.rt.wheel(x, y, by);
    for _ in 0..40 {
        rig.rt.frame(1.0 / 60.0);
    }
}

fn hear_long(rig: &mut Rig, items: usize) {
    let thread = shown(rig);
    rig.update(|app, tx| app.hear_chat(&thread, demo::long(items), tx));
}

#[test]
fn a_chat_opens_at_its_end_and_follows_it() {
    let mut rig = scene("captain/chat");
    assert!(gap(&rig) <= 0.0, "{}", gap(&rig));
    hear_long(&mut rig, 240);
    assert!(gap(&rig) <= 0.0, "{}", gap(&rig));
    // Its last message grows by more at once than what counts as being at the end.
    for lines in [1, 8, 40] {
        hear(&mut rig, vec![message(1000, &"A line.\n\n".repeat(lines))]);
        rig.frames();
        assert!(gap(&rig).abs() < 20.0, "{lines} lines: {}", gap(&rig));
    }
    assert!(!chat(&rig).unpinned);
}

#[test]
fn a_reader_away_from_the_end_stays_where_they_are() {
    let mut rig = scene("captain/chat");
    hear_long(&mut rig, 240);
    scroll(&mut rig, 900.0);
    assert!(chat(&rig).unpinned);
    let elements = rig.rt.elements();
    let row = elements.iter().find(|e| {
        let is_row = e.key.as_deref().is_some_and(|key| key.starts_with("chat-"));
        is_row && e.rect[1] > 150.0
    });
    let row = row.and_then(|e| e.key.clone()).unwrap();
    let before = top_of(&rig, &row).unwrap();
    for at in 1000..1020 {
        hear(&mut rig, vec![message(at, "Another one.")]);
    }
    let after = top_of(&rig, &row).unwrap();
    assert!((before - after).abs() < 1.0, "{before} then {after}");
    assert!(spoken(&rig).contains("Jump to latest"));

    rig.click("jump-to-latest");
    scroll(&mut rig, 0.0);
    assert!(!chat(&rig).unpinned);
    hear(&mut rig, vec![message(2000, "The last one.")]);
    assert!(gap(&rig).abs() < 20.0, "{}", gap(&rig));
}

#[test]
fn scrolling_to_the_top_builds_earlier_messages_and_keeps_the_place() {
    let mut rig = scene("captain/chat");
    hear_long(&mut rig, 400);
    let first = chat(&rig).rows().rows()[0].block.id().to_owned();
    let hidden = chat(&rig).hidden();
    assert!(hidden > 300);
    scroll(&mut rig, 100_000.0);
    assert!(chat(&rig).hidden() < hidden);
    let top = top_of(&rig, &item_key(&shown(&rig), &first));
    assert!(
        top.is_some_and(|top| top > -400.0 && top < 800.0),
        "{top:?}"
    );

    // Another chat, and back: only its end is built again.
    let captain = shown(&rig);
    let board = rig.app().selected.unwrap();
    let view = rig.app().view().unwrap();
    let card = view
        .cards_on(board)
        .find(|card| card.agent.is_some())
        .unwrap()
        .id;
    rig.update(|app, tx| {
        app.apply(UiCommand::OpenAgentChat(card), tx);
    });
    assert_ne!(shown(&rig), captain);
    let edit = PanelEdit::OpenOn(PanelTab::Chat);
    rig.update(|app, tx| {
        app.apply(UiCommand::Panel { board, edit }, tx);
    });
    assert_eq!(shown(&rig), captain);
    assert_eq!(chat(&rig).hidden(), hidden);
}

/// The chat has this one message, of the same id in every chat.
pub fn start_afresh(rig: &mut Rig, thread: &ThreadId, text: &str) {
    let lines = Lines::All(vec![message(0, text)]);
    let facts = Facts::default();
    rig.update(|app, tx| {
        *app.chats_mut().chat(thread) = Chat::default();
        let read = Read::Changed(Box::new(Batch { lines, facts }));
        app.hear_chat(thread, read, tx);
    });
}

/// Item ids are only told apart within a thread.
#[test]
fn two_chats_with_the_same_ids_share_no_row() {
    let mut rig = scene("captain/chat");
    let captain = shown(&rig);
    let view = rig.app().view().unwrap();
    let mut cards = view.cards_on(rig.app().selected.unwrap());
    let is_other = |card: &clawban_domain::card::Card| {
        let agent = card.agent.as_ref();
        agent.is_some_and(|agent| agent.can_chat() && agent.thread_id != captain)
    };
    let card = cards.find(|card| is_other(card)).unwrap();
    let agents = card.agent.as_ref().unwrap().thread_id.clone();
    let id = card.id;
    // Each starts afresh with one message of the same id.
    let says = [(&captain, "From the captain"), (&agents, "From the agent")];
    for (thread, text) in says {
        start_afresh(&mut rig, thread, text);
    }
    let row = |rig: &Rig| {
        let row = &chat(rig).rows().rows()[0];
        (row.block.id().to_owned(), row.version)
    };
    let first = row(&rig);
    assert!(spoken(&rig).contains("From the captain"));
    rig.update(|app, tx| {
        app.apply(UiCommand::OpenAgentChat(id), tx);
    });
    assert_eq!(shown(&rig), agents);
    assert_eq!(row(&rig), first, "the same id and version");
    let said = spoken(&rig);
    assert!(said.contains("From the agent") && !said.contains("From the captain"));
}

#[test]
fn a_tick_with_nothing_new_builds_nothing() {
    let mut rig = scene("captain/chat");
    let built = |rig: &Rig| chats(rig).built.get();
    let before = built(&rig);
    assert!(before > 0);
    for _ in 0..20 {
        rig.frames();
    }
    assert_eq!(built(&rig), before);
    // The same again, as after a look at a thread whose clock moved on.
    let old = chat(&rig).thread.items().len();
    hear(&mut rig, Vec::new());
    assert_eq!(
        (built(&rig), chat(&rig).thread.items().len()),
        (before, old)
    );

    hear(&mut rig, vec![message(500, "New")]);
    assert_eq!(built(&rig), before + 1, "only the new row is built");
}

#[test]
fn two_thousand_messages_open_without_a_hitch() {
    let mut rig = scene("captain/chat");
    let thread = shown(&rig);
    let read = demo::long(2_000);
    let start = SystemClock.instant();
    rig.rt.update(|app, tx| app.hear_chat(&thread, read, tx));
    let heard = SystemClock.instant() - start;
    rig.rt.frame(1.0 / 60.0);
    let shown = SystemClock.instant() - start;
    println!("2,000 items: {heard:?} to take in, {shown:?} with the first frame");
    assert!(chat(&rig).rows().rows().len() <= super::window::INITIAL);
}

/// For the report: `cargo test --release -p clawban-mac long_chats -- --ignored --nocapture`.
#[test]
#[ignore = "measures time, which a busy machine spoils"]
fn long_chats_keep_up_with_what_is_written() {
    let ms = |start: std::time::Instant| (SystemClock.instant() - start).as_secs_f64() * 1000.0;
    for count in [2_000, 20_000] {
        let mut rig = scene("captain/chat");
        let thread = shown(&rig);
        let read = demo::long(count);
        let start = SystemClock.instant();
        rig.rt.update(|app, tx| app.hear_chat(&thread, read, tx));
        rig.rt.frame(1.0 / 60.0);
        println!("{count} items: {:.1} ms until they are on show", ms(start));
        let last = i64::try_from(count).unwrap() * 2;
        let mut words = String::new();
        let mut took: Vec<_> = (0..200)
            .map(|_| {
                words.push_str("a few more words ");
                let start = SystemClock.instant();
                hear(&mut rig, vec![message(last, &words)]);
                ms(start)
            })
            .collect();
        took.sort_by(f64::total_cmp);
        println!(
            "  a message that grows, each time: p50 {:.2} ms, p99 {:.2} ms, most {:.2} ms",
            took[100], took[198], took[199]
        );
    }
}

#[test]
fn a_message_says_that_it_was_not_sent() {
    let mut rig = scene("captain/chat");
    write(&mut rig, "Ship it tonight?");
    assert!(chat(&rig).can_send());
    rig.key(Key::Enter, NONE);
    assert!(!chat(&rig).can_send(), "the box is empty again");
    assert!(matches!(chat(&rig).posts[0].fate, Fate::NotSent(_)));
    let tree = spoken(&rig);
    assert!(tree.contains("Ship it tonight?"));
    assert!(tree.contains("not sent (dry run)"));
    assert!(tree.contains("Send a message to the captain"));

    let id = chat(&rig).posts[0].id;
    rig.click(&format!("take-back-{id}"));
    assert_eq!(chat(&rig).draft.markdown(), "Ship it tonight?");
    assert!(chat(&rig).posts.is_empty());
    assert_eq!(focused(&rig).as_deref(), Some("Message"));
}

#[test]
fn stopping_and_the_queue_say_that_nothing_happened() {
    let mut rig = scene("captain/queue");
    for (key, would) in [
        ("Steer-run-2", "Send a queued message to the captain"),
        ("Send now-run-2", "Send a queued message to the captain"),
        ("Remove-run-2", "Take back a message queued for the captain"),
    ] {
        rig.update(|app, _| app.toasts.dismiss_all());
        rig.click(key);
        assert!(
            toasts(&rig).iter().any(|toast| toast.contains(would)),
            "{key}: {:?}",
            toasts(&rig)
        );
        assert!(chat(&rig).pushing.is_empty());
    }
    rig.update(|app, tx| {
        app.toasts.dismiss_all();
        let shown = app.chats().unwrap().shown.clone().unwrap();
        app.stop_turn(&shown, tx);
    });
    let [toast] = &toasts(&rig)[..] else {
        panic!("{:?}", toasts(&rig))
    };
    assert!(toast.contains("Dry run: nothing was sent"), "{toast}");
    assert!(toast.contains("Stop the captain's turn"), "{toast}");
}

#[test]
fn a_model_that_was_not_changed_goes_back() {
    let mut rig = scene("captain/chat");
    let on = chats(&rig).shown.clone().unwrap();
    let before = chat(&rig).model().unwrap().clone();
    let other = clawban_domain::board::workspace::ThreadModel {
        model: "claude-sonnet-5-5".to_owned(),
        ..before.model.clone()
    };
    let next = before.switched_to(other, chats(&rig).providers());
    rig.update(|app, tx| app.set_model(&on, before.clone(), tx));
    assert!(toasts(&rig).is_empty(), "nothing to change");
    rig.update(|app, tx| app.set_model(&on, next.clone(), tx));
    assert!(
        toasts(&rig)[0].contains("Change the captain's model"),
        "{:?}",
        toasts(&rig)
    );
    assert_eq!(chat(&rig).model(), Some(&before));
    assert!(!chat(&rig).is_changing_model);

    // One that was taken shows until T3 says what the thread uses now.
    let thread = shown(&rig);
    rig.update(|app, _| app.chats_mut().chat(&thread).picked_model = Some(next.clone()));
    assert!(spoken(&rig).contains("Claude Sonnet 5.5"));
    hear(&mut rig, Vec::new());
    assert_eq!(chat(&rig).model(), Some(&next));
    let mut facts = chat(&rig).facts.clone();
    facts.model.as_mut().unwrap().selection = next.clone();
    let lines = Lines::Merge(Vec::new());
    rig.update(|app, tx| {
        app.hear_chat(&thread, Read::Changed(Box::new(Batch { lines, facts })), tx)
    });
    assert_eq!(
        (chat(&rig).model(), &chat(&rig).picked_model),
        (Some(&next), &None)
    );
}

#[test]
fn each_kind_of_request_is_answered_by_keyboard_and_not_sent() {
    for (name, kind) in [
        ("captain/question", RequestKind::Question),
        ("captain/approval", RequestKind::Approval),
        ("captain/secret", RequestKind::Secret),
    ] {
        let mut rig = scene(name);
        let request = chat(&rig).facts.request.clone().unwrap();
        assert_eq!(request.kind, kind);
        let thread = shown(&rig);
        let reply = match kind {
            RequestKind::Question => {
                clawban_kit::chat::FormReply::Answers(vec![vec!["Ask first".to_owned()]])
            }
            RequestKind::Approval => clawban_kit::chat::FormReply::Decision {
                option: 0,
                note: String::new(),
            },
            _ => clawban_kit::chat::FormReply::Secret(None),
        };
        rig.update(|app, tx| {
            let shown = app.chats().unwrap().shown.clone().unwrap();
            app.answer_request(&shown, &reply, tx);
        });
        assert!(
            toasts(&rig)[0].contains("Answer the agent's request"),
            "{:?}",
            toasts(&rig)
        );
        // It wasn't answered, so it still stands.
        assert!(chats(&rig).get(&thread).unwrap().open_form().is_some());
        // Every control of the form is reached with Tab.
        let mut reached = std::collections::BTreeSet::new();
        for _ in 0..40 {
            rig.key(Key::Tab, NONE);
            reached.extend(focused(&rig));
        }
        assert!(reached.len() > 3, "{name}: {reached:?}");
    }
}

#[test]
fn a_captain_starts_a_minion_starts_and_a_lost_chat_starts_again_only_when_live() {
    let mut rig = outside::rig();
    let empty = rig.board("Chores");
    rig.update(|app, tx| app.start_crew(empty, tx));
    // Nowhere to work: this is no dry run's business.
    let starts = &chats(&rig).starts;
    assert_eq!(
        starts.error(empty),
        Some("Link the board to a project or repo in Board Settings first.")
    );

    let mut rig = scene("captain/recovery");
    let board = rig.app().selected.unwrap();
    rig.click("recover-start");
    assert!(
        toasts(&rig)[0].contains("Start a new captain session"),
        "{:?}",
        toasts(&rig)
    );
    assert!(chat(&rig).can_send(), "what was written stays");
    rig.update(|app, tx| {
        app.toasts.dismiss_all();
        app.captain_act(board, "start-minion", tx);
    });
    assert!(
        toasts(&rig)[0].contains("Start a new minion session"),
        "{:?}",
        toasts(&rig)
    );
    rig.update(|app, tx| {
        app.toasts.dismiss_all();
        app.owed_pressed(
            board,
            clawban_kit::board::ObligationsPress::ResendDigest,
            tx,
        );
    });
    assert!(
        toasts(&rig)[0].contains("Send the captain its inbox again"),
        "{:?}",
        toasts(&rig)
    );
}

#[test]
fn a_captain_and_a_minion_are_removed_and_a_dry_run_says_the_pane_stays() {
    let mut rig = outside::rig();
    let board = rig.board("Trailhead");
    let captain = |rig: &Rig| {
        rig.app()
            .view()
            .unwrap()
            .board(board)
            .unwrap()
            .captain
            .clone()
    };
    let mut in_rex = captain(&rig).unwrap();
    in_rex.thread.runtime = Some(RuntimeKind::Rex);
    let minion = Box::new(Minion {
        thread: in_rex.thread.clone(),
    });
    rig.update(|app, tx| {
        app.apply(CoordinatorCommand::SetMinion(board, Some(minion)), tx);
        app.captain_act(board, "remove", tx);
    });
    assert!(captain(&rig).is_none());
    assert!(toasts(&rig).is_empty(), "a T3 thread just stays");
    rig.update(|app, tx| app.captain_act(board, "remove-minion", tx));
    let view = rig.app().view().unwrap();
    assert!(view.board(board).unwrap().minion.is_none());
    assert!(
        toasts(&rig)[0].contains("Let go of the minion's Rex pane"),
        "{:?}",
        toasts(&rig)
    );
}

#[test]
fn a_draft_goes_to_the_new_thread_unless_something_is_there() {
    let (old, new) = (ThreadId::new("old"), ThreadId::new("new"));
    let mut chats = Chats::default();
    chats.chat(&old).draft.set("Unsent note");
    chats.hand_over(&old, &new);
    assert_eq!(chats.chat(&new).draft.markdown(), "Unsent note");
    assert!(!chats.chat(&old).can_send());

    chats.chat(&old).draft.set("Another");
    chats.hand_over(&old, &new);
    assert_eq!(chats.chat(&new).draft.markdown(), "Unsent note");
}

#[test]
fn a_draft_outlives_another_tab_and_another_theme() {
    let mut rig = scene("captain/chat");
    let words = "Keep this half-typed reply";
    write(&mut rig, words);
    let board = rig.app().selected.unwrap();
    for tab in [PanelTab::Inbox, PanelTab::Canvas, PanelTab::Chat] {
        rig.update(|app, tx| {
            let edit = PanelEdit::OpenOn(tab);
            app.apply(UiCommand::Panel { board, edit }, tx);
        });
    }
    assert_eq!(chat(&rig).draft.markdown(), words);
    assert!(rig.rt.find(FIELD).is_some());
}

#[test]
fn an_agents_chat_opens_in_the_panel_and_the_captain_comes_back() {
    let mut rig = scene("captain/chat");
    let board = rig.app().selected.unwrap();
    let view = rig.app().view().unwrap();
    let is_it = |card: &&clawban_domain::card::Card| {
        card.agent
            .as_ref()
            .is_some_and(clawban_domain::card::agent::CardAgent::can_chat)
    };
    let card = view.cards_on(board).find(is_it).unwrap().id;
    let who = |app: &AppState| subject::on_show(app).map(|subject| subject.who);
    let open = |rig: &mut Rig| {
        rig.update(|app, tx| {
            app.apply(UiCommand::OpenAgentChat(card), tx);
        })
    };
    open(&mut rig);
    assert_eq!(who(rig.app()), Some(Who::Agent(card)));
    assert!(spoken(&rig).contains("Back to the captain"));
    rig.click("back-to-captain");
    assert_eq!(who(rig.app()), Some(Who::Captain));

    // Closing the panel forgets the agent as well.
    open(&mut rig);
    rig.run(Command::ClosePanel);
    rig.update(|app, tx| {
        let edit = PanelEdit::OpenOn(PanelTab::Chat);
        app.apply(UiCommand::Panel { board, edit }, tx);
    });
    assert_eq!(who(rig.app()), Some(Who::Captain));
}

#[test]
fn a_failed_reading_keeps_what_was_read_and_a_lost_thread_says_so() {
    let mut rig = scene("captain/chat");
    let thread = shown(&rig);
    rig.update(|app, tx| app.hear_chat(&thread, Read::Failed("busy".to_owned()), tx));
    assert_eq!(chat(&rig).status, Status::Ready);
    rig.update(|app, tx| app.hear_chat(&thread, Read::Missing, tx));
    assert!(spoken(&rig).contains("T3 can't find this thread any more."));
}

#[test]
fn a_sent_message_goes_once_the_thread_has_it() {
    let mut chat = Chat::default();
    chat.heard(demo::long(8), "captain");
    chat.draft.set("One more");
    let (id, sent) = chat.post();
    assert_eq!(sent, "One more");
    chat.settle_post(id, Fate::Sent);
    assert_eq!(chat.posts.len(), 1);
    let mut line = message(100, "One more");
    if let ItemKind::Message { is_user, .. } = &mut line.item.kind {
        *is_user = true;
    }
    let lines = Lines::Merge(vec![line]);
    chat.heard(
        Read::Changed(Box::new(Batch {
            lines,
            facts: Facts::default(),
        })),
        "captain",
    );
    assert!(chat.posts.is_empty());
}

#[test]
fn a_queued_message_goes_from_the_chat_once_t3_lists_it() {
    let mut chat = Chat::default();
    chat.heard(demo::long(8), "captain");
    chat.draft.set("Then the notes");
    let (id, _) = chat.post();
    let mut facts = Facts::default();
    facts
        .queue
        .queued
        .push(clawban_integrations::t3::db::queue::QueuedRun {
            id: clawban_integrations::t3::command::RunId::new("r"),
            text: Some("Then the notes\n\n[Clawban] and what rides along".to_owned()),
            automatic: false,
        });
    let lines = Lines::Merge(Vec::new());
    chat.heard(Read::Changed(Box::new(Batch { lines, facts })), "captain");
    assert_eq!(chat.posts.len(), 1, "it is still on its way");
    chat.settle_post(id, Fate::Sent);
    assert!(chat.posts.is_empty());
}

#[test]
fn escape_closes_the_panel_and_dragging_its_edge_is_remembered() {
    let mut rig = scene("captain/chat");
    let board = rig.app().selected.unwrap();
    let width = |rig: &Rig| clawban_engine::query::captain_width(&rig.app().ui(), board);
    let before = width(&rig);
    let (x, y) = rig.rt.find("resize-panel").unwrap();
    rig.rt.pointer_move(x, y);
    rig.rt.pointer_down(x, y);
    for step in 1..=5 {
        #[expect(clippy::cast_precision_loss, reason = "a few points")]
        rig.rt.pointer_move(x - 12.0 * step as f32, y);
        rig.rt.frame(1.0 / 60.0);
    }
    rig.rt.pointer_up(x - 60.0, y);
    rig.frames();
    assert!(
        (width(&rig) - before - 60.0).abs() < 4.0,
        "{before} then {}",
        width(&rig)
    );

    rig.click(FIELD);
    rig.key(Key::Escape, NONE);
    assert!(rig.rt.find(FIELD).is_none());
}

#[test]
fn every_control_of_the_panel_has_a_name_and_the_keyboard_gets_to_it() {
    for (name, wanted) in [
        (
            "captain/chat",
            [
                "Captain options",
                "Close",
                "Attach files",
                "Copy debug info",
            ]
            .as_slice(),
        ),
        (
            "captain/recovery",
            &["New Captain & Send", "Switch Thread…", "Dismiss"],
        ),
        ("captain/queue", &["Steer", "Send now", "Remove", "Stop"]),
    ] {
        let mut rig = scene(name);
        let elements = rig.rt.elements();
        for element in elements.iter().filter(|e| e.role == "button") {
            let has_name = element
                .accessible_name
                .as_ref()
                .is_some_and(|name| !name.is_empty());
            assert!(
                has_name,
                "{name}: a button without a name: {:?}",
                element.key
            );
        }
        let mut reached = Vec::new();
        for _ in 0..300 {
            rig.key(Key::Tab, NONE);
            reached.extend(focused(&rig));
        }
        for control in wanted {
            assert!(
                reached.iter().any(|name| name.starts_with(control)),
                "{name}: {control} in {reached:?}"
            );
        }
    }
}

#[test]
fn a_card_named_from_elsewhere_goes_in_at_the_caret() {
    let mut rig = scene("captain/chat");
    let board = rig.app().selected.unwrap();
    let view = rig.app().view().unwrap();
    let with_issue = |card: &&clawban_domain::card::Card| card.linear_issue().is_some();
    let card = view.cards_on(board).find(with_issue).unwrap();
    let named = clawban_domain::search::mentions::card_reference(card);
    let issue = card.linear_issue().unwrap().url.clone();

    write(&mut rig, "Start  today");
    let thread = shown(&rig);
    rig.update(|app, _| {
        app.chats_mut()
            .chat(&thread)
            .draft
            .set_caret("Start ".len())
    });
    // The inbox has no box to write in, so the chat comes back.
    let edit = PanelEdit::Tab(PanelTab::Inbox);
    rig.update(|app, tx| {
        app.apply(UiCommand::Panel { board, edit }, tx);
    });
    let id = card.id;
    rig.update(|app, tx| app.mention_card(id, tx));
    assert_eq!(chat(&rig).draft.markdown(), format!("Start {named} today"));
    assert_eq!(focused(&rig).as_deref(), Some("Message"));

    // Without ⌘ a link opens; what the same link names goes by its card, a pull request nobody has by its address.
    let app = rig.app();
    assert_eq!(app.reference_to(&issue).as_deref(), Some(named.as_str()));
    let link = format!("clawban://card/{id}");
    assert_eq!(app.reference_to(&link).as_deref(), Some(named.as_str()));
    let stray = "https://github.com/o/other/pull/9";
    assert_eq!(app.reference_to(stray).as_deref(), Some(stray));
    assert_eq!(app.reference_to("https://example.com"), None);
}

/// Linear's own list of teams is saved with the settings, so a ticket of a team without a board is known too.
#[test]
fn a_ticket_no_card_has_is_linked_when_linear_lists_its_team() {
    let mut rig = scene("captain/chat");
    let board = rig.app().selected.unwrap();
    let said = |rig: &Rig| {
        let teams = rig.app().settings().linear.team_keys.clone();
        let index = links::index(&rig.app().view().unwrap(), board, &teams);
        clawban_kit::markdown::auto_link("see OPS-42", &index)
    };
    assert_eq!(said(&rig), "see OPS-42");
    rig.update(|app, tx| {
        let mut linear = app.settings().linear.clone();
        linear.team_keys.push("OPS".to_owned());
        app.apply(SettingsCommand::Linear(Box::new(linear)), tx);
    });
    assert!(said(&rig).starts_with("see [OPS-42](https://linear.app/"));
}

#[test]
fn command_return_steers_only_while_a_turn_runs() {
    let mut rig = scene("captain/chat");
    write(&mut rig, "Now");
    rig.key(Key::Enter, STEER);
    assert_eq!(chat(&rig).posts.len(), 1, "without a turn it is just sent");
    let mut rig = scene("captain/queue");
    write(&mut rig, "Pivot");
    rig.key(Key::Enter, STEER);
    assert_eq!(chat(&rig).posts.len(), 1);
}
