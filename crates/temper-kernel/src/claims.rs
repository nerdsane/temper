//! Unique keys (S-COMMIT-04): the kernel-run registry actor that keeps each value of a declared unique key to one
//! record, and the node-local task that runs a move that needs claims.
//!
//! A handler never waits for a claim's answer. A task asks the actor, which refuses or names the claims the move
//! needs with its epoch and position, writing nothing ([`RefusedFor::NeedsClaims`]). It asks each holder actor
//! ([`ClaimRequest`], [`ClaimAnswer`]), and it asks the actor to commit with the grants ([`GrantedMove`]). That
//! reply answers the caller, and if the position moved, the step runs again as a new attempt. [`ClaimedMove`] is
//! that task as a pure step: a shell moves its bytes, and nothing here touches a node.
//!
//! A claim that has waited [`CLAIM_CHECK_AFTER`] is put to its claiming actor by its holder actor ([`ClaimCheck`],
//! the model's `AskCheck`). That actor rules on it in its own log: bound if a record carries it, or else one
//! abandon commit, after which none may, since the abandon moves the position every claim's id names. Only that
//! ruling ([`ClaimRuling`]) settles the claim, so a late commit never meets a released value (U-3, U-4). The clock
//! decides only when a claim is asked about, and never what it comes to.
//!
//! All of it rides in commit records ([`ClaimFact`]), and this file writes no row: the machine in `commit.rs` folds
//! the facts and appends each commit by its one line.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::encoding::write_u64;
use temper_ir::errors::InputError;
use temper_ir::hash::sha256;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{AlternateId, Record};
use temper_ir::limits::{CLAIM_CHECK_AFTER, MOVE_ATTEMPTS};
use temper_ir::values::{Name, OpaqueId, Value};
use temper_step::Planned;

use crate::MachineError;
use crate::commit::{
    AskedOfASet, ClaimId, CommitKey, CommitRecord, Conditional, MoveReply, MoveRequest, NeededClaim, RefusedFor, Slot,
    WrittenRecord,
};
use crate::log::{Reader, feed, put_bytes, put_list, put_text, write, write_value};
use crate::read::StoredRecord;

/// The bare name of the registry actor its app, record type and key name. The app is what the name sits under, and
/// no value is in it, since a value may be personal.
pub fn registry_actor(record: &Name, key: &Name) -> String {
    format!("registry-{}-{}", record.as_str(), key.as_str())
}

/// Whether an id names one of this app's registry actors, which are the kernel's and hold no record.
pub(crate) fn names_a_registry(app: &App, id: &OpaqueId) -> bool {
    let is_it = |record: &Record| {
        let mut keys = record.alternate_ids.iter();
        keys.any(|key| registry_actor(&record.name, &key.name) == id.as_str())
    };
    app.records.iter().any(is_it)
}

/// What a claim's id is a digest of.
#[derive(Clone, Copy, Debug)]
pub struct ClaimParts<'a> {
    pub claiming: &'a str,
    pub key: &'a str,
    pub holder: &'a str,
    pub slot: &'a Slot,
    pub epoch: u64,
    pub position: u64,
}

/// A claim's id: a digest of the claiming actor, the key, the holder actor, the slot, the epoch and the position, so
/// a resend is the same claim, a new attempt is a new one, and a grant for one slot is never taken for a move on
/// another.
pub fn claim_id(parts: ClaimParts<'_>) -> ClaimId {
    let mut fed = Vec::new();
    feed(parts.claiming.as_bytes(), &mut fed);
    feed(parts.key.as_bytes(), &mut fed);
    feed(parts.holder.as_bytes(), &mut fed);
    feed(&parts.slot.0, &mut fed);
    write_u64(parts.epoch, &mut fed);
    write_u64(parts.position, &mut fed);
    ClaimId::of_digest(sha256(&fed).hex())
}

/// The key of one kernel commit about one claim: what makes it (`b'c'`, `b'a'`, `b'b'` or `b'r'`, the model's
/// `ck`, `digest(ck)`, `digest(ck, bind)` and `digest(ck, release)`), and the claim. A kernel move's digest starts
/// with its own form's kind, and this kind is not it, so the two never meet.
pub(crate) fn claim_commit_key(making: u8, claim: &ClaimId) -> CommitKey {
    let mut fed = alloc::vec![b'u', making];
    feed(claim.as_str().as_bytes(), &mut fed);
    CommitKey::Kernel(sha256(&fed).0.to_vec())
}

const fn caller_kind_tag(kind: CallerKind) -> u8 {
    match kind {
        CallerKind::Person => b'p',
        CallerKind::AgentForPerson => b'a',
        CallerKind::App => b'A',
        CallerKind::Platform => b'P',
        CallerKind::Anonymous => b'n',
        CallerKind::Hook => b'h',
    }
}

/// The id of a record a first move makes: the id the request gives, or else a digest of its principal and
/// idempotency key, so a repeat reaches the same actor. A child's includes its parent's, `<parent>.<own>`, and a hex
/// digest holds no dot.
pub fn created_id(parent: Option<&OpaqueId>, given: Option<&OpaqueId>, principal: &Principal, key: &str) -> OpaqueId {
    if let Some(given) = given {
        return given.clone();
    }
    let mut fed = alloc::vec![caller_kind_tag(principal.kind())];
    feed(principal.id().as_str().as_bytes(), &mut fed);
    match principal.acting_for() {
        Some(person) => {
            fed.push(1);
            feed(person.as_str().as_bytes(), &mut fed);
        }
        None => fed.push(0),
    }
    feed(key.as_bytes(), &mut fed);
    let own = sha256(&fed).hex();
    match parent {
        Some(parent) => OpaqueId::of_child(parent, &own),
        None => OpaqueId::new(own),
    }
}

/// The record at the top of this record's group, and its id, taken from the right by as many parts as the type's
/// declared parents say, so a root's id may hold dots and an own part may not.
pub fn root_of<'a>(app: &'a App, record: &'a Name, id: &OpaqueId) -> (&'a Name, OpaqueId) {
    let (mut set, mut root) = (record, id.clone());
    let mut parent = app.record(record).and_then(|declared| declared.parent.as_ref());
    while let (Some(above), Some(up)) = (parent, root.parent_of_child()) {
        (set, root) = (above, up);
        parent = app.record(above).and_then(|declared| declared.parent.as_ref());
    }
    (set, root)
}

/// The actor a record's id names: the root's id.
pub fn actor_of_record(app: &App, record: &Name, id: &OpaqueId) -> OpaqueId {
    root_of(app, record, id).1
}

/// What the door calls the actor of a root record: its set, which no id holds a name's place in, so no two records of
/// different sets share an actor and no id names an actor the kernel runs, and then its id (decision 135). An id of
/// letters, digits, `-` and `_` that doesn't start with `-` follows one `-` as it is, which is the name the door gave
/// it before; any other follows `--` as its bytes in lowercase hex, which no kept id starts with. So any id S-IR-05
/// calls valid names an actor, no two ids name one, and the name turns back into its set and id (`a_name_turns_back`). This is
/// the one way from a set and an id to an actor's name: the route, the kernel's claims and its sends all call it.
pub fn name_at_the_door(set: &Name, id: &str) -> String {
    // A set is a name and an id is text, and what goes between them or stands for the id is ASCII, so this is text.
    String::from_utf8(door_name_of(set.as_str().as_bytes(), id.as_bytes())).unwrap_or_default()
}

