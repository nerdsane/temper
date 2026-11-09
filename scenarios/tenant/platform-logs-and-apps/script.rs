//! What the scripted part of these scenarios shares: real platform logs on three real nodes, asked one
//! thing at a time, with the seed choosing who calls and when a log's holder dies or stalls between asks.
use super::load;
use crate::Ending;
use crate::workload::folded;
use std::collections::{BTreeMap, BTreeSet};
use temper_kernel::MachineError;
use temper_kernel::commit::{CommitKey, CommitRecord};
use temper_kernel::keys::{KeyId, VaultKey};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::outside::OutsideChange;
use temper_kernel::platform::{
    AppId, CLUSTER_LOG, CallerKind, Int, IssuerAudience, LogPosition, Name, OpaqueId, PlatformAction, PlatformMachine,
    PlatformRefusal, PlatformReply, PlatformRequest, Principal, TenantId, Value, app_in, app_value, field, tenant_in,
    tenant_value,
};
use temper_sim::{Event, Failure, NodeView, Options, Scenario, Schedule, Sim, Step, World};

/// Past the longest lease a seed can draw, and past the 20 s a caller's keepalive gives a silent peer.
const LEASE_PASSED_MS: u64 = 25_000;
pub const NODES: [u64; 3] = [1, 2, 3];
/// How many times, with time passing, one ask is sent before it counts as never answered.
const ATTEMPTS: usize = 4;
/// One ask in this many finds its log's holder has just been replaced.
const REPLACED_ONE_IN: usize = 8;

/// Why a script ended early: what it asserted, or what the simulator's own checks found.
#[derive(Debug)]
pub enum Stop {
    Said(String),
    Sim(Failure),
}
impl From<String> for Stop {
    fn from(said: String) -> Self {
        Self::Said(said)
    }
}
impl From<&str> for Stop {
    fn from(said: &str) -> Self {
        Self::Said(said.to_owned())
    }
}
impl From<Failure> for Stop {
    fn from(failure: Failure) -> Self {
        Self::Sim(failure)
    }
}
impl From<MachineError> for Stop {
    fn from(error: MachineError) -> Self {
        Self::Said(format!("a platform form did not read: {}", error.0))
    }
}

/// A name these scenarios use, which is always well formed.
pub fn name(text: &str) -> Name {
    match Name::parse(text) {
        Ok(name) => name,
        Err(why) => panic!("{text} is no name: {why:?}"),
    }
}
pub fn text(text: &str) -> Value {
    Value::Text(text.into())
}
pub fn user(id: &str) -> Value {
    Value::User(OpaqueId::new(id.to_owned()))
}
pub fn number(position: u64) -> Value {
    Value::Int(Int::from_i128(i128::from(position)))
}
/// An input, by the names in `field`.
pub fn input<const N: usize>(fields: [(&str, Value); N]) -> Vec<(String, Value)> {
    fields.into_iter().map(|(key, value)| (key.to_owned(), value)).collect()
}

/// Who asks, as the door verified it.
#[derive(Clone, Debug)]
pub struct Caller {
    pub principal: Principal,
    pub verified_under: Option<IssuerAudience>,
}
fn verified(kind: CallerKind, id: &str, acting_for: Option<&str>, under: Option<&IssuerAudience>) -> Caller {
    Caller {
        principal: Principal::verified(
            kind,
            OpaqueId::new(id.to_owned()),
            acting_for.map(|person| OpaqueId::new(person.to_owned())),
        ),
        verified_under: under.cloned(),
    }
}
pub fn the_platform() -> Caller {
    verified(CallerKind::Platform, "platform", None, None)
}
pub fn person(id: &str, under: &IssuerAudience) -> Caller {
    verified(CallerKind::Person, id, None, Some(under))
}
pub fn agent_for(person: &str, under: &IssuerAudience) -> Caller {
    verified(
        CallerKind::AgentForPerson,
        &format!("agent-of-{person}"),
        Some(person),
        Some(under),
    )
}
pub fn agent_for_nobody(under: &IssuerAudience) -> Caller {
    verified(CallerKind::AgentForPerson, "agent-of-nobody", None, Some(under))
}
pub fn an_app(under: &IssuerAudience) -> Caller {
    verified(CallerKind::App, "some-app", None, Some(under))
}
pub fn anonymous() -> Caller {
    verified(CallerKind::Anonymous, "anonymous", None, None)
}

