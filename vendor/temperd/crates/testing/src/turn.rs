//! Clusters in one process take turns, which is decision 8. SQLite's disk layer and random generator are process-wide, so a
//! run must own them, and a plain `cargo test` runs tests on many threads.
use crate::TestError;
use std::{
    cell::Cell,
    sync::{Condvar, Mutex, PoisonError},
    time::Duration,
};

static TAKEN: Mutex<bool> = Mutex::new(false);
static FREED: Condvar = Condvar::new();
/// How long a cluster waits for the others to finish, in seconds of waiting.
const MOST_WAITS: u32 = 3_600;

thread_local! {
    static THIS_THREAD_HOLDS: Cell<bool> = const { Cell::new(false) };
}

/// This cluster's turn, which it holds until it drops. A panicking test drops it too, so the others go on.
#[derive(Debug)]
pub(crate) struct Turn(());

impl Turn {
    /// Wait for the other clusters. A second cluster on one thread would wait for itself, so it is an error at once.
    pub(crate) fn take() -> Result<Self, TestError> {
        if THIS_THREAD_HOLDS.get() {
            return Err(TestError::TwoOnOneThread);
        }
        let mut taken = TAKEN.lock().unwrap_or_else(PoisonError::into_inner);
        let mut waits = 0;
        while *taken {
            waits += 1;
            if waits > MOST_WAITS {
                return Err(TestError::WaitedTooLong);
            }
            taken = FREED
                .wait_timeout(taken, Duration::from_secs(1))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        *taken = true;
        THIS_THREAD_HOLDS.set(true);
        Ok(Self(()))
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        THIS_THREAD_HOLDS.set(false);
        *TAKEN.lock().unwrap_or_else(PoisonError::into_inner) = false;
        FREED.notify_one();
    }
}
