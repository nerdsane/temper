//! The canonical form of the one expression form (S-IR-03). `Expr` nests in itself, so as with values
//! each list it holds has its own functions here.

use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec::Vec;

use crate::encoding::fields::{Reads, Wrote};
use crate::encoding::{Canonical, key_follows, read_byte, read_u64, spent, write_count};
//@ use crate::encoding::{
//@     form_less, highest_first, holds_at, joined, lemma_byte_form, lemma_holds_at_both, lemma_holds_at_tag,
//@     lemma_joined_step, lemma_part_holds, lemma_subrange_join,
//@ };
use crate::errors::InputError;
use crate::kinds::expr::{BinaryOp, BindOp, CalendarPart, Context, Expr, ManyOp, MatchArm, UnaryOp};
use crate::kinds::principal::{CallerKind, Cause};
use crate::kinds::record::Stamp;
use crate::limits::DepthLeft;
use crate::sorted::SortedMap;
use crate::values::{Name, Text, Value};
//@ use vstd::prelude::*;

//@ verus! {

//@ #[verifier::opaque]
//@ pub open(crate) spec fn expr_form(v: Expr) -> Seq<u8>
//@     decreases v, 0nat,
//@ {
//@     match v {
//@         Expr::Literal(p0) => seq![0u8] + p0.encoded(),
//@         Expr::Bound(p0) => seq![1u8] + p0.encoded(),
//@         Expr::This => seq![2u8],
//@         Expr::OwnId => seq![28u8],
//@         Expr::Sender => seq![29u8],
//@         Expr::Table(p0) => seq![3u8] + p0.encoded(),
//@         Expr::NextTable(p0) => seq![4u8] + p0.encoded(),
//@         Expr::Input(p0) => seq![5u8] + p0.encoded(),
//@         Expr::Context(p0) => seq![6u8] + p0.encoded(),
//@         Expr::CausedBy(p0) => seq![7u8] + p0.encoded(),
//@         Expr::CallerIs(p0) => seq![8u8] + p0.encoded(),
//@         Expr::AgentKindIs(p0) => seq![27u8] + p0.encoded(),
//@         Expr::Field { of, record, field } => seq![9u8] + expr_form(*of) + record.encoded() + field.encoded(),
//@         Expr::Stamp { of, which } => seq![10u8] + expr_form(*of) + which.encoded(),
//@         Expr::Unary(p0, p1) => seq![11u8] + p0.encoded() + expr_form(*p1),
//@         Expr::Binary(p0, p1, p2) => seq![12u8] + p0.encoded() + expr_form(*p1) + expr_form(*p2),
//@         Expr::Many(p0, p1) => seq![13u8] + p0.encoded() + exprs_form(p1),
//@         Expr::If { condition, then, otherwise } => seq![14u8] + expr_form(*condition) + expr_form(*then) + expr_form(*otherwise),
//@         Expr::MakeRecord(p0) => seq![15u8] + expr_entries_form(*p0.entries),
//@         Expr::With { of, field, value } => seq![16u8] + expr_form(*of) + field.encoded() + expr_form(*value),
//@         Expr::MakeMap(p0) => seq![17u8] + expr_pairs_form(p0),
//@         Expr::Put { map, key, value } => seq![18u8] + expr_form(*map) + expr_form(*key) + expr_form(*value),
//@         Expr::Variant { name, payload } => seq![19u8] + name.encoded() + expr_payload_form(payload),
//@         Expr::Match { on, arms } => seq![20u8] + expr_form(*on) + arms_form(arms),
//@         Expr::Bind { op, over, bound, body } => seq![21u8] + op.encoded() + expr_form(*over) + bound.encoded() + expr_form(*body),
//@         Expr::Fold { over, start, total, bound, body } => seq![22u8] + expr_form(*over) + expr_form(*start) + total.encoded() + bound.encoded() + expr_form(*body),
//@         Expr::Format { template, values } => seq![23u8] + template.encoded() + exprs_form(values),
//@         Expr::CronNext { timer, after } => seq![24u8] + timer.encoded() + expr_form(*after),
//@         Expr::Digest(p0) => seq![25u8] + expr_form(*p0),
//@         Expr::Calendar { part, of } => seq![26u8] + part.encoded() + expr_form(*of),
//@     }
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn expr_payload_form(v: Option<Box<Expr>>) -> Seq<u8>
//@     decreases v, 0nat,
//@ {
//@     match v {
//@         Option::None => seq![0u8],
//@         Option::Some(p0) => seq![1u8] + expr_form(*p0),
//@     }
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn arm_form(v: MatchArm) -> Seq<u8>
//@     decreases v, 0nat,
//@ {
//@     v.variant.encoded() + v.bound.encoded() + expr_form(v.body)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn exprs_forms(list: Vec<Expr>) -> Seq<Seq<u8>>
//@     decreases list, 0nat,
//@ {
//@     Seq::new(list@.len(), |i: int| if 0 <= i < list@.len() { expr_form(list@[i]) } else { seq![] })
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn exprs_form(list: Vec<Expr>) -> Seq<u8>
//@     decreases list, 1nat,
//@ {
//@     highest_first(list@.len() as u64) + joined(exprs_forms(list))
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn expr_entries_forms(list: Vec<(Name, Expr)>) -> Seq<Seq<u8>>
//@     decreases list, 0nat,
//@ {
//@     Seq::new(list@.len(), |i: int| if 0 <= i < list@.len() { list@[i].0.encoded() + expr_form(list@[i].1) } else { seq![] })
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn expr_entries_form(list: Vec<(Name, Expr)>) -> Seq<u8>
//@     decreases list, 1nat,
//@ {
//@     highest_first(list@.len() as u64) + joined(expr_entries_forms(list))
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn expr_pairs_forms(list: Vec<(Expr, Expr)>) -> Seq<Seq<u8>>
//@     decreases list, 0nat,
//@ {
//@     Seq::new(list@.len(), |i: int| if 0 <= i < list@.len() { expr_form(list@[i].0) + expr_form(list@[i].1) } else { seq![] })
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn expr_pairs_form(list: Vec<(Expr, Expr)>) -> Seq<u8>
//@     decreases list, 1nat,
//@ {
//@     highest_first(list@.len() as u64) + joined(expr_pairs_forms(list))
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn arms_forms(list: Vec<MatchArm>) -> Seq<Seq<u8>>
//@     decreases list, 0nat,
//@ {
//@     Seq::new(list@.len(), |i: int| if 0 <= i < list@.len() { arm_form(list@[i]) } else { seq![] })
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn arms_form(list: Vec<MatchArm>) -> Seq<u8>
//@     decreases list, 1nat,
//@ {
//@     highest_first(list@.len() as u64) + joined(arms_forms(list))
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn expr_ok(v: Expr, levels: nat) -> bool
//@     decreases v,
//@ {
//@     levels > 0 && match v {
//@         Expr::Literal(p0) => levels > 1 && p0.is_value((levels - 2) as nat),
//@         Expr::Bound(p0) => levels > 1 && p0.is_value((levels - 2) as nat),
//@         Expr::This => levels > 1,
//@         Expr::OwnId => levels > 1,
//@         Expr::Sender => levels > 1,
//@         Expr::Table(p0) => levels > 1 && p0.is_value((levels - 2) as nat),
//@         Expr::NextTable(p0) => levels > 1 && p0.is_value((levels - 2) as nat),
//@         Expr::Input(p0) => levels > 1 && p0.is_value((levels - 2) as nat),
//@         Expr::Context(p0) => levels > 1 && p0.is_value((levels - 2) as nat),
//@         Expr::CausedBy(p0) => levels > 1 && p0.is_value((levels - 2) as nat),
//@         Expr::CallerIs(p0) => levels > 1 && p0.is_value((levels - 2) as nat),
//@         Expr::AgentKindIs(p0) => levels > 1 && p0.is_value((levels - 2) as nat),
//@         Expr::Field { of, record, field } => expr_ok(*of, (levels - 1) as nat) && record.is_value((levels - 1) as nat) && field.is_value((levels - 1) as nat),
//@         Expr::Stamp { of, which } => levels > 1 && expr_ok(*of, (levels - 2) as nat) && which.is_value((levels - 2) as nat),
//@         Expr::Unary(p0, p1) => p0.is_value((levels - 1) as nat) && expr_ok(*p1, (levels - 1) as nat),
//@         Expr::Binary(p0, p1, p2) => p0.is_value((levels - 1) as nat) && expr_ok(*p1, (levels - 1) as nat) && expr_ok(*p2, (levels - 1) as nat),
//@         Expr::Many(p0, p1) => p0.is_value((levels - 1) as nat) && exprs_ok(p1, (levels - 1) as nat),
//@         Expr::If { condition, then, otherwise } => expr_ok(*condition, (levels - 1) as nat) && expr_ok(*then, (levels - 1) as nat) && expr_ok(*otherwise, (levels - 1) as nat),
//@         Expr::MakeRecord(p0) => levels > 1 && expr_entries_ok(*p0.entries, (levels - 2) as nat),
//@         Expr::With { of, field, value } => levels > 1 && expr_ok(*of, (levels - 2) as nat) && field.is_value((levels - 2) as nat) && expr_ok(*value, (levels - 2) as nat),
//@         Expr::MakeMap(p0) => levels > 1 && expr_pairs_ok(p0, (levels - 2) as nat),
//@         Expr::Put { map, key, value } => levels > 1 && expr_ok(*map, (levels - 2) as nat) && expr_ok(*key, (levels - 2) as nat) && expr_ok(*value, (levels - 2) as nat),
//@         Expr::Variant { name, payload } => levels > 1 && name.is_value((levels - 2) as nat) && expr_payload_ok(payload, (levels - 2) as nat),
//@         Expr::Match { on, arms } => levels > 1 && expr_ok(*on, (levels - 2) as nat) && arms_ok(arms, (levels - 2) as nat),
//@         Expr::Bind { op, over, bound, body } => levels > 1 && op.is_value((levels - 2) as nat) && expr_ok(*over, (levels - 2) as nat) && bound.is_value((levels - 2) as nat) && expr_ok(*body, (levels - 2) as nat),
//@         Expr::Fold { over, start, total, bound, body } => levels > 1 && expr_ok(*over, (levels - 2) as nat) && expr_ok(*start, (levels - 2) as nat) && total.is_value((levels - 2) as nat) && bound.is_value((levels - 2) as nat) && expr_ok(*body, (levels - 2) as nat),
//@         Expr::Format { template, values } => levels > 1 && template.is_value((levels - 2) as nat) && exprs_ok(values, (levels - 2) as nat),
//@         Expr::CronNext { timer, after } => levels > 1 && timer.is_value((levels - 2) as nat) && expr_ok(*after, (levels - 2) as nat),
//@         Expr::Digest(p0) => levels > 1 && expr_ok(*p0, (levels - 2) as nat),
//@         Expr::Calendar { part, of } => levels > 1 && part.is_value((levels - 2) as nat) && expr_ok(*of, (levels - 2) as nat),
//@     }
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn expr_payload_ok(v: Option<Box<Expr>>, levels: nat) -> bool
//@     decreases v,
//@ {
//@     levels > 0 && match v {
//@         Option::None => true,
//@         Option::Some(p0) => expr_ok(*p0, (levels - 1) as nat),
//@     }
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn arm_ok(v: MatchArm, levels: nat) -> bool
//@     decreases v,
//@ {
//@     levels > 0 && v.variant.is_value((levels - 1) as nat) && v.bound.is_value((levels - 1) as nat) && expr_ok(v.body, (levels - 1) as nat)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn exprs_ok(list: Vec<Expr>, levels: nat) -> bool
//@     decreases list,
//@ {
//@     levels > 0 && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> expr_ok(list@[i], (levels - 1) as nat)
//@ }

//@ pub open(crate) spec fn expr_entries_ascend(list: Vec<(Name, Expr)>) -> bool {
//@     forall|i: int| #![trigger list@[i]] 0 < i < list@.len() ==> form_less(list@[i - 1].0.encoded(), list@[i].0.encoded())
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn expr_entries_item_ok(entry: (Name, Expr), levels: nat) -> bool
//@     decreases entry,
//@ {
//@     entry.0.is_value(levels) && expr_ok(entry.1, levels)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn expr_entries_ok(list: Vec<(Name, Expr)>, levels: nat) -> bool
//@     decreases list,
//@ {
//@     levels > 0 && expr_entries_ascend(list) && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> expr_entries_item_ok(list@[i], (levels - 1) as nat)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn expr_pairs_item_ok(entry: (Expr, Expr), levels: nat) -> bool
//@     decreases entry,
//@ {
//@     expr_ok(entry.0, levels) && expr_ok(entry.1, levels)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn expr_pairs_ok(list: Vec<(Expr, Expr)>, levels: nat) -> bool
//@     decreases list,
//@ {
//@     levels > 0 && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> expr_pairs_item_ok(list@[i], (levels - 1) as nat)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn arms_ok(list: Vec<MatchArm>, levels: nat) -> bool
//@     decreases list,
//@ {
//@     levels > 0 && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> arm_ok(list@[i], (levels - 1) as nat)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn expr_same(one: Expr, two: Expr) -> bool
//@     decreases one,
//@ {
//@     match (one, two) {
//@         (Expr::Literal(p0), Expr::Literal(p0_b)) => p0.same_as(&p0_b),
//@         (Expr::Bound(p0), Expr::Bound(p0_b)) => p0.same_as(&p0_b),
//@         (Expr::This, Expr::This) => true,
//@         (Expr::OwnId, Expr::OwnId) => true,
//@         (Expr::Sender, Expr::Sender) => true,
//@         (Expr::Table(p0), Expr::Table(p0_b)) => p0.same_as(&p0_b),
//@         (Expr::NextTable(p0), Expr::NextTable(p0_b)) => p0.same_as(&p0_b),
//@         (Expr::Input(p0), Expr::Input(p0_b)) => p0.same_as(&p0_b),
//@         (Expr::Context(p0), Expr::Context(p0_b)) => p0.same_as(&p0_b),
//@         (Expr::CausedBy(p0), Expr::CausedBy(p0_b)) => p0.same_as(&p0_b),
//@         (Expr::CallerIs(p0), Expr::CallerIs(p0_b)) => p0.same_as(&p0_b),
//@         (Expr::AgentKindIs(p0), Expr::AgentKindIs(p0_b)) => p0.same_as(&p0_b),
//@         (Expr::Field { of, record, field }, Expr::Field { of: of_b, record: record_b, field: field_b }) => expr_same(*of, *of_b) && record.same_as(&record_b) && field.same_as(&field_b),
//@         (Expr::Stamp { of, which }, Expr::Stamp { of: of_b, which: which_b }) => expr_same(*of, *of_b) && which.same_as(&which_b),
//@         (Expr::Unary(p0, p1), Expr::Unary(p0_b, p1_b)) => p0.same_as(&p0_b) && expr_same(*p1, *p1_b),
//@         (Expr::Binary(p0, p1, p2), Expr::Binary(p0_b, p1_b, p2_b)) => p0.same_as(&p0_b) && expr_same(*p1, *p1_b) && expr_same(*p2, *p2_b),
//@         (Expr::Many(p0, p1), Expr::Many(p0_b, p1_b)) => p0.same_as(&p0_b) && exprs_same(p1, p1_b),
//@         (Expr::If { condition, then, otherwise }, Expr::If { condition: condition_b, then: then_b, otherwise: otherwise_b }) => expr_same(*condition, *condition_b) && expr_same(*then, *then_b) && expr_same(*otherwise, *otherwise_b),
//@         (Expr::MakeRecord(p0), Expr::MakeRecord(p0_b)) => expr_entries_same(*p0.entries, *p0_b.entries),
//@         (Expr::With { of, field, value }, Expr::With { of: of_b, field: field_b, value: value_b }) => expr_same(*of, *of_b) && field.same_as(&field_b) && expr_same(*value, *value_b),
//@         (Expr::MakeMap(p0), Expr::MakeMap(p0_b)) => expr_pairs_same(p0, p0_b),
//@         (Expr::Put { map, key, value }, Expr::Put { map: map_b, key: key_b, value: value_b }) => expr_same(*map, *map_b) && expr_same(*key, *key_b) && expr_same(*value, *value_b),
//@         (Expr::Variant { name, payload }, Expr::Variant { name: name_b, payload: payload_b }) => name.same_as(&name_b) && expr_payload_same(payload, payload_b),
//@         (Expr::Match { on, arms }, Expr::Match { on: on_b, arms: arms_b }) => expr_same(*on, *on_b) && arms_same(arms, arms_b),
//@         (Expr::Bind { op, over, bound, body }, Expr::Bind { op: op_b, over: over_b, bound: bound_b, body: body_b }) => op.same_as(&op_b) && expr_same(*over, *over_b) && bound.same_as(&bound_b) && expr_same(*body, *body_b),
//@         (Expr::Fold { over, start, total, bound, body }, Expr::Fold { over: over_b, start: start_b, total: total_b, bound: bound_b, body: body_b }) => expr_same(*over, *over_b) && expr_same(*start, *start_b) && total.same_as(&total_b) && bound.same_as(&bound_b) && expr_same(*body, *body_b),
//@         (Expr::Format { template, values }, Expr::Format { template: template_b, values: values_b }) => template.same_as(&template_b) && exprs_same(values, values_b),
//@         (Expr::CronNext { timer, after }, Expr::CronNext { timer: timer_b, after: after_b }) => timer.same_as(&timer_b) && expr_same(*after, *after_b),
//@         (Expr::Digest(p0), Expr::Digest(p0_b)) => expr_same(*p0, *p0_b),
//@         (Expr::Calendar { part, of }, Expr::Calendar { part: part_b, of: of_b }) => part.same_as(&part_b) && expr_same(*of, *of_b),
//@         _ => false,
//@     }
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn expr_payload_same(one: Option<Box<Expr>>, two: Option<Box<Expr>>) -> bool
//@     decreases one,
//@ {
//@     match (one, two) {
//@         (Option::None, Option::None) => true,
//@         (Option::Some(p0), Option::Some(p0_b)) => expr_same(*p0, *p0_b),
//@         _ => false,
//@     }
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn arm_same(one: MatchArm, two: MatchArm) -> bool
//@     decreases one,
//@ {
//@     one.variant.same_as(&two.variant) && one.bound.same_as(&two.bound) && expr_same(one.body, two.body)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn exprs_same(one: Vec<Expr>, two: Vec<Expr>) -> bool
//@     decreases one,
//@ {
//@     one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> expr_same(one@[i], two@[i])
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn expr_entries_item_same(one: (Name, Expr), two: (Name, Expr)) -> bool
//@     decreases one,
//@ {
//@     one.0.same_as(&two.0) && expr_same(one.1, two.1)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn expr_entries_same(one: Vec<(Name, Expr)>, two: Vec<(Name, Expr)>) -> bool
//@     decreases one,
//@ {
//@     one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> expr_entries_item_same(one@[i], two@[i])
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn expr_pairs_item_same(one: (Expr, Expr), two: (Expr, Expr)) -> bool
//@     decreases one,
//@ {
//@     expr_same(one.0, two.0) && expr_same(one.1, two.1)
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn expr_pairs_same(one: Vec<(Expr, Expr)>, two: Vec<(Expr, Expr)>) -> bool
//@     decreases one,
//@ {
//@     one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> expr_pairs_item_same(one@[i], two@[i])
//@ }

