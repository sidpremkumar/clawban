//! Agents' chats in the panel, what an "@" finds, and what becomes of a message that couldn't be sent.

use std::path::{Path, PathBuf};

use clawban_domain::card::Card;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::ids::{BoardId, CardId, MissionId};
use clawban_domain::pr::PrDetails;
use clawban_domain::search::mentions;
use clawban_engine::command::{CardCommand, CoordinatorCommand};

use super::*;
use crate::screens::bridge::act::Sent;
use crate::screens::captain::note::Note;

/// Opens a card's chat and says whether that worked.
fn open(rig: &mut Rig, card: CardId) -> bool {
    rig.run(Command::OpenAgent(card));
    agent_on_show(rig) == Some(card)
}

fn agent_on_show(rig: &Rig) -> Option<CardId> {
    match subject::on_show(rig.app())?.who {
        Who::Agent(card) => Some(card),
        _ => None,
    }
}

fn card_that(rig: &Rig, board: BoardId, fits: impl Fn(&Card) -> bool) -> CardId {
    let view = rig.app().view().unwrap();
    view.cards_on(board).find(|card| fits(card)).unwrap().id
}

fn can_chat(card: &Card) -> bool {
    card.agent.as_ref().is_some_and(CardAgent::can_chat)
}

#[test]
fn an_agents_chat_takes_the_place_of_its_card() {
    let mut rig = scene("captain/chat");
    let trailhead = rig.app().selected.unwrap();
    let card = card_that(&rig, trailhead, can_chat);
    rig.run(Command::OpenCard(card));
    assert!(open(&mut rig, card));
    assert_eq!(rig.app().card, None);
    assert!(rig.rt.find(FIELD).is_some());

    // From another board, it opens on the card's own.
    let chores = rig.board("Chores");
    rig.run(Command::OpenBoard(chores));
    assert!(open(&mut rig, card));
    assert_eq!(rig.app().selected, Some(trailhead));
    assert!(!subject::panel(rig.app(), chores).open);
}

#[test]
fn clicking_chat_from_a_card_opens_the_chat_even_after_inbox_or_canvas() {
    use crate::shell::route::Route;

    for (tab, other_key) in [
        (PanelTab::Inbox, "inbox-list"),
        (PanelTab::Canvas, "canvases"),
    ] {
        // 1. Open on Inbox/Canvas -> open a card -> click "Open chat" inside the card panel.
        let mut rig = scene("captain/chat");
        let board = rig.app().selected.unwrap();
        let card = card_that(&rig, board, can_chat);
        rig.update(|app, tx| {
            let edit = PanelEdit::OpenOn(tab);
            app.apply(UiCommand::Panel { board, edit }, tx);
        });
        rig.run(Command::OpenCard(card));
        let open_chat = [format!("card-primary-{card}"), format!("card-chat-{card}")]
            .into_iter()
            .find(|key| rig.rt.find(key).is_some())
            .expect("card panel has an Open chat button");
        rig.click(&open_chat);
        assert_eq!(rig.app().card, None, "card panel closed ({tab:?})");
        assert_eq!(
            rig.app().panel_route(),
            Some(Route::Captain),
            "routes to agent chat ({tab:?})"
        );
        assert_eq!(agent_on_show(&rig), Some(card), "shows agent ({tab:?})");
        assert!(rig.rt.find(FIELD).is_some(), "composer visible ({tab:?})");
        assert!(
            rig.rt.find(other_key).is_none(),
            "{other_key} hidden ({tab:?})"
        );

        // Back to the captain restores the tabs and lands on Captain chat, not back in Inbox/Canvas.
        rig.click("back-to-captain");
        assert_eq!(rig.app().panel_route(), Some(Route::Captain));
        assert_eq!(agent_on_show(&rig), None);
        assert!(rig.rt.find(FIELD).is_some());
        assert!(rig.rt.find(other_key).is_none());

        // 2. Closed while on Inbox/Canvas -> click the chat icon directly on a card on the board.
        rig.update(|app, tx| {
            for edit in [PanelEdit::OpenOn(tab), PanelEdit::Open(false)] {
                app.apply(UiCommand::Panel { board, edit }, tx);
            }
        });
        let chat_icon = format!("{card}-chat");
        rig.click(&chat_icon);
        assert_eq!(rig.app().panel_route(), Some(Route::Captain));
        assert_eq!(agent_on_show(&rig), Some(card));
        assert!(rig.rt.find(FIELD).is_some());
        assert!(rig.rt.find(other_key).is_none());

        // 3. Open on Inbox/Canvas -> click the chat icon directly on a card on the board.
        rig.update(|app, tx| {
            let edit = PanelEdit::OpenOn(tab);
            app.apply(UiCommand::Panel { board, edit }, tx);
            app.reveal(card, tx);
        });
        rig.click(&chat_icon);
        assert_eq!(rig.app().panel_route(), Some(Route::Captain));
        assert_eq!(agent_on_show(&rig), Some(card));
        assert!(rig.rt.find(FIELD).is_some());
        assert!(rig.rt.find(other_key).is_none());
    }
}

