use std::sync::{Condvar, Mutex, OnceLock, PoisonError};
use std::time::Duration;

#[derive(Debug, Default)]
pub struct Shared<T>(Mutex<T>);

// A copy starts empty: temper-admission's Held derives Clone through its `renamed` cache, which a copy works out again
// (S-VERIFY-04's copies are derived, so 45-app-input reads no hand-written clone of theirs). Nothing else clones one.
impl<T: Default> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl<T> Shared<T> {
    pub const fn new(value: T) -> Self {
        Self(Mutex::new(value))
    }

    pub fn with<R>(&self, work: impl FnOnce(&mut T) -> R) -> R {
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        work(&mut held)
    }

    pub fn with_unbroken<R>(&self, work: impl FnOnce(&mut T) -> R) -> Option<R> {
        let mut held = self.0.lock().ok()?;
        Some(work(&mut held))
    }
}

#[derive(Debug, Default)]
pub struct Watched<T> {
    value: Mutex<T>,
    changed: Condvar,
}

impl<T> Watched<T> {
    pub fn change<R>(&self, work: impl FnOnce(&mut T) -> R) -> R {
        let mut held = self.value.lock().unwrap_or_else(PoisonError::into_inner);
        let done = work(&mut held);
        self.changed.notify_all();
        done
    }

    pub fn wait_while(&self, mut left_ms: impl FnMut(&mut T) -> Option<u64>) {
        let mut held = self.value.lock().unwrap_or_else(PoisonError::into_inner);
        while let Some(left) = left_ms(&mut held) {
            let waited = self.changed.wait_timeout(held, Duration::from_millis(left));
            held = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

#[derive(Debug)]
pub struct Once<T>(OnceLock<T>);

impl<T> Default for Once<T> {
    fn default() -> Self {
        Self(OnceLock::new())
    }
}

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
