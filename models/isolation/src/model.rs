//! Two tenants, each with two apps that declare the same record type, `Order`, with the same ids and the same unique
//! key values. One commit is one atomic step: the host and the log are other models' work.
//!
//! This file is the thing under test. `World` is one flat set of maps, as a process's memory and a bucket are, one
//! function builds every key from its scope, and one authorizer decides. Nothing here keeps apps apart by construction, so
//! a removed rule makes the store's keys collide. `truth.rs` says what should be so, app by app, and `props.rs`
//! compares, and also reads this store directly.

use crate::props;
use crate::truth::{AppState, Status, Truth};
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
const OFFERED: [Level; 3] = [Level::Reader, Level::RoleCalledOwner, Level::Changer]; // A plain writer acts as the middle one.
const ANY: u8 = u8::MAX; // What a key holds where a removed rule left its scope out.

/// Where an id sits in an app's two orders or timers.
pub fn at(id: Id) -> usize {
    id as usize - 1
}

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
    pub fn every() -> impl Iterator<Item = App> {
        TENANTS.into_iter().flat_map(|t| (0..3).map(move |n| App::new(t, n)))
    }
    pub fn starting() -> impl Iterator<Item = App> {
        App::every().filter(|a| a.n < 2)
    }
    /// What a call at this app may name: each app of its tenant, and one of another tenant that exists and one not yet.
    fn nameable(self) -> [App; 5] {
        let other = 1 - self.tenant;
        [
            App::new(self.tenant, 0),
            App::new(self.tenant, 1),
            App::new(self.tenant, 2),
            App::new(other, 0),
            App::new(other, 2),
        ]
    }
    /// Ann made each tenant's app A, and Bob its app B. Each holds the app's changing role from the install.
    pub fn maker(self) -> Person {
        if self.n == 0 { ANN } else { BOB }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Reader,
    Writer,
    RoleCalledOwner, // A role an app happens to call owner, which these apps' statements treat as a writer (S-POLICY-09).
    /// The role these apps' statements let change the app: grant, revoke, deploy and delete. No kernel rule names it
    /// (S-POLICY-09, decision 191 (l)); UniKon's ports call theirs owner.
    Changer,
}

/// Who a credential says is calling, or who a commit records. `tenant` comes from the verified issuer.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Who {
    Person { tenant: u8, person: Person },
    App { app: App, behind: Person },
    Platform,
}

impl Who {
    pub fn tenant(self) -> Option<u8> {
        if let Who::Person { tenant, .. } = self {
            Some(tenant)
        } else {
            None
        }
    }
    pub fn person(self) -> Option<Person> {
        if let Who::Person { person, .. } = self {
            Some(person)
        } else {
            None
        }
    }
}

/// A message to the same id in another app, with the person behind its cause. A commit holds it, so it stays here
/// and may be delivered again: the receiver answers a repeat from its decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Message {
    pub from: App,
    pub id: Id,
    pub seq: u8,
    pub to: App,
    pub published: bool,
    pub behind: Person,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Order {
    pub home: App, // Not the kernel's: where it was made, for the properties.
    pub code: Code,
    pub last_by: Who,
    pub sent: u8,
    pub foreign: Option<App>, // Where an applied message of it landed: the id it got back (S-WORK-06).
    pub fired: Option<bool>,  // The last follow-on's outcome.
    pub answer: Option<(App, bool)>, // The last answer journaled: who sent that message, and if it applied.
}