#[test]
fn the_captain_comes_back_whatever_ends_the_agents_chat() {
    let mut rig = scene("captain/chat");
    let board = rig.app().selected.unwrap();
    let card = card_that(&rig, board, can_chat);
    let panel = |edit| clawban_engine::command::Command::from(UiCommand::Panel { board, edit });
    let ways: [(&str, clawban_engine::command::Command); 4] = [
        ("a captain link", panel(PanelEdit::OpenOn(PanelTab::Chat))),
        ("a tab", panel(PanelEdit::OpenOn(PanelTab::Canvas))),
        (
            "a mission",
            panel(PanelEdit::Select(Some(MissionId::from_bytes([7; 16])))),
        ),
        (
            "the agent is gone",
            CardCommand::SetAgent(card, None).into(),
        ),
    ];
    for (name, way) in ways {
        assert!(open(&mut rig, card), "{name}");
        rig.update(|app, tx| {
            app.apply(way, tx);
        });
        assert_eq!(agent_on_show(&rig), None, "{name}");
    }
}

#[test]
fn a_card_without_a_thread_has_no_chat() {
    let mut rig = scene("captain/chat");
    let board = rig.app().selected.unwrap();
    let card = card_that(&rig, board, |card| card.agent.is_none());
    assert!(!open(&mut rig, card));
    assert!(!open(&mut rig, CardId::from_bytes([9; 16])));
}

#[test]
fn a_panel_is_open_for_each_board_by_itself() {
    let mut rig = scene("captain/chat");
    let trailhead = rig.app().selected.unwrap();
    let chores = rig.board("Chores");
    assert!(rig.rt.find(FIELD).is_some());
    rig.run(Command::OpenBoard(chores));
    assert!(
        rig.rt.find(FIELD).is_none(),
        "another board's captain stays closed"
    );
    rig.run(Command::OpenBoard(trailhead));
    assert!(
        rig.rt.find(FIELD).is_some(),
        "and is still open on the way back"
    );
    rig.run(Command::ClosePanel);
    assert!(rig.rt.find(FIELD).is_none());
}

#[test]
fn an_at_sign_finds_a_card_by_whatever_it_is_known_by() {
    let rig = scene("captain/chat");
    let view = rig.app().view().unwrap();
    let home = rig.app().selected.unwrap();
    let cards: Vec<Card> = view.all_cards().iter().cloned().collect();
    let boards: Vec<clawban_domain::board::Board> =
        view.boards().iter().map(|board| (*board).clone()).collect();
    let found = |query: &str| -> Vec<CardId> {
        let hits = mentions::cards(&cards, &boards, query, Some(home), |_| None, 100);
        hits.iter().map(|hit| hit.card.id).collect()
    };
    let is_known = |card: &&Card| {
        let agent = card.agent.as_ref();
        card.linear_issue().is_some()
            && agent.is_some_and(|agent| agent.branch.is_some() && !agent.pull_requests.is_empty())
    };
    let card = view.cards_on(home).find(is_known).unwrap();
    let agent = card.agent.as_ref().unwrap();
    let number = agent.pull_requests[0].number;
    let mut backwards: Vec<_> = card.title.split(' ').collect();
    backwards.reverse();
    for query in [
        card.linear_issue().unwrap().identifier.to_lowercase(),
        backwards.join(" "),
        format!("#{number}"),
        number.to_string(),
        format!("pull/{number}"),
        agent.branch.clone().unwrap(),
    ] {
        assert!(
            found(&query).contains(&card.id),
            "{query}: {:?}",
            found(&query)
        );
    }
    assert!(found("nothing like it").is_empty());

    // With nothing typed: this board's cards, in the order of its columns.
    let board = view.board(home).unwrap();
    let columns = found("").into_iter().map(|id| {
        let card = view.card(id).unwrap();
        assert_eq!(card.board_id, home);
        board
            .columns
            .iter()
            .position(|column| column.id == card.column_id)
            .unwrap()
    });
    let columns: Vec<_> = columns.collect();
    assert!(columns.is_sorted() && columns.len() > 3, "{columns:?}");
}

