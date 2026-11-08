//! What SPEC says should be so, written apart from `model.rs`. It shares none of its door, only the two small sorters
//! of ops on `Op`, so a mistake in those is on both sides.
//!
//! Each app is one `AppState` and each tenant an array of them, so there is no key here to get wrong. The function
//! that decides for an app takes that app's state and the statuses in its own tenant's registry, and nothing else,
//! so by its type it can read no other app's records and no other tenant at all. Only a message and its answer
//! write across two apps. So each app's state here depends only on its own calls, the messages sent to it, the
//! answers to its own messages and, for a send's or a deploy's answer, its tenant's registry. That stands in for the
//! run S-TENANT-07 compares with, and nothing is run twice.

use crate::model::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Status {
    #[default]
    Absent,
    NoBundle,
    Served,
    Deleted,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct AppState {
    pub status: Status,
    pub data_key: bool,
    pub alias: Option<App>,
    pub asks_for_the_person_behind: bool,
    pub grants: [Option<Grant>; 2],
    pub orders: [Option<Order>; 2],
    pub holders: [Option<Id>; 2],
    pub timers: [Option<Who>; 2],
    pub decided: BTreeMap<(App, Id, u8), bool>,
    pub refusal_counted: bool,
}

impl AppState {
    pub fn holds(&self, person: Person, need: Level) -> bool {
        self.grants[person as usize].is_some_and(|g| !g.revoked && g.level >= need)
    }

    fn is_the_last_owner(&self, person: Person) -> bool {
        self.holds(person, Level::Owner) && !PEOPLE.iter().any(|&p| p != person && self.holds(p, Level::Owner))
    }

    /// The door. It reads this app's state and, for a send or a deploy only, its own tenant's registry.
    fn answer(&self, me: App, registry: [Status; 3], who: Who, op: Op) -> Answer {
        use Answer::*;
        if !self.data_key {
            return Refused; // Never made, or deleted: nothing of it can be opened.
        }
        let holds = |need| who.person().is_some_and(|p| self.holds(p, need));
        let allowed = match op {
            Op::Read { .. } => holds(Level::Reader),
            Op::Create { .. } | Op::Update { .. } | Op::Arm { .. } | Op::Send { .. } => holds(Level::Writer),
            Op::Grant { .. } | Op::Revoke { .. } | Op::Deploy { .. } => holds(Level::Owner),
            Op::Delete => who == Who::Platform || holds(Level::Owner),
        };
        if !allowed || (self.status == Status::NoBundle && op.needs_a_bundle()) {
            return Refused;
        }
        let order = |id: Id| self.orders[at(id)];
        match op {
            Op::Read { id } => order(id).map_or(NotFound, Value),
            Op::Create { id, .. } if order(id).is_some() => Conflict { holder: id },
            Op::Create { code, .. } => self.holders[code as usize].map_or(Done, |holder| Conflict { holder }),
            Op::Update { id } => order(id).map_or(NotFound, |_| Done),
            Op::Arm { id } if self.timers[at(id)].is_some() => Refused,
            Op::Arm { id } => order(id).map_or(NotFound, |_| Done),
            Op::Send { id, .. } if order(id).is_none() => NotFound,
            Op::Send { to, .. } if self.alias == Some(to) && registry[to.n as usize] == Status::Served => Done,
            Op::Send { .. } => Refused,
            Op::Grant { person, level } if self.is_the_last_owner(person) && level != Level::Owner => Refused,
            Op::Revoke { person } if !self.holds(person, Level::Reader) || self.is_the_last_owner(person) => Refused,
            Op::Deploy { target: Some(t) } if t.tenant != me.tenant || t == me => Refused,
            Op::Deploy { target: Some(t) } if registry[t.n as usize] == Status::Absent => Refused,
            Op::Grant { .. } | Op::Revoke { .. } | Op::Deploy { .. } | Op::Delete => Done,
        }
    }

    /// A message the receiver has not decided before, decided by the receiver alone (S-WORK-06).
    fn would_apply(&self, m: &Message) -> bool {
        let person_holds = self.holds(m.behind, Level::Writer);
        m.published
            && self.status == Status::Served
            && self.alias == Some(m.from)
            && (!self.asks_for_the_person_behind || person_holds)
            && self.orders[at(m.id)].is_some()
    }
}

/// Every app apart, and the messages their commits hold.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Truth {
    pub tenants: [[AppState; 3]; 2],
    pub wire: BTreeSet<Message>,
}

impl Truth {
    /// T0's apps have imported each other, and T0.B asks for the person behind a message. T1's are unconnected.
    pub fn start() -> Truth {
        let mut truth = Truth {
            tenants: Default::default(),
            wire: BTreeSet::new(),
        };
        for x in App::starting() {
            let s = truth.app_mut(x);
            let owner = x.first_owner();
            s.status = Status::Served;
            s.data_key = true;
            s.grants[owner as usize] = Some(Grant {
                level: Level::Owner,
                revoked: false,
            });
            s.orders[0] = Some(Order::new(
                x,
                0,
                Who::Person {
                    tenant: x.tenant,
                    person: owner,
                },
            ));
            s.holders[0] = Some(1);
            s.alias = (x.tenant == 0).then(|| App::new(0, 1 - x.n));
            s.asks_for_the_person_behind = x == App::new(0, 1);
        }
        truth
    }

