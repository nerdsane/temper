//! Timer: the one timer kind, cron and wait included (S-IR-04). Nothing arms on entry: an action arms
//! one by a follow-on in its commit, and its fire is a separate later move.

use crate::ids::ActionName;
use crate::kinds::expr::Expr;
use crate::values::{Name, Text};
//@ use vstd::prelude::*;

//@ verus! {

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timer {
    pub name: Name,
    /// The record type whose actor this timer lives in.
    pub record: Name,
    pub when: TimerWhen,
    /// The action its fire runs.
    pub fires: ActionName,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimerWhen {
    /// A delay: a count of milliseconds, read when it is armed.
    Wait { after: Expr },
    /// A schedule, whose next time is a pure function over pinned time-zone rules.
    Cron { schedule: Text, zone: Text },
}

//@ } // verus!
