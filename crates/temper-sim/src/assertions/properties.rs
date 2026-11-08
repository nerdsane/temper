//! Every kernel property that whole-system DST checks, each written once.
//!
//! A property is a judge: a pure function of what the system under test has shown so far and what
//! it shows now, in plain values, so that it reads the same under either backend. It says nothing
//! of a sighting it has no view on. To add one, write its function and put it on [`PROPERTIES`].

use std::collections::{BTreeMap, BTreeSet};

/// One thing the system under test shows, in plain values no rig owns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sighting<'a> {
    /// A node did work for an actor as its holder under this epoch.
    Holder { node: u64, actor: &'a str, epoch: u64 },
    /// The actor's owner record names this epoch. A rig shows this before the work of a holder.
    OwnerRecord { actor: &'a str, epoch: u64 },
    /// What a node's database holds for an actor as committed, read as a run ends or a restore does.
    /// A write and its pair are made in one commit. A write that is one row whole has itself for its pair,
    /// so what a rig shows of it here is the same in both. A rig that makes no pairs shows them empty.
    Stored {
        node: u64,
        actor: &'a str,
        writes: &'a [&'a str],
        pairs: &'a [&'a str],
    },
    /// A run of this request ended on a holder. If the owner record had already moved past that holder,
    /// it was `replaced`. A rig shows what the run left in `Stored` first.
    RunEnded {
        node: u64,
        actor: &'a str,
        epoch: u64,
        request: &'a [u8],
        replaced: bool,
    },
    /// A restore gave a holder under this epoch these writes.
    Restored {
        actor: &'a str,
        epoch: u64,
        writes: &'a [&'a str],
    },
    /// A caller got a reply to this request.
    Replied { actor: &'a str, request: &'a [u8] },
    /// A run of this timer began on a node. `set` is false if a failed run left this setting of it behind
    /// its rollback. A rig finds that apart from the row it fires, since a firing always has its row.
    TimerRun {
        node: u64,
        actor: &'a str,
        timer: &'a str,
        set: bool,
    },
    /// A run's transaction is about to commit, and the actor's database will then hold these writes.
    Committing { actor: &'a str, writes: &'a [&'a str] },
    /// A run of this request is about to commit, with this message to send, and it made these writes.
    Sending {
        from: &'a str,
        request: &'a [u8],
        to: &'a str,
        message: &'a [u8],
        writes: &'a [&'a str],
    },
    /// A handler started on this request or message.
    Arrived { actor: &'a str, message: &'a [u8] },
    /// A failed run's transaction rolled back, and these keys show that did not when it began.
    RolledBack {
        node: u64,
        actor: &'a str,
        left: &'a [&'a str],
    },
}

/// What one property made of one sighting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Held,
    Broken(String),
}

/// A property's outcome, as a backend hears it. Only this file can make one, so a backend can only
/// pass on what a property on the list really said.
#[derive(Debug)]
pub struct Judged {
    property: &'static str,
    outcome: Outcome,
}

impl Judged {
    #[must_use]
    pub const fn property(&self) -> &'static str {
        self.property
    }
    #[must_use]
    pub const fn outcome(&self) -> &Outcome {
        &self.outcome
    }
}

