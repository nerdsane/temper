//! The canonical forms of the kinds (S-IR-03): a struct's fields in the order it declares them, and a
//! sum's tag, then that variant's fields. The tags are this version's: a new variant takes the next one,
//! and changing one changes `IR_VERSION`.

use alloc::boxed::Box;
use alloc::vec::Vec;

use crate::encoding::fields::*;
use crate::encoding::{Canonical, FromTag, Tag, decode_tag, encode_tag, read_byte, spent};
//@ use crate::encoding::{holds_at, lemma_byte_form, lemma_holds_at_both, lemma_holds_at_tag, lemma_subrange_join};
use crate::errors::InputError;
use crate::kinds::action::{
    Action, Effect, FollowOn, GrantChange, ModulePaths, OutcomePaths, Require, Sources, Target,
};
use crate::kinds::converter::Converter;
use crate::kinds::door::{
    Destination, Digest, Door, DoorMark, Endpoint, HookMove, KeyHandle, KeyPlace, Part, PartIs, Reach, Route, Scheme,
    StatusQuery, StreamDecoder, Verifier, VerifierKind,
};
use crate::kinds::expr::{BinaryOp, BindOp, CalendarPart, Context, Expr, ManyOp, UnaryOp};
use crate::kinds::message::{AppMessage, Import, PinnedContract, PublishedInput, PublishedKey};
use crate::kinds::module::{Constraint, ModuleContract, ModuleForm};
use crate::kinds::policy::{
    ActionRef, AppChange, AppPart, Decision, Grantable, GroupRef, Policy, ReadFields, RecordRef, RoleRef, Statement,
    What, Who,
};
use crate::kinds::principal::{CallerKind, Cause};
use crate::kinds::record::{AlternateId, Field, Record, ShortLived, Stamp, Superstate, ThirdParty};
use crate::kinds::rule::{HelperFact, ProofStep, Rule, RuleForm};
use crate::kinds::timer::{Timer, TimerWhen};
use crate::kinds::{App, BundleLimit, Sentence};
use crate::limits::{Bytes, Count, DepthLeft, Milliseconds};
use crate::schema::{InputKey, InputSchema, InputSource, ServerSource};
use crate::sorted::SortedMap;
use crate::values::{Name, OpaqueId, Text, Type, Value};
//@ use vstd::prelude::*;

//@ verus! {

impl Canonical for Sentence {
    //@ open spec fn encoded(&self) -> Seq<u8> { self.0.encoded() }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && self.0.is_value((levels - 1) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.0.same_as(&other.0) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        self.0.encode(out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        //@ assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded())
        //@     implies holds_at(input@, at as int, value.0.encoded()) by {}
        sentence_from(input, at, spent(depth.deeper())?.child())
    }
}

/// Reads the leaf a Sentence is.
fn sentence_from(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Sentence>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && found.0.is_value(depth.left())
//@         && input@.subrange(at as int, next as int) == found.0.encoded(),
//@     forall|other: Sentence| other.0.is_value(depth.left()) && #[trigger] holds_at(input@, at as int, other.0.encoded())
//@         ==> (result matches Ok((found, next)) && found.0.same_as(&other.0) && next == at + other.0.encoded().len()),
{
    let (got_0, next) = Text::decode(input, at, depth)?;
    Ok((Sentence(got_0), next))
}

impl Canonical for Bytes {
    //@ open spec fn encoded(&self) -> Seq<u8> { self.0.encoded() }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && self.0.is_value((levels - 1) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.0.same_as(&other.0) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        self.0.encode(out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        //@ assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded())
        //@     implies holds_at(input@, at as int, value.0.encoded()) by {}
        bytes_from(input, at, spent(depth.deeper())?.child())
    }
}

/// Reads the leaf a Bytes is.
fn bytes_from(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Bytes>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && found.0.is_value(depth.left())
//@         && input@.subrange(at as int, next as int) == found.0.encoded(),
//@     forall|other: Bytes| other.0.is_value(depth.left()) && #[trigger] holds_at(input@, at as int, other.0.encoded())
//@         ==> (result matches Ok((found, next)) && found.0.same_as(&other.0) && next == at + other.0.encoded().len()),
{
    let (got_0, next) = u64::decode(input, at, depth)?;
    Ok((Bytes(got_0), next))
}

impl Canonical for Milliseconds {
    //@ open spec fn encoded(&self) -> Seq<u8> { self.0.encoded() }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && self.0.is_value((levels - 1) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.0.same_as(&other.0) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        self.0.encode(out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        //@ assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded())
        //@     implies holds_at(input@, at as int, value.0.encoded()) by {}
        milliseconds_from(input, at, spent(depth.deeper())?.child())
    }
}

/// Reads the leaf a Milliseconds is.
fn milliseconds_from(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Milliseconds>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && found.0.is_value(depth.left())
//@         && input@.subrange(at as int, next as int) == found.0.encoded(),
//@     forall|other: Milliseconds| other.0.is_value(depth.left()) && #[trigger] holds_at(input@, at as int, other.0.encoded())
//@         ==> (result matches Ok((found, next)) && found.0.same_as(&other.0) && next == at + other.0.encoded().len()),
{
    let (got_0, next) = u64::decode(input, at, depth)?;
    Ok((Milliseconds(got_0), next))
}

impl Canonical for Count {
    //@ open spec fn encoded(&self) -> Seq<u8> { self.0.encoded() }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && self.0.is_value((levels - 1) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.0.same_as(&other.0) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        self.0.encode(out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        //@ assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded())
        //@     implies holds_at(input@, at as int, value.0.encoded()) by {}
        count_from(input, at, spent(depth.deeper())?.child())
    }
}

/// Reads the leaf a Count is.
fn count_from(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Count>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && found.0.is_value(depth.left())
//@         && input@.subrange(at as int, next as int) == found.0.encoded(),
//@     forall|other: Count| other.0.is_value(depth.left()) && #[trigger] holds_at(input@, at as int, other.0.encoded())
//@         ==> (result matches Ok((found, next)) && found.0.same_as(&other.0) && next == at + other.0.encoded().len()),
{
    let (got_0, next) = u64::decode(input, at, depth)?;
    Ok((Count(got_0), next))
}

impl Parts2 for Superstate {
    type A = Name;
    type B = Vec<Name>;
    //@ open spec fn a(&self) -> Name { self.name }
    //@ open spec fn b(&self) -> Vec<Name> { self.statuses }

    fn parts(&self) -> (&Name, &Vec<Name>) {
        (&self.name, &self.statuses)
    }

    fn of(a: Name, b: Vec<Name>) -> Self {
        Self { name: a, statuses: b }
    }
}

impl Canonical for Superstate {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields2(self.name, self.statuses) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.name.is_value((levels - 2) as nat) && self.statuses.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.name.same_as(&other.name) && self.statuses.same_as(&other.statuses) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        write_parts2(self, out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        read_parts2(input, at, spent(depth.deeper())?.child())
    }
}

impl Parts2 for AlternateId {
    type A = Name;
    type B = Vec<Name>;
    //@ open spec fn a(&self) -> Name { self.name }
    //@ open spec fn b(&self) -> Vec<Name> { self.fields }

    fn parts(&self) -> (&Name, &Vec<Name>) {
        (&self.name, &self.fields)
    }

    fn of(a: Name, b: Vec<Name>) -> Self {
        Self { name: a, fields: b }
    }
}

impl Canonical for AlternateId {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields2(self.name, self.fields) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.name.is_value((levels - 2) as nat) && self.fields.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.name.same_as(&other.name) && self.fields.same_as(&other.fields) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        write_parts2(self, out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        read_parts2(input, at, spent(depth.deeper())?.child())
    }
}

impl Parts2 for ThirdParty {
    type A = Option<Name>;
    type B = Option<Name>;
    //@ open spec fn a(&self) -> Option<Name> { self.owner }
    //@ open spec fn b(&self) -> Option<Name> { self.destroyed_by }

    fn parts(&self) -> (&Option<Name>, &Option<Name>) {
        (&self.owner, &self.destroyed_by)
    }

    fn of(a: Option<Name>, b: Option<Name>) -> Self {
        Self {
            owner: a,
            destroyed_by: b,
        }
    }
}

impl Canonical for ThirdParty {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields2(self.owner, self.destroyed_by) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.owner.is_value((levels - 2) as nat) && self.destroyed_by.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.owner.same_as(&other.owner) && self.destroyed_by.same_as(&other.destroyed_by) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        write_parts2(self, out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        read_parts2(input, at, spent(depth.deeper())?.child())
    }
}

impl Parts2 for ShortLived {
    type A = Option<Name>;
    type B = Option<Milliseconds>;
    //@ open spec fn a(&self) -> Option<Name> { self.destroyed_by }
    //@ open spec fn b(&self) -> Option<Milliseconds> { self.expires_after }

    fn parts(&self) -> (&Option<Name>, &Option<Milliseconds>) {
        (&self.destroyed_by, &self.expires_after)
    }

    fn of(a: Option<Name>, b: Option<Milliseconds>) -> Self {
        Self {
            destroyed_by: a,
            expires_after: b,
        }
    }
}

impl Canonical for ShortLived {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields2(self.destroyed_by, self.expires_after) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.destroyed_by.is_value((levels - 2) as nat) && self.expires_after.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.destroyed_by.same_as(&other.destroyed_by) && self.expires_after.same_as(&other.expires_after) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        write_parts2(self, out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        read_parts2(input, at, spent(depth.deeper())?.child())
    }
}

impl Canonical for Field {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields5(self.name, self.ty, self.index, self.server_derived, self.personal_to) + fields5(self.initial, self.elements_owned_by, self.third_party, self.short_lived, self.sentence) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.name.is_value((levels - 2) as nat) && self.ty.is_value((levels - 2) as nat) && self.index.is_value((levels - 2) as nat) && self.server_derived.is_value((levels - 2) as nat) && self.personal_to.is_value((levels - 2) as nat) && self.initial.is_value((levels - 2) as nat) && self.elements_owned_by.is_value((levels - 2) as nat) && self.third_party.is_value((levels - 2) as nat) && self.short_lived.is_value((levels - 2) as nat) && self.sentence.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.name.same_as(&other.name) && self.ty.same_as(&other.ty) && self.index.same_as(&other.index) && self.server_derived.same_as(&other.server_derived) && self.personal_to.same_as(&other.personal_to) && self.initial.same_as(&other.initial) && self.elements_owned_by.same_as(&other.elements_owned_by) && self.third_party.same_as(&other.third_party) && self.short_lived.same_as(&other.short_lived) && self.sentence.same_as(&other.sentence) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        write5(
            &self.name,
            &self.ty,
            &self.index,
            &self.server_derived,
            &self.personal_to,
            out,
            below.child(),
        )?;
        write5(
            &self.initial,
            &self.elements_owned_by,
            &self.third_party,
            &self.short_lived,
            &self.sentence,
            out,
            below.child(),
        )?;
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both;
        let below = spent(depth.deeper())?;
        let ((got_name, got_ty, got_index, got_server_derived, got_personal_to), n1) =
            read5::<Name, Type, bool, bool, Option<Name>>(input, at, below.child())?;
        let ((got_initial, got_elements_owned_by, got_third_party, got_short_lived, got_sentence), next) =
            read5::<Option<Value>, Option<Name>, Option<ThirdParty>, Option<ShortLived>, Option<Sentence>>(
                input,
                n1,
                below.child(),
            )?;
        //@ proof { lemma_subrange_join(input@, at as int, n1 as int, next as int); }
        Ok((
            Field {
                name: got_name,
                ty: got_ty,
                index: got_index,
                server_derived: got_server_derived,
                personal_to: got_personal_to,
                initial: got_initial,
                elements_owned_by: got_elements_owned_by,
                third_party: got_third_party,
                short_lived: got_short_lived,
                sentence: got_sentence,
            },
            next,
        ))
    }
}

impl Canonical for Record {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields4(self.name, self.fields, self.status, self.status_sentences) + fields3(self.superstates, self.alternate_ids, self.parent) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.name.is_value((levels - 2) as nat) && self.fields.is_value((levels - 2) as nat) && self.status.is_value((levels - 2) as nat) && self.status_sentences.is_value((levels - 2) as nat) && self.superstates.is_value((levels - 2) as nat) && self.alternate_ids.is_value((levels - 2) as nat) && self.parent.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.name.same_as(&other.name) && self.fields.same_as(&other.fields) && self.status.same_as(&other.status) && self.status_sentences.same_as(&other.status_sentences) && self.superstates.same_as(&other.superstates) && self.alternate_ids.same_as(&other.alternate_ids) && self.parent.same_as(&other.parent) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        write4(
            &self.name,
            &self.fields,
            &self.status,
            &self.status_sentences,
            out,
            below.child(),
        )?;
        write3(&self.superstates, &self.alternate_ids, &self.parent, out, below.child())?;
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both;
        let below = spent(depth.deeper())?;
        let ((got_name, got_fields, got_status, got_status_sentences), n1) =
            read4::<Name, Vec<Field>, Name, SortedMap<Name, Sentence>>(input, at, below.child())?;
        let ((got_superstates, got_alternate_ids, got_parent), next) =
            read3::<Vec<Superstate>, Vec<AlternateId>, Option<Name>>(input, n1, below.child())?;
        //@ proof { lemma_subrange_join(input@, at as int, n1 as int, next as int); }
        Ok((
            Record {
                name: got_name,
                fields: got_fields,
                status: got_status,
                status_sentences: got_status_sentences,
                superstates: got_superstates,
                alternate_ids: got_alternate_ids,
                parent: got_parent,
            },
            next,
        ))
    }
}

impl Parts3 for InputKey {
    type A = Name;
    type B = Type;
    type C = InputSource;
    //@ open spec fn a(&self) -> Name { self.name }
    //@ open spec fn b(&self) -> Type { self.ty }
    //@ open spec fn c(&self) -> InputSource { self.source }

    fn parts(&self) -> (&Name, &Type, &InputSource) {
        (&self.name, &self.ty, &self.source)
    }

    fn of(a: Name, b: Type, c: InputSource) -> Self {
        Self {
            name: a,
            ty: b,
            source: c,
        }
    }
}

impl Canonical for InputKey {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields3(self.name, self.ty, self.source) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.name.is_value((levels - 2) as nat) && self.ty.is_value((levels - 2) as nat) && self.source.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.name.same_as(&other.name) && self.ty.same_as(&other.ty) && self.source.same_as(&other.source) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        write_parts3(self, out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        read_parts3(input, at, spent(depth.deeper())?.child())
    }
}

impl Canonical for InputSchema {
    //@ open spec fn encoded(&self) -> Seq<u8> { self.keys.encoded() }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && self.keys.is_value((levels - 1) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.keys.same_as(&other.keys) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        self.keys.encode(out, below.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        //@ assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded())
        //@     implies holds_at(input@, at as int, value.keys.encoded()) by {}
        let (got_keys, next) = Vec::<InputKey>::decode(input, at, below.child())?;
        Ok((InputSchema { keys: got_keys }, next))
    }
}

impl Parts2 for Require {
    type A = Expr;
    type B = Sentence;
    //@ open spec fn a(&self) -> Expr { self.condition }
    //@ open spec fn b(&self) -> Sentence { self.sentence }

    fn parts(&self) -> (&Expr, &Sentence) {
        (&self.condition, &self.sentence)
    }

    fn of(a: Expr, b: Sentence) -> Self {
        Self {
            condition: a,
            sentence: b,
        }
    }
}

