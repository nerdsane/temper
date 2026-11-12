//! The storm runner, after temperd's own DST storms (vendor/temperd/crates/dst/src/scenarios/swarm.rs). A seed draws
//! its run: how many nodes, which apps are loaded, the mix of steps and how many there are. Each step is one draw: a
//! caller's request through the one client (crates/temper-scenarios/src/client.rs) at a node's real door, or a step of
//! the seed's own schedule, which draws the faults of the simulator's fault model by its weights, or a request of the
//! install path the storm has not yet heard go through: the platform making a tenant or binding its issuer, a person
//! making an app, or proposing its bundle, each by a caller who sends it again under its key after a `503`, as a real
//! operator does, for as long as a node promises its caller of an ask. What a fault kept from going through at the
//! start is drawn again later. The storm's own steps count from its first app installed through the front, after a
//! setup that draws the storm's own mix of steps under the same faults for as many requests of the install path as the
//! seed draws, as it draws the storm's length; a setup that installs nothing in that many fails the seed. Every
//! invariant (`invariant::every`) is checked after every transition of the run,
//! whatever took it.
use core::net::{IpAddr, Ipv4Addr};
use temper_ir::kinds::App;
use temper_kernel::commit::MoveReply;
use temper_kernel::platform::PlatformMachine;
use temper_sim::outside::Outside;
use temper_sim::{BundleStore, Event, Failure, Options, Request, Scenario, Schedule, Sim, Step, VaultAt, World};

use super::apps::{self, Loaded, Place};
use super::caller::{Claims, Issuer};
use super::front::{self, Front};
use super::invariant::{self, Heard, Invariant, Observed, Snapshot};
use crate::Ending;
use crate::client::{self, Ask, Asked, Asks, To, Way};
use temper_ir::kinds::principal::CallerKind;
use temper_kernel::start::{ConfiguredIssuer, OperatorConfig};

/// How many nodes a seed's cluster has, each as likely: a storm draw.
const NODES: [u64; 3] = [3, 4, 5];
/// How many steps a storm draws, each as likely, and how many requests of the install path its setup may make before
/// them: a storm draw.
const STEPS: [usize; 3] = [40, 80, 160];
/// How many tries the storm's setup makes at the install path before it says nothing was installed, the first counting the
/// start's own pass (`found`) and each of up to its drawn number of requests (STEPS). One, as the setup has always had:
/// more tries raise this bound, which is held for Sesh (run/held-for-sesh.md in the records, with the measure that would
/// set it).
const SETUP_TRIES: usize = 1;
/// How many records of each app a storm's callers ask of, each as likely: a storm draw.
const RECORDS: [usize; 3] = [2, 4, 8];
/// One seed in this many also holds a counter in the simulator's own run scope (tenant 1's app 1), the scope whose actors
/// the assertion library once named two ways (DST-FINDINGS 178), so that path stays judged: a storm draw. It is held as a
/// node is started with an app's bundle, since no install mints that scope.
const RUN_SCOPE_ONE_IN: usize = 4;
/// The simulator's own run scope, tenant 1's app 1 (crates/temper-sim's `RUN_APP`): a name, not a bound.
const RUN_SCOPE: Place = Place { tenant: 1, app: 1 };
/// How many tenants the platform makes in a seed's cluster, each with one counter and one relay: a storm draw.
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
    /// The next request of the install path, but a bundle's, that has not yet gone through: the platform making a
    /// tenant or binding its issuer, or a person making an app. With none left it is a step of the seed's schedule.
    Install,
    /// The next proposal of a made app's bundle that has not yet gone through. With none left it is a step of the
    /// seed's schedule.
    Deploy,
}

/// How often a storm draws each kind, out of 11,000, before its seed scales the mix: a storm draw.
const KINDS: [(Kind, u32); 4] = [
    (Kind::Request, 2_000),
    (Kind::Schedule, 8_000),
    (Kind::Install, 500),
    (Kind::Deploy, 500),
];
/// What a seed multiplies a kind's weight by, each as likely: a storm draw.
const SCALES: [u32; 3] = [1, 2, 4];