#[test]
fn an_at_sign_finds_a_card_by_its_pull_requests_title() {
    let rig = scene("captain/chat");
    let view = rig.app().view().unwrap();
    let home = rig.app().selected.unwrap();
    let has_pr = |card: &&Card| {
        card.agent
            .as_ref()
            .is_some_and(|a| !a.pull_requests.is_empty())
    };
    let card = view.cards_on(home).find(has_pr).unwrap();
    let pr = &card.agent.as_ref().unwrap().pull_requests[0];
    let known = PrDetails::open(pr.number, &pr.url, "Speed up the importer");
    let cards = [card.clone()];
    let details = |url: &str| (url == known.url).then_some(&known);
    let hits = mentions::cards(&cards, &[], "importer", Some(home), details, 10);
    let detail = format!("PR #{} Speed up the importer", pr.number);
    assert_eq!(hits[0].detail.as_deref(), Some(detail.as_str()));
}

#[test]
fn a_picture_and_files_are_attached_and_words_are_not() {
    let mut rig = scene("captain/chat");
    let thread = shown(&rig);
    let picture = rune::ClipboardImage::from_rgba(2, 2, &[255; 16]).unwrap();
    let pixels = picture.clone();
    let picture = rune::ClipboardContent::default().with_image(picture);
    let folder = tempfile::tempdir().unwrap();
    let video = folder.path().join("demo.mp4");
    std::fs::write(&video, "video").unwrap();
    let mut took = Vec::new();
    rig.update(|app, tx| {
        took.push(app.paste_files(&thread, &picture, tx));
        let files: Vec<PathBuf> = vec![video, folder.path().to_owned()];
        app.attach_to_chat(&thread, files, tx);
        let words = rune::ClipboardContent::new("just words");
        took.push(app.paste_files(&thread, &words, tx));
        // A copied cell brings a picture of itself.
        let cell = rune::ClipboardContent::new("42").with_image(pixels);
        took.push(app.paste_files(&thread, &cell, tx));
    });
    assert_eq!(took, [true, false, false]);
    let names: Vec<_> = chat(&rig)
        .files
        .iter()
        .map(|file| file.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["image.png", "demo.mp4"], "a folder is left out");
    assert!(chat(&rig).can_send(), "files alone can be sent");
}

const LOST: &str =
    "Couldn't recreate the missing workspace of thread demo-mate, so the message was not sent.";

#[test]
fn a_message_that_failed_comes_back_each_time_and_says_why() {
    let mut rig = scene("captain/chat");
    let on = chats(&rig).shown.clone().unwrap();
    for _ in 0..2 {
        rig.update(|app, tx| {
            let chat = app.chats_mut().chat(on.thread());
            chat.draft.set("Check PR #42");
            chat.notice = None;
            let (post, _) = chat.post();
            app.sent(
                &on,
                post,
                &Sent::Failed(LOST.to_owned()),
                &Note::default(),
                tx,
            );
        });
        assert_eq!(chat(&rig).draft.markdown(), "Check PR #42");
        assert!(chat(&rig).posts.is_empty());
        assert!(spoken(&rig).contains("Workspace missing"));
    }
}

#[test]
fn a_new_captain_gets_what_the_lost_one_did_not() {
    let mut rig = scene("captain/chat");
    let lost = chats(&rig).shown.clone().unwrap();
    let view = rig.app().view().unwrap();
    let mut captain = view.board(lost.board).unwrap().captain.clone().unwrap();
    captain.thread.thread_id = ThreadId::new("mcp:new-captain");
    rig.update(|app, tx| {
        app.chats_mut()
            .chat(lost.thread())
            .draft
            .set("Please check PR #10");
        app.apply(
            CoordinatorCommand::SetCaptain(lost.board, Some(Box::new(captain.clone()))),
            tx,
        );
        app.recovered(&lost, Sent::Done(()), true, tx);
    });
    assert_eq!(shown(&rig), ThreadId::new("mcp:new-captain"));
    // Nothing is sent from the demo, so it stands there and can be taken back.
    let post = &chat(&rig).posts[0];
    assert!(post.text.contains("Please check PR #10") && matches!(post.fate, Fate::NotSent(_)));
    let old = chats(&rig).get(lost.thread()).unwrap();
    assert!(!old.can_send() && old.notice.is_none());
    assert!(!toasts(&rig).is_empty());
}