impl Canonical for Require {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields2(self.condition, self.sentence) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.condition.is_value((levels - 2) as nat) && self.sentence.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.condition.same_as(&other.condition) && self.sentence.same_as(&other.sentence) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        write_parts2(self, out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        read_parts2(input, at, spent(depth.deeper())?.child())
    }
}

impl Canonical for OutcomePaths {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields4(self.applied, self.failed, self.unknown, self.refused) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.applied.is_value((levels - 2) as nat) && self.failed.is_value((levels - 2) as nat) && self.unknown.is_value((levels - 2) as nat) && self.refused.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.applied.same_as(&other.applied) && self.failed.same_as(&other.failed) && self.unknown.same_as(&other.unknown) && self.refused.same_as(&other.refused) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        write4(
            &self.applied,
            &self.failed,
            &self.unknown,
            &self.refused,
            out,
            below.child(),
        )
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        let ((got_applied, got_failed, got_unknown, got_refused), next) =
            read4::<Option<Name>, Option<Name>, Option<Name>, Option<Name>>(input, at, below.child())?;
        Ok((
            OutcomePaths {
                applied: got_applied,
                failed: got_failed,
                unknown: got_unknown,
                refused: got_refused,
            },
            next,
        ))
    }
}

impl Canonical for ModulePaths {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields4(self.applied, self.failed, self.unknown, self.refused) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.applied.is_value((levels - 2) as nat) && self.failed.is_value((levels - 2) as nat) && self.unknown.is_value((levels - 2) as nat) && self.refused.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.applied.same_as(&other.applied) && self.failed.same_as(&other.failed) && self.unknown.same_as(&other.unknown) && self.refused.same_as(&other.refused) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        write4(
            &self.applied,
            &self.failed,
            &self.unknown,
            &self.refused,
            out,
            below.child(),
        )
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        let ((got_applied, got_failed, got_unknown, got_refused), next) =
            read4::<Vec<Name>, Vec<Name>, Vec<Name>, Vec<Name>>(input, at, below.child())?;
        Ok((
            ModulePaths {
                applied: got_applied,
                failed: got_failed,
                unknown: got_unknown,
                refused: got_refused,
            },
            next,
        ))
    }
}

/// A boxed grant's form is the grant's. A follow-on holds one in a box so that the others stay small.
impl Canonical for Box<GrantChange> {
    //@ open spec fn encoded(&self) -> Seq<u8> { (**self).encoded() }
    //@ open spec fn is_value(&self, levels: nat) -> bool { levels > 0 && (**self).is_value((levels - 1) as nat) }
    //@ open spec fn same_as(&self, other: &Self) -> bool { (**self).same_as(&**other) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        (**self).encode(out, below.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        let (grant, next) = GrantChange::decode(input, at, below.child())?;
        Ok((Box::new(grant), next))
    }
}

impl Canonical for GrantChange {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields4(self.gives, self.holder, self.what, self.scope) + fields3(self.expiry, self.budget, self.paths) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.gives.is_value((levels - 2) as nat) && self.holder.is_value((levels - 2) as nat) && self.what.is_value((levels - 2) as nat) && self.scope.is_value((levels - 2) as nat) && self.expiry.is_value((levels - 2) as nat) && self.budget.is_value((levels - 2) as nat) && self.paths.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.gives.same_as(&other.gives) && self.holder.same_as(&other.holder) && self.what.same_as(&other.what) && self.scope.same_as(&other.scope) && self.expiry.same_as(&other.expiry) && self.budget.same_as(&other.budget) && self.paths.same_as(&other.paths) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        write4(&self.gives, &self.holder, &self.what, &self.scope, out, below.child())?;
        write3(&self.expiry, &self.budget, &self.paths, out, below.child())?;
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both;
        let below = spent(depth.deeper())?;
        let ((got_gives, got_holder, got_what, got_scope), n1) =
            read4::<bool, Expr, Grantable, Option<Expr>>(input, at, below.child())?;
        let ((got_expiry, got_budget, got_paths), next) =
            read3::<Option<Expr>, Option<Expr>, OutcomePaths>(input, n1, below.child())?;
        //@ proof { lemma_subrange_join(input@, at as int, n1 as int, next as int); }
        Ok((
            GrantChange {
                gives: got_gives,
                holder: got_holder,
                what: got_what,
                scope: got_scope,
                expiry: got_expiry,
                budget: got_budget,
                paths: got_paths,
            },
            next,
        ))
    }
}

impl Canonical for Action {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields5(self.name, self.record, self.sources, self.input, self.guard) + fields4(self.effects, self.follow_ons, self.published, self.sentence) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.name.is_value((levels - 2) as nat) && self.record.is_value((levels - 2) as nat) && self.sources.is_value((levels - 2) as nat) && self.input.is_value((levels - 2) as nat) && self.guard.is_value((levels - 2) as nat) && self.effects.is_value((levels - 2) as nat) && self.follow_ons.is_value((levels - 2) as nat) && self.published.is_value((levels - 2) as nat) && self.sentence.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.name.same_as(&other.name) && self.record.same_as(&other.record) && self.sources.same_as(&other.sources) && self.input.same_as(&other.input) && self.guard.same_as(&other.guard) && self.effects.same_as(&other.effects) && self.follow_ons.same_as(&other.follow_ons) && self.published.same_as(&other.published) && self.sentence.same_as(&other.sentence) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        write5(
            &self.name,
            &self.record,
            &self.sources,
            &self.input,
            &self.guard,
            out,
            below.child(),
        )?;
        write4(
            &self.effects,
            &self.follow_ons,
            &self.published,
            &self.sentence,
            out,
            below.child(),
        )?;
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both;
        let below = spent(depth.deeper())?;
        let ((got_name, got_record, got_sources, got_input, got_guard), n1) =
            read5::<Name, Name, Sources, InputSchema, Vec<Require>>(input, at, below.child())?;
        let ((got_effects, got_follow_ons, got_published, got_sentence), next) =
            read4::<Vec<Effect>, Vec<FollowOn>, bool, Option<Sentence>>(input, n1, below.child())?;
        //@ proof { lemma_subrange_join(input@, at as int, n1 as int, next as int); }
        Ok((
            Action {
                name: got_name,
                record: got_record,
                sources: got_sources,
                input: got_input,
                guard: got_guard,
                effects: got_effects,
                follow_ons: got_follow_ons,
                published: got_published,
                sentence: got_sentence,
            },
            next,
        ))
    }
}

impl Parts2 for HelperFact {
    type A = Name;
    type B = Expr;
    //@ open spec fn a(&self) -> Name { self.name }
    //@ open spec fn b(&self) -> Expr { self.holds }

    fn parts(&self) -> (&Name, &Expr) {
        (&self.name, &self.holds)
    }

    fn of(a: Name, b: Expr) -> Self {
        Self { name: a, holds: b }
    }
}

impl Canonical for HelperFact {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields2(self.name, self.holds) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.name.is_value((levels - 2) as nat) && self.holds.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.name.same_as(&other.name) && self.holds.same_as(&other.holds) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        write_parts2(self, out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        read_parts2(input, at, spent(depth.deeper())?.child())
    }
}

impl Parts2 for ProofStep {
    type A = Expr;
    type B = Vec<Name>;
    //@ open spec fn a(&self) -> Expr { self.claim }
    //@ open spec fn b(&self) -> Vec<Name> { self.cites }

    fn parts(&self) -> (&Expr, &Vec<Name>) {
        (&self.claim, &self.cites)
    }

    fn of(a: Expr, b: Vec<Name>) -> Self {
        Self { claim: a, cites: b }
    }
}

impl Canonical for ProofStep {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields2(self.claim, self.cites) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.claim.is_value((levels - 2) as nat) && self.cites.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.claim.same_as(&other.claim) && self.cites.same_as(&other.cites) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        write_parts2(self, out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        read_parts2(input, at, spent(depth.deeper())?.child())
    }
}

impl Canonical for Rule {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields3(self.name, self.sentence, self.form) + fields3(self.helper_facts, self.proof_steps, self.leads_to_outline) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.name.is_value((levels - 2) as nat) && self.sentence.is_value((levels - 2) as nat) && self.form.is_value((levels - 2) as nat) && self.helper_facts.is_value((levels - 2) as nat) && self.proof_steps.is_value((levels - 2) as nat) && self.leads_to_outline.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.name.same_as(&other.name) && self.sentence.same_as(&other.sentence) && self.form.same_as(&other.form) && self.helper_facts.same_as(&other.helper_facts) && self.proof_steps.same_as(&other.proof_steps) && self.leads_to_outline.same_as(&other.leads_to_outline) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        write3(&self.name, &self.sentence, &self.form, out, below.child())?;
        write3(
            &self.helper_facts,
            &self.proof_steps,
            &self.leads_to_outline,
            out,
            below.child(),
        )?;
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both;
        let below = spent(depth.deeper())?;
        let ((got_name, got_sentence, got_form), n1) = read3::<Name, Sentence, RuleForm>(input, at, below.child())?;
        let ((got_helper_facts, got_proof_steps, got_leads_to_outline), next) =
            read3::<Vec<HelperFact>, Vec<ProofStep>, Vec<Expr>>(input, n1, below.child())?;
        //@ proof { lemma_subrange_join(input@, at as int, n1 as int, next as int); }
        Ok((
            Rule {
                name: got_name,
                sentence: got_sentence,
                form: got_form,
                helper_facts: got_helper_facts,
                proof_steps: got_proof_steps,
                leads_to_outline: got_leads_to_outline,
            },
            next,
        ))
    }
}

impl Canonical for Timer {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields4(self.name, self.record, self.when, self.fires) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.name.is_value((levels - 2) as nat) && self.record.is_value((levels - 2) as nat) && self.when.is_value((levels - 2) as nat) && self.fires.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.name.same_as(&other.name) && self.record.same_as(&other.record) && self.when.same_as(&other.when) && self.fires.same_as(&other.fires) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        write4(&self.name, &self.record, &self.when, &self.fires, out, below.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        let ((got_name, got_record, got_when, got_fires), next) =
            read4::<Name, Name, TimerWhen, Name>(input, at, below.child())?;
        Ok((
            Timer {
                name: got_name,
                record: got_record,
                when: got_when,
                fires: got_fires,
            },
            next,
        ))
    }
}

impl Parts3 for PublishedKey {
    type A = Name;
    type B = Type;
    type C = bool;
    //@ open spec fn a(&self) -> Name { self.name }
    //@ open spec fn b(&self) -> Type { self.ty }
    //@ open spec fn c(&self) -> bool { self.personal }

    fn parts(&self) -> (&Name, &Type, &bool) {
        (&self.name, &self.ty, &self.personal)
    }

    fn of(a: Name, b: Type, c: bool) -> Self {
        Self {
            name: a,
            ty: b,
            personal: c,
        }
    }
}

impl Canonical for PublishedKey {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields3(self.name, self.ty, self.personal) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.name.is_value((levels - 2) as nat) && self.ty.is_value((levels - 2) as nat) && self.personal.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.name.same_as(&other.name) && self.ty.same_as(&other.ty) && self.personal.same_as(&other.personal) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        write_parts3(self, out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        read_parts3(input, at, spent(depth.deeper())?.child())
    }
}

impl Parts2 for PublishedInput {
    type A = Name;
    type B = Vec<PublishedKey>;
    //@ open spec fn a(&self) -> Name { self.action }
    //@ open spec fn b(&self) -> Vec<PublishedKey> { self.keys }

    fn parts(&self) -> (&Name, &Vec<PublishedKey>) {
        (&self.action, &self.keys)
    }

    fn of(a: Name, b: Vec<PublishedKey>) -> Self {
        Self { action: a, keys: b }
    }
}

impl Canonical for PublishedInput {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields2(self.action, self.keys) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.action.is_value((levels - 2) as nat) && self.keys.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.action.same_as(&other.action) && self.keys.same_as(&other.keys) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        write_parts2(self, out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        read_parts2(input, at, spent(depth.deeper())?.child())
    }
}

impl Canonical for PinnedContract {
    //@ open spec fn encoded(&self) -> Seq<u8> { self.inputs.encoded() }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && self.inputs.is_value((levels - 1) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.inputs.same_as(&other.inputs) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        self.inputs.encode(out, below.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        //@ assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded())
        //@     implies holds_at(input@, at as int, value.inputs.encoded()) by {}
        let (inputs, next) = Vec::<PublishedInput>::decode(input, at, below.child())?;
        Ok((Self { inputs }, next))
    }
}

impl Parts3 for Import {
    type A = Name;
    type B = OpaqueId;
    type C = PinnedContract;
    //@ open spec fn a(&self) -> Name { self.alias }
    //@ open spec fn b(&self) -> OpaqueId { self.app_id }
    //@ open spec fn c(&self) -> PinnedContract { self.contract }

    fn parts(&self) -> (&Name, &OpaqueId, &PinnedContract) {
        (&self.alias, &self.app_id, &self.contract)
    }

    fn of(a: Name, b: OpaqueId, c: PinnedContract) -> Self {
        Self {
            alias: a,
            app_id: b,
            contract: c,
        }
    }
}

impl Canonical for Import {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields3(self.alias, self.app_id, self.contract) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.alias.is_value((levels - 2) as nat) && self.app_id.is_value((levels - 2) as nat) && self.contract.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.alias.same_as(&other.alias) && self.app_id.same_as(&other.app_id) && self.contract.same_as(&other.contract) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        write_parts3(self, out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        read_parts3(input, at, spent(depth.deeper())?.child())
    }
}

impl Canonical for AppMessage {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields5(self.alias, self.action, self.foreign_id, self.input, self.paths) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.alias.is_value((levels - 2) as nat) && self.action.is_value((levels - 2) as nat) && self.foreign_id.is_value((levels - 2) as nat) && self.input.is_value((levels - 2) as nat) && self.paths.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.alias.same_as(&other.alias) && self.action.same_as(&other.action) && self.foreign_id.same_as(&other.foreign_id) && self.input.same_as(&other.input) && self.paths.same_as(&other.paths) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        write5(
            &self.alias,
            &self.action,
            &self.foreign_id,
            &self.input,
            &self.paths,
            out,
            below.child(),
        )
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        let ((got_alias, got_action, got_foreign_id, got_input, got_paths), next) =
            read5::<Name, Name, Option<Expr>, SortedMap<Name, Expr>, OutcomePaths>(input, at, below.child())?;
        Ok((
            AppMessage {
                alias: got_alias,
                action: got_action,
                foreign_id: got_foreign_id,
                input: got_input,
                paths: got_paths,
            },
            next,
        ))
    }
}

impl Parts2 for Verifier {
    type A = VerifierKind;
    type B = Name;
    //@ open spec fn a(&self) -> VerifierKind { self.kind }
    //@ open spec fn b(&self) -> Name { self.key }

    fn parts(&self) -> (&VerifierKind, &Name) {
        (&self.kind, &self.key)
    }

    fn of(a: VerifierKind, b: Name) -> Self {
        Self { kind: a, key: b }
    }
}

impl Canonical for Verifier {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields2(self.kind, self.key) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.kind.is_value((levels - 2) as nat) && self.key.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.kind.same_as(&other.kind) && self.key.same_as(&other.key) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        write_parts2(self, out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        read_parts2(input, at, spent(depth.deeper())?.child())
    }
}