/// What the door calls the actor this record's id names, by the parents its type declares: a child's is its group's root's
/// (S-COMMIT-04).
pub fn actor_at_the_door(app: &App, record: &Name, id: &OpaqueId) -> String {
    let (set, root) = root_of(app, record, id);
    name_at_the_door(set, root.as_str())
}

/*@ verus! { @*/

/*@
/// A byte an id keeps in its actor's name as it is: an ASCII letter or digit, `-` or `_`, which is what an actor's id
/// takes.
pub open spec fn kept_byte(byte: u8) -> bool {
    (b'a' <= byte <= b'z') || (b'A' <= byte <= b'Z') || (b'0' <= byte <= b'9') || byte == b'-' || byte == b'_'
}

/// An id the door names as it is: not empty, not starting with `-`, and of kept bytes alone.
pub open spec fn is_plain_id(id: Seq<u8>) -> bool {
    &&& id.len() > 0
    &&& id[0] != b'-'
    &&& forall|at: int| 0 <= at < id.len() ==> kept_byte(#[trigger] id[at])
}

/// The lowercase hex digit of a number below sixteen.
pub open spec fn hex_digit(nibble: u8) -> u8 {
    if nibble < 10 { (b'0' + nibble) as u8 } else { (b'a' + nibble - 10) as u8 }
}

/// What a lowercase hex digit stands for, and nothing for any other byte.
pub open spec fn hex_value(digit: u8) -> Option<u8> {
    if b'0' <= digit <= b'9' {
        Some((digit - b'0') as u8)
    } else if b'a' <= digit <= b'f' {
        Some((digit - b'a' + 10) as u8)
    } else {
        None
    }
}

/// Each byte as two lowercase hex digits, the high one first.
pub open spec fn hex_of(bytes: Seq<u8>) -> Seq<u8> {
    Seq::new(
        (2 * bytes.len()) as nat,
        |at: int| if at % 2 == 0 { hex_digit(bytes[at / 2] >> 4u8) } else { hex_digit(bytes[at / 2] & 15u8) },
    )
}

/// What the door calls the actor of the record of this set and this id (decision 135).
pub open spec fn door_name(set: Seq<u8>, id: Seq<u8>) -> Seq<u8> {
    if is_plain_id(id) {
        set + seq![b'-'] + id
    } else {
        set + seq![b'-', b'-'] + hex_of(id)
    }
}

/// A set's name holds no `-`: a name is a letter or `_`, then letters, digits and `_` (S-IR-05, `Name::parse`).
pub open spec fn has_no_dash(set: Seq<u8>) -> bool {
    forall|at: int| 0 <= at < set.len() ==> #[trigger] set[at] != b'-'
}

/// A nibble's digit says the nibble back, and is a letter or a digit.
proof fn a_digit_reads_back(nibble: u8)
    requires
        nibble < 16,
    ensures
        hex_value(hex_digit(nibble)) == Some(nibble),
        kept_byte(hex_digit(nibble)),
{
}

/// A byte's two nibbles, and the byte made of two nibbles.
proof fn nibbles_of(byte: u8, high: u8, low: u8)
    requires
        high < 16,
        low < 16,
    ensures
        byte >> 4u8 < 16,
        byte & 15u8 < 16,
        ((high << 4u8) | low) >> 4u8 == high,
        ((high << 4u8) | low) & 15u8 == low,
{
    assert(byte >> 4u8 < 16) by (bit_vector);
    assert(byte & 15u8 < 16) by (bit_vector);
    assert(((high << 4u8) | low) >> 4u8 == high) by (bit_vector)
        requires
            high < 16,
            low < 16,
    ;
    assert(((high << 4u8) | low) & 15u8 == low) by (bit_vector)
        requires
            high < 16,
            low < 16,
    ;
}

/// Two bytes with the same nibbles are one byte.
proof fn one_byte_of_its_nibbles(one: u8, other: u8)
    requires
        one >> 4u8 == other >> 4u8,
        one & 15u8 == other & 15u8,
    ensures
        one == other,
{
    assert(one == other) by (bit_vector)
        requires
            one >> 4u8 == other >> 4u8,
            one & 15u8 == other & 15u8,
    ;
}

/// Where hex says each byte's two digits.
proof fn digits_of(bytes: Seq<u8>, at: int)
    requires
        0 <= at < bytes.len(),
    ensures
        hex_of(bytes)[2 * at] == hex_digit(bytes[at] >> 4u8),
        hex_of(bytes)[2 * at + 1] == hex_digit(bytes[at] & 15u8),
{
    assert((2 * at) % 2 == 0);
    assert((2 * at) / 2 == at);
    assert((2 * at + 1) % 2 == 1);
    assert((2 * at + 1) / 2 == at);
}

/// Hex says one list of bytes one way.
proof fn one_hex_one_list(one: Seq<u8>, other: Seq<u8>)
    requires
        hex_of(one) == hex_of(other),
    ensures
        one == other,
{
    assert(hex_of(one).len() == 2 * one.len());
    assert(hex_of(other).len() == 2 * other.len());
    assert forall|at: int| 0 <= at < one.len() implies one[at] == other[at] by {
        nibbles_of(one[at], 0, 0);
        nibbles_of(other[at], 0, 0);
        digits_of(one, at);
        digits_of(other, at);
        assert(hex_of(one)[2 * at] == hex_of(other)[2 * at]);
        assert(hex_of(one)[2 * at + 1] == hex_of(other)[2 * at + 1]);
        a_digit_reads_back(one[at] >> 4u8);
        a_digit_reads_back(other[at] >> 4u8);
        a_digit_reads_back(one[at] & 15u8);
        a_digit_reads_back(other[at] & 15u8);
        one_byte_of_its_nibbles(one[at], other[at]);
    }
    assert(one =~= other);
}

/// How a door's name is laid out: the set, a `-`, and then the id as it is or a `-` and its hex.
proof fn how_a_name_reads(set: Seq<u8>, id: Seq<u8>)
    ensures
        door_name(set, id).len() >= set.len() + 2,
        door_name(set, id).take(set.len() as int) == set,
        door_name(set, id)[set.len() as int] == b'-',
        (door_name(set, id)[set.len() as int + 1] == b'-') == !is_plain_id(id),
        is_plain_id(id) ==> door_name(set, id).skip(set.len() as int + 1) == id,
        !is_plain_id(id) ==> door_name(set, id).skip(set.len() as int + 2) == hex_of(id),
{
    let name = door_name(set, id);
    if is_plain_id(id) {
        assert(name.take(set.len() as int) =~= set);
        assert(name.skip(set.len() as int + 1) =~= id);
        assert(name[set.len() as int] == b'-');
        assert(name[set.len() as int + 1] == id[0]);
    } else {
        assert(name.take(set.len() as int) =~= set);
        assert(name.skip(set.len() as int + 2) =~= hex_of(id));
        assert(name[set.len() as int] == b'-');
        assert(name[set.len() as int + 1] == b'-');
    }
}

/// Under one set, one name is one id's.
pub proof fn one_set_one_name(set: Seq<u8>, id: Seq<u8>, other: Seq<u8>)
    requires
        door_name(set, id) == door_name(set, other),
    ensures
        id == other,
{
    how_a_name_reads(set, id);
    how_a_name_reads(set, other);
    if is_plain_id(id) {
        assert(is_plain_id(other));
    } else {
        assert(!is_plain_id(other));
        one_hex_one_list(id, other);
    }
}

/// One name, one record: no two sets and ids the door names alike, since no set holds a `-` (decision 135).
pub proof fn one_name_one_record(set: Seq<u8>, id: Seq<u8>, other_set: Seq<u8>, other_id: Seq<u8>)
    requires
        has_no_dash(set),
        has_no_dash(other_set),
        door_name(set, id) == door_name(other_set, other_id),
    ensures
        set == other_set,
        id == other_id,
{
    let name = door_name(set, id);
    how_a_name_reads(set, id);
    how_a_name_reads(other_set, other_id);
    if set.len() < other_set.len() {
        assert(name.take(other_set.len() as int)[set.len() as int] == other_set[set.len() as int]);
        assert(false);
    }
    if other_set.len() < set.len() {
        assert(name.take(set.len() as int)[other_set.len() as int] == set[other_set.len() as int]);
        assert(false);
    }
    assert(set =~= other_set);
    one_set_one_name(set, id, other_id);
}

/// The set and the id whose door name this is, among sets that hold no `-`, if any is: what a name turns back into.
pub open spec fn door_record(name: Seq<u8>) -> Option<(Seq<u8>, Seq<u8>)> {
    if exists|set: Seq<u8>, id: Seq<u8>| has_no_dash(set) && #[trigger] door_name(set, id) == name {
        Some(choose|set: Seq<u8>, id: Seq<u8>| has_no_dash(set) && #[trigger] door_name(set, id) == name)
    } else {
        None
    }
}

/// The round trip (decision 135): a name the door gives turns back into its very set and id.
pub proof fn a_name_turns_back(set: Seq<u8>, id: Seq<u8>)
    requires
        has_no_dash(set),
    ensures
        door_record(door_name(set, id)) == Some((set, id)),
{
    let name = door_name(set, id);
    assert(has_no_dash(set) && door_name(set, id) == name);
    let (other_set, other_id) = choose|other_set: Seq<u8>, other_id: Seq<u8>|
        has_no_dash(other_set) && #[trigger] door_name(other_set, other_id) == name;
    one_name_one_record(other_set, other_id, set, id);
}

/// An id the door named before decision 135 keeps its name: its set, `-` and the id, as `format!("{set}-{id}")` wrote.
pub proof fn a_plain_id_keeps_its_name(set: Seq<u8>, id: Seq<u8>)
    requires
        is_plain_id(id),
    ensures
        door_name(set, id) == set + seq![b'-'] + id,
{
}

/// Every name the door gives of a set's name is an actor's id: not empty, and of kept bytes alone.
pub proof fn every_name_is_an_actor_id(set: Seq<u8>, id: Seq<u8>)
    requires
        forall|at: int| 0 <= at < set.len() ==> kept_byte(#[trigger] set[at]),
    ensures
        door_name(set, id).len() > 0,
        forall|at: int| 0 <= at < door_name(set, id).len() ==> kept_byte(#[trigger] door_name(set, id)[at]),
{
    let name = door_name(set, id);
    how_a_name_reads(set, id);
    assert forall|at: int| 0 <= at < name.len() implies kept_byte(#[trigger] name[at]) by {
        if at < set.len() {
            assert(name.take(set.len() as int)[at] == set[at]);
        } else if at == set.len() {
        } else if is_plain_id(id) {
            assert(name.skip(set.len() as int + 1)[at - set.len() - 1] == id[at - set.len() - 1]);
        } else if at == set.len() + 1 {
        } else {
            let place = at - set.len() - 2;
            assert(name.skip(set.len() as int + 2)[place] == hex_of(id)[place]);
            assert(place == 2 * (place / 2) + place % 2);
            digits_of(id, place / 2);
            nibbles_of(id[place / 2], 0, 0);
            a_digit_reads_back(id[place / 2] >> 4u8);
            a_digit_reads_back(id[place / 2] & 15u8);
        }
    }
}
@*/

