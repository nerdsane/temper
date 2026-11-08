//! The byte forms of the IR's values and kinds (S-IR-03): what `encoding.rs` says, for the types whose
//! values are recursive or many. A `u8` is itself; a `u64` is eight bytes, highest first; a list is its count
//! then its items; text is its bytes; a sum is one tag byte and then what its variant holds; and a kind's
//! fields follow one another in the order its type declares them.
//!
//! Each value has one form and `take` refuses any other: a map's or a set's keys must come in strictly
//! rising order, a name must parse, an integer must be its one store form, and a tag must be one of its
//! type's. Each function takes the typed depth limit, since these values are what an app wrote (C-03).

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use core::mem::size_of;

use crate::bundle::BundleContent;
use crate::errors::{InputError, LimitReached};
use crate::kinds::action::{Action, Effect, FollowOn, GrantChange, OutcomePaths, Require, Sources, Target};
use crate::kinds::converter::Converter;
use crate::kinds::door::{
    Destination, Door, Endpoint, KeyHandle, KeyPlace, Reach, Route, Scheme, StatusQuery, StreamDecoder, Verifier,
};
use crate::kinds::expr::{BinaryOp, BindOp, Context, Expr, ManyOp, MatchArm, UnaryOp};
use crate::kinds::message::{AppMessage, Import, PinnedContract, PublishedInput, PublishedKey};
use crate::kinds::module::{Constraint, ModuleContract, ModuleForm};
use crate::kinds::policy::{
    ActionRef, Decision, Grantable, GroupRef, Policy, ReadFields, RecordRef, RoleRef, Statement, What, Who,
};
use crate::kinds::principal::{CallerKind, Cause, Principal};
use crate::kinds::record::{AlternateId, Field, Record, ShortLived, Stamp, Superstate, ThirdParty};
use crate::kinds::rule::{HelperFact, ProofStep, Rule, RuleForm};
use crate::kinds::timer::{Timer, TimerWhen};
use crate::kinds::{App, BundleLimit, Sentence};
use crate::limits::{Bytes, Count, DepthLeft, Milliseconds};
use crate::schema::{InputKey, InputSchema, InputSource, ServerSource};
use crate::values::{Blob, Int, Name, OpaqueId, Time, Type, Value};

/// A type's one byte form, in either direction.
pub(crate) trait Wire: Sized {
    fn put(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), LimitReached>;
    fn take(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError>;
}

fn malformed<T>(reading: &'static str) -> Result<T, InputError> {
    Err(InputError::Malformed { reading })
}

fn take_tag(input: &[u8], at: usize, reading: &'static str) -> Result<(u8, usize), InputError> {
    match (input.get(at), at.checked_add(1)) {
        (Some(byte), Some(next)) => Ok((*byte, next)),
        _ => malformed(reading),
    }
}

impl Wire for u8 {
    fn put(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), LimitReached> {
        depth.deeper()?;
        out.push(*self);
        Ok(())
    }

    fn take(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        depth.deeper()?;
        take_tag(input, at, "a byte")
    }
}

impl Wire for bool {
    fn put(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), LimitReached> {
        depth.deeper()?;
        out.push(u8::from(*self));
        Ok(())
    }

    fn take(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        depth.deeper()?;
        let (tag, next) = take_tag(input, at, "a boolean")?;
        match tag {
            0 => Ok((false, next)),
            1 => Ok((true, next)),
            _ => malformed("a boolean"),
        }
    }
}

/// A number's form: its bytes, highest first.
macro_rules! wire_number {
    ($($number:ident, $reading:literal);* $(;)?) => {
        $(
            impl Wire for $number {
                fn put(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), LimitReached> {
                    depth.deeper()?;
                    out.extend_from_slice(&self.to_be_bytes());
                    Ok(())
                }

                fn take(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
                    depth.deeper()?;
                    let end = at.checked_add(size_of::<$number>());
                    let bytes = end
                        .and_then(|end| input.get(at..end))
                        .and_then(|bytes| <[u8; size_of::<$number>()]>::try_from(bytes).ok());
                    match (bytes, end) {
                        (Some(bytes), Some(end)) => Ok(($number::from_be_bytes(bytes), end)),
                        _ => malformed($reading),
                    }
                }
            }
        )*
    };
}

wire_number!(u64, "a number"; u16, "a port");

/// The count of a list, or of what a text holds.
fn put_count(count: usize, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), LimitReached> {
    let below = depth.deeper()?;
    u64::try_from(count).unwrap_or(u64::MAX).put(out, below.child())
}

impl Wire for String {
    fn put(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), LimitReached> {
        let below = depth.deeper()?;
        put_count(self.len(), out, below.child())?;
        out.extend_from_slice(self.as_bytes());
        Ok(())
    }