/// Three points on P-256, so a key set here is one any issuer could publish.
const POINTS: [(&str, &str); 3] = [
    (
        "6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296",
        "4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5",
    ),
    (
        "7cf27b188d034f7e8a52380304b51ac3c08969e277f21b35a60b48fc47669978",
        "07775510db8ed040293d9ac69f7430dbba7dade63ce982299e04b79d227873d1",
    ),
    (
        "5ecbe4d1a6330a44c8f7ef951d4bf165e6c6b721efada985fb41661bc6e7fd6c",
        "8734640c4998ff7e374b06ce1a64a2ecd82ab036384fb83d9a79b127a27d5032",
    ),
];
/// A key set of one key, whose id says which version it is.
pub fn keys(version: u64) -> Value {
    let at = usize::try_from(version).unwrap_or(0) % POINTS.len();
    let (x, y) = POINTS[at];
    Value::List(vec![Value::Record(temper_ir::sorted::SortedMap::from([
        (name("kid"), text(&format!("k{version}"))),
        (name("crv"), text("P-256")),
        (name("x"), text(x)),
        (name("y"), text(y)),
    ]))])
}
/// The version a key set holds, as [`keys`] wrote it.
pub fn key_version(value: &Value) -> Option<u64> {
    let Value::List(set) = value else { return None };
    let Some(Value::Record(key)) = set.first() else {
        return None;
    };
    let Some(Value::Text(kid)) = key.get(&name("kid")) else {
        return None;
    };
    kid.strip_prefix('k')?.parse().ok()
}

pub fn claim_input(pair: &IssuerAudience, tenant: TenantId) -> Vec<(String, Value)> {
    input([
        (field::ISSUER, text(&pair.issuer)),
        (field::AUDIENCE, text(&pair.audience)),
        (field::TENANT, tenant_value(tenant)),
    ])
}
pub fn bind_input(
    pair: &IssuerAudience,
    version: u64,
    signs_people_in: bool,
    manages_apps: bool,
    claim: u64,
) -> Vec<(String, Value)> {
    input([
        (field::ISSUER, text(&pair.issuer)),
        (field::AUDIENCE, text(&pair.audience)),
        (field::KEYS, keys(version)),
        (field::SIGNS_PEOPLE_IN, Value::Bool(signs_people_in)),
        (field::MANAGES_APPS, Value::Bool(manages_apps)),
        (field::CLAIM_POSITION, number(claim)),
    ])
}
pub fn rotate_input(pair: &IssuerAudience, version: u64) -> Vec<(String, Value)> {
    input([
        (field::ISSUER, text(&pair.issuer)),
        (field::AUDIENCE, text(&pair.audience)),
        (field::KEYS, keys(version)),
    ])
}
pub fn pair_input(pair: &IssuerAudience) -> Vec<(String, Value)> {
    input([
        (field::ISSUER, text(&pair.issuer)),
        (field::AUDIENCE, text(&pair.audience)),
    ])
}

/// The field of a reply's fact or of what a move made, if it is there.
pub fn get_field<'a>(fields: &'a BTreeMap<Name, Value>, wanted: &str) -> Option<&'a Value> {
    fields.get(&name(wanted))
}
/// The field of a reply's fact or of what a move made.
pub fn get<'a>(fields: &'a BTreeMap<Name, Value>, wanted: &str) -> Result<&'a Value, Stop> {
    fields
        .get(&name(wanted))
        .ok_or_else(|| Stop::Said(format!("no {wanted} in {fields:?}")))
}
/// Whether a commit's written records hold this value in this field: that the fact is in the log.
pub fn holds(commit: &CommitRecord, wanted: &str, value: &Value) -> bool {
    let wanted = name(wanted);
    commit
        .written
        .iter()
        .any(|written| written.fields.get(&wanted) == Some(value))
}
/// The keys a commit journaled as made.
pub fn keys_made(commit: &CommitRecord) -> Result<Vec<KeyId>, Stop> {
    let changes = commit.outside_changes()?;
    Ok(changes
        .iter()
        .filter_map(|journaled| match journaled.change() {
            OutsideChange::KeyMade { key } => Some(key.clone()),
            _ => None,
        })
        .collect())
}
/// The keys a commit journaled as destroyed.
pub fn keys_destroyed(commit: &CommitRecord) -> Result<Vec<KeyId>, Stop> {
    let changes = commit.outside_changes()?;
    Ok(changes
        .iter()
        .filter_map(|journaled| match journaled.change() {
            OutsideChange::KeyDestroyed { key } => Some(key.clone()),
            _ => None,
        })
        .collect())
}