/// Whether a byte stays as it is in an actor's name.
fn is_kept(byte: u8) -> bool /*@ named kept @*/
/*@ ensures kept == kept_byte(byte), @*/
{
    matches!(byte, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_')
}

/// Whether the door names this id as it is.
fn is_plain(id: &[u8]) -> bool /*@ named plain @*/
/*@ ensures plain == is_plain_id(id@), @*/
{
    let length = id.len();
    let mut at: usize = 0;
    while at < length
    /*@
        invariant
            length == id@.len(),
            at <= length,
            at > 0 ==> id@[0] != b'-',
            forall|before: int| 0 <= before < at ==> kept_byte(#[trigger] id@[before]),
        decreases length - at,
    @*/
    {
        let byte = match id.get(at) {
            Some(byte) => *byte,
            None => return false,
        };
        if !is_kept(byte) || (at == 0 && byte == b'-') {
            return false;
        }
        at = at.saturating_add(1);
    }
    length > 0
}

/// The lowercase hex digit of a number below sixteen.
fn hex_digit_of(nibble: u8) -> u8 /*@ named digit @*/
/*@
    requires nibble < 16,
    ensures digit == hex_digit(nibble),
@*/
{
    if nibble <= b'9' - b'0' {
        b'0'.wrapping_add(nibble)
    } else {
        b'a'.wrapping_add(nibble).wrapping_sub(b'9' - b'0' + 1)
    }
}

/// What the door calls the actor of the record of this set and this id, as bytes.
fn door_name_of(set: &[u8], id: &[u8]) -> Vec<u8> /*@ named name @*/
/*@ ensures name@ == door_name(set@, id@), @*/
{
    let plain = is_plain(id);
    let mut name = Vec::new();
    let mut at: usize = 0;
    while at < set.len()
    /*@
        invariant
            at <= set@.len(),
            name@ =~= set@.take(at as int),
        decreases set@.len() - at,
    @*/
    {
        if let Some(byte) = set.get(at) {
            name.push(*byte);
        }
        /*@ proof { assert(set@.take(at + 1) =~= set@.take(at as int).push(set@[at as int])); } @*/
        at = at.saturating_add(1);
    }
    /*@ proof { assert(set@.take(set@.len() as int) =~= set@); } @*/
    name.push(b'-');
    if !plain {
        name.push(b'-');
    }
    /*@ let ghost head = name@; @*/
    let mut at: usize = 0;
    while at < id.len()
    /*@
        invariant
            at <= id@.len(),
            plain == is_plain_id(id@),
            plain ==> head =~= set@ + seq![b'-'],
            !plain ==> head =~= set@ + seq![b'-', b'-'],
            plain ==> name@ =~= head + id@.take(at as int),
            !plain ==> name@ =~= head + hex_of(id@.take(at as int)),
        decreases id@.len() - at,
    @*/
    {
        /*@ let ghost before = id@.take(at as int); @*/
        if let Some(byte) = id.get(at) {
            if plain {
                name.push(*byte);
            } else {
                /*@ proof { nibbles_of(*byte, 0, 0); } @*/
                name.push(hex_digit_of(*byte >> 4u8));
                name.push(hex_digit_of(*byte & 0x0fu8));
            }
            /*@
            proof {
                let now = id@.take(at + 1);
                assert(now =~= before.push(*byte));
                if !plain {
                    assert(hex_of(now) =~= hex_of(before) + seq![hex_digit(*byte >> 4u8), hex_digit(*byte & 15u8)]);
                }
            }
            @*/
        }
        at = at.saturating_add(1);
    }
    /*@ proof { assert(id@.take(id@.len() as int) =~= id@); } @*/
    name
}

/*@ } @*/

/// Whether an actor of this name is the one this record's id names: only the door's name for it (DST findings 171).
pub(crate) fn is_actor_of(me: &str, app: &App, record: &Name, id: &OpaqueId) -> bool {
    let (set, root) = root_of(app, record, id);
    me == name_at_the_door(set, root.as_str())
}

/// The bare name a send reaches this record's actor by: what the door names for its type and id, as a node is asked,
/// whoever sends it, so two types sharing an id stay two records, each in an actor of its own (decision 146, DST-FINDINGS
/// 129). A registry actor is the kernel's, under its one name.
pub(crate) fn name_to_send_to(app: &App, record: &Name, id: &OpaqueId) -> String {
    if names_a_registry(app, id) {
        return String::from(actor_of_record(app, record, id).as_str());
    }
    actor_at_the_door(app, record, id)
}

/// What a conflict asks a value's holder actor first: which record of which actor holds this slot now. The holder actor
/// keeps each value to one record (S-COMMIT-04), so the conflict then asks that record's actor alone, whose door decides
/// whether the caller hears it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhoClaimed {
    /// The bare name of the holder actor it asks.
    pub holder: String,
    pub slot: Slot,
}

