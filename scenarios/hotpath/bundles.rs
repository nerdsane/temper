//! A node loads each stored bundle of an app once per life (finding 286, P0, S-EVOLVE-03).
//!
//! Under `--stores`, a bundle's store is written once and never changes. Before finding 286's P0 fix,
//! `Given::table_of` (`BundleStore::read`) had no cache, `AdmissionStores` re-parsed the verdict and
//! re-decoded the IR on every API request, and every actor start and door check rebuilt `CedarDoor`
//! from scratch.
//!
//! This scenario boots a five-node cluster under the seed's faults with a `BundleStore` whose `read` counts
//! calls through the real seam, deploys the counter bundle, creates several records, runs warm moves and warm
//! reads on an existing record, and holds the run to:
//! - every cold create, warm move, and warm read ran (non-vacuity);
//! - `BundleStore::read` was called at most once per node life across the run (strict `reads <= lives`).
//!
//! check = "a_stored_bundle_loads_once_per_life"
//! covers = ["S-EVOLVE-03"]
//! route = "dst"

use std::cell::RefCell;
use std::collections::BTreeMap;

use temper_ir::kinds::principal::CallerKind;
use temper_ir::values::{Name, OpaqueId};
use temper_ir::verdict_record::VerdictRecord;
use temper_kernel::commit::MoveReply;
use temper_kernel::control::{AdmissionOutcome, ControlReply, ControlRequest};
use temper_kernel::outcome::{CallEnded, FailureCode, ReadOutcome, ReadRequest, read_outcome};
use temper_kernel::platform::PlatformMachine;
use temper_kernel::scope::{AppScope, ScopeHandle};
use temper_sim::{BundleStore, Event, Failure, Options, Scenario, Sim, World};

use crate::Ending;
use crate::suite::apps::{self, Place};

/// The nodes of the cluster.
const NODES: [u64; 5] = [1, 2, 3, 4, 5];
/// Candidate distinct counter records tried so multiple cold activations and door checks run under one bundle.
const RECORDS: usize = 16;
/// Minimum distinct counter records that must commit their cold create (non-vacuity).
const MIN_CREATED: usize = 6;
/// Warm moves that must commit on existing created counter records.
const WARM_MOVES: usize = 3;
/// Warm reads that must answer on existing created counter records.
const WARM_READS: usize = 3;
/// Maximum retry attempts per control-plane setup request under seeded faults.
const ATTEMPTS: usize = 120;
/// Maximum retry attempts per individual record request before trying the next candidate record.
const RECORD_ATTEMPTS: usize = 48;
/// Maximum proposal attempts if a control-actor failover marks a running proposal Unknown.
const PROPOSAL_TRIES: usize = 24;
/// Simulation steps run while waiting for one call to end.
const STEPS_PER_CALL: usize = 400;
/// Simulation steps run in small slices inside one call wait.
const SLICE_STEPS: usize = 25;
/// Simulation steps run after a failed attempt so partitions and crashes can heal.
const RETRY_WAIT_STEPS: usize = 100;

thread_local! {
    static STORE_READS: RefCell<BTreeMap<String, u64>> = const { RefCell::new(BTreeMap::new()) };
}

fn reset_reads(at: &str) {
    STORE_READS.with_borrow_mut(|reads| {
        reads.insert(at.to_owned(), 0);
    });
}

fn store_reads(at: &str) -> u64 {
    STORE_READS.with_borrow(|reads| reads.get(at).copied().unwrap_or(0))
}

