//! What the under-faults part of these scenarios shares: a workload the seed draws, of tenants, bindings,
//! rotations and apps, on real platform logs under the seed's faults. It asserts only what holds whatever
//! the faults did, so a request that goes unanswered changes what it may later see and nothing else. The
//! script beside it asserts what must happen. This asserts that what is answered stays true.
use super::script::{
    Caller, Watch, bind_input, claim_input, get_field, input, key_version, pair_input, person, rotate_input, text,
    the_platform, user,
};
use crate::Ending;
use crate::workload::{ending, folded, run_seed};
use std::collections::{BTreeMap, BTreeSet};
use temper_kernel::platform::{
    AppId, CLUSTER_LOG, IssuerAudience, PlatformAction, PlatformMachine, PlatformRefusal, PlatformReply,
    PlatformRequest, TenantId, Value, app_in, app_value, field, tenant_in,
};
use temper_sim::{Event, NodeView, Options, Request, Scenario, Schedule, World};

/// How many requests one seed's workload sends.
const ASKS: u64 = 80;
/// How many it keeps out at once. Each ask is drawn from what earlier answers made, so with no limit nearly
/// all of them are create-tenant, sent before anything has been answered.
const MOST_OUT: usize = 3;
/// How many turns it waits with that many out before it stops counting the oldest, which may never end.
const MOST_TURNS_WAITING: u64 = 100;
/// From this many asks left, a run keeps asking to delete an app until one delete is answered, on every fourth
/// ask. Left to the draw alone, a look can go 32 seeds without one.
const DELETE_AN_APP_FROM: u64 = ASKS / 2;
/// The same for a tenant, on the asks between, and later, so that an app's delete goes first.
const DELETE_A_TENANT_FROM: u64 = ASKS / 4;
/// Once a tenant's delete is answered, one ask in this many goes to its log, while the faults are on.
const ASK_THE_DELETED_ONE_IN: usize = 3;
/// How many steps a run of the look takes, for its asks to go out a few at a time and be answered.
pub const LOOK_STEPS: usize = 3_000;
/// A look runs at least this many seeds, and goes on to the most for as long as it has not seen enough.
const LEAST_SEEDS: u64 = 2;
const MOST_SEEDS: u64 = 32;
/// Who holds apps in every tenant here.
const PEOPLE: [&str; 2] = ["ann", "bob"];

/// What the answers of a run showed. The script holds what must happen. These say the look was not empty.
#[derive(Clone, Copy, Debug, Default)]
pub struct Shown {
    pub tenants_made: u64,
    pub bound: u64,
    pub rotated: u64,
    pub keys_read_after_rotation: u64,
    pub apps_made: u64,
    pub apps_renamed: u64,
    pub apps_deleted: u64,
    pub tenants_deleted: u64,
    /// Asks sent after an answered delete that were refused.
    pub gone_refused: u64,
    /// Asks of a tenant's log after its answered delete, refused as gone while the faults were still on.
    pub deleted_tenant_refused_under_faults: u64,
    pub restores_checked: u64,
    pub views_read: u64,
}
impl Shown {
    fn add(&mut self, other: Self) {
        self.tenants_made += other.tenants_made;
        self.bound += other.bound;
        self.rotated += other.rotated;
        self.keys_read_after_rotation += other.keys_read_after_rotation;
        self.apps_made += other.apps_made;
        self.apps_renamed += other.apps_renamed;
        self.apps_deleted += other.apps_deleted;
        self.tenants_deleted += other.tenants_deleted;
        self.gone_refused += other.gone_refused;
        self.deleted_tenant_refused_under_faults += other.deleted_tenant_refused_under_faults;
        self.restores_checked += other.restores_checked;
        self.views_read += other.views_read;
    }
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    ToClaim,
    Claiming,
    ToBind { claim: u64 },
    Binding,
    Bound,
}

#[derive(Debug)]
struct AppView {
    id: AppId,
    owner: &'static str,
    gone: bool,
}

