//! What every part of a chat is drawn with.

use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use rune::{El, Pixels, Tx};

use super::model::ChatBlock;
use crate::board::PrState;
use crate::markdown::{Media, MediaKind};
use crate::theme::Theme;

/// How long "Copied" stays, in seconds.
const COPIED: f64 = 1.5;

/// What stands before an item's id for each other thing of it that unfolds: a long message, an agent's work, a note.
pub(super) const ALL: &str = "all-";
pub(super) const WORK: &str = "work-";
pub(super) const NOTE: &str = "note-";

/// What a chat remembers while it is open: what is unfolded, and what was just copied.
#[derive(Debug, Default)]
pub struct ChatState {
    unfolded: BTreeSet<String>,
    copied: Option<(String, f64)>,
}

impl ChatState {
    pub fn is_unfolded(&self, id: &str) -> bool {
        self.unfolded.contains(id)
    }

    pub fn toggle(&mut self, id: &str) {
        if !self.unfolded.remove(id) {
            self.unfolded.insert(id.to_owned());
        }
    }

    /// Changes with whatever of this shows in `block`: what is unfolded in it, and code of it that was just copied. A
    /// row that is kept until it changes needs this in its version.
    pub fn version_of(&self, block: &ChatBlock) -> u64 {
        let mut hash = DefaultHasher::new();
        let mut note = |id: &str| {
            for fold in ["", ALL, WORK, NOTE] {
                self.is_unfolded(&format!("{fold}{id}")).hash(&mut hash);
            }
            let copied = self.copied.as_ref().map(|(copied, _)| copied);
            copied.filter(|copied| copied.contains(id)).hash(&mut hash);
        };
        note(block.id());
        if let ChatBlock::Activity { items, .. } = block {
            items.iter().for_each(|item| note(&item.id));
        }
        hash.finish()
    }

    pub(super) fn is_copied(&self, id: &str) -> bool {
        self.copied.as_ref().is_some_and(|(copied, _)| copied == id)
    }

    fn copied(&mut self, id: &str, now: f64) {
        self.copied = Some((id.to_owned(), now + COPIED));
    }

    /// Takes "Copied" away once its time is up. True if something changed.
    pub fn poll(&mut self, now: f64) -> bool {
        self.copied.take_if(|(_, until)| *until <= now).is_some()
    }

    /// Has Rune call the app's `poll` when something is due. Do this after each poll.
    pub fn arm(&self, tx: &mut Tx) {
        if let Some((_, until)) = &self.copied {
            tx.wake_at(*until);
        }
    }
}

type Access<S> = Rc<dyn for<'s> Fn(&'s mut S) -> &'s mut ChatState>;
type Act<S, T> = Rc<dyn Fn(&mut S, &T, &mut Tx)>;
type LinkHover<S> = Rc<dyn Fn(&mut S, Option<(&str, [f32; 4])>, &mut Tx)>;

/// What pressing things in a chat does.
pub struct ChatActions<S> {
    state: Access<S>,
    link: Act<S, str>,
    link_hover: Option<LinkHover<S>>,
    media: Act<S, Media>,
    media_seen: Option<Act<S, Media>>,
}

impl<S: 'static> ChatActions<S> {
    /// `state` finds the chat's own state in the app's. `link` opens a link's address.
    pub fn new(
        state: impl for<'s> Fn(&'s mut S) -> &'s mut ChatState + 'static,
        link: impl Fn(&mut S, &str, &mut Tx) + 'static,
    ) -> Self {
        Self {
            state: Rc::new(state),
            link: Rc::new(link),
            link_hover: None,
            media: Rc::new(|_, _, _| {}),
            media_seen: None,
        }
    }

    /// The pointer went to a link in a message's text, whose line has this box in the window (left, top, width, height),
    /// or it left the links.
    pub fn on_link_hover(
        mut self,
        f: impl Fn(&mut S, Option<(&str, [f32; 4])>, &mut Tx) + 'static,
    ) -> Self {
        self.link_hover = Some(Rc::new(f));
        self
    }

    /// Opens a picture large, or plays a video.
    pub fn on_media(mut self, f: impl Fn(&mut S, &Media, &mut Tx) + 'static) -> Self {
        self.media = Rc::new(f);
        self
    }

    /// A picture or a video came on screen, or its place did.
    pub fn on_media_seen(mut self, f: impl Fn(&mut S, &Media, &mut Tx) + 'static) -> Self {
        self.media_seen = Some(Rc::new(f));
        self
    }
}

