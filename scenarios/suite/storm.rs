//! The storm runner, after temperd's own DST storms (vendor/temperd/crates/dst/src/scenarios/swarm.rs). A seed draws
//! its run: how many nodes, which apps are loaded, the mix of steps and how many there are. Each step is one draw: a
//! caller's request through the one client (crates/temper-scenarios/src/client.rs) at a node's real door, or a step of
//! the seed's own schedule, which draws the faults of the simulator's fault model by its weights. Every invariant
//! (`invariant::every`) is checked after every transition of the run, whatever took it.
use temper_ir::kinds::App;
use temper_kernel::commit::MoveReply;
use temper_kernel::served::ServedMachine;
use temper_sim::{Event, Failure, Options, Request, Scenario, Schedule, Sim, Step, World};

use super::apps::{self, Place};
use super::invariant::{self, Heard, Invariant, Observed, Snapshot};
use crate::Ending;
use crate::client::{self, Ask, Asked, Asks, To, Way};
use temper_ir::kinds::principal::CallerKind;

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
    /// Each app's control actor, by its runtime name, with the hash of the bundle its app was loaded under there.
    pub served: Vec<(String, String)>,
    /// Every event since a written schedule began to listen, in order, each with the transition it came at and the
    /// run's clock then: what an observer of the nodes' network and reports heard, for that schedule's own judging.
    /// `None` while none listens.
    pub listened: Option<Vec<(usize, u64, Event)>>,
}

impl Scenario for Judge {
    fn heard(&mut self, event: &Event, world: &World<'_>) -> Result<(), String> {
        if let Some(listened) = self.listened.as_mut() {
            listened.push((world.transition(), world.elapsed_ms(), event.clone()));
        }
        Ok(())
    }

    fn across_nodes(&mut self, world: &World<'_>) -> Result<(), String> {
        let seen = Observed::of(
            world,
            (&self.heard, self.asking.as_ref()),
            &self.actors,
            (&self.apps, &self.served),
        );
        for invariant in &self.invariants {
            let covers = invariant.covers().join(", ");
            invariant
                .check(&seen)
                .map_err(|broken| format!("{} ({covers}) broke: {}", broken.invariant, broken.what))?;
        }
        Ok(())
    }
}

impl Judge {
    /// The run is over: every invariant's last look, at what an observer saw of it once its quiet phase was over, with
    /// no handle to the run.
    pub fn at_the_end(&self, seen: Snapshot) -> Result<(), Failure> {
        for invariant in &self.invariants {
            let covers = invariant.covers().join(", ");
            invariant.at_the_end(&seen).map_err(|broken| Failure {
                seed: seen.seed,
                transition: seen.transition,
                message: format!(
                    "{} ({covers}) broke at the run's end: {}",
                    broken.invariant, broken.what
                ),
                trace: seen.trace.clone(),
            })?;
        }
        // The audit looks again, by its same rules, at every answer the client heard, the quiet phase's among them.
        super::audit::after_the_quiet_phase(&seen).map_err(|message| Failure {
            seed: seen.seed,
            transition: seen.transition,
            message,
            trace: seen.trace.clone(),
        })
    }
}

/// One storm's run: production's nodes under the seed's faults, and the judge that watches them.
pub struct Run {
    pub sim: Sim<ServedMachine>,
    pub judge: Judge,
    pub swarm: Swarm,
    draw: Schedule,
    asked: u64,
    /// Each actor a caller has written to, with its app's place, its record's type and its id.
    written: Vec<(String, (Place, String, String))>,
}

impl Run {
    /// The seed's cluster up, holding the storm's apps.
    pub fn start(seed: u64) -> Result<Self, Ending> {
        Self::start_holding(seed, vec![])
    }

