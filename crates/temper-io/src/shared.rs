//! What threads share of a search's working: a value one of them holds at a time, and a value set once. A search can run
//! on many threads, and all it keeps is what each of them could work out again, so nothing here says anything of a
//! verdict. A poisoned lock is no lock: what a panicking thread left is only ever something to work out again, and the
//! thread that panicked is what stops the run.

use std::sync::{Mutex, OnceLock, PoisonError};

/// A value one thread at a time holds.
#[derive(Debug, Default)]
pub struct Shared<T>(Mutex<T>);

/// A copy starts empty: what this holds can be worked out again, of what the copy holds.
impl<T: Default> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl<T> Shared<T> {
    pub const fn new(value: T) -> Self {
        Self(Mutex::new(value))
    }

    /// Does this with the value, which no other thread holds meanwhile.
    pub fn with<R>(&self, work: impl FnOnce(&mut T) -> R) -> R {
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        work(&mut held)
    }
}

/// A value set at most once, by whichever thread asks first.
#[derive(Debug)]
pub struct Once<T>(OnceLock<T>);

impl<T> Default for Once<T> {
    fn default() -> Self {
        Self(OnceLock::new())
    }
}

/// A copy starts empty: what this holds can be worked out again, of what the copy holds.
impl<T> Clone for Once<T> {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl<T> Once<T> {
    pub fn get_or_init(&self, make: impl FnOnce() -> T) -> &T {
        self.0.get_or_init(make)
    }
}
