//! The canonical forms of the value types (S-IR-03): a tag, then what the variant holds.
//!
//! These types nest in themselves, and Verus refuses a cycle through `Vec<T>`, so each list they hold has
//! its own functions here, which spend their levels of the depth limit like the rest (C-03).

use alloc::boxed::Box;
use alloc::vec::Vec;

use crate::encoding::{Canonical, forms_ascend, read_byte, read_u64, spent, write_count};
//@ use crate::encoding::{
//@     form_less, highest_first, holds_at, joined, lemma_appended_range, lemma_byte_form, lemma_holds_at_both, lemma_holds_at_tag,
//@     lemma_joined_step, lemma_part_holds, lemma_range_stays, lemma_subrange_join,
//@ };
use crate::encoding::fields::*;
use crate::errors::InputError;
use crate::kinds::principal::Principal;
use crate::limits::Bytes;
use crate::limits::DepthLeft;
use crate::sorted::{SortedMap, SortedSet};
use crate::values::{Blob, Int, Name, OpaqueId, Text, Time, Type, Value};
//@ use vstd::prelude::*;

/// A sum type's variant, with its payload's type if it has one.
pub(crate) type VariantEntry = (Name, Option<Type>);

//@ verus! {

//@ #[verifier::opaque]
//@ pub open(crate) spec fn ty_form(v: Type) -> Seq<u8>
//@     decreases v, 0nat,
//@ {
//@     match v {
//@         Type::Bool => seq![0u8],
//@         Type::Int => seq![1u8],
//@         Type::Text => seq![2u8],
//@         Type::Time => seq![3u8],
//@         Type::Milliseconds => seq![4u8],
//@         Type::Blob => seq![5u8],
//@         Type::Record(p0) => seq![6u8] + ty_entries_form(p0.entries),
//@         Type::List(p0) => seq![7u8] + ty_form(*p0),
//@         Type::Set(p0) => seq![8u8] + ty_form(*p0),
//@         Type::Map(p0, p1) => seq![9u8] + ty_form(*p0) + ty_form(*p1),
//@         Type::Sum(p0) => seq![10u8] + variant_entries_form(p0.entries),
//@         Type::Id(p0) => seq![11u8] + p0.encoded(),
//@         Type::ForeignId(p0) => seq![12u8] + p0.encoded(),
//@         Type::User => seq![13u8],
//@         Type::Principal => seq![14u8],
//@     }
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn ty_option_form(v: Option<Type>) -> Seq<u8>
//@     decreases v, 0nat,
//@ {
//@     match v {
//@         Option::None => seq![0u8],
//@         Option::Some(p0) => seq![1u8] + ty_form(p0),
//@     }
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_form(v: Value) -> Seq<u8>
//@     decreases v, 0nat,
//@ {
//@     match v {
//@         Value::Bool(p0) => seq![0u8] + p0.encoded(),
//@         Value::Int(p0) => seq![1u8] + p0.encoded(),
//@         Value::Text(p0) => seq![2u8] + p0.encoded(),
//@         Value::Time(p0) => seq![3u8] + p0.encoded(),
//@         Value::Milliseconds(p0) => seq![4u8] + p0.encoded(),
//@         Value::Blob(p0) => seq![5u8] + p0.encoded(),
//@         Value::Record(p0) => seq![6u8] + value_entries_form(p0.entries),
//@         Value::List(p0) => seq![7u8] + values_form(p0),
//@         Value::Set(p0) => seq![8u8] + value_set_form(p0.items),
//@         Value::Map(p0) => seq![9u8] + value_pairs_form(p0.entries),
//@         Value::Sum { variant, payload } => seq![10u8] + variant.encoded() + value_payload_form(payload),
//@         Value::Id { record, id } => seq![11u8] + record.encoded() + id.encoded(),
//@         Value::ForeignId { alias, id } => seq![12u8] + alias.encoded() + id.encoded(),
//@         Value::User(p0) => seq![13u8] + p0.encoded(),
//@         Value::Principal(p0) => seq![14u8] + p0.encoded(),
//@     }
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_payload_form(v: Option<Box<Value>>) -> Seq<u8>
//@     decreases v, 0nat,
//@ {
//@     match v {
//@         Option::None => seq![0u8],
//@         Option::Some(p0) => seq![1u8] + value_form(*p0),
//@     }
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn ty_entries_forms(list: Vec<(Name, Type)>) -> Seq<Seq<u8>>
//@     decreases list, 0nat,
//@ {
//@     Seq::new(list@.len(), |i: int| if 0 <= i < list@.len() { list@[i].0.encoded() + ty_form(list@[i].1) } else { seq![] })
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn ty_entries_form(list: Vec<(Name, Type)>) -> Seq<u8>
//@     decreases list, 1nat,
//@ {
//@     highest_first(list@.len() as u64) + joined(ty_entries_forms(list))
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn variant_entries_forms(list: Vec<VariantEntry>) -> Seq<Seq<u8>>
//@     decreases list, 0nat,
//@ {
//@     Seq::new(list@.len(), |i: int| if 0 <= i < list@.len() { list@[i].0.encoded() + ty_option_form(list@[i].1) } else { seq![] })
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn variant_entries_form(list: Vec<VariantEntry>) -> Seq<u8>
//@     decreases list, 1nat,
//@ {
//@     highest_first(list@.len() as u64) + joined(variant_entries_forms(list))
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn values_forms(list: Vec<Value>) -> Seq<Seq<u8>>
//@     decreases list, 0nat,
//@ {
//@     Seq::new(list@.len(), |i: int| if 0 <= i < list@.len() { value_form(list@[i]) } else { seq![] })
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn values_form(list: Vec<Value>) -> Seq<u8>
//@     decreases list, 1nat,
//@ {
//@     highest_first(list@.len() as u64) + joined(values_forms(list))
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_set_forms(list: Vec<Value>) -> Seq<Seq<u8>>
//@     decreases list, 0nat,
//@ {
//@     Seq::new(list@.len(), |i: int| if 0 <= i < list@.len() { value_form(list@[i]) } else { seq![] })
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_set_form(list: Vec<Value>) -> Seq<u8>
//@     decreases list, 1nat,
//@ {
//@     highest_first(list@.len() as u64) + joined(value_set_forms(list))
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_entries_forms(list: Vec<(Name, Value)>) -> Seq<Seq<u8>>
//@     decreases list, 0nat,
//@ {
//@     Seq::new(list@.len(), |i: int| if 0 <= i < list@.len() { list@[i].0.encoded() + value_form(list@[i].1) } else { seq![] })
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_entries_form(list: Vec<(Name, Value)>) -> Seq<u8>
//@     decreases list, 1nat,
//@ {
//@     highest_first(list@.len() as u64) + joined(value_entries_forms(list))
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_pairs_forms(list: Vec<(Value, Value)>) -> Seq<Seq<u8>>
//@     decreases list, 0nat,
//@ {
//@     Seq::new(list@.len(), |i: int| if 0 <= i < list@.len() { value_form(list@[i].0) + value_form(list@[i].1) } else { seq![] })
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_pairs_form(list: Vec<(Value, Value)>) -> Seq<u8>
//@     decreases list, 1nat,
//@ {
//@     highest_first(list@.len() as u64) + joined(value_pairs_forms(list))
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn ty_ok(v: Type, levels: nat) -> bool
//@     decreases v,
//@ {
//@     levels > 0 && match v {
//@         Type::Bool => true,
//@         Type::Int => true,
//@         Type::Text => true,
//@         Type::Time => true,
//@         Type::Milliseconds => true,
//@         Type::Blob => true,
//@         Type::Record(p0) => ty_entries_ok(p0.entries, (levels - 1) as nat),
//@         Type::List(p0) => ty_ok(*p0, (levels - 1) as nat),
//@         Type::Set(p0) => ty_ok(*p0, (levels - 1) as nat),
//@         Type::Map(p0, p1) => ty_ok(*p0, (levels - 1) as nat) && ty_ok(*p1, (levels - 1) as nat),
//@         Type::Sum(p0) => variant_entries_ok(p0.entries, (levels - 1) as nat),
//@         Type::Id(p0) => p0.is_value((levels - 1) as nat),
//@         Type::ForeignId(p0) => p0.is_value((levels - 1) as nat),
//@         Type::User => true,
//@         Type::Principal => true,
//@     }
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn ty_option_ok(v: Option<Type>, levels: nat) -> bool
//@     decreases v,
//@ {
//@     levels > 0 && match v {
//@         Option::None => true,
//@         Option::Some(p0) => ty_ok(p0, (levels - 1) as nat),
//@     }
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_ok(v: Value, levels: nat) -> bool
//@     decreases v,
//@ {
//@     levels > 0 && match v {
//@         Value::Bool(p0) => p0.is_value((levels - 1) as nat),
//@         Value::Int(p0) => p0.is_value((levels - 1) as nat),
//@         Value::Text(p0) => p0.is_value((levels - 1) as nat),
//@         Value::Time(p0) => p0.is_value((levels - 1) as nat),
//@         Value::Milliseconds(p0) => p0.is_value((levels - 1) as nat),
//@         Value::Blob(p0) => p0.is_value((levels - 1) as nat),
//@         Value::Record(p0) => value_entries_ok(p0.entries, (levels - 1) as nat),
//@         Value::List(p0) => values_ok(p0, (levels - 1) as nat),
//@         Value::Set(p0) => value_set_ok(p0.items, (levels - 1) as nat),
//@         Value::Map(p0) => value_pairs_ok(p0.entries, (levels - 1) as nat),
//@         Value::Sum { variant, payload } => variant.is_value((levels - 1) as nat) && value_payload_ok(payload, (levels - 1) as nat),
//@         Value::Id { record, id } => record.is_value((levels - 1) as nat) && id.is_value((levels - 1) as nat),
//@         Value::ForeignId { alias, id } => alias.is_value((levels - 1) as nat) && id.is_value((levels - 1) as nat),
//@         Value::User(p0) => p0.is_value((levels - 1) as nat),
//@         Value::Principal(p0) => p0.is_value((levels - 1) as nat),
//@     }
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_payload_ok(v: Option<Box<Value>>, levels: nat) -> bool
//@     decreases v,
//@ {
//@     levels > 0 && match v {
//@         Option::None => true,
//@         Option::Some(p0) => value_ok(*p0, (levels - 1) as nat),
//@     }
//@ }

//@ pub open(crate) spec fn ty_entries_ascend(list: Vec<(Name, Type)>) -> bool {
//@     forall|i: int| #![trigger list@[i]] 0 < i < list@.len() ==> form_less(list@[i - 1].0.encoded(), list@[i].0.encoded())
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn ty_entries_item_ok(entry: (Name, Type), levels: nat) -> bool
//@     decreases entry,
//@ {
//@     entry.0.is_value(levels) && ty_ok(entry.1, levels)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn ty_entries_ok(list: Vec<(Name, Type)>, levels: nat) -> bool
//@     decreases list,
//@ {
//@     levels > 0 && ty_entries_ascend(list) && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> ty_entries_item_ok(list@[i], (levels - 1) as nat)
//@ }

//@ pub open(crate) spec fn variant_entries_ascend(list: Vec<VariantEntry>) -> bool {
//@     forall|i: int| #![trigger list@[i]] 0 < i < list@.len() ==> form_less(list@[i - 1].0.encoded(), list@[i].0.encoded())
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn variant_entries_item_ok(entry: VariantEntry, levels: nat) -> bool
//@     decreases entry,
//@ {
//@     entry.0.is_value(levels) && ty_option_ok(entry.1, levels)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn variant_entries_ok(list: Vec<VariantEntry>, levels: nat) -> bool
//@     decreases list,
//@ {
//@     levels > 0 && variant_entries_ascend(list) && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> variant_entries_item_ok(list@[i], (levels - 1) as nat)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn values_ok(list: Vec<Value>, levels: nat) -> bool
//@     decreases list,
//@ {
//@     levels > 0 && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> value_ok(list@[i], (levels - 1) as nat)
//@ }

//@ pub open(crate) spec fn value_set_ascend(list: Vec<Value>) -> bool {
//@     forall|i: int| #![trigger list@[i]] 0 < i < list@.len() ==> form_less(value_form(list@[i - 1]), value_form(list@[i]))
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_set_ok(list: Vec<Value>, levels: nat) -> bool
//@     decreases list,
//@ {
//@     levels > 0 && value_set_ascend(list) && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> value_ok(list@[i], (levels - 1) as nat)
//@ }

//@ pub open(crate) spec fn value_entries_ascend(list: Vec<(Name, Value)>) -> bool {
//@     forall|i: int| #![trigger list@[i]] 0 < i < list@.len() ==> form_less(list@[i - 1].0.encoded(), list@[i].0.encoded())
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_entries_item_ok(entry: (Name, Value), levels: nat) -> bool
//@     decreases entry,
//@ {
//@     entry.0.is_value(levels) && value_ok(entry.1, levels)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_entries_ok(list: Vec<(Name, Value)>, levels: nat) -> bool
//@     decreases list,
//@ {
//@     levels > 0 && value_entries_ascend(list) && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> value_entries_item_ok(list@[i], (levels - 1) as nat)
//@ }

//@ pub open(crate) spec fn value_pairs_ascend(list: Vec<(Value, Value)>) -> bool {
//@     forall|i: int| #![trigger list@[i]] 0 < i < list@.len() ==> form_less(value_form(list@[i - 1].0), value_form(list@[i].0))
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_pairs_item_ok(entry: (Value, Value), levels: nat) -> bool
//@     decreases entry,
//@ {
//@     value_ok(entry.0, levels) && value_ok(entry.1, levels)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_pairs_ok(list: Vec<(Value, Value)>, levels: nat) -> bool
//@     decreases list,
//@ {
//@     levels > 0 && value_pairs_ascend(list) && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> value_pairs_item_ok(list@[i], (levels - 1) as nat)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn ty_same(one: Type, two: Type) -> bool
//@     decreases one,
//@ {
//@     match (one, two) {
//@         (Type::Bool, Type::Bool) => true,
//@         (Type::Int, Type::Int) => true,
//@         (Type::Text, Type::Text) => true,
//@         (Type::Time, Type::Time) => true,
//@         (Type::Milliseconds, Type::Milliseconds) => true,
//@         (Type::Blob, Type::Blob) => true,
//@         (Type::Record(p0), Type::Record(p0_b)) => ty_entries_same(p0.entries, p0_b.entries),
//@         (Type::List(p0), Type::List(p0_b)) => ty_same(*p0, *p0_b),
//@         (Type::Set(p0), Type::Set(p0_b)) => ty_same(*p0, *p0_b),
//@         (Type::Map(p0, p1), Type::Map(p0_b, p1_b)) => ty_same(*p0, *p0_b) && ty_same(*p1, *p1_b),
//@         (Type::Sum(p0), Type::Sum(p0_b)) => variant_entries_same(p0.entries, p0_b.entries),
//@         (Type::Id(p0), Type::Id(p0_b)) => p0.same(&p0_b),
//@         (Type::ForeignId(p0), Type::ForeignId(p0_b)) => p0.same(&p0_b),
//@         (Type::User, Type::User) => true,
//@         (Type::Principal, Type::Principal) => true,
//@         _ => false,
//@     }
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn ty_option_same(one: Option<Type>, two: Option<Type>) -> bool
//@     decreases one,
//@ {
//@     match (one, two) {
//@         (Option::None, Option::None) => true,
//@         (Option::Some(p0), Option::Some(p0_b)) => ty_same(p0, p0_b),
//@         _ => false,
//@     }
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_same(one: Value, two: Value) -> bool
//@     decreases one,
//@ {
//@     match (one, two) {
//@         (Value::Bool(p0), Value::Bool(p0_b)) => p0.same(&p0_b),
//@         (Value::Int(p0), Value::Int(p0_b)) => p0.same(&p0_b),
//@         (Value::Text(p0), Value::Text(p0_b)) => p0.same(&p0_b),
//@         (Value::Time(p0), Value::Time(p0_b)) => p0.same(&p0_b),
//@         (Value::Milliseconds(p0), Value::Milliseconds(p0_b)) => p0.same(&p0_b),
//@         (Value::Blob(p0), Value::Blob(p0_b)) => p0.same(&p0_b),
//@         (Value::Record(p0), Value::Record(p0_b)) => value_entries_same(p0.entries, p0_b.entries),
//@         (Value::List(p0), Value::List(p0_b)) => values_same(p0, p0_b),
//@         (Value::Set(p0), Value::Set(p0_b)) => value_set_same(p0.items, p0_b.items),
//@         (Value::Map(p0), Value::Map(p0_b)) => value_pairs_same(p0.entries, p0_b.entries),
//@         (Value::Sum { variant, payload }, Value::Sum { variant: variant_b, payload: payload_b }) => variant.same(&variant_b) && value_payload_same(payload, payload_b),
//@         (Value::Id { record, id }, Value::Id { record: record_b, id: id_b }) => record.same(&record_b) && id.same(&id_b),
//@         (Value::ForeignId { alias, id }, Value::ForeignId { alias: alias_b, id: id_b }) => alias.same(&alias_b) && id.same(&id_b),
//@         (Value::User(p0), Value::User(p0_b)) => p0.same(&p0_b),
//@         (Value::Principal(p0), Value::Principal(p0_b)) => p0.same(&p0_b),
//@         _ => false,
//@     }
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_payload_same(one: Option<Box<Value>>, two: Option<Box<Value>>) -> bool
//@     decreases one,
//@ {
//@     match (one, two) {
//@         (Option::None, Option::None) => true,
//@         (Option::Some(p0), Option::Some(p0_b)) => value_same(*p0, *p0_b),
//@         _ => false,
//@     }
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn ty_entries_item_same(one: (Name, Type), two: (Name, Type)) -> bool
//@     decreases one,
//@ {
//@     one.0.same(&two.0) && ty_same(one.1, two.1)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn ty_entries_same(one: Vec<(Name, Type)>, two: Vec<(Name, Type)>) -> bool
//@     decreases one,
//@ {
//@     one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> ty_entries_item_same(one@[i], two@[i])
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn variant_entries_item_same(one: VariantEntry, two: VariantEntry) -> bool
//@     decreases one,
//@ {
//@     one.0.same(&two.0) && ty_option_same(one.1, two.1)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn variant_entries_same(one: Vec<VariantEntry>, two: Vec<VariantEntry>) -> bool
//@     decreases one,
//@ {
//@     one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> variant_entries_item_same(one@[i], two@[i])
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn values_same(one: Vec<Value>, two: Vec<Value>) -> bool
//@     decreases one,
//@ {
//@     one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> value_same(one@[i], two@[i])
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_set_same(one: Vec<Value>, two: Vec<Value>) -> bool
//@     decreases one,
//@ {
//@     one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> value_same(one@[i], two@[i])
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_entries_item_same(one: (Name, Value), two: (Name, Value)) -> bool
//@     decreases one,
//@ {
//@     one.0.same(&two.0) && value_same(one.1, two.1)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_entries_same(one: Vec<(Name, Value)>, two: Vec<(Name, Value)>) -> bool
//@     decreases one,
//@ {
//@     one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> value_entries_item_same(one@[i], two@[i])
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_pairs_item_same(one: (Value, Value), two: (Value, Value)) -> bool
//@     decreases one,
//@ {
//@     value_same(one.0, two.0) && value_same(one.1, two.1)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn value_pairs_same(one: Vec<(Value, Value)>, two: Vec<(Value, Value)>) -> bool
//@     decreases one,
//@ {
//@     one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> value_pairs_item_same(one@[i], two@[i])
//@ }