impl Canonical for Route {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields5(self.name, self.path, self.verifier, self.event_id, self.moves) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.name.is_value((levels - 2) as nat) && self.path.is_value((levels - 2) as nat) && self.verifier.is_value((levels - 2) as nat) && self.event_id.is_value((levels - 2) as nat) && self.moves.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.name.same_as(&other.name) && self.path.same_as(&other.path) && self.verifier.same_as(&other.verifier) && self.event_id.same_as(&other.event_id) && self.moves.same_as(&other.moves) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        write5(
            &self.name,
            &self.path,
            &self.verifier,
            &self.event_id,
            &self.moves,
            out,
            below.child(),
        )
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        let ((got_name, got_path, got_verifier, got_event_id, got_moves), next) =
            read5::<Name, Text, Verifier, Option<Part>, Vec<HookMove>>(input, at, below.child())?;
        Ok((
            Route {
                name: got_name,
                path: got_path,
                verifier: got_verifier,
                event_id: got_event_id,
                moves: got_moves,
            },
            next,
        ))
    }
}

impl Canonical for HookMove {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields5(self.when, self.record, self.action, self.id, self.inputs) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.when.is_value((levels - 2) as nat) && self.record.is_value((levels - 2) as nat) && self.action.is_value((levels - 2) as nat) && self.id.is_value((levels - 2) as nat) && self.inputs.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.when.same_as(&other.when) && self.record.same_as(&other.record) && self.action.same_as(&other.action) && self.id.same_as(&other.id) && self.inputs.same_as(&other.inputs) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        write5(
            &self.when,
            &self.record,
            &self.action,
            &self.id,
            &self.inputs,
            out,
            below.child(),
        )
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        let ((got_when, got_record, got_action, got_id, got_inputs), next) =
            read5::<Vec<PartIs>, Name, Name, Part, SortedMap<Name, Part>>(input, at, below.child())?;
        Ok((
            HookMove {
                when: got_when,
                record: got_record,
                action: got_action,
                id: got_id,
                inputs: got_inputs,
            },
            next,
        ))
    }
}

impl Parts2 for PartIs {
    type A = Part;
    type B = Text;
    //@ open spec fn a(&self) -> Part { self.part }
    //@ open spec fn b(&self) -> Text { self.is }

    fn parts(&self) -> (&Part, &Text) {
        (&self.part, &self.is)
    }

    fn of(a: Part, b: Text) -> Self {
        Self { part: a, is: b }
    }
}

impl Canonical for PartIs {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields2(self.part, self.is) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.part.is_value((levels - 2) as nat) && self.is.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.part.same_as(&other.part) && self.is.same_as(&other.is) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        write_parts2(self, out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        read_parts2(input, at, spent(depth.deeper())?.child())
    }
}

impl Canonical for Part {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         Part::Header(p0) => seq![0u8] + fields1(p0),
    //@         Part::Body(p0) => seq![1u8] + fields1(p0),
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         Part::Header(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         Part::Body(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (Part::Header(p0), Part::Header(p0_b)) => p0.same_as(&p0_b),
    //@         (Part::Body(p0), Part::Body(p0_b)) => p0.same_as(&p0_b),
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            Part::Header(p0) => {
                out.push(b'\x00');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            Part::Body(p0) => {
                out.push(b'\x01');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Header
                //@         implies holds_at(input@, n0 as int, value->Header_0.encoded())
                //@             && fields1(value->Header_0) == value->Header_0.encoded() by {
                //@         lemma_fields1(value->Header_0);
                //@     }
                //@ }
                let (got_p0, next) = Text::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((Part::Header(got_p0), next))
            }
            b'\x01' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Body
                //@         implies holds_at(input@, n0 as int, value->Body_0.encoded())
                //@             && fields1(value->Body_0) == value->Body_0.encoded() by {
                //@         lemma_fields1(value->Body_0);
                //@     }
                //@ }
                let (got_p0, next) = Text::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((Part::Body(got_p0), next))
            }
            _ => Err(InputError::Malformed {
                reading: "a part of a delivery",
            }),
        }
    }
}

impl Canonical for VerifierKind {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         VerifierKind::RequestSignature { digest, prefix, signed_time } => seq![0u8] + fields3(digest, prefix, signed_time),
    //@         VerifierKind::Token => seq![1u8],
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         VerifierKind::RequestSignature { digest, prefix, signed_time } => levels > 1 && digest.is_value((levels - 2) as nat) && prefix.is_value((levels - 2) as nat) && signed_time.is_value((levels - 2) as nat),
    //@         VerifierKind::Token => true,
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (VerifierKind::RequestSignature { digest, prefix, signed_time }, VerifierKind::RequestSignature { digest: digest_b, prefix: prefix_b, signed_time: signed_time_b }) => digest.same_as(&digest_b) && prefix.same_as(&prefix_b) && signed_time.same_as(&signed_time_b),
    //@         (VerifierKind::Token, VerifierKind::Token) => true,
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            VerifierKind::RequestSignature {
                digest,
                prefix,
                signed_time,
            } => {
                out.push(b'\x00');
                write3(digest, prefix, signed_time, out, below.child())?;
            }
            VerifierKind::Token => {
                out.push(b'\x01');
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => {
                let ((got_digest, got_prefix, got_signed_time), next) =
                    read3::<Digest, Text, Option<Part>>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    VerifierKind::RequestSignature {
                        digest: got_digest,
                        prefix: got_prefix,
                        signed_time: got_signed_time,
                    },
                    next,
                ))
            }
            b'\x01' => Ok((VerifierKind::Token, n0)),
            _ => Err(InputError::Malformed { reading: "a verifier" }),
        }
    }
}

impl Parts2 for KeyHandle {
    type A = Name;
    type B = KeyPlace;
    //@ open spec fn a(&self) -> Name { self.name }
    //@ open spec fn b(&self) -> KeyPlace { self.place }

    fn parts(&self) -> (&Name, &KeyPlace) {
        (&self.name, &self.place)
    }

    fn of(a: Name, b: KeyPlace) -> Self {
        Self { name: a, place: b }
    }
}

impl Canonical for KeyHandle {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields2(self.name, self.place) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.name.is_value((levels - 2) as nat) && self.place.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.name.same_as(&other.name) && self.place.same_as(&other.place) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        write_parts2(self, out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        read_parts2(input, at, spent(depth.deeper())?.child())
    }
}

impl Canonical for StatusQuery {
    //@ open spec fn encoded(&self) -> Seq<u8> { self.path.encoded() }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && self.path.is_value((levels - 1) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.path.same_as(&other.path) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        self.path.encode(out, below.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        //@ assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded())
        //@     implies holds_at(input@, at as int, value.path.encoded()) by {}
        let (got_path, next) = Text::decode(input, at, below.child())?;
        Ok((StatusQuery { path: got_path }, next))
    }
}

impl Canonical for Endpoint {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields5(self.scheme, self.host, self.port, self.path_prefix, self.streamed) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.scheme.is_value((levels - 2) as nat) && self.host.is_value((levels - 2) as nat) && self.port.is_value((levels - 2) as nat) && self.path_prefix.is_value((levels - 2) as nat) && self.streamed.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.scheme.same_as(&other.scheme) && self.host.same_as(&other.host) && self.port.same_as(&other.port) && self.path_prefix.same_as(&other.path_prefix) && self.streamed.same_as(&other.streamed) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        write5(
            &self.scheme,
            &self.host,
            &self.port,
            &self.path_prefix,
            &self.streamed,
            out,
            below.child(),
        )
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        let ((got_scheme, got_host, got_port, got_path_prefix, got_streamed), next) =
            read5::<Scheme, Text, u16, Text, Option<StreamDecoder>>(input, at, below.child())?;
        Ok((
            Endpoint {
                scheme: got_scheme,
                host: got_host,
                port: got_port,
                path_prefix: got_path_prefix,
                streamed: got_streamed,
            },
            next,
        ))
    }
}

impl Canonical for Destination {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields4(self.name, self.deadline, self.honours_keys, self.may_carry_personal_data) + fields4(self.keeps_keys_for, self.status_query, self.at_most_once, self.reach) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.name.is_value((levels - 2) as nat) && self.deadline.is_value((levels - 2) as nat) && self.honours_keys.is_value((levels - 2) as nat) && self.may_carry_personal_data.is_value((levels - 2) as nat) && self.keeps_keys_for.is_value((levels - 2) as nat) && self.status_query.is_value((levels - 2) as nat) && self.at_most_once.is_value((levels - 2) as nat) && self.reach.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.name.same_as(&other.name) && self.deadline.same_as(&other.deadline) && self.honours_keys.same_as(&other.honours_keys) && self.may_carry_personal_data.same_as(&other.may_carry_personal_data) && self.keeps_keys_for.same_as(&other.keeps_keys_for) && self.status_query.same_as(&other.status_query) && self.at_most_once.same_as(&other.at_most_once) && self.reach.same_as(&other.reach) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        write4(
            &self.name,
            &self.deadline,
            &self.honours_keys,
            &self.may_carry_personal_data,
            out,
            below.child(),
        )?;
        write4(
            &self.keeps_keys_for,
            &self.status_query,
            &self.at_most_once,
            &self.reach,
            out,
            below.child(),
        )?;
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both;
        let below = spent(depth.deeper())?;
        let ((got_name, got_deadline, got_honours_keys, got_may_carry_personal_data), n1) =
            read4::<Name, Milliseconds, bool, bool>(input, at, below.child())?;
        let ((got_keeps_keys_for, got_status_query, got_at_most_once, got_reach), next) =
            read4::<Option<Milliseconds>, Option<StatusQuery>, bool, Reach>(input, n1, below.child())?;
        //@ proof { lemma_subrange_join(input@, at as int, n1 as int, next as int); }
        Ok((
            Destination {
                name: got_name,
                deadline: got_deadline,
                honours_keys: got_honours_keys,
                may_carry_personal_data: got_may_carry_personal_data,
                keeps_keys_for: got_keeps_keys_for,
                status_query: got_status_query,
                at_most_once: got_at_most_once,
                reach: got_reach,
            },
            next,
        ))
    }
}

impl Parts3 for Constraint {
    type A = Name;
    type B = Expr;
    type C = bool;
    //@ open spec fn a(&self) -> Name { self.answer }
    //@ open spec fn b(&self) -> Expr { self.holds }
    //@ open spec fn c(&self) -> bool { self.must_never_fail }

    fn parts(&self) -> (&Name, &Expr, &bool) {
        (&self.answer, &self.holds, &self.must_never_fail)
    }

    fn of(a: Name, b: Expr, c: bool) -> Self {
        Self {
            answer: a,
            holds: b,
            must_never_fail: c,
        }
    }
}

impl Canonical for Constraint {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields3(self.answer, self.holds, self.must_never_fail) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.answer.is_value((levels - 2) as nat) && self.holds.is_value((levels - 2) as nat) && self.must_never_fail.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.answer.same_as(&other.answer) && self.holds.same_as(&other.holds) && self.must_never_fail.same_as(&other.must_never_fail) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        write_parts3(self, out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        read_parts3(input, at, spent(depth.deeper())?.child())
    }
}

impl Canonical for ModuleContract {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields3(self.name, self.source_hash, self.form) + fields3(self.input, self.answer, self.constraints) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.name.is_value((levels - 2) as nat) && self.source_hash.is_value((levels - 2) as nat) && self.form.is_value((levels - 2) as nat) && self.input.is_value((levels - 2) as nat) && self.answer.is_value((levels - 2) as nat) && self.constraints.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.name.same_as(&other.name) && self.source_hash.same_as(&other.source_hash) && self.form.same_as(&other.form) && self.input.same_as(&other.input) && self.answer.same_as(&other.answer) && self.constraints.same_as(&other.constraints) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        write3(&self.name, &self.source_hash, &self.form, out, below.child())?;
        write3(&self.input, &self.answer, &self.constraints, out, below.child())?;
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both;
        let below = spent(depth.deeper())?;
        let ((got_name, got_source_hash, got_form), n1) = read3::<Name, Vec<u8>, ModuleForm>(input, at, below.child())?;
        let ((got_input, got_answer, got_constraints), next) =
            read3::<Type, Type, Vec<Constraint>>(input, n1, below.child())?;
        //@ proof { lemma_subrange_join(input@, at as int, n1 as int, next as int); }
        Ok((
            ModuleContract {
                name: got_name,
                source_hash: got_source_hash,
                form: got_form,
                input: got_input,
                answer: got_answer,
                constraints: got_constraints,
            },
            next,
        ))
    }
}

impl Canonical for Converter {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields3(self.record, self.from_version, self.fields) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.record.is_value((levels - 2) as nat) && self.from_version.is_value((levels - 2) as nat) && self.fields.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.record.same_as(&other.record) && self.from_version.same_as(&other.from_version) && self.fields.same_as(&other.fields) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        write3(&self.record, &self.from_version, &self.fields, out, below.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        let ((got_record, got_from_version, got_fields), next) =
            read3::<Name, Vec<u8>, SortedMap<Name, Expr>>(input, at, below.child())?;
        Ok((
            Converter {
                record: got_record,
                from_version: got_from_version,
                fields: got_fields,
            },
            next,
        ))
    }
}

impl Canonical for Statement {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields4(self.decision, self.who, self.what, self.condition) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.decision.is_value((levels - 2) as nat) && self.who.is_value((levels - 2) as nat) && self.what.is_value((levels - 2) as nat) && self.condition.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.decision.same_as(&other.decision) && self.who.same_as(&other.who) && self.what.same_as(&other.what) && self.condition.same_as(&other.condition) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        write4(
            &self.decision,
            &self.who,
            &self.what,
            &self.condition,
            out,
            below.child(),
        )
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        let ((got_decision, got_who, got_what, got_condition), next) =
            read4::<Decision, Who, What, Option<Expr>>(input, at, below.child())?;
        Ok((
            Statement {
                decision: got_decision,
                who: got_who,
                what: got_what,
                condition: got_condition,
            },
            next,
        ))
    }
}

impl Canonical for Policy {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields3(self.groups, self.roles, self.statements) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.groups.is_value((levels - 2) as nat) && self.roles.is_value((levels - 2) as nat) && self.statements.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.groups.same_as(&other.groups) && self.roles.same_as(&other.roles) && self.statements.same_as(&other.statements) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        write3(&self.groups, &self.roles, &self.statements, out, below.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        let ((got_groups, got_roles, got_statements), next) =
            read3::<Vec<Name>, Vec<Name>, Vec<Statement>>(input, at, below.child())?;
        Ok((
            Policy {
                groups: got_groups,
                roles: got_roles,
                statements: got_statements,
            },
            next,
        ))
    }
}

impl Canonical for RecordRef {
    //@ open spec fn encoded(&self) -> Seq<u8> { self.0.encoded() }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && self.0.is_value((levels - 1) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.0.same_as(&other.0) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        self.0.encode(out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        //@ assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded())
        //@     implies holds_at(input@, at as int, value.0.encoded()) by {}
        record_ref_from(input, at, spent(depth.deeper())?.child())
    }
}

/// Reads the leaf a RecordRef is.
fn record_ref_from(input: &[u8], at: usize, depth: DepthLeft) -> Reads<RecordRef>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && found.0.is_value(depth.left())
//@         && input@.subrange(at as int, next as int) == found.0.encoded(),
//@     forall|other: RecordRef| other.0.is_value(depth.left()) && #[trigger] holds_at(input@, at as int, other.0.encoded())
//@         ==> (result matches Ok((found, next)) && found.0.same_as(&other.0) && next == at + other.0.encoded().len()),
{
    let (got_0, next) = Name::decode(input, at, depth)?;
    Ok((RecordRef(got_0), next))
}

impl Canonical for ActionRef {
    //@ open spec fn encoded(&self) -> Seq<u8> { self.0.encoded() }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && self.0.is_value((levels - 1) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.0.same_as(&other.0) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        self.0.encode(out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        //@ assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded())
        //@     implies holds_at(input@, at as int, value.0.encoded()) by {}
        action_ref_from(input, at, spent(depth.deeper())?.child())
    }
}

