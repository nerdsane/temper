//! Two tenants, each with two apps that declare the same record type, `Order`, with the same ids and the
//! same unique key values. One commit is one atomic step: the host and the log are other models' work.
//!
//! Nothing keeps apps apart by construction. `World` is one flat set of maps, as a process's memory and a
//! bucket are, and one function builds each key from the scope, so a removed rule makes real keys collide.
//! `real` runs every step. `alone[x]` runs only app x's own inputs through the same code: S-TENANT-07's
//! "run it twice, changing only the other's inputs". The properties read it as the truth.

use crate::props;
use stateright::{Model, Property};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub type Person = u8;
pub type Id = u8;
pub type Code = u8;
pub const ANN: Person = 0;
pub const BOB: Person = 1;
pub const PEOPLE: [Person; 2] = [ANN, BOB];
pub const IDS: [Id; 2] = [1, 2];
pub const CODES: [Code; 2] = [0, 1];
pub const TENANTS: [u8; 2] = [0, 1];
const LEVELS: [Level; 4] = [Level::Reader, Level::Writer, Level::RoleCalledOwner, Level::Owner];
const ANY: u8 = u8::MAX; // What a key holds where a removed rule left its scope out.

/// An app id the kernel made: `n` 0 and 1 from the start, 2 for an app made later.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct App {
    pub tenant: u8,
    pub n: u8,
}