#[derive(Debug)]
struct TenantView {
    id: TenantId,
    log: String,
    pair: IssuerAudience,
    stage: Stage,
    /// The key set the latest answered rotation or binding gave.
    answered_version: u64,
    newest_version: u64,
    /// Rotations nobody answered, any of which may land at any time.
    in_doubt: BTreeSet<u64>,
    rotating: bool,
    apps: Vec<AppView>,
    gone: bool,
}

/// What a request was, for reading its answer.
#[derive(Clone, Copy, Debug)]
enum Sent {
    CreateTenant,
    Claim { tenant: usize },
    Bind { tenant: usize, claim: u64 },
    Rotate { tenant: usize, version: u64 },
    ReadKeys { tenant: usize, at_least: u64, gone: bool },
    CreateApp { tenant: usize, owner: &'static str },
    DeleteApp { tenant: usize, app: usize },
    ReadApp { tenant: usize, app: usize, gone: bool },
    DeleteTenant { tenant: usize },
    RenameApp,
    OfADeletedTenant,
}

/// The workload and what it checks of the answers.
#[derive(Debug)]
struct Load {
    asks_left: u64,
    next_key: u64,
    next_title: u64,
    tenants: Vec<TenantView>,
    /// By key, the log each request was meant for, and what it was.
    sent: BTreeMap<u64, (String, Sent)>,
    /// The keys sent that have not ended.
    out: BTreeSet<u64>,
    turns_waiting: u64,
    /// The run's faults have ended, so a refusal now says nothing of them.
    faults_over: bool,
    watch: Watch,
    shown: Shown,
}

impl Load {
    fn new() -> Self {
        Self {
            asks_left: ASKS,
            next_key: 0,
            next_title: 0,
            tenants: vec![],
            sent: BTreeMap::new(),
            out: BTreeSet::new(),
            turns_waiting: 0,
            faults_over: false,
            watch: Watch::default(),
            shown: Shown::default(),
        }
    }

    fn fresh_pair(&mut self) -> IssuerAudience {
        self.next_title += 1;
        IssuerAudience {
            issuer: format!("https://t{}.example/people", self.next_title),
            audience: "records".to_owned(),
        }
    }

    fn request(
        &mut self,
        log: String,
        who: &Caller,
        action: PlatformAction,
        input: Vec<(String, Value)>,
        sent: Sent,
    ) -> Option<Request> {
        self.next_key += 1;
        let request = PlatformRequest {
            key: self.next_key,
            action,
            input,
            principal: who.principal.clone(),
            verified_under: who.verified_under.clone(),
        };
        let body = request.to_bytes().ok()?;
        self.sent.insert(self.next_key, (log.clone(), sent));
        self.out.insert(self.next_key);
        Some(Request { actor: log, body })
    }

    fn create_tenant(&mut self) -> Option<Request> {
        let platform = the_platform();
        self.request(
            CLUSTER_LOG.to_owned(),
            &platform,
            PlatformAction::CreateTenant,
            vec![],
            Sent::CreateTenant,
        )
    }

    fn bind_next(&mut self, tenant: usize) -> Option<Request> {
        let platform = the_platform();
        let view = &mut self.tenants[tenant];
        let (pair, id, log) = (view.pair.clone(), view.id, view.log.clone());
        match view.stage {
            Stage::ToClaim => {
                view.stage = Stage::Claiming;
                self.request(
                    CLUSTER_LOG.to_owned(),
                    &platform,
                    PlatformAction::ClaimPair,
                    claim_input(&pair, id),
                    Sent::Claim { tenant },
                )
            }
            Stage::ToBind { claim } => {
                view.stage = Stage::Binding;
                self.request(
                    log,
                    &platform,
                    PlatformAction::BindIssuer,
                    bind_input(&pair, 1, true, false, claim),
                    Sent::Bind { tenant, claim },
                )
            }
            Stage::Claiming | Stage::Binding | Stage::Bound => None,
        }
    }

    fn read_keys(&mut self, tenant: usize) -> Option<Request> {
        let platform = the_platform();
        let view = &self.tenants[tenant];
        let (pair, log) = (view.pair.clone(), view.log.clone());
        let sent = Sent::ReadKeys {
            tenant,
            at_least: view.answered_version,
            gone: view.gone,
        };
        self.request(log, &platform, PlatformAction::ReadBinding, pair_input(&pair), sent)
    }

