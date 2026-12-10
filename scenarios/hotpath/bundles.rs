//! A node loads each stored bundle of an app once per life (finding 286, P0, S-EVOLVE-03).
//!
//! Under `--stores`, a bundle's store is written once and never changes. Before finding 286's P0 fix,
//! `Given::table_of` (`BundleStore::read`) had no cache, `AdmissionStores` re-parsed the verdict and
//! re-decoded the IR on every API request, and every actor start and request handler check rebuilt `CedarAuthorizer`
//! from scratch.
//!
//! This scenario boots a five-node cluster under the seed's faults with a `BundleStore` whose `read` counts
//! calls through the real seam, deploys the counter bundle, creates several records, runs warm moves and warm
//! reads on an existing record, exercises the HTTP API describe routes (`$metadata`, `openapi.json`, `$sheet`)
//! through `temper_api::Api` backed by production's `StoreBundles`, and exercises `CachedAuthorizers::authorizer_for_bundle`
//! on one node life's `FoundBundles`, holding the run to:
//! - every cold create, warm move, warm read, and API describe route ran (non-vacuity);
//! - `BundleStore::read` was called at most once per node life across the run (strict `reads <= lives`);
//! - API describe requests on one node life parsed the stored verdict at most once (`api_reads == 1`) without
//!   mutating the actor-path `last` bundle;
//! - `CachedAuthorizers::authorizer_for_bundle` reused the same compiled `CachedAuthorizer` across repeated request handler checks;
//! - rolling back `A -> B -> A` on the actor path updates `bundle_of` / `last_of` back to `A` on cache hit without
//!   re-reading the store, and an API lookup of `B` does not overwrite `last`.
//!
//! check = "a_stored_bundle_loads_once_per_life"
//! covers = ["S-EVOLVE-03"]
//! route = "dst"

use std::cell::RefCell;
use std::collections::BTreeMap;

use temper_api::{Api, ApiRequest, FindsBundles, Turn};
use temper_host::modules::{BundleOutcome, FoundBundles, StoreBundles};
use temper_host::{CachedAuthorizers, Given};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::values::{Name, OpaqueId, Text, Value};
use temper_ir::verdict_record::{THIS_RELEASE, VerdictRecord};
use temper_kernel::admitted::{serving_verdict, verdicts_among};
use temper_kernel::commit::MoveReply;
use temper_kernel::control::{AdmissionOutcome, CONTROL_ACTOR, ControlReply, ControlRequest};
use temper_kernel::outcome::{CallEnded, FailureCode, ReadOutcome, ReadRequest, read_outcome};
use temper_kernel::platform::{PlatformAction, PlatformMachine, PlatformReply, PlatformRequest, field};
use temper_kernel::policy::AuthorizerFactory;
use temper_kernel::scope::{AppScope, RunningScope, ScopeHandle, mint_running};
use temper_kernel::seal::{KeyMaterial, Nonce};
use temper_kernel::served::{share_bundle, table_of_stored};
use temper_sim::{BundleStore, Event, Failure, Options, Scenario, Sim, World};

use crate::Ending;
use crate::suite::apps::{self, Place};
use crate::suite::caller::{Claims, Issuer};

/// The nodes of the cluster.
const NODES: [u64; 5] = [1, 2, 3, 4, 5];
/// Candidate distinct counter records tried so multiple cold activations and request handler checks run under one bundle.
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

fn count_read(at: &str, bundle: &str) {
    if !bundle.is_empty() {
        STORE_READS.with_borrow_mut(|reads| {
            *reads.entry(at.to_owned()).or_default() += 1;
        });
    }
}

