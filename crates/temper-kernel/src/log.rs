//! An actor's log as rows (S-LOG-01): one row per commit, at its position, under one prefix, and the
//! byte form a value takes in a row or a request, built from the IR's encoding of bytes and numbers.

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::encoding::Canonical;
use temper_ir::errors::InputError;
use temper_ir::kinds::action::OutcomePaths;
use temper_ir::kinds::policy::{Grantable, GroupRef, RoleRef};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{Bytes, DepthLeft, RECURSION};
use temper_ir::values::{Blob, Int, Name, OpaqueId, Time, Value};
use temper_step::Planned;

use crate::{MachineError, Row, Txn};

/// The version of the log's one schema (S-LOG-04), the first thing in every commit row. A row of any other
/// version is refused, never read as this one. Every actor's log holds this form, a kernel-run actor's and a
/// platform log's too, and what else a change needs goes in it, so there is never a second format to replay.
pub const LOG_SCHEMA_VERSION: &[u8] = b"1";

/// Every commit row's key starts with this, and sorts by position after it. It is not `log/`, since
/// the pinned runtime's replay, which the simulator reads a stored file with, takes a row under `log/`
/// for its own test actor's.
pub const LOG_PREFIX: &[u8] = b"commit/";

/// Every row of the dedup index starts with this: its rows are the log's, each holding its commit's entry.
pub const DEDUP_PREFIX: &[u8] = LOG_PREFIX;

/*@ verus! { @*/

/// How many decimal digits every position of a log is written in, which is as many as a `u64` can have.
const POSITION_DIGITS: u32 = 20;

/// Ten, for decimal digits.
const DECIMAL_BASE: u64 = 10;

