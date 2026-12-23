//! Canvas pages, read from disk later and kept for a while.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use clawban_domain::ids::CanvasId;
use clawban_store::files::Files;

use crate::ports::Work;
use crate::services::{Care, PANICKED};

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

pub(crate) type Page = Loadable<Arc<str>>;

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

/// Reads a page from disk.
pub(crate) fn read(files: &Files, canvas: &CanvasId) -> Page {
    match files.canvas_page(canvas) {
        Ok(html) => Page::Ready(html.into()),
        Err(why) => Page::Failed(why.to_string()),
    }
}

impl Pages {
    /// The page as far as it is known. When nobody asked before, `read_later` gets the work, and may do it at once.
    pub(crate) fn get(
        self: &Arc<Self>,
        key: Key,
        care: Arc<Care>,
        read: impl FnOnce(&CanvasId) -> Page + Send + 'static,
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
        let (pages, asked) = (Arc::clone(self), key.clone());
        read_later(Box::new(move || {
            let page = care.once("reading a canvas", || read(&key.0));
            // One that panicked isn't being read any more.
            let page = page.unwrap_or_else(|| Page::Failed(PANICKED.to_owned()));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Rig, on_a_pool};

    #[test]
    fn a_page_whose_reading_panics_says_so_and_can_be_tried_again() {
        let (rig, pages) = (Rig::new(), Arc::<Pages>::default());
        let get = |read: fn(&CanvasId) -> Page| {
            let key = ("status".into(), 1);
            pages.get(key, rig.engine.care(), read, on_a_pool)
        };
        let page = get(|_| panic!("no such page"));
        assert_eq!(page, Page::Failed(PANICKED.to_owned()));
        assert!(rig.services_log().contains("no such page"));
        pages.retry(&"status".into());
        let page = get(|_| Page::Ready("back".into()));
        assert_eq!(page, Page::Ready("back".into()));
    }
}