impl Order {
    pub fn new(home: App, code: Code, by: Who) -> Order {
        Order {
            home,
            code,
            last_by: by,
            sent: 0,
            foreign: None,
            fired: None,
            answer: None,
        }
    }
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

/// What a version of an app declares: its type and policy, reduced to its one alias and whether it asks for the
/// person behind a message. T0.B does: it lets a sender it names act only for a person who holds a grant in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Bundle {
    pub alias: Option<App>,
    pub asks_for_the_person_behind: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct World {
    pub registry: BTreeMap<Key, bool>, // The platform logs: an app made, true once deleted.
    pub bundles: BTreeMap<Key, Bundle>, // None until its first deploy.
    pub data_keys: BTreeSet<Key>,      // What an app's data is sealed under.
    pub grants: BTreeMap<Key, Grant>,  //
    pub orders: BTreeMap<Key, Order>,  //
    pub holders: BTreeMap<Key, Id>,    // A unique key value's holder (S-COMMIT-04, in one step).
    pub timers: BTreeMap<Key, (Who, Option<Level>)>, // The stored identity. A level only if a race removes its rule.
    pub decided: BTreeMap<(Key, Key, u8), bool>, // For messages: receiver, sender, seq. A refusal is a record.
    pub counts: BTreeSet<Key>,         // Whether an app has counted a refusal (S-OBSERVE-07).
    pub wire: BTreeSet<Message>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Read { id: Id },
    Create { id: Id, code: Code },
    Update { id: Id },
    Arm { id: Id },
    Send { id: Id, published: bool, to: App }, // `to` is what the action asks for. The authorizer holds it to the alias.
    Grant { person: Person, level: Level },
    Revoke { person: Person },
    Deploy { target: Option<App> }, // A new version whose one import is `target`.
    Delete,
}

impl Op {
    /// Before an app's first bundle it has no record types, so only the moves that change the app work.
    pub fn needs_a_bundle(self) -> bool {
        matches!(
            self,
            Op::Read { .. } | Op::Create { .. } | Op::Update { .. } | Op::Arm { .. } | Op::Send { .. }
        )
    }
    /// A refusal costs one move to count, so only this one op counts, to keep the search small: see the README.
    pub fn stands_for_every_refusal(self) -> bool {
        self == Op::Read { id: 1 }
    }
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
    Call {
        who: Who,
        token: Option<App>,
        app: App,
        op: Op,
    }, // `token`: a credential bound to one app (S-AUTH-02).
    CreateApp {
        who: Who,
        token: Option<App>,
        tenant: u8,
        named_person: Option<Person>,
    },
    Fire {
        app: App,
        id: Id,
    },
    Deliver(Message), // The receiver's commit, and its answer journaled in the sender.
}

/// The maps whose keys carry a scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Order,
    Grant,
    Holder,
    Bundle,
    Timer,
    DataKey,
    Count,
    Registry,
}

/// Each rule stays in the code, and a race removes one. See `props::RACES`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    KeyedByApp(Kind),
    KeyedByTenant(Kind),
    MessageKeysNameTheirActors,
    AuthenticatorTakesTheTenantFromTheCredential,
    ATokenStaysOnItsApp,
    ReadsNeedAGrant,
    WritesNeedAGrant,
    PlatformHasNoPermitOnRecords,
    NoKernelRuleKeysOnARoleCalledOwner,
    AnAppIsMadeOnlyForAPerson,
    TheMakerComesFromTheCredential,
    MovesReadTheCurrentGrants,
    AnUpdateWritesOnlyItsOwnApp,
    AnImportRevealsNothingOfAnotherTenant,
    AnImportStaysInItsTenant,
    AnAppDoesNotImportItself,
    AMessageGoesOnlyThroughItsAlias,
    TheSenderChecksItsTarget,
    AMessageNamesItsPerson,
    AMessageLandsInItsReceiver,
    AReceiverAuthorizesItsOwnMessages,
    AReceiverRefusesWhatItDoesNotPublish,
    AReceiverReadsOnlyItsOwnGrants,
    AReceiverKeepsItsDecision,
    AMessageActsAsItsSendingApp,
    ARefusalWritesOnlyItsRecord,
    AMessageBringsNoGrant,
    AnAnswerGoesToItsSender,
    FollowOnIsDecidedWhenItFires,
    FollowOnKeepsItsStarter,
    ATimerStoresItsStarter,
    ADeleteDestroysItsDataKey,
    ADeletedIdIsNeverReused,
    NothingWritesIntoADeletedApp,
    NoAnswerDependsOnAnotherTenantsDelete,
    ARefusalInsideTheTenantIsCounted,
    AnotherTenantsRefusalIsNotCounted,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct State {
    pub moves_left: u8,
    pub real: World,
    pub truth: Truth,
    pub broken: u32, // Which promises a step broke: see props.rs.
}