/// Reads the leaf a ActionRef is.
fn action_ref_from(input: &[u8], at: usize, depth: DepthLeft) -> Reads<ActionRef>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && found.0.is_value(depth.left())
//@         && input@.subrange(at as int, next as int) == found.0.encoded(),
//@     forall|other: ActionRef| other.0.is_value(depth.left()) && #[trigger] holds_at(input@, at as int, other.0.encoded())
//@         ==> (result matches Ok((found, next)) && found.0.same_as(&other.0) && next == at + other.0.encoded().len()),
{
    let (got_0, next) = Name::decode(input, at, depth)?;
    Ok((ActionRef(got_0), next))
}

impl Canonical for GroupRef {
    //@ open spec fn encoded(&self) -> Seq<u8> { self.0.encoded() }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && self.0.is_value((levels - 1) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.0.same_as(&other.0) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        self.0.encode(out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        //@ assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded())
        //@     implies holds_at(input@, at as int, value.0.encoded()) by {}
        group_ref_from(input, at, spent(depth.deeper())?.child())
    }
}

/// Reads the leaf a GroupRef is.
fn group_ref_from(input: &[u8], at: usize, depth: DepthLeft) -> Reads<GroupRef>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && found.0.is_value(depth.left())
//@         && input@.subrange(at as int, next as int) == found.0.encoded(),
//@     forall|other: GroupRef| other.0.is_value(depth.left()) && #[trigger] holds_at(input@, at as int, other.0.encoded())
//@         ==> (result matches Ok((found, next)) && found.0.same_as(&other.0) && next == at + other.0.encoded().len()),
{
    let (got_0, next) = Name::decode(input, at, depth)?;
    Ok((GroupRef(got_0), next))
}

impl Canonical for RoleRef {
    //@ open spec fn encoded(&self) -> Seq<u8> { self.0.encoded() }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && self.0.is_value((levels - 1) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.0.same_as(&other.0) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        self.0.encode(out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        //@ assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded())
        //@     implies holds_at(input@, at as int, value.0.encoded()) by {}
        role_ref_from(input, at, spent(depth.deeper())?.child())
    }
}

/// Reads the leaf a RoleRef is.
fn role_ref_from(input: &[u8], at: usize, depth: DepthLeft) -> Reads<RoleRef>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && found.0.is_value(depth.left())
//@         && input@.subrange(at as int, next as int) == found.0.encoded(),
//@     forall|other: RoleRef| other.0.is_value(depth.left()) && #[trigger] holds_at(input@, at as int, other.0.encoded())
//@         ==> (result matches Ok((found, next)) && found.0.same_as(&other.0) && next == at + other.0.encoded().len()),
{
    let (got_0, next) = Name::decode(input, at, depth)?;
    Ok((RoleRef(got_0), next))
}

impl Canonical for App {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields5(self.records, self.actions, self.rules, self.timers, self.imports) + fields5(self.doors, self.module_contracts, self.converters, self.policy, self.limits) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.records.is_value((levels - 2) as nat) && self.actions.is_value((levels - 2) as nat) && self.rules.is_value((levels - 2) as nat) && self.timers.is_value((levels - 2) as nat) && self.imports.is_value((levels - 2) as nat) && self.doors.is_value((levels - 2) as nat) && self.module_contracts.is_value((levels - 2) as nat) && self.converters.is_value((levels - 2) as nat) && self.policy.is_value((levels - 2) as nat) && self.limits.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool { self.records.same_as(&other.records) && self.actions.same_as(&other.actions) && self.rules.same_as(&other.rules) && self.timers.same_as(&other.timers) && self.imports.same_as(&other.imports) && self.doors.same_as(&other.doors) && self.module_contracts.same_as(&other.module_contracts) && self.converters.same_as(&other.converters) && self.policy.same_as(&other.policy) && self.limits.same_as(&other.limits) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        write5(
            &self.records,
            &self.actions,
            &self.rules,
            &self.timers,
            &self.imports,
            out,
            below.child(),
        )?;
        write5(
            &self.doors,
            &self.module_contracts,
            &self.converters,
            &self.policy,
            &self.limits,
            out,
            below.child(),
        )?;
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both;
        let below = spent(depth.deeper())?;
        let ((got_records, got_actions, got_rules, got_timers, got_imports), n1) =
            read5::<Vec<Record>, Vec<Action>, Vec<Rule>, Vec<Timer>, Vec<Import>>(input, at, below.child())?;
        let ((got_doors, got_module_contracts, got_converters, got_policy, got_limits), next) =
            read5::<Vec<Door>, Vec<ModuleContract>, Vec<Converter>, Policy, Vec<BundleLimit>>(
                input,
                n1,
                below.child(),
            )?;
        //@ proof { lemma_subrange_join(input@, at as int, n1 as int, next as int); }
        Ok((
            App {
                records: got_records,
                actions: got_actions,
                rules: got_rules,
                timers: got_timers,
                imports: got_imports,
                doors: got_doors,
                module_contracts: got_module_contracts,
                converters: got_converters,
                policy: got_policy,
                limits: got_limits,
            },
            next,
        ))
    }
}

impl Canonical for BundleLimit {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         BundleLimit::ModuleFuel { module, fuel } => seq![0u8] + fields2(module, fuel),
    //@         BundleLimit::ModuleMemory { module, memory } => seq![1u8] + fields2(module, memory),
    //@         BundleLimit::ModuleCalls { module, calls } => seq![2u8] + fields2(module, calls),
    //@         BundleLimit::ChainBound { follow_ons } => seq![3u8] + fields1(follow_ons),
    //@         BundleLimit::BlobSize { record, field, size } => seq![4u8] + fields3(record, field, size),
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         BundleLimit::ModuleFuel { module, fuel } => levels > 1 && module.is_value((levels - 2) as nat) && fuel.is_value((levels - 2) as nat),
    //@         BundleLimit::ModuleMemory { module, memory } => levels > 1 && module.is_value((levels - 2) as nat) && memory.is_value((levels - 2) as nat),
    //@         BundleLimit::ModuleCalls { module, calls } => levels > 1 && module.is_value((levels - 2) as nat) && calls.is_value((levels - 2) as nat),
    //@         BundleLimit::ChainBound { follow_ons } => levels > 0 && follow_ons.is_value((levels - 1) as nat),
    //@         BundleLimit::BlobSize { record, field, size } => levels > 1 && record.is_value((levels - 2) as nat) && field.is_value((levels - 2) as nat) && size.is_value((levels - 2) as nat),
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (BundleLimit::ModuleFuel { module, fuel }, BundleLimit::ModuleFuel { module: module_b, fuel: fuel_b }) => module.same_as(&module_b) && fuel.same_as(&fuel_b),
    //@         (BundleLimit::ModuleMemory { module, memory }, BundleLimit::ModuleMemory { module: module_b, memory: memory_b }) => module.same_as(&module_b) && memory.same_as(&memory_b),
    //@         (BundleLimit::ModuleCalls { module, calls }, BundleLimit::ModuleCalls { module: module_b, calls: calls_b }) => module.same_as(&module_b) && calls.same_as(&calls_b),
    //@         (BundleLimit::ChainBound { follow_ons }, BundleLimit::ChainBound { follow_ons: follow_ons_b }) => follow_ons.same_as(&follow_ons_b),
    //@         (BundleLimit::BlobSize { record, field, size }, BundleLimit::BlobSize { record: record_b, field: field_b, size: size_b }) => record.same_as(&record_b) && field.same_as(&field_b) && size.same_as(&size_b),
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            BundleLimit::ModuleFuel { module, fuel } => {
                out.push(b'\x00');
                write2(module, fuel, out, below.child())?;
            }
            BundleLimit::ModuleMemory { module, memory } => {
                out.push(b'\x01');
                write2(module, memory, out, below.child())?;
            }
            BundleLimit::ModuleCalls { module, calls } => {
                out.push(b'\x02');
                write2(module, calls, out, below.child())?;
            }
            BundleLimit::ChainBound { follow_ons } => {
                out.push(b'\x03');
                //@ proof { lemma_fields1(*follow_ons); }
                follow_ons.encode(out, below.child())?;
            }
            BundleLimit::BlobSize { record, field, size } => {
                out.push(b'\x04');
                write3(record, field, size, out, below.child())?;
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => {
                let ((got_module, got_fuel), next) = read2::<Name, Count>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    BundleLimit::ModuleFuel {
                        module: got_module,
                        fuel: got_fuel,
                    },
                    next,
                ))
            }
            b'\x01' => {
                let ((got_module, got_memory), next) = read2::<Name, Bytes>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    BundleLimit::ModuleMemory {
                        module: got_module,
                        memory: got_memory,
                    },
                    next,
                ))
            }
            b'\x02' => {
                let ((got_module, got_calls), next) = read2::<Name, Count>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    BundleLimit::ModuleCalls {
                        module: got_module,
                        calls: got_calls,
                    },
                    next,
                ))
            }
            b'\x03' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is ChainBound
                //@         implies holds_at(input@, n0 as int, value->ChainBound_follow_ons.encoded())
                //@             && fields1(value->ChainBound_follow_ons) == value->ChainBound_follow_ons.encoded() by {
                //@         lemma_fields1(value->ChainBound_follow_ons);
                //@     }
                //@ }
                let (got_follow_ons, next) = Count::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_follow_ons); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    BundleLimit::ChainBound {
                        follow_ons: got_follow_ons,
                    },
                    next,
                ))
            }
            b'\x04' => {
                let ((got_record, got_field, got_size), next) = read3::<Name, Name, Bytes>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    BundleLimit::BlobSize {
                        record: got_record,
                        field: got_field,
                        size: got_size,
                    },
                    next,
                ))
            }
            _ => Err(InputError::Malformed {
                reading: "a bundle's limit",
            }),
        }
    }
}

impl Canonical for InputSource {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         InputSource::Caller => seq![0u8],
    //@         InputSource::Server(p0) => seq![1u8] + fields1(p0),
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         InputSource::Caller => true,
    //@         InputSource::Server(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (InputSource::Caller, InputSource::Caller) => true,
    //@         (InputSource::Server(p0), InputSource::Server(p0_b)) => p0.same_as(&p0_b),
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            InputSource::Caller => {
                out.push(b'\x00');
            }
            InputSource::Server(p0) => {
                out.push(b'\x01');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => Ok((InputSource::Caller, n0)),
            b'\x01' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Server
                //@         implies holds_at(input@, n0 as int, value->Server_0.encoded())
                //@             && fields1(value->Server_0) == value->Server_0.encoded() by {
                //@         lemma_fields1(value->Server_0);
                //@     }
                //@ }
                let (got_p0, next) = ServerSource::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((InputSource::Server(got_p0), next))
            }
            _ => Err(InputError::Malformed {
                reading: "an input's source",
            }),
        }
    }
}

impl Canonical for ServerSource {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         ServerSource::Principal => seq![0u8],
    //@         ServerSource::ActingFor => seq![1u8],
    //@         ServerSource::CommitTime => seq![2u8],
    //@         ServerSource::Spec(p0) => seq![3u8] + fields1(p0),
    //@         ServerSource::StoredBytes => seq![4u8],
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         ServerSource::Principal => true,
    //@         ServerSource::ActingFor => true,
    //@         ServerSource::CommitTime => true,
    //@         ServerSource::Spec(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         ServerSource::StoredBytes => true,
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (ServerSource::Principal, ServerSource::Principal) => true,
    //@         (ServerSource::ActingFor, ServerSource::ActingFor) => true,
    //@         (ServerSource::CommitTime, ServerSource::CommitTime) => true,
    //@         (ServerSource::Spec(p0), ServerSource::Spec(p0_b)) => p0.same_as(&p0_b),
    //@         (ServerSource::StoredBytes, ServerSource::StoredBytes) => true,
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            ServerSource::Principal => {
                out.push(b'\x00');
            }
            ServerSource::ActingFor => {
                out.push(b'\x01');
            }
            ServerSource::CommitTime => {
                out.push(b'\x02');
            }
            ServerSource::Spec(p0) => {
                out.push(b'\x03');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            ServerSource::StoredBytes => {
                out.push(b'\x04');
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => Ok((ServerSource::Principal, n0)),
            b'\x01' => Ok((ServerSource::ActingFor, n0)),
            b'\x02' => Ok((ServerSource::CommitTime, n0)),
            b'\x03' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Spec
                //@         implies holds_at(input@, n0 as int, value->Spec_0.encoded())
                //@             && fields1(value->Spec_0) == value->Spec_0.encoded() by {
                //@         lemma_fields1(value->Spec_0);
                //@     }
                //@ }
                let (got_p0, next) = Value::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((ServerSource::Spec(got_p0), next))
            }
            b'\x04' => Ok((ServerSource::StoredBytes, n0)),
            _ => Err(InputError::Malformed {
                reading: "a server-derived source",
            }),
        }
    }
}

impl Canonical for Sources {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         Sources::Absent => seq![0u8],
    //@         Sources::Statuses(p0) => seq![1u8] + fields1(p0),
    //@         Sources::Opening(p0) => seq![2u8] + fields1(p0),
    //@         Sources::Imported => seq![3u8],
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         Sources::Absent => true,
    //@         Sources::Statuses(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         Sources::Opening(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         Sources::Imported => true,
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (Sources::Absent, Sources::Absent) => true,
    //@         (Sources::Statuses(p0), Sources::Statuses(p0_b)) => p0.same_as(&p0_b),
    //@         (Sources::Opening(p0), Sources::Opening(p0_b)) => p0.same_as(&p0_b),
    //@         (Sources::Imported, Sources::Imported) => true,
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            Sources::Absent => {
                out.push(b'\x00');
            }
            Sources::Statuses(p0) => {
                out.push(b'\x01');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            Sources::Opening(p0) => {
                out.push(b'\x02');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            Sources::Imported => {
                out.push(b'\x03');
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => Ok((Sources::Absent, n0)),
            b'\x01' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Statuses
                //@         implies holds_at(input@, n0 as int, value->Statuses_0.encoded())
                //@             && fields1(value->Statuses_0) == value->Statuses_0.encoded() by {
                //@         lemma_fields1(value->Statuses_0);
                //@     }
                //@ }
                let (got_p0, next) = Vec::<Name>::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((Sources::Statuses(got_p0), next))
            }
            b'\x02' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Opening
                //@         implies holds_at(input@, n0 as int, value->Opening_0.encoded())
                //@             && fields1(value->Opening_0) == value->Opening_0.encoded() by {
                //@         lemma_fields1(value->Opening_0);
                //@     }
                //@ }
                let (got_p0, next) = Vec::<Name>::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((Sources::Opening(got_p0), next))
            }
            b'\x03' => Ok((Sources::Imported, n0)),
            _ => Err(InputError::Malformed {
                reading: "an action's sources",
            }),
        }
    }
}

impl Canonical for Target {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         Target::This => seq![0u8],
    //@         Target::Child { record, id } => seq![1u8] + fields2(record, id),
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         Target::This => true,
    //@         Target::Child { record, id } => levels > 1 && record.is_value((levels - 2) as nat) && id.is_value((levels - 2) as nat),
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (Target::This, Target::This) => true,
    //@         (Target::Child { record, id }, Target::Child { record: record_b, id: id_b }) => record.same_as(&record_b) && id.same_as(&id_b),
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            Target::This => {
                out.push(b'\x00');
            }
            Target::Child { record, id } => {
                out.push(b'\x01');
                write2(record, id, out, below.child())?;
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => Ok((Target::This, n0)),
            b'\x01' => {
                let ((got_record, got_id), next) = read2::<Name, Expr>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    Target::Child {
                        record: got_record,
                        id: got_id,
                    },
                    next,
                ))
            }
            _ => Err(InputError::Malformed {
                reading: "an effect's target",
            }),
        }
    }
}