fn counted_stored(at: &str, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Vec<u8>> {
    if !bundle.is_empty() {
        STORE_READS.with_borrow_mut(|reads| {
            *reads.entry(at.to_owned()).or_default() += 1;
        });
    }
    apps::stored(at, app, bundle)
}

struct Watcher {
    at: String,
    answered: BTreeMap<u64, Vec<u8>>,
    failed: BTreeMap<u64, String>,
    baseline_boots: Option<BTreeMap<u64, u64>>,
    seen_boots: BTreeMap<u64, u64>,
    violation: Option<String>,
}

impl Watcher {
    fn new(at: String) -> Self {
        Self {
            at,
            answered: BTreeMap::new(),
            failed: BTreeMap::new(),
            baseline_boots: None,
            seen_boots: BTreeMap::new(),
            violation: None,
        }
    }

    /// Snapshot each node's boot count right before Deploy so dead pre-deploy lives do not pad the budget.
    fn arm(&mut self, world: &World<'_>) {
        for node in world.nodes() {
            let entry = self.seen_boots.entry(node.id()).or_insert(0);
            if node.boots() > *entry {
                *entry = node.boots();
            }
        }
        let mut base = BTreeMap::new();
        for &id in &NODES {
            let boots = self.seen_boots.get(&id).copied().unwrap_or(0);
            base.insert(id, boots.saturating_sub(1));
        }
        self.baseline_boots = Some(base);
    }

    fn lives(&self) -> u64 {
        let Some(base) = &self.baseline_boots else {
            return self.seen_boots.values().copied().sum();
        };
        NODES
            .iter()
            .map(|id| {
                let seen = self.seen_boots.get(id).copied().unwrap_or(0);
                let start = base.get(id).copied().unwrap_or(0);
                seen.saturating_sub(start)
            })
            .sum()
    }

    fn check_reads(&mut self, world: &World<'_>) -> Result<(), String> {
        for node in world.nodes() {
            let entry = self.seen_boots.entry(node.id()).or_insert(0);
            if node.boots() > *entry {
                *entry = node.boots();
            }
        }
        let reads = store_reads(&self.at);
        let lives = self.lives();
        if reads > lives {
            let message = format!(
                "stored bundle was read {reads} times across {lives} node lives (at most 1 read per node life)"
            );
            self.violation = Some(message.clone());
            return Err(message);
        }
        Ok(())
    }
}

impl Scenario for Watcher {
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        match event {
            Event::Answered { call, reply, .. } => {
                self.answered.insert(*call, reply.clone());
            }
            Event::NotAnswered { call, error, .. } => {
                self.failed.insert(*call, error.clone());
            }
            _ => {}
        }
        self.check_reads(world)
    }
}

pub fn a_stored_bundle_loads_once_per_life(seed: u64) -> Ending {
    match run_seed(seed) {
        Ok(trace) => Ending::passed(trace),
        Err(failure) => Ending::failed(
            failure.trace,
            format!("transition {}: {}", failure.transition, failure.message),
        ),
    }
}