//@ /// What a Type at a place says: its tag, then each part after the last.
//@ pub open(crate) spec fn ty_at(input: Seq<u8>, at: int, v: Type, levels: nat) -> bool {
//@     match v {
//@         Type::Bool => input[at] == 0u8 && ty_form(v).len() == 1,
//@         Type::Int => input[at] == 1u8 && ty_form(v).len() == 1,
//@         Type::Text => input[at] == 2u8 && ty_form(v).len() == 1,
//@         Type::Time => input[at] == 3u8 && ty_form(v).len() == 1,
//@         Type::Milliseconds => input[at] == 4u8 && ty_form(v).len() == 1,
//@         Type::Blob => input[at] == 5u8 && ty_form(v).len() == 1,
//@         Type::Record(p0) => input[at] == 6u8 && holds_at(input, at + 1, ty_entries_form(p0.entries)) && ty_entries_ok(p0.entries, levels) && ty_form(v).len() == 1 + (ty_entries_form(p0.entries)).len(),
//@         Type::List(p0) => input[at] == 7u8 && holds_at(input, at + 1, ty_form(*p0)) && ty_ok(*p0, levels) && ty_form(v).len() == 1 + (ty_form(*p0)).len(),
//@         Type::Set(p0) => input[at] == 8u8 && holds_at(input, at + 1, ty_form(*p0)) && ty_ok(*p0, levels) && ty_form(v).len() == 1 + (ty_form(*p0)).len(),
//@         Type::Map(p0, p1) => input[at] == 9u8 && holds_at(input, at + 1, ty_form(*p0)) && holds_at(input, at + 1 + (ty_form(*p0)).len(), ty_form(*p1)) && ty_ok(*p0, levels) && ty_ok(*p1, levels) && ty_form(v).len() == 1 + (ty_form(*p0)).len() + (ty_form(*p1)).len(),
//@         Type::Sum(p0) => input[at] == 10u8 && holds_at(input, at + 1, variant_entries_form(p0.entries)) && variant_entries_ok(p0.entries, levels) && ty_form(v).len() == 1 + (variant_entries_form(p0.entries)).len(),
//@         Type::Id(p0) => input[at] == 11u8 && holds_at(input, at + 1, p0.encoded()) && p0.is_value(levels) && ty_form(v).len() == 1 + (p0.encoded()).len(),
//@         Type::ForeignId(p0) => input[at] == 12u8 && holds_at(input, at + 1, p0.encoded()) && p0.is_value(levels) && ty_form(v).len() == 1 + (p0.encoded()).len(),
//@         Type::User => input[at] == 13u8 && ty_form(v).len() == 1,
//@         Type::Principal => input[at] == 14u8 && ty_form(v).len() == 1,
//@     }
//@ }

//@ pub(crate) proof fn lemma_ty_at(input: Seq<u8>, at: int, v: Type, levels: nat)
//@     requires 0 <= at, holds_at(input, at, ty_form(v)), ty_ok(v, levels),
//@     ensures at < input.len(), levels > 0, ty_at(input, at, v, (levels - 1) as nat),
//@ {
//@     lemma_ty_form(v);
//@     lemma_ty_ok(v, levels);
//@     match v {
//@         Type::Bool => {
//@             lemma_holds_at_tag(input, at, 0u8);
//@         }
//@         Type::Int => {
//@             lemma_holds_at_tag(input, at, 1u8);
//@         }
//@         Type::Text => {
//@             lemma_holds_at_tag(input, at, 2u8);
//@         }
//@         Type::Time => {
//@             lemma_holds_at_tag(input, at, 3u8);
//@         }
//@         Type::Milliseconds => {
//@             lemma_holds_at_tag(input, at, 4u8);
//@         }
//@         Type::Blob => {
//@             lemma_holds_at_tag(input, at, 5u8);
//@         }
//@         Type::Record(p0) => {
//@             lemma_holds_at_both(input, at, seq![6u8], ty_entries_form(p0.entries));
//@             lemma_holds_at_tag(input, at, 6u8);
//@         }
//@         Type::List(p0) => {
//@             lemma_holds_at_both(input, at, seq![7u8], ty_form(*p0));
//@             lemma_holds_at_tag(input, at, 7u8);
//@         }
//@         Type::Set(p0) => {
//@             lemma_holds_at_both(input, at, seq![8u8], ty_form(*p0));
//@             lemma_holds_at_tag(input, at, 8u8);
//@         }
//@         Type::Map(p0, p1) => {
//@             lemma_holds_at_both(input, at, seq![9u8] + ty_form(*p0), ty_form(*p1));
//@             lemma_holds_at_both(input, at, seq![9u8], ty_form(*p0));
//@             lemma_holds_at_tag(input, at, 9u8);
//@         }
//@         Type::Sum(p0) => {
//@             lemma_holds_at_both(input, at, seq![10u8], variant_entries_form(p0.entries));
//@             lemma_holds_at_tag(input, at, 10u8);
//@         }
//@         Type::Id(p0) => {
//@             lemma_holds_at_both(input, at, seq![11u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 11u8);
//@         }
//@         Type::ForeignId(p0) => {
//@             lemma_holds_at_both(input, at, seq![12u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 12u8);
//@         }
//@         Type::User => {
//@             lemma_holds_at_tag(input, at, 13u8);
//@         }
//@         Type::Principal => {
//@             lemma_holds_at_tag(input, at, 14u8);
//@         }
//@     }
//@ }

//@ pub(crate) proof fn lemma_ty_form(v: Type)
//@     ensures ty_form(v) == match v {
//@         Type::Bool => seq![0u8],
//@         Type::Int => seq![1u8],
//@         Type::Text => seq![2u8],
//@         Type::Time => seq![3u8],
//@         Type::Milliseconds => seq![4u8],
//@         Type::Blob => seq![5u8],
//@         Type::Record(p0) => seq![6u8] + ty_entries_form(p0.entries),
//@         Type::List(p0) => seq![7u8] + ty_form(*p0),
//@         Type::Set(p0) => seq![8u8] + ty_form(*p0),
//@         Type::Map(p0, p1) => seq![9u8] + ty_form(*p0) + ty_form(*p1),
//@         Type::Sum(p0) => seq![10u8] + variant_entries_form(p0.entries),
//@         Type::Id(p0) => seq![11u8] + p0.encoded(),
//@         Type::ForeignId(p0) => seq![12u8] + p0.encoded(),
//@         Type::User => seq![13u8],
//@         Type::Principal => seq![14u8],
//@     },
//@ {
//@     reveal(ty_form);
//@     reveal(ty_option_form);
//@     reveal(ty_entries_forms);
//@     reveal(ty_entries_form);
//@     reveal(variant_entries_forms);
//@     reveal(variant_entries_form);
//@ }

//@ pub(crate) proof fn lemma_ty_ok(v: Type, levels: nat)
//@     ensures ty_ok(v, levels) == (levels > 0 && match v {
//@         Type::Bool => true,
//@         Type::Int => true,
//@         Type::Text => true,
//@         Type::Time => true,
//@         Type::Milliseconds => true,
//@         Type::Blob => true,
//@         Type::Record(p0) => ty_entries_ok(p0.entries, (levels - 1) as nat),
//@         Type::List(p0) => ty_ok(*p0, (levels - 1) as nat),
//@         Type::Set(p0) => ty_ok(*p0, (levels - 1) as nat),
//@         Type::Map(p0, p1) => ty_ok(*p0, (levels - 1) as nat) && ty_ok(*p1, (levels - 1) as nat),
//@         Type::Sum(p0) => variant_entries_ok(p0.entries, (levels - 1) as nat),
//@         Type::Id(p0) => p0.is_value((levels - 1) as nat),
//@         Type::ForeignId(p0) => p0.is_value((levels - 1) as nat),
//@         Type::User => true,
//@         Type::Principal => true,
//@     }),
//@ {
//@     reveal(ty_ok);
//@     reveal(ty_option_ok);
//@     reveal(ty_entries_ok);
//@     reveal(ty_entries_item_ok);
//@     reveal(variant_entries_ok);
//@     reveal(variant_entries_item_ok);
//@ }

//@ pub(crate) proof fn lemma_ty_same(one: Type, two: Type)
//@     ensures ty_same(one, two) == match (one, two) {
//@         (Type::Bool, Type::Bool) => true,
//@         (Type::Int, Type::Int) => true,
//@         (Type::Text, Type::Text) => true,
//@         (Type::Time, Type::Time) => true,
//@         (Type::Milliseconds, Type::Milliseconds) => true,
//@         (Type::Blob, Type::Blob) => true,
//@         (Type::Record(p0), Type::Record(p0_b)) => ty_entries_same(p0.entries, p0_b.entries),
//@         (Type::List(p0), Type::List(p0_b)) => ty_same(*p0, *p0_b),
//@         (Type::Set(p0), Type::Set(p0_b)) => ty_same(*p0, *p0_b),
//@         (Type::Map(p0, p1), Type::Map(p0_b, p1_b)) => ty_same(*p0, *p0_b) && ty_same(*p1, *p1_b),
//@         (Type::Sum(p0), Type::Sum(p0_b)) => variant_entries_same(p0.entries, p0_b.entries),
//@         (Type::Id(p0), Type::Id(p0_b)) => p0.same(&p0_b),
//@         (Type::ForeignId(p0), Type::ForeignId(p0_b)) => p0.same(&p0_b),
//@         (Type::User, Type::User) => true,
//@         (Type::Principal, Type::Principal) => true,
//@         _ => false,
//@     },
//@ {
//@     reveal(ty_same);
//@     reveal(ty_option_same);
//@     reveal(ty_entries_same);
//@     reveal(ty_entries_item_same);
//@     reveal(variant_entries_same);
//@     reveal(variant_entries_item_same);
//@ }

//@ /// What a Option<Type> at a place says: its tag, then each part after the last.
//@ pub open(crate) spec fn ty_option_at(input: Seq<u8>, at: int, v: Option<Type>, levels: nat) -> bool {
//@     match v {
//@         Option::None => input[at] == 0u8 && ty_option_form(v).len() == 1,
//@         Option::Some(p0) => input[at] == 1u8 && holds_at(input, at + 1, ty_form(p0)) && ty_ok(p0, levels) && ty_option_form(v).len() == 1 + (ty_form(p0)).len(),
//@     }
//@ }

//@ pub(crate) proof fn lemma_ty_option_at(input: Seq<u8>, at: int, v: Option<Type>, levels: nat)
//@     requires 0 <= at, holds_at(input, at, ty_option_form(v)), ty_option_ok(v, levels),
//@     ensures at < input.len(), levels > 0, ty_option_at(input, at, v, (levels - 1) as nat),
//@ {
//@     lemma_ty_option_form(v);
//@     lemma_ty_option_ok(v, levels);
//@     match v {
//@         Option::None => {
//@             lemma_holds_at_tag(input, at, 0u8);
//@         }
//@         Option::Some(p0) => {
//@             lemma_holds_at_both(input, at, seq![1u8], ty_form(p0));
//@             lemma_holds_at_tag(input, at, 1u8);
//@         }
//@     }
//@ }

//@ pub(crate) proof fn lemma_ty_option_form(v: Option<Type>)
//@     ensures ty_option_form(v) == match v {
//@         Option::None => seq![0u8],
//@         Option::Some(p0) => seq![1u8] + ty_form(p0),
//@     },
//@ {
//@     reveal(ty_form);
//@     reveal(ty_option_form);
//@     reveal(ty_entries_forms);
//@     reveal(ty_entries_form);
//@     reveal(variant_entries_forms);
//@     reveal(variant_entries_form);
//@ }

//@ pub(crate) proof fn lemma_ty_option_ok(v: Option<Type>, levels: nat)
//@     ensures ty_option_ok(v, levels) == (levels > 0 && match v {
//@         Option::None => true,
//@         Option::Some(p0) => ty_ok(p0, (levels - 1) as nat),
//@     }),
//@ {
//@     reveal(ty_ok);
//@     reveal(ty_option_ok);
//@     reveal(ty_entries_ok);
//@     reveal(ty_entries_item_ok);
//@     reveal(variant_entries_ok);
//@     reveal(variant_entries_item_ok);
//@ }

//@ pub(crate) proof fn lemma_ty_option_same(one: Option<Type>, two: Option<Type>)
//@     ensures ty_option_same(one, two) == match (one, two) {
//@         (Option::None, Option::None) => true,
//@         (Option::Some(p0), Option::Some(p0_b)) => ty_same(p0, p0_b),
//@         _ => false,
//@     },
//@ {
//@     reveal(ty_same);
//@     reveal(ty_option_same);
//@     reveal(ty_entries_same);
//@     reveal(ty_entries_item_same);
//@     reveal(variant_entries_same);
//@     reveal(variant_entries_item_same);
//@ }

//@ /// What a Value at a place says: its tag, then each part after the last.
//@ pub open(crate) spec fn value_at(input: Seq<u8>, at: int, v: Value, levels: nat) -> bool {
//@     match v {
//@         Value::Bool(p0) => input[at] == 0u8 && holds_at(input, at + 1, p0.encoded()) && p0.is_value(levels) && value_form(v).len() == 1 + (p0.encoded()).len(),
//@         Value::Int(p0) => input[at] == 1u8 && holds_at(input, at + 1, p0.encoded()) && p0.is_value(levels) && value_form(v).len() == 1 + (p0.encoded()).len(),
//@         Value::Text(p0) => input[at] == 2u8 && holds_at(input, at + 1, p0.encoded()) && p0.is_value(levels) && value_form(v).len() == 1 + (p0.encoded()).len(),
//@         Value::Time(p0) => input[at] == 3u8 && holds_at(input, at + 1, p0.encoded()) && p0.is_value(levels) && value_form(v).len() == 1 + (p0.encoded()).len(),
//@         Value::Milliseconds(p0) => input[at] == 4u8 && holds_at(input, at + 1, p0.encoded()) && p0.is_value(levels) && value_form(v).len() == 1 + (p0.encoded()).len(),
//@         Value::Blob(p0) => input[at] == 5u8 && holds_at(input, at + 1, p0.encoded()) && p0.is_value(levels) && value_form(v).len() == 1 + (p0.encoded()).len(),
//@         Value::Record(p0) => input[at] == 6u8 && holds_at(input, at + 1, value_entries_form(p0.entries)) && value_entries_ok(p0.entries, levels) && value_form(v).len() == 1 + (value_entries_form(p0.entries)).len(),
//@         Value::List(p0) => input[at] == 7u8 && holds_at(input, at + 1, values_form(p0)) && values_ok(p0, levels) && value_form(v).len() == 1 + (values_form(p0)).len(),
//@         Value::Set(p0) => input[at] == 8u8 && holds_at(input, at + 1, value_set_form(p0.items)) && value_set_ok(p0.items, levels) && value_form(v).len() == 1 + (value_set_form(p0.items)).len(),
//@         Value::Map(p0) => input[at] == 9u8 && holds_at(input, at + 1, value_pairs_form(p0.entries)) && value_pairs_ok(p0.entries, levels) && value_form(v).len() == 1 + (value_pairs_form(p0.entries)).len(),
//@         Value::Sum { variant, payload } => input[at] == 10u8 && holds_at(input, at + 1, variant.encoded()) && holds_at(input, at + 1 + (variant.encoded()).len(), value_payload_form(payload)) && variant.is_value(levels) && value_payload_ok(payload, levels) && value_form(v).len() == 1 + (variant.encoded()).len() + (value_payload_form(payload)).len(),
//@         Value::Id { record, id } => input[at] == 11u8 && holds_at(input, at + 1, record.encoded()) && holds_at(input, at + 1 + (record.encoded()).len(), id.encoded()) && record.is_value(levels) && id.is_value(levels) && value_form(v).len() == 1 + (record.encoded()).len() + (id.encoded()).len(),
//@         Value::ForeignId { alias, id } => input[at] == 12u8 && holds_at(input, at + 1, alias.encoded()) && holds_at(input, at + 1 + (alias.encoded()).len(), id.encoded()) && alias.is_value(levels) && id.is_value(levels) && value_form(v).len() == 1 + (alias.encoded()).len() + (id.encoded()).len(),
//@         Value::User(p0) => input[at] == 13u8 && holds_at(input, at + 1, p0.encoded()) && p0.is_value(levels) && value_form(v).len() == 1 + (p0.encoded()).len(),
//@         Value::Principal(p0) => input[at] == 14u8 && holds_at(input, at + 1, p0.encoded()) && p0.is_value(levels) && value_form(v).len() == 1 + (p0.encoded()).len(),
//@     }
//@ }

//@ pub(crate) proof fn lemma_value_at(input: Seq<u8>, at: int, v: Value, levels: nat)
//@     requires 0 <= at, holds_at(input, at, value_form(v)), value_ok(v, levels),
//@     ensures at < input.len(), levels > 0, value_at(input, at, v, (levels - 1) as nat),
//@ {
//@     lemma_value_form(v);
//@     lemma_value_ok(v, levels);
//@     match v {
//@         Value::Bool(p0) => {
//@             lemma_holds_at_both(input, at, seq![0u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 0u8);
//@         }
//@         Value::Int(p0) => {
//@             lemma_holds_at_both(input, at, seq![1u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 1u8);
//@         }
//@         Value::Text(p0) => {
//@             lemma_holds_at_both(input, at, seq![2u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 2u8);
//@         }
//@         Value::Time(p0) => {
//@             lemma_holds_at_both(input, at, seq![3u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 3u8);
//@         }
//@         Value::Milliseconds(p0) => {
//@             lemma_holds_at_both(input, at, seq![4u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 4u8);
//@         }
//@         Value::Blob(p0) => {
//@             lemma_holds_at_both(input, at, seq![5u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 5u8);
//@         }
//@         Value::Record(p0) => {
//@             lemma_holds_at_both(input, at, seq![6u8], value_entries_form(p0.entries));
//@             lemma_holds_at_tag(input, at, 6u8);
//@         }
//@         Value::List(p0) => {
//@             lemma_holds_at_both(input, at, seq![7u8], values_form(p0));
//@             lemma_holds_at_tag(input, at, 7u8);
//@         }
//@         Value::Set(p0) => {
//@             lemma_holds_at_both(input, at, seq![8u8], value_set_form(p0.items));
//@             lemma_holds_at_tag(input, at, 8u8);
//@         }
//@         Value::Map(p0) => {
//@             lemma_holds_at_both(input, at, seq![9u8], value_pairs_form(p0.entries));
//@             lemma_holds_at_tag(input, at, 9u8);
//@         }
//@         Value::Sum { variant, payload } => {
//@             lemma_holds_at_both(input, at, seq![10u8] + variant.encoded(), value_payload_form(payload));
//@             lemma_holds_at_both(input, at, seq![10u8], variant.encoded());
//@             lemma_holds_at_tag(input, at, 10u8);
//@         }
//@         Value::Id { record, id } => {
//@             lemma_holds_at_both(input, at, seq![11u8] + record.encoded(), id.encoded());
//@             lemma_holds_at_both(input, at, seq![11u8], record.encoded());
//@             lemma_holds_at_tag(input, at, 11u8);
//@         }
//@         Value::ForeignId { alias, id } => {
//@             lemma_holds_at_both(input, at, seq![12u8] + alias.encoded(), id.encoded());
//@             lemma_holds_at_both(input, at, seq![12u8], alias.encoded());
//@             lemma_holds_at_tag(input, at, 12u8);
//@         }
//@         Value::User(p0) => {
//@             lemma_holds_at_both(input, at, seq![13u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 13u8);
//@         }
//@         Value::Principal(p0) => {
//@             lemma_holds_at_both(input, at, seq![14u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 14u8);
//@         }
//@     }
//@ }

//@ pub(crate) proof fn lemma_value_form(v: Value)
//@     ensures value_form(v) == match v {
//@         Value::Bool(p0) => seq![0u8] + p0.encoded(),
//@         Value::Int(p0) => seq![1u8] + p0.encoded(),
//@         Value::Text(p0) => seq![2u8] + p0.encoded(),
//@         Value::Time(p0) => seq![3u8] + p0.encoded(),
//@         Value::Milliseconds(p0) => seq![4u8] + p0.encoded(),
//@         Value::Blob(p0) => seq![5u8] + p0.encoded(),
//@         Value::Record(p0) => seq![6u8] + value_entries_form(p0.entries),
//@         Value::List(p0) => seq![7u8] + values_form(p0),
//@         Value::Set(p0) => seq![8u8] + value_set_form(p0.items),
//@         Value::Map(p0) => seq![9u8] + value_pairs_form(p0.entries),
//@         Value::Sum { variant, payload } => seq![10u8] + variant.encoded() + value_payload_form(payload),
//@         Value::Id { record, id } => seq![11u8] + record.encoded() + id.encoded(),
//@         Value::ForeignId { alias, id } => seq![12u8] + alias.encoded() + id.encoded(),
//@         Value::User(p0) => seq![13u8] + p0.encoded(),
//@         Value::Principal(p0) => seq![14u8] + p0.encoded(),
//@     },
//@ {
//@     reveal(value_form);
//@     reveal(value_payload_form);
//@     reveal(values_forms);
//@     reveal(values_form);
//@     reveal(value_set_forms);
//@     reveal(value_set_form);
//@     reveal(value_entries_forms);
//@     reveal(value_entries_form);
//@     reveal(value_pairs_forms);
//@     reveal(value_pairs_form);
//@ }

