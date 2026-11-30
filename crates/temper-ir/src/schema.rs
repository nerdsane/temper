//! Each action's closed input schema (S-IR-06).
//!
//! An action's input is its own list of typed keys, apart from the record's fields, and nothing else
//! reaches the move. There is no lenient mode: a request with an undeclared key, a server-derived key
//! or a wrongly typed value is refused with a reason naming the key, and since `check_request` only
//! reads, that changes nothing. A field then changes only through an effect the action declares, which
//! may read this input. Server-derived and authority-bearing values come only from the verified
//! principal, the commit's time, the spec or stored bytes, which the kernel hands in beside the request.
//!
//! The API generated from the IR has this closed shape too, so the check is structural.

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::errors::LimitReached;
use crate::kinds::action::ImportedTime;
use crate::kinds::principal::Principal;
use crate::limits::{Below, DepthLeft, RECURSION};
use crate::values::{Blob, Name, Time, Type, Value};
//@ use vstd::prelude::*;
/*~ use crate::values::{OpaqueId, has_type, values_are_ordered}; ~*/

//@ verus! {

/*~ data { ~*/

/// The keys one action's input may hold, and no others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputSchema {
    pub keys: Vec<InputKey>,
}

/// One key of an action's input. A key of the library's optional type may be left out, meaning `None`,
/// and every other is required.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputKey {
    pub name: Name,
    pub ty: Type,
    pub source: InputSource,
}

/// Where a key's value comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputSource {
    /// The request's body gives it.
    Caller,
    /// The kernel gives it, and a request that names it is refused.
    Server(ServerSource),
}

/// What a server-derived value may come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerSource {
    /// The verified principal.
    Principal,
    /// The person the verified principal acts for.
    ActingFor,
    /// The commit's time.
    CommitTime,
    /// A value the spec itself writes.
    Spec(Value),
    /// The hash and size the kernel computed from the bytes it stored.
    StoredBytes,
}

/*~ } ~*/
//@ } // verus!

impl ServerSource {
    /// The type this source's value has, or for the spec's value, the one its key must declare.
    pub fn gives(&self, expected: &Type) -> bool {
        match self {
            ServerSource::Principal => *expected == Type::Principal,
            ServerSource::ActingFor => *expected == Type::User,
            ServerSource::CommitTime => *expected == Type::Time,
            ServerSource::StoredBytes => *expected == Type::Blob,
            ServerSource::Spec(value) => value
                .conforms_to(expected, DepthLeft::of(RECURSION))
                .unwrap_or_default(),
        }
    }
}

/*~ data { ~*/

/// What the kernel hands in beside a request, none of it from the request's body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerValues {
    pub principal: Principal,
    pub commit_time: Time,
    /// What the kernel computed from a file's bytes, on a blob field's upload route only.
    pub stored_bytes: Option<Blob>,
}

/// An input that passed its schema. Only `InputSchema::check_request` builds one, so a move can't read
/// a key its action does not declare.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedInput {
    values: BTreeMap<Name, Value>,
}

/*~ } ~*/

impl CheckedInput {
    pub fn get(&self, key: &Name) -> Option<&Value> {
        self.values.get(key)
    }

    pub fn keys(&self) -> impl Iterator<Item = &Name> {
        self.values.keys()
    }

    /// An import's times as V1 kept them, each no later than the next: its first move, its entry into its status, its
    /// last move, and the move bringing it in now (S-EVOLVE-05). The step stamps and times the record by them, so one out
    /// of that order would be a history no record had. The kernel refuses such a move before its step, and admission's
    /// explorer tries none, so the explorer meets only the imports production takes. The loader holds that the three
    /// are declared Times.
    pub fn imported_times_in_order(&self, now: &Time) -> Result<(), InputRefusal> {
        let [first, last, entered] =
            [ImportedTime::First, ImportedTime::Last, ImportedTime::Entered].map(ImportedTime::input);
        let refused = |name: &Name, reason| InputRefusal {
            key: String::from(name.as_str()),
            reason,
        };
        let mut times = Vec::new();
        for name in [&first, &entered, &last] {
            match self.get(name) {
                Some(Value::Time(time)) => times.push((name, time)),
                Some(_) | None => return Err(refused(name, InputRefusalReason::WrongType)),
            }
        }
        times.push((&last, now));
        match times
            .iter()
            .zip(times.iter().skip(1))
            .find(|(earlier, later)| later.1 < earlier.1)
        {
            Some((_, later)) => Err(refused(later.0, InputRefusalReason::OutOfOrder)),
            None => Ok(()),
        }
    }
}