/// What one seed's storm turns on, from a stream of its own, so the same seed always gets the same run.
#[derive(Clone, Debug)]
pub struct Swarm {
    pub seed: u64,
    pub nodes: Vec<u64>,
    pub steps: usize,
    /// How many requests of the install path the storm's setup may make, drawn as the storm's length is, until an app
    /// is installed through the front for its callers to ask of; the storm's own steps count from then.
    pub setup: usize,
    pub records: usize,
    /// How many tenants the platform makes, each with a counter and a relay.
    pub tenants: usize,
    /// Whether the seed holds a counter in the simulator's own run scope as well.
    pub run_scope: bool,
    kinds: Vec<(Kind, u32)>,
}

/// One tenant's apps a storm's callers ask of, each by its place, as the kernel minted its ids: one a fault kept from
/// being made or installed is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tenant {
    pub counter: Option<Place>,
    pub relay: Option<Place>,
}

impl Swarm {
    /// This seed's storm.
    #[must_use]
    pub fn of(seed: u64) -> Self {
        let mut draw = Schedule::stream(seed, "suite storm");
        let count = NODES[draw.choose(NODES.len())];
        let steps = STEPS[draw.choose(STEPS.len())];
        let records = RECORDS[draw.choose(RECORDS.len())];
        let tenants = TENANTS[draw.choose(TENANTS.len())];
        let kinds = KINDS
            .iter()
            .map(|(kind, weight)| (*kind, weight.saturating_mul(SCALES[draw.choose(SCALES.len())])))
            .collect();
        let run_scope = draw.choose(RUN_SCOPE_ONE_IN) == 0;
        let setup = STEPS[draw.choose(STEPS.len())];
        Self {
            seed,
            nodes: (1..=count).collect(),
            steps,
            setup,
            records,
            tenants,
            run_scope,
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
    /// Which of `heard` a node's shell asked, for a request at its front (front.rs): its caller asks again by sending its
    /// request again under its key, as the install path does (`Run::install_the_rest`), not by the shell's ask.
    pub by_a_shell: Vec<usize>,
}

impl Scenario for Judge {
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

/// What a storm made through the front for one tenant: the tenant as its answer named it (which names its platform log
/// too), the issuer it binds to it that signs its people in, and each app made in it, by the storm's app it is and its
/// id.
#[derive(Clone, Debug)]
pub struct Made {
    pub tenant: String,
    pub issuer: Issuer,
    pub apps: Vec<(usize, String)>,
    /// The id its person goes by, as the front told them who they are (`POST /api/authorize`), once it has.
    pub person: Option<String>,
}

/// A request of the install path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Install {
    /// The platform makes a tenant.
    Tenant,
    /// The platform binds this made tenant's issuer to it.
    Issuer(usize),
    /// One of this made tenant's people makes this one of the storm's apps (`APP_NAMES`) in it.
    App(usize, usize),
    /// One of its people proposes the bundle of this one of its made apps, which the operator ran admission on first.
    Deploy(usize, usize),
    /// Its person asks the front who they are, about this one of its made apps, once its bundle is deployed.
    Whom(usize, usize),
    /// Its person writes their own per-user key of this one of its made apps, once they know who they are (S-DOOR-03,
    /// decision 192 (d) item 4): the value the request holds is sealed by the node's vault before it is answered.
    OwnKey(usize, usize),
}

/// A request of the install path the storm has not yet heard go through, under the key it was first sent with, which
/// each later try of it carries, as a real operator's does.
#[derive(Clone, Debug)]
struct Pending {
    is: Install,
    key: String,
}

/// The audience a tenant's people's credentials are for.
const AUDIENCE: &str = "records";
/// The apps the storm makes in each tenant, by readable name.
const APP_NAMES: [&str; 2] = ["counter", "relay"];
/// The handle of each person's own per-user key in each app: a name, not a bound.
const OWN_KEY: &str = "token";
/// How many letters the value of each person's own key holds, each the seed's: a size, not a bound.
const OWN_KEY_VALUE_CHARS: usize = 24;
/// The operator's object store, off every node, where each node's vault keeps the key table and the sealed values, as
/// a node is told of it (`--vault-store`): its host, the address the run's one outside world gives that name, and its
/// address with the path every object's name starts with. Names, not bounds.
const STORE_HOST: &str = "store.cluster.example";
const STORE_ADDRESS: IpAddr = IpAddr::V4(Ipv4Addr::new(93, 184, 216, 40));
const STORE: &str = "http://store.cluster.example/vault";
/// The cluster's name, one segment, which every key's object on the store is under (serve's `--bucket`): a name.
const CLUSTER: &str = "suite-cluster";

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
    /// Each tenant's installed apps, which the storm's callers ask of.
    pub places: Vec<Tenant>,
    /// The storm's apps, by `APP_NAMES`, as the one loader made them, with what admission journals on each.
    fixtures: Vec<Loaded>,
    /// What of the install path has not yet gone through.
    pending: Vec<Pending>,
    /// Each actor one of the storm's callers asked of at a node's door.
    callers: Vec<String>,
    /// How many requests of the install path the run has made, each with its tries.
    install_requests: usize,
    /// How many of them went through.
    installs_through: usize,
    /// The status the last of them was answered with, or `None` for no answer.
    last_install_heard: Option<u16>,
}

impl Run {
    /// The seed's cluster up, holding the storm's apps.
    pub fn start(seed: u64) -> Result<Self, Ending> {
        let swarm = Swarm::of(seed);
        let refused = |why: String| Ending::failed(String::new(), why);
        let (counter, relay) = (apps::counter().map_err(refused)?, apps::relay().map_err(refused)?);
        // The run scope's counter is held as a node is started with it; every other app is installed through the front.
        let held = if swarm.run_scope {
            vec![(RUN_SCOPE.control(), counter.bundle.clone())]
        } else {
            vec![]
        };
        // Each control actor whose app a node serves, with the hash of the bundle it serves: the run scope's from the
        // start, each installed app's as its deploy goes through.
        let served = if swarm.run_scope {
            vec![(RUN_SCOPE.control(), counter.hash.clone())]
        } else {
            vec![]
        };
        // Every node is configured with the platform's issuer, and its own start records it (S-CLUSTER-02).
        let platform = Issuer::drawn(seed, "https://operator.example/", 1);
        let operator = OperatorConfig {
            platform_issuer: Some(ConfiguredIssuer {
                issuer: platform.name.clone(),
                keys: platform.keys_value(),
            }),
        };
        // A node finds a bundle it was not started with where admission journals, as temper-serve's program does: in
        // a store of this storm's own, which holds what its operator admitted for each app and nothing else.
        let at = format!("admission's store of the storm of seed {seed}");
        apps::a_new_store(&at);
        let store = BundleStore {
            at: at.clone(),
            read: apps::stored,
        };
        // The run's one outside world, which every node reaches, with the operator's store in it, and the root key every
        // node is configured with, which its routes, its key table and its vault read. Each node's vault reaches the
        // store through it; the storm gives no `Options::outside`, which would turn the simulator's seam on, since serve
        // runs its node with temperd's `Config::of_a_node`, whose seam is off.
        let world = Outside::new(seed);
        world.name(STORE_HOST, vec![vec![STORE_ADDRESS]]);
        world.keeps_objects(STORE_ADDRESS);
        let root = front::cluster_root(seed);
        let options = Options {
            nodes: swarm.nodes.clone(),
            apps: held,
            operator,
            store: Some(store),
            root_key: Some(root),
            vault: Some(VaultAt {
                store: STORE.to_owned(),
                cluster: CLUSTER.to_owned(),
                world,
            }),
            ..Options::default()
        };
        let mut judge = Judge {
            invariants: invariant::every(),
            heard: vec![],
            asking: None,
            actors: vec![],
            apps: vec![
                (counter.hash.clone(), counter.app.clone()),
                (relay.hash.clone(), relay.app.clone()),
            ],
            served,
            by_a_shell: vec![],
        };
        let sim = Sim::<PlatformMachine>::start(seed, options, &mut judge)
            .map_err(|failure| Ending::failed(failure.trace, failure.message))?;
        let mut run = Self {
            sim,
            judge,
            front: Front::of(seed, root, &at),
            platform,
            made: vec![],
            draw: Schedule::stream(seed, "suite storm steps"),
            asked: 0,
            written: vec![],
            places: vec![],
            fixtures: vec![counter, relay],
            pending: vec![],
            callers: vec![],
            install_requests: 0,
            installs_through: 0,
            last_install_heard: None,
            swarm,
        };
        if run.swarm.run_scope {
            run.places.push(Tenant {
                counter: Some(RUN_SCOPE),
                relay: None,
            });
        }
        for _ in 0..run.swarm.tenants {
            run.pending_install(Install::Tenant);
        }
        run.found()
            .map_err(|failure| Ending::failed(failure.trace, failure.message))?;
        Ok(run)
    }

