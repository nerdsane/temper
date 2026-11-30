//! What a node fires an app's overdue timers at (B-10): after an outage, no faster than a rate and with no more out at
//! once than the operator states for that app, each number written with its reason. An app it states nothing for runs
//! under what `temper_ir::limits` says, with the reasons written there.
//!
//! A node holds this for each app and tells each actor's machine as it starts, and the host says it to the runtime, which
//! keeps the count on that node alone, so it needs nothing from any other node.

use alloc::string::String;

use temper_ir::limits::{Count, Limit, OVERDUE_FIRES_A_SECOND, OVERDUE_FIRES_AT_ONCE, Reason};

use crate::scope::{AppScope, ScopeHandle, Scoped};

/// The numbers for one app, each with its reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatedOverdue {
    fires_a_second: Count,
    why_that_rate: String,
    at_once: Count,
    why_that_many: String,
}

impl Scoped for StatedOverdue {
    type Scope = AppScope;
}

/// What a limit says in words of why it is what it is.
const fn in_words(limit: &Limit<Count>) -> &'static str {
    match limit.reason() {
        Reason::Resource(words) | Reason::Attack(words) | Reason::Spec(words) => words,
    }
}

impl Default for StatedOverdue {
    fn default() -> Self {
        Self {
            fires_a_second: OVERDUE_FIRES_A_SECOND.value(),
            why_that_rate: String::from(in_words(&OVERDUE_FIRES_A_SECOND)),
            at_once: OVERDUE_FIRES_AT_ONCE.value(),
            why_that_many: String::from(in_words(&OVERDUE_FIRES_AT_ONCE)),
        }
    }
}

impl StatedOverdue {
    /// These numbers with their reasons. A number of none would leave a due timer unfired for good (S-WORK-03), and a
    /// number with no reason is none an operator stated (R11), so neither is one.
    pub fn new(rate: (Count, &str), many: (Count, &str)) -> Option<Self> {
        let (fires_a_second, why_that_rate) = rate;
        let (at_once, why_that_many) = many;
        let stands = fires_a_second > Count(0) && at_once > Count(0);
        (stands && !why_that_rate.trim().is_empty() && !why_that_many.trim().is_empty()).then(|| Self {
            fires_a_second,
            why_that_rate: String::from(why_that_rate),
            at_once,
            why_that_many: String::from(why_that_many),
        })
    }

    pub const fn fires_a_second(&self) -> Count {
        self.fires_a_second
    }

    pub fn why_that_rate(&self) -> &str {
        &self.why_that_rate
    }

    pub const fn at_once(&self) -> Count {
        self.at_once
    }

    pub fn why_that_many(&self) -> &str {
        &self.why_that_many
    }
}

/// How a node keeps one actor's overdue timers to a pace: what holds for its app, and what that app's count goes under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverduePace {
    group: String,
    stated: StatedOverdue,
}

impl OverduePace {
    pub fn of(app: &ScopeHandle<AppScope>, stated: StatedOverdue) -> Self {
        Self {
            group: app.app_key_prefix(),
            stated,
        }
    }

    pub fn group(&self) -> &str {
        &self.group
    }

    pub const fn stated(&self) -> &StatedOverdue {
        &self.stated
    }
}