#[test]
fn a_pull_request_in_a_message_says_its_state() {
    let rig = scene("captain/chat");
    let view = rig.app().view().unwrap();
    let board = rig.app().selected.unwrap();
    let agents = view.cards_on(board).filter_map(|card| card.agent.as_ref());
    let pr = agents
        .flat_map(|agent| &agent.pull_requests)
        .find(|pr| pr.number == 36)
        .unwrap();
    let details = PrDetails {
        state: clawban_domain::pr::PrState::Merged,
        ..PrDetails::open(36, &pr.url, "Save a search")
    };
    let marks = crate::screens::captain::pictures::pulls(&view, board, &[details]);
    let mark = &marks[&pr.url];
    assert_eq!(mark.title.as_deref(), Some("Save a search"));
    assert_eq!(mark.state, clawban_kit::board::PrState::Merged);
}

#[test]
fn a_video_in_a_message_shows_its_still_length_and_size_once_it_was_read() {
    use crate::screens::captain::pictures::{self, Found};
    use clawban_kit::markdown::MediaKind;

    let mut rig = scene("captain/chat");
    let thread = super::shown(&rig);
    let video = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../docs/getting-started.mp4"
    );
    let text = format!("The tour:\n\n![Getting started]({video})");
    rig.update(|app, tx| app.hear_chat(&thread, super::demo::said(&text), tx));
    assert!(rig.says("Getting started"), "{}", super::spoken(&rig));
    let hear = |rig: &mut Rig, path: &str| {
        let mut read = pictures::look(Path::new(path), MediaKind::Video, None).unwrap();
        // Made up: the README's own video is filmed again whenever the tour changes.
        if let Ok(Found::Video(video)) = &mut read.read {
            (video.seconds, video.bytes) = (Some(54.2), 759_621);
        }
        rig.update(|app, _| app.chats_mut().hear_picture(video.to_owned(), read));
    };
    hear(&mut rig, video);
    let about = "Getting started · 0:54 · 760 KB";
    assert!(rig.says(about), "{}", super::spoken(&rig));
    hear(&mut rig, "/nonexistent/gone.mp4");
    assert!(rig.says("video file missing"), "{}", super::spoken(&rig));
}

#[test]
fn a_picture_is_read_when_it_comes_on_screen_and_goes_with_its_chat() {
    use crate::screens::captain::{pictures, thread};
    use clawban_kit::chat::{Lookup, MediaState};
    use clawban_kit::markdown::MediaKind;

    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("shot.png");
    let shot = rune::ClipboardImage::from_rgba(40, 20, &[90; 40 * 20 * 4]).unwrap();
    std::fs::write(&file, shot.png()).unwrap();
    let look = || pictures::look(&file, MediaKind::Image, None).unwrap();

    let mut rig = scene("captain/chat");
    let chat = super::shown(&rig);
    let asked = rig.rt.state.chats_mut().pictures.read_by_test();
    // Another chat's pictures take all the room there is.
    let other = ThreadId::new("other");
    let chats = rig.rt.state.chats_mut();
    chats.trim(&other);
    for at in 0..40 {
        let name = format!("/other/{at}.png");
        let named = thread::picture("", &name);
        chats.pictures.in_chat(&other).media(&named);
        chats.hear_picture(name, look());
    }
    assert_eq!(asked().len(), 40);

    let name = file.display().to_string();
    let said = super::demo::said(&format!("![Shot]({name})"));
    rig.update(|app, tx| app.hear_chat(&chat, said, tx));
    assert_eq!(asked(), std::slice::from_ref(&name), "it is on screen");
    assert!(rig.says("Shot, loading"), "{}", super::spoken(&rig));
    rig.update(|app, _| app.chats_mut().hear_picture(name, look()));
    assert!(rig.says("Shot"), "{}", super::spoken(&rig));

    let last = thread::picture("", "/other/39.png");
    let shows = |chats: &crate::screens::captain::chats::Chats| {
        let state = chats.pictures.in_chat(&other).media(&last);
        matches!(state, MediaState::Ready { .. })
    };
    let chats = rig.rt.state.chats_mut();
    assert!(shows(chats));
    for at in 0..24 {
        chats.trim(&ThreadId::new(format!("later-{at}")));
    }
    assert!(!shows(chats), "its chat was let go of");
}