//@ pub(crate) proof fn lemma_value_ok(v: Value, levels: nat)
//@     ensures value_ok(v, levels) == (levels > 0 && match v {
//@         Value::Bool(p0) => p0.is_value((levels - 1) as nat),
//@         Value::Int(p0) => p0.is_value((levels - 1) as nat),
//@         Value::Text(p0) => p0.is_value((levels - 1) as nat),
//@         Value::Time(p0) => p0.is_value((levels - 1) as nat),
//@         Value::Milliseconds(p0) => p0.is_value((levels - 1) as nat),
//@         Value::Blob(p0) => p0.is_value((levels - 1) as nat),
//@         Value::Record(p0) => value_entries_ok(p0.entries, (levels - 1) as nat),
//@         Value::List(p0) => values_ok(p0, (levels - 1) as nat),
//@         Value::Set(p0) => value_set_ok(p0.items, (levels - 1) as nat),
//@         Value::Map(p0) => value_pairs_ok(p0.entries, (levels - 1) as nat),
//@         Value::Sum { variant, payload } => variant.is_value((levels - 1) as nat) && value_payload_ok(payload, (levels - 1) as nat),
//@         Value::Id { record, id } => record.is_value((levels - 1) as nat) && id.is_value((levels - 1) as nat),
//@         Value::ForeignId { alias, id } => alias.is_value((levels - 1) as nat) && id.is_value((levels - 1) as nat),
//@         Value::User(p0) => p0.is_value((levels - 1) as nat),
//@         Value::Principal(p0) => p0.is_value((levels - 1) as nat),
//@     }),
//@ {
//@     reveal(value_ok);
//@     reveal(value_payload_ok);
//@     reveal(values_ok);
//@     reveal(value_set_ok);
//@     reveal(value_entries_ok);
//@     reveal(value_entries_item_ok);
//@     reveal(value_pairs_ok);
//@     reveal(value_pairs_item_ok);
//@ }

//@ pub(crate) proof fn lemma_value_same(one: Value, two: Value)
//@     ensures value_same(one, two) == match (one, two) {
//@         (Value::Bool(p0), Value::Bool(p0_b)) => p0.same(&p0_b),
//@         (Value::Int(p0), Value::Int(p0_b)) => p0.same(&p0_b),
//@         (Value::Text(p0), Value::Text(p0_b)) => p0.same(&p0_b),
//@         (Value::Time(p0), Value::Time(p0_b)) => p0.same(&p0_b),
//@         (Value::Milliseconds(p0), Value::Milliseconds(p0_b)) => p0.same(&p0_b),
//@         (Value::Blob(p0), Value::Blob(p0_b)) => p0.same(&p0_b),
//@         (Value::Record(p0), Value::Record(p0_b)) => value_entries_same(p0.entries, p0_b.entries),
//@         (Value::List(p0), Value::List(p0_b)) => values_same(p0, p0_b),
//@         (Value::Set(p0), Value::Set(p0_b)) => value_set_same(p0.items, p0_b.items),
//@         (Value::Map(p0), Value::Map(p0_b)) => value_pairs_same(p0.entries, p0_b.entries),
//@         (Value::Sum { variant, payload }, Value::Sum { variant: variant_b, payload: payload_b }) => variant.same(&variant_b) && value_payload_same(payload, payload_b),
//@         (Value::Id { record, id }, Value::Id { record: record_b, id: id_b }) => record.same(&record_b) && id.same(&id_b),
//@         (Value::ForeignId { alias, id }, Value::ForeignId { alias: alias_b, id: id_b }) => alias.same(&alias_b) && id.same(&id_b),
//@         (Value::User(p0), Value::User(p0_b)) => p0.same(&p0_b),
//@         (Value::Principal(p0), Value::Principal(p0_b)) => p0.same(&p0_b),
//@         _ => false,
//@     },
//@ {
//@     reveal(value_same);
//@     reveal(value_payload_same);
//@     reveal(values_same);
//@     reveal(value_set_same);
//@     reveal(value_entries_same);
//@     reveal(value_entries_item_same);
//@     reveal(value_pairs_same);
//@     reveal(value_pairs_item_same);
//@ }

//@ /// What a Option<Box<Value>> at a place says: its tag, then each part after the last.
//@ pub open(crate) spec fn value_payload_at(input: Seq<u8>, at: int, v: Option<Box<Value>>, levels: nat) -> bool {
//@     match v {
//@         Option::None => input[at] == 0u8 && value_payload_form(v).len() == 1,
//@         Option::Some(p0) => input[at] == 1u8 && holds_at(input, at + 1, value_form(*p0)) && value_ok(*p0, levels) && value_payload_form(v).len() == 1 + (value_form(*p0)).len(),
//@     }
//@ }

//@ pub(crate) proof fn lemma_value_payload_at(input: Seq<u8>, at: int, v: Option<Box<Value>>, levels: nat)
//@     requires 0 <= at, holds_at(input, at, value_payload_form(v)), value_payload_ok(v, levels),
//@     ensures at < input.len(), levels > 0, value_payload_at(input, at, v, (levels - 1) as nat),
//@ {
//@     lemma_value_payload_form(v);
//@     lemma_value_payload_ok(v, levels);
//@     match v {
//@         Option::None => {
//@             lemma_holds_at_tag(input, at, 0u8);
//@         }
//@         Option::Some(p0) => {
//@             lemma_holds_at_both(input, at, seq![1u8], value_form(*p0));
//@             lemma_holds_at_tag(input, at, 1u8);
//@         }
//@     }
//@ }

//@ pub(crate) proof fn lemma_value_payload_form(v: Option<Box<Value>>)
//@     ensures value_payload_form(v) == match v {
//@         Option::None => seq![0u8],
//@         Option::Some(p0) => seq![1u8] + value_form(*p0),
//@     },
//@ {
//@     reveal(value_form);
//@     reveal(value_payload_form);
//@     reveal(values_forms);
//@     reveal(values_form);
//@     reveal(value_set_forms);
//@     reveal(value_set_form);
//@     reveal(value_entries_forms);
//@     reveal(value_entries_form);
//@     reveal(value_pairs_forms);
//@     reveal(value_pairs_form);
//@ }

//@ pub(crate) proof fn lemma_value_payload_ok(v: Option<Box<Value>>, levels: nat)
//@     ensures value_payload_ok(v, levels) == (levels > 0 && match v {
//@         Option::None => true,
//@         Option::Some(p0) => value_ok(*p0, (levels - 1) as nat),
//@     }),
//@ {
//@     reveal(value_ok);
//@     reveal(value_payload_ok);
//@     reveal(values_ok);
//@     reveal(value_set_ok);
//@     reveal(value_entries_ok);
//@     reveal(value_entries_item_ok);
//@     reveal(value_pairs_ok);
//@     reveal(value_pairs_item_ok);
//@ }

//@ pub(crate) proof fn lemma_value_payload_same(one: Option<Box<Value>>, two: Option<Box<Value>>)
//@     ensures value_payload_same(one, two) == match (one, two) {
//@         (Option::None, Option::None) => true,
//@         (Option::Some(p0), Option::Some(p0_b)) => value_same(*p0, *p0_b),
//@         _ => false,
//@     },
//@ {
//@     reveal(value_same);
//@     reveal(value_payload_same);
//@     reveal(values_same);
//@     reveal(value_set_same);
//@     reveal(value_entries_same);
//@     reveal(value_entries_item_same);
//@     reveal(value_pairs_same);
//@     reveal(value_pairs_item_same);
//@ }

//@ pub(crate) proof fn lemma_ty_entries_form(list: Vec<(Name, Type)>)
//@     ensures
//@         ty_entries_form(list) == highest_first(list@.len() as u64) + joined(ty_entries_forms(list)),
//@         ty_entries_forms(list).len() == list@.len(),
//@         forall|i: int| 0 <= i < list@.len() ==> #[trigger] ty_entries_forms(list)[i] == list@[i].0.encoded() + ty_form(list@[i].1),
//@ {
//@     reveal(ty_form);
//@     reveal(ty_option_form);
//@     reveal(ty_entries_forms);
//@     reveal(ty_entries_form);
//@     reveal(variant_entries_forms);
//@     reveal(variant_entries_form);
//@ }

//@ pub(crate) proof fn lemma_ty_entries_ok(list: Vec<(Name, Type)>, levels: nat)
//@     ensures ty_entries_ok(list, levels) == (levels > 0 && ty_entries_ascend(list) && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> ty_entries_item_ok(list@[i], (levels - 1) as nat)),
//@ {
//@     reveal(ty_ok);
//@     reveal(ty_option_ok);
//@     reveal(ty_entries_ok);
//@     reveal(ty_entries_item_ok);
//@     reveal(variant_entries_ok);
//@     reveal(variant_entries_item_ok);
//@ }

//@ pub(crate) proof fn lemma_ty_entries_same(one: Vec<(Name, Type)>, two: Vec<(Name, Type)>)
//@     ensures ty_entries_same(one, two) == (one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> ty_entries_item_same(one@[i], two@[i])),
//@ {
//@     reveal(ty_same);
//@     reveal(ty_option_same);
//@     reveal(ty_entries_same);
//@     reveal(ty_entries_item_same);
//@     reveal(variant_entries_same);
//@     reveal(variant_entries_item_same);
//@ }

//@ pub(crate) proof fn lemma_ty_entries_item(entry: (Name, Type), levels: nat, one: (Name, Type), two: (Name, Type))
//@     ensures
//@         ty_entries_item_ok(entry, levels) == (entry.0.is_value(levels) && ty_ok(entry.1, levels)),
//@         ty_entries_item_same(one, two) == (one.0.same(&two.0) && ty_same(one.1, two.1)),
//@ {
//@     reveal(ty_ok);
//@     reveal(ty_option_ok);
//@     reveal(ty_entries_ok);
//@     reveal(ty_entries_item_ok);
//@     reveal(variant_entries_ok);
//@     reveal(variant_entries_item_ok);
//@     reveal(ty_same);
//@     reveal(ty_option_same);
//@     reveal(ty_entries_same);
//@     reveal(ty_entries_item_same);
//@     reveal(variant_entries_same);
//@     reveal(variant_entries_item_same);
//@ }

//@ pub(crate) proof fn lemma_variant_entries_form(list: Vec<VariantEntry>)
//@     ensures
//@         variant_entries_form(list) == highest_first(list@.len() as u64) + joined(variant_entries_forms(list)),
//@         variant_entries_forms(list).len() == list@.len(),
//@         forall|i: int| 0 <= i < list@.len() ==> #[trigger] variant_entries_forms(list)[i] == list@[i].0.encoded() + ty_option_form(list@[i].1),
//@ {
//@     reveal(ty_form);
//@     reveal(ty_option_form);
//@     reveal(ty_entries_forms);
//@     reveal(ty_entries_form);
//@     reveal(variant_entries_forms);
//@     reveal(variant_entries_form);
//@ }

//@ pub(crate) proof fn lemma_variant_entries_ok(list: Vec<VariantEntry>, levels: nat)
//@     ensures variant_entries_ok(list, levels) == (levels > 0 && variant_entries_ascend(list) && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> variant_entries_item_ok(list@[i], (levels - 1) as nat)),
//@ {
//@     reveal(ty_ok);
//@     reveal(ty_option_ok);
//@     reveal(ty_entries_ok);
//@     reveal(ty_entries_item_ok);
//@     reveal(variant_entries_ok);
//@     reveal(variant_entries_item_ok);
//@ }

//@ pub(crate) proof fn lemma_variant_entries_same(one: Vec<VariantEntry>, two: Vec<VariantEntry>)
//@     ensures variant_entries_same(one, two) == (one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> variant_entries_item_same(one@[i], two@[i])),
//@ {
//@     reveal(ty_same);
//@     reveal(ty_option_same);
//@     reveal(ty_entries_same);
//@     reveal(ty_entries_item_same);
//@     reveal(variant_entries_same);
//@     reveal(variant_entries_item_same);
//@ }

//@ pub(crate) proof fn lemma_variant_entries_item(entry: VariantEntry, levels: nat, one: VariantEntry, two: VariantEntry)
//@     ensures
//@         variant_entries_item_ok(entry, levels) == (entry.0.is_value(levels) && ty_option_ok(entry.1, levels)),
//@         variant_entries_item_same(one, two) == (one.0.same(&two.0) && ty_option_same(one.1, two.1)),
//@ {
//@     reveal(ty_ok);
//@     reveal(ty_option_ok);
//@     reveal(ty_entries_ok);
//@     reveal(ty_entries_item_ok);
//@     reveal(variant_entries_ok);
//@     reveal(variant_entries_item_ok);
//@     reveal(ty_same);
//@     reveal(ty_option_same);
//@     reveal(ty_entries_same);
//@     reveal(ty_entries_item_same);
//@     reveal(variant_entries_same);
//@     reveal(variant_entries_item_same);
//@ }

//@ pub(crate) proof fn lemma_values_form(list: Vec<Value>)
//@     ensures
//@         values_form(list) == highest_first(list@.len() as u64) + joined(values_forms(list)),
//@         values_forms(list).len() == list@.len(),
//@         forall|i: int| 0 <= i < list@.len() ==> #[trigger] values_forms(list)[i] == value_form(list@[i]),
//@ {
//@     reveal(value_form);
//@     reveal(value_payload_form);
//@     reveal(values_forms);
//@     reveal(values_form);
//@     reveal(value_set_forms);
//@     reveal(value_set_form);
//@     reveal(value_entries_forms);
//@     reveal(value_entries_form);
//@     reveal(value_pairs_forms);
//@     reveal(value_pairs_form);
//@ }

//@ pub(crate) proof fn lemma_values_ok(list: Vec<Value>, levels: nat)
//@     ensures values_ok(list, levels) == (levels > 0 && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> value_ok(list@[i], (levels - 1) as nat)),
//@ {
//@     reveal(value_ok);
//@     reveal(value_payload_ok);
//@     reveal(values_ok);
//@     reveal(value_set_ok);
//@     reveal(value_entries_ok);
//@     reveal(value_entries_item_ok);
//@     reveal(value_pairs_ok);
//@     reveal(value_pairs_item_ok);
//@ }

//@ pub(crate) proof fn lemma_values_same(one: Vec<Value>, two: Vec<Value>)
//@     ensures values_same(one, two) == (one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> value_same(one@[i], two@[i])),
//@ {
//@     reveal(value_same);
//@     reveal(value_payload_same);
//@     reveal(values_same);
//@     reveal(value_set_same);
//@     reveal(value_entries_same);
//@     reveal(value_entries_item_same);
//@     reveal(value_pairs_same);
//@     reveal(value_pairs_item_same);
//@ }

//@ pub(crate) proof fn lemma_value_set_form(list: Vec<Value>)
//@     ensures
//@         value_set_form(list) == highest_first(list@.len() as u64) + joined(value_set_forms(list)),
//@         value_set_forms(list).len() == list@.len(),
//@         forall|i: int| 0 <= i < list@.len() ==> #[trigger] value_set_forms(list)[i] == value_form(list@[i]),
//@ {
//@     reveal(value_form);
//@     reveal(value_payload_form);
//@     reveal(values_forms);
//@     reveal(values_form);
//@     reveal(value_set_forms);
//@     reveal(value_set_form);
//@     reveal(value_entries_forms);
//@     reveal(value_entries_form);
//@     reveal(value_pairs_forms);
//@     reveal(value_pairs_form);
//@ }

//@ pub(crate) proof fn lemma_value_set_ok(list: Vec<Value>, levels: nat)
//@     ensures value_set_ok(list, levels) == (levels > 0 && value_set_ascend(list) && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> value_ok(list@[i], (levels - 1) as nat)),
//@ {
//@     reveal(value_ok);
//@     reveal(value_payload_ok);
//@     reveal(values_ok);
//@     reveal(value_set_ok);
//@     reveal(value_entries_ok);
//@     reveal(value_entries_item_ok);
//@     reveal(value_pairs_ok);
//@     reveal(value_pairs_item_ok);
//@ }

//@ pub(crate) proof fn lemma_value_set_same(one: Vec<Value>, two: Vec<Value>)
//@     ensures value_set_same(one, two) == (one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> value_same(one@[i], two@[i])),
//@ {
//@     reveal(value_same);
//@     reveal(value_payload_same);
//@     reveal(values_same);
//@     reveal(value_set_same);
//@     reveal(value_entries_same);
//@     reveal(value_entries_item_same);
//@     reveal(value_pairs_same);
//@     reveal(value_pairs_item_same);
//@ }

//@ pub(crate) proof fn lemma_value_entries_form(list: Vec<(Name, Value)>)
//@     ensures
//@         value_entries_form(list) == highest_first(list@.len() as u64) + joined(value_entries_forms(list)),
//@         value_entries_forms(list).len() == list@.len(),
//@         forall|i: int| 0 <= i < list@.len() ==> #[trigger] value_entries_forms(list)[i] == list@[i].0.encoded() + value_form(list@[i].1),
//@ {
//@     reveal(value_form);
//@     reveal(value_payload_form);
//@     reveal(values_forms);
//@     reveal(values_form);
//@     reveal(value_set_forms);
//@     reveal(value_set_form);
//@     reveal(value_entries_forms);
//@     reveal(value_entries_form);
//@     reveal(value_pairs_forms);
//@     reveal(value_pairs_form);
//@ }

//@ pub(crate) proof fn lemma_value_entries_ok(list: Vec<(Name, Value)>, levels: nat)
//@     ensures value_entries_ok(list, levels) == (levels > 0 && value_entries_ascend(list) && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> value_entries_item_ok(list@[i], (levels - 1) as nat)),
//@ {
//@     reveal(value_ok);
//@     reveal(value_payload_ok);
//@     reveal(values_ok);
//@     reveal(value_set_ok);
//@     reveal(value_entries_ok);
//@     reveal(value_entries_item_ok);
//@     reveal(value_pairs_ok);
//@     reveal(value_pairs_item_ok);
//@ }

//@ pub(crate) proof fn lemma_value_entries_same(one: Vec<(Name, Value)>, two: Vec<(Name, Value)>)
//@     ensures value_entries_same(one, two) == (one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> value_entries_item_same(one@[i], two@[i])),
//@ {
//@     reveal(value_same);
//@     reveal(value_payload_same);
//@     reveal(values_same);
//@     reveal(value_set_same);
//@     reveal(value_entries_same);
//@     reveal(value_entries_item_same);
//@     reveal(value_pairs_same);
//@     reveal(value_pairs_item_same);
//@ }

//@ pub(crate) proof fn lemma_value_entries_item(entry: (Name, Value), levels: nat, one: (Name, Value), two: (Name, Value))
//@     ensures
//@         value_entries_item_ok(entry, levels) == (entry.0.is_value(levels) && value_ok(entry.1, levels)),
//@         value_entries_item_same(one, two) == (one.0.same(&two.0) && value_same(one.1, two.1)),
//@ {
//@     reveal(value_ok);
//@     reveal(value_payload_ok);
//@     reveal(values_ok);
//@     reveal(value_set_ok);
//@     reveal(value_entries_ok);
//@     reveal(value_entries_item_ok);
//@     reveal(value_pairs_ok);
//@     reveal(value_pairs_item_ok);
//@     reveal(value_same);
//@     reveal(value_payload_same);
//@     reveal(values_same);
//@     reveal(value_set_same);
//@     reveal(value_entries_same);
//@     reveal(value_entries_item_same);
//@     reveal(value_pairs_same);
//@     reveal(value_pairs_item_same);
//@ }

//@ pub(crate) proof fn lemma_value_pairs_form(list: Vec<(Value, Value)>)
//@     ensures
//@         value_pairs_form(list) == highest_first(list@.len() as u64) + joined(value_pairs_forms(list)),
//@         value_pairs_forms(list).len() == list@.len(),
//@         forall|i: int| 0 <= i < list@.len() ==> #[trigger] value_pairs_forms(list)[i] == value_form(list@[i].0) + value_form(list@[i].1),
//@ {
//@     reveal(value_form);
//@     reveal(value_payload_form);
//@     reveal(values_forms);
//@     reveal(values_form);
//@     reveal(value_set_forms);
//@     reveal(value_set_form);
//@     reveal(value_entries_forms);
//@     reveal(value_entries_form);
//@     reveal(value_pairs_forms);
//@     reveal(value_pairs_form);
//@ }

//@ pub(crate) proof fn lemma_value_pairs_ok(list: Vec<(Value, Value)>, levels: nat)
//@     ensures value_pairs_ok(list, levels) == (levels > 0 && value_pairs_ascend(list) && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> value_pairs_item_ok(list@[i], (levels - 1) as nat)),
//@ {
//@     reveal(value_ok);
//@     reveal(value_payload_ok);
//@     reveal(values_ok);
//@     reveal(value_set_ok);
//@     reveal(value_entries_ok);
//@     reveal(value_entries_item_ok);
//@     reveal(value_pairs_ok);
//@     reveal(value_pairs_item_ok);
//@ }

