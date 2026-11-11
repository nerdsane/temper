//! The storm runner, after temperd's own DST storms (vendor/temperd/crates/dst/src/scenarios/swarm.rs). A seed draws
//! its run: how many nodes, which apps are loaded, the mix of steps and how many there are. Each step is one draw: a
//! caller's request through the one client (crates/temper-scenarios/src/client.rs) at a node's real door, or a step of
//! the seed's own schedule, which draws the faults of the simulator's fault model by its weights. Every invariant
//! (`invariant::every`) is checked after every transition of the run, whatever took it.
#![expect(
    dead_code,
    reason = "the storm's calls for quiet.rs and schedules.rs, which come next (run/unit-notes/new-dst-design.md)"
)]
use temper_ir::kinds::App;
use temper_kernel::platform::PlatformMachine;
use temper_sim::{Failure, Options, Request, Scenario, Schedule, Sim, Step, World};

use super::apps::{self, Place};
use super::caller::{Claims, Issuer};
use super::front::{self, Front};
use super::invariant::{self, Heard, Invariant, Observed};
use crate::Ending;
use crate::client::{self, Ask, Asked, Asks, To, Way};
use temper_ir::kinds::principal::CallerKind;
use temper_kernel::start::{ConfiguredIssuer, OperatorConfig};

/// How many nodes a seed's cluster has, each as likely: a storm draw.
const NODES: [u64; 3] = [3, 4, 5];
/// How many steps a storm draws, each as likely: a storm draw.
const STEPS: [usize; 3] = [40, 80, 160];
/// How many records of each app a storm's callers ask of, each as likely: a storm draw.
const RECORDS: [usize; 3] = [2, 4, 8];
/// One seed in this many puts its first tenant's counter in the simulator's own run scope (tenant 1's app 1), the scope
/// whose actors the assertion library once named two ways (DST-FINDINGS 178), so that path stays judged: a storm draw.
const RUN_SCOPE_ONE_IN: usize = 4;
/// The simulator's own run scope, tenant 1's app 1 (crates/temper-sim's `RUN_APP`): a name, not a bound.
const RUN_SCOPE: Place = Place { tenant: 1, app: 1 };
/// How many tenants a seed's cluster serves, each holding one counter and one relay: a storm draw.
const TENANTS: [usize; 2] = [2, 3];
/// One caller in this many is of a kind the apps' policies refuse (an app or no one), and one relay in this many names
/// a desk of another tenant's: a storm draw.
const ONE_IN: usize = 4;

/// The record types the storm's moves name.
const COUNTER_SET: &str = "Counter";
const DESK_SET: &str = "Desk";
const RUNNER_SET: &str = "Runner";

/// The kinds of step a storm draws from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A caller's request, by the one client, at a node's door.
    Request,
    /// One step of the seed's own schedule, the faults it draws among them.
    Schedule,
}

/// How often a storm draws each kind, out of 10,000, before its seed scales the mix: a storm draw.
const KINDS: [(Kind, u32); 2] = [(Kind::Request, 2_000), (Kind::Schedule, 8_000)];
/// What a seed multiplies a kind's weight by, each as likely: a storm draw.
const SCALES: [u32; 3] = [1, 2, 4];

/// What one seed's storm turns on, from a stream of its own, so the same seed always gets the same run.
#[derive(Clone, Debug)]
pub struct Swarm {
    pub seed: u64,
    pub nodes: Vec<u64>,
    pub steps: usize,
    pub records: usize,
    /// Each tenant's counter and relay, each app under an id the seed draws, as the kernel mints a tenant's and an
    /// app's ids: none is a fixed name.
    pub tenants: Vec<Tenant>,
    kinds: Vec<(Kind, u32)>,
}

/// One tenant of a storm: its counter's place and its relay's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tenant {
    pub counter: Place,
    pub relay: Place,
}

/// An id the seed draws, past the simulator's own run scope's (tenant 1's app 1), which a storm's apps never take.
fn an_id(draw: &mut Schedule) -> u128 {
    u128::try_from(draw.choose(usize::MAX)).unwrap_or(0).saturating_add(2)
}