impl Canonical for Effect {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         Effect::Set { on, field, value } => seq![0u8] + fields3(on, field, value),
    //@         Effect::Spawn { record, id, fields } => seq![1u8] + fields3(record, id, fields),
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         Effect::Set { on, field, value } => levels > 1 && on.is_value((levels - 2) as nat) && field.is_value((levels - 2) as nat) && value.is_value((levels - 2) as nat),
    //@         Effect::Spawn { record, id, fields } => levels > 1 && record.is_value((levels - 2) as nat) && id.is_value((levels - 2) as nat) && fields.is_value((levels - 2) as nat),
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (Effect::Set { on, field, value }, Effect::Set { on: on_b, field: field_b, value: value_b }) => on.same_as(&on_b) && field.same_as(&field_b) && value.same_as(&value_b),
    //@         (Effect::Spawn { record, id, fields }, Effect::Spawn { record: record_b, id: id_b, fields: fields_b }) => record.same_as(&record_b) && id.same_as(&id_b) && fields.same_as(&fields_b),
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            Effect::Set { on, field, value } => {
                out.push(b'\x00');
                write3(on, field, value, out, below.child())?;
            }
            Effect::Spawn { record, id, fields } => {
                out.push(b'\x01');
                write3(record, id, fields, out, below.child())?;
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => {
                let ((got_on, got_field, got_value), next) = read3::<Target, Name, Expr>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    Effect::Set {
                        on: got_on,
                        field: got_field,
                        value: got_value,
                    },
                    next,
                ))
            }
            b'\x01' => {
                let ((got_record, got_id, got_fields), next) =
                    read3::<Name, Expr, SortedMap<Name, Expr>>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    Effect::Spawn {
                        record: got_record,
                        id: got_id,
                        fields: got_fields,
                    },
                    next,
                ))
            }
            _ => Err(InputError::Malformed { reading: "an effect" }),
        }
    }
}

impl Canonical for FollowOn {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         FollowOn::Intent { action, on, input } => seq![0u8] + fields3(action, on, input),
    //@         FollowOn::Message { record, action, to, input, paths } => seq![1u8] + fields5(record, action, to, input, paths),
    //@         FollowOn::ToOtherApp(p0) => seq![2u8] + fields1(p0),
    //@         FollowOn::ArmTimer { timer, input } => seq![3u8] + fields2(timer, input),
    //@         FollowOn::CancelTimer { timer } => seq![4u8] + fields1(timer),
    //@         FollowOn::OutsideCall { destination, request, paths } => seq![5u8] + fields3(destination, request, paths),
    //@         FollowOn::ModuleCall { module, input, paths } => seq![6u8] + fields3(module, input, paths),
    //@         FollowOn::Grant(p0) => seq![7u8] + fields1(p0),
    //@         FollowOn::Make { record, id, action, input, paths, if_missing } => seq![8u8] + fields3(record, id, action) + fields3(input, paths, if_missing),
    //@         FollowOn::WhenLeft { statuses } => seq![9u8] + fields1(statuses),
    //@         FollowOn::WhenHolds { of, variant } => seq![10u8] + fields2(of, variant),
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         FollowOn::Intent { action, on, input } => levels > 1 && action.is_value((levels - 2) as nat) && on.is_value((levels - 2) as nat) && input.is_value((levels - 2) as nat),
    //@         FollowOn::Message { record, action, to, input, paths } => levels > 1 && record.is_value((levels - 2) as nat) && action.is_value((levels - 2) as nat) && to.is_value((levels - 2) as nat) && input.is_value((levels - 2) as nat) && paths.is_value((levels - 2) as nat),
    //@         FollowOn::ToOtherApp(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         FollowOn::ArmTimer { timer, input } => levels > 1 && timer.is_value((levels - 2) as nat) && input.is_value((levels - 2) as nat),
    //@         FollowOn::CancelTimer { timer } => levels > 0 && timer.is_value((levels - 1) as nat),
    //@         FollowOn::OutsideCall { destination, request, paths } => levels > 1 && destination.is_value((levels - 2) as nat) && request.is_value((levels - 2) as nat) && paths.is_value((levels - 2) as nat),
    //@         FollowOn::ModuleCall { module, input, paths } => levels > 1 && module.is_value((levels - 2) as nat) && input.is_value((levels - 2) as nat) && paths.is_value((levels - 2) as nat),
    //@         FollowOn::Grant(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         FollowOn::Make { record, id, action, input, paths, if_missing } => levels > 1 && record.is_value((levels - 2) as nat) && id.is_value((levels - 2) as nat) && action.is_value((levels - 2) as nat) && input.is_value((levels - 2) as nat) && paths.is_value((levels - 2) as nat) && if_missing.is_value((levels - 2) as nat),
    //@         FollowOn::WhenLeft { statuses } => levels > 0 && statuses.is_value((levels - 1) as nat),
    //@         FollowOn::WhenHolds { of, variant } => levels > 1 && of.is_value((levels - 2) as nat) && variant.is_value((levels - 2) as nat),
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (FollowOn::Intent { action, on, input }, FollowOn::Intent { action: action_b, on: on_b, input: input_b }) => action.same_as(&action_b) && on.same_as(&on_b) && input.same_as(&input_b),
    //@         (FollowOn::Message { record, action, to, input, paths }, FollowOn::Message { record: record_b, action: action_b, to: to_b, input: input_b, paths: paths_b }) => record.same_as(&record_b) && action.same_as(&action_b) && to.same_as(&to_b) && input.same_as(&input_b) && paths.same_as(&paths_b),
    //@         (FollowOn::ToOtherApp(p0), FollowOn::ToOtherApp(p0_b)) => p0.same_as(&p0_b),
    //@         (FollowOn::ArmTimer { timer, input }, FollowOn::ArmTimer { timer: timer_b, input: input_b }) => timer.same_as(&timer_b) && input.same_as(&input_b),
    //@         (FollowOn::CancelTimer { timer }, FollowOn::CancelTimer { timer: timer_b }) => timer.same_as(&timer_b),
    //@         (FollowOn::OutsideCall { destination, request, paths }, FollowOn::OutsideCall { destination: destination_b, request: request_b, paths: paths_b }) => destination.same_as(&destination_b) && request.same_as(&request_b) && paths.same_as(&paths_b),
    //@         (FollowOn::ModuleCall { module, input, paths }, FollowOn::ModuleCall { module: module_b, input: input_b, paths: paths_b }) => module.same_as(&module_b) && input.same_as(&input_b) && paths.same_as(&paths_b),
    //@         (FollowOn::Grant(p0), FollowOn::Grant(p0_b)) => p0.same_as(&p0_b),
    //@         (FollowOn::Make { record, id, action, input, paths, if_missing }, FollowOn::Make { record: record_b, id: id_b, action: action_b, input: input_b, paths: paths_b, if_missing: if_missing_b }) => record.same_as(&record_b) && id.same_as(&id_b) && action.same_as(&action_b) && input.same_as(&input_b) && paths.same_as(&paths_b) && if_missing.same_as(&if_missing_b),
    //@         (FollowOn::WhenLeft { statuses }, FollowOn::WhenLeft { statuses: statuses_b }) => statuses.same_as(&statuses_b),
    //@         (FollowOn::WhenHolds { of, variant }, FollowOn::WhenHolds { of: of_b, variant: variant_b }) => of.same_as(&of_b) && variant.same_as(&variant_b),
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            FollowOn::Intent { action, on, input } => {
                out.push(b'\x00');
                write3(action, on, input, out, below.child())?;
            }
            FollowOn::Message {
                record,
                action,
                to,
                input,
                paths,
            } => {
                out.push(b'\x01');
                write5(record, action, to, input, paths, out, below.child())?;
            }
            FollowOn::ToOtherApp(p0) => {
                out.push(b'\x02');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            FollowOn::ArmTimer { timer, input } => {
                out.push(b'\x03');
                write2(timer, input, out, below.child())?;
            }
            FollowOn::CancelTimer { timer } => {
                out.push(b'\x04');
                //@ proof { lemma_fields1(*timer); }
                timer.encode(out, below.child())?;
            }
            FollowOn::OutsideCall {
                destination,
                request,
                paths,
            } => {
                out.push(b'\x05');
                write3(destination, request, paths, out, below.child())?;
            }
            FollowOn::ModuleCall { module, input, paths } => {
                out.push(b'\x06');
                write3(module, input, paths, out, below.child())?;
            }
            FollowOn::Grant(p0) => {
                out.push(b'\x07');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            FollowOn::Make {
                record,
                id,
                action,
                input,
                paths,
                if_missing,
            } => {
                out.push(b'\x08');
                write3(record, id, action, out, below.child())?;
                write3(input, paths, if_missing, out, below.child())?;
            }
            FollowOn::WhenLeft { statuses } => {
                out.push(b'\x09');
                //@ proof { lemma_fields1(*statuses); }
                statuses.encode(out, below.child())?;
            }
            FollowOn::WhenHolds { of, variant } => {
                out.push(b'\x0a');
                write2(of, variant, out, below.child())?;
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => {
                let ((got_action, got_on, got_input), next) =
                    read3::<Name, Target, SortedMap<Name, Expr>>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    FollowOn::Intent {
                        action: got_action,
                        on: got_on,
                        input: got_input,
                    },
                    next,
                ))
            }
            b'\x01' => {
                let ((got_record, got_action, got_to, got_input, got_paths), next) =
                    read5::<Name, Name, Expr, SortedMap<Name, Expr>, OutcomePaths>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    FollowOn::Message {
                        record: got_record,
                        action: got_action,
                        to: got_to,
                        input: got_input,
                        paths: got_paths,
                    },
                    next,
                ))
            }
            b'\x02' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is ToOtherApp
                //@         implies holds_at(input@, n0 as int, value->ToOtherApp_0.encoded())
                //@             && fields1(value->ToOtherApp_0) == value->ToOtherApp_0.encoded() by {
                //@         lemma_fields1(value->ToOtherApp_0);
                //@     }
                //@ }
                let (got_p0, next) = AppMessage::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((FollowOn::ToOtherApp(got_p0), next))
            }
            b'\x03' => {
                let ((got_timer, got_input), next) = read2::<Name, SortedMap<Name, Expr>>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    FollowOn::ArmTimer {
                        timer: got_timer,
                        input: got_input,
                    },
                    next,
                ))
            }
            b'\x04' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is CancelTimer
                //@         implies holds_at(input@, n0 as int, value->CancelTimer_timer.encoded())
                //@             && fields1(value->CancelTimer_timer) == value->CancelTimer_timer.encoded() by {
                //@         lemma_fields1(value->CancelTimer_timer);
                //@     }
                //@ }
                let (got_timer, next) = Name::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_timer); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((FollowOn::CancelTimer { timer: got_timer }, next))
            }
            b'\x05' => {
                let ((got_destination, got_request, got_paths), next) =
                    read3::<Name, Expr, OutcomePaths>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    FollowOn::OutsideCall {
                        destination: got_destination,
                        request: got_request,
                        paths: got_paths,
                    },
                    next,
                ))
            }
            b'\x06' => {
                let ((got_module, got_input, got_paths), next) =
                    read3::<Name, Expr, ModulePaths>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    FollowOn::ModuleCall {
                        module: got_module,
                        input: got_input,
                        paths: got_paths,
                    },
                    next,
                ))
            }
            b'\x07' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Grant
                //@         implies holds_at(input@, n0 as int, value->Grant_0.encoded())
                //@             && fields1(value->Grant_0) == value->Grant_0.encoded() by {
                //@         lemma_fields1(value->Grant_0);
                //@     }
                //@ }
                let (got_p0, next) = <Box<GrantChange>>::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((FollowOn::Grant(got_p0), next))
            }
            b'\x08' => {
                let ((got_record, got_id, got_action), n1) =
                    read3::<Name, Option<Expr>, Name>(input, n0, below.child())?;
                let ((got_input, got_paths, got_if_missing), next) =
                    read3::<SortedMap<Name, Expr>, OutcomePaths, bool>(input, n1, below.child())?;
                //@ proof {
                //@     lemma_subrange_join(input@, n0 as int, n1 as int, next as int);
                //@     lemma_subrange_join(input@, at as int, n0 as int, next as int);
                //@ }
                Ok((
                    FollowOn::Make {
                        record: got_record,
                        id: got_id,
                        action: got_action,
                        input: got_input,
                        paths: got_paths,
                        if_missing: got_if_missing,
                    },
                    next,
                ))
            }
            b'\x09' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is WhenLeft
                //@         implies holds_at(input@, n0 as int, value->WhenLeft_statuses.encoded())
                //@             && fields1(value->WhenLeft_statuses) == value->WhenLeft_statuses.encoded() by {
                //@         lemma_fields1(value->WhenLeft_statuses);
                //@     }
                //@ }
                let (got_statuses, next) = <Vec<Name>>::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_statuses); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((FollowOn::WhenLeft { statuses: got_statuses }, next))
            }
            b'\x0a' => {
                let ((got_of, got_variant), next) = read2::<Expr, Name>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    FollowOn::WhenHolds {
                        of: got_of,
                        variant: got_variant,
                    },
                    next,
                ))
            }
            _ => Err(InputError::Malformed { reading: "a follow-on" }),
        }
    }
}

