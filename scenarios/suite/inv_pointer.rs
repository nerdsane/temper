//! A deploy flips the app's one pointer, from the parent it was admitted against (S-EVOLVE-03): read from each app's
//! control actor's log as each node serves it, the only place a deploy is.
//!
//! Each pointer the log holds names a bundle and the parent it flipped from. A log holds them in order, so:
//! - each pointer after the first flips from the bundle the one before it named: the parent is the head it replaced,
//!   and two proposals made from one base can't both commit, as the second would flip from a head that is gone;
//! - no two pointers flip from one parent;
//! - each pointer is one deploy's: a commit writes at most one, and no two commits under one key write one, so a
//!   deploy asked again under its key flips nothing again;
//! - each pointer's bundle and parent are those of a proposal earlier in the log whose admission ended admitted: a
//!   deploy flips from no parent its bundle wasn't admitted against. That is also S-VERIFY-02's "the serving pointer
//!   moves only to an admitted hash", as far as the control log shows it; this holds none of S-VERIFY-02's other
//!   parts (the commits an actor makes under the hash the pointer named, and the positions messages run at).
//!
//! It reads each control log once a transition changed it (`Unread::look_at`), and every one at the run's end; a log
//! only grows, so each read judges the whole log, which a control actor keeps small. The storm deploys each app's
//! bundle through a node's front, so a storm whose end found no pointer judged nothing and fails. The seed's report
//! says how many pointers it judged.
//! check = "a_storm_holds_every_invariant"
//! invariant = "a_deploy_flips_from_its_parent"
//! covers = ["S-EVOLVE-03", "S-VERIFY-02"] owner = "kernel-a"
//! route = "dst"
//!
//! It is declared on the installs storm too, whose subject is the install path asked under the seed's faults, deploys
//! asked again under their keys among them; v2-dst-claims's plant
//! (plants/S-EVOLVE-03/a-deploy-under-faults-records-its-own-bundle-as-its-parent) is filed against it there.
//! check = "installs_hold_through_a_storm"
//! invariant = "a_deploy_flips_from_its_parent"
//! covers = ["S-EVOLVE-03"] owner = "kernel-a"
//! route = "dst"
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use temper_ir::values::Value;
use temper_kernel::commit::{CommitKey, CommitRecord};
use temper_kernel::control::CONTROL_ACTOR;
use temper_kernel::scope::{RunningScope, mint_running};

use super::invariant::{Broken, Invariant, Observed, Seen, Sees, Snapshot, SpecId};
use super::unread::Unread;

/// The records a control log's deploys and proposals are written as, and the fields this reads of them: what
/// `temper_kernel::facts::Fact::parts` writes for `Pointer`, `Proposal` and `AdmissionEnded`.
const POINTER: &str = "Pointer";
const PROPOSAL: &str = "Proposal";
const BUNDLE: &str = "bundle";
const PARENT: &str = "parent";
const ADMITTED: &str = "admitted";

#[derive(Debug, Default)]
pub struct ADeployFlipsFromItsParent {
    unread: Unread,
    /// The most pointers one look judged in all, the report's count.
    judged: Cell<u64>,
    /// The pointers of each node's log of each control actor at the last look, so the end can say whether any was seen.
    seen: RefCell<BTreeMap<(u64, String), u64>>,
}

/// One pointer of a control log: the position of its commit, its bundle and its parent.
struct Flip<'a> {
    position: u64,
    bundle: &'a str,
    parent: &'a str,
    key: &'a CommitKey,
}

fn text<'a>(fields: &'a BTreeMap<temper_ir::values::Name, Value>, field: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(name, _)| name.as_str() == field)
        .and_then(|(_, value)| match value {
            Value::Text(text) => Some(text.as_str()),
            _ => None,
        })
}

fn admitted(fields: &BTreeMap<temper_ir::values::Name, Value>) -> bool {
    fields
        .iter()
        .any(|(name, value)| name.as_str() == ADMITTED && matches!(value, Value::Bool(true)))
}

