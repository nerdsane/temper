//! The seed set admission runs a bundle on (S-VERIFY-10): each seed of `temper_check::vacuity::SEED_SET` is one run of
//! the app on this simulator, its nodes holding what the one loader made of the bundle, the seed's workload asking its
//! own action table, and every fault the simulator draws left on. What a run checks is its scenario's: the program
//! `temper-seeds` hands it the checks the quint-apps scenarios hold every loaded app to, so a seed at admission fails
//! where a scenario on that app would. Admission runs that program as it runs its solvers and reads its answer
//! (`temper_check::vacuity::SeedAnswer`), and anyone can run it again on the same bundle, or one seed of it, and get
//! the same lines.

use std::collections::BTreeMap;
use std::fmt::Debug;

use temper_check::vacuity::SeedRun;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{ActionRef, Decision, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_kernel::commit::Serving;
use temper_kernel::served::{HeldBundle, ServedMachine};

use crate::clients::{Asks, Clients, Shape};
use crate::{FaultKind, Options, Scenario, Sim};

/// Transitions in one seed's run, chosen so each fault `FAULTS_TO_REACH` lists lands across the set. On a lamp of four
/// moves, at 3,000 a seed no run's holder crashed (`CrashRestart` 0); at 6,000 it crashed 4 times, with 20 takeovers,
/// 20 messages late and 47 twice, and 46 to 114 commits a seed. At 24,000 the eight took 456 seconds on a workspace at
/// about six times its threads' load, and at 6,000 130 seconds.
pub const STEPS_PER_SEED: usize = 6_000;
/// Ordinary moves between two draws for a fault, so plenty commits between them, as in a scenario's run.
const WORK_BETWEEN_FAULTS: usize = 7;
/// Clients over the app's records, each asking until it hears.
pub const CLIENTS: Shape = Shape {
    clients: 16,
    asks: u64::MAX,
    patience_ms: 5_000,
    first_wait_ms: 50,
    most_wait_ms: 2_000,
};

/// The app a seed runs: what the loader made, with every action also permitted to a person and an agent acting for
/// one, as the explorer reads every move as allowed. Its forbids still win, and who may make a move is the policy
/// sheet's to show.
pub fn every_move_permitted(mut app: App) -> App {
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
    app
}

/// What a node holds of the app under this bundle hash.
pub fn held(app: App, bundle: &str) -> HeldBundle {
    HeldBundle::of(
        app,
        Serving {
            bundle: bundle.to_string(),
            control_position: 0,
        },
    )
}

/// One seed's run of what these clients ask and check, its nodes holding this, with each fault kind's landings.
pub fn run_seed<A: Asks + Debug, C: Scenario>(
    seed: u64,
    bundle: HeldBundle,
    run: &mut Clients<A, C>,
    commits: impl Fn(&C) -> u64,
) -> (SeedRun, BTreeMap<FaultKind, u64>) {
    let options = Options {
        steps: STEPS_PER_SEED,
        work_between_faults: WORK_BETWEEN_FAULTS,
        bundle: Some(bundle),
        ..Options::default()
    };
    let mut sim = match Sim::<ServedMachine>::start(seed, options, run) {
        Ok(sim) => sim,
        Err(failure) => {
            let failed = Some((
                failure.transition as u64,
                format!("it never booted: {}", failure.message),
            ));
            let run = SeedRun {
                seed,
                trace: failure.trace,
                commits: 0,
                failed,
            };
            return (run, BTreeMap::new());
        }
    };
    let ended = sim.run(run).err();
    let landed = sim
        .landed()
        .into_iter()
        .map(|(kind, landings)| (kind, landings.times))
        .collect();
    let (trace, failed) = match ended {
        Some(failure) => (failure.trace, Some((failure.transition as u64, failure.message))),
        None => (sim.trace_hash(), None),
    };
    let ran = SeedRun {
        seed,
        trace,
        commits: commits(&run.checks),
        failed,
    };
    (ran, landed)
}

/// Each fault kind's landings over these runs, every kind named, by the simulator's name.
pub fn landed_over(runs: &[BTreeMap<FaultKind, u64>]) -> Vec<(String, u64)> {
    FaultKind::ALL
        .iter()
        .map(|kind| {
            let times: u64 = runs.iter().filter_map(|landed| landed.get(kind)).sum();
            (format!("{kind:?}"), times)
        })
        .collect()
}