impl Canonical for RuleForm {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         RuleForm::SingleRecord { record, holds } => seq![0u8] + fields2(record, holds),
    //@         RuleForm::CrossRecord { holds } => seq![1u8] + fields1(holds),
    //@         RuleForm::Liveness { when, leads_to } => seq![2u8] + fields2(when, leads_to),
    //@         RuleForm::Step { record, holds } => seq![3u8] + fields2(record, holds),
    //@         RuleForm::Policy { who, what, decides } => seq![4u8] + fields3(who, what, decides),
    //@         RuleForm::RecordLiveness { record, when, leads_to } => seq![5u8] + fields3(record, when, leads_to),
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         RuleForm::SingleRecord { record, holds } => levels > 1 && record.is_value((levels - 2) as nat) && holds.is_value((levels - 2) as nat),
    //@         RuleForm::CrossRecord { holds } => levels > 0 && holds.is_value((levels - 1) as nat),
    //@         RuleForm::Liveness { when, leads_to } => levels > 1 && when.is_value((levels - 2) as nat) && leads_to.is_value((levels - 2) as nat),
    //@         RuleForm::Step { record, holds } => levels > 1 && record.is_value((levels - 2) as nat) && holds.is_value((levels - 2) as nat),
    //@         RuleForm::Policy { who, what, decides } => levels > 1 && who.is_value((levels - 2) as nat) && what.is_value((levels - 2) as nat) && decides.is_value((levels - 2) as nat),
    //@         RuleForm::RecordLiveness { record, when, leads_to } => levels > 1 && record.is_value((levels - 2) as nat) && when.is_value((levels - 2) as nat) && leads_to.is_value((levels - 2) as nat),
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (RuleForm::SingleRecord { record, holds }, RuleForm::SingleRecord { record: record_b, holds: holds_b }) => record.same_as(&record_b) && holds.same_as(&holds_b),
    //@         (RuleForm::CrossRecord { holds }, RuleForm::CrossRecord { holds: holds_b }) => holds.same_as(&holds_b),
    //@         (RuleForm::Liveness { when, leads_to }, RuleForm::Liveness { when: when_b, leads_to: leads_to_b }) => when.same_as(&when_b) && leads_to.same_as(&leads_to_b),
    //@         (RuleForm::Step { record, holds }, RuleForm::Step { record: record_b, holds: holds_b }) => record.same_as(&record_b) && holds.same_as(&holds_b),
    //@         (RuleForm::Policy { who, what, decides }, RuleForm::Policy { who: who_b, what: what_b, decides: decides_b }) => who.same_as(&who_b) && what.same_as(&what_b) && decides.same_as(&decides_b),
    //@         (RuleForm::RecordLiveness { record, when, leads_to }, RuleForm::RecordLiveness { record: record_b, when: when_b, leads_to: leads_to_b }) => record.same_as(&record_b) && when.same_as(&when_b) && leads_to.same_as(&leads_to_b),
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            RuleForm::SingleRecord { record, holds } => {
                out.push(b'\x00');
                write2(record, holds, out, below.child())?;
            }
            RuleForm::CrossRecord { holds } => {
                out.push(b'\x01');
                //@ proof { lemma_fields1(*holds); }
                holds.encode(out, below.child())?;
            }
            RuleForm::Liveness { when, leads_to } => {
                out.push(b'\x02');
                write2(when, leads_to, out, below.child())?;
            }
            RuleForm::Step { record, holds } => {
                out.push(b'\x03');
                write2(record, holds, out, below.child())?;
            }
            RuleForm::Policy { who, what, decides } => {
                out.push(b'\x04');
                write3(who, what, decides, out, below.child())?;
            }
            RuleForm::RecordLiveness { record, when, leads_to } => {
                out.push(b'\x05');
                write3(record, when, leads_to, out, below.child())?;
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => {
                let ((got_record, got_holds), next) = read2::<Name, Expr>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    RuleForm::SingleRecord {
                        record: got_record,
                        holds: got_holds,
                    },
                    next,
                ))
            }
            b'\x01' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is CrossRecord
                //@         implies holds_at(input@, n0 as int, value->CrossRecord_holds.encoded())
                //@             && fields1(value->CrossRecord_holds) == value->CrossRecord_holds.encoded() by {
                //@         lemma_fields1(value->CrossRecord_holds);
                //@     }
                //@ }
                let (got_holds, next) = Expr::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_holds); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((RuleForm::CrossRecord { holds: got_holds }, next))
            }
            b'\x02' => {
                let ((got_when, got_leads_to), next) = read2::<Expr, Expr>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    RuleForm::Liveness {
                        when: got_when,
                        leads_to: got_leads_to,
                    },
                    next,
                ))
            }
            b'\x03' => {
                let ((got_record, got_holds), next) = read2::<Name, Expr>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    RuleForm::Step {
                        record: got_record,
                        holds: got_holds,
                    },
                    next,
                ))
            }
            b'\x04' => {
                let ((got_who, got_what, got_decides), next) = read3::<Who, What, Decision>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    RuleForm::Policy {
                        who: got_who,
                        what: got_what,
                        decides: got_decides,
                    },
                    next,
                ))
            }
            b'\x05' => {
                let ((got_record, got_when, got_leads_to), next) = read3::<Name, Expr, Expr>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    RuleForm::RecordLiveness {
                        record: got_record,
                        when: got_when,
                        leads_to: got_leads_to,
                    },
                    next,
                ))
            }
            _ => Err(InputError::Malformed {
                reading: "a rule's form",
            }),
        }
    }
}

impl Canonical for TimerWhen {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         TimerWhen::Wait { after } => seq![0u8] + fields1(after),
    //@         TimerWhen::Cron { schedule, zone } => seq![1u8] + fields2(schedule, zone),
    //@         TimerWhen::WhileIn { status, after } => seq![2u8] + fields2(status, after),
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         TimerWhen::Wait { after } => levels > 0 && after.is_value((levels - 1) as nat),
    //@         TimerWhen::Cron { schedule, zone } => levels > 1 && schedule.is_value((levels - 2) as nat) && zone.is_value((levels - 2) as nat),
    //@         TimerWhen::WhileIn { status, after } => levels > 1 && status.is_value((levels - 2) as nat) && after.is_value((levels - 2) as nat),
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (TimerWhen::Wait { after }, TimerWhen::Wait { after: after_b }) => after.same_as(&after_b),
    //@         (TimerWhen::Cron { schedule, zone }, TimerWhen::Cron { schedule: schedule_b, zone: zone_b }) => schedule.same_as(&schedule_b) && zone.same_as(&zone_b),
    //@         (TimerWhen::WhileIn { status, after }, TimerWhen::WhileIn { status: status_b, after: after_b }) => status.same_as(&status_b) && after.same_as(&after_b),
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            TimerWhen::Wait { after } => {
                out.push(b'\x00');
                //@ proof { lemma_fields1(*after); }
                after.encode(out, below.child())?;
            }
            TimerWhen::Cron { schedule, zone } => {
                out.push(b'\x01');
                write2(schedule, zone, out, below.child())?;
            }
            TimerWhen::WhileIn { status, after } => {
                out.push(b'\x02');
                write2(status, after, out, below.child())?;
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Wait
                //@         implies holds_at(input@, n0 as int, value->Wait_after.encoded())
                //@             && fields1(value->Wait_after) == value->Wait_after.encoded() by {
                //@         lemma_fields1(value->Wait_after);
                //@     }
                //@ }
                let (got_after, next) = Expr::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_after); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((TimerWhen::Wait { after: got_after }, next))
            }
            b'\x01' => {
                let ((got_schedule, got_zone), next) = read2::<Text, Text>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    TimerWhen::Cron {
                        schedule: got_schedule,
                        zone: got_zone,
                    },
                    next,
                ))
            }
            b'\x02' => {
                let ((got_status, got_after), next) = read2::<Name, Expr>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    TimerWhen::WhileIn {
                        status: got_status,
                        after: got_after,
                    },
                    next,
                ))
            }
            _ => Err(InputError::Malformed {
                reading: "a timer's time",
            }),
        }
    }
}

impl Canonical for DoorMark {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         DoorMark::KeepsTextForm { record, field } => seq![0u8] + fields2(record, field),
    //@         DoorMark::ShortLivedReply { of, mark } => seq![1u8] + fields2(of, mark),
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         DoorMark::KeepsTextForm { record, field } => levels > 1 && record.is_value((levels - 2) as nat) && field.is_value((levels - 2) as nat),
    //@         DoorMark::ShortLivedReply { of, mark } => levels > 1 && of.is_value((levels - 2) as nat) && mark.is_value((levels - 2) as nat),
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (DoorMark::KeepsTextForm { record, field }, DoorMark::KeepsTextForm { record: record_b, field: field_b }) => record.same_as(&record_b) && field.same_as(&field_b),
    //@         (DoorMark::ShortLivedReply { of, mark }, DoorMark::ShortLivedReply { of: of_b, mark: mark_b }) => of.same_as(&of_b) && mark.same_as(&mark_b),
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            DoorMark::KeepsTextForm { record, field } => {
                out.push(b'\x00');
                write2(record, field, out, below.child())?;
            }
            DoorMark::ShortLivedReply { of, mark } => {
                out.push(b'\x01');
                write2(of, mark, out, below.child())?;
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => {
                let ((got_record, got_field), next) = read2::<Name, Name>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    DoorMark::KeepsTextForm {
                        record: got_record,
                        field: got_field,
                    },
                    next,
                ))
            }
            b'\x01' => {
                let ((got_of, got_mark), next) = read2::<Name, ShortLived>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    DoorMark::ShortLivedReply {
                        of: got_of,
                        mark: got_mark,
                    },
                    next,
                ))
            }
            _ => Err(InputError::Malformed {
                reading: "a door's mark",
            }),
        }
    }
}

impl Canonical for Door {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         Door::Route(p0) => seq![0u8] + fields1(p0),
    //@         Door::KeyHandle(p0) => seq![1u8] + fields1(p0),
    //@         Door::Destination(p0) => seq![2u8] + fields1(p0),
    //@         Door::Mark(p0) => seq![3u8] + fields1(p0),
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         Door::Route(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         Door::KeyHandle(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         Door::Destination(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         Door::Mark(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (Door::Route(p0), Door::Route(p0_b)) => p0.same_as(&p0_b),
    //@         (Door::KeyHandle(p0), Door::KeyHandle(p0_b)) => p0.same_as(&p0_b),
    //@         (Door::Destination(p0), Door::Destination(p0_b)) => p0.same_as(&p0_b),
    //@         (Door::Mark(p0), Door::Mark(p0_b)) => p0.same_as(&p0_b),
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            Door::Route(p0) => {
                out.push(b'\x00');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            Door::KeyHandle(p0) => {
                out.push(b'\x01');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            Door::Destination(p0) => {
                out.push(b'\x02');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            Door::Mark(p0) => {
                out.push(b'\x03');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Route
                //@         implies holds_at(input@, n0 as int, value->Route_0.encoded())
                //@             && fields1(value->Route_0) == value->Route_0.encoded() by {
                //@         lemma_fields1(value->Route_0);
                //@     }
                //@ }
                let (got_p0, next) = Route::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((Door::Route(got_p0), next))
            }
            b'\x01' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is KeyHandle
                //@         implies holds_at(input@, n0 as int, value->KeyHandle_0.encoded())
                //@             && fields1(value->KeyHandle_0) == value->KeyHandle_0.encoded() by {
                //@         lemma_fields1(value->KeyHandle_0);
                //@     }
                //@ }
                let (got_p0, next) = KeyHandle::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((Door::KeyHandle(got_p0), next))
            }
            b'\x02' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Destination
                //@         implies holds_at(input@, n0 as int, value->Destination_0.encoded())
                //@             && fields1(value->Destination_0) == value->Destination_0.encoded() by {
                //@         lemma_fields1(value->Destination_0);
                //@     }
                //@ }
                let (got_p0, next) = Destination::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((Door::Destination(got_p0), next))
            }
            b'\x03' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Mark
                //@         implies holds_at(input@, n0 as int, value->Mark_0.encoded())
                //@             && fields1(value->Mark_0) == value->Mark_0.encoded() by {
                //@         lemma_fields1(value->Mark_0);
                //@     }
                //@ }
                let (got_p0, next) = DoorMark::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((Door::Mark(got_p0), next))
            }
            _ => Err(InputError::Malformed { reading: "a door" }),
        }
    }
}

impl Canonical for KeyPlace {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         KeyPlace::Header(p0) => seq![0u8] + fields1(p0),
    //@         KeyPlace::QueryParameter(p0) => seq![1u8] + fields1(p0),
    //@         KeyPlace::HeaderOf { destination, header, prefix } => seq![2u8] + fields3(destination, header, prefix),
    //@         KeyPlace::BasicPasswordOf { destination, user } => seq![3u8] + fields2(destination, user),
    //@         KeyPlace::JsonFieldOf { destination, field } => seq![4u8] + fields2(destination, field),
    //@         KeyPlace::FormFieldOf { destination, field } => seq![5u8] + fields2(destination, field),
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         KeyPlace::Header(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         KeyPlace::QueryParameter(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         KeyPlace::HeaderOf { destination, header, prefix } => levels > 1 && destination.is_value((levels - 2) as nat) && header.is_value((levels - 2) as nat) && prefix.is_value((levels - 2) as nat),
    //@         KeyPlace::BasicPasswordOf { destination, user } => levels > 1 && destination.is_value((levels - 2) as nat) && user.is_value((levels - 2) as nat),
    //@         KeyPlace::JsonFieldOf { destination, field } => levels > 1 && destination.is_value((levels - 2) as nat) && field.is_value((levels - 2) as nat),
    //@         KeyPlace::FormFieldOf { destination, field } => levels > 1 && destination.is_value((levels - 2) as nat) && field.is_value((levels - 2) as nat),
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (KeyPlace::Header(p0), KeyPlace::Header(p0_b)) => p0.same_as(&p0_b),
    //@         (KeyPlace::QueryParameter(p0), KeyPlace::QueryParameter(p0_b)) => p0.same_as(&p0_b),
    //@         (KeyPlace::HeaderOf { destination, header, prefix }, KeyPlace::HeaderOf { destination: destination_b, header: header_b, prefix: prefix_b }) => destination.same_as(&destination_b) && header.same_as(&header_b) && prefix.same_as(&prefix_b),
    //@         (KeyPlace::BasicPasswordOf { destination, user }, KeyPlace::BasicPasswordOf { destination: destination_b, user: user_b }) => destination.same_as(&destination_b) && user.same_as(&user_b),
    //@         (KeyPlace::JsonFieldOf { destination, field }, KeyPlace::JsonFieldOf { destination: destination_b, field: field_b }) => destination.same_as(&destination_b) && field.same_as(&field_b),
    //@         (KeyPlace::FormFieldOf { destination, field }, KeyPlace::FormFieldOf { destination: destination_b, field: field_b }) => destination.same_as(&destination_b) && field.same_as(&field_b),
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            KeyPlace::Header(p0) => {
                out.push(b'\x00');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            KeyPlace::QueryParameter(p0) => {
                out.push(b'\x01');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            KeyPlace::HeaderOf {
                destination,
                header,
                prefix,
            } => {
                out.push(b'\x02');
                write3(destination, header, prefix, out, below.child())?;
            }
            KeyPlace::BasicPasswordOf { destination, user } => {
                out.push(b'\x03');
                write2(destination, user, out, below.child())?;
            }
            KeyPlace::JsonFieldOf { destination, field } => {
                out.push(b'\x04');
                write2(destination, field, out, below.child())?;
            }
            KeyPlace::FormFieldOf { destination, field } => {
                out.push(b'\x05');
                write2(destination, field, out, below.child())?;
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Header
                //@         implies holds_at(input@, n0 as int, value->Header_0.encoded())
                //@             && fields1(value->Header_0) == value->Header_0.encoded() by {
                //@         lemma_fields1(value->Header_0);
                //@     }
                //@ }
                let (got_p0, next) = Text::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((KeyPlace::Header(got_p0), next))
            }
            b'\x01' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is QueryParameter
                //@         implies holds_at(input@, n0 as int, value->QueryParameter_0.encoded())
                //@             && fields1(value->QueryParameter_0) == value->QueryParameter_0.encoded() by {
                //@         lemma_fields1(value->QueryParameter_0);
                //@     }
                //@ }
                let (got_p0, next) = Text::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((KeyPlace::QueryParameter(got_p0), next))
            }
            b'\x02' => {
                let ((got_destination, got_header, got_prefix), next) =
                    read3::<Name, Text, Text>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    KeyPlace::HeaderOf {
                        destination: got_destination,
                        header: got_header,
                        prefix: got_prefix,
                    },
                    next,
                ))
            }
            b'\x03' => {
                let ((got_destination, got_user), next) = read2::<Name, Text>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    KeyPlace::BasicPasswordOf {
                        destination: got_destination,
                        user: got_user,
                    },
                    next,
                ))
            }
            b'\x04' => {
                let ((got_destination, got_field), next) = read2::<Name, Text>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    KeyPlace::JsonFieldOf {
                        destination: got_destination,
                        field: got_field,
                    },
                    next,
                ))
            }
            b'\x05' => {
                let ((got_destination, got_field), next) = read2::<Name, Text>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    KeyPlace::FormFieldOf {
                        destination: got_destination,
                        field: got_field,
                    },
                    next,
                ))
            }
            _ => Err(InputError::Malformed {
                reading: "a key's place",
            }),
        }
    }
}