/// What the system under test has shown so far.
#[derive(Debug, Default)]
pub(super) struct Shown {
    /// The first node seen working for each actor under each epoch.
    holders: BTreeMap<String, BTreeMap<u64, u64>>,
    /// The latest epoch each actor's owner record has named.
    owner_epochs: BTreeMap<String, u64>,
    /// The writes last read from each node's database for each actor.
    on_node: BTreeMap<(u64, String), BTreeSet<String>>,
    /// Those that last read found and the one before did not, until a run takes them for its own.
    fresh: BTreeMap<(u64, String), BTreeSet<String>>,
    /// Runs on a holder not yet replaced, the only ones that can be answered, by actor and request: the
    /// latest one's epoch, and the writes every one of them left. A reply names only its request, so
    /// that is all that can be owed to its caller.
    current_runs: BTreeMap<(String, Vec<u8>), (u64, BTreeSet<String>)>,
    /// Each write a caller has had a reply for, by actor, and the epoch it was committed under.
    answered: BTreeMap<String, BTreeMap<String, u64>>,
    /// Every write a commit has made, by actor.
    made: BTreeMap<String, BTreeSet<String>>,
    /// Every write a restore has held, by actor.
    restored: BTreeMap<String, BTreeSet<String>>,
    /// The runs that committed each message, by the actor it goes to and its body.
    senders: BTreeMap<(String, Vec<u8>), Vec<Sender>>,
    /// Whether any database has held a pair, which says this machine makes them.
    a_pair_was_seen: bool,
    /// The first database seen with writes and no pairs, from before anything said if that is wrong.
    without_pairs: Option<String>,
}

/// A run that committed a message.
#[derive(Debug)]
struct Sender {
    from: String,
    request: Vec<u8>,
    writes: BTreeSet<String>,
}

fn half_a_commit(actor: &str, node: u64, writes: &[&str], pairs: &[&str]) -> String {
    format!("{actor} on node {node} holds half a commit: writes {writes:?} and pairs {pairs:?}")
}

impl Shown {
    fn note(&mut self, sighting: &Sighting<'_>) {
        match *sighting {
            Sighting::Holder { node, actor, epoch } => {
                let epochs = self.holders.entry(actor.to_owned()).or_default();
                epochs.entry(epoch).or_insert(node);
            }
            Sighting::OwnerRecord { actor, epoch } => {
                self.owner_epochs.insert(actor.to_owned(), epoch);
            }
            Sighting::Stored {
                node,
                actor,
                writes,
                pairs,
            } => {
                self.a_pair_was_seen |= !pairs.is_empty();
                if pairs.is_empty() && !writes.is_empty() && self.without_pairs.is_none() {
                    self.without_pairs = Some(half_a_commit(actor, node, writes, pairs));
                }
                let held: BTreeSet<String> = writes.iter().map(|write| (*write).to_owned()).collect();
                let key = (node, actor.to_owned());
                let before = self.on_node.get(&key);
                let fresh = held
                    .iter()
                    .filter(|write| before.is_none_or(|had| !had.contains(*write)));
                self.fresh.insert(key.clone(), fresh.cloned().collect());
                self.on_node.insert(key, held);
            }
            Sighting::RunEnded {
                node,
                actor,
                epoch,
                request,
                replaced,
            } => {
                let fresh = self.fresh.remove(&(node, actor.to_owned())).unwrap_or_default();
                if !replaced {
                    self.current_runs
                        .entry((actor.to_owned(), request.to_vec()))
                        .and_modify(|run| {
                            run.0 = epoch;
                            run.1.retain(|write| fresh.contains(write));
                        })
                        .or_insert_with(|| (epoch, fresh.clone()));
                }
            }
            Sighting::Replied { actor, request } => {
                if let Some((epoch, writes)) = self.current_runs.get(&(actor.to_owned(), request.to_vec())) {
                    let answered = self.answered.entry(actor.to_owned()).or_default();
                    answered.extend(writes.iter().map(|write| (write.clone(), *epoch)));
                }
            }
            Sighting::Restored { actor, writes, .. } => {
                let restored = self.restored.entry(actor.to_owned()).or_default();
                restored.extend(writes.iter().map(|write| (*write).to_owned()));
            }
            Sighting::Committing { actor, writes } => {
                let made = self.made.entry(actor.to_owned()).or_default();
                made.extend(writes.iter().map(|write| (*write).to_owned()));
            }
            Sighting::Sending {
                from,
                request,
                to,
                message,
                writes,
            } => {
                let senders = self.senders.entry((to.to_owned(), message.to_vec())).or_default();
                senders.push(Sender {
                    from: from.to_owned(),
                    request: request.to_vec(),
                    writes: writes.iter().map(|write| (*write).to_owned()).collect(),
                });
            }
            Sighting::TimerRun { .. } | Sighting::Arrived { .. } | Sighting::RolledBack { .. } => {}
        }
    }
}

