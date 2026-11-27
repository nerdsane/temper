//! What a client asks of any loaded app, from the app's own action table: declared actions on many records, valid and
//! invalid parameters, and repeats of what was already answered, all from the seed. `temper_sim::clients` carries each
//! ask through the faults, under its one key. Nothing here knows of an app: what it knows of a record, it was told by
//! the checks, which read the commits.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Sources};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::Bytes;
use temper_ir::schema::{InputKey, InputSource, ServerSource};
use temper_ir::sorted::SortedMap;
use temper_ir::values::{Blob, Int, Name, OpaqueId, Time, Type, Value};
use temper_kernel::claims::name_at_the_door;
use temper_kernel::commit::{CommitRecord, MoveRequest};
use temper_sim::clients::Asks;
use temper_sim::{Request, Schedule};

/// One ask in this many repeats one already answered, under the same key.
const REPEAT_ONE_IN: usize = 6;
/// One first move in this many goes to a record that is there already, and one other move to one that is not.
const WRONG_RECORD_ONE_IN: usize = 6;
/// One ask in this many makes a new record, or goes on from a first move to a record that is there already.
const NEW_RECORD_ONE_IN: usize = 5;
/// One ask in this many is any action of the table, whatever its record's status.
const ANY_ACTION_ONE_IN: usize = 6;
/// One request in this many has parameters its schema refuses.
const INVALID_ONE_IN: usize = 10;
/// How deep a value goes, so a type that holds itself ends.
const DEEPEST: u32 = 4;

/// What a value is drawn from: around where a guard's comparisons tend to sit.
const INTS: [i128; 12] = [-1, 0, 1, 2, 3, 5, 10, 100, 500, 501, 1000, 1001];
const TEXTS: [&str; 6] = ["", "a", "b", "lost", "a longer text", "first"];
const MILLIS: [i128; 4] = [0, 1, 1_000, 60_000];

/// One record a commit has shown, as far as a client needs: the actor it sits in, and its id. A record of a type with an
/// actor of its own sits in the actor the door names for its type and id, as a user's request reaches it (DST findings
/// 171): admission's seed check runs these asks, so a name no user's request gives would be refused there.
type Place = (String, OpaqueId);

/// The records commits have shown, by type, each with the status its last commit shown left it in, so that a client can
/// ask what a record's status lets it do. A client can only name a child it has been told of.
#[derive(Clone, Debug, Default)]
pub struct Seen(Rc<RefCell<BTreeMap<Name, BTreeMap<Place, Option<Name>>>>>);

impl Seen {
    /// What a commit of this actor wrote is there to name.
    pub fn saw(&self, app: &App, actor: &str, commit: &CommitRecord) {
        for written in &commit.written {
            let status = app
                .record(&written.record)
                .and_then(|record| match written.fields.get(&record.status) {
                    Some(Value::Sum { variant, .. }) => Some(variant.clone()),
                    _ => None,
                });
            let mut held = self.0.borrow_mut();
            let records = held.entry(written.record.clone()).or_default();
            records.insert((actor.to_owned(), written.id.clone()), status);
        }
    }

    /// One record of this type, if any has been seen, the seed choosing.
    fn one_of(&self, of: &Name, rng: &mut Schedule) -> Option<Place> {
        let held = self.0.borrow();
        let records = held.get(of)?;
        records.keys().nth(rng.choose(records.len())).cloned()
    }

    /// One record of any type, with its status.
    fn any(&self, rng: &mut Schedule) -> Option<(Name, Place, Option<Name>)> {
        let held = self.0.borrow();
        let types: Vec<&Name> = held.keys().collect();
        if types.is_empty() {
            return None;
        }
        let of = types[rng.choose(types.len())];
        let records = held.get(of)?;
        let (place, status) = records.iter().nth(rng.choose(records.len()))?;
        Some((of.clone(), place.clone(), status.clone()))
    }
}

/// What the clients of one seed's run ask.
#[derive(Debug)]
pub struct TableAsks {
    app: App,
    next_record: u64,
    /// The record ids sent to so far, for each record type with an actor of its own.
    roots: BTreeMap<Name, Vec<String>>,
    seen: Seen,
    /// What has been answered, and nobody is asking again.
    answered: Vec<Request>,
}

