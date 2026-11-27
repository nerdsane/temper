//! v2's simulator as a backend: the only one whose outcomes can fail a run, and so stop a change.
//!
//! What a simulated run shows comes from what the harness already reads of it: what a run wrote and sent
//! from its commit, and what a restore gave from the restore, each read as it happens. A machine shows what its
//! commits did by the keys it writes: `row/<id>` and `pair/<id>` for a write made of two rows, and the
//! kernel's own `commit/<position>` for a write that is one whole row: there, a row that reads as the
//! commit at its own position is its own pair. One that writes none of these shows nothing of them.
use std::collections::{BTreeMap, BTreeSet};

use temper_kernel::Row;
use temper_kernel::commit::CommitRecord;
use temper_kernel::commit::index::entries_of;
use temper_kernel::log::{LOG_PREFIX, log_key};
use temperd_execution::READ_POINTER;

use super::sealed::Sealed;
use super::{Backend, Judged, Library, Outcome, Sighting};
use crate::{Event, NodeView, World};

const WRITES: &[u8] = b"row/";
const PAIRS: &[u8] = b"pair/";
/// What every key of a record actor's checkpoint row starts with, its position following as a log key's does
/// (S-LOG-10): the kernel's `read_models::CHECKPOINT_PREFIX`, spelled here so the library holds on a tree whose kernel
/// keeps no checkpoint yet. Added for t-v2-actor-db-cap.
const CHECKPOINTS: &[u8] = b"checkpoint/";

/// Counts what each property was evaluated on, and keeps the first one broken.
#[derive(Debug, Default)]
pub struct Simulator {
    evaluated: BTreeMap<&'static str, u64>,
    first_broken: Option<String>,
}

impl Simulator {
    /// How many judgements each property has given so far.
    #[must_use]
    pub const fn evaluated(&self) -> &BTreeMap<&'static str, u64> {
        &self.evaluated
    }
    /// What a run makes of what it has heard: a broken property fails it.
    pub(super) fn verdict(&self) -> Result<(), String> {
        self.first_broken.as_ref().map_or(Ok(()), |broken| Err(broken.clone()))
    }
}

impl Sealed for Simulator {}
impl Backend for Simulator {
    /// Nothing outside a simulated run waits to hear it is up, and the library judges it from its first step.
    fn rig_ready(&mut self) {}
    fn assert(&mut self, judged: &Judged) {
        *self.evaluated.entry(judged.property()).or_default() += 1;
        if let (None, Outcome::Broken(why)) = (&self.first_broken, judged.outcome()) {
            self.first_broken = Some(format!("{} is broken: {why}", judged.property()));
        }
    }
}

/// What every run of the simulator does, whatever its scenario. A broken property ends the run as a
/// failure, as any other check does, and it speaks before a scenario's own check of that transition.
impl Library<Simulator> {
    pub(crate) fn hear_event(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        show_event(self, event, world);
        self.backend().verdict()
    }
    pub(crate) fn hear_world(&mut self, world: &World<'_>) -> Result<(), String> {
        show_world(self, world);
        self.backend().verdict()
    }
    /// What a stored bucket's database held for this actor before any node booted.
    pub(crate) fn hear_preloaded(&mut self, actor: &str, rows: &[Row]) -> Result<(), String> {
        let writes = write_names(rows.iter().map(|(key, _)| key));
        self.see(&Sighting::Preloaded {
            actor,
            writes: &words(&writes),
        });
        self.backend().verdict()
    }
}

/// What an event of a simulated run shows: a holder's work after the record that allowed it, and what
/// a run or a restore left after that.
pub(super) fn show_event<B: Backend>(library: &mut Library<B>, event: &Event, world: &World<'_>) {
    match event {
        Event::Called { actor, body } => library.see(&Sighting::Called { actor, request: body }),
        Event::Started {
            node,
            actor,
            epoch,
            body,
        } => {
            show_holder(library, *node, actor, *epoch, world);
            // A start hook's read of the app's pointer is the host's own, and no machine hears it.
            if body != READ_POINTER {
                library.see(&Sighting::Arrived { actor, message: body });
            }
        }
        Event::Committing {
            node,
            actor,
            request,
            rows,
            made,
            sends,
        } => {
            // What can't be read shows no writes, and what the run sends still goes with its commit.
            let writes = rows
                .as_ref()
                .map_or_else(Vec::new, |rows| show_stored(library, *node, actor, rows));
            let sends: Vec<(&str, &[u8])> = sends.iter().map(|(to, body)| (to.as_str(), body.as_slice())).collect();
            let kept_from = rows.as_ref().and_then(|rows| checkpoint_named(rows, made));
            library.see(&Sighting::Committing {
                node: *node,
                actor,
                request: request.as_deref(),
                writes: &words(&writes),
                made: &words(&write_names(made)),
                sends: &sends,
                kept_from: kept_from.as_deref(),
            });
        }
        // A rollback whose database did not read, a changed disk's among them (its copy reads back nothing it never
        // wrote: DST-FINDINGS 6), left what can't be told.
        Event::RolledBack {
            node,
            actor,
            left: Some(left),
        } => library.see(&Sighting::RolledBack {
            node: *node,
            actor,
            left: &words(left),
        }),
        Event::Finished {
            node,
            actor,
            epoch,
            body,
            replaced,
        } => {
            show_holder(library, *node, actor, *epoch, world);
            library.see(&Sighting::RunEnded {
                node: *node,
                actor,
                epoch: *epoch,
                request: body.as_deref(),
                replaced: *replaced,
            });
        }
        Event::Released {
            node,
            actor,
            epoch,
            requests,
            found_own,
        } => {
            let requests: Vec<&[u8]> = requests.iter().map(Vec::as_slice).collect();
            library.see(&Sighting::Released {
                node: *node,
                actor,
                epoch: *epoch,
                requests: &requests,
                found_own: *found_own,
            });
        }
        Event::Restored {
            node,
            actor,
            epoch,
            rows,
        } => {
            show_holder(library, *node, actor, *epoch, world);
            let writes = show_stored(library, *node, actor, rows);
            library.see(&Sighting::Restored {
                node: *node,
                actor,
                epoch: *epoch,
                writes: &words(&writes),
            });
        }
        // A caller names an actor of the run's own tenant and app as it likes, bare or in full, and what its holder does
        // is told under the bare name (`scenario_name`), so a reply is seen under that name too (DST-FINDINGS 178).
        Event::Answered { actor, body, .. } => library.see(&Sighting::Replied {
            actor: &crate::scenario_name(&crate::runtime_name(actor)),
            request: body,
        }),
        Event::TimerStarted {
            node,
            actor,
            timer,
            set,
        } => library.see(&Sighting::TimerRun {
            node: *node,
            actor,
            timer,
            set: *set,
        }),
        _ => {}
    }
}

