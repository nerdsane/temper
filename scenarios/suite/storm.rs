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
use temper_kernel::served::ServedMachine;
use temper_sim::{Failure, Options, Request, Scenario, Schedule, Sim, Step, World};

use super::apps;
use super::invariant::{self, Heard, Invariant, Observed};
use crate::Ending;
use crate::client::{self, Ask, Asked, Asks, To, Way};

/// How many nodes a seed's cluster has, each as likely: a storm draw.
const NODES: [u64; 3] = [3, 4, 5];
/// How many steps a storm draws, each as likely: a storm draw.
const STEPS: [usize; 3] = [40, 80, 160];
/// How many records of each app a storm's callers ask of, each as likely: a storm draw.
const RECORDS: [usize; 3] = [2, 4, 8];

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
    kinds: Vec<(Kind, u32)>,
}

impl Swarm {
    /// This seed's storm.
    #[must_use]
    pub fn of(seed: u64) -> Self {
        let mut draw = Schedule::stream(seed, "suite storm");
        let count = NODES[draw.choose(NODES.len())];
        let steps = STEPS[draw.choose(STEPS.len())];
        let records = RECORDS[draw.choose(RECORDS.len())];
        let kinds = KINDS
            .iter()
            .map(|(kind, weight)| (*kind, weight.saturating_mul(SCALES[draw.choose(SCALES.len())])))
            .collect();
        Self {
            nodes: (1..=count).collect(),
            steps,
            records,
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

/// One storm's run: production's nodes under the seed's faults, and the judge that watches them.
pub struct Run {
    pub sim: Sim<ServedMachine>,
    pub judge: Judge,
    pub swarm: Swarm,
    draw: Schedule,
    asked: u64,
}

impl Run {
    /// The seed's cluster up, holding the storm's apps.
    pub fn start(seed: u64) -> Result<Self, Ending> {
        let swarm = Swarm::of(seed);
        let counter = apps::counter().map_err(|why| Ending::failed(String::new(), why))?;
        let served = (counter.hash.clone(), counter.app.clone());
        let options = Options {
            nodes: swarm.nodes.clone(),
            bundle: Some(counter.bundle),
            ..Options::default()
        };
        let mut judge = Judge {
            invariants: invariant::every(),
            heard: vec![],
            asking: None,
            actors: vec![],
            apps: vec![served],
        };
        let sim = Sim::<ServedMachine>::start(seed, options, &mut judge)
            .map_err(|failure| Ending::failed(failure.trace, failure.message))?;
        Ok(Self {
            sim,
            judge,
            swarm,
            draw: Schedule::stream(seed, "suite storm steps"),
            asked: 0,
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
        apps::counter_move(actor, "bump", vec![("amount".to_owned(), apps::int(1))], &key).ok()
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

    /// A caller's next request: a move of one of the storm's records, under a key of its own.
    fn a_request(&mut self) -> Option<Request> {
        self.asked = self.asked.saturating_add(1);
        let record = format!("counter-{}", self.draw.choose(self.swarm.records.max(1)));
        let key = format!("storm-{}", self.asked);
        let (action, input) = match self.draw.choose(3) {
            0 => ("start", vec![("from_count".to_owned(), apps::int(0))]),
            1 => ("bump", vec![("amount".to_owned(), apps::int(1))]),
            _ => ("stop", vec![]),
        };
        apps::counter_move(&record, action, input, &key).ok()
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

/// One seed's storm, judged after every step.
pub fn run(seed: u64) -> Ending {
    let mut run = match Run::start(seed) {
        Ok(run) => run,
        Err(ending) => return ending,
    };
    let failure = run.storm().err();
    run.ended(failure)
}