    fn read_app(&mut self, tenant: usize, app: usize) -> Option<Request> {
        let platform = the_platform();
        let view = &self.tenants[tenant];
        let log = view.log.clone();
        let id = view.apps[app].id;
        let gone = view.gone || view.apps[app].gone;
        self.request(
            log,
            &platform,
            PlatformAction::ReadApp,
            input([(field::APP, app_value(id))]),
            Sent::ReadApp { tenant, app, gone },
        )
    }

    fn delete_app(&mut self, tenant: usize, app: usize, rng: &mut Schedule) -> Option<Request> {
        let view = &self.tenants[tenant];
        let (log, pair, id, owner) = (
            view.log.clone(),
            view.pair.clone(),
            view.apps[app].id,
            view.apps[app].owner,
        );
        let who = if rng.choose(2) == 0 {
            person(owner, &pair)
        } else {
            the_platform()
        };
        self.request(
            log,
            &who,
            PlatformAction::DeleteApp,
            input([(field::APP, app_value(id))]),
            Sent::DeleteApp { tenant, app },
        )
    }

    fn delete_tenant(&mut self, tenant: usize) -> Option<Request> {
        let log = self.tenants[tenant].log.clone();
        self.request(
            log,
            &the_platform(),
            PlatformAction::DeleteTenant,
            vec![],
            Sent::DeleteTenant { tenant },
        )
    }

    fn rename_app(&mut self, tenant: usize, app: usize) -> Option<Request> {
        self.next_title += 1;
        let readable = format!("renamed{}", self.next_title);
        let view = &self.tenants[tenant];
        let (log, id, who) = (
            view.log.clone(),
            view.apps[app].id,
            person(view.apps[app].owner, &view.pair),
        );
        self.request(
            log,
            &who,
            PlatformAction::RenameApp,
            input([(field::APP, app_value(id)), (field::READABLE_NAME, text(&readable))]),
            Sent::RenameApp,
        )
    }

    /// An ask of a tenant whose delete was answered, if the seed says so: a read or a move, and whoever holds its log
    /// now, it is gone.
    fn ask_a_deleted_tenant(&mut self, rng: &mut Schedule) -> Option<Request> {
        let gone: Vec<usize> = (0..self.tenants.len()).filter(|t| self.tenants[*t].gone).collect();
        if gone.is_empty() || rng.choose(ASK_THE_DELETED_ONE_IN) != 0 {
            return None;
        }
        let view = &self.tenants[gone[rng.choose(gone.len())]];
        let (log, pair) = (view.log.clone(), view.pair.clone());
        let (who, action, asked) = match rng.choose(3) {
            0 => (the_platform(), PlatformAction::ReadBinding, pair_input(&pair)),
            1 => (the_platform(), PlatformAction::RotateKeys, rotate_input(&pair, 1)),
            _ => (
                person(PEOPLE[rng.choose(PEOPLE.len())], &pair),
                PlatformAction::CreateApp,
                input([(field::READABLE_NAME, text("after_its_delete"))]),
            ),
        };
        self.request(log, &who, action, asked, Sent::OfADeletedTenant)
    }

    /// A delete this run has not had answered yet, if this ask is one that goes for it.
    fn owed_delete(&mut self, live: &[usize], rng: &mut Schedule) -> Option<Request> {
        let left = self.asks_left;
        if left.is_multiple_of(4) && left <= DELETE_AN_APP_FROM && self.shown.apps_deleted == 0 {
            let in_a_tenant = |tenant: &usize| {
                let apps = self.tenants[*tenant].apps.iter().enumerate();
                let there = apps.filter(|(_, app)| !app.gone);
                there.map(|(app, _)| (*tenant, app)).collect::<Vec<_>>()
            };
            let apps: Vec<(usize, usize)> = live.iter().flat_map(in_a_tenant).collect();
            let (tenant, app) = *apps.get(rng.choose(apps.len().max(1)))?;
            return self.delete_app(tenant, app, rng);
        }
        if left % 4 == 2 && left <= DELETE_A_TENANT_FROM && self.shown.tenants_deleted == 0 {
            let tenant = *live.get(rng.choose(live.len().max(1)))?;
            return self.delete_tenant(tenant);
        }
        None
    }