/*@
/// A number's last so many decimal digits, the first the most significant.
spec fn decimal_digits(number: nat, count: nat) -> Seq<u8>
    decreases count,
{
    if count == 0 {
        Seq::empty()
    } else {
        decimal_digits(number / 10, (count - 1) as nat).push((b'0' + number % 10) as u8)
    }
}

/// How many decimal digits every position of a log is written in, which is as many as a `u64` can have.
spec fn position_digits() -> nat {
    20
}

/// One list of bytes comes before another of its length, as a store lists its keys: at the first byte they differ.
pub open spec fn sorts_before(one: Seq<u8>, other: Seq<u8>) -> bool {
    &&& one.len() == other.len()
    &&& exists|at: int| 0 <= at < one.len() && #[trigger] one[at] < other[at] && one.take(at) == other.take(at)
}

/// The key of the commit row at this position, under this prefix, as a proof reads it.
pub closed spec fn key_at(prefix: Seq<u8>, position: u64) -> Seq<u8> {
    prefix + decimal_digits(position as nat, position_digits())
}

proof fn smaller_has_smaller_digits(one: nat, other: nat, count: nat, power: nat)
    requires
        one < other,
        other < power,
        power == power_of_ten(count),
    ensures
        sorts_before(decimal_digits(one, count), decimal_digits(other, count)),
    decreases count,
{
    if count == 0 {
        assert(power == 1);
    } else {
        let below = (count - 1) as nat;
        let (high_one, high_other) = (one / 10, other / 10);
        let (low_one, low_other) = (one % 10, other % 10);
        let lower = power_of_ten(below);
        assert(power == 10 * lower);
        assert(high_other < lower) by (nonlinear_arith)
            requires other < 10 * lower, high_other == other / 10, lower > 0;
        let (digits_one, digits_other) = (decimal_digits(one, count), decimal_digits(other, count));
        let (front_one, front_other) = (decimal_digits(high_one, below), decimal_digits(high_other, below));
        lemma_digits_are_so_many(high_one, below);
        lemma_digits_are_so_many(high_other, below);
        lemma_a_power_of_ten_is_something(below);
        if high_one == high_other {
            assert(low_one < low_other);
            let at = below as int;
            assert(digits_one[at] == (b'0' + low_one) as u8);
            assert(digits_other[at] == (b'0' + low_other) as u8);
            assert(digits_one.take(at) =~= front_one);
            assert(digits_other.take(at) =~= front_other);
        } else {
            assert(high_one < high_other) by (nonlinear_arith)
                requires one < other, high_one == one / 10, high_other == other / 10, high_one != high_other;
            smaller_has_smaller_digits(high_one, high_other, below, lower);
            let at = choose|at: int| 0 <= at < front_one.len() && #[trigger] front_one[at] < front_other[at] && front_one.take(at) == front_other.take(at);
            assert(digits_one[at] == front_one[at]);
            assert(digits_other[at] == front_other[at]);
            assert(digits_one.take(at) =~= front_one.take(at));
            assert(digits_other.take(at) =~= front_other.take(at));
        }
    }
}

spec fn power_of_ten(count: nat) -> nat
    decreases count,
{
    if count == 0 { 1 } else { (10 * power_of_ten((count - 1) as nat)) as nat }
}

proof fn lemma_a_power_of_ten_is_something(count: nat)
    ensures
        power_of_ten(count) >= 1,
    decreases count,
{
    if count > 0 {
        lemma_a_power_of_ten_is_something((count - 1) as nat);
    }
}

proof fn lemma_digits_are_so_many(number: nat, count: nat)
    ensures
        decimal_digits(number, count).len() == count,
    decreases count,
{
    if count > 0 {
        lemma_digits_are_so_many(number / 10, (count - 1) as nat);
    }
}

/// Twenty digits hold any position.
proof fn every_position_fits()
    ensures
        power_of_ten(position_digits()) > u64::MAX,
{
    assert(power_of_ten(0) == 1);
    assert(power_of_ten(1) == 10);
    assert(power_of_ten(2) == 100);
    assert(power_of_ten(3) == 1000);
    assert(power_of_ten(4) == 10000);
    assert(power_of_ten(5) == 100000);
    assert(power_of_ten(6) == 1000000);
    assert(power_of_ten(7) == 10000000);
    assert(power_of_ten(8) == 100000000);
    assert(power_of_ten(9) == 1000000000);
    assert(power_of_ten(10) == 10000000000);
    assert(power_of_ten(11) == 100000000000);
    assert(power_of_ten(12) == 1000000000000);
    assert(power_of_ten(13) == 10000000000000);
    assert(power_of_ten(14) == 100000000000000);
    assert(power_of_ten(15) == 1000000000000000);
    assert(power_of_ten(16) == 10000000000000000);
    assert(power_of_ten(17) == 100000000000000000);
    assert(power_of_ten(18) == 1000000000000000000);
    assert(power_of_ten(19) == 10000000000000000000);
    assert(power_of_ten(20) == 100000000000000000000);
}

/// So a store lists a log's rows in the order of their positions, which is what makes reading a log back a fold in
/// that order (S-LOG-01).
pub proof fn keys_sort_as_positions(prefix: Seq<u8>, one: u64, other: u64)
    requires
        one < other,
    ensures
        sorts_before(key_at(prefix, one), key_at(prefix, other)),
{
    every_position_fits();
    smaller_has_smaller_digits(one as nat, other as nat, position_digits(), power_of_ten(position_digits()));
    let (digits_one, digits_other) = (decimal_digits(one as nat, position_digits()), decimal_digits(other as nat, position_digits()));
    let at = choose|at: int| 0 <= at < digits_one.len() && #[trigger] digits_one[at] < digits_other[at] && digits_one.take(at) == digits_other.take(at);
    let (key_one, key_other) = (key_at(prefix, one), key_at(prefix, other));
    let here = prefix.len() + at;
    assert(key_one[here] == digits_one[at]);
    assert(key_other[here] == digits_other[at]);
    assert(key_one.take(here) =~= prefix + digits_one.take(at));
    assert(key_other.take(here) =~= prefix + digits_other.take(at));
}
@*/