fn run_seed(seed: u64) -> Result<String, Failure> {
    let loaded = apps::counter().map_err(|message| Failure {
        seed,
        transition: 0,
        message,
        trace: String::new(),
    })?;
    let at = format!("bundle-cache-seed-{seed}");
    apps::a_new_store(&at);
    reset_reads(&at);
    let place = Place { tenant: 1, app: 1 };
    let prefix = format!("t{:032x}-a{:032x}-", place.tenant, place.app);
    apps::admit(&at, &prefix, &loaded);
    let options = Options {
        nodes: NODES.to_vec(),
        store: Some(BundleStore {
            at: at.clone(),
            read: counted_stored,
        }),
        ..Options::default()
    };
    let mut watcher = Watcher::new(at.clone());
    let mut sim = Sim::<PlatformMachine>::start(seed, options, &mut watcher)?;
    let make_err = |sim: &Sim<PlatformMachine>, message: String| Failure {
        seed,
        transition: sim.world().transition(),
        message,
        trace: sim.trace_hash(),
    };
    let fail_step = |sim: &Sim<PlatformMachine>, watcher: &Watcher, context: &str, why: String| {
        if let Some(violation) = &watcher.violation {
            make_err(sim, violation.clone())
        } else {
            make_err(sim, format!("nothing tested: {context}: {why}"))
        }
    };
    let person = apps::caller(place.tenant, CallerKind::Person);
    let platform = apps::caller(place.tenant, CallerKind::Platform);
    let control = place.control();
    let verdict = VerdictRecord::read(&loaded.journaled.1)
        .ok_or_else(|| make_err(&sim, "counter verdict did not read".to_owned()))?;
    let deciding = verdict
        .deciding()
        .text()
        .map_err(|why| make_err(&sim, format!("deciding verdict text failed: {why:?}")))?;

    // 1. Record maker, propose, end admission, and deploy the stored bundle.
    let maker_body = ControlRequest::RecordMaker {
        maker: person.id().clone(),
        principal: platform.clone(),
        key: "maker-1".to_owned(),
    }
    .to_bytes()
    .map_err(|why| make_err(&sim, format!("RecordMaker encode: {why:?}")))?;
    ask_until(&mut sim, &mut watcher, &control, &maker_body, |reply| {
        matches!(ControlReply::from_bytes(reply), Ok(ControlReply::Committed { .. }))
    })
    .map_err(|why| fail_step(&sim, &watcher, "RecordMaker failed", why))?;

    let mut admitted_proposal = None;
    for try_idx in 0..PROPOSAL_TRIES {
        let propose_body = ControlRequest::Propose {
            bundle: loaded.hash.clone(),
            parent: String::new(),
            principal: person.clone(),
            key: format!("propose-{try_idx}"),
            source: None,
        }
        .to_bytes()
        .map_err(|why| make_err(&sim, format!("Propose encode: {why:?}")))?;
        let proposal_reply = ask_until(&mut sim, &mut watcher, &control, &propose_body, |reply| {
            matches!(ControlReply::from_bytes(reply), Ok(ControlReply::Proposed { .. }))
        })
        .map_err(|why| fail_step(&sim, &watcher, "Propose failed", why))?;
        let ControlReply::Proposed { position: proposal } = ControlReply::from_bytes(&proposal_reply)
            .map_err(|why| make_err(&sim, format!("Propose decode: {why:?}")))?
        else {
            return Err(make_err(&sim, "Propose did not answer Proposed".to_owned()));
        };

        let end_body = ControlRequest::EndAdmission {
            proposal,
            verdict: deciding.clone(),
        }
        .to_bytes()
        .map_err(|why| make_err(&sim, format!("EndAdmission encode: {why:?}")))?;
        let end_reply = ask_until(&mut sim, &mut watcher, &control, &end_body, |reply| {
            matches!(
                ControlReply::from_bytes(reply),
                Ok(ControlReply::Admission {
                    outcome: AdmissionOutcome::Admitted | AdmissionOutcome::Unknown,
                    ..
                })
            )
        })
        .map_err(|why| fail_step(&sim, &watcher, "EndAdmission failed", why))?;
        if matches!(
            ControlReply::from_bytes(&end_reply),
            Ok(ControlReply::Admission {
                outcome: AdmissionOutcome::Admitted,
                ..
            })
        ) {
            admitted_proposal = Some(proposal);
            break;
        }
    }
    let proposal = admitted_proposal.ok_or_else(|| {
        make_err(
            &sim,
            "nothing tested: EndAdmission lost on every proposal attempt".to_owned(),
        )
    })?;

    watcher.arm(&sim.world());

    let deploy_body = ControlRequest::Deploy {
        proposal,
        principal: person.clone(),
        key: "deploy-1".to_owned(),
    }
    .to_bytes()
    .map_err(|why| make_err(&sim, format!("Deploy encode: {why:?}")))?;
    ask_until(&mut sim, &mut watcher, &control, &deploy_body, |reply| {
        matches!(ControlReply::from_bytes(reply), Ok(ControlReply::Committed { .. }))
    })
    .map_err(|why| fail_step(&sim, &watcher, "Deploy failed", why))?;

    // 2. Cold-create at least MIN_CREATED distinct counter actors through the door and start hook.
    let mut created = Vec::new();
    let mut last_err = String::new();
    for idx in 0..RECORDS {
        if created.len() >= MIN_CREATED {
            break;
        }
        let id = format!("c-{idx}");
        let req = apps::a_move(
            place,
            ("Counter", &id),
            ("start", vec![("from_count".to_owned(), apps::int(0))]),
            person.clone(),
            &format!("start-{idx}"),
        )
        .map_err(|why| make_err(&sim, why))?;
        match ask_until_tries(
            &mut sim,
            &mut watcher,
            &req.actor,
            &req.body,
            RECORD_ATTEMPTS,
            move_committed,
        ) {
            Ok(_) => created.push(id),
            Err(why) => {
                if let Some(violation) = &watcher.violation {
                    return Err(make_err(&sim, violation.clone()));
                }
                last_err = format!("start {id}: {why}");
            }
        }
    }
    if created.len() < MIN_CREATED {
        return Err(fail_step(
            &sim,
            &watcher,
            &format!("only {} of {MIN_CREATED} cold creates committed", created.len()),
            last_err,
        ));
    }

    // 3. Warm moves on existing created counter actors.
    let mut warm_moves = 0;
    for (step_idx, id) in created.iter().cycle().take(created.len() * 4).enumerate() {
        if warm_moves >= WARM_MOVES {
            break;
        }
        let req = apps::a_move(
            place,
            ("Counter", id),
            ("bump", vec![("amount".to_owned(), apps::int(1))]),
            person.clone(),
            &format!("bump-{step_idx}"),
        )
        .map_err(|why| make_err(&sim, why))?;
        match ask_until_tries(
            &mut sim,
            &mut watcher,
            &req.actor,
            &req.body,
            RECORD_ATTEMPTS,
            move_committed,
        ) {
            Ok(_) => warm_moves += 1,
            Err(why) => {
                if let Some(violation) = &watcher.violation {
                    return Err(make_err(&sim, violation.clone()));
                }
                last_err = format!("warm bump {id}: {why}");
            }
        }
    }
    if warm_moves < WARM_MOVES {
        return Err(fail_step(
            &sim,
            &watcher,
            &format!("only {warm_moves} of {WARM_MOVES} warm moves committed"),
            last_err,
        ));
    }

    // 4. Warm reads on existing created counter actors.
    let counter_name = Name::parse("Counter").map_err(|why| make_err(&sim, format!("name: {why:?}")))?;
    let mut warm_reads = 0;
    for id in created.iter().cycle().take(created.len() * 4) {
        if warm_reads >= WARM_READS {
            break;
        }
        let read_body = ReadRequest {
            record: counter_name.clone(),
            id: OpaqueId::new(id.clone()),
            principal: platform.clone(),
        }
        .to_bytes()
        .map_err(|why| make_err(&sim, format!("ReadRequest encode: {why:?}")))?;
        let actor = place.record("Counter", id);
        match ask_until_tries(&mut sim, &mut watcher, &actor, &read_body, RECORD_ATTEMPTS, |reply| {
            matches!(
                read_outcome(&actor, CallEnded::Replied(reply)),
                ReadOutcome::Found { .. }
                    | ReadOutcome::Failed {
                        code: FailureCode::ReadRefused,
                        ..
                    }
            )
        }) {
            Ok(_) => warm_reads += 1,
            Err(why) => {
                if let Some(violation) = &watcher.violation {
                    return Err(make_err(&sim, violation.clone()));
                }
                last_err = format!("warm read {id}: {why}");
            }
        }
    }
    if warm_reads < WARM_READS {
        return Err(fail_step(
            &sim,
            &watcher,
            &format!("only {warm_reads} of {WARM_READS} warm reads answered"),
            last_err,
        ));
    }

    if store_reads(&at) == 0 {
        return Err(make_err(
            &sim,
            "nothing tested: BundleStore::read was never called".to_owned(),
        ));
    }
    watcher
        .check_reads(&sim.world())
        .map_err(|message| make_err(&sim, message))?;
    Ok(sim.trace_hash())
}