impl WhoClaimed {
    pub fn to_bytes(&self) -> Result<Vec<u8>, InputError> {
        let mut out = alloc::vec![b'l'];
        put_text(&self.holder, &mut out)?;
        put_bytes(&self.slot.0, &mut out)?;
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let b'l' = reader.byte()? else {
            return Err(InputError::Malformed {
                reading: "a question of who holds a value's kind",
            }
            .into());
        };
        let asked = Self {
            holder: reader.text()?,
            slot: Slot(reader.bytes()?),
        };
        reader.finished()?;
        Ok(asked)
    }

    /// The holder actor's answer: the bare name of the actor whose claim holds the slot, and its record, if one does.
    pub fn answer_to_bytes(by: Option<(&str, &OpaqueId)>) -> Result<Vec<u8>, InputError> {
        let mut out = Vec::new();
        if let Some((actor, id)) = by {
            put_text(actor, &mut out)?;
            write(id, &mut out)?;
        }
        Ok(out)
    }

    /// The actor and record its answer names, if it names one. An answer that doesn't read names no one.
    pub fn answer_from_bytes(bytes: &[u8]) -> Option<(String, OpaqueId)> {
        if bytes.is_empty() {
            return None;
        }
        let mut reader = Reader::over(bytes);
        let actor = reader.text().ok()?;
        let id = reader.id().ok()?;
        reader.finished().ok()?;
        Some((actor, id))
    }
}

/// What a conflict asks the actor that claimed a value: whether the record its registry actor named holds this value of
/// this key now, in what the caller may read of that record (S-READ-01). The registry actor keeps each value to one record
/// (S-COMMIT-04), so the actor looks at that record alone, and an actor's name, which may hold a group, says nothing of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhoHolds {
    pub record: Name,
    /// The record the registry actor named.
    pub id: OpaqueId,
    pub key: Name,
    pub slot: Slot,
    pub principal: Principal,
}

impl WhoHolds {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = alloc::vec![b'n'];
        write(&self.record, &mut out)?;
        write(&self.id, &mut out)?;
        write(&self.key, &mut out)?;
        put_bytes(&self.slot.0, &mut out)?;
        write(&self.principal, &mut out)?;
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let b'n' = reader.byte()? else {
            return Err(InputError::Malformed {
                reading: "what a conflict asks's kind",
            }
            .into());
        };
        let asked = Self {
            record: reader.name()?,
            id: reader.id()?,
            key: reader.name()?,
            slot: Slot(reader.bytes()?),
            principal: reader.read()?,
        };
        reader.finished()?;
        Ok(asked)
    }

    /// Do these fields of a record hold this value of this key? Only a digest leaves what it reads (S-READ-01).
    pub(crate) fn holds_it(&self, alternate: &AlternateId, fields: &BTreeMap<Name, Value>) -> bool {
        alternate.name == self.key && slot_of(alternate, fields).is_ok_and(|slot| slot.as_ref() == Some(&self.slot))
    }

    /// What the actor's answer says: the record's id, if what the caller may read of it holds the value.
    pub fn answer_to_bytes(by: Option<&OpaqueId>) -> Result<Vec<u8>, InputError> {
        let mut out = Vec::new();
        if let Some(by) = by {
            write(by, &mut out)?;
        }
        Ok(out)
    }

    /// The id its answer names, if it names one. An answer that doesn't read names no one.
    pub fn answer_from_bytes(bytes: &[u8]) -> Option<OpaqueId> {
        if bytes.is_empty() {
            return None;
        }
        let mut reader = Reader::over(bytes);
        let id = reader.id().ok()?;
        reader.finished().ok()?;
        Some(id)
    }
}

/// What a claiming task asks a holder actor. Its attempt's number comes back on a taken answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimRequest {
    pub claim: ClaimId,
    /// The bare name of the claiming actor.
    pub claiming: String,
    /// The bare name of the holder actor it asks, which that actor's later check says it comes from.
    pub holder: String,
    /// The record of the claiming actor the move gives the value to, which a conflict over it names.
    pub id: OpaqueId,
    pub slot: Slot,
    pub attempt: u64,
}

impl ClaimRequest {
    pub fn to_bytes(&self) -> Result<Vec<u8>, InputError> {
        let mut out = alloc::vec![b'u'];
        put_text(self.claim.as_str(), &mut out)?;
        put_text(&self.claiming, &mut out)?;
        put_text(&self.holder, &mut out)?;
        write(&self.id, &mut out)?;
        put_bytes(&self.slot.0, &mut out)?;
        write_u64(self.attempt, &mut out);
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let b'u' = reader.byte()? else {
            return Err(InputError::Malformed {
                reading: "a claim's kind",
            }
            .into());
        };
        let asked = Self {
            claim: ClaimId::of_digest(reader.text()?),
            claiming: reader.text()?,
            holder: reader.text()?,
            id: reader.id()?,
            slot: Slot(reader.bytes()?),
            attempt: reader.number()?,
        };
        reader.finished()?;
        Ok(asked)
    }
}

/// What a holder actor answers a claim.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClaimAnswer {
    /// The slot's claim is this one.
    Granted,
    /// Another holds the slot, as of when this was sent, which only the attempt that asked may take.
    Taken { by: String, attempt: u64 },
    /// This claim held the slot, and it has been released.
    Released,
    /// The asking actor's own earlier claim holds the slot, and that claim has to settle first.
    Wait,
}

impl ClaimAnswer {
    pub fn to_bytes(&self) -> Result<Vec<u8>, InputError> {
        let mut out = Vec::new();
        match self {
            Self::Granted => out.push(b'g'),
            Self::Released => out.push(b'r'),
            Self::Wait => out.push(b'w'),
            Self::Taken { by, attempt } => {
                out.push(b't');
                put_text(by, &mut out)?;
                write_u64(*attempt, &mut out);
            }
        }
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let answer = match reader.byte()? {
            b'g' => Self::Granted,
            b'r' => Self::Released,
            b'w' => Self::Wait,
            b't' => Self::Taken {
                by: reader.text()?,
                attempt: reader.number()?,
            },
            _ => {
                return Err(InputError::Malformed {
                    reading: "a claim's answer",
                }
                .into());
            }
        };
        reader.finished()?;
        Ok(answer)
    }
}

/// What a task asks the actor once it holds its grants: this move, which commits only while holding them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantedMove {
    pub request: MoveRequest,
    pub grants: Vec<ClaimId>,
}