fn counted_stored(at: &str, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Vec<u8>> {
    count_read(at, bundle);
    apps::stored(at, app, bundle)
}

fn counted_load(store: &BundleStore, app: &ScopeHandle<AppScope>, bundle: &str) -> Option<BundleOutcome> {
    count_read(&store.at, bundle);
    let records = verdicts_among(bundle, &apps::journaled(&store.at, &app.app_key_prefix(), bundle));
    let verdict = serving_verdict(bundle, &THIS_RELEASE, records)?;
    let stored = verdict.stored.as_ref()?;
    Some(table_of_stored(stored).map(|table| share_bundle(table, Some(verdict))))
}

fn app_of_actors(actors: &str) -> Option<ScopeHandle<AppScope>> {
    match mint_running(&format!("{actors}{CONTROL_ACTOR}")) {
        Ok(RunningScope::Actor(actor)) => Some(actor.app()),
        _ => None,
    }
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
    let loaded_b = apps::relay().map_err(|message| Failure {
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
    apps::admit(&at, &prefix, &loaded_b);
    let store = BundleStore {
        at: at.clone(),
        read: counted_stored,
    };
    let options = Options {
        nodes: NODES.to_vec(),
        store: Some(store.clone()),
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

    // 2. Cold-create at least MIN_CREATED distinct counter actors through the request handler and start hook.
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
            under: 0,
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
    check_api_and_authorizer_caches(seed, &store, &prefix, &loaded.hash, &loaded_b.hash)
        .map_err(|msg| make_err(&sim, msg))?;
    Ok(sim.trace_hash())
}

fn check_api_and_authorizer_caches(
    seed: u64,
    store: &BundleStore,
    prefix: &str,
    bundle: &str,
    bundle_b: &str,
) -> Result<(), String> {
    let found = FoundBundles::loading_with(counted_load);
    let mut api = Api::new(KeyMaterial::from_bytes([7; 32]));
    api.find_others_in(Box::new(StoreBundles::new(
        found.clone(),
        store.clone(),
        apps::beside,
        app_of_actors,
    )));
    let issuer = Issuer::drawn(seed, "https://tenant.example/", 1);
    let token = issuer.signed(&Claims::of("records", "alice", 1_000));
    let mut claim_fact = BTreeMap::new();
    claim_fact.insert(
        Name::parse(field::TENANT).map_err(|why| format!("field::TENANT: {why:?}"))?,
        Value::Text(Text::from("1")),
    );
    claim_fact.insert(
        Name::parse(field::LOG).map_err(|why| format!("field::LOG: {why:?}"))?,
        Value::Text(Text::from("t00000000000000000000000000000001-platform")),
    );
    let claim_reply = PlatformReply::Found {
        fact: claim_fact,
        read: Vec::new(),
    }
    .to_bytes()
    .map_err(|why| format!("PlatformReply::Found(claim) encode: {why:?}"))?;
    let mut binding_fact = BTreeMap::new();
    binding_fact.insert(
        Name::parse(field::KEYS).map_err(|why| format!("field::KEYS: {why:?}"))?,
        issuer.keys_value(),
    );
    binding_fact.insert(
        Name::parse(field::SIGNS_PEOPLE_IN).map_err(|why| format!("field::SIGNS_PEOPLE_IN: {why:?}"))?,
        Value::Bool(true),
    );
    let binding_reply = PlatformReply::Found {
        fact: binding_fact,
        read: Vec::new(),
    }
    .to_bytes()
    .map_err(|why| format!("PlatformReply::Found(binding) encode: {why:?}"))?;
    let mut standing_fact = BTreeMap::new();
    standing_fact.insert(
        Name::parse(field::RECORDED).map_err(|why| format!("field::RECORDED: {why:?}"))?,
        Value::Bool(true),
    );
    let standing_reply = PlatformReply::Found {
        fact: standing_fact,
        read: Vec::new(),
    }
    .to_bytes()
    .map_err(|why| format!("PlatformReply::Found(standing) encode: {why:?}"))?;
    let mut app_fact = BTreeMap::new();
    let actors_key = Name::parse(field::ACTORS).map_err(|why| format!("field::ACTORS: {why:?}"))?;
    app_fact.insert(actors_key, Value::Text(Text::from(prefix)));
    let app_reply = PlatformReply::Found {
        fact: app_fact,
        read: Vec::new(),
    }
    .to_bytes()
    .map_err(|why| format!("PlatformReply::Found encode: {why:?}"))?;
    let pointer_reply = ControlReply::Pointer {
        bundle: bundle.to_owned(),
        position: 1,
    }
    .to_bytes()
    .map_err(|why| format!("ControlReply::Pointer encode: {why:?}"))?;
    let grants_reply = ControlReply::Grants {
        grants: Vec::new(),
        position: 1,
    }
    .to_bytes()
    .map_err(|why| format!("ControlReply::Grants encode: {why:?}"))?;
    let permitted_reply = ControlReply::Permitted
        .to_bytes()
        .map_err(|why| format!("ControlReply::Permitted encode: {why:?}"))?;

    let before = store_reads(&store.at);
    let routes = [
        "/apps/1/$metadata",
        "/apps/1/openapi.json",
        "/apps/1/$sheet",
        "/apps/1/$metadata",
    ];
    for (idx, path) in routes.iter().enumerate() {
        let req = ApiRequest {
            method: "GET".to_owned(),
            path: (*path).to_owned(),
            headers: vec![
                ("Authorization".to_owned(), format!("Bearer {token}")),
                ("x-tenant-id".to_owned(), "1".to_owned()),
            ],
            body: Vec::new(),
        };
        let mut turn = api.begin(&req, 1_000, &Nonce([idx as u8; 12]));
        let mut steps = 0;
        let answer = loop {
            steps += 1;
            if steps > 12 {
                return Err(format!("nothing tested: API route {path} did not finish"));
            }
            match turn {
                Turn::Done(answer) => break answer,
                Turn::Admit(_) => return Err(format!("nothing tested: API route {path} asked Admit")),
                Turn::Store(_) | Turn::Fetch(_) => {
                    return Err(format!("nothing tested: API route {path} asked file I/O"));
                }
                Turn::AskAll(_) => return Err(format!("nothing tested: API route {path} asked a page's rows")),
                Turn::Ask(asking) => {
                    let reply = if let Ok(control) = ControlRequest::from_bytes(&asking.body) {
                        match control {
                            ControlRequest::Grants => grants_reply.clone(),
                            ControlRequest::MayRead { .. } => permitted_reply.clone(),
                            _ => pointer_reply.clone(),
                        }
                    } else if let Ok(platform) = PlatformRequest::from_bytes(&asking.body) {
                        match platform.action {
                            PlatformAction::ResolveIssuer => claim_reply.clone(),
                            PlatformAction::ReadBinding => binding_reply.clone(),
                            PlatformAction::ReadStanding => standing_reply.clone(),
                            _ => app_reply.clone(),
                        }
                    } else {
                        app_reply.clone()
                    };
                    turn = api.heard(asking, Some(reply.as_slice()), 1_000);
                }
            }
        };
        if answer.status != 200 {
            return Err(format!(
                "nothing tested: API route {path} answered status {} ({}) instead of 200",
                answer.status,
                String::from_utf8_lossy(&answer.body)
            ));
        }
    }
    let api_reads = store_reads(&store.at).saturating_sub(before);
    if api_reads == 0 {
        return Err("nothing tested: API path never loaded the stored bundle".to_owned());
    }
    if api_reads > 1 {
        return Err(format!(
            "API path parsed the stored verdict {api_reads} times across 4 describe routes on one node life (at most 1)"
        ));
    }

    let app = app_of_actors(prefix).ok_or_else(|| "nothing tested: could not mint app scope".to_owned())?;
    if found.last_of(&app).is_some() {
        return Err("API lookup mutated actor-path FoundBundles::last_of".to_owned());
    }
    let loaded = found
        .peek_or_load(&app, bundle, store)
        .and_then(Result::ok)
        .ok_or_else(|| "nothing tested: FoundBundles did not keep loaded bundle after API describe".to_owned())?;
    let app_ir = loaded.app();
    let given = Given::default().keeping_what_it_finds_in(found.clone());
    let authorizers = CachedAuthorizers(&given);
    let first_authorizer = authorizers.authorizer_for_bundle(bundle, app_ir, &app);
    for _ in 0..MIN_CREATED {
        let next_authorizer = authorizers.authorizer_for_bundle(bundle, app_ir, &app);
        if !first_authorizer.same_compiled(&next_authorizer) {
            return Err(
                "a node life compiled a fresh Cedar authorizer instead of reusing its cached authorizer".to_owned(),
            );
        }
    }
    let other_authorizer = authorizers.authorizer_for_bundle(bundle_b, app_ir, &app);
    if first_authorizer.same_compiled(&other_authorizer) {
        return Err("distinct bundles reused the same Cedar authorizer allocation".to_owned());
    }

    // A -> B -> A rollback on the actor path: cache hit on A must update `last` back to A without re-reading the
    // store, and an API lookup of B must not overwrite `last`.
    let aba = FoundBundles::loading_with(counted_load);
    let aba_before = store_reads(&store.at);
    if !matches!(aba.table_or_load(&app, bundle, store), Some(Ok(_))) {
        return Err("nothing tested: A-B-A initial load of bundle A failed".to_owned());
    }
    if aba.last_of(&app).map(|(b, _)| b).as_deref() != Some(bundle) {
        return Err("A-B-A: last_of did not record bundle A after initial load".to_owned());
    }
    if !matches!(aba.table_or_load(&app, bundle_b, store), Some(Ok(_))) {
        return Err("nothing tested: A-B-A load of bundle B failed".to_owned());
    }
    if aba.last_of(&app).map(|(b, _)| b).as_deref() != Some(bundle_b) {
        return Err("A-B-A: last_of did not advance to bundle B".to_owned());
    }
    if !matches!(aba.table_or_load(&app, bundle, store), Some(Ok(_))) {
        return Err("nothing tested: A-B-A rollback load of bundle A failed".to_owned());
    }
    let aba_reads = store_reads(&store.at).saturating_sub(aba_before);
    if aba_reads != 2 {
        return Err(format!(
            "A-B-A rollback read the store {aba_reads} times instead of 2 (A miss, B miss, A hit)"
        ));
    }
    if aba.last_of(&app).map(|(b, _)| b).as_deref() != Some(bundle) {
        return Err(format!(
            "A-B-A rollback left last_of stale at {:?} instead of Some({bundle:?})",
            aba.last_of(&app).map(|(b, _)| b)
        ));
    }
    let api_store = StoreBundles::new(aba.clone(), store.clone(), apps::beside, app_of_actors);
    if api_store.loaded(prefix, bundle_b).is_none() {
        return Err("nothing tested: API lookup of bundle B returned None".to_owned());
    }
    if aba.last_of(&app).map(|(b, _)| b).as_deref() != Some(bundle) {
        return Err("API lookup of bundle B overwrote actor-path last_of".to_owned());
    }
    let after_api = store_reads(&store.at).saturating_sub(aba_before);
    if after_api != 2 {
        return Err(format!(
            "API lookup of cached bundle B caused an extra store read ({after_api} total)"
        ));
    }
    Ok(())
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