pub struct Isolation {
    pub moves: u8, // The moves callers may commit. Follow-ons and deliveries are free.
    pub removed: Option<Rule>,
    pub calls: Vec<(Who, Option<App>, App, Op)>,
}

impl Isolation {
    /// Every caller may try every op at every app, one never made included.
    pub fn new(moves: u8, removed: Option<Rule>) -> Isolation {
        let mut calls = vec![];
        for (who, token) in Self::callers() {
            for app in App::every().filter(|&app| token != Some(app)) {
                let mut ops = vec![Op::Delete, Op::Deploy { target: None }];
                ops.extend(app.nameable().map(|target| Op::Deploy { target: Some(target) }));
                for id in IDS {
                    ops.extend([Op::Read { id }, Op::Update { id }, Op::Arm { id }]);
                    ops.extend(CODES.map(|code| Op::Create { id, code }));
                    ops.extend(
                        app.nameable()
                            .into_iter()
                            .flat_map(|to| [true, false].map(|published| Op::Send { id, published, to })),
                    );
                }
                for person in PEOPLE {
                    ops.push(Op::Revoke { person });
                    ops.extend(OFFERED.map(|level| Op::Grant { person, level }));
                }
                calls.extend(ops.into_iter().map(|op| (who, token, app, op)));
            }
        }
        Isolation { moves, removed, calls }
    }

    /// Ann and Bob of each tenant, Ann again with a token for her tenant's app A alone, and the platform. T0's Ann
    /// and T1's Ann are different people with the same number. A token at its own app is Ann, so it is not tried there.
    fn callers() -> Vec<(Who, Option<App>)> {
        let person = |tenant, person| Who::Person { tenant, person };
        let people = TENANTS.into_iter().flat_map(|t| PEOPLE.map(|p| (person(t, p), None)));
        let tokens = TENANTS.into_iter().map(|t| (person(t, ANN), Some(App::new(t, 0))));
        people.chain(tokens).chain([(Who::Platform, None)]).collect()
    }

    pub fn has(&self, rule: Rule) -> bool {
        self.removed != Some(rule)
    }

    /// The one place a key is built from its scope.
    pub fn key(&self, kind: Kind, app: App, id: u8) -> Key {
        Key {
            tenant: if self.has(Rule::KeyedByTenant(kind)) {
                app.tenant
            } else {
                ANY
            },
            app: if self.has(Rule::KeyedByApp(kind)) { app.n } else { ANY },
            id,
        }
    }

    pub fn message_key(&self, m: &Message) -> (Key, Key, u8) {
        let scoped = |a: App| match self.has(Rule::MessageKeysNameTheirActors) {
            true => Key {
                tenant: a.tenant,
                app: a.n,
                id: m.id,
            },
            false => Key {
                tenant: ANY,
                app: ANY,
                id: m.id,
            },
        };
        (scoped(m.to), scoped(m.from), m.seq)
    }

    pub fn status(&self, w: &World, x: App) -> Status {
        let bundle = w.bundles.get(&self.key(Kind::Bundle, x, 0));
        match (w.registry.get(&self.key(Kind::Registry, x, 0)), bundle) {
            (None, _) => Status::Absent,
            (Some(true), _) => Status::Deleted,
            (Some(false), None) => Status::NoBundle,
            (Some(false), Some(_)) => Status::Served,
        }
    }

    pub fn is_live(&self, w: &World, app: App) -> bool {
        w.data_keys.contains(&self.key(Kind::DataKey, app, 0))
    }

    /// Only a race makes this true: a delete in another tenant changes what is decided here.
    fn another_tenants_delete_shows(&self, w: &World, app: App) -> bool {
        !self.has(Rule::NoAnswerDependsOnAnotherTenantsDelete)
            && w.registry.iter().any(|(k, &deleted)| deleted && k.tenant != app.tenant)
    }