/*~ data { ~*/

/// A request refused by its schema, naming the key. The key is the caller's own text, so this shows it
/// back to that caller and nothing reads it as code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputRefusal {
    pub key: String,
    pub reason: InputRefusalReason,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputRefusalReason {
    /// The schema has no such key.
    Undeclared,
    /// The kernel gives this key, and a request may not.
    ServerDerived,
    /// Its value is not of the key's declared type.
    WrongType,
    /// A declared key the request left out.
    Missing,
    /// The request gave this key twice.
    Repeated,
    /// This move has no value for a server-derived key, such as stored bytes off the upload route.
    NoServerValue,
    /// Its value is nested past the limit.
    Limit(LimitReached),
    /// An import's time that V1 could not have kept: its first move after its entry into its status, its entry after
    /// its last move, or its last move after the move bringing it in (S-EVOLVE-05).
    OutOfOrder,
}

/*~ } ~*/

impl InputSchema {
    pub fn key(&self, name: &Name) -> Option<&InputKey> {
        self.keys.iter().find(|key| key.name == *name)
    }

    /// Reads one request's keys against this schema, and refuses at the first that does not fit.
    pub fn check_request(
        &self,
        request: &[(String, Value)],
        server: &ServerValues,
    ) -> Result<CheckedInput, InputRefusal> {
        let left_out: Vec<Option<Value>> = self.keys.iter().map(|key| key.ty.left_out_value()).collect();
        let values = self.read_request(request, server, &left_out, &DepthLeft::whole(RECURSION))?;
        Ok(CheckedInput { values })
    }
}

/*~ verus! { ~*/

