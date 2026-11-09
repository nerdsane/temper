//! One run of one loaded app: the app's text through the one loader, its nodes holding what that returns, the seed's
//! workload and faults, and whatever each scenario then asks of what the run came to.
use temper_check::loader::{BundleFile, generate_marked_part, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::encoding::{from_ir_bytes, value_to_ir_bytes};
use temper_ir::hash::sha256;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{ActionRef, Decision, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::limits::{DESTINATION_DEADLINE_CEILING, DepthLeft, RECURSION};
use temper_kernel::commit::MoveReply;
use temper_kernel::commit::Serving;
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_sim::clients::{Clients, Shape};
use temper_sim::{Failure, NodeView, Options, Request, Sim};

use super::table_workload::{Seen, TableAsks};
use super::watching::Watching;
use crate::Ending;

/// Transitions in a run under faults, of what a scheduled move takes.
pub const STEPS: usize = 24_000;
/// How many ordinary moves come between two draws for a fault, so that plenty commits between them. No kind and no
/// weight of fault changes.
const WORK_BETWEEN_FAULTS: usize = 7;
/// Clients over the app's records, each asking until it hears.
const CLIENTS: Shape = Shape {
    clients: 16,
    asks: u64::MAX,
    patience_ms: 5_000,
    first_wait_ms: 50,
    most_wait_ms: 2_000,
};

/// What a run has to commit for its checks to have looked at plenty, whatever the seed's faults did to it.
pub const COMMITS_IN_A_RUN: u64 = 20;
/// Past the longest lease a seed can draw.
pub const PAST_ANY_LEASE_MS: u64 = 25_000;

/// One app, as its author's file has it.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub path: &'static str,
    pub text: &'static str,
    /// The module sources its spec names, by path and text.
    pub modules: &'static [(&'static str, &'static str)],
    /// Its file leaves its marked part for the authoring tool, which writes it before it proposes the bundle.
    pub leaves_its_marked_part: bool,
    /// Its statements show each form of statement and permit little, so for the moves a run needs, this run's bundle
    /// also permits every action to a person and an agent. Its forbids still win.
    pub permits_every_move: bool,
}

impl Sample {
    /// What the one loader makes of this app, or why it refuses it.
    pub fn loaded(&self) -> Result<App, String> {
        let text = if self.leaves_its_marked_part {
            generate_marked_part(self.text).map_err(|why| format!("the generator refused {}: {why:?}", self.path))?
        } else {
            self.text.to_owned()
        };
        let spec = BundleFile {
            path: self.path.to_owned(),
            text,
        };
        let modules = self.modules.iter().map(|(path, text)| BundleFile {
            path: (*path).to_owned(),
            text: (*text).to_owned(),
        });
        let files: Vec<BundleFile> = std::iter::once(spec).chain(modules).collect();
        let ceilings = Ceilings {
            destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
        };
        let admitted =
            load(&files, &ceilings).map_err(|why| format!("the one loader refused {}: {why:?}", self.path))?;
        let mut app = admitted.ir;
        if self.permits_every_move {
            let every = app.actions.iter().flat_map(|action| {
                [CallerKind::Person, CallerKind::AgentForPerson].map(|who| Statement {
                    decision: Decision::Permit,
                    who: Who::Caller(who),
                    what: What::Moves {
                        record: RecordRef(action.record.clone()),
                        actions: vec![ActionRef(action.name.clone())],
                    },
                    condition: None,
                })
            });
            let every: Vec<Statement> = every.collect();
            app.policy.statements.extend(every);
        }
        Ok(app)
    }

    /// The hash this app is served under, of its text until the kernel computes one (S-EVOLVE-08).
    fn serving(&self) -> Serving {
        let hash = sha256(self.text.as_bytes());
        Serving {
            bundle: hash.0.iter().map(|byte| format!("{byte:02x}")).collect(),
            control_position: 0,
        }
    }

    /// What a node holds of this app.
    pub fn bundle(&self, app: App) -> HeldBundle {
        HeldBundle::of(app, self.serving())
    }
}

/// A run's failure, if it had one, or what the scenario finds in how it ended.
pub fn ended(sim: &Sim<ServedMachine>, failure: Option<Failure>, last: Result<(), String>) -> Ending {
    match (failure, last) {
        (Some(failure), _) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
        (None, Err(why)) => Ending::failed(sim.trace_hash(), why),
        (None, Ok(())) => Ending::passed(sim.trace_hash()),
    }
}

/// What a run's clients and its checks are, as the simulator hears them.
pub type Run = Clients<TableAsks, Watching>;

/// The seed's nodes up, holding this app, with its clients ready.
pub fn started(seed: u64, sample: Sample, steps: usize) -> Result<(Sim<ServedMachine>, Run), Ending> {
    let app = sample.loaded().map_err(|why| Ending::failed(String::new(), why))?;
    let bundle = sample.bundle(app.clone());
    holding(seed, app, bundle, steps)
}

/// The seed's nodes up as a node's program runs one, holding this app, with its clients ready.
pub fn started_as_a_node_runs(seed: u64, sample: Sample, steps: usize) -> Result<(Sim<ServedMachine>, Run), Ending> {
    let app = sample.loaded().map_err(|why| Ending::failed(String::new(), why))?;
    let bundle = sample.bundle(app.clone());
    holding_under(seed, app, bundle, steps, Options::as_a_node_runs())
}

/// The seed's nodes up, holding this of this app, with its clients ready.
fn holding(seed: u64, app: App, bundle: HeldBundle, steps: usize) -> Result<(Sim<ServedMachine>, Run), Ending> {
    holding_under(seed, app, bundle, steps, Options::default())
}

/// The same, run this way.
fn holding_under(
    seed: u64,
    app: App,
    bundle: HeldBundle,
    steps: usize,
    run_as: Options,
) -> Result<(Sim<ServedMachine>, Run), Ending> {
    let options = Options {
        steps,
        work_between_faults: WORK_BETWEEN_FAULTS,
        bundle: Some(bundle),
        ..run_as
    };
    let seen = Seen::default();
    let asks = TableAsks::over(app.clone(), seen.clone());
    let mut run = Clients::new(CLIENTS, asks, Watching::over(app, seen));
    let sim = Sim::<ServedMachine>::start(seed, options, &mut run)
        .map_err(|failure| Ending::failed(failure.trace, failure.message))?;
    Ok((sim, run))
}

/// The seed's run of this app under the seed's faults. The sim comes back whatever happened, unless it never booted.
pub fn under_faults(
    seed: u64,
    sample: Sample,
    steps: usize,
) -> Result<(Sim<ServedMachine>, Run, Option<Failure>), Ending> {
    let (mut sim, mut run) = started(seed, sample, steps)?;
    let failure = sim.run(&mut run).err();
    Ok((sim, run, failure))
}

/// The seed's run of this app under the seed's faults, its nodes holding it as a store does: the IR's one encoder's
/// bytes of what the one loader made, which read back as that same app.
pub fn stored_under_faults(
    seed: u64,
    sample: Sample,
    steps: usize,
) -> Result<(Sim<ServedMachine>, Run, Option<Failure>), Ending> {
    let app = sample.loaded().map_err(|why| Ending::failed(String::new(), why))?;
    let depth = || DepthLeft::of(RECURSION);
    let stored = value_to_ir_bytes(&app, depth(), depth())
        .map_err(|why| Ending::failed(String::new(), format!("the app has no stored form: {why:?}")))?;
    if from_ir_bytes::<App>(stored.as_slice(), depth()).ok().as_ref() != Some(&app) {
        let said = "what the one loader made did not read back from its stored form as itself";
        return Err(Ending::failed(String::new(), said));
    }
    holding_stored_under_faults(seed, sample, steps, stored.as_slice())
}

/// The seed's run of this app under the seed's faults, its nodes holding these bytes of it as a store does.
pub fn holding_stored_under_faults(
    seed: u64,
    sample: Sample,
    steps: usize,
    stored: &[u8],
) -> Result<(Sim<ServedMachine>, Run, Option<Failure>), Ending> {
    let app = sample.loaded().map_err(|why| Ending::failed(String::new(), why))?;
    let bundle = HeldBundle::of_stored(stored, sample.serving());
    let (mut sim, mut run) = holding(seed, app, bundle, steps)?;
    let failure = sim.run(&mut run).err();
    Ok((sim, run, failure))
}

/// A run's script stopped on this.
pub fn stopped(sim: &Sim<ServedMachine>, seed: u64, message: String) -> Failure {
    Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    }
}

