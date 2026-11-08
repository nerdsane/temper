//! v2's simulator as a backend: the only one whose outcomes can fail a run, and so gate a change.
use std::collections::{BTreeMap, BTreeSet};

use super::sealed::Sealed;
use super::{Backend, Judged, Library, Outcome, Sighting};
use crate::{Event, NodeView, Request, Scenario, Schedule, World};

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
    fn verdict(&self) -> Result<(), String> {
        self.first_broken.as_ref().map_or(Ok(()), |broken| Err(broken.clone()))
    }
}

impl Sealed for Simulator {}
impl Backend for Simulator {
    /// A simulated run is up once `Sim::start` returns, and nothing outside it waits to hear.
    fn rig_ready(&mut self) {}
    fn assert(&mut self, judged: &Judged) {
        *self.evaluated.entry(judged.property()).or_default() += 1;
        if let (None, Outcome::Broken(why)) = (&self.first_broken, judged.outcome()) {
            self.first_broken = Some(format!("{} is broken: {why}", judged.property()));
        }
    }
}

/// A scenario with the whole library run on every transition. A broken property ends the run as a
/// failure, as any other check of the scenario's does.
#[derive(Debug)]
pub struct Asserted<S> {
    scenario: S,
    library: Library<Simulator>,
}

impl<S> Asserted<S> {
    /// For a run whose `Sim::start` has returned, or is about to: its setting up is checked by no one.
    pub fn new(scenario: S) -> Self {
        Self {
            scenario,
            library: Library::ready(Simulator::default()),
        }
    }
    #[must_use]
    pub const fn scenario(&self) -> &S {
        &self.scenario
    }
    #[must_use]
    pub const fn simulator(&self) -> &Simulator {
        self.library.backend()
    }
    /// Shows the library something the run itself did not.
    pub(super) fn show(&mut self, sighting: &Sighting<'_>) {
        self.library.see(sighting);
    }
}

impl<S: Scenario> Scenario for Asserted<S> {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.scenario.next_request(rng)
    }
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        self.scenario.heard(event, world)?;
        show_event(&mut self.library, event, world);
        self.library.backend().verdict()
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        self.scenario.in_node(node)
    }
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        self.scenario.across_nodes(world)?;
        show_world(&mut self.library, world);
        self.library.backend().verdict()
    }
    fn done(&self, world: &World<'_>) -> bool {
        self.scenario.done(world)
    }
    fn begin_install(&mut self, rng: &mut Schedule) -> Option<Request> {
        self.scenario.begin_install(rng)
    }
    fn installing(&self, world: &World<'_>) -> bool {
        self.scenario.installing(world)
    }
}

/// What an event of a simulated run shows: its holder's work, after the record that allowed it.
pub(super) fn show_event<B: Backend>(library: &mut Library<B>, event: &Event, world: &World<'_>) {
    let (Event::Started { node, actor, epoch, .. }
    | Event::Finished { node, actor, epoch, .. }
    | Event::Restored { node, actor, epoch, .. }) = event
    else {
        return;
    };
    show_owner_record(library, actor, world);
    library.see(&Sighting::Holder {
        node: *node,
        actor,
        epoch: *epoch,
    });
}

/// What a moment of a simulated run shows: the owner record of every actor a node has a place for.
pub(super) fn show_world<B: Backend>(library: &mut Library<B>, world: &World<'_>) {
    let actors: BTreeSet<String> = world.nodes().iter().flat_map(NodeView::actors).collect();
    for actor in &actors {
        show_owner_record(library, actor, world);
    }
}

fn show_owner_record<B: Backend>(library: &mut Library<B>, actor: &str, world: &World<'_>) {
    if let Some(epoch) = world.owner_epoch(actor) {
        library.see(&Sighting::OwnerRecord { actor, epoch });
    }
}