impl Swarm {
    /// This seed's storm.
    #[must_use]
    pub fn of(seed: u64) -> Self {
        let mut draw = Schedule::stream(seed, "suite storm");
        let count = NODES[draw.choose(NODES.len())];
        let steps = STEPS[draw.choose(STEPS.len())];
        let records = RECORDS[draw.choose(RECORDS.len())];
        let tenant_count = TENANTS[draw.choose(TENANTS.len())];
        let mut tenants = (0..tenant_count)
            .map(|_| {
                let tenant = an_id(&mut draw);
                Tenant {
                    counter: Place {
                        tenant,
                        app: an_id(&mut draw),
                    },
                    relay: Place {
                        tenant,
                        app: an_id(&mut draw),
                    },
                }
            })
            .collect::<Vec<Tenant>>();
        let kinds = KINDS
            .iter()
            .map(|(kind, weight)| (*kind, weight.saturating_mul(SCALES[draw.choose(SCALES.len())])))
            .collect();
        if let Some(first) = tenants.first_mut()
            && draw.choose(RUN_SCOPE_ONE_IN) == 0
        {
            first.counter = RUN_SCOPE;
            first.relay.tenant = RUN_SCOPE.tenant;
        }
        Self {
            seed,
            nodes: (1..=count).collect(),
            steps,
            records,
            tenants,
            kinds,
        }
    }

    /// The kind of the next step.
    fn kind(&self, draw: &mut Schedule) -> Kind {
        let total: u32 = self.kinds.iter().map(|(_, weight)| weight).sum();
        let mut at = u32::try_from(draw.choose(usize::try_from(total).unwrap_or(usize::MAX))).unwrap_or(0);
        for (kind, weight) in &self.kinds {
            if at < *weight {
                return *kind;
            }
            at = at.saturating_sub(*weight);
        }
        Kind::Schedule
    }
}

/// The scenario a storm's simulator runs: it asks nothing of its own, and after every transition it holds the run to
/// every invariant, by what an observer could see.
pub struct Judge {
    invariants: Vec<Box<dyn Invariant>>,
    /// Each ask the one client has finished, and how its last try ended.
    pub heard: Vec<Heard>,
    /// The ask the one client is making now, if any.
    pub asking: Option<Heard>,
    /// Each actor a caller has asked of.
    pub actors: Vec<String>,
    /// Each app the storm loaded, by the hash of the bundle it is served under.
    pub apps: Vec<(String, App)>,
}

impl Scenario for Judge {
    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        let seen = Observed::of(world, (&self.heard, self.asking.as_ref()), &self.actors, &self.apps);
        for invariant in &self.invariants {
            let covers = invariant.covers().join(", ");
            invariant
                .check(&seen)
                .map_err(|broken| format!("{} ({covers}) broke: {}", broken.invariant, broken.what))?;
        }
        Ok(())
    }
}

/// What a storm made through the front for one tenant: the tenant and its platform log as its answer named them, the
/// issuer bound to it that signs its people in, and each app made in it, by its readable name and its id.
#[derive(Clone, Debug)]
pub struct Made {
    pub tenant: String,
    pub log: String,
    pub issuer: Issuer,
    pub apps: Vec<(String, String)>,
}

/// The audience a tenant's people's credentials are for.
const AUDIENCE: &str = "records";
/// The apps the storm makes in each tenant, by readable name.
const APP_NAMES: [&str; 2] = ["counter", "relay"];

/// One storm's run: production's nodes under the seed's faults, and the judge that watches them.
pub struct Run {
    pub sim: Sim<PlatformMachine>,
    pub judge: Judge,
    pub swarm: Swarm,
    /// The HTTP front each node's program runs.
    pub front: Front,
    /// The platform's issuer, as the cluster's first start records it.
    pub platform: Issuer,
    /// Each tenant the platform made through the front, and what was made in it.
    pub made: Vec<Made>,
    draw: Schedule,
    asked: u64,
    /// Each actor a caller has written to, with its app's place, its record's type and its id.
    written: Vec<(String, (Place, String, String))>,
}

