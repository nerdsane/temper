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
use std::sync::{Mutex, OnceLock};

use temper_ir::encoding::value_to_ir_bytes;
use temper_ir::hash::bundle_hash;
use temper_ir::kinds::App;
use temper_ir::kinds::integration::{Integration, Reach};
use temper_ir::kinds::policy::{ActionRef, AppChange, Decision, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::seed_answer::{SeedModule, SeedRun};
use temper_ir::verdict_record::{Basis, ModuleReviews, THIS_RELEASE, VerdictKey, VerdictRecord};
use temper_kernel::commit::Serving;
use temper_kernel::scope::{AppScope, ScopeHandle};
use temper_kernel::served::{HeldBundle, ServedMachine};
use temper_wasm::NamedArtefact;

use crate::clients::{Asks, Clients, Shape};
use crate::outside::Outside;
use crate::{BundleStore, FaultKind, ModulesOfApp, Options, OutsideWork, Scenario, Sim, runtime_name};

/// What the faults' count calls a step of an outside call that failed by the outside world's seed: a name, a
/// connection or a read, so that the call failed, timed out or came back unknown.
pub const OUTSIDE_STEP_FAILED: &str = "OutsideStepFailed";

/// What the faults' count calls commits applied under the second bundle deployed mid-run through the real control actor
/// and `BundleStore` path (S-EVOLVE-03).
pub const SECOND_VERSION_COMMITS: &str = "SecondVersionCommits";

/// In-process bundle store registry for seed runs, keyed by run store tag and bundle hash, so nodes fetch and decode
/// the mid-run deployed `v2` bundle through production's real `BundleStore` path.
static SEED_STORES: OnceLock<Mutex<SeedStores>> = OnceLock::new();

/// Each run store tag's bundles, by hash.
type SeedStores = BTreeMap<String, BTreeMap<String, Vec<u8>>>;

fn read_seed_bundle(at: &str, _app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Vec<u8>> {
    let map = SEED_STORES.get_or_init(|| Mutex::new(BTreeMap::new()));
    let guard = map.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.get(at)?.get(bundle).cloned()
}

struct StoreGuard(String);

impl Drop for StoreGuard {
    fn drop(&mut self) {
        if let Some(map) = SEED_STORES.get() {
            let mut guard = map.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.remove(&self.0);
        }
    }
}

/// Deterministic 64-hex bundle hash for the mid-run second version of `v1_hash`.
#[must_use]
pub fn second_bundle_hash(v1_hash: &str) -> String {
    let mut input = Vec::from(b"seed-v2:".as_slice());
    input.extend_from_slice(v1_hash.as_bytes());
    bundle_hash(&input)
}

/// Deciding verdict record text admitting `v2_hash` over `v1_hash` under `THIS_RELEASE`, for `ControlRequest::EndAdmission`.
#[must_use]
pub fn seed_verdict_text(v2_hash: &str, v1_hash: &str) -> String {
    let record = VerdictRecord {
        key: VerdictKey {
            bundle: v2_hash.to_string(),
            versions: THIS_RELEASE,
        },
        refused_at: None,
        rules: Vec::new(),
        log_positions: Vec::new(),
        compared_with: Some(v1_hash.to_string()),
        basis: Basis {
            trusted_base: vec!["seed-run".to_string()],
            not_yet_proven: vec!["none".to_string()],
            ..Basis::default()
        },
        sheet: Vec::new(),
        published: Vec::new(),
        stored: None,
        review: ModuleReviews::default(),
        modules: Vec::new(),
    };
    record.deciding().text().unwrap_or_default()
}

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
    for change in [AppChange::Propose, AppChange::Deploy] {
        app.policy.statements.push(Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::ChangesOfApp(change),
            condition: None,
        });
    }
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

/// One seed's run of what these clients ask and check, its nodes holding `v1` and resolving `v2` through a real
/// `BundleStore`, with each fault kind's landings.
pub fn run_seed<A: Asks + Debug, C: Scenario>(
    seed: u64,
    (bundle, modules): (HeldBundle, Vec<ModulesOfApp>),
    second: Option<(&str, &App)>,
    outside: Option<OutsideWork>,
    run: &mut Clients<A, C>,
    commits: impl Fn(&C) -> u64,
) -> (SeedRun, BTreeMap<FaultKind, u64>, u64) {
    let world = outside.as_ref().map(|work| work.world.clone());
    let has_destinations = outside.as_ref().is_some_and(|work| {
        work.integrations
            .iter()
            .any(|integration| matches!(integration, Integration::Destination(_)))
    });
    let faults: Vec<FaultKind> = FaultKind::ALL
        .into_iter()
        .filter(|kind| has_destinations || *kind != FaultKind::DestinationsSlow)
        .collect();
    let mut rates = vec![
        (FaultKind::MessageLost, 60),
        (FaultKind::DiskCorrupted, 40),
        (FaultKind::ListingsFail, 40),
        (FaultKind::RollingUpgrade, 30),
    ];
    if has_destinations {
        rates.push((FaultKind::DestinationsSlow, 40));
    }
    let (_store_guard, store) = match second {
        Some((v2_hash, v2_app)) => {
            let at = format!("seed-{seed}-{}-{v2_hash}", bundle.serving().bundle);
            let stored_v2 = value_to_ir_bytes(v2_app, DepthLeft::of(RECURSION), DepthLeft::of(RECURSION))
                .map(|ir| ir.as_slice().to_vec())
                .unwrap_or_default();
            let mut entries = BTreeMap::new();
            entries.insert(v2_hash.to_string(), stored_v2);
            let map = SEED_STORES.get_or_init(|| Mutex::new(BTreeMap::new()));
            map.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(at.clone(), entries);
            (
                Some(StoreGuard(at.clone())),
                Some(BundleStore {
                    at,
                    read: read_seed_bundle,
                }),
            )
        }
        None => (None, None),
    };
    let options = Options {
        steps: STEPS_PER_SEED,
        work_between_faults: WORK_BETWEEN_FAULTS,
        faults,
        rates,
        bundle: Some(bundle),
        store,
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
pub fn landed_over(
    runs: &[BTreeMap<FaultKind, u64>],
    outside_faults: Option<u64>,
    second_version_commits: u64,
) -> Vec<(String, u64)> {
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
    landed.push((SECOND_VERSION_COMMITS.to_string(), second_version_commits));
    landed
}