struct Property {
    id: &'static str,
    judge: fn(&Shown, &Sighting<'_>) -> Option<Outcome>,
    /// What this property, and no other, must call broken, so a judge that can't say so is found. Each
    /// is shown apart from the others.
    broken_by: &'static [&'static [Sighting<'static>]],
}

const fn holder(node: u64, epoch: u64) -> Sighting<'static> {
    Sighting::Holder {
        node,
        actor: "a",
        epoch,
    }
}
const fn owner_record(epoch: u64) -> Sighting<'static> {
    Sighting::OwnerRecord { actor: "a", epoch }
}
const fn run_ended(replaced: bool) -> Sighting<'static> {
    Sighting::RunEnded {
        node: 1,
        actor: "a",
        epoch: 1,
        request: b"w",
        replaced,
    }
}

/// The registry. A property not on it does not exist, for any backend.
const PROPERTIES: [Property; 10] = [
    Property {
        id: "each_epoch_of_an_actor_has_one_holder",
        judge: each_epoch_of_an_actor_has_one_holder,
        broken_by: &[&[owner_record(1), holder(1, 1), holder(2, 1)]],
    },
    Property {
        id: "owner_epoch_never_goes_back",
        judge: owner_epoch_never_goes_back,
        broken_by: &[&[owner_record(2), owner_record(1)]],
    },
    Property {
        id: "no_holder_runs_ahead_of_the_owner_record",
        judge: no_holder_runs_ahead_of_the_owner_record,
        broken_by: &[&[owner_record(1), holder(1, 2)]],
    },
    Property {
        id: "a_reply_comes_only_from_a_current_holder",
        judge: a_reply_comes_only_from_a_current_holder,
        broken_by: &[&[
            run_ended(true),
            Sighting::Replied {
                actor: "a",
                request: b"w",
            },
        ]],
    },
    Property {
        id: "a_commit_is_all_or_nothing",
        judge: a_commit_is_all_or_nothing,
        broken_by: &[
            &[Sighting::Stored {
                node: 1,
                actor: "a",
                writes: &["w"],
                pairs: &["w", "x"],
            }],
            // An actor whose only commit lost its pair, and then anything showing this machine makes pairs.
            &[
                Sighting::Stored {
                    node: 1,
                    actor: "a",
                    writes: &["w"],
                    pairs: &[],
                },
                Sighting::Stored {
                    node: 1,
                    actor: "b",
                    writes: &["x"],
                    pairs: &["x"],
                },
            ],
        ],
    },
    Property {
        id: "a_restore_holds_every_answered_write",
        judge: a_restore_holds_every_answered_write,
        broken_by: &[&[
            Sighting::Stored {
                node: 1,
                actor: "a",
                writes: &["w"],
                pairs: &["w"],
            },
            run_ended(false),
            Sighting::Replied {
                actor: "a",
                request: b"w",
            },
            Sighting::Restored {
                actor: "a",
                epoch: 2,
                writes: &[],
            },
        ]],
    },
    Property {
        id: "a_restore_holds_only_what_a_commit_made",
        judge: a_restore_holds_only_what_a_commit_made,
        broken_by: &[&[Sighting::Restored {
            actor: "a",
            epoch: 1,
            writes: &["w"],
        }]],
    },
    Property {
        id: "a_failed_run_leaves_nothing",
        judge: a_failed_run_leaves_nothing,
        broken_by: &[&[Sighting::RolledBack {
            node: 1,
            actor: "a",
            left: &["w"],
        }]],
    },
    Property {
        id: "a_message_comes_only_from_a_current_holder",
        judge: a_message_comes_only_from_a_current_holder,
        broken_by: &[&[
            Sighting::Sending {
                from: "a",
                request: b"w",
                to: "b",
                message: b"m",
                writes: &["w"],
            },
            Sighting::Arrived {
                actor: "b",
                message: b"m",
            },
        ]],
    },
    Property {
        id: "a_timer_runs_only_if_a_commit_set_it",
        judge: a_timer_runs_only_if_a_commit_set_it,
        broken_by: &[&[Sighting::TimerRun {
            node: 1,
            actor: "a",
            timer: "t",
            set: false,
        }]],
    },
];

