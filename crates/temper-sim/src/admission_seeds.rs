//! The seed set admission runs a bundle on (S-VERIFY-10): each seed of `temper_check::vacuity::SEED_SET` is one run of
//! the app on this simulator, its nodes holding what the one loader made of the bundle, the seed's workload asking its
//! own action table, and every fault the simulator draws left on. What a run checks is its scenario's: the program
//! `temper-seeds` hands it the checks the quint-apps scenarios hold every loaded app to, so a seed at admission fails
//! where a scenario on that app would. Admission runs that program as it runs its solvers and reads its answer
//! (`temper_check::vacuity::SeedAnswer`), and anyone can run it again on the same bundle, or one seed of it, and get
//! the same lines.
//!
//! Partway through each run the workload deploys a second version, the same app under another hash, through the app's
//! own control actor as a person would: a proposal, the end of its admission with a verdict admitting it, and the deploy.
//! Each node then adopts it at its own moment through the barrier, under the same faults, and the run counts how many
//! adopted it after another node already had, which is the one fault of SPEC's list the simulator draws no kind for.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::rc::Rc;

use temper_check::vacuity::SeedRun;
use temper_ir::hash::sha256;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{ActionRef, Decision, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::values::OpaqueId;
use temper_ir::verdict_record::{Basis, THIS_RELEASE, VerdictKey, VerdictRecord};
use temper_kernel::commit::Serving;
use temper_kernel::control::{AdmissionOutcome, CONTROL_ACTOR, ControlReply, ControlRequest};
use temper_kernel::served::{HeldBundle, ServedMachine};

use crate::clients::{Asks, Clients, Shape};
use crate::{Event, FaultKind, NodeView, Options, Request, Scenario, Schedule, Sim, World};

/// Transitions in one seed's run: the whole set takes as many as one scenario's run of a loaded app, 24,000. On a lamp of
/// four moves at 24,000 a seed, the eight seeds committed 130 to 271 moves each and every kind `FAULTS_TO_REACH` lists
/// landed 38 times or more, so an eighth of that still reaches each, and costs what one scenario seed does.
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

/// The tenant and app a seed's nodes hold the app under, so it has a control actor a deploy goes through.
const TENANT: u128 = 1;
const APP_ID: u128 = 1;
/// How many of the workload's asks go before the redeploy's proposal, so the app has records to carry across it.
const ASKS_BEFORE_THE_DEPLOY: u64 = 60;
/// What the faults' count calls a node adopting the deploy after another already had.
pub const DEPLOY_ADOPTED_APART: &str = "DeployAdoptedApart";

/// What the app's actors are called, as the runtime holds an app's actors: under its tenant and app.
fn app_prefix() -> String {
    format!("t{TENANT:032x}-a{APP_ID:032x}-")
}

/// This actor of the app, by its name under the app.
pub fn app_actor(actor: &str) -> String {
    let prefix = app_prefix();
    if actor.starts_with(&prefix) {
        actor.to_string()
    } else {
        format!("{prefix}{actor}")
    }
}

fn control_actor() -> String {
    app_actor(CONTROL_ACTOR)
}

/// The second version a run deploys: the same app, under a hash made of the first.
pub fn second_hash(first: &str) -> String {
    let digest = sha256(format!("the seed set's second version of {first}").as_bytes());
    digest.0.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// What a node holds of the app under this bundle hash, and of the second version it can be deployed to.
pub fn held(app: App, bundle: &str) -> HeldBundle {
    let serving = Serving {
        bundle: bundle.to_string(),
        control_position: 0,
    };
    HeldBundle::of(app.clone(), serving).also_holds(&second_hash(bundle), app)
}

/// The verdict the redeploy's admission ends with: the second version admitted, under this release's key.
fn second_verdict(second: &str) -> Option<String> {
    let record = VerdictRecord {
        key: VerdictKey {
            bundle: second.to_string(),
            versions: THIS_RELEASE,
        },
        refused_at: None,
        rules: Vec::new(),
        log_positions: Vec::new(),
        basis: Basis {
            pinned_tools: Vec::new(),
            trusted_base: Vec::new(),
            not_yet_proven: Vec::new(),
            kernel_facts: Vec::new(),
            bounds: vec!["the seed set's second version of the bundle it runs, the same app under another hash".to_string()],
            steps_not_run: Vec::new(),
        },
        sheet: Vec::new(),
        published: Vec::new(),
        stored: None,
    };
    record.text().ok()
}

fn a_person() -> Principal {
    let id = OpaqueId::new("seed-deployer".to_string());
    Principal::verified(CallerKind::Person, id.clone(), Some(id))
}

/// Where the redeploy stands: each request is sent by the first client, once, and asked again until it is heard.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Stage {
    Before,
    Propose,
    End { proposal: u64 },
    Deploy { proposal: u64 },
    Asked,
    Deployed { position: u64 },
    /// It could not go on, and why: the run's count of adoptions says so.
    Stopped(String),
}

/// What the redeploy and the watch of its adoption share.
#[derive(Debug, Default)]
pub struct Deploying {
    stage: Option<Stage>,
    /// Where each node first stood past the deploy, by the transition it was seen there.
    adopted: BTreeMap<u64, usize>,
}

impl Deploying {
    /// How many nodes adopted the deploy after another node already had, at a later transition.
    pub fn adopted_apart(&self) -> u64 {
        let first = self.adopted.values().min();
        let later = self.adopted.values().filter(|at| Some(*at) != first);
        later.count() as u64
    }

    /// Why the redeploy did not get as far as its deploy, if it didn't.
    pub fn stopped(&self) -> Option<&str> {
        match &self.stage {
            Some(Stage::Stopped(why)) => Some(why),
            _ => None,
        }
    }
}

/// The workload of a seed's run: the app's own asks, its actors named under the app, and partway through, the redeploy.
#[derive(Debug)]
pub struct Redeploying<A> {
    inner: A,
    first: String,
    asked: u64,
    shared: Rc<RefCell<Deploying>>,
    waiting: Option<Stage>,
}

impl<A> Redeploying<A> {
    pub fn over(inner: A, first: &str, shared: Rc<RefCell<Deploying>>) -> Self {
        shared.borrow_mut().stage = Some(Stage::Before);
        Self {
            inner,
            first: first.to_string(),
            asked: 0,
            shared,
            waiting: None,
        }
    }

    fn stage(&self) -> Stage {
        self.shared.borrow().stage.clone().unwrap_or(Stage::Before)
    }

    fn set(&self, stage: Stage) {
        self.shared.borrow_mut().stage = Some(stage);
    }

    /// The control request this stage sends, if it sends one.
    fn control_request(&self, key: &str) -> Option<Result<ControlRequest, String>> {
        let second = second_hash(&self.first);
        let key = key.to_string();
        match self.stage() {
            Stage::Propose => Some(Ok(ControlRequest::Propose {
                bundle: second,
                parent: self.first.clone(),
                principal: a_person(),
                key,
            })),
            Stage::End { proposal } => Some(
                second_verdict(&second)
                    .map(|verdict| ControlRequest::EndAdmission { proposal, verdict })
                    .ok_or_else(|| "the second version's verdict has no text".to_string()),
            ),
            Stage::Deploy { proposal } => Some(Ok(ControlRequest::Deploy {
                proposal,
                principal: a_person(),
                key,
            })),
            Stage::Before | Stage::Asked | Stage::Deployed { .. } | Stage::Stopped(_) => None,
        }
    }
}

impl<A: Asks> Asks for Redeploying<A> {
    fn next(&mut self, client: usize, key: &str, rng: &mut Schedule) -> Option<Request> {
        if self.stage() == Stage::Before && self.asked >= ASKS_BEFORE_THE_DEPLOY {
            self.set(Stage::Propose);
        }
        if client == 0 {
            match self.control_request(key) {
                Some(Ok(request)) => match request.to_bytes() {
                    Ok(body) => {
                        self.waiting = Some(self.stage());
                        self.set(Stage::Asked);
                        return Some(Request {
                            actor: control_actor(),
                            body,
                        });
                    }
                    Err(why) => self.set(Stage::Stopped(format!("a control request has no form: {why:?}"))),
                },
                Some(Err(why)) => self.set(Stage::Stopped(why)),
                None => {}
            }
        }
        self.asked = self.asked.saturating_add(1);
        let mut request = self.inner.next(client, key, rng)?;
        request.actor = app_actor(&request.actor);
        Some(request)
    }

    fn settled(&mut self, client: usize, asked: &Request, reply: &[u8]) {
        if asked.actor != control_actor() {
            self.inner.settled(client, asked, reply);
            return;
        }
        let was = self.waiting.take();
        let next = match (was, ControlReply::from_bytes(reply)) {
            (Some(Stage::Propose), Ok(ControlReply::Proposed { position })) => Stage::End { proposal: position },
            (Some(Stage::End { proposal }), Ok(ControlReply::Admission { outcome: AdmissionOutcome::Admitted })) => {
                Stage::Deploy { proposal }
            }
            (Some(Stage::Deploy { .. }), Ok(ControlReply::Committed { position })) => Stage::Deployed { position },
            (stage, answer) => Stage::Stopped(format!("the redeploy at {stage:?} was answered {answer:?}")),
        };
        self.set(next);
    }
}

/// The checks of a seed's run, with what each node has adopted of the redeploy. The app's checks hear nothing of its
/// control actor, whose log holds no app's commits.
#[derive(Debug)]
pub struct WatchingTheDeploy<C> {
    pub checks: C,
    shared: Rc<RefCell<Deploying>>,
}

impl<C> WatchingTheDeploy<C> {
    pub fn over(checks: C, shared: Rc<RefCell<Deploying>>) -> Self {
        Self { checks, shared }
    }
}

/// The actor an event is of, for the events the app's checks read.
fn actor_of(event: &Event) -> Option<&str> {
    match event {
        Event::Called { actor, .. }
        | Event::Finished { actor, .. }
        | Event::Restored { actor, .. }
        | Event::Answered { actor, .. }
        | Event::NotAnswered { actor, .. } => Some(actor),
        _ => None,
    }
}

impl<C: Scenario> Scenario for WatchingTheDeploy<C> {
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        if actor_of(event).is_some_and(|actor| actor == control_actor()) {
            return Ok(());
        }
        self.checks.heard(event, world)
    }

    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        self.checks.in_node(node)
    }

    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        let deployed = match self.shared.borrow().stage {
            Some(Stage::Deployed { position }) => Some(position),
            _ => None,
        };
        if let Some(position) = deployed {
            let now = world.transition();
            let prefix = app_prefix();
            for node in world.nodes() {
                if node.barrier_passed(&prefix).is_some_and(|passed| passed >= position) {
                    self.shared.borrow_mut().adopted.entry(node.id()).or_insert(now);
                }
            }
        }
        self.checks.across_nodes(world)
    }

    fn done(&self, world: &World<'_>) -> bool {
        self.checks.done(world)
    }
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
        apps: vec![(control_actor(), bundle)],
        ..Options::default()
    };
    let mut sim = match Sim::<ServedMachine>::start(seed, options, run) {
        Ok(sim) => sim,
        Err(failure) => {
            let failed = Some((failure.transition as u64, format!("it never booted: {}", failure.message)));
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
    let landed = sim.landed().into_iter().map(|(kind, landings)| (kind, landings.times)).collect();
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

/// Each fault kind's landings over these runs, every kind named, by the simulator's name, and how many nodes adopted
/// the redeploy after another had.
pub fn landed_over(runs: &[BTreeMap<FaultKind, u64>], adopted_apart: u64) -> Vec<(String, u64)> {
    let mut landed: Vec<(String, u64)> = FaultKind::ALL
        .iter()
        .map(|kind| {
            let times: u64 = runs.iter().filter_map(|landed| landed.get(kind)).sum();
            (format!("{kind:?}"), times)
        })
        .collect();
    landed.push((DEPLOY_ADOPTED_APART.to_string(), adopted_apart));
    landed
}
