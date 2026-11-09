//! How a node keeps overdue timers to a pace. It decides from what it is told, with no clock of its own.
//!
//! A group's overdue runs start no more often than its pace says, counted over any one span, and no more
//! of them are out at once than it says, from the start of a run to its confirmed commit or its end. Each
//! says this for itself as its instance starts, and a node keeps no count for any other.
use crate::FirePace;
use std::collections::{BTreeMap, VecDeque};

/// What a timer that wants to run is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Turn {
    /// It is not overdue, so it takes no turn.
    OnTime,
    /// It goes now, and its group counts it until `Paces::ended`.
    Go,
    /// Not now. It is asked again at the next look at the timers.
    Wait,
}

#[derive(Debug, Default)]
struct Group {
    /// When each of the group's latest runs started, as many as a span may hold.
    started: VecDeque<u64>,
    out: u64,
    /// One waits for a run of this group to end.
    waiting_for_room: bool,
}

#[derive(Debug, Default)]
pub(super) struct Paces {
    groups: BTreeMap<String, Group>,
    /// When something turned away can go, on the clock of `turn`.
    look_at_ms: Option<u64>,
}

impl Paces {
    pub(super) const fn new() -> Self {
        Self {
            groups: BTreeMap::new(),
            look_at_ms: None,
        }
    }
    pub(super) fn turn(&mut self, pace: &FirePace, late_ms: u64, now_ms: u64) -> Turn {
        if late_ms <= pace.overdue_after_ms {
            return Turn::OnTime;
        }
        let group = self.groups.entry(pace.group.clone()).or_default();
        while group
            .started
            .front()
            .is_some_and(|at| now_ms.saturating_sub(*at) >= pace.span_ms)
        {
            group.started.pop_front();
        }
        if group.out >= pace.at_once {
            group.waiting_for_room = true;
            return Turn::Wait;
        }
        if u64::try_from(group.started.len()).unwrap_or(u64::MAX) >= pace.most_in_a_span {
            if let Some(first) = group.started.front() {
                let opens_ms = first.saturating_add(pace.span_ms);
                self.look_at_ms = Some(self.look_at_ms.map_or(opens_ms, |at| at.min(opens_ms)));
            }
            return Turn::Wait;
        }
        group.started.push_back(now_ms);
        group.out += 1;
        Turn::Go
    }
    /// A run this group counted has been confirmed, or has ended with nothing to confirm.
    pub(super) fn ended(&mut self, group: &str) {
        let Some(group) = self.groups.get_mut(group) else {
            return;
        };
        group.out = group.out.saturating_sub(1);
        if group.waiting_for_room {
            group.waiting_for_room = false;
            self.look_at_ms = Some(0);
        }
    }
    /// The timers are being looked at now, so what was turned away until now gets asked.
    pub(super) fn looked(&mut self, now_ms: u64) {
        if self.look_at_ms.is_some_and(|at| at <= now_ms) {
            self.look_at_ms = None;
        }
    }
    /// When the timers should be looked at next, for what this turned away.
    pub(super) const fn next_look_ms(&self) -> Option<u64> {
        self.look_at_ms
    }
}