//@ #[verifier::opaque]
//@ pub open(crate) spec fn arms_same(one: Vec<MatchArm>, two: Vec<MatchArm>) -> bool
//@     decreases one,
//@ {
//@     one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> arm_same(one@[i], two@[i])
//@ }

//@ /// What a Expr at a place says: its tag, then each part after the last.
//@ pub open(crate) spec fn expr_at(input: Seq<u8>, at: int, v: Expr, levels: nat) -> bool {
//@     match v {
//@         Expr::Literal(p0) => input[at] == 0u8 && holds_at(input, at + 1, p0.encoded()) && levels > 0 && p0.is_value((levels - 1) as nat) && expr_form(v).len() == 1 + (p0.encoded()).len(),
//@         Expr::Bound(p0) => input[at] == 1u8 && holds_at(input, at + 1, p0.encoded()) && levels > 0 && p0.is_value((levels - 1) as nat) && expr_form(v).len() == 1 + (p0.encoded()).len(),
//@         Expr::This => input[at] == 2u8 && levels > 0 && expr_form(v).len() == 1,
//@         Expr::OwnId => input[at] == 28u8 && levels > 0 && expr_form(v).len() == 1,
//@         Expr::Sender => input[at] == 29u8 && levels > 0 && expr_form(v).len() == 1,
//@         Expr::Table(p0) => input[at] == 3u8 && holds_at(input, at + 1, p0.encoded()) && levels > 0 && p0.is_value((levels - 1) as nat) && expr_form(v).len() == 1 + (p0.encoded()).len(),
//@         Expr::NextTable(p0) => input[at] == 4u8 && holds_at(input, at + 1, p0.encoded()) && levels > 0 && p0.is_value((levels - 1) as nat) && expr_form(v).len() == 1 + (p0.encoded()).len(),
//@         Expr::Input(p0) => input[at] == 5u8 && holds_at(input, at + 1, p0.encoded()) && levels > 0 && p0.is_value((levels - 1) as nat) && expr_form(v).len() == 1 + (p0.encoded()).len(),
//@         Expr::Context(p0) => input[at] == 6u8 && holds_at(input, at + 1, p0.encoded()) && levels > 0 && p0.is_value((levels - 1) as nat) && expr_form(v).len() == 1 + (p0.encoded()).len(),
//@         Expr::CausedBy(p0) => input[at] == 7u8 && holds_at(input, at + 1, p0.encoded()) && levels > 0 && p0.is_value((levels - 1) as nat) && expr_form(v).len() == 1 + (p0.encoded()).len(),
//@         Expr::CallerIs(p0) => input[at] == 8u8 && holds_at(input, at + 1, p0.encoded()) && levels > 0 && p0.is_value((levels - 1) as nat) && expr_form(v).len() == 1 + (p0.encoded()).len(),
//@         Expr::AgentKindIs(p0) => input[at] == 27u8 && holds_at(input, at + 1, p0.encoded()) && levels > 0 && p0.is_value((levels - 1) as nat) && expr_form(v).len() == 1 + (p0.encoded()).len(),
//@         Expr::Field { of, record, field } => input[at] == 9u8 && holds_at(input, at + 1, expr_form(*of)) && holds_at(input, at + 1 + (expr_form(*of)).len(), record.encoded()) && holds_at(input, at + 1 + (expr_form(*of)).len() + (record.encoded()).len(), field.encoded()) && expr_ok(*of, levels) && record.is_value(levels) && field.is_value(levels) && expr_form(v).len() == 1 + (expr_form(*of)).len() + (record.encoded()).len() + (field.encoded()).len(),
//@         Expr::Stamp { of, which } => input[at] == 10u8 && holds_at(input, at + 1, expr_form(*of)) && holds_at(input, at + 1 + (expr_form(*of)).len(), which.encoded()) && levels > 0 && expr_ok(*of, (levels - 1) as nat) && which.is_value((levels - 1) as nat) && expr_form(v).len() == 1 + (expr_form(*of)).len() + (which.encoded()).len(),
//@         Expr::Unary(p0, p1) => input[at] == 11u8 && holds_at(input, at + 1, p0.encoded()) && holds_at(input, at + 1 + (p0.encoded()).len(), expr_form(*p1)) && p0.is_value(levels) && expr_ok(*p1, levels) && expr_form(v).len() == 1 + (p0.encoded()).len() + (expr_form(*p1)).len(),
//@         Expr::Binary(p0, p1, p2) => input[at] == 12u8 && holds_at(input, at + 1, p0.encoded()) && holds_at(input, at + 1 + (p0.encoded()).len(), expr_form(*p1)) && holds_at(input, at + 1 + (p0.encoded()).len() + (expr_form(*p1)).len(), expr_form(*p2)) && p0.is_value(levels) && expr_ok(*p1, levels) && expr_ok(*p2, levels) && expr_form(v).len() == 1 + (p0.encoded()).len() + (expr_form(*p1)).len() + (expr_form(*p2)).len(),
//@         Expr::Many(p0, p1) => input[at] == 13u8 && holds_at(input, at + 1, p0.encoded()) && holds_at(input, at + 1 + (p0.encoded()).len(), exprs_form(p1)) && p0.is_value(levels) && exprs_ok(p1, levels) && expr_form(v).len() == 1 + (p0.encoded()).len() + (exprs_form(p1)).len(),
//@         Expr::If { condition, then, otherwise } => input[at] == 14u8 && holds_at(input, at + 1, expr_form(*condition)) && holds_at(input, at + 1 + (expr_form(*condition)).len(), expr_form(*then)) && holds_at(input, at + 1 + (expr_form(*condition)).len() + (expr_form(*then)).len(), expr_form(*otherwise)) && expr_ok(*condition, levels) && expr_ok(*then, levels) && expr_ok(*otherwise, levels) && expr_form(v).len() == 1 + (expr_form(*condition)).len() + (expr_form(*then)).len() + (expr_form(*otherwise)).len(),
//@         Expr::MakeRecord(p0) => input[at] == 15u8 && holds_at(input, at + 1, expr_entries_form(*p0.entries)) && levels > 0 && expr_entries_ok(*p0.entries, (levels - 1) as nat) && expr_form(v).len() == 1 + (expr_entries_form(*p0.entries)).len(),
//@         Expr::With { of, field, value } => input[at] == 16u8 && holds_at(input, at + 1, expr_form(*of)) && holds_at(input, at + 1 + (expr_form(*of)).len(), field.encoded()) && holds_at(input, at + 1 + (expr_form(*of)).len() + (field.encoded()).len(), expr_form(*value)) && levels > 0 && expr_ok(*of, (levels - 1) as nat) && field.is_value((levels - 1) as nat) && expr_ok(*value, (levels - 1) as nat) && expr_form(v).len() == 1 + (expr_form(*of)).len() + (field.encoded()).len() + (expr_form(*value)).len(),
//@         Expr::MakeMap(p0) => input[at] == 17u8 && holds_at(input, at + 1, expr_pairs_form(p0)) && levels > 0 && expr_pairs_ok(p0, (levels - 1) as nat) && expr_form(v).len() == 1 + (expr_pairs_form(p0)).len(),
//@         Expr::Put { map, key, value } => input[at] == 18u8 && holds_at(input, at + 1, expr_form(*map)) && holds_at(input, at + 1 + (expr_form(*map)).len(), expr_form(*key)) && holds_at(input, at + 1 + (expr_form(*map)).len() + (expr_form(*key)).len(), expr_form(*value)) && levels > 0 && expr_ok(*map, (levels - 1) as nat) && expr_ok(*key, (levels - 1) as nat) && expr_ok(*value, (levels - 1) as nat) && expr_form(v).len() == 1 + (expr_form(*map)).len() + (expr_form(*key)).len() + (expr_form(*value)).len(),
//@         Expr::Variant { name, payload } => input[at] == 19u8 && holds_at(input, at + 1, name.encoded()) && holds_at(input, at + 1 + (name.encoded()).len(), expr_payload_form(payload)) && levels > 0 && name.is_value((levels - 1) as nat) && expr_payload_ok(payload, (levels - 1) as nat) && expr_form(v).len() == 1 + (name.encoded()).len() + (expr_payload_form(payload)).len(),
//@         Expr::Match { on, arms } => input[at] == 20u8 && holds_at(input, at + 1, expr_form(*on)) && holds_at(input, at + 1 + (expr_form(*on)).len(), arms_form(arms)) && levels > 0 && expr_ok(*on, (levels - 1) as nat) && arms_ok(arms, (levels - 1) as nat) && expr_form(v).len() == 1 + (expr_form(*on)).len() + (arms_form(arms)).len(),
//@         Expr::Bind { op, over, bound, body } => input[at] == 21u8 && holds_at(input, at + 1, op.encoded()) && holds_at(input, at + 1 + (op.encoded()).len(), expr_form(*over)) && holds_at(input, at + 1 + (op.encoded()).len() + (expr_form(*over)).len(), bound.encoded()) && holds_at(input, at + 1 + (op.encoded()).len() + (expr_form(*over)).len() + (bound.encoded()).len(), expr_form(*body)) && levels > 0 && op.is_value((levels - 1) as nat) && expr_ok(*over, (levels - 1) as nat) && bound.is_value((levels - 1) as nat) && expr_ok(*body, (levels - 1) as nat) && expr_form(v).len() == 1 + (op.encoded()).len() + (expr_form(*over)).len() + (bound.encoded()).len() + (expr_form(*body)).len(),
//@         Expr::Fold { over, start, total, bound, body } => input[at] == 22u8 && holds_at(input, at + 1, expr_form(*over)) && holds_at(input, at + 1 + (expr_form(*over)).len(), expr_form(*start)) && holds_at(input, at + 1 + (expr_form(*over)).len() + (expr_form(*start)).len(), total.encoded()) && holds_at(input, at + 1 + (expr_form(*over)).len() + (expr_form(*start)).len() + (total.encoded()).len(), bound.encoded()) && holds_at(input, at + 1 + (expr_form(*over)).len() + (expr_form(*start)).len() + (total.encoded()).len() + (bound.encoded()).len(), expr_form(*body)) && levels > 0 && expr_ok(*over, (levels - 1) as nat) && expr_ok(*start, (levels - 1) as nat) && total.is_value((levels - 1) as nat) && bound.is_value((levels - 1) as nat) && expr_ok(*body, (levels - 1) as nat) && expr_form(v).len() == 1 + (expr_form(*over)).len() + (expr_form(*start)).len() + (total.encoded()).len() + (bound.encoded()).len() + (expr_form(*body)).len(),
//@         Expr::Format { template, values } => input[at] == 23u8 && holds_at(input, at + 1, template.encoded()) && holds_at(input, at + 1 + (template.encoded()).len(), exprs_form(values)) && levels > 0 && template.is_value((levels - 1) as nat) && exprs_ok(values, (levels - 1) as nat) && expr_form(v).len() == 1 + (template.encoded()).len() + (exprs_form(values)).len(),
//@         Expr::CronNext { timer, after } => input[at] == 24u8 && holds_at(input, at + 1, timer.encoded()) && holds_at(input, at + 1 + (timer.encoded()).len(), expr_form(*after)) && levels > 0 && timer.is_value((levels - 1) as nat) && expr_ok(*after, (levels - 1) as nat) && expr_form(v).len() == 1 + (timer.encoded()).len() + (expr_form(*after)).len(),
//@         Expr::Digest(p0) => input[at] == 25u8 && holds_at(input, at + 1, expr_form(*p0)) && levels > 0 && expr_ok(*p0, (levels - 1) as nat) && expr_form(v).len() == 1 + (expr_form(*p0)).len(),
//@         Expr::Calendar { part, of } => input[at] == 26u8 && holds_at(input, at + 1, part.encoded()) && holds_at(input, at + 1 + (part.encoded()).len(), expr_form(*of)) && levels > 0 && part.is_value((levels - 1) as nat) && expr_ok(*of, (levels - 1) as nat) && expr_form(v).len() == 1 + (part.encoded()).len() + (expr_form(*of)).len(),
//@     }
//@ }

//@ pub(crate) proof fn lemma_expr_at(input: Seq<u8>, at: int, v: Expr, levels: nat)
//@     requires 0 <= at, holds_at(input, at, expr_form(v)), expr_ok(v, levels),
//@     ensures at < input.len(), levels > 0, expr_at(input, at, v, (levels - 1) as nat),
//@ {
//@     if expr_is_leaf(v) {
//@         lemma_expr_at_leaf(input, at, v, levels);
//@     } else {
//@         lemma_expr_at_parts(input, at, v, levels);
//@     }
//@ }

//@ /// `lemma_expr_at` of the forms that hold no expression.
//@ proof fn lemma_expr_at_leaf(input: Seq<u8>, at: int, v: Expr, levels: nat)
//@     requires 0 <= at, holds_at(input, at, expr_form(v)), expr_ok(v, levels), expr_is_leaf(v),
//@     ensures at < input.len(), levels > 0, expr_at(input, at, v, (levels - 1) as nat),
//@ {
//@     lemma_expr_form(v);
//@     lemma_expr_ok(v, levels);
//@     match v {
//@         Expr::Literal(p0) => {
//@             lemma_holds_at_both(input, at, seq![0u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 0u8);
//@         }
//@         Expr::Bound(p0) => {
//@             lemma_holds_at_both(input, at, seq![1u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 1u8);
//@         }
//@         Expr::This => {
//@             lemma_holds_at_tag(input, at, 2u8);
//@         }
//@         Expr::OwnId => {
//@             lemma_holds_at_tag(input, at, 28u8);
//@         }
//@         Expr::Sender => {
//@             lemma_holds_at_tag(input, at, 29u8);
//@         }
//@         Expr::Table(p0) => {
//@             lemma_holds_at_both(input, at, seq![3u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 3u8);
//@         }
//@         Expr::NextTable(p0) => {
//@             lemma_holds_at_both(input, at, seq![4u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 4u8);
//@         }
//@         Expr::Input(p0) => {
//@             lemma_holds_at_both(input, at, seq![5u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 5u8);
//@         }
//@         Expr::Context(p0) => {
//@             lemma_holds_at_both(input, at, seq![6u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 6u8);
//@         }
//@         Expr::CausedBy(p0) => {
//@             lemma_holds_at_both(input, at, seq![7u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 7u8);
//@         }
//@         Expr::CallerIs(p0) => {
//@             lemma_holds_at_both(input, at, seq![8u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 8u8);
//@         }
//@         Expr::AgentKindIs(p0) => {
//@             lemma_holds_at_both(input, at, seq![27u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 27u8);
//@         }
//@         _ => {}
//@     }
//@ }