//@ pub(crate) proof fn lemma_value_pairs_same(one: Vec<(Value, Value)>, two: Vec<(Value, Value)>)
//@     ensures value_pairs_same(one, two) == (one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> value_pairs_item_same(one@[i], two@[i])),
//@ {
//@     reveal(value_same);
//@     reveal(value_payload_same);
//@     reveal(values_same);
//@     reveal(value_set_same);
//@     reveal(value_entries_same);
//@     reveal(value_entries_item_same);
//@     reveal(value_pairs_same);
//@     reveal(value_pairs_item_same);
//@ }

//@ pub(crate) proof fn lemma_value_pairs_item(entry: (Value, Value), levels: nat, one: (Value, Value), two: (Value, Value))
//@     ensures
//@         value_pairs_item_ok(entry, levels) == (value_ok(entry.0, levels) && value_ok(entry.1, levels)),
//@         value_pairs_item_same(one, two) == (value_same(one.0, two.0) && value_same(one.1, two.1)),
//@ {
//@     reveal(value_ok);
//@     reveal(value_payload_ok);
//@     reveal(values_ok);
//@     reveal(value_set_ok);
//@     reveal(value_entries_ok);
//@     reveal(value_entries_item_ok);
//@     reveal(value_pairs_ok);
//@     reveal(value_pairs_item_ok);
//@     reveal(value_same);
//@     reveal(value_payload_same);
//@     reveal(values_same);
//@     reveal(value_set_same);
//@     reveal(value_entries_same);
//@     reveal(value_entries_item_same);
//@     reveal(value_pairs_same);
//@     reveal(value_pairs_item_same);
//@ }

pub(crate) fn encode_ty(value: &Type, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError>
//@ ensures
//@     ty_ok(*value, depth.left()) ==> result is Ok,
//@     result is Ok ==> ty_ok(*value, depth.left()),
//@     result is Ok ==> final(out)@ == old(out)@ + ty_form(*value),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof { lemma_ty_ok(*value, levels); lemma_ty_form(*value); }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    match value {
        Type::Bool => {
            out.push(b'\x00');
        }
        Type::Int => {
            out.push(b'\x01');
        }
        Type::Text => {
            out.push(b'\x02');
        }
        Type::Time => {
            out.push(b'\x03');
        }
        Type::Milliseconds => {
            out.push(b'\x04');
        }
        Type::Blob => {
            out.push(b'\x05');
        }
        Type::Record(p0) => {
            out.push(b'\x06');
            encode_ty_entries(&p0.entries, out, below.child())?;
        }
        Type::List(p0) => {
            out.push(b'\x07');
            encode_ty(p0, out, below.child())?;
        }
        Type::Set(p0) => {
            out.push(b'\x08');
            encode_ty(p0, out, below.child())?;
        }
        Type::Map(p0, p1) => {
            out.push(b'\x09');
            encode_ty(p0, out, below.child())?;
            encode_ty(p1, out, below.child())?;
        }
        Type::Sum(p0) => {
            out.push(b'\x0a');
            encode_variant_entries(&p0.entries, out, below.child())?;
        }
        Type::Id(p0) => {
            out.push(b'\x0b');
            p0.encode(out, below.child())?;
        }
        Type::ForeignId(p0) => {
            out.push(b'\x0c');
            p0.encode(out, below.child())?;
        }
        Type::User => {
            out.push(b'\x0d');
        }
        Type::Principal => {
            out.push(b'\x0e');
        }
    }
    //@ assert(final(out)@ =~= old(out)@ + ty_form(*value));
    Ok(())
}

