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
use temper_ir::kinds::action::OutcomePaths;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{AlternateId, KERNEL_COMMIT_ACTION, Record};
use temper_ir::limits::{CLAIM_CHECK_AFTER, MOVE_ATTEMPTS};
use temper_ir::values::{Name, OpaqueId, Value};
use temper_step::Planned;

use crate::MachineError;
use crate::commit::{
    ClaimId, CommitKey, CommitRecord, MoveReply, MoveRequest, NeededClaim, RefusedFor, SentMove, Slot, WrittenRecord,
};
use crate::log::{Reader, feed, put_bytes, put_count, put_text, write_value};
use crate::outcome::{CallEnded, ReadOutcome, ReadRequest, read_outcome};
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
/// different sets share an actor and no id names an actor the kernel runs, and then its id.
pub fn name_at_the_door(set: &Name, id: &str) -> String {
    format!("{}-{id}", set.as_str())
}

/// Whether an actor of this bare name is the one this record's id names: by the root's id, or by what the door calls it.
pub(crate) fn is_actor_of(me: &str, app: &App, record: &Name, id: &OpaqueId) -> bool {
    let (set, root) = root_of(app, record, id);
    me == root.as_str() || me == name_at_the_door(set, root.as_str())
}

/// The bare name a send from an actor of this name reaches this record's actor by. An actor the door named sends to what
/// the door would ask, and a registry actor is the kernel's, under its one name.
pub(crate) fn name_to_send_to(me: &str, own_id: &str, app: &App, record: &Name, id: &OpaqueId) -> String {
    let at_the_door = app.records.iter().any(|one| me == name_at_the_door(&one.name, own_id));
    let (set, root) = root_of(app, record, id);
    if at_the_door && !names_a_registry(app, id) {
        name_at_the_door(set, root.as_str())
    } else {
        String::from(root.as_str())
    }
}

/// The id of the record of this set that an actor of this bare name holds, whichever way it was named. A conflict asks it
/// by this id, and names it so.
fn id_held_by(set: &Name, actor: &str) -> OpaqueId {
    let door = name_at_the_door(set, "");
    OpaqueId::new(String::from(actor.strip_prefix(door.as_str()).unwrap_or(actor)))
}

/// What a claiming task asks a holder actor. Its attempt's number comes back on a taken answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimRequest {
    pub claim: ClaimId,
    /// The bare name of the claiming actor.
    pub claiming: String,
    /// The bare name of the holder actor it asks, which that actor's later check says it comes from.
    pub holder: String,
    pub slot: Slot,
    pub attempt: u64,
}

impl ClaimRequest {
    pub fn to_bytes(&self) -> Result<Vec<u8>, InputError> {
        let mut out = alloc::vec![b'u'];
        put_text(self.claim.as_str(), &mut out)?;
        put_text(&self.claiming, &mut out)?;
        put_text(&self.holder, &mut out)?;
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
        granted_form(b'g', &self.request.to_bytes()?, &self.grants)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let (asked, grants) = read_granted(b'g', bytes)?;
        Ok(Self {
            request: MoveRequest::from_bytes(&asked)?,
            grants,
        })
    }
}

/// The same of a move as its route heard it, which its actor reads as it does any such move (S-IR-06).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantedSent {
    pub sent: SentMove,
    pub grants: Vec<ClaimId>,
}

impl GrantedSent {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        granted_form(b'J', &self.sent.to_bytes()?, &self.grants)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let (asked, grants) = read_granted(b'J', bytes)?;
        Ok(Self {
            sent: SentMove::from_bytes(&asked)?,
            grants,
        })
    }
}

/// A move's form, of this kind, with the claims its task holds.
fn granted_form(kind: u8, asked: &[u8], grants: &[ClaimId]) -> Result<Vec<u8>, MachineError> {
    let mut out = alloc::vec![kind];
    put_bytes(asked, &mut out)?;
    put_count(grants.len(), &mut out);
    for grant in grants {
        put_text(grant.as_str(), &mut out)?;
    }
    Ok(out)
}