/// By position in one log, the move an answer said committed there.
type Answered = BTreeMap<u64, (u64, Name, Principal)>;

/// The vault keys a commit journaled as sealed.
pub fn vault_keys_sealed(commit: &CommitRecord) -> Result<Vec<VaultKey>, Stop> {
    let changes = commit.outside_changes()?;
    Ok(changes
        .iter()
        .filter_map(|journaled| match journaled.change() {
            OutsideChange::VaultSealed { key } => Some(key.clone()),
            _ => None,
        })
        .collect())
}
/// A vault key scoped to an app.
pub fn vault_input(app: AppId, handle: &str) -> Vec<(String, Value)> {
    input([(field::APP, app_value(app)), (field::HANDLE, text(handle))])
}
/// A vault key scoped to one user of an app.
pub fn users_vault_input(app: AppId, who: &str, handle: &str) -> Vec<(String, Value)> {
    input([
        (field::APP, app_value(app)),
        (field::USER, user(who)),
        (field::HANDLE, text(handle)),
    ])
}

/// What a whole run has seen, which every run's checks hold it to at each event.
#[derive(Debug, Default)]
pub struct Watch {
    tenants: BTreeMap<TenantId, u64>,
    apps: BTreeMap<AppId, u64>,
    /// What each log has answered so far.
    answered: BTreeMap<String, Answered>,
    /// What a log had answered when a restore of it began, by the log and that restore's epoch.
    begun: BTreeMap<(String, u64), Answered>,
    /// Restores that had an answered move to look for.
    pub restores_checked: u64,
    /// What each node has run or restored of a log since its view was last read.
    unread: BTreeSet<(u64, String)>,
    /// Each id any view holds as drawn, with the log and the key of the move that drew it.
    drawn: BTreeMap<Value, (String, CommitKey)>,
    /// Views of a log read, with something committed in them.
    pub views_read: u64,
}
impl Watch {
    /// What every view of every platform log holds, on each transition that ends a run or a restore there, answered
    /// or not, since a row can stand in a holder's view and no caller ever hear of it.
    pub fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        for actor in node.actors() {
            let at = (node.id(), actor);
            if !self.unread.contains(&at) {
                continue;
            }
            if let Some(rows) = node.rows(&at.1, LOG_PREFIX)? {
                let mut commits = Vec::with_capacity(rows.len());
                for (_, row) in &rows {
                    let commit = CommitRecord::from_row(row)
                        .map_err(|error| format!("{} on node {}: a row does not read: {}", at.1, at.0, error.0))?;
                    commits.push(commit);
                }
                self.view(&at.1, &commits)?;
                self.views_read += u64::from(!commits.is_empty());
                self.unread.remove(&at);
            }
        }
        Ok(())
    }

    fn view(&mut self, log: &str, commits: &[CommitRecord]) -> Result<(), String> {
        let mut keys = BTreeMap::new();
        let mut destroyed = BTreeMap::new();
        let mut owners = BTreeMap::new();
        let mut retired = BTreeSet::new();
        let mut delete_at = None;
        for commit in commits {
            let at = commit.position;
            if let Some(deleted) = delete_at {
                return Err(format!(
                    "{log} holds {} at {at}, after its tenant's delete at {deleted}",
                    commit.action.as_str()
                ));
            }
            if commit.action == name(PlatformAction::DeleteTenant.word()) {
                delete_at = Some(at);
            }
            if let Some(first) = keys.insert(&commit.key, at) {
                return Err(format!("{log} holds one key at {first} and {at}: {:?}", commit.key));
            }
            for journaled in commit
                .outside_changes()
                .map_err(|error| format!("{log} at {at}: a change does not read: {}", error.0))?
            {
                if let OutsideChange::KeyDestroyed { key } = journaled.change()
                    && let Some(first) = destroyed.insert(key.text(), at)
                {
                    return Err(format!("{log} destroys {} at {first} and {at}", key.text()));
                }
            }
            self.drew(log, commit)?;
            for app in commit.written.iter().filter(|one| one.record == name(field::APP)) {
                if !retired.insert(&app.id) {
                    return Err(format!(
                        "{log} wrote app {} at {at}, after it was retired",
                        app.id.as_str()
                    ));
                }
                if app.fields.get(&name(field::RETIRED)) != Some(&Value::Bool(true)) {
                    retired.remove(&app.id);
                }
                let owner = app.fields.get(&name(field::INSTALLING_OWNER));
                let first = *owners.entry(&app.id).or_insert(owner);
                if owner.is_none() || first != owner {
                    return Err(format!(
                        "{log} at {at} has app {} installed by {owner:?}, and it was {first:?}",
                        app.id.as_str()
                    ));
                }
            }
        }
        Ok(())
    }

    /// An id belongs to the one move that drew it, on every view, answered or not.
    fn drew(&mut self, log: &str, commit: &CommitRecord) -> Result<(), String> {
        let its_field = if commit.action == name(PlatformAction::CreateTenant.word()) {
            field::TENANT
        } else if commit.action == name(PlatformAction::CreateApp.word()) {
            field::APP
        } else {
            return Ok(());
        };
        let drawn = commit.written.first().and_then(|one| one.fields.get(&name(its_field)));
        let Some(drawn) = drawn else {
            return Err(format!("{log} at {} drew no {its_field}", commit.position));
        };
        let by = (log.to_owned(), commit.key.clone());
        let first = self.drawn.entry(drawn.clone()).or_insert_with(|| by.clone());
        if *first != by {
            return Err(format!("the id {drawn:?} was drawn by two moves: {first:?} and {by:?}"));
        }
        Ok(())
    }

    pub fn heard(&mut self, event: &Event) -> Result<(), String> {
        let misread = |error: MachineError| format!("a platform form did not read: {}", error.0);
        match event {
            Event::Answered { actor, body, reply, .. } => {
                let request = PlatformRequest::from_bytes(body).map_err(misread)?;
                let reply = PlatformReply::from_bytes(reply).map_err(misread)?;
                if let PlatformReply::Applied { position, made, .. } = reply {
                    self.applied(actor, &request, position, &made)?;
                }
            }
            Event::RestoreBegan { actor, epoch, .. } => {
                let owed = self.answered.get(actor).cloned().unwrap_or_default();
                self.begun.insert((actor.clone(), *epoch), owed);
            }
            Event::Restored {
                node,
                actor,
                epoch,
                rows,
                ..
            } => {
                self.unread.insert((*node, actor.clone()));
                let Some(owed) = self.begun.remove(&(actor.clone(), *epoch)) else {
                    return Err(format!(
                        "{actor} finished a restore at epoch {epoch} that nobody heard begin"
                    ));
                };
                self.restored(actor, &owed, rows)?;
            }
            Event::Finished { node, actor, .. } => {
                self.unread.insert((*node, actor.clone()));
            }
            _ => {}
        }
        Ok(())
    }

    /// An id is the kernel's and never comes back, and an answered position holds one move.
    fn applied(
        &mut self,
        log: &str,
        request: &PlatformRequest,
        position: u64,
        made: &BTreeMap<Name, Value>,
    ) -> Result<(), String> {
        if let Some(tenant) = made.get(&name(field::TENANT)).and_then(tenant_in) {
            let first = *self.tenants.entry(tenant).or_insert(request.key);
            if first != request.key {
                return Err(format!(
                    "tenant id {tenant:?} came back: request {} was given it, and so was {first}",
                    request.key
                ));
            }
        }
        if let Some(app) = made.get(&name(field::APP)).and_then(app_in) {
            let first = *self.apps.entry(app).or_insert(request.key);
            if first != request.key {
                return Err(format!(
                    "app id {app:?} came back: request {} was given it, and so was {first}",
                    request.key
                ));
            }
        }
        let word = name(request.action.word());
        let move_there = (request.key, word, request.principal.clone());
        let log_answers = self.answered.entry(log.to_owned()).or_default();
        let held = log_answers.entry(position).or_insert_with(|| move_there.clone());
        if *held != move_there {
            return Err(format!(
                "{log} answered two moves at position {position}: {held:?} and {move_there:?}"
            ));
        }
        Ok(())
    }

    /// A restore gives whole commit rows of the one schema, with no hole, and every move answered before
    /// it began. One answered since may be a later holder's, which took the log over while this restore
    /// was still reading, so this restore can't owe it.
    fn restored(&mut self, log: &str, owed: &Answered, rows: &[(Vec<u8>, Vec<u8>)]) -> Result<(), String> {
        let mut commits = BTreeMap::new();
        for (key, row) in rows.iter().filter(|(key, _)| key.starts_with(LOG_PREFIX)) {
            let commit = CommitRecord::from_row(row)
                .map_err(|error| format!("{log} restored a row that is no commit: {}", error.0))?;
            if *key != log_key(commit.position) {
                return Err(format!("{log} restored position {} under another key", commit.position));
            }
            commits.insert(commit.position, commit);
        }
        if commits
            .keys()
            .copied()
            .enumerate()
            .any(|(at, position)| at as u64 != position)
        {
            let positions: Vec<u64> = commits.keys().copied().collect();
            return Err(format!("{log} restored a log with a hole: {positions:?}"));
        }
        let mut any = false;
        for (position, (_, word, principal)) in owed {
            any = true;
            let Some(commit) = commits.get(position) else {
                return Err(format!("{log} restored without its answered position {position}"));
            };
            if commit.action != *word || commit.principal != *principal {
                return Err(format!(
                    "{log} answered {word:?} by {principal:?} at {position}, and its log holds {:?} by {:?}",
                    commit.action, commit.principal
                ));
            }
        }
        self.restores_checked += u64::from(any);
        Ok(())
    }
}