//@ /// `lemma_expr_at` of the forms that hold one.
//@ proof fn lemma_expr_at_parts(input: Seq<u8>, at: int, v: Expr, levels: nat)
//@     requires 0 <= at, holds_at(input, at, expr_form(v)), expr_ok(v, levels), !expr_is_leaf(v),
//@     ensures at < input.len(), levels > 0, expr_at(input, at, v, (levels - 1) as nat),
//@ {
//@     lemma_expr_form(v);
//@     lemma_expr_ok(v, levels);
//@     match v {
//@         Expr::Field { of, record, field } => {
//@             lemma_holds_at_both(input, at, seq![9u8] + expr_form(*of) + record.encoded(), field.encoded());
//@             lemma_holds_at_both(input, at, seq![9u8] + expr_form(*of), record.encoded());
//@             lemma_holds_at_both(input, at, seq![9u8], expr_form(*of));
//@             lemma_holds_at_tag(input, at, 9u8);
//@         }
//@         Expr::Stamp { of, which } => {
//@             lemma_holds_at_both(input, at, seq![10u8] + expr_form(*of), which.encoded());
//@             lemma_holds_at_both(input, at, seq![10u8], expr_form(*of));
//@             lemma_holds_at_tag(input, at, 10u8);
//@         }
//@         Expr::Unary(p0, p1) => {
//@             lemma_holds_at_both(input, at, seq![11u8] + p0.encoded(), expr_form(*p1));
//@             lemma_holds_at_both(input, at, seq![11u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 11u8);
//@         }
//@         Expr::Binary(p0, p1, p2) => {
//@             lemma_holds_at_both(input, at, seq![12u8] + p0.encoded() + expr_form(*p1), expr_form(*p2));
//@             lemma_holds_at_both(input, at, seq![12u8] + p0.encoded(), expr_form(*p1));
//@             lemma_holds_at_both(input, at, seq![12u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 12u8);
//@         }
//@         Expr::Many(p0, p1) => {
//@             lemma_holds_at_both(input, at, seq![13u8] + p0.encoded(), exprs_form(p1));
//@             lemma_holds_at_both(input, at, seq![13u8], p0.encoded());
//@             lemma_holds_at_tag(input, at, 13u8);
//@         }
//@         Expr::If { condition, then, otherwise } => {
//@             lemma_holds_at_both(input, at, seq![14u8] + expr_form(*condition) + expr_form(*then), expr_form(*otherwise));
//@             lemma_holds_at_both(input, at, seq![14u8] + expr_form(*condition), expr_form(*then));
//@             lemma_holds_at_both(input, at, seq![14u8], expr_form(*condition));
//@             lemma_holds_at_tag(input, at, 14u8);
//@         }
//@         Expr::MakeRecord(p0) => {
//@             lemma_holds_at_both(input, at, seq![15u8], expr_entries_form(p0.list()));
//@             lemma_holds_at_tag(input, at, 15u8);
//@         }
//@         Expr::With { of, field, value } => {
//@             lemma_holds_at_both(input, at, seq![16u8] + expr_form(*of) + field.encoded(), expr_form(*value));
//@             lemma_holds_at_both(input, at, seq![16u8] + expr_form(*of), field.encoded());
//@             lemma_holds_at_both(input, at, seq![16u8], expr_form(*of));
//@             lemma_holds_at_tag(input, at, 16u8);
//@         }
//@         Expr::MakeMap(p0) => {
//@             lemma_holds_at_both(input, at, seq![17u8], expr_pairs_form(p0));
//@             lemma_holds_at_tag(input, at, 17u8);
//@         }
//@         Expr::Put { map, key, value } => {
//@             lemma_holds_at_both(input, at, seq![18u8] + expr_form(*map) + expr_form(*key), expr_form(*value));
//@             lemma_holds_at_both(input, at, seq![18u8] + expr_form(*map), expr_form(*key));
//@             lemma_holds_at_both(input, at, seq![18u8], expr_form(*map));
//@             lemma_holds_at_tag(input, at, 18u8);
//@         }
//@         Expr::Variant { name, payload } => {
//@             lemma_holds_at_both(input, at, seq![19u8] + name.encoded(), expr_payload_form(payload));
//@             lemma_holds_at_both(input, at, seq![19u8], name.encoded());
//@             lemma_holds_at_tag(input, at, 19u8);
//@         }
//@         Expr::Match { on, arms } => {
//@             lemma_holds_at_both(input, at, seq![20u8] + expr_form(*on), arms_form(arms));
//@             lemma_holds_at_both(input, at, seq![20u8], expr_form(*on));
//@             lemma_holds_at_tag(input, at, 20u8);
//@         }
//@         Expr::Bind { op, over, bound, body } => {
//@             lemma_holds_at_both(input, at, seq![21u8] + op.encoded() + expr_form(*over) + bound.encoded(), expr_form(*body));
//@             lemma_holds_at_both(input, at, seq![21u8] + op.encoded() + expr_form(*over), bound.encoded());
//@             lemma_holds_at_both(input, at, seq![21u8] + op.encoded(), expr_form(*over));
//@             lemma_holds_at_both(input, at, seq![21u8], op.encoded());
//@             lemma_holds_at_tag(input, at, 21u8);
//@         }
//@         Expr::Fold { over, start, total, bound, body } => {
//@             lemma_holds_at_both(input, at, seq![22u8] + expr_form(*over) + expr_form(*start) + total.encoded() + bound.encoded(), expr_form(*body));
//@             lemma_holds_at_both(input, at, seq![22u8] + expr_form(*over) + expr_form(*start) + total.encoded(), bound.encoded());
//@             lemma_holds_at_both(input, at, seq![22u8] + expr_form(*over) + expr_form(*start), total.encoded());
//@             lemma_holds_at_both(input, at, seq![22u8] + expr_form(*over), expr_form(*start));
//@             lemma_holds_at_both(input, at, seq![22u8], expr_form(*over));
//@             lemma_holds_at_tag(input, at, 22u8);
//@         }
//@         Expr::Format { template, values } => {
//@             lemma_holds_at_both(input, at, seq![23u8] + template.encoded(), exprs_form(values));
//@             lemma_holds_at_both(input, at, seq![23u8], template.encoded());
//@             lemma_holds_at_tag(input, at, 23u8);
//@         }
//@         Expr::CronNext { timer, after } => {
//@             lemma_holds_at_both(input, at, seq![24u8] + timer.encoded(), expr_form(*after));
//@             lemma_holds_at_both(input, at, seq![24u8], timer.encoded());
//@             lemma_holds_at_tag(input, at, 24u8);
//@         }
//@         Expr::Digest(p0) => {
//@             lemma_holds_at_both(input, at, seq![25u8], expr_form(*p0));
//@             lemma_holds_at_tag(input, at, 25u8);
//@         }
//@         Expr::Calendar { part, of } => {
//@             lemma_holds_at_both(input, at, seq![26u8] + part.encoded(), expr_form(*of));
//@             lemma_holds_at_both(input, at, seq![26u8], part.encoded());
//@             lemma_holds_at_tag(input, at, 26u8);
//@         }
//@         _ => {}
//@     }
//@ }

//@ pub(crate) proof fn lemma_expr_form(v: Expr)
//@     ensures expr_form(v) == match v {
//@         Expr::Literal(p0) => seq![0u8] + p0.encoded(),
//@         Expr::Bound(p0) => seq![1u8] + p0.encoded(),
//@         Expr::This => seq![2u8],
//@         Expr::OwnId => seq![28u8],
//@         Expr::Sender => seq![29u8],
//@         Expr::Table(p0) => seq![3u8] + p0.encoded(),
//@         Expr::NextTable(p0) => seq![4u8] + p0.encoded(),
//@         Expr::Input(p0) => seq![5u8] + p0.encoded(),
//@         Expr::Context(p0) => seq![6u8] + p0.encoded(),
//@         Expr::CausedBy(p0) => seq![7u8] + p0.encoded(),
//@         Expr::CallerIs(p0) => seq![8u8] + p0.encoded(),
//@         Expr::AgentKindIs(p0) => seq![27u8] + p0.encoded(),
//@         Expr::Field { of, record, field } => seq![9u8] + expr_form(*of) + record.encoded() + field.encoded(),
//@         Expr::Stamp { of, which } => seq![10u8] + expr_form(*of) + which.encoded(),
//@         Expr::Unary(p0, p1) => seq![11u8] + p0.encoded() + expr_form(*p1),
//@         Expr::Binary(p0, p1, p2) => seq![12u8] + p0.encoded() + expr_form(*p1) + expr_form(*p2),
//@         Expr::Many(p0, p1) => seq![13u8] + p0.encoded() + exprs_form(p1),
//@         Expr::If { condition, then, otherwise } => seq![14u8] + expr_form(*condition) + expr_form(*then) + expr_form(*otherwise),
//@         Expr::MakeRecord(p0) => seq![15u8] + expr_entries_form(*p0.entries),
//@         Expr::With { of, field, value } => seq![16u8] + expr_form(*of) + field.encoded() + expr_form(*value),
//@         Expr::MakeMap(p0) => seq![17u8] + expr_pairs_form(p0),
//@         Expr::Put { map, key, value } => seq![18u8] + expr_form(*map) + expr_form(*key) + expr_form(*value),
//@         Expr::Variant { name, payload } => seq![19u8] + name.encoded() + expr_payload_form(payload),
//@         Expr::Match { on, arms } => seq![20u8] + expr_form(*on) + arms_form(arms),
//@         Expr::Bind { op, over, bound, body } => seq![21u8] + op.encoded() + expr_form(*over) + bound.encoded() + expr_form(*body),
//@         Expr::Fold { over, start, total, bound, body } => seq![22u8] + expr_form(*over) + expr_form(*start) + total.encoded() + bound.encoded() + expr_form(*body),
//@         Expr::Format { template, values } => seq![23u8] + template.encoded() + exprs_form(values),
//@         Expr::CronNext { timer, after } => seq![24u8] + timer.encoded() + expr_form(*after),
//@         Expr::Digest(p0) => seq![25u8] + expr_form(*p0),
//@         Expr::Calendar { part, of } => seq![26u8] + part.encoded() + expr_form(*of),
//@     },
//@ {
//@     reveal(expr_form);
//@     reveal(expr_payload_form);
//@     reveal(arm_form);
//@     reveal(exprs_forms);
//@     reveal(exprs_form);
//@     reveal(expr_entries_forms);
//@     reveal(expr_entries_form);
//@     reveal(expr_pairs_forms);
//@     reveal(expr_pairs_form);
//@     reveal(arms_forms);
//@     reveal(arms_form);
//@ }

//@ pub(crate) proof fn lemma_expr_ok(v: Expr, levels: nat)
//@     ensures expr_ok(v, levels) == (levels > 0 && match v {
//@         Expr::Literal(p0) => levels > 1 && p0.is_value((levels - 2) as nat),
//@         Expr::Bound(p0) => levels > 1 && p0.is_value((levels - 2) as nat),
//@         Expr::This => levels > 1,
//@         Expr::OwnId => levels > 1,
//@         Expr::Sender => levels > 1,
//@         Expr::Table(p0) => levels > 1 && p0.is_value((levels - 2) as nat),
//@         Expr::NextTable(p0) => levels > 1 && p0.is_value((levels - 2) as nat),
//@         Expr::Input(p0) => levels > 1 && p0.is_value((levels - 2) as nat),
//@         Expr::Context(p0) => levels > 1 && p0.is_value((levels - 2) as nat),
//@         Expr::CausedBy(p0) => levels > 1 && p0.is_value((levels - 2) as nat),
//@         Expr::CallerIs(p0) => levels > 1 && p0.is_value((levels - 2) as nat),
//@         Expr::AgentKindIs(p0) => levels > 1 && p0.is_value((levels - 2) as nat),
//@         Expr::Field { of, record, field } => expr_ok(*of, (levels - 1) as nat) && record.is_value((levels - 1) as nat) && field.is_value((levels - 1) as nat),
//@         Expr::Stamp { of, which } => levels > 1 && expr_ok(*of, (levels - 2) as nat) && which.is_value((levels - 2) as nat),
//@         Expr::Unary(p0, p1) => p0.is_value((levels - 1) as nat) && expr_ok(*p1, (levels - 1) as nat),
//@         Expr::Binary(p0, p1, p2) => p0.is_value((levels - 1) as nat) && expr_ok(*p1, (levels - 1) as nat) && expr_ok(*p2, (levels - 1) as nat),
//@         Expr::Many(p0, p1) => p0.is_value((levels - 1) as nat) && exprs_ok(p1, (levels - 1) as nat),
//@         Expr::If { condition, then, otherwise } => expr_ok(*condition, (levels - 1) as nat) && expr_ok(*then, (levels - 1) as nat) && expr_ok(*otherwise, (levels - 1) as nat),
//@         Expr::MakeRecord(p0) => levels > 1 && expr_entries_ok(*p0.entries, (levels - 2) as nat),
//@         Expr::With { of, field, value } => levels > 1 && expr_ok(*of, (levels - 2) as nat) && field.is_value((levels - 2) as nat) && expr_ok(*value, (levels - 2) as nat),
//@         Expr::MakeMap(p0) => levels > 1 && expr_pairs_ok(p0, (levels - 2) as nat),
//@         Expr::Put { map, key, value } => levels > 1 && expr_ok(*map, (levels - 2) as nat) && expr_ok(*key, (levels - 2) as nat) && expr_ok(*value, (levels - 2) as nat),
//@         Expr::Variant { name, payload } => levels > 1 && name.is_value((levels - 2) as nat) && expr_payload_ok(payload, (levels - 2) as nat),
//@         Expr::Match { on, arms } => levels > 1 && expr_ok(*on, (levels - 2) as nat) && arms_ok(arms, (levels - 2) as nat),
//@         Expr::Bind { op, over, bound, body } => levels > 1 && op.is_value((levels - 2) as nat) && expr_ok(*over, (levels - 2) as nat) && bound.is_value((levels - 2) as nat) && expr_ok(*body, (levels - 2) as nat),
//@         Expr::Fold { over, start, total, bound, body } => levels > 1 && expr_ok(*over, (levels - 2) as nat) && expr_ok(*start, (levels - 2) as nat) && total.is_value((levels - 2) as nat) && bound.is_value((levels - 2) as nat) && expr_ok(*body, (levels - 2) as nat),
//@         Expr::Format { template, values } => levels > 1 && template.is_value((levels - 2) as nat) && exprs_ok(values, (levels - 2) as nat),
//@         Expr::CronNext { timer, after } => levels > 1 && timer.is_value((levels - 2) as nat) && expr_ok(*after, (levels - 2) as nat),
//@         Expr::Digest(p0) => levels > 1 && expr_ok(*p0, (levels - 2) as nat),
//@         Expr::Calendar { part, of } => levels > 1 && part.is_value((levels - 2) as nat) && expr_ok(*of, (levels - 2) as nat),
//@     }),
//@ {
//@     reveal(expr_ok);
//@     reveal(expr_payload_ok);
//@     reveal(arm_ok);
//@     reveal(exprs_ok);
//@     reveal(expr_entries_ok);
//@     reveal(expr_entries_item_ok);
//@     reveal(expr_pairs_ok);
//@     reveal(expr_pairs_item_ok);
//@     reveal(arms_ok);
//@ }

//@ pub(crate) proof fn lemma_expr_same(one: Expr, two: Expr)
//@     ensures expr_same(one, two) == match (one, two) {
//@         (Expr::Literal(p0), Expr::Literal(p0_b)) => p0.same_as(&p0_b),
//@         (Expr::Bound(p0), Expr::Bound(p0_b)) => p0.same_as(&p0_b),
//@         (Expr::This, Expr::This) => true,
//@         (Expr::OwnId, Expr::OwnId) => true,
//@         (Expr::Sender, Expr::Sender) => true,
//@         (Expr::Table(p0), Expr::Table(p0_b)) => p0.same_as(&p0_b),
//@         (Expr::NextTable(p0), Expr::NextTable(p0_b)) => p0.same_as(&p0_b),
//@         (Expr::Input(p0), Expr::Input(p0_b)) => p0.same_as(&p0_b),
//@         (Expr::Context(p0), Expr::Context(p0_b)) => p0.same_as(&p0_b),
//@         (Expr::CausedBy(p0), Expr::CausedBy(p0_b)) => p0.same_as(&p0_b),
//@         (Expr::CallerIs(p0), Expr::CallerIs(p0_b)) => p0.same_as(&p0_b),
//@         (Expr::AgentKindIs(p0), Expr::AgentKindIs(p0_b)) => p0.same_as(&p0_b),
//@         (Expr::Field { of, record, field }, Expr::Field { of: of_b, record: record_b, field: field_b }) => expr_same(*of, *of_b) && record.same_as(&record_b) && field.same_as(&field_b),
//@         (Expr::Stamp { of, which }, Expr::Stamp { of: of_b, which: which_b }) => expr_same(*of, *of_b) && which.same_as(&which_b),
//@         (Expr::Unary(p0, p1), Expr::Unary(p0_b, p1_b)) => p0.same_as(&p0_b) && expr_same(*p1, *p1_b),
//@         (Expr::Binary(p0, p1, p2), Expr::Binary(p0_b, p1_b, p2_b)) => p0.same_as(&p0_b) && expr_same(*p1, *p1_b) && expr_same(*p2, *p2_b),
//@         (Expr::Many(p0, p1), Expr::Many(p0_b, p1_b)) => p0.same_as(&p0_b) && exprs_same(p1, p1_b),
//@         (Expr::If { condition, then, otherwise }, Expr::If { condition: condition_b, then: then_b, otherwise: otherwise_b }) => expr_same(*condition, *condition_b) && expr_same(*then, *then_b) && expr_same(*otherwise, *otherwise_b),
//@         (Expr::MakeRecord(p0), Expr::MakeRecord(p0_b)) => expr_entries_same(*p0.entries, *p0_b.entries),
//@         (Expr::With { of, field, value }, Expr::With { of: of_b, field: field_b, value: value_b }) => expr_same(*of, *of_b) && field.same_as(&field_b) && expr_same(*value, *value_b),
//@         (Expr::MakeMap(p0), Expr::MakeMap(p0_b)) => expr_pairs_same(p0, p0_b),
//@         (Expr::Put { map, key, value }, Expr::Put { map: map_b, key: key_b, value: value_b }) => expr_same(*map, *map_b) && expr_same(*key, *key_b) && expr_same(*value, *value_b),
//@         (Expr::Variant { name, payload }, Expr::Variant { name: name_b, payload: payload_b }) => name.same_as(&name_b) && expr_payload_same(payload, payload_b),
//@         (Expr::Match { on, arms }, Expr::Match { on: on_b, arms: arms_b }) => expr_same(*on, *on_b) && arms_same(arms, arms_b),
//@         (Expr::Bind { op, over, bound, body }, Expr::Bind { op: op_b, over: over_b, bound: bound_b, body: body_b }) => op.same_as(&op_b) && expr_same(*over, *over_b) && bound.same_as(&bound_b) && expr_same(*body, *body_b),
//@         (Expr::Fold { over, start, total, bound, body }, Expr::Fold { over: over_b, start: start_b, total: total_b, bound: bound_b, body: body_b }) => expr_same(*over, *over_b) && expr_same(*start, *start_b) && total.same_as(&total_b) && bound.same_as(&bound_b) && expr_same(*body, *body_b),
//@         (Expr::Format { template, values }, Expr::Format { template: template_b, values: values_b }) => template.same_as(&template_b) && exprs_same(values, values_b),
//@         (Expr::CronNext { timer, after }, Expr::CronNext { timer: timer_b, after: after_b }) => timer.same_as(&timer_b) && expr_same(*after, *after_b),
//@         (Expr::Digest(p0), Expr::Digest(p0_b)) => expr_same(*p0, *p0_b),
//@         (Expr::Calendar { part, of }, Expr::Calendar { part: part_b, of: of_b }) => part.same_as(&part_b) && expr_same(*of, *of_b),
//@         _ => false,
//@     },
//@ {
//@     reveal(expr_same);
//@     reveal(expr_payload_same);
//@     reveal(arm_same);
//@     reveal(exprs_same);
//@     reveal(expr_entries_same);
//@     reveal(expr_entries_item_same);
//@     reveal(expr_pairs_same);
//@     reveal(expr_pairs_item_same);
//@     reveal(arms_same);
//@ }

//@ /// What a Option<Box<Expr>> at a place says: its tag, then each part after the last.
//@ pub open(crate) spec fn expr_payload_at(input: Seq<u8>, at: int, v: Option<Box<Expr>>, levels: nat) -> bool {
//@     match v {
//@         Option::None => input[at] == 0u8 && expr_payload_form(v).len() == 1,
//@         Option::Some(p0) => input[at] == 1u8 && holds_at(input, at + 1, expr_form(*p0)) && expr_ok(*p0, levels) && expr_payload_form(v).len() == 1 + (expr_form(*p0)).len(),
//@     }
//@ }

//@ pub(crate) proof fn lemma_expr_payload_at(input: Seq<u8>, at: int, v: Option<Box<Expr>>, levels: nat)
//@     requires 0 <= at, holds_at(input, at, expr_payload_form(v)), expr_payload_ok(v, levels),
//@     ensures at < input.len(), levels > 0, expr_payload_at(input, at, v, (levels - 1) as nat),
//@ {
//@     lemma_expr_payload_form(v);
//@     lemma_expr_payload_ok(v, levels);
//@     match v {
//@         Option::None => {
//@             lemma_holds_at_tag(input, at, 0u8);
//@         }
//@         Option::Some(p0) => {
//@             lemma_holds_at_both(input, at, seq![1u8], expr_form(*p0));
//@             lemma_holds_at_tag(input, at, 1u8);
//@         }
//@     }
//@ }