/// The key of the row at this position, under this prefix.
fn key_under(prefix: &[u8], position: u64) -> Vec<u8> /*@ named key @*/
/*@ ensures key@ == key_at(prefix@, position), @*/
{
    let mut from_the_end = Vec::new();
    let mut rest = position;
    let mut left = POSITION_DIGITS;
    /*@ proof { assert(decimal_digits(position as nat, position_digits()) =~= decimal_digits(position as nat, left as nat) + reversed(from_the_end@)); } @*/
    while left > 0
    /*@
        invariant
            left <= POSITION_DIGITS,
            POSITION_DIGITS == position_digits(),
            decimal_digits(position as nat, position_digits()) =~= decimal_digits(rest as nat, left as nat) + reversed(from_the_end@),
        decreases left,
    @*/
    {
        /*@ let ghost before = from_the_end@; @*/
        /*@ let ghost was = rest; @*/
        let digit = rest % DECIMAL_BASE;
        let byte = u8::try_from(digit).ok().unwrap_or(0).wrapping_add(b'0');
        /*@ proof { assert(digit < 10); assert(byte == (b'0' + digit) as u8); } @*/
        from_the_end.push(byte);
        rest /= DECIMAL_BASE;
        left = left.wrapping_sub(1);
        /*@
        proof {
            assert(from_the_end@.drop_last() =~= before);
            assert(reversed(from_the_end@) =~= seq![byte] + reversed(before));
            assert(decimal_digits(was as nat, (left + 1) as nat) == decimal_digits(rest as nat, left as nat).push(byte));
        }
        @*/
    }
    let mut key = Vec::new();
    for byte in /*@ it: @*/ prefix.iter()
    /*@ invariant key@ =~= prefix@.take(it.index@ as int), @*/
    {
        /*@ proof { assert(prefix@[it.index@ as int] == *byte); } @*/
        key.push(*byte);
    }
    /*@ proof { assert(key@ =~= prefix@); assert(decimal_digits(rest as nat, 0) =~= Seq::<u8>::empty()); } @*/
    let mut place = from_the_end.len();
    while place > 0
    /*@
        invariant
            place <= from_the_end@.len(),
            key@ =~= prefix@ + reversed(from_the_end@).take(from_the_end@.len() - place),
        decreases place,
    @*/
    {
        place = place.wrapping_sub(1);
        /*@ let ghost before = key@; @*/
        if let Some(byte) = from_the_end.get(place) {
            key.push(*byte);
            /*@
            proof {
                let done = (from_the_end@.len() - place - 1) as int;
                assert(reversed(from_the_end@)[done] == from_the_end@[place as int]);
                assert(reversed(from_the_end@).take(done + 1) =~= reversed(from_the_end@).take(done).push(*byte));
            }
            @*/
        }
    }
    /*@
    proof {
        assert(reversed(from_the_end@).take(from_the_end@.len() as int) =~= reversed(from_the_end@));
        assert(decimal_digits(position as nat, position_digits()) =~= reversed(from_the_end@));
    }
    @*/
    key
}

/*@
/// These, last first.
spec fn reversed(bytes: Seq<u8>) -> Seq<u8> {
    Seq::new(bytes.len(), |at: int| bytes[bytes.len() - 1 - at])
}
@*/

/*@ } @*/

/// The key of the commit row at this position of the actor's log.
pub fn log_key(position: u64) -> Vec<u8> {
    key_under(LOG_PREFIX, position)
}

/// Every commit row of this actor's log, in position order, as this transaction sees them.
pub(crate) fn commit_rows(txn: &mut impl Txn) -> Result<Vec<Row>, MachineError> {
    txn.list(LOG_PREFIX, b"", usize::MAX)
}

impl From<InputError> for MachineError {
    fn from(why: InputError) -> Self {
        Self(format!("{why:?}"))
    }
}

const fn malformed(reading: &'static str) -> InputError {
    InputError::Malformed { reading }
}

pub(crate) fn put_bytes(bytes: &[u8], out: &mut Vec<u8>) {
    bytes.to_vec().encode(out);
}

/// What a commit row starts with.
pub(crate) fn put_schema_version(out: &mut Vec<u8>) {
    put_bytes(LOG_SCHEMA_VERSION, out);
}

pub(crate) fn put_text(text: &str, out: &mut Vec<u8>) {
    put_bytes(text.as_bytes(), out);
}

