//! An actor's log as rows (S-LOG-01): one row per commit, at its position, under one prefix. A value in a row
//! or a request is in the IR's one encoding, written by its own encoder and read back by its own decoder
//! (S-IR-03, S-IR-05), so what the store holds has no second form. What only the kernel keeps around those
//! values, a commit's kinds and tags, is built from the IR's bytes and numbers.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::encoding::{Canonical, read_back, write_u64};
use temper_ir::errors::InputError;
use temper_ir::kinds::action::{ModulePaths, OutcomePaths};
use temper_ir::kinds::policy::{Grantable, GroupRef, RoleRef};
use temper_ir::limits::{
    Amount, CHECKPOINT_AFTER_COMMITS, CHECKPOINT_ROOM, COMPACT_WATERMARK, Caps, DepthLeft, FORM_DEPTH,
    INDEX_CHECKPOINT_AFTER, POSITION_DIGITS,
};
use temper_ir::values::{Name, OpaqueId, Text, Value};
use temper_step::Planned;

use crate::{MachineError, Row, Txn};

/// The version of the log's one schema (S-LOG-04), the first thing in every commit row. A build writes this one
/// alone. Every actor's log holds this form, a kernel-run actor's and a platform log's too, and what else a change
/// needs goes in it.
pub const LOG_SCHEMA_VERSION: &[u8] = b"7";

/// A build reads its own version and the two before it, each through that version's own reader and never as its own,
/// so a node upgraded in place reads the logs the releases before wrote (S-EVOLVE-04), as the IR's window is ruled
/// (focus, a Forum post). A row of any other version is refused by its number. Version 6's row is version
/// 7's without its cause's standing, and version 5's is version 6's without the record its move was on.
pub const LOG_SCHEMA_BEFORE: &[u8] = b"6";

/// The version two before this build's, the oldest it reads ([`LOG_SCHEMA_BEFORE`]).
pub const LOG_SCHEMA_TWO_BEFORE: &[u8] = b"5";

/// Which of the versions a build reads a row was written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SchemaRead {
    /// [`LOG_SCHEMA_VERSION`], this build's.
    Ours,
    /// [`LOG_SCHEMA_BEFORE`].
    OneBefore,
    /// [`LOG_SCHEMA_TWO_BEFORE`].
    TwoBefore,
}

/// Every commit row's key starts with this, and sorts by position after it. It is not `log/`, since
/// the pinned runtime's replay, which the simulator reads a stored file with, takes a row under `log/`
/// for its own test actor's.
pub const LOG_PREFIX: &[u8] = b"commit/";

/// Every row of the dedup index starts with this: its rows are the log's, each holding its commit's entry.
pub const DEDUP_PREFIX: &[u8] = LOG_PREFIX;

/*@ verus! { @*/

/// Ten, for decimal digits, said in what a digit is, since it is no limit.
fn decimal_base() -> u64 /*@ named base @*/
/*@ ensures base == 10, @*/
{
    u64::from(b'9'.wrapping_sub(b'0')).wrapping_add(1)
}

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

/// One list of bytes comes before another of its length, as a store lists its keys: at the first byte they differ.
pub open spec fn sorts_before(one: Seq<u8>, other: Seq<u8>) -> bool {
    &&& one.len() == other.len()
    &&& exists|at: int| 0 <= at < one.len() && #[trigger] one[at] < other[at] && one.take(at) == other.take(at)
}

