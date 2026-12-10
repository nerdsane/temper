//! Which actors' runs failed at their databases' size cap, and how long each waits before its next run. It decides
//! from what it is told, with no clock of its own.
//!
//! A run that fails at the cap rolls back and has its instance rebuilt from a full read of its store, and the next
//! one fails the same way. So the actor waits first. Then one thing goes through, and unless it commits a write,
//! however it ends, the actor waits twice as long: a read that worked says nothing of room, and it costs as full a
//! read. A mark outlives the actor's slot, so unloading the actor doesn't end its wait. It goes when another node may
//! have held the actor.
//!
//! Messages take turns with what the actor owes itself: its timers, its library runs and a wake's load. Each message
//! that comes in a wait is refused, so none is there as it ends. After a turn the actor took for itself, the next is
//! then kept for a message to come again, for as long again as the wait. Without that, a timer due at the end of each
//! wait would keep out every message, one that would make room included.
use super::Turn;
use crate::Config;
use std::collections::BTreeMap;
use temperd_ownership::Activation;

#[derive(Debug)]
struct Mark {
    /// The epoch this node last held the actor under.
    epoch: u64,
    /// The newest commit as of its latest run. Only a commit past it wrote anything.
    seq: u64,
    wait_ms: u64,
    until_ms: u64,
    /// When a commit wrote, which let messages through again. The length of the last wait is still kept.
    wrote_at_ms: Option<u64>,
    /// Whose turn went through last, and whose goes through now, if something does. `Timer` is all the actor owes itself.
    last: Turn,
    going: Turn,
    /// A message was refused, and since then none has gone through and none was waited for in vain.
    asked: bool,
}

#[derive(Debug)]
pub(super) struct Caps {
    marks: BTreeMap<String, Mark>,
}

impl Caps {
    pub(super) const fn new() -> Self {
        Self {
            marks: BTreeMap::new(),
        }
    }
    fn waiting(&self, actor: &str) -> Option<&Mark> {
        let mark = self.marks.get(actor)?;
        mark.wrote_at_ms.is_none().then_some(mark)
    }
    fn waiting_mut(&mut self, actor: &str) -> Option<&mut Mark> {
        let mark = self.marks.get_mut(actor)?;
        mark.wrote_at_ms.is_none().then_some(mark)
    }
    /// When this actor's wait ends, or ended, if no commit has written since its latest failure.
    pub(super) fn waits_until(&self, actor: &str) -> Option<u64> {
        self.waiting(actor).map(|mark| mark.until_ms)
    }
    /// When what this actor owes itself may go through, if no commit has written since its latest failure: as its wait
    /// ends, or once a turn kept for a message is given up.
    pub(super) fn own_from(&self, actor: &str) -> Option<u64> {
        let mark = self.waiting(actor)?;
        Some(if mark.asked && mark.last == Turn::Timer {
            mark.kept_until_ms()
        } else {
            mark.until_ms
        })
    }
    /// Whose turn went through last, if no commit has written since this actor's latest failure.
    pub(super) fn last(&self, actor: &str) -> Option<Turn> {
        self.waiting(actor).map(|mark| mark.last)
    }
    /// A message to this actor was refused for its wait.
    pub(super) fn refused(&mut self, actor: &str) {
        if let Some(mark) = self.marks.get_mut(actor) {
            mark.asked = true;
        }
    }
    /// This turn goes through. A load takes it first, and its run may then be another's turn.
    pub(super) fn took(&mut self, now_ms: u64, actor: &str, by: Turn) {
        let Some(mark) = self.waiting_mut(actor) else {
            return;
        };
        let in_vain = mark.going == Turn::None && now_ms >= mark.kept_until_ms();
        if in_vain || (by == Turn::Message && mark.going != Turn::Message) {
            mark.asked = false;
        }
        mark.going = by;
    }
    /// A run failed at the cap. Returns how long the actor waits now.
    pub(super) fn failed(
        &mut self,
        config: &Config,
        now_ms: u64,
        a: &Activation,
        seq: u64,
        by: Turn,
    ) -> u64 {
        let asked = self.marks.get(&a.actor).is_some_and(|mark| mark.asked);
        let wait_ms = self
            .marks
            .get(&a.actor)
            .filter(|mark| !mark.is_over(config, now_ms))
            .map_or(config.cap_wait_ms, |mark| mark.longer(config));
        self.marks.insert(
            a.actor.clone(),
            Mark {
                epoch: a.epoch,
                seq,
                wait_ms,
                until_ms: now_ms.saturating_add(wait_ms),
                wrote_at_ms: None,
                last: by,
                going: Turn::None,
                asked,
            },
        );
        wait_ms
    }
    /// What went through after this actor's wait has ended with no write committed, so it waits twice as long. A wait
    /// still on isn't lengthened. Returns whether it has one.
    pub(super) fn again(&mut self, config: &Config, now_ms: u64, actor: &str) -> bool {
        let Some(mark) = self.waiting_mut(actor) else {
            return false;
        };
        if now_ms >= mark.until_ms {
            mark.wait_ms = mark.longer(config);
            mark.until_ms = now_ms.saturating_add(mark.wait_ms);
            if mark.going != Turn::None {
                mark.last = std::mem::take(&mut mark.going);
            }
        }
        true
    }
    /// A run of this actor committed.
    pub(super) fn committed(&mut self, config: &Config, now_ms: u64, actor: &str, seq: u64) {
        let Some(mark) = self.marks.get_mut(actor) else {
            return;
        };
        if mark.is_over(config, now_ms) {
            self.marks.remove(actor);
        } else if mark.wrote_at_ms.is_none() && seq > mark.seq {
            mark.wrote_at_ms = Some(now_ms);
            mark.asked = false;
        }
    }
    /// A restore took this actor's database to commit `seq`. A mark belongs to the commit its run failed at, so a
    /// restore to before that commit holds a database that never reached the cap there, and the mark goes. Returns
    /// whether it went.
    pub(super) fn restored(&mut self, actor: &str, seq: u64) -> bool {
        let before = self.marks.get(actor).is_some_and(|mark| seq < mark.seq);
        if before {
            self.marks.remove(actor);
        }
        before
    }
    /// This node claimed the actor. Each claim takes the next epoch, so one past that means another claim came between.
    pub(super) fn claimed(&mut self, a: &Activation) {
        if let Some(mark) = self.marks.get_mut(&a.actor) {
            if a.epoch <= mark.epoch.saturating_add(1) {
                mark.epoch = a.epoch;
            } else {
                self.marks.remove(&a.actor);
            }
        }
    }
    /// This node lost the actor, or another holds it.
    pub(super) fn lost(&mut self, actor: &str) {
        self.marks.remove(actor);
    }
    pub(super) fn lost_all(&mut self) {
        self.marks.clear();
    }
}

impl Mark {
    /// How long a turn is kept for a message, if it is.
    const fn kept_until_ms(&self) -> u64 {
        self.until_ms.saturating_add(self.wait_ms)
    }
    fn longer(&self, config: &Config) -> u64 {
        self.wait_ms.saturating_mul(2).min(config.cap_wait_max_ms)
    }
    /// Its commits have written for a whole longest wait with no failure at the cap, so the next failure starts from
    /// the first wait. This counts from the write that let messages through, not from the last failure, or a longest
    /// wait would be over as it ended.
    fn is_over(&self, config: &Config, now_ms: u64) -> bool {
        self.wrote_at_ms
            .is_some_and(|at| now_ms >= at.saturating_add(config.cap_wait_max_ms))
    }
}