    /// The seed's cluster up, holding the storm's apps and also each of these at its place, as each node is started with
    /// every app's bundles: a written schedule's own app, which the storm's mix never asks of.
    pub fn start_holding(seed: u64, more: Vec<(Place, apps::Loaded)>) -> Result<Self, Ending> {
        let swarm = Swarm::of(seed);
        let refused = |why: String| Ending::failed(String::new(), why);
        let (counter, relay) = (apps::counter().map_err(refused)?, apps::relay().map_err(refused)?);
        // Each tenant holds a counter and a relay, as each node is started with every app's bundles.
        let mut held = vec![];
        let mut served = vec![];
        for tenant in &swarm.tenants {
            held.push((tenant.counter.control(), counter.bundle.clone()));
            held.push((tenant.relay.control(), relay.bundle.clone()));
            served.push((tenant.counter.control(), counter.hash.clone()));
            served.push((tenant.relay.control(), relay.hash.clone()));
        }
        let mut loaded = vec![(counter.hash, counter.app), (relay.hash, relay.app)];
        for (place, app) in more {
            held.push((place.control(), app.bundle));
            served.push((place.control(), app.hash.clone()));
            loaded.push((app.hash, app.app));
        }
        let options = Options {
            nodes: swarm.nodes.clone(),
            apps: held,
            ..Options::default()
        };
        let mut judge = Judge {
            invariants: invariant::every(),
            heard: vec![],
            asking: None,
            actors: vec![],
            apps: loaded,
            served,
            listened: None,
        };
        let sim = Sim::<ServedMachine>::start(seed, options, &mut judge)
            .map_err(|failure| Ending::failed(failure.trace, failure.message))?;
        Ok(Self {
            sim,
            judge,
            swarm,
            draw: Schedule::stream(seed, "suite storm steps"),
            asked: 0,
            written: vec![],
        })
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

    /// One try of exactly this node at its door, sent now and nothing waited for, as a written schedule sends one: what
    /// comes of it comes under what runs next. It is kept among what the client asked, with nothing heard of it, since
    /// it waited for nothing; a schedule that means to hear its end asks it again under its key.
    pub fn send_now(&mut self, node: u64, request: &Request) -> Result<(), Failure> {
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
            to: To::Prefer(node),
            ended: None,
        });
        let sent = client::send_now(&mut self.sim, &mut self.judge, node, ask);
        let heard = self.judge.asking.take();
        self.judge.heard.extend(heard);
        sent
    }

    /// One step of those `allowed` that moves work along, if there is one, with the seed's faults drawn after it while the
    /// run's faults are on, as `Sim::drive` draws them: a schedule holds back one kind of step this way and nothing else.
    /// Returns whether it took one.
    pub fn drive_one(&mut self, allowed: impl Fn(&Step) -> bool) -> Result<bool, Failure> {
        let before = self.sim.world().transition();
        self.sim
            .drive(&mut self.judge, allowed, |world| world.transition() > before)
    }

    /// What an observer sees now, as the invariants see it after each step, read by `look`.
    pub fn observed<T>(&self, look: impl FnOnce(&Observed<'_>) -> T) -> T {
        let world = self.sim.world();
        let judge = &self.judge;
        let seen = Observed::of(
            &world,
            (&judge.heard, judge.asking.as_ref()),
            &judge.actors,
            (&judge.apps, &judge.served),
        );
        look(&seen)
    }

    /// This many steps of the seed's own schedule, its faults among them.
    pub fn steps(&mut self, steps: usize) -> Result<(), Failure> {
        self.sim.run_for(steps, &mut self.judge)
    }

    /// Each keyed ask whose last try ended with no answer, or with one that stopped before its key was looked up: it
    /// may have run, or nothing was heard of it (DST findings 185).
    #[must_use]
    pub fn open(&self) -> Vec<Heard> {
        let open = self
            .judge
            .heard
            .iter()
            .filter(|heard| heard.is == Asks::UnderItsKey && (!heard.answered() || stopped_before_its_key(heard)));
        open.cloned().collect()
    }

    /// A written schedule's caller wrote to this actor, a record of this type and id in the app at this place: the
    /// quiet phase asks it to decide a write too (`a_write`), as it asks each actor the storm's own callers wrote to.
    pub fn wrote(&mut self, actor: &str, (place, set, record): (Place, &str, &str)) {
        if !self.written.iter().any(|(name, _)| name == actor) {
            self.written
                .push((actor.to_owned(), (place, set.to_owned(), record.to_owned())));
        }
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

    /// What an observer sees of the run now, read once into plain data, for its invariants' look at its end.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        let world = self.sim.world();
        let judge = &self.judge;
        let seen = Observed::of(
            &world,
            (&judge.heard, judge.asking.as_ref()),
            &judge.actors,
            (&judge.apps, &judge.served),
        );
        // Each actor a client asked of, as the bucket's files rebuild it, for the audit's look after the quiet phase.
        let rebuilt = judge
            .actors
            .iter()
            .map(|actor| (actor.clone(), self.sim.rebuilt_rows(actor)))
            .collect();
        Snapshot::of(&seen, (self.sim.seed(), world.transition(), self.sim.trace_hash())).holding_the_bucket(rebuilt)
    }

    /// How the run ended: what broke, if anything did, its invariants' look at its end among it. A run that ends with
    /// nothing broken has that look here, as the storm's entry has it after its quiet phase, so what an invariant put
    /// off till a later look is judged before any run that holds them passes.
    #[must_use]
    pub fn ended(&self, failure: Option<Failure>) -> Ending {
        let failure = failure.or_else(|| self.judge.at_the_end(self.snapshot()).err());
        match failure {
            Some(failure) => Ending::failed(
                failure.trace,
                format!("transition {}: {}", failure.transition, failure.message),
            ),
            None => Ending::passed(self.sim.trace_hash()),
        }
    }
}

/// An answer that says its try stopped before its key was looked up, which settles nothing of the ask (DST findings 185).
fn stopped_before_its_key(heard: &Heard) -> bool {
    matches!(
        &heard.ended,
        Some(Event::Answered { reply, .. }) if matches!(MoveReply::from_bytes(reply), Ok(MoveReply::BeforeItsKey { .. }))
    )
}