impl Canonical for Reach {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         Reach::Endpoint(p0) => seq![0u8] + fields1(p0),
    //@         Reach::ConnectionService { service, tool } => seq![1u8] + fields2(service, tool),
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         Reach::Endpoint(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         Reach::ConnectionService { service, tool } => levels > 1 && service.is_value((levels - 2) as nat) && tool.is_value((levels - 2) as nat),
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (Reach::Endpoint(p0), Reach::Endpoint(p0_b)) => p0.same_as(&p0_b),
    //@         (Reach::ConnectionService { service, tool }, Reach::ConnectionService { service: service_b, tool: tool_b }) => service.same_as(&service_b) && tool.same_as(&tool_b),
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            Reach::Endpoint(p0) => {
                out.push(b'\x00');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            Reach::ConnectionService { service, tool } => {
                out.push(b'\x01');
                write2(service, tool, out, below.child())?;
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Endpoint
                //@         implies holds_at(input@, n0 as int, value->Endpoint_0.encoded())
                //@             && fields1(value->Endpoint_0) == value->Endpoint_0.encoded() by {
                //@         lemma_fields1(value->Endpoint_0);
                //@     }
                //@ }
                let (got_p0, next) = Endpoint::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((Reach::Endpoint(got_p0), next))
            }
            b'\x01' => {
                let ((got_service, got_tool), next) = read2::<Name, Name>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    Reach::ConnectionService {
                        service: got_service,
                        tool: got_tool,
                    },
                    next,
                ))
            }
            _ => Err(InputError::Malformed {
                reading: "a destination's reach",
            }),
        }
    }
}

impl Canonical for ModuleForm {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         ModuleForm::Pure => seq![0u8],
    //@         ModuleForm::Calling { destinations } => seq![1u8] + fields1(destinations),
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         ModuleForm::Pure => true,
    //@         ModuleForm::Calling { destinations } => levels > 0 && destinations.is_value((levels - 1) as nat),
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (ModuleForm::Pure, ModuleForm::Pure) => true,
    //@         (ModuleForm::Calling { destinations }, ModuleForm::Calling { destinations: destinations_b }) => destinations.same_as(&destinations_b),
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            ModuleForm::Pure => {
                out.push(b'\x00');
            }
            ModuleForm::Calling { destinations } => {
                out.push(b'\x01');
                //@ proof { lemma_fields1(*destinations); }
                destinations.encode(out, below.child())?;
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => Ok((ModuleForm::Pure, n0)),
            b'\x01' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Calling
                //@         implies holds_at(input@, n0 as int, value->Calling_destinations.encoded())
                //@             && fields1(value->Calling_destinations) == value->Calling_destinations.encoded() by {
                //@         lemma_fields1(value->Calling_destinations);
                //@     }
                //@ }
                let (got_destinations, next) = Vec::<Name>::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_destinations); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    ModuleForm::Calling {
                        destinations: got_destinations,
                    },
                    next,
                ))
            }
            _ => Err(InputError::Malformed {
                reading: "a module's form",
            }),
        }
    }
}

impl Canonical for Who {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         Who::Caller(p0) => seq![0u8] + fields1(p0),
    //@         Who::Group(p0) => seq![1u8] + fields1(p0),
    //@         Who::Role(p0) => seq![2u8] + fields1(p0),
    //@         Who::ImportedApp(p0) => seq![3u8] + fields1(p0),
    //@         Who::Owners => seq![4u8],
    //@         Who::AgentOfKind(p0) => seq![5u8] + fields1(p0),
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         Who::Caller(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         Who::Group(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         Who::Role(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         Who::ImportedApp(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         Who::Owners => true,
    //@         Who::AgentOfKind(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (Who::Caller(p0), Who::Caller(p0_b)) => p0.same_as(&p0_b),
    //@         (Who::Group(p0), Who::Group(p0_b)) => p0.same_as(&p0_b),
    //@         (Who::Role(p0), Who::Role(p0_b)) => p0.same_as(&p0_b),
    //@         (Who::ImportedApp(p0), Who::ImportedApp(p0_b)) => p0.same_as(&p0_b),
    //@         (Who::Owners, Who::Owners) => true,
    //@         (Who::AgentOfKind(p0), Who::AgentOfKind(p0_b)) => p0.same_as(&p0_b),
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            Who::Caller(p0) => {
                out.push(b'\x00');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            Who::Group(p0) => {
                out.push(b'\x01');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            Who::Role(p0) => {
                out.push(b'\x02');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            Who::ImportedApp(p0) => {
                out.push(b'\x03');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            Who::Owners => {
                out.push(b'\x04');
            }
            Who::AgentOfKind(p0) => {
                out.push(b'\x05');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Caller
                //@         implies holds_at(input@, n0 as int, value->Caller_0.encoded())
                //@             && fields1(value->Caller_0) == value->Caller_0.encoded() by {
                //@         lemma_fields1(value->Caller_0);
                //@     }
                //@ }
                let (got_p0, next) = CallerKind::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((Who::Caller(got_p0), next))
            }
            b'\x01' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Group
                //@         implies holds_at(input@, n0 as int, value->Group_0.encoded())
                //@             && fields1(value->Group_0) == value->Group_0.encoded() by {
                //@         lemma_fields1(value->Group_0);
                //@     }
                //@ }
                let (got_p0, next) = GroupRef::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((Who::Group(got_p0), next))
            }
            b'\x02' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Role
                //@         implies holds_at(input@, n0 as int, value->Role_0.encoded())
                //@             && fields1(value->Role_0) == value->Role_0.encoded() by {
                //@         lemma_fields1(value->Role_0);
                //@     }
                //@ }
                let (got_p0, next) = RoleRef::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((Who::Role(got_p0), next))
            }
            b'\x03' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is ImportedApp
                //@         implies holds_at(input@, n0 as int, value->ImportedApp_0.encoded())
                //@             && fields1(value->ImportedApp_0) == value->ImportedApp_0.encoded() by {
                //@         lemma_fields1(value->ImportedApp_0);
                //@     }
                //@ }
                let (got_p0, next) = Name::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((Who::ImportedApp(got_p0), next))
            }
            b'\x04' => Ok((Who::Owners, n0)),
            b'\x05' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is AgentOfKind
                //@         implies holds_at(input@, n0 as int, value->AgentOfKind_0.encoded())
                //@             && fields1(value->AgentOfKind_0) == value->AgentOfKind_0.encoded() by {
                //@         lemma_fields1(value->AgentOfKind_0);
                //@     }
                //@ }
                let (got_p0, next) = Name::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((Who::AgentOfKind(got_p0), next))
            }
            _ => Err(InputError::Malformed {
                reading: "a statement's subject",
            }),
        }
    }
}

impl Canonical for What {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         What::Moves { record, actions } => seq![0u8] + fields2(record, actions),
    //@         What::Reads { record, fields } => seq![1u8] + fields2(record, fields),
    //@         What::ReadsOfApp(p0) => seq![2u8] + fields1(p0),
    //@         What::ChangesOfApp(p0) => seq![3u8] + fields1(p0),
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         What::Moves { record, actions } => levels > 1 && record.is_value((levels - 2) as nat) && actions.is_value((levels - 2) as nat),
    //@         What::Reads { record, fields } => levels > 1 && record.is_value((levels - 2) as nat) && fields.is_value((levels - 2) as nat),
    //@         What::ReadsOfApp(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         What::ChangesOfApp(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (What::Moves { record, actions }, What::Moves { record: record_b, actions: actions_b }) => record.same_as(&record_b) && actions.same_as(&actions_b),
    //@         (What::Reads { record, fields }, What::Reads { record: record_b, fields: fields_b }) => record.same_as(&record_b) && fields.same_as(&fields_b),
    //@         (What::ReadsOfApp(p0), What::ReadsOfApp(p0_b)) => p0.same_as(&p0_b),
    //@         (What::ChangesOfApp(p0), What::ChangesOfApp(p0_b)) => p0.same_as(&p0_b),
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            What::Moves { record, actions } => {
                out.push(b'\x00');
                write2(record, actions, out, below.child())?;
            }
            What::Reads { record, fields } => {
                out.push(b'\x01');
                write2(record, fields, out, below.child())?;
            }
            What::ReadsOfApp(p0) => {
                out.push(b'\x02');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            What::ChangesOfApp(p0) => {
                out.push(b'\x03');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => {
                let ((got_record, got_actions), next) = read2::<RecordRef, Vec<ActionRef>>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    What::Moves {
                        record: got_record,
                        actions: got_actions,
                    },
                    next,
                ))
            }
            b'\x01' => {
                let ((got_record, got_fields), next) = read2::<RecordRef, ReadFields>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    What::Reads {
                        record: got_record,
                        fields: got_fields,
                    },
                    next,
                ))
            }
            b'\x02' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is ReadsOfApp
                //@         implies holds_at(input@, n0 as int, value->ReadsOfApp_0.encoded())
                //@             && fields1(value->ReadsOfApp_0) == value->ReadsOfApp_0.encoded() by {
                //@         lemma_fields1(value->ReadsOfApp_0);
                //@     }
                //@ }
                let (got_p0, next) = AppPart::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((What::ReadsOfApp(got_p0), next))
            }
            b'\x03' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is ChangesOfApp
                //@         implies holds_at(input@, n0 as int, value->ChangesOfApp_0.encoded())
                //@             && fields1(value->ChangesOfApp_0) == value->ChangesOfApp_0.encoded() by {
                //@         lemma_fields1(value->ChangesOfApp_0);
                //@     }
                //@ }
                let (got_p0, next) = AppChange::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((What::ChangesOfApp(got_p0), next))
            }
            _ => Err(InputError::Malformed {
                reading: "a statement's object",
            }),
        }
    }
}

impl Canonical for ReadFields {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         ReadFields::All => seq![0u8],
    //@         ReadFields::Only(p0) => seq![1u8] + fields1(p0),
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         ReadFields::All => true,
    //@         ReadFields::Only(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (ReadFields::All, ReadFields::All) => true,
    //@         (ReadFields::Only(p0), ReadFields::Only(p0_b)) => p0.same_as(&p0_b),
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            ReadFields::All => {
                out.push(b'\x00');
            }
            ReadFields::Only(p0) => {
                out.push(b'\x01');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => Ok((ReadFields::All, n0)),
            b'\x01' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Only
                //@         implies holds_at(input@, n0 as int, value->Only_0.encoded())
                //@             && fields1(value->Only_0) == value->Only_0.encoded() by {
                //@         lemma_fields1(value->Only_0);
                //@     }
                //@ }
                let (got_p0, next) = Vec::<Name>::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((ReadFields::Only(got_p0), next))
            }
            _ => Err(InputError::Malformed {
                reading: "a read's fields",
            }),
        }
    }
}

impl Canonical for Grantable {
    //@ open spec fn encoded(&self) -> Seq<u8> {
    //@     match *self {
    //@         Grantable::Group(p0) => seq![0u8] + fields1(p0),
    //@         Grantable::Role(p0) => seq![1u8] + fields1(p0),
    //@         Grantable::ConsequenceClass(p0) => seq![2u8] + fields1(p0),
    //@         Grantable::KeyUse { module, destination } => seq![3u8] + fields2(module, destination),
    //@         Grantable::Ownership => seq![4u8],
    //@         Grantable::Approver => seq![5u8],
    //@     }
    //@ }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && match *self {
    //@         Grantable::Group(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         Grantable::Role(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         Grantable::ConsequenceClass(p0) => levels > 0 && p0.is_value((levels - 1) as nat),
    //@         Grantable::KeyUse { module, destination } => levels > 1 && module.is_value((levels - 2) as nat) && destination.is_value((levels - 2) as nat),
    //@         Grantable::Ownership => true,
    //@         Grantable::Approver => true,
    //@     }
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     match (*self, *other) {
    //@         (Grantable::Group(p0), Grantable::Group(p0_b)) => p0.same_as(&p0_b),
    //@         (Grantable::Role(p0), Grantable::Role(p0_b)) => p0.same_as(&p0_b),
    //@         (Grantable::ConsequenceClass(p0), Grantable::ConsequenceClass(p0_b)) => p0.same_as(&p0_b),
    //@         (Grantable::KeyUse { module, destination }, Grantable::KeyUse { module: module_b, destination: destination_b }) => module.same_as(&module_b) && destination.same_as(&destination_b),
    //@         (Grantable::Ownership, Grantable::Ownership) => true,
    //@         (Grantable::Approver, Grantable::Approver) => true,
    //@         _ => false,
    //@     }
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        match self {
            Grantable::Group(p0) => {
                out.push(b'\x00');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            Grantable::Role(p0) => {
                out.push(b'\x01');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            Grantable::ConsequenceClass(p0) => {
                out.push(b'\x02');
                //@ proof { lemma_fields1(*p0); }
                p0.encode(out, below.child())?;
            }
            Grantable::KeyUse { module, destination } => {
                out.push(b'\x03');
                write2(module, destination, out, below.child())?;
            }
            Grantable::Ownership => {
                out.push(b'\x04');
            }
            Grantable::Approver => {
                out.push(b'\x05');
            }
        }
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ broadcast use lemma_holds_at_both, lemma_holds_at_tag;
        let below = spent(depth.deeper())?;
        let (tag, n0) = read_byte(input, at)?;
        //@ proof { lemma_byte_form(input@, at as int); }
        match tag {
            b'\x00' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Group
                //@         implies holds_at(input@, n0 as int, value->Group_0.encoded())
                //@             && fields1(value->Group_0) == value->Group_0.encoded() by {
                //@         lemma_fields1(value->Group_0);
                //@     }
                //@ }
                let (got_p0, next) = GroupRef::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((Grantable::Group(got_p0), next))
            }
            b'\x01' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is Role
                //@         implies holds_at(input@, n0 as int, value->Role_0.encoded())
                //@             && fields1(value->Role_0) == value->Role_0.encoded() by {
                //@         lemma_fields1(value->Role_0);
                //@     }
                //@ }
                let (got_p0, next) = RoleRef::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((Grantable::Role(got_p0), next))
            }
            b'\x02' => {
                //@ proof {
                //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded()) && value is ConsequenceClass
                //@         implies holds_at(input@, n0 as int, value->ConsequenceClass_0.encoded())
                //@             && fields1(value->ConsequenceClass_0) == value->ConsequenceClass_0.encoded() by {
                //@         lemma_fields1(value->ConsequenceClass_0);
                //@     }
                //@ }
                let (got_p0, next) = Name::decode(input, n0, below.child())?;
                //@ proof { lemma_fields1(got_p0); lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((Grantable::ConsequenceClass(got_p0), next))
            }
            b'\x03' => {
                let ((got_module, got_destination), next) = read2::<Name, Name>(input, n0, below.child())?;
                //@ proof { lemma_subrange_join(input@, at as int, n0 as int, next as int); }
                Ok((
                    Grantable::KeyUse {
                        module: got_module,
                        destination: got_destination,
                    },
                    next,
                ))
            }
            b'\x04' => Ok((Grantable::Ownership, n0)),
            b'\x05' => Ok((Grantable::Approver, n0)),
            _ => Err(InputError::Malformed { reading: "a grant" }),
        }
    }
}

/// Every enum whose one form is one tag byte has it through the one encoder (`encode_tag`, `decode_tag`).
impl<T: FromTag> Canonical for T {
    //@ open spec fn encoded(&self) -> Seq<u8> { seq![self.tag_of()] }
    //@ open spec fn is_value(&self, levels: nat) -> bool { true }
    //@ open spec fn same_as(&self, other: &Self) -> bool { *self == *other }

    fn encode(&self, out: &mut Vec<u8>, _depth: DepthLeft) -> Result<(), InputError> {
        encode_tag(*self, out);
        Ok(())
    }