pub(crate) fn put_count(count: usize, out: &mut Vec<u8>) {
    u64::try_from(count).unwrap_or(u64::MAX).encode(out);
}

/// A position of a log, if there is one to name.
pub(crate) fn put_position(position: Option<u64>, out: &mut Vec<u8>) {
    match position {
        Some(position) => {
            out.push(1);
            position.encode(out);
        }
        None => out.push(0),
    }
}

pub(crate) fn read_position(reader: &mut Reader<'_>) -> Result<Option<u64>, InputError> {
    if reader.present()? {
        Ok(Some(reader.number()?))
    } else {
        Ok(None)
    }
}

fn caller_kind_tag(kind: CallerKind) -> u8 {
    match kind {
        CallerKind::Person => b'p',
        CallerKind::AgentForPerson => b'g',
        CallerKind::App => b'a',
        CallerKind::Platform => b'f',
        CallerKind::Anonymous => b'n',
    }
}

/// Appends one value's form: a letter for its kind, then what it holds.
fn put_value(value: &Value, depth: DepthLeft, out: &mut Vec<u8>) -> Result<(), InputError> {
    let below = depth.deeper()?;
    match value {
        Value::Bool(held) => {
            out.extend([b'b', u8::from(*held)]);
        }
        Value::Int(number) => {
            out.push(b'i');
            put_bytes(&number.to_store_bytes(), out);
        }
        Value::Text(text) => {
            out.push(b't');
            put_text(text, out);
        }
        Value::Time(Time(number)) => {
            out.push(b'T');
            put_bytes(&number.to_store_bytes(), out);
        }
        Value::Milliseconds(number) => {
            out.push(b'm');
            put_bytes(&number.to_store_bytes(), out);
        }
        Value::Blob(blob) => {
            out.push(b'B');
            put_bytes(&blob.hash, out);
            blob.size.0.encode(out);
        }
        Value::Record(fields) => {
            out.push(b'r');
            put_count(fields.len(), out);
            for (name, field) in fields {
                put_text(name.as_str(), out);
                put_value(field, below.child(), out)?;
            }
        }
        Value::List(items) => {
            out.push(b'l');
            put_count(items.len(), out);
            for item in items {
                put_value(item, below.child(), out)?;
            }
        }
        Value::Set(items) => {
            out.push(b's');
            put_count(items.len(), out);
            for item in items {
                put_value(item, below.child(), out)?;
            }
        }
        Value::Map(entries) => {
            out.push(b'M');
            put_count(entries.len(), out);
            for (key, entry) in entries {
                put_value(key, below.child(), out)?;
                put_value(entry, below.child(), out)?;
            }
        }
        Value::Sum { variant, payload } => {
            out.push(b'S');
            put_text(variant.as_str(), out);
            match payload {
                Some(payload) => {
                    out.push(1);
                    put_value(payload, below.child(), out)?;
                }
                None => out.push(0),
            }
        }
        Value::Id { record, id } => {
            out.push(b'I');
            put_text(record.as_str(), out);
            put_text(id.as_str(), out);
        }
        Value::ForeignId { alias, id } => {
            out.push(b'F');
            put_text(alias.as_str(), out);
            put_text(id.as_str(), out);
        }
        Value::User(id) => {
            out.push(b'U');
            put_text(id.as_str(), out);
        }
        Value::Principal(principal) => match (principal.agent_kind(), principal.acting_for()) {
            // An agent of a kind has a letter of its own, so every other principal's form stays as it was.
            (Some(kind), Some(person)) => {
                out.push(b'A');
                put_text(principal.id().as_str(), out);
                put_text(person.as_str(), out);
                put_text(kind.as_str(), out);
            }
            (_, acting_for) => {
                out.push(b'P');
                out.push(caller_kind_tag(principal.kind()));
                put_text(principal.id().as_str(), out);
                match acting_for {
                    Some(person) => {
                        out.push(1);
                        put_text(person.as_str(), out);
                    }
                    None => out.push(0),
                }
            }
        },
    }
    Ok(())
}

