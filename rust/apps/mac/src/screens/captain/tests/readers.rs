//! Two chats on show at once, each read on a thread of its own.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use clawban_domain::ids::BoardId;
use rune::{AppHandle, Env, Runtime};

use super::super::source::tests::Script;
use super::super::source::{Follower, Key, Library, Transcript};
use super::super::subject::Subject;
use super::*;
use crate::app;
use crate::screens::bridge::act::Sent;
use crate::shell::state::Phase;
use crate::startup::Place;
use crate::testing::{app_at, board};

struct Reading {
    rt: Runtime<AppState>,
    handle: AppHandle<AppState>,
    _folder: tempfile::TempDir,
}

/// The app with what reading threads need: the way back into the window.
fn reading() -> Reading {
    let folder = tempfile::tempdir().unwrap();
    let place = Place::demo(folder.path()).unwrap();
    let phase = Phase::of(place.open());
    let app = app_at(place, phase);
    let shell = app::shell(app::spec("Clawban".to_owned()));
    let handle = shell.handle();
    let env = Env::new(true, 1.0);
    let mut rt = shell
        .init(move || app)
        .headless_runtime((1280.0, 800.0), env);
    rt.frame(1.0 / 60.0);
    Reading {
        rt,
        handle,
        _folder: folder,
    }
}

impl Reading {
    /// The captain's chat and an agent's, both on show.
    fn open_two(&mut self) -> [Subject; 2] {
        let on: BoardId = board(self.rt.state.engine().unwrap(), "Trailhead");
        let view = self.rt.state.view().unwrap();
        let on = view.board(on).unwrap();
        let mut cards = view.cards_on(on.id);
        let agent = cards.find(|card| card.agent.is_some()).unwrap().id;
        let two = [Who::Captain, Who::Agent(agent)].map(|who| Subject::of(&view, on, who).unwrap());
        let handle = self.handle.clone();
        self.rt.update(|app, tx| {
            for subject in &two {
                app.open_chat_of(subject.clone(), tx);
            }
            app.handle = Some(handle);
        });
        two
    }

    fn follow(&mut self, subject: &Subject) {
        let key = subject.key.clone();
        self.rt.update(|app, tx| app.follow(key, tx));
    }

    /// Has the chat read from a library that says these, one at each look. What comes back is gone when its reader is.
    fn read_from(&mut self, subject: &Subject, says: &[&str]) -> Weak<Script> {
        let facts = Facts::default();
        let reads = says.iter().zip(1000..).map(|(words, ordinal)| {
            let lines = Lines::Merge(vec![message(ordinal, words)]);
            let facts = facts.clone();
            Some(Read::Changed(Box::new(Batch { lines, facts })))
        });
        let script = Arc::new(Script(Mutex::new(reads.collect())));
        let is_there = Arc::downgrade(&script);
        let library: Arc<dyn Library> = script;
        let follower = Follower::start(
            library,
            self.handle.clone(),
            AppState::hear_chat,
            &self.rt.state.engine().unwrap().care(),
        )
        .unwrap();
        self.rt
            .update(|app, _| app.chats_mut().read_by(subject.thread(), follower));
        self.follow(subject);
        is_there
    }

    /// Goes on until the readers have got there, however long a busy machine makes that take.
    fn until(&mut self, is_so: impl Fn(&AppState) -> bool) {
        loop {
            self.rt.frame(1.0 / 60.0);
            if is_so(&self.rt.state) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn is_in(app: &AppState, subject: &Subject, words: &str) -> bool {
    let chat = app.chats().unwrap().get(subject.thread()).unwrap();
    chat.thread
        .items()
        .iter()
        .any(|item| matches!(&item.kind, ItemKind::Message { text, .. } if text == words))
}

#[test]
fn a_message_reaches_its_own_chat_and_closing_one_ends_only_its_reader() {
    let mut app = reading();
    let [captain, agent] = app.open_two();
    let of_captain = app.read_from(&captain, &["To the captain", "Late", "Later"]);
    let of_agent = app.read_from(&agent, &["To the agent", "Still here"]);
    app.until(|app| is_in(app, &captain, "To the captain") && is_in(app, &agent, "To the agent"));
    assert!(!is_in(&app.rt.state, &captain, "To the agent"));
    assert!(!is_in(&app.rt.state, &agent, "To the captain"));

    app.rt.update(|app, _| app.close_chat_of(captain.thread()));
    app.until(|_| of_captain.upgrade().is_none());
    assert!(of_agent.upgrade().is_some());
    // Something was sent to the one that is left: it is looked at, and answers.
    app.rt.update(|app, tx| {
        app.acted(&agent, &Sent::Done(()), String::new(), "", tx);
    });
    app.until(|app| is_in(app, &agent, "Still here"));

    app.rt.update(|app, _| app.close_chat_of(agent.thread()));
    app.until(|_| of_agent.upgrade().is_none());
}

/// Opens what another says, and counts it.
struct Opened(Script, Arc<AtomicUsize>);

impl Library for Opened {
    fn open(&self, key: &Key) -> Option<Box<dyn Transcript>> {
        self.1.fetch_add(1, Ordering::SeqCst);
        self.0.open(key)
    }
}

/// A reader does what it was told before it ends, so nothing it did can be missed.
#[test]
fn a_chat_that_comes_on_show_in_a_hidden_window_is_read_once_it_can_be_seen() {
    for is_shown_again in [false, true] {
        let mut app = reading();
        let [captain, _] = app.open_two();
        let opened = Arc::new(AtomicUsize::new(0));
        let script = Script(Mutex::new(vec![Some(Read::Missing)]));
        let library = Arc::new(Opened(script, opened.clone()));
        let is_there = Arc::downgrade(&library);
        let follower = Follower::start(
            library,
            app.handle.clone(),
            AppState::hear_chat,
            &app.rt.state.engine().unwrap().care(),
        )
        .unwrap();
        app.rt.update(|app, tx| {
            app.chats_mut().read_by(captain.thread(), follower);
            app.show_window(false, tx);
        });
        app.follow(&captain);
        app.rt
            .update(|app, tx| app.acted(&captain, &Sent::Done(()), String::new(), "", tx));
        if is_shown_again {
            app.rt.update(|app, tx| app.show_window(true, tx));
        }
        app.rt.update(|app, _| app.close_chat_of(captain.thread()));
        app.until(|_| is_there.upgrade().is_none());
        assert_eq!(opened.load(Ordering::SeqCst), usize::from(is_shown_again));
    }
}

/// Without a reader given to it: the demo's T3 has no transcripts, which each chat's own reader finds out.
#[test]
fn each_chat_on_show_starts_a_reader_of_its_own() {
    let mut app = reading();
    let two = app.open_two();
    let status = |app: &AppState, on: &Subject| {
        let chat = app.chats().unwrap().get(on.thread()).unwrap();
        chat.status.clone()
    };
    for on in &two {
        assert_eq!(status(&app.rt.state, on), Status::Ready);
    }
    for on in &two {
        app.follow(on);
    }
    app.until(|app| two.iter().all(|on| status(app, on) == Status::Missing));
}
