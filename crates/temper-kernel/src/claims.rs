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
use temper_ir::limits::{Bytes, CLAIM_CHECK_AFTER, ID_IN_AN_ACTORS_NAME, MOVE_ATTEMPTS};
use temper_ir::values::{Name, OpaqueId, Value};
use temper_step::Planned;

use crate::MachineError;
use crate::commit::{
    AskedOfASet, ClaimId, CommitKey, CommitRecord, Conditional, MoveReply, MoveRequest, NeededClaim, RefusedFor, Slot,
    WrittenRecord,
};
use crate::log::{Reader, feed, put_bytes, put_count, put_text, write, write_value};
use crate::read::StoredRecord;

/// What a digest in an actor's name starts with, in place of an id that can't stand there.
const DIGEST_IN_A_NAME: &str = "_";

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
fn root_of<'a>(app: &'a App, record: &'a Name, id: &OpaqueId) -> (&'a Name, OpaqueId) {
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
/// different sets share an actor and no id names an actor the kernel runs, and then its id. An id is opaque (S-IR-05) and an
/// actor's name is one segment of every key it has, so an id that can't be one, or that won't fit beside what stands in
/// front of it, goes there as its digest, whose first mark no id standing for itself holds, so no two ids share a name.
pub fn name_at_the_door(set: &Name, id: &str) -> String {
    let stands_for_itself = !id.starts_with(DIGEST_IN_A_NAME)
        && u64::try_from(id.len()).is_ok_and(|bytes| ID_IN_AN_ACTORS_NAME.within(Bytes(bytes)).is_ok())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
    if stands_for_itself {
        format!("{}-{id}", set.as_str())
    } else {
        format!("{}-{DIGEST_IN_A_NAME}{}", set.as_str(), sha256(id.as_bytes()).hex())
    }
}

/// What the door calls the actor this record's id names, by the parents its type declares: a child's is its group's root's
/// (S-COMMIT-04).
pub fn actor_at_the_door(app: &App, record: &Name, id: &OpaqueId) -> String {
    let (set, root) = root_of(app, record, id);
    name_at_the_door(set, root.as_str())
}

/// Whether an actor of this bare name is the one this record's id names: by the root's id, or by what the door calls it.
pub(crate) fn is_actor_of(me: &str, app: &App, record: &Name, id: &OpaqueId) -> bool {
    let (set, root) = root_of(app, record, id);
    me == root.as_str() || me == name_at_the_door(set, root.as_str())
}

/// The bare name a send from an actor of this name reaches this record's actor by. An actor the door named sends to what
/// the door would ask, and a registry actor is the kernel's, under its one name. What its log wrote first may be a child, so
/// its own id's parts are read back to whichever of them the door named it by.
pub(crate) fn name_to_send_to(me: &str, own_id: &str, app: &App, record: &Name, id: &OpaqueId) -> String {
    let named_by = |own: &str| app.records.iter().any(|one| me == name_at_the_door(&one.name, own));
    let mut own = Some(OpaqueId::new(String::from(own_id)));
    let mut at_the_door = false;
    while let Some(here) = own {
        at_the_door = at_the_door || named_by(here.as_str());
        own = here.parent_of_child();
    }
    let (set, root) = root_of(app, record, id);
    if at_the_door && !names_a_registry(app, id) {
        name_at_the_door(set, root.as_str())
    } else {
        String::from(root.as_str())
    }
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
        put_count(self.grants.len(), &mut out);
        for grant in &self.grants {
            put_text(grant.as_str(), &mut out)?;
        }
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
        let mut grants = Vec::new();
        for _ in 0..reader.number()? {
            grants.push(ClaimId::of_digest(reader.text()?));
        }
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
}

/*@ } @*/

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
            _ => {
                return Err(InputError::Malformed {
                    reading: "what a commit says of a claim",
                });
            }
        })
    }
}

/// What this commit says of claims.
pub fn claims_in(commit: &CommitRecord) -> Vec<ClaimFact> {
    commit.claims.clone()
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
            }
        }
    }

    /// `GrantClaim`: a resend is answered from what became of the claim, a free slot is taken, and a slot held by
    /// the asking actor's own unsettled claim waits for it. A slot held any other way is taken, as of now, for the
    /// attempt that asked.
    pub(crate) fn decide(&self, asked: &ClaimRequest) -> ClaimDecision {
        let held = self.holds.get(&asked.slot);
        if self.taken.contains(&asked.claim) {
            let still = held.is_some_and(|hold| hold.claim == asked.claim);
            return ClaimDecision::Answer(if still {
                ClaimAnswer::Granted
            } else {
                ClaimAnswer::Released
            });
        }
        match held {
            None => ClaimDecision::Take,
            Some(hold) if hold.claiming == asked.claiming && !hold.bound => ClaimDecision::Answer(ClaimAnswer::Wait),
            Some(hold) => ClaimDecision::Answer(ClaimAnswer::Taken {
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

/// What a commit that gives up this value carries to its holder actor (S-WORK-05): the kernel's own follow-on, no
/// action of an app's, so it has no path to take and no app can send one.
pub(crate) fn give_up_message(given: &KeyedSlot) -> Planned<Value> {
    Planned::GiveUp {
        to: Value::Id {
            record: given.record.clone(),
            id: OpaqueId::new(given.holder.clone()),
        },
        slot: given.slot.0.clone(),
    }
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