/// A row or a request being read, front to back.
pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub(crate) const fn over(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    /// Refuses what is left over, so one row or request has one form.
    pub(crate) fn finished(&self) -> Result<(), InputError> {
        if self.at == self.bytes.len() {
            Ok(())
        } else {
            Err(malformed("the end of a stored form"))
        }
    }

    /// Reads what [`put_schema_version`] writes, and refuses any other version. The version is held only there:
    /// the row must start with what it writes, and the length that goes first keeps a longer version out.
    pub(crate) fn schema_version(&mut self) -> Result<(), InputError> {
        let mut ours = Vec::new();
        put_schema_version(&mut ours);
        if self.bytes.get(self.at..).is_some_and(|rest| rest.starts_with(&ours)) {
            self.at = self.at.saturating_add(ours.len());
            Ok(())
        } else {
            Err(malformed("a commit row's schema version"))
        }
    }

    fn take<T: Canonical>(&mut self) -> Result<T, InputError> {
        let (found, next) = T::decode(self.bytes, self.at)?;
        self.at = next;
        Ok(found)
    }

    pub(crate) fn byte(&mut self) -> Result<u8, InputError> {
        self.take()
    }

    pub(crate) fn number(&mut self) -> Result<u64, InputError> {
        self.take()
    }

    pub(crate) fn bytes(&mut self) -> Result<Vec<u8>, InputError> {
        self.take()
    }

    pub(crate) fn text(&mut self) -> Result<String, InputError> {
        String::from_utf8(self.take()?).map_err(|_| malformed("stored text"))
    }

    pub(crate) fn name(&mut self) -> Result<Name, InputError> {
        Name::parse(&self.text()?)
    }

    pub(crate) fn id(&mut self) -> Result<OpaqueId, InputError> {
        Ok(OpaqueId::new(self.text()?))
    }

    fn int(&mut self) -> Result<Int, InputError> {
        Int::from_store_bytes(&self.take::<Vec<u8>>()?)
    }

    pub(crate) fn present(&mut self) -> Result<bool, InputError> {
        match self.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(malformed("a stored yes or no")),
        }
    }

    fn caller_kind(&mut self) -> Result<CallerKind, InputError> {
        match self.byte()? {
            b'p' => Ok(CallerKind::Person),
            b'g' => Ok(CallerKind::AgentForPerson),
            b'a' => Ok(CallerKind::App),
            b'f' => Ok(CallerKind::Platform),
            b'n' => Ok(CallerKind::Anonymous),
            _ => Err(malformed("a stored caller kind")),
        }
    }

    /// Reads the form [`put_value`] writes.
    fn value(&mut self, depth: DepthLeft) -> Result<Value, InputError> {
        let below = depth.deeper()?;
        Ok(match self.byte()? {
            b'b' => Value::Bool(self.present()?),
            b'i' => Value::Int(self.int()?),
            b't' => Value::Text(self.text()?),
            b'T' => Value::Time(Time(self.int()?)),
            b'm' => Value::Milliseconds(self.int()?),
            b'B' => Value::Blob(Blob {
                hash: self.take()?,
                size: Bytes(self.number()?),
            }),
            b'r' => {
                let mut fields = BTreeMap::new();
                for _ in 0..self.number()? {
                    let name = self.name()?;
                    fields.insert(name, self.value(below.child())?);
                }
                Value::Record(fields)
            }
            b'l' => {
                let mut items = Vec::new();
                for _ in 0..self.number()? {
                    items.push(self.value(below.child())?);
                }
                Value::List(items)
            }
            b's' => {
                let mut items = BTreeSet::new();
                for _ in 0..self.number()? {
                    items.insert(self.value(below.child())?);
                }
                Value::Set(items)
            }
            b'M' => {
                let mut entries = BTreeMap::new();
                for _ in 0..self.number()? {
                    let key = self.value(below.child())?;
                    entries.insert(key, self.value(below.child())?);
                }
                Value::Map(entries)
            }
            b'S' => {
                let variant = self.name()?;
                let payload = if self.present()? {
                    Some(Box::new(self.value(below.child())?))
                } else {
                    None
                };
                Value::Sum { variant, payload }
            }
            b'I' => Value::Id {
                record: self.name()?,
                id: self.id()?,
            },
            b'F' => Value::ForeignId {
                alias: self.name()?,
                id: self.id()?,
            },
            b'U' => Value::User(self.id()?),
            b'P' => {
                let kind = self.caller_kind()?;
                let id = self.id()?;
                let acting_for = if self.present()? { Some(self.id()?) } else { None };
                Value::Principal(Principal::verified(kind, id, acting_for))
            }
            b'A' => {
                let id = self.id()?;
                let person = self.id()?;
                Value::Principal(Principal::verified_agent(id, person, Some(self.name()?)))
            }
            _ => return Err(malformed("a stored value's kind")),
        })
    }
}

