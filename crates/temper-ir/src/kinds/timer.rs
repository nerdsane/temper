//! Timer: the one timer kind, cron, wait and a status's wait included (S-IR-04). An action arms a wait or a cron by a
//! follow-on in its commit; a timer declared on a status the step arms in the commit that moves its record into that
//! status and cancels in the one that moves it out (S-WORK-01, decision 191 (p) item 4). Either way it is armed only in
//! a commit, and its fire is a separate later move.

use crate::kinds::expr::Expr;
use crate::values::{Name, Text};
//@ use vstd::prelude::*;

//@ verus! {

/*~ data { ~*/

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timer {
    pub name: Name,
    /// The record type whose actor this timer lives in.
    pub record: Name,
    pub when: TimerWhen,
    /// The action its fire runs.
    pub fires: Name,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TimerWhen {
    /// A delay: a count of milliseconds, read when it is armed.
    Wait { after: Expr },
    /// A schedule, whose next time is a pure function over pinned time-zone rules.
    Cron { schedule: Text, zone: Text },
    /// While its record is in this status: a delay, a count of milliseconds read on what the entering move leaves,
    /// from the commit that moves the record into the status, which arms it, to its fire, unless a commit that moves
    /// the record out first cancels it. The step arms and cancels it, and no follow-on names it (S-WORK-01).
    WhileIn { status: Name, after: Expr },
}

/*~ } ~*/
//@ } // verus!