/// What a script's run hears.
#[derive(Debug, Default)]
pub struct Heard {
    answers: BTreeMap<u64, Vec<u8>>,
    pub watch: Watch,
}
impl Scenario for Heard {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if let Event::Answered { body, reply, .. } = event {
            let request = PlatformRequest::from_bytes(body)
                .map_err(|error| format!("a platform request did not read: {}", error.0))?;
            self.answers.insert(request.key, reply.clone());
        }
        self.watch.heard(event)
    }
    fn in_node(&mut self, node: &NodeView<'_>) -> Result<(), String> {
        self.watch.in_node(node)
    }
}

/// What a move that committed said.
#[derive(Clone, Debug)]
pub struct Applied {
    pub position: u64,
    pub read: Vec<LogPosition>,
    pub made: BTreeMap<Name, Value>,
}

/// A tenant with its three bindings: one that signs people in, one that manages apps, on its own audience,
/// and one with neither mark.
#[derive(Clone, Debug)]
pub struct TenantMade {
    pub id: TenantId,
    pub log: String,
    /// Its create-tenant move's position in the cluster's log.
    pub made_at: u64,
    pub people: IssuerAudience,
    pub managing: IssuerAudience,
    pub plain: IssuerAudience,
}

pub struct Script {
    pub sim: Sim<PlatformMachine>,
    pub heard: Heard,
    turns: Schedule,
    next_key: u64,
    paused: BTreeSet<u64>,
    /// How many commits each log held after the last move that committed on it.
    commits_known: BTreeMap<String, usize>,
}