    fn take(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = depth.deeper()?;
        let (count, start) = u64::take(input, at, below.child())?;
        let end = usize::try_from(count).ok().and_then(|count| start.checked_add(count));
        let Some(bytes) = end.and_then(|end| input.get(start..end).map(|bytes| (bytes, end))) else {
            return malformed("text");
        };
        match core::str::from_utf8(bytes.0) {
            Ok(text) => Ok((String::from(text), bytes.1)),
            Err(_) => malformed("text"),
        }
    }
}

impl<T: Wire> Wire for Vec<T> {
    fn put(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), LimitReached> {
        let below = depth.deeper()?;
        put_count(self.len(), out, below.child())?;
        for item in self {
            item.put(out, below.child())?;
        }
        Ok(())
    }

    fn take(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = depth.deeper()?;
        let (count, mut next) = u64::take(input, at, below.child())?;
        let mut items = Vec::new();
        let mut done = 0_u64;
        while done < count {
            let (item, after) = T::take(input, next, below.child())?;
            items.push(item);
            next = after;
            done = done.saturating_add(1);
        }
        Ok((items, next))
    }
}

impl<T: Wire> Wire for Box<T> {
    fn put(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), LimitReached> {
        let below = depth.deeper()?;
        self.as_ref().put(out, below.child())
    }

    fn take(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = depth.deeper()?;
        let (value, next) = T::take(input, at, below.child())?;
        Ok((Box::new(value), next))
    }
}

impl<T: Wire> Wire for Option<T> {
    fn put(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), LimitReached> {
        let below = depth.deeper()?;
        match self {
            None => out.push(0),
            Some(value) => {
                out.push(1);
                value.put(out, below.child())?;
            }
        }
        Ok(())
    }

    fn take(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = depth.deeper()?;
        let (tag, next) = take_tag(input, at, "an option")?;
        match tag {
            0 => Ok((None, next)),
            1 => {
                let (value, next) = T::take(input, next, below.child())?;
                Ok((Some(value), next))
            }
            _ => malformed("an option"),
        }
    }
}

impl<One: Wire, Two: Wire> Wire for (One, Two) {
    fn put(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), LimitReached> {
        let below = depth.deeper()?;
        self.0.put(out, below.child())?;
        self.1.put(out, below.child())
    }

    fn take(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = depth.deeper()?;
        let (one, next) = One::take(input, at, below.child())?;
        let (two, next) = Two::take(input, next, below.child())?;
        Ok(((one, two), next))
    }
}

impl<Key: Wire + Ord, Item: Wire> Wire for BTreeMap<Key, Item> {
    fn put(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), LimitReached> {
        let below = depth.deeper()?;
        put_count(self.len(), out, below.child())?;
        for (key, item) in self {
            key.put(out, below.child())?;
            item.put(out, below.child())?;
        }
        Ok(())
    }

    fn take(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = depth.deeper()?;
        let (count, mut next) = u64::take(input, at, below.child())?;
        let mut entries = BTreeMap::new();
        let mut done = 0_u64;
        while done < count {
            let (key, after) = Key::take(input, next, below.child())?;
            let (item, after) = Item::take(input, after, below.child())?;
            // Strictly rising, so a map has one form.
            if entries.last_key_value().is_some_and(|(last, _)| *last >= key) {
                return malformed("a map's keys");
            }
            entries.insert(key, item);
            next = after;
            done = done.saturating_add(1);
        }
        Ok((entries, next))
    }
}

impl<Item: Wire + Ord> Wire for BTreeSet<Item> {
    fn put(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), LimitReached> {
        let below = depth.deeper()?;
        put_count(self.len(), out, below.child())?;
        for item in self {
            item.put(out, below.child())?;
        }
        Ok(())
    }

    fn take(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = depth.deeper()?;
        let (count, mut next) = u64::take(input, at, below.child())?;
        let mut items = BTreeSet::new();
        let mut done = 0_u64;
        while done < count {
            let (item, after) = Item::take(input, next, below.child())?;
            if items.last().is_some_and(|last| *last >= item) {
                return malformed("a set's items");
            }
            items.insert(item);
            next = after;
            done = done.saturating_add(1);
        }
        Ok((items, next))
    }
}

impl Wire for Name {
    fn put(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), LimitReached> {
        let below = depth.deeper()?;
        String::from(self.as_str()).put(out, below.child())
    }