impl GrantedMove {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = alloc::vec![b'g'];
        put_bytes(&self.request.to_bytes()?, &mut out)?;
        put_list(&self.grants, &mut out, |grant, out| put_text(grant.as_str(), out))?;
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let b'g' = reader.byte()? else {
            return Err(InputError::Malformed {
                reading: "a granted move's kind",
            }
            .into());
        };
        let request = MoveRequest::from_bytes(&reader.bytes()?)?;
        let grants = reader.many(|reader| Ok(ClaimId::of_digest(reader.text()?)))?;
        reader.finished()?;
        Ok(Self { request, grants })
    }
}

/// What a holder actor asks a claiming actor of a claim that has waited: whether it can still commit (the model's
/// `Check`). It may be lost, and the holder's wake-up asks again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimCheck {
    pub claim: ClaimId,
    /// The bare name of the holder actor, which the ruling goes back to.
    pub holder: String,
}

impl ClaimCheck {
    pub fn to_bytes(&self) -> Result<Vec<u8>, InputError> {
        let mut out = alloc::vec![b'q'];
        put_text(self.claim.as_str(), &mut out)?;
        put_text(&self.holder, &mut out)?;
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let b'q' = reader.byte()? else {
            return Err(InputError::Malformed {
                reading: "a claim check's kind",
            }
            .into());
        };
        let asked = Self {
            claim: ClaimId::of_digest(reader.text()?),
            holder: reader.text()?,
        };
        reader.finished()?;
        Ok(asked)
    }
}

/// What a claiming actor rules on its own claim, which leaves only once what it rests on is in its log (the model's
/// `CheckAns`): a record carries it, or the actor has abandoned it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimRuling {
    pub claim: ClaimId,
    pub bound: bool,
}

impl ClaimRuling {
    pub fn to_bytes(&self) -> Result<Vec<u8>, InputError> {
        let mut out = alloc::vec![b'v'];
        put_text(self.claim.as_str(), &mut out)?;
        out.push(u8::from(self.bound));
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        let b'v' = reader.byte()? else {
            return Err(InputError::Malformed {
                reading: "a claim ruling's kind",
            }
            .into());
        };
        let ruled = Self {
            claim: ClaimId::of_digest(reader.text()?),
            bound: reader.present()?,
        };
        reader.finished()?;
        Ok(ruled)
    }
}

/// What a holder actor's wake-up for one claim carries, and what its name is made from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClaimWake {
    pub(crate) claim: ClaimId,
    pub(crate) holder: String,
    /// Where in its holder's log the commit that took the slot sits, which the wake-up's name is made from: one
    /// per claim, so a stream of claims never pushes another's check back.
    pub(crate) at: u64,
}

impl ClaimWake {
    pub(crate) fn to_bytes(&self) -> Result<Vec<u8>, InputError> {
        // A first byte no timer's move starts with.
        let mut out = alloc::vec![b'w'];
        put_text(self.claim.as_str(), &mut out)?;
        put_text(&self.holder, &mut out)?;
        write_u64(self.at, &mut out);
        Ok(out)
    }

    /// The wake-up this timer's payload is, if it is one.
    pub(crate) fn from_payload(payload: &[u8]) -> Result<Option<Self>, MachineError> {
        if payload.first() != Some(&b'w') {
            return Ok(None);
        }
        let mut reader = Reader::over(payload);
        reader.byte()?;
        let wake = Self {
            claim: ClaimId::of_digest(reader.text()?),
            holder: reader.text()?,
            at: reader.number()?,
        };
        reader.finished()?;
        Ok(Some(wake))
    }
}

/*@ data { @*/

/// What one commit says of claims. All of it rides in the one commit record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClaimFact {
    /// In a holder actor's log: this claim now holds this slot, for this actor's bare name and its record of this id.
    Claimed {
        claim: ClaimId,
        claiming: String,
        id: OpaqueId,
        slot: Slot,
    },
    /// In a holder actor's log: a record carries this claim, so the slot stays held by it.
    Bound { claim: ClaimId },
    /// In a holder actor's log: this claim's move can no longer commit, so the slot is free.
    Released { claim: ClaimId },
    /// In a holder actor's log: the record of this actor gave this slot up, by the message its move carried.
    GivenUp { slot: Slot, by: String },
    /// In a claiming actor's log: a record this commit wrote carries this claim.
    Carried { claim: ClaimId },
    /// In a claiming actor's log: no record may carry this claim from here on.
    Abandoned { claim: ClaimId },
    /// In a claiming actor's log: the record of this id, of this type, gives up this slot of this holder actor. It is
    /// the kernel's own message, which no action declares and no step plans, so it stands beside the step's follow-ons
    /// and never among them, under this key, at the place after them, sent again from this commit until applied
    /// (S-WORK-05), and its end journaled by the sender as any message's is.
    GivesUp {
        holder: String,
        record: Name,
        id: OpaqueId,
        slot: Slot,
        key: CommitKey,
    },
}

/*@ } @*/

impl ClaimsSoFar {
    /// What a checkpoint holds of these (S-LOG-10): every set and every hold whole, so a log folded from the checkpoint
    /// knows each claim it ever took, carried or abandoned, as one folded from its first commit does.
    pub(crate) fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        put_list(&self.holds, out, |(slot, hold), out| {
            put_bytes(&slot.0, out)?;
            put_text(hold.claim.as_str(), out)?;
            put_text(&hold.claiming, out)?;
            write(&hold.id, out)?;
            out.push(u8::from(hold.bound));
            Ok::<(), InputError>(())
        })?;
        put_list(&self.slot_of, out, |(claim, slot), out| {
            put_text(claim.as_str(), out)?;
            put_bytes(&slot.0, out)
        })?;
        for set in [&self.taken, &self.carried, &self.abandoned] {
            put_list(set, out, |claim, out| put_text(claim.as_str(), out))?;
        }
        Ok(())
    }

    /// Reads the form [`Self::put`] writes.
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        let holds = reader.many(|reader| {
            let slot = Slot(reader.bytes()?);
            let claim = ClaimId::of_digest(reader.text()?);
            let claiming = reader.text()?;
            let id = reader.id()?;
            let bound = reader.present()?;
            Ok((
                slot,
                Hold {
                    claim,
                    claiming,
                    id,
                    bound,
                },
            ))
        })?;
        let slot_of = reader.many(|reader| Ok((ClaimId::of_digest(reader.text()?), Slot(reader.bytes()?))))?;
        let set = |reader: &mut Reader<'_>| -> Result<BTreeSet<ClaimId>, InputError> {
            Ok(reader
                .many(|reader| Ok(ClaimId::of_digest(reader.text()?)))?
                .into_iter()
                .collect())
        };
        // Read in the order `put` wrote them: a struct's fields are set in the order they are written here.
        Ok(Self {
            holds: holds.into_iter().collect(),
            slot_of: slot_of.into_iter().collect(),
            taken: set(reader)?,
            carried: set(reader)?,
            abandoned: set(reader)?,
        })
    }
}