impl Script {
    pub fn start(seed: u64) -> Result<Self, Stop> {
        let options = Options {
            faults: vec![],
            ..Options::default()
        };
        let mut heard = Heard::default();
        let sim = Sim::<PlatformMachine>::start(seed, options, &mut heard)?;
        Ok(Self {
            sim,
            heard,
            turns: Schedule::stream(seed, "platform-script"),
            next_key: 0,
            paused: BTreeSet::new(),
            commits_known: BTreeMap::new(),
        })
    }

    fn calling_node(&mut self) -> u64 {
        let up: Vec<u64> = NODES.into_iter().filter(|node| !self.paused.contains(node)).collect();
        up[self.turns.choose(up.len())]
    }

    fn others_of(node: u64) -> Vec<u64> {
        NODES.into_iter().filter(|other| *other != node).collect()
    }

    /// The node that holds this log, whose copy of it is the longest.
    fn holder(&self, log: &str) -> Result<Option<u64>, Stop> {
        let world = self.sim.world();
        let mut best = None;
        for node in world.nodes() {
            if node.ready(log) {
                let held = node.rows(log, LOG_PREFIX)?.map_or(0, |rows| rows.len());
                if best.is_none_or(|(most, _)| held >= most) {
                    best = Some((held, node.id()));
                }
            }
        }
        Ok(best.map(|(_, node)| node))
    }