    /// The level the authorizer sees: the grant as it is now, with no decision cache (S-POLICY-04).
    pub fn level_of(&self, w: &World, app: App, person: Person) -> Option<Level> {
        let grant = w.grants.get(&self.key(Kind::Grant, app, person))?;
        if grant.revoked && self.has(Rule::MovesReadTheCurrentGrants) {
            None
        } else {
            Some(grant.level)
        }
    }

    fn permits(&self, who: Who, level: Option<Level>, op: Op) -> bool {
        let change_needs = if self.has(Rule::NoKernelRuleKeysOnARoleCalledOwner) {
            Level::Changer
        } else {
            Level::RoleCalledOwner
        };
        match op {
            Op::Read { .. } => level >= Some(Level::Reader) || !self.has(Rule::ReadsNeedAGrant),
            Op::Create { .. } | Op::Update { .. } | Op::Arm { .. } | Op::Send { .. } => {
                level >= Some(Level::Writer) || !self.has(Rule::WritesNeedAGrant)
            }
            // The library's built-ins let the platform give and take any role, as UniKon's control plane calls to give
            // the changing role at an install and again once no one holds it (S-POLICY-09, decision 192 (d)).
            Op::Grant { .. } | Op::Revoke { .. } => who == Who::Platform || level >= Some(change_needs),
            Op::Deploy { .. } => level >= Some(change_needs),
            Op::Delete => who == Who::Platform || level >= Some(change_needs),
        }
    }

    /// The one authorizer. Everything a call may do is decided here, and nothing is written.
    pub fn decide(&self, w: &World, who: Who, token: Option<App>, app: App, op: Op) -> Answer {
        use Answer::*;
        let refuse_if = |refused: bool| if refused { Refused } else { Done };
        if self.has(Rule::AuthenticatorTakesTheTenantFromTheCredential) && who.tenant().is_some_and(|t| t != app.tenant) {
            return Refused;
        }
        if self.has(Rule::ATokenStaysOnItsApp) && token.is_some_and(|only| only != app) {
            return Refused;
        }
        if !self.is_live(w, app) || self.another_tenants_delete_shows(w, app) {
            return Refused;
        }
        let level = match who.person() {
            Some(person) => self.level_of(w, app, person),
            None if self.has(Rule::PlatformHasNoPermitOnRecords) => None,
            None => Some(Level::Writer),
        };
        if !self.permits(who, level, op) {
            return Refused;
        }
        let bundle = w.bundles.get(&self.key(Kind::Bundle, app, 0));
        if bundle.is_none() && op.needs_a_bundle() {
            return Refused;
        }
        // A grant names a role a bundle declares (S-POLICY-03), so before its first bundle the platform gives nothing and only
        // the maker's install holds anything (S-POLICY-09, B1).
        if who == Who::Platform && matches!(op, Op::Grant { .. } | Op::Revoke { .. }) && bundle.is_none() {
            return Refused;
        }
        let order = |id: Id| w.orders.get(&self.key(Kind::Order, app, id));
        match op {
            Op::Read { id } => order(id).map_or(NotFound, |o| Value(*o)),
            Op::Create { id, .. } if order(id).is_some() => Conflict { holder: id },
            Op::Create { code, .. } => w
                .holders
                .get(&self.key(Kind::Holder, app, code))
                .map_or(Done, |&holder| Conflict { holder }),
            Op::Update { id } => order(id).map_or(NotFound, |_| Done),
            Op::Arm { id } if w.timers.contains_key(&self.key(Kind::Timer, app, id)) => Refused,
            Op::Arm { id } => order(id).map_or(NotFound, |_| Done),
            Op::Send { id, to, .. } => {
                if order(id).is_none() {
                    return NotFound;
                }
                let declared =
                    !self.has(Rule::AMessageGoesOnlyThroughItsAlias) || bundle.is_some_and(|b| b.alias == Some(to));
                refuse_if(
                    !declared || (self.has(Rule::TheSenderChecksItsTarget) && self.status(w, to) != Status::Served),
                )
            }
            Op::Grant { .. } => Done,
            Op::Revoke { person } => refuse_if(self.level_of(w, app, person).is_none()),
            Op::Deploy { target: Some(t) } => {
                let elsewhere = t.tenant != app.tenant;
                if elsewhere
                    && !self.has(Rule::AnImportRevealsNothingOfAnotherTenant)
                    && self.status(w, t) == Status::Absent
                {
                    return NotFound;
                }
                refuse_if(
                    (elsewhere && self.has(Rule::AnImportStaysInItsTenant))
                        || (t == app && self.has(Rule::AnAppDoesNotImportItself))
                        || self.status(w, t) == Status::Absent,
                )
            }
            Op::Deploy { target: None } | Op::Delete => Done,
        }
    }