/// What is known about a pull request a message names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullRequestMark {
    pub state: PrState,
    pub title: Option<String>,
}

/// A picture or a video's still, as far as the app has it.
#[derive(Clone, Debug)]
pub enum MediaState {
    Loading {
        /// Its size in points, when it was here before.
        size: Option<(f32, f32)>,
    },
    /// Why it can't be shown.
    Unavailable(String),
    Ready {
        pixels: Pixels,
        /// Its size in points.
        size: (f32, f32),
    },
    /// A video that can be played. `seconds` and `bytes` go in its caption.
    Video {
        poster: Option<Pixels>,
        /// Width over height, 16:9 when it isn't known.
        aspect: Option<f32>,
        seconds: Option<f64>,
        bytes: Option<u64>,
    },
}

/// What the app knows about things messages name.
pub trait Lookup {
    fn pull_request(&self, _url: &str) -> Option<PullRequestMark> {
        None
    }

    fn media(&self, _media: &Media) -> MediaState {
        MediaState::Loading { size: None }
    }
}

/// Knows nothing, and loads nothing: a picture or a video says so, for it would be on its way forever.
pub struct NoLookup;

impl Lookup for NoLookup {
    fn media(&self, media: &Media) -> MediaState {
        MediaState::Unavailable(match media.kind {
            MediaKind::Image => "picture not shown here".to_owned(),
            MediaKind::Video => format!("{}: video not shown here", media.title()),
        })
    }
}

/// A chat's parts are drawn with this.
pub struct ChatCx<'a, S> {
    pub theme: &'a Theme,
    pub state: &'a ChatState,
    pub actions: &'a ChatActions<S>,
    pub lookup: &'a dyn Lookup,
    /// How wide the chat is, in points. Tables and pictures are fitted to it.
    pub width: f32,
}

impl<S> Clone for ChatCx<'_, S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for ChatCx<'_, S> {}

impl<S: 'static> ChatCx<'_, S> {
    pub(super) fn narrower(mut self, by: f32) -> Self {
        self.width = (self.width - by).max(0.0);
        self
    }

    pub(super) fn opens_link(&self, el: El) -> El {
        let link = Rc::clone(&self.actions.link);
        let el = el.on_link(move |s: &mut S, url, tx| link(s, url, tx));
        let Some(hover) = self.actions.link_hover.clone() else {
            return el;
        };
        el.on_link_hover(move |s: &mut S, url, rect, tx| hover(s, url.zip(rect), tx))
    }

    pub(super) fn presses_link(&self, url: String) -> impl Fn(&mut S, &mut Tx) + 'static {
        let link = Rc::clone(&self.actions.link);
        move |s, tx| link(s, &url, tx)
    }

    pub(super) fn opens_media(&self, media: Media) -> impl Fn(&mut S, &mut Tx) + 'static {
        let open = Rc::clone(&self.actions.media);
        move |s, tx| open(s, &media, tx)
    }

    pub(super) fn sees_media(&self, media: &Media, el: El) -> El {
        let Some(seen) = self.actions.media_seen.clone() else {
            return el;
        };
        let media = media.clone();
        el.on_visible(move |s: &mut S, on, tx| {
            if on {
                seen(s, &media, tx);
            } else {
                tx.live_only();
            }
        })
    }

    pub(super) fn toggles(&self, id: &str) -> impl Fn(&mut S, &mut Tx) + 'static {
        let (state, id) = (Rc::clone(&self.actions.state), id.to_owned());
        move |s, _| state(s).toggle(&id)
    }

    pub(super) fn copies(&self, id: &str, text: &str) -> impl Fn(&mut S, &mut Tx) + 'static {
        let (state, id) = (Rc::clone(&self.actions.state), id.to_owned());
        let text = text.to_owned();
        move |s, tx| {
            tx.copy(text.clone());
            let now = tx.clock();
            let state = state(s);
            state.copied(&id, now);
            state.arm(tx);
        }
    }
}
