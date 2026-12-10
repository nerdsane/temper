//! The seed set admission runs a bundle on (S-VERIFY-10): each seed of `temper_ir::seed_answer::seed_set` is one run of
//! the app on this simulator, its nodes holding what the one loader made of the bundle, the seed's workload asking its
//! own action table, and every fault the simulator draws left on. What a run checks is the seed program's: the program
//! `temper-seeds` hands it the checks of `scenarios/suite/seeds/`, which the quint-apps scenarios held every loaded app
//! to until decision 204 (a) retired them. Admission runs that program as it runs its solvers and reads its answer
//! (`temper_ir::seed_answer::SeedAnswer`), and anyone can run it again on the same bundle, or one seed of it, and get
//! the same lines.

use core::net::{IpAddr, Ipv4Addr};
use std::collections::BTreeMap;
use std::fmt::Debug;

use temper_ir::kinds::App;
use temper_ir::kinds::integration::{Integration, Reach};
use temper_ir::kinds::policy::{ActionRef, Decision, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::seed_answer::{SeedModule, SeedRun};
use temper_kernel::commit::Serving;
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_wasm::NamedArtefact;

use crate::clients::{Asks, Clients, Shape};
use crate::outside::Outside;
use crate::{FaultKind, ModulesOfApp, Options, OutsideWork, Scenario, Sim, runtime_name};

/// What the faults' count calls a step of an outside call that failed by the outside world's seed: a name, a
/// connection or a read, so that the call failed, timed out or came back unknown.
pub const OUTSIDE_STEP_FAILED: &str = "OutsideStepFailed";

/// The outside world a seed's run reaches, if its app declares a destination or has a module, whose calls a node's
/// outside work runs: each endpoint's host named to an address of its own, which answers every request with a plain
/// 200, and the world's own faults from the seed left on. A destination reached through a connection service is named
/// nowhere, so a call to it fails as one to a name no resolver knows.
pub fn outside_of(app: &App, seed: u64) -> Option<OutsideWork> {
    let destinations: Vec<&Reach> = app
        .integrations
        .iter()
        .filter_map(|authorizer| match authorizer {
            Integration::Destination(destination) => Some(&destination.reach),
            Integration::Route(_) | Integration::KeyHandle(_) | Integration::Mark(_) => None,
        })
        .collect();
    if destinations.is_empty() && app.module_contracts.is_empty() {
        return None;
    }
    let world = Outside::new(seed);
    let mut hosts: Vec<&str> = Vec::new();
    for reach in destinations {
        if let Reach::Endpoint(endpoint) = reach {
            let host = endpoint.host.as_str();
            if !hosts.contains(&host) {
                hosts.push(host);
                let last = u8::try_from(hosts.len()).unwrap_or(u8::MAX);
                world.name(host, vec![vec![IpAddr::V4(Ipv4Addr::new(203, 0, 113, last))]]);
            }
        }
    }
    Some(OutsideWork {
        world,
        integrations: app.integrations.clone(),
    })
}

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

/// What a seed's nodes find of the app's modules: for an app with modules, what admission compiled of each, as its
/// verdict names it, which each node loads through production's `AppModules::load` and refuses the app over if they are
/// not what its contracts take. An app with modules and nothing compiled of them is one no node serves.
pub fn modules_of(app: &App, compiled: &[SeedModule]) -> Vec<ModulesOfApp> {
    if app.module_contracts.is_empty() {
        return vec![];
    }
    let artefacts = compiled.iter().map(|one| NamedArtefact {
        module: one.module.clone(),
        named: one.named.0,
        bytes: one.bytes.clone(),
    });
    vec![ModulesOfApp {
        of: runtime_name("the-one-app"),
        app: app.clone(),
        artefacts: artefacts.collect(),
    }]
}

/// One seed's run of what these clients ask and check, its nodes holding this and these modules, with each fault kind's
/// landings.
pub fn run_seed<A: Asks + Debug, C: Scenario>(
    seed: u64,
    (bundle, modules): (HeldBundle, Vec<ModulesOfApp>),
    outside: Option<OutsideWork>,
    run: &mut Clients<A, C>,
    commits: impl Fn(&C) -> u64,
) -> (SeedRun, BTreeMap<FaultKind, u64>, u64) {
    let world = outside.as_ref().map(|work| work.world.clone());
    let options = Options {
        steps: STEPS_PER_SEED,
        work_between_faults: WORK_BETWEEN_FAULTS,
        bundle: Some(bundle),
        modules,
        outside,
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
                module_calls: 0,
                takeovers: 0,
                failed,
            };
            return (run, BTreeMap::new(), 0);
        }
    };
    let ended = sim.run(run).err();
    let landed: BTreeMap<FaultKind, u64> = sim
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
        module_calls: sim.module_calls_of("the-one-app"),
        takeovers: landed.get(&FaultKind::Takeover).copied().unwrap_or(0),
        failed,
    };
    let outside_faults = world.map_or(0, |world| world.faults());
    (ran, landed, outside_faults)
}

/// Each fault kind's landings over these runs, every kind named, by the simulator's name.
pub fn landed_over(runs: &[BTreeMap<FaultKind, u64>], outside_faults: Option<u64>) -> Vec<(String, u64)> {
    let mut landed: Vec<(String, u64)> = FaultKind::ALL
        .iter()
        .map(|kind| {
            let times: u64 = runs.iter().filter_map(|landed| landed.get(kind)).sum();
            (format!("{kind:?}"), times)
        })
        .collect();
    if let Some(faults) = outside_faults {
        landed.push((OUTSIDE_STEP_FAILED.to_string(), faults));
    }
    landed
}