    /// The install path, each of its requests tried once, in its order, under the seed's faults: the platform makes each
    /// of the storm's tenants and binds its issuer, and one of that tenant's people makes each of the storm's apps in it
    /// and proposes its bundle. What a fault keeps from going through stays to be drawn again (`Kind::Install`,
    /// `Kind::Deploy`), and the storm goes on with what was made.
    fn found(&mut self) -> Result<(), Failure> {
        let mut at = 0;
        while at < self.pending.len() {
            if !self.install(at)? {
                at = at.saturating_add(1);
            }
        }
        Ok(())
    }

    /// A request of the install path, to be sent under a key of its own.
    fn pending_install(&mut self, is: Install) {
        let key = self.a_key();
        self.pending.push(Pending { is, key });
    }

    /// The first request of the install path not yet gone through that `this` takes, tried, and put at the back if it
    /// did not go through; with none, a step of the seed's own schedule.
    fn install_next(&mut self, this: impl Fn(Install) -> bool) -> Result<(), Failure> {
        let Some(at) = self.pending.iter().position(|pending| this(pending.is)) else {
            return self.steps(1);
        };
        // One that did not go through goes to the back, under its key, so the next step's try is another's: one request
        // a fault keeps failing does not keep the rest of the install path from being tried (seeds 13, 16, 24, 41, 54
        // and 59 at ea61b45a2, each of which retried its first pending request alone).
        if !self.install(at)? && at < self.pending.len() {
            let tried = self.pending.remove(at);
            self.pending.push(tried);
        }
        Ok(())
    }