impl Asks for TableAsks {
    fn next(&mut self, _client: usize, key: &str, rng: &mut Schedule) -> Option<Request> {
        if !self.answered.is_empty() && rng.choose(REPEAT_ONE_IN) == 0 {
            return Some(self.answered.remove(rng.choose(self.answered.len())));
        }
        let (action, (actor, record)) = self.what_next(rng);
        let mut input = self.input_for(&action, rng);
        let mut name = action.name.clone();
        if rng.choose(INVALID_ONE_IN) == 0 {
            invalidate(&mut input, &mut name, &action, rng);
        }
        let request = MoveRequest {
            set: action.record.clone(),
            action: name,
            record,
            input,
            principal: principal_of(rng),
            key: key.to_owned(),
            trace_context: format!("trace of {key}").into_bytes(),
            platform_positions: vec![],
            stored_bytes: stored_bytes_for(&action),
        };
        Some(request_of(&actor, &request))
    }

    fn settled(&mut self, _client: usize, asked: &Request, _reply: &[u8]) {
        self.answered.push(asked.clone());
    }
}

impl TableAsks {
    pub fn over(app: App, seen: Seen) -> Self {
        Self {
            app,
            next_record: 0,
            roots: BTreeMap::new(),
            seen,
            answered: vec![],
        }
    }

    /// Usually a move a record's status lets it make, on a record a commit has shown, then a first move on a new record,
    /// and now and then any action of the table anywhere, which is how a refusal for a status or a missing record gets
    /// tried. A type whose first move the draw rarely passes still gets asked until it has records to move.
    fn what_next(&mut self, rng: &mut Schedule) -> (Action, Place) {
        if rng.choose(ANY_ACTION_ONE_IN) != 0
            && rng.choose(NEW_RECORD_ONE_IN) != 0
            && let Some((of, place, status)) = self.seen.any(rng)
        {
            let fits = |action: &&Action| {
                action.record == of
                    && match &action.sources {
                        Sources::Absent | Sources::Imported => false,
                        Sources::Statuses(from) | Sources::Opening(from) => {
                            status.as_ref().is_some_and(|status| from.contains(status))
                        }
                    }
            };
            let fitting: Vec<&Action> = self.app.actions.iter().filter(fits).collect();
            if !fitting.is_empty() {
                return (fitting[rng.choose(fitting.len())].clone(), place);
            }
        }
        // Nothing to move yet, or now and then more of it: a first move, on a record no one has named.
        if rng.choose(ANY_ACTION_ONE_IN) != 0 {
            let first_moves: Vec<&Action> = self
                .app
                .actions
                .iter()
                .filter(|action| {
                    matches!(
                        action.sources,
                        Sources::Absent | Sources::Imported | Sources::Opening(_)
                    )
                })
                .filter(|action| {
                    self.app
                        .record(&action.record)
                        .is_some_and(|record| record.parent.is_none())
                })
                .collect();
            if !first_moves.is_empty() {
                let action = first_moves[rng.choose(first_moves.len())].clone();
                self.next_record += 1;
                let id = format!("{}-{}", action.record.as_str().to_lowercase(), self.next_record);
                self.roots.entry(action.record.clone()).or_default().push(id.clone());
                let actor = name_at_the_door(&action.record, &id);
                return (action, (actor, OpaqueId::new(id)));
            }
        }
        let action = self.app.actions[rng.choose(self.app.actions.len())].clone();
        let place = self.place_for(&action, rng);
        (action, place)
    }

    /// Which actor and record a move of this action goes to: usually the kind it can run on.
    fn place_for(&mut self, action: &Action, rng: &mut Schedule) -> (String, OpaqueId) {
        let parent = self.app.record(&action.record).and_then(|record| record.parent.clone());
        if let Some(parent) = parent {
            return self.child_place(&action.record, &parent, rng);
        }
        let first_move = matches!(
            action.sources,
            Sources::Absent | Sources::Imported | Sources::Opening(_)
        );
        let is_new = if first_move {
            rng.choose(WRONG_RECORD_ONE_IN) != 0
        } else {
            rng.choose(WRONG_RECORD_ONE_IN) == 0
        };
        let known = self.roots.entry(action.record.clone()).or_default();
        let id = if is_new || known.is_empty() {
            self.next_record += 1;
            let id = format!("{}-{}", action.record.as_str().to_lowercase(), self.next_record);
            known.push(id.clone());
            id
        } else {
            known[rng.choose(known.len())].clone()
        };
        (name_at_the_door(&action.record, &id), OpaqueId::new(id))
    }