/// The key of the commit row at this position, under this prefix, in this many digits, as a proof reads it.
pub closed spec fn key_at(prefix: Seq<u8>, digits: nat, position: u64) -> Seq<u8> {
    prefix + decimal_digits(position as nat, digits)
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

pub open spec fn power_of_ten(count: nat) -> nat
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

/// Twenty digits hold any position, which is what `POSITION_DIGITS` says.
pub proof fn every_position_fits()
    ensures
        power_of_ten(20) > u64::MAX,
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
pub proof fn keys_sort_as_positions(prefix: Seq<u8>, digits: nat, one: u64, other: u64)
    requires
        one < other,
        power_of_ten(digits) > u64::MAX,
    ensures
        sorts_before(key_at(prefix, digits, one), key_at(prefix, digits, other)),
{
    smaller_has_smaller_digits(one as nat, other as nat, digits, power_of_ten(digits));
    let (digits_one, digits_other) = (decimal_digits(one as nat, digits), decimal_digits(other as nat, digits));
    let at = choose|at: int| 0 <= at < digits_one.len() && #[trigger] digits_one[at] < digits_other[at] && digits_one.take(at) == digits_other.take(at);
    let (key_one, key_other) = (key_at(prefix, digits, one), key_at(prefix, digits, other));
    let here = prefix.len() + at;
    assert(key_one[here] == digits_one[at]);
    assert(key_other[here] == digits_other[at]);
    assert(key_one.take(here) =~= prefix + digits_one.take(at));
    assert(key_other.take(here) =~= prefix + digits_other.take(at));
}
@*/

/// The key of the row at this position, under this prefix.
pub(crate) fn key_under(prefix: &[u8], position: u64, digits: u64) -> Vec<u8> /*@ named key @*/
/*@ ensures key@ == key_at(prefix@, digits as nat, position), @*/
{
    let mut from_the_end = Vec::new();
    let mut rest = position;
    let mut left = digits;
    let base = decimal_base();
    /*@ proof { assert(decimal_digits(position as nat, digits as nat) =~= decimal_digits(position as nat, left as nat) + reversed(from_the_end@)); } @*/
    while left > 0
    /*@
        invariant
            left <= digits,
            base == 10,
            decimal_digits(position as nat, digits as nat) =~= decimal_digits(rest as nat, left as nat) + reversed(from_the_end@),
        decreases left,
    @*/
    {
        /*@ let ghost before = from_the_end@; @*/
        /*@ let ghost was = rest; @*/
        let digit = rest.checked_rem(base).unwrap_or(0);
        let byte = u8::try_from(digit).ok().unwrap_or(0).wrapping_add(b'0');
        /*@ proof { assert(digit < 10); assert(byte == (b'0' + digit) as u8); } @*/
        from_the_end.push(byte);
        rest = rest.checked_div(base).unwrap_or(0);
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
        assert(decimal_digits(position as nat, digits as nat) =~= reversed(from_the_end@));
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

/// What an actor's log holds since its latest checkpoint, the two measures its next checkpoint is due by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SinceCheckpoint {
    /// The entries the commits after the checkpoint wrote, each costing a start's fold as one of the checkpoint's does.
    pub(crate) entries: u64,
    /// Those commits' rows, in bytes, which is what the runtime's cap on an actor's database counts.
    pub(crate) bytes: u64,
    /// Those commits, each of which every move folds again (`CHECKPOINT_AFTER_COMMITS`).
    pub(crate) commits: u64,
}

/// Whether an actor's next commit is to be a checkpoint (S-LOG-10, S-READ-04): none has been written, or the commits
/// since the latest wrote `INDEX_CHECKPOINT_AFTER` times what a checkpoint holds, counted either way: its entries
/// (`holds`), which bounds what a start folds, or the latest checkpoint row's bytes (`checkpoint_bytes`), which bounds
/// the database. Entries alone let the bytes run away when the records that move are the largest: on 27 November an
/// index's 13.4 MB checkpoint was followed by 240 MB of copies of 120-300 KiB records before 10 times its entries were
/// written, and its database reached the cap (`ACTOR_DATABASE`). Each checkpoint takes out the log before it, so the
/// log holds at most about 1 + 10 checkpoints and its last commit, by both measures. Below
/// `CHECKPOINT_ROOM` it is due too once `CHECKPOINT_AFTER_COMMITS` commits follow the latest, since every move folds
/// them all, and a large checkpoint's ten times otherwise lets a busy actor's moves slow past its callers.
///
/// It is due as well once the latest checkpoint and the commits after it reach `CHECKPOINT_ROOM`, half of
/// `ACTOR_DATABASE`, while the latest checkpoint itself is below `CHECKPOINT_ROOM`: a checkpoint larger than a 1 + 10th
/// of the cap would otherwise let its log fill the database before ten times it were written. Once a checkpoint itself
/// reaches `CHECKPOINT_ROOM`, firing on every subsequent commit with `since == 0` would rewrite the entire checkpoint on
/// every feed; instead, deltas accumulate until `since` is non-empty and either the 10x ratio, `COMPACT_WATERMARK`
/// (`7/8` of `ACTOR_DATABASE`), or shrink-compaction (live logical state dropped below half of `checkpoint_bytes` or
/// half of `CHECKPOINT_ROOM`) is reached, at which point the checkpoint compacts in place inside one transaction.
/// `caps` is the profile its node runs under.
/// When `checkpoint_bytes >= room`, `shrink_live` carries `(estimated_live_bytes, has_strippable)` from the index
/// view: if `estimated_live_bytes * 2 < checkpoint_bytes` and either `has_strippable` is true (a pre-TOAST checkpoint
/// with fields ready to strip on Feed #1) or deltas have arrived since the checkpoint (`since > 0`), triggers an
/// immediate in-place shrink-compaction without looping once strippable fields are gone.
pub(crate) fn checkpoint_due(
    caps: Caps,
    latest: Option<u64>,
    holds: u64,
    checkpoint_bytes: u64,
    since: SinceCheckpoint,
    shrink_live: Option<(u64, bool)>,
) -> bool {
    if latest.is_none() {
        return true;
    }
    let after = INDEX_CHECKPOINT_AFTER.value().get();
    let room = CHECKPOINT_ROOM.under(caps).value().0;
    if checkpoint_bytes < room {
        return since.commits >= CHECKPOINT_AFTER_COMMITS.value().get()
            || since.entries >= holds.saturating_mul(after)
            || since.bytes >= checkpoint_bytes.saturating_mul(after)
            || checkpoint_bytes.saturating_add(since.bytes) >= room;
    }
    let has_deltas = since.entries > 0 || since.bytes > 0;
    if let Some((live, has_strippable)) = shrink_live
        && (has_strippable || has_deltas)
        && live.saturating_add(live) < checkpoint_bytes
    {
        return true;
    }
    if !has_deltas {
        return false;
    }
    let watermark = COMPACT_WATERMARK.under(caps).value().0;
    since.entries >= holds.saturating_mul(after)
        || since.bytes >= checkpoint_bytes.saturating_mul(after)
        || checkpoint_bytes.saturating_add(since.bytes) >= watermark
}

/// The key of the commit row at this position of the actor's log.
pub fn log_key(position: u64) -> Vec<u8> {
    key_under(LOG_PREFIX, position, POSITION_DIGITS.value().0)
}

/// Every commit row of this actor's log, in position order, as this transaction sees them.
pub(crate) fn commit_rows(txn: &mut impl Txn) -> Result<Vec<Row>, MachineError> {
    txn.list(LOG_PREFIX, b"", usize::MAX)
}

/// The commit row at this position of this actor's log, if the log holds it. It reads the log from that position, as the
/// log's other reads do, so what it reads is what the log writes (S-EVOLVE-14), and it takes the row only if it is that
/// position's.
pub(crate) fn commit_row_at(position: u64, txn: &mut impl Txn) -> Result<Option<Vec<u8>>, MachineError> {
    let at = log_key(position);
    let first = txn.list(LOG_PREFIX, &at, 1)?.into_iter().next();
    Ok(first.and_then(|(key, row)| (key == at).then_some(row)))
}

/// The commit rows of this actor's log from this position to its end, in position order.
pub(crate) fn commit_rows_from(position: u64, txn: &mut impl Txn) -> Result<Vec<Row>, MachineError> {
    txn.list(LOG_PREFIX, &log_key(position), usize::MAX)
}

impl From<InputError> for MachineError {
    fn from(why: InputError) -> Self {
        Self(format!("{why:?}"))
    }
}

pub(crate) const fn malformed(reading: &'static str) -> InputError {
    InputError::Malformed { reading }
}

/// Appends a value's one form, by its own encoder, or refuses what does not read back as a value.
pub(crate) fn write<T: Canonical>(value: &T, out: &mut Vec<u8>) -> Result<(), InputError> {
    let from = out.len();
    value.encode(out, DepthLeft::of(FORM_DEPTH))?;
    read_back::<T>(out, from, DepthLeft::of(FORM_DEPTH))
}

pub(crate) fn put_bytes(bytes: &[u8], out: &mut Vec<u8>) -> Result<(), InputError> {
    write(&bytes.to_vec(), out)
}

/// What goes into a digest, framed by its count so that two parts can't read as one. A digest is never read back.
pub(crate) fn feed(bytes: &[u8], fed: &mut Vec<u8>) {
    write_u64(u64::try_from(bytes.len()).unwrap_or(u64::MAX), fed);
    fed.extend_from_slice(bytes);
}

/// What a commit row starts with.
pub(crate) fn put_schema_version(out: &mut Vec<u8>) -> Result<(), InputError> {
    put_bytes(LOG_SCHEMA_VERSION, out)
}

pub(crate) fn put_text(text: &str, out: &mut Vec<u8>) -> Result<(), InputError> {
    write(&Text::new(text), out)
}

pub(crate) fn put_count(count: usize, out: &mut Vec<u8>) {
    write_u64(u64::try_from(count).unwrap_or(u64::MAX), out);
}

/// A list: its count, which is the number of items, then each item put.
pub(crate) fn put_list<I: IntoIterator<IntoIter: ExactSizeIterator>, E>(
    items: I,
    out: &mut Vec<u8>,
    mut put: impl FnMut(I::Item, &mut Vec<u8>) -> Result<(), E>,
) -> Result<(), E> {
    let mut items = items.into_iter();
    put_count(items.len(), out);
    items.try_for_each(|item| put(item, out))
}

/// A position of a log, if there is one to name, or any other number a row may hold or not: an effect's time to retry.
pub(crate) fn put_position(position: Option<u64>, out: &mut Vec<u8>) {
    match position {
        Some(position) => {
            out.push(1);
            write_u64(position, out);
        }
        None => out.push(0),
    }
}

pub(crate) fn read_position(reader: &mut Reader<'_>) -> Result<Option<u64>, InputError> {
    reader.optional(Reader::number)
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

    /// Where the next byte it reads is in its input.
    pub(crate) const fn at(&self) -> usize {
        self.at
    }

    /// Whether the reader has consumed every byte of its input.
    pub(crate) const fn at_end(&self) -> bool {
        self.at == self.bytes.len()
    }

    /// Refuses what is left over, so one row or request has one form.
    pub(crate) fn finished(&self) -> Result<(), InputError> {
        if self.at == self.bytes.len() {
            Ok(())
        } else {
            Err(malformed("the end of a stored form"))
        }
    }

    /// Reads what [`put_schema_version`] writes, or one of the two versions before it, and says which; any other
    /// version is refused. The row must start with one of those three as they are written, and the length that goes
    /// first keeps a longer version out.
    pub(crate) fn schema_version(&mut self) -> Result<SchemaRead, InputError> {
        let rest = self.bytes.get(self.at..).unwrap_or_default();
        for (version, read) in [
            (LOG_SCHEMA_VERSION, SchemaRead::Ours),
            (LOG_SCHEMA_BEFORE, SchemaRead::OneBefore),
            (LOG_SCHEMA_TWO_BEFORE, SchemaRead::TwoBefore),
        ] {
            let mut written = Vec::new();
            put_bytes(version, &mut written)?;
            if rest.starts_with(&written) {
                self.at = self.at.saturating_add(written.len());
                return Ok(read);
            }
        }
        Err(malformed("a commit row's schema version"))
    }

    /// The value whose form comes next, by its own decoder, or the refusal of any other bytes.
    pub(crate) fn read<T: Canonical>(&mut self) -> Result<T, InputError> {
        let (found, next) = T::decode(self.bytes, self.at, DepthLeft::of(FORM_DEPTH))?;
        self.at = next;
        Ok(found)
    }

    pub(crate) fn byte(&mut self) -> Result<u8, InputError> {
        self.read()
    }

    /// The kind byte a form opens with, or the refusal of any other, as `reading` names the form.
    pub(crate) fn kind(&mut self, kind: u8, reading: &'static str) -> Result<(), InputError> {
        if self.byte()? != kind {
            return Err(malformed(reading));
        }
        Ok(())
    }

    pub(crate) fn number(&mut self) -> Result<u64, InputError> {
        self.read()
    }

    pub(crate) fn bytes(&mut self) -> Result<Vec<u8>, InputError> {
        self.read()
    }

    pub(crate) fn text(&mut self) -> Result<String, InputError> {
        Ok(String::from(self.read::<Text>()?.as_str()))
    }

    pub(crate) fn name(&mut self) -> Result<Name, InputError> {
        self.read()
    }

    pub(crate) fn id(&mut self) -> Result<OpaqueId, InputError> {
        self.read()
    }

    pub(crate) fn present(&mut self) -> Result<bool, InputError> {
        match self.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(malformed("a stored yes or no")),
        }
    }

    /// A thing that may be missing, as [`put_option`] writes it: a yes or no, then the thing, read by `read`.
    pub(crate) fn optional<T>(
        &mut self,
        read: impl FnOnce(&mut Self) -> Result<T, InputError>,
    ) -> Result<Option<T>, InputError> {
        if self.present()? {
            read(self).map(Some)
        } else {
            Ok(None)
        }
    }

    /// A list, as [`put_count`] and its items write it: a count, then each item, read by `read`.
    pub(crate) fn many<T>(
        &mut self,
        mut read: impl FnMut(&mut Self) -> Result<T, InputError>,
    ) -> Result<Vec<T>, InputError> {
        (0..self.number()?).map(|_| read(self)).collect()
    }
}

/// One value's form, as a whole row's or a request's fields use it.
pub(crate) fn write_value(value: &Value, out: &mut Vec<u8>) -> Result<(), InputError> {
    write(value, out)
}

/// The value at the reader, read from the top of the depth limit.
pub(crate) fn read_value(reader: &mut Reader<'_>) -> Result<Value, InputError> {
    reader.read()
}

/// A thing that may be missing: a yes or no, then the thing, put by `put`.
pub(crate) fn put_option<T, E>(
    value: Option<T>,
    out: &mut Vec<u8>,
    put: impl FnOnce(T, &mut Vec<u8>) -> Result<(), E>,
) -> Result<(), E> {
    match value {
        Some(value) => {
            out.push(1);
            put(value, out)
        }
        None => {
            out.push(0);
            Ok(())
        }
    }
}

/// A value that may be missing: a yes or no, then the value.
pub(crate) fn write_optional(value: Option<&Value>, out: &mut Vec<u8>) -> Result<(), InputError> {
    put_option(value, out, write_value)
}

/// Reads the form [`write_optional`] writes.
pub(crate) fn read_optional(reader: &mut Reader<'_>) -> Result<Option<Value>, InputError> {
    reader.optional(read_value)
}

/// What a grant gives, as a follow-on and a control request write it.
pub(crate) fn write_grantable(what: &Grantable, out: &mut Vec<u8>) -> Result<(), InputError> {
    match what {
        Grantable::Group(GroupRef(group)) => {
            out.push(b'g');
            write(group, out)?;
        }
        Grantable::Role(RoleRef(role)) => {
            out.push(b'r');
            write(role, out)?;
        }
        Grantable::ConsequenceClass(class) => {
            out.push(b'c');
            write(class, out)?;
        }
        Grantable::KeyUse { module, destination } => {
            out.push(b'k');
            write(module, out)?;
            write(destination, out)?;
        }
        Grantable::Ownership => out.push(b'o'),
        Grantable::Approver => out.push(b'a'),
    }
    Ok(())
}

/// Reads the form [`write_grantable`] writes.
pub(crate) fn read_grantable(reader: &mut Reader<'_>) -> Result<Grantable, InputError> {
    Ok(match reader.byte()? {
        b'g' => Grantable::Group(GroupRef(reader.name()?)),
        b'r' => Grantable::Role(RoleRef(reader.name()?)),
        b'c' => Grantable::ConsequenceClass(reader.name()?),
        b'k' => Grantable::KeyUse {
            module: reader.name()?,
            destination: reader.name()?,
        },
        b'o' => Grantable::Ownership,
        b'a' => Grantable::Approver,
        _ => {
            return Err(InputError::Malformed {
                reading: "what a grant gives",
            });
        }
    })
}

/// One follow-on's form, as a commit keeps it: a letter for its kind, then what it holds. A map of names
/// to values goes as a record, and a follow-on's four outcome paths each as a name or none, but a module call's, each
/// an ordered list of candidate names (S-MODULE-06): a count, then each name.
pub(crate) fn write_follow_on(follow_on: &Planned<Value>, out: &mut Vec<u8>) -> Result<(), InputError> {
    let fields =
        |input: &BTreeMap<Name, Value>, out: &mut Vec<u8>| write_value(&Value::Record(input.clone().into()), out);
    let paths = |paths: &OutcomePaths, out: &mut Vec<u8>| -> Result<(), InputError> {
        for path in [&paths.applied, &paths.failed, &paths.unknown, &paths.refused] {
            put_option(path.as_ref(), out, write)?;
        }
        Ok(())
    };
    match follow_on {
        Planned::Intent { action, on, input } => {
            out.push(b'i');
            write(action, out)?;
            put_option(on.as_ref(), out, |(record, id), out| {
                write(record, out)?;
                write_value(id, out)
            })?;
            fields(input, out)?;
        }
        Planned::Message {
            action,
            to,
            input,
            paths: outcomes,
        } => {
            out.push(b'm');
            write(action, out)?;
            write_value(to, out)?;
            fields(input, out)?;
            paths(outcomes, out)?;
        }
        Planned::ToOtherApp {
            alias,
            action,
            foreign_id,
            input,
            paths: outcomes,
        } => {
            out.push(b'o');
            write(alias, out)?;
            write(action, out)?;
            write_optional(foreign_id.as_ref(), out)?;
            fields(input, out)?;
            paths(outcomes, out)?;
        }
        Planned::ArmTimer { timer, at, input } => {
            out.push(b'a');
            write(timer, out)?;
            write_value(at, out)?;
            fields(input, out)?;
        }
        Planned::CancelTimer { timer } => {
            out.push(b'c');
            write(timer, out)?;
        }
        Planned::OutsideCall {
            destination,
            request,
            paths: outcomes,
        } => {
            out.push(b'x');
            write(destination, out)?;
            write_value(request, out)?;
            paths(outcomes, out)?;
        }
        Planned::ModuleCall {
            module,
            input,
            paths: outcomes,
        } => {
            out.push(b'f');
            write(module, out)?;
            write_value(input, out)?;
            for candidates in [
                &outcomes.applied,
                &outcomes.failed,
                &outcomes.unknown,
                &outcomes.refused,
            ] {
                put_list(candidates, out, write)?;
            }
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
            write_grantable(what, out)?;
            write_optional(scope.as_ref(), out)?;
            write_optional(expiry.as_ref(), out)?;
            write_optional(budget.as_ref(), out)?;
            paths(outcomes, out)?;
        }
        Planned::GiveUp { to, slot } => {
            out.push(b'u');
            write_value(to, out)?;
            put_bytes(slot, out)?;
        }
        Planned::Make {
            action,
            to,
            input,
            paths: outcomes,
            if_missing,
        } => {
            out.extend([b'k', u8::from(*if_missing)]);
            write(action, out)?;
            write_value(to, out)?;
            fields(input, out)?;
            paths(outcomes, out)?;
        }
        // A make that left its id to the kernel goes to the id its stored key mints, of the type stored here, so no id
        // is written and the type is (decisions 174 and 191 (p), S-COMMIT-05).
        Planned::MakeMinted {
            record,
            action,
            input,
            paths: outcomes,
            if_missing,
        } => {
            out.extend([b'n', u8::from(*if_missing)]);
            write(record, out)?;
            write(action, out)?;
            fields(input, out)?;
            paths(outcomes, out)?;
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
        Ok(fields.into_entries().into_iter().collect())
    };
    let paths = |reader: &mut Reader<'_>| {
        let mut path = || reader.optional(Reader::name);
        Ok::<_, InputError>(OutcomePaths {
            applied: path()?,
            failed: path()?,
            unknown: path()?,
            refused: path()?,
        })
    };
    let module_paths = |reader: &mut Reader<'_>| {
        let mut candidates = || -> Result<Vec<Name>, InputError> {
            let named = reader.many(Reader::name)?;
            Ok(named)
        };
        Ok::<_, InputError>(ModulePaths {
            applied: candidates()?,
            failed: candidates()?,
            unknown: candidates()?,
            refused: candidates()?,
        })
    };
    Ok(match reader.byte()? {
        b'i' => Planned::Intent {
            action: reader.name()?,
            on: reader.optional(|reader| Ok((reader.name()?, read_value(reader)?)))?,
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
            paths: module_paths(reader)?,
        },
        b'g' => Planned::Grant {
            gives: reader.present()?,
            holder: read_value(reader)?,
            what: read_grantable(reader)?,
            scope: read_optional(reader)?,
            expiry: read_optional(reader)?,
            budget: read_optional(reader)?,
            paths: paths(reader)?,
        },
        b'u' => Planned::GiveUp {
            to: read_value(reader)?,
            slot: reader.bytes()?,
        },
        b'k' => Planned::Make {
            if_missing: reader.present()?,
            action: reader.name()?,
            to: read_value(reader)?,
            input: fields(reader)?,
            paths: paths(reader)?,
        },
        b'n' => Planned::MakeMinted {
            if_missing: reader.present()?,
            record: reader.name()?,
            action: reader.name()?,
            input: fields(reader)?,
            paths: paths(reader)?,
        },
        _ => return Err(malformed("a follow-on's kind")),
    })
}