    /// Makes sure a current holder has this log loaded, by any ask, whatever it answers.
    fn touch(&mut self, log: &str) -> Result<(), Stop> {
        let nobody = IssuerAudience {
            issuer: "nobody".to_owned(),
            audience: "nobody".to_owned(),
        };
        self.ask_now(log, &the_platform(), PlatformAction::ReadBinding, pair_input(&nobody))?;
        Ok(())
    }

    /// The commit rows of a log, as its current holder has them.
    pub fn commits(&mut self, log: &str) -> Result<Vec<CommitRecord>, Stop> {
        self.touch(log)?;
        let Some(holder) = self.holder(log)? else {
            return Err(Stop::Said(format!("{log} answered and no node holds it")));
        };
        let world = self.sim.world();
        let rows = world
            .nodes()
            .iter()
            .find(|node| node.id() == holder)
            .map(|node| node.rows(log, LOG_PREFIX))
            .transpose()?
            .flatten()
            .unwrap_or_default();
        let mut commits = vec![];
        for (_, row) in &rows {
            commits.push(CommitRecord::from_row(row)?);
        }
        Ok(commits)
    }

    pub fn commit_at(&mut self, log: &str, position: u64) -> Result<CommitRecord, Stop> {
        let commits = self.commits(log)?;
        commits
            .into_iter()
            .find(|commit| commit.position == position)
            .ok_or_else(|| {
                Stop::Said(format!(
                    "{log} holds no commit at the position its answer named, {position}"
                ))
            })
    }

    /// The last position of a log, if it has any.
    pub fn tip(&mut self, log: &str) -> Result<Option<u64>, Stop> {
        Ok(self.commits(log)?.last().map(|commit| commit.position))
    }

    /// The holder dies. Time passes on the others until its lease has run out, and it comes back.
    pub fn holder_dies(&mut self, log: &str) -> Result<(), Stop> {
        let Some(holder) = self.holder(log)? else {
            return Ok(());
        };
        self.sim.apply(Step::Crash(holder), &mut self.heard)?;
        self.sim
            .pass(LEASE_PASSED_MS, &Self::others_of(holder), &mut self.heard)?;
        self.sim.apply(Step::Boot(holder), &mut self.heard)?;
        self.sim.drive(&mut self.heard, |_| true, |_| false)?;
        Ok(())
    }

    /// The holder stalls past its lease, and its peers give up on it, since a caller's route to it stands
    /// until its connection breaks. Another node takes the log over, it wakes, finds its lease gone and
    /// shuts down, and it is replaced, since a node shutting down refuses every send it is asked to make.
    pub fn holder_stalls(&mut self, log: &str) -> Result<(), Stop> {
        let Some(holder) = self.holder(log)? else {
            return Ok(());
        };
        self.sim.apply(Step::Pause(holder), &mut self.heard)?;
        self.paused.insert(holder);
        for peer in Self::others_of(holder) {
            if self.sim.linked(peer, holder) {
                self.sim.apply(Step::NetStall(peer, holder), &mut self.heard)?;
            }
        }
        self.sim
            .pass(LEASE_PASSED_MS, &Self::others_of(holder), &mut self.heard)?;
        // Another node loads it for this ask, while the old holder sleeps.
        self.touch(log)?;
        self.sim.apply(Step::Resume(holder), &mut self.heard)?;
        self.paused.remove(&holder);
        self.sim.drive(&mut self.heard, |_| true, |_| false)?;
        // Time passing shows it its lease is gone and it stops. Only a stopped node is replaced.
        self.sim.quiet(&mut self.heard)?;
        self.sim.quiet(&mut self.heard)?;
        Ok(())
    }

