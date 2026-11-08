//! Every kernel property that whole-system DST checks, each written once.
//!
//! A property is a judge: a pure function of what the system under test has shown so far and what
//! it shows now, in plain values, so that it reads the same under either backend. It says nothing
//! of a sighting it has no view on. To add one, write its function and put it on [`PROPERTIES`].

use std::collections::BTreeMap;

/// One thing the system under test shows, in plain values no rig owns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sighting<'a> {
    /// A node did work for an actor as its holder under this epoch.
    Holder { node: u64, actor: &'a str, epoch: u64 },
    /// The actor's owner record names this epoch. A rig shows this before the work of a holder.
    OwnerRecord { actor: &'a str, epoch: u64 },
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
        }
    }
}

struct Property {
    id: &'static str,
    judge: fn(&Shown, &Sighting<'_>) -> Option<Outcome>,
}

/// The registry. A property not on it does not exist, for any backend.
const PROPERTIES: [Property; 3] = [
    Property {
        id: "each_epoch_of_an_actor_has_one_holder",
        judge: each_epoch_of_an_actor_has_one_holder,
    },
    Property {
        id: "owner_epoch_never_goes_back",
        judge: owner_epoch_never_goes_back,
    },
    Property {
        id: "no_holder_runs_ahead_of_the_owner_record",
        judge: no_holder_runs_ahead_of_the_owner_record,
    },
];

/// The ID of every property on the list.
pub fn registered() -> impl Iterator<Item = &'static str> {
    PROPERTIES.iter().map(|property| property.id)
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
    let record = shown.owner_epochs.get(actor).copied().unwrap_or(0);
    Some(if epoch > record {
        Outcome::Broken(format!(
            "node {node} works {actor} under epoch {epoch}, and its record is at {record}"
        ))
    } else {
        Outcome::Held
    })
}