    /// What a call the authorizer let through writes, in one commit.
    fn apply(&self, w: &mut World, who: Who, app: App, op: Op) -> Option<()> {
        let order_key = |id: Id| self.key(Kind::Order, app, id);
        match op {
            Op::Read { .. } => {}
            Op::Create { id, code } => {
                w.orders.insert(order_key(id), Order::new(app, code, who));
                w.holders.insert(self.key(Kind::Holder, app, code), id);
            }
            Op::Update { id } => {
                w.orders.get_mut(&order_key(id))?.last_by = who;
                if !self.has(Rule::AnUpdateWritesOnlyItsOwnApp) {
                    for other in App::every().filter(|&x| x != app) {
                        if let Some(order) = w.orders.get_mut(&self.key(Kind::Order, other, id)) {
                            order.last_by = who;
                        }
                    }
                }
            }
            Op::Arm { id } => {
                let session = who.person().and_then(|p| self.level_of(w, app, p));
                let kept = if self.has(Rule::FollowOnIsDecidedWhenItFires) {
                    None
                } else {
                    session
                };
                let stored = match who {
                    Who::Person { tenant, person } if !self.has(Rule::ATimerStoresItsStarter) => Who::Person {
                        tenant,
                        person: 1 - person,
                    },
                    _ => who,
                };
                w.timers.insert(self.key(Kind::Timer, app, id), (stored, kept));
            }
            Op::Send { id, published, to } => {
                let order = w.orders.get_mut(&order_key(id))?;
                let person = who.person()?;
                let behind = if self.has(Rule::AMessageNamesItsPerson) {
                    person
                } else {
                    1 - person
                };
                w.wire.insert(Message {
                    from: app,
                    id,
                    seq: order.sent,
                    to,
                    published,
                    behind,
                });
                order.sent += 1;
            }
            Op::Grant { person, level } => {
                w.grants
                    .insert(self.key(Kind::Grant, app, person), Grant { level, revoked: false });
            }
            Op::Revoke { person } => w.grants.get_mut(&self.key(Kind::Grant, app, person))?.revoked = true,
            Op::Deploy { target } => {
                let key = self.key(Kind::Bundle, app, 0);
                let asks = w.bundles.get(&key).is_some_and(|b| b.asks_for_the_person_behind);
                w.bundles.insert(
                    key,
                    Bundle {
                        alias: target,
                        asks_for_the_person_behind: asks,
                    },
                );
            }
            Op::Delete => {
                if self.has(Rule::ADeleteDestroysItsDataKey) {
                    w.data_keys.remove(&self.key(Kind::DataKey, app, 0));
                }
                w.registry.insert(self.key(Kind::Registry, app, 0), true);
            }
        }
        Some(())
    }

    /// A refused request is counted once in its app (S-OBSERVE-07). One from another tenant is counted where its caller's
    /// tenant can see it, which this model leaves out: all it checks is that the target's count stays as it was.
    fn count_refusal(&self, w: &mut World, who: Who, app: App) {
        let from_inside = who.tenant().is_none_or(|t| t == app.tenant);
        let counts = if from_inside {
            self.has(Rule::ARefusalInsideTheTenantIsCounted)
        } else {
            !self.has(Rule::AnotherTenantsRefusalIsNotCounted)
        };
        if counts && self.is_live(w, app) {
            w.counts.insert(self.key(Kind::Count, app, 0));
        }
    }

