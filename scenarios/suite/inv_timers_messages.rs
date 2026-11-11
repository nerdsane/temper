//! Each arming ends at most once, by a fire or by one give-up, and only an arming its log holds; a message is decided at
//! most once in its receiver, and a sender's messages are decided in its log order. That is part of S-WORK-02, S-WORK-03
//! and S-WORK-05, which these name in `covers` once a plant shows each failing within the gate's seeds
//! (run/unit-notes/new-dst-design.md). The storm's one app arms no timer and sends no message yet, so neither can fail
//! there.
//!
//! Read from each node's log of each actor as that node serves it, one log at a time, since every log a node holds was
//! built by the kernel's own step from its own prefix: a former holder's tail that no caller was told of keeps these
//! rules too. A fire and a give-up each name the arming they spend, by the position of the commit that armed it
//! (`caused_by`) and the timer (`fired`), and a `GiveUp` commit names it in its cause as well. So two commits of one log
//! that name one arming are two ends of it: a second fire, or a fire and a give-up. A message is decided in its receiver
//! under the key its sender's commit stored for it at its step (`follow_on_keys`), so its receiver is found by that key
//! and never by a name worked out here, and the positions one log of a receiver decided a sender's messages at follow
//! that sender's log order. A message not yet decided is not judged: delivery is at least once and takes its time. This
//! keeps nothing between steps.
use std::collections::BTreeMap;

use super::invariant::{Broken, Invariant, Observed, ServedLog, SpecId};
use temper_ir::kinds::principal::Cause;
use temper_kernel::commit::{CommitCause, CommitKey, CommitRecord, KernelCause};
use temper_step::Planned;

pub struct EachArmingEndsOnce;

pub struct MessagesInTheirSendersOrder;

impl Invariant for EachArmingEndsOnce {
    fn name(&self) -> &'static str {
        "each_arming_ends_once"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        for (node, actor, log) in served(seen) {
            armings_end_once(&actor, &log).map_err(|what| broken(self.name(), format!("{what}, on node {node}")))?;
        }
        Ok(())
    }
}

impl Invariant for MessagesInTheirSendersOrder {
    fn name(&self) -> &'static str {
        "messages_in_their_senders_order"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn check(&self, seen: &Observed<'_>) -> Result<(), Broken> {
        let logs = served(seen);
        for (node, receiver, log) in &logs {
            let decided =
                decisions(receiver, log).map_err(|what| broken(self.name(), format!("{what}, on node {node}")))?;
            for (_, sender, sent) in &logs {
                in_log_order(sender, sent, receiver, &decided)
                    .map_err(|what| broken(self.name(), format!("{what}, as node {node} serves {receiver}")))?;
            }
        }
        Ok(())
    }
}

/// What broke, as this invariant names it.
const fn broken(invariant: &'static str, what: String) -> Broken {
    Broken { invariant, what }
}

/// Each node's log of each actor, as that node serves it.
fn served(seen: &Observed<'_>) -> Vec<(u64, String, Vec<CommitRecord>)> {
    let mut logs = vec![];
    for node in seen.nodes() {
        for actor in seen.actors() {
            // A node whose disk fails its reads now shows nothing of this log, which says nothing of what it holds.
            let Ok(Some(log)) = seen.served_log(node, actor) else {
                continue;
            };
            logs.push((node, actor.clone(), commits(log)));
        }
    }
    logs
}

fn commits(log: ServedLog) -> Vec<CommitRecord> {
    log.into_iter().map(|(_, commit)| commit).collect()
}

/// Two commits of this log that end one arming, or an end of an arming this log holds and that arms no such timer.
fn armings_end_once(actor: &str, log: &[CommitRecord]) -> Result<(), String> {
    let mut ended: BTreeMap<(u64, &str), u64> = BTreeMap::new();
    for commit in log {
        let give_up = match commit.cause {
            CommitCause::Kernel(KernelCause::GiveUp { arming }) => Some(arming),
            _ => None,
        };
        let Some(timer) = &commit.fired else {
            if give_up.is_some() {
                return Err(format!(
                    "{actor}'s give-up at {} names no timer it ends",
                    commit.position
                ));
            }
            continue;
        };
        let Some(armed_at) = commit.caused_by else {
            return Err(format!(
                "{actor}'s commit at {} ends a {} that no commit of its log armed",
                commit.position,
                timer.as_str()
            ));
        };
        if give_up.is_some_and(|arming| arming != armed_at) {
            return Err(format!(
                "{actor}'s give-up at {} names the arming at {give_up:?} in its cause, and at {armed_at} as what caused it",
                commit.position
            ));
        }
        if let Some(earlier) = ended.insert((armed_at, timer.as_str()), commit.position) {
            return Err(format!(
                "{actor}'s arming of {} at {armed_at} ended twice, at {earlier} and at {}",
                timer.as_str(),
                commit.position
            ));
        }
        // What armed it may be gone from this log, which compaction takes; if it is here, it armed this timer.
        if let Some(arming) = log.iter().find(|one| one.position == armed_at) {
            let arms = arming
                .follow_ons
                .iter()
                .any(|one| matches!(one, Planned::ArmTimer { timer: armed, .. } if armed == timer));
            if !arms {
                return Err(format!(
                    "{actor}'s commit at {} ends an arming of {} at {armed_at}, which arms no such timer",
                    commit.position,
                    timer.as_str()
                ));
            }
        }
    }
    Ok(())
}

/// Where this log of a receiver decided each message, by the message's key. A key decided twice is one message applied
/// twice.
fn decisions(receiver: &str, log: &[CommitRecord]) -> Result<BTreeMap<CommitKey, u64>, String> {
    let mut decided = BTreeMap::new();
    for commit in log
        .iter()
        .filter(|commit| commit.cause == CommitCause::Move(Cause::Message))
    {
        if let Some(before) = decided.insert(commit.key.clone(), commit.position) {
            return Err(format!(
                "{receiver} decided one message twice, at {before} and at {}",
                commit.position
            ));
        }
    }
    Ok(decided)
}

/// Of this sender's messages that this log of a receiver decided, each was decided after the ones before it in the
/// sender's log.
fn in_log_order(
    sender: &str,
    log: &[CommitRecord],
    receiver: &str,
    decided: &BTreeMap<CommitKey, u64>,
) -> Result<(), String> {
    let mut last: Option<(u64, usize, u64)> = None;
    for commit in log {
        for (step, follow_on) in commit.follow_ons.iter().enumerate() {
            if !matches!(follow_on, Planned::Message { .. }) {
                continue;
            }
            let Some(key) = commit.follow_on_keys.get(step) else {
                return Err(format!(
                    "{sender}'s commit at {} keeps no key for its message at step {step}",
                    commit.position
                ));
            };
            let Some(at) = decided.get(key).copied() else {
                continue;
            };
            if let Some((sent_at, sent_step, decided_at)) = last
                && decided_at >= at
            {
                return Err(format!(
                    "{receiver} decided {sender}'s message of step {step} at {} at its {at}, ahead of the one of step \
                     {sent_step} at {sent_at}, which it decided at {decided_at}",
                    commit.position
                ));
            }
            last = Some((commit.position, step, at));
        }
    }
    Ok(())
}