    fn decode(input: &[u8], at: usize, _depth: DepthLeft) -> Result<(Self, usize), InputError> {
        decode_tag(input, at, T::READING)
    }
}

impl Tag for Context {
    //@ open spec fn tag_of(self) -> u8 { match self { Context::Now => 0u8, Context::Principal => 1u8, Context::ActingFor => 2u8 } }

    fn tag(self) -> u8 {
        match self {
            Self::Now => b'\x00',
            Self::Principal => b'\x01',
            Self::ActingFor => b'\x02',
        }
    }
}

impl FromTag for Context {
    const READING: &'static str = "a context";

    fn of_tag(tag: u8) -> Option<Self> {
        let variants = [Self::Now, Self::Principal, Self::ActingFor];
        variants.as_slice().get(usize::from(tag)).copied()
    }
}

impl Tag for CalendarPart {
    //@ open spec fn tag_of(self) -> u8 { match self { CalendarPart::Year => 0u8, CalendarPart::Month => 1u8, CalendarPart::Day => 2u8, CalendarPart::Hour => 3u8, CalendarPart::Minute => 4u8, CalendarPart::Second => 5u8, CalendarPart::Weekday => 6u8 } }

    fn tag(self) -> u8 {
        match self {
            Self::Year => b'\x00',
            Self::Month => b'\x01',
            Self::Day => b'\x02',
            Self::Hour => b'\x03',
            Self::Minute => b'\x04',
            Self::Second => b'\x05',
            Self::Weekday => b'\x06',
        }
    }
}

impl FromTag for CalendarPart {
    const READING: &'static str = "a calendar part";

    fn of_tag(tag: u8) -> Option<Self> {
        let variants = [
            Self::Year,
            Self::Month,
            Self::Day,
            Self::Hour,
            Self::Minute,
            Self::Second,
            Self::Weekday,
        ];
        variants.as_slice().get(usize::from(tag)).copied()
    }
}

impl Tag for AppPart {
    //@ open spec fn tag_of(self) -> u8 { match self { AppPart::Grants => 0u8, AppPart::EventStream => 1u8, AppPart::PendingWork => 2u8, AppPart::VaultKeys => 3u8, AppPart::Status => 4u8, AppPart::Commits => 5u8 } }

    fn tag(self) -> u8 {
        match self {
            Self::Grants => b'\x00',
            Self::EventStream => b'\x01',
            Self::PendingWork => b'\x02',
            Self::VaultKeys => b'\x03',
            Self::Status => b'\x04',
            Self::Commits => b'\x05',
        }
    }
}

impl FromTag for AppPart {
    const READING: &'static str = "a part of what the kernel keeps for an app";

    fn of_tag(tag: u8) -> Option<Self> {
        let variants = [
            Self::Grants,
            Self::EventStream,
            Self::PendingWork,
            Self::VaultKeys,
            Self::Status,
            Self::Commits,
        ];
        variants.as_slice().get(usize::from(tag)).copied()
    }
}

impl Tag for AppChange {
    //@ open spec fn tag_of(self) -> u8 { match self { AppChange::Propose => 0u8, AppChange::Deploy => 1u8, AppChange::GiveGrant => 2u8, AppChange::TakeGrant => 3u8, AppChange::ReadProposals => 4u8, AppChange::SetApprover => 5u8, AppChange::SetEnvelope => 6u8, AppChange::SetStandingPolicy => 7u8, AppChange::Hold => 8u8, AppChange::Rename => 9u8, AppChange::Delete => 10u8, AppChange::WriteVaultKey => 11u8 } }

    fn tag(self) -> u8 {
        match self {
            Self::Propose => b'\x00',
            Self::Deploy => b'\x01',
            Self::GiveGrant => b'\x02',
            Self::TakeGrant => b'\x03',
            Self::ReadProposals => b'\x04',
            Self::SetApprover => b'\x05',
            Self::SetEnvelope => b'\x06',
            Self::SetStandingPolicy => b'\x07',
            Self::Hold => b'\x08',
            Self::Rename => b'\x09',
            Self::Delete => b'\x0a',
            Self::WriteVaultKey => b'\x0b',
        }
    }
}

impl FromTag for AppChange {
    const READING: &'static str = "a change to an app";

    fn of_tag(tag: u8) -> Option<Self> {
        let variants = [
            Self::Propose,
            Self::Deploy,
            Self::GiveGrant,
            Self::TakeGrant,
            Self::ReadProposals,
            Self::SetApprover,
            Self::SetEnvelope,
            Self::SetStandingPolicy,
            Self::Hold,
            Self::Rename,
            Self::Delete,
            Self::WriteVaultKey,
        ];
        variants.as_slice().get(usize::from(tag)).copied()
    }
}

impl Tag for UnaryOp {
    //@ open spec fn tag_of(self) -> u8 { match self { UnaryOp::Not => 0u8, UnaryOp::Negate => 1u8, UnaryOp::Size => 2u8, UnaryOp::Length => 3u8, UnaryOp::Head => 4u8, UnaryOp::Tail => 5u8, UnaryOp::Keys => 6u8, UnaryOp::PersonOf => 7u8, UnaryOp::ParentOf => 8u8 } }

    fn tag(self) -> u8 {
        match self {
            Self::Not => b'\x00',
            Self::Negate => b'\x01',
            Self::Size => b'\x02',
            Self::Length => b'\x03',
            Self::Head => b'\x04',
            Self::Tail => b'\x05',
            Self::Keys => b'\x06',
            Self::PersonOf => b'\x07',
            Self::ParentOf => b'\x08',
        }
    }
}

impl FromTag for UnaryOp {
    const READING: &'static str = "a unary operator";

    fn of_tag(tag: u8) -> Option<Self> {
        let variants = [
            Self::Not,
            Self::Negate,
            Self::Size,
            Self::Length,
            Self::Head,
            Self::Tail,
            Self::Keys,
            Self::PersonOf,
            Self::ParentOf,
        ];
        variants.as_slice().get(usize::from(tag)).copied()
    }
}

impl Tag for BinaryOp {
    //@ open spec fn tag_of(self) -> u8 { match self { BinaryOp::Implies => 0u8, BinaryOp::Iff => 1u8, BinaryOp::Equal => 2u8, BinaryOp::NotEqual => 3u8, BinaryOp::Add => 4u8, BinaryOp::Subtract => 5u8, BinaryOp::Multiply => 6u8, BinaryOp::Divide => 7u8, BinaryOp::Remainder => 8u8, BinaryOp::Less => 9u8, BinaryOp::LessOrEqual => 10u8, BinaryOp::Greater => 11u8, BinaryOp::GreaterOrEqual => 12u8, BinaryOp::TimePlus => 13u8, BinaryOp::TimeBetween => 14u8, BinaryOp::Contains => 15u8, BinaryOp::Union => 16u8, BinaryOp::Intersection => 17u8, BinaryOp::Difference => 18u8, BinaryOp::IsSubset => 19u8, BinaryOp::Append => 20u8, BinaryOp::Concat => 21u8, BinaryOp::At => 22u8, BinaryOp::Get => 23u8, BinaryOp::ChildId => 24u8 } }

    fn tag(self) -> u8 {
        match self {
            Self::Implies => b'\x00',
            Self::Iff => b'\x01',
            Self::Equal => b'\x02',
            Self::NotEqual => b'\x03',
            Self::Add => b'\x04',
            Self::Subtract => b'\x05',
            Self::Multiply => b'\x06',
            Self::Divide => b'\x07',
            Self::Remainder => b'\x08',
            Self::Less => b'\x09',
            Self::LessOrEqual => b'\x0a',
            Self::Greater => b'\x0b',
            Self::GreaterOrEqual => b'\x0c',
            Self::TimePlus => b'\x0d',
            Self::TimeBetween => b'\x0e',
            Self::Contains => b'\x0f',
            Self::Union => b'\x10',
            Self::Intersection => b'\x11',
            Self::Difference => b'\x12',
            Self::IsSubset => b'\x13',
            Self::Append => b'\x14',
            Self::Concat => b'\x15',
            Self::At => b'\x16',
            Self::Get => b'\x17',
            Self::ChildId => b'\x18',
        }
    }
}

impl FromTag for BinaryOp {
    const READING: &'static str = "a binary operator";

    fn of_tag(tag: u8) -> Option<Self> {
        let variants = [
            Self::Implies,
            Self::Iff,
            Self::Equal,
            Self::NotEqual,
            Self::Add,
            Self::Subtract,
            Self::Multiply,
            Self::Divide,
            Self::Remainder,
            Self::Less,
            Self::LessOrEqual,
            Self::Greater,
            Self::GreaterOrEqual,
            Self::TimePlus,
            Self::TimeBetween,
            Self::Contains,
            Self::Union,
            Self::Intersection,
            Self::Difference,
            Self::IsSubset,
            Self::Append,
            Self::Concat,
            Self::At,
            Self::Get,
            Self::ChildId,
        ];
        variants.as_slice().get(usize::from(tag)).copied()
    }
}

impl Tag for ManyOp {
    //@ open spec fn tag_of(self) -> u8 { match self { ManyOp::And => 0u8, ManyOp::Or => 1u8, ManyOp::MakeSet => 2u8, ManyOp::MakeList => 3u8 } }

    fn tag(self) -> u8 {
        match self {
            Self::And => b'\x00',
            Self::Or => b'\x01',
            Self::MakeSet => b'\x02',
            Self::MakeList => b'\x03',
        }
    }
}

impl FromTag for ManyOp {
    const READING: &'static str = "an operator";

    fn of_tag(tag: u8) -> Option<Self> {
        let variants = [Self::And, Self::Or, Self::MakeSet, Self::MakeList];
        variants.as_slice().get(usize::from(tag)).copied()
    }
}

impl Tag for BindOp {
    //@ open spec fn tag_of(self) -> u8 { match self { BindOp::ForAll => 0u8, BindOp::Exists => 1u8, BindOp::Filter => 2u8, BindOp::Transform => 3u8 } }

    fn tag(self) -> u8 {
        match self {
            Self::ForAll => b'\x00',
            Self::Exists => b'\x01',
            Self::Filter => b'\x02',
            Self::Transform => b'\x03',
        }
    }
}

impl FromTag for BindOp {
    const READING: &'static str = "a binder";

    fn of_tag(tag: u8) -> Option<Self> {
        let variants = [Self::ForAll, Self::Exists, Self::Filter, Self::Transform];
        variants.as_slice().get(usize::from(tag)).copied()
    }
}

impl Tag for Stamp {
    //@ open spec fn tag_of(self) -> u8 { match self { Stamp::Created => 0u8, Stamp::Updated => 1u8 } }

    fn tag(self) -> u8 {
        match self {
            Self::Created => b'\x00',
            Self::Updated => b'\x01',
        }
    }
}

impl FromTag for Stamp {
    const READING: &'static str = "a stamp";

    fn of_tag(tag: u8) -> Option<Self> {
        let variants = [Self::Created, Self::Updated];
        variants.as_slice().get(usize::from(tag)).copied()
    }
}

impl Tag for CallerKind {
    //@ open spec fn tag_of(self) -> u8 { match self { CallerKind::Person => 0u8, CallerKind::AgentForPerson => 1u8, CallerKind::App => 2u8, CallerKind::Platform => 3u8, CallerKind::Anonymous => 4u8, CallerKind::Hook => 5u8 } }

    fn tag(self) -> u8 {
        match self {
            Self::Person => b'\x00',
            Self::AgentForPerson => b'\x01',
            Self::App => b'\x02',
            Self::Platform => b'\x03',
            Self::Anonymous => b'\x04',
            Self::Hook => b'\x05',
        }
    }
}

impl FromTag for CallerKind {
    const READING: &'static str = "a caller kind";

    fn of_tag(tag: u8) -> Option<Self> {
        let variants = [
            Self::Person,
            Self::AgentForPerson,
            Self::App,
            Self::Platform,
            Self::Anonymous,
            Self::Hook,
        ];
        variants.as_slice().get(usize::from(tag)).copied()
    }
}

impl Tag for Cause {
    //@ open spec fn tag_of(self) -> u8 { match self { Cause::Request => 0u8, Cause::TimerFire => 1u8, Cause::IntentDelivery => 2u8, Cause::Message => 3u8, Cause::ModuleAnswer => 4u8, Cause::EffectAnswer => 5u8 } }

    fn tag(self) -> u8 {
        match self {
            Self::Request => b'\x00',
            Self::TimerFire => b'\x01',
            Self::IntentDelivery => b'\x02',
            Self::Message => b'\x03',
            Self::ModuleAnswer => b'\x04',
            Self::EffectAnswer => b'\x05',
        }
    }
}

impl FromTag for Cause {
    const READING: &'static str = "a cause";

    fn of_tag(tag: u8) -> Option<Self> {
        let variants = [
            Self::Request,
            Self::TimerFire,
            Self::IntentDelivery,
            Self::Message,
            Self::ModuleAnswer,
            Self::EffectAnswer,
        ];
        variants.as_slice().get(usize::from(tag)).copied()
    }
}

impl Tag for Decision {
    //@ open spec fn tag_of(self) -> u8 { match self { Decision::Permit => 0u8, Decision::Forbid => 1u8 } }

    fn tag(self) -> u8 {
        match self {
            Self::Permit => b'\x00',
            Self::Forbid => b'\x01',
        }
    }
}

impl FromTag for Decision {
    const READING: &'static str = "a decision";

    fn of_tag(tag: u8) -> Option<Self> {
        let variants = [Self::Permit, Self::Forbid];
        variants.as_slice().get(usize::from(tag)).copied()
    }
}

impl Tag for Scheme {
    //@ open spec fn tag_of(self) -> u8 { match self { Scheme::Http => 0u8, Scheme::Https => 1u8 } }

    fn tag(self) -> u8 {
        match self {
            Self::Http => b'\x00',
            Self::Https => b'\x01',
        }
    }
}

impl FromTag for Scheme {
    const READING: &'static str = "a scheme";

    fn of_tag(tag: u8) -> Option<Self> {
        let variants = [Self::Http, Self::Https];
        variants.as_slice().get(usize::from(tag)).copied()
    }
}

impl Tag for Digest {
    //@ open spec fn tag_of(self) -> u8 { match self { Digest::Sha256 => 0u8, Digest::Sha1 => 1u8 } }

    fn tag(self) -> u8 {
        match self {
            Self::Sha256 => b'\x00',
            Self::Sha1 => b'\x01',
        }
    }
}

impl FromTag for Digest {
    const READING: &'static str = "a digest";

    fn of_tag(tag: u8) -> Option<Self> {
        let variants = [Self::Sha256, Self::Sha1];
        variants.as_slice().get(usize::from(tag)).copied()
    }
}

impl Tag for StreamDecoder {
    //@ open spec fn tag_of(self) -> u8 { match self { StreamDecoder::TextDeltasInServerSentEvents => 0u8, StreamDecoder::TextDeltasInNewlineDelimitedJson => 1u8 } }

    fn tag(self) -> u8 {
        match self {
            Self::TextDeltasInServerSentEvents => b'\x00',
            Self::TextDeltasInNewlineDelimitedJson => b'\x01',
        }
    }
}

impl FromTag for StreamDecoder {
    const READING: &'static str = "a stream decoder";

    fn of_tag(tag: u8) -> Option<Self> {
        let variants = [
            Self::TextDeltasInServerSentEvents,
            Self::TextDeltasInNewlineDelimitedJson,
        ];
        variants.as_slice().get(usize::from(tag)).copied()
    }
}

//@ } // verus!