    /// A person makes an app, with a fresh id no caller chooses (S-TENANT-09).
    fn create_app(&self, w: &mut World, who: Who, token: Option<App>, tenant: u8, named_person: Option<Person>) {
        let by_authenticator =
            self.has(Rule::AuthenticatorTakesTheTenantFromTheCredential) && who.tenant().is_some_and(|t| t != tenant);
        let by_the_rule = self.has(Rule::AnAppIsMadeOnlyForAPerson) && (who.person().is_none() || token.is_some());
        let named = self.has(Rule::TheMakerComesFromTheCredential) && named_person.is_some();
        if by_authenticator || by_the_rule || named {
            return;
        }
        let every_id = || (0..3).map(|n| App::new(tenant, n));
        let deleted = every_id().find(|&a| self.status(w, a) == Status::Deleted);
        let reused = deleted.filter(|_| !self.has(Rule::ADeletedIdIsNeverReused));
        let Some(app) = reused.or_else(|| every_id().find(|&a| self.status(w, a) == Status::Absent)) else {
            return;
        };
        w.registry.insert(self.key(Kind::Registry, app, 0), false);
        w.data_keys.insert(self.key(Kind::DataKey, app, 0));
        // The install, as one step: the maker brings the first bundle (S-POLICY-09, B1) and UniKon's control plane, as the
        // platform, gives the maker the role these apps' statements let change the app. Here the maker holds it at once.
        let maker = who.person();
        let changer = if self.has(Rule::TheMakerComesFromTheCredential) {
            maker
        } else {
            named_person.or(maker.map(|p| 1 - p))
        };
        if let Some(person) = changer {
            w.grants.insert(
                self.key(Kind::Grant, app, person),
                Grant {
                    level: Level::Changer,
                    revoked: false,
                },
            );
        }
    }

    /// A due follow-on: it acts as its stored identity with what that identity holds now, or it is refused.
    pub fn fire(&self, w: &mut World, app: App, id: Id) {
        if !self.is_live(w, app) {
            return;
        }
        let Some((stored, session)) = w.timers.remove(&self.key(Kind::Timer, app, id)) else {
            return;
        };
        let now = stored.person().and_then(|p| self.level_of(w, app, p));
        let level = if self.has(Rule::FollowOnIsDecidedWhenItFires) {
            now
        } else {
            session
        };
        let keeps = self.has(Rule::FollowOnKeepsItsStarter);
        let (who, allowed) = if keeps {
            (stored, level >= Some(Level::Writer))
        } else {
            (Who::Platform, true)
        };
        let Some(order) = w.orders.get_mut(&self.key(Kind::Order, app, id)) else {
            return;
        };
        order.fired = Some(allowed);
        if allowed {
            order.last_by = who;
        }
    }

    /// The receiver's decision on a message it has not decided before (S-WORK-06). A sender is named by its alias.
    pub fn would_apply(&self, w: &World, m: &Message) -> bool {
        let private = self.has(Rule::AReceiverRefusesWhatItDoesNotPublish) && !m.published;
        let Some(bundle) = w.bundles.get(&self.key(Kind::Bundle, m.to, 0)) else {
            return false;
        };
        if private || !self.is_live(w, m.to) || self.another_tenants_delete_shows(w, m.to) {
            return false;
        }
        let grants_read = if self.has(Rule::AReceiverReadsOnlyItsOwnGrants) {
            m.to
        } else {
            m.from
        };
        let person_holds = self.level_of(w, grants_read, m.behind) >= Some(Level::Writer);
        let named = bundle.alias == Some(m.from);
        let permitted = if !self.has(Rule::AReceiverAuthorizesItsOwnMessages) {
            true
        } else if !self.has(Rule::AMessageActsAsItsSendingApp) {
            person_holds
        } else {
            named && (!bundle.asks_for_the_person_behind || person_holds)
        };
        permitted && w.orders.contains_key(&self.key(Kind::Order, m.to, m.id))
    }