    pub fn app(&self, x: App) -> &AppState {
        &self.tenants[x.tenant as usize][x.n as usize]
    }

    fn app_mut(&mut self, x: App) -> &mut AppState {
        &mut self.tenants[x.tenant as usize][x.n as usize]
    }

    /// A caller from another tenant, or with a token for another app, is refused before anything is read.
    pub fn answer(&self, who: Who, token: Option<App>, app: App, op: Op) -> Answer {
        if who.tenant().is_some_and(|t| t != app.tenant) || token.is_some_and(|only| only != app) {
            return Answer::Refused;
        }
        let tenant = &self.tenants[app.tenant as usize];
        self.app(app).answer(app, tenant.each_ref().map(|s| s.status), who, op)
    }

    /// What a call's answer writes: a move, or the once-only count of a refusal from inside the tenant.
    pub fn commit(&mut self, who: Who, app: App, op: Op, answer: Answer) {
        let from_inside = who.tenant().is_none_or(|t| t == app.tenant);
        if answer == Answer::Refused && op.stands_for_every_refusal() && from_inside && self.app(app).data_key {
            self.app_mut(app).refusal_counted = true;
        }
        if answer != Answer::Done {
            return;
        }
        let s = self.app_mut(app);
        match op {
            Op::Read { .. } => {}
            Op::Create { id, code } => {
                s.orders[at(id)] = Some(Order::new(app, code, who));
                s.holders[code as usize] = Some(id);
            }
            Op::Update { id } => s.orders[at(id)].as_mut().expect("the door found it").last_by = who,
            Op::Arm { id } => s.timers[at(id)] = Some(who),
            Op::Send { id, published, to } => {
                let order = s.orders[at(id)].as_mut().expect("the door found it");
                let behind = who.person().expect("the door holds a person");
                let message = Message {
                    from: app,
                    id,
                    seq: order.sent,
                    to,
                    published,
                    behind,
                };
                order.sent += 1;
                self.wire.insert(message);
            }
            Op::Grant { person, level } => s.grants[person as usize] = Some(Grant { level, revoked: false }),
            Op::Revoke { person } => s.grants[person as usize].as_mut().expect("the door found it").revoked = true,
            Op::Deploy { target } => {
                s.alias = target;
                s.status = Status::Served;
            }
            Op::Delete => {
                s.status = Status::Deleted;
                s.data_key = false;
            }
        }
    }

    /// A person makes an app with a fresh id, and is its first owner. An owner named in the input is refused.
    pub fn create_app(&mut self, who: Who, token: Option<App>, tenant: u8, named_owner: Option<Person>) {
        let Who::Person { tenant: own, person } = who else {
            return;
        };
        if own != tenant || token.is_some() || named_owner.is_some() {
            return;
        }
        let apps = &mut self.tenants[tenant as usize];
        let Some(s) = apps.iter_mut().find(|s| s.status == Status::Absent) else {
            return;
        };
        s.status = Status::NoBundle;
        s.data_key = true;
        s.grants[person as usize] = Some(Grant {
            level: Level::Owner,
            revoked: false,
        });
    }

    /// A due follow-on acts as who armed it, with what that person holds now. A deleted app does nothing.
    pub fn fire(&mut self, app: App, id: Id) {
        let s = self.app_mut(app);
        if !s.data_key {
            return;
        }
        let Some(starter) = s.timers[at(id)].take() else { return };
        let allowed = starter.person().is_some_and(|p| s.holds(p, Level::Writer));
        let Some(order) = s.orders[at(id)].as_mut() else { return };
        order.fired = Some(allowed);
        if allowed {
            order.last_by = starter;
        }
    }

    /// The receiver decides once and keeps its decision, and a refusal writes only that. Then the answer returns to
    /// the sender. A deleted sender's message still lands, and its answer has nowhere to be journaled, so it goes: the
    /// default line on S-WORK-06, whose count this model leaves out.
    pub fn deliver(&mut self, m: &Message) {
        let key = (m.from, m.id, m.seq);
        if !self.wire.contains(m) || self.app(m.to).decided.contains_key(&key) {
            return;
        }
        let receiver = self.app_mut(m.to);
        let applied = receiver.would_apply(m);
        if receiver.data_key {
            receiver.decided.insert(key, applied);
        }
        if applied {
            let by = Who::App {
                app: m.from,
                behind: m.behind,
            };
            receiver.orders[at(m.id)]
                .as_mut()
                .expect("it would not apply otherwise")
                .last_by = by;
        }
        let sender = self.app_mut(m.from);
        if sender.data_key
            && let Some(order) = sender.orders[at(m.id)].as_mut()
        {
            order.answer = Some((m.from, applied));
            if applied {
                order.foreign = Some(m.to);
            }
        }
    }
}