    /// One thing the seed picks to do in a tenant whose binding is bound.
    fn in_a_bound_tenant(&mut self, tenant: usize, rng: &mut Schedule) -> Option<Request> {
        let log = self.tenants[tenant].log.clone();
        let pair = self.tenants[tenant].pair.clone();
        let platform = the_platform();
        let apps = self.tenants[tenant].apps.len();
        match rng.choose(16) {
            0..=3 if !self.tenants[tenant].rotating => {
                let view = &mut self.tenants[tenant];
                view.newest_version += 1;
                view.rotating = true;
                let version = view.newest_version;
                self.request(
                    log,
                    &platform,
                    PlatformAction::RotateKeys,
                    rotate_input(&pair, version),
                    Sent::Rotate { tenant, version },
                )
            }
            4..=6 => {
                let owner = PEOPLE[rng.choose(PEOPLE.len())];
                self.next_title += 1;
                let readable = format!("app{}", self.next_title);
                self.request(
                    log,
                    &person(owner, &pair),
                    PlatformAction::CreateApp,
                    input([(field::READABLE_NAME, text(&readable))]),
                    Sent::CreateApp { tenant, owner },
                )
            }
            7 if apps > 0 => {
                let app = rng.choose(apps);
                self.delete_app(tenant, app, rng)
            }
            8..=10 if apps > 0 => {
                let app = rng.choose(apps);
                self.read_app(tenant, app)
            }
            11 if rng.choose(4) == 0 => self.delete_tenant(tenant),
            12 if apps > 0 => {
                let app = rng.choose(apps);
                self.rename_app(tenant, app)
            }
            _ => self.read_keys(tenant),
        }
    }