impl App {
    pub const fn new(tenant: u8, n: u8) -> App {
        App { tenant, n }
    }
    pub fn slot(self) -> usize {
        self.tenant as usize * 3 + self.n as usize
    }
    /// Ann installed each tenant's app A, and Bob its app B.
    pub fn first_owner(self) -> Person {
        if self.n == 0 { ANN } else { BOB }
    }
    /// T0.B lets a sender it names act only for a person who holds a grant in it. Other apps ask nothing
    /// of the person behind a sender they name.
    pub fn asks_for_the_person_behind(self) -> bool {
        self == App::new(0, 1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Reader,
    Writer,
    RoleCalledOwner, // A role an app happens to call owner: to the kernel, a writer (S-POLICY-09).
    Owner,
}

/// Who a credential says is calling, or who a commit records. `tenant` comes from the verified issuer.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Who {
    Person { tenant: u8, person: Person },
    App { app: App, behind: Option<Person> },
    Platform,
}

impl Who {
    pub fn tenant(self) -> Option<u8> {
        if let Who::Person { tenant, .. } = self { Some(tenant) } else { None }
    }
    pub fn person(self) -> Option<Person> {
        if let Who::Person { person, .. } = self { Some(person) } else { None }
    }
}

/// A message to the same id in the app the sender's alias names, with the person behind its cause.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Message {
    pub from: App,
    pub id: Id,
    pub seq: u8,
    pub to: App,
    pub published: bool,
    pub behind: Option<Person>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Order {
    pub home: App, // Not the kernel's: where it was made, for the properties.
    pub code: Code,
    pub last_by: Who,
    pub sent: u8,
    pub foreign: Option<App>,        // The app its stored foreign id came from.
    pub fired: Option<bool>,         // The last follow-on's outcome.
    pub answer: Option<(App, bool)>, // The last answer journaled: who sent that message, and if it applied.
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Key {
    pub tenant: u8,
    pub app: u8,
    pub id: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Grant {
    pub level: Level,
    pub revoked: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct World {
    pub orders: BTreeMap<Key, Order>,
    pub holders: BTreeMap<Key, Id>, // A unique key value's holder (S-COMMIT-04, in one step).
    pub decided: BTreeMap<(Key, Key, u8), bool>, // For messages: receiver, sender, seq. A refusal is a record.
    pub grants: BTreeMap<Key, Grant>,
    pub imports: BTreeMap<Key, App>,                 // Each app's one alias.
    pub timers: BTreeMap<Key, (Who, Option<Level>)>, // The stored identity. A level only if a race removes its rule.
    pub data_keys: BTreeSet<Key>,                    // What an app's data is sealed under.
    pub counted: BTreeSet<App>,                      // Stays empty unless a race removes its rule.
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Read { id: Id },
    Create { id: Id, code: Code },
    Update { id: Id },
    Arm { id: Id },
    Send { id: Id, published: bool },
    Grant { person: Person, level: Level },
    Revoke { person: Person },
    Deploy { target: App },
    Delete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Refused,
    NotFound,
    Conflict { holder: Id },
    Value(Order),
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Call { who: Who, app: App, op: Op },
    CreateApp { who: Who, tenant: u8 },
    Fire { app: App, id: Id },
    Deliver(Message), // The receiver's commit, and its answer journaled where the kernel routes it.
}

/// Each rule stays in the code, and a race removes one. The last three are not in SPEC as written: see README.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    OrdersKeyedByApp,
    OrdersKeyedByTenant,
    GrantsKeyedByApp,
    UniqueKeysKeyedByApp,
    MessageKeysNameTheirActors,
    ImportsKeyedByApp,
    TimersKeyedByApp,
    DoorTakesTheTenantFromTheCredential,
    ReadsNeedAGrant,
    WritesNeedAGrant,
    PlatformHasNoPermitOnRecords,
    OnlyAnOwnerGrantMakesAnOwner,
    TheLastOwnerStays,
    AnAppIsMadeOnlyForAPerson,
    MovesReadTheCurrentGrants,
    FollowOnIsDecidedWhenItFires,
    FollowOnKeepsItsStarter,
    AnImportStaysInItsTenant,
    AnAppDoesNotImportItself,
    AReceiverDecidesThroughItsOwnDoor,
    AReceiverRefusesWhatItDoesNotPublish,
    AReceiverReadsOnlyItsOwnGrants,
    AMessageActsAsItsSendingApp,
    AnAnswerGoesToItsSender,
    ADeleteDestroysItsDataKey,
    ADeleteDestroysOnlyItsOwnKey,
    ADeletedIdIsNeverReused,
    AMessageFromADeletedAppIsRefused,
    AForeignIdKeepsItsApp,
    AnotherTenantsRefusalIsNotCounted,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct State {
    pub moves_left: u8,
    pub apps: BTreeMap<App, bool>, // The platform logs' app registry, true once deleted. Every run shares it.
    pub wire: BTreeSet<Message>,
    pub real: World,
    pub alone: [World; 6],
    pub broken: u32, // Which promises a step broke: see props.rs.
}

pub struct Isolation {
    pub moves: u8, // The moves callers may commit. Follow-ons and deliveries are free.
    pub removed: Option<Rule>,
    pub calls: Vec<(Who, App, Op)>,
}

impl Isolation {
    pub fn new(moves: u8, removed: Option<Rule>) -> Isolation {
        let every_app: Vec<App> = TENANTS.iter().flat_map(|&t| (0..3).map(move |n| App::new(t, n))).collect();
        let mut ops = vec![Op::Delete];
        for id in IDS {
            ops.extend([Op::Read { id }, Op::Update { id }, Op::Arm { id }]);
            ops.extend(CODES.map(|code| Op::Create { id, code }));
            ops.extend([true, false].map(|published| Op::Send { id, published }));
        }
        for person in PEOPLE {
            ops.push(Op::Revoke { person });
            ops.extend(LEVELS.map(|level| Op::Grant { person, level }));
        }
        ops.extend(every_app.iter().map(|&target| Op::Deploy { target }));
        let mut calls = vec![];
        for who in Self::callers() {
            for &app in &every_app {
                calls.extend(ops.iter().map(|&op| (who, app, op)));
            }
        }
        Isolation { moves, removed, calls }
    }

    /// Ann and Bob of each tenant, and the platform. T0's Ann and T1's Ann are different people.
    fn callers() -> Vec<Who> {
        let people = TENANTS.into_iter().flat_map(|tenant| PEOPLE.map(|person| Who::Person { tenant, person }));
        people.chain([Who::Platform]).collect()
    }

    pub fn has(&self, rule: Rule) -> bool {
        self.removed != Some(rule)
    }

    // The keys: the one place each is built from its scope.

    fn key(&self, app: App, id: u8, by_app: Rule) -> Key {
        Key { tenant: app.tenant, app: if self.has(by_app) { app.n } else { ANY }, id }
    }
    pub fn order_key(&self, app: App, id: Id) -> Key {
        let key = self.key(app, id, Rule::OrdersKeyedByApp);
        if self.has(Rule::OrdersKeyedByTenant) { key } else { Key { tenant: ANY, ..key } }
    }
    pub fn grant_key(&self, app: App, person: Person) -> Key {
        self.key(app, person, Rule::GrantsKeyedByApp)
    }
    pub fn holder_key(&self, app: App, code: Code) -> Key {
        self.key(app, code, Rule::UniqueKeysKeyedByApp)
    }
    pub fn alias_key(&self, app: App) -> Key {
        self.key(app, 0, Rule::ImportsKeyedByApp)
    }
    pub fn timer_key(&self, app: App, id: Id) -> Key {
        self.key(app, id, Rule::TimersKeyedByApp)
    }
    pub fn data_key(&self, app: App) -> Key {
        self.key(app, 0, Rule::ADeleteDestroysOnlyItsOwnKey)
    }
    pub fn message_key(&self, m: &Message) -> (Key, Key, u8) {
        let scoped = |a: App| match self.has(Rule::MessageKeysNameTheirActors) {
            true => Key { tenant: a.tenant, app: a.n, id: m.id },
            false => Key { tenant: ANY, app: ANY, id: m.id },
        };
        (scoped(m.to), scoped(m.from), m.seq)
    }

    // The one door.

    /// The level the door sees: the grant as it is now, with no decision cache (S-POLICY-04).
    pub fn level_of(&self, w: &World, app: App, person: Person) -> Option<Level> {
        let grant = w.grants.get(&self.grant_key(app, person))?;
        if grant.revoked && self.has(Rule::MovesReadTheCurrentGrants) { None } else { Some(grant.level) }
    }

    fn permits(&self, who: Who, level: Option<Level>, op: Op) -> bool {
        let owner_needs =
            if self.has(Rule::OnlyAnOwnerGrantMakesAnOwner) { Level::Owner } else { Level::RoleCalledOwner };
        match op {
            Op::Read { .. } => level >= Some(Level::Reader) || !self.has(Rule::ReadsNeedAGrant),
            Op::Create { .. } | Op::Update { .. } | Op::Arm { .. } | Op::Send { .. } => {
                level >= Some(Level::Writer) || !self.has(Rule::WritesNeedAGrant)
            }
            Op::Grant { .. } | Op::Revoke { .. } | Op::Deploy { .. } => level >= Some(owner_needs),
            Op::Delete => who == Who::Platform || level >= Some(owner_needs),
        }
    }

    /// True if changing this person's grant to `new` would leave the app with no owner (S-POLICY-09).
    fn leaves_no_owner(&self, w: &World, app: App, person: Person, new: Option<Level>) -> bool {
        let another_owner = PEOPLE.iter().any(|&p| p != person && self.level_of(w, app, p) == Some(Level::Owner));
        self.has(Rule::TheLastOwnerStays) && !another_owner && new != Some(Level::Owner)
    }

    /// Everything a call may do is decided here, and nothing is written.
    pub fn decide(&self, w: &World, apps: &BTreeMap<App, bool>, who: Who, app: App, op: Op) -> Answer {
        use Answer::*;
        let refuse_if = |refused: bool| if refused { Refused } else { Done };
        if self.has(Rule::DoorTakesTheTenantFromTheCredential) && who.tenant().is_some_and(|t| t != app.tenant) {
            return Refused;
        }
        if !w.data_keys.contains(&self.data_key(app)) {
            return Refused; // Deleted: nothing of it can be opened.
        }
        let level = match who.person() {
            Some(person) => self.level_of(w, app, person),
            None if self.has(Rule::PlatformHasNoPermitOnRecords) => None,
            None => Some(Level::Writer),
        };
        if !self.permits(who, level, op) {
            return Refused;
        }
        let order = |id: Id| w.orders.get(&self.order_key(app, id));
        match op {
            Op::Read { id } => order(id).map_or(NotFound, |o| Value(*o)),
            Op::Create { id, .. } if order(id).is_some() => Conflict { holder: id },
            Op::Create { code, .. } => {
                w.holders.get(&self.holder_key(app, code)).map_or(Done, |&holder| Conflict { holder })
            }
            Op::Update { id } => order(id).map_or(NotFound, |_| Done),
            Op::Arm { id } if w.timers.contains_key(&self.timer_key(app, id)) => Refused,
            Op::Arm { id } => order(id).map_or(NotFound, |_| Done),
            Op::Send { id, .. } => {
                let Some(o) = order(id) else { return NotFound };
                let Some(to) = w.imports.get(&self.alias_key(app)) else {
                    return Refused;
                };
                refuse_if(self.has(Rule::AForeignIdKeepsItsApp) && o.foreign.is_some_and(|came_from| came_from != *to))
            }
            Op::Grant { person, level } => refuse_if(self.leaves_no_owner(w, app, person, Some(level))),
            Op::Revoke { person } => {
                refuse_if(self.level_of(w, app, person).is_none() || self.leaves_no_owner(w, app, person, None))
            }
            Op::Deploy { target } => refuse_if(
                (self.has(Rule::AnImportStaysInItsTenant) && target.tenant != app.tenant)
                    || (self.has(Rule::AnAppDoesNotImportItself) && target == app)
                    || !apps.contains_key(&target),
            ),
            Op::Delete => Done,
        }
    }

    /// What a call the door let through writes, in one commit.
    fn apply(&self, w: &mut World, who: Who, app: App, op: Op) -> Option<Message> {
        let order_key = |id: Id| self.order_key(app, id);
        match op {
            Op::Read { .. } => {}
            Op::Create { id, code } => {
                let order = Order { home: app, code, last_by: who, sent: 0, foreign: None, fired: None, answer: None };
                w.orders.insert(order_key(id), order);
                w.holders.insert(self.holder_key(app, code), id);
            }
            Op::Update { id } => w.orders.get_mut(&order_key(id))?.last_by = who,
            Op::Arm { id } => {
                let session = who.person().and_then(|p| self.level_of(w, app, p));
                let kept = if self.has(Rule::FollowOnIsDecidedWhenItFires) { None } else { session };
                w.timers.insert(self.timer_key(app, id), (who, kept));
            }
            Op::Send { id, published } => {
                let to = *w.imports.get(&self.alias_key(app))?;
                let order = w.orders.get_mut(&order_key(id))?;
                let message = Message { from: app, id, seq: order.sent, to, published, behind: who.person() };
                order.sent += 1;
                order.foreign = Some(to);
                return Some(message);
            }
            Op::Grant { person, level } => {
                w.grants.insert(self.grant_key(app, person), Grant { level, revoked: false });
            }
            Op::Revoke { person } => w.grants.get_mut(&self.grant_key(app, person))?.revoked = true,
            Op::Deploy { target } => {
                w.imports.insert(self.alias_key(app), target);
            }
            Op::Delete if self.has(Rule::ADeleteDestroysItsDataKey) => {
                w.data_keys.remove(&self.data_key(app));
            }
            Op::Delete => {}
        }
        None
    }

    /// A due follow-on: it acts as its stored identity with what that identity holds now, or it is refused.
    fn fire(&self, w: &mut World, app: App, id: Id) -> Option<Who> {
        let (stored, session) = w.timers.remove(&self.timer_key(app, id))?;
        if !w.data_keys.contains(&self.data_key(app)) {
            return None;
        }
        let now = stored.person().and_then(|p| self.level_of(w, app, p));
        let level = if self.has(Rule::FollowOnIsDecidedWhenItFires) { now } else { session };
        let keeps = self.has(Rule::FollowOnKeepsItsStarter);
        let (who, allowed) = if keeps { (stored, level >= Some(Level::Writer)) } else { (Who::Platform, true) };
        let order = w.orders.get_mut(&self.order_key(app, id))?;
        order.fired = Some(allowed);
        if allowed {
            order.last_by = who;
        }
        allowed.then_some(who)
    }

    /// The receiver's decision on a message it has not decided before (S-WORK-06).
    pub fn would_apply(&self, w: &World, apps: &BTreeMap<App, bool>, m: &Message) -> bool {
        let sender_deleted = self.has(Rule::AMessageFromADeletedAppIsRefused) && apps.get(&m.from) == Some(&true);
        let private = self.has(Rule::AReceiverRefusesWhatItDoesNotPublish) && !m.published;
        if sender_deleted || private || !w.data_keys.contains(&self.data_key(m.to)) {
            return false;
        }
        let grants_read = if self.has(Rule::AReceiverReadsOnlyItsOwnGrants) { m.to } else { m.from };
        let person_holds = m.behind.is_some_and(|p| self.level_of(w, grants_read, p) >= Some(Level::Writer));
        let named = w.imports.get(&self.alias_key(m.to)) == Some(&m.from);
        let permitted = if !self.has(Rule::AReceiverDecidesThroughItsOwnDoor) {
            true
        } else if !self.has(Rule::AMessageActsAsItsSendingApp) {
            person_holds
        } else {
            named && (!m.to.asks_for_the_person_behind() || person_holds)
        };
        permitted && w.orders.contains_key(&self.order_key(m.to, m.id))
    }

    /// The receiver's commit. A key already decided is answered from its entry, and a deleted app commits nothing.
    fn deliver(&self, w: &mut World, apps: &BTreeMap<App, bool>, m: &Message) -> bool {
        if let Some(&decided) = w.decided.get(&self.message_key(m)) {
            return decided;
        }
        let applied = self.would_apply(w, apps, m);
        if w.data_keys.contains(&self.data_key(m.to)) {
            w.decided.insert(self.message_key(m), applied);
        }
        if applied && let Some(order) = w.orders.get_mut(&self.order_key(m.to, m.id)) {
            let person = m.behind.map_or(Who::Platform, |person| Who::Person { tenant: m.from.tenant, person });
            let as_app = Who::App { app: m.from, behind: m.behind };
            order.last_by = if self.has(Rule::AMessageActsAsItsSendingApp) { as_app } else { person };
        }
        applied
    }

    /// A move runs on the real world and, if it is one app's input, on that app's run alone.
    fn call(&self, s: &State, who: Who, app: App, op: Op) -> Option<State> {
        let answer = self.decide(&s.real, &s.apps, who, app, op);
        let its_input = who.tenant().is_none_or(|t| t == app.tenant);
        let alone = if its_input { self.decide(&s.alone[app.slot()], &s.apps, who, app, op) } else { Answer::Refused };
        let mut broken = s.broken;
        if answer != Answer::Refused || alone != Answer::Refused {
            props::audit_call(self, s, who, app, op, answer, alone, &mut broken);
        }
        let counts = !self.has(Rule::AnotherTenantsRefusalIsNotCounted)
            && !its_input
            && answer == Answer::Refused
            && !s.real.counted.contains(&app);
        let commits = answer == Answer::Done && s.moves_left > 0;
        if !commits && !counts && broken == s.broken {
            return None;
        }
        let mut t = s.clone();
        t.broken = broken;
        if counts {
            t.real.counted.insert(app);
        }
        if commits {
            let sent = self.apply(&mut t.real, who, app, op);
            if alone == Answer::Done {
                self.apply(&mut t.alone[app.slot()], who, app, op);
            }
            if let Some(message) = sent {
                props::audit_send(self, s, app, &message, &mut t.broken);
                t.wire.insert(message);
            }
            if op == Op::Delete {
                t.apps.insert(app, true);
                let after = t.real.clone();
                props::audit_delete(self, s, &after, app, &mut t.broken);
            }
            if t == *s {
                return None; // A move that changes nothing costs nothing and is no new state.
            }
            t.moves_left -= 1;
        }
        Some(t)
    }

    /// A create-app move: a fresh id no caller chooses, and the person behind it as first owner (S-TENANT-09).
    fn create_app(&self, s: &State, who: Who, tenant: u8) -> Option<State> {
        let another_tenant = who.tenant().is_some_and(|t| t != tenant);
        let by_the_door = self.has(Rule::DoorTakesTheTenantFromTheCredential) && another_tenant;
        let by_the_rule = self.has(Rule::AnAppIsMadeOnlyForAPerson) && who.person().is_none();
        if by_the_door || by_the_rule || s.moves_left == 0 {
            return None;
        }
        let every_id = || (0..3).map(|n| App::new(tenant, n));
        let deleted = every_id().find(|a| s.apps.get(a) == Some(&true));
        let reused = deleted.filter(|_| !self.has(Rule::ADeletedIdIsNeverReused));
        let app = reused.or_else(|| every_id().find(|a| !s.apps.contains_key(a)))?;
        let mut t = s.clone();
        t.moves_left -= 1;
        t.apps.insert(app, false);
        for w in [&mut t.real, &mut t.alone[app.slot()]] {
            w.data_keys.insert(self.data_key(app));
            if let Some(person) = who.person() {
                w.grants.insert(self.grant_key(app, person), Grant { level: Level::Owner, revoked: false });
            }
        }
        props::audit_create_app(s, who, tenant, app, &mut t.broken);
        Some(t)
    }
}

impl Model for Isolation {
    type State = State;
    type Action = Step;

    /// Every app starts with an Order 1 under key value 0, and T0's apps have already imported each other.
    fn init_states(&self) -> Vec<State> {
        let starting: Vec<App> = TENANTS.iter().flat_map(|&t| [App::new(t, 0), App::new(t, 1)]).collect();
        let world_of = |apps: &[App]| {
            let mut w = World::default();
            for &app in apps {
                let owner = Who::Person { tenant: app.tenant, person: app.first_owner() };
                w.data_keys.insert(self.data_key(app));
                w.grants.insert(self.grant_key(app, app.first_owner()), Grant { level: Level::Owner, revoked: false });
                self.apply(&mut w, owner, app, Op::Create { id: 1, code: 0 });
                if app.tenant == 0 {
                    w.imports.insert(self.alias_key(app), App::new(0, 1 - app.n));
                }
            }
            w
        };
        let mut alone: [World; 6] = Default::default();
        for &app in &starting {
            alone[app.slot()] = world_of(&[app]);
        }
        let apps = starting.iter().map(|&a| (a, false)).collect();
        vec![State { moves_left: self.moves, apps, wire: BTreeSet::new(), real: world_of(&starting), alone, broken: 0 }]
    }

    fn actions(&self, s: &State, out: &mut Vec<Step>) {
        let mut exists = [false; 6];
        s.apps.keys().for_each(|app| exists[app.slot()] = true);
        let live = self.calls.iter().filter(|(_, app, _)| exists[app.slot()]);
        out.extend(live.map(|&(who, app, op)| Step::Call { who, app, op }));
        for who in Self::callers() {
            out.extend(TENANTS.map(|tenant| Step::CreateApp { who, tenant }));
        }
        for &app in s.apps.keys() {
            let armed = IDS.into_iter().filter(|&id| s.real.timers.contains_key(&self.timer_key(app, id)));
            out.extend(armed.map(|id| Step::Fire { app, id }));
        }
        out.extend(s.wire.iter().map(|&m| Step::Deliver(m)));
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        match step {
            Step::Call { who, app, op } => self.call(s, who, app, op),
            Step::CreateApp { who, tenant } => self.create_app(s, who, tenant),
            Step::Fire { app, id } => {
                let mut t = s.clone();
                let did = self.fire(&mut t.real, app, id);
                let alone = self.fire(&mut t.alone[app.slot()], app, id);
                props::audit_fire(self, s, app, id, did, alone, &mut t.broken);
                Some(t)
            }
            Step::Deliver(m) => {
                let mut t = s.clone();
                t.wire.remove(&m);
                let applied = self.deliver(&mut t.real, &s.apps, &m);
                let its_input = m.from.tenant == m.to.tenant && m.from != m.to;
                let alone = its_input.then(|| self.deliver(&mut t.alone[m.to.slot()], &s.apps, &m));
                let written_by = t.real.orders.get(&self.order_key(m.to, m.id)).map(|o| o.last_by);
                props::audit_delivery(self, s, written_by, &m, applied, alone, &mut t.broken);
                let to = if self.has(Rule::AnAnswerGoesToItsSender) { m.from } else { m.to };
                for w in [&mut t.real, &mut t.alone[to.slot()]] {
                    if w.data_keys.contains(&self.data_key(to))
                        && let Some(order) = w.orders.get_mut(&self.order_key(to, m.id))
                    {
                        order.answer = Some((m.from, applied));
                    }
                }
                Some(t)
            }
        }
    }

    fn properties(&self) -> Vec<Property<Self>> {
        props::all()
    }
}

impl fmt::Debug for App {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "T{}.{}", self.tenant, ['A', 'B', 'C'][self.n as usize])
    }
}

impl fmt::Debug for Who {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let name = |person: Person| ["Ann", "Bob"][person as usize];
        match *self {
            Who::Person { tenant, person } => write!(f, "{} of T{tenant}", name(person)),
            Who::App { app, behind } => write!(f, "app {app:?} for {:?}", behind.map(name)),
            Who::Platform => write!(f, "the platform"),
        }
    }
}