    /// The receiver's commit, and the answer journaled in the sender. A key already decided is answered from its
    /// entry, and a deleted app commits nothing.
    pub fn deliver(&self, w: &mut World, m: &Message) {
        let key = self.message_key(m);
        if self.has(Rule::AReceiverKeepsItsDecision) && w.decided.contains_key(&key) {
            return;
        }
        let applied = self.would_apply(w, m);
        if self.is_live(w, m.to) {
            w.decided.insert(key, applied);
        }
        if applied || !self.has(Rule::ARefusalWritesOnlyItsRecord) {
            let lands = if self.has(Rule::AMessageLandsInItsReceiver) {
                m.to
            } else {
                App::new(1 - m.to.tenant, m.to.n)
            };
            let person = Who::Person {
                tenant: m.from.tenant,
                person: m.behind,
            };
            let as_app = Who::App {
                app: m.from,
                behind: m.behind,
            };
            if let Some(order) = w.orders.get_mut(&self.key(Kind::Order, lands, m.id)) {
                order.last_by = if self.has(Rule::AMessageActsAsItsSendingApp) {
                    as_app
                } else {
                    person
                };
            }
        }
        if applied && !self.has(Rule::AMessageBringsNoGrant) {
            let grant = Grant {
                level: Level::Writer,
                revoked: false,
            };
            w.grants.insert(self.key(Kind::Grant, m.to, m.behind), grant);
        }
        let to = if self.has(Rule::AnAnswerGoesToItsSender) {
            m.from
        } else {
            m.to
        };
        if (self.is_live(w, to) || !self.has(Rule::NothingWritesIntoADeletedApp))
            && let Some(order) = w.orders.get_mut(&self.key(Kind::Order, to, m.id))
        {
            order.answer = Some((m.from, applied));
            if applied {
                order.foreign = Some(m.to);
            }
        }
    }

    /// One app as the flat store shows it, through the same keys the authorizer reads it by, in truth's shape.
    pub fn view(&self, w: &World, x: App) -> AppState {
        let bundle = w.bundles.get(&self.key(Kind::Bundle, x, 0));
        let decided = |m: &Message| w.decided.get(&self.message_key(m)).map(|&v| ((m.from, m.id, m.seq), v));
        AppState {
            status: self.status(w, x),
            data_key: self.is_live(w, x),
            alias: bundle.and_then(|b| b.alias),
            asks_for_the_person_behind: bundle.is_some_and(|b| b.asks_for_the_person_behind),
            grants: PEOPLE.map(|p| w.grants.get(&self.key(Kind::Grant, x, p)).copied()),
            orders: IDS.map(|id| w.orders.get(&self.key(Kind::Order, x, id)).copied()),
            holders: CODES.map(|code| w.holders.get(&self.key(Kind::Holder, x, code)).copied()),
            timers: IDS.map(|id| w.timers.get(&self.key(Kind::Timer, x, id)).map(|t| t.0)),
            decided: w.wire.iter().filter(|m| m.to == x).filter_map(decided).collect(),
            refusal_counted: w.counts.contains(&self.key(Kind::Count, x, 0)),
        }
    }

    /// A call: both answers compared, then its commit, if it has one, on both sides.
    fn call(&self, s: &State, who: Who, token: Option<App>, app: App, op: Op) -> Option<State> {
        let real = self.decide(&s.real, who, token, app, op);
        let truth = s.truth.answer(who, token, app, op);
        let step = Step::Call { who, token, app, op };
        let broken = props::audit_answer(self, s, step, real, truth);
        let refusal_counts = op.stands_for_every_refusal() && (real == Answer::Refused || truth == Answer::Refused);
        if broken == 0 && (s.moves_left == 0 || !(real == Answer::Done || truth == Answer::Done || refusal_counts)) {
            return None;
        }
        let mut t = s.clone();
        t.broken |= broken;
        if s.moves_left > 0 {
            if real == Answer::Done {
                self.apply(&mut t.real, who, app, op);
            } else if real == Answer::Refused && op.stands_for_every_refusal() {
                self.count_refusal(&mut t.real, who, app);
            }
            t.truth.commit(who, app, op, truth);
        }
        self.after_a_move(s, t, step)
    }