impl ClaimFact {
    pub(crate) fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        match self {
            Self::Claimed {
                claim,
                claiming,
                id,
                slot,
            } => {
                out.push(b'c');
                put_text(claim.as_str(), out)?;
                put_text(claiming, out)?;
                write(id, out)?;
                put_bytes(&slot.0, out)?;
            }
            Self::Bound { claim } => {
                out.push(b'b');
                put_text(claim.as_str(), out)?;
            }
            Self::Released { claim } => {
                out.push(b'r');
                put_text(claim.as_str(), out)?;
            }
            Self::GivenUp { slot, by } => {
                out.push(b'g');
                put_bytes(&slot.0, out)?;
                put_text(by, out)?;
            }
            Self::Carried { claim } => {
                out.push(b'k');
                put_text(claim.as_str(), out)?;
            }
            Self::Abandoned { claim } => {
                out.push(b'a');
                put_text(claim.as_str(), out)?;
            }
            Self::GivesUp {
                holder,
                record,
                id,
                slot,
                key,
            } => {
                out.push(b'u');
                put_text(holder, out)?;
                write(record, out)?;
                write(id, out)?;
                put_bytes(&slot.0, out)?;
                key.put(out)?;
            }
        }
        Ok(())
    }

    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Ok(match reader.byte()? {
            b'c' => Self::Claimed {
                claim: ClaimId::of_digest(reader.text()?),
                claiming: reader.text()?,
                id: reader.id()?,
                slot: Slot(reader.bytes()?),
            },
            b'b' => Self::Bound {
                claim: ClaimId::of_digest(reader.text()?),
            },
            b'r' => Self::Released {
                claim: ClaimId::of_digest(reader.text()?),
            },
            b'g' => Self::GivenUp {
                slot: Slot(reader.bytes()?),
                by: reader.text()?,
            },
            b'k' => Self::Carried {
                claim: ClaimId::of_digest(reader.text()?),
            },
            b'a' => Self::Abandoned {
                claim: ClaimId::of_digest(reader.text()?),
            },
            b'u' => Self::GivesUp {
                holder: reader.text()?,
                record: reader.name()?,
                id: reader.id()?,
                slot: Slot(reader.bytes()?),
                key: CommitKey::read(reader)?,
            },
            _ => {
                return Err(InputError::Malformed {
                    reading: "what a commit says of a claim",
                });
            }
        })
    }
}

/// The values a commit's facts give up, in the order they stand, each with its place after the step's follow-ons.
pub fn give_ups_in(commit: &CommitRecord) -> impl Iterator<Item = (u64, &ClaimFact)> {
    let after = u64::try_from(commit.follow_ons.len()).unwrap_or(u64::MAX);
    let give_ups = commit
        .claims
        .iter()
        .filter(|fact| matches!(fact, ClaimFact::GivesUp { .. }));
    (after..).zip(give_ups)
}

/// The claim that holds one slot.
#[derive(Debug)]
pub(crate) struct Hold {
    claim: ClaimId,
    claiming: String,
    /// The record of the claiming actor the value is for.
    id: OpaqueId,
    bound: bool,
}

/// What an actor's log says of claims, folded: the model's `hold`, `carried` and `abandoned`.
#[derive(Debug, Default)]
pub(crate) struct ClaimsSoFar {
    holds: BTreeMap<Slot, Hold>,
    /// The slot each claim that holds one holds.
    slot_of: BTreeMap<ClaimId, Slot>,
    /// Every claim this log has ever taken, expired or not, so a resend is the same claim.
    taken: BTreeSet<ClaimId>,
    carried: BTreeSet<ClaimId>,
    abandoned: BTreeSet<ClaimId>,
}

/*@ verus! { @*/

/// What a holder actor reads of the claim that holds the slot asked of, before it decides: whether it is the claim
/// asking, whether the actor asking made it, and whether a ruling bound it to a record.
#[derive(Clone, Copy)]
pub(crate) struct HoldSeen {
    pub(crate) is_this_claim: bool,
    pub(crate) by_the_asker: bool,
    pub(crate) bound: bool,
}

/// What a holder actor answers a claim, the hold that has the slot standing for whoever holds it.
pub(crate) enum Grant<H> {
    Granted,
    Released,
    Take,
    Wait,
    TakenBy(H),
}

/*@
/// `GrantClaim` (S-COMMIT-04, the model's U-3 and U-4): a claim this log took before is answered from what became of it,
/// granted while it holds the slot and released once it doesn't; a slot no claim holds is taken; a slot the asking
/// actor's own claim holds, with no ruling yet, waits for it; and a slot held any other way is taken by its holder.
pub(crate) open spec fn grant_claim<H>(taken: bool, held: Option<(H, HoldSeen)>, answer: Grant<H>) -> bool {
    if taken {
        answer == if (held matches Some((_, seen)) && seen.is_this_claim) { Grant::<H>::Granted } else { Grant::<H>::Released }
    } else {
        match held {
            None => answer is Take,
            Some((hold, seen)) => if seen.by_the_asker && !seen.bound {
                answer is Wait
            } else {
                answer == Grant::TakenBy(hold)
            },
        }
    }
}
@*/

/// What a holder actor answers a claim, from whether its log took that claim before and the hold on the slot, if any.
fn grant<H>(taken: bool, held: Option<(H, HoldSeen)>) -> Grant<H> /*@ named answer @*/
/*@
    ensures
        grant_claim(taken, held, answer),
        answer is Take ==> !taken && held is None,
        answer is Granted ==> taken && (held matches Some((_, seen)) && seen.is_this_claim),
@*/
{
    if taken {
        let still = match &held {
            Some((_, seen)) => seen.is_this_claim,
            None => false,
        };
        return if still { Grant::Granted } else { Grant::Released };
    }
    match held {
        None => Grant::Take,
        Some((_, seen)) if seen.by_the_asker && !seen.bound => Grant::Wait,
        Some((hold, _)) => Grant::TakenBy(hold),
    }
}

/*@ } @*/

/// What a holder actor does with a claim.
pub(crate) enum ClaimDecision {
    /// It answers this, writing nothing.
    Answer(ClaimAnswer),
    /// The slot is free, so the claim takes it, in a commit, and that answers granted.
    Take,
}

impl ClaimsSoFar {
    pub(crate) fn fold(&mut self, facts: &[ClaimFact]) {
        for fact in facts {
            match fact {
                ClaimFact::Claimed {
                    claim,
                    claiming,
                    id,
                    slot,
                } => {
                    self.taken.insert(claim.clone());
                    self.slot_of.insert(claim.clone(), slot.clone());
                    self.holds.insert(
                        slot.clone(),
                        Hold {
                            claim: claim.clone(),
                            claiming: claiming.clone(),
                            id: id.clone(),
                            bound: false,
                        },
                    );
                }
                ClaimFact::Bound { claim } => {
                    let held = self.slot_of.get(claim).and_then(|slot| self.holds.get_mut(slot));
                    if let Some(hold) = held {
                        hold.bound = true;
                    }
                }
                ClaimFact::Released { claim } => {
                    if let Some(slot) = self.slot_of.remove(claim) {
                        self.holds.remove(&slot);
                    }
                }
                ClaimFact::GivenUp { slot, by } => {
                    if self.holds.get(slot).is_some_and(|hold| hold.claiming == *by)
                        && let Some(hold) = self.holds.remove(slot)
                    {
                        self.slot_of.remove(&hold.claim);
                    }
                }
                ClaimFact::Carried { claim } => {
                    self.carried.insert(claim.clone());
                }
                ClaimFact::Abandoned { claim } => {
                    self.abandoned.insert(claim.clone());
                }
                // A value given up goes by the kernel's own message, which this log's pending work holds.
                ClaimFact::GivesUp { .. } => {}
            }
        }
    }

    /// `GrantClaim`: a resend is answered from what became of the claim, a free slot is taken, and a slot held by
    /// the asking actor's own unsettled claim waits for it. A slot held any other way is taken, as of now, for the
    /// attempt that asked.
    pub(crate) fn decide(&self, asked: &ClaimRequest) -> ClaimDecision {
        let held = self.holds.get(&asked.slot).map(|hold| {
            let seen = HoldSeen {
                is_this_claim: hold.claim == asked.claim,
                by_the_asker: hold.claiming == asked.claiming,
                bound: hold.bound,
            };
            (hold, seen)
        });
        match grant(self.taken.contains(&asked.claim), held) {
            Grant::Granted => ClaimDecision::Answer(ClaimAnswer::Granted),
            Grant::Released => ClaimDecision::Answer(ClaimAnswer::Released),
            Grant::Take => ClaimDecision::Take,
            Grant::Wait => ClaimDecision::Answer(ClaimAnswer::Wait),
            Grant::TakenBy(hold) => ClaimDecision::Answer(ClaimAnswer::Taken {
                by: hold.claiming.clone(),
                attempt: asked.attempt,
            }),
        }
    }

