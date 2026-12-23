//! What was made, kept until something it was made from changes: a theme, or a list that is then not filtered and sorted
//! again for every redraw.

#[cfg(test)]
use std::cell::Cell;
use std::cell::RefCell;
use std::ops::Deref;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};

use clawban_domain::time::Timestamp;
use clawban_engine::query::View;

/// How many values were made so far, in all.
static MADE: AtomicU64 = AtomicU64::new(0);

/// The last value made, and what it was made from.
pub struct Kept<K, V> {
    last: RefCell<Option<(K, Made<V>)>>,
    #[cfg(test)]
    count: Cell<u64>,
}

/// A value that is shared, not copied.
pub struct Made<V> {
    value: Rc<V>,
    /// Stands for the value where that is a key: no two have the same, not even of a [`Kept`] that took another's place.
    pub revision: u64,
}

/// Stands in a key for what an `Arc` holds, such as the boards and cards as they were. It is equal to the same one only,
/// and doesn't keep it alive.
pub struct Same<T>(Weak<T>);

impl<T> Same<T> {
    pub fn of(one: &Arc<T>) -> Self {
        Self(Arc::downgrade(one))
    }
}

impl<T> Clone for Same<T> {
    fn clone(&self) -> Self {
        Self(Weak::clone(&self.0))
    }
}

impl<T> PartialEq for Same<T> {
    fn eq(&self, other: &Self) -> bool {
        Weak::ptr_eq(&self.0, &other.0)
    }
}

/// Stands in a key for the boards and cards as they were, in the minute they were looked at. For what also depends on the
/// time: whose turn it is and whether a finish is still new. The board goes by the minute too.
#[derive(Clone, PartialEq)]
pub struct AsOf {
    view: Same<View>,
    minute: i64,
}

impl AsOf {
    pub fn of(view: &Arc<View>, now: Timestamp) -> Self {
        Self {
            view: Same::of(view),
            minute: now.unix_millis() / 60_000,
        }
    }
}

impl<K, V> Default for Kept<K, V> {
    fn default() -> Self {
        Self {
            last: RefCell::new(None),
            #[cfg(test)]
            count: Cell::new(0),
        }
    }
}

impl<V> Made<V> {
    pub fn share(&self) -> Rc<V> {
        Rc::clone(&self.value)
    }
}

impl<V> Clone for Made<V> {
    fn clone(&self) -> Self {
        Self {
            value: Rc::clone(&self.value),
            revision: self.revision,
        }
    }
}

impl<V> Deref for Made<V> {
    type Target = V;

    fn deref(&self) -> &V {
        &self.value
    }
}

impl<K: PartialEq, V> Kept<K, V> {
    /// The value for `from`. `make` only runs when the last one was made from something else.
    pub fn get(&self, from: K, make: impl FnOnce(&K) -> V) -> Made<V> {
        if let Some((of, made)) = &mut *self.last.borrow_mut()
            && *of == from
        {
            // What is equal but not shared is then only compared in full once.
            *of = from;
            return made.clone();
        }
        let value = Rc::new(make(&from));
        #[cfg(test)]
        self.count.set(self.count.get() + 1);
        let made = Made {
            value,
            revision: MADE.fetch_add(1, Ordering::Relaxed),
        };
        *self.last.borrow_mut() = Some((from, made.clone()));
        made
    }

    /// How many were made so far.
    #[cfg(test)]
    pub fn count(&self) -> u64 {
        self.count.get()
    }
}