//@ pub(crate) proof fn lemma_expr_payload_form(v: Option<Box<Expr>>)
//@     ensures expr_payload_form(v) == match v {
//@         Option::None => seq![0u8],
//@         Option::Some(p0) => seq![1u8] + expr_form(*p0),
//@     },
//@ {
//@     reveal(expr_form);
//@     reveal(expr_payload_form);
//@     reveal(arm_form);
//@     reveal(exprs_forms);
//@     reveal(exprs_form);
//@     reveal(expr_entries_forms);
//@     reveal(expr_entries_form);
//@     reveal(expr_pairs_forms);
//@     reveal(expr_pairs_form);
//@     reveal(arms_forms);
//@     reveal(arms_form);
//@ }

//@ pub(crate) proof fn lemma_expr_payload_ok(v: Option<Box<Expr>>, levels: nat)
//@     ensures expr_payload_ok(v, levels) == (levels > 0 && match v {
//@         Option::None => true,
//@         Option::Some(p0) => expr_ok(*p0, (levels - 1) as nat),
//@     }),
//@ {
//@     reveal(expr_ok);
//@     reveal(expr_payload_ok);
//@     reveal(arm_ok);
//@     reveal(exprs_ok);
//@     reveal(expr_entries_ok);
//@     reveal(expr_entries_item_ok);
//@     reveal(expr_pairs_ok);
//@     reveal(expr_pairs_item_ok);
//@     reveal(arms_ok);
//@ }

//@ pub(crate) proof fn lemma_expr_payload_same(one: Option<Box<Expr>>, two: Option<Box<Expr>>)
//@     ensures expr_payload_same(one, two) == match (one, two) {
//@         (Option::None, Option::None) => true,
//@         (Option::Some(p0), Option::Some(p0_b)) => expr_same(*p0, *p0_b),
//@         _ => false,
//@     },
//@ {
//@     reveal(expr_same);
//@     reveal(expr_payload_same);
//@     reveal(arm_same);
//@     reveal(exprs_same);
//@     reveal(expr_entries_same);
//@     reveal(expr_entries_item_same);
//@     reveal(expr_pairs_same);
//@     reveal(expr_pairs_item_same);
//@     reveal(arms_same);
//@ }

//@ pub open(crate) spec fn arm_at(input: Seq<u8>, at: int, v: MatchArm, levels: nat) -> bool {
//@     holds_at(input, at, v.variant.encoded()) && holds_at(input, at + (v.variant.encoded()).len(), v.bound.encoded()) && holds_at(input, at + (v.variant.encoded()).len() + (v.bound.encoded()).len(), expr_form(v.body)) && v.variant.is_value(levels) && v.bound.is_value(levels) && expr_ok(v.body, levels) && arm_form(v).len() == (v.variant.encoded()).len() + (v.bound.encoded()).len() + (expr_form(v.body)).len()
//@ }

//@ pub(crate) proof fn lemma_arm_at(input: Seq<u8>, at: int, v: MatchArm, levels: nat)
//@     requires 0 <= at, holds_at(input, at, arm_form(v)), arm_ok(v, levels),
//@     ensures levels > 0, arm_at(input, at, v, (levels - 1) as nat),
//@ {
//@     reveal(expr_form);
//@     reveal(expr_payload_form);
//@     reveal(arm_form);
//@     reveal(exprs_forms);
//@     reveal(exprs_form);
//@     reveal(expr_entries_forms);
//@     reveal(expr_entries_form);
//@     reveal(expr_pairs_forms);
//@     reveal(expr_pairs_form);
//@     reveal(arms_forms);
//@     reveal(arms_form);
//@     reveal(expr_ok);
//@     reveal(expr_payload_ok);
//@     reveal(arm_ok);
//@     reveal(exprs_ok);
//@     reveal(expr_entries_ok);
//@     reveal(expr_entries_item_ok);
//@     reveal(expr_pairs_ok);
//@     reveal(expr_pairs_item_ok);
//@     reveal(arms_ok);
//@     lemma_holds_at_both(input, at, v.variant.encoded() + v.bound.encoded(), expr_form(v.body));
//@     lemma_holds_at_both(input, at, v.variant.encoded(), v.bound.encoded());
//@ }

//@ pub(crate) proof fn lemma_arm_form(v: MatchArm)
//@     ensures arm_form(v) == v.variant.encoded() + v.bound.encoded() + expr_form(v.body),
//@ {
//@     reveal(expr_form);
//@     reveal(expr_payload_form);
//@     reveal(arm_form);
//@     reveal(exprs_forms);
//@     reveal(exprs_form);
//@     reveal(expr_entries_forms);
//@     reveal(expr_entries_form);
//@     reveal(expr_pairs_forms);
//@     reveal(expr_pairs_form);
//@     reveal(arms_forms);
//@     reveal(arms_form);
//@ }

//@ pub(crate) proof fn lemma_arm_ok(v: MatchArm, levels: nat)
//@     ensures arm_ok(v, levels) == (levels > 0 && v.variant.is_value((levels - 1) as nat) && v.bound.is_value((levels - 1) as nat) && expr_ok(v.body, (levels - 1) as nat)),
//@ {
//@     reveal(expr_ok);
//@     reveal(expr_payload_ok);
//@     reveal(arm_ok);
//@     reveal(exprs_ok);
//@     reveal(expr_entries_ok);
//@     reveal(expr_entries_item_ok);
//@     reveal(expr_pairs_ok);
//@     reveal(expr_pairs_item_ok);
//@     reveal(arms_ok);
//@ }

//@ pub(crate) proof fn lemma_arm_same(one: MatchArm, two: MatchArm)
//@     ensures arm_same(one, two) == (one.variant.same_as(&two.variant) && one.bound.same_as(&two.bound) && expr_same(one.body, two.body)),
//@ {
//@     reveal(expr_same);
//@     reveal(expr_payload_same);
//@     reveal(arm_same);
//@     reveal(exprs_same);
//@     reveal(expr_entries_same);
//@     reveal(expr_entries_item_same);
//@     reveal(expr_pairs_same);
//@     reveal(expr_pairs_item_same);
//@     reveal(arms_same);
//@ }

//@ pub(crate) proof fn lemma_exprs_form(list: Vec<Expr>)
//@     ensures
//@         exprs_form(list) == highest_first(list@.len() as u64) + joined(exprs_forms(list)),
//@         exprs_forms(list).len() == list@.len(),
//@         forall|i: int| 0 <= i < list@.len() ==> #[trigger] exprs_forms(list)[i] == expr_form(list@[i]),
//@ {
//@     reveal(expr_form);
//@     reveal(expr_payload_form);
//@     reveal(arm_form);
//@     reveal(exprs_forms);
//@     reveal(exprs_form);
//@     reveal(expr_entries_forms);
//@     reveal(expr_entries_form);
//@     reveal(expr_pairs_forms);
//@     reveal(expr_pairs_form);
//@     reveal(arms_forms);
//@     reveal(arms_form);
//@ }

//@ pub(crate) proof fn lemma_exprs_ok(list: Vec<Expr>, levels: nat)
//@     ensures exprs_ok(list, levels) == (levels > 0 && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> expr_ok(list@[i], (levels - 1) as nat)),
//@ {
//@     reveal(expr_ok);
//@     reveal(expr_payload_ok);
//@     reveal(arm_ok);
//@     reveal(exprs_ok);
//@     reveal(expr_entries_ok);
//@     reveal(expr_entries_item_ok);
//@     reveal(expr_pairs_ok);
//@     reveal(expr_pairs_item_ok);
//@     reveal(arms_ok);
//@ }

//@ pub(crate) proof fn lemma_exprs_same(one: Vec<Expr>, two: Vec<Expr>)
//@     ensures exprs_same(one, two) == (one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> expr_same(one@[i], two@[i])),
//@ {
//@     reveal(expr_same);
//@     reveal(expr_payload_same);
//@     reveal(arm_same);
//@     reveal(exprs_same);
//@     reveal(expr_entries_same);
//@     reveal(expr_entries_item_same);
//@     reveal(expr_pairs_same);
//@     reveal(expr_pairs_item_same);
//@     reveal(arms_same);
//@ }

//@ pub(crate) proof fn lemma_expr_entries_form(list: Vec<(Name, Expr)>)
//@     ensures
//@         expr_entries_form(list) == highest_first(list@.len() as u64) + joined(expr_entries_forms(list)),
//@         expr_entries_forms(list).len() == list@.len(),
//@         forall|i: int| 0 <= i < list@.len() ==> #[trigger] expr_entries_forms(list)[i] == list@[i].0.encoded() + expr_form(list@[i].1),
//@ {
//@     reveal(expr_form);
//@     reveal(expr_payload_form);
//@     reveal(arm_form);
//@     reveal(exprs_forms);
//@     reveal(exprs_form);
//@     reveal(expr_entries_forms);
//@     reveal(expr_entries_form);
//@     reveal(expr_pairs_forms);
//@     reveal(expr_pairs_form);
//@     reveal(arms_forms);
//@     reveal(arms_form);
//@ }

//@ pub(crate) proof fn lemma_expr_entries_ok(list: Vec<(Name, Expr)>, levels: nat)
//@     ensures expr_entries_ok(list, levels) == (levels > 0 && expr_entries_ascend(list) && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> expr_entries_item_ok(list@[i], (levels - 1) as nat)),
//@ {
//@     reveal(expr_ok);
//@     reveal(expr_payload_ok);
//@     reveal(arm_ok);
//@     reveal(exprs_ok);
//@     reveal(expr_entries_ok);
//@     reveal(expr_entries_item_ok);
//@     reveal(expr_pairs_ok);
//@     reveal(expr_pairs_item_ok);
//@     reveal(arms_ok);
//@ }

//@ pub(crate) proof fn lemma_expr_entries_same(one: Vec<(Name, Expr)>, two: Vec<(Name, Expr)>)
//@     ensures expr_entries_same(one, two) == (one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> expr_entries_item_same(one@[i], two@[i])),
//@ {
//@     reveal(expr_same);
//@     reveal(expr_payload_same);
//@     reveal(arm_same);
//@     reveal(exprs_same);
//@     reveal(expr_entries_same);
//@     reveal(expr_entries_item_same);
//@     reveal(expr_pairs_same);
//@     reveal(expr_pairs_item_same);
//@     reveal(arms_same);
//@ }

//@ pub(crate) proof fn lemma_expr_entries_item(entry: (Name, Expr), levels: nat, one: (Name, Expr), two: (Name, Expr))
//@     ensures
//@         expr_entries_item_ok(entry, levels) == (entry.0.is_value(levels) && expr_ok(entry.1, levels)),
//@         expr_entries_item_same(one, two) == (one.0.same_as(&two.0) && expr_same(one.1, two.1)),
//@ {
//@     reveal(expr_ok);
//@     reveal(expr_payload_ok);
//@     reveal(arm_ok);
//@     reveal(exprs_ok);
//@     reveal(expr_entries_ok);
//@     reveal(expr_entries_item_ok);
//@     reveal(expr_pairs_ok);
//@     reveal(expr_pairs_item_ok);
//@     reveal(arms_ok);
//@     reveal(expr_same);
//@     reveal(expr_payload_same);
//@     reveal(arm_same);
//@     reveal(exprs_same);
//@     reveal(expr_entries_same);
//@     reveal(expr_entries_item_same);
//@     reveal(expr_pairs_same);
//@     reveal(expr_pairs_item_same);
//@     reveal(arms_same);
//@ }

//@ pub(crate) proof fn lemma_expr_pairs_form(list: Vec<(Expr, Expr)>)
//@     ensures
//@         expr_pairs_form(list) == highest_first(list@.len() as u64) + joined(expr_pairs_forms(list)),
//@         expr_pairs_forms(list).len() == list@.len(),
//@         forall|i: int| 0 <= i < list@.len() ==> #[trigger] expr_pairs_forms(list)[i] == expr_form(list@[i].0) + expr_form(list@[i].1),
//@ {
//@     reveal(expr_form);
//@     reveal(expr_payload_form);
//@     reveal(arm_form);
//@     reveal(exprs_forms);
//@     reveal(exprs_form);
//@     reveal(expr_entries_forms);
//@     reveal(expr_entries_form);
//@     reveal(expr_pairs_forms);
//@     reveal(expr_pairs_form);
//@     reveal(arms_forms);
//@     reveal(arms_form);
//@ }

//@ pub(crate) proof fn lemma_expr_pairs_ok(list: Vec<(Expr, Expr)>, levels: nat)
//@     ensures expr_pairs_ok(list, levels) == (levels > 0 && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> expr_pairs_item_ok(list@[i], (levels - 1) as nat)),
//@ {
//@     reveal(expr_ok);
//@     reveal(expr_payload_ok);
//@     reveal(arm_ok);
//@     reveal(exprs_ok);
//@     reveal(expr_entries_ok);
//@     reveal(expr_entries_item_ok);
//@     reveal(expr_pairs_ok);
//@     reveal(expr_pairs_item_ok);
//@     reveal(arms_ok);
//@ }

//@ pub(crate) proof fn lemma_expr_pairs_same(one: Vec<(Expr, Expr)>, two: Vec<(Expr, Expr)>)
//@     ensures expr_pairs_same(one, two) == (one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> expr_pairs_item_same(one@[i], two@[i])),
//@ {
//@     reveal(expr_same);
//@     reveal(expr_payload_same);
//@     reveal(arm_same);
//@     reveal(exprs_same);
//@     reveal(expr_entries_same);
//@     reveal(expr_entries_item_same);
//@     reveal(expr_pairs_same);
//@     reveal(expr_pairs_item_same);
//@     reveal(arms_same);
//@ }

//@ pub(crate) proof fn lemma_expr_pairs_item(entry: (Expr, Expr), levels: nat, one: (Expr, Expr), two: (Expr, Expr))
//@     ensures
//@         expr_pairs_item_ok(entry, levels) == (expr_ok(entry.0, levels) && expr_ok(entry.1, levels)),
//@         expr_pairs_item_same(one, two) == (expr_same(one.0, two.0) && expr_same(one.1, two.1)),
//@ {
//@     reveal(expr_ok);
//@     reveal(expr_payload_ok);
//@     reveal(arm_ok);
//@     reveal(exprs_ok);
//@     reveal(expr_entries_ok);
//@     reveal(expr_entries_item_ok);
//@     reveal(expr_pairs_ok);
//@     reveal(expr_pairs_item_ok);
//@     reveal(arms_ok);
//@     reveal(expr_same);
//@     reveal(expr_payload_same);
//@     reveal(arm_same);
//@     reveal(exprs_same);
//@     reveal(expr_entries_same);
//@     reveal(expr_entries_item_same);
//@     reveal(expr_pairs_same);
//@     reveal(expr_pairs_item_same);
//@     reveal(arms_same);
//@ }

//@ pub(crate) proof fn lemma_arms_form(list: Vec<MatchArm>)
//@     ensures
//@         arms_form(list) == highest_first(list@.len() as u64) + joined(arms_forms(list)),
//@         arms_forms(list).len() == list@.len(),
//@         forall|i: int| 0 <= i < list@.len() ==> #[trigger] arms_forms(list)[i] == arm_form(list@[i]),
//@ {
//@     reveal(expr_form);
//@     reveal(expr_payload_form);
//@     reveal(arm_form);
//@     reveal(exprs_forms);
//@     reveal(exprs_form);
//@     reveal(expr_entries_forms);
//@     reveal(expr_entries_form);
//@     reveal(expr_pairs_forms);
//@     reveal(expr_pairs_form);
//@     reveal(arms_forms);
//@     reveal(arms_form);
//@ }

//@ pub(crate) proof fn lemma_arms_ok(list: Vec<MatchArm>, levels: nat)
//@     ensures arms_ok(list, levels) == (levels > 0 && forall|i: int| #![trigger list@[i]] 0 <= i < list@.len() ==> arm_ok(list@[i], (levels - 1) as nat)),
//@ {
//@     reveal(expr_ok);
//@     reveal(expr_payload_ok);
//@     reveal(arm_ok);
//@     reveal(exprs_ok);
//@     reveal(expr_entries_ok);
//@     reveal(expr_entries_item_ok);
//@     reveal(expr_pairs_ok);
//@     reveal(expr_pairs_item_ok);
//@     reveal(arms_ok);
//@ }

//@ pub(crate) proof fn lemma_arms_same(one: Vec<MatchArm>, two: Vec<MatchArm>)
//@     ensures arms_same(one, two) == (one@.len() == two@.len() && forall|i: int| #![trigger one@[i]] 0 <= i < one@.len() ==> arm_same(one@[i], two@[i])),
//@ {
//@     reveal(expr_same);
//@     reveal(expr_payload_same);
//@     reveal(arm_same);
//@     reveal(exprs_same);
//@     reveal(expr_entries_same);
//@     reveal(expr_entries_item_same);
//@     reveal(expr_pairs_same);
//@     reveal(expr_pairs_item_same);
//@     reveal(arms_same);
//@ }

pub(crate) fn encode_expr(value: &Expr, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError>
//@ ensures
//@     expr_ok(*value, depth.left()) ==> result is Ok,
//@     result is Ok ==> final(out)@ == old(out)@ + expr_form(*value),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof { lemma_expr_ok(*value, levels); lemma_expr_form(*value); }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    match value {
        Expr::Field { of, record, field } => {
            out.push(b'\x09');
            encode_expr(of, out, below.child())?;
            record.encode(out, below.child())?;
            field.encode(out, below.child())?;
        }
        Expr::Unary(p0, p1) => {
            out.push(b'\x0b');
            p0.encode(out, below.child())?;
            encode_expr(p1, out, below.child())?;
        }
        Expr::Binary(p0, p1, p2) => {
            out.push(b'\x0c');
            p0.encode(out, below.child())?;
            encode_expr(p1, out, below.child())?;
            encode_expr(p2, out, below.child())?;
        }
        Expr::Many(p0, p1) => {
            out.push(b'\x0d');
            p0.encode(out, below.child())?;
            encode_exprs(p1, out, below.child())?;
        }
        Expr::If {
            condition,
            then,
            otherwise,
        } => {
            out.push(b'\x0e');
            encode_expr(condition, out, below.child())?;
            encode_expr(then, out, below.child())?;
            encode_expr(otherwise, out, below.child())?;
        }
        Expr::Literal(..)
        | Expr::Bound(..)
        | Expr::This
        | Expr::OwnId
        | Expr::Sender
        | Expr::Table(..)
        | Expr::NextTable(..)
        | Expr::Input(..)
        | Expr::Context(..)
        | Expr::CausedBy(..)
        | Expr::CallerIs(..)
        | Expr::AgentKindIs(..) => {
            encode_expr_leaf(value, out, below.child())?;
        }
        Expr::Stamp { .. }
        | Expr::MakeRecord(..)
        | Expr::With { .. }
        | Expr::MakeMap(..)
        | Expr::Put { .. }
        | Expr::Variant { .. }
        | Expr::Match { .. }
        | Expr::Bind { .. }
        | Expr::Fold { .. }
        | Expr::Format { .. }
        | Expr::CronNext { .. }
        | Expr::Digest(..)
        | Expr::Calendar { .. } => {
            encode_expr_far(value, out, below.child())?;
        }
    }
    //@ assert(final(out)@ =~= old(out)@ + expr_form(*value));
    Ok(())
}