    /// The actor and the record of it that hold this slot now, by its claim, bound or not.
    pub(crate) fn holder_of(&self, slot: &Slot) -> Option<(&str, &OpaqueId)> {
        self.holds.get(slot).map(|hold| (hold.claiming.as_str(), &hold.id))
    }

    /// The actor whose claim this is, while it holds its slot and no ruling has settled it.
    pub(crate) fn unsettled(&self, claim: &ClaimId) -> Option<&str> {
        let hold = self.holds.get(self.slot_of.get(claim)?)?;
        (!hold.bound).then_some(hold.claiming.as_str())
    }

    /// `G-CLAIM`: whether a commit may carry this claim, which it was granted, and which this log has neither
    /// abandoned nor carried before, since a key can commit again after its window.
    pub(crate) fn may_carry(&self, grants: &[ClaimId], claim: &ClaimId) -> bool {
        grants.contains(claim) && !self.abandoned.contains(claim) && !self.carried.contains(claim)
    }

    pub(crate) fn carries(&self, claim: &ClaimId) -> bool {
        self.carried.contains(claim)
    }

    pub(crate) fn has_abandoned(&self, claim: &ClaimId) -> bool {
        self.abandoned.contains(claim)
    }
}

/// One value of one unique key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KeyedSlot {
    pub(crate) holder: String,
    pub(crate) record: Name,
    /// The record whose value it is.
    pub(crate) id: OpaqueId,
    pub(crate) key: Name,
    pub(crate) slot: Slot,
}

/// What a move's writes do to its app's unique keys.
#[derive(Debug, Default)]
pub(crate) struct KeyChanges {
    /// The values it gives a record that did not hold them, which need a claim.
    pub(crate) gives: Vec<KeyedSlot>,
    /// The values a record held and no longer does.
    pub(crate) gives_up: Vec<KeyedSlot>,
    /// A key this move would give two of its records one value of, and the second of them.
    pub(crate) twice: Option<(Name, OpaqueId)>,
}

/// The slot of this record's value of this key: a digest's text, so no registry row holds the value, an equal value
/// is the one slot, and a message can carry it. A record missing one of its fields has no value of the key.
fn slot_of(alternate: &AlternateId, fields: &BTreeMap<Name, Value>) -> Result<Option<Slot>, InputError> {
    let mut fed = Vec::new();
    for field in &alternate.fields {
        let Some(value) = fields.get(field) else {
            return Ok(None);
        };
        write_value(value, &mut fed)?;
    }
    Ok(Some(Slot(sha256(&fed).hex().into_bytes())))
}

/// What a commit that gives up this value says of it, under the key of its place after the step's follow-ons: the
/// kernel's own message, no action of an app's, so it has no path to take and no app can send one (S-WORK-05).
pub(crate) fn gives_up(given: &KeyedSlot, key: CommitKey) -> ClaimFact {
    ClaimFact::GivesUp {
        holder: given.holder.clone(),
        record: given.record.clone(),
        id: given.id.clone(),
        slot: given.slot.clone(),
        key,
    }
}

/// The message a fact that gives up a value goes as, and its key: to its holder actor, which frees the value.
pub fn give_up_message(fact: &ClaimFact) -> Option<(Planned<Value>, CommitKey)> {
    let ClaimFact::GivesUp {
        holder,
        record,
        slot,
        key,
        ..
    } = fact
    else {
        return None;
    };
    let message = Planned::GiveUp {
        to: Value::Id {
            record: record.clone(),
            id: OpaqueId::new(holder.clone()),
        },
        slot: slot.0.clone(),
    };
    Some((message, key.clone()))
}

/// What these writes, as a move left them, do to the unique keys of the records as they were, each read from the
/// fold's one way out. Nothing of what it read leaves here but a digest (S-READ-01).
pub(crate) fn key_changes(
    app: &App,
    before: impl Fn(&Name, &OpaqueId) -> Option<StoredRecord>,
    written: &[WrittenRecord],
) -> Result<KeyChanges, MachineError> {
    let mut changes = KeyChanges::default();
    for one in written {
        let was = before(&one.record, &one.id);
        let declared = app
            .record(&one.record)
            .into_iter()
            .flat_map(|record| &record.alternate_ids);
        for alternate in declared {
            let now = slot_of(alternate, &one.fields)?;
            let old = was
                .as_ref()
                .map_or(Ok(None), |stored| slot_of(alternate, &stored.fields))?;
            if now == old {
                continue;
            }
            let value = |slot| KeyedSlot {
                holder: registry_actor(&one.record, &alternate.name),
                record: one.record.clone(),
                id: one.id.clone(),
                key: alternate.name.clone(),
                slot,
            };
            if let Some(slot) = now {
                let given = value(slot);
                let same = |other: &KeyedSlot| other.holder == given.holder && other.slot == given.slot;
                if changes.gives.iter().any(same) {
                    changes.twice = Some((alternate.name.clone(), one.id.clone()));
                } else {
                    changes.gives.push(given);
                }
            }
            if let Some(slot) = old {
                changes.gives_up.push(value(slot));
            }
        }
    }
    Ok(changes)
}

/// What a claiming task does next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskStep {
    /// Ask this actor this, once this long has passed, and tell the task what came back.
    Ask {
        actor: String,
        body: Vec<u8>,
        after_ms: u64,
    },
    /// The move ended, and this answers the caller.
    Answer(MoveReply),
    /// The task can't tell how the move ended, so its caller hears unknown, and a retry is a new task.
    NoAnswer,
}

/// What a task last asked, which is what it reads a reply as.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Asked {
    /// The actor, with no grants.
    Actor,
    /// The holder of the claim at this place among the named ones.
    Holder(usize),
    /// The actor, with its grants.
    Commit,
    /// The actor again, having heard its value is taken: `GotClaim`'s last look, so a repeat of a write that has
    /// committed by now hears its first receipt and never a conflict with itself (S-2(f)).
    Confirming {
        record: Name,
        key: Name,
        slot: Slot,
        holder: String,
    },
    /// The value's holder actor, asked which record holds the value now (S-COMMIT-04).
    Locating { record: Name, key: Name, slot: Slot },
    /// The actor that holds the value, under the caller's own read door: a conflict names the record holding it only
    /// when the caller may read it (S-READ-01).
    Naming { key: Name },
}

/// The node-local task of one move that may need claims, as a pure step. A shell moves its bytes, so it dies with
/// its node, and the claim it held is settled by its claiming actor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimedMove {
    actor: String,
    request: MoveRequest,
    /// What it asks its actor under, if it said (S-READ-03): the position it saw and the bundle it was built for.
    conditions: Option<(Option<u64>, Option<String>)>,
    /// The set its route's path names, which its actor holds to the record its action moves.
    set: Option<Name>,
    /// This attempt's number, which a claim request carries.
    attempt: u64,
    /// How many attempts it has begun, against the bound.
    begun: u64,
    named: Vec<NeededClaim>,
    asked: Asked,
}