    /// Every node dies at once, and they all come back.
    pub fn every_node_dies(&mut self) -> Result<(), Stop> {
        for node in NODES {
            self.sim.apply(Step::Crash(node), &mut self.heard)?;
        }
        self.sim.pass(LEASE_PASSED_MS, &[], &mut self.heard)?;
        for node in NODES {
            self.sim.apply(Step::Boot(node), &mut self.heard)?;
        }
        self.sim.drive(&mut self.heard, |_| true, |_| false)?;
        Ok(())
    }

    /// One ask, sent again with the same key if time has to pass before anyone answers it.
    fn ask_now(
        &mut self,
        log: &str,
        who: &Caller,
        action: PlatformAction,
        input: Vec<(String, Value)>,
    ) -> Result<PlatformReply, Stop> {
        self.next_key += 1;
        let key = self.next_key;
        let request = PlatformRequest {
            key,
            action,
            input,
            principal: who.principal.clone(),
            verified_under: who.verified_under.clone(),
        };
        let body = request.to_bytes()?;
        for _ in 0..ATTEMPTS {
            let from = self.calling_node();
            self.sim.send(from, log, &body, &mut self.heard)?;
            self.sim.drive(&mut self.heard, |_| true, |_| false)?;
            if let Some(reply) = self.heard.answers.get(&key) {
                return Ok(PlatformReply::from_bytes(reply)?);
            }
            let up: Vec<u64> = NODES.into_iter().filter(|node| !self.paused.contains(node)).collect();
            self.sim.pass(LEASE_PASSED_MS, &up, &mut self.heard)?;
            if let Some(reply) = self.heard.answers.get(&key) {
                return Ok(PlatformReply::from_bytes(reply)?);
            }
        }
        Err(Stop::Said(format!("{} on {log} was never answered", action.word())))
    }

    /// One ask. The seed says if its log's holder was replaced just before it.
    pub fn ask(
        &mut self,
        log: &str,
        who: &Caller,
        action: PlatformAction,
        input: Vec<(String, Value)>,
    ) -> Result<PlatformReply, Stop> {
        if self.turns.choose(REPLACED_ONE_IN) == 0 {
            if self.turns.choose(2) == 0 {
                self.holder_dies(log)?;
            } else {
                self.holder_stalls(log)?;
            }
        }
        self.ask_now(log, who, action, input)
    }

    /// An ask that must commit, at the position it names, in a row that says which move and by whom.
    pub fn applied(
        &mut self,
        log: &str,
        who: &Caller,
        action: PlatformAction,
        input: Vec<(String, Value)>,
    ) -> Result<Applied, Stop> {
        match self.ask(log, who, action, input)? {
            PlatformReply::Applied { position, read, made } => {
                let commit = self.commit_at(log, position)?;
                if commit.action != name(action.word()) || commit.principal != who.principal {
                    return Err(Stop::Said(format!(
                        "{} by {:?} committed as {:?} by {:?}",
                        action.word(),
                        who.principal,
                        commit.action,
                        commit.principal
                    )));
                }
                let held = self.commits(log)?.len();
                self.commits_known.insert(log.to_owned(), held);
                Ok(Applied { position, read, made })
            }
            other => Err(Stop::Said(format!(
                "{} by {:?} on {log} should have committed, and got {other:?}",
                action.word(),
                who.principal
            ))),
        }
    }

    /// An ask that must be refused, leaving its log as it was.
    pub fn refused(
        &mut self,
        log: &str,
        who: &Caller,
        action: PlatformAction,
        input: Vec<(String, Value)>,
    ) -> Result<PlatformRefusal, Stop> {
        match self.ask(log, who, action, input)? {
            PlatformReply::Refused { reason, .. } => {
                let held = self.commits(log)?.len();
                let known = self.commits_known.get(log).copied().unwrap_or(0);
                if held == known {
                    Ok(reason)
                } else {
                    Err(Stop::Said(format!(
                        "{} by {:?} on {log} was refused and its log went from {known} commits to {held}",
                        action.word(),
                        who.principal
                    )))
                }
            }
            other => Err(Stop::Said(format!(
                "{} by {:?} on {log} should have been refused, and got {other:?}",
                action.word(),
                who.principal
            ))),
        }
    }