    /// A child commits have shown, or one no commit has, in an actor of its parent's type.
    fn child_place(&mut self, child: &Name, parent: &Name, rng: &mut Schedule) -> (String, OpaqueId) {
        if rng.choose(WRONG_RECORD_ONE_IN) != 0
            && let Some(found) = self.seen.one_of(child, rng)
        {
            return found;
        }
        let parents = self.roots.entry(parent.clone()).or_default();
        if parents.is_empty() {
            self.next_record += 1;
            parents.push(format!("{}-{}", parent.as_str().to_lowercase(), self.next_record));
        }
        let root = parents[rng.choose(parents.len())].clone();
        let actor = name_at_the_door(parent, &root);
        (actor, OpaqueId::of_child(&OpaqueId::new(root), "no-such-child"))
    }

    fn input_for(&mut self, action: &Action, rng: &mut Schedule) -> Vec<(String, Value)> {
        let keys = action.input.keys.iter();
        let callers = keys.filter(|key| matches!(key.source, InputSource::Caller));
        let callers: Vec<InputKey> = callers.cloned().collect();
        callers
            .iter()
            .map(|key| (key.name.as_str().to_owned(), self.value_of(&key.ty, rng, 0)))
            .collect()
    }

    /// A value of this type, from the seed.
    fn value_of(&mut self, ty: &Type, rng: &mut Schedule, depth: u32) -> Value {
        match ty {
            Type::Bool => Value::Bool(rng.choose(2) == 0),
            Type::Int => Value::Int(Int::from_i128(INTS[rng.choose(INTS.len())])),
            Type::Text => Value::Text(TEXTS[rng.choose(TEXTS.len())].into()),
            Type::Time => Value::Time(Time(Int::from_i128(MILLIS[rng.choose(MILLIS.len())]))),
            Type::Milliseconds => Value::Milliseconds(Int::from_i128(MILLIS[rng.choose(MILLIS.len())])),
            Type::Blob => Value::Blob(Blob {
                hash: vec![7; 32],
                size: Bytes(1),
            }),
            Type::Bytes => Value::Bytes(TEXTS[rng.choose(TEXTS.len())].as_bytes().to_vec()),
            Type::Record(fields) => Value::Record(
                fields
                    .iter()
                    .map(|(name, ty)| (name.clone(), self.value_of(ty, rng, depth + 1)))
                    .collect(),
            ),
            Type::List(item) => Value::List(self.items_of(item, rng, depth)),
            Type::Set(item) => Value::Set(self.items_of(item, rng, depth).into_iter().collect()),
            Type::Map(key, value) => {
                let keys = self.items_of(key, rng, depth);
                let entries = keys.into_iter().map(|key| (key, self.value_of(value, rng, depth + 1)));
                Value::Map(entries.collect())
            }
            Type::Sum(variants) => self.sum_of(variants, rng, depth),
            Type::Id(record) => self.id_of(record, rng),
            Type::ForeignId(alias) => Value::ForeignId {
                alias: alias.clone(),
                id: OpaqueId::new("foreign-1".to_owned()),
            },
            Type::User => Value::User(OpaqueId::new("person-1".to_owned())),
            Type::Principal => Value::Principal(principal_of(rng)),
        }
    }

    fn items_of(&mut self, item: &Type, rng: &mut Schedule, depth: u32) -> Vec<Value> {
        let count = if depth >= DEEPEST { 0 } else { rng.choose(3) };
        (0..count).map(|_| self.value_of(item, rng, depth + 1)).collect()
    }

    fn sum_of(&mut self, variants: &SortedMap<Name, Option<Type>>, rng: &mut Schedule, depth: u32) -> Value {
        // Past the deepest, a variant that holds nothing, if the type has one.
        let plain = variants.iter().find(|(_, payload)| payload.is_none());
        let at = rng.choose(variants.len());
        let chosen = plain.filter(|_| depth >= DEEPEST).or_else(|| variants.iter().nth(at));
        let Some((variant, payload)) = chosen else {
            return Value::Bool(false);
        };
        Value::Sum {
            variant: variant.clone(),
            payload: payload
                .as_ref()
                .map(|payload| Box::new(self.value_of(payload, rng, depth + 1))),
        }
    }