impl Run {
    /// The seed's cluster up, holding the storm's apps.
    pub fn start(seed: u64) -> Result<Self, Ending> {
        let swarm = Swarm::of(seed);
        let refused = |why: String| Ending::failed(String::new(), why);
        let (counter, relay) = (apps::counter().map_err(refused)?, apps::relay().map_err(refused)?);
        // Each tenant holds a counter and a relay, as each node is started with every app's bundles.
        let mut held = vec![];
        for tenant in &swarm.tenants {
            held.push((tenant.counter.control(), counter.bundle.clone()));
            held.push((tenant.relay.control(), relay.bundle.clone()));
        }
        // Every node is configured with the platform's issuer, and its own start records it (S-CLUSTER-02).
        let platform = Issuer::drawn(seed, "https://operator.example/", 1);
        let operator = OperatorConfig {
            platform_issuer: Some(ConfiguredIssuer {
                issuer: platform.name.clone(),
                keys: platform.keys_value(),
            }),
        };
        let options = Options {
            nodes: swarm.nodes.clone(),
            apps: held,
            operator,
            ..Options::default()
        };
        let mut judge = Judge {
            invariants: invariant::every(),
            heard: vec![],
            asking: None,
            actors: vec![],
            apps: vec![(counter.hash, counter.app), (relay.hash, relay.app)],
        };
        let sim = Sim::<PlatformMachine>::start(seed, options, &mut judge)
            .map_err(|failure| Ending::failed(failure.trace, failure.message))?;
        let mut run = Self {
            sim,
            judge,
            front: Front::of(seed),
            platform,
            made: vec![],
            draw: Schedule::stream(seed, "suite storm steps"),
            asked: 0,
            written: vec![],
            swarm,
        };
        run.found()
            .map_err(|failure| Ending::failed(failure.trace, failure.message))?;
        Ok(run)
    }

    /// The run's clock.
    #[must_use]
    pub fn now_ms(&self) -> u64 {
        self.sim.world().elapsed_ms()
    }

    /// The platform makes each of the storm's tenants through a node's front, under the seed's faults; then it binds each
    /// tenant's issuer, and one of that tenant's people makes each of the storm's apps in it. What a fault keeps from
    /// being made is not made, and the storm goes on with what was; a well-formed request refused ends the run.
    fn found(&mut self) -> Result<(), Failure> {
        for _ in 0..self.swarm.tenants.len() {
            let credential = self.platform.signed(&Claims::of("platform", "operator", self.now_ms()));
            let key = self.a_key();
            let answer = self.at_a_door(&front::post("/tenants", &key, Some(&credential), "{}"))?;
            if !front::goes_through(&answer) {
                continue;
            }
            let (Some(tenant), Some(log)) = (front::said(&answer, "tenant"), front::said(&answer, "log")) else {
                return Err(self.failed(format!("a made tenant's answer names no tenant or log: {answer:?}")));
            };
            {
                let issuer = Issuer::drawn(self.swarm.seed, &format!("https://t{tenant}.example/site"), 1);
                self.made.push(Made {
                    tenant,
                    log,
                    issuer,
                    apps: vec![],
                });
            }
        }
        for at in 0..self.made.len() {
            self.make_its_apps(at)?;
        }
        Ok(())
    }