pub(crate) fn decode_ty(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Type, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && ty_ok(found, depth.left())
//@         && input@.subrange(at as int, next as int) == ty_form(found),
//@     forall|other: Type| ty_ok(other, depth.left()) && #[trigger] holds_at(input@, at as int, ty_form(other))
//@         ==> (result matches Ok((found, next)) && ty_same(found, other) && next == at + ty_form(other).len()),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
    //@         implies levels > 0 && at < input@.len() by {
    //@         lemma_ty_at(input@, at as int, other, levels);
    //@     }
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    let (tag, n0) = read_byte(input, at)?;
    //@ proof { lemma_byte_form(input@, at as int); }
    match tag {
        b'\x00' => {
            //@ proof {
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies match other { Type::Bool => ty_form(other).len() == 1, _ => false } by {
            //@         lemma_ty_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let found = Type::Bool;
            //@ proof {
            //@     lemma_ty_form(found);
            //@     lemma_ty_ok(found, levels);
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies ty_same(found, other) by {
            //@         lemma_ty_same(found, other);
            //@     }
            //@ }
            Ok((found, n0))
        }
        b'\x01' => {
            //@ proof {
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies match other { Type::Int => ty_form(other).len() == 1, _ => false } by {
            //@         lemma_ty_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let found = Type::Int;
            //@ proof {
            //@     lemma_ty_form(found);
            //@     lemma_ty_ok(found, levels);
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies ty_same(found, other) by {
            //@         lemma_ty_same(found, other);
            //@     }
            //@ }
            Ok((found, n0))
        }
        b'\x02' => {
            //@ proof {
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies match other { Type::Text => ty_form(other).len() == 1, _ => false } by {
            //@         lemma_ty_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let found = Type::Text;
            //@ proof {
            //@     lemma_ty_form(found);
            //@     lemma_ty_ok(found, levels);
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies ty_same(found, other) by {
            //@         lemma_ty_same(found, other);
            //@     }
            //@ }
            Ok((found, n0))
        }
        b'\x03' => {
            //@ proof {
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies match other { Type::Time => ty_form(other).len() == 1, _ => false } by {
            //@         lemma_ty_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let found = Type::Time;
            //@ proof {
            //@     lemma_ty_form(found);
            //@     lemma_ty_ok(found, levels);
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies ty_same(found, other) by {
            //@         lemma_ty_same(found, other);
            //@     }
            //@ }
            Ok((found, n0))
        }
        b'\x04' => {
            //@ proof {
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies match other { Type::Milliseconds => ty_form(other).len() == 1, _ => false } by {
            //@         lemma_ty_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let found = Type::Milliseconds;
            //@ proof {
            //@     lemma_ty_form(found);
            //@     lemma_ty_ok(found, levels);
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies ty_same(found, other) by {
            //@         lemma_ty_same(found, other);
            //@     }
            //@ }
            Ok((found, n0))
        }
        b'\x05' => {
            //@ proof {
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies match other { Type::Blob => ty_form(other).len() == 1, _ => false } by {
            //@         lemma_ty_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let found = Type::Blob;
            //@ proof {
            //@     lemma_ty_form(found);
            //@     lemma_ty_ok(found, levels);
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies ty_same(found, other) by {
            //@         lemma_ty_same(found, other);
            //@     }
            //@ }
            Ok((found, n0))
        }
        b'\x06' => {
            //@ proof {
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies match other { Type::Record(p0) => holds_at(input@, at + 1, ty_entries_form(p0.entries)) && ty_entries_ok(p0.entries, (levels - 1) as nat) && ty_form(other).len() == 1 + (ty_entries_form(p0.entries)).len(), _ => false } by {
            //@         lemma_ty_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = decode_ty_entries(input, n0, below.child())?;
            let found = Type::Record(SortedMap { entries: got_p0 });
            //@ proof {
            //@     lemma_ty_form(found);
            //@     lemma_ty_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies ty_same(found, other) by {
            //@         lemma_ty_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x07' => {
            //@ proof {
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies match other { Type::List(p0) => holds_at(input@, at + 1, ty_form(*p0)) && ty_ok(*p0, (levels - 1) as nat) && ty_form(other).len() == 1 + (ty_form(*p0)).len(), _ => false } by {
            //@         lemma_ty_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = decode_ty(input, n0, below.child())?;
            let found = Type::List(Box::new(got_p0));
            //@ proof {
            //@     lemma_ty_form(found);
            //@     lemma_ty_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies ty_same(found, other) by {
            //@         lemma_ty_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x08' => {
            //@ proof {
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies match other { Type::Set(p0) => holds_at(input@, at + 1, ty_form(*p0)) && ty_ok(*p0, (levels - 1) as nat) && ty_form(other).len() == 1 + (ty_form(*p0)).len(), _ => false } by {
            //@         lemma_ty_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = decode_ty(input, n0, below.child())?;
            let found = Type::Set(Box::new(got_p0));
            //@ proof {
            //@     lemma_ty_form(found);
            //@     lemma_ty_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies ty_same(found, other) by {
            //@         lemma_ty_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x09' => {
            //@ proof {
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies match other { Type::Map(p0, p1) => holds_at(input@, at + 1, ty_form(*p0)) && holds_at(input@, at + 1 + (ty_form(*p0)).len(), ty_form(*p1)) && ty_ok(*p0, (levels - 1) as nat) && ty_ok(*p1, (levels - 1) as nat) && ty_form(other).len() == 1 + (ty_form(*p0)).len() + (ty_form(*p1)).len(), _ => false } by {
            //@         lemma_ty_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = decode_ty(input, n0, below.child())?;
            let (got_p1, n2) = decode_ty(input, n1, below.child())?;
            let found = Type::Map(Box::new(got_p0), Box::new(got_p1));
            //@ proof {
            //@     lemma_ty_form(found);
            //@     lemma_ty_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies ty_same(found, other) by {
            //@         lemma_ty_same(found, other);
            //@     }
            //@ }
            Ok((found, n2))
        }
        b'\x0a' => {
            //@ proof {
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies match other { Type::Sum(p0) => holds_at(input@, at + 1, variant_entries_form(p0.entries)) && variant_entries_ok(p0.entries, (levels - 1) as nat) && ty_form(other).len() == 1 + (variant_entries_form(p0.entries)).len(), _ => false } by {
            //@         lemma_ty_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = decode_variant_entries(input, n0, below.child())?;
            let found = Type::Sum(SortedMap { entries: got_p0 });
            //@ proof {
            //@     lemma_ty_form(found);
            //@     lemma_ty_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies ty_same(found, other) by {
            //@         lemma_ty_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x0b' => {
            //@ proof {
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies match other { Type::Id(p0) => holds_at(input@, at + 1, p0.encoded()) && p0.is_value((levels - 1) as nat) && ty_form(other).len() == 1 + (p0.encoded()).len(), _ => false } by {
            //@         lemma_ty_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = Name::decode(input, n0, below.child())?;
            let found = Type::Id(got_p0);
            //@ proof {
            //@     lemma_ty_form(found);
            //@     lemma_ty_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies ty_same(found, other) by {
            //@         lemma_ty_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x0c' => {
            //@ proof {
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies match other { Type::ForeignId(p0) => holds_at(input@, at + 1, p0.encoded()) && p0.is_value((levels - 1) as nat) && ty_form(other).len() == 1 + (p0.encoded()).len(), _ => false } by {
            //@         lemma_ty_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = Name::decode(input, n0, below.child())?;
            let found = Type::ForeignId(got_p0);
            //@ proof {
            //@     lemma_ty_form(found);
            //@     lemma_ty_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies ty_same(found, other) by {
            //@         lemma_ty_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x0d' => {
            //@ proof {
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies match other { Type::User => ty_form(other).len() == 1, _ => false } by {
            //@         lemma_ty_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let found = Type::User;
            //@ proof {
            //@     lemma_ty_form(found);
            //@     lemma_ty_ok(found, levels);
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies ty_same(found, other) by {
            //@         lemma_ty_same(found, other);
            //@     }
            //@ }
            Ok((found, n0))
        }
        b'\x0e' => {
            //@ proof {
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies match other { Type::Principal => ty_form(other).len() == 1, _ => false } by {
            //@         lemma_ty_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let found = Type::Principal;
            //@ proof {
            //@     lemma_ty_form(found);
            //@     lemma_ty_ok(found, levels);
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies ty_same(found, other) by {
            //@         lemma_ty_same(found, other);
            //@     }
            //@ }
            Ok((found, n0))
        }
        _ => {
            //@ proof {
            //@     assert forall|other: Type| ty_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_form(other))
            //@         implies false by {
            //@         lemma_ty_at(input@, at as int, other, levels);
            //@     }
            //@ }
            Err(InputError::Malformed {
                reading: "a value type",
            })
        }
    }
}

pub(crate) fn encode_ty_option(value: &Option<Type>, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError>
//@ ensures
//@     ty_option_ok(*value, depth.left()) ==> result is Ok,
//@     result is Ok ==> ty_option_ok(*value, depth.left()),
//@     result is Ok ==> final(out)@ == old(out)@ + ty_option_form(*value),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof { lemma_ty_option_ok(*value, levels); lemma_ty_option_form(*value); }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    match value {
        Option::None => {
            out.push(b'\x00');
        }
        Option::Some(p0) => {
            out.push(b'\x01');
            encode_ty(p0, out, below.child())?;
        }
    }
    //@ assert(final(out)@ =~= old(out)@ + ty_option_form(*value));
    Ok(())
}

pub(crate) fn decode_ty_option(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Option<Type>, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && ty_option_ok(found, depth.left())
//@         && input@.subrange(at as int, next as int) == ty_option_form(found),
//@     forall|other: Option<Type>| ty_option_ok(other, depth.left()) && #[trigger] holds_at(input@, at as int, ty_option_form(other))
//@         ==> (result matches Ok((found, next)) && ty_option_same(found, other) && next == at + ty_option_form(other).len()),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     assert forall|other: Option<Type>| ty_option_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_option_form(other))
    //@         implies levels > 0 && at < input@.len() by {
    //@         lemma_ty_option_at(input@, at as int, other, levels);
    //@     }
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    let (tag, n0) = read_byte(input, at)?;
    //@ proof { lemma_byte_form(input@, at as int); }
    match tag {
        b'\x00' => {
            //@ proof {
            //@     assert forall|other: Option<Type>| ty_option_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_option_form(other))
            //@         implies match other { Option::None => ty_option_form(other).len() == 1, _ => false } by {
            //@         lemma_ty_option_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let found = Option::None;
            //@ proof {
            //@     lemma_ty_option_form(found);
            //@     lemma_ty_option_ok(found, levels);
            //@     assert forall|other: Option<Type>| ty_option_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_option_form(other))
            //@         implies ty_option_same(found, other) by {
            //@         lemma_ty_option_same(found, other);
            //@     }
            //@ }
            Ok((found, n0))
        }
        b'\x01' => {
            //@ proof {
            //@     assert forall|other: Option<Type>| ty_option_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_option_form(other))
            //@         implies match other { Option::Some(p0) => holds_at(input@, at + 1, ty_form(p0)) && ty_ok(p0, (levels - 1) as nat) && ty_option_form(other).len() == 1 + (ty_form(p0)).len(), _ => false } by {
            //@         lemma_ty_option_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = decode_ty(input, n0, below.child())?;
            let found = Option::Some(got_p0);
            //@ proof {
            //@     lemma_ty_option_form(found);
            //@     lemma_ty_option_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Option<Type>| ty_option_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_option_form(other))
            //@         implies ty_option_same(found, other) by {
            //@         lemma_ty_option_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        _ => {
            //@ proof {
            //@     assert forall|other: Option<Type>| ty_option_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_option_form(other))
            //@         implies false by {
            //@         lemma_ty_option_at(input@, at as int, other, levels);
            //@     }
            //@ }
            Err(InputError::Malformed {
                reading: "a variant's payload type",
            })
        }
    }
}

pub(crate) fn encode_value(value: &Value, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError>
//@ ensures
//@     value_ok(*value, depth.left()) ==> result is Ok,
//@     result is Ok ==> value_ok(*value, depth.left()),
//@     result is Ok ==> final(out)@ == old(out)@ + value_form(*value),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof { lemma_value_ok(*value, levels); lemma_value_form(*value); }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    match value {
        Value::Bool(p0) => {
            out.push(b'\x00');
            p0.encode(out, below.child())?;
        }
        Value::Int(p0) => {
            out.push(b'\x01');
            p0.encode(out, below.child())?;
        }
        Value::Text(p0) => {
            out.push(b'\x02');
            p0.encode(out, below.child())?;
        }
        Value::Time(p0) => {
            out.push(b'\x03');
            p0.encode(out, below.child())?;
        }
        Value::Milliseconds(p0) => {
            out.push(b'\x04');
            p0.encode(out, below.child())?;
        }
        Value::Blob(p0) => {
            out.push(b'\x05');
            p0.encode(out, below.child())?;
        }
        Value::Record(p0) => {
            out.push(b'\x06');
            encode_value_entries(&p0.entries, out, below.child())?;
        }
        Value::List(p0) => {
            out.push(b'\x07');
            encode_values(p0, out, below.child())?;
        }
        Value::Set(p0) => {
            out.push(b'\x08');
            encode_value_set(&p0.items, out, below.child())?;
        }
        Value::Map(p0) => {
            out.push(b'\x09');
            encode_value_pairs(&p0.entries, out, below.child())?;
        }
        Value::Sum { variant, payload } => {
            out.push(b'\x0a');
            variant.encode(out, below.child())?;
            encode_value_payload(payload, out, below.child())?;
        }
        Value::Id { record, id } => {
            out.push(b'\x0b');
            record.encode(out, below.child())?;
            id.encode(out, below.child())?;
        }
        Value::ForeignId { alias, id } => {
            out.push(b'\x0c');
            alias.encode(out, below.child())?;
            id.encode(out, below.child())?;
        }
        Value::User(p0) => {
            out.push(b'\x0d');
            p0.encode(out, below.child())?;
        }
        Value::Principal(p0) => {
            out.push(b'\x0e');
            p0.encode(out, below.child())?;
        }
    }
    //@ assert(final(out)@ =~= old(out)@ + value_form(*value));
    Ok(())
}

pub(crate) fn decode_value(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Value, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && value_ok(found, depth.left())
//@         && input@.subrange(at as int, next as int) == value_form(found),
//@     forall|other: Value| value_ok(other, depth.left()) && #[trigger] holds_at(input@, at as int, value_form(other))
//@         ==> (result matches Ok((found, next)) && value_same(found, other) && next == at + value_form(other).len()),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
    //@         implies levels > 0 && at < input@.len() by {
    //@         lemma_value_at(input@, at as int, other, levels);
    //@     }
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    let (tag, n0) = read_byte(input, at)?;
    //@ proof { lemma_byte_form(input@, at as int); }
    match tag {
        b'\x00' => {
            //@ proof {
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies match other { Value::Bool(p0) => holds_at(input@, at + 1, p0.encoded()) && p0.is_value((levels - 1) as nat) && value_form(other).len() == 1 + (p0.encoded()).len(), _ => false } by {
            //@         lemma_value_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = bool::decode(input, n0, below.child())?;
            let found = Value::Bool(got_p0);
            //@ proof {
            //@     lemma_value_form(found);
            //@     lemma_value_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies value_same(found, other) by {
            //@         lemma_value_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x01' => {
            //@ proof {
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies match other { Value::Int(p0) => holds_at(input@, at + 1, p0.encoded()) && p0.is_value((levels - 1) as nat) && value_form(other).len() == 1 + (p0.encoded()).len(), _ => false } by {
            //@         lemma_value_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = Int::decode(input, n0, below.child())?;
            let found = Value::Int(got_p0);
            //@ proof {
            //@     lemma_value_form(found);
            //@     lemma_value_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies value_same(found, other) by {
            //@         lemma_value_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x02' => {
            //@ proof {
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies match other { Value::Text(p0) => holds_at(input@, at + 1, p0.encoded()) && p0.is_value((levels - 1) as nat) && value_form(other).len() == 1 + (p0.encoded()).len(), _ => false } by {
            //@         lemma_value_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = Text::decode(input, n0, below.child())?;
            let found = Value::Text(got_p0);
            //@ proof {
            //@     lemma_value_form(found);
            //@     lemma_value_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies value_same(found, other) by {
            //@         lemma_value_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x03' => {
            //@ proof {
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies match other { Value::Time(p0) => holds_at(input@, at + 1, p0.encoded()) && p0.is_value((levels - 1) as nat) && value_form(other).len() == 1 + (p0.encoded()).len(), _ => false } by {
            //@         lemma_value_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = Time::decode(input, n0, below.child())?;
            let found = Value::Time(got_p0);
            //@ proof {
            //@     lemma_value_form(found);
            //@     lemma_value_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies value_same(found, other) by {
            //@         lemma_value_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x04' => {
            //@ proof {
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies match other { Value::Milliseconds(p0) => holds_at(input@, at + 1, p0.encoded()) && p0.is_value((levels - 1) as nat) && value_form(other).len() == 1 + (p0.encoded()).len(), _ => false } by {
            //@         lemma_value_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = Int::decode(input, n0, below.child())?;
            let found = Value::Milliseconds(got_p0);
            //@ proof {
            //@     lemma_value_form(found);
            //@     lemma_value_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies value_same(found, other) by {
            //@         lemma_value_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x05' => {
            //@ proof {
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies match other { Value::Blob(p0) => holds_at(input@, at + 1, p0.encoded()) && p0.is_value((levels - 1) as nat) && value_form(other).len() == 1 + (p0.encoded()).len(), _ => false } by {
            //@         lemma_value_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = Blob::decode(input, n0, below.child())?;
            let found = Value::Blob(got_p0);
            //@ proof {
            //@     lemma_value_form(found);
            //@     lemma_value_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies value_same(found, other) by {
            //@         lemma_value_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x06' => {
            //@ proof {
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies match other { Value::Record(p0) => holds_at(input@, at + 1, value_entries_form(p0.entries)) && value_entries_ok(p0.entries, (levels - 1) as nat) && value_form(other).len() == 1 + (value_entries_form(p0.entries)).len(), _ => false } by {
            //@         lemma_value_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = decode_value_entries(input, n0, below.child())?;
            let found = Value::Record(SortedMap { entries: got_p0 });
            //@ proof {
            //@     lemma_value_form(found);
            //@     lemma_value_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies value_same(found, other) by {
            //@         lemma_value_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x07' => {
            //@ proof {
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies match other { Value::List(p0) => holds_at(input@, at + 1, values_form(p0)) && values_ok(p0, (levels - 1) as nat) && value_form(other).len() == 1 + (values_form(p0)).len(), _ => false } by {
            //@         lemma_value_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = decode_values(input, n0, below.child())?;
            let found = Value::List(got_p0);
            //@ proof {
            //@     lemma_value_form(found);
            //@     lemma_value_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies value_same(found, other) by {
            //@         lemma_value_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x08' => {
            //@ proof {
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies match other { Value::Set(p0) => holds_at(input@, at + 1, value_set_form(p0.items)) && value_set_ok(p0.items, (levels - 1) as nat) && value_form(other).len() == 1 + (value_set_form(p0.items)).len(), _ => false } by {
            //@         lemma_value_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = decode_value_set(input, n0, below.child())?;
            let found = Value::Set(SortedSet { items: got_p0 });
            //@ proof {
            //@     lemma_value_form(found);
            //@     lemma_value_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies value_same(found, other) by {
            //@         lemma_value_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x09' => {
            //@ proof {
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies match other { Value::Map(p0) => holds_at(input@, at + 1, value_pairs_form(p0.entries)) && value_pairs_ok(p0.entries, (levels - 1) as nat) && value_form(other).len() == 1 + (value_pairs_form(p0.entries)).len(), _ => false } by {
            //@         lemma_value_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = decode_value_pairs(input, n0, below.child())?;
            let found = Value::Map(SortedMap { entries: got_p0 });
            //@ proof {
            //@     lemma_value_form(found);
            //@     lemma_value_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies value_same(found, other) by {
            //@         lemma_value_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x0a' => {
            //@ proof {
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies match other { Value::Sum { variant, payload } => holds_at(input@, at + 1, variant.encoded()) && holds_at(input@, at + 1 + (variant.encoded()).len(), value_payload_form(payload)) && variant.is_value((levels - 1) as nat) && value_payload_ok(payload, (levels - 1) as nat) && value_form(other).len() == 1 + (variant.encoded()).len() + (value_payload_form(payload)).len(), _ => false } by {
            //@         lemma_value_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_variant, n1) = Name::decode(input, n0, below.child())?;
            let (got_payload, n2) = decode_value_payload(input, n1, below.child())?;
            let found = Value::Sum {
                variant: got_variant,
                payload: got_payload,
            };
            //@ proof {
            //@     lemma_value_form(found);
            //@     lemma_value_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies value_same(found, other) by {
            //@         lemma_value_same(found, other);
            //@     }
            //@ }
            Ok((found, n2))
        }
        b'\x0b' => {
            //@ proof {
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies match other { Value::Id { record, id } => holds_at(input@, at + 1, record.encoded()) && holds_at(input@, at + 1 + (record.encoded()).len(), id.encoded()) && record.is_value((levels - 1) as nat) && id.is_value((levels - 1) as nat) && value_form(other).len() == 1 + (record.encoded()).len() + (id.encoded()).len(), _ => false } by {
            //@         lemma_value_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_record, n1) = Name::decode(input, n0, below.child())?;
            let (got_id, n2) = OpaqueId::decode(input, n1, below.child())?;
            let found = Value::Id {
                record: got_record,
                id: got_id,
            };
            //@ proof {
            //@     lemma_value_form(found);
            //@     lemma_value_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies value_same(found, other) by {
            //@         lemma_value_same(found, other);
            //@     }
            //@ }
            Ok((found, n2))
        }
        b'\x0c' => {
            //@ proof {
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies match other { Value::ForeignId { alias, id } => holds_at(input@, at + 1, alias.encoded()) && holds_at(input@, at + 1 + (alias.encoded()).len(), id.encoded()) && alias.is_value((levels - 1) as nat) && id.is_value((levels - 1) as nat) && value_form(other).len() == 1 + (alias.encoded()).len() + (id.encoded()).len(), _ => false } by {
            //@         lemma_value_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_alias, n1) = Name::decode(input, n0, below.child())?;
            let (got_id, n2) = OpaqueId::decode(input, n1, below.child())?;
            let found = Value::ForeignId {
                alias: got_alias,
                id: got_id,
            };
            //@ proof {
            //@     lemma_value_form(found);
            //@     lemma_value_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies value_same(found, other) by {
            //@         lemma_value_same(found, other);
            //@     }
            //@ }
            Ok((found, n2))
        }
        b'\x0d' => {
            //@ proof {
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies match other { Value::User(p0) => holds_at(input@, at + 1, p0.encoded()) && p0.is_value((levels - 1) as nat) && value_form(other).len() == 1 + (p0.encoded()).len(), _ => false } by {
            //@         lemma_value_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = OpaqueId::decode(input, n0, below.child())?;
            let found = Value::User(got_p0);
            //@ proof {
            //@     lemma_value_form(found);
            //@     lemma_value_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies value_same(found, other) by {
            //@         lemma_value_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x0e' => {
            //@ proof {
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies match other { Value::Principal(p0) => holds_at(input@, at + 1, p0.encoded()) && p0.is_value((levels - 1) as nat) && value_form(other).len() == 1 + (p0.encoded()).len(), _ => false } by {
            //@         lemma_value_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = Principal::decode(input, n0, below.child())?;
            let found = Value::Principal(got_p0);
            //@ proof {
            //@     lemma_value_form(found);
            //@     lemma_value_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies value_same(found, other) by {
            //@         lemma_value_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        _ => {
            //@ proof {
            //@     assert forall|other: Value| value_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_form(other))
            //@         implies false by {
            //@         lemma_value_at(input@, at as int, other, levels);
            //@     }
            //@ }
            Err(InputError::Malformed { reading: "a value" })
        }
    }
}

pub(crate) fn encode_value_payload(
    value: &Option<Box<Value>>,
    out: &mut Vec<u8>,
    depth: DepthLeft,
) -> Result<(), InputError>
//@ ensures
//@     value_payload_ok(*value, depth.left()) ==> result is Ok,
//@     result is Ok ==> value_payload_ok(*value, depth.left()),
//@     result is Ok ==> final(out)@ == old(out)@ + value_payload_form(*value),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof { lemma_value_payload_ok(*value, levels); lemma_value_payload_form(*value); }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    match value {
        Option::None => {
            out.push(b'\x00');
        }
        Option::Some(p0) => {
            out.push(b'\x01');
            encode_value(p0, out, below.child())?;
        }
    }
    //@ assert(final(out)@ =~= old(out)@ + value_payload_form(*value));
    Ok(())
}

pub(crate) fn decode_value_payload(
    input: &[u8],
    at: usize,
    depth: DepthLeft,
) -> Result<(Option<Box<Value>>, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && value_payload_ok(found, depth.left())
//@         && input@.subrange(at as int, next as int) == value_payload_form(found),
//@     forall|other: Option<Box<Value>>| value_payload_ok(other, depth.left()) && #[trigger] holds_at(input@, at as int, value_payload_form(other))
//@         ==> (result matches Ok((found, next)) && value_payload_same(found, other) && next == at + value_payload_form(other).len()),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     assert forall|other: Option<Box<Value>>| value_payload_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_payload_form(other))
    //@         implies levels > 0 && at < input@.len() by {
    //@         lemma_value_payload_at(input@, at as int, other, levels);
    //@     }
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    let (tag, n0) = read_byte(input, at)?;
    //@ proof { lemma_byte_form(input@, at as int); }
    match tag {
        b'\x00' => {
            //@ proof {
            //@     assert forall|other: Option<Box<Value>>| value_payload_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_payload_form(other))
            //@         implies match other { Option::None => value_payload_form(other).len() == 1, _ => false } by {
            //@         lemma_value_payload_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let found = Option::None;
            //@ proof {
            //@     lemma_value_payload_form(found);
            //@     lemma_value_payload_ok(found, levels);
            //@     assert forall|other: Option<Box<Value>>| value_payload_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_payload_form(other))
            //@         implies value_payload_same(found, other) by {
            //@         lemma_value_payload_same(found, other);
            //@     }
            //@ }
            Ok((found, n0))
        }
        b'\x01' => {
            //@ proof {
            //@     assert forall|other: Option<Box<Value>>| value_payload_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_payload_form(other))
            //@         implies match other { Option::Some(p0) => holds_at(input@, at + 1, value_form(*p0)) && value_ok(*p0, (levels - 1) as nat) && value_payload_form(other).len() == 1 + (value_form(*p0)).len(), _ => false } by {
            //@         lemma_value_payload_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = decode_value(input, n0, below.child())?;
            let found = Option::Some(Box::new(got_p0));
            //@ proof {
            //@     lemma_value_payload_form(found);
            //@     lemma_value_payload_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Option<Box<Value>>| value_payload_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_payload_form(other))
            //@         implies value_payload_same(found, other) by {
            //@         lemma_value_payload_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        _ => {
            //@ proof {
            //@     assert forall|other: Option<Box<Value>>| value_payload_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_payload_form(other))
            //@         implies false by {
            //@         lemma_value_payload_at(input@, at as int, other, levels);
            //@     }
            //@ }
            Err(InputError::Malformed {
                reading: "a sum's payload",
            })
        }
    }
}

pub(crate) fn encode_ty_entries(
    list: &Vec<(Name, Type)>,
    out: &mut Vec<u8>,
    depth: DepthLeft,
) -> Result<(), InputError>
//@ ensures
//@     ty_entries_ok(*list, depth.left()) ==> result is Ok,
//@     result is Ok ==> ty_entries_ok(*list, depth.left()),
//@     result is Ok ==> final(out)@ == old(out)@ + ty_entries_form(*list),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     lemma_ty_entries_form(*list);
    //@     lemma_ty_entries_ok(*list, levels);
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    write_count(list.len(), out);
    //@ let ghost head = out@;
    let mut done: usize = 0;
    let (mut key_from, mut key_to) = (out.len(), out.len());
    //@ proof {
    //@     assert(ty_entries_forms(*list).take(0) =~= Seq::<Seq<u8>>::empty());
    //@     assert(head + Seq::<u8>::empty() =~= head);
    //@ }
    while done < list.len()
    //@ invariant
    //@     done <= list@.len(),
    //@     levels == depth.left(),
    //@     levels == below.left() + 1,
    //@     ((levels - 1) as nat) == below.left(),
    //@     ty_entries_form(*list) == highest_first(list@.len() as u64) + joined(ty_entries_forms(*list)),
    //@     ty_entries_forms(*list).len() == list@.len(),
    //@     forall|i: int| 0 <= i < list@.len() ==> #[trigger] ty_entries_forms(*list)[i] == list@[i].0.encoded() + ty_form(list@[i].1),
    //@     ty_entries_ok(*list, levels) ==> forall|i: int| 0 <= i < list@.len() ==> #[trigger] ty_entries_item_ok(list@[i], below.left()),
    //@     forall|i: int| 0 <= i < done ==> #[trigger] ty_entries_item_ok(list@[i], below.left()),
    //@     ty_entries_ok(*list, levels) ==> ty_entries_ascend(*list),
    //@     forall|i: int| #![trigger list@[i]] 0 < i < done ==> form_less(list@[i - 1].0.encoded(), list@[i].0.encoded()),
    //@     key_from <= key_to <= out@.len(),
    //@     done > 0 ==> out@.subrange(key_from as int, key_to as int) == list@[done - 1].0.encoded(),
    //@     out@ == head + joined(ty_entries_forms(*list).take(done as int)),
    //@     head == old(out)@ + highest_first(list@.len() as u64),
    //@ decreases list@.len() - done,
    {
        //@ proof {
        //@     if ty_entries_ok(*list, levels) {
        //@         assert(ty_entries_item_ok(list@[done as int], below.left()));
        //@     }
        //@     lemma_ty_entries_item(list@[done as int], below.left(), list@[done as int], list@[done as int]);
        //@ }
        match list.as_slice().get(done) {
            Some(entry) => {
                //@ let ghost before = out@;
                let from = out.len();
                entry.0.encode(out, below.child())?;
                let to = out.len();
                //@ proof {
                //@     lemma_appended_range(before, list@[done as int].0.encoded());
                //@     if done > 0 { lemma_range_stays(before, list@[done as int].0.encoded(), key_from as int, key_to as int); }
                //@ }
                if done > 0 && !forms_ascend(out.as_slice(), key_from, key_to, from, to) {
                    return Err(InputError::Malformed {
                        reading: "a record type's order",
                    });
                }
                //@ let ghost keyed = out@;
                encode_ty(&entry.1, out, below.child())?;
                //@ proof { lemma_range_stays(keyed, ty_form(list@[done as int].1), from as int, to as int); }
                key_from = from;
                key_to = to;
            }
            None => {
                return Err(InputError::Malformed {
                    reading: "a record type",
                });
            }
        }
        //@ proof {
        //@     lemma_joined_step(ty_entries_forms(*list), done as int);
        //@     assert(ty_entries_forms(*list)[done as int] == list@[done as int].0.encoded() + ty_form(list@[done as int].1));
        //@     assert(out@ =~= head + joined(ty_entries_forms(*list).take(done + 1)));
        //@ }
        done = done.saturating_add(1);
    }
    //@ assert(ty_entries_forms(*list).take(done as int) =~= ty_entries_forms(*list));
    //@ assert(ty_entries_ascend(*list));
    //@ assert(final(out)@ =~= old(out)@ + ty_entries_form(*list));
    Ok(())
}

pub(crate) fn decode_ty_entries(
    input: &[u8],
    at: usize,
    depth: DepthLeft,
) -> Result<(Vec<(Name, Type)>, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && ty_entries_ok(found, depth.left())
//@         && input@.subrange(at as int, next as int) == ty_entries_form(found),
//@     forall|other: Vec<(Name, Type)>| ty_entries_ok(other, depth.left()) && #[trigger] holds_at(input@, at as int, ty_entries_form(other))
//@         ==> (result matches Ok((found, next)) && ty_entries_same(found, other) && next == at + ty_entries_form(other).len()),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     assert forall|other: Vec<(Name, Type)>| #[trigger] ty_entries_ok(other, levels) implies levels > 0 by {
    //@         lemma_ty_entries_ok(other, levels);
    //@     }
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    //@ proof {
    //@     assert forall|other: Vec<(Name, Type)>| #[trigger] holds_at(input@, at as int, ty_entries_form(other))
    //@         implies holds_at(input@, at as int, highest_first(other@.len() as u64))
    //@             && holds_at(input@, at + 8, joined(ty_entries_forms(other))) by {
    //@         lemma_ty_entries_form(other);
    //@         lemma_holds_at_both(input@, at as int, highest_first(other@.len() as u64), joined(ty_entries_forms(other)));
    //@     }
    //@ }
    let (count, mut next) = read_u64(input, at)?;
    //@ let ghost start = next;
    let mut items: Vec<(Name, Type)> = Vec::new();
    let mut done: u64 = 0;
    let (mut key_from, mut key_to) = (next, next);
    //@ proof {
    //@     lemma_ty_entries_form(items);
    //@     assert(input@.subrange(start as int, next as int) =~= seq![]);
    //@     assert(ty_entries_forms(items) =~= Seq::<Seq<u8>>::empty());
    //@     assert forall|other: Vec<(Name, Type)>| ty_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_entries_form(other))
    //@         implies other@.len() == count && next == start + joined(ty_entries_forms(other).take(done as int)).len() by {
    //@         lemma_ty_entries_form(other);
    //@         assert(other.len() <= usize::MAX);
    //@         assert(ty_entries_forms(other).take(0) =~= Seq::<Seq<u8>>::empty());
    //@     }
    //@     assert(ty_entries_ascend(items));
    //@ }
    while done < count
    //@ invariant
    //@     at + 8 == start,
    //@     input@.len() <= usize::MAX,
    //@     done <= count,
    //@     levels == depth.left(),
    //@     levels == below.left() + 1,
    //@     ((levels - 1) as nat) == below.left(),
    //@     items@.len() == done,
    //@     start <= next <= input@.len(),
    //@     key_from <= key_to <= next,
    //@     ty_entries_ascend(items),
    //@     done > 0 ==> input@.subrange(key_from as int, key_to as int) == items@[done - 1].0.encoded(),
    //@     forall|i: int| 0 <= i < items@.len() ==> #[trigger] ty_entries_item_ok(items@[i], below.left()),
    //@     input@.subrange(at as int, start as int) == highest_first(count),
    //@     input@.subrange(start as int, next as int) == joined(ty_entries_forms(items)),
    //@     forall|other: Vec<(Name, Type)>| #[trigger] holds_at(input@, at as int, ty_entries_form(other))
    //@         ==> holds_at(input@, at + 8, joined(ty_entries_forms(other))),
    //@     forall|other: Vec<(Name, Type)>| ty_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_entries_form(other))
    //@         ==> other@.len() == count
    //@             && next == start + joined(ty_entries_forms(other).take(done as int)).len()
    //@             && (done > 0 ==> input@.subrange(key_from as int, key_to as int) == other@[done - 1].0.encoded())
    //@             && forall|i: int| 0 <= i < done ==> #[trigger] ty_entries_item_same(items@[i], other@[i]),
    //@ decreases count - done,
    {
        //@ proof {
        //@     assert forall|other: Vec<(Name, Type)>| ty_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_entries_form(other))
        //@         implies holds_at(input@, next as int, other@[done as int].0.encoded())
        //@             && holds_at(input@, next + (other@[done as int].0.encoded()).len(), ty_form(other@[done as int].1))
        //@             && other@[done as int].0.is_value(below.left()) && ty_ok(other@[done as int].1, below.left())
        //@             && (done > 0 ==> form_less(other@[done - 1].0.encoded(), other@[done as int].0.encoded()))
        //@     by {
        //@         lemma_ty_entries_form(other);
        //@         lemma_ty_entries_ok(other, levels);
        //@         lemma_part_holds(input@, start as int, ty_entries_forms(other), done as int);
        //@         assert(ty_entries_forms(other)[done as int] == other@[done as int].0.encoded() + ty_form(other@[done as int].1));
        //@         lemma_holds_at_both(input@, next as int, other@[done as int].0.encoded(), ty_form(other@[done as int].1));
        //@         lemma_ty_entries_item(other@[done as int], below.left(), other@[done as int], other@[done as int]);
        //@         assert(ty_entries_item_ok(other@[done as int], below.left()));
        //@     }
        //@ }
        let (key, after_key) = Name::decode(input, next, below.child())?;
        if done > 0 && !forms_ascend(input, key_from, key_to, next, after_key) {
            return Err(InputError::Malformed {
                reading: "a record type's order",
            });
        }
        let (value, after_value) = decode_ty(input, after_key, below.child())?;
        //@ proof {
        //@     lemma_subrange_join(input@, next as int, after_key as int, after_value as int);
        //@     lemma_ty_entries_item((key, value), below.left(), (key, value), (key, value));
        //@     lemma_subrange_join(input@, start as int, next as int, after_value as int);
        //@     lemma_ty_entries_form(items);
        //@     assert forall|other: Vec<(Name, Type)>| ty_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_entries_form(other))
        //@         implies after_value == start + joined(ty_entries_forms(other).take(done + 1)).len()
        //@             && input@.subrange(next as int, after_key as int) == other@[done as int].0.encoded()
        //@             && ty_entries_item_same((key, value), other@[done as int])
        //@     by {
        //@         lemma_ty_entries_form(other);
        //@         lemma_joined_step(ty_entries_forms(other), done as int);
        //@         assert(ty_entries_forms(other)[done as int] == other@[done as int].0.encoded() + ty_form(other@[done as int].1));
        //@         lemma_ty_entries_item((key, value), below.left(), (key, value), other@[done as int]);
        //@     }
        //@     assert(ty_entries_item_ok((key, value), below.left()));
        //@ }
        //@ let ghost old_forms = ty_entries_forms(items);
        //@ let ghost before = items@;
        //@ let ghost pushed = (key, value);
        //@ let ghost item_form = key.encoded() + ty_form(value);
        //@ let ghost was_at = done as int;
        items.push((key, value));
        key_from = next;
        key_to = after_key;
        next = after_value;
        done = done.saturating_add(1);
        //@ proof {
        //@     lemma_ty_entries_form(items);
        //@     assert(items@ == before.push(pushed));
        //@     assert(ty_entries_forms(items).drop_last() =~= old_forms);
        //@     assert(ty_entries_forms(items).last() == item_form);
        //@     assert forall|i: int| #![trigger items@[i]] 0 < i < items@.len()
        //@         implies form_less(items@[i - 1].0.encoded(), items@[i].0.encoded()) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i] && items@[i - 1] == before[i - 1]);
        //@         } else {
        //@             assert(items@[i] == pushed && items@[i - 1] == before[i - 1]);
        //@         }
        //@     }
        //@     assert forall|i: int| 0 <= i < items@.len() implies #[trigger] ty_entries_item_ok(items@[i], below.left()) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@     assert forall|other: Vec<(Name, Type)>, i: int| ty_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_entries_form(other)) && 0 <= i < done
        //@         implies #[trigger] ty_entries_item_same(items@[i], other@[i]) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@ }
    }
    //@ proof {
    //@     lemma_ty_entries_form(items);
    //@     lemma_ty_entries_ok(items, levels);
    //@     lemma_subrange_join(input@, at as int, start as int, next as int);
    //@     assert forall|other: Vec<(Name, Type)>| ty_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, ty_entries_form(other))
    //@         implies next == at + ty_entries_form(other).len() && ty_entries_same(items, other) by {
    //@         lemma_ty_entries_form(other);
    //@         lemma_ty_entries_same(items, other);
    //@         assert(ty_entries_forms(other).take(done as int) =~= ty_entries_forms(other));
    //@     }
    //@ }
    Ok((items, next))
}

pub(crate) fn encode_variant_entries(
    list: &Vec<VariantEntry>,
    out: &mut Vec<u8>,
    depth: DepthLeft,
) -> Result<(), InputError>
//@ ensures
//@     variant_entries_ok(*list, depth.left()) ==> result is Ok,
//@     result is Ok ==> variant_entries_ok(*list, depth.left()),
//@     result is Ok ==> final(out)@ == old(out)@ + variant_entries_form(*list),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     lemma_variant_entries_form(*list);
    //@     lemma_variant_entries_ok(*list, levels);
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    write_count(list.len(), out);
    //@ let ghost head = out@;
    let mut done: usize = 0;
    let (mut key_from, mut key_to) = (out.len(), out.len());
    //@ proof {
    //@     assert(variant_entries_forms(*list).take(0) =~= Seq::<Seq<u8>>::empty());
    //@     assert(head + Seq::<u8>::empty() =~= head);
    //@ }
    while done < list.len()
    //@ invariant
    //@     done <= list@.len(),
    //@     levels == depth.left(),
    //@     levels == below.left() + 1,
    //@     ((levels - 1) as nat) == below.left(),
    //@     variant_entries_form(*list) == highest_first(list@.len() as u64) + joined(variant_entries_forms(*list)),
    //@     variant_entries_forms(*list).len() == list@.len(),
    //@     forall|i: int| 0 <= i < list@.len() ==> #[trigger] variant_entries_forms(*list)[i] == list@[i].0.encoded() + ty_option_form(list@[i].1),
    //@     variant_entries_ok(*list, levels) ==> forall|i: int| 0 <= i < list@.len() ==> #[trigger] variant_entries_item_ok(list@[i], below.left()),
    //@     forall|i: int| 0 <= i < done ==> #[trigger] variant_entries_item_ok(list@[i], below.left()),
    //@     variant_entries_ok(*list, levels) ==> variant_entries_ascend(*list),
    //@     forall|i: int| #![trigger list@[i]] 0 < i < done ==> form_less(list@[i - 1].0.encoded(), list@[i].0.encoded()),
    //@     key_from <= key_to <= out@.len(),
    //@     done > 0 ==> out@.subrange(key_from as int, key_to as int) == list@[done - 1].0.encoded(),
    //@     out@ == head + joined(variant_entries_forms(*list).take(done as int)),
    //@     head == old(out)@ + highest_first(list@.len() as u64),
    //@ decreases list@.len() - done,
    {
        //@ proof {
        //@     if variant_entries_ok(*list, levels) {
        //@         assert(variant_entries_item_ok(list@[done as int], below.left()));
        //@     }
        //@     lemma_variant_entries_item(list@[done as int], below.left(), list@[done as int], list@[done as int]);
        //@ }
        match list.as_slice().get(done) {
            Some(entry) => {
                //@ let ghost before = out@;
                let from = out.len();
                entry.0.encode(out, below.child())?;
                let to = out.len();
                //@ proof {
                //@     lemma_appended_range(before, list@[done as int].0.encoded());
                //@     if done > 0 { lemma_range_stays(before, list@[done as int].0.encoded(), key_from as int, key_to as int); }
                //@ }
                if done > 0 && !forms_ascend(out.as_slice(), key_from, key_to, from, to) {
                    return Err(InputError::Malformed {
                        reading: "a sum type's order",
                    });
                }
                //@ let ghost keyed = out@;
                encode_ty_option(&entry.1, out, below.child())?;
                //@ proof { lemma_range_stays(keyed, ty_option_form(list@[done as int].1), from as int, to as int); }
                key_from = from;
                key_to = to;
            }
            None => return Err(InputError::Malformed { reading: "a sum type" }),
        }
        //@ proof {
        //@     lemma_joined_step(variant_entries_forms(*list), done as int);
        //@     assert(variant_entries_forms(*list)[done as int] == list@[done as int].0.encoded() + ty_option_form(list@[done as int].1));
        //@     assert(out@ =~= head + joined(variant_entries_forms(*list).take(done + 1)));
        //@ }
        done = done.saturating_add(1);
    }
    //@ assert(variant_entries_forms(*list).take(done as int) =~= variant_entries_forms(*list));
    //@ assert(variant_entries_ascend(*list));
    //@ assert(final(out)@ =~= old(out)@ + variant_entries_form(*list));
    Ok(())
}

pub(crate) fn decode_variant_entries(
    input: &[u8],
    at: usize,
    depth: DepthLeft,
) -> Result<(Vec<VariantEntry>, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && variant_entries_ok(found, depth.left())
//@         && input@.subrange(at as int, next as int) == variant_entries_form(found),
//@     forall|other: Vec<VariantEntry>| variant_entries_ok(other, depth.left()) && #[trigger] holds_at(input@, at as int, variant_entries_form(other))
//@         ==> (result matches Ok((found, next)) && variant_entries_same(found, other) && next == at + variant_entries_form(other).len()),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     assert forall|other: Vec<VariantEntry>| #[trigger] variant_entries_ok(other, levels) implies levels > 0 by {
    //@         lemma_variant_entries_ok(other, levels);
    //@     }
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    //@ proof {
    //@     assert forall|other: Vec<VariantEntry>| #[trigger] holds_at(input@, at as int, variant_entries_form(other))
    //@         implies holds_at(input@, at as int, highest_first(other@.len() as u64))
    //@             && holds_at(input@, at + 8, joined(variant_entries_forms(other))) by {
    //@         lemma_variant_entries_form(other);
    //@         lemma_holds_at_both(input@, at as int, highest_first(other@.len() as u64), joined(variant_entries_forms(other)));
    //@     }
    //@ }
    let (count, mut next) = read_u64(input, at)?;
    //@ let ghost start = next;
    let mut items: Vec<VariantEntry> = Vec::new();
    let mut done: u64 = 0;
    let (mut key_from, mut key_to) = (next, next);
    //@ proof {
    //@     lemma_variant_entries_form(items);
    //@     assert(input@.subrange(start as int, next as int) =~= seq![]);
    //@     assert(variant_entries_forms(items) =~= Seq::<Seq<u8>>::empty());
    //@     assert forall|other: Vec<VariantEntry>| variant_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, variant_entries_form(other))
    //@         implies other@.len() == count && next == start + joined(variant_entries_forms(other).take(done as int)).len() by {
    //@         lemma_variant_entries_form(other);
    //@         assert(other.len() <= usize::MAX);
    //@         assert(variant_entries_forms(other).take(0) =~= Seq::<Seq<u8>>::empty());
    //@     }
    //@     assert(variant_entries_ascend(items));
    //@ }
    while done < count
    //@ invariant
    //@     at + 8 == start,
    //@     input@.len() <= usize::MAX,
    //@     done <= count,
    //@     levels == depth.left(),
    //@     levels == below.left() + 1,
    //@     ((levels - 1) as nat) == below.left(),
    //@     items@.len() == done,
    //@     start <= next <= input@.len(),
    //@     key_from <= key_to <= next,
    //@     variant_entries_ascend(items),
    //@     done > 0 ==> input@.subrange(key_from as int, key_to as int) == items@[done - 1].0.encoded(),
    //@     forall|i: int| 0 <= i < items@.len() ==> #[trigger] variant_entries_item_ok(items@[i], below.left()),
    //@     input@.subrange(at as int, start as int) == highest_first(count),
    //@     input@.subrange(start as int, next as int) == joined(variant_entries_forms(items)),
    //@     forall|other: Vec<VariantEntry>| #[trigger] holds_at(input@, at as int, variant_entries_form(other))
    //@         ==> holds_at(input@, at + 8, joined(variant_entries_forms(other))),
    //@     forall|other: Vec<VariantEntry>| variant_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, variant_entries_form(other))
    //@         ==> other@.len() == count
    //@             && next == start + joined(variant_entries_forms(other).take(done as int)).len()
    //@             && (done > 0 ==> input@.subrange(key_from as int, key_to as int) == other@[done - 1].0.encoded())
    //@             && forall|i: int| 0 <= i < done ==> #[trigger] variant_entries_item_same(items@[i], other@[i]),
    //@ decreases count - done,
    {
        //@ proof {
        //@     assert forall|other: Vec<VariantEntry>| variant_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, variant_entries_form(other))
        //@         implies holds_at(input@, next as int, other@[done as int].0.encoded())
        //@             && holds_at(input@, next + (other@[done as int].0.encoded()).len(), ty_option_form(other@[done as int].1))
        //@             && other@[done as int].0.is_value(below.left()) && ty_option_ok(other@[done as int].1, below.left())
        //@             && (done > 0 ==> form_less(other@[done - 1].0.encoded(), other@[done as int].0.encoded()))
        //@     by {
        //@         lemma_variant_entries_form(other);
        //@         lemma_variant_entries_ok(other, levels);
        //@         lemma_part_holds(input@, start as int, variant_entries_forms(other), done as int);
        //@         assert(variant_entries_forms(other)[done as int] == other@[done as int].0.encoded() + ty_option_form(other@[done as int].1));
        //@         lemma_holds_at_both(input@, next as int, other@[done as int].0.encoded(), ty_option_form(other@[done as int].1));
        //@         lemma_variant_entries_item(other@[done as int], below.left(), other@[done as int], other@[done as int]);
        //@         assert(variant_entries_item_ok(other@[done as int], below.left()));
        //@     }
        //@ }
        let (key, after_key) = Name::decode(input, next, below.child())?;
        if done > 0 && !forms_ascend(input, key_from, key_to, next, after_key) {
            return Err(InputError::Malformed {
                reading: "a sum type's order",
            });
        }
        let (value, after_value) = decode_ty_option(input, after_key, below.child())?;
        //@ proof {
        //@     lemma_subrange_join(input@, next as int, after_key as int, after_value as int);
        //@     lemma_variant_entries_item((key, value), below.left(), (key, value), (key, value));
        //@     lemma_subrange_join(input@, start as int, next as int, after_value as int);
        //@     lemma_variant_entries_form(items);
        //@     assert forall|other: Vec<VariantEntry>| variant_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, variant_entries_form(other))
        //@         implies after_value == start + joined(variant_entries_forms(other).take(done + 1)).len()
        //@             && input@.subrange(next as int, after_key as int) == other@[done as int].0.encoded()
        //@             && variant_entries_item_same((key, value), other@[done as int])
        //@     by {
        //@         lemma_variant_entries_form(other);
        //@         lemma_joined_step(variant_entries_forms(other), done as int);
        //@         assert(variant_entries_forms(other)[done as int] == other@[done as int].0.encoded() + ty_option_form(other@[done as int].1));
        //@         lemma_variant_entries_item((key, value), below.left(), (key, value), other@[done as int]);
        //@     }
        //@     assert(variant_entries_item_ok((key, value), below.left()));
        //@ }
        //@ let ghost old_forms = variant_entries_forms(items);
        //@ let ghost before = items@;
        //@ let ghost pushed = (key, value);
        //@ let ghost item_form = key.encoded() + ty_option_form(value);
        //@ let ghost was_at = done as int;
        items.push((key, value));
        key_from = next;
        key_to = after_key;
        next = after_value;
        done = done.saturating_add(1);
        //@ proof {
        //@     lemma_variant_entries_form(items);
        //@     assert(items@ == before.push(pushed));
        //@     assert(variant_entries_forms(items).drop_last() =~= old_forms);
        //@     assert(variant_entries_forms(items).last() == item_form);
        //@     assert forall|i: int| #![trigger items@[i]] 0 < i < items@.len()
        //@         implies form_less(items@[i - 1].0.encoded(), items@[i].0.encoded()) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i] && items@[i - 1] == before[i - 1]);
        //@         } else {
        //@             assert(items@[i] == pushed && items@[i - 1] == before[i - 1]);
        //@         }
        //@     }
        //@     assert forall|i: int| 0 <= i < items@.len() implies #[trigger] variant_entries_item_ok(items@[i], below.left()) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@     assert forall|other: Vec<VariantEntry>, i: int| variant_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, variant_entries_form(other)) && 0 <= i < done
        //@         implies #[trigger] variant_entries_item_same(items@[i], other@[i]) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@ }
    }
    //@ proof {
    //@     lemma_variant_entries_form(items);
    //@     lemma_variant_entries_ok(items, levels);
    //@     lemma_subrange_join(input@, at as int, start as int, next as int);
    //@     assert forall|other: Vec<VariantEntry>| variant_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, variant_entries_form(other))
    //@         implies next == at + variant_entries_form(other).len() && variant_entries_same(items, other) by {
    //@         lemma_variant_entries_form(other);
    //@         lemma_variant_entries_same(items, other);
    //@         assert(variant_entries_forms(other).take(done as int) =~= variant_entries_forms(other));
    //@     }
    //@ }
    Ok((items, next))
}

pub(crate) fn encode_values(list: &Vec<Value>, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError>
//@ ensures
//@     values_ok(*list, depth.left()) ==> result is Ok,
//@     result is Ok ==> values_ok(*list, depth.left()),
//@     result is Ok ==> final(out)@ == old(out)@ + values_form(*list),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     lemma_values_form(*list);
    //@     lemma_values_ok(*list, levels);
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    write_count(list.len(), out);
    //@ let ghost head = out@;
    let mut done: usize = 0;
    //@ proof {
    //@     assert(values_forms(*list).take(0) =~= Seq::<Seq<u8>>::empty());
    //@     assert(head + Seq::<u8>::empty() =~= head);
    //@ }
    while done < list.len()
    //@ invariant
    //@     done <= list@.len(),
    //@     levels == depth.left(),
    //@     levels == below.left() + 1,
    //@     ((levels - 1) as nat) == below.left(),
    //@     values_form(*list) == highest_first(list@.len() as u64) + joined(values_forms(*list)),
    //@     values_forms(*list).len() == list@.len(),
    //@     forall|i: int| 0 <= i < list@.len() ==> #[trigger] values_forms(*list)[i] == value_form(list@[i]),
    //@     values_ok(*list, levels) ==> forall|i: int| 0 <= i < list@.len() ==> #[trigger] value_ok(list@[i], below.left()),
    //@     forall|i: int| 0 <= i < done ==> #[trigger] value_ok(list@[i], below.left()),
    //@     out@ == head + joined(values_forms(*list).take(done as int)),
    //@     head == old(out)@ + highest_first(list@.len() as u64),
    //@ decreases list@.len() - done,
    {
        //@ proof {
        //@     if values_ok(*list, levels) {
        //@         assert(value_ok(list@[done as int], below.left()));
        //@     }
        //@ }
        match list.as_slice().get(done) {
            Some(entry) => {
                encode_value(entry, out, below.child())?;
            }
            None => return Err(InputError::Malformed { reading: "a list" }),
        }
        //@ proof {
        //@     lemma_joined_step(values_forms(*list), done as int);
        //@     assert(values_forms(*list)[done as int] == value_form(list@[done as int]));
        //@     assert(out@ =~= head + joined(values_forms(*list).take(done + 1)));
        //@ }
        done = done.saturating_add(1);
    }
    //@ assert(values_forms(*list).take(done as int) =~= values_forms(*list));
    //@ assert(final(out)@ =~= old(out)@ + values_form(*list));
    Ok(())
}

pub(crate) fn decode_values(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Vec<Value>, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && values_ok(found, depth.left())
//@         && input@.subrange(at as int, next as int) == values_form(found),
//@     forall|other: Vec<Value>| values_ok(other, depth.left()) && #[trigger] holds_at(input@, at as int, values_form(other))
//@         ==> (result matches Ok((found, next)) && values_same(found, other) && next == at + values_form(other).len()),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     assert forall|other: Vec<Value>| #[trigger] values_ok(other, levels) implies levels > 0 by {
    //@         lemma_values_ok(other, levels);
    //@     }
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    //@ proof {
    //@     assert forall|other: Vec<Value>| #[trigger] holds_at(input@, at as int, values_form(other))
    //@         implies holds_at(input@, at as int, highest_first(other@.len() as u64))
    //@             && holds_at(input@, at + 8, joined(values_forms(other))) by {
    //@         lemma_values_form(other);
    //@         lemma_holds_at_both(input@, at as int, highest_first(other@.len() as u64), joined(values_forms(other)));
    //@     }
    //@ }
    let (count, mut next) = read_u64(input, at)?;
    //@ let ghost start = next;
    let mut items: Vec<Value> = Vec::new();
    let mut done: u64 = 0;
    //@ proof {
    //@     lemma_values_form(items);
    //@     assert(input@.subrange(start as int, next as int) =~= seq![]);
    //@     assert(values_forms(items) =~= Seq::<Seq<u8>>::empty());
    //@     assert forall|other: Vec<Value>| values_ok(other, levels) && #[trigger] holds_at(input@, at as int, values_form(other))
    //@         implies other@.len() == count && next == start + joined(values_forms(other).take(done as int)).len() by {
    //@         lemma_values_form(other);
    //@         assert(other.len() <= usize::MAX);
    //@         assert(values_forms(other).take(0) =~= Seq::<Seq<u8>>::empty());
    //@     }
    //@ }
    while done < count
    //@ invariant
    //@     at + 8 == start,
    //@     input@.len() <= usize::MAX,
    //@     done <= count,
    //@     levels == depth.left(),
    //@     levels == below.left() + 1,
    //@     ((levels - 1) as nat) == below.left(),
    //@     items@.len() == done,
    //@     start <= next <= input@.len(),
    //@     forall|i: int| 0 <= i < items@.len() ==> #[trigger] value_ok(items@[i], below.left()),
    //@     input@.subrange(at as int, start as int) == highest_first(count),
    //@     input@.subrange(start as int, next as int) == joined(values_forms(items)),
    //@     forall|other: Vec<Value>| #[trigger] holds_at(input@, at as int, values_form(other))
    //@         ==> holds_at(input@, at + 8, joined(values_forms(other))),
    //@     forall|other: Vec<Value>| values_ok(other, levels) && #[trigger] holds_at(input@, at as int, values_form(other))
    //@         ==> other@.len() == count
    //@             && next == start + joined(values_forms(other).take(done as int)).len()
    //@             && forall|i: int| 0 <= i < done ==> #[trigger] value_same(items@[i], other@[i]),
    //@ decreases count - done,
    {
        //@ proof {
        //@     assert forall|other: Vec<Value>| values_ok(other, levels) && #[trigger] holds_at(input@, at as int, values_form(other))
        //@         implies holds_at(input@, next as int, value_form(other@[done as int]))
        //@             && value_ok(other@[done as int], below.left())
        //@     by {
        //@         lemma_values_form(other);
        //@         lemma_values_ok(other, levels);
        //@         lemma_part_holds(input@, start as int, values_forms(other), done as int);
        //@         assert(values_forms(other)[done as int] == value_form(other@[done as int]));
        //@         assert(value_ok(other@[done as int], below.left()));
        //@     }
        //@ }
        let (item, after_item) = decode_value(input, next, below.child())?;
        //@ proof {
        //@     lemma_subrange_join(input@, start as int, next as int, after_item as int);
        //@     lemma_values_form(items);
        //@     assert forall|other: Vec<Value>| values_ok(other, levels) && #[trigger] holds_at(input@, at as int, values_form(other))
        //@         implies after_item == start + joined(values_forms(other).take(done + 1)).len()
        //@             && value_same(item, other@[done as int])
        //@     by {
        //@         lemma_values_form(other);
        //@         lemma_joined_step(values_forms(other), done as int);
        //@         assert(values_forms(other)[done as int] == value_form(other@[done as int]));
        //@     }
        //@     assert(value_ok(item, below.left()));
        //@ }
        //@ let ghost old_forms = values_forms(items);
        //@ let ghost before = items@;
        //@ let ghost pushed = item;
        //@ let ghost item_form = value_form(item);
        //@ let ghost was_at = done as int;
        items.push(item);
        next = after_item;
        done = done.saturating_add(1);
        //@ proof {
        //@     lemma_values_form(items);
        //@     assert(items@ == before.push(pushed));
        //@     assert(values_forms(items).drop_last() =~= old_forms);
        //@     assert(values_forms(items).last() == item_form);
        //@     assert forall|i: int| 0 <= i < items@.len() implies #[trigger] value_ok(items@[i], below.left()) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@     assert forall|other: Vec<Value>, i: int| values_ok(other, levels) && #[trigger] holds_at(input@, at as int, values_form(other)) && 0 <= i < done
        //@         implies #[trigger] value_same(items@[i], other@[i]) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@ }
    }
    //@ proof {
    //@     lemma_values_form(items);
    //@     lemma_values_ok(items, levels);
    //@     lemma_subrange_join(input@, at as int, start as int, next as int);
    //@     assert forall|other: Vec<Value>| values_ok(other, levels) && #[trigger] holds_at(input@, at as int, values_form(other))
    //@         implies next == at + values_form(other).len() && values_same(items, other) by {
    //@         lemma_values_form(other);
    //@         lemma_values_same(items, other);
    //@         assert(values_forms(other).take(done as int) =~= values_forms(other));
    //@     }
    //@ }
    Ok((items, next))
}

pub(crate) fn encode_value_set(list: &Vec<Value>, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError>
//@ ensures
//@     value_set_ok(*list, depth.left()) ==> result is Ok,
//@     result is Ok ==> value_set_ok(*list, depth.left()),
//@     result is Ok ==> final(out)@ == old(out)@ + value_set_form(*list),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     lemma_value_set_form(*list);
    //@     lemma_value_set_ok(*list, levels);
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    write_count(list.len(), out);
    //@ let ghost head = out@;
    let mut done: usize = 0;
    let (mut key_from, mut key_to) = (out.len(), out.len());
    //@ proof {
    //@     assert(value_set_forms(*list).take(0) =~= Seq::<Seq<u8>>::empty());
    //@     assert(head + Seq::<u8>::empty() =~= head);
    //@ }
    while done < list.len()
    //@ invariant
    //@     done <= list@.len(),
    //@     levels == depth.left(),
    //@     levels == below.left() + 1,
    //@     ((levels - 1) as nat) == below.left(),
    //@     value_set_form(*list) == highest_first(list@.len() as u64) + joined(value_set_forms(*list)),
    //@     value_set_forms(*list).len() == list@.len(),
    //@     forall|i: int| 0 <= i < list@.len() ==> #[trigger] value_set_forms(*list)[i] == value_form(list@[i]),
    //@     value_set_ok(*list, levels) ==> forall|i: int| 0 <= i < list@.len() ==> #[trigger] value_ok(list@[i], below.left()),
    //@     forall|i: int| 0 <= i < done ==> #[trigger] value_ok(list@[i], below.left()),
    //@     value_set_ok(*list, levels) ==> value_set_ascend(*list),
    //@     forall|i: int| #![trigger list@[i]] 0 < i < done ==> form_less(value_form(list@[i - 1]), value_form(list@[i])),
    //@     key_from <= key_to <= out@.len(),
    //@     done > 0 ==> out@.subrange(key_from as int, key_to as int) == value_form(list@[done - 1]),
    //@     out@ == head + joined(value_set_forms(*list).take(done as int)),
    //@     head == old(out)@ + highest_first(list@.len() as u64),
    //@ decreases list@.len() - done,
    {
        //@ proof {
        //@     if value_set_ok(*list, levels) {
        //@         assert(value_ok(list@[done as int], below.left()));
        //@     }
        //@ }
        match list.as_slice().get(done) {
            Some(entry) => {
                //@ let ghost before = out@;
                let from = out.len();
                encode_value(entry, out, below.child())?;
                let to = out.len();
                //@ proof {
                //@     lemma_appended_range(before, value_form(list@[done as int]));
                //@     if done > 0 { lemma_range_stays(before, value_form(list@[done as int]), key_from as int, key_to as int); }
                //@ }
                if done > 0 && !forms_ascend(out.as_slice(), key_from, key_to, from, to) {
                    return Err(InputError::Malformed {
                        reading: "a set's order",
                    });
                }
                key_from = from;
                key_to = to;
            }
            None => return Err(InputError::Malformed { reading: "a set" }),
        }
        //@ proof {
        //@     lemma_joined_step(value_set_forms(*list), done as int);
        //@     assert(value_set_forms(*list)[done as int] == value_form(list@[done as int]));
        //@     assert(out@ =~= head + joined(value_set_forms(*list).take(done + 1)));
        //@ }
        done = done.saturating_add(1);
    }
    //@ assert(value_set_forms(*list).take(done as int) =~= value_set_forms(*list));
    //@ assert(value_set_ascend(*list));
    //@ assert(final(out)@ =~= old(out)@ + value_set_form(*list));
    Ok(())
}

pub(crate) fn decode_value_set(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Vec<Value>, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && value_set_ok(found, depth.left())
//@         && input@.subrange(at as int, next as int) == value_set_form(found),
//@     forall|other: Vec<Value>| value_set_ok(other, depth.left()) && #[trigger] holds_at(input@, at as int, value_set_form(other))
//@         ==> (result matches Ok((found, next)) && value_set_same(found, other) && next == at + value_set_form(other).len()),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     assert forall|other: Vec<Value>| #[trigger] value_set_ok(other, levels) implies levels > 0 by {
    //@         lemma_value_set_ok(other, levels);
    //@     }
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    //@ proof {
    //@     assert forall|other: Vec<Value>| #[trigger] holds_at(input@, at as int, value_set_form(other))
    //@         implies holds_at(input@, at as int, highest_first(other@.len() as u64))
    //@             && holds_at(input@, at + 8, joined(value_set_forms(other))) by {
    //@         lemma_value_set_form(other);
    //@         lemma_holds_at_both(input@, at as int, highest_first(other@.len() as u64), joined(value_set_forms(other)));
    //@     }
    //@ }
    let (count, mut next) = read_u64(input, at)?;
    //@ let ghost start = next;
    let mut items: Vec<Value> = Vec::new();
    let mut done: u64 = 0;
    let (mut key_from, mut key_to) = (next, next);
    //@ proof {
    //@     lemma_value_set_form(items);
    //@     assert(input@.subrange(start as int, next as int) =~= seq![]);
    //@     assert(value_set_forms(items) =~= Seq::<Seq<u8>>::empty());
    //@     assert forall|other: Vec<Value>| value_set_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_set_form(other))
    //@         implies other@.len() == count && next == start + joined(value_set_forms(other).take(done as int)).len() by {
    //@         lemma_value_set_form(other);
    //@         assert(other.len() <= usize::MAX);
    //@         assert(value_set_forms(other).take(0) =~= Seq::<Seq<u8>>::empty());
    //@     }
    //@     assert(value_set_ascend(items));
    //@ }
    while done < count
    //@ invariant
    //@     at + 8 == start,
    //@     input@.len() <= usize::MAX,
    //@     done <= count,
    //@     levels == depth.left(),
    //@     levels == below.left() + 1,
    //@     ((levels - 1) as nat) == below.left(),
    //@     items@.len() == done,
    //@     start <= next <= input@.len(),
    //@     key_from <= key_to <= next,
    //@     value_set_ascend(items),
    //@     done > 0 ==> input@.subrange(key_from as int, key_to as int) == value_form(items@[done - 1]),
    //@     forall|i: int| 0 <= i < items@.len() ==> #[trigger] value_ok(items@[i], below.left()),
    //@     input@.subrange(at as int, start as int) == highest_first(count),
    //@     input@.subrange(start as int, next as int) == joined(value_set_forms(items)),
    //@     forall|other: Vec<Value>| #[trigger] holds_at(input@, at as int, value_set_form(other))
    //@         ==> holds_at(input@, at + 8, joined(value_set_forms(other))),
    //@     forall|other: Vec<Value>| value_set_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_set_form(other))
    //@         ==> other@.len() == count
    //@             && next == start + joined(value_set_forms(other).take(done as int)).len()
    //@             && (done > 0 ==> input@.subrange(key_from as int, key_to as int) == value_form(other@[done - 1]))
    //@             && forall|i: int| 0 <= i < done ==> #[trigger] value_same(items@[i], other@[i]),
    //@ decreases count - done,
    {
        //@ proof {
        //@     assert forall|other: Vec<Value>| value_set_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_set_form(other))
        //@         implies holds_at(input@, next as int, value_form(other@[done as int]))
        //@             && value_ok(other@[done as int], below.left())
        //@             && (done > 0 ==> form_less(value_form(other@[done - 1]), value_form(other@[done as int])))
        //@     by {
        //@         lemma_value_set_form(other);
        //@         lemma_value_set_ok(other, levels);
        //@         lemma_part_holds(input@, start as int, value_set_forms(other), done as int);
        //@         assert(value_set_forms(other)[done as int] == value_form(other@[done as int]));
        //@         assert(value_ok(other@[done as int], below.left()));
        //@     }
        //@ }
        let (item, after_item) = decode_value(input, next, below.child())?;
        if done > 0 && !forms_ascend(input, key_from, key_to, next, after_item) {
            return Err(InputError::Malformed {
                reading: "a set's order",
            });
        }
        //@ proof {
        //@     lemma_subrange_join(input@, start as int, next as int, after_item as int);
        //@     lemma_value_set_form(items);
        //@     assert forall|other: Vec<Value>| value_set_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_set_form(other))
        //@         implies after_item == start + joined(value_set_forms(other).take(done + 1)).len()
        //@             && input@.subrange(next as int, after_item as int) == value_form(other@[done as int])
        //@             && value_same(item, other@[done as int])
        //@     by {
        //@         lemma_value_set_form(other);
        //@         lemma_joined_step(value_set_forms(other), done as int);
        //@         assert(value_set_forms(other)[done as int] == value_form(other@[done as int]));
        //@     }
        //@     assert(value_ok(item, below.left()));
        //@ }
        //@ let ghost old_forms = value_set_forms(items);
        //@ let ghost before = items@;
        //@ let ghost pushed = item;
        //@ let ghost item_form = value_form(item);
        //@ let ghost was_at = done as int;
        items.push(item);
        key_from = next;
        key_to = after_item;
        next = after_item;
        done = done.saturating_add(1);
        //@ proof {
        //@     lemma_value_set_form(items);
        //@     assert(items@ == before.push(pushed));
        //@     assert(value_set_forms(items).drop_last() =~= old_forms);
        //@     assert(value_set_forms(items).last() == item_form);
        //@     assert forall|i: int| #![trigger items@[i]] 0 < i < items@.len()
        //@         implies form_less(value_form(items@[i - 1]), value_form(items@[i])) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i] && items@[i - 1] == before[i - 1]);
        //@         } else {
        //@             assert(items@[i] == pushed && items@[i - 1] == before[i - 1]);
        //@         }
        //@     }
        //@     assert forall|i: int| 0 <= i < items@.len() implies #[trigger] value_ok(items@[i], below.left()) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@     assert forall|other: Vec<Value>, i: int| value_set_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_set_form(other)) && 0 <= i < done
        //@         implies #[trigger] value_same(items@[i], other@[i]) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@ }
    }
    //@ proof {
    //@     lemma_value_set_form(items);
    //@     lemma_value_set_ok(items, levels);
    //@     lemma_subrange_join(input@, at as int, start as int, next as int);
    //@     assert forall|other: Vec<Value>| value_set_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_set_form(other))
    //@         implies next == at + value_set_form(other).len() && value_set_same(items, other) by {
    //@         lemma_value_set_form(other);
    //@         lemma_value_set_same(items, other);
    //@         assert(value_set_forms(other).take(done as int) =~= value_set_forms(other));
    //@     }
    //@ }
    Ok((items, next))
}

pub(crate) fn encode_value_entries(
    list: &Vec<(Name, Value)>,
    out: &mut Vec<u8>,
    depth: DepthLeft,
) -> Result<(), InputError>
//@ ensures
//@     value_entries_ok(*list, depth.left()) ==> result is Ok,
//@     result is Ok ==> value_entries_ok(*list, depth.left()),
//@     result is Ok ==> final(out)@ == old(out)@ + value_entries_form(*list),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     lemma_value_entries_form(*list);
    //@     lemma_value_entries_ok(*list, levels);
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    write_count(list.len(), out);
    //@ let ghost head = out@;
    let mut done: usize = 0;
    let (mut key_from, mut key_to) = (out.len(), out.len());
    //@ proof {
    //@     assert(value_entries_forms(*list).take(0) =~= Seq::<Seq<u8>>::empty());
    //@     assert(head + Seq::<u8>::empty() =~= head);
    //@ }
    while done < list.len()
    //@ invariant
    //@     done <= list@.len(),
    //@     levels == depth.left(),
    //@     levels == below.left() + 1,
    //@     ((levels - 1) as nat) == below.left(),
    //@     value_entries_form(*list) == highest_first(list@.len() as u64) + joined(value_entries_forms(*list)),
    //@     value_entries_forms(*list).len() == list@.len(),
    //@     forall|i: int| 0 <= i < list@.len() ==> #[trigger] value_entries_forms(*list)[i] == list@[i].0.encoded() + value_form(list@[i].1),
    //@     value_entries_ok(*list, levels) ==> forall|i: int| 0 <= i < list@.len() ==> #[trigger] value_entries_item_ok(list@[i], below.left()),
    //@     forall|i: int| 0 <= i < done ==> #[trigger] value_entries_item_ok(list@[i], below.left()),
    //@     value_entries_ok(*list, levels) ==> value_entries_ascend(*list),
    //@     forall|i: int| #![trigger list@[i]] 0 < i < done ==> form_less(list@[i - 1].0.encoded(), list@[i].0.encoded()),
    //@     key_from <= key_to <= out@.len(),
    //@     done > 0 ==> out@.subrange(key_from as int, key_to as int) == list@[done - 1].0.encoded(),
    //@     out@ == head + joined(value_entries_forms(*list).take(done as int)),
    //@     head == old(out)@ + highest_first(list@.len() as u64),
    //@ decreases list@.len() - done,
    {
        //@ proof {
        //@     if value_entries_ok(*list, levels) {
        //@         assert(value_entries_item_ok(list@[done as int], below.left()));
        //@     }
        //@     lemma_value_entries_item(list@[done as int], below.left(), list@[done as int], list@[done as int]);
        //@ }
        match list.as_slice().get(done) {
            Some(entry) => {
                //@ let ghost before = out@;
                let from = out.len();
                entry.0.encode(out, below.child())?;
                let to = out.len();
                //@ proof {
                //@     lemma_appended_range(before, list@[done as int].0.encoded());
                //@     if done > 0 { lemma_range_stays(before, list@[done as int].0.encoded(), key_from as int, key_to as int); }
                //@ }
                if done > 0 && !forms_ascend(out.as_slice(), key_from, key_to, from, to) {
                    return Err(InputError::Malformed {
                        reading: "a record's order",
                    });
                }
                //@ let ghost keyed = out@;
                encode_value(&entry.1, out, below.child())?;
                //@ proof { lemma_range_stays(keyed, value_form(list@[done as int].1), from as int, to as int); }
                key_from = from;
                key_to = to;
            }
            None => return Err(InputError::Malformed { reading: "a record" }),
        }
        //@ proof {
        //@     lemma_joined_step(value_entries_forms(*list), done as int);
        //@     assert(value_entries_forms(*list)[done as int] == list@[done as int].0.encoded() + value_form(list@[done as int].1));
        //@     assert(out@ =~= head + joined(value_entries_forms(*list).take(done + 1)));
        //@ }
        done = done.saturating_add(1);
    }
    //@ assert(value_entries_forms(*list).take(done as int) =~= value_entries_forms(*list));
    //@ assert(value_entries_ascend(*list));
    //@ assert(final(out)@ =~= old(out)@ + value_entries_form(*list));
    Ok(())
}

pub(crate) fn decode_value_entries(
    input: &[u8],
    at: usize,
    depth: DepthLeft,
) -> Result<(Vec<(Name, Value)>, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && value_entries_ok(found, depth.left())
//@         && input@.subrange(at as int, next as int) == value_entries_form(found),
//@     forall|other: Vec<(Name, Value)>| value_entries_ok(other, depth.left()) && #[trigger] holds_at(input@, at as int, value_entries_form(other))
//@         ==> (result matches Ok((found, next)) && value_entries_same(found, other) && next == at + value_entries_form(other).len()),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     assert forall|other: Vec<(Name, Value)>| #[trigger] value_entries_ok(other, levels) implies levels > 0 by {
    //@         lemma_value_entries_ok(other, levels);
    //@     }
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    //@ proof {
    //@     assert forall|other: Vec<(Name, Value)>| #[trigger] holds_at(input@, at as int, value_entries_form(other))
    //@         implies holds_at(input@, at as int, highest_first(other@.len() as u64))
    //@             && holds_at(input@, at + 8, joined(value_entries_forms(other))) by {
    //@         lemma_value_entries_form(other);
    //@         lemma_holds_at_both(input@, at as int, highest_first(other@.len() as u64), joined(value_entries_forms(other)));
    //@     }
    //@ }
    let (count, mut next) = read_u64(input, at)?;
    //@ let ghost start = next;
    let mut items: Vec<(Name, Value)> = Vec::new();
    let mut done: u64 = 0;
    let (mut key_from, mut key_to) = (next, next);
    //@ proof {
    //@     lemma_value_entries_form(items);
    //@     assert(input@.subrange(start as int, next as int) =~= seq![]);
    //@     assert(value_entries_forms(items) =~= Seq::<Seq<u8>>::empty());
    //@     assert forall|other: Vec<(Name, Value)>| value_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_entries_form(other))
    //@         implies other@.len() == count && next == start + joined(value_entries_forms(other).take(done as int)).len() by {
    //@         lemma_value_entries_form(other);
    //@         assert(other.len() <= usize::MAX);
    //@         assert(value_entries_forms(other).take(0) =~= Seq::<Seq<u8>>::empty());
    //@     }
    //@     assert(value_entries_ascend(items));
    //@ }
    while done < count
    //@ invariant
    //@     at + 8 == start,
    //@     input@.len() <= usize::MAX,
    //@     done <= count,
    //@     levels == depth.left(),
    //@     levels == below.left() + 1,
    //@     ((levels - 1) as nat) == below.left(),
    //@     items@.len() == done,
    //@     start <= next <= input@.len(),
    //@     key_from <= key_to <= next,
    //@     value_entries_ascend(items),
    //@     done > 0 ==> input@.subrange(key_from as int, key_to as int) == items@[done - 1].0.encoded(),
    //@     forall|i: int| 0 <= i < items@.len() ==> #[trigger] value_entries_item_ok(items@[i], below.left()),
    //@     input@.subrange(at as int, start as int) == highest_first(count),
    //@     input@.subrange(start as int, next as int) == joined(value_entries_forms(items)),
    //@     forall|other: Vec<(Name, Value)>| #[trigger] holds_at(input@, at as int, value_entries_form(other))
    //@         ==> holds_at(input@, at + 8, joined(value_entries_forms(other))),
    //@     forall|other: Vec<(Name, Value)>| value_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_entries_form(other))
    //@         ==> other@.len() == count
    //@             && next == start + joined(value_entries_forms(other).take(done as int)).len()
    //@             && (done > 0 ==> input@.subrange(key_from as int, key_to as int) == other@[done - 1].0.encoded())
    //@             && forall|i: int| 0 <= i < done ==> #[trigger] value_entries_item_same(items@[i], other@[i]),
    //@ decreases count - done,
    {
        //@ proof {
        //@     assert forall|other: Vec<(Name, Value)>| value_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_entries_form(other))
        //@         implies holds_at(input@, next as int, other@[done as int].0.encoded())
        //@             && holds_at(input@, next + (other@[done as int].0.encoded()).len(), value_form(other@[done as int].1))
        //@             && other@[done as int].0.is_value(below.left()) && value_ok(other@[done as int].1, below.left())
        //@             && (done > 0 ==> form_less(other@[done - 1].0.encoded(), other@[done as int].0.encoded()))
        //@     by {
        //@         lemma_value_entries_form(other);
        //@         lemma_value_entries_ok(other, levels);
        //@         lemma_part_holds(input@, start as int, value_entries_forms(other), done as int);
        //@         assert(value_entries_forms(other)[done as int] == other@[done as int].0.encoded() + value_form(other@[done as int].1));
        //@         lemma_holds_at_both(input@, next as int, other@[done as int].0.encoded(), value_form(other@[done as int].1));
        //@         lemma_value_entries_item(other@[done as int], below.left(), other@[done as int], other@[done as int]);
        //@         assert(value_entries_item_ok(other@[done as int], below.left()));
        //@     }
        //@ }
        let (key, after_key) = Name::decode(input, next, below.child())?;
        if done > 0 && !forms_ascend(input, key_from, key_to, next, after_key) {
            return Err(InputError::Malformed {
                reading: "a record's order",
            });
        }
        let (value, after_value) = decode_value(input, after_key, below.child())?;
        //@ proof {
        //@     lemma_subrange_join(input@, next as int, after_key as int, after_value as int);
        //@     lemma_value_entries_item((key, value), below.left(), (key, value), (key, value));
        //@     lemma_subrange_join(input@, start as int, next as int, after_value as int);
        //@     lemma_value_entries_form(items);
        //@     assert forall|other: Vec<(Name, Value)>| value_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_entries_form(other))
        //@         implies after_value == start + joined(value_entries_forms(other).take(done + 1)).len()
        //@             && input@.subrange(next as int, after_key as int) == other@[done as int].0.encoded()
        //@             && value_entries_item_same((key, value), other@[done as int])
        //@     by {
        //@         lemma_value_entries_form(other);
        //@         lemma_joined_step(value_entries_forms(other), done as int);
        //@         assert(value_entries_forms(other)[done as int] == other@[done as int].0.encoded() + value_form(other@[done as int].1));
        //@         lemma_value_entries_item((key, value), below.left(), (key, value), other@[done as int]);
        //@     }
        //@     assert(value_entries_item_ok((key, value), below.left()));
        //@ }
        //@ let ghost old_forms = value_entries_forms(items);
        //@ let ghost before = items@;
        //@ let ghost pushed = (key, value);
        //@ let ghost item_form = key.encoded() + value_form(value);
        //@ let ghost was_at = done as int;
        items.push((key, value));
        key_from = next;
        key_to = after_key;
        next = after_value;
        done = done.saturating_add(1);
        //@ proof {
        //@     lemma_value_entries_form(items);
        //@     assert(items@ == before.push(pushed));
        //@     assert(value_entries_forms(items).drop_last() =~= old_forms);
        //@     assert(value_entries_forms(items).last() == item_form);
        //@     assert forall|i: int| #![trigger items@[i]] 0 < i < items@.len()
        //@         implies form_less(items@[i - 1].0.encoded(), items@[i].0.encoded()) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i] && items@[i - 1] == before[i - 1]);
        //@         } else {
        //@             assert(items@[i] == pushed && items@[i - 1] == before[i - 1]);
        //@         }
        //@     }
        //@     assert forall|i: int| 0 <= i < items@.len() implies #[trigger] value_entries_item_ok(items@[i], below.left()) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@     assert forall|other: Vec<(Name, Value)>, i: int| value_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_entries_form(other)) && 0 <= i < done
        //@         implies #[trigger] value_entries_item_same(items@[i], other@[i]) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@ }
    }
    //@ proof {
    //@     lemma_value_entries_form(items);
    //@     lemma_value_entries_ok(items, levels);
    //@     lemma_subrange_join(input@, at as int, start as int, next as int);
    //@     assert forall|other: Vec<(Name, Value)>| value_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_entries_form(other))
    //@         implies next == at + value_entries_form(other).len() && value_entries_same(items, other) by {
    //@         lemma_value_entries_form(other);
    //@         lemma_value_entries_same(items, other);
    //@         assert(value_entries_forms(other).take(done as int) =~= value_entries_forms(other));
    //@     }
    //@ }
    Ok((items, next))
}

pub(crate) fn encode_value_pairs(
    list: &Vec<(Value, Value)>,
    out: &mut Vec<u8>,
    depth: DepthLeft,
) -> Result<(), InputError>
//@ ensures
//@     value_pairs_ok(*list, depth.left()) ==> result is Ok,
//@     result is Ok ==> value_pairs_ok(*list, depth.left()),
//@     result is Ok ==> final(out)@ == old(out)@ + value_pairs_form(*list),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     lemma_value_pairs_form(*list);
    //@     lemma_value_pairs_ok(*list, levels);
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    write_count(list.len(), out);
    //@ let ghost head = out@;
    let mut done: usize = 0;
    let (mut key_from, mut key_to) = (out.len(), out.len());
    //@ proof {
    //@     assert(value_pairs_forms(*list).take(0) =~= Seq::<Seq<u8>>::empty());
    //@     assert(head + Seq::<u8>::empty() =~= head);
    //@ }
    while done < list.len()
    //@ invariant
    //@     done <= list@.len(),
    //@     levels == depth.left(),
    //@     levels == below.left() + 1,
    //@     ((levels - 1) as nat) == below.left(),
    //@     value_pairs_form(*list) == highest_first(list@.len() as u64) + joined(value_pairs_forms(*list)),
    //@     value_pairs_forms(*list).len() == list@.len(),
    //@     forall|i: int| 0 <= i < list@.len() ==> #[trigger] value_pairs_forms(*list)[i] == value_form(list@[i].0) + value_form(list@[i].1),
    //@     value_pairs_ok(*list, levels) ==> forall|i: int| 0 <= i < list@.len() ==> #[trigger] value_pairs_item_ok(list@[i], below.left()),
    //@     forall|i: int| 0 <= i < done ==> #[trigger] value_pairs_item_ok(list@[i], below.left()),
    //@     value_pairs_ok(*list, levels) ==> value_pairs_ascend(*list),
    //@     forall|i: int| #![trigger list@[i]] 0 < i < done ==> form_less(value_form(list@[i - 1].0), value_form(list@[i].0)),
    //@     key_from <= key_to <= out@.len(),
    //@     done > 0 ==> out@.subrange(key_from as int, key_to as int) == value_form(list@[done - 1].0),
    //@     out@ == head + joined(value_pairs_forms(*list).take(done as int)),
    //@     head == old(out)@ + highest_first(list@.len() as u64),
    //@ decreases list@.len() - done,
    {
        //@ proof {
        //@     if value_pairs_ok(*list, levels) {
        //@         assert(value_pairs_item_ok(list@[done as int], below.left()));
        //@     }
        //@     lemma_value_pairs_item(list@[done as int], below.left(), list@[done as int], list@[done as int]);
        //@ }
        match list.as_slice().get(done) {
            Some(entry) => {
                //@ let ghost before = out@;
                let from = out.len();
                encode_value(&entry.0, out, below.child())?;
                let to = out.len();
                //@ proof {
                //@     lemma_appended_range(before, value_form(list@[done as int].0));
                //@     if done > 0 { lemma_range_stays(before, value_form(list@[done as int].0), key_from as int, key_to as int); }
                //@ }
                if done > 0 && !forms_ascend(out.as_slice(), key_from, key_to, from, to) {
                    return Err(InputError::Malformed {
                        reading: "a map's order",
                    });
                }
                //@ let ghost keyed = out@;
                encode_value(&entry.1, out, below.child())?;
                //@ proof { lemma_range_stays(keyed, value_form(list@[done as int].1), from as int, to as int); }
                key_from = from;
                key_to = to;
            }
            None => return Err(InputError::Malformed { reading: "a map" }),
        }
        //@ proof {
        //@     lemma_joined_step(value_pairs_forms(*list), done as int);
        //@     assert(value_pairs_forms(*list)[done as int] == value_form(list@[done as int].0) + value_form(list@[done as int].1));
        //@     assert(out@ =~= head + joined(value_pairs_forms(*list).take(done + 1)));
        //@ }
        done = done.saturating_add(1);
    }
    //@ assert(value_pairs_forms(*list).take(done as int) =~= value_pairs_forms(*list));
    //@ assert(value_pairs_ascend(*list));
    //@ assert(final(out)@ =~= old(out)@ + value_pairs_form(*list));
    Ok(())
}

pub(crate) fn decode_value_pairs(
    input: &[u8],
    at: usize,
    depth: DepthLeft,
) -> Result<(Vec<(Value, Value)>, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && value_pairs_ok(found, depth.left())
//@         && input@.subrange(at as int, next as int) == value_pairs_form(found),
//@     forall|other: Vec<(Value, Value)>| value_pairs_ok(other, depth.left()) && #[trigger] holds_at(input@, at as int, value_pairs_form(other))
//@         ==> (result matches Ok((found, next)) && value_pairs_same(found, other) && next == at + value_pairs_form(other).len()),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     assert forall|other: Vec<(Value, Value)>| #[trigger] value_pairs_ok(other, levels) implies levels > 0 by {
    //@         lemma_value_pairs_ok(other, levels);
    //@     }
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    //@ proof {
    //@     assert forall|other: Vec<(Value, Value)>| #[trigger] holds_at(input@, at as int, value_pairs_form(other))
    //@         implies holds_at(input@, at as int, highest_first(other@.len() as u64))
    //@             && holds_at(input@, at + 8, joined(value_pairs_forms(other))) by {
    //@         lemma_value_pairs_form(other);
    //@         lemma_holds_at_both(input@, at as int, highest_first(other@.len() as u64), joined(value_pairs_forms(other)));
    //@     }
    //@ }
    let (count, mut next) = read_u64(input, at)?;
    //@ let ghost start = next;
    let mut items: Vec<(Value, Value)> = Vec::new();
    let mut done: u64 = 0;
    let (mut key_from, mut key_to) = (next, next);
    //@ proof {
    //@     lemma_value_pairs_form(items);
    //@     assert(input@.subrange(start as int, next as int) =~= seq![]);
    //@     assert(value_pairs_forms(items) =~= Seq::<Seq<u8>>::empty());
    //@     assert forall|other: Vec<(Value, Value)>| value_pairs_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_pairs_form(other))
    //@         implies other@.len() == count && next == start + joined(value_pairs_forms(other).take(done as int)).len() by {
    //@         lemma_value_pairs_form(other);
    //@         assert(other.len() <= usize::MAX);
    //@         assert(value_pairs_forms(other).take(0) =~= Seq::<Seq<u8>>::empty());
    //@     }
    //@     assert(value_pairs_ascend(items));
    //@ }
    while done < count
    //@ invariant
    //@     at + 8 == start,
    //@     input@.len() <= usize::MAX,
    //@     done <= count,
    //@     levels == depth.left(),
    //@     levels == below.left() + 1,
    //@     ((levels - 1) as nat) == below.left(),
    //@     items@.len() == done,
    //@     start <= next <= input@.len(),
    //@     key_from <= key_to <= next,
    //@     value_pairs_ascend(items),
    //@     done > 0 ==> input@.subrange(key_from as int, key_to as int) == value_form(items@[done - 1].0),
    //@     forall|i: int| 0 <= i < items@.len() ==> #[trigger] value_pairs_item_ok(items@[i], below.left()),
    //@     input@.subrange(at as int, start as int) == highest_first(count),
    //@     input@.subrange(start as int, next as int) == joined(value_pairs_forms(items)),
    //@     forall|other: Vec<(Value, Value)>| #[trigger] holds_at(input@, at as int, value_pairs_form(other))
    //@         ==> holds_at(input@, at + 8, joined(value_pairs_forms(other))),
    //@     forall|other: Vec<(Value, Value)>| value_pairs_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_pairs_form(other))
    //@         ==> other@.len() == count
    //@             && next == start + joined(value_pairs_forms(other).take(done as int)).len()
    //@             && (done > 0 ==> input@.subrange(key_from as int, key_to as int) == value_form(other@[done - 1].0))
    //@             && forall|i: int| 0 <= i < done ==> #[trigger] value_pairs_item_same(items@[i], other@[i]),
    //@ decreases count - done,
    {
        //@ proof {
        //@     assert forall|other: Vec<(Value, Value)>| value_pairs_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_pairs_form(other))
        //@         implies holds_at(input@, next as int, value_form(other@[done as int].0))
        //@             && holds_at(input@, next + (value_form(other@[done as int].0)).len(), value_form(other@[done as int].1))
        //@             && value_ok(other@[done as int].0, below.left()) && value_ok(other@[done as int].1, below.left())
        //@             && (done > 0 ==> form_less(value_form(other@[done - 1].0), value_form(other@[done as int].0)))
        //@     by {
        //@         lemma_value_pairs_form(other);
        //@         lemma_value_pairs_ok(other, levels);
        //@         lemma_part_holds(input@, start as int, value_pairs_forms(other), done as int);
        //@         assert(value_pairs_forms(other)[done as int] == value_form(other@[done as int].0) + value_form(other@[done as int].1));
        //@         lemma_holds_at_both(input@, next as int, value_form(other@[done as int].0), value_form(other@[done as int].1));
        //@         lemma_value_pairs_item(other@[done as int], below.left(), other@[done as int], other@[done as int]);
        //@         assert(value_pairs_item_ok(other@[done as int], below.left()));
        //@     }
        //@ }
        let (key, after_key) = decode_value(input, next, below.child())?;
        if done > 0 && !forms_ascend(input, key_from, key_to, next, after_key) {
            return Err(InputError::Malformed {
                reading: "a map's order",
            });
        }
        let (value, after_value) = decode_value(input, after_key, below.child())?;
        //@ proof {
        //@     lemma_subrange_join(input@, next as int, after_key as int, after_value as int);
        //@     lemma_value_pairs_item((key, value), below.left(), (key, value), (key, value));
        //@     lemma_subrange_join(input@, start as int, next as int, after_value as int);
        //@     lemma_value_pairs_form(items);
        //@     assert forall|other: Vec<(Value, Value)>| value_pairs_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_pairs_form(other))
        //@         implies after_value == start + joined(value_pairs_forms(other).take(done + 1)).len()
        //@             && input@.subrange(next as int, after_key as int) == value_form(other@[done as int].0)
        //@             && value_pairs_item_same((key, value), other@[done as int])
        //@     by {
        //@         lemma_value_pairs_form(other);
        //@         lemma_joined_step(value_pairs_forms(other), done as int);
        //@         assert(value_pairs_forms(other)[done as int] == value_form(other@[done as int].0) + value_form(other@[done as int].1));
        //@         lemma_value_pairs_item((key, value), below.left(), (key, value), other@[done as int]);
        //@     }
        //@     assert(value_pairs_item_ok((key, value), below.left()));
        //@ }
        //@ let ghost old_forms = value_pairs_forms(items);
        //@ let ghost before = items@;
        //@ let ghost pushed = (key, value);
        //@ let ghost item_form = value_form(key) + value_form(value);
        //@ let ghost was_at = done as int;
        items.push((key, value));
        key_from = next;
        key_to = after_key;
        next = after_value;
        done = done.saturating_add(1);
        //@ proof {
        //@     lemma_value_pairs_form(items);
        //@     assert(items@ == before.push(pushed));
        //@     assert(value_pairs_forms(items).drop_last() =~= old_forms);
        //@     assert(value_pairs_forms(items).last() == item_form);
        //@     assert forall|i: int| #![trigger items@[i]] 0 < i < items@.len()
        //@         implies form_less(value_form(items@[i - 1].0), value_form(items@[i].0)) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i] && items@[i - 1] == before[i - 1]);
        //@         } else {
        //@             assert(items@[i] == pushed && items@[i - 1] == before[i - 1]);
        //@         }
        //@     }
        //@     assert forall|i: int| 0 <= i < items@.len() implies #[trigger] value_pairs_item_ok(items@[i], below.left()) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@     assert forall|other: Vec<(Value, Value)>, i: int| value_pairs_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_pairs_form(other)) && 0 <= i < done
        //@         implies #[trigger] value_pairs_item_same(items@[i], other@[i]) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@ }
    }
    //@ proof {
    //@     lemma_value_pairs_form(items);
    //@     lemma_value_pairs_ok(items, levels);
    //@     lemma_subrange_join(input@, at as int, start as int, next as int);
    //@     assert forall|other: Vec<(Value, Value)>| value_pairs_ok(other, levels) && #[trigger] holds_at(input@, at as int, value_pairs_form(other))
    //@         implies next == at + value_pairs_form(other).len() && value_pairs_same(items, other) by {
    //@         lemma_value_pairs_form(other);
    //@         lemma_value_pairs_same(items, other);
    //@         assert(value_pairs_forms(other).take(done as int) =~= value_pairs_forms(other));
    //@     }
    //@ }
    Ok((items, next))
}

impl Canonical for Time {
    //@ open spec fn encoded(&self) -> Seq<u8> { self.0.encoded() }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && self.0.is_value((levels - 1) as nat)
    //@ }
    //@ open spec fn same(&self, other: &Self) -> bool { self.0.same(&other.0) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        self.0.encode(out, below.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        //@ assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded())
        //@     implies holds_at(input@, at as int, value.0.encoded()) by {}
        let (got_0, next) = Int::decode(input, at, below.child())?;
        Ok((Time(got_0), next))
    }
}

impl Canonical for Blob {
    //@ open spec fn encoded(&self) -> Seq<u8> { fields2(self.hash, self.size) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 1 && self.hash.is_value((levels - 2) as nat) && self.size.is_value((levels - 2) as nat)
    //@ }
    //@ open spec fn same(&self, other: &Self) -> bool { self.hash.same(&other.hash) && self.size.same(&other.size) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        write2(&self.hash, &self.size, out, below.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        let ((got_hash, got_size), next) = read2::<Vec<u8>, Bytes>(input, at, below.child())?;
        Ok((
            Blob {
                hash: got_hash,
                size: got_size,
            },
            next,
        ))
    }
}

impl Canonical for Type {
    //@ open spec fn encoded(&self) -> Seq<u8> { ty_form(*self) }
    //@ open spec fn is_value(&self, levels: nat) -> bool { levels > 0 && ty_ok(*self, (levels - 1) as nat) }
    //@ open spec fn same(&self, other: &Self) -> bool { ty_same(*self, *other) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        encode_ty(self, out, below.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        decode_ty(input, at, below.child())
    }
}

impl Canonical for Value {
    //@ open spec fn encoded(&self) -> Seq<u8> { value_form(*self) }
    //@ open spec fn is_value(&self, levels: nat) -> bool { levels > 0 && value_ok(*self, (levels - 1) as nat) }
    //@ open spec fn same(&self, other: &Self) -> bool { value_same(*self, *other) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        let below = spent(depth.deeper())?;
        encode_value(self, out, below.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        let below = spent(depth.deeper())?;
        decode_value(input, at, below.child())
    }
}

//@ } // verus!