    fn id_of(&mut self, record: &Name, rng: &mut Schedule) -> Value {
        let known = self.roots.entry(record.clone()).or_default();
        let id = if known.is_empty() {
            format!("{}-none", record.as_str().to_lowercase())
        } else {
            known[rng.choose(known.len())].clone()
        };
        Value::Id {
            record: record.clone(),
            id: OpaqueId::new(id),
        }
    }
}

/// A person, an agent for one, and now and then who may do little.
fn principal_of(rng: &mut Schedule) -> Principal {
    let person = || OpaqueId::new("person-1".to_owned());
    match rng.choose(12) {
        0 => Principal::verified(CallerKind::App, OpaqueId::new("app-1".to_owned()), None),
        1 => Principal::verified(CallerKind::Anonymous, OpaqueId::new("nobody".to_owned()), None),
        2..=4 => Principal::verified(
            CallerKind::AgentForPerson,
            OpaqueId::new("agent-1".to_owned()),
            Some(person()),
        ),
        _ => Principal::verified(CallerKind::Person, person(), Some(person())),
    }
}

/// Parameters the action's own schema refuses, or an action the table does not hold.
fn invalidate(input: &mut Vec<(String, Value)>, name: &mut Name, action: &Action, rng: &mut Schedule) {
    let wrong = Value::List(vec![Value::Bool(true), Value::Bool(false)]);
    match rng.choose(4) {
        0 if !input.is_empty() => {
            let dropped = rng.choose(input.len());
            let left_out = action
                .input
                .keys
                .iter()
                .find(|key| key.name.as_str() == input[dropped].0);
            // A key of the optional type may be left out, so that one is an undeclared key instead.
            if left_out.is_some_and(|key| key.ty.left_out_value().is_some()) {
                input.push(("no_such_key".to_owned(), Value::Bool(true)));
            } else {
                input.remove(dropped);
            }
        }
        1 if !input.is_empty() => {
            let at = rng.choose(input.len());
            input[at].1 = wrong;
        }
        2 => {
            let mut keys = action.input.keys.iter();
            let server = keys.find(|key| matches!(key.source, InputSource::Server(_)));
            let key = server.map_or("no_such_key", |key| key.name.as_str());
            input.push((key.to_owned(), Value::Bool(true)));
        }
        3 => {
            if let Ok(undeclared) = Name::parse("no_such_action") {
                *name = undeclared;
            }
        }
        _ => input.push(("no_such_key".to_owned(), Value::Bool(true))),
    }
}

fn request_of(actor: &str, request: &MoveRequest) -> Request {
    Request {
        actor: actor.to_owned(),
        body: request.to_bytes().expect("a request drawn from a table has a form"),
    }
}

/// A move a script makes, on this actor, as one person, under its own key.
pub fn scripted(actor: &str, set: &str, action: &str, input: Vec<(String, Value)>, key: &str) -> Request {
    scripted_on(actor, actor, set, action, input, key)
}

/// What an upload route's kernel hands an action that takes stored bytes, as it would for a file it stored, and nothing
/// for any other action.
fn stored_bytes_for(action: &Action) -> Option<Blob> {
    let mut keys = action.input.keys.iter();
    keys.any(|key| key.source == InputSource::Server(ServerSource::StoredBytes))
        .then(|| Blob {
            hash: vec![7; 32],
            size: Bytes(1),
        })
}

/// The same, on this record of this actor, as the door names them.
pub fn scripted_on(
    actor: &str,
    record: &str,
    set: &str,
    action: &str,
    input: Vec<(String, Value)>,
    key: &str,
) -> Request {
    let person = || OpaqueId::new("person-1".to_owned());
    let request = MoveRequest {
        set: Name::parse(set).expect("a script names a record type"),
        action: Name::parse(action).expect("a script names an action"),
        record: OpaqueId::new(record.to_owned()),
        input,
        principal: Principal::verified(CallerKind::Person, person(), Some(person())),
        key: key.to_owned(),
        trace_context: format!("trace of {key}").into_bytes(),
        platform_positions: vec![],
        stored_bytes: None,
    };
    request_of(actor, &request)
}
