//! Canvas pages, read from disk on another thread and kept for a while.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use clawban_domain::ids::CanvasId;
use clawban_store::files::Files;

/// Something that takes a while to get and may not be there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Loadable<T> {
    /// It is being read. An event says when it is there: ask again then.
    Loading,
    Ready(T),
    /// Why it can't be shown, for the user.
    Failed(String),
}

impl<T> Loadable<T> {
    pub const fn ready(&self) -> Option<&T> {
        match self {
            Self::Ready(value) => Some(value),
            Self::Loading | Self::Failed(_) => None,
        }
    }
}

type Page = Loadable<Arc<str>>;

/// A version of a canvas has a page of its own, so a new version is read anew.
type Key = (CanvasId, u32);

/// Pages are up to 2 MB, so only the ones looked at last are kept.
const KEPT: usize = 12;

#[derive(Debug, Default)]
pub(crate) struct Pages {
    /// The last one asked for is at the end.
    kept: Mutex<VecDeque<(Key, Page)>>,
}

impl Pages {
    /// The page as far as it is known. When nobody asked before, `read_later` gets the work.
    pub(crate) fn get(
        self: &Arc<Self>,
        key: Key,
        files: &Files,
        read_later: impl FnOnce(Box<dyn FnOnce() + Send>),
    ) -> Page {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(place) = kept.iter().position(|(k, _)| *k == key) {
            let entry = kept.remove(place);
            let page = entry.as_ref().map(|(_, page)| page.clone());
            kept.extend(entry);
            return page.unwrap_or(Page::Loading);
        }
        kept.push_back((key.clone(), Page::Loading));
        if kept.len() > KEPT {
            kept.pop_front();
        }
        drop(kept);
        let (pages, files) = (Arc::clone(self), files.clone());
        read_later(Box::new(move || {
            let page = match files.canvas_page(&key.0) {
                Ok(html) => Page::Ready(html.into()),
                Err(why) => Page::Failed(why.to_string()),
            };
            pages.set(&key, page);
        }));
        Page::Loading
    }

    fn set(&self, key: &Key, page: Page) {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, there)) = kept.iter_mut().find(|(k, _)| k == key) {
            *there = page;
        }
    }

    /// Forgets a page that couldn't be read, so asking again tries again.
    pub(crate) fn retry(&self, canvas: &CanvasId) {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|((id, _), page)| id != canvas || !matches!(page, Page::Failed(_)));
    }
}
