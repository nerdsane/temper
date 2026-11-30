//! Which actors' runs failed at their databases' size cap, and how long each waits before its next run. It decides
//! from what it is told, with no clock of its own.
//!
//! A run that fails at the cap rolls back and has its instance rebuilt from a full read of its store, and the next
//! one fails the same way. So the actor waits first. Then one thing goes through, and unless it commits a write,
//! however it ends, the actor waits twice as long: a read that worked says nothing of room, and it costs as full a
//! read. A mark outlives the actor's slot, so unloading the actor doesn't end its wait. It goes when another node may
//! have held the actor.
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
    /// When this actor's wait ends, or ended, if no commit has written since its latest failure.
    pub(super) fn waits_until(&self, actor: &str) -> Option<u64> {
        self.marks
            .get(actor)
            .filter(|mark| mark.wrote_at_ms.is_none())
            .map(|mark| mark.until_ms)
    }
    /// A run failed at the cap. Returns how long the actor waits now.
    pub(super) fn failed(&mut self, config: &Config, now_ms: u64, a: &Activation, seq: u64) -> u64 {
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
            },
        );
        wait_ms
    }
    /// What went through after this actor's wait has ended with no write committed, so it waits twice as long. A wait
    /// still on isn't lengthened. Returns when its wait ends, if it has one.
    pub(super) fn again(&mut self, config: &Config, now_ms: u64, actor: &str) -> Option<u64> {
        let mark = self
            .marks
            .get_mut(actor)
            .filter(|mark| mark.wrote_at_ms.is_none())?;
        if now_ms >= mark.until_ms {
            mark.wait_ms = mark.longer(config);
            mark.until_ms = now_ms.saturating_add(mark.wait_ms);
        }
        Some(mark.until_ms)
    }
    /// A run of this actor committed.
    pub(super) fn committed(&mut self, config: &Config, now_ms: u64, actor: &str, seq: u64) {
        let Some(mark) = self.marks.get_mut(actor) else {
            return;
        };
        if mark.is_over(config, now_ms) {
            self.marks.remove(actor);
        } else if mark.wrote_at_ms.is_none() {
            if seq > mark.seq {
                mark.wrote_at_ms = Some(now_ms);
            }
            // A restore after its storage failed may have taken it back to an earlier commit.
            mark.seq = seq;
        }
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