fn move_committed(reply: &[u8]) -> bool {
    matches!(
        MoveReply::from_bytes(reply),
        Ok(MoveReply::Applied { .. } | MoveReply::Replayed { .. })
    )
}

fn ask_until(
    sim: &mut Sim<PlatformMachine>,
    watcher: &mut Watcher,
    actor: &str,
    body: &[u8],
    accepted: impl Fn(&[u8]) -> bool,
) -> Result<Vec<u8>, String> {
    ask_until_tries(sim, watcher, actor, body, ATTEMPTS, accepted)
}

fn ask_until_tries(
    sim: &mut Sim<PlatformMachine>,
    watcher: &mut Watcher,
    actor: &str,
    body: &[u8],
    attempts: usize,
    accepted: impl Fn(&[u8]) -> bool,
) -> Result<Vec<u8>, String> {
    let mut last = String::from("no attempt answered");
    for attempt in 0..attempts {
        let up: Vec<u64> = sim.world().nodes().into_iter().map(|node| node.id()).collect();
        let from = if up.is_empty() {
            NODES[attempt % NODES.len()]
        } else {
            up[attempt % up.len()]
        };
        let call = sim.call(from, actor, body, watcher).map_err(|f| f.message)?;
        let mut ran = 0;
        while ran < STEPS_PER_CALL {
            if let Some(reply) = watcher.answered.remove(&call) {
                if accepted(&reply) {
                    return Ok(reply);
                }
                last = format!("unexpected reply ({} bytes)", reply.len());
                sim.run_for(RETRY_WAIT_STEPS, watcher).map_err(|f| f.message)?;
                break;
            }
            if let Some(error) = watcher.failed.remove(&call) {
                last = error;
                sim.run_for(RETRY_WAIT_STEPS, watcher).map_err(|f| f.message)?;
                break;
            }
            sim.run_for(SLICE_STEPS, watcher).map_err(|f| f.message)?;
            ran += SLICE_STEPS;
        }
    }
    Err(last)
}