/// One value's form, as a whole row's or a request's fields use it.
pub(crate) fn write_value(value: &Value, out: &mut Vec<u8>) -> Result<(), InputError> {
    put_value(value, DepthLeft::of(RECURSION), out)
}

/// The value at the reader, read from the top of the depth limit.
pub(crate) fn read_value(reader: &mut Reader<'_>) -> Result<Value, InputError> {
    reader.value(DepthLeft::of(RECURSION))
}

/// A value that may be missing: a yes or no, then the value.
pub(crate) fn write_optional(value: Option<&Value>, out: &mut Vec<u8>) -> Result<(), InputError> {
    match value {
        Some(value) => {
            out.push(1);
            write_value(value, out)
        }
        None => {
            out.push(0);
            Ok(())
        }
    }
}

/// Reads the form [`write_optional`] writes.
pub(crate) fn read_optional(reader: &mut Reader<'_>) -> Result<Option<Value>, InputError> {
    if reader.present()? {
        read_value(reader).map(Some)
    } else {
        Ok(None)
    }
}

/// One follow-on's form, as a commit keeps it: a letter for its kind, then what it holds. A map of names
/// to values goes as a record, and a follow-on's four outcome paths each as a name or none.
pub(crate) fn write_follow_on(follow_on: &Planned<Value>, out: &mut Vec<u8>) -> Result<(), InputError> {
    let fields = |input: &BTreeMap<Name, Value>, out: &mut Vec<u8>| write_value(&Value::Record(input.clone()), out);
    let paths = |paths: &OutcomePaths, out: &mut Vec<u8>| {
        for path in [&paths.applied, &paths.failed, &paths.unknown, &paths.refused] {
            match path {
                Some(name) => {
                    out.push(1);
                    put_text(name.as_str(), out);
                }
                None => out.push(0),
            }
        }
    };
    match follow_on {
        Planned::Intent { action, on, input } => {
            out.push(b'i');
            put_text(action.as_str(), out);
            match on {
                Some((record, id)) => {
                    out.push(1);
                    put_text(record.as_str(), out);
                    write_value(id, out)?;
                }
                None => out.push(0),
            }
            fields(input, out)?;
        }
        Planned::Message {
            action,
            to,
            input,
            paths: outcomes,
        } => {
            out.push(b'm');
            put_text(action.as_str(), out);
            write_value(to, out)?;
            fields(input, out)?;
            paths(outcomes, out);
        }
        Planned::ToOtherApp {
            alias,
            action,
            foreign_id,
            input,
            paths: outcomes,
        } => {
            out.push(b'o');
            put_text(alias.as_str(), out);
            put_text(action.as_str(), out);
            write_optional(foreign_id.as_ref(), out)?;
            fields(input, out)?;
            paths(outcomes, out);
        }
        Planned::ArmTimer { timer, at, input } => {
            out.push(b'a');
            put_text(timer.as_str(), out);
            write_value(at, out)?;
            fields(input, out)?;
        }
        Planned::CancelTimer { timer } => {
            out.push(b'c');
            put_text(timer.as_str(), out);
        }
        Planned::OutsideCall {
            destination,
            request,
            paths: outcomes,
        } => {
            out.push(b'x');
            put_text(destination.as_str(), out);
            write_value(request, out)?;
            paths(outcomes, out);
        }
        Planned::ModuleCall {
            module,
            input,
            paths: outcomes,
        } => {
            out.push(b'f');
            put_text(module.as_str(), out);
            write_value(input, out)?;
            paths(outcomes, out);
        }
        Planned::Grant {
            gives,
            holder,
            what,
            scope,
            expiry,
            budget,
            paths: outcomes,
        } => {
            out.extend([b'g', u8::from(*gives)]);
            write_value(holder, out)?;
            match what {
                Grantable::Group(GroupRef(group)) => {
                    out.push(b'g');
                    put_text(group.as_str(), out);
                }
                Grantable::Role(RoleRef(role)) => {
                    out.push(b'r');
                    put_text(role.as_str(), out);
                }
                Grantable::ConsequenceClass(class) => {
                    out.push(b'c');
                    put_text(class.as_str(), out);
                }
                Grantable::KeyUse { module, destination } => {
                    out.push(b'k');
                    put_text(module.as_str(), out);
                    put_text(destination.as_str(), out);
                }
                Grantable::Ownership => out.push(b'o'),
                Grantable::Approver => out.push(b'a'),
            }
            write_optional(scope.as_ref(), out)?;
            write_optional(expiry.as_ref(), out)?;
            write_optional(budget.as_ref(), out)?;
            paths(outcomes, out);
        }
    }
    Ok(())
}