#[test]
fn pressing_a_video_opens_its_file_or_its_page() {
    use crate::screens::captain::{pictures, source};
    use clawban_engine::ports::Openable;
    use clawban_kit::markdown::MediaKind;

    let still = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../docs/getting-started.mp4"
    );
    let web = "https://example.com/tour.mp4";
    let at_home = Openable::File(source::home().join("clips/tour.mp4"));
    for (named, opens) in [
        (still, Openable::File(PathBuf::from(still))),
        ("~/clips/tour.mp4", at_home),
        (web, Openable::Url(web.to_owned())),
    ] {
        let mut rig = scene("captain/chat");
        let thread = super::shown(&rig);
        let said = super::demo::said(&format!("![Tour]({named})"));
        rig.update(|app, tx| app.hear_chat(&thread, said, tx));
        if named != web {
            let read = pictures::look(Path::new(still), MediaKind::Video, None).unwrap();
            rig.update(|app, _| app.chats_mut().hear_picture(named.to_owned(), read));
        }
        let elements = rig.rt.elements();
        let play = elements
            .iter()
            .find(|e| e.label.as_deref() == Some("Play Tour"));
        let [x, y, width, height] = play.expect("a video to press").rect;
        let (x, y) = (x + width / 2.0, y + height / 2.0);
        rig.rt.pointer_move(x, y);
        rig.rt.pointer_down(x, y);
        rig.rt.pointer_up(x, y);
        rig.frames();
        assert_eq!(rig.fakes().opener.opened(), [opens], "{named}");
    }
}

#[test]
fn in_the_shipping_yard_the_chat_leaves_its_bar_to_the_yard() {
    let mut rig = scene("captain/chat");
    let board = rig.app().selected.unwrap();
    rig.update(|app, tx| {
        for edit in [
            PanelEdit::Tab(PanelTab::Minion),
            PanelEdit::ShippingYard(true),
        ] {
            app.apply(UiCommand::Panel { board, edit }, tx);
        }
    });
    let on_show = subject::on_show(rig.app()).unwrap();
    assert_eq!(on_show.who, Who::Captain, "the yard has no tabs");
    rig.update(|app, tx| app.leave_panel(board, tx));
    assert!(!subject::panel(rig.app(), board).shipping_yard);
    assert!(rig.rt.find("captain-panel").is_some(), "docked again");
}

#[test]
fn whatever_unfolds_does_from_the_keyboard() {
    let mut rig = scene("captain/chat");
    let parts = |rig: &Rig| spoken(rig).matches("\"role\":").count();
    let folds = |rig: &Rig| {
        let elements = rig.rt.elements();
        let keys = elements.into_iter().filter_map(|e| e.key);
        let folds =
            keys.filter(|key| key.starts_with("fold-work-") || key.starts_with("fold-demo"));
        folds.collect::<Vec<_>>()
    };
    // Work first, and the steps it shows after it.
    let mut done = Vec::new();
    while let Some(key) = folds(&rig).into_iter().rfind(|key| !done.contains(key)) {
        rig.update(|_, tx| tx.focus(&key, true));
        let folded = parts(&rig);
        rig.key(Key::Enter, NONE);
        let open = parts(&rig);
        assert_ne!(open, folded, "Return opens {key}");
        rig.key(Key::Enter, NONE);
        assert_ne!(parts(&rig), open, "Return closes {key}");
        rig.key(Key::Text(" ".to_owned()), NONE);
        assert_eq!(parts(&rig), open, "Space opens {key}");
        done.push(key);
    }
    assert!(done.len() > 4, "{done:?}");
}

#[test]
fn a_chat_offers_the_skills_and_the_threads_that_t3_has() {
    let mut rig = scene("captain/chat");
    let board = rig.app().selected.unwrap();
    let known = rig.fakes().lookups.clone();
    assert!(!known.skills.is_empty() && !known.threads.is_empty());
    assert_eq!(rig.app().chats().unwrap().skills(), known.skills);

    rig.update(|app, tx| app.open_thread_picker(board, tx));
    for thread in &known.threads {
        assert!(spoken(&rig).contains(&thread.title), "{}", thread.title);
    }
    rig.update(|app, tx| app.use_picked_thread(tx));
    let view = rig.app().view().unwrap();
    let captain = view.board(board).unwrap().captain.clone().unwrap();
    assert_eq!(captain.thread.thread_id, known.threads[0].id);
}