/// The ID of every property on the list.
pub fn registered() -> impl Iterator<Item = &'static str> {
    PROPERTIES.iter().map(|property| property.id)
}

/// Each property's ID, with what it must call broken.
pub(super) fn what_breaks_each() -> impl Iterator<Item = (&'static str, &'static [Sighting<'static>])> {
    PROPERTIES.iter().flat_map(|property| {
        let ways = property.broken_by.iter();
        ways.map(|sightings| (property.id, *sightings))
    })
}

/// Every property judges this sighting on what came before it, and `hear` gets each judgement.
pub(super) fn judge_every_property(shown: &mut Shown, sighting: &Sighting<'_>, mut hear: impl FnMut(&Judged)) {
    for property in &PROPERTIES {
        if let Some(outcome) = (property.judge)(shown, sighting) {
            hear(&Judged {
                property: property.id,
                outcome,
            });
        }
    }
    shown.note(sighting);
}

/// Section 0: an actor has one fenced log holder at a time and its own epoch. So one node's work is
/// visible per actor and epoch, whatever else fails.
fn each_epoch_of_an_actor_has_one_holder(shown: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::Holder { node, actor, epoch } = *sighting else {
        return None;
    };
    let first = shown.holders.get(actor).and_then(|epochs| epochs.get(&epoch));
    Some(match first {
        Some(other) if *other != node => Outcome::Broken(format!(
            "{actor} epoch {epoch} has work on node {other} and on node {node}"
        )),
        _ => Outcome::Held,
    })
}

/// A takeover moves an actor's epoch forward, and nothing moves it back, or a replaced holder could
/// hold the actor again.
fn owner_epoch_never_goes_back(shown: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::OwnerRecord { actor, epoch } = *sighting else {
        return None;
    };
    Some(match shown.owner_epochs.get(actor) {
        Some(last) if *last > epoch => Outcome::Broken(format!("{actor}'s owner record went from {last} to {epoch}")),
        _ => Outcome::Held,
    })
}

/// A holder claims its epoch in the owner record before it works, so no work is ever under an epoch
/// the record has not reached. A replaced holder's work, under an older epoch, is allowed.
fn no_holder_runs_ahead_of_the_owner_record(shown: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::Holder { node, actor, epoch } = *sighting else {
        return None;
    };
    let record = shown.owner_epochs.get(actor);
    Some(if record.is_none_or(|record| *record < epoch) {
        Outcome::Broken(format!(
            "node {node} works {actor} under epoch {epoch}, and its record is at {record:?}"
        ))
    } else {
        Outcome::Held
    })
}

/// A reply leaves only if an ownership check begun after its run finds the holder still owns the actor,
/// so no caller hears from a run only a replaced holder finished.
fn a_reply_comes_only_from_a_current_holder(shown: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::Replied { actor, request } = *sighting else {
        return None;
    };
    Some(
        if shown.current_runs.contains_key(&(actor.to_owned(), request.to_vec())) {
            Outcome::Held
        } else {
            Outcome::Broken(format!(
                "a caller of {actor} got a reply to {:?}, which only a replaced holder finished",
                String::from_utf8_lossy(request)
            ))
        },
    )
}

/// Everything a handler does takes effect together, whatever a disk does to it, so no database ever
/// holds a write without its pair.
///
/// A machine may make no pairs at all, and until some database has held one, writes with no pair can't
/// be told from that. So they wait: the first pair any actor shows calls them broken.
fn a_commit_is_all_or_nothing(shown: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::Stored {
        node,
        actor,
        writes,
        pairs,
    } = *sighting
    else {
        return None;
    };
    if !shown.a_pair_was_seen && pairs.is_empty() {
        return (writes == pairs).then_some(Outcome::Held);
    }
    Some(if writes != pairs {
        Outcome::Broken(half_a_commit(actor, node, writes, pairs))
    } else if let Some(half) = &shown.without_pairs {
        Outcome::Broken(half.clone())
    } else {
        Outcome::Held
    })
}

/// A write a caller had a reply for survives any later takeover.
fn a_restore_holds_every_answered_write(shown: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::Restored { actor, epoch, writes } = *sighting else {
        return None;
    };
    let answered = shown.answered.get(actor)?;
    let mut owed = answered
        .iter()
        .filter(|(_, committed_in)| **committed_in < epoch)
        .peekable();
    owed.peek()?;
    let lost = owed.into_iter().find(|(write, _)| !writes.contains(&write.as_str()));
    Some(lost.map_or(Outcome::Held, |(write, committed_in)| {
        Outcome::Broken(format!(
            "{actor} restored at epoch {epoch} without write {write}, answered in epoch {committed_in}"
        ))
    }))
}

/// A restore gives a whole prefix of what was committed, so it holds nothing that no commit made.
fn a_restore_holds_only_what_a_commit_made(shown: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::Restored { actor, epoch, writes } = *sighting else {
        return None;
    };
    let made = shown.made.get(actor);
    let stray = writes
        .iter()
        .find(|write| made.is_none_or(|made| !made.contains(**write)));
    Some(stray.map_or(Outcome::Held, |write| {
        Outcome::Broken(format!(
            "{actor} restored at epoch {epoch} with write {write}, which no commit made"
        ))
    }))
}

/// Nothing takes effect unless the machine returns Ok, so a failed run's rollback leaves the actor as the
/// run found it.
fn a_failed_run_leaves_nothing(_: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::RolledBack { node, actor, left } = *sighting else {
        return None;
    };
    Some(if left.is_empty() {
        Outcome::Held
    } else {
        Outcome::Broken(format!("{actor} on node {node} shows {left:?}, whose run failed"))
    })
}

/// No send of a record not confirmed leaves a replaced holder. So a message reaches its target only if a
/// holder not replaced finished a run that sent it, or a restore holds what such a run wrote.
fn a_message_comes_only_from_a_current_holder(shown: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::Arrived { actor, message } = *sighting else {
        return None;
    };
    let senders = shown.senders.get(&(actor.to_owned(), message.to_vec()))?;
    let may_leave = |sender: &Sender| {
        let finished = shown
            .current_runs
            .contains_key(&(sender.from.clone(), sender.request.clone()));
        let restored = shown.restored.get(&sender.from);
        finished || restored.is_some_and(|restored| !sender.writes.is_disjoint(restored))
    };
    Some(if senders.iter().any(may_leave) {
        Outcome::Held
    } else {
        Outcome::Broken(format!(
            "a message reached {actor} though no current holder finished a run that sent it and no restore holds its writes: {:?}",
            String::from_utf8_lossy(message)
        ))
    })
}

/// Setting a timer is part of a commit, so a timer no commit set, such as a failed handler's, never runs.
fn a_timer_runs_only_if_a_commit_set_it(_: &Shown, sighting: &Sighting<'_>) -> Option<Outcome> {
    let Sighting::TimerRun {
        node,
        actor,
        timer,
        set,
    } = *sighting
    else {
        return None;
    };
    Some(if set {
        Outcome::Held
    } else {
        Outcome::Broken(format!("{actor} on node {node} ran timer {timer}, which no commit set"))
    })
}