/*~
/// A copy of one of these is that one: rustc derives each, in C-12's trusted base.
pub open spec fn copies_are_the_thing<T: Clone>() -> bool {
    forall|one: T, copy: T| #[trigger] vstd::pervasive::cloned(one, copy) ==> one == copy
}

/// What a request's values are copied as.
pub open spec fn what_a_request_holds_copies_as_it_is() -> bool {
    &&& copies_are_the_thing::<Value>()
    &&& copies_are_the_thing::<Principal>()
    &&& copies_are_the_thing::<Time>()
    &&& copies_are_the_thing::<Blob>()
    &&& copies_are_the_thing::<OpaqueId>()
}

/// This is the value this source gives on this move, and it comes from nothing a request's body says (S-IR-06).
pub open spec fn server_gives(source: ServerSource, server: ServerValues, value: Value) -> bool {
    match source {
        ServerSource::Principal => value == Value::Principal(server.principal),
        ServerSource::ActingFor => server.principal.the_person() matches Some(person) && value == Value::User(person),
        ServerSource::CommitTime => value == Value::Time(server.commit_time),
        ServerSource::Spec(written) => value == written,
        ServerSource::StoredBytes => server.stored_bytes matches Some(blob) && value == Value::Blob(blob),
    }
}

/// No two keys of a schema have one name, which the loader refuses.
pub open spec fn one_name_each(keys: Seq<InputKey>) -> bool {
    forall|one: int, other: int| 0 <= one < other < keys.len() ==> (#[trigger] keys[one]).name@ != (#[trigger] keys[other]).name@
}

/// Some key of this schema has this name, and it is the caller's to give.
pub open spec fn callers_to_give(keys: Seq<InputKey>, name: Seq<char>) -> bool {
    exists|at: int| 0 <= at < keys.len() && (#[trigger] keys[at]).name@ == name && keys[at].source is Caller
}

/// What a key holds: what the request gave it, of its type; or, if it gave none, what its type means by leaving it
/// out; or what the kernel hands in, of its type, which a request can't reach.
pub open spec fn holds_as_it_should(
    key: InputKey,
    left_out: Option<Value>,
    request: Seq<(String, Value)>,
    server: ServerValues,
    levels: nat,
    value: Value,
) -> bool {
    match key.source {
        InputSource::Caller => {
            ||| exists|at: int| {
                &&& 0 <= at < request.len()
                &&& (#[trigger] request[at]).0@ == key.name@
                &&& request[at].1 == value
                &&& has_type(value, key.ty, levels)
            }
            ||| (forall|at: int| 0 <= at < request.len() ==> (#[trigger] request[at]).0@ != key.name@) && left_out == Some(value)
        },
        InputSource::Server(source) => server_gives(source, server, value) && has_type(value, key.ty, levels),
    }
}

/// What this request gave, among its first entries, to this name: a key that is the caller's to give, of its type.
pub open spec fn came_from_request(
    keys: Seq<InputKey>,
    request: Seq<(String, Value)>,
    upto: int,
    levels: nat,
    name: Name,
    value: Value,
) -> bool {
    exists|at: int, place: int| {
        &&& 0 <= at < keys.len()
        &&& 0 <= place < upto
        &&& #[trigger] keys[at].name == name
        &&& (#[trigger] request[place]).0@ == name@
        &&& request[place].1 == value
        &&& has_type(value, keys[at].ty, levels)
        &&& keys[at].source is Caller
    }
}

/// This text names a key that is the caller's to give, and that is among these.
pub open spec fn names_a_callers_key(keys: Seq<InputKey>, values: Map<Name, Value>, text: Seq<char>) -> bool {
    exists|at: int| {
        &&& 0 <= at < keys.len()
        &&& (#[trigger] keys[at]).name@ == text
        &&& keys[at].source is Caller
        &&& values.contains_key(keys[at].name)
    }
}

proof fn lemma_came_from_more(
    keys: Seq<InputKey>,
    request: Seq<(String, Value)>,
    upto: int,
    more: int,
    levels: nat,
    name: Name,
    value: Value,
)
    requires
        came_from_request(keys, request, upto, levels, name, value),
        upto <= more,
    ensures
        came_from_request(keys, request, more, levels, name, value),
{
    let (at, place) = choose|at: int, place: int| {
        &&& 0 <= at < keys.len()
        &&& 0 <= place < upto
        &&& #[trigger] keys[at].name == name
        &&& (#[trigger] request[place]).0@ == name@
        &&& request[place].1 == value
        &&& has_type(value, keys[at].ty, levels)
        &&& keys[at].source is Caller
    };
    assert(keys[at].name == name && request[place].0@ == name@);
}

proof fn lemma_names_stay(keys: Seq<InputKey>, before: Map<Name, Value>, after: Map<Name, Value>, text: Seq<char>)
    requires
        names_a_callers_key(keys, before, text),
        forall|name: Name| #[trigger] before.contains_key(name) ==> after.contains_key(name),
    ensures
        names_a_callers_key(keys, after, text),
{
    let at = choose|at: int| {
        &&& 0 <= at < keys.len()
        &&& (#[trigger] keys[at]).name@ == text
        &&& keys[at].source is Caller
        &&& before.contains_key(keys[at].name)
    };
    assert(after.contains_key(keys[at].name));
}

/// S-IR-06, of what passed: every key of the schema holds as it should and no other key is there, and the request
/// names only what is the caller's to give, each once.
pub open spec fn read_closed(
    keys: Seq<InputKey>,
    left_out: Seq<Option<Value>>,
    request: Seq<(String, Value)>,
    server: ServerValues,
    levels: nat,
    values: Map<Name, Value>,
) -> bool {
    &&& forall|at: int| 0 <= at < keys.len() ==> {
        &&& values.contains_key((#[trigger] keys[at]).name)
        &&& holds_as_it_should(keys[at], left_out[at], request, server, levels, values[keys[at].name])
    }
    &&& forall|name: Name| #[trigger] values.contains_key(name)
        ==> exists|at: int| 0 <= at < keys.len() && (#[trigger] keys[at]).name == name
    &&& forall|at: int| 0 <= at < request.len() ==> callers_to_give(keys, (#[trigger] request[at]).0@)
    &&& forall|one: int, other: int| 0 <= one < other < request.len() ==> (#[trigger] request[one]).0@ != (#[trigger] request[other]).0@
}
~*/

fn copied<T: Clone>(one: &T) -> T /*~ named copy ~*/
/*~
    requires
        copies_are_the_thing::<T>(),
    ensures
        copy == *one,
~*/
{
    let copy = one.clone();
    /*~ proof { assert(vstd::pervasive::cloned(*one, copy)); } ~*/
    copy
}