impl ClaimedMove {
    /// A task of this move on this actor, whose first attempt has this number, as its node counts them, and what
    /// it does first.
    pub fn start(actor: &str, request: MoveRequest, attempt: u64) -> Result<(Self, TaskStep), MachineError> {
        Self::under(actor, request, None, None, attempt)
    }

    /// The same, of a move a route heard, under the set its path names, and with what its caller made it depend on, if
    /// it said, which its actor reads at each of its asks: if the position moved, the step runs again, and hears of it.
    pub fn start_by_route(
        actor: &str,
        set: Name,
        asked: Conditional,
        attempt: u64,
    ) -> Result<(Self, TaskStep), MachineError> {
        let said = asked.if_match.is_some() || asked.pinned.is_some();
        let conditions = said.then_some((asked.if_match, asked.pinned));
        Self::under(actor, asked.request, conditions, Some(set), attempt)
    }

    fn under(
        actor: &str,
        request: MoveRequest,
        conditions: Option<(Option<u64>, Option<String>)>,
        set: Option<Name>,
        attempt: u64,
    ) -> Result<(Self, TaskStep), MachineError> {
        let mut task = Self {
            actor: String::from(actor),
            request,
            conditions,
            set,
            attempt,
            begun: 0,
            named: Vec::new(),
            asked: Asked::Actor,
        };
        let first = task.ask_actor(Asked::Actor, 0)?;
        Ok((task, first))
    }

    fn ask_actor(&mut self, asked: Asked, after_ms: u64) -> Result<TaskStep, MachineError> {
        self.asked = asked;
        let body = match &self.conditions {
            Some((if_match, pinned)) => Conditional {
                request: self.request.clone(),
                if_match: *if_match,
                pinned: pinned.clone(),
            }
            .to_bytes()?,
            None => self.request.to_bytes()?,
        };
        let body = match &self.set {
            Some(set) => AskedOfASet {
                set: set.clone(),
                asked: body,
            }
            .to_bytes()?,
            None => body,
        };
        Ok(TaskStep::Ask {
            actor: self.actor.clone(),
            body,
            after_ms,
        })
    }

    /// Asks the holder of the claim at this place, or with none left, the actor to commit with them all.
    fn ask_holder(&mut self, at: usize) -> Result<TaskStep, MachineError> {
        let Some(one) = self.named.get(at) else {
            self.asked = Asked::Commit;
            let granted = GrantedMove {
                request: self.request.clone(),
                grants: self.named.iter().map(|one| one.claim.clone()).collect(),
            };
            return Ok(TaskStep::Ask {
                actor: self.actor.clone(),
                body: granted.to_bytes()?,
                after_ms: 0,
            });
        };
        let asking = ClaimRequest {
            claim: one.claim.clone(),
            claiming: self.actor.clone(),
            holder: one.holder.clone(),
            id: one.id.clone(),
            slot: one.slot.clone(),
            attempt: self.attempt,
        };
        let step = TaskStep::Ask {
            actor: one.holder.clone(),
            body: asking.to_bytes()?,
            after_ms: 0,
        };
        self.asked = Asked::Holder(at);
        Ok(step)
    }

    /// The actor's answer to a move, with grants or without. Naming claims begins an attempt, up to the bound.
    fn heard_move(&mut self, reply: MoveReply) -> Result<TaskStep, MachineError> {
        let MoveReply::Refused {
            reason: RefusedFor::NeedsClaims { claims, .. },
        } = reply
        else {
            return Ok(TaskStep::Answer(reply));
        };
        if self.begun >= MOVE_ATTEMPTS.value().0 {
            return Ok(TaskStep::Answer(MoveReply::Refused {
                reason: RefusedFor::DispatchTransient,
            }));
        }
        if self.begun > 0 {
            self.attempt = self.attempt.saturating_add(1);
        }
        self.begun = self.begun.saturating_add(1);
        self.named = claims;
        self.ask_holder(0)
    }

    /// A holder's answer to the claim at this place.
    fn heard_claim(&mut self, at: usize, answer: ClaimAnswer) -> Result<TaskStep, MachineError> {
        match answer {
            ClaimAnswer::Granted => self.ask_holder(at.saturating_add(1)),
            // Another attempt's answer, about the slot when it was sent, says nothing to this one.
            ClaimAnswer::Taken { attempt, .. } if attempt != self.attempt => self.ask_holder(at),
            ClaimAnswer::Taken { .. } => {
                let Some(one) = self.named.get(at) else {
                    return Err(MachineError(format!("an answer for no claim the task named, at {at}")));
                };
                let (record, key, slot) = (one.record.clone(), one.key.clone(), one.slot.clone());
                let holder = one.holder.clone();
                self.ask_actor(
                    Asked::Confirming {
                        record,
                        key,
                        slot,
                        holder,
                    },
                    0,
                )
            }
            // The claim is gone, and its abandon moved the position, so the step runs again.
            ClaimAnswer::Released => self.ask_actor(Asked::Actor, 0),
            // The actor's own earlier claim is asked about by now, or is before this has passed.
            ClaimAnswer::Wait => self.ask_actor(Asked::Actor, CLAIM_CHECK_AFTER.value().0),
        }
    }

    /// The reply to what it last asked, or to what an earlier attempt asked, which a shell can't tell from it.
    pub fn heard(&mut self, reply: &[u8]) -> Result<TaskStep, MachineError> {
        match self.asked.clone() {
            Asked::Actor | Asked::Commit => self.heard_move(MoveReply::from_bytes(reply)?),
            Asked::Holder(at) => self.heard_claim(at, ClaimAnswer::from_bytes(reply)?),
            Asked::Confirming {
                record,
                key,
                slot,
                holder,
            } => {
                let reply = MoveReply::from_bytes(reply)?;
                if !matches!(
                    reply,
                    MoveReply::Refused {
                        reason: RefusedFor::NeedsClaims { .. }
                    }
                ) {
                    return Ok(TaskStep::Answer(reply));
                }
                let who = WhoClaimed {
                    holder: holder.clone(),
                    slot: slot.clone(),
                };
                let step = TaskStep::Ask {
                    actor: holder,
                    body: who.to_bytes()?,
                    after_ms: 0,
                };
                self.asked = Asked::Locating { record, key, slot };
                Ok(step)
            }
            Asked::Locating { record, key, slot } => {
                let Some((by, id)) = WhoClaimed::answer_from_bytes(reply) else {
                    return Ok(held(key, None));
                };
                let who = WhoHolds {
                    record,
                    id,
                    key: key.clone(),
                    slot,
                    principal: self.request.principal.clone(),
                };
                let step = TaskStep::Ask {
                    actor: by,
                    body: who.to_bytes()?,
                    after_ms: 0,
                };
                self.asked = Asked::Naming { key };
                Ok(step)
            }
            Asked::Naming { key } => Ok(held(key, WhoHolds::answer_from_bytes(reply))),
        }
    }

    /// What it last asked was not answered, and may have run. Only the move's own asks leave its end unknown: with the
    /// conflict known and only who may be named missing, it names no one.
    pub fn not_heard(&mut self) -> TaskStep {
        match &self.asked {
            Asked::Naming { key } | Asked::Locating { key, .. } => held(key.clone(), None),
            Asked::Actor | Asked::Holder(_) | Asked::Commit | Asked::Confirming { .. } => TaskStep::NoAnswer,
        }
    }
}

/// The typed conflict: another record holds this value of this key, and every record is untouched.
fn held(key: Name, by: Option<OpaqueId>) -> TaskStep {
    TaskStep::Answer(MoveReply::Refused {
        reason: RefusedFor::KeyHeld { key, by },
    })
}