/// Reads the form [`write_follow_on`] writes.
pub(crate) fn read_follow_on(reader: &mut Reader<'_>) -> Result<Planned<Value>, InputError> {
    let fields = |reader: &mut Reader<'_>| {
        let Value::Record(fields) = read_value(reader)? else {
            return Err(malformed("a follow-on's input"));
        };
        Ok(fields)
    };
    let paths = |reader: &mut Reader<'_>| {
        let mut path = || -> Result<Option<Name>, InputError> {
            if reader.present()? {
                reader.name().map(Some)
            } else {
                Ok(None)
            }
        };
        Ok::<_, InputError>(OutcomePaths {
            applied: path()?,
            failed: path()?,
            unknown: path()?,
            refused: path()?,
        })
    };
    Ok(match reader.byte()? {
        b'i' => Planned::Intent {
            action: reader.name()?,
            on: if reader.present()? {
                Some((reader.name()?, read_value(reader)?))
            } else {
                None
            },
            input: fields(reader)?,
        },
        b'm' => Planned::Message {
            action: reader.name()?,
            to: read_value(reader)?,
            input: fields(reader)?,
            paths: paths(reader)?,
        },
        b'o' => Planned::ToOtherApp {
            alias: reader.name()?,
            action: reader.name()?,
            foreign_id: read_optional(reader)?,
            input: fields(reader)?,
            paths: paths(reader)?,
        },
        b'a' => Planned::ArmTimer {
            timer: reader.name()?,
            at: read_value(reader)?,
            input: fields(reader)?,
        },
        b'c' => Planned::CancelTimer { timer: reader.name()? },
        b'x' => Planned::OutsideCall {
            destination: reader.name()?,
            request: read_value(reader)?,
            paths: paths(reader)?,
        },
        b'f' => Planned::ModuleCall {
            module: reader.name()?,
            input: read_value(reader)?,
            paths: paths(reader)?,
        },
        b'g' => Planned::Grant {
            gives: reader.present()?,
            holder: read_value(reader)?,
            what: match reader.byte()? {
                b'g' => Grantable::Group(GroupRef(reader.name()?)),
                b'r' => Grantable::Role(RoleRef(reader.name()?)),
                b'c' => Grantable::ConsequenceClass(reader.name()?),
                b'k' => Grantable::KeyUse {
                    module: reader.name()?,
                    destination: reader.name()?,
                },
                b'o' => Grantable::Ownership,
                b'a' => Grantable::Approver,
                _ => return Err(malformed("what a grant gives")),
            },
            scope: read_optional(reader)?,
            expiry: read_optional(reader)?,
            budget: read_optional(reader)?,
            paths: paths(reader)?,
        },
        _ => return Err(malformed("a follow-on's kind")),
    })
}