//@ /// Is this one of the forms that hold no expression?
//@ pub open(crate) spec fn expr_is_leaf(value: Expr) -> bool {
//@     match value { Expr::Literal(..) => true, Expr::Bound(..) => true, Expr::This => true, Expr::OwnId => true, Expr::Sender => true, Expr::Table(..) => true, Expr::NextTable(..) => true, Expr::Input(..) => true, Expr::Context(..) => true, Expr::CausedBy(..) => true, Expr::CallerIs(..) => true, Expr::AgentKindIs(..) => true, _ => false }
//@ }

/// The forms that hold no expression, apart from the rest.
fn encode_expr_leaf(value: &Expr, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError>
//@ requires expr_is_leaf(*value),
//@ ensures
//@     expr_ok(*value, depth.left() + 1) ==> result is Ok,
//@     result is Ok ==> final(out)@ == old(out)@ + expr_form(*value),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left() + 1;
    //@ proof { lemma_expr_ok(*value, levels); lemma_expr_form(*value); }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 2) as nat) == below.left());
    match value {
        Expr::Literal(p0) => {
            out.push(b'\x00');
            p0.encode(out, below.child())?;
        }
        Expr::Bound(p0) => {
            out.push(b'\x01');
            p0.encode(out, below.child())?;
        }
        Expr::This => {
            out.push(b'\x02');
        }
        Expr::OwnId => {
            out.push(b'\x1c');
        }
        Expr::Sender => {
            out.push(b'\x1d');
        }
        Expr::Table(p0) => {
            out.push(b'\x03');
            p0.encode(out, below.child())?;
        }
        Expr::NextTable(p0) => {
            out.push(b'\x04');
            p0.encode(out, below.child())?;
        }
        Expr::Input(p0) => {
            out.push(b'\x05');
            p0.encode(out, below.child())?;
        }
        Expr::Context(p0) => {
            out.push(b'\x06');
            p0.encode(out, below.child())?;
        }
        Expr::CausedBy(p0) => {
            out.push(b'\x07');
            p0.encode(out, below.child())?;
        }
        Expr::CallerIs(p0) => {
            out.push(b'\x08');
            p0.encode(out, below.child())?;
        }
        Expr::AgentKindIs(p0) => {
            out.push(b'\x1b');
            p0.encode(out, below.child())?;
        }
        Expr::Field { .. }
        | Expr::Stamp { .. }
        | Expr::Unary(..)
        | Expr::Binary(..)
        | Expr::Many(..)
        | Expr::If { .. }
        | Expr::MakeRecord(..)
        | Expr::With { .. }
        | Expr::MakeMap(..)
        | Expr::Put { .. }
        | Expr::Variant { .. }
        | Expr::Match { .. }
        | Expr::Bind { .. }
        | Expr::Fold { .. }
        | Expr::Format { .. }
        | Expr::CronNext { .. }
        | Expr::Digest(..)
        | Expr::Calendar { .. } => {
            return Err(InputError::Malformed {
                reading: "an expression",
            });
        }
    }
    //@ assert(final(out)@ =~= old(out)@ + expr_form(*value));
    Ok(())
}

//@ /// Is this one of the forms `decode_expr_far` reads?
//@ pub open(crate) spec fn expr_is_far(value: Expr) -> bool {
//@     match value { Expr::Stamp { .. } => true, Expr::MakeRecord(..) => true, Expr::With { .. } => true, Expr::MakeMap(..) => true, Expr::Put { .. } => true, Expr::Variant { .. } => true, Expr::Match { .. } => true, Expr::Bind { .. } => true, Expr::Fold { .. } => true, Expr::Format { .. } => true, Expr::CronNext { .. } => true, Expr::Digest(..) => true, Expr::Calendar { .. } => true, _ => false }
//@ }

/// What keeps `encode_expr` small enough to prove. It spends a level of its own.
fn encode_expr_far(value: &Expr, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError>
//@ requires expr_is_far(*value),
//@ ensures
//@     expr_ok(*value, depth.left() + 1) ==> result is Ok,
//@     result is Ok ==> final(out)@ == old(out)@ + expr_form(*value),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left() + 1;
    //@ proof { lemma_expr_ok(*value, levels); lemma_expr_form(*value); }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 2) as nat) == below.left());
    match value {
        Expr::Stamp { of, which } => {
            out.push(b'\x0a');
            encode_expr(of, out, below.child())?;
            which.encode(out, below.child())?;
        }
        Expr::MakeRecord(p0) => {
            out.push(b'\x0f');
            encode_expr_entries(&p0.entries, out, below.child())?;
        }
        Expr::With { of, field, value } => {
            out.push(b'\x10');
            encode_expr(of, out, below.child())?;
            field.encode(out, below.child())?;
            encode_expr(value, out, below.child())?;
        }
        Expr::MakeMap(p0) => {
            out.push(b'\x11');
            encode_expr_pairs(p0, out, below.child())?;
        }
        Expr::Put { map, key, value } => {
            out.push(b'\x12');
            encode_expr(map, out, below.child())?;
            encode_expr(key, out, below.child())?;
            encode_expr(value, out, below.child())?;
        }
        Expr::Variant { name, payload } => {
            out.push(b'\x13');
            name.encode(out, below.child())?;
            encode_expr_payload(payload, out, below.child())?;
        }
        Expr::Match { on, arms } => {
            out.push(b'\x14');
            encode_expr(on, out, below.child())?;
            encode_arms(arms, out, below.child())?;
        }
        Expr::Bind { op, over, bound, body } => {
            out.push(b'\x15');
            op.encode(out, below.child())?;
            encode_expr(over, out, below.child())?;
            bound.encode(out, below.child())?;
            encode_expr(body, out, below.child())?;
        }
        Expr::Fold {
            over,
            start,
            total,
            bound,
            body,
        } => {
            out.push(b'\x16');
            encode_expr(over, out, below.child())?;
            encode_expr(start, out, below.child())?;
            total.encode(out, below.child())?;
            bound.encode(out, below.child())?;
            encode_expr(body, out, below.child())?;
        }
        Expr::Format { template, values } => {
            out.push(b'\x17');
            template.encode(out, below.child())?;
            encode_exprs(values, out, below.child())?;
        }
        Expr::CronNext { timer, after } => {
            out.push(b'\x18');
            timer.encode(out, below.child())?;
            encode_expr(after, out, below.child())?;
        }
        Expr::Digest(p0) => {
            out.push(b'\x19');
            encode_expr(p0, out, below.child())?;
        }
        Expr::Calendar { part, of } => {
            out.push(b'\x1a');
            part.encode(out, below.child())?;
            encode_expr(of, out, below.child())?;
        }
        Expr::Literal(..)
        | Expr::Bound(..)
        | Expr::This
        | Expr::OwnId
        | Expr::Sender
        | Expr::Table(..)
        | Expr::NextTable(..)
        | Expr::Input(..)
        | Expr::Context(..)
        | Expr::CausedBy(..)
        | Expr::CallerIs(..)
        | Expr::AgentKindIs(..)
        | Expr::Field { .. }
        | Expr::Unary(..)
        | Expr::Binary(..)
        | Expr::Many(..)
        | Expr::If { .. } => {
            return Err(InputError::Malformed {
                reading: "an expression",
            });
        }
    }
    //@ assert(final(out)@ =~= old(out)@ + expr_form(*value));
    Ok(())
}

pub(crate) fn decode_expr(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Expr, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && expr_ok(found, depth.left())
//@         && input@.subrange(at as int, next as int) == expr_form(found),
//@     forall|other: Expr| expr_ok(other, depth.left()) && #[trigger] holds_at(input@, at as int, expr_form(other))
//@         ==> (result matches Ok((found, next)) && expr_same(found, other) && next == at + expr_form(other).len()),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
    //@         implies levels > 0 && at < input@.len() by {
    //@         lemma_expr_at(input@, at as int, other, levels);
    //@     }
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    let (tag, n0) = read_byte(input, at)?;
    //@ proof { lemma_byte_form(input@, at as int); }
    match tag {
        b'\x09' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::Field { of, record, field } => holds_at(input@, at + 1, expr_form(*of)) && holds_at(input@, at + 1 + (expr_form(*of)).len(), record.encoded()) && holds_at(input@, at + 1 + (expr_form(*of)).len() + (record.encoded()).len(), field.encoded()) && expr_ok(*of, (levels - 1) as nat) && record.is_value((levels - 1) as nat) && field.is_value((levels - 1) as nat) && expr_form(other).len() == 1 + (expr_form(*of)).len() + (record.encoded()).len() + (field.encoded()).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_of, n1) = decode_expr(input, n0, below.child())?;
            let (got_record, n2) = Name::decode(input, n1, below.child())?;
            let (got_field, n3) = Name::decode(input, n2, below.child())?;
            let found = Expr::Field {
                of: Box::new(got_of),
                record: got_record,
                field: got_field,
            };
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
            //@     lemma_subrange_join(input@, at as int, n2 as int, n3 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n3))
        }
        b'\x0b' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::Unary(p0, p1) => holds_at(input@, at + 1, p0.encoded()) && holds_at(input@, at + 1 + (p0.encoded()).len(), expr_form(*p1)) && p0.is_value((levels - 1) as nat) && expr_ok(*p1, (levels - 1) as nat) && expr_form(other).len() == 1 + (p0.encoded()).len() + (expr_form(*p1)).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = UnaryOp::decode(input, n0, below.child())?;
            let (got_p1, n2) = decode_expr(input, n1, below.child())?;
            let found = Expr::Unary(got_p0, Box::new(got_p1));
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n2))
        }
        b'\x0c' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::Binary(p0, p1, p2) => holds_at(input@, at + 1, p0.encoded()) && holds_at(input@, at + 1 + (p0.encoded()).len(), expr_form(*p1)) && holds_at(input@, at + 1 + (p0.encoded()).len() + (expr_form(*p1)).len(), expr_form(*p2)) && p0.is_value((levels - 1) as nat) && expr_ok(*p1, (levels - 1) as nat) && expr_ok(*p2, (levels - 1) as nat) && expr_form(other).len() == 1 + (p0.encoded()).len() + (expr_form(*p1)).len() + (expr_form(*p2)).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = BinaryOp::decode(input, n0, below.child())?;
            let (got_p1, n2) = decode_expr(input, n1, below.child())?;
            let (got_p2, n3) = decode_expr(input, n2, below.child())?;
            let found = Expr::Binary(got_p0, Box::new(got_p1), Box::new(got_p2));
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
            //@     lemma_subrange_join(input@, at as int, n2 as int, n3 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n3))
        }
        b'\x0d' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::Many(p0, p1) => holds_at(input@, at + 1, p0.encoded()) && holds_at(input@, at + 1 + (p0.encoded()).len(), exprs_form(p1)) && p0.is_value((levels - 1) as nat) && exprs_ok(p1, (levels - 1) as nat) && expr_form(other).len() == 1 + (p0.encoded()).len() + (exprs_form(p1)).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = ManyOp::decode(input, n0, below.child())?;
            let (got_p1, n2) = decode_exprs(input, n1, below.child())?;
            let found = Expr::Many(got_p0, got_p1);
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n2))
        }
        b'\x0e' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::If { condition, then, otherwise } => holds_at(input@, at + 1, expr_form(*condition)) && holds_at(input@, at + 1 + (expr_form(*condition)).len(), expr_form(*then)) && holds_at(input@, at + 1 + (expr_form(*condition)).len() + (expr_form(*then)).len(), expr_form(*otherwise)) && expr_ok(*condition, (levels - 1) as nat) && expr_ok(*then, (levels - 1) as nat) && expr_ok(*otherwise, (levels - 1) as nat) && expr_form(other).len() == 1 + (expr_form(*condition)).len() + (expr_form(*then)).len() + (expr_form(*otherwise)).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_condition, n1) = decode_expr(input, n0, below.child())?;
            let (got_then, n2) = decode_expr(input, n1, below.child())?;
            let (got_otherwise, n3) = decode_expr(input, n2, below.child())?;
            let found = Expr::If {
                condition: Box::new(got_condition),
                then: Box::new(got_then),
                otherwise: Box::new(got_otherwise),
            };
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
            //@     lemma_subrange_join(input@, at as int, n2 as int, n3 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n3))
        }
        b'\x00' | b'\x01' | b'\x02' | b'\x03' | b'\x04' | b'\x05' | b'\x06' | b'\x07' | b'\x08' | b'\x1b' | b'\x1c'
        | b'\x1d' => decode_expr_leaf(input, at, below.child()),
        b'\x0a' | b'\x0f' | b'\x10' | b'\x11' | b'\x12' | b'\x13' | b'\x14' | b'\x15' | b'\x16' | b'\x17' | b'\x18'
        | b'\x19' | b'\x1a' => decode_expr_far(input, at, below.child()),
        _ => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies false by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            Err(InputError::Malformed {
                reading: "an expression",
            })
        }
    }
}

/// The forms that hold no expression, apart from the rest.
fn decode_expr_leaf(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Expr, usize), InputError>
//@ requires at < input@.len() <= usize::MAX, input@[at as int] == 0u8 || input@[at as int] == 1u8 || input@[at as int] == 2u8 || input@[at as int] == 3u8 || input@[at as int] == 4u8 || input@[at as int] == 5u8 || input@[at as int] == 6u8 || input@[at as int] == 7u8 || input@[at as int] == 8u8 || input@[at as int] == 27u8 || input@[at as int] == 28u8 || input@[at as int] == 29u8,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && expr_ok(found, depth.left() + 1)
//@         && input@.subrange(at as int, next as int) == expr_form(found),
//@     forall|other: Expr| expr_ok(other, depth.left() + 1) && #[trigger] holds_at(input@, at as int, expr_form(other))
//@         ==> (result matches Ok((found, next)) && expr_same(found, other) && next == at + expr_form(other).len()),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left() + 1;
    //@ proof {
    //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
    //@         implies levels > 1 by {
    //@         lemma_expr_at(input@, at as int, other, levels);
    //@     }
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 2) as nat) == below.left());
    let (tag, n0) = read_byte(input, at)?;
    //@ proof { lemma_byte_form(input@, at as int); }
    match tag {
        b'\x00' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::Literal(p0) => holds_at(input@, at + 1, p0.encoded()) && p0.is_value((levels - 2) as nat) && expr_form(other).len() == 1 + (p0.encoded()).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = Value::decode(input, n0, below.child())?;
            let found = Expr::Literal(got_p0);
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x01' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::Bound(p0) => holds_at(input@, at + 1, p0.encoded()) && p0.is_value((levels - 2) as nat) && expr_form(other).len() == 1 + (p0.encoded()).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = Name::decode(input, n0, below.child())?;
            let found = Expr::Bound(got_p0);
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x02' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::This => expr_form(other).len() == 1, _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let found = Expr::This;
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n0))
        }
        b'\x1c' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::OwnId => expr_form(other).len() == 1, _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let found = Expr::OwnId;
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n0))
        }
        b'\x1d' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::Sender => expr_form(other).len() == 1, _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let found = Expr::Sender;
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n0))
        }
        b'\x03' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::Table(p0) => holds_at(input@, at + 1, p0.encoded()) && p0.is_value((levels - 2) as nat) && expr_form(other).len() == 1 + (p0.encoded()).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = Name::decode(input, n0, below.child())?;
            let found = Expr::Table(got_p0);
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x04' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::NextTable(p0) => holds_at(input@, at + 1, p0.encoded()) && p0.is_value((levels - 2) as nat) && expr_form(other).len() == 1 + (p0.encoded()).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = Name::decode(input, n0, below.child())?;
            let found = Expr::NextTable(got_p0);
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x05' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::Input(p0) => holds_at(input@, at + 1, p0.encoded()) && p0.is_value((levels - 2) as nat) && expr_form(other).len() == 1 + (p0.encoded()).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = Name::decode(input, n0, below.child())?;
            let found = Expr::Input(got_p0);
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x06' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::Context(p0) => holds_at(input@, at + 1, p0.encoded()) && p0.is_value((levels - 2) as nat) && expr_form(other).len() == 1 + (p0.encoded()).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = Context::decode(input, n0, below.child())?;
            let found = Expr::Context(got_p0);
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x07' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::CausedBy(p0) => holds_at(input@, at + 1, p0.encoded()) && p0.is_value((levels - 2) as nat) && expr_form(other).len() == 1 + (p0.encoded()).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = Cause::decode(input, n0, below.child())?;
            let found = Expr::CausedBy(got_p0);
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x08' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::CallerIs(p0) => holds_at(input@, at + 1, p0.encoded()) && p0.is_value((levels - 2) as nat) && expr_form(other).len() == 1 + (p0.encoded()).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = CallerKind::decode(input, n0, below.child())?;
            let found = Expr::CallerIs(got_p0);
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x1b' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::AgentKindIs(p0) => holds_at(input@, at + 1, p0.encoded()) && p0.is_value((levels - 2) as nat) && expr_form(other).len() == 1 + (p0.encoded()).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = Name::decode(input, n0, below.child())?;
            let found = Expr::AgentKindIs(got_p0);
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        _ => Err(InputError::Malformed {
            reading: "an expression",
        }),
    }
}

