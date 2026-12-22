//! Canvas pages, read from disk later and kept for a while.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use clawban_domain::ids::CanvasId;
use clawban_store::files::Files;

use crate::ports::Work;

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

/// The page if it was asked for before. It is then the last one asked for.
fn known(kept: &mut VecDeque<(Key, Page)>, key: &Key) -> Option<Page> {
    let place = kept.iter().position(|(k, _)| k == key)?;
    let entry = kept.remove(place)?;
    let page = entry.1.clone();
    kept.push_back(entry);
    Some(page)
}

impl Pages {
    /// The page as far as it is known. When nobody asked before, `read_later` gets the work, and may do it at once.
    pub(crate) fn get(
        self: &Arc<Self>,
        key: Key,
        files: &Files,
        read_later: impl FnOnce(Work),
    ) -> Page {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(page) = known(&mut kept, &key) {
            return page;
        }
        kept.push_back((key.clone(), Page::Loading));
        if kept.len() > KEPT {
            kept.pop_front();
        }
        drop(kept);
        let (pages, files, asked) = (Arc::clone(self), files.clone(), key.clone());
        read_later(Box::new(move || {
            let page = match files.canvas_page(&key.0) {
                Ok(html) => Page::Ready(html.into()),
                Err(why) => Page::Failed(why.to_string()),
            };
            pages.set(&key, page);
        }));
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        known(&mut kept, &asked).unwrap_or(Page::Loading)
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
