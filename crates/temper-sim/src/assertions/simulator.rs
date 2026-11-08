//! v2's simulator as a backend: the only one whose outcomes can fail a run, and so gate a change.
//!
//! What a simulated run shows comes from what the harness already reads of it. A machine shows what its
//! commits did by the keys it writes: `row/<id>` and `pair/<id>` for a write made of two rows. One that
//! writes neither shows nothing of them.
use std::collections::{BTreeMap, BTreeSet};

use super::sealed::Sealed;
use super::{Backend, Judged, Library, Outcome, Sighting};
use crate::{Event, NodeView, World};

const WRITES: &[u8] = b"row/";
const PAIRS: &[u8] = b"pair/";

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
/// failure, as any other check does. A scenario's own check speaks first, so what it says of a
/// transition stays what that transition fails on.
impl Library<Simulator> {
    pub(crate) fn hear_event(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        show_event(self, event, world);
        self.backend().verdict()
    }
    pub(crate) fn hear_world(&mut self, world: &World<'_>) -> Result<(), String> {
        show_world(self, world);
        self.backend().verdict()
    }
}

/// What an event of a simulated run shows: a holder's work after the record that allowed it, and what
/// a run or a restore left after that.
pub(super) fn show_event<B: Backend>(library: &mut Library<B>, event: &Event, world: &World<'_>) {
    match event {
        Event::Started { node, actor, epoch, .. } => show_holder(library, *node, actor, *epoch, world),
        Event::Finished {
            node,
            actor,
            epoch,
            body,
            replaced,
        } => {
            show_holder(library, *node, actor, *epoch, world);
            show_stored(library, *node, actor, world);
            if let Some(request) = body {
                library.see(&Sighting::RunEnded {
                    node: *node,
                    actor,
                    epoch: *epoch,
                    request,
                    replaced: *replaced,
                });
            }
        }
        Event::Restored { node, actor, epoch, .. } => {
            show_holder(library, *node, actor, *epoch, world);
            if let Some(writes) = show_stored(library, *node, actor, world) {
                library.see(&Sighting::Restored {
                    actor,
                    epoch: *epoch,
                    writes: &words(&writes),
                });
            }
        }
        Event::Answered { actor, body, .. } => library.see(&Sighting::Replied { actor, request: body }),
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

/// What the node's database holds for the actor now, and its writes, if it can be read now.
fn show_stored<B: Backend>(library: &mut Library<B>, node: u64, actor: &str, world: &World<'_>) -> Option<Vec<String>> {
    let view = world.nodes().into_iter().find(|view| view.id() == node)?;
    let writes = rest_of_keys(&view, actor, WRITES)?;
    let pairs = rest_of_keys(&view, actor, PAIRS)?;
    library.see(&Sighting::Stored {
        node,
        actor,
        writes: &words(&writes),
        pairs: &words(&pairs),
    });
    Some(writes)
}

/// What follows the prefix in each key under it, or nothing if the database can't be read now.
fn rest_of_keys(view: &NodeView<'_>, actor: &str, prefix: &[u8]) -> Option<Vec<String>> {
    let rows = view.rows(actor, prefix).ok()??;
    let rest = rows
        .iter()
        .map(|(key, _)| String::from_utf8_lossy(&key[prefix.len()..]).into_owned());
    Some(rest.collect())
}

fn words(strings: &[String]) -> Vec<&str> {
    strings.iter().map(String::as_str).collect()
}