impl ServerSource {
    fn value(&self, server: &ServerValues) -> Option<Value> /*~ named given ~*/
    /*~
        requires
            what_a_request_holds_copies_as_it_is(),
        ensures
            given matches Some(value) ==> server_gives(*self, *server, value),
    ~*/ {
        match self {
            ServerSource::Principal => Some(Value::Principal(copied(&server.principal))),
            ServerSource::ActingFor => {
                let mut acting_for = None;
                if let Some(person) = server.principal.person() {
                    acting_for = Some(Value::User(copied(person)));
                }
                acting_for
            }
            ServerSource::CommitTime => Some(Value::Time(copied(&server.commit_time))),
            ServerSource::Spec(value) => Some(copied(value)),
            ServerSource::StoredBytes => {
                let mut stored = None;
                if let Some(blob) = &server.stored_bytes {
                    stored = Some(Value::Blob(copied(blob)));
                }
                stored
            }
        }
    }
}

fn refuse<T>(key: &str, reason: InputRefusalReason) -> Result<T, InputRefusal> /*~ named refused ~*/
/*~ ensures refused is Err, ~*/
{
    Err(InputRefusal {
        key: key.to_string(),
        reason,
    })
}

fn conforms(key: &str, value: &Value, expected: &Type, depth: &Below) -> Result<(), InputRefusal> /*~ named fits ~*/
/*~
    requires
        values_are_ordered(),
    ensures
        fits is Ok ==> has_type(*value, *expected, depth.levels()),
~*/
{
    match value.conforms_to(expected, depth.child()) {
        Ok(true) => Ok(()),
        Ok(false) => refuse(key, InputRefusalReason::WrongType),
        Err(reached) => refuse(key, InputRefusalReason::Limit(reached)),
    }
}

impl InputSchema {
    /// The key a request's text names, if one does.
    fn key_reading(&self, text: &String) -> Option<&InputKey> /*~ named found ~*/
    /*~
        ensures
            match found {
                Some(key) => self.keys@.contains(*key) && key.name@ == text@,
                None => forall|at: int| 0 <= at < self.keys@.len() ==> (#[trigger] self.keys@[at]).name@ != text@,
            },
    ~*/ {
        let mut found: Option<&InputKey> = None;
        for key in /*~ it: ~*/ self.keys.iter()
        /*~
            invariant
                found matches Some(key) ==> self.keys@.contains(*key) && key.name@ == text@,
                found is None ==> forall|at: int| 0 <= at < it.index@ ==> (#[trigger] self.keys@[at]).name@ != text@,
        ~*/
        {
            /*~ proof { assert(self.keys@[it.index@ as int] == *key); } ~*/
            if found.is_none() && key.name.reads_as(text) {
                found = Some(key);
            }
        }
        found
    }