/// What [`granted_form`] writes, of this kind: the move's own form, and the claims.
fn read_granted(kind: u8, bytes: &[u8]) -> Result<(Vec<u8>, Vec<ClaimId>), MachineError> {
    let mut reader = Reader::over(bytes);
    if reader.byte()? != kind {
        return Err(InputError::Malformed {
            reading: "a granted move's kind",
        }
        .into());
    }
    let asked = reader.bytes()?;
    let mut grants = Vec::new();
    for _ in 0..reader.number()? {
        grants.push(ClaimId::of_digest(reader.text()?));
    }
    reader.finished()?;
    Ok((asked, grants))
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
}

impl ClaimWake {
    /// The name of this claim's wake-up: one per claim, so a stream of claims never pushes another's check back.
    pub(crate) fn name(&self) -> String {
        format!("claim-{}", self.claim.as_str())
    }

    pub(crate) fn to_bytes(&self) -> Result<Vec<u8>, InputError> {
        // A first byte no timer's move starts with.
        let mut out = alloc::vec![b'w'];
        put_text(self.claim.as_str(), &mut out)?;
        put_text(&self.holder, &mut out)?;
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
        };
        reader.finished()?;
        Ok(Some(wake))
    }
}

/*@ data { @*/

/// What one commit says of claims. All of it rides in the one commit record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClaimFact {
    /// In a holder actor's log: this claim now holds this slot, for this actor's bare name.
    Claimed {
        claim: ClaimId,
        claiming: String,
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
            Self::Claimed { claim, claiming, slot } => {
                out.push(b'c');
                put_text(claim.as_str(), out)?;
                put_text(claiming, out)?;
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
                ClaimFact::Claimed { claim, claiming, slot } => {
                    self.taken.insert(claim.clone());
                    self.slot_of.insert(claim.clone(), slot.clone());
                    self.holds.insert(
                        slot.clone(),
                        Hold {
                            claim: claim.clone(),
                            claiming: claiming.clone(),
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

/// What the kernel's message that gives a value up names its slot by.
const GIVEN_UP_SLOT: &str = "slot";

/// The message a commit that gives up this value carries to its holder actor (S-WORK-05): no action of an app's, so
/// it has no path to take and no app can send one, since no app may declare a kernel commit's action.
pub(crate) fn give_up_message(given: &KeyedSlot) -> Result<Planned<Value>, MachineError> {
    let slot = String::from_utf8(given.slot.0.clone())
        .map_err(|_| MachineError(String::from("a slot that is no digest's text")))?;
    Ok(Planned::Message {
        action: Name::parse(KERNEL_COMMIT_ACTION)?,
        to: Value::Id {
            record: given.record.clone(),
            id: OpaqueId::new(given.holder.clone()),
        },
        input: BTreeMap::from([(Name::parse(GIVEN_UP_SLOT)?, Value::Text(slot.into()))]),
        paths: OutcomePaths::default(),
    })
}

/// The slot this move gives up, if it is the kernel's message that does.
pub(crate) fn given_up(request: &MoveRequest) -> Option<Slot> {
    if request.action.as_str() != KERNEL_COMMIT_ACTION {
        return None;
    }
    let slot = request.input.iter().find(|(key, _)| key == GIVEN_UP_SLOT)?;
    match &slot.1 {
        Value::Text(text) => Some(Slot(text.as_str().as_bytes().to_vec())),
        Value::Bool(_)
        | Value::Int(_)
        | Value::Time(_)
        | Value::Milliseconds(_)
        | Value::Blob(_)
        | Value::Record(_)
        | Value::List(_)
        | Value::Set(_)
        | Value::Map(..)
        | Value::Sum { .. }
        | Value::Id { .. }
        | Value::ForeignId { .. }
        | Value::User(_)
        | Value::Principal(_) => None,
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
                key: alternate.name.clone(),
                slot,
            };
            if let Some(slot) = now {
                let given = value(slot);
                if changes.gives.contains(&given) {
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
    Confirming { record: Name, key: Name, by: String },
    /// The actor that holds the value, under the caller's own read door: a conflict names the record holding it only
    /// when the caller may read it (S-READ-01).
    Naming { key: Name, by: OpaqueId },
}

/// The move a task carries, whose form its actor reads: one whose keys are read already, or one as its route heard it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum TaskMove {
    Read(MoveRequest),
    Sent(SentMove),
}

impl TaskMove {
    fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        match self {
            Self::Read(request) => request.to_bytes(),
            Self::Sent(sent) => sent.to_bytes(),
        }
    }

    /// Its form with the claims its task holds.
    fn granted(&self, grants: Vec<ClaimId>) -> Result<Vec<u8>, MachineError> {
        match self {
            Self::Read(request) => GrantedMove {
                request: request.clone(),
                grants,
            }
            .to_bytes(),
            Self::Sent(sent) => GrantedSent {
                sent: sent.clone(),
                grants,
            }
            .to_bytes(),
        }
    }

    const fn principal(&self) -> &Principal {
        match self {
            Self::Read(request) => &request.principal,
            Self::Sent(sent) => &sent.principal,
        }
    }
}

/// The node-local task of one move that may need claims, as a pure step. A shell moves its bytes, so it dies with
/// its node, and the claim it held is settled by its claiming actor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimedMove {
    actor: String,
    request: TaskMove,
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
        Self::of(actor, TaskMove::Read(request), attempt)
    }

    /// The same of a move as its route heard it.
    pub fn start_sent(actor: &str, sent: SentMove, attempt: u64) -> Result<(Self, TaskStep), MachineError> {
        Self::of(actor, TaskMove::Sent(sent), attempt)
    }

    fn of(actor: &str, request: TaskMove, attempt: u64) -> Result<(Self, TaskStep), MachineError> {
        let mut task = Self {
            actor: String::from(actor),
            request,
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
        Ok(TaskStep::Ask {
            actor: self.actor.clone(),
            body: self.request.to_bytes()?,
            after_ms,
        })
    }

    /// Asks the holder of the claim at this place, or with none left, the actor to commit with them all.
    fn ask_holder(&mut self, at: usize) -> Result<TaskStep, MachineError> {
        let Some(one) = self.named.get(at) else {
            self.asked = Asked::Commit;
            let grants = self.named.iter().map(|one| one.claim.clone()).collect();
            return Ok(TaskStep::Ask {
                actor: self.actor.clone(),
                body: self.request.granted(grants)?,
                after_ms: 0,
            });
        };
        let asking = ClaimRequest {
            claim: one.claim.clone(),
            claiming: self.actor.clone(),
            holder: one.holder.clone(),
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
            ClaimAnswer::Taken { by, .. } => {
                let Some(one) = self.named.get(at) else {
                    return Err(MachineError(format!("an answer for no claim the task named, at {at}")));
                };
                let (record, key) = (one.record.clone(), one.key.clone());
                self.ask_actor(Asked::Confirming { record, key, by }, 0)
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
            Asked::Confirming { record, key, by } => {
                let reply = MoveReply::from_bytes(reply)?;
                if !matches!(
                    reply,
                    MoveReply::Refused {
                        reason: RefusedFor::NeedsClaims { .. }
                    }
                ) {
                    return Ok(TaskStep::Answer(reply));
                }
                let holding = id_held_by(&record, &by);
                let read = ReadRequest {
                    record,
                    id: holding.clone(),
                    principal: self.request.principal().clone(),
                };
                let step = TaskStep::Ask {
                    actor: by,
                    body: read.to_bytes()?,
                    after_ms: 0,
                };
                self.asked = Asked::Naming { key, by: holding };
                Ok(step)
            }
            Asked::Naming { key, by } => {
                let ended = read_outcome(by.as_str(), CallEnded::Replied(reply));
                let may_read = matches!(ended, ReadOutcome::Found { .. });
                Ok(held(key, may_read.then_some(by)))
            }
        }
    }

    /// What it last asked was not answered, and may have run. Only the move's own asks leave its end unknown: with the
    /// conflict known and only who may be named missing, it names no one.
    pub fn not_heard(&mut self) -> TaskStep {
        match &self.asked {
            Asked::Naming { key, .. } => held(key.clone(), None),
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
