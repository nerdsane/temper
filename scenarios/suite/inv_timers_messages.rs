//! Each arming ends at most once, by a fire or by one give-up, and an end of an arming its log holds names a commit that
//! armed that timer; a receiver's log decides one message once, and a sender's messages in its log order; and a sender's
//! own log ends its messages to one receiver in the order it sent them, each once. That is part of S-WORK-02, S-WORK-03,
//! S-WORK-05 and S-WORK-09, which these name in `covers` once a plant shows each failing within the checks' seeds
//! (run/unit-notes/new-dst-design.md). Of the storm's apps, the waits arm a timer, the status timer that lapses a wait
//! left waiting for 30 s (apps/waits.qnt), and the relay's runners send one message each. A grant's follow-on
//! (`Planned::Grant`) is a message to its app's control actor, which decides it under the key its sender's commit stored
//! and whose outcome its sender journals as a message's: every grant of one sender goes in one lane, to that actor
//! (crates/temper-kernel/src/commit/delivery.rs, `receiver_name`), so both order rules hold grants too (the B6 review's
//! finding 3, t-v2-b6-roles-from-records); the founders' Founder and Seat records ask them
//! (scenarios/suite/apps/founders.qnt, scenarios/roles_in_order).
//! A plant that has a receiver decide a copy again, its key's entry unread (crates/temper-kernel/src/commit/delivery.rs,
//! `receive`), was caught by "decided twice" at seeds 0 and 15 of seeds 0 to 19 of the storm and at 17 of seeds 20 to
//! 199, in runs never landed with the simulator's own checks set aside; read only of the actors a client asked of, as
//! before `Observed::held`, it was caught at 11 of those 17, the other 6 (26, 56, 65, 88, 109, 118) on desks no client
//! asked of. The sender's order rule was seen to fail on a plant that lets a pending follow-on go whatever waits before
//! it in its lane (crates/temper-step/src/explore.rs, `may_go_next`), at seed 2 of seeds 0 to 9 on the
//! messages-between-actors folder's world and workload, the same way. Whether the arming an end names was still live,
//! not cancelled or replaced since, is not read here.
//!
//! Each node's log of each actor it holds is read, as that node serves it (`Observed::held`), so a receiver no client
//! asked of is judged too, and a row that does not decode breaks the run. A log a look can't read, whatever failed, is
//! deferred, never skipped (scenarios/suite/unread.rs): read again at every later look and judged whole, beside every
//! log that look reads, at the first that reads it; at the run's end, after the quiet phase, one still unread breaks
//! each invariant here that kept it, a log that left its node before a read of it there succeeded among them. While the
//! run goes on, `each_arming_ends_once` reads, after each transition, each node's log of each actor a commit or a
//! restore of that transition changed (decision 208: `Seen::shown`), and every log at the run's end; a log changed
//! with no commit or restore heard, by a restore before its report or by a fault on its node's disk, it reads at every
//! look while that lasts (`Seen::changed`).
//! `messages_in_their_senders_order` reads the same logs, and keeps each it read, while its node has a place for its
//! actor, so that each receiver's log is held to every sender's whenever either changes. Known gap: a commit compaction
//! takes from a log before any look reads it is never seen.
//! A fire and a give-up each name the arming they spend, by the position of the commit that armed it (`caused_by`) and
//! the timer (`fired`), and a `GiveUp` commit names it in its cause as well, so two commits of one log that name one
//! arming are two ends of it. A message is decided in its receiver under the key its sender's commit stored for it at
//! its step (`follow_on_keys`; a give-up's in its `GivesUp` claim fact), so its receiver is found by that key and never
//! by a name worked out here, and the positions one log of a receiver decided a sender's messages at follow that
//! sender's log order. A sender sends a receiver its next message only once the earlier one's outcome is in its log
//! (S-WORK-05), so of its messages to one receiver, whose follow-ons name it by one value (a message, a make, or a
//! key's give-up, which its commit's claim facts hold at the places after the step's follow-ons), one whose outcome
//! its log journals has every earlier one's outcome journaled before it. A message not yet decided or ended is not
//! judged: delivery is at least once and takes its time. Between steps each keeps only the logs it could not read
//! (`Unread`).
//!
//! `each_arming_ends_once` says how many ends of an arming it judged, for the seed's report (`judged`), each commit once
//! however many logs and looks showed it, by its actor and position; `messages_in_their_senders_order` says how many
//! messages a receiver's log decided and how many message outcomes a sender's log journaled it judged, each once, by its
//! actor and position.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::invariant::{Broken, Invariant, Observed, Seen, Sees, Snapshot, SpecId};
use super::unread::Unread;
use temper_ir::kinds::principal::Cause;
use temper_ir::values::Value;
use temper_kernel::claims::{give_up_message, give_ups_in};
use temper_kernel::commit::{CommitCause, CommitKey, CommitRecord, KernelCause};
use temper_step::Planned;