    /// A read that must find its fact.
    pub fn found(
        &mut self,
        log: &str,
        who: &Caller,
        action: PlatformAction,
        input: Vec<(String, Value)>,
    ) -> Result<BTreeMap<Name, Value>, Stop> {
        match self.ask(log, who, action, input)? {
            PlatformReply::Found { fact, .. } => Ok(fact),
            other => Err(Stop::Said(format!(
                "{} by {:?} on {log} should have found its fact, and got {other:?}",
                action.word(),
                who.principal
            ))),
        }
    }

    /// A tenant, with its bindings.
    pub fn tenant(&mut self, title: &str) -> Result<TenantMade, Stop> {
        let made = self.applied(CLUSTER_LOG, &the_platform(), PlatformAction::CreateTenant, vec![])?;
        let id = tenant_in(get(&made.made, field::TENANT)?)
            .ok_or_else(|| Stop::Said("a new tenant's reply names no tenant id".to_owned()))?;
        let Value::Text(log) = get(&made.made, field::LOG)? else {
            return Err(Stop::Said("a new tenant's reply names no log".to_owned()));
        };
        let pair = |issuer: &str, audience: &str| IssuerAudience {
            issuer: format!("https://{title}.example/{issuer}"),
            audience: audience.to_owned(),
        };
        let tenant = TenantMade {
            id,
            log: log.to_string(),
            made_at: made.position,
            people: pair("people", "records"),
            managing: pair("control", "apps"),
            plain: pair("uploads", "records"),
        };
        self.bind(&tenant, &tenant.people, true, false)?;
        self.bind(&tenant, &tenant.managing, false, true)?;
        self.bind(&tenant, &tenant.plain, false, false)?;
        Ok(tenant)
    }

    /// Claims a pair from the cluster's log, and binds it in the tenant's while holding that claim, at key
    /// version 1. It gives both moves.
    pub fn bind(
        &mut self,
        tenant: &TenantMade,
        pair: &IssuerAudience,
        signs_people_in: bool,
        manages_apps: bool,
    ) -> Result<(Applied, Applied), Stop> {
        let claimed = self.applied(
            CLUSTER_LOG,
            &the_platform(),
            PlatformAction::ClaimPair,
            claim_input(pair, tenant.id),
        )?;
        let bound = self.applied(
            &tenant.log,
            &the_platform(),
            PlatformAction::BindIssuer,
            bind_input(pair, 1, signs_people_in, manages_apps, claimed.position),
        )?;
        Ok((claimed, bound))
    }

    /// An app, by this caller, and its id.
    pub fn app(&mut self, tenant: &TenantMade, who: &Caller, readable: &str) -> Result<(AppId, Applied), Stop> {
        let made = self.applied(
            &tenant.log,
            who,
            PlatformAction::CreateApp,
            input([(field::READABLE_NAME, text(readable))]),
        )?;
        let id = app_in(get(&made.made, field::APP)?)
            .ok_or_else(|| Stop::Said("a new app's reply names no app id".to_owned()))?;
        Ok((id, made))
    }
}

/// A script's ending, under the seed, and then the scenario's look under the seed's faults.
pub fn scripted_then_under_faults(
    seed: u64,
    script: fn(&mut Script) -> Result<(), Stop>,
    options: fn() -> Options,
    enough: fn(&load::Shown) -> Result<(), String>,
) -> Ending {
    let mut scripted = match Script::start(seed) {
        Ok(scripted) => scripted,
        Err(Stop::Sim(failure)) => return Ending::failed(failure.trace, failure.message),
        Err(Stop::Said(said)) => return Ending::failed(String::new(), said),
    };
    let first = match script(&mut scripted) {
        Ok(()) => scripted.sim.trace_hash(),
        Err(Stop::Said(said)) => return Ending::failed(scripted.sim.trace_hash(), said),
        Err(Stop::Sim(failure)) => return Ending::failed(failure.trace, failure.message),
    };
    // One simulator runs at a time, and the look starts its own.
    drop(scripted);
    let looked = load::look(seed, options, enough);
    Ending {
        trace: folded(&[first, looked.trace]),
        failed: looked.failed,
    }
}