/// What keeps `decode_expr` small enough to prove. It spends a level of its own.
fn decode_expr_far(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Expr, usize), InputError>
//@ requires at < input@.len() <= usize::MAX, input@[at as int] == 10u8 || input@[at as int] == 15u8 || input@[at as int] == 16u8 || input@[at as int] == 17u8 || input@[at as int] == 18u8 || input@[at as int] == 19u8 || input@[at as int] == 20u8 || input@[at as int] == 21u8 || input@[at as int] == 22u8 || input@[at as int] == 23u8 || input@[at as int] == 24u8 || input@[at as int] == 25u8 || input@[at as int] == 26u8,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && expr_ok(found, depth.left() + 1)
//@         && input@.subrange(at as int, next as int) == expr_form(found),
//@     forall|other: Expr| expr_ok(other, depth.left() + 1) && #[trigger] holds_at(input@, at as int, expr_form(other))
//@         ==> (result matches Ok((found, next)) && expr_same(found, other) && next == at + expr_form(other).len()),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left() + 1;
    //@ proof {
    //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
    //@         implies levels > 1 by {
    //@         lemma_expr_at(input@, at as int, other, levels);
    //@     }
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 2) as nat) == below.left());
    let (tag, n0) = read_byte(input, at)?;
    //@ proof { lemma_byte_form(input@, at as int); }
    match tag {
        b'\x0a' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::Stamp { of, which } => holds_at(input@, at + 1, expr_form(*of)) && holds_at(input@, at + 1 + (expr_form(*of)).len(), which.encoded()) && expr_ok(*of, (levels - 2) as nat) && which.is_value((levels - 2) as nat) && expr_form(other).len() == 1 + (expr_form(*of)).len() + (which.encoded()).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_of, n1) = decode_expr(input, n0, below.child())?;
            let (got_which, n2) = Stamp::decode(input, n1, below.child())?;
            let found = Expr::Stamp {
                of: Box::new(got_of),
                which: got_which,
            };
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n2))
        }
        b'\x0f' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::MakeRecord(p0) => holds_at(input@, at + 1, expr_entries_form(*p0.entries)) && expr_entries_ok(*p0.entries, (levels - 2) as nat) && expr_form(other).len() == 1 + (expr_entries_form(*p0.entries)).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = decode_expr_entries(input, n0, below.child())?;
            let found = Expr::MakeRecord(SortedMap {
                entries: Arc::new(got_p0),
            });
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x10' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::With { of, field, value } => holds_at(input@, at + 1, expr_form(*of)) && holds_at(input@, at + 1 + (expr_form(*of)).len(), field.encoded()) && holds_at(input@, at + 1 + (expr_form(*of)).len() + (field.encoded()).len(), expr_form(*value)) && expr_ok(*of, (levels - 2) as nat) && field.is_value((levels - 2) as nat) && expr_ok(*value, (levels - 2) as nat) && expr_form(other).len() == 1 + (expr_form(*of)).len() + (field.encoded()).len() + (expr_form(*value)).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_of, n1) = decode_expr(input, n0, below.child())?;
            let (got_field, n2) = Name::decode(input, n1, below.child())?;
            let (got_value, n3) = decode_expr(input, n2, below.child())?;
            let found = Expr::With {
                of: Box::new(got_of),
                field: got_field,
                value: Box::new(got_value),
            };
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
            //@     lemma_subrange_join(input@, at as int, n2 as int, n3 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n3))
        }
        b'\x11' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::MakeMap(p0) => holds_at(input@, at + 1, expr_pairs_form(p0)) && expr_pairs_ok(p0, (levels - 2) as nat) && expr_form(other).len() == 1 + (expr_pairs_form(p0)).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = decode_expr_pairs(input, n0, below.child())?;
            let found = Expr::MakeMap(got_p0);
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x12' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::Put { map, key, value } => holds_at(input@, at + 1, expr_form(*map)) && holds_at(input@, at + 1 + (expr_form(*map)).len(), expr_form(*key)) && holds_at(input@, at + 1 + (expr_form(*map)).len() + (expr_form(*key)).len(), expr_form(*value)) && expr_ok(*map, (levels - 2) as nat) && expr_ok(*key, (levels - 2) as nat) && expr_ok(*value, (levels - 2) as nat) && expr_form(other).len() == 1 + (expr_form(*map)).len() + (expr_form(*key)).len() + (expr_form(*value)).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (map, n1) = decode_expr(input, n0, below.child())?;
            let (key, n2) = decode_expr(input, n1, below.child())?;
            let (value, n3) = decode_expr(input, n2, below.child())?;
            let (map, key, value) = (Box::new(map), Box::new(key), Box::new(value));
            let found = Expr::Put { map, key, value };
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
            //@     lemma_subrange_join(input@, at as int, n2 as int, n3 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n3))
        }
        b'\x13' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::Variant { name, payload } => holds_at(input@, at + 1, name.encoded()) && holds_at(input@, at + 1 + (name.encoded()).len(), expr_payload_form(payload)) && name.is_value((levels - 2) as nat) && expr_payload_ok(payload, (levels - 2) as nat) && expr_form(other).len() == 1 + (name.encoded()).len() + (expr_payload_form(payload)).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_name, n1) = Name::decode(input, n0, below.child())?;
            let (got_payload, n2) = decode_expr_payload(input, n1, below.child())?;
            let found = Expr::Variant {
                name: got_name,
                payload: got_payload,
            };
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n2))
        }
        b'\x14' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::Match { on, arms } => holds_at(input@, at + 1, expr_form(*on)) && holds_at(input@, at + 1 + (expr_form(*on)).len(), arms_form(arms)) && expr_ok(*on, (levels - 2) as nat) && arms_ok(arms, (levels - 2) as nat) && expr_form(other).len() == 1 + (expr_form(*on)).len() + (arms_form(arms)).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_on, n1) = decode_expr(input, n0, below.child())?;
            let (got_arms, n2) = decode_arms(input, n1, below.child())?;
            let found = Expr::Match {
                on: Box::new(got_on),
                arms: got_arms,
            };
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n2))
        }
        b'\x15' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::Bind { op, over, bound, body } => holds_at(input@, at + 1, op.encoded()) && holds_at(input@, at + 1 + (op.encoded()).len(), expr_form(*over)) && holds_at(input@, at + 1 + (op.encoded()).len() + (expr_form(*over)).len(), bound.encoded()) && holds_at(input@, at + 1 + (op.encoded()).len() + (expr_form(*over)).len() + (bound.encoded()).len(), expr_form(*body)) && op.is_value((levels - 2) as nat) && expr_ok(*over, (levels - 2) as nat) && bound.is_value((levels - 2) as nat) && expr_ok(*body, (levels - 2) as nat) && expr_form(other).len() == 1 + (op.encoded()).len() + (expr_form(*over)).len() + (bound.encoded()).len() + (expr_form(*body)).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_op, n1) = BindOp::decode(input, n0, below.child())?;
            let (got_over, n2) = decode_expr(input, n1, below.child())?;
            let (got_bound, n3) = Name::decode(input, n2, below.child())?;
            let (got_body, n4) = decode_expr(input, n3, below.child())?;
            let found = Expr::Bind {
                op: got_op,
                over: Box::new(got_over),
                bound: got_bound,
                body: Box::new(got_body),
            };
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
            //@     lemma_subrange_join(input@, at as int, n2 as int, n3 as int);
            //@     lemma_subrange_join(input@, at as int, n3 as int, n4 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n4))
        }
        b'\x16' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::Fold { over, start, total, bound, body } => holds_at(input@, at + 1, expr_form(*over)) && holds_at(input@, at + 1 + (expr_form(*over)).len(), expr_form(*start)) && holds_at(input@, at + 1 + (expr_form(*over)).len() + (expr_form(*start)).len(), total.encoded()) && holds_at(input@, at + 1 + (expr_form(*over)).len() + (expr_form(*start)).len() + (total.encoded()).len(), bound.encoded()) && holds_at(input@, at + 1 + (expr_form(*over)).len() + (expr_form(*start)).len() + (total.encoded()).len() + (bound.encoded()).len(), expr_form(*body)) && expr_ok(*over, (levels - 2) as nat) && expr_ok(*start, (levels - 2) as nat) && total.is_value((levels - 2) as nat) && bound.is_value((levels - 2) as nat) && expr_ok(*body, (levels - 2) as nat) && expr_form(other).len() == 1 + (expr_form(*over)).len() + (expr_form(*start)).len() + (total.encoded()).len() + (bound.encoded()).len() + (expr_form(*body)).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_over, n1) = decode_expr(input, n0, below.child())?;
            let (got_start, n2) = decode_expr(input, n1, below.child())?;
            let (got_total, n3) = Name::decode(input, n2, below.child())?;
            let (got_bound, n4) = Name::decode(input, n3, below.child())?;
            let (got_body, n5) = decode_expr(input, n4, below.child())?;
            let found = Expr::Fold {
                over: Box::new(got_over),
                start: Box::new(got_start),
                total: got_total,
                bound: got_bound,
                body: Box::new(got_body),
            };
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
            //@     lemma_subrange_join(input@, at as int, n2 as int, n3 as int);
            //@     lemma_subrange_join(input@, at as int, n3 as int, n4 as int);
            //@     lemma_subrange_join(input@, at as int, n4 as int, n5 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n5))
        }
        b'\x17' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::Format { template, values } => holds_at(input@, at + 1, template.encoded()) && holds_at(input@, at + 1 + (template.encoded()).len(), exprs_form(values)) && template.is_value((levels - 2) as nat) && exprs_ok(values, (levels - 2) as nat) && expr_form(other).len() == 1 + (template.encoded()).len() + (exprs_form(values)).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_template, n1) = Text::decode(input, n0, below.child())?;
            let (got_values, n2) = decode_exprs(input, n1, below.child())?;
            let found = Expr::Format {
                template: got_template,
                values: got_values,
            };
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n2))
        }
        b'\x18' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::CronNext { timer, after } => holds_at(input@, at + 1, timer.encoded()) && holds_at(input@, at + 1 + (timer.encoded()).len(), expr_form(*after)) && timer.is_value((levels - 2) as nat) && expr_ok(*after, (levels - 2) as nat) && expr_form(other).len() == 1 + (timer.encoded()).len() + (expr_form(*after)).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_timer, n1) = Name::decode(input, n0, below.child())?;
            let (got_after, n2) = decode_expr(input, n1, below.child())?;
            let found = Expr::CronNext {
                timer: got_timer,
                after: Box::new(got_after),
            };
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n2))
        }
        b'\x19' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::Digest(p0) => holds_at(input@, at + 1, expr_form(*p0)) && expr_ok(*p0, (levels - 2) as nat) && expr_form(other).len() == 1 + (expr_form(*p0)).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = decode_expr(input, n0, below.child())?;
            let found = Expr::Digest(Box::new(got_p0));
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        b'\x1a' => {
            //@ proof {
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies match other { Expr::Calendar { part, of } => holds_at(input@, at + 1, part.encoded()) && holds_at(input@, at + 1 + (part.encoded()).len(), expr_form(*of)) && part.is_value((levels - 2) as nat) && expr_ok(*of, (levels - 2) as nat) && expr_form(other).len() == 1 + (part.encoded()).len() + (expr_form(*of)).len(), _ => false } by {
            //@         lemma_expr_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_part, n1) = CalendarPart::decode(input, n0, below.child())?;
            let (got_of, n2) = decode_expr(input, n1, below.child())?;
            let found = Expr::Calendar {
                part: got_part,
                of: Box::new(got_of),
            };
            //@ proof {
            //@     lemma_expr_form(found);
            //@     lemma_expr_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
            //@     assert forall|other: Expr| expr_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_form(other))
            //@         implies expr_same(found, other) by {
            //@         lemma_expr_same(found, other);
            //@     }
            //@ }
            Ok((found, n2))
        }
        _ => Err(InputError::Malformed {
            reading: "an expression",
        }),
    }
}

pub(crate) fn encode_expr_payload(
    value: &Option<Box<Expr>>,
    out: &mut Vec<u8>,
    depth: DepthLeft,
) -> Result<(), InputError>
//@ ensures
//@     expr_payload_ok(*value, depth.left()) ==> result is Ok,
//@     result is Ok ==> final(out)@ == old(out)@ + expr_payload_form(*value),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof { lemma_expr_payload_ok(*value, levels); lemma_expr_payload_form(*value); }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    match value {
        Option::None => {
            out.push(b'\x00');
        }
        Option::Some(p0) => {
            out.push(b'\x01');
            encode_expr(p0, out, below.child())?;
        }
    }
    //@ assert(final(out)@ =~= old(out)@ + expr_payload_form(*value));
    Ok(())
}

pub(crate) fn decode_expr_payload(
    input: &[u8],
    at: usize,
    depth: DepthLeft,
) -> Result<(Option<Box<Expr>>, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && expr_payload_ok(found, depth.left())
//@         && input@.subrange(at as int, next as int) == expr_payload_form(found),
//@     forall|other: Option<Box<Expr>>| expr_payload_ok(other, depth.left()) && #[trigger] holds_at(input@, at as int, expr_payload_form(other))
//@         ==> (result matches Ok((found, next)) && expr_payload_same(found, other) && next == at + expr_payload_form(other).len()),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     assert forall|other: Option<Box<Expr>>| expr_payload_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_payload_form(other))
    //@         implies levels > 0 && at < input@.len() by {
    //@         lemma_expr_payload_at(input@, at as int, other, levels);
    //@     }
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    let (tag, n0) = read_byte(input, at)?;
    //@ proof { lemma_byte_form(input@, at as int); }
    match tag {
        b'\x00' => {
            //@ proof {
            //@     assert forall|other: Option<Box<Expr>>| expr_payload_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_payload_form(other))
            //@         implies match other { Option::None => expr_payload_form(other).len() == 1, _ => false } by {
            //@         lemma_expr_payload_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let found = Option::None;
            //@ proof {
            //@     lemma_expr_payload_form(found);
            //@     lemma_expr_payload_ok(found, levels);
            //@     assert forall|other: Option<Box<Expr>>| expr_payload_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_payload_form(other))
            //@         implies expr_payload_same(found, other) by {
            //@         lemma_expr_payload_same(found, other);
            //@     }
            //@ }
            Ok((found, n0))
        }
        b'\x01' => {
            //@ proof {
            //@     assert forall|other: Option<Box<Expr>>| expr_payload_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_payload_form(other))
            //@         implies match other { Option::Some(p0) => holds_at(input@, at + 1, expr_form(*p0)) && expr_ok(*p0, (levels - 1) as nat) && expr_payload_form(other).len() == 1 + (expr_form(*p0)).len(), _ => false } by {
            //@         lemma_expr_payload_at(input@, at as int, other, levels);
            //@     }
            //@ }
            let (got_p0, n1) = decode_expr(input, n0, below.child())?;
            let found = Option::Some(Box::new(got_p0));
            //@ proof {
            //@     lemma_expr_payload_form(found);
            //@     lemma_expr_payload_ok(found, levels);
            //@     lemma_subrange_join(input@, at as int, n0 as int, n1 as int);
            //@     assert forall|other: Option<Box<Expr>>| expr_payload_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_payload_form(other))
            //@         implies expr_payload_same(found, other) by {
            //@         lemma_expr_payload_same(found, other);
            //@     }
            //@ }
            Ok((found, n1))
        }
        _ => {
            //@ proof {
            //@     assert forall|other: Option<Box<Expr>>| expr_payload_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_payload_form(other))
            //@         implies false by {
            //@         lemma_expr_payload_at(input@, at as int, other, levels);
            //@     }
            //@ }
            Err(InputError::Malformed {
                reading: "a variant's payload",
            })
        }
    }
}

pub(crate) fn encode_arm(value: &MatchArm, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError>
//@ ensures
//@     arm_ok(*value, depth.left()) ==> result is Ok,
//@     result is Ok ==> final(out)@ == old(out)@ + arm_form(*value),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof { lemma_arm_ok(*value, levels); lemma_arm_form(*value); }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    value.variant.encode(out, below.child())?;
    value.bound.encode(out, below.child())?;
    encode_expr(&value.body, out, below.child())?;
    //@ assert(final(out)@ =~= old(out)@ + arm_form(*value));
    Ok(())
}

pub(crate) fn decode_arm(input: &[u8], at: usize, depth: DepthLeft) -> Result<(MatchArm, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && arm_ok(found, depth.left())
//@         && input@.subrange(at as int, next as int) == arm_form(found),
//@     forall|other: MatchArm| arm_ok(other, depth.left()) && #[trigger] holds_at(input@, at as int, arm_form(other))
//@         ==> (result matches Ok((found, next)) && arm_same(found, other) && next == at + arm_form(other).len()),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     assert forall|other: MatchArm| arm_ok(other, levels) && #[trigger] holds_at(input@, at as int, arm_form(other))
    //@         implies levels > 0 && arm_at(input@, at as int, other, (levels - 1) as nat) by {
    //@         lemma_arm_at(input@, at as int, other, levels);
    //@     }
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    let (got_variant, n1) = Name::decode(input, at, below.child())?;
    let (got_bound, n2) = Option::<Name>::decode(input, n1, below.child())?;
    let (got_body, n3) = decode_expr(input, n2, below.child())?;
    let found = MatchArm {
        variant: got_variant,
        bound: got_bound,
        body: got_body,
    };
    //@ proof {
    //@     lemma_arm_form(found);
    //@     lemma_arm_ok(found, levels);
    //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
    //@     lemma_subrange_join(input@, at as int, n2 as int, n3 as int);
    //@     assert forall|other: MatchArm| arm_ok(other, levels) && #[trigger] holds_at(input@, at as int, arm_form(other))
    //@         implies arm_same(found, other) by {
    //@         lemma_arm_same(found, other);
    //@     }
    //@ }
    Ok((found, n3))
}

