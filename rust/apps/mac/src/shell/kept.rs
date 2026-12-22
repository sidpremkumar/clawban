//! What was made, kept until something it was made from changes: a theme, or a list that is then not filtered and sorted
//! again for every redraw.

use std::cell::{Cell, RefCell};
use std::ops::Deref;
use std::rc::Rc;
use std::sync::{Arc, Weak};

/// The last value made, and what it was made from.
pub struct Kept<K, V> {
    last: RefCell<Option<(K, Made<V>)>>,
    count: Cell<u64>,
}

/// A value that is shared, not copied.
pub struct Made<V> {
    value: Rc<V>,
    /// Counts the values made. No two of one [`Kept`] have the same, so it stands for the value where that is a key.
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

impl<T> PartialEq for Same<T> {
    fn eq(&self, other: &Self) -> bool {
        Weak::ptr_eq(&self.0, &other.0)
    }
}

impl<K, V> Default for Kept<K, V> {
    fn default() -> Self {
        Self {
            last: RefCell::new(None),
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
        self.count.set(self.count.get() + 1);
        let made = Made {
            value,
            revision: self.count.get(),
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