    /// What an answer changes of what later answers must show, and what it must show itself.
    fn answered(&mut self, sent: Sent, reply: &PlatformReply) -> Result<(), String> {
        let applied = matches!(reply, PlatformReply::Applied { .. });
        match (sent, reply) {
            (Sent::CreateTenant, PlatformReply::Applied { made, .. }) => {
                let (Some(id), Some(Value::Text(log))) = (
                    get_field(made, field::TENANT).and_then(tenant_in),
                    get_field(made, field::LOG),
                ) else {
                    return Err(format!("a new tenant's reply names no id and log: {made:?}"));
                };
                let (id, log) = (id, log.clone());
                let pair = self.fresh_pair();
                self.tenants.push(TenantView {
                    id,
                    log: log.to_string(),
                    pair,
                    stage: Stage::ToClaim,
                    answered_version: 1,
                    newest_version: 1,
                    in_doubt: BTreeSet::new(),
                    rotating: false,
                    apps: vec![],
                    gone: false,
                });
                self.shown.tenants_made += 1;
            }
            (Sent::Claim { tenant }, PlatformReply::Applied { position, .. }) => {
                self.tenants[tenant].stage = Stage::ToBind { claim: *position };
            }
            (Sent::Claim { tenant } | Sent::Bind { tenant, .. }, PlatformReply::Refused { .. }) => {
                // Asked before under this pair with no answer, say. A new one starts clean.
                self.tenants[tenant].pair = self.fresh_pair();
                self.tenants[tenant].stage = Stage::ToClaim;
            }
            (Sent::Bind { tenant, .. }, PlatformReply::Applied { .. }) => {
                self.tenants[tenant].stage = Stage::Bound;
                self.shown.bound += 1;
            }
            (Sent::Rotate { tenant, version }, _) => {
                let view = &mut self.tenants[tenant];
                view.rotating = false;
                if applied {
                    view.answered_version = view.answered_version.max(version);
                    self.shown.rotated += 1;
                }
            }
            (Sent::ReadKeys { tenant, at_least, gone }, PlatformReply::Found { fact, .. }) => {
                if gone {
                    return Err(format!("a deleted tenant's binding was read: {fact:?}"));
                }
                let version = get_field(fact, field::KEYS)
                    .and_then(key_version)
                    .ok_or_else(|| format!("a binding's read names no keys: {fact:?}"))?;
                if version < at_least && !self.tenants[tenant].in_doubt.contains(&version) {
                    return Err(format!(
                        "key k{version} came back: k{at_least} had already been answered when this read began"
                    ));
                }
                if at_least > 1 {
                    self.shown.keys_read_after_rotation += 1;
                }
            }
            (Sent::ReadKeys { gone: true, .. } | Sent::ReadApp { gone: true, .. }, PlatformReply::Refused { .. }) => {
                self.shown.gone_refused += 1
            }
            (Sent::CreateApp { tenant, owner }, PlatformReply::Applied { made, .. }) => {
                let id = get_field(made, field::APP)
                    .and_then(app_in)
                    .ok_or_else(|| format!("a new app's reply names no id: {made:?}"))?;
                self.tenants[tenant].apps.push(AppView { id, owner, gone: false });
                self.shown.apps_made += 1;
            }
            (Sent::RenameApp, PlatformReply::Applied { .. }) => self.shown.apps_renamed += 1,
            (Sent::DeleteApp { tenant, app }, PlatformReply::Applied { .. }) => {
                self.tenants[tenant].apps[app].gone = true;
                self.shown.apps_deleted += 1;
            }
            (Sent::ReadApp { tenant, app, gone }, PlatformReply::Found { fact, .. }) => {
                if gone {
                    return Err(format!("a deleted app was read: {fact:?}"));
                }
                let installed_by = get_field(fact, field::INSTALLING_OWNER);
                let owner = self.tenants[tenant].apps[app].owner;
                if installed_by != Some(&user(owner)) {
                    return Err(format!("{owner}'s app reads as installed by {installed_by:?}"));
                }
            }
            (Sent::DeleteTenant { tenant }, PlatformReply::Applied { .. }) => {
                self.tenants[tenant].gone = true;
                self.shown.tenants_deleted += 1;
            }
            (
                Sent::OfADeletedTenant,
                PlatformReply::Refused {
                    reason: PlatformRefusal::Gone,
                    ..
                },
            ) => {
                self.shown.deleted_tenant_refused_under_faults += u64::from(!self.faults_over);
            }
            (Sent::OfADeletedTenant, other) => {
                return Err(format!("a deleted tenant's log answered {other:?}"));
            }
            _ => {}
        }
        Ok(())
    }

    /// Nobody heard what it did, so it may have done it, then or later.
    fn not_answered(&mut self, sent: Sent) {
        self.ended_unheard(sent);
        if let Sent::Rotate { tenant, version } = sent {
            self.tenants[tenant].in_doubt.insert(version);
        }
    }

    /// What was waiting on this ask, which told nothing of the log it meant, may go on.
    fn ended_unheard(&mut self, sent: Sent) {
        match sent {
            Sent::Claim { tenant } => self.tenants[tenant].stage = Stage::ToClaim,
            Sent::Bind { tenant, claim } => self.tenants[tenant].stage = Stage::ToBind { claim },
            Sent::Rotate { tenant, .. } => self.tenants[tenant].rotating = false,
            _ => {}
        }
    }