    /// Reads one request's keys against this schema, with what each key's type gives if it is left out, and refuses
    /// at the first that does not fit.
    fn read_request(
        &self,
        request: &[(String, Value)],
        server: &ServerValues,
        left_out: &[Option<Value>],
        depth: &Below,
    ) -> Result<BTreeMap<Name, Value>, InputRefusal> /*~ named read ~*/
    /*~
        requires
            values_are_ordered(),
            what_a_request_holds_copies_as_it_is(),
            one_name_each(self.keys@),
            left_out@.len() == self.keys@.len(),
        ensures
            read matches Ok(read) ==> read_closed(self.keys@, left_out@, request@, *server, depth.levels(), read@),
    ~*/ {
        /*~ let ghost levels = depth.levels(); ~*/
        let mut values: BTreeMap<Name, Value> = BTreeMap::new();
        for entry in /*~ it: ~*/ request.iter()
        /*~
            invariant
                values_are_ordered(),
                what_a_request_holds_copies_as_it_is(),
                one_name_each(self.keys@),
                levels == depth.levels(),
                forall|name: Name| #[trigger] values@.contains_key(name)
                    ==> came_from_request(self.keys@, request@, it.index@ as int, levels, name, values@[name]),
                forall|place: int| 0 <= place < it.index@ ==> names_a_callers_key(self.keys@, values@, (#[trigger] request@[place]).0@),
                forall|one: int, other: int| 0 <= one < other < it.index@ ==> (#[trigger] request@[one]).0@ != (#[trigger] request@[other]).0@,
        ~*/
        {
            let key = &entry.0;
            let value = &entry.1;
            /*~ let ghost place = it.index@ as int; ~*/
            /*~ proof { assert(request@[place] == *entry); } ~*/
            let Some(declared) = self.key_reading(key) else {
                return refuse(key.as_str(), InputRefusalReason::Undeclared);
            };
            if matches!(declared.source, InputSource::Server(_)) {
                return refuse(key.as_str(), InputRefusalReason::ServerDerived);
            }
            if values.contains_key(&declared.name) {
                return refuse(key.as_str(), InputRefusalReason::Repeated);
            }
            conforms(key.as_str(), value, &declared.ty, depth)?;
            /*~ let ghost before = values@; ~*/
            values.insert(declared.name.clone(), copied(value));
            /*~
            proof {
                let at = choose|at: int| 0 <= at < self.keys@.len() && self.keys@[at] == *declared;
                assert(self.keys@[at].name == declared.name);
                assert(came_from_request(self.keys@, request@, place + 1, levels, declared.name, *value)) by {
                    assert(self.keys@[at].name == declared.name && request@[place].0@ == declared.name@);
                }
                assert forall|name: Name| #[trigger] values@.contains_key(name)
                    implies came_from_request(self.keys@, request@, place + 1, levels, name, values@[name]) by {
                    if name != declared.name {
                        assert(before.contains_key(name));
                        lemma_came_from_more(self.keys@, request@, place, place + 1, levels, name, before[name]);
                    }
                }
                assert(names_a_callers_key(self.keys@, values@, key@)) by {
                    assert(self.keys@[at].name@ == key@);
                }
                assert forall|there: int| 0 <= there < place + 1
                    implies names_a_callers_key(self.keys@, values@, (#[trigger] request@[there]).0@) by {
                    if there < place {
                        lemma_names_stay(self.keys@, before, values@, request@[there].0@);
                    }
                }
                assert forall|one: int, other: int| 0 <= one < other < place + 1 implies (#[trigger] request@[one]).0@ != (#[trigger] request@[other]).0@ by {
                    if other == place && request@[one].0@ == request@[other].0@ {
                        assert(names_a_callers_key(self.keys@, before, request@[one].0@));
                        let found = choose|found: int| {
                            &&& 0 <= found < self.keys@.len()
                            &&& (#[trigger] self.keys@[found]).name@ == request@[one].0@
                            &&& self.keys@[found].source is Caller
                            &&& before.contains_key(self.keys@[found].name)
                        };
                        if found < at {
                            assert(self.keys@[found].name@ != self.keys@[at].name@);
                        } else if at < found {
                            assert(self.keys@[at].name@ != self.keys@[found].name@);
                        }
                    }
                }
            }
            ~*/
        }
        /*~ let ghost after_request = values@; ~*/
        for index in 0..self.keys.len()
        /*~
            invariant
                values_are_ordered(),
                what_a_request_holds_copies_as_it_is(),
                one_name_each(self.keys@),
                left_out@.len() == self.keys@.len(),
                levels == depth.levels(),
                forall|place: int| 0 <= place < request@.len() ==> names_a_callers_key(self.keys@, after_request, (#[trigger] request@[place]).0@),
                forall|name: Name| #[trigger] after_request.contains_key(name)
                    ==> came_from_request(self.keys@, request@, request@.len() as int, levels, name, after_request[name]),
                forall|name: Name| #[trigger] values@.contains_key(name) ==> {
                    ||| after_request.contains_key(name) && values@[name] == after_request[name]
                    ||| exists|at: int| {
                        &&& 0 <= at < self.keys@.len()
                        &&& (#[trigger] self.keys@[at]).name == name
                        &&& self.keys@[at].source is Caller
                        &&& left_out@[at] == Some(values@[name])
                        &&& !after_request.contains_key(name)
                    }
                },
                forall|name: Name| #[trigger] after_request.contains_key(name) ==> values@.contains_key(name),
                forall|at: int| 0 <= at < index && (#[trigger] self.keys@[at]).source is Caller ==> values@.contains_key(self.keys@[at].name),
        ~*/
        {
            /*~ let ghost at = index as int; ~*/
            if let Some(declared) = self.keys.get(index) {
                /*~ proof { assert(self.keys@[at] == *declared); } ~*/
                if matches!(declared.source, InputSource::Caller) && !values.contains_key(&declared.name) {
                    let Some(Some(given)) = left_out.get(index) else {
                        return refuse(declared.name.as_str(), InputRefusalReason::Missing);
                    };
                    /*~ let ghost before = values@; ~*/
                    values.insert(declared.name.clone(), copied(given));
                    /*~
                    proof {
                        assert(self.keys@[at].name == declared.name);
                        assert(left_out@[at] == Some(*given));
                        assert(!after_request.contains_key(declared.name));
                        assert forall|name: Name| #[trigger] values@.contains_key(name) implies {
                            ||| after_request.contains_key(name) && values@[name] == after_request[name]
                            ||| exists|one: int| {
                                &&& 0 <= one < self.keys@.len()
                                &&& (#[trigger] self.keys@[one]).name == name
                                &&& self.keys@[one].source is Caller
                                &&& left_out@[one] == Some(values@[name])
                                &&& !after_request.contains_key(name)
                            }
                        } by {
                            if name != declared.name {
                                assert(before.contains_key(name));
                            } else {
                                assert(self.keys@[at].name == name && values@[name] == *given);
                            }
                        }
                    }
                    ~*/
                }
            }
        }
        /*~ let ghost after_callers = values@; ~*/
        for declared in /*~ it: ~*/ self.keys.iter()
        /*~
            invariant
                values_are_ordered(),
                what_a_request_holds_copies_as_it_is(),
                one_name_each(self.keys@),
                levels == depth.levels(),
                forall|at: int| 0 <= at < self.keys@.len() && (#[trigger] self.keys@[at]).source is Caller ==> {
                    &&& values@.contains_key(self.keys@[at].name)
                    &&& after_callers.contains_key(self.keys@[at].name)
                    &&& values@[self.keys@[at].name] == after_callers[self.keys@[at].name]
                },
                forall|at: int| 0 <= at < it.index@ ==> match (#[trigger] self.keys@[at]).source {
                    InputSource::Server(source) => {
                        &&& values@.contains_key(self.keys@[at].name)
                        &&& server_gives(source, *server, values@[self.keys@[at].name])
                        &&& has_type(values@[self.keys@[at].name], self.keys@[at].ty, levels)
                    },
                    InputSource::Caller => true,
                },
                forall|name: Name| #[trigger] values@.contains_key(name) ==> {
                    ||| after_callers.contains_key(name)
                    ||| exists|at: int| 0 <= at < self.keys@.len() && (#[trigger] self.keys@[at]).name == name
                },
        ~*/
        {
            /*~ let ghost at = it.index@ as int; ~*/
            /*~ proof { assert(self.keys@[at] == *declared); } ~*/
            if let InputSource::Server(source) = &declared.source {
                let Some(value) = source.value(server) else {
                    return refuse(declared.name.as_str(), InputRefusalReason::NoServerValue);
                };
                conforms(declared.name.as_str(), &value, &declared.ty, depth)?;
                /*~ let ghost (before, held) = (values@, value); ~*/
                values.insert(declared.name.clone(), value);
                /*~
                proof {
                    assert(self.keys@[at].name == declared.name);
                    assert forall|one: int| 0 <= one < self.keys@.len() && (#[trigger] self.keys@[one]).source is Caller implies {
                        &&& values@.contains_key(self.keys@[one].name)
                        &&& after_callers.contains_key(self.keys@[one].name)
                        &&& values@[self.keys@[one].name] == after_callers[self.keys@[one].name]
                    } by {
                        assert(one != at);
                        if one < at {
                            assert(self.keys@[one].name@ != self.keys@[at].name@);
                        } else {
                            assert(self.keys@[at].name@ != self.keys@[one].name@);
                        }
                    }
                    assert forall|one: int| 0 <= one < at + 1 implies match (#[trigger] self.keys@[one]).source {
                        InputSource::Server(source) => {
                            &&& values@.contains_key(self.keys@[one].name)
                            &&& server_gives(source, *server, values@[self.keys@[one].name])
                            &&& has_type(values@[self.keys@[one].name], self.keys@[one].ty, levels)
                        },
                        InputSource::Caller => true,
                    } by {
                        if one < at {
                            assert(self.keys@[one].name@ != self.keys@[at].name@);
                        }
                    }
                    assert forall|name: Name| #[trigger] values@.contains_key(name) implies {
                        ||| after_callers.contains_key(name)
                        ||| exists|one: int| 0 <= one < self.keys@.len() && (#[trigger] self.keys@[one]).name == name
                    } by {
                        if name == declared.name {
                            assert(self.keys@[at].name == name);
                        } else {
                            assert(before.contains_key(name));
                        }
                    }
                }
                ~*/
            }
        }
        /*~
        proof {
            let keys = self.keys@;
            assert forall|at: int| 0 <= at < keys.len() implies {
                &&& values@.contains_key((#[trigger] keys[at]).name)
                &&& holds_as_it_should(keys[at], left_out@[at], request@, *server, levels, values@[keys[at].name])
            } by {
                match keys[at].source {
                    InputSource::Server(source) => {},
                    InputSource::Caller => {
                        let name = keys[at].name;
                        assert(after_callers.contains_key(name));
                        if after_request.contains_key(name) && after_callers[name] == after_request[name] {
                            assert(came_from_request(keys, request@, request@.len() as int, levels, name, after_request[name]));
                            let (found, place) = choose|found: int, place: int| {
                                &&& 0 <= found < keys.len()
                                &&& 0 <= place < request@.len()
                                &&& #[trigger] keys[found].name == name
                                &&& (#[trigger] request@[place]).0@ == name@
                                &&& request@[place].1 == after_request[name]
                                &&& has_type(after_request[name], keys[found].ty, levels)
                                &&& keys[found].source is Caller
                            };
                            if found < at {
                                assert(keys[found].name@ != keys[at].name@);
                            } else if at < found {
                                assert(keys[at].name@ != keys[found].name@);
                            }
                            assert(request@[place].1 == values@[name]);
                        } else {
                            let one = choose|one: int| {
                                &&& 0 <= one < keys.len()
                                &&& (#[trigger] keys[one]).name == name
                                &&& keys[one].source is Caller
                                &&& left_out@[one] == Some(after_callers[name])
                                &&& !after_request.contains_key(name)
                            };
                            if one < at {
                                assert(keys[one].name@ != keys[at].name@);
                            } else if at < one {
                                assert(keys[at].name@ != keys[one].name@);
                            }
                            assert forall|place: int| 0 <= place < request@.len() implies (#[trigger] request@[place]).0@ != name@ by {
                                if request@[place].0@ == name@ {
                                    assert(names_a_callers_key(keys, after_request, request@[place].0@));
                                    let found = choose|found: int| {
                                        &&& 0 <= found < keys.len()
                                        &&& (#[trigger] keys[found]).name@ == request@[place].0@
                                        &&& keys[found].source is Caller
                                        &&& after_request.contains_key(keys[found].name)
                                    };
                                    if found < at {
                                        assert(keys[found].name@ != keys[at].name@);
                                    } else if at < found {
                                        assert(keys[at].name@ != keys[found].name@);
                                    }
                                }
                            }
                        }
                    },
                }
            }
            assert forall|name: Name| #[trigger] values@.contains_key(name)
                implies exists|at: int| 0 <= at < keys.len() && (#[trigger] keys[at]).name == name by {
                if after_callers.contains_key(name) {
                    if after_request.contains_key(name) {
                        assert(came_from_request(keys, request@, request@.len() as int, levels, name, after_request[name]));
                        let (found, place) = choose|found: int, place: int| {
                            &&& 0 <= found < keys.len()
                            &&& 0 <= place < request@.len()
                            &&& #[trigger] keys[found].name == name
                            &&& (#[trigger] request@[place]).0@ == name@
                            &&& request@[place].1 == after_request[name]
                            &&& has_type(after_request[name], keys[found].ty, levels)
                            &&& keys[found].source is Caller
                        };
                        assert(keys[found].name == name);
                    }
                }
            }
            assert forall|place: int| 0 <= place < request@.len() implies callers_to_give(keys, (#[trigger] request@[place]).0@) by {
                assert(names_a_callers_key(keys, after_request, request@[place].0@));
            }
        }
        ~*/
        Ok(values)
    }
}

/*~ } ~*/