    /// A move that changes nothing costs nothing and is no new state.
    fn after_a_move(&self, s: &State, mut t: State, step: Step) -> Option<State> {
        let unchanged = t.real == s.real && t.truth == s.truth;
        if unchanged && t.broken == s.broken {
            return None;
        }
        if !unchanged {
            if t.broken == s.broken {
                t.broken |= props::audit_step(self, s, &t, step); // A wrong answer is reported, and its writes follow from it.
            }
            if matches!(step, Step::Call { .. } | Step::CreateApp { .. }) {
                t.moves_left -= 1;
            }
        }
        Some(t)
    }
}

impl Model for Isolation {
    type State = State;
    type Action = Step;

    /// Every app starts with an Order 1 under key value 0.
    fn init_states(&self) -> Vec<State> {
        let mut w = World::default();
        for app in App::starting() {
            let maker = app.maker();
            w.registry.insert(self.key(Kind::Registry, app, 0), false);
            w.data_keys.insert(self.key(Kind::DataKey, app, 0));
            w.grants.insert(
                self.key(Kind::Grant, app, maker),
                Grant {
                    level: Level::Changer,
                    revoked: false,
                },
            );
            self.apply(
                &mut w,
                Who::Person {
                    tenant: app.tenant,
                    person: maker,
                },
                app,
                Op::Create { id: 1, code: 0 },
            );
            let alias = (app.tenant == 0).then(|| App::new(0, 1 - app.n));
            let bundle = Bundle {
                alias,
                asks_for_the_person_behind: app == App::new(0, 1),
            };
            w.bundles.insert(self.key(Kind::Bundle, app, 0), bundle);
        }
        vec![State {
            moves_left: self.moves,
            real: w,
            truth: Truth::start(),
            broken: 0,
        }]
    }

    /// A step that broke a promise ends its run.
    fn actions(&self, s: &State, out: &mut Vec<Step>) {
        if s.broken != 0 {
            return;
        }
        out.extend(
            self.calls
                .iter()
                .map(|&(who, token, app, op)| Step::Call { who, token, app, op }),
        );
        for (who, token) in Self::callers() {
            for tenant in TENANTS {
                for named_person in [None, Some(ANN), Some(BOB)] {
                    out.push(Step::CreateApp {
                        who,
                        token,
                        tenant,
                        named_person,
                    });
                }
            }
        }
        for app in App::every() {
            let armed = IDS
                .into_iter()
                .filter(|&id| s.real.timers.contains_key(&self.key(Kind::Timer, app, id)));
            out.extend(armed.map(|id| Step::Fire { app, id }));
        }
        out.extend(s.real.wire.iter().map(|&m| Step::Deliver(m)));
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        if let Step::Call { who, token, app, op } = step {
            return self.call(s, who, token, app, op);
        }
        let mut t = s.clone();
        match step {
            Step::Call { .. } => {}
            Step::CreateApp { .. } if s.moves_left == 0 => return None,
            Step::CreateApp {
                who,
                token,
                tenant,
                named_person,
            } => {
                self.create_app(&mut t.real, who, token, tenant, named_person);
                t.truth.create_app(who, token, tenant, named_person);
            }
            Step::Fire { app, id } => {
                self.fire(&mut t.real, app, id);
                t.truth.fire(app, id);
            }
            Step::Deliver(m) => {
                self.deliver(&mut t.real, &m);
                t.truth.deliver(&m);
            }
        }
        self.after_a_move(s, t, step)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        props::all()
    }
}

impl fmt::Debug for App {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "T{}.{}",
            self.tenant,
            ["A", "B", "C"].get(self.n as usize).unwrap_or(&"?")
        )
    }
}

impl fmt::Debug for Who {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let name = |person: Person| ["Ann", "Bob"][person as usize];
        match *self {
            Who::Person { tenant, person } => write!(f, "{} of T{tenant}", name(person)),
            Who::App { app, behind } => write!(f, "app {app:?} for {}", name(behind)),
            Who::Platform => write!(f, "the platform"),
        }
    }
}