#[derive(Debug, Default)]
pub struct EachArmingEndsOnce {
    unread: Unread,
    /// Each end of an arming judged, by its actor and position.
    ends_judged: RefCell<BTreeSet<(String, u64)>>,
}

#[derive(Debug, Default)]
pub struct MessagesInTheirSendersOrder {
    unread: Unread,
    /// Each message decision judged, by its receiver and position, and each message outcome judged, by its sender, the
    /// position that sent it and its step there.
    decisions_judged: RefCell<BTreeSet<(String, u64)>>,
    outcomes_judged: RefCell<BTreeSet<(String, u64, u64)>>,
    /// Each node's log of each actor as a look last read it, with where it decided each message, while that node has a
    /// place for that actor: what a receiver's log is held to, sender by sender, at a look that reads only the logs a
    /// commit or a restore changed.
    kept: RefCell<BTreeMap<(u64, String), KeptLog>>,
}

/// One log as a look last read it: its commits, and where it decided each message, by the message's key.
type KeptLog = (Rc<Vec<CommitRecord>>, BTreeMap<CommitKey, u64>);

impl Invariant for EachArmingEndsOnce {
    fn name(&self) -> &'static str {
        "each_arming_ends_once"
    }
    fn covers(&self) -> &'static [SpecId] {
        &[]
    }
    fn saw(&self, new: &Seen<'_>, now: &Observed<'_>) -> Result<(), Broken> {
        self.look(Some(new), now)
    }
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(None, seen)?;
        self.unread.none_left().map_err(|what| broken(self.name(), what))
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let Ok(ends) = self.ends_judged.try_borrow() else {
            return vec![];
        };
        vec![("ends of an arming", u64::try_from(ends.len()).unwrap_or(u64::MAX))]
    }
}