    /// One request of the install path, by its tries at a node's front under its key (`at_a_door`), and what it made if
    /// it went through: then it is done, and what comes next of the install path is to be sent. Says whether it went.
    fn install(&mut self, at: usize) -> Result<bool, Failure> {
        let Some(Pending { is, key }) = self.pending.get(at).cloned() else {
            return Ok(false);
        };
        self.install_requests = self.install_requests.saturating_add(1);
        let platform = (self.platform.clone(), "platform".to_owned(), "operator".to_owned());
        let made = match is {
            Install::Tenant => None,
            Install::Issuer(tenant)
            | Install::App(tenant, _)
            | Install::Deploy(tenant, _)
            | Install::Whom(tenant, _)
            | Install::OwnKey(tenant, _) => {
                let Some(made) = self.made.get(tenant).cloned() else {
                    return Ok(false);
                };
                Some(made)
            }
        };
        let person = made.as_ref().map(|made| {
            let subject = format!("person-of-{}", made.tenant);
            (made.issuer.clone(), AUDIENCE.to_owned(), subject)
        });
        let mut headers = vec![];
        let (path, signer, body) = match (is, made.as_ref(), person) {
            (Install::Tenant, _, _) => ("/tenants".to_owned(), platform, "{}".to_owned()),
            (Install::Issuer(_), Some(made), _) => (
                format!("/tenants/{}/issuers", made.tenant),
                platform,
                made.issuer.binding(AUDIENCE),
            ),
            (Install::App(_, app), Some(_), Some(person)) => {
                let readable = APP_NAMES.get(app).copied().unwrap_or_default();
                (
                    "/apps".to_owned(),
                    person,
                    format!(r#"{{"readable_name":"{readable}"}}"#),
                )
            }
            (Install::Deploy(tenant, app), Some(made), Some(person)) => {
                let Some(place) = self.place_of(tenant, app)? else {
                    return Ok(false);
                };
                let Some(id) = made.apps.iter().find(|(made, _)| *made == app).map(|(_, id)| id) else {
                    return Ok(false);
                };
                let Some(fixture) = self.fixtures.get(app) else {
                    return Ok(false);
                };
                // The operator runs admission on the bundle for this app before its people propose it.
                apps::admit(&self.front.store, &place.actor(""), fixture);
                (format!("/apps/{id}/bundles"), person, fixture.written.clone())
            }
            (Install::Whom(_, app), Some(made), Some(person)) => {
                let Some(id) = made.apps.iter().find(|(made, _)| *made == app).map(|(_, id)| id) else {
                    return Ok(false);
                };
                (
                    "/api/authorize".to_owned(),
                    person,
                    format!(r#"{{"app":"{id}","moves":[]}}"#),
                )
            }
            (Install::OwnKey(tenant, app), Some(made), Some(person)) => {
                let (Some(id), Some(user)) = (
                    made.apps.iter().find(|(made, _)| *made == app).map(|(_, id)| id),
                    made.person.as_ref(),
                ) else {
                    return Ok(false);
                };
                // A person's first write of their key, at version 0, its value the seed's.
                headers.push((
                    temper_api::kernel_routes::VAULT_EXPECTED_HEADER.to_owned(),
                    "0".to_owned(),
                ));
                headers.push((temper_api::kernel_routes::VAULT_USER_HEADER.to_owned(), user.clone()));
                let mut drawn = Schedule::stream(self.swarm.seed, &format!("suite own key of {tenant}, {app}"));
                let value: String = (0..OWN_KEY_VALUE_CHARS)
                    .map(|_| char::from(b'a'.saturating_add(u8::try_from(drawn.choose(26)).unwrap_or(0))))
                    .collect();
                (format!("/apps/{id}/vault/{OWN_KEY}"), person, value)
            }
            _ => return Ok(false),
        };
        // A read of who one is takes no key, since it changes nothing.
        let key = if matches!(is, Install::Whom(..)) {
            String::new()
        } else {
            key
        };
        let heard = self.at_a_door(&path, (&key, &headers), &signer, &body)?;
        self.last_install_heard = heard.as_ref().map(|answer| answer.status);
        let Some(answer) = heard else {
            return Ok(false);
        };
        if !front::done(&answer) {
            return Ok(false);
        }
        self.installs_through = self.installs_through.saturating_add(1);
        self.pending.remove(at);
        self.made_by(is, &answer)?;
        Ok(true)
    }

    /// What a request of the install path that went through made, and what of the install path comes after it.
    fn made_by(&mut self, is: Install, answer: &temper_api::ApiAnswer) -> Result<(), Failure> {
        match is {
            Install::Tenant => {
                let (Some(tenant), Some(_)) = (front::said(answer, "tenant"), front::said(answer, "log")) else {
                    return Err(self.failed(format!("a made tenant's answer names no tenant or log: {answer:?}")));
                };
                let issuer = Issuer::drawn(self.swarm.seed, &format!("https://t{tenant}.example/site"), 1);
                self.made.push(Made {
                    tenant,
                    issuer,
                    apps: vec![],
                    person: None,
                });
                self.pending_install(Install::Issuer(self.made.len().saturating_sub(1)));
            }
            Install::Issuer(tenant) => {
                for app in 0..APP_NAMES.len() {
                    self.pending_install(Install::App(tenant, app));
                }
            }
            Install::App(tenant, app) => {
                let Some(id) = front::said(answer, "app") else {
                    return Err(self.failed(format!("a made app's answer names no app: {answer:?}")));
                };
                if let Some(made) = self.made.get_mut(tenant) {
                    made.apps.push((app, id));
                }
                self.pending_install(Install::Deploy(tenant, app));
            }
            Install::Deploy(tenant, app) => {
                let Some(place) = self.place_of(tenant, app)? else {
                    return Ok(());
                };
                let at = self.places.iter().position(|one| {
                    one.counter
                        .or(one.relay)
                        .is_some_and(|known| known.tenant == place.tenant)
                });
                let at = at.unwrap_or_else(|| {
                    self.places.push(Tenant {
                        counter: None,
                        relay: None,
                    });
                    self.places.len().saturating_sub(1)
                });
                if let (Some(installed), Some(fixture)) = (self.places.get_mut(at), self.fixtures.get(app)) {
                    if app == 0 {
                        installed.counter = Some(place);
                    } else {
                        installed.relay = Some(place);
                    }
                    self.judge.served.push((place.control(), fixture.hash.clone()));
                }
                self.pending_install(Install::Whom(tenant, app));
            }
            Install::Whom(tenant, app) => {
                let Some(caller) = front::said(answer, "caller") else {
                    return Err(self.failed(format!("an authorize answer names no caller: {answer:?}")));
                };
                if let Some(made) = self.made.get_mut(tenant) {
                    made.person = Some(caller);
                }
                self.pending_install(Install::OwnKey(tenant, app));
            }
            Install::OwnKey(..) => {}
        }
        Ok(())
    }

    /// The place the kernel minted for this made tenant's app, read from the ids its answers named.
    fn place_of(&self, tenant: usize, app: usize) -> Result<Option<Place>, Failure> {
        let Some(made) = self.made.get(tenant) else {
            return Ok(None);
        };
        let Some((_, id)) = made.apps.iter().find(|(made, _)| *made == app) else {
            return Ok(None);
        };
        let Ok(tenant) = u128::from_str_radix(&made.tenant, 16) else {
            return Err(self.failed(format!("a made tenant's id {} is no hex", made.tenant)));
        };
        let Ok(app) = u128::from_str_radix(id, 16) else {
            return Err(self.failed(format!("a made app's id {id} is no hex")));
        };
        Ok(Some(Place { tenant, app }))
    }

    /// One request at the front of a node, by production's shell loop, under its key, its first try at a node the seed
    /// draws and each try signed by its caller then: sent again under the same key after a `503`, by the one client's
    /// rule for a write under a key (`client::tries`), for as long as a node promises its caller of an ask. An answer
    /// that neither goes through, nor says admission is under way, nor says the node is unavailable ends the run, since
    /// the storm's own requests are well formed and under faults the API answers only 503. None is what a caller hears
    /// when no node took work in all that time.
    fn at_a_door(
        &mut self,
        path: &str,
        (key, headers): (&str, &[(String, String)]),
        (issuer, audience, subject): &(Issuer, String, String),
        body: &str,
    ) -> Result<Option<temper_api::ApiAnswer>, Failure> {
        let first = self
            .swarm
            .nodes
            .get(self.draw.choose(self.swarm.nodes.len().max(1)))
            .copied()
            .map_or(To::Any, To::Prefer);
        let Self { sim, judge, front, .. } = self;
        let heard = client::tries(
            sim,
            judge,
            first,
            |sim, judge, node| {
                let claims = Claims::of(audience, subject, sim.world().elapsed_ms());
                let mut request = front::post(path, key, Some(&issuer.signed(&claims)), body);
                request.headers.extend(headers.iter().cloned());
                front::http((sim, judge), front, node, &request)
            },
            front::unavailable,
        )?;
        if let Some(answer) = heard.as_ref()
            && !front::done(answer)
            && !front::under_way(answer)
            && !front::unavailable(answer)
        {
            return Err(self.failed(format!(
                "POST {path} was refused: {} {}",
                answer.status,
                String::from_utf8_lossy(&answer.body)
            )));
        }
        Ok(heard)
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
        if !self.callers.contains(&request.actor) {
            self.callers.push(request.actor.clone());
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

    /// Each keyed ask a caller made at a node's door whose last try ended with no answer, or with one that stopped before
    /// its key was looked up: it may have run, or nothing was heard of it (DST findings 185). A node's shell's ask for a
    /// request at its front is its caller's request's, which that caller sends again under its key (`install_the_rest`).
    #[must_use]
    pub fn open(&self) -> Vec<Heard> {
        let by_a_shell = &self.judge.by_a_shell;
        let open = self.judge.heard.iter().enumerate().filter(|(at, heard)| {
            heard.is == Asks::UnderItsKey
                && (!heard.answered() || stopped_before_its_key(heard))
                && !by_a_shell.contains(at)
        });
        open.map(|(_, heard)| heard.clone()).collect()
    }

    /// Each request of the install path not yet gone through, sent again under its key, once each, in its order: whether
    /// none is left. Its caller asks again by its request, as a real operator does.
    pub fn install_the_rest(&mut self) -> Result<bool, Failure> {
        self.found()?;
        Ok(self.pending.is_empty())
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

    /// Each actor one of the storm's callers has asked of at a node's door, each of which decides a write once the
    /// faults stop (quiet.rs). A node's shell's asks for a request at its front are its caller's request's, which goes
    /// through once the faults stop (`install_the_rest`).
    #[must_use]
    pub fn actors(&self) -> &[String] {
        &self.callers
    }

    /// The storm itself: its setup, the storm's own mix of steps until an app is installed through the front, and then
    /// each of the seed's steps, one draw at a time, under the seed's faults throughout. A setup whose tries at the
    /// install path all made their requests with no app installed fails the seed, never passes it: nothing was installed
    /// under its faults, so nothing was tested.
    pub fn storm(&mut self) -> Result<(), Failure> {
        self.set_up()?;
        for _ in 0..self.swarm.steps {
            self.a_step()?;
        }
        Ok(())
    }

    /// The storm's setup: its own mix of steps, under its faults, until an app is installed through the front.
    pub fn set_up(&mut self) -> Result<(), Failure> {
        self.set_up_until(Self::installed, "app")
    }

    /// The setup a written schedule takes, which places its race on a counter: the same, until a counter is installed
    /// through the front.
    pub fn set_up_a_counter(&mut self) -> Result<(), Failure> {
        self.set_up_until(Self::counter_installed, "counter")
    }

    /// The setup's steps until `done`. Each try makes up to the seed's drawn number of requests of the install path, the
    /// first counting the start's own pass, and the next goes on from where it left off, the faults still on. When
    /// `SETUP_TRIES` of them have not installed the `what` it waits for, it fails, naming each: nothing was installed, so
    /// nothing could be tested.
    fn set_up_until(&mut self, done: fn(&Self) -> bool, what: &str) -> Result<(), Failure> {
        let mut tries = Vec::new();
        let (mut made, mut through) = (0, 0);
        while !done(self) {
            while !done(self)
                && !self.pending.is_empty()
                && self.install_requests.saturating_sub(made) < self.swarm.setup
            {
                self.a_step()?;
            }
            if done(self) {
                break;
            }
            let next = self.pending.first().map(|pending| pending.is);
            tries.push(format!(
                "try {}: {} requests, {} through, {} still to go (next {next:?}), the last answered {}",
                tries.len().saturating_add(1),
                self.install_requests.saturating_sub(made),
                self.installs_through.saturating_sub(through),
                self.pending.len(),
                self.last_install_heard
                    .map_or_else(|| "nothing".to_owned(), |status| status.to_string()),
            ));
            if tries.len() >= SETUP_TRIES || self.pending.is_empty() {
                return Err(self.failed(format!(
                    "nothing tested: nothing installed under its faults: seed {}'s setup made {} tries at the install \
                     path, each of up to {} requests, and installed no {what} through the front, so no caller asked \
                     anything of one: {}",
                    self.swarm.seed,
                    tries.len(),
                    self.swarm.setup,
                    tries.join("; ")
                )));
            }
            (made, through) = (self.install_requests, self.installs_through);
        }
        Ok(())
    }

    /// Whether an app is installed through the front for a caller to ask of (the run scope's counter is held, not
    /// installed).
    fn installed(&self) -> bool {
        self.places
            .iter()
            .any(|tenant| through_the_front(tenant.counter) || through_the_front(tenant.relay))
    }

    /// Whether a counter is installed through the front.
    fn counter_installed(&self) -> bool {
        self.places.iter().any(|tenant| through_the_front(tenant.counter))
    }

    /// One step of the storm, of the kind its mix draws.
    fn a_step(&mut self) -> Result<(), Failure> {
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
            Kind::Install => self.install_next(|is| !matches!(is, Install::Deploy(..)))?,
            Kind::Deploy => self.install_next(|is| matches!(is, Install::Deploy(..)))?,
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
        let principal = apps::caller(tenant.counter.or(tenant.relay)?.tenant, kind);
        // A caller asks a move of an app its tenant has installed.
        let moves: Vec<usize> = [
            (tenant.counter, [0, 1, 2].as_slice()),
            (tenant.relay, [3, 4].as_slice()),
        ]
        .iter()
        .filter(|(app, _)| app.is_some())
        .flat_map(|(_, moves)| moves.iter().copied())
        .collect();
        let (place, set, action, input) = match moves.get(self.draw.choose(moves.len().max(1))).copied()? {
            0 => (
                tenant.counter?,
                COUNTER_SET,
                "start",
                vec![("from_count".to_owned(), apps::int(0))],
            ),
            1 => (
                tenant.counter?,
                COUNTER_SET,
                "bump",
                vec![("amount".to_owned(), apps::int(1))],
            ),
            2 => (tenant.counter?, COUNTER_SET, "stop", vec![]),
            3 => (tenant.relay?, DESK_SET, "open_desk", vec![]),
            _ => {
                // A runner's desk is one of its own app's, or now and then another tenant's, by its whole name.
                let desk = format!("r{}", self.draw.choose(self.swarm.records.max(1)));
                let other = if self.draw.choose(ONE_IN) == 0 {
                    self.a_tenant().and_then(|other| other.relay)
                } else {
                    None
                };
                let desk = other.map_or_else(|| desk.clone(), |relay| relay.record(DESK_SET, &desk));
                (
                    tenant.relay?,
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
        let at = self.draw.choose(self.places.len().max(1));
        self.places.get(at).copied()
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

/// A place an app came to through the front: the run scope's counter is held, not installed.
fn through_the_front(place: Option<Place>) -> bool {
    place.is_some_and(|place| place != RUN_SCOPE)
}

/// An answer that says its try stopped before its key was looked up, which settles nothing of the ask (DST findings 185).
fn stopped_before_its_key(heard: &Heard) -> bool {
    matches!(
        &heard.ended,
        Some(Event::Answered { reply, .. }) if matches!(MoveReply::from_bytes(reply), Ok(MoveReply::BeforeItsKey { .. }))
    )
}