    /// With the faults over: each log read once more, by what the answers so far say it must hold.
    fn last_looks(&mut self) -> Vec<Request> {
        let mut looks = vec![];
        for tenant in 0..self.tenants.len() {
            looks.extend(self.read_keys(tenant));
            for app in 0..self.tenants[tenant].apps.len() {
                looks.extend(self.read_app(tenant, app));
            }
        }
        looks
    }
}

impl Scenario for Load {
    fn next_request(&mut self, rng: &mut Schedule) -> Option<Request> {
        if self.asks_left == 0 {
            return None;
        }
        if self.out.len() >= MOST_OUT {
            self.turns_waiting += 1;
            if self.turns_waiting < MOST_TURNS_WAITING {
                return None;
            }
            self.out.pop_first();
        }
        self.turns_waiting = 0;
        self.asks_left -= 1;
        let live: Vec<usize> = (0..self.tenants.len()).filter(|t| !self.tenants[*t].gone).collect();
        if let Some(delete) = self.owed_delete(&live, rng) {
            return Some(delete);
        }
        if let Some(ask) = self.ask_a_deleted_tenant(rng) {
            return Some(ask);
        }
        if live.is_empty() || rng.choose(16) == 0 {
            return self.create_tenant();
        }
        let tenant = live[rng.choose(live.len())];
        if let Stage::Bound = self.tenants[tenant].stage {
            self.in_a_bound_tenant(tenant, rng)
        } else {
            self.bind_next(tenant).or_else(|| self.read_keys(tenant))
        }
    }

    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        self.watch.heard(event)?;
        let read_key = |body: &[u8]| {
            PlatformRequest::from_bytes(body)
                .map(|request| request.key)
                .map_err(|error| format!("a platform request did not read: {}", error.0))
        };
        match event {
            Event::Answered { actor, body, reply, .. } => {
                let reply = PlatformReply::from_bytes(reply)
                    .map_err(|error| format!("a platform reply did not read: {}", error.0))?;
                let key = read_key(body)?;
                self.out.remove(&key);
                match self.sent.get(&key).cloned() {
                    Some((meant, sent)) if meant == *actor => self.answered(sent, &reply)?,
                    Some((meant, _)) => return Err(format!("{actor} answered an ask meant for {meant}")),
                    None => {}
                }
            }
            Event::NotAnswered { actor, body, .. } => {
                let key = read_key(body)?;
                self.out.remove(&key);
                match self.sent.get(&key).cloned() {
                    Some((meant, sent)) if meant == *actor => self.not_answered(sent),
                    Some((meant, _)) => return Err(format!("{actor} was sent an ask meant for {meant}")),
                    None => {}
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        self.watch.in_node(node)
    }
}

/// One seed of the workload, with its last look once the faults are over.
fn one_seed(seed: u64, options: Options, shown: &mut Shown) -> Result<String, Ending> {
    let mut load = Load::new();
    let (mut sim, failure) = run_seed::<PlatformMachine>(seed, options, &mut load);
    if failure.is_some() {
        return Err(ending(&sim, failure, Ok(())));
    }
    load.asks_left = 0;
    load.faults_over = true;
    if let Err(failure) = sim.quiet(&mut load) {
        return Err(ending(&sim, Some(failure), Ok(())));
    }
    for look in load.last_looks() {
        if let Err(failure) = sim.send(1, &look.actor, &look.body, &mut load) {
            return Err(ending(&sim, Some(failure), Ok(())));
        }
        if let Err(failure) = sim.drive(&mut load, |_| true, |_| false) {
            return Err(ending(&sim, Some(failure), Ok(())));
        }
    }
    load.shown.restores_checked = load.watch.restores_checked;
    load.shown.views_read = load.watch.views_read;
    shown.add(load.shown);
    Ok(sim.trace_hash())
}

/// Seeds from this one under these options, until they have shown what this scenario looks for.
pub fn look(seed: u64, options: fn() -> Options, enough: fn(&Shown) -> Result<(), String>) -> Ending {
    let mut shown = Shown::default();
    let mut hashes = vec![];
    for one in seed..seed.saturating_add(MOST_SEEDS) {
        match one_seed(one, options(), &mut shown) {
            Ok(hash) => hashes.push(hash),
            Err(mut failed) => {
                hashes.push(failed.trace);
                failed.trace = folded(&hashes);
                return failed;
            }
        }
        if one.saturating_sub(seed) + 1 >= LEAST_SEEDS && enough(&shown).is_ok() {
            break;
        }
    }
    let trace = folded(&hashes);
    match enough(&shown) {
        Ok(()) => Ending::passed(trace),
        Err(said) => Ending::failed(
            trace,
            format!("over {} seeds under faults {said}: {shown:?}", hashes.len()),
        ),
    }
}