    fn take(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = depth.deeper()?;
        let (text, next) = String::take(input, at, below.child())?;
        Ok((Name::parse(&text)?, next))
    }
}

impl Wire for OpaqueId {
    fn put(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), LimitReached> {
        let below = depth.deeper()?;
        String::from(self.as_str()).put(out, below.child())
    }

    fn take(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = depth.deeper()?;
        let (text, next) = String::take(input, at, below.child())?;
        Ok((OpaqueId::new(text), next))
    }
}

impl Wire for Int {
    fn put(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), LimitReached> {
        let below = depth.deeper()?;
        self.to_store_bytes().put(out, below.child())
    }

    fn take(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = depth.deeper()?;
        let (bytes, next) = Vec::<u8>::take(input, at, below.child())?;
        Ok((Int::from_store_bytes(&bytes)?, next))
    }
}

impl Wire for Principal {
    fn put(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), LimitReached> {
        let below = depth.deeper()?;
        self.kind().put(out, below.child())?;
        self.id().put(out, below.child())?;
        self.acting_for().cloned().put(out, below.child())
    }

    fn take(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = depth.deeper()?;
        let (kind, next) = CallerKind::take(input, at, below.child())?;
        let (id, next) = OpaqueId::take(input, next, below.child())?;
        let (acting_for, next) = <Option<OpaqueId> as Wire>::take(input, next, below.child())?;
        Ok((Principal::verified(kind, id, acting_for), next))
    }
}

/// A struct's form: each field in the order its type declares them, so leaving one out does not compile.
macro_rules! wire_struct {
    ($name:ident { $($field:ident),* $(,)? }) => {
        impl Wire for $name {
            fn put(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), LimitReached> {
                let below = depth.deeper()?;
                $( self.$field.put(out, below.child())?; )*
                let _: &crate::limits::Below = &below;
                Ok(())
            }

            fn take(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
                let below = depth.deeper()?;
                let next = at;
                $( let ($field, next) = Wire::take(input, next, below.child())?; )*
                let _: &crate::limits::Below = &below;
                Ok(($name { $($field),* }, next))
            }
        }
    };
}

/// A newtype's form: what it holds.
macro_rules! wire_newtype {
    ($($name:ident),* $(,)?) => {
        $(
            impl Wire for $name {
                fn put(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), LimitReached> {
                    let below = depth.deeper()?;
                    self.0.put(out, below.child())
                }

                fn take(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
                    let below = depth.deeper()?;
                    let (held, next) = Wire::take(input, at, below.child())?;
                    Ok(($name(held), next))
                }
            }
        )*
    };
}

/// A sum's form: one tag byte, then what its variant holds. The `match` over the type's variants has no
/// catch-all, so a variant left out does not compile.
macro_rules! wire_enum {
    ($name:ident, $reading:literal, {
        $($tag:literal => $variant:ident $( ( $($held:ident),* ) )? $( { $($field:ident),* } )? ),* $(,)?
    }) => {
        impl Wire for $name {
            fn put(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), LimitReached> {
                let below = depth.deeper()?;
                match self {
                    $(
                        $name::$variant $( ( $($held),* ) )? $( { $($field),* } )? => {
                            out.push($tag);
                            $( $( $held.put(out, below.child())?; )* )?
                            $( $( $field.put(out, below.child())?; )* )?
                        }
                    )*
                }
                let _: &crate::limits::Below = &below;
                Ok(())
            }

            fn take(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
                let below = depth.deeper()?;
                let (tag, next) = take_tag(input, at, $reading)?;
                let _: &crate::limits::Below = &below;
                match tag {
                    $(
                        $tag => {
                            $( $( let ($held, next) = Wire::take(input, next, below.child())?; )* )?
                            $( $( let ($field, next) = Wire::take(input, next, below.child())?; )* )?
                            Ok(($name::$variant $( ( $($held),* ) )? $( { $($field),* } )?, next))
                        }
                    )*
                    _ => malformed($reading),
                }
            }
        }
    };
}

wire_newtype!(
    Sentence,
    Time,
    Bytes,
    Count,
    Milliseconds,
    RecordRef,
    ActionRef,
    GroupRef,
    RoleRef
);

wire_struct!(Blob { hash, size });
wire_enum!(CallerKind, "a caller kind", {
    0 => Person, 1 => AgentForPerson, 2 => App, 3 => Platform, 4 => Anonymous,
});
wire_enum!(Cause, "a cause", {
    0 => Request, 1 => TimerFire, 2 => IntentDelivery, 3 => Message, 4 => ModuleAnswer, 5 => EffectAnswer,
});
wire_enum!(Stamp, "a stamp", { 0 => Created, 1 => Updated });
wire_enum!(Context, "a context", { 0 => Now, 1 => Principal, 2 => ActingFor });
wire_enum!(UnaryOp, "a unary operator", {
    0 => Not, 1 => Negate, 2 => Size, 3 => Length, 4 => Head, 5 => Tail, 6 => Keys, 7 => PersonOf,
});
wire_enum!(BinaryOp, "a binary operator", {
    0 => Implies, 1 => Iff, 2 => Equal, 3 => NotEqual, 4 => Add, 5 => Subtract, 6 => Multiply, 7 => Divide,
    8 => Remainder, 9 => Less, 10 => LessOrEqual, 11 => Greater, 12 => GreaterOrEqual, 13 => TimePlus,
    14 => TimeBetween, 15 => Contains, 16 => Union, 17 => Intersection, 18 => Difference, 19 => IsSubset,
    20 => Append, 21 => Concat, 22 => At, 23 => Get, 24 => ChildId,
});
wire_enum!(ManyOp, "a many-sided operator", { 0 => And, 1 => Or, 2 => MakeSet, 3 => MakeList });
wire_enum!(BindOp, "a binding operator", { 0 => ForAll, 1 => Exists, 2 => Filter, 3 => Transform });
wire_enum!(Type, "a type", {
    0 => Bool, 1 => Int, 2 => Text, 3 => Time, 4 => Milliseconds, 5 => Blob, 6 => Record(fields), 7 => List(item),
    8 => Set(item), 9 => Map(key, item), 10 => Sum(variants), 11 => Id(record), 12 => ForeignId(alias), 13 => User,
    14 => Principal,
});
wire_enum!(Value, "a value", {
    0 => Bool(held), 1 => Int(held), 2 => Text(held), 3 => Time(held), 4 => Milliseconds(held), 5 => Blob(held),
    6 => Record(held), 7 => List(held), 8 => Set(held), 9 => Map(held), 10 => Sum { variant, payload },
    11 => Id { record, id }, 12 => ForeignId { alias, id }, 13 => User(held), 14 => Principal(held),
});
wire_struct!(MatchArm { variant, bound, body });
wire_enum!(Expr, "an expression", {
    0 => Literal(value), 1 => Bound(name), 2 => This, 3 => Table(record), 4 => NextTable(record), 5 => Input(key),
    6 => Context(context), 7 => CausedBy(cause), 8 => CallerIs(kind), 9 => Field { of, record, field },
    10 => Stamp { of, which }, 11 => Unary(op, one), 12 => Binary(op, one, two), 13 => Many(op, items),
    14 => If { condition, then, otherwise }, 15 => MakeRecord(fields), 16 => With { of, field, value },
    17 => MakeMap(entries), 18 => Put { map, key, value }, 19 => Variant { name, payload }, 20 => Match { on, arms },
    21 => Bind { op, over, bound, body }, 22 => Fold { over, start, total, bound, body },
    23 => Format { template, values }, 24 => CronNext { timer, after },
});
wire_enum!(ServerSource, "a server source", {
    0 => Principal, 1 => ActingFor, 2 => CommitTime, 3 => Spec(value), 4 => StoredBytes,
});
wire_enum!(InputSource, "an input source", { 0 => Caller, 1 => Server(source) });
wire_struct!(InputKey { name, ty, source });
wire_struct!(InputSchema { keys });
wire_struct!(ThirdParty { owner, destroyed_by });
wire_struct!(ShortLived {
    destroyed_by,
    expires_after
});
wire_struct!(Field {
    name,
    ty,
    index,
    server_derived,
    personal_to,
    initial,
    elements_owned_by,
    third_party,
    short_lived,
    sentence,
});
wire_struct!(Superstate { name, statuses });
wire_struct!(AlternateId { name, fields });
wire_struct!(Record {
    name,
    fields,
    status,
    status_sentences,
    superstates,
    alternate_ids,
    parent
});
wire_enum!(Sources, "where an action starts", { 0 => Absent, 1 => Statuses(from) });
wire_struct!(Require { condition, sentence });
wire_enum!(Target, "a target", { 0 => This, 1 => Child { record, id } });
wire_enum!(Effect, "an effect", {
    0 => Set { on, field, value }, 1 => Spawn { record, id, fields },
});
wire_struct!(OutcomePaths {
    applied,
    failed,
    unknown,
    refused
});
wire_enum!(Grantable, "what a grant gives", {
    0 => Group(group), 1 => Role(role), 2 => ConsequenceClass(class), 3 => KeyUse { module, destination },
    4 => Ownership, 5 => Approver,
});
wire_struct!(GrantChange {
    gives,
    holder,
    what,
    scope,
    expiry,
    budget,
    paths
});
wire_struct!(AppMessage {
    alias,
    action,
    foreign_id,
    input,
    paths
});
wire_enum!(FollowOn, "a follow-on", {
    0 => Intent { action, on, input }, 1 => Message { action, to, input, paths }, 2 => ToOtherApp(message),
    3 => ArmTimer { timer, input }, 4 => CancelTimer { timer }, 5 => OutsideCall { destination, request, paths },
    6 => ModuleCall { module, input, paths }, 7 => Grant(change),
});
wire_struct!(Action {
    name,
    record,
    sources,
    input,
    guard,
    effects,
    follow_ons,
    published,
    sentence
});
wire_struct!(HelperFact { name, holds });
wire_struct!(ProofStep { claim, cites });
wire_enum!(RuleForm, "a rule's form", {
    0 => SingleRecord { record, holds }, 1 => CrossRecord { holds }, 2 => Liveness { when, leads_to },
    3 => Step { record, holds },
});
wire_struct!(Rule {
    name,
    sentence,
    form,
    helper_facts,
    proof_steps,
    leads_to_outline
});
wire_enum!(TimerWhen, "a timer's time", { 0 => Wait { after }, 1 => Cron { schedule, zone } });
wire_struct!(Timer {
    name,
    record,
    when,
    fires
});
wire_struct!(PublishedKey { name, ty, personal });
wire_struct!(PublishedInput { action, keys });
wire_struct!(PinnedContract { inputs });
wire_struct!(Import {
    alias,
    app_id,
    contract
});
wire_struct!(Verifier { name, key });
wire_struct!(Route {
    name,
    path,
    verifier,
    action
});
wire_enum!(KeyPlace, "a key's place", { 0 => Header(name), 1 => QueryParameter(name) });
wire_struct!(KeyHandle { name, place });
wire_enum!(Scheme, "a scheme", { 0 => Http, 1 => Https });
wire_struct!(StatusQuery { path });
wire_enum!(StreamDecoder, "a stream decoder", {
    0 => TextDeltasInServerSentEvents, 1 => TextDeltasInNewlineDelimitedJson,
});
wire_struct!(Endpoint {
    scheme,
    host,
    port,
    path_prefix,
    streamed
});
wire_enum!(Reach, "what a destination reaches", { 0 => Endpoint(endpoint), 1 => ConnectionService { service, tool } });
wire_struct!(Destination {
    name,
    deadline,
    honours_keys,
    may_carry_personal_data,
    keeps_keys_for,
    status_query,
    at_most_once,
    reach,
});
wire_enum!(Door, "a door", { 0 => Route(route), 1 => KeyHandle(handle), 2 => Destination(destination) });
wire_enum!(ModuleForm, "a module's form", { 0 => Pure, 1 => Calling { destinations } });
wire_struct!(Constraint {
    answer,
    holds,
    must_never_fail
});
wire_struct!(ModuleContract {
    name,
    source_hash,
    form,
    input,
    answer,
    constraints
});
wire_struct!(Converter {
    record,
    from_version,
    fields
});
wire_enum!(Decision, "a decision", { 0 => Permit, 1 => Forbid });
wire_enum!(Who, "who a statement is about", {
    0 => Caller(kind), 1 => Group(group), 2 => Role(role), 3 => ImportedApp(alias),
});
wire_enum!(ReadFields, "which fields", { 0 => All, 1 => Only(fields) });
wire_enum!(What, "what a statement is about", {
    0 => Moves { record, actions }, 1 => Reads { record, fields },
});
wire_struct!(Statement {
    decision,
    who,
    what,
    condition
});
wire_struct!(Policy {
    groups,
    roles,
    statements
});
wire_enum!(BundleLimit, "a bundle's limit", {
    0 => ModuleFuel { module, fuel }, 1 => ModuleMemory { module, memory }, 2 => ModuleCalls { module, calls },
    3 => ChainBound { follow_ons }, 4 => BlobSize { record, field, size },
});
wire_struct!(App {
    records,
    actions,
    rules,
    timers,
    imports,
    doors,
    module_contracts,
    converters,
    policy,
    limits
});
wire_struct!(BundleContent {
    ir,
    spec_source,
    module_sources,
    parents
});