pub(crate) fn encode_exprs(list: &Vec<Expr>, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError>
//@ ensures
//@     exprs_ok(*list, depth.left()) ==> result is Ok,
//@     result is Ok ==> final(out)@ == old(out)@ + exprs_form(*list),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     lemma_exprs_form(*list);
    //@     lemma_exprs_ok(*list, levels);
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    write_count(list.len(), out);
    //@ let ghost head = out@;
    let mut done: usize = 0;
    //@ proof {
    //@     assert(exprs_forms(*list).take(0) =~= Seq::<Seq<u8>>::empty());
    //@     assert(head + Seq::<u8>::empty() =~= head);
    //@ }
    while done < list.len()
    //@ invariant
    //@     done <= list@.len(),
    //@     levels == depth.left(),
    //@     levels == below.left() + 1,
    //@     ((levels - 1) as nat) == below.left(),
    //@     exprs_form(*list) == highest_first(list@.len() as u64) + joined(exprs_forms(*list)),
    //@     exprs_forms(*list).len() == list@.len(),
    //@     forall|i: int| 0 <= i < list@.len() ==> #[trigger] exprs_forms(*list)[i] == expr_form(list@[i]),
    //@     exprs_ok(*list, levels) ==> forall|i: int| 0 <= i < list@.len() ==> #[trigger] expr_ok(list@[i], below.left()),
    //@     out@ == head + joined(exprs_forms(*list).take(done as int)),
    //@     head == old(out)@ + highest_first(list@.len() as u64),
    //@ decreases list@.len() - done,
    {
        //@ proof {
        //@     if exprs_ok(*list, levels) {
        //@         assert(expr_ok(list@[done as int], below.left()));
        //@     }
        //@ }
        match list.as_slice().get(done) {
            Some(entry) => {
                encode_expr(entry, out, below.child())?;
            }
            None => {
                return Err(InputError::Malformed {
                    reading: "a list of expressions",
                });
            }
        }
        //@ proof {
        //@     lemma_joined_step(exprs_forms(*list), done as int);
        //@     assert(exprs_forms(*list)[done as int] == expr_form(list@[done as int]));
        //@     assert(out@ =~= head + joined(exprs_forms(*list).take(done + 1)));
        //@ }
        done = done.saturating_add(1);
    }
    //@ assert(exprs_forms(*list).take(done as int) =~= exprs_forms(*list));
    //@ assert(final(out)@ =~= old(out)@ + exprs_form(*list));
    Ok(())
}

pub(crate) fn decode_exprs(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Vec<Expr>, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && exprs_ok(found, depth.left())
//@         && input@.subrange(at as int, next as int) == exprs_form(found),
//@     forall|other: Vec<Expr>| exprs_ok(other, depth.left()) && #[trigger] holds_at(input@, at as int, exprs_form(other))
//@         ==> (result matches Ok((found, next)) && exprs_same(found, other) && next == at + exprs_form(other).len()),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     assert forall|other: Vec<Expr>| #[trigger] exprs_ok(other, levels) implies levels > 0 by {
    //@         lemma_exprs_ok(other, levels);
    //@     }
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    //@ proof {
    //@     assert forall|other: Vec<Expr>| #[trigger] holds_at(input@, at as int, exprs_form(other))
    //@         implies holds_at(input@, at as int, highest_first(other@.len() as u64))
    //@             && holds_at(input@, at + 8, joined(exprs_forms(other))) by {
    //@         lemma_exprs_form(other);
    //@         lemma_holds_at_both(input@, at as int, highest_first(other@.len() as u64), joined(exprs_forms(other)));
    //@     }
    //@ }
    let (count, mut next) = read_u64(input, at)?;
    //@ let ghost start = next;
    let mut items = Vec::new();
    let mut done: u64 = 0;
    //@ proof {
    //@     lemma_exprs_form(items);
    //@     assert(input@.subrange(start as int, next as int) =~= seq![]);
    //@     assert(exprs_forms(items) =~= Seq::<Seq<u8>>::empty());
    //@     assert forall|other: Vec<Expr>| exprs_ok(other, levels) && #[trigger] holds_at(input@, at as int, exprs_form(other))
    //@         implies other@.len() == count && next == start + joined(exprs_forms(other).take(done as int)).len() by {
    //@         lemma_exprs_form(other);
    //@         assert(other.len() <= usize::MAX);
    //@         assert(exprs_forms(other).take(0) =~= Seq::<Seq<u8>>::empty());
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
    //@     forall|i: int| 0 <= i < items@.len() ==> #[trigger] expr_ok(items@[i], below.left()),
    //@     input@.subrange(at as int, start as int) == highest_first(count),
    //@     input@.subrange(start as int, next as int) == joined(exprs_forms(items)),
    //@     forall|other: Vec<Expr>| #[trigger] holds_at(input@, at as int, exprs_form(other))
    //@         ==> holds_at(input@, at + 8, joined(exprs_forms(other))),
    //@     forall|other: Vec<Expr>| exprs_ok(other, levels) && #[trigger] holds_at(input@, at as int, exprs_form(other))
    //@         ==> other@.len() == count
    //@             && next == start + joined(exprs_forms(other).take(done as int)).len()
    //@             && forall|i: int| 0 <= i < done ==> #[trigger] expr_same(items@[i], other@[i]),
    //@ decreases count - done,
    {
        //@ proof {
        //@     assert forall|other: Vec<Expr>| exprs_ok(other, levels) && #[trigger] holds_at(input@, at as int, exprs_form(other))
        //@         implies holds_at(input@, next as int, expr_form(other@[done as int]))
        //@             && expr_ok(other@[done as int], below.left())
        //@     by {
        //@         lemma_exprs_form(other);
        //@         lemma_exprs_ok(other, levels);
        //@         lemma_part_holds(input@, start as int, exprs_forms(other), done as int);
        //@         assert(exprs_forms(other)[done as int] == expr_form(other@[done as int]));
        //@         assert(expr_ok(other@[done as int], below.left()));
        //@     }
        //@ }
        let (item, after_item) = decode_expr(input, next, below.child())?;
        //@ proof {
        //@     lemma_subrange_join(input@, start as int, next as int, after_item as int);
        //@     lemma_exprs_form(items);
        //@     assert forall|other: Vec<Expr>| exprs_ok(other, levels) && #[trigger] holds_at(input@, at as int, exprs_form(other))
        //@         implies after_item == start + joined(exprs_forms(other).take(done + 1)).len()
        //@             && expr_same(item, other@[done as int])
        //@     by {
        //@         lemma_exprs_form(other);
        //@         lemma_joined_step(exprs_forms(other), done as int);
        //@         assert(exprs_forms(other)[done as int] == expr_form(other@[done as int]));
        //@     }
        //@     assert(expr_ok(item, below.left()));
        //@ }
        //@ let ghost old_forms = exprs_forms(items);
        //@ let ghost before = items@;
        //@ let ghost pushed = item;
        //@ let ghost item_form = expr_form(item);
        //@ let ghost was_at = done as int;
        items.push(item);
        next = after_item;
        done = done.saturating_add(1);
        //@ proof {
        //@     lemma_exprs_form(items);
        //@     assert(items@ == before.push(pushed));
        //@     assert(exprs_forms(items).drop_last() =~= old_forms);
        //@     assert(exprs_forms(items).last() == item_form);
        //@     assert forall|i: int| 0 <= i < items@.len() implies #[trigger] expr_ok(items@[i], below.left()) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@     assert forall|other: Vec<Expr>, i: int| exprs_ok(other, levels) && #[trigger] holds_at(input@, at as int, exprs_form(other)) && 0 <= i < done
        //@         implies #[trigger] expr_same(items@[i], other@[i]) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@ }
    }
    //@ proof {
    //@     lemma_exprs_form(items);
    //@     lemma_exprs_ok(items, levels);
    //@     lemma_subrange_join(input@, at as int, start as int, next as int);
    //@     assert forall|other: Vec<Expr>| exprs_ok(other, levels) && #[trigger] holds_at(input@, at as int, exprs_form(other))
    //@         implies next == at + exprs_form(other).len() && exprs_same(items, other) by {
    //@         lemma_exprs_form(other);
    //@         lemma_exprs_same(items, other);
    //@         assert(exprs_forms(other).take(done as int) =~= exprs_forms(other));
    //@     }
    //@ }
    Ok((items, next))
}

pub(crate) fn encode_expr_entries(
    list: &Vec<(Name, Expr)>,
    out: &mut Vec<u8>,
    depth: DepthLeft,
) -> Result<(), InputError>
//@ ensures
//@     expr_entries_ok(*list, depth.left()) ==> result is Ok,
//@     result is Ok ==> final(out)@ == old(out)@ + expr_entries_form(*list),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     lemma_expr_entries_form(*list);
    //@     lemma_expr_entries_ok(*list, levels);
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    write_count(list.len(), out);
    //@ let ghost head = out@;
    let mut done: usize = 0;
    //@ proof {
    //@     assert(expr_entries_forms(*list).take(0) =~= Seq::<Seq<u8>>::empty());
    //@     assert(head + Seq::<u8>::empty() =~= head);
    //@ }
    while done < list.len()
    //@ invariant
    //@     done <= list@.len(),
    //@     levels == depth.left(),
    //@     levels == below.left() + 1,
    //@     ((levels - 1) as nat) == below.left(),
    //@     expr_entries_form(*list) == highest_first(list@.len() as u64) + joined(expr_entries_forms(*list)),
    //@     expr_entries_forms(*list).len() == list@.len(),
    //@     forall|i: int| 0 <= i < list@.len() ==> #[trigger] expr_entries_forms(*list)[i] == list@[i].0.encoded() + expr_form(list@[i].1),
    //@     expr_entries_ok(*list, levels) ==> forall|i: int| 0 <= i < list@.len() ==> #[trigger] expr_entries_item_ok(list@[i], below.left()),
    //@     out@ == head + joined(expr_entries_forms(*list).take(done as int)),
    //@     head == old(out)@ + highest_first(list@.len() as u64),
    //@ decreases list@.len() - done,
    {
        //@ proof {
        //@     if expr_entries_ok(*list, levels) {
        //@         assert(expr_entries_item_ok(list@[done as int], below.left()));
        //@         lemma_expr_entries_item(list@[done as int], below.left(), list@[done as int], list@[done as int]);
        //@     }
        //@ }
        match list.as_slice().get(done) {
            Some(entry) => {
                entry.0.encode(out, below.child())?;
                encode_expr(&entry.1, out, below.child())?;
            }
            None => {
                return Err(InputError::Malformed {
                    reading: "a record expression",
                });
            }
        }
        //@ proof {
        //@     lemma_joined_step(expr_entries_forms(*list), done as int);
        //@     assert(expr_entries_forms(*list)[done as int] == list@[done as int].0.encoded() + expr_form(list@[done as int].1));
        //@     assert(out@ =~= head + joined(expr_entries_forms(*list).take(done + 1)));
        //@ }
        done = done.saturating_add(1);
    }
    //@ assert(expr_entries_forms(*list).take(done as int) =~= expr_entries_forms(*list));
    //@ assert(final(out)@ =~= old(out)@ + expr_entries_form(*list));
    Ok(())
}

pub(crate) fn decode_expr_entries(
    input: &[u8],
    at: usize,
    depth: DepthLeft,
) -> Result<(Vec<(Name, Expr)>, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && expr_entries_ok(found, depth.left())
//@         && input@.subrange(at as int, next as int) == expr_entries_form(found),
//@     forall|other: Vec<(Name, Expr)>| expr_entries_ok(other, depth.left()) && #[trigger] holds_at(input@, at as int, expr_entries_form(other))
//@         ==> (result matches Ok((found, next)) && expr_entries_same(found, other) && next == at + expr_entries_form(other).len()),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     assert forall|other: Vec<(Name, Expr)>| #[trigger] expr_entries_ok(other, levels) implies levels > 0 by {
    //@         lemma_expr_entries_ok(other, levels);
    //@     }
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    //@ proof {
    //@     assert forall|other: Vec<(Name, Expr)>| #[trigger] holds_at(input@, at as int, expr_entries_form(other))
    //@         implies holds_at(input@, at as int, highest_first(other@.len() as u64))
    //@             && holds_at(input@, at + 8, joined(expr_entries_forms(other))) by {
    //@         lemma_expr_entries_form(other);
    //@         lemma_holds_at_both(input@, at as int, highest_first(other@.len() as u64), joined(expr_entries_forms(other)));
    //@     }
    //@ }
    let (count, mut next) = read_u64(input, at)?;
    //@ let ghost start = next;
    let mut items: Vec<(Name, Expr)> = Vec::new();
    let mut done: u64 = 0;
    let (mut key_from, mut key_to) = (next, next);
    //@ proof {
    //@     lemma_expr_entries_form(items);
    //@     assert(input@.subrange(start as int, next as int) =~= seq![]);
    //@     assert(expr_entries_forms(items) =~= Seq::<Seq<u8>>::empty());
    //@     assert forall|other: Vec<(Name, Expr)>| expr_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_entries_form(other))
    //@         implies other@.len() == count && next == start + joined(expr_entries_forms(other).take(done as int)).len() by {
    //@         lemma_expr_entries_form(other);
    //@         assert(other.len() <= usize::MAX);
    //@         assert(expr_entries_forms(other).take(0) =~= Seq::<Seq<u8>>::empty());
    //@     }
    //@     assert(expr_entries_ascend(items));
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
    //@     expr_entries_ascend(items),
    //@     done > 0 ==> input@.subrange(key_from as int, key_to as int) == items@[done - 1].0.encoded(),
    //@     forall|i: int| 0 <= i < items@.len() ==> #[trigger] expr_entries_item_ok(items@[i], below.left()),
    //@     input@.subrange(at as int, start as int) == highest_first(count),
    //@     input@.subrange(start as int, next as int) == joined(expr_entries_forms(items)),
    //@     forall|other: Vec<(Name, Expr)>| #[trigger] holds_at(input@, at as int, expr_entries_form(other))
    //@         ==> holds_at(input@, at + 8, joined(expr_entries_forms(other))),
    //@     forall|other: Vec<(Name, Expr)>| expr_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_entries_form(other))
    //@         ==> other@.len() == count
    //@             && next == start + joined(expr_entries_forms(other).take(done as int)).len()
    //@             && (done > 0 ==> input@.subrange(key_from as int, key_to as int) == other@[done - 1].0.encoded())
    //@             && forall|i: int| 0 <= i < done ==> #[trigger] expr_entries_item_same(items@[i], other@[i]),
    //@ decreases count - done,
    {
        //@ proof {
        //@     assert forall|other: Vec<(Name, Expr)>| expr_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_entries_form(other))
        //@         implies holds_at(input@, next as int, other@[done as int].0.encoded())
        //@             && holds_at(input@, next + (other@[done as int].0.encoded()).len(), expr_form(other@[done as int].1))
        //@             && other@[done as int].0.is_value(below.left()) && expr_ok(other@[done as int].1, below.left())
        //@             && (done > 0 ==> form_less(other@[done - 1].0.encoded(), other@[done as int].0.encoded()))
        //@     by {
        //@         lemma_expr_entries_form(other);
        //@         lemma_expr_entries_ok(other, levels);
        //@         lemma_part_holds(input@, start as int, expr_entries_forms(other), done as int);
        //@         assert(expr_entries_forms(other)[done as int] == other@[done as int].0.encoded() + expr_form(other@[done as int].1));
        //@         lemma_holds_at_both(input@, next as int, other@[done as int].0.encoded(), expr_form(other@[done as int].1));
        //@         lemma_expr_entries_item(other@[done as int], below.left(), other@[done as int], other@[done as int]);
        //@         assert(expr_entries_item_ok(other@[done as int], below.left()));
        //@     }
        //@ }
        let (key, after_key) = Name::decode(input, next, below.child())?;
        key_follows(
            input,
            (key_from, key_to),
            (next, after_key),
            done,
            "a record expression's order",
        )?;
        let (value, after_value) = decode_expr(input, after_key, below.child())?;
        //@ proof {
        //@     lemma_subrange_join(input@, next as int, after_key as int, after_value as int);
        //@     lemma_expr_entries_item((key, value), below.left(), (key, value), (key, value));
        //@     lemma_subrange_join(input@, start as int, next as int, after_value as int);
        //@     lemma_expr_entries_form(items);
        //@     assert forall|other: Vec<(Name, Expr)>| expr_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_entries_form(other))
        //@         implies after_value == start + joined(expr_entries_forms(other).take(done + 1)).len()
        //@             && input@.subrange(next as int, after_key as int) == other@[done as int].0.encoded()
        //@             && expr_entries_item_same((key, value), other@[done as int])
        //@     by {
        //@         lemma_expr_entries_form(other);
        //@         lemma_joined_step(expr_entries_forms(other), done as int);
        //@         assert(expr_entries_forms(other)[done as int] == other@[done as int].0.encoded() + expr_form(other@[done as int].1));
        //@         lemma_expr_entries_item((key, value), below.left(), (key, value), other@[done as int]);
        //@     }
        //@     assert(expr_entries_item_ok((key, value), below.left()));
        //@ }
        //@ let ghost old_forms = expr_entries_forms(items);
        //@ let ghost before = items@;
        //@ let ghost pushed = (key, value);
        //@ let ghost item_form = key.encoded() + expr_form(value);
        //@ let ghost was_at = done as int;
        items.push((key, value));
        key_from = next;
        key_to = after_key;
        next = after_value;
        done = done.saturating_add(1);
        //@ proof {
        //@     lemma_expr_entries_form(items);
        //@     assert(items@ == before.push(pushed));
        //@     assert(expr_entries_forms(items).drop_last() =~= old_forms);
        //@     assert(expr_entries_forms(items).last() == item_form);
        //@     assert forall|i: int| #![trigger items@[i]] 0 < i < items@.len()
        //@         implies form_less(items@[i - 1].0.encoded(), items@[i].0.encoded()) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i] && items@[i - 1] == before[i - 1]);
        //@         } else {
        //@             assert(items@[i] == pushed && items@[i - 1] == before[i - 1]);
        //@         }
        //@     }
        //@     assert forall|i: int| 0 <= i < items@.len() implies #[trigger] expr_entries_item_ok(items@[i], below.left()) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@     assert forall|other: Vec<(Name, Expr)>, i: int| expr_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_entries_form(other)) && 0 <= i < done
        //@         implies #[trigger] expr_entries_item_same(items@[i], other@[i]) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@ }
    }
    //@ proof {
    //@     lemma_expr_entries_form(items);
    //@     lemma_expr_entries_ok(items, levels);
    //@     lemma_subrange_join(input@, at as int, start as int, next as int);
    //@     assert forall|other: Vec<(Name, Expr)>| expr_entries_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_entries_form(other))
    //@         implies next == at + expr_entries_form(other).len() && expr_entries_same(items, other) by {
    //@         lemma_expr_entries_form(other);
    //@         lemma_expr_entries_same(items, other);
    //@         assert(expr_entries_forms(other).take(done as int) =~= expr_entries_forms(other));
    //@     }
    //@ }
    Ok((items, next))
}