/// A script's request, with no faults drawn and no time passing unless the work needs it: it is answered, and the
/// answer comes back.
pub fn ask(sim: &mut Sim<ServedMachine>, run: &mut Run, seed: u64, request: &Request) -> Result<MoveReply, Failure> {
    run.checks.reply = None;
    run.checks.not_answered = None;
    sim.send(1, &request.actor, &request.body, run)?;
    sim.drive(run, |_| true, |_| false)?;
    if run.checks.reply.is_none() && run.checks.not_answered.is_none() {
        let up: Vec<u64> = sim.world().nodes().iter().map(NodeView::id).collect();
        sim.pass(PAST_ANY_LEASE_MS, &up, run)?;
    }
    let Some(reply) = run.checks.reply.take() else {
        let said = run.checks.not_answered.take().unwrap_or_else(|| "nothing".to_owned());
        return Err(stopped(
            sim,
            seed,
            format!("{} was asked and said {said}", request.actor),
        ));
    };
    MoveReply::from_bytes(&reply).map_err(|why| stopped(sim, seed, format!("a reply does not read: {why:?}")))
}

/// What a move a script needs must have come to: it committed, and here is where.
pub fn committed(sim: &Sim<ServedMachine>, seed: u64, what: &str, reply: &MoveReply) -> Result<u64, Failure> {
    match reply {
        MoveReply::Applied { position } => Ok(*position),
        other => Err(stopped(
            sim,
            seed,
            format!("{what} did not commit: it answered {other:?}"),
        )),
    }
}

/// Whether a run did what its checks need something done for: it committed moves, some of them under faults, and the
/// checks looked at each. Says what it came to if not.
pub fn committed_at_least(checks: &Watching, floor: u64) -> Result<(), String> {
    let seen = &checks.seen;
    if seen.commits < floor {
        return Err(format!(
            "the run committed {} moves, and it should have at least {floor}: {} answered as applied, {} as replayed, {} refused, {} not answered {:?}",
            seen.commits,
            seen.answered_applied,
            seen.answered_replayed,
            seen.answered_refused,
            seen.not_answered,
            seen.why_not
        ));
    }
    Ok(())
}