impl EachArmingEndsOnce {
    /// One look: each log a commit or a restore of this transition changed (`new`, decision 208), or at the run's end
    /// each log every node serves, and each kept from an earlier look, judged.
    fn look(&self, new: Option<&Seen<'_>>, seen: &dyn Sees) -> Result<(), Broken> {
        let mut ends = self.ends_judged.try_borrow_mut().map_err(|_| {
            broken(
                self.name(),
                "this check's state is already in use by another look".to_owned(),
            )
        })?;
        for (node, actor, log) in served(new, seen, &self.unread).map_err(|what| broken(self.name(), what))? {
            armings_end_once(&actor, &log, |end| {
                ends.insert((actor.clone(), end));
            })
            .map_err(|what| broken(self.name(), format!("{what}, on node {node}")))?;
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
    fn saw(&self, new: &Seen<'_>, now: &Observed<'_>) -> Result<(), Broken> {
        self.look(Some(new), now)
    }
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(None, seen)?;
        self.unread.none_left().map_err(|what| broken(self.name(), what))
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        let (Ok(decisions), Ok(outcomes)) = (self.decisions_judged.try_borrow(), self.outcomes_judged.try_borrow())
        else {
            return vec![];
        };
        let count = |n: usize| u64::try_from(n).unwrap_or(u64::MAX);
        vec![
            ("messages a receiver decided", count(decisions.len())),
            ("message outcomes a sender journaled", count(outcomes.len())),
        ]
    }
}

impl MessagesInTheirSendersOrder {
    /// One look. The logs it reads: while the run goes on (`new`), each a commit or a restore of this transition
    /// changed, and at the run's end each every node serves; each with each kept from an earlier look. Each log read is
    /// kept, with where it decided each message, beside each kept before whose node still has a place for its actor.
    /// Each kept receiver's log is held to each kept sender's, where either was read now, as a look after every step
    /// held every log a node had a place for to every other: a pair neither of whose logs changed was held so before.
    fn look(&self, new: Option<&Seen<'_>>, seen: &dyn Sees) -> Result<(), Broken> {
        let logs = served(new, seen, &self.unread).map_err(|what| broken(self.name(), what))?;
        let mut kept = self.kept.try_borrow_mut().map_err(|_| {
            broken(
                self.name(),
                "this check's state is already in use by another look".to_owned(),
            )
        })?;
        let mut places: BTreeSet<(u64, String)> = BTreeSet::new();
        for node in seen.nodes() {
            places.extend(seen.held(node).into_iter().map(|actor| (node, actor)));
        }
        kept.retain(|at, _| places.contains(at));
        let mut read: BTreeSet<(u64, String)> = BTreeSet::new();
        for (node, receiver, log) in logs {
            let decided =
                decisions(&receiver, &log).map_err(|what| broken(self.name(), format!("{what}, on node {node}")))?;
            ended_in_order(&receiver, &log).map_err(|what| broken(self.name(), format!("{what}, on node {node}")))?;
            if let (Ok(mut decisions), Ok(mut outcomes)) = (
                self.decisions_judged.try_borrow_mut(),
                self.outcomes_judged.try_borrow_mut(),
            ) {
                decisions.extend(decided.values().map(|at| (receiver.clone(), *at)));
                let ended = log.iter().filter_map(|commit| commit.message_outcome.as_ref());
                outcomes.extend(ended.map(|outcome| (receiver.clone(), outcome.sent_at, outcome.step)));
            }
            read.insert((node, receiver.clone()));
            kept.insert((node, receiver), (log, decided));
        }
        for ((node, receiver), (_, decided)) in kept.iter() {
            let receiver_read = read.contains(&(*node, receiver.clone()));
            for (at, (sent, _)) in kept.iter() {
                if !receiver_read && !read.contains(at) {
                    continue;
                }
                in_log_order(&at.1, sent, receiver, decided)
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

/// One log `served` gives: the node that serves it, its actor, and its commits.
type HeldLog = (u64, String, Rc<Vec<CommitRecord>>);

/// Each node's log of each actor it holds, as that node serves it, or, while the run goes on (`new`), each a commit or
/// a restore of this transition changed (`Seen::shown`, `Unread::look_at`), and each one an earlier look could not
/// read: a read that fails, whatever failed, is kept for a later look (`Unread::look`), and a row that does not decode
/// is broken. Every row read is decoded, through what the run's looks decoded before (`Sees::commits_of`).
fn served(new: Option<&Seen<'_>>, seen: &dyn Sees, unread: &Unread) -> Result<Vec<HeldLog>, String> {
    let mut logs = vec![];
    let read = match new {
        Some(new) => unread.look_at(new, seen, |_| None)?,
        None => unread.look(seen, |_| None)?,
    };
    for (node, actor, rows) in read {
        let (log, failed) = seen.commits_of(node, &actor, &rows);
        if let Some((at, why)) = failed {
            return Err(format!("{actor} on node {node}: row {at} does not decode: {why:?}"));
        }
        logs.push((node, actor, log));
    }
    Ok(logs)
}

/// Two commits of this log that end one arming, or an end of an arming this log holds and that arms no such timer; each
/// end judged is handed to `judged` by its position.
fn armings_end_once(actor: &str, log: &[CommitRecord], mut judged: impl FnMut(u64)) -> Result<(), String> {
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
        judged(commit.position);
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
/// sender's log. A grant's follow-on is a message to its app's control actor, which decides it under the key the
/// sender's commit stored (`Control::receive_grant`), so the grants a control actor's log decided are held so too.
fn in_log_order(
    sender: &str,
    log: &[CommitRecord],
    receiver: &str,
    decided: &BTreeMap<CommitKey, u64>,
) -> Result<(), String> {
    let mut last: Option<(u64, usize, u64)> = None;
    for commit in log {
        for (step, follow_on) in commit.follow_ons.iter().enumerate() {
            if !matches!(follow_on, Planned::Message { .. } | Planned::Grant { .. }) {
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

/// Whom a sender's message goes to, as `ended_in_order` holds its lanes: a record, by the value its follow-on names it
/// by, or its app's control actor, which a grant's follow-on goes to and which no such value names.
#[derive(Debug, PartialEq, Eq)]
enum Receiver {
    Record(Value),
    Control,
}

/// Of this sender's messages to one receiver, in its log's order, one whose outcome the log journals has every earlier
/// one's outcome journaled before it; and no message's outcome is journaled twice. A grant's follow-on is a message to
/// its app's control actor, so a sender's grants are one lane.
fn ended_in_order(sender: &str, log: &[CommitRecord]) -> Result<(), String> {
    let mut ended: BTreeMap<(u64, u64), u64> = BTreeMap::new();
    for commit in log {
        if let Some(outcome) = &commit.message_outcome
            && let Some(before) = ended.insert((outcome.sent_at, outcome.step), commit.position)
        {
            return Err(format!(
                "{sender}'s message of step {} at {} ended twice, at {before} and at {}",
                outcome.step, outcome.sent_at, commit.position
            ));
        }
    }
    // Each receiver, by the value its follow-ons name it by, or the app's control actor, which every grant of a sender
    // goes to (`MoveMachine::receiver_name`), with the outcome of the last of its messages so far.
    let mut lanes: Vec<(Receiver, Option<u64>, (u64, u64))> = vec![];
    for commit in log {
        // The step's own follow-ons, and then the kernel's give-ups, which its claim facts hold at the places after them
        // (`claims::give_ups_in`), each as the message production sends (`claims::give_up_message`).
        let planned = commit.follow_ons.iter().cloned().enumerate();
        let planned = planned.map(|(step, one)| (u64::try_from(step).unwrap_or(u64::MAX), one));
        let given_up = give_ups_in(commit).filter_map(|(step, fact)| Some((step, give_up_message(fact)?.0)));
        for (step, follow_on) in planned.chain(given_up) {
            let to = match follow_on {
                Planned::Message { to, .. } | Planned::Make { to, .. } | Planned::GiveUp { to, .. } => {
                    Receiver::Record(to)
                }
                Planned::Grant { .. } => Receiver::Control,
                _ => continue,
            };
            let here = (commit.position, step);
            let outcome = ended.get(&here).copied();
            let lane = lanes.iter_mut().find(|(of, _, _)| *of == to);
            if let Some((_, last, last_sent)) = lane {
                if let Some(now) = outcome
                    && last.is_none_or(|last| last >= now)
                {
                    return Err(format!(
                        "{sender}'s message of step {} at {} ended at {now}, and the one before it to the same \
                         receiver, of step {} at {}, {}",
                        here.1,
                        here.0,
                        last_sent.1,
                        last_sent.0,
                        last.map_or_else(|| "had not ended".to_owned(), |last| format!("ended at {last}"))
                    ));
                }
                *last = outcome;
                *last_sent = here;
            } else {
                lanes.push((to, outcome, here));
            }
        }
    }
    Ok(())
}