pub(crate) fn encode_expr_pairs(
    list: &Vec<(Expr, Expr)>,
    out: &mut Vec<u8>,
    depth: DepthLeft,
) -> Result<(), InputError>
//@ ensures
//@     expr_pairs_ok(*list, depth.left()) ==> result is Ok,
//@     result is Ok ==> final(out)@ == old(out)@ + expr_pairs_form(*list),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     lemma_expr_pairs_form(*list);
    //@     lemma_expr_pairs_ok(*list, levels);
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    write_count(list.len(), out);
    //@ let ghost head = out@;
    let mut done: usize = 0;
    //@ proof {
    //@     assert(expr_pairs_forms(*list).take(0) =~= Seq::<Seq<u8>>::empty());
    //@     assert(head + Seq::<u8>::empty() =~= head);
    //@ }
    while done < list.len()
    //@ invariant
    //@     done <= list@.len(),
    //@     levels == depth.left(),
    //@     levels == below.left() + 1,
    //@     ((levels - 1) as nat) == below.left(),
    //@     expr_pairs_form(*list) == highest_first(list@.len() as u64) + joined(expr_pairs_forms(*list)),
    //@     expr_pairs_forms(*list).len() == list@.len(),
    //@     forall|i: int| 0 <= i < list@.len() ==> #[trigger] expr_pairs_forms(*list)[i] == expr_form(list@[i].0) + expr_form(list@[i].1),
    //@     expr_pairs_ok(*list, levels) ==> forall|i: int| 0 <= i < list@.len() ==> #[trigger] expr_pairs_item_ok(list@[i], below.left()),
    //@     out@ == head + joined(expr_pairs_forms(*list).take(done as int)),
    //@     head == old(out)@ + highest_first(list@.len() as u64),
    //@ decreases list@.len() - done,
    {
        //@ proof {
        //@     if expr_pairs_ok(*list, levels) {
        //@         assert(expr_pairs_item_ok(list@[done as int], below.left()));
        //@         lemma_expr_pairs_item(list@[done as int], below.left(), list@[done as int], list@[done as int]);
        //@     }
        //@ }
        match list.as_slice().get(done) {
            Some(entry) => {
                encode_expr(&entry.0, out, below.child())?;
                encode_expr(&entry.1, out, below.child())?;
            }
            None => {
                return Err(InputError::Malformed {
                    reading: "a map expression",
                });
            }
        }
        //@ proof {
        //@     lemma_joined_step(expr_pairs_forms(*list), done as int);
        //@     assert(expr_pairs_forms(*list)[done as int] == expr_form(list@[done as int].0) + expr_form(list@[done as int].1));
        //@     assert(out@ =~= head + joined(expr_pairs_forms(*list).take(done + 1)));
        //@ }
        done = done.saturating_add(1);
    }
    //@ assert(expr_pairs_forms(*list).take(done as int) =~= expr_pairs_forms(*list));
    //@ assert(final(out)@ =~= old(out)@ + expr_pairs_form(*list));
    Ok(())
}

pub(crate) fn decode_expr_pairs(
    input: &[u8],
    at: usize,
    depth: DepthLeft,
) -> Result<(Vec<(Expr, Expr)>, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && expr_pairs_ok(found, depth.left())
//@         && input@.subrange(at as int, next as int) == expr_pairs_form(found),
//@     forall|other: Vec<(Expr, Expr)>| expr_pairs_ok(other, depth.left()) && #[trigger] holds_at(input@, at as int, expr_pairs_form(other))
//@         ==> (result matches Ok((found, next)) && expr_pairs_same(found, other) && next == at + expr_pairs_form(other).len()),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     assert forall|other: Vec<(Expr, Expr)>| #[trigger] expr_pairs_ok(other, levels) implies levels > 0 by {
    //@         lemma_expr_pairs_ok(other, levels);
    //@     }
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    //@ proof {
    //@     assert forall|other: Vec<(Expr, Expr)>| #[trigger] holds_at(input@, at as int, expr_pairs_form(other))
    //@         implies holds_at(input@, at as int, highest_first(other@.len() as u64))
    //@             && holds_at(input@, at + 8, joined(expr_pairs_forms(other))) by {
    //@         lemma_expr_pairs_form(other);
    //@         lemma_holds_at_both(input@, at as int, highest_first(other@.len() as u64), joined(expr_pairs_forms(other)));
    //@     }
    //@ }
    let (count, mut next) = read_u64(input, at)?;
    //@ let ghost start = next;
    let mut items: Vec<(Expr, Expr)> = Vec::new();
    let mut done: u64 = 0;
    //@ proof {
    //@     lemma_expr_pairs_form(items);
    //@     assert(input@.subrange(start as int, next as int) =~= seq![]);
    //@     assert(expr_pairs_forms(items) =~= Seq::<Seq<u8>>::empty());
    //@     assert forall|other: Vec<(Expr, Expr)>| expr_pairs_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_pairs_form(other))
    //@         implies other@.len() == count && next == start + joined(expr_pairs_forms(other).take(done as int)).len() by {
    //@         lemma_expr_pairs_form(other);
    //@         assert(other.len() <= usize::MAX);
    //@         assert(expr_pairs_forms(other).take(0) =~= Seq::<Seq<u8>>::empty());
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
    //@     forall|i: int| 0 <= i < items@.len() ==> #[trigger] expr_pairs_item_ok(items@[i], below.left()),
    //@     input@.subrange(at as int, start as int) == highest_first(count),
    //@     input@.subrange(start as int, next as int) == joined(expr_pairs_forms(items)),
    //@     forall|other: Vec<(Expr, Expr)>| #[trigger] holds_at(input@, at as int, expr_pairs_form(other))
    //@         ==> holds_at(input@, at + 8, joined(expr_pairs_forms(other))),
    //@     forall|other: Vec<(Expr, Expr)>| expr_pairs_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_pairs_form(other))
    //@         ==> other@.len() == count
    //@             && next == start + joined(expr_pairs_forms(other).take(done as int)).len()
    //@             && forall|i: int| 0 <= i < done ==> #[trigger] expr_pairs_item_same(items@[i], other@[i]),
    //@ decreases count - done,
    {
        //@ proof {
        //@     assert forall|other: Vec<(Expr, Expr)>| expr_pairs_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_pairs_form(other))
        //@         implies holds_at(input@, next as int, expr_form(other@[done as int].0))
        //@             && holds_at(input@, next + (expr_form(other@[done as int].0)).len(), expr_form(other@[done as int].1))
        //@             && expr_ok(other@[done as int].0, below.left()) && expr_ok(other@[done as int].1, below.left())
        //@     by {
        //@         lemma_expr_pairs_form(other);
        //@         lemma_expr_pairs_ok(other, levels);
        //@         lemma_part_holds(input@, start as int, expr_pairs_forms(other), done as int);
        //@         assert(expr_pairs_forms(other)[done as int] == expr_form(other@[done as int].0) + expr_form(other@[done as int].1));
        //@         lemma_holds_at_both(input@, next as int, expr_form(other@[done as int].0), expr_form(other@[done as int].1));
        //@         lemma_expr_pairs_item(other@[done as int], below.left(), other@[done as int], other@[done as int]);
        //@         assert(expr_pairs_item_ok(other@[done as int], below.left()));
        //@     }
        //@ }
        let (key, after_key) = decode_expr(input, next, below.child())?;
        let (value, after_value) = decode_expr(input, after_key, below.child())?;
        //@ proof {
        //@     lemma_subrange_join(input@, next as int, after_key as int, after_value as int);
        //@     lemma_expr_pairs_item((key, value), below.left(), (key, value), (key, value));
        //@     lemma_subrange_join(input@, start as int, next as int, after_value as int);
        //@     lemma_expr_pairs_form(items);
        //@     assert forall|other: Vec<(Expr, Expr)>| expr_pairs_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_pairs_form(other))
        //@         implies after_value == start + joined(expr_pairs_forms(other).take(done + 1)).len()
        //@             && expr_pairs_item_same((key, value), other@[done as int])
        //@     by {
        //@         lemma_expr_pairs_form(other);
        //@         lemma_joined_step(expr_pairs_forms(other), done as int);
        //@         assert(expr_pairs_forms(other)[done as int] == expr_form(other@[done as int].0) + expr_form(other@[done as int].1));
        //@         lemma_expr_pairs_item((key, value), below.left(), (key, value), other@[done as int]);
        //@     }
        //@     assert(expr_pairs_item_ok((key, value), below.left()));
        //@ }
        //@ let ghost old_forms = expr_pairs_forms(items);
        //@ let ghost before = items@;
        //@ let ghost pushed = (key, value);
        //@ let ghost item_form = expr_form(key) + expr_form(value);
        //@ let ghost was_at = done as int;
        items.push((key, value));
        next = after_value;
        done = done.saturating_add(1);
        //@ proof {
        //@     lemma_expr_pairs_form(items);
        //@     assert(items@ == before.push(pushed));
        //@     assert(expr_pairs_forms(items).drop_last() =~= old_forms);
        //@     assert(expr_pairs_forms(items).last() == item_form);
        //@     assert forall|i: int| 0 <= i < items@.len() implies #[trigger] expr_pairs_item_ok(items@[i], below.left()) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@     assert forall|other: Vec<(Expr, Expr)>, i: int| expr_pairs_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_pairs_form(other)) && 0 <= i < done
        //@         implies #[trigger] expr_pairs_item_same(items@[i], other@[i]) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@ }
    }
    //@ proof {
    //@     lemma_expr_pairs_form(items);
    //@     lemma_expr_pairs_ok(items, levels);
    //@     lemma_subrange_join(input@, at as int, start as int, next as int);
    //@     assert forall|other: Vec<(Expr, Expr)>| expr_pairs_ok(other, levels) && #[trigger] holds_at(input@, at as int, expr_pairs_form(other))
    //@         implies next == at + expr_pairs_form(other).len() && expr_pairs_same(items, other) by {
    //@         lemma_expr_pairs_form(other);
    //@         lemma_expr_pairs_same(items, other);
    //@         assert(expr_pairs_forms(other).take(done as int) =~= expr_pairs_forms(other));
    //@     }
    //@ }
    Ok((items, next))
}

pub(crate) fn encode_arms(list: &Vec<MatchArm>, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError>
//@ ensures
//@     arms_ok(*list, depth.left()) ==> result is Ok,
//@     result is Ok ==> final(out)@ == old(out)@ + arms_form(*list),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     lemma_arms_form(*list);
    //@     lemma_arms_ok(*list, levels);
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    write_count(list.len(), out);
    //@ let ghost head = out@;
    let mut done: usize = 0;
    //@ proof {
    //@     assert(arms_forms(*list).take(0) =~= Seq::<Seq<u8>>::empty());
    //@     assert(head + Seq::<u8>::empty() =~= head);
    //@ }
    while done < list.len()
    //@ invariant
    //@     done <= list@.len(),
    //@     levels == depth.left(),
    //@     levels == below.left() + 1,
    //@     ((levels - 1) as nat) == below.left(),
    //@     arms_form(*list) == highest_first(list@.len() as u64) + joined(arms_forms(*list)),
    //@     arms_forms(*list).len() == list@.len(),
    //@     forall|i: int| 0 <= i < list@.len() ==> #[trigger] arms_forms(*list)[i] == arm_form(list@[i]),
    //@     arms_ok(*list, levels) ==> forall|i: int| 0 <= i < list@.len() ==> #[trigger] arm_ok(list@[i], below.left()),
    //@     out@ == head + joined(arms_forms(*list).take(done as int)),
    //@     head == old(out)@ + highest_first(list@.len() as u64),
    //@ decreases list@.len() - done,
    {
        //@ proof {
        //@     if arms_ok(*list, levels) {
        //@         assert(arm_ok(list@[done as int], below.left()));
        //@     }
        //@ }
        if let Some(entry) = list.as_slice().get(done) {
            encode_arm(entry, out, below.child())?;
        }
        //@ proof {
        //@     lemma_joined_step(arms_forms(*list), done as int);
        //@     assert(arms_forms(*list)[done as int] == arm_form(list@[done as int]));
        //@     assert(out@ =~= head + joined(arms_forms(*list).take(done + 1)));
        //@ }
        done = done.saturating_add(1);
    }
    //@ assert(arms_forms(*list).take(done as int) =~= arms_forms(*list));
    //@ assert(final(out)@ =~= old(out)@ + arms_form(*list));
    Ok(())
}

pub(crate) fn decode_arms(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Vec<MatchArm>, usize), InputError>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && arms_ok(found, depth.left())
//@         && input@.subrange(at as int, next as int) == arms_form(found),
//@     forall|other: Vec<MatchArm>| arms_ok(other, depth.left()) && #[trigger] holds_at(input@, at as int, arms_form(other))
//@         ==> (result matches Ok((found, next)) && arms_same(found, other) && next == at + arms_form(other).len()),
//@ decreases depth.left(),
{
    //@ let ghost levels = depth.left();
    //@ proof {
    //@     assert forall|other: Vec<MatchArm>| #[trigger] arms_ok(other, levels) implies levels > 0 by {
    //@         lemma_arms_ok(other, levels);
    //@     }
    //@ }
    let below = spent(depth.deeper())?;
    //@ assert(((levels - 1) as nat) == below.left());
    //@ proof {
    //@     assert forall|other: Vec<MatchArm>| #[trigger] holds_at(input@, at as int, arms_form(other))
    //@         implies holds_at(input@, at as int, highest_first(other@.len() as u64))
    //@             && holds_at(input@, at + 8, joined(arms_forms(other))) by {
    //@         lemma_arms_form(other);
    //@         lemma_holds_at_both(input@, at as int, highest_first(other@.len() as u64), joined(arms_forms(other)));
    //@     }
    //@ }
    let (count, mut next) = read_u64(input, at)?;
    //@ let ghost start = next;
    let mut items: Vec<MatchArm> = Vec::new();
    let mut done: u64 = 0;
    //@ proof {
    //@     lemma_arms_form(items);
    //@     assert(input@.subrange(start as int, next as int) =~= seq![]);
    //@     assert(arms_forms(items) =~= Seq::<Seq<u8>>::empty());
    //@     assert forall|other: Vec<MatchArm>| arms_ok(other, levels) && #[trigger] holds_at(input@, at as int, arms_form(other))
    //@         implies other@.len() == count && next == start + joined(arms_forms(other).take(done as int)).len() by {
    //@         lemma_arms_form(other);
    //@         assert(other.len() <= usize::MAX);
    //@         assert(arms_forms(other).take(0) =~= Seq::<Seq<u8>>::empty());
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
    //@     forall|i: int| 0 <= i < items@.len() ==> #[trigger] arm_ok(items@[i], below.left()),
    //@     input@.subrange(at as int, start as int) == highest_first(count),
    //@     input@.subrange(start as int, next as int) == joined(arms_forms(items)),
    //@     forall|other: Vec<MatchArm>| #[trigger] holds_at(input@, at as int, arms_form(other))
    //@         ==> holds_at(input@, at + 8, joined(arms_forms(other))),
    //@     forall|other: Vec<MatchArm>| arms_ok(other, levels) && #[trigger] holds_at(input@, at as int, arms_form(other))
    //@         ==> other@.len() == count
    //@             && next == start + joined(arms_forms(other).take(done as int)).len()
    //@             && forall|i: int| 0 <= i < done ==> #[trigger] arm_same(items@[i], other@[i]),
    //@ decreases count - done,
    {
        //@ proof {
        //@     assert forall|other: Vec<MatchArm>| arms_ok(other, levels) && #[trigger] holds_at(input@, at as int, arms_form(other))
        //@         implies holds_at(input@, next as int, arm_form(other@[done as int]))
        //@             && arm_ok(other@[done as int], below.left())
        //@     by {
        //@         lemma_arms_form(other);
        //@         lemma_arms_ok(other, levels);
        //@         lemma_part_holds(input@, start as int, arms_forms(other), done as int);
        //@         assert(arms_forms(other)[done as int] == arm_form(other@[done as int]));
        //@         assert(arm_ok(other@[done as int], below.left()));
        //@     }
        //@ }
        let (item, after_item) = decode_arm(input, next, below.child())?;
        //@ proof {
        //@     lemma_subrange_join(input@, start as int, next as int, after_item as int);
        //@     lemma_arms_form(items);
        //@     assert forall|other: Vec<MatchArm>| arms_ok(other, levels) && #[trigger] holds_at(input@, at as int, arms_form(other))
        //@         implies after_item == start + joined(arms_forms(other).take(done + 1)).len()
        //@             && arm_same(item, other@[done as int])
        //@     by {
        //@         lemma_arms_form(other);
        //@         lemma_joined_step(arms_forms(other), done as int);
        //@         assert(arms_forms(other)[done as int] == arm_form(other@[done as int]));
        //@     }
        //@     assert(arm_ok(item, below.left()));
        //@ }
        //@ let ghost old_forms = arms_forms(items);
        //@ let ghost before = items@;
        //@ let ghost pushed = item;
        //@ let ghost item_form = arm_form(item);
        //@ let ghost was_at = done as int;
        items.push(item);
        next = after_item;
        done = done.saturating_add(1);
        //@ proof {
        //@     lemma_arms_form(items);
        //@     assert(items@ == before.push(pushed));
        //@     assert(arms_forms(items).drop_last() =~= old_forms);
        //@     assert(arms_forms(items).last() == item_form);
        //@     assert forall|i: int| 0 <= i < items@.len() implies #[trigger] arm_ok(items@[i], below.left()) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@     assert forall|other: Vec<MatchArm>, i: int| arms_ok(other, levels) && #[trigger] holds_at(input@, at as int, arms_form(other)) && 0 <= i < done
        //@         implies #[trigger] arm_same(items@[i], other@[i]) by {
        //@         if i < was_at {
        //@             assert(items@[i] == before[i]);
        //@         } else {
        //@             assert(items@[i] == pushed);
        //@         }
        //@     }
        //@ }
    }
    //@ proof {
    //@     lemma_arms_form(items);
    //@     lemma_arms_ok(items, levels);
    //@     lemma_subrange_join(input@, at as int, start as int, next as int);
    //@     assert forall|other: Vec<MatchArm>| arms_ok(other, levels) && #[trigger] holds_at(input@, at as int, arms_form(other))
    //@         implies next == at + arms_form(other).len() && arms_same(items, other) by {
    //@         lemma_arms_form(other);
    //@         lemma_arms_same(items, other);
    //@         assert(arms_forms(other).take(done as int) =~= arms_forms(other));
    //@     }
    //@ }
    Ok((items, next))
}

impl Canonical for Expr {
    //@ open spec fn encoded(&self) -> Seq<u8> { expr_form(*self) }
    //@ open spec fn is_value(&self, levels: nat) -> bool { levels > 0 && expr_ok(*self, (levels - 1) as nat) }
    //@ open spec fn same_as(&self, other: &Self) -> bool { expr_same(*self, *other) }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote {
        encode_expr(self, out, spent(depth.deeper())?.child())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Reads<Self> {
        decode_expr(input, at, spent(depth.deeper())?.child())
    }
}

//@ } // verus!