    /// The platform binds a tenant's issuer to it, and one of its people makes each of the storm's apps in it, through a
    /// node's front, under the seed's faults.
    fn make_its_apps(&mut self, at: usize) -> Result<(), Failure> {
        let Some(made) = self.made.get(at).cloned() else {
            return Ok(());
        };
        let credential = self.platform.signed(&Claims::of("platform", "operator", self.now_ms()));
        let key = self.a_key();
        let path = format!("/tenants/{}/issuers", made.tenant);
        let binding = front::post(&path, &key, Some(&credential), &made.issuer.binding(AUDIENCE));
        if !front::goes_through(&self.at_a_door(&binding)?) {
            return Ok(());
        }
        for readable in APP_NAMES {
            let person = made.issuer.signed(&Claims::of(
                AUDIENCE,
                &format!("person-of-{}", made.tenant),
                self.now_ms(),
            ));
            let key = self.a_key();
            let body = format!(r#"{{"readable_name":"{readable}"}}"#);
            let answer = self.at_a_door(&front::post("/apps", &key, Some(&person), &body))?;
            if !front::goes_through(&answer) {
                continue;
            }
            let Some(app) = front::said(&answer, "app") else {
                return Err(self.failed(format!("a made app's answer names no app: {answer:?}")));
            };
            if let Some(made) = self.made.get_mut(at) {
                made.apps.push((readable.to_owned(), app));
            }
        }
        Ok(())
    }

    /// One request at the front of a node that takes work, by production's shell loop: an answer that neither goes
    /// through nor says the node is unavailable ends the run, since the storm's own requests are well formed and under
    /// faults the API answers only 503.
    fn at_a_door(&mut self, request: &temper_api::ApiRequest) -> Result<temper_api::ApiAnswer, Failure> {
        let taking: Vec<u64> = {
            let world = self.sim.world();
            let nodes = world.nodes();
            nodes
                .iter()
                .filter(|node| node.admitting() && !node.stalled())
                .map(temper_sim::NodeView::id)
                .collect()
        };
        // A caller's request goes in by whichever node takes work that the seed draws, as the storm's own do.
        let drawn = taking.get(self.draw.choose(taking.len().max(1))).copied();
        let node = drawn.or_else(|| self.swarm.nodes.first().copied()).unwrap_or(1);
        let answer = front::http(self, node, request)?;
        if !front::goes_through(&answer) && !front::unavailable(&answer) {
            return Err(self.failed(format!(
                "{} {} was refused: {} {}",
                request.method,
                request.path,
                answer.status,
                String::from_utf8_lossy(&answer.body)
            )));
        }
        Ok(answer)
    }

    /// The run stops here, on this.
    fn failed(&self, message: String) -> Failure {
        let world = self.sim.world();
        Failure {
            seed: self.swarm.seed,
            transition: world.transition(),
            message,
            trace: self.sim.trace_hash(),
        }
    }

    /// A caller's key of its own.
    fn a_key(&mut self) -> String {
        self.asked = self.asked.saturating_add(1);
        format!("storm-{}", self.asked)
    }

    /// A caller's request, by the one client, its first try at this node's door, kept with how its last try ended.
    pub fn ask(&mut self, to: To, request: &Request) -> Result<Asked, Failure> {
        if !self.judge.actors.contains(&request.actor) {
            self.judge.actors.push(request.actor.clone());
        }
        let is = Asks::of(&request.body);
        let ask = Ask {
            way: Way::Door,
            is,
            actor: &request.actor,
            body: &request.body,
        };
        self.judge.asking = Some(Heard {
            actor: request.actor.clone(),
            body: request.body.clone(),
            is,
            to,
            ended: None,
        });
        let asked = client::ask_to(&mut self.sim, &mut self.judge, to, ask);
        let mut heard = self.judge.asking.take();
        if let (Some(heard), Ok(asked)) = (heard.as_mut(), asked.as_ref()) {
            heard.ended.clone_from(&asked.ended);
        }
        self.judge.heard.extend(heard);
        asked
    }

    /// One step a schedule names.
    pub fn apply(&mut self, step: Step) -> Result<(), Failure> {
        self.sim.apply(step, &mut self.judge)
    }

    /// This many steps of the seed's own schedule, its faults among them.
    pub fn steps(&mut self, steps: usize) -> Result<(), Failure> {
        self.sim.run_for(steps, &mut self.judge)
    }

    /// Each keyed ask whose last try ended with no answer: it may have run, or nothing was heard of it.
    #[must_use]
    pub fn open(&self) -> Vec<Heard> {
        let open = self
            .judge
            .heard
            .iter()
            .filter(|heard| heard.is == Asks::UnderItsKey && !heard.answered());
        open.cloned().collect()
    }

    /// A keyed write this actor's app takes, under a key of its own: its own rules may refuse it, which is an answer.
    pub fn a_write(&mut self, actor: &str) -> Option<Request> {
        self.asked = self.asked.saturating_add(1);
        let key = format!("storm-{}", self.asked);
        let (place, set, record) = self
            .written
            .iter()
            .find(|(name, _)| name == actor)
            .map(|(_, at)| at.clone())?;
        let (action, input) = if set == COUNTER_SET {
            ("bump", vec![("amount".to_owned(), apps::int(1))])
        } else {
            ("open_desk", vec![])
        };
        let principal = apps::caller(place.tenant, CallerKind::Person);
        apps::a_move(place, (set.as_str(), record.as_str()), (action, input), principal, &key).ok()
    }

    /// Each actor a caller has asked of.
    #[must_use]
    pub fn actors(&self) -> &[String] {
        &self.judge.actors
    }

    /// The storm itself: each of the seed's steps, one draw at a time.
    pub fn storm(&mut self) -> Result<(), Failure> {
        for _ in 0..self.swarm.steps {
            match self.swarm.kind(&mut self.draw) {
                Kind::Request => {
                    let request = self.a_request();
                    let nodes = self
                        .sim
                        .world()
                        .nodes()
                        .iter()
                        .map(temper_sim::NodeView::id)
                        .collect::<Vec<_>>();
                    let to = nodes
                        .get(self.draw.choose(nodes.len().max(1)))
                        .map_or(To::Any, |node| To::Prefer(*node));
                    if let Some(request) = request {
                        self.ask(to, &request)?;
                    }
                }
                Kind::Schedule => self.steps(1)?,
            }
        }
        Ok(())
    }

    /// A caller's next request: a move of one of the storm's records, in one tenant's app, by one of that tenant's
    /// callers, under a key of its own.
    fn a_request(&mut self) -> Option<Request> {
        self.asked = self.asked.saturating_add(1);
        let key = format!("storm-{}", self.asked);
        let tenant = self.a_tenant()?;
        let record = format!("r{}", self.draw.choose(self.swarm.records.max(1)));
        let kind = if self.draw.choose(ONE_IN) == 0 {
            [CallerKind::App, CallerKind::Anonymous][self.draw.choose(2)]
        } else {
            CallerKind::Person
        };
        let principal = apps::caller(tenant.counter.tenant, kind);
        let (place, set, action, input) = match self.draw.choose(5) {
            0 => (
                tenant.counter,
                COUNTER_SET,
                "start",
                vec![("from_count".to_owned(), apps::int(0))],
            ),
            1 => (
                tenant.counter,
                COUNTER_SET,
                "bump",
                vec![("amount".to_owned(), apps::int(1))],
            ),
            2 => (tenant.counter, COUNTER_SET, "stop", vec![]),
            3 => (tenant.relay, DESK_SET, "open_desk", vec![]),
            _ => {
                // A runner's desk is one of its own app's, or now and then another tenant's, by its whole name.
                let desk = format!("r{}", self.draw.choose(self.swarm.records.max(1)));
                let desk = if self.draw.choose(ONE_IN) == 0 {
                    self.a_tenant()?.relay.record(DESK_SET, &desk)
                } else {
                    desk
                };
                (
                    tenant.relay,
                    RUNNER_SET,
                    "send_run",
                    vec![("desk".to_owned(), apps::id(DESK_SET, &desk)?)],
                )
            }
        };
        let request = apps::a_move(place, (set, &record), (action, input), principal, &key).ok()?;
        if !self.written.iter().any(|(name, _)| *name == request.actor) {
            self.written
                .push((request.actor.clone(), (place, set.to_owned(), record)));
        }
        Some(request)
    }

    /// One of the storm's tenants, each as likely.
    fn a_tenant(&mut self) -> Option<Tenant> {
        let at = self.draw.choose(self.swarm.tenants.len().max(1));
        self.swarm.tenants.get(at).copied()
    }

    /// How the run ended: what broke, if anything did.
    #[must_use]
    pub fn ended(&self, failure: Option<Failure>) -> Ending {
        match failure {
            Some(failure) => Ending::failed(
                failure.trace,
                format!("transition {}: {}", failure.transition, failure.message),
            ),
            None => Ending::passed(self.sim.trace_hash()),
        }
    }
}