/// What a moment of a simulated run shows: the owner record of every actor a node has a place for.
pub(super) fn show_world<B: Backend>(library: &mut Library<B>, world: &World<'_>) {
    let actors: BTreeSet<String> = world.nodes().iter().flat_map(NodeView::actors).collect();
    for actor in &actors {
        show_owner_record(library, actor, world);
    }
}

fn show_holder<B: Backend>(library: &mut Library<B>, node: u64, actor: &str, epoch: u64, world: &World<'_>) {
    show_owner_record(library, actor, world);
    library.see(&Sighting::Holder { node, actor, epoch });
}

fn show_owner_record<B: Backend>(library: &mut Library<B>, actor: &str, world: &World<'_>) {
    if let Some(epoch) = world.owner_epoch(actor) {
        library.see(&Sighting::OwnerRecord { actor, epoch });
    }
}

/// What these rows of a node's database show of the actor, and its writes: the writes and the pairs its rows make, on
/// every node. A read of a disk a fault changed where it lay is held to what the node's process wrote there
/// (`temperd_storage::written`), so the rows it reads are rows that were written.
fn show_stored<B: Backend>(library: &mut Library<B>, node: u64, actor: &str, rows: &[Row]) -> Vec<String> {
    let writes = write_names(rows.iter().map(|(key, _)| key));
    let pairs = pair_names(rows);
    library.see(&Sighting::Stored {
        node,
        actor,
        writes: &words(&writes),
        pairs: &words(&pairs),
    });
    writes
}

/// The write this run's commit keeps its actor's log from, if it keeps one, so its log's writes before it may be taken
/// out (S-LOG-10): the latest checkpoint an index's commit row names, which holds the whole view; or the commit of any
/// other actor that made a checkpoint row beside its log at its own position P, `checkpoint/P` with `commit/P`, which
/// holds the whole fold to there (t-v2-actor-db-cap: record actors keep the index's checkpoint and trim rule). Any
/// other commit keeps none.
fn checkpoint_named(rows: &[Row], made: &[Vec<u8>]) -> Option<String> {
    let at_its_own = |key: &Vec<u8>| {
        let position = key.strip_prefix(CHECKPOINTS)?;
        let commit = [LOG_PREFIX, position].concat();
        made.contains(&commit).then_some(commit)
    };
    if let Some(commit) = made.iter().find_map(at_its_own) {
        return write_names([&commit]).pop();
    }
    let (_, row) = rows
        .iter()
        .find(|(key, _)| key.starts_with(LOG_PREFIX) && made.contains(key))?;
    let checkpoint = entries_of(&CommitRecord::from_row(row).ok()?).1?;
    write_names([&log_key(checkpoint)]).pop()
}

/// The name of the write each of these keys is, if it is one: what follows `row/`, or a commit row's key.
fn write_names<'k>(keys: impl IntoIterator<Item = &'k Vec<u8>>) -> Vec<String> {
    let name = |key: &'k Vec<u8>| {
        let of_a_commit = key.starts_with(LOG_PREFIX).then_some(key.as_slice());
        let name = key.strip_prefix(WRITES).or(of_a_commit)?;
        Some(String::from_utf8_lossy(name).into_owned())
    };
    keys.into_iter().filter_map(name).collect()
}

/// The name of each write's pair among these rows: what follows `pair/`, or a commit row's key if the row
/// reads whole as the commit at that position. In the order `write_names` gives a write's.
fn pair_names(rows: &[Row]) -> Vec<String> {
    let name = |(key, value): &Row| {
        if key.starts_with(LOG_PREFIX) {
            let whole = CommitRecord::from_row(value).is_ok_and(|commit| log_key(commit.position) == *key);
            return whole.then(|| String::from_utf8_lossy(key).into_owned());
        }
        Some(String::from_utf8_lossy(key.strip_prefix(PAIRS)?).into_owned())
    };
    rows.iter().filter_map(name).collect()
}

fn words(strings: &[String]) -> Vec<&str> {
    strings.iter().map(String::as_str).collect()
}