/// Judges one control log, whole, and says how many pointers it holds.
fn judge(node: u64, actor: &str, log: &[CommitRecord]) -> Result<u64, String> {
    let at = |position: u64| format!("{actor} on node {node}, at position {position}");
    // Each proposal by its id, the position it was made at: its bundle and parent, and whether its admission ended
    // admitted, each as far as the log has come.
    let mut proposed: BTreeMap<String, (String, String, u64)> = BTreeMap::new();
    let mut ended_admitted: BTreeSet<String> = BTreeSet::new();
    let mut flips: Vec<Flip<'_>> = vec![];
    for commit in log {
        let mut pointers = 0;
        for written in &commit.written {
            match written.record.as_str() {
                PROPOSAL => {
                    let id = written.id.to_string();
                    if let (Some(bundle), Some(parent)) = (text(&written.fields, BUNDLE), text(&written.fields, PARENT))
                    {
                        proposed.insert(id.clone(), (bundle.to_owned(), parent.to_owned(), commit.position));
                    }
                    if admitted(&written.fields) {
                        ended_admitted.insert(id);
                    }
                }
                POINTER => {
                    pointers += 1;
                    let (Some(bundle), Some(parent)) = (text(&written.fields, BUNDLE), text(&written.fields, PARENT))
                    else {
                        return Err(format!(
                            "{}: a pointer names no bundle or no parent",
                            at(commit.position)
                        ));
                    };
                    // Admitted against this parent before this flip: a proposal of this bundle from this parent whose
                    // admission ended admitted, both before the flip's commit.
                    let against = proposed
                        .iter()
                        .any(|(id, (proposed_bundle, proposed_parent, made_at))| {
                            proposed_bundle == bundle
                                && proposed_parent == parent
                                && *made_at < commit.position
                                && ended_admitted.contains(id)
                        });
                    if !against {
                        return Err(format!(
                            "{}: the pointer flipped to {bundle} from {parent:?}, and no proposal before it of that \
                             bundle from that parent was admitted",
                            at(commit.position)
                        ));
                    }
                    flips.push(Flip {
                        position: commit.position,
                        bundle,
                        parent,
                        key: &commit.key,
                    });
                }
                _ => {}
            }
        }
        if pointers > 1 {
            return Err(format!(
                "{}: one commit flipped the pointer {pointers} times",
                at(commit.position)
            ));
        }
    }
    let mut parents: BTreeMap<&str, u64> = BTreeMap::new();
    let mut keys: BTreeMap<&CommitKey, u64> = BTreeMap::new();
    for (index, flip) in flips.iter().enumerate() {
        if let Some(earlier) = parents.insert(flip.parent, flip.position) {
            return Err(format!(
                "{}: a second pointer flipped from {:?}, as the one at {earlier} did: two deploys from one base both \
                 committed",
                at(flip.position),
                flip.parent
            ));
        }
        if let Some(earlier) = keys.insert(flip.key, flip.position) {
            return Err(format!(
                "{}: the pointer flipped again under the key the one at {earlier} committed under: one deploy flipped \
                 it twice",
                at(flip.position)
            ));
        }
        if let Some(before) = index.checked_sub(1).and_then(|before| flips.get(before))
            && flip.parent != before.bundle
        {
            return Err(format!(
                "{}: the pointer flipped from {:?}, but the head was {} (flipped at {}): a deploy flipped from a \
                 parent that was no longer the head",
                at(flip.position),
                flip.parent,
                before.bundle,
                before.position
            ));
        }
    }
    Ok(u64::try_from(flips.len()).unwrap_or(u64::MAX))
}

fn is_a_control_actor(actor: &str) -> bool {
    matches!(mint_running(actor), Ok(RunningScope::Actor(control)) if control.scope().actor().as_str() == CONTROL_ACTOR)
}

impl ADeployFlipsFromItsParent {
    fn broken(&self, what: String) -> Broken {
        Broken {
            invariant: self.name(),
            what,
        }
    }

    /// One look: the control logs this transition changed, or, at the run's end (`new` none), every one a node has a
    /// place for, each judged whole.
    fn look(&self, new: Option<&Seen<'_>>, seen: &dyn Sees) -> Result<(), Broken> {
        let no_look = |_| None;
        let read = match new {
            Some(new) => self.unread.look_at(new, seen, no_look),
            None => self.unread.look(seen, no_look),
        }
        .map_err(|why| self.broken(why))?;
        let mut kept = self
            .seen
            .try_borrow_mut()
            .map_err(|_| self.broken("this check's state is already in use by another look".to_owned()))?;
        for (node, actor, rows) in read {
            if !is_a_control_actor(&actor) {
                continue;
            }
            let (log, failed) = seen.commits_of(node, &actor, &rows);
            if let Some((at, why)) = failed {
                return Err(self.broken(format!("{actor} on node {node}: row {at} does not decode: {why:?}")));
            }
            let pointers = judge(node, &actor, &log).map_err(|why| self.broken(why))?;
            kept.insert((node, actor), pointers);
        }
        self.judged.set(self.judged.get().max(kept.values().sum()));
        Ok(())
    }
}

impl Invariant for ADeployFlipsFromItsParent {
    fn name(&self) -> &'static str {
        "a_deploy_flips_from_its_parent"
    }
    fn covers(&self) -> &'static [SpecId] {
        &["S-EVOLVE-03", "S-VERIFY-02"]
    }
    fn saw(&self, new: &Seen<'_>, now: &Observed<'_>) -> Result<(), Broken> {
        self.look(Some(new), now)
    }
    fn check(&self, _seen: &Observed<'_>) -> Result<(), Broken> {
        Ok(())
    }
    fn at_the_end(&self, seen: &Snapshot) -> Result<(), Broken> {
        self.look(None, seen)?;
        self.unread.none_left().map_err(|why| self.broken(why))?;
        if self.judged.get() == 0 {
            return Err(
                self.broken("no control log any node served held a pointer, so no deploy was judged".to_owned())
            );
        }
        Ok(())
    }
    fn judged(&self) -> Vec<(&'static str, u64)> {
        vec![("pointers judged in the control logs", self.judged.get())]
    }
}
