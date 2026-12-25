//! One move, one commit row (S-COMMIT-01), checked at the position it fills (S-LOG-01).
//!
//! [`MoveMachine`] takes a [`MoveRequest`], folds the actor's log in the transaction it runs in, runs the
//! one step (`temper_step::step`) on exactly that, and appends what the step decided as one
//! [`CommitRecord`], at the position after the log's last, under [`LOG_PREFIX`](crate::log::LOG_PREFIX). A
//! machine holds no state of the actor between runs, so a move is never decided on anything older than the
//! position it fills. A refused request writes nothing and answers [`MoveReply::Refused`], with why in
//! [`RefusedFor`], the rule's name when a rule refused it (S-VERIFY-06), and the last position of the log
//! it was decided on. A refused kernel move has no caller to answer, so it commits a row with its cause and
//! why and no record. A [`KernelMove`] is one append too, as the platform. A [`ReadRequest`] folds the log
//! the same way, writes nothing, and answers what that fold holds (S-COMMIT-02).
//!
//! Nothing here ever works a commit out again. The fold takes each record as its commits stored it, under
//! whichever bundle serves now, and only a field no commit of it ever held reads as this bundle declares it
//! starts, and that is not written back (S-COMMIT-05). Who a fire acts as, what it takes and which commit
//! armed it all come from that commit.
//!
//! That row is the whole move. The timers it arms or cancels are set in the same transaction and are in the
//! row, so the seam's timer is never without its commit. Its intents and messages are only in the row, and
//! whoever delivers them reads them there. A timer's fire is a move too: one row, under the identity and the
//! key its arming stored, and that row says the arming is spent, so neither it nor any later row names that
//! timer as next due. A delivery only wakes the machine: it fires only an arming the log holds live and only
//! once commit time has reached its due time, in the transaction of the fire's own commit, so a repeat finds
//! nothing to fire (S-WORK-02). A timer the host gave up on ends in one `GiveUp` commit, valid like a fire
//! (S-WORK-03). A machine is made with the app's transition table, and a host makes one through
//! [`MachineFrom`], which a [`MoveTable`] tells which table and bundle to serve, or through
//! [`ServedMachine`](crate::served::ServedMachine), which its host tells what its node was started with for its app.
//!
//! A caller's write is answered from the dedup index the same fold gives, before anything reads the move, so a
//! repeat of a committed write gets its first receipt (S-COMMIT-03, see [`dedup`](crate::dedup)).
//!
//! A refused caller's reply also holds what that caller reads of it (S-POLICY-06, see [`refusal`](crate::refusal)):
//! the same request is put to the step and the authorizer once more on the same log, which names what decided it and says
//! whether this caller may make the move at all, and so may hear what the record's state had to do with it.
//!
//! A commit that leaves an intent or a message also sets the actor's one wake-up behind pending work in its transaction,
//! and whatever holds the actor then carries that work out from the log and from nothing else ([`delivery`]).
//!
//! An outside effect (S-WORK-07) is stored in the commit that asks it, with its key and its label, and that same
//! wake-up is set in that same transaction (S-WORK-01). What happens to it after that is what a node-local task asks
//! of this machine, in [`EffectAsk`](crate::effects::EffectAsk), and each step of it is a commit here, the outcome's
//! being the declared move it feeds, so a replay folds them and never performs the call again.
//!
//! A move that gives a value of a declared unique key commits only while holding its claim (S-COMMIT-04, see
//! [`claims`](crate::claims)), and a registry actor is this same machine.
//!
//! What other units build on this: a refused kernel move takes no declared path of its own, is charged no budget and
//! keeps no count (S-WORK-09).

mod checkpoint;
pub(crate) use checkpoint::CheckpointForm;
use checkpoint::Inline;
pub use checkpoint::{
    checkpoint_again, checkpoint_of, checkpoint_position, dedup_bucket_entries, dedup_bucket_row, dedup_buckets_after,
    dedup_buckets_of,
};
mod delivery;
pub(crate) use delivery::GrantCopy;
pub mod index;
mod trim;

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::cmp::Ordering;
use core::marker::PhantomData;

use temper_ir::encoding::write_u64;
use temper_ir::errors::InputError;
use temper_ir::json::{field_keeping_text, key_as_its_type};
use temper_ir::kinds::action::{Action, Sources};
use temper_ir::kinds::converter::Converter;
use temper_ir::kinds::integration::Destination;
use temper_ir::kinds::module::ModuleForm;
use temper_ir::kinds::policy::{AppPart, Policy};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::kinds::record::KERNEL_COMMIT_ACTION;
use temper_ir::kinds::{App, Sentence};
use temper_ir::limits::{
    CHAIN_RANGE_COMMITS, CLAIM_CHECK_AFTER, Caps, Count, EFFECT_WAKE_AFTER, HELD_LOOK_AGAIN, Milliseconds,
    TIMER_DELIVERY_RETRIES,
};
use temper_ir::schema::{InputKey, InputRefusal, InputRefusalReason, InputSchema, InputSource, ServerValues};
use temper_ir::values::{Blob, Int, Name, OpaqueId, Text, Time, Value};
/*@ use temper_ir::values::{lemma_place_grows, magnitude_of, place}; @*/
use temper_step::authorized::{
    Authorized, AuthorizedMove, NotAuthorized, PolicySide, WriteAsked, WriteRecord, authorize,
};
use temper_step::{ActorRecords, Move, Moved, Planned, Refusal, StepOutcome, TransitionTable, step, step_on_message};

use crate::asked::{AskedAnswer, AskedMove};
use crate::asks::is_a_callers_key;
use crate::caller::CauseStanding;
use crate::chain::{CommitRange, chain_head, head_at, head_before, range_bytes};
use crate::claims::{
    ClaimAnswer, ClaimCheck, ClaimDecision, ClaimFact, ClaimParts, ClaimRequest, ClaimRuling, ClaimWake, ClaimsSoFar,
    GrantedMove, KeyChanges, WhoClaimed, WhoHolds, actor_name, actor_name_of, actor_of_record, claim_commit_key,
    claim_id, gives_up, is_actor_of, key_changes, names_a_registry,
};
use crate::dedup::{
    DedupEntry, Mark, bucket_of, fingerprint, follow_on_key, give_up_key, is_minted_form, kernel_move_key, move_digest,
};
use crate::effects::{
    AskedEffect, AttemptEnd, AttemptHeard, EffectAsk, EffectEntry, EffectOutcome, EffectWork, EffectsSoFar, GoAhead,
    WAKE_TIMER, WaitingEffect, Working, deadline_of, decode_answer, destination_named, effect_key_text,
    effect_step_key, put_effects, put_input, read_effects, read_input,
};
use crate::facts::{CallerKey, Fact, TraceContext};
use crate::history::{HistoryReply, HistoryRequest, history_page};
use crate::keys::bytes_of_hex;
use crate::log::{
    LOG_PREFIX, Reader, SchemaRead, SinceCheckpoint, checkpoint_due, commit_row_at, commit_rows, commit_rows_from,
    log_key, malformed, put_bytes, put_count, put_list, put_option, put_position, put_schema_version, put_text,
    read_follow_on, read_optional, read_position, read_value, write, write_follow_on, write_optional, write_value,
};
use crate::module_call::{
    AskedModule, CallLimits, CallsSoFar, EgressEntry, EgressGoAhead, EgressHeard, EgressReply, EgressRequest,
    FailedCall, ModuleEnded, ModuleEntry, WaitingCall, answer_as_input, egress_call_key, put_egress_journal,
    put_modules, read_egress_journal, read_modules,
};
use crate::moved::MoveTold;
use crate::outcome::{CallEnded, FailureCode, ReadOutcome, ReadReply, ReadRequest, read_outcome};
use crate::outside::{Journaled, OutsideChange, journaled_in};
use crate::platform::{PlatformMachine, cause_standing, written};
use crate::policy::{Authority, Authorizer, AuthorizerFactory, DecidedBy, PartRequest, PolicyAnswer, PolicyRequest};
use crate::read::{
    AuthorizedRead, GuardRead, Minted, ReadAt, ReadOfNothing, StoredRecord, UnderPolicy, decided_read,
    decided_read_of_nothing, guard_may_read, read_of_nothing,
};
use crate::read_models::{Kept, dedup_bucket_key, latest_checkpoint, store_rows_of, tail_from};
use crate::refusal::{self, TypedRefusal, put_told, read_told};
use crate::scope::{AppId, RunningScope};
use crate::served::ServedMachine;
use crate::served::{LoadedBundle, share_bundle};
use crate::snapshot::{ActorSnapshot, SnapshotAsk, SnapshotReply};
use crate::start::{BundleUnreadable, NotRecovered, NothingStored, ReadAnswer, StartFailure};
use crate::status::Missed;
use crate::{ActorMachine, DueTimer, MachineError, MakesMachine, Txn};
use delivery::Pending;

/*@ data { @*/

/// How far a decision read one platform log (S-LOG-11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlatformPosition {
    pub log: String,
    pub position: u64,
}

/*@ } @*/

impl PlatformPosition {
    pub(crate) fn put(positions: &[Self], out: &mut Vec<u8>) -> Result<(), InputError> {
        put_count(positions.len(), out);
        for one in positions {
            put_text(&one.log, out)?;
            write_u64(one.position, out);
        }
        Ok(())
    }

    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Vec<Self>, InputError> {
        let positions = reader.many(|reader| {
            Ok(Self {
                log: reader.text()?,
                position: reader.number()?,
            })
        })?;
        Ok(positions)
    }
}

/// The roles a capped agent was hired for, as its move request carries them: a list of names, or the request is
/// malformed.
fn hired_roles(roles: &Value) -> Result<Vec<Name>, InputError> {
    let malformed = || malformed("the roles an agent was hired for");
    let Value::List(roles) = roles else {
        return Err(malformed());
    };
    let role = |role: &Value| {
        if let Value::Text(text) = role {
            Name::parse(text)
        } else {
            Err(malformed())
        }
    };
    roles.iter().map(role).collect()
}

/// The variant a move request's input as asked goes past its set as (`MoveRequest::asked`).
const ASKED: &str = "asked";

/// A move request's input as asked, as one value: the `asked` variant holding each key and its value in order.
fn asked_value(asked: &[(String, Value)]) -> Result<Value, InputError> {
    let pairs = asked
        .iter()
        .map(|(key, value)| Value::List(alloc::vec![Value::Text(Text::new(key)), value.clone()]));
    Ok(Value::Sum {
        variant: Name::parse(ASKED)?,
        payload: Some(Box::new(Value::List(pairs.collect()))),
    })
}

/// Whether this value past a move request's set is its input as asked.
fn is_asked(value: &Value) -> bool {
    matches!(value, Value::Sum { variant, .. } if variant.as_str() == ASKED)
}

/// The input as asked that `asked_value` made this value of.
fn asked_input(asked: &Value) -> Result<Vec<(String, Value)>, InputError> {
    let malformed = || malformed("a move request's input as asked");
    let Value::Sum {
        payload: Some(pairs), ..
    } = asked
    else {
        return Err(malformed());
    };
    let Value::List(pairs) = pairs.as_ref() else {
        return Err(malformed());
    };
    let pair = |pair: &Value| {
        let Value::List(pair) = pair else {
            return Err(malformed());
        };
        let [Value::Text(key), value] = pair.as_slice() else {
            return Err(malformed());
        };
        Ok((String::from(key.as_str()), value.clone()))
    };
    pairs.iter().map(pair).collect()
}

/// What a caller asks of an actor: one move on one of its records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveRequest {
    /// The record type whose action it asks: an action is named by its record type and its name, as the URL
    /// `<Set>('<id>')/App.<Action>` carries both (S-IR-05, decision 191 (o)).
    pub set: Name,
    pub action: Name,
    /// The record it moves, or for an initial action, the one it makes.
    pub record: OpaqueId,
    /// The caller's keys as sent, which the action's schema has not read yet.
    pub input: Vec<(String, Value)>,
    /// Who it runs as, from the credential the authenticator verified.
    pub principal: Principal,
    /// The caller's idempotency key, which the commit keeps (S-COMMIT-03). A timer's fire carries which arming it
    /// is, and commits under the key that arming stored, which it reads there.
    pub key: String,
    /// The request's trace context as it came in, which the commit keeps.
    pub trace_context: Vec<u8>,
    /// How far the decision to let this request in read each platform log.
    pub platform_positions: Vec<PlatformPosition>,
    /// On a blob field's upload route only, the hash and size the kernel computed from the bytes it stored, which the
    /// action's stored-bytes key takes (S-READ-08). No caller gives it.
    pub stored_bytes: Option<Blob>,
    /// The roles its caller, an agent acting for a person, was hired for, from its credential (S-AUTH-08): the move is
    /// permitted only by a statement naming one of them that its person holds. It goes on no follow-on, fire or
    /// delivery, so the cap is checked at the authorizer only. None is no cap.
    pub only_roles: Option<Vec<Name>>,
    /// Whether its cause may change an app itself (S-AUTH-02): a request's, as its credential verified; a follow-on's,
    /// its commit's.
    pub standing: CauseStanding,
    /// The input as it was asked, when a person named by subject in it is in no `User` input of the bundle the authorizer
    /// read: each such `{"subject": ...}` stands as the id the authorizer turns that person into, as a `User` input's does.
    /// A repeat is matched by it (S-COMMIT-03), so a retry whose subject the authorizer turns otherwise, as across a deploy
    /// that retypes the input, is the same write. No caller gives it.
    pub asked: Option<Vec<(String, Value)>>,
}

impl MoveRequest {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = alloc::vec![b'm'];
        write(&self.action, &mut out)?;
        write(&self.record, &mut out)?;
        put_input(&self.input, &mut out)?;
        write(&self.principal, &mut out)?;
        put_text(&self.key, &mut out)?;
        put_bytes(&self.trace_context, &mut out)?;
        PlatformPosition::put(&self.platform_positions, &mut out)?;
        // Last, so that what names a move's record after its kind and its action still does.
        write(&self.set, &mut out)?;
        // Only an upload's request, one asked otherwise than its input, or a capped agent's goes on past its set
        // before its standing. Each is a kind of value of its own (a blob, the `asked` variant, a list, a word), so
        // each reads back by what it is.
        if let Some(blob) = &self.stored_bytes {
            write_value(&Value::Blob(blob.clone()), &mut out)?;
        }
        if let Some(asked) = &self.asked {
            write_value(&asked_value(asked)?, &mut out)?;
        }
        // And only a capped agent's after that, as a list, so a node before the cap refuses it rather than drop it.
        if let Some(roles) = &self.only_roles {
            let roles = roles.iter().map(|role| Value::Text(role.as_str().into()));
            write_value(&Value::List(roles.collect()), &mut out)?;
        }
        // Last of all, as a value of its own kind, so a form written before it, which a timer's stored fire may hold,
        // still reads: as a cause that may not change apps.
        write_value(&self.standing.as_value(), &mut out)?;
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        reader.kind(b'm', "a move request's kind")?;
        let action = reader.name()?;
        let record = reader.id()?;
        let input = read_input(&mut reader)?;
        let principal = reader.read()?;
        let key = reader.text()?;
        let trace_context = reader.bytes()?;
        let platform_positions = PlatformPosition::read(&mut reader)?;
        let set = reader.name()?;
        // After its set, each a value of its own kind: an upload's stored bytes, a capped agent's roles, then its cause's
        // standing. A form written before the standing ends without it, and reads as a cause that may not change apps.
        let mut past_its_set = Vec::new();
        while reader.finished().is_err() {
            past_its_set.push(read_value(&mut reader)?);
        }
        let mut past_its_set = past_its_set.into_iter().peekable();
        let stored_bytes = past_its_set.next_if(|value| matches!(value, Value::Blob(_)));
        let stored_bytes = stored_bytes.and_then(|value| {
            if let Value::Blob(blob) = value {
                Some(blob)
            } else {
                None
            }
        });
        let asked = past_its_set
            .next_if(is_asked)
            .map(|asked| asked_input(&asked))
            .transpose()?;
        let only_roles = past_its_set
            .next_if(|value| matches!(value, Value::List(_)))
            .map(|roles| hired_roles(&roles))
            .transpose()?;
        let standing = match past_its_set.next() {
            None => CauseStanding::MayNot,
            Some(Value::Text(word)) => CauseStanding::of_word(word.as_str())?,
            Some(_) => return Err(malformed("what a move request holds after its set").into()),
        };
        if past_its_set.next().is_some() {
            return Err(malformed("a move request past its cause's standing").into());
        }
        Ok(Self {
            set,
            action,
            record,
            input,
            principal,
            key,
            trace_context,
            platform_positions,
            stored_bytes,
            only_roles,
            standing,
            asked,
        })
    }

    /// The key this commit keeps, built here for every kind of commit but a fire of an arming, whose key is
    /// stored. Only a request's is a caller's, so no caller can send one of the kernel's.
    fn commit_key(&self, cause: CommitCause) -> Result<CommitKey, InputError> {
        Ok(match cause {
            CommitCause::Move(Cause::Request) => {
                let key = CallerKey::parse(&self.key).ok_or(InputError::Malformed {
                    reading: "a caller's key",
                })?;
                CommitKey::of_caller(&key)
            }
            CommitCause::Move(_) => CommitKey::Kernel(self.key.clone().into_bytes()),
            CommitCause::Kernel(cause) => kernel_move_key(&KernelMove { cause }),
        })
    }
}

/// What a route asks of a record's actor: a move or a conditional one, under the set its path names, which it picked this
/// actor by. A route holds no app's table, so the machine that holds the one its moves run under holds the set to the
/// record its action moves, in the transaction that decides the move (S-COMMIT-04).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskedOfASet {
    pub set: Name,
    /// The form of the move it asks.
    pub asked: Vec<u8>,
}

impl AskedOfASet {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = alloc::vec![b'j'];
        write(&self.set, &mut out)?;
        put_bytes(&self.asked, &mut out)?;
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        reader.kind(b'j', "what a route asks of a set")?;
        let set = reader.name()?;
        let asked = reader.bytes()?;
        reader.finished()?;
        Ok(Self { set, asked })
    }

    /// The move it asks.
    pub(crate) fn request(&self) -> Result<MoveRequest, MachineError> {
        if self.asked.first() == Some(&b'c') {
            return Ok(Conditional::from_bytes(&self.asked)?.request);
        }
        MoveRequest::from_bytes(&self.asked)
    }
}

/// A write with what a caller may make it depend on (S-READ-03). A repeat of a committed move's key gets its
/// first receipt before either is read (S-COMMIT-03).
///
/// The pin is not read yet: what the served version breaks is refused by its schema, and naming what changed is
/// S-READ-03's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conditional {
    pub request: MoveRequest,
    /// If-Match: the position of the record's log the caller saw, past which the write is a typed conflict.
    pub if_match: Option<u64>,
    /// The hash of the bundle the request was built for.
    pub pinned: Option<String>,
    /// The position of its app's control log its front read the pointer at, which it was built under: a holder that
    /// serves an older deploy runs no move of it (DST findings 296). Zero names no deploy, so no holder is behind it.
    pub under: u64,
}

impl Conditional {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = alloc::vec![b'c'];
        match self.if_match {
            Some(position) => {
                out.push(1);
                write_u64(position, &mut out);
            }
            None => out.push(0),
        }
        put_option(self.pinned.as_deref(), &mut out, put_text)?;
        write_u64(self.under, &mut out);
        put_bytes(&self.request.to_bytes()?, &mut out)?;
        Ok(out)
    }

    /// Its form has one version, and nothing reads another: it is asked, never journaled, stored or put in a delivery
    /// (a front's write task, `crate::claims::ClaimedMove`, which dies with its node, builds it, and its actor reads it).
    /// Its form gained `under` on 27 November 2026 with no reader for the form before it: it is asked, never journaled,
    /// stored or put in a delivery, and every V2 deployment runs one node per sandbox and restarts as a whole, so no node
    /// on an older kernel hears it. A rollout that restarts a cluster's nodes one at a time needs that reader first.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let (mut reader, if_match, pinned, under) = Self::head_of(bytes)?;
        let request = MoveRequest::from_bytes(&reader.bytes()?)?;
        reader.finished()?;
        Ok(Self {
            request,
            if_match,
            pinned,
            under,
        })
    }

    /// What comes before its move: what it depends on and the position it was built under, with the reader at its move.
    fn head_of(bytes: &[u8]) -> Result<(Reader<'_>, Option<u64>, Option<String>, u64), MachineError> {
        let mut reader = Reader::over(bytes);
        reader.kind(b'c', "a conditional write's kind")?;
        let if_match = reader.optional(Reader::number)?;
        let pinned = reader.optional(Reader::text)?;
        let under = reader.number()?;
        Ok((reader, if_match, pinned, under))
    }
}

/// The position of its app's control log a caller's write was built under (`Conditional::under`): of a conditional
/// write, asked of its record's set or not, a move asked about (`AskedMove`) or one with its claims (`GrantedMove`), read
/// with no more of it than that, of a hold's or serve's kernel move (`KernelCause::Hold`), and of a caller's single or
/// history read (`ReadRequest::under`). Zero, which names no deploy, for every other request.
#[must_use]
pub fn built_under(request: &[u8]) -> u64 {
    let of_a_set = AskedOfASet::from_bytes(request).ok();
    let asked = of_a_set.as_ref().map_or(request, |of_a_set| of_a_set.asked.as_slice());
    let under = match asked.first() {
        Some(b'c') => Conditional::head_of(asked).map(|(_, _, _, under)| under),
        Some(b'a') => AskedMove::head_of(asked).map(|(_, _, under)| under),
        Some(b'g') => GrantedMove::head_of(asked).map(|(_, under)| under),
        Some(b'k') => KernelMove::from_bytes(asked).map(|moved| moved.cause.under()),
        Some(b'r') => ReadRequest::from_bytes(asked).map(|read| read.under),
        Some(b'h') => HistoryRequest::from_bytes(asked).map(|read| read.under),
        _ => return 0,
    };
    under.unwrap_or(0)
}

/*@ data { @*/

/// Why the kernel makes a commit on its own (S-AUTH-07). More kinds come with the units that make them:
/// a deploy, the first start and a decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum KernelCause {
    /// A bookkeeping commit about the move at this position of this actor's log.
    Move { position: u64 },
    /// A bookkeeping commit about this period.
    Period { period: u64 },
    /// A `GiveUp` commit: the host gave up on the timer armed at this position of this actor's log, and this
    /// consumes that arming (S-WORK-03).
    GiveUp { arming: u64 },
    /// A commit about a claim (S-COMMIT-04): its key names the claim, and its facts say what became of it.
    Claim,
    /// A commit of what a converter makes of this actor's records, under the deploy at this position of the
    /// control actor's log (S-EVOLVE-03).
    Conversion { deploy: u64 },
    /// A commit of an app's index actor, at this position of its log, of the copies a feed brought that are newer than
    /// the ones it held (S-READ-04).
    Index { at: u64 },
    /// A commit under the hold or serve at this position of the control actor's log, which its pass takes to every
    /// actor of the app (S-EVOLVE-15): a node that runs the actor after has adopted that position, or waits until it
    /// has.
    Hold { at: u64 },
}

/*@ } @*/

impl KernelCause {
    /// The position of the control log a move of this cause is built under, which its node adopts before it runs:
    /// zero, which names none, but for a hold's or serve's.
    const fn under(self) -> u64 {
        match self {
            Self::Hold { at } => at,
            Self::Move { .. }
            | Self::Period { .. }
            | Self::GiveUp { .. }
            | Self::Claim
            | Self::Conversion { .. }
            | Self::Index { .. } => 0,
        }
    }

    fn put(self, out: &mut Vec<u8>) {
        match self {
            Self::Move { position } => {
                out.push(b'm');
                write_u64(position, out);
            }
            Self::Period { period } => {
                out.push(b'p');
                write_u64(period, out);
            }
            Self::GiveUp { arming } => {
                out.push(b'g');
                write_u64(arming, out);
            }
            Self::Claim => out.push(b'c'),
            Self::Conversion { deploy } => {
                out.push(b'v');
                write_u64(deploy, out);
            }
            Self::Index { at } => {
                out.push(b'x');
                write_u64(at, out);
            }
            Self::Hold { at } => {
                out.push(b'h');
                write_u64(at, out);
            }
        }
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        match reader.byte()? {
            b'm' => Ok(Self::Move {
                position: reader.number()?,
            }),
            b'p' => Ok(Self::Period {
                period: reader.number()?,
            }),
            b'g' => Ok(Self::GiveUp {
                arming: reader.number()?,
            }),
            b'c' => Ok(Self::Claim),
            b'v' => Ok(Self::Conversion {
                deploy: reader.number()?,
            }),
            b'x' => Ok(Self::Index { at: reader.number()? }),
            b'h' => Ok(Self::Hold { at: reader.number()? }),
            _ => Err(malformed("why the kernel made a commit")),
        }
    }
}

/// What a node-local task asks of an actor: a commit the kernel makes on its own (S-COMMIT-01).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KernelMove {
    pub cause: KernelCause,
}

impl KernelMove {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = alloc::vec![b'k'];
        self.cause.put(&mut out);
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(bytes);
        reader.kind(b'k', "a kernel move")?;
        let cause = KernelCause::read(&mut reader)?;
        reader.finished()?;
        Ok(Self { cause })
    }
}

/*@ data { @*/

/// A claim's id: a digest of the claiming actor, the key, the holder actor, the slot, the epoch and the position
/// (S-COMMIT-04), so a resend is the same claim, a new attempt a new one, and a grant for one slot is never taken
/// for a move on another.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ClaimId(String);

impl ClaimId {
    /// The claim this digest's text names.
    pub(crate) const fn of_digest(text: String) -> Self {
        Self(text)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What a holder actor keeps one claim on: a value of a unique key, only sealed as the record's field is.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Slot(pub Vec<u8>);

/// One claim a move needs: which one, from which holder actor, on which slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeededClaim {
    pub claim: ClaimId,
    pub holder: String,
    /// The record type and unique key it is a value of, which a conflict names.
    pub record: Name,
    /// The record the move gives the value to, which its holder actor keeps with the claim.
    pub id: OpaqueId,
    pub key: Name,
    pub slot: Slot,
}

/*@ } @*/

/*@ verus! { @*/

/// Why a move did not happen, as a reply says it and a commit row holds it: the step's [`Refusal`] in a
/// form that leaves the kernel, an error's text naming where it stopped and no value (C-03).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefusedFor {
    UndeclaredAction,
    /// The request names an id no record can have (S-IR-05), and no store was asked.
    InvalidId,
    /// The action's schema refused the input, before the step.
    BadInput {
        why: String,
    },
    RecordExists,
    NoSuchRecord,
    WrongStatus,
    Guard {
        sentence: Sentence,
    },
    NoSuchChild {
        record: Name,
    },
    ChildExists {
        record: Name,
    },
    /// The move would write a record of this type whose id names another actor, as a spawn under another record's id
    /// does: a record is committed in the actor its id names, so it writes nothing (S-COMMIT-04, DST findings 155).
    ChildOfAnother {
        record: Name,
    },
    /// The next records would break this rule (S-VERIFY-06).
    RuleBroken {
        rule: Name,
        sentence: Sentence,
    },
    /// This rule could not be read on the next records, which never counts as holding.
    RuleUnreadable {
        rule: Name,
        why: String,
    },
    /// One of the action's declared effects could not be applied, named by what it writes: the field a
    /// set sets, or the record a spawn makes (S-COMMIT-02).
    EffectCannotApply {
        effect: Name,
    },
    CouldNotRun {
        why: String,
    },
    /// The move gives a value of a declared unique key, so a node-local task must claim it first. It wrote
    /// nothing, and these are the claims, at this epoch and this position of the log (S-COMMIT-04).
    NeedsClaims {
        epoch: u64,
        position: u64,
        claims: Vec<NeededClaim>,
    },
    /// Another record holds this value of this unique key: the typed conflict, naming that record when the
    /// caller may read it, and every record is untouched (S-COMMIT-04).
    KeyHeld {
        key: Name,
        by: Option<OpaqueId>,
    },
    /// The move ran out of attempts as its position kept moving: a typed retryable outcome, a 503 to the caller
    /// (S-COMMIT-04, `temper_ir::limits::MOVE_ATTEMPTS`).
    DispatchTransient,
    /// The app's policy decided, and it did not permit (S-POLICY-02).
    PolicyRefused,
    /// The app's policy could not decide: an evaluation error or an exhausted budget. It is distinct from a
    /// refusal, and never a permit (S-AUTH-11).
    EngineError {
        why: String,
    },
    /// It came with no idempotency key, or with one past the limit, which counts as none (S-COMMIT-03).
    NoKey,
    /// Its key already names another write on this actor: another action, other params or another principal
    /// (S-COMMIT-03). It says no more, since the first write may not be this caller's to read.
    KeyConflict,
    /// Its record has moved past the position its If-Match names (S-READ-03).
    RecordMoved,
    /// Its app is held (S-EVOLVE-15): a caller's move waits for the platform to serve it again. Only a caller's request
    /// is refused for it, and a refused request commits nothing (S-COMMIT-02), so no row holds it.
    AppHeld,
}

/*@ } @*/

impl RefusedFor {
    /// Its code, the one word a caller's answer and the holder's told move both say it by.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::UndeclaredAction => "undeclared_action",
            Self::InvalidId => "invalid_id",
            Self::BadInput { .. } => "bad_input",
            Self::RecordExists => "record_exists",
            Self::NoSuchRecord => "no_such_record",
            Self::WrongStatus => "wrong_status",
            Self::Guard { .. } => "guard",
            Self::NoSuchChild { .. } => "no_such_child",
            Self::ChildExists { .. } => "child_exists",
            Self::ChildOfAnother { .. } => "child_of_another",
            Self::RuleBroken { .. } => "rule_broken",
            Self::RuleUnreadable { .. } => "rule_unreadable",
            Self::EffectCannotApply { .. } => "effect",
            Self::CouldNotRun { .. } => "could_not_run",
            Self::NoKey => "no_idempotency_key",
            Self::KeyConflict => "key_conflict",
            Self::RecordMoved => "record_moved",
            Self::AppHeld => "app_held",
            Self::PolicyRefused => "not_allowed",
            Self::EngineError { .. } | Self::NeedsClaims { .. } => "unavailable",
            Self::DispatchTransient => "DispatchTransient",
            Self::KeyHeld { .. } => "key_held",
        }
    }
}

impl From<Refusal> for RefusedFor {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::UndeclaredAction => Self::UndeclaredAction,
            Refusal::RecordExists => Self::RecordExists,
            Refusal::NoSuchRecord => Self::NoSuchRecord,
            Refusal::WrongStatus => Self::WrongStatus,
            Refusal::Guard { sentence } => Self::Guard { sentence },
            Refusal::NoSuchChild { record } => Self::NoSuchChild { record },
            Refusal::ChildExists { record } => Self::ChildExists { record },
            Refusal::RuleBroken { rule, sentence } => Self::RuleBroken { rule, sentence },
            Refusal::RuleUnreadable { rule, why } => Self::RuleUnreadable {
                rule,
                why: format!("{why:?}"),
            },
            Refusal::EffectCannotApply { effect } => Self::EffectCannotApply { effect },
            Refusal::CouldNotRun(why) => Self::CouldNotRun {
                why: format!("{why:?}"),
            },
        }
    }
}

/*@ verus! { @*/

/*@
/// Whether a caller refused for this hears how far its log has come: not when the policy stopped it or couldn't
/// decide, since that says nothing but what the policy says (decision 99).
pub open spec fn says_how_far(reason: RefusedFor) -> bool {
    !(reason is PolicyRefused || reason is EngineError)
}
@*/

impl RefusedFor {
    /// Does a caller refused for this hear how far its log has come? Not when the policy stopped it or couldn't decide:
    /// that says nothing but what the policy says (decision 99).
    pub(crate) const fn says_how_far_its_log_is(&self) -> bool /*@ named says @*/
    /*@ ensures says == says_how_far(*self), @*/ {
        !matches!(self, Self::PolicyRefused | Self::EngineError { .. })
    }
}

/*@ } @*/

impl RefusedFor {
    pub(crate) fn write(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        let (tag, name, text, sentence) = match self {
            Self::UndeclaredAction => (b'u', None, None, None),
            Self::InvalidId => (b'v', None, None, None),
            Self::BadInput { why } => (b'i', None, Some(why), None),
            Self::RecordExists => (b'e', None, None, None),
            Self::NoSuchRecord => (b'n', None, None, None),
            Self::WrongStatus => (b's', None, None, None),
            Self::Guard { sentence } => (b'g', None, None, Some(sentence)),
            Self::NoSuchChild { record } => (b'c', Some(record), None, None),
            Self::ChildExists { record } => (b'x', Some(record), None, None),
            Self::ChildOfAnother { record } => (b'o', Some(record), None, None),
            Self::RuleBroken { rule, sentence } => (b'r', Some(rule), None, Some(sentence)),
            Self::RuleUnreadable { rule, why } => (b'R', Some(rule), Some(why), None),
            Self::EffectCannotApply { effect } => (b'E', Some(effect), None, None),
            Self::CouldNotRun { why } => (b'f', None, Some(why), None),
            Self::DispatchTransient => (b'D', None, None, None),
            Self::NeedsClaims {
                epoch,
                position,
                claims,
            } => {
                out.push(b'N');
                write_u64(*epoch, out);
                write_u64(*position, out);
                put_list(claims, out, |one, out| {
                    put_text(one.claim.as_str(), out)?;
                    put_text(&one.holder, out)?;
                    put_text(one.record.as_str(), out)?;
                    put_text(one.id.as_str(), out)?;
                    put_text(one.key.as_str(), out)?;
                    put_bytes(&one.slot.0, out)
                })?;
                return Ok(());
            }
            Self::KeyHeld { key, by } => {
                out.push(b'H');
                put_text(key.as_str(), out)?;
                put_option(by.as_ref().map(|by| by.as_str()), out, put_text)?;
                return Ok(());
            }
            Self::PolicyRefused => (b'p', None, None, None),
            Self::EngineError { why } => (b'P', None, Some(why), None),
            Self::NoKey => (b'K', None, None, None),
            Self::KeyConflict => (b'C', None, None, None),
            Self::RecordMoved => (b'M', None, None, None),
            Self::AppHeld => (b'h', None, None, None),
        };
        out.push(tag);
        if let Some(name) = name {
            write(name, out)?;
        }
        if let Some(text) = text {
            put_text(text, out)?;
        }
        if let Some(sentence) = sentence {
            write(&sentence.0, out)?;
        }
        Ok(())
    }

    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Ok(match reader.byte()? {
            b'u' => Self::UndeclaredAction,
            b'v' => Self::InvalidId,
            b'i' => Self::BadInput { why: reader.text()? },
            b'e' => Self::RecordExists,
            b'n' => Self::NoSuchRecord,
            b's' => Self::WrongStatus,
            b'g' => Self::Guard {
                sentence: Sentence(reader.read()?),
            },
            b'c' => Self::NoSuchChild { record: reader.name()? },
            b'x' => Self::ChildExists { record: reader.name()? },
            b'o' => Self::ChildOfAnother { record: reader.name()? },
            b'r' => Self::RuleBroken {
                rule: reader.name()?,
                sentence: Sentence(reader.read()?),
            },
            b'R' => Self::RuleUnreadable {
                rule: reader.name()?,
                why: reader.text()?,
            },
            b'E' => Self::EffectCannotApply { effect: reader.name()? },
            b'f' => Self::CouldNotRun { why: reader.text()? },
            b'D' => Self::DispatchTransient,
            b'N' => {
                let epoch = reader.number()?;
                let position = reader.number()?;
                let claims = reader.many(|reader| {
                    Ok(NeededClaim {
                        claim: ClaimId::of_digest(reader.text()?),
                        holder: reader.text()?,
                        record: reader.name()?,
                        id: reader.id()?,
                        key: reader.name()?,
                        slot: Slot(reader.bytes()?),
                    })
                })?;
                Self::NeedsClaims {
                    epoch,
                    position,
                    claims,
                }
            }
            b'H' => Self::KeyHeld {
                key: reader.name()?,
                by: if reader.present()? { Some(reader.id()?) } else { None },
            },
            b'p' => Self::PolicyRefused,
            b'P' => Self::EngineError { why: reader.text()? },
            b'K' => Self::NoKey,
            b'C' => Self::KeyConflict,
            b'M' => Self::RecordMoved,
            b'h' => Self::AppHeld,
            _ => {
                return Err(malformed("why a move was refused"));
            }
        })
    }
}

/*@ verus! { @*/

/// What a move answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MoveReply {
    /// It committed, at this position of the actor's log.
    Applied { position: u64 },
    /// A repeat of the write that committed at this position: its first receipt, marked as replayed
    /// (S-COMMIT-03).
    Replayed { position: u64 },
    /// It did not happen, and no record changed.
    Refused { reason: RefusedFor },
    /// A caller's write stopped before its key was looked up, as these words say: its node had not heard its app's
    /// grants, held no bundle for it, or could not read its log or its key. Nothing of its move ran and nothing is
    /// decided, so it says nothing of an earlier try under its key, which only a repeat under that key settles
    /// (S-COMMIT-02, S-COMMIT-03, DST findings 185).
    BeforeItsKey { why: String },
}

impl MoveReply {
    /// What a commit at this position says to whoever asked: it is at this position, or if it refused the move,
    /// why, and nothing else (S-COMMIT-02).
    pub(crate) fn of_commit(position: u64, refused: Option<RefusedFor>) -> Self /*@ named reply @*/
    /*@
        ensures
            match reply {
                Self::Applied { position: filled } => refused is None && filled == position,
                Self::Replayed { .. } => false,
                Self::Refused { reason } => refused == Some(reason),
                Self::BeforeItsKey { .. } => false,
            },
    @*/ {
        match refused {
            Some(reason) => Self::Refused { reason },
            None => Self::Applied { position },
        }
    }
}

/*@ } @*/

impl MoveReply {
    /// Its form. A refusal says after its reason the last position of the log it was decided on, if the log
    /// holds any, since it filled none of its own.
    pub fn to_bytes(&self, decided_on: Option<u64>) -> Result<Vec<u8>, MachineError> {
        self.telling(decided_on, None)
    }

    /// Its form, with what a refused caller reads (S-POLICY-06).
    pub(crate) fn telling(
        &self,
        decided_on: Option<u64>,
        told: Option<&TypedRefusal>,
    ) -> Result<Vec<u8>, MachineError> {
        let mut out = Vec::new();
        match self {
            Self::Refused { reason } => {
                out.push(b'r');
                reason.write(&mut out)?;
                put_position(decided_on, &mut out);
                put_told(told, &mut out)?;
            }
            Self::Applied { position } => {
                out.push(b'a');
                write_u64(*position, &mut out);
            }
            Self::Replayed { position } => {
                out.push(b'p');
                write_u64(*position, &mut out);
            }
            Self::BeforeItsKey { why } => {
                out.push(b'b');
                put_text(why, &mut out)?;
            }
        }
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        Ok(Self::reflecting(bytes)?.0)
    }

    /// A reply, with the last position of the log it reflects: the one it filled, or the one it was decided on.
    pub fn reflecting(bytes: &[u8]) -> Result<(Self, Option<u64>), MachineError> {
        let (reply, position, _) = Self::heard(bytes)?;
        Ok((reply, position))
    }

    /// What a refused caller reads in this reply, if it says.
    pub(crate) fn told_in(bytes: &[u8]) -> Result<Option<TypedRefusal>, MachineError> {
        Ok(Self::heard(bytes)?.2)
    }

    /// The chain head at the position a receipt names, if the reply is one that names it (S-LOG-07).
    pub(crate) fn head_named(bytes: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        let mut reader = Reader::over(bytes);
        match reader.byte()? {
            b'a' | b'p' => {
                reader.number()?;
                let head = head_after(&mut reader)?;
                reader.finished()?;
                Ok(head)
            }
            b'r' | b'b' => Ok(None),
            _ => Err(malformed("a move's reply").into()),
        }
    }

    fn heard(bytes: &[u8]) -> Result<(Self, Option<u64>, Option<TypedRefusal>), MachineError> {
        let mut reader = Reader::over(bytes);
        let reply = match reader.byte()? {
            b'r' => {
                let reason = RefusedFor::read(&mut reader)?;
                let position = read_position(&mut reader)?;
                (Self::Refused { reason }, position, read_told(&mut reader)?)
            }
            b'a' => {
                let position = reader.number()?;
                head_after(&mut reader)?;
                (Self::Applied { position }, Some(position), None)
            }
            b'p' => {
                let position = reader.number()?;
                head_after(&mut reader)?;
                (Self::Replayed { position }, Some(position), None)
            }
            b'b' => (Self::BeforeItsKey { why: reader.text()? }, None, None),
            _ => {
                return Err(malformed("a move's reply").into());
            }
        };
        reader.finished()?;
        Ok(reply)
    }
}

/// The chain head at the end of a receipt, which only a machine's answer holds.
fn head_after(reader: &mut Reader<'_>) -> Result<Option<Vec<u8>>, InputError> {
    if reader.finished().is_ok() {
        return Ok(None);
    }
    reader.bytes().map(Some)
}

/*@ data { @*/

/// One record as a commit left it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WrittenRecord {
    pub record: Name,
    pub id: OpaqueId,
    /// All its fields, its stamps among them.
    pub fields: BTreeMap<Name, Value>,
}

/*@ } @*/

/*@ data { @*/

/// The key a commit keeps. A caller's key and the kernel's are different values, kept apart.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CommitKey {
    Caller(String),
    /// A fixed-size digest of what caused the commit: a key no caller can send, and no two causes share.
    Kernel(Vec<u8>),
}

/*@ } @*/

impl CommitKey {
    /// A caller's key as a commit keeps it, and the one way a key of a caller's is made, past the row's reader: it has
    /// been through its type (S-DOOR-09).
    pub(crate) fn of_caller(key: &CallerKey) -> Self {
        Self::Caller(key.text())
    }

    pub(crate) fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        match self {
            Self::Caller(key) => {
                out.push(b'c');
                put_text(key, out)
            }
            Self::Kernel(key) => {
                out.push(b'k');
                put_bytes(key, out)
            }
        }
    }

    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        match reader.byte()? {
            b'c' => Ok(Self::Caller(reader.text()?)),
            b'k' => Ok(Self::Kernel(reader.bytes()?)),
            _ => Err(malformed("a commit's key")),
        }
    }
}

/*@ data { @*/

/// Why a commit happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitCause {
    /// A request, or the follow-on that started this move.
    Move(Cause),
    /// A commit the kernel made on its own.
    Kernel(KernelCause),
}

/*@ } @*/

impl CommitCause {
    /// What kind of move this commit is, unless the kernel made it on its own.
    pub const fn of_move(&self) -> Option<Cause> {
        match self {
            Self::Move(cause) => Some(*cause),
            Self::Kernel(_) => None,
        }
    }
}

/*@ data { @*/

/// How a message ended, as its sender's log journals it (S-WORK-05, S-WORK-09).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MessageEnded {
    /// Its receiver applied it.
    Applied,
    /// Its receiver refused it, for the reason the receiver's commit holds.
    Refused { reason: RefusedFor },
    /// Its resend bound passed with no answer, so it may or may not have been decided.
    Unknown,
}

/// One message's typed outcome, journaled in its sender's log with its cause (S-WORK-09).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageOutcome {
    /// The position in this log of the commit that holds the message, which is its cause.
    pub sent_at: u64,
    /// The message's place among that commit's follow-ons.
    pub step: u64,
    pub ended: MessageEnded,
}

/*@ } @*/

impl MessageOutcome {
    fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        write_u64(self.sent_at, out);
        write_u64(self.step, out);
        match &self.ended {
            MessageEnded::Applied => out.push(b'a'),
            MessageEnded::Refused { reason } => {
                out.push(b'r');
                reason.write(out)?;
            }
            MessageEnded::Unknown => out.push(b'u'),
        }
        Ok(())
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        let sent_at = reader.number()?;
        let step = reader.number()?;
        let ended = match reader.byte()? {
            b'a' => MessageEnded::Applied,
            b'r' => MessageEnded::Refused {
                reason: RefusedFor::read(reader)?,
            },
            b'u' => MessageEnded::Unknown,
            _ => {
                return Err(malformed("how a message ended"));
            }
        };
        Ok(Self { sent_at, step, ended })
    }
}

/*@ data { @*/

/// The whole of one move, as one row of its actor's log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitRecord {
    pub position: u64,
    pub action: Name,
    pub cause: CommitCause,
    pub principal: Principal,
    /// The move's now, and the created or updated time of what it wrote: the later of the holder's clock
    /// and the actor's last commit time.
    pub commit_time: Time,
    /// What the move wrote, as the move left it: its stored outcomes.
    pub written: Vec<WrittenRecord>,
    /// The key that dedups this commit (S-COMMIT-03).
    pub key: CommitKey,
    /// A digest of a caller's params, which a repeat is compared with beside its action and principal
    /// (S-COMMIT-03). Only a request has one, and the kernel's moves have no caller to compare.
    pub params_digest: Vec<u8>,
    /// The hash of the bundle it ran under.
    pub bundle: String,
    /// The position of the app's control actor's log it ran under (S-VERIFY-02).
    pub control_position: u64,
    /// How far its decision read each platform log (S-LOG-11).
    pub platform_positions: Vec<PlatformPosition>,
    /// Its timers, intents and messages, each as the step left it for after the commit.
    pub follow_ons: Vec<Planned<Value>>,
    /// Each follow-on's own key, at its step: where every retry and restage of it reads the key, and never
    /// derives it again (S-COMMIT-03).
    pub follow_on_keys: Vec<CommitKey>,
    /// The actor's next due time after this move.
    pub next_due: Option<Time>,
    /// The trace context of the request behind it, if one is.
    pub trace_context: Vec<u8>,
    /// A refused kernel move's typed outcome, journaled with its cause, and it wrote nothing.
    pub refused: Option<RefusedFor>,
    /// The timer whose arming this commit's fire spent, refused or not.
    pub fired: Option<Name>,
    /// The position in this log of the commit that armed this move, for work a commit armed (S-COMMIT-05).
    pub caused_by: Option<u64>,
    /// What it says of claims (S-COMMIT-04).
    pub claims: Vec<ClaimFact>,
    /// How one message this actor sent ended, if this commit journals that.
    pub message_outcome: Option<MessageOutcome>,
    /// The outside effects its follow-ons ask for, each with its stored key and label (S-WORK-07).
    pub asked_effects: Vec<AskedEffect>,
    /// What it journals of outside effects asked before it or by it (S-WORK-07).
    pub effect_journal: Vec<EffectEntry>,
    /// The chain head at the position before it, nothing at a log's first (S-LOG-07).
    pub previous_hash: Vec<u8>,
    /// The module calls its follow-ons ask for, each with its stored key.
    pub asked_modules: Vec<AskedModule>,
    /// How the module calls asked before it ended (S-COMMIT-05, S-WORK-09).
    pub module_journal: Vec<ModuleEntry>,
    /// What it journals of a calling module's run's egress calls, each journaled before it is sent and again when it ends
    /// (S-MODULE-11).
    pub egress_journal: Vec<EgressEntry>,
    /// The record its move was on, by its type and id, or for a give-up the record whose timer gave up: what its timer
    /// rows arm and cancel, so siblings in one actor each keep their own arming of a timer (S-WORK-01). Nothing for a
    /// kernel move on no record, and for a row of log schema 5, which kept none.
    pub moved: Option<(Name, OpaqueId)>,
    /// Whether its cause may change an app itself (S-AUTH-02), which every move its follow-ons make carries, and a
    /// grant they give or take is decided under (S-POLICY-09). A row of log schema 5 or 6 kept none, and reads as one
    /// that may not.
    pub standing: CauseStanding,
}

/*@ } @*/

fn cause_tag(cause: Cause) -> u8 {
    match cause {
        Cause::Request => b'r',
        Cause::TimerFire => b't',
        Cause::IntentDelivery => b'i',
        Cause::Message => b'm',
        Cause::ModuleAnswer => b'a',
        Cause::EffectAnswer => b'e',
    }
}

fn cause_from_tag(tag: u8) -> Result<Cause, InputError> {
    match tag {
        b'r' => Ok(Cause::Request),
        b't' => Ok(Cause::TimerFire),
        b'i' => Ok(Cause::IntentDelivery),
        b'm' => Ok(Cause::Message),
        b'a' => Ok(Cause::ModuleAnswer),
        b'e' => Ok(Cause::EffectAnswer),
        _ => Err(malformed("a commit's cause")),
    }
}

impl CommitCause {
    fn put(self, out: &mut Vec<u8>) {
        match self {
            Self::Move(cause) => out.extend([b'M', cause_tag(cause)]),
            Self::Kernel(cause) => {
                out.push(b'K');
                cause.put(out);
            }
        }
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        match reader.byte()? {
            b'M' => Ok(Self::Move(cause_from_tag(reader.byte()?)?)),
            b'K' => Ok(Self::Kernel(KernelCause::read(reader)?)),
            _ => Err(malformed("a commit's cause")),
        }
    }
}

impl CommitRecord {
    /// The position in this actor's log of the commit that armed this move, for work a commit armed
    /// (S-COMMIT-05).
    pub const fn caused_by(&self) -> Option<u64> {
        self.caused_by
    }

    /// The value of this commit's row: every fact of the move, so that nothing about it is written anywhere
    /// else or later.
    pub fn to_row(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = Vec::new();
        put_schema_version(&mut out)?;
        write_u64(self.position, &mut out);
        write(&self.action, &mut out)?;
        self.cause.put(&mut out);
        write(&self.principal, &mut out)?;
        write(&self.commit_time, &mut out)?;
        put_list(&self.written, &mut out, |written, out| {
            write(&written.record, out)?;
            write(&written.id, out)?;
            write_value(&Value::Record(written.fields.clone().into()), out)
        })?;
        self.key.put(&mut out)?;
        put_bytes(&self.params_digest, &mut out)?;
        put_text(&self.bundle, &mut out)?;
        write_u64(self.control_position, &mut out);
        PlatformPosition::put(&self.platform_positions, &mut out)?;
        put_list(&self.follow_ons, &mut out, |follow_on, out| {
            write_follow_on(follow_on, out)
        })?;
        put_list(&self.follow_on_keys, &mut out, |key, out| key.put(out))?;
        write_optional(self.next_due.clone().map(Value::Time).as_ref(), &mut out)?;
        put_bytes(&self.trace_context, &mut out)?;
        put_option(self.refused.as_ref(), &mut out, |reason, out| reason.write(out))?;
        put_option(self.fired.as_ref(), &mut out, write)?;
        put_position(self.caused_by, &mut out);
        put_list(&self.claims, &mut out, |fact, out| fact.put(out))?;
        put_effects(&self.asked_effects, &self.effect_journal, &mut out)?;
        put_modules(&self.asked_modules, &self.module_journal, &mut out)?;
        put_egress_journal(&self.egress_journal, &mut out)?;
        put_option(self.message_outcome.as_ref(), &mut out, |outcome, out| outcome.put(out))?;
        put_bytes(&self.previous_hash, &mut out)?;
        put_option(self.moved.as_ref(), &mut out, |(record, id), out| {
            write(record, out)?;
            write(id, out)
        })?;
        self.standing.put(&mut out)?;
        Ok(out)
    }

    /// Reads a commit from its row's value.
    pub fn from_row(row: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(row);
        let version = reader.schema_version()?;
        let position = reader.number()?;
        let action = reader.name()?;
        let cause = CommitCause::read(&mut reader)?;
        let misread = |reading| MachineError::from(InputError::Malformed { reading });
        let principal = reader.read()?;
        let commit_time = reader.read()?;
        let mut written = Vec::new();
        for _ in 0..reader.number()? {
            let record = reader.name()?;
            let id = reader.id()?;
            let Value::Record(fields) = read_value(&mut reader)? else {
                return Err(misread("a written record's fields"));
            };
            written.push(WrittenRecord {
                record,
                id,
                fields: fields.into_entries().into_iter().collect(),
            });
        }
        let key = CommitKey::read(&mut reader)?;
        let params_digest = reader.bytes()?;
        let bundle = reader.text()?;
        let control_position = reader.number()?;
        let platform_positions = PlatformPosition::read(&mut reader)?;
        let follow_ons = reader.many(read_follow_on)?;
        let follow_on_keys = reader.many(CommitKey::read)?;
        let next_due = match read_optional(&mut reader)? {
            None => None,
            Some(Value::Time(time)) => Some(time),
            Some(_) => return Err(misread("a commit's next due time")),
        };
        let trace_context = reader.bytes()?;
        let refused = reader.optional(RefusedFor::read)?;
        let fired = reader.optional(Reader::name)?;
        let caused_by = read_position(&mut reader)?;
        let claims = reader.many(ClaimFact::read)?;
        let (asked_effects, effect_journal) = read_effects(&mut reader)?;
        let (asked_modules, module_journal) = read_modules(&mut reader)?;
        let egress_journal = read_egress_journal(&mut reader)?;
        let message_outcome = reader.optional(MessageOutcome::read)?;
        let previous_hash = reader.bytes()?;
        // Version 5's row ends here: version 6 adds the record the move was on, and version 7 its cause's standing.
        let moved = match version {
            SchemaRead::Ours | SchemaRead::OneBefore => reader.optional(|reader| Ok((reader.name()?, reader.id()?)))?,
            SchemaRead::TwoBefore => None,
        };
        let standing = match version {
            SchemaRead::Ours => CauseStanding::read(&mut reader)?,
            SchemaRead::OneBefore | SchemaRead::TwoBefore => CauseStanding::MayNot,
        };
        reader.finished()?;
        Ok(Self {
            position,
            action,
            cause,
            principal,
            commit_time,
            written,
            key,
            params_digest,
            bundle,
            control_position,
            platform_positions,
            follow_ons,
            follow_on_keys,
            next_due,
            trace_context,
            refused,
            fired,
            caused_by,
            claims,
            message_outcome,
            asked_effects,
            effect_journal,
            previous_hash,
            asked_modules,
            module_journal,
            egress_journal,
            moved,
            standing,
        })
    }
}

/*@ data { @*/

/// One change a commit makes to its actor's timers, as the seam takes it.
enum TimerChange<'a> {
    Set {
        timer: &'a Name,
        due: &'a Time,
        deadline_ms: u64,
        input: &'a BTreeMap<Name, Value>,
    },
    Cancel {
        timer: &'a Name,
    },
}

/*@ } @*/

/*@ verus! { @*/

/// When the seam fires a timer due at this time: at that time, or at once for one due before the seam's first
/// millisecond, as an import's timer counted from a status V1 says it entered before 1970 is overdue (S-EVOLVE-05).
/// Its row keeps the time it was due, so the history stays V1's.
fn seam_deadline(due: &Time) -> Option<u64> {
    if due.0.is_negative() {
        return Some(0);
    }
    seam_ms(due)
}

/// A time in the seam's milliseconds, if the seam can say it.
pub(crate) fn seam_ms(time: &Time) -> Option<u64> /*@ named ms @*/
/*@ ensures ms matches Some(ms) ==> time.0.number() == ms as int, @*/
{
    let magnitude = time.0.magnitude();
    /*@
    proof {
        broadcast use vstd::layout::layout_of_primitives;
        assert(size_of::<u64>() == 8);
        time.0.sign_and_magnitude_say_the_number_of_any();
    }
    @*/
    if time.0.is_negative() || magnitude.len() > size_of::<u64>() {
        return None;
    }
    let mut total = 0_u64;
    /*@ proof { assert(magnitude@.take(0).len() == 0); assert(magnitude_of(magnitude@.take(0)) == 0); assert(place(0) == 1); } @*/
    for byte in /*@ it: @*/ magnitude.iter()
    /*@
        invariant
            magnitude@.len() <= 8,
            total as int == magnitude_of(magnitude@.take(it.index@ as int)),
            total as int <= 0xffff_ffff_ffff_ffff,
            magnitude_of(magnitude@.take(it.index@ as int)) < place(it.index@ as nat),
    @*/
    {
        /*@ let ghost at = it.index@ as int; @*/
        /*@ let ghost was = total; @*/
        /*@ proof { lemma_eighth_place(); lemma_place_grows(at as nat, 7); assert(was as int <= 0xff_ffff_ffff_ffff); assert(magnitude@[at] == *byte); } @*/
        total = total.wrapping_shl(u8::BITS) | u64::from(*byte);
        /*@
        proof {
            let b = *byte as u64;
            assert(u8::BITS == 8);
            assert(b <= 255);
            assert(was << 8u32 | b == was * 256 + b) by (bit_vector)
                requires was <= 0xff_ffff_ffff_ffffu64, b <= 255u64;
            assert(total == was << 8u32 | b);
            let upto = magnitude@.take(at + 1);
            assert(upto.drop_last() =~= magnitude@.take(at));
            assert(upto.last() == *byte);
            let held = magnitude_of(magnitude@.take(at));
            assert(place(at as nat + 1) == 256 * place(at as nat));
            assert(held * 256 + (*byte as nat) < 256 * place(at as nat)) by (nonlinear_arith)
                requires held < place(at as nat), *byte <= 255u8;
        }
        @*/
    }
    /*@ proof { assert(magnitude@.take(magnitude@.len() as int) =~= magnitude@); } @*/
    Some(total)
}

/// A commit's time: the later of the holder's clock and the actor's last commit time, so that it never goes back
/// behind the last commit, whatever the holder's clock says (S-COMMIT-01).
pub(crate) fn commit_time_after(last: Option<&Time>, clock_ms: u64) -> Time /*@ named time @*/
/*@
    requires
        last matches Some(last) ==> last.0.is_well(),
    ensures
        time.0.is_well(),
        time.0.number() >= clock_ms as int,
        last matches Some(last) ==> time.0.number() >= last.0.number(),
        time.0.number() == clock_ms as int || (last matches Some(last) && time.0.number() == last.0.number()),
@*/
{
    let clock = Int::of_count(clock_ms);
    let Some(last) = last else {
        return Time(clock);
    };
    match last.0.compared(&clock) {
        Ordering::Greater => Time(last.0.copied()),
        Ordering::Less | Ordering::Equal => Time(clock),
    }
}

/*@
/// The place eight bytes fill.
proof fn lemma_eighth_place()
    ensures
        place(7) == 0x100_0000_0000_0000,
{
    assert(place(0) == 1);
    assert(place(1) == 0x100);
    assert(place(2) == 0x1_0000);
    assert(place(3) == 0x100_0000);
    assert(place(4) == 0x1_0000_0000);
    assert(place(5) == 0x100_0000_0000);
    assert(place(6) == 0x1_0000_0000_0000);
    assert(place(7) == 0x100_0000_0000_0000);
}
@*/

/*@
/// The timers these follow-ons change, in order: whether each is set, and which.
pub open spec fn timer_rows(follow_ons: Seq<Planned<Value>>) -> Seq<(bool, Seq<char>)>
    decreases follow_ons.len(),
{
    if follow_ons.len() == 0 {
        Seq::empty()
    } else {
        match follow_ons.last() {
            Planned::ArmTimer { timer, .. } => timer_rows(follow_ons.drop_last()).push((true, timer@)),
            Planned::CancelTimer { timer } => timer_rows(follow_ons.drop_last()).push((false, timer@)),
            _ => timer_rows(follow_ons.drop_last()),
        }
    }
}

/// The timer one change changes: whether it is set, and which.
spec fn timer_row(change: TimerChange<'_>) -> (bool, Seq<char>) {
    match change {
        TimerChange::Set { timer, .. } => (true, timer@),
        TimerChange::Cancel { timer } => (false, timer@),
    }
}
@*/

/// What these follow-ons do to the actor's timers, in order, or the first timer due at a time the seam can't
/// hold. So the seam's timers follow the timer rows of the commit that holds these, each under its record's row, with
/// a record-less row of log schema 5 its timer ends (S-COMMIT-01).
fn timer_changes(follow_ons: &[Planned<Value>]) -> Result<Vec<TimerChange<'_>>, &Name> /*@ named changes @*/
/*@
    ensures
        changes matches Ok(changes) ==> changes@.map_values(|change| timer_row(change)) == timer_rows(follow_ons@),
@*/
{
    let mut changes = Vec::new();
    for follow_on in /*@ it: @*/ follow_ons.iter()
    /*@
        invariant
            changes@.map_values(|change| timer_row(change)) == timer_rows(follow_ons@.take(it.index@ as int)),
    @*/
    {
        /*@ let ghost before = changes@; @*/
        if let Planned::ArmTimer { timer, at, input } = follow_on {
            let Value::Time(due) = at else {
                return Err(timer);
            };
            changes.push(TimerChange::Set {
                timer,
                due,
                deadline_ms: seam_deadline(due).ok_or(timer)?,
                input,
            });
        } else if let Planned::CancelTimer { timer } = follow_on {
            changes.push(TimerChange::Cancel { timer });
        }
        /*@
        proof {
            let at = it.index@ as int;
            let upto = follow_ons@.take(at + 1);
            assert(upto.drop_last() =~= follow_ons@.take(at));
            assert(upto.last() == *follow_on);
            assert(changes@.map_values(|change| timer_row(change)) =~= timer_rows(upto));
        }
        @*/
    }
    /*@ proof { assert(follow_ons@.take(follow_ons@.len() as int) =~= follow_ons@); } @*/
    Ok(changes)
}

/*@ } @*/

/// The actor's log as the transaction sees it, the whole of what a move is checked against (S-LOG-01).
#[derive(Clone, Default)]
struct LogSoFar {
    records: ActorRecords,
    next_position: u64,
    last_time: Option<Time>,
    /// The timers its commits left armed, each by the record that armed it and its name: siblings in one actor each
    /// keep their own (S-WORK-01). An arming a row of log schema 5 left names no record, and keeps that version's
    /// meaning of one per name until it fires, gives up or a cancel of its timer ends it.
    timers: BTreeMap<(Option<(Name, OpaqueId)>, Name), ArmedTimer>,
    /// The dedup index: each key's last commit (S-COMMIT-03). Shared by the fold a machine holds and each copy it hands a
    /// run (`HeldFold::handed_out`), which only looks keys up in it, so handing one out copies none of it: on a production node on
    /// 11 December copying and dropping it on every run was about 5% of a node's samples. A fold adds to it in place,
    /// copying it first only while a run's copy still shares it.
    seen: Arc<BTreeMap<CommitKey, DedupEntry>>,
    /// The chain head at each dedup entry's commit, as the checkpoint this fold started from kept it (S-LOG-07).
    heads: BTreeMap<u64, Vec<u8>>,
    /// The position of the last commit that wrote each record, which an If-Match reads (S-READ-03).
    wrote: BTreeMap<(Name, OpaqueId), u64>,
    /// What its commits say of claims (S-COMMIT-04).
    claims: ClaimsSoFar,
    /// The grants the task asking now presents, which a commit of this transaction may carry. In no commit.
    grants: Vec<ClaimId>,
    /// Its intents and messages that have not ended, by their commit's position and their step, so in log order.
    pending: BTreeMap<(u64, u64), Pending>,
    /// The first record it wrote, whose id names this actor (section 0): a group's parent comes before its children.
    own_name: Option<OpaqueId>,
    /// The effects its commits asked that have no outcome yet (S-WORK-07).
    effects: EffectsSoFar,
    /// The module calls its commits asked that have no outcome yet.
    calls: CallsSoFar,
    /// When the actor wakes behind those, if any waits.
    wake_due: Option<u64>,
    /// Each record a converter of this bundle takes, by the bundle it was last written under, and that converter's place
    /// among them.
    converts: BTreeMap<(Name, OpaqueId), usize>,
    /// The bundle each record was last written under and the fields that commit wrote, which a checkpoint keeps, so a
    /// fold from it sets `converts` again and a later bundle gives each field it never held its declared start (S-LOG-10).
    wrote_as: BTreeMap<(Name, OpaqueId), (String, BTreeSet<Name>)>,
    /// The position of the checkpoint this fold started from, if it started from one (S-LOG-10).
    checkpoint: Option<u64>,
    /// That checkpoint's row, in bytes.
    checkpoint_bytes: u64,
    /// What the commits this fold read after that checkpoint, or since the log's first commit, hold.
    since_checkpoint: SinceCheckpoint,
}

/// The fold of a record actor's log as of its end, which its machine keeps between runs so a move or a read folds only
/// what was appended since, not the checkpoint and every commit after it again: on 6 December a platform actor on
/// a production node decoded a 14.3 MB checkpoint and 59 MB of commits on each fold, at least twice a move, and its moves took
/// 3-16 s. It is the log's end only while the row before `next_position` is still the one whose chain head it names and
/// no row follows: a run whose transaction did not commit, or a log changed by anything else, fails that and is folded
/// again from its latest checkpoint, as every fold was before.
struct HeldFold {
    log: LogSoFar,
    /// The chain head of the commit at `log.next_position - 1`, none before a log's first commit.
    head: Option<Vec<u8>>,
}

/// What a single read can use in this transaction.
enum ReadSource<'a> {
    InvalidId(Option<u64>),
    Held(&'a ReadRequest, &'a HeldFold),
    Tail(&'a ReadRequest, &'a [CommitRecord]),
}

impl HeldFold {
    /// Whether this fold is still the end of the log this transaction sees.
    fn still_the_end(&self, txn: &mut impl Txn) -> Result<bool, MachineError> {
        let next = self.log.next_position;
        let head = Self::head_before(next, txn)?;
        Ok(head == self.head && commit_row_at(next, txn)?.is_none())
    }

    /// The chain head of the commit before this position, none before a log's first.
    fn head_before(next: u64, txn: &mut impl Txn) -> Result<Option<Vec<u8>>, MachineError> {
        match next.checked_sub(1) {
            Some(last) => head_at(last, txn),
            None => Ok(None),
        }
    }

    /// The log folded from its latest checkpoint, as this transaction sees it, held as its end.
    fn read(app: &App, txn: &mut impl Txn) -> Result<Self, MachineError> {
        let log = LogSoFar::read(app, txn)?;
        let head = Self::head_before(log.next_position, txn)?;
        Ok(Self { log, head })
    }

    /// What a caller is handed of it: the fold a read from the checkpoint would come to, with nothing of a request on it.
    fn handed_out(&self, app: &App) -> LogSoFar {
        let mut log = self.log.clone();
        log.grants = Vec::new();
        log.wake_due = log.next_outside_wake(app);
        log
    }
}

/// Where a machine holds its fold between runs. A run takes it out and puts it back, so a run that reads the log behind
/// a shared reference (a read, a snapshot) keeps it too; nothing else holds it meanwhile, since a machine runs one
/// handler at a time.
struct FoldSlot(core::cell::Cell<Option<Fold>>);

/// Only a complete fold can decide a move, prove absence or become a checkpoint. After a restart a read may
/// have folded just the suffix that wrote its record. That suffix can answer other reads of records it wrote.
enum Fold {
    Whole(HeldFold),
    Suffix(HeldFold),
}

impl Fold {
    fn whole(self) -> Option<HeldFold> {
        match self {
            Self::Whole(held) => Some(held),
            Self::Suffix(_) => None,
        }
    }

    fn for_read(&self, request: &ReadRequest) -> Option<&HeldFold> {
        match self {
            Self::Whole(held) => Some(held),
            Self::Suffix(held) => held
                .log
                .wrote
                .contains_key(&(request.record.clone(), request.id.clone()))
                .then_some(held),
        }
    }
}

impl core::fmt::Debug for FoldSlot {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("FoldSlot")
    }
}

/// A timer a commit left armed.
#[derive(Clone)]
struct ArmedTimer {
    due: Time,
    /// The position of that commit.
    armed_at: u64,
    /// The key that commit stored for this fire.
    key: CommitKey,
    /// What its fire is made of, as that commit kept it, so the serve of its held app sets its row again from the fold
    /// alone, with no read of a commit a checkpoint may have taken out (S-EVOLVE-15). None for an arming of log schema
    /// 5, which named no record, and for one a checkpoint of form 2 or before kept, which a held app looks at again.
    fire: Option<ArmedFire>,
}

/// An arming's input and who its commit's move was made as, which its fire is made of (`fire_of`).
#[derive(Clone)]
struct ArmedFire {
    input: BTreeMap<Name, Value>,
    made_as: MadeAs,
}

/// Who a commit's move was made as, which each timer it arms fires as.
#[derive(Clone)]
struct MadeAs {
    principal: Principal,
    trace_context: Vec<u8>,
    standing: CauseStanding,
}

impl MadeAs {
    /// As its commit keeps it (`of_commit`), so a fold of the log and the move itself hold one arming the same.
    fn of(request: &MoveRequest) -> Self {
        Self {
            principal: request.principal.clone(),
            trace_context: TraceContext::held(TraceContext::of(&request.trace_context)),
            standing: request.standing,
        }
    }

    fn of_commit(commit: &CommitRecord) -> Self {
        Self {
            principal: commit.principal.clone(),
            trace_context: commit.trace_context.clone(),
            standing: commit.standing,
        }
    }
}

/// One record's active outside-work slot (S-WORK-07): either a module call or an outside effect, whichever came first in
/// the log for that record, with a call before an effect from the same commit.
#[derive(Clone, Copy)]
enum ActiveSlot<'a> {
    Call(&'a WaitingCall),
    Effect(&'a WaitingEffect),
}

impl<'a> ActiveSlot<'a> {
    fn record(self) -> &'a OpaqueId {
        match self {
            Self::Call(call) => &call.asked.record,
            Self::Effect(effect) => &effect.asked.record,
        }
    }

    fn order_key(self) -> (u64, u8) {
        match self {
            Self::Call(call) => (call.position, 0),
            Self::Effect(effect) => (effect.position, 1),
        }
    }
}

/// A record's fields under this bundle, as its commit stored them, and each field it never held as the bundle
/// declares it starts (S-COMMIT-05, S-EVOLVE-02). A field declared with no such value stays missing, and what
/// reads it stops, never reading it as some other value.
fn under_this_bundle(app: &App, written: &WrittenRecord) -> BTreeMap<Name, Value> {
    under_this_bundle_fields(app, &written.record, written.fields.clone())
}

/// These fields of a record of this type, with each field it never held as the bundle declares it starts, as
/// [`under_this_bundle`] reads a written record's.
fn under_this_bundle_fields(app: &App, record: &Name, mut fields: BTreeMap<Name, Value>) -> BTreeMap<Name, Value> {
    let declared = app.record(record).into_iter().flat_map(|record| &record.fields);
    for field in declared {
        if let (Some(initial), false) = (&field.initial, fields.contains_key(&field.name)) {
            fields.insert(field.name.clone(), initial.clone());
        }
    }
    fields
}

/// The place among this bundle's converters of the one that takes a record of this type last written under that
/// bundle, by the hash's text a commit names, if one does. A converter names the version it converts from by the hash's
/// own bytes, as the one loader reads a spec's `from_version` (DST-FINDINGS 196), and the loader refuses two converters
/// of one type from one version, so at most one takes it.
fn converter_of(app: &App, record: &Name, written_under: &str) -> Option<usize> {
    let from = bytes_of_hex(written_under)?;
    app.converters
        .iter()
        .position(|converter| converter.record == *record && converter.from_version == from)
}

impl LogSoFar {
    /// Every row, in order, folded in this transaction. Nothing of an earlier run is read, so what comes
    /// back is the state at the position the next commit fills. A row that does not read stops it, and nothing
    /// is said from the rows before it.
    ///
    /// With a checkpoint, the fold starts from it and reads only the commits after it, which is the fold of every row,
    /// since a checkpoint holds the fold as of its commit (S-LOG-10).
    fn read(app: &App, txn: &mut impl Txn) -> Result<Self, MachineError> {
        let (mut log, from) = match latest_checkpoint(txn)? {
            Some(row) => {
                let mut log = Self::from_checkpoint(app, &row)?;
                // The row holds the fold through its commit, so its next position is the first commit after it.
                log.checkpoint = log.next_position.checked_sub(1);
                log.checkpoint_bytes = u64::try_from(row.len()).unwrap_or(u64::MAX);
                let from = log.next_position;
                (log, from)
            }
            None => (Self::default(), 0),
        };
        for (_, row) in commit_rows_from(from, txn)? {
            let commit = CommitRecord::from_row(&row)?;
            log.fold_commit(app, &commit)?;
            log.counted(&commit, &row);
        }
        log.wake_due = log.next_outside_wake(app);
        Ok(log)
    }

    /// This commit, whose row is this, counted toward the next checkpoint: an entry for its dedup entry and one for each
    /// record it wrote, and its row's bytes.
    fn counted(&mut self, commit: &CommitRecord, row: &[u8]) {
        let wide = |count: usize| u64::try_from(count).unwrap_or(u64::MAX);
        let since = &mut self.since_checkpoint;
        since.entries = since
            .entries
            .saturating_add(wide(commit.written.len()).saturating_add(1));
        since.bytes = since.bytes.saturating_add(wide(row.len()));
        since.commits = since.commits.saturating_add(1);
    }

    /// What the next commit of the log leaves of the log so far. This is the one fold: a read of every row and a read
    /// of the log's end each fold their commits through it, so what a commit stored means one thing to a move and to a
    /// read (S-LOG-01, S-COMMIT-05). An error stops the fold.
    fn fold_commit(&mut self, app: &App, commit: &CommitRecord) -> Result<(), MachineError> {
        self.next_position = commit
            .position
            .checked_add(1)
            .ok_or_else(|| MachineError(format!("the log is full at {}", commit.position)))?;
        self.follow_work(commit)?;
        self.claims.fold(&commit.claims);
        let changes = timer_changes(&commit.follow_ons)
            .map_err(|_| MachineError(format!("the commit at {} holds a timer no seam takes", commit.position)))?;
        self.spend_arming(commit.fired.as_ref().zip(commit.caused_by));
        let arms = changes.iter().any(|change| matches!(change, TimerChange::Set { .. }));
        let made_as = arms.then(|| MadeAs::of_commit(commit));
        let armed = (commit.position, commit.moved.as_ref(), made_as.as_ref());
        self.follow_timers(&changes, &commit.follow_ons, armed, &commit.follow_on_keys)?;
        let copies = matches!(commit.cause, CommitCause::Kernel(KernelCause::Index { .. }));
        for written in &commit.written {
            let named: BTreeSet<Name> = written.fields.keys().cloned().collect();
            // An index's commit holds copies of other actors' records, each a record of the kernel's own, which the
            // fold holds as the record it copies (S-READ-04).
            let (record, id, fields) = match copies.then(|| index::copied(written)).flatten() {
                Some(copied) => copied,
                None => (
                    written.record.clone(),
                    written.id.clone(),
                    under_this_bundle(app, written),
                ),
            };
            let records = core::mem::take(&mut self.records);
            self.records = records.with_stored(&record, &id, fields);
            self.converts.remove(&(record.clone(), id.clone()));
            if let Some(at) = converter_of(app, &record, &commit.bundle) {
                self.converts.insert((record.clone(), id.clone()), at);
            }
            self.wrote_as
                .insert((record.clone(), id.clone()), (commit.bundle.clone(), named));
            self.wrote.insert((record, id), commit.position);
        }
        Arc::make_mut(&mut self.seen).insert(commit.key.clone(), DedupEntry::of(commit)?);
        let time = seam_ms(&commit.commit_time).unwrap_or(0);
        let ended_effects = self.effects.fold(commit, time);
        let ended_calls = self.calls.fold(commit, time);
        self.start_next_waits(ended_effects.into_iter().chain(ended_calls), time);
        self.last_time = Some(commit.commit_time.clone());
        Ok(())
    }

    /// Each record's one active outside-work slot, in log order (S-WORK-07): at most one per record across both module
    /// calls and outside effects, with whichever came first in the log holding the slot.
    fn active_slots(&self) -> Vec<ActiveSlot<'_>> {
        let mut by_record: BTreeMap<&OpaqueId, ActiveSlot<'_>> = BTreeMap::new();
        for call in self.calls.firsts() {
            by_record.insert(&call.asked.record, ActiveSlot::Call(call));
        }
        for effect in self.effects.firsts() {
            let slot = ActiveSlot::Effect(effect);
            let kept = by_record
                .get(&effect.asked.record)
                .is_some_and(|existing| existing.order_key() <= slot.order_key());
            if !kept {
                by_record.insert(&effect.asked.record, slot);
            }
        }
        let mut slots: Vec<ActiveSlot<'_>> = by_record.into_values().collect();
        slots.sort_by_key(|slot| (slot.order_key(), slot.record()));
        slots
    }

    /// The module call this key names, while it holds its record's active slot.
    fn call_in_flight(&self, key: &str) -> Option<&WaitingCall> {
        self.active_slots().into_iter().find_map(|slot| match slot {
            ActiveSlot::Call(call) if call.asked.key == key => Some(call),
            ActiveSlot::Call(_) | ActiveSlot::Effect(_) => None,
        })
    }

    /// The outside effect this key names, while it holds its record's active slot.
    fn effect_in_flight(&self, key: &str) -> Option<&WaitingEffect> {
        self.active_slots().into_iter().find_map(|slot| match slot {
            ActiveSlot::Effect(effect) if effect.asked.key == key => Some(effect),
            ActiveSlot::Call(_) | ActiveSlot::Effect(_) => None,
        })
    }

    /// What comes next for each record with outside work waiting, in log order.
    fn next_outside_work(&self, now: u64, app: &App) -> Vec<(OpaqueId, EffectWork)> {
        self.active_slots()
            .into_iter()
            .map(|slot| match slot {
                ActiveSlot::Call(call) => (
                    call.asked.record.clone(),
                    EffectWork::RunModule {
                        key: call.asked.key.clone(),
                        module: call.module.clone(),
                        input: call.input.clone(),
                        trace: call.trace_context.clone(),
                    },
                ),
                ActiveSlot::Effect(effect) => {
                    let work = effect.work(now, destination_named(app, &effect.asked.destination));
                    (effect.asked.record.clone(), work)
                }
            })
            .collect()
    }

    /// Whether any outside effect or module call waits on this log.
    pub(super) fn has_outside_work(&self) -> bool {
        self.effects.waits() || self.calls.waits()
    }

    /// Starts the wait of whatever now holds the active slot of each record whose earlier work ended at this time.
    fn start_next_waits(&mut self, ended: impl IntoIterator<Item = OpaqueId>, time: u64) {
        for record in ended {
            match (self.calls.first_of_mut(&record), self.effects.first_of_mut(&record)) {
                (Some(call), Some(effect)) => {
                    if call.position <= effect.position {
                        call.moved_at = time;
                    } else {
                        effect.moved_at = time;
                    }
                }
                (Some(call), None) => call.moved_at = time,
                (None, Some(effect)) => effect.moved_at = time,
                (None, None) => {}
            }
        }
    }

    /// When the actor wakes behind what is pending off any handler: the soonest any record's active slot needs it.
    fn next_outside_wake(&self, app: &App) -> Option<u64> {
        self.active_slots()
            .into_iter()
            .map(|slot| match slot {
                ActiveSlot::Call(call) => call.wake_at(),
                ActiveSlot::Effect(effect) => effect.wake_at(destination_named(app, &effect.asked.destination)),
            })
            .min()
    }

    /// What these commits, the end of the log, say of one record, if any of them wrote it: the one fold of them, whose
    /// record and end of the log are all a read takes. Past those it holds only what these commits say, so it answers
    /// a read and decides no move. A read is told nothing of a record they don't hold, since only a fold of every row
    /// can say it is absent (S-COMMIT-02).
    fn of_one_record(
        app: &App,
        tail: &[CommitRecord],
        record: &Name,
        id: &OpaqueId,
    ) -> Result<Option<Self>, MachineError> {
        let mut written = tail.iter().flat_map(|commit| &commit.written);
        if !written.any(|one| one.record == *record && one.id == *id) {
            return Ok(None);
        }
        let mut log = Self::default();
        for commit in tail {
            log.fold_commit(app, commit)?;
        }
        Ok(Some(log))
    }

    /// A fire spends its timer's arming before anything its move arms, which may be that timer again: the arming of
    /// that timer by the commit at that position, which is one, since a commit moves one record. Comes back with that
    /// arming, if the log holds one.
    fn spend_arming(&mut self, fired: Option<(&Name, u64)>) -> Option<ArmedTimer> {
        let key = self.arming_of(fired?)?.clone();
        self.timers.remove(&key)
    }

    /// Where the log keeps the arming of this timer by the commit at this position, if it holds one.
    fn arming_of(&self, (timer, armed_at): (&Name, u64)) -> Option<&(Option<(Name, OpaqueId)>, Name)> {
        let mut armings = self.timers.iter();
        armings
            .find(|((_, name), armed)| name == timer && armed.armed_at == armed_at)
            .map(|(key, _)| key)
    }

    /// What the commit at this position, on this record, does to the actor's timers, each arming under the key that
    /// commit stored. Its changes are its follow-ons' timer rows in order (`timer_changes`), so each has its follow-on's
    /// step. An arming replaces only that record's arming of its timer. A cancel ends that record's. Either ends the
    /// arming of its timer a row of log schema 5 left, whose meaning is one per name, as a later arming or cancel of
    /// that name did under schema 5; comes back with the timers of each of those it ended, whose seam rows are named by
    /// the timer alone. A record's arming keeps what its fire is made of, from who the commit's move was made as.
    fn follow_timers(
        &mut self,
        changes: &[TimerChange<'_>],
        follow_ons: &[Planned<Value>],
        (armed_at, record, made_as): (u64, Option<&(Name, OpaqueId)>, Option<&MadeAs>),
        keys: &[CommitKey],
    ) -> Result<Vec<Name>, MachineError> {
        let mut unnamed_ended = Vec::new();
        let steps = follow_ons
            .iter()
            .enumerate()
            .filter(|(_, one)| matches!(one, Planned::ArmTimer { .. } | Planned::CancelTimer { .. }));
        for (change, (step, _)) in changes.iter().zip(steps) {
            match change {
                TimerChange::Set { timer, due, input, .. } => {
                    let Some(key) = keys.get(step).cloned() else {
                        return Err(MachineError(format!(
                            "the commit at {armed_at} arms a timer with no key"
                        )));
                    };
                    let due = (*due).clone();
                    // A record's arming ends one of its name that names no record, as it replaced it under schema 5.
                    if record.is_some() && self.timers.remove(&(None, (*timer).clone())).is_some() {
                        unnamed_ended.push((*timer).clone());
                    }
                    let fire = record.and(made_as).map(|made_as| ArmedFire {
                        input: (*input).clone(),
                        made_as: made_as.clone(),
                    });
                    let armed = ArmedTimer {
                        due,
                        armed_at,
                        key,
                        fire,
                    };
                    self.timers.insert((record.cloned(), (*timer).clone()), armed);
                }
                TimerChange::Cancel { timer } => {
                    self.timers.remove(&(record.cloned(), (*timer).clone()));
                    if self.timers.remove(&(None, (*timer).clone())).is_some() {
                        unnamed_ended.push((*timer).clone());
                    }
                }
            }
        }
        Ok(unnamed_ended)
    }

    /// The entry of this key that still answers a move at this time, if one does: the fold's, from the commits since its
    /// checkpoint or the entries a checkpoint kept, else its dedup bucket's row's, so a move reads one row and never
    /// the whole index.
    fn answering(
        &self,
        key: &CommitKey,
        now: &Time,
        caps: Caps,
        txn: &mut impl Txn,
    ) -> Result<Option<DedupEntry>, MachineError> {
        let entry = match self.seen.get(key) {
            Some(entry) => Some(entry.clone()),
            None => checkpoint::bucket_entry(key, caps, txn)?.map(|(entry, _)| entry),
        };
        let Some(entry) = entry else {
            return Ok(None);
        };
        Ok(entry.answers_at(now)?.then_some(entry))
    }

    /// The next commit's time: the later of the holder's clock and the actor's last commit time, since the
    /// seam's `now` can go back across a takeover or a clock step.
    fn commit_time(&self, clock_ms: u64) -> Time {
        commit_time_after(self.last_time.as_ref(), clock_ms)
    }

    /// G-LIVE: this timer's arming, if the log holds this very arming live: the one its delivery's key names by the
    /// position that armed it (`fire_key`). Not one it has fired, cancelled or replaced since, which a late delivery
    /// still names.
    fn live_arming(&self, timer: &Name, delivered: &MoveRequest) -> Option<&ArmedTimer> {
        let mut armings = self.timers.iter();
        let found =
            armings.find(|((_, name), armed)| name == timer && delivered.key == fire_key(armed.armed_at, timer));
        found.map(|(_, armed)| armed)
    }

    /// When the actor's soonest timer is due, its wake-up behind pending work among them (S-WORK-01).
    fn next_due(&self) -> Option<Time> {
        let timer = self.timers.values().map(|armed| &armed.due).min().cloned();
        let wake = self.wake_due.map(|at| Time(Int::from_i128(i128::from(at))));
        match (timer, wake) {
            (Some(timer), Some(wake)) => Some(timer.min(wake)),
            (timer, wake) => timer.or(wake),
        }
    }

    /// The last position the log holds, which is what an answer that fills none reflects.
    fn last_position(&self) -> Option<u64> {
        self.next_position.checked_sub(1)
    }

    /// This record's value at the last position, which is all the read authorizer takes (S-READ-01).
    fn stored(&self, record: &Name, id: &OpaqueId) -> Option<StoredRecord> {
        Some(StoredRecord {
            record: record.clone(),
            id: id.clone(),
            position: self.last_position()?,
            fields: self.records.record(record, id)?,
        })
    }

    /// Every record of this type at the last position, but the one this names.
    fn others_of_type(&self, table: &Name, own_type: &Name, own: &OpaqueId) -> Vec<StoredRecord> {
        let others = self.records.records_of(table, |id| table != own_type || id != own);
        self.stored_each(table, others)
    }

    /// Every record of this type whose last commit is after `since`, or every one when it names no position, each read
    /// only once chosen. A record whose last commit the fold does not know is among them: no answer leaves out a record
    /// it cannot place.
    fn of_type_since(&self, table: &Name, since: Option<u64>) -> Vec<StoredRecord> {
        let changed = |id: &OpaqueId| {
            since.is_none_or(|since| {
                let key = (table.clone(), id.clone());
                self.wrote.get(&key).is_none_or(|at| *at > since)
            })
        };
        self.stored_each(table, self.records.records_of(table, changed))
    }

    /// These records of this type, each as [`Self::stored`] gives it.
    fn stored_each<'a>(
        &self,
        table: &Name,
        records: impl Iterator<Item = (&'a OpaqueId, BTreeMap<Name, Value>)>,
    ) -> Vec<StoredRecord> {
        let Some(position) = self.last_position() else {
            return Vec::new();
        };
        let each = records.map(|(id, fields)| StoredRecord {
            record: table.clone(),
            id: id.clone(),
            position,
            fields,
        });
        each.collect()
    }
}

/// Each record a move wrote, as the move left it. This is the one way what a step computed gets into a commit, and it
/// takes only what the policy engine let through (S-AUTH-04).
pub fn written_records(moved: &AuthorizedMove) -> Result<Vec<WrittenRecord>, MachineError> {
    let mut written = Vec::new();
    for one in moved.each() {
        let (record, id) = (one.record(), one.id());
        let Some(fields) = moved.moved().next_records().record(record, id) else {
            return Err(MachineError(format!(
                "a move wrote a {} and left none at {}",
                record.as_str(),
                id
            )));
        };
        written.push(WrittenRecord {
            record: record.clone(),
            id: id.clone(),
            fields,
        });
    }
    Ok(written)
}

/*@ data { @*/

/// What a commit stores of what its move left, apart from who asked and where it lands.
struct Stored {
    key: CommitKey,
    commit_time: Time,
    written: Vec<WrittenRecord>,
    follow_ons: Vec<Planned<Value>>,
    follow_on_keys: Vec<CommitKey>,
    refused: Option<RefusedFor>,
    fired: Option<Name>,
    caused_by: Option<u64>,
    moved: Option<(Name, OpaqueId)>,
    message_outcome: Option<MessageOutcome>,
    next_due: Option<Time>,
    claims: Vec<ClaimFact>,
    asked_effects: Vec<AskedEffect>,
    effect_journal: Vec<EffectEntry>,
    asked_modules: Vec<AskedModule>,
    module_journal: Vec<ModuleEntry>,
    egress_journal: Vec<EgressEntry>,
}

/// What a commit keeps of who asked, and of what it ran under.
struct Envelope {
    action: Name,
    principal: Principal,
    standing: CauseStanding,
    key: CommitKey,
    params_digest: Vec<u8>,
    bundle: String,
    control_position: u64,
    platform_positions: Vec<PlatformPosition>,
    trace_context: Vec<u8>,
}

/*@ } @*/

/*@ verus! { @*/

impl Stored {
    /// A move under this key at this time that has left nothing yet, and so leaves the actor next due when it was.
    const fn at(key: CommitKey, commit_time: Time, next_due: Option<Time>) -> Self {
        Self {
            key,
            commit_time,
            written: Vec::new(),
            follow_ons: Vec::new(),
            follow_on_keys: Vec::new(),
            refused: None,
            fired: None,
            caused_by: None,
            moved: None,
            message_outcome: None,
            next_due,
            claims: Vec::new(),
            asked_effects: Vec::new(),
            effect_journal: Vec::new(),
            asked_modules: Vec::new(),
            module_journal: Vec::new(),
            egress_journal: Vec::new(),
        }
    }

    /// What a move that happened leaves in its commit: every follow-on it left, each as it left it, in order,
    /// its timers among them (S-COMMIT-01).
    fn holding_move(&mut self, moved: AuthorizedMove, written: Vec<WrittenRecord>, next_due: Option<Time>)
    /*@
        ensures
            final(self).follow_ons@ == moved.planned(),
            final(self).written@ == written@,
            final(self).next_due == next_due,
            final(self).commit_time == old(self).commit_time,
            final(self).refused == old(self).refused,
            final(self).fired == old(self).fired,
            final(self).caused_by == old(self).caused_by,
            final(self).message_outcome == old(self).message_outcome,
    @*/
    {
        self.follow_ons = moved.into_moved().into_follow_ons();
        self.written = written;
        self.next_due = next_due;
    }
}

impl CommitRecord {
    /// The one record of one move, holding all of what it left and nothing else (S-COMMIT-01).
    fn of_move(position: u64, cause: CommitCause, stored: Stored, asked: Envelope) -> Self /*@ named commit @*/
    /*@
        ensures
            commit.position == position,
            commit.cause == cause,
            commit.follow_ons@ == stored.follow_ons@,
            commit.follow_on_keys@ == stored.follow_on_keys@,
            commit.written@ == stored.written@,
            commit.commit_time == stored.commit_time,
            commit.next_due == stored.next_due,
            commit.refused == stored.refused,
            commit.fired == stored.fired,
            commit.caused_by == stored.caused_by,
            commit.message_outcome == stored.message_outcome,
            commit.action == asked.action,
            commit.principal == asked.principal,
            commit.standing == asked.standing,
            commit.key == asked.key,
            commit.params_digest@ == asked.params_digest@,
            commit.bundle == asked.bundle,
            commit.control_position == asked.control_position,
            commit.platform_positions@ == asked.platform_positions@,
            commit.trace_context@ == asked.trace_context@,
    @*/ {
        Self {
            position,
            action: asked.action,
            cause,
            principal: asked.principal,
            commit_time: stored.commit_time,
            written: stored.written,
            key: asked.key,
            params_digest: asked.params_digest,
            bundle: asked.bundle,
            control_position: asked.control_position,
            platform_positions: asked.platform_positions,
            follow_ons: stored.follow_ons,
            follow_on_keys: stored.follow_on_keys,
            next_due: stored.next_due,
            trace_context: asked.trace_context,
            refused: stored.refused,
            fired: stored.fired,
            caused_by: stored.caused_by,
            claims: stored.claims,
            message_outcome: stored.message_outcome,
            asked_effects: stored.asked_effects,
            effect_journal: stored.effect_journal,
            previous_hash: Vec::new(),
            asked_modules: stored.asked_modules,
            module_journal: stored.module_journal,
            egress_journal: stored.egress_journal,
            moved: stored.moved,
            standing: asked.standing,
        }
    }
}

/*@ } @*/

/// How many times the host tries a fire again before it gives up on it, as the seam counts them.
fn fire_retries() -> u32 {
    u32::try_from(TIMER_DELIVERY_RETRIES.value().0).unwrap_or(u32::MAX)
}

/// The key of the fire of this timer armed at this position: one position of this log and one timer, so no two
/// armings share it and no retry works it out again.
pub fn fire_key(armed_at: u64, timer: &Name) -> String {
    format!("fire/{armed_at}/{}", timer.as_str())
}

/// The seam's row of this timer as this request's record arms it: the timer, then the authorizer's name of the record, so
/// siblings in one actor each have a row of their own (S-WORK-01). A timer's name holds no `/` (`Name::parse`).
fn seam_row(timer: &Name, request: &MoveRequest) -> String {
    seam_row_on(timer, &request.set, &request.record)
}

/// A seam timer row a commit sets or cancels: its name, with its deadline and fire, or none for a cancel.
type TimerRow = (String, Option<(u64, Vec<u8>)>);

/// A commit's timer rows, to the seam in order: each set at its deadline with its fire, or cancelled.
fn put_timer_rows(timer_rows: Vec<TimerRow>, txn: &mut impl Txn) -> Result<(), MachineError> {
    for (timer, armed) in timer_rows {
        let Some((ref deadline_ms, fires)) = armed else {
            txn.cancel_timer(timer.as_str())?;
            continue;
        };
        txn.set_timer(timer.as_str(), *deadline_ms, &fires, fire_retries())?;
    }
    Ok(())
}

/// The seam row of a timer armed by a move on this record.
fn seam_row_on(timer: &Name, set: &Name, record: &OpaqueId) -> String {
    format!("{}/{}", timer.as_str(), actor_name(set, record.as_str()))
}

/// What a held app's due timer does (S-EVOLVE-15, `MoveMachine::held_back`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HeldBack {
    /// It is the kernel's own wake-up, no timer of the app's, and fires.
    Fires,
    /// Its row goes until the serve's commit sets it again, or for good if its arming is live no more.
    UntilServed,
    /// It looks again later whether the app is served, its arming keeping nothing to set it again from.
    LooksAgain,
}

/// The timer a seam row is of: its name up to the first `/`, or all of it for a row an arming of log schema 5 set.
fn timer_of_row(row: &str) -> Result<Name, MachineError> {
    Ok(Name::parse(row.split_once('/').map_or(row, |(timer, _)| timer))?)
}

/// The key and cause of a kernel commit about a claim: what it makes (`b'c'`, `b'a'`, `b'b'` or `b'r'`) and which.
fn of_claim(making: u8, claim: &ClaimId) -> (CommitKey, CommitCause) {
    (claim_commit_key(making, claim), CommitCause::Kernel(KernelCause::Claim))
}

/// Sets one claim's wake-up, a machine's own and in no commit's follow-ons: it decides nothing, and nothing about a
/// claim rests on when it runs, as the model's `AskCheck` adds no record (S-COMMIT-04).
fn wake_to_ask(at: u64, fires: &[u8], txn: &mut impl Txn) -> Result<(), MachineError> {
    let deadline_ms = txn.now().saturating_add(CLAIM_CHECK_AFTER.value().0);
    txn.set_timer(&format!("claim-{at}"), deadline_ms, fires, fire_retries())?;
    Ok(())
}

/// What a machine runs its moves under: the bundle the app's pointer names, and the position of the
/// app's control actor's log that named it (S-VERIFY-02).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Serving {
    pub bundle: String,
    pub control_position: u64,
}

/// What hears each move the one step decided, with what it was decided on, whatever caused it: the records before it,
/// the move, and the sender the delivery handed it if a message caused it (decision 191 (j)), since a move that reads
/// its sender is read again only with that sender. S-VERIFY-05's invariant listens here in the simulator, and a serving
/// node has none.
pub trait MoveWatch: core::fmt::Debug + Send {
    fn decided(&mut self, before: &ActorRecords, heard: (&Move, Option<&Value>), outcome: &StepOutcome);
}

/// How a host loads an app's bundle. It prints as this, since a function's address differs on every run.
struct BundleOf(fn(AppId) -> Result<TransitionTable, BundleUnreadable>);

impl core::fmt::Debug for BundleOf {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("BundleOf")
    }
}

/// The module calls among these follow-ons, each with its stored key and the record its move moved.
fn calls_of(request: &MoveRequest, follow_ons: &[Planned<Value>], keys: &[CommitKey]) -> Vec<AskedModule> {
    let mut asked = Vec::new();
    for (follow_on, key) in follow_ons.iter().zip(keys) {
        if let (Planned::ModuleCall { .. }, CommitKey::Kernel(key)) = (follow_on, key) {
            asked.push(AskedModule {
                key: effect_key_text(key),
                record: request.record.clone(),
            });
        }
    }
    asked
}

/// The key of this action a request's text names, if it is the caller's to give.
fn callers_key<'a>(declared: &'a Action, key: &str) -> Option<&'a InputKey> {
    let key = declared.input.keys.iter().find(|one| one.name.as_str() == key)?;
    matches!(key.source, InputSource::Caller).then_some(key)
}

/// Each of a request's values as its key's type reads it. A key the schema does not give the caller stays as it came, for
/// the schema to refuse by name.
fn read_by_its_schema(app: &App, declared: &Action, given: &[(String, Value)]) -> Vec<(String, Value)> {
    let read = given.iter().map(|(key, value)| match callers_key(declared, key) {
        Some(declared_key) => (key.clone(), key_as_its_type(app, declared, declared_key, value.clone())),
        None => (key.clone(), value.clone()),
    });
    read.collect()
}

/// Decide and fold for an actor of an app's records: each request one move, each move one commit row.
#[derive(Debug)]
pub struct MoveMachine {
    table: LoadedBundle,
    serving: Serving,
    authorizer: Option<UnderPolicy>,
    watch: Option<Box<dyn MoveWatch>>,
    /// How this host loads the bundle of the app an actor runs in, at that actor's start.
    bundle_of: Option<BundleOf>,
    /// What this holder's start read through the read authorizer came to.
    read_at_start: Result<ReadAnswer, StartFailure>,
    /// This actor's bare name, from the scope its start was told, which a claim or a grant has to name. An actor in no
    /// app's scope has none, and neither has a machine with no host behind it.
    own_name: Option<String>,
    /// For its app's index actor, the fold of its log it keeps between runs (`index`).
    index_view: Option<index::IndexView>,
    /// For a record actor, the fold of its log as of its end, kept between runs (`HeldFold`).
    held_fold: FoldSlot,
    /// What each move its run committed did, until the host takes it (`ActorMachine::take_told`).
    told: Vec<MoveTold>,
    /// The profile of limits its node runs under (`FindsTables::caps`), production's unless the simulator's.
    pub(crate) caps: Caps,
    /// What each commit its run appended missed, until the host takes it (`ActorMachine::take_missed`).
    missed: Vec<Missed>,
    /// Its node holds its app held (S-EVOLVE-15), as the pointer it last followed says: a caller's move is refused, and
    /// none of its work starts, takes its next step or sends until the app is served.
    pub(crate) held: bool,
    /// Its node's pointer stands retired (S-TENANT-09): no caller move (not even an import) and no timer or wake-up runs.
    pub(crate) retired: bool,
}

impl PolicySide for UnderPolicy {
    fn authorize(&self, asked: &WriteAsked<'_>) -> Result<Authorized<WriteRecord>, NotAuthorized> {
        if !self.authority.lets_act(&asked.one.principal) {
            return Err(NotAuthorized::Refused);
        }
        let request = PolicyRequest::for_write(asked, &self.authority);
        self.authorizer.authorize(&request, asked.position)
    }
}

/// The authorizer a caller's move writes through, asked as the agent hired for only these roles if it is one (S-AUTH-08). A
/// judge that asks the authorizer again of a move asks it through this, as the machine does.
pub struct HiredFor<'a> {
    pub under: &'a UnderPolicy,
    pub only_roles: Option<&'a [Name]>,
}

impl PolicySide for HiredFor<'_> {
    fn authorize(&self, asked: &WriteAsked<'_>) -> Result<Authorized<WriteRecord>, NotAuthorized> {
        if !self.under.authority.lets_act(&asked.one.principal) {
            return Err(NotAuthorized::Refused);
        }
        let request = PolicyRequest::for_write(asked, &self.under.authority).capped(self.only_roles);
        self.under.authorizer.authorize(&request, asked.position)
    }
}

impl MoveMachine {
    pub fn new(table: TransitionTable, serving: Serving) -> Self {
        Self::of_loaded(share_bundle(table, None), serving)
    }

    pub const fn of_loaded(table: LoadedBundle, serving: Serving) -> Self {
        Self {
            table,
            serving,
            authorizer: None,
            watch: None,
            bundle_of: None,
            read_at_start: Ok(ReadAnswer::Absent),
            own_name: None,
            index_view: None,
            held_fold: FoldSlot(core::cell::Cell::new(None)),
            told: Vec::new(),
            caps: Caps::Production,
            missed: Vec::new(),
            held: false,
            retired: false,
        }
    }

    /// This machine under the profile of limits its node runs under.
    #[must_use]
    pub fn under_caps(mut self, caps: Caps) -> Self {
        self.caps = caps;
        self
    }

    /// Every move of this machine goes through this authorizer, under these grants.
    #[must_use]
    pub fn under_policy(mut self, authorizer: Box<dyn Authorizer>, authority: Authority) -> Self {
        self.authorizer = Some(UnderPolicy { authorizer, authority });
        self
    }

    /// This watch hears every move this machine's one step decides, as [`MoveTable::watch`] gives one: S-VERIFY-05's
    /// invariant, in the simulator or a check. A serving node gives none.
    #[must_use]
    pub fn heard_by(mut self, watch: Box<dyn MoveWatch>) -> Self {
        self.watch = Some(watch);
        self
    }

    /// Does the read authorizer let this move's principal read what its guard reads of the other records of this actor? It
    /// asks before the guard runs, so a false guard can't say anything of a record this caller may not read
    /// (S-READ-01).
    fn guard_reads(&self, declared: &Action, one: &Move, log: &LogSoFar) -> Result<(), RefusedFor> {
        let others = |table: &Name| log.others_of_type(table, &declared.record, &one.record);
        let at = ReadAt {
            cause: one.cause,
            now: &one.now,
        };
        match guard_may_read(&declared.guard, others, &one.principal, at, self.authorizer.as_ref()) {
            GuardRead::Allowed => Ok(()),
            GuardRead::Refused => Err(RefusedFor::PolicyRefused),
            GuardRead::Undecided { why } => Err(RefusedFor::EngineError { why }),
        }
    }

    /// [`asked_first`] of this move on this log, asked as the agent hired for only these roles if it is one
    /// (S-AUTH-08).
    fn policy_says_first<R>(
        &self,
        (under, only_roles): (&UnderPolicy, Option<&[Name]>),
        (declared, one, log): (&Action, &Move, &LogSoFar),
        ask: impl Fn(&dyn Authorizer, &PolicyRequest) -> R,
        goes_on: impl Fn(&R) -> bool,
    ) -> R {
        let stands = log.stored(&declared.record, &one.record);
        let fields = stands.as_ref().map(|stored| &stored.fields);
        let ask = |authorizer: &dyn Authorizer, asked: &PolicyRequest| match only_roles {
            Some(_) => ask(authorizer, &asked.clone().capped(only_roles)),
            None => ask(authorizer, asked),
        };
        asked_first(
            self.table.table(),
            (under.authorizer.as_ref(), &under.authority),
            (declared, one, &log.records, fields),
            ask,
            goes_on,
        )
    }

    /// What this request can be told before its step, on nothing of any record: what it asks is no move of this app, or
    /// the policy doesn't let its caller make it (decision 99, S-POLICY-06). Whatever it is told here it is told
    /// whatever its record has come to. Otherwise, this is the move. A machine no host has handed an authorizer has no statements
    /// to ask, and goes on to the end of its step, which moves nothing.
    fn policy_first(
        &self,
        request: &MoveRequest,
        cause: Cause,
        now: &Time,
        log: &LogSoFar,
    ) -> Result<Move, RefusedFor> {
        if let Some(under) = &self.authorizer
            && !under.authority.lets_act(&request.principal)
        {
            return Err(RefusedFor::PolicyRefused);
        }
        // A registry actor is the kernel's, so no move of an app's makes or finds a record on one (S-COMMIT-04).
        if names_a_registry(self.table.app(), &request.record) {
            return Err(RefusedFor::NoSuchRecord);
        }
        let Some(declared) = self.table.app().action(&request.set, &request.action) else {
            return Err(RefusedFor::UndeclaredAction);
        };
        let one = move_of(self.table.app(), request, declared, cause, now).map_err(|why| RefusedFor::BadInput {
            why: format!("{why:?}"),
        })?;
        let Some(under) = &self.authorizer else {
            return Ok(one);
        };
        let said = self.policy_says_first(
            (under, request.only_roles.as_deref()),
            (declared, &one, log),
            |authorizer, asked| authorizer.decide(asked),
            |said| *said == PolicyAnswer::Permit,
        );
        match said {
            PolicyAnswer::Permit => Ok(one),
            PolicyAnswer::Refuse => Err(RefusedFor::PolicyRefused),
            PolicyAnswer::EngineError { why } => Err(RefusedFor::EngineError { why }),
        }
    }

    /// The last of a move's step: what the app's policy says of each record it wrote. A machine no host has handed a
    /// authorizer moves nothing.
    fn ask_policy(
        &self,
        (one, only_roles): (&Move, Option<&[Name]>),
        records: &ActorRecords,
        moved: Moved,
        position: u64,
    ) -> Result<AuthorizedMove, RefusedFor> {
        let Some(under) = &self.authorizer else {
            return Err(RefusedFor::EngineError {
                why: String::from("no host has handed this machine an authorizer"),
            });
        };
        let authorizer = HiredFor { under, only_roles };
        authorize(moved, records, one, position, &authorizer).map_err(|stopped| match stopped {
            NotAuthorized::Refused => RefusedFor::PolicyRefused,
            NotAuthorized::Undecided { why } => RefusedFor::EngineError { why },
        })
    }
}

/// What a commit carries from the one that left its work: the key that commit stored for it (S-COMMIT-03), and how the
/// message it journals ended, if it journals that.
struct Carried {
    key: CommitKey,
    message_outcome: Option<MessageOutcome>,
    /// The record whose message this move takes, as an id of its type, if a message caused it (decision 191 (j)).
    sender: Option<Value>,
}

/// Which app a machine serves: its table and what it runs under. That is all it can say, so whoever writes one
/// supplies data and no behaviour, and [`MoveMachine`] decides everything. A watch only hears.
pub trait MoveTable: Send + 'static {
    fn table() -> TransitionTable;
    fn serving() -> Serving;
    /// What this host holds of the bundle this app is served under, as an actor's start path loads it. An app whose
    /// bundle can't be loaded fails alone (S-TENANT-05).
    fn bundle_of(_app: AppId) -> Result<TransitionTable, BundleUnreadable> {
        Ok(Self::table())
    }
    /// The authorizer this app's moves and reads go through and the grants it reads. A machine with none is decided by
    /// no statement, so `checks/49-read-authorization` refuses a crate of a node's that serves a table without one.
    fn policy() -> Option<(Box<dyn Authorizer>, Authority)> {
        None
    }
    /// What hears this machine's moves.
    fn watch() -> Option<Box<dyn MoveWatch>> {
        None
    }
}

/// What a host makes the one production machine from, for the app `T` names. It is no machine itself: what it makes is
/// a [`PlatformMachine`] beside a [`ServedMachine`] over a [`MoveMachine`], which is what a node runs for every actor
/// it holds, so there is no second implementation of [`ActorMachine`] to differ from them.
#[derive(Debug)]
pub struct MachineFrom<T>(PhantomData<T>);

impl<T: MoveTable> MakesMachine for MachineFrom<T> {
    type Machine = PlatformMachine;
    fn machine() -> PlatformMachine {
        let mut moves = MoveMachine::new(T::table(), T::serving());
        moves.watch = T::watch();
        moves.bundle_of = Some(BundleOf(T::bundle_of));
        let moves = match T::policy() {
            Some((authorizer, authority)) => moves.under_policy(authorizer, authority),
            None => moves,
        };
        PlatformMachine::beside(ServedMachine::serving_only(moves))
    }
}

/// The app's policy as it is asked of a record that isn't there ([`Authorizer::of_nothing`]). It is an authorizer, so it is held
/// here, where a machine holds its authorizer (decision 99).
#[derive(Clone, Copy, Debug)]
pub struct StatelessAuthorizer<'a>(&'a dyn Authorizer);

impl<'a> StatelessAuthorizer<'a> {
    /// This authorizer, as the one that answers for a record that isn't there.
    #[must_use]
    pub const fn new(authorizer: &'a dyn Authorizer) -> Self {
        Self(authorizer)
    }

    /// The authorizer that answers for a record that isn't there.
    #[must_use]
    pub const fn authorizer(self) -> &'a dyn Authorizer {
        self.0
    }
}

/// "The kernel takes the first of the candidate moves the spec lists for that result whose guard holds over the result
/// and the current state of the record's actor" (S-MODULE-06): the step alone, written nowhere and told to no watcher,
/// gets past this move's from-statuses, its record's presence and its guard, over an input the answer can be.
pub fn guard_holds(
    (app, table): (&App, &TransitionTable),
    records: &ActorRecords,
    request: &MoveRequest,
    now: &Time,
) -> bool {
    let Some(declared) = app.action(&request.set, &request.action) else {
        return false;
    };
    let Ok(one) = move_of(app, request, declared, Cause::ModuleAnswer, now) else {
        return false;
    };
    match step(table, records, &one) {
        StepOutcome::Refused(refused) => !matches!(
            refused.refusal,
            Refusal::UndeclaredAction
                | Refusal::RecordExists
                | Refusal::NoSuchRecord
                | Refusal::WrongStatus
                | Refusal::Guard { .. }
        ),
        StepOutcome::Applied(_) => true,
    }
}

/// What the app's policy says of this move before any of it runs, asked with `ask`, whose answer `goes_on` says is a
/// permit: of a record that stands at these fields, or of nothing. A statement reads the record as it stands (S-AUTH-05),
/// so this can be asked first, and one that reads a record that isn't there holds nothing ([`Authorizer::of_nothing`]). A
/// first move is about what it would make, so what's asked of it never looks at whether something is there: nothing, and
/// only if that lets no one through, what the step makes of it as if nothing were, or if the step refuses that, nothing
/// still. So a statement of a first move reads what it would make, as it did after the step, and its answer says nothing of
/// the record.
pub fn asked_first<R>(
    table: &TransitionTable,
    (authorizer, authority): (&dyn Authorizer, &Authority),
    (declared, one, records, stands): (&Action, &Move, &ActorRecords, Option<&BTreeMap<Name, Value>>),
    ask: impl Fn(&dyn Authorizer, &PolicyRequest) -> R,
    goes_on: impl Fn(&R) -> bool,
) -> R {
    let stands = stands.filter(|_| !matches!(declared.sources, Sources::Absent | Sources::Imported));
    if let Some(fields) = stands {
        return ask(
            authorizer,
            &PolicyRequest::before_its_step(one, declared, Some(fields), authority),
        );
    }
    let of_nothing = PolicyRequest::before_its_step(one, declared, None, authority);
    let said = ask(authorizer.of_nothing().authorizer(), &of_nothing);
    if matches!(declared.sources, Sources::Statuses(_)) || goes_on(&said) {
        return said;
    }
    let without = records.without(&declared.record, &one.record);
    match step(table, &without, one) {
        StepOutcome::Applied(moved) => ask(
            authorizer,
            &PolicyRequest::for_move(one, declared, &without, &moved, authority),
        ),
        StepOutcome::Refused(_) => said,
    }
}

/// The move this request asks of this action, if its action's closed schema takes its input. It is public so that
/// whatever asks the authorizer again of a commit (the DST suite's `inv_authz`) builds the move as the machine does, from the
/// request its caller sent, and copies none of it.
pub fn move_of(
    app: &App,
    request: &MoveRequest,
    declared: &Action,
    cause: Cause,
    now: &Time,
) -> Result<Move, InputRefusal> {
    let server = ServerValues {
        principal: request.principal.clone(),
        commit_time: now.clone(),
        stored_bytes: request.stored_bytes.clone(),
    };
    // A request's values come as their JSON forms from a route, which holds no table, and only what the kernel moves
    // itself is typed already.
    let read: Vec<(String, Value)>;
    let given = if cause == Cause::Request {
        read = read_by_its_schema(app, declared, &request.input);
        &read
    } else {
        &request.input
    };
    let input = declared.input.check_request(given, &server)?;
    if declared.sources == Sources::Imported {
        input.imported_times_in_order(now)?;
    }
    Ok(Move {
        set: request.set.clone(),
        action: request.action.clone(),
        record: request.record.clone(),
        input,
        now: now.clone(),
        principal: request.principal.clone(),
        cause,
    })
}

impl MoveMachine {
    /// From its next move on its authorizer decides under these grants (S-POLICY-04). A machine with no authorizer has nothing to
    /// read them.
    pub(crate) fn decides_under(&mut self, authority: Authority) {
        if let Some(under) = &mut self.authorizer {
            under.authority = authority;
        }
    }

    /// What this machine runs under.
    pub(crate) const fn serving(&self) -> &Serving {
        &self.serving
    }

    /// A due timer of an app held (S-EVOLVE-15) fires nothing. Its arming stays live, and only the commit that spends it
    /// fires it, so it fires once after the release. Its row goes, as a fired row the handler does not set again does,
    /// and the serve's commit sets it again from what the fold keeps of its arming (`serve_timers`). An arming that
    /// keeps nothing to set it from, as one a checkpoint of form 2 or before kept, goes back for another look
    /// `HELD_LOOK_AGAIN` later instead. A row whose arming is live no more fires nothing, as `on_timer` finds, and goes.
    /// The kernel's own wake-ups are no timer of the app's and go on, so a claim still settles, and what waits while the
    /// app is held is looked at again until it is served (`on_wake`).
    pub(crate) fn held_back(&self, timer: &DueTimer, txn: &mut impl Txn) -> Result<HeldBack, MachineError> {
        if Self::kernels_own(timer)? {
            return Ok(HeldBack::Fires);
        }
        let request = MoveRequest::from_bytes(&timer.payload)?;
        let log = self.log_so_far(txn)?;
        let arming = log.live_arming(&timer_of_row(&timer.name)?, &request);
        if arming.is_none_or(|armed| armed.fire.is_some()) {
            return Ok(HeldBack::UntilServed);
        }
        Self::look_again(timer, txn)
    }

    /// A held app's due timer, on a node that holds no bundle to read its actor's log under, goes back for another
    /// look later, as one whose arming keeps nothing to set it again from does.
    pub(crate) fn look_again(timer: &DueTimer, txn: &mut impl Txn) -> Result<HeldBack, MachineError> {
        if Self::kernels_own(timer)? {
            return Ok(HeldBack::Fires);
        }
        let deadline_ms = txn.now().saturating_add(HELD_LOOK_AGAIN.value().0);
        txn.set_timer(&timer.name, deadline_ms, &timer.payload, fire_retries())?;
        Ok(HeldBack::LooksAgain)
    }

    /// Whether a due timer is one of the kernel's own wake-ups, no timer of the app's.
    pub(crate) fn kernels_own(timer: &DueTimer) -> Result<bool, MachineError> {
        Ok(timer.name == WAKE_TIMER || ClaimWake::from_payload(&timer.payload)?.is_some())
    }

    /// The serve's commit (S-EVOLVE-15): every arming the log keeps live, with what its fire is made of, set again at
    /// its due time, or at once if that has passed, so a timer that came due while its app was held fires now, with no
    /// look at whether the app is served. Setting an arming's row again replaces it, so one that never came due is set
    /// as it was. Its fire is made under the served bundle, which declares each timer the held one did, as an evolution
    /// keeps every timer and action (`temper-check`'s evolution check).
    fn serve_timers(&self, log: &LogSoFar, now_ms: u64, txn: &mut impl Txn) -> Result<(), MachineError> {
        let mut timer_rows = Vec::new();
        for ((moved, timer), armed) in &log.timers {
            let (Some((set, record)), Some(fire)) = (moved, &armed.fire) else {
                continue;
            };
            let due_ms = seam_ms(&armed.due)
                .ok_or_else(|| MachineError(format!("{} is due at a time no seam takes", timer.as_str())))?;
            let fires = self.fire_of(timer, &fire.input, (armed.armed_at, record, &fire.made_as))?;
            timer_rows.push((
                seam_row_on(timer, set, record),
                Some((due_ms.max(now_ms), fires.to_bytes()?)),
            ));
        }
        put_timer_rows(timer_rows, txn)
    }

    pub(crate) const fn loaded(&self) -> &LoadedBundle {
        &self.table
    }

    /// From here on this serves what the app's pointer names at this position, with this table if that is another
    /// bundle than the one it serves. The authorizer was made over the old table, so it goes with it: an authorizer left behind is
    /// the old bundle's forbid deciding on (S-POLICY-01, L2-112).
    pub(crate) fn serve_under(
        &mut self,
        serving: Serving,
        table: Option<LoadedBundle>,
        (authorizers, running): (&impl AuthorizerFactory, &RunningScope),
    ) {
        if let Some(table) = table {
            self.table = table;
            self.held_fold.0.set(None);
            // What its host would load at its start is what it was started with, and the node has read past that.
            self.bundle_of = None;
            if let (Some(under), RunningScope::Actor(actor)) = (&mut self.authorizer, running) {
                under.authorizer =
                    Box::new(authorizers.authorizer_for_bundle(&serving.bundle, self.table.app(), &actor.app()));
            }
        }
        self.serving = serving;
    }

    /// What this bundle's converters take of this log, by the bundle each record was last written under, as one move
    /// through the authorizer, for the commit that fills its next position. A record no converter takes stays as it is.
    fn conversions(&self, position: u64, log: &LogSoFar, now: &Time) -> Result<Option<AuthorizedMove>, MachineError> {
        // An app's index holds copies of other actors' records, never records of its own: a copy takes a converted
        // record when the record's own actor's conversion commit is fed to it (S-READ-04), so the index converts none.
        if log.converts.is_empty() || self.runs_the_index() {
            return Ok(None);
        }
        let app = self.table.app();
        let taken = log
            .converts
            .iter()
            .filter_map(|((_, id), at)| Some((app.converters.get(*at)?, id)));
        let taken: Vec<(&Converter, &OpaqueId)> = taken.collect();
        let asked = kernel_request(Vec::new())?;
        let moved = log
            .records
            .conversion_of(app, &taken, (now, &asked.principal))
            .map_err(|why| MachineError(format!("a converter could not run: {why:?}")))?;
        let server = ServerValues {
            principal: asked.principal.clone(),
            commit_time: now.clone(),
            stored_bytes: None,
        };
        let one = Move {
            set: asked.set,
            action: asked.action,
            record: asked.record,
            input: InputSchema { keys: Vec::new() }
                .check_request(&[], &server)
                .map_err(|why| MachineError(format!("a conversion's input does not check: {why:?}")))?,
            now: now.clone(),
            principal: asked.principal,
            cause: Cause::Request,
        };
        let Some(under) = &self.authorizer else {
            return Err(MachineError(String::from(
                "no host has handed this machine an authorizer, and a conversion passes through one",
            )));
        };
        struct ConversionSide<'a>(&'a UnderPolicy);

        impl PolicySide for ConversionSide<'_> {
            fn authorize(&self, asked: &WriteAsked<'_>) -> Result<Authorized<WriteRecord>, NotAuthorized> {
                let Some(authorizer) = self.0.authorizer.for_conversion() else {
                    return Err(NotAuthorized::Refused);
                };
                let request = PolicyRequest::for_write(asked, &self.0.authority);
                authorizer.authorize(&request, asked.position)
            }
        }

        authorize(moved, &log.records, &one, position, &ConversionSide(under))
            .map(Some)
            .map_err(|why| MachineError(format!("the authorizer stopped a conversion: {why:?}")))
    }

    /// This log with what its bundle's converters take appended first, as one commit of the kernel's, if they take
    /// anything. Each such record is then under this bundle, so nothing converts it again.
    fn converted_first(&mut self, position: u64, log: LogSoFar, txn: &mut impl Txn) -> Result<LogSoFar, MachineError> {
        let commit_time = log.commit_time(txn.now());
        let Some(authorized) = self.conversions(position, &log, &commit_time)? else {
            return Ok(log);
        };
        let written = written_records(&authorized)?;
        let request = kernel_request(Vec::new())?;
        let deploy = self.serving.control_position;
        let cause = CommitCause::Kernel(KernelCause::Conversion { deploy });
        let mut stored = Stored::at(request.commit_key(cause)?, commit_time.clone(), log.next_due());
        stored.written = written.clone();
        self.append_own(&request, cause, position, stored, txn)?;
        Ok(Self::with_converted(log, written, position, commit_time))
    }

    /// This log as a write would find it once its converters ran, with nothing appended: what an asked move is decided
    /// on, so that it is decided on the records its write would be (S-READ-08).
    fn seen_converted(&self, log: LogSoFar, txn: &impl Txn) -> Result<LogSoFar, MachineError> {
        let (position, commit_time) = (log.next_position, log.commit_time(txn.now()));
        match self.conversions(position, &log, &commit_time)? {
            Some(authorized) => Ok(Self::with_converted(
                log,
                written_records(&authorized)?,
                position,
                commit_time,
            )),
            None => Ok(log),
        }
    }

    /// This log with these converted records written at this position.
    fn with_converted(mut log: LogSoFar, written: Vec<WrittenRecord>, position: u64, commit_time: Time) -> LogSoFar {
        for one in written {
            log.records = log.records.with_stored(&one.record, &one.id, one.fields);
            let record = (one.record, one.id);
            log.wrote.insert(record.clone(), position);
            log.converts.remove(&record);
        }
        log.next_position = position.saturating_add(1);
        log.last_time = Some(commit_time);
        log
    }

    /// The policy of the bundle this machine serves.
    pub(crate) fn policy(&self) -> &Policy {
        &self.table.app().policy
    }

    /// Loads what this actor's app serves under, as this host holds it. An app whose bundle can't be loaded fails alone
    /// (S-TENANT-05).
    pub(crate) fn load_bundle(&mut self, running: Option<&RunningScope>) -> Result<(), StartFailure> {
        if let (Some(bundle_of), Some(RunningScope::Actor(actor))) = (&self.bundle_of, running) {
            let app = actor.scope().app_scope().app();
            let table = (bundle_of.0)(app).map_err(BundleUnreadable::start_failure)?;
            self.table = share_bundle(table, None);
            self.held_fold.0.set(None);
        }
        Ok(())
    }

    /// What the one step makes of this request on this log, for the commit at the position after it.
    fn decide(
        &mut self,
        (request, sender): (&MoveRequest, Option<&Value>),
        cause: Cause,
        now: &Time,
        log: &LogSoFar,
    ) -> Result<AuthorizedMove, RefusedFor> {
        let records = &log.records;
        let one = self.policy_first(request, cause, now, log)?;
        let Some(declared) = self.table.app().action(&request.set, &request.action) else {
            return Err(RefusedFor::UndeclaredAction);
        };
        // While its app is held (S-EVOLVE-15), a caller's move the policy lets through is refused for that alone, and
        // commits nothing (S-COMMIT-02), whatever its record holds; but for an importer's import, so an import under way
        // finishes. The import is known by its action alone: the bundle's import action, which the app's policy permits
        // to its importer (S-COMMIT-04), is enough until a grant record names the hold's importer, which replaces this
        // (t-v2-hold-checked-where-work-starts). A move of any other cause is
        // no caller's: a timer's waits at its host (`waits_while_held`), and a module run's answer waits with the run
        // (`run_effect_ask`).
        if (self.retired || (self.held && declared.sources != Sources::Imported)) && cause == Cause::Request {
            return Err(RefusedFor::AppHeld);
        }
        // A record is committed in the actor its id names, so a move here of another's finds nothing and makes nothing
        // (S-COMMIT-04).
        if !self.may_hold(declared, request, log) {
            return Err(RefusedFor::NoSuchRecord);
        }
        // An id of the form the kernel mints is the kernel's: a caller's first move under one is refused as an id no record
        // of a caller's can have, so a minted id names no record but its make's (decisions 174 and 191 (p)). Whether the
        // log wrote that record is asked of what it wrote, as `may_hold` asks, so no record leaves the fold here but
        // through the authorizer (S-READ-01).
        let first_move = matches!(
            declared.sources,
            Sources::Absent | Sources::Imported | Sources::Opening(_)
        );
        if cause == Cause::Request
            && first_move
            && is_minted_form(&request.record)
            && !log
                .wrote
                .contains_key(&(declared.record.clone(), request.record.clone()))
        {
            return Err(RefusedFor::InvalidId);
        }
        self.guard_reads(declared, &one, log)?;
        // A move a message caused reads the record that sent it, as the delivery handed it (decision 191 (j)).
        let outcome = match sender {
            Some(sender) => step_on_message(self.table.table(), records, &one, sender),
            None => step(self.table.table(), records, &one),
        };
        if let Some(watch) = &mut self.watch {
            watch.decided(records, (&one, sender), &outcome);
        }
        match outcome {
            StepOutcome::Refused(refused) => Err(refused.refusal.into()),
            StepOutcome::Applied(moved) => match timer_changes(moved.follow_ons()) {
                Err(timer) => Err(RefusedFor::EffectCannotApply { effect: timer.clone() }),
                Ok(_) => self.ask_policy((&one, request.only_roles.as_deref()), records, moved, log.next_position),
            },
        }
    }

    /// The move a timer fires, which is its payload: the timer's declared action on the record that armed it,
    /// as the identity stored when it was armed. What it carries says which arming it is (`fire_key`), and its
    /// commit keeps the key that arming stored, read there.
    fn fire_of(
        &self,
        timer: &Name,
        input: &BTreeMap<Name, Value>,
        (armed_at, record, armed_by): (u64, &OpaqueId, &MadeAs),
    ) -> Result<MoveRequest, MachineError> {
        let Some(declared) = self.table.app().timer(timer) else {
            return Err(MachineError(format!("{} is not a declared timer", timer.as_str())));
        };
        Ok(MoveRequest {
            set: declared.record.clone(),
            action: declared.fires.clone(),
            record: record.clone(),
            input: input
                .iter()
                .map(|(key, value)| (String::from(key.as_str()), value.clone()))
                .collect(),
            principal: armed_by.principal.clone(),
            key: fire_key(armed_at, timer),
            trace_context: armed_by.trace_context.clone(),
            platform_positions: Vec::new(),
            stored_bytes: None,
            only_roles: None,
            standing: armed_by.standing,
            asked: None,
        })
    }

    /// What this request gets as a repeat, if a commit of this log holds its key: its first receipt, or the typed conflict
    /// if that commit was another write, which only who may make this move hears ([`Self::refused_first`]) (S-COMMIT-03).
    fn repeat_of(
        log: &LogSoFar,
        request: &MoveRequest,
        now: &Time,
        caps: Caps,
        txn: &mut impl Txn,
    ) -> Result<Option<MoveReply>, MachineError> {
        // What is no key is no commit's, so it repeats none.
        let Ok(key) = request.commit_key(CommitCause::Move(Cause::Request)) else {
            return Ok(None);
        };
        let Some(entry) = log.answering(&key, now, caps, txn)? else {
            return Ok(None);
        };
        let digest = move_digest(request)?;
        let same = entry.fingerprint == fingerprint(&request.action, &digest, &request.principal)?;
        Ok(Some(entry.heard_by(same)))
    }

    /// What the policy says of this request, if it would stop it first, for a refusal about to say something of its log
    /// or its record: only who may make the move hears that (decision 99).
    fn refused_first(&self, request: &MoveRequest, now: &Time, log: &LogSoFar) -> Option<RefusedFor> {
        self.policy_first(request, Cause::Request, now, log).err()
    }

    /// What this request hears as a repeat: its first receipt, or that its key names another write, if the policy lets it
    /// make this move. To anyone else that key is no repeat of anything.
    fn heard_as_a_repeat(
        &self,
        log: &LogSoFar,
        request: &MoveRequest,
        now: &Time,
        txn: &mut impl Txn,
    ) -> Result<Option<MoveReply>, MachineError> {
        let repeat = Self::repeat_of(log, request, now, self.caps, txn)?;
        Ok(repeat.filter(|reply| {
            !matches!(reply, MoveReply::Refused { .. }) || self.refused_first(request, now, log).is_none()
        }))
    }

    /// May the caller of this request hear how far its log has come, of a refusal for this? What couldn't be put to the
    /// policy says so only to a caller the read authorizer would let read what it names: a record of its action's type, or of
    /// any type if it has no action. A registry's log is the kernel's, and says nothing to anyone. The rest are the
    /// reply's to say, [`RefusedFor::says_how_far_its_log_is`] of what a caller hears.
    fn may_hear_how_far(&self, reason: &RefusedFor, request: &MoveRequest, now: &Time, log: &LogSoFar) -> bool {
        if matches!(reason, RefusedFor::NoSuchRecord) {
            return !names_a_registry(self.table.app(), &request.record);
        }
        if !matches!(reason, RefusedFor::UndeclaredAction | RefusedFor::BadInput { .. }) {
            return true;
        }
        let at = ReadAt {
            cause: Cause::Request,
            now,
        };
        let of_its_action = self
            .table
            .app()
            .action(&request.set, &request.action)
            .map(|declared| &declared.record);
        let may_read = |record: &Name| match log.stored(record, &request.record) {
            Some(stored) => matches!(
                AuthorizedRead::mint(stored, &request.principal, at, self.authorizer.as_ref()),
                Minted::Read(_)
            ),
            None => {
                let named = (record, &request.record);
                read_of_nothing(named, &request.principal, at, self.authorizer.as_ref()) == ReadOfNothing::MayHear
            }
        };
        let types = self.table.app().records.iter().map(|record| &record.name);
        let asked_of = |record: &&Name| of_its_action.is_none_or(|named| named == *record);
        types.filter(asked_of).any(may_read)
    }

    /// What a caller asked about its moves, of the log as this transaction sees it, which it leaves as it found it, read
    /// once for them all. Each move is decided as its own commit would be, on the records its write would find, and
    /// nothing of that is kept: `decide` writes nothing, so a move's answer is the one it gets asked alone. A move whose
    /// key a commit already took is that commit's repeat, as its write would hear.
    fn run_asked(&mut self, asked: &AskedMove, txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let log = self.log_so_far(txn)?;
        let position = log.last_position();
        let now = log.commit_time(txn.now());
        let log = self.seen_converted(log, txn)?;
        let mut answers = Vec::with_capacity(asked.requests.len());
        for request in &asked.requests {
            answers.push(match self.heard_as_a_repeat(&log, request, &now, txn)? {
                Some(reply) => AskedAnswer::Repeat(reply),
                None if asked.repeat_only => AskedAnswer::NotARepeat,
                None => self.decided_asked(request, position, &now, &log),
            });
        }
        AskedAnswer::all_to_bytes(&answers)
    }

    /// The actor's records whole at the position its log stands at, for a simulation (S-READ-10): read as a read of
    /// one record reads them, each as this bundle's converters map it, and nothing of that is kept. An ask that names a
    /// reader is answered them only if the authorizer lets that reader read every one of them, every field.
    fn run_snapshot(&self, asked: &SnapshotAsk, txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let mut log = self.log_so_far(txn)?;
        let now = log.commit_time(txn.now());
        if let Some(converted) = self.conversions(log.next_position, &log, &now)? {
            log.records = converted.moved().next_records().clone();
        }
        if let Some(reader) = &asked.reader {
            let at = ReadAt {
                cause: Cause::Request,
                now: &now,
            };
            let app = self.table.app();
            // Each record as `stored` gives it, in one walk of each type's rows: no position, no records.
            let held = &log.records;
            let mut each = log.last_position().into_iter().flat_map(|position| {
                app.records.iter().flat_map(move |declared| {
                    let records = held.records_of(&declared.name, |_| true);
                    records.map(move |(id, fields)| StoredRecord {
                        record: declared.name.clone(),
                        id: id.clone(),
                        position,
                        fields,
                    })
                })
            });
            let withheld = each.any(|stored| {
                let fields = stored.fields.len();
                match AuthorizedRead::mint(stored, reader, at, self.authorizer.as_ref()) {
                    Minted::Read(read) => read.fields().len() != fields,
                    Minted::Refused | Minted::Undecided { .. } => true,
                }
            });
            if withheld {
                return SnapshotReply::Withheld.to_bytes();
            }
        }
        let snapshot = ActorSnapshot::of(log.last_position(), self.table.app(), &log.records);
        SnapshotReply::Whole(snapshot).to_bytes()
    }

    /// An asked move decided on this log: allowed at this position, or refused for why, with how far the log is if its
    /// caller may hear it.
    fn decided_asked(
        &mut self,
        request: &MoveRequest,
        position: Option<u64>,
        now: &Time,
        log: &LogSoFar,
    ) -> AskedAnswer {
        match self.decide((request, None), Cause::Request, now, log) {
            Ok(_moved) => AskedAnswer::Allowed { position },
            Err(reason) => {
                let says = reason.says_how_far_its_log_is() && self.may_hear_how_far(&reason, request, now, log);
                let position = position.filter(|_| says);
                AskedAnswer::Refused { reason, position }
            }
        }
    }

    /// A caller's write, as its form asks: a move naming an id no record can have is refused first, and then it runs
    /// with what it depends on, if anything.
    fn run_asked_write(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        // A conditional write's id is read by its decoder, which fails on one no record can have, as on any bytes no
        // caller's encoder makes: `MoveRequest::to_bytes` writes no such id.
        let (asked, if_match) = match request.first() {
            Some(b'c') => Conditional::from_bytes(request).map(|asked| (asked.request, asked.if_match))?,
            _ if names_an_invalid_id(request) => {
                return MoveReply::Refused {
                    reason: RefusedFor::InvalidId,
                }
                .to_bytes(None);
            }
            _ => (MoveRequest::from_bytes(request)?, None),
        };
        let log = match self.log_so_far(txn) {
            Ok(log) => log,
            Err(why) => return Self::before_its_key(request, why),
        };
        let log = self.converted_first(log.next_position, log, txn)?;
        let reply = self.run_write(log.next_position, log, &asked, if_match, txn)?;
        self.replying(&asked, reply, txn)
    }

    /// What a route's move can't be, by what this bundle declares: its path's set is not the record its action moves
    /// (S-COMMIT-04), or a key of a field that keeps a text form came in another form (S-IR-06). A kernel's own move has
    /// no path and no form, so neither is asked of it. A repeat of a committed key gets its first receipt whatever this
    /// version says (S-COMMIT-03), so what it answers is the write's own.
    fn refused_on_its_route(&self, asked: &AskedOfASet, txn: &mut impl Txn) -> Result<Option<Vec<u8>>, MachineError> {
        let request = asked.request()?;
        let app = self.table.app();
        let Some(declared) = app.action(&request.set, &request.action) else {
            return Ok(None);
        };
        let (reason, input) = if declared.record != asked.set {
            (RefusedFor::UndeclaredAction, None)
        } else {
            let not_its_digits = |(key, value): &&(String, Value)| {
                !matches!(value, Value::Text(_))
                    && callers_key(declared, key).is_some_and(|one| field_keeping_text(app, declared, one).is_some())
            };
            let Some((key, _)) = request.input.iter().find(not_its_digits) else {
                return Ok(None);
            };
            let why = InputRefusal {
                key: key.clone(),
                reason: InputRefusalReason::WrongType,
            };
            let reason = RefusedFor::BadInput {
                why: format!("{why:?}"),
            };
            (reason, Some(why))
        };
        let log = match LogSoFar::read(app, txn) {
            Ok(log) => log,
            Err(why) => return Self::before_its_key(&asked.asked, why).map(Some),
        };
        let now = log.commit_time(txn.now());
        match self.heard_as_a_repeat(&log, &request, &now, txn) {
            Ok(Some(_)) => return Ok(None),
            Ok(None) => {}
            Err(why) => return Self::before_its_key(&asked.asked, why).map(Some),
        }
        let told = refusal::of_move(app, &request, &reason, None, input.as_ref());
        let decided_on = log
            .last_position()
            .filter(|_| self.may_hear_how_far(&reason, &request, &now, &log));
        MoveReply::Refused { reason }
            .telling(decided_on, told.as_ref())
            .map(Some)
    }

    /// A caller's write. A write with no key is refused, then a repeat of a committed key by its own caller is answered
    /// from its entry, before anything reads the move, its If-Match or the bundle now serving (S-COMMIT-03), and only
    /// then does the write run. What says something of the log or the record past that goes only to who may make the
    /// move, which the policy says first (decision 99). Comes back with its reply and the last position of the
    /// log it was decided on, if it may say that.
    fn run_write(
        &mut self,
        position: u64,
        log: LogSoFar,
        request: &MoveRequest,
        if_match: Option<u64>,
        txn: &mut impl Txn,
    ) -> Result<(MoveReply, Option<u64>), MachineError> {
        let decided_on = log.last_position();
        let now = log.commit_time(txn.now());
        let may_hear = |reason: &RefusedFor| self.may_hear_how_far(reason, request, &now, &log);
        let refused_first = |reason: RefusedFor| {
            let told = decided_on.filter(|_| may_hear(&reason));
            Ok((MoveReply::Refused { reason }, told))
        };
        if !is_a_callers_key(&request.key) {
            let told = match self.refused_first(request, &now, &log) {
                Some(first) => decided_on.filter(|_| first.says_how_far_its_log_is() && may_hear(&first)),
                None => decided_on,
            };
            let reason = RefusedFor::NoKey;
            return Ok((MoveReply::Refused { reason }, told));
        }
        let repeat = match Self::repeat_of(&log, request, &now, self.caps, txn) {
            Ok(repeat) => repeat,
            // The lookup itself failed, so this try can say nothing of an earlier one under its key (DST findings 185).
            Err(why) => return Ok((MoveReply::BeforeItsKey { why: why.0 }, None)),
        };
        if let Some(reply) = repeat {
            if matches!(reply, MoveReply::Refused { .. })
                && let Some(first) = self.refused_first(request, &now, &log)
            {
                return refused_first(first);
            }
            return Ok((reply, decided_on));
        }
        if let (Some(seen_at), Some(declared)) = (if_match, self.table.app().action(&request.set, &request.action)) {
            let record = (declared.record.clone(), request.record.clone());
            if log.wrote.get(&record).is_some_and(|wrote_at| *wrote_at > seen_at) {
                let first = self.refused_first(request, &now, &log);
                return refused_first(first.unwrap_or(RefusedFor::RecordMoved));
            }
        }
        self.commit_move(position, log, request, Cause::Request, None, txn)
    }

    /// The actor a move's record names (S-COMMIT-04).
    fn actor_of_move(&self, request: &MoveRequest) -> OpaqueId {
        let record = self
            .table
            .app()
            .action(&request.set, &request.action)
            .map(|declared| &declared.record);
        record.map_or_else(
            || request.record.clone(),
            |record| actor_of_record(self.table.app(), record, &request.record),
        )
    }

    /// What names another actor could not have been meant for this one: a caller's routing never sends it here. It
    /// runs nothing, and its caller hears that. A transaction with no host behind it has no name to compare.
    fn is_for_me(&self, named: &str, what: &str) -> Result<(), MachineError> {
        match &self.own_name {
            Some(me) if me != named => Err(MachineError(format!("{what} for {named} reached {me}"))),
            Some(_) | None => Ok(()),
        }
    }

    /// Whether this move's record can be in this actor: its id names this actor, or its log wrote it, as a move may make a
    /// child under an id its own expression gives. A transaction with no host behind it has no name to compare.
    fn may_hold(&self, declared: &Action, request: &MoveRequest, log: &LogSoFar) -> bool {
        self.own_name.as_deref().is_none_or(|me| {
            is_actor_of(me, self.table.app(), &declared.record, &request.record)
                || log
                    .wrote
                    .contains_key(&(declared.record.clone(), request.record.clone()))
        })
    }

    /// What a move's follow-ons are keyed by: the sending actor, by its own name, which for an app's record is what the authorizer
    /// names it, of its type and its id. One id may name records of several types, each in an actor of its own (decision
    /// 164 (s)), and two of them committing at one place under one key would otherwise send one key twice, which their
    /// receiver takes as one message's repeat (DST findings 173). A machine with no host behind it has no name of its own,
    /// so it takes its record's canonical actor name; a move of no action this bundle declares sends nothing.
    fn sender_of(&self, request: &MoveRequest) -> String {
        if let Some(me) = &self.own_name {
            return me.clone();
        }
        let app = self.table.app();
        app.action(&request.set, &request.action).map_or_else(
            || String::from(request.record.as_str()),
            |declared| actor_name_of(app, &declared.record, &request.record),
        )
    }

    /// The type of the first of these records that this actor doesn't hold by its id, if one is: a record is committed in
    /// the actor its id names (S-COMMIT-04), so a move that would write a child under another record's id, or under the id
    /// of a record nobody made, writes nothing here, where no request naming that id would find it (DST findings 155).
    /// A transaction with no host behind it has no name to compare, as in `may_hold`.
    fn held_by_another(&self, written: &[WrittenRecord]) -> Option<Name> {
        let me = self.own_name.as_deref()?;
        let app = self.table.app();
        let stray = written.iter().find(|one| !is_actor_of(me, app, &one.record, &one.id));
        stray.map(|one| one.record.clone())
    }

    /// The same of a move, whose record's actor has its canonical name (DST findings 171).
    fn move_is_for_me(&self, request: &MoveRequest, what: &str) -> Result<(), MachineError> {
        let (Some(me), Some(declared)) = (&self.own_name, self.table.app().action(&request.set, &request.action))
        else {
            return Ok(());
        };
        if is_actor_of(me, self.table.app(), &declared.record, &request.record) {
            return Ok(());
        }
        let named = request.record.as_str();
        Err(MachineError(format!("{what} for {named} reached {me}")))
    }

    /// The claims a move that gives these values needs at this epoch and position, each named by what its id is a
    /// digest of, so a task holding them can commit only as this very move at this very place (S-COMMIT-04).
    fn claims_needed(&self, request: &MoveRequest, keys: &KeyChanges, epoch: u64, position: u64) -> Vec<NeededClaim> {
        let named = self.actor_of_move(request);
        let claiming = self.own_name.as_deref().unwrap_or_else(|| named.as_str());
        keys.gives
            .iter()
            .map(|given| NeededClaim {
                claim: claim_id(ClaimParts {
                    claiming,
                    key: &request.key,
                    holder: &given.holder,
                    slot: &given.slot,
                    epoch,
                    position,
                }),
                holder: given.holder.clone(),
                record: given.record.clone(),
                id: given.id.clone(),
                key: given.key.clone(),
                slot: given.slot.clone(),
            })
            .collect()
    }

    /// One move as one append on this log, at the position after it, and if it is a timer's fire, that timer's
    /// arming spent in the same row, under the key that arming stored. Comes back with its reply and the last
    /// position of the log it was decided on. The position comes by itself, since a log holds text that a row's key
    /// must not be read as made from.
    fn commit_move(
        &mut self,
        position: u64,
        log: LogSoFar,
        request: &MoveRequest,
        cause: Cause,
        fired: Option<(&Name, u64)>,
        txn: &mut impl Txn,
    ) -> Result<(MoveReply, Option<u64>), MachineError> {
        self.commit_journaling(
            position,
            log,
            (request, cause, None, None),
            fired,
            (Vec::new(), Vec::new()),
            txn,
        )
    }

    /// The same, and this commit also journals these of outside effects, whatever becomes of its move. Whatever
    /// effects its move asks are stored with their keys and labels, and the actor's one wake-up in this same
    /// transaction looks after each record's first effect still waiting (S-WORK-01).
    fn commit_journaling(
        &mut self,
        position: u64,
        mut log: LogSoFar,
        (request, cause, answers, carried): (&MoveRequest, Cause, Option<u64>, Option<Carried>),
        fired: Option<(&Name, u64)>,
        (journal, calls_ended): (Vec<EffectEntry>, Vec<ModuleEntry>),
        txn: &mut impl Txn,
    ) -> Result<(MoveReply, Option<u64>), MachineError> {
        let decided_on = log.last_position();
        let armed = log.spend_arming(fired);
        let caused_by = armed.as_ref().map(|armed| armed.armed_at).or(answers);
        let key = armed.map_or_else(|| request.commit_key(CommitCause::Move(cause)), |armed| Ok(armed.key))?;
        let commit_time = log.commit_time(txn.now());
        let time_ms = seam_ms(&commit_time).unwrap_or(0);
        let ended_effects = log.effects.journal(&journal, time_ms);
        let ended_calls = log.calls.journal(&calls_ended);
        log.start_next_waits(ended_effects.into_iter().chain(ended_calls), time_ms);
        log.wake_due = log.next_outside_wake(self.table.app());
        let mut stored = Stored::at(key, commit_time, log.next_due());
        let touches_effects = !journal.is_empty() || !calls_ended.is_empty();
        let mut leaves_work = false;
        let mut sent_by = None;
        if let Some(carried) = carried {
            stored.key = carried.key;
            stored.message_outcome = carried.message_outcome;
            sent_by = carried.sender;
        }
        stored.effect_journal = journal;
        stored.module_journal = calls_ended;
        stored.fired = fired.map(|(timer, _)| timer.clone());
        stored.caused_by = caused_by;
        stored.moved = Some((request.set.clone(), request.record.clone()));
        let at = (request, position, time_ms);
        let mut told = None;
        // The timer rows this move arms (a row's name, its deadline and fire) or cancels (a name and none), written
        // after its commit is appended: in the same transaction, but after a checkpoint the commit is due takes out
        // what it frees, so a timer row a store at its cap has no page for finds one (S-LOG-10).
        let mut timer_rows = Vec::new();
        match self.decide((request, sent_by.as_ref()), cause, &stored.commit_time, &log) {
            // A refused request answers its caller and writes nothing of its own (S-COMMIT-02).
            Err(reason) if cause == Cause::Request => {
                let told = decided_on.filter(|_| self.may_hear_how_far(&reason, request, &stored.commit_time, &log));
                return Ok((MoveReply::Refused { reason }, told));
            }
            Err(reason) => stored.refused = Some(reason),
            Ok(moved) => {
                // What the authorizer let through is for this position and no other.
                if moved.position() != position {
                    return Err(MachineError(format!(
                        "a move was authorized for position {}, not {position}",
                        moved.position()
                    )));
                }
                let changed = written_records(&moved)?;
                let values = key_changes(self.table.app(), |record, id| log.stored(record, id), &changed)?;
                let claims = self.claims_needed(request, &values, txn.epoch(), position);
                let unheld = if let Some(record) = self.held_by_another(&changed) {
                    Some(RefusedFor::ChildOfAnother { record })
                } else if let Some((key, by)) = values.twice.clone() {
                    Some(RefusedFor::KeyHeld { key, by: Some(by) })
                } else if claims.iter().all(|one| log.claims.may_carry(&log.grants, &one.claim)) {
                    None
                } else {
                    Some(RefusedFor::NeedsClaims {
                        epoch: txn.epoch(),
                        position,
                        claims: claims.clone(),
                    })
                };
                if let Some(reason) = unheld {
                    // It writes nothing, and nothing has touched the seam. A kernel move has no task to claim for
                    // it, so it journals why, like any refused kernel move.
                    if cause == Cause::Request {
                        return Ok((MoveReply::Refused { reason }, decided_on));
                    }
                    if let Some(told) = MoveTold::of(self.table.app(), at, &log.records, (&[], Some(&reason))) {
                        self.told.push(told);
                    }
                    stored.refused = Some(reason);
                    let reply = self.append_own(request, CommitCause::Move(cause), position, stored, txn)?;
                    if touches_effects {
                        set_wake(log.wake_after_commit(false, time_ms), txn)?;
                    }
                    return Ok((reply, decided_on));
                }
                let changes = timer_changes(moved.follow_ons())
                    .map_err(|_| MachineError(format!("{} arms a timer no seam takes", request.action.as_str())))?;
                // The authorizer's name of this record's actor, of its type and its id, tells apart what two actors' commits
                // leave, two records of two types under one id among them (DST findings 173).
                let sender = self.sender_of(request);
                let steps = (0_u64..).zip(moved.follow_ons());
                let keys: Vec<CommitKey> = steps
                    .map(|(step, _)| follow_on_key(&sender, &stored.key, position, step))
                    .collect();
                let made_as = MadeAs::of(request);
                let armed = (position, stored.moved.as_ref(), Some(&made_as));
                let unnamed_ended = log.follow_timers(&changes, moved.follow_ons(), armed, &keys)?;
                for change in &changes {
                    match change {
                        TimerChange::Set {
                            timer,
                            deadline_ms,
                            input,
                            ..
                        } => {
                            let armed_by = (position, &request.record, &made_as);
                            let fires = self.fire_of(timer, input, armed_by)?.to_bytes()?;
                            timer_rows.push((seam_row(timer, request), Some((*deadline_ms, fires))));
                        }
                        TimerChange::Cancel { timer } => timer_rows.push((seam_row(timer, request), None)),
                    }
                }
                timer_rows.extend(unnamed_ended.iter().map(|timer| (String::from(timer.as_str()), None)));
                leaves_work = delivery::leaves_work(moved.follow_ons()) || !values.gives_up.is_empty();
                stored.claims = claims
                    .into_iter()
                    .map(|one| ClaimFact::Carried { claim: one.claim })
                    .collect();
                // What it gives up is released by a message after this commit, the kernel's own, which its claim facts
                // hold at the places after what the step left, never among the step's follow-ons (S-WORK-05).
                let after = u64::try_from(moved.follow_ons().len()).unwrap_or(u64::MAX);
                for (step, given) in (after..).zip(&values.gives_up) {
                    let key = follow_on_key(&self.sender_of(request), &stored.key, position, step);
                    stored.claims.push(gives_up(given, key));
                }
                let asked = self.effects_of(request, moved.follow_ons(), &keys);
                let asker = (
                    &request.principal,
                    request.standing,
                    request.trace_context.as_slice(),
                    &request.set,
                );
                log.effects
                    .asked_now(&asked, moved.follow_ons(), asker, (position, time_ms));
                let called = calls_of(request, moved.follow_ons(), &keys);
                log.calls
                    .asked_now(&called, moved.follow_ons(), asker, (position, time_ms));
                log.wake_due = log.next_outside_wake(self.table.app());
                stored.asked_effects = asked;
                stored.asked_modules = called;
                let written = written_records(&moved)?;
                stored.follow_on_keys = keys;
                stored.holding_move(moved, written, log.next_due());
                told = MoveTold::of(self.table.app(), at, &log.records, (&stored.written, None));
            }
        }
        let touches_effects = touches_effects || !stored.asked_effects.is_empty() || !stored.asked_modules.is_empty();
        let told = told.or_else(|| MoveTold::of(self.table.app(), at, &log.records, (&[], stored.refused.as_ref())));
        if let Some(told) = told {
            self.told.push(told);
        }
        let reply = self.append_own(request, CommitCause::Move(cause), position, stored, txn)?;
        put_timer_rows(timer_rows, txn)?;
        if touches_effects || leaves_work {
            set_wake(log.wake_after_commit(leaves_work, time_ms), txn)?;
        }
        Ok((reply, decided_on))
    }

    /// The outside effects among these follow-ons, each with its stored key and its destination's label.
    fn effects_of(&self, request: &MoveRequest, follow_ons: &[Planned<Value>], keys: &[CommitKey]) -> Vec<AskedEffect> {
        let mut asked = Vec::new();
        for (follow_on, key) in follow_ons.iter().zip(keys) {
            if let (Planned::OutsideCall { destination, .. }, CommitKey::Kernel(key)) = (follow_on, key) {
                let declared = destination_named(self.table.app(), destination);
                asked.push(AskedEffect {
                    destination: destination.clone(),
                    key: effect_key_text(key),
                    may_repeat: declared.is_none_or(Destination::may_repeat),
                    record: request.record.clone(),
                });
            }
        }
        asked
    }

    /// What a node-local task asks of this actor's effects (S-WORK-07), from the log folded here.
    fn run_effect_ask(&mut self, asked: EffectAsk, txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        // While its app is held (S-EVOLVE-15) none of its work starts or takes its next step: nothing is handed out, no
        // attempt or egress call leaves, and no module run's end is taken, which would move its record. It pauses, and
        // goes on once the app is served, when the serve's commit or its actor's wake-up looks again: a module run goes
        // again from its journal, which hands back each reply it holds, so each call leaves once and the run ends once.
        // What already left ends as it is heard.
        if self.held {
            match &asked {
                EffectAsk::Next => {
                    return Working {
                        epoch: txn.epoch(),
                        slots: Vec::new(),
                    }
                    .to_bytes();
                }
                EffectAsk::Begin { .. } => return GoAhead::No.to_bytes(),
                EffectAsk::EgressCall { .. } => return EgressGoAhead::Stop.to_bytes(),
                EffectAsk::ModuleEnded { .. } => return Ok(Vec::new()),
                EffectAsk::End { .. }
                | EffectAsk::Close { .. }
                | EffectAsk::Queried { .. }
                | EffectAsk::EgressEnded { .. } => {}
            }
        }
        let log = self.log_so_far(txn)?;
        let position = log.next_position;
        match asked {
            EffectAsk::Next => {
                let now = seam_ms(&log.commit_time(txn.now())).unwrap_or(0);
                let slots = log.next_outside_work(now, self.table.app());
                Working {
                    epoch: txn.epoch(),
                    slots,
                }
                .to_bytes()
            }
            EffectAsk::Begin { key, attempt, epoch } => self
                .begin_attempt(position, log, &key, (attempt, epoch), txn)?
                .to_bytes(),
            EffectAsk::End {
                key,
                attempt,
                heard,
                jitter,
            } => {
                self.attempt_ended(position, log, &key, (attempt, jitter), heard, txn)?;
                Ok(Vec::new())
            }
            EffectAsk::Close {
                key,
                attempt,
                epoch,
                jitter,
            } => {
                if epoch == txn.epoch() {
                    self.attempt_ended(position, log, &key, (attempt, jitter), AttemptHeard::Unknown, txn)?;
                }
                Ok(Vec::new())
            }
            EffectAsk::Queried {
                key,
                attempt,
                done,
                jitter,
            } => {
                self.query_ended(position, log, &key, (attempt, jitter), done, txn)?;
                Ok(Vec::new())
            }
            EffectAsk::ModuleEnded {
                key,
                module,
                ended,
                instructions,
            } => {
                let entry = ModuleEntry {
                    key,
                    module,
                    ended,
                    instructions,
                };
                self.module_call_ended(position, log, entry, txn)?;
                Ok(Vec::new())
            }
            EffectAsk::EgressCall {
                key,
                place,
                request,
                epoch,
                instructions,
            } => self
                .egress_call(position, log, (&key, place), (&request, epoch, instructions), txn)?
                .to_bytes(),
            EffectAsk::EgressEnded { key, place, heard } => self
                .egress_call_ended(position, log, (&key, place), heard, txn)?
                .to_bytes(),
        }
    }

    /// A calling module's run asks for its egress call at this place (S-MODULE-11). Only the holder of the epoch it runs under
    /// may go on. A place its journal holds a reply for is handed that reply back, and nothing is sent, unless the request
    /// asked there now differs from the one journaled, which ends the run failed with nothing sent. A place with a start and
    /// no end belongs to a life that is gone, since a life never asks a place twice, so it ends unknown here and is never
    /// sent again blind. At the next place, past its most calls the run ends failed with no result, its earlier calls'
    /// effects standing (S-MODULE-09); to a destination its contract does not declare, the call is journaled refused and
    /// nothing leaves; otherwise its start is journaled, with the request's digest, and the rechecked reply is the go-ahead.
    fn egress_call(
        &mut self,
        position: u64,
        log: LogSoFar,
        (key, place): (&str, u32),
        (request, epoch, instructions): (&EgressRequest, u64, Count),
        txn: &mut impl Txn,
    ) -> Result<EgressGoAhead, MachineError> {
        let Some(run) = log.call_in_flight(key).cloned() else {
            return Ok(EgressGoAhead::Stop);
        };
        let app = self.table.app();
        let calling = app.module_contracts.iter().find(|one| one.name == run.module);
        let Some(ModuleForm::Calling { destinations }) = calling.map(|one| one.form.clone()) else {
            return Ok(EgressGoAhead::Stop);
        };
        if epoch != txn.epoch() {
            return Ok(EgressGoAhead::Stop);
        }
        let digest = request.digest();
        let ended_failed = |why| ModuleEntry {
            key: run.asked.key.clone(),
            module: run.module.clone(),
            ended: ModuleEnded::Failed(why),
            instructions,
        };
        let at = usize::try_from(place).unwrap_or(usize::MAX);
        if let Some(journaled) = run.egress.get(at) {
            if journaled.digest != digest {
                self.module_call_ended(position, log, ended_failed(FailedCall::RequestDiffered), txn)?;
                return Ok(EgressGoAhead::Stop);
            }
            if let Some(reply) = &journaled.reply {
                return Ok(EgressGoAhead::Reply(reply.clone()));
            }
            let ended = EgressEntry::Ended {
                key: run.asked.key.clone(),
                place,
                reply: EgressReply::Unknown,
            };
            self.journal_egress(position, log, &run, (b'r', place), alloc::vec![ended], txn)?;
            return Ok(EgressGoAhead::Reply(EgressReply::Unknown));
        }
        if at != run.egress.len() {
            return Ok(EgressGoAhead::Stop);
        }
        let Count(most) = CallLimits::for_module(app, &run.module).calls;
        if u64::from(place) >= most {
            self.module_call_ended(position, log, ended_failed(FailedCall::PastMostCalls), txn)?;
            return Ok(EgressGoAhead::Stop);
        }
        let started = EgressEntry::Started {
            key: run.asked.key.clone(),
            place,
            digest,
            epoch,
        };
        let declared = destination_named(app, &request.destination);
        if !destinations.contains(&request.destination) || declared.is_none() {
            let refused = EgressEntry::Ended {
                key: run.asked.key.clone(),
                place,
                reply: EgressReply::Refused,
            };
            self.journal_egress(position, log, &run, (b'c', place), alloc::vec![started, refused], txn)?;
            return Ok(EgressGoAhead::Reply(EgressReply::Refused));
        }
        // A module admitted under IR 18 or before that asks for a key names no place for it, and no bundle says one now
        // (S-DOOR-10), so nothing is sent, and the journal says why.
        if !request.old_form_keys.is_empty() {
            let refused = EgressEntry::Ended {
                key: run.asked.key.clone(),
                place,
                reply: EgressReply::KeyWithoutMiddleware,
            };
            self.journal_egress(position, log, &run, (b'c', place), alloc::vec![started, refused], txn)?;
            return Ok(EgressGoAhead::Reply(EgressReply::KeyWithoutMiddleware));
        }
        let go = EgressGoAhead::Send {
            key: egress_call_key(&run.asked.key, place)?,
            deadline: deadline_of(declared),
        };
        self.journal_egress(position, log, &run, (b'c', place), alloc::vec![started], txn)?;
        Ok(go)
    }

    /// A run's egress call at this place ended as its node heard it, so its end is journaled, the reply decoded as the module
    /// reads it, and the module is handed what the journal holds. A call already ended, by a later life that found it with no
    /// end, is handed what that journaled. A run that has ended, or a place it never started, is not to go on.
    fn egress_call_ended(
        &mut self,
        position: u64,
        log: LogSoFar,
        (key, place): (&str, u32),
        heard: EgressHeard,
        txn: &mut impl Txn,
    ) -> Result<EgressGoAhead, MachineError> {
        let Some(run) = log.call_in_flight(key).cloned() else {
            return Ok(EgressGoAhead::Stop);
        };
        let at = usize::try_from(place).unwrap_or(usize::MAX);
        let Some(journaled) = run.egress.get(at) else {
            return Ok(EgressGoAhead::Stop);
        };
        if let Some(reply) = &journaled.reply {
            if self.held {
                return Ok(EgressGoAhead::Stop);
            }
            return Ok(EgressGoAhead::Reply(reply.clone()));
        }
        let reply = heard.as_the_module_reads_it();
        let ended = EgressEntry::Ended {
            key: run.asked.key.clone(),
            place,
            reply: reply.clone(),
        };
        self.journal_egress(position, log, &run, (b'r', place), alloc::vec![ended], txn)?;
        if self.held {
            return Ok(EgressGoAhead::Stop);
        }
        Ok(EgressGoAhead::Reply(reply))
    }

    /// One bookkeeping commit about a run's egress call, as the platform (S-AUTH-07), holding what these say and nothing else.
    fn journal_egress(
        &mut self,
        position: u64,
        mut log: LogSoFar,
        run: &WaitingCall,
        (step, place): (u8, u32),
        journal: Vec<EgressEntry>,
        txn: &mut impl Txn,
    ) -> Result<(), MachineError> {
        let commit_time = log.commit_time(txn.now());
        let time_ms = seam_ms(&commit_time).unwrap_or(0);
        log.calls.egress_calls(&journal, time_ms);
        log.wake_due = log.next_outside_wake(self.table.app());
        let key = CommitKey::Kernel(effect_step_key(&run.asked.key, step, place)?);
        let mut stored = Stored::at(key, commit_time, log.next_due());
        stored.egress_journal = journal;
        stored.caused_by = Some(run.position);
        let cause = CommitCause::Kernel(KernelCause::Move { position: run.position });
        let request = kernel_request(run.trace_context.clone())?;
        self.append_own(&request, cause, position, stored, txn)?;
        set_wake(log.wake_after_commit(false, time_ms), txn)
    }

    /// A module call came out, so its commit journals how and what it ran (S-WORK-09), and what it comes to is the move its
    /// spec declares for that outcome (S-MODULE-06), as whoever the asking commit stored. No answer moves nothing, nor does a
    /// failure with no path, and each is a commit of the kernel's own. A call with an outcome already, its first end having
    /// got there, is nothing to this, and neither is a call that is not the first.
    fn module_call_ended(
        &mut self,
        position: u64,
        log: LogSoFar,
        entry: ModuleEntry,
        txn: &mut impl Txn,
    ) -> Result<(), MachineError> {
        let Some(call) = log.call_in_flight(&entry.key).cloned() else {
            return Ok(());
        };
        if call.module != entry.module {
            return Ok(());
        }
        let app = self.table.app();
        let candidates: &[Name] = match &entry.ended {
            ModuleEnded::Answered(Some(_)) => &call.paths.applied,
            ModuleEnded::Answered(None) => &[],
            ModuleEnded::Failed(_) => &call.paths.failed,
            ModuleEnded::Refused(_) => &call.paths.refused,
        };
        let key = effect_key_text(&effect_step_key(&call.asked.key, b'm', 0)?);
        let request_of = |action: &Name| {
            let input = match &entry.ended {
                ModuleEnded::Answered(Some(answer)) => answer_as_input(app.action(&call.set, action), answer),
                ModuleEnded::Answered(None) | ModuleEnded::Failed(_) | ModuleEnded::Refused(_) => Vec::new(),
            };
            MoveRequest {
                set: call.set.clone(),
                action: action.clone(),
                record: call.asked.record.clone(),
                input,
                principal: call.principal.clone(),
                key: key.clone(),
                trace_context: call.trace_context.clone(),
                platform_positions: Vec::new(),
                stored_bytes: None,
                only_roles: None,
                standing: call.standing,
                asked: None,
            }
        };
        // Whatever becomes of the candidate taken, refused by the policy or anything else, is what the outcome comes to,
        // and no later one is tried in its place. Where no candidate's guard holds, the last is journaled refused.
        let now = log.commit_time(txn.now());
        let mut taken = None;
        for action in candidates {
            let request = request_of(action);
            let holds = guard_holds((app, self.table.table()), &log.records, &request, &now);
            taken = Some(request);
            if holds {
                break;
            }
        }
        let Some(request) = taken else {
            return self.journal_module_call(position, log, &call, entry, txn);
        };
        self.commit_journaling(
            position,
            log,
            (&request, Cause::ModuleAnswer, Some(call.position), None),
            None,
            (Vec::new(), alloc::vec![entry]),
            txn,
        )?;
        Ok(())
    }

    /// One bookkeeping commit about a module call, as the platform (S-AUTH-07), holding its outcome and nothing else.
    fn journal_module_call(
        &mut self,
        position: u64,
        mut log: LogSoFar,
        call: &WaitingCall,
        entry: ModuleEntry,
        txn: &mut impl Txn,
    ) -> Result<(), MachineError> {
        let commit_time = log.commit_time(txn.now());
        let time_ms = seam_ms(&commit_time).unwrap_or(0);
        let journal = alloc::vec![entry];
        let ended = log.calls.journal(&journal);
        log.start_next_waits(ended, time_ms);
        log.wake_due = log.next_outside_wake(self.table.app());
        let key = CommitKey::Kernel(effect_step_key(&call.asked.key, b'm', 0)?);
        let mut stored = Stored::at(key, commit_time, log.next_due());
        stored.module_journal = journal;
        stored.caused_by = Some(call.position);
        let cause = CommitCause::Kernel(KernelCause::Move {
            position: call.position,
        });
        let request = kernel_request(call.trace_context.clone())?;
        self.append_own(&request, cause, position, stored, txn)?;
        set_wake(log.wake_after_commit(false, time_ms), txn)
    }

    /// Journals an attempt's start and answers with its go-ahead, or with no, if this holder may not begin it: the
    /// effect has moved on, it is not this holder's to send, or its time has not come. A resend past what its target
    /// keeps keys for and the effects' retry window begins nothing, and ends unknown; that window never stops a first
    /// attempt, however long it waited behind its record's other effects, as it bounds resends only (S-DOOR-12,
    /// S-WORK-07). A resend's go-ahead says how much of that window is left at this commit's time, since the recheck
    /// may let it go long after this start, and its node sends nothing once that much has passed on its own clocks.
    fn begin_attempt(
        &mut self,
        position: u64,
        log: LogSoFar,
        key: &str,
        (attempt, epoch): (u32, u64),
        txn: &mut impl Txn,
    ) -> Result<GoAhead, MachineError> {
        let Some(effect) = log.effect_in_flight(key).cloned() else {
            return Ok(GoAhead::No);
        };
        let (app, now) = (self.table.app(), log.commit_time(txn.now()));
        let now_ms = seam_ms(&now).unwrap_or(0);
        let declared = destination_named(app, &effect.asked.destination);
        let waits = effect.retry_at.is_some_and(|at| now_ms < at);
        if epoch != txn.epoch() || effect.open.is_some() || effect.started.saturating_add(1) != attempt || waits {
            return Ok(GoAhead::No);
        }
        if attempt > 1 && !effect.may_begin_at(now_ms, declared) {
            self.finish_effect(
                position,
                log,
                &effect,
                Vec::new(),
                (EffectOutcome::Unknown, Vec::new()),
                txn,
            )?;
            return Ok(GoAhead::No);
        }
        let go = GoAhead::Send {
            destination: effect.asked.destination.clone(),
            request: effect.request.clone(),
            refused_path: effect.paths.refused.clone(),
            deadline: deadline_of(declared),
            window_left: (attempt > 1).then(|| Milliseconds(effect.window_left(now_ms, declared))),
            trace: effect.trace_context.clone(),
        };
        let started = EffectEntry::Started {
            key: effect.asked.key.clone(),
            attempt,
            epoch,
        };
        self.journal_effect(position, log, &effect, (b's', attempt), alloc::vec![started], txn)?;
        Ok(go)
    }

    /// Journals how an attempt ended and what that comes to. A repeat, or an end that comes after this attempt was
    /// closed, finds no open attempt of that number, and changes nothing.
    fn attempt_ended(
        &mut self,
        position: u64,
        log: LogSoFar,
        key: &str,
        (attempt, jitter): (u32, u64),
        heard: AttemptHeard,
        txn: &mut impl Txn,
    ) -> Result<(), MachineError> {
        let Some(effect) = log.effect_in_flight(key).cloned() else {
            return Ok(());
        };
        if effect.open.is_none() || effect.started != attempt {
            return Ok(());
        }
        let now_ms = seam_ms(&log.commit_time(txn.now())).unwrap_or(0);
        let app = self.table.app();
        let declared = destination_named(app, &effect.asked.destination);
        let at_most_once = declared.is_some_and(|one| one.at_most_once);
        let queries = declared.is_some_and(|one| one.status_query.is_some());
        let ended = |end, retry_at| EffectEntry::Ended {
            key: String::from(key),
            attempt,
            end,
            retry_at,
        };
        let retry_at = effect.retry_time(now_ms, declared, jitter);
        let (end, come_to, input) = match heard {
            AttemptHeard::Answered(body) => {
                let applied = effect
                    .paths
                    .applied
                    .as_ref()
                    .and_then(|path| app.action(&effect.set, path));
                match decode_answer(applied, &body) {
                    Some(input) => (AttemptEnd::Answered, Some(EffectOutcome::Answered), input),
                    None => (AttemptEnd::Failed, Some(EffectOutcome::Failed), Vec::new()),
                }
            }
            AttemptHeard::Failed => (AttemptEnd::Failed, Some(EffectOutcome::Failed), Vec::new()),
            AttemptHeard::Refused(input) => (AttemptEnd::Refused, Some(EffectOutcome::Refused), input),
            AttemptHeard::Transient if at_most_once => (AttemptEnd::Transient, Some(EffectOutcome::Failed), Vec::new()),
            AttemptHeard::Transient => {
                let come_to = retry_at.is_none().then_some(EffectOutcome::Unknown);
                (AttemptEnd::Transient, come_to, Vec::new())
            }
            AttemptHeard::Unknown if at_most_once => (AttemptEnd::Unknown, Some(EffectOutcome::Unknown), Vec::new()),
            // Its query comes first, last attempt or not, and says what comes next.
            AttemptHeard::Unknown if queries => {
                let entry = ended(AttemptEnd::Unknown, None);
                return self.journal_effect(position, log, &effect, (b'e', attempt), alloc::vec![entry], txn);
            }
            AttemptHeard::Unknown => {
                let come_to = retry_at.is_none().then_some(EffectOutcome::Unknown);
                (AttemptEnd::Unknown, come_to, Vec::new())
            }
        };
        match come_to {
            Some(outcome) => self.finish_effect(
                position,
                log,
                &effect,
                alloc::vec![ended(end, None)],
                (outcome, input),
                txn,
            ),
            None => self.journal_effect(
                position,
                log,
                &effect,
                (b'e', attempt),
                alloc::vec![ended(end, retry_at)],
                txn,
            ),
        }
    }

    /// Journals how a status query ended and what that comes to: a done answer is the effect's outcome and begins
    /// nothing more, and anything else leaves the unknown to the resend, or if none may go, to the effect's end.
    fn query_ended(
        &mut self,
        position: u64,
        log: LogSoFar,
        key: &str,
        (attempt, jitter): (u32, u64),
        done: Option<Vec<u8>>,
        txn: &mut impl Txn,
    ) -> Result<(), MachineError> {
        let Some(effect) = log.effect_in_flight(key).cloned() else {
            return Ok(());
        };
        let waiting = effect.open.is_none() && effect.started == attempt && effect.queried != Some(attempt);
        if !waiting || effect.last_end != Some(AttemptEnd::Unknown) {
            return Ok(());
        }
        let now_ms = seam_ms(&log.commit_time(txn.now())).unwrap_or(0);
        let app = self.table.app();
        let queried = |done, retry_at| EffectEntry::Queried {
            key: String::from(key),
            attempt,
            done,
            retry_at,
        };
        if let Some(body) = done {
            let entries = alloc::vec![queried(true, None)];
            let applied = effect
                .paths
                .applied
                .as_ref()
                .and_then(|path| app.action(&effect.set, path));
            return match decode_answer(applied, &body) {
                Some(input) => {
                    self.finish_effect(position, log, &effect, entries, (EffectOutcome::Answered, input), txn)
                }
                None => self.finish_effect(
                    position,
                    log,
                    &effect,
                    entries,
                    (EffectOutcome::Failed, Vec::new()),
                    txn,
                ),
            };
        }
        let declared = destination_named(app, &effect.asked.destination);
        match effect.retry_time(now_ms, declared, jitter) {
            Some(retry_at) => {
                let entry = queried(false, Some(retry_at));
                self.journal_effect(position, log, &effect, (b'q', attempt), alloc::vec![entry], txn)
            }
            None => {
                let entries = alloc::vec![queried(false, None)];
                self.finish_effect(
                    position,
                    log,
                    &effect,
                    entries,
                    (EffectOutcome::Unknown, Vec::new()),
                    txn,
                )
            }
        }
    }

    /// One bookkeeping commit about an effect's move, as the platform (S-AUTH-07), holding these and nothing else,
    /// under a key of this step of this effect, and the actor's wake-up moved on in the same transaction.
    fn journal_effect(
        &mut self,
        position: u64,
        mut log: LogSoFar,
        effect: &WaitingEffect,
        (step, attempt): (u8, u32),
        journal: Vec<EffectEntry>,
        txn: &mut impl Txn,
    ) -> Result<(), MachineError> {
        let commit_time = log.commit_time(txn.now());
        let time_ms = seam_ms(&commit_time).unwrap_or(0);
        let ended = log.effects.journal(&journal, time_ms);
        log.start_next_waits(ended, time_ms);
        log.wake_due = log.next_outside_wake(self.table.app());
        let key = CommitKey::Kernel(effect_step_key(&effect.asked.key, step, attempt)?);
        let mut stored = Stored::at(key, commit_time, log.next_due());
        stored.effect_journal = journal;
        stored.caused_by = Some(effect.position);
        let cause = CommitCause::Kernel(KernelCause::Move {
            position: effect.position,
        });
        let request = kernel_request(effect.trace_context.clone())?;
        self.append_own(&request, cause, position, stored, txn)?;
        set_wake(log.wake_after_commit(false, time_ms), txn)
    }

    /// The effect's final outcome, journaled with the declared move it feeds, as whoever the asking commit stored
    /// (S-AUTH-07), with what else these say. A move refused there commits its refusal, as a follow-on's does.
    fn finish_effect(
        &mut self,
        position: u64,
        log: LogSoFar,
        effect: &WaitingEffect,
        mut journal: Vec<EffectEntry>,
        (outcome, input): (EffectOutcome, Vec<(String, Value)>),
        txn: &mut impl Txn,
    ) -> Result<(), MachineError> {
        journal.push(EffectEntry::Outcome {
            key: effect.asked.key.clone(),
            outcome,
        });
        let path = match outcome {
            EffectOutcome::Answered => &effect.paths.applied,
            EffectOutcome::Failed => &effect.paths.failed,
            EffectOutcome::Refused => &effect.paths.refused,
            EffectOutcome::Unknown => &effect.paths.unknown,
        };
        let action = match path {
            Some(action) => action.clone(),
            None => Name::parse(KERNEL_COMMIT_ACTION)?,
        };
        let request = MoveRequest {
            set: match path {
                Some(_) => effect.set.clone(),
                None => kernel_set()?,
            },
            action,
            record: effect.asked.record.clone(),
            input,
            principal: effect.principal.clone(),
            key: effect_key_text(&effect_step_key(&effect.asked.key, b'o', 0)?),
            trace_context: effect.trace_context.clone(),
            platform_positions: Vec::new(),
            stored_bytes: None,
            only_roles: None,
            standing: effect.standing,
            asked: None,
        };
        let asked_by = Some(effect.position);
        self.commit_journaling(
            position,
            log,
            (&request, Cause::EffectAnswer, asked_by, None),
            None,
            (journal, Vec::new()),
            txn,
        )?;
        Ok(())
    }

    /// The actor's wake-up came due. Intents and messages pending go first, from the log ([`delivery`]). Past those it
    /// says nothing itself: its transaction is what a node hears of, and that node's outside work asks what comes next.
    /// While an effect waits, it wakes again, so a holder that stops still leaves something for a takeover to see
    /// (S-WORK-01).
    fn on_wake(&mut self, txn: &mut impl Txn) -> Result<(), MachineError> {
        if self.retired {
            return set_wake(None, txn);
        }
        let log = self.log_so_far(txn)?;
        // While its app is held (S-EVOLVE-15) no intent or message goes: each waits in the log, and the actor wakes
        // again as it does behind an effect, so each goes once the app is served.
        if log.has_work_pending() && !self.held {
            return self.run_work(log, txn);
        }
        if !log.has_work_pending() && !log.has_outside_work() {
            return Ok(());
        }
        let now = seam_ms(&log.commit_time(txn.now())).unwrap_or(0);
        let again = now.saturating_add(EFFECT_WAKE_AFTER.value().0);
        let due = log.wake_due.filter(|due| *due > now);
        let next = match due {
            Some(due) if log.has_work_pending() => due.min(again),
            Some(due) => due,
            None => again,
        };
        set_wake(Some(next), txn)
    }

    /// Read from the log when no current fold is available, or a converter needs a private copy.
    fn read_from_tail(
        &self,
        request: &ReadRequest,
        tail: &[CommitRecord],
        txn: &mut impl Txn,
    ) -> Result<(LogSoFar, Time), MachineError> {
        // A bundle with converters reads each record as they map it, and only the whole fold knows what it was written
        // under. Any other bundle reads the end of the log: its tail, or back to the commit that last wrote the record.
        let log = if self.table.app().converters.is_empty() {
            match LogSoFar::of_one_record(self.table.app(), tail, &request.record, &request.id)? {
                Some(log) => Some(log),
                None => {
                    let since = commits_since_written(&request.record, &request.id, txn)?;
                    LogSoFar::of_one_record(self.table.app(), &since, &request.record, &request.id)?
                }
            }
        } else {
            None
        };
        let mut log = match log {
            Some(log) => log,
            None => self.log_so_far(txn)?,
        };
        let now = log.commit_time(txn.now());
        if let Some(converted) = self.conversions(log.next_position, &log, &now)? {
            log.records = converted.moved().next_records().clone();
        }
        Ok((log, now))
    }

    /// A record leaves only through the one authorizer, decided for this caller on the value this fold holds (S-READ-01).
    /// An absent record and the log's position go only to a caller the policy would let read one (decision 99).
    fn run_read(&self, source: ReadSource<'_>, txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let mut folded = None;
        let (request, log, now) = match source {
            ReadSource::InvalidId(position) => return ReadReply::Absent { position }.to_bytes(None),
            ReadSource::Held(request, held) => (request, &held.log, held.log.commit_time(txn.now())),
            ReadSource::Tail(request, tail) => {
                let (log, now) = self.read_from_tail(request, tail, txn)?;
                (request, &*folded.insert(log), now)
            }
        };
        let at = ReadAt {
            cause: Cause::Request,
            now: &now,
        };
        let named = (&request.record, &request.id);
        let reply = match log.stored(&request.record, &request.id) {
            Some(stored) => ReadReply::of(AuthorizedRead::mint(
                stored,
                &request.principal,
                at,
                self.authorizer.as_ref(),
            )),
            None => match read_of_nothing(named, &request.principal, at, self.authorizer.as_ref()) {
                ReadOfNothing::MayHear => ReadReply::Absent {
                    position: log.last_position(),
                },
                ReadOfNothing::Refused => ReadReply::Refused,
                ReadOfNothing::Undecided => ReadReply::Undecided,
            },
        };
        let told = matches!(reply, ReadReply::Refused).then(|| {
            let stored = log.stored(&request.record, &request.id);
            let said = self.authorizer.as_ref().map(|under| match stored {
                Some(stored) => decided_read(stored, &request.principal, at, under),
                None => decided_read_of_nothing(named, &request.principal, at, under),
            });
            refusal::of_read(
                self.table.app(),
                &request.record,
                &request.id,
                &request.principal,
                said.as_ref(),
            )
        });
        let mut answer = reply.to_bytes(told.as_ref())?;
        if reply.says_where_it_reads() {
            let head = match (source, log.last_position()) {
                (ReadSource::Held(_, held), _) => held.head.clone(),
                (_, Some(last)) => head_at(last, txn)?,
                (_, None) => None,
            };
            put_bytes(head.as_deref().unwrap_or_default(), &mut answer)?;
            if let Some(log) = folded
                && head.is_some()
                && self.table.app().converters.is_empty()
                && !self.runs_the_index()
            {
                // A checkpoint miss already installed the whole fold. Otherwise keep only the records and
                // their positions, never a decision, a dedup table or the suffix's pending work.
                let slot = &self.held_fold.0;
                slot.set(slot.take().or_else(|| {
                    let log = LogSoFar {
                        records: log.records,
                        wrote: log.wrote,
                        last_time: log.last_time,
                        next_position: log.next_position,
                        ..LogSoFar::default()
                    };
                    Some(Fold::Suffix(HeldFold { log, head }))
                }));
            }
        }
        // A record found names the bundle it was read under, whose declared starts gave each field it never held.
        if matches!(reply, ReadReply::Found(_)) {
            put_text(&self.serving.bundle, &mut answer)?;
        }
        Ok(answer)
    }

    /// Which record of which actor holds this slot now, as this holder actor's log says: what a conflict asks first, so
    /// that it asks that one record's actor (S-COMMIT-04). It writes nothing.
    fn run_who_claimed(&self, asked: &WhoClaimed, txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        self.is_for_me(&asked.holder, "a question of who holds a value")?;
        let log = self.log_so_far(txn)?;
        Ok(WhoClaimed::answer_to_bytes(log.claims.holder_of(&asked.slot))?)
    }

    /// Whether the record a value's registry actor named holds that value now, in what the authorizer lets the caller read of
    /// it: its id if so, and none if the authorizer lets the caller read none of the record or not the key's fields, since
    /// naming it would say what those fields hold (S-READ-01). The registry keeps each value to one record (S-COMMIT-04),
    /// so no other record of this actor is read. It writes nothing.
    fn run_who_holds(&self, asked: &WhoHolds, txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let log = self.log_so_far(txn)?;
        let now = log.commit_time(txn.now());
        let at = ReadAt {
            cause: Cause::Request,
            now: &now,
        };
        let declared = self.table.app().record(&asked.record);
        let keys = declared
            .map(|record| record.alternate_ids.as_slice())
            .unwrap_or_default();
        let Some(stored) = log.stored(&asked.record, &asked.id) else {
            return Ok(WhoHolds::answer_to_bytes(None)?);
        };
        let Minted::Read(read) = AuthorizedRead::mint(stored, &asked.principal, at, self.authorizer.as_ref()) else {
            return Ok(WhoHolds::answer_to_bytes(None)?);
        };
        let holds = keys.iter().any(|key| asked.holds_it(key, read.fields()));
        Ok(WhoHolds::answer_to_bytes(holds.then_some(&asked.id))?)
    }

    /// A range of this actor's commits, for a caller its app's policy lets read them (S-LOG-07, `AppCommits`): each one's
    /// bytes as stored and its previous hash, so that a tool that keeps heads verifies from those. No built-in statement
    /// lets anyone, so only the app's own does.
    fn run_range(&self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let asked = CommitRange::from_bytes(request)?;
        let now = Time(Int::of_count(txn.now()));
        let may_read = self.authorizer.as_ref().is_some_and(|under| {
            let read = PartRequest::for_part(
                &asked.principal,
                Cause::Request,
                now,
                AppPart::Commits,
                &under.authority,
            );
            under.authority.lets_act(&asked.principal) && under.authorizer.part_readable(&read) == PolicyAnswer::Permit
        });
        if !may_read {
            return Ok(alloc::vec![b'x']);
        }
        let most = usize::try_from(CHAIN_RANGE_COMMITS.value().0).unwrap_or(usize::MAX);
        range_bytes(&txn.list(LOG_PREFIX, &log_key(asked.from), most)?)
    }

    /// What the app's policy says of this move, by name, on the log it was refused on: what it said first, and if that
    /// let it through, what it said of what the step left, which a move the step refused has none of.
    fn decided_of(
        &self,
        (one, only_roles): (&Move, Option<&[Name]>),
        declared: &Action,
        log: &LogSoFar,
    ) -> Option<DecidedBy> {
        let under = self.authorizer.as_ref()?;
        if !under.authority.lets_act(&one.principal) {
            return Some(DecidedBy::NoStatement);
        }
        let first = self.policy_says_first(
            (under, only_roles),
            (declared, one, log),
            |authorizer, asked| authorizer.decided_by(asked),
            |said| *said == DecidedBy::Permit,
        );
        if first != DecidedBy::Permit {
            return Some(first);
        }
        Some(match step(self.table.table(), &log.records, one) {
            StepOutcome::Applied(moved) => under.authorizer.decided_by(
                &PolicyRequest::for_move(one, declared, &log.records, &moved, &under.authority).capped(only_roles),
            ),
            StepOutcome::Refused(_) => first,
        })
    }

    /// A write's reply. A refusal writes nothing, so the log it is told on is the log it was decided on.
    fn replying(
        &self,
        asked: &MoveRequest,
        (reply, decided_on): (MoveReply, Option<u64>),
        txn: &mut impl Txn,
    ) -> Result<Vec<u8>, MachineError> {
        let reason = match &reply {
            MoveReply::Refused {
                reason: RefusedFor::NeedsClaims { .. } | RefusedFor::AppHeld,
            }
            | MoveReply::Applied { .. }
            | MoveReply::Replayed { .. }
            | MoveReply::BeforeItsKey { .. } => {
                let key = asked.commit_key(CommitCause::Move(Cause::Request)).ok();
                return naming_its_head(
                    (self.table.app(), self.caps),
                    (&reply, key.as_ref()),
                    reply.to_bytes(decided_on)?,
                    txn,
                );
            }
            MoveReply::Refused { reason } => reason,
        };
        let app = self.table.app();
        let log = LogSoFar::read(app, txn)?;
        let now = log.commit_time(txn.now());
        let declared = app.action(&asked.set, &asked.action);
        let one = declared.map(|declared| (declared, move_of(app, asked, declared, Cause::Request, &now)));
        let (said, input) = match &one {
            Some((declared, Ok(one))) => (
                self.decided_of((one, asked.only_roles.as_deref()), declared, &log),
                None,
            ),
            Some((_, Err(input))) => (None, Some(input)),
            None => (None, None),
        };
        let told = refusal::of_move(app, asked, reason, said.as_ref(), input);
        reply.telling(decided_on, told.as_ref())
    }

    /// One page of a record's history (S-READ-05), of the log as this transaction sees it, which it leaves as it found
    /// it. Each page gets its own one decision at the authorizer, for this caller on the record at the log's last position,
    /// whatever cursor it comes with, so one who lost access is refused, and one who may read now reads every move.
    fn run_history(&self, asked: &HistoryRequest, txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let log = self.log_so_far(txn)?;
        let now = log.commit_time(txn.now());
        let at = ReadAt {
            cause: Cause::Request,
            now: &now,
        };
        let named = (&asked.record, &asked.id);
        // What a refused caller reads of why, as a refused read says it (S-POLICY-06).
        let refused = |said: Option<DecidedBy>| HistoryReply::Refused {
            told: Some(refusal::of_read(
                self.table.app(),
                &asked.record,
                &asked.id,
                &asked.principal,
                said.as_ref(),
            )),
        };
        let reply = match log.stored(&asked.record, &asked.id) {
            Some(stored) => match AuthorizedRead::mint(stored, &asked.principal, at, self.authorizer.as_ref()) {
                Minted::Read(read) => history_page(asked, &read, &now, txn)?,
                Minted::Refused => {
                    let stored = log.stored(&asked.record, &asked.id);
                    let said = stored.zip(self.authorizer.as_ref());
                    refused(said.map(|(stored, under)| decided_read(stored, &asked.principal, at, under)))
                }
                Minted::Undecided { .. } => HistoryReply::Undecided,
            },
            None => match read_of_nothing(named, &asked.principal, at, self.authorizer.as_ref()) {
                ReadOfNothing::MayHear => HistoryReply::Absent {
                    position: log.last_position(),
                },
                ReadOfNothing::Refused => {
                    let under = self.authorizer.as_ref();
                    refused(under.map(|under| decided_read_of_nothing(named, &asked.principal, at, under)))
                }
                ReadOfNothing::Undecided => HistoryReply::Undecided,
            },
        };
        reply.to_bytes()
    }

    /// The fold of this actor's log as the transaction sees it: the fold this machine holds, if that is still the log's
    /// end, or else the log folded from its latest checkpoint, which it then holds (`HeldFold`). An app's index keeps
    /// its own view, and its log is folded afresh, as before.
    fn log_so_far(&self, txn: &mut impl Txn) -> Result<LogSoFar, MachineError> {
        if self.runs_the_index() {
            return LogSoFar::read(self.table.app(), txn);
        }
        let held = match self.held_fold.0.take().and_then(Fold::whole) {
            Some(held) if held.still_the_end(txn)? => held,
            _ => HeldFold::read(self.table.app(), txn)?,
        };
        let log = held.handed_out(self.table.app());
        self.held_fold.0.set(Some(Fold::Whole(held)));
        Ok(log)
    }

    /// A burst of reads shares the actor's fold, never a caller's decision. Check its head and the absence of a
    /// following row in this transaction before borrowing it. A rollback or a later append invalidates it.
    fn read_record(&self, request: &ReadRequest, txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        if self.table.app().converters.is_empty()
            && !self.runs_the_index()
            && let Some(fold) = self.held_fold.0.take()
            && let Some(held) = fold.for_read(request)
            && held.still_the_end(txn)?
        {
            let answer = self.run_read(ReadSource::Held(request, held), txn);
            self.held_fold.0.set(Some(fold));
            return answer;
        }
        self.run_read(ReadSource::Tail(request, &commits_of_the_tail(txn)?), txn)
    }

    /// A commit of this machine's own log, by the one line every commit is appended by: a record actor's commit keeps its
    /// checkpoint (S-LOG-10), a refused move's too, so an actor that only refuses stays bounded; an app's index keeps its
    /// own. A checkpoint it was due and missed is kept for its node to report (S-CLUSTER-07).
    fn append_own(
        &mut self,
        request: &MoveRequest,
        cause: CommitCause,
        position: u64,
        stored: Stored,
        txn: &mut impl Txn,
    ) -> Result<MoveReply, MachineError> {
        let checkpoints = (!self.runs_the_index()).then(|| self.table.app());
        let checkpoints = checkpoints.map(|app| (app, self.caps, self.held_fold.0.get_mut()));
        let (reply, missed) = Self::append_commit(
            &self.serving,
            request,
            cause,
            (position, None),
            stored,
            checkpoints,
            txn,
        )?;
        self.missed.extend(missed);
        Ok(reply)
    }

    /// Appends one commit of this actor using a chain head already read before older log rows were removed in the same
    /// transaction, so an in-place index checkpoint can free the previous checkpoint's pages before writing its own row
    /// while keeping the hash chain unbroken (S-LOG-07, S-LOG-10).
    fn append_own_after(
        &mut self,
        request: &MoveRequest,
        cause: CommitCause,
        position: u64,
        stored: Stored,
        previous_hash: Vec<u8>,
        txn: &mut impl Txn,
    ) -> Result<MoveReply, MachineError> {
        let checkpoints = (!self.runs_the_index()).then(|| self.table.app());
        let checkpoints = checkpoints.map(|app| (app, self.caps, self.held_fold.0.get_mut()));
        let (reply, missed) = Self::append_commit(
            &self.serving,
            request,
            cause,
            (position, Some(previous_hash)),
            stored,
            checkpoints,
            txn,
        )?;
        self.missed.extend(missed);
        Ok(reply)
    }

    /// Appends one commit at the position after the log's last, every kind of commit by this one line, and
    /// says what its caller hears, and the checkpoint it was due and missed, if it did.
    ///
    /// `checkpoints` is the bundle of a record actor, whose commits keep its checkpoint (S-LOG-10), and none for a log
    /// that keeps none of its own kind: a platform log's, a control actor's and an app's index, which keeps its own.
    fn append_commit(
        serving: &Serving,
        request: &MoveRequest,
        cause: CommitCause,
        (position, previous_hash): (u64, Option<Vec<u8>>),
        stored: Stored,
        checkpoints: Option<(&App, Caps, &mut Option<Fold>)>,
        txn: &mut impl Txn,
    ) -> Result<(MoveReply, Option<Missed>), MachineError> {
        let params_digest = if cause == CommitCause::Move(Cause::Request) {
            move_digest(request)?
        } else {
            Vec::new()
        };
        let asked = Envelope {
            action: request.action.clone(),
            principal: request.principal.clone(),
            standing: request.standing,
            key: stored.key.clone(),
            params_digest,
            bundle: serving.bundle.clone(),
            control_position: serving.control_position,
            platform_positions: request.platform_positions.clone(),
            trace_context: TraceContext::held(TraceContext::of(&request.trace_context)),
        };
        let mut commit = CommitRecord::of_move(position, cause, stored, asked);
        commit.previous_hash = match previous_hash {
            Some(head) => head,
            None => head_before(position, txn)?,
        };
        let reply = DedupEntry::of(&commit)?.receipt(Mark::Recorded);
        // A record actor's commits before its latest checkpoint go once a file holds them (`trim`).
        if checkpoints.is_some() {
            trim::when_held(txn)?;
        }
        let due = match checkpoints {
            Some((app, caps, held)) => checkpoint_due_at(app, caps, &commit, held, txn)?,
            None => Ok(None),
        };
        let (mut missed, mut checkpoint) = (due.as_ref().err().copied(), due.unwrap_or_default());
        // The checkpoints before a checkpoint go, and the commits before it once a file holds them all; when they wait,
        // its node is told how many the trim before this gate would have taken out (`trim`, t-v2-delete-starts-a-file).
        if let Some(kept) = &mut checkpoint
            && let Some(wait) = trim::at_checkpoint(position, txn)?
        {
            kept.waits_on = Some(wait.on);
            missed = (wait.rows > 0).then_some(Missed::TrimWaited {
                position,
                rows: wait.rows,
            });
        }
        txn.put(&log_key(position), &commit.to_row()?)?;
        store_rows_of(position, checkpoint.as_ref(), txn)?;
        Ok((reply, missed))
    }

    /// A commit the kernel makes on its own: one append to this actor's log, as the platform, writing no
    /// record of the app (S-AUTH-07), under a digest of its cause, so the same cause asked again gets its first
    /// receipt.
    fn run_kernel_move(&mut self, asked: KernelMove, txn: &mut impl Txn) -> Result<MoveReply, MachineError> {
        // An app's index (app-wide or per-record-type) holds copies written only by feeds, converts nothing, and arms
        // no timer; settle and conversion passes leave its log untouched.
        if self.runs_the_index() {
            return Ok(MoveReply::of_commit(0, Some(RefusedFor::NoSuchRecord)));
        }
        let log = self.log_so_far(txn)?;
        if matches!(asked.cause, KernelCause::Conversion { .. }) {
            let log = self.converted_first(log.next_position, log, txn)?;
            // A log with no commit, as an actor whose every move was refused keeps, converts nothing and has no position
            // to name: it is refused as holding no record, a reply that names no position, and a receipt names only a
            // commit (S-LOG-07).
            let refused = log.last_position().is_none().then_some(RefusedFor::NoSuchRecord);
            return Ok(MoveReply::of_commit(log.last_position().unwrap_or_default(), refused));
        }
        // A hold's or serve's pass leaves a log with no commit as it is: it arms no timer, and its first commit is
        // written under whatever its node has adopted by then.
        if matches!(asked.cause, KernelCause::Hold { .. }) && log.last_position().is_none() {
            return Ok(MoveReply::of_commit(0, Some(RefusedFor::NoSuchRecord)));
        }
        let commit_time = log.commit_time(txn.now());
        let cause = CommitCause::Kernel(asked.cause);
        let request = kernel_request(Vec::new())?;
        let key = request.commit_key(cause)?;
        if let Some(entry) = log.answering(&key, &commit_time, self.caps, txn)? {
            return Ok(entry.receipt(Mark::Replayed));
        }
        let is_serve = matches!(cause, CommitCause::Kernel(KernelCause::Hold { .. })) && !self.held;
        let wake_now = is_serve && log.has_work_pending();
        let now = seam_ms(&commit_time).unwrap_or(0);
        let stored = Stored::at(key, commit_time, log.next_due());
        let reply = self.append_own(&request, cause, log.next_position, stored, txn)?;
        if wake_now {
            set_wake(Some(now), txn)?;
        }
        if is_serve {
            self.serve_timers(&log, now, txn)?;
        }
        Ok(reply)
    }

    /// One commit that says this of a claim, as the platform, under this key and cause.
    fn commit_claim_fact(
        &mut self,
        position: u64,
        log: &LogSoFar,
        (key, cause): (CommitKey, CommitCause),
        fact: ClaimFact,
        txn: &mut impl Txn,
    ) -> Result<(), MachineError> {
        let request = kernel_request(Vec::new())?;
        let mut stored = Stored::at(key, log.commit_time(txn.now()), log.next_due());
        stored.claims.push(fact);
        self.append_own(&request, cause, position, stored, txn)?;
        Ok(())
    }

    /// `GrantClaim`: a holder actor decides a claim on a slot. One that takes its slot commits, and sets the
    /// wake-up that puts it to its claiming actor if it waits.
    fn decide_claim(&mut self, asked: &ClaimRequest, txn: &mut impl Txn) -> Result<ClaimAnswer, MachineError> {
        self.is_for_me(&asked.holder, "a claim")?;
        let log = self.log_so_far(txn)?;
        match log.claims.decide(asked) {
            ClaimDecision::Answer(answer) => Ok(answer),
            ClaimDecision::Take => {
                let claim = &asked.claim;
                let fact = ClaimFact::Claimed {
                    claim: claim.clone(),
                    claiming: asked.claiming.clone(),
                    id: asked.id.clone(),
                    slot: asked.slot.clone(),
                };
                let at = log.next_position;
                self.commit_claim_fact(at, &log, of_claim(b'c', claim), fact, txn)?;
                let wake = ClaimWake {
                    claim: claim.clone(),
                    holder: asked.holder.clone(),
                    at,
                };
                wake_to_ask(at, &wake.to_bytes()?, txn)?;
                Ok(ClaimAnswer::Granted)
            }
        }
    }

    /// `AskCheck`: a claim that still holds its slot and has no ruling is put to its actor, and asked about again
    /// if that goes unanswered. The clock decides only when, and a lost message costs one more wait.
    fn wake_for_claim(&self, at: u64, wake: &ClaimWake, txn: &mut impl Txn) -> Result<(), MachineError> {
        let log = self.log_so_far(txn)?;
        let Some(claiming) = log.claims.unsettled(&wake.claim) else {
            return Ok(());
        };
        let check = ClaimCheck {
            claim: wake.claim.clone(),
            holder: wake.holder.clone(),
        };
        txn.send(claiming, log.next_position, check.to_bytes()?)?;
        wake_to_ask(at, &wake.to_bytes()?, txn)
    }

    /// `AnswerCheck`: the claiming actor rules on its own claim in its own log. Bound if a record carries it, or
    /// else abandoned, by a commit after which none may (G-ABANDON). The ruling leaves only once what it rests on is
    /// durable and this holder still owns the actor.
    fn rule_on_claim(&mut self, asked: &ClaimCheck, txn: &mut impl Txn) -> Result<(), MachineError> {
        let log = self.log_so_far(txn)?;
        let bound = log.claims.carries(&asked.claim);
        if !bound && !log.claims.has_abandoned(&asked.claim) {
            let fact = ClaimFact::Abandoned {
                claim: asked.claim.clone(),
            };
            self.commit_claim_fact(log.next_position, &log, of_claim(b'a', &asked.claim), fact, txn)?;
        }
        let ruling = ClaimRuling {
            claim: asked.claim.clone(),
            bound,
        };
        txn.send(&asked.holder, log.next_position, ruling.to_bytes()?)?;
        Ok(())
    }

    /// `SettleClaim`: the holder actor binds or releases, once, and only a claim it holds unsettled (G-RELEASE).
    fn settle_claim(&mut self, ruled: &ClaimRuling, txn: &mut impl Txn) -> Result<(), MachineError> {
        let log = self.log_so_far(txn)?;
        if log.claims.unsettled(&ruled.claim).is_none() {
            return Ok(());
        }
        let claim = ruled.claim.clone();
        if ruled.bound {
            self.commit_claim_fact(
                log.next_position,
                &log,
                of_claim(b'b', &ruled.claim),
                ClaimFact::Bound { claim },
                txn,
            )
        } else {
            self.commit_claim_fact(
                log.next_position,
                &log,
                of_claim(b'r', &ruled.claim),
                ClaimFact::Released { claim },
                txn,
            )
        }
    }

    /// One journaled move that changes stores outside every actor (S-LOG-04): a commit under this request's
    /// action and principal that names each change and holds no value or bytes of it, and what those stores'
    /// writers ask for. It runs no step, since it changes no record of the app's.
    pub fn journal_outside(
        &mut self,
        request: &MoveRequest,
        cause: Cause,
        changes: &[OutsideChange],
        txn: &mut impl Txn,
    ) -> Result<Vec<Journaled>, MachineError> {
        let log = self.log_so_far(txn)?;
        let key = request.commit_key(CommitCause::Move(cause))?;
        let mut stored = Stored::at(key, log.commit_time(txn.now()), log.next_due());
        stored.written = changes
            .iter()
            .map(OutsideChange::to_written)
            .collect::<Result<Vec<_>, InputError>>()?;
        let journaled = journaled_in(log.next_position, &stored.written)?;
        self.append_own(request, CommitCause::Move(cause), log.next_position, stored, txn)?;
        Ok(journaled)
    }
}

/// What a move's caller hears: its reply, and if the move is in the log, the chain head at its position (S-LOG-07). A
/// repeat whose commit a checkpoint took out names the head that checkpoint keeps for its dedup entry, so a retry gets
/// the receipt its first answer gave, or else its dedup bucket's row keeps it under `key`, the key the move was asked
/// under; a head in none is a broken store, and the handler fails rather than name none.
fn naming_its_head(
    (app, caps): (&App, Caps),
    (reply, key): (&MoveReply, Option<&CommitKey>),
    mut answer: Vec<u8>,
    txn: &mut impl Txn,
) -> Result<Vec<u8>, MachineError> {
    if let &(MoveReply::Applied { position } | MoveReply::Replayed { position }) = reply {
        let mut kept = match head_at(position, txn)? {
            Some(head) => Some(head),
            None => match latest_checkpoint(txn)? {
                Some(row) => LogSoFar::from_checkpoint(app, &row)?.heads.remove(&position),
                None => None,
            },
        };
        if let (None, Some(key)) = (&kept, key) {
            let bucket = checkpoint::bucket_entry(key, caps, txn)?;
            kept = bucket
                .filter(|(entry, _)| entry.position == position)
                .map(|(_, head)| head);
        }
        let head = kept.ok_or_else(|| {
            MachineError(format!(
                "the receipt at {position} names no chain head: its commit is not in the log and no checkpoint keeps it"
            ))
        })?;
        put_bytes(&head, &mut answer)?;
    }
    Ok(answer)
}

/// Sets the actor's one wake-up behind pending work (S-WORK-01) to this time, in the transaction of the work it is
/// behind, and takes it off once none waits, so an ended effect's wake loads no actor (DST findings 187).
fn set_wake(at: Option<u64>, txn: &mut impl Txn) -> Result<(), MachineError> {
    match at {
        Some(deadline_ms) => txn.set_timer(WAKE_TIMER, deadline_ms, &[], fire_retries()),
        None => txn.cancel_timer(WAKE_TIMER),
    }
}

/// Whether a start's read that ended in this failure ended for a row of its log that does not read. If so that row fails
/// what needs it, as `CorruptRecord`, which its caller keeps, and the holder stays, so that its damage goes nowhere.
/// Anything else in the way means it has nothing to serve with, and the failure goes up: what the store says of it by
/// type, or the failure itself. If the log can't even be listed, that listing's failure is the last its store said
/// anything of, so it is the one that goes up. What its caller keeps never comes out of the failure.
pub(crate) fn blamed_on_a_row(why: MachineError, txn: &mut impl Txn) -> Result<(), NotRecovered> {
    let rows = match commit_rows(txn) {
        Ok(rows) => rows,
        Err(listing) => return Err(NotRecovered::of_store(listing, txn.store_said())),
    };
    if rows.iter().any(|(_, row)| CommitRecord::from_row(row).is_err()) {
        return Ok(());
    }
    Err(NotRecovered::of_store(why, txn.store_said()))
}

/// The commits at the end of this actor's log, from where its read model says a read of them starts, as the transaction
/// sees them. This is all of its log a start reads (S-CLUSTER-06).
pub(crate) fn commits_of_the_tail(txn: &mut impl Txn) -> Result<Vec<CommitRecord>, MachineError> {
    let from = tail_from(txn)?;
    let rows = commit_rows_from(from, txn)?;
    rows.iter().map(|(_, row)| CommitRecord::from_row(row)).collect()
}

/// The commits at the end of this actor's log from the last that wrote this record, as far back as the log holds them
/// (a checkpoint takes out the commits before it), read from the end back so no commit before that one is decoded; none
/// if none it holds wrote it. A machine started to read, as a node starts an idle actor for each read, takes these when
/// the tail did not write the record, and not the checkpoint and every commit after it: on a 550-record actor that fold
/// was three quarters of such a read's time (`checks/49-large-actor-read`).
fn commits_since_written(record: &Name, id: &OpaqueId, txn: &mut impl Txn) -> Result<Vec<CommitRecord>, MachineError> {
    let mut since = Vec::new();
    for (_, row) in commit_rows(txn)?.iter().rev() {
        let commit = CommitRecord::from_row(row)?;
        let wrote = commit.written.iter().any(|one| one.record == *record && one.id == *id);
        since.push(commit);
        if wrote {
            since.reverse();
            return Ok(since);
        }
    }
    Ok(Vec::new())
}

/// The chain head at this position: this commit's, about to be appended, or the one its log row gives.
fn head_at_or_of(commit: &CommitRecord, position: u64, txn: &mut impl Txn) -> Result<Option<Vec<u8>>, MachineError> {
    if position == commit.position {
        return Ok(Some(chain_head(&commit.previous_hash, &commit.to_row()?)));
    }
    head_at(position, txn)
}

/// The checkpoint this commit, about to be appended, is to store, if it is due one by every actor's one rule
/// (`checkpoint_due`): the fold of the log so far with this commit on it. When it is due, every commit and checkpoint
/// before this commit is taken out first, in this transaction, so a database at its cap has their room for this commit
/// and its checkpoint, and a crash keeps both or neither (S-LOG-10). Or, when it is due one it can't store, what it
/// missed, for its node to report (S-CLUSTER-07). `caps` is the profile its node runs under.
fn checkpoint_due_at(
    app: &App,
    caps: Caps,
    commit: &CommitRecord,
    held: &mut Option<Fold>,
    txn: &mut impl Txn,
) -> Result<Result<Option<Kept>, Missed>, MachineError> {
    let mut log = match held.take().and_then(Fold::whole) {
        Some(kept) if kept.still_the_end(txn)? => {
            let mut log = kept.log;
            log.wake_due = log.next_outside_wake(app);
            log
        }
        _ => LogSoFar::read(app, txn)?,
    };
    // The commit as its row reads back, which is what a later fold of the log reads, so the fold kept is that fold.
    let row = commit.to_row()?;
    let read_back = CommitRecord::from_row(&row)?;
    log.fold_commit(app, &read_back)?;
    log.counted(&read_back, &row);
    if !checkpoint_due(
        caps,
        log.checkpoint,
        log.entries_held(),
        log.checkpoint_bytes,
        log.since_checkpoint,
        None,
    ) {
        let head = Some(chain_head(&commit.previous_hash, &row));
        *held = Some(Fold::Whole(HeldFold { log, head }));
        return Ok(Ok(None));
    }
    let checkpoint = log.checkpoint_row(&commit.commit_time, Inline::None, |position| {
        head_at_or_of(commit, position, txn)
    })?;
    // Each bucket an entry since the checkpoint before falls in is written whole, from its row now and those entries.
    let mut existing = BTreeMap::new();
    for bucket in log.buckets_touched(&commit.commit_time, caps)? {
        existing.insert(bucket, txn.get(&dedup_bucket_key(bucket))?);
    }
    let buckets = log.bucket_rows(
        &commit.commit_time,
        caps,
        |position| head_at_or_of(commit, position, txn),
        |bucket| Ok(existing.remove(&bucket).flatten()),
    )?;
    // A dedup entry whose head is in no row is no reason to refuse the move: it commits, with no checkpoint and
    // nothing taken out, and the next commit due one tries again (t-v2-checkpoint-miss-reported).
    let position = commit.position;
    let kept = checkpoint.and_then(|checkpoint| {
        buckets.map(|buckets| Kept {
            checkpoint,
            buckets,
            waits_on: None,
        })
    });
    let kept = kept.map_err(|head_at| Missed::CheckpointSkipped { position, head_at });
    Ok(kept.map(Some))
}

/// A log of facts' receipt of a key's first commit, which a later write under that key is held to while it is inside
/// the window (S-COMMIT-03): kept in the key's dedup bucket (`dedup::bucket_of`) once a checkpoint takes the commit
/// out, as a record actor keeps its dedup entries, so no checkpoint holds them all. Each log keeps its own, in bucket
/// rows of its own form. This release reads them and writes none.
pub(crate) trait FactsReceipt: Sized {
    /// The first byte of each of this log's bucket rows, so a row of another is refused and never read as one of these:
    /// a tag, written as a byte literal as the IR's tags are, and no limit.
    fn bucket_form() -> u8;
    fn read(reader: &mut Reader<'_>) -> Result<(CommitKey, Self), MachineError>;
}

/// Every receipt a log of facts' bucket row holds, by its key; a row of another form, or one that doesn't read whole,
/// is refused.
fn facts_bucket_receipts<R: FactsReceipt>(row: &[u8]) -> Result<BTreeMap<CommitKey, R>, MachineError> {
    let mut reader = Reader::over(row);
    if reader.byte()? != R::bucket_form() {
        return Err(malformed("a log of facts' dedup bucket's form").into());
    }
    let mut receipts = BTreeMap::new();
    for _ in 0..reader.number()? {
        let (key, receipt) = R::read(&mut reader)?;
        receipts.insert(key, receipt);
    }
    reader.finished()?;
    Ok(receipts)
}

/// The receipt this key's dedup bucket's row keeps of it, if the row is there and holds it: one row read, whatever the
/// window holds. `caps` is the profile the log's node runs under, which its buckets were written under.
pub(crate) fn facts_bucket_receipt<R: FactsReceipt>(
    key: &CommitKey,
    caps: Caps,
    txn: &mut impl Txn,
) -> Result<Option<R>, MachineError> {
    let Some(row) = txn.get(&dedup_bucket_key(bucket_of(key, caps)?))? else {
        return Ok(None);
    };
    Ok(facts_bucket_receipts::<R>(&row)?.remove(key))
}

/// One move of a log the kernel runs, by the one line every commit is appended by: a platform log's (S-LOG-11), which
/// runs under no bundle and no control actor so its commits name neither, or a control actor's, under what its pointer
/// names. All it holds is these facts, each of whose parts has been through its type (S-DOOR-09).
pub(crate) fn append_fact_move(
    request: &MoveRequest,
    cause: Cause,
    serving: &Serving,
    position: u64,
    commit_time: Time,
    facts: &[Fact],
    txn: &mut impl Txn,
) -> Result<(), MachineError> {
    let cause = CommitCause::Move(cause);
    let mut stored = Stored::at(request.commit_key(cause)?, commit_time, None);
    stored.written = facts.iter().map(written).collect::<Result<Vec<_>, InputError>>()?;
    // A fact move leaves no follow-on (`Stored::at` makes none and nothing here adds one), so its standing is never a
    // cause's: the control actor's own commits of a caller's change keep may-change-apps on that alone
    // (`Control::caller_request`).
    MoveMachine::append_commit(serving, request, cause, (position, None), stored, None, txn)?;
    Ok(())
}

/// One move of a log the kernel runs, under a key its cause stored rather than one a caller sent: these facts written,
/// or, refused, nothing written and why (S-COMMIT-02).
pub(crate) fn append_facts_under(
    (key, refused): (CommitKey, Option<RefusedFor>),
    request: &MoveRequest,
    (cause, serving, position): (Cause, &Serving, u64),
    commit_time: Time,
    facts: &[Fact],
    txn: &mut impl Txn,
) -> Result<(), MachineError> {
    let mut stored = Stored::at(key, commit_time, None);
    stored.written = facts.iter().map(written).collect::<Result<Vec<_>, InputError>>()?;
    stored.refused = refused;
    MoveMachine::append_commit(
        serving,
        request,
        CommitCause::Move(cause),
        (position, None),
        stored,
        None,
        txn,
    )?;
    Ok(())
}

/// The id of the platform principal a kernel commit acts as.
const PLATFORM: &str = "platform";

/// The platform principal, which a kernel commit and a verified platform credential both act as.
pub(crate) fn platform_principal() -> Result<Principal, InputError> {
    Ok(Principal::verified(
        CallerKind::Platform,
        OpaqueId::parse(PLATFORM)?,
        None,
    ))
}

/// What a commit the kernel makes on its own asks for: no action of an app and no record, as the platform. Its
/// key is a digest of its cause, which the machine stores.
/// What a kernel move's request names as its set: no app's record type, since no app may declare this name, and nothing
/// looks up an action under it.
pub(crate) fn kernel_set() -> Result<Name, MachineError> {
    Ok(Name::parse(KERNEL_COMMIT_ACTION)?)
}

pub(crate) fn kernel_request(trace_context: Vec<u8>) -> Result<MoveRequest, MachineError> {
    let principal = platform_principal()?;
    Ok(MoveRequest {
        set: kernel_set()?,
        action: Name::parse(KERNEL_COMMIT_ACTION)?,
        record: OpaqueId::parse(PLATFORM)?,
        input: Vec::new(),
        // A commit the kernel makes of its own acts as the platform, whose own caller may change an app (S-AUTH-02).
        standing: cause_standing(&principal, false, None, None),
        principal,
        key: String::new(),
        trace_context,
        platform_positions: Vec::new(),
        stored_bytes: None,
        only_roles: None,
        asked: None,
    })
}

/// Does this request, a move's or a read's, name an id no record can have? Both say after their kind and a name
/// the text of the id they act on. Bytes that are no request at all are for the decoders to refuse.
fn names_an_invalid_id(request: &[u8]) -> bool {
    let mut reader = Reader::over(request);
    let text = reader
        .byte()
        .and_then(|_| reader.name())
        .and_then(|_| reader.read::<Text>());
    matches!(text, Ok(text) if OpaqueId::parse(text.as_str()).is_err())
}

impl MoveMachine {
    /// What a request comes to when it stopped before its key was looked up, as `why` says. A caller's write (a move, a
    /// conditional one, one asked of its record's set, or one with the claims it was granted) is answered so, which
    /// writes nothing of its move (a conversion its log took first commits, as it does under a refusal), decides
    /// nothing and says nothing of an earlier try under its key: its caller hears unknown, and its repeat settles it
    /// (S-COMMIT-02, S-COMMIT-03, DST findings 185). Anything else fails as `why` says, so a message, a timer's fire or
    /// a read comes again.
    pub(crate) fn before_its_key(request: &[u8], why: MachineError) -> Result<Vec<u8>, MachineError> {
        match request.first() {
            Some(b'm' | b'c' | b'j' | b'g') => MoveReply::BeforeItsKey { why: why.0 }.to_bytes(None),
            _ => Err(why),
        }
    }
}

impl ActorMachine for MoveMachine {
    const STARTS_ON_ITS_FIRST_SNAPSHOT: bool = true;

    /// A machine made with its authorizer keeps it. The authorizer is over the bundle this actor's app serves, so what can't be
    /// loaded has no authorizer to make, and `recovered` says why.
    fn answers_through(&mut self, authorizers: &impl AuthorizerFactory, running: &RunningScope) {
        if self.load_bundle(Some(running)).is_err() {
            return;
        }
        if let (None, RunningScope::Actor(actor)) = (&self.authorizer, running) {
            self.authorizer = Some(UnderPolicy::of_the_host_bundle(
                authorizers,
                &self.serving.bundle,
                self.table.app(),
                &actor.app(),
            ));
        }
    }

    /// Loads the app's bundle, and reads through the read authorizer, as the platform: the record the end of its log wrote
    /// last, or if that wrote none, this actor's own. So a start reads the end of the log, and no more of it or of any
    /// other record unless no commit there wrote one (S-CLUSTER-06), and any answer shows the authorizer works (S-CLUSTER-03).
    fn recovered(&mut self, running: Option<&RunningScope>, txn: &mut impl Txn) -> Result<(), NotRecovered> {
        self.load_bundle(running)?;
        let actor = match running {
            Some(RunningScope::Actor(actor)) => Some(actor.scope()),
            Some(RunningScope::PlatformLog(_)) | None => None,
        };
        self.own_name = actor.map(|actor| String::from(actor.actor().as_str()));
        // Its app's index holds copies, which its first read would ask the authorizer of as the kernel's own records: its start
        // reads the end of its log, as a control actor's does (S-CLUSTER-06), and its first list folds the rest.
        if self.runs_the_index() {
            self.read_at_start = match commits_of_the_tail(txn) {
                Ok(commits) if commits.is_empty() => Ok(ReadAnswer::Absent),
                Ok(_) => Ok(ReadAnswer::Found),
                Err(why) => {
                    blamed_on_a_row(why, txn)?;
                    Err(StartFailure::CorruptRecord)
                }
            };
            return Ok(());
        }
        let Some(first_record) = self.table.app().records.first() else {
            return Ok(());
        };
        let tail = match commits_of_the_tail(txn) {
            Ok(tail) => tail,
            Err(why) => {
                blamed_on_a_row(why, txn)?;
                self.read_at_start = Err(StartFailure::CorruptRecord);
                return Ok(());
            }
        };
        let newest = tail.iter().rev().find_map(|commit| commit.written.iter().next_back());
        let asked = match newest {
            Some(written) => Ok((written.record.clone(), written.id.clone())),
            None => OpaqueId::parse(actor.map_or("", |actor| actor.actor().as_str()))
                .map(|id| (first_record.name.clone(), id)),
        };
        let read = match asked {
            Ok((record, id)) => {
                let principal = platform_principal().map_err(|_| StartFailure::RecoveryFailed)?;
                self.run_read(
                    ReadSource::Tail(
                        &ReadRequest {
                            record,
                            id,
                            principal,
                            under: 0,
                        },
                        &tail,
                    ),
                    txn,
                )
            }
            // An id no record can have is absent, once the log it is absent from has read.
            Err(_) => self
                .log_so_far(txn)
                .and_then(|log| self.run_read(ReadSource::InvalidId(log.last_position()), txn)),
        };
        self.read_at_start = match read {
            Err(why) => {
                blamed_on_a_row(why, txn)?;
                Err(StartFailure::CorruptRecord)
            }
            Ok(reply) => match read_outcome("", CallEnded::Replied(&reply)) {
                ReadOutcome::Found { .. } => Ok(ReadAnswer::Found),
                ReadOutcome::Absent { .. } => Ok(ReadAnswer::Absent),
                // The authorizer decided, which shows it works as well as any answer (S-CLUSTER-03).
                ReadOutcome::Failed {
                    code: FailureCode::ReadRefused | FailureCode::PolicyEngine,
                    ..
                } => Ok(ReadAnswer::Refused),
                ReadOutcome::Failed { .. } => return Err(StartFailure::RecoveryFailed.into()),
            },
        };
        Ok(())
    }

    fn read_at_start(&self) -> Result<ReadAnswer, StartFailure> {
        self.read_at_start
    }

    /// The one way a request is decided, on no rows. What leaves nothing is its answer: a read is absent or refused, and
    /// a move that the policy refuses, a move that isn't a first move, or a first move the step refuses, gets that
    /// refusal. What tried to leave something goes to the actor, which claims as ever. So does what the step lets through
    /// to the authorizer when no host has handed this machine one: only the actor can ask it. A first move that names
    /// the claims it needs tried to leave a record too, and stopped only to name them: their ids hold the epoch and the
    /// position of the actor that will commit it, which no authorizer has, so it goes to the actor as well. An app's index is
    /// never told on nothing: it is a view of its app's records, caught up from their logs by passes that begin only once
    /// a node takes it up, so an index with no files has caught up with nothing, and an empty list from it would say an
    /// app with records holds none. Whatever is asked of it goes to the actor, whose take-up begins the pass
    /// (DST-FINDINGS 250).
    fn told_on_nothing(
        &mut self,
        running: Option<&RunningScope>,
        request: &[u8],
        now_ms: u64,
    ) -> Result<Option<Vec<u8>>, MachineError> {
        if index::is_index_actor(running) {
            return Ok(None);
        }
        let mut nothing = NothingStored { now_ms, wrote: false };
        // What tried to leave a row goes whatever its reply came to, a failure among them: the reply is built on a
        // commit this store keeps no row of, so it names no head, and the actor's own store answers it.
        let reply = self.handle(request, &mut nothing);
        let refused_for = match reply.as_deref().map(MoveReply::from_bytes) {
            Ok(Ok(MoveReply::Refused { reason })) => Some(reason),
            _ => None,
        };
        let policy_decides = self.authorizer.is_none() && matches!(refused_for, Some(RefusedFor::EngineError { .. }));
        let to_the_actor = nothing.wrote || matches!(refused_for, Some(RefusedFor::NeedsClaims { .. }));
        (!policy_decides && !to_the_actor).then_some(reply).transpose()
    }

    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        match request.first() {
            // An id no record can have is no outage: nothing holds it, and no store is asked (S-IR-05).
            Some(b'r') if names_an_invalid_id(request) => self.run_read(ReadSource::InvalidId(None), txn),
            Some(b'r') => self.read_record(&ReadRequest::from_bytes(request)?, txn),
            Some(b'a') => self.run_asked(&AskedMove::from_bytes(request)?, txn),
            Some(b's') => self.run_snapshot(&SnapshotAsk::from_bytes(request)?, txn),
            Some(b'G') => self.run_range(request, txn),
            Some(b'd') => self.receive(request, txn),
            Some(b'o') => self.hear(request, txn),
            Some(b'h') => self.run_history(&HistoryRequest::from_bytes(request)?, txn),
            Some(b'n') => self.run_who_holds(&WhoHolds::from_bytes(request)?, txn),
            Some(b'l') => self.run_who_claimed(&WhoClaimed::from_bytes(request)?, txn),
            Some(b'k') => {
                let asked = KernelMove::from_bytes(request)?;
                let key = kernel_move_key(&asked);
                let reply = self.run_kernel_move(asked, txn)?;
                naming_its_head(
                    (self.table.app(), self.caps),
                    (&reply, Some(&key)),
                    reply.to_bytes(None)?,
                    txn,
                )
            }
            Some(b'u') => Ok(self
                .decide_claim(&ClaimRequest::from_bytes(request)?, txn)?
                .to_bytes()?),
            Some(b'g') => {
                let asked = GrantedMove::from_bytes(request)?;
                self.move_is_for_me(&asked.request, "a granted move")?;
                let log = match self.log_so_far(txn) {
                    Ok(log) => log,
                    Err(why) => return Self::before_its_key(request, why),
                };
                let mut log = self.converted_first(log.next_position, log, txn)?;
                log.grants = asked.grants;
                let (reply, decided_on) = self.run_write(log.next_position, log, &asked.request, None, txn)?;
                let key = asked.request.commit_key(CommitCause::Move(Cause::Request)).ok();
                naming_its_head(
                    (self.table.app(), self.caps),
                    (&reply, key.as_ref()),
                    reply.to_bytes(decided_on)?,
                    txn,
                )
            }
            Some(b'j') => {
                let asked = AskedOfASet::from_bytes(request)?;
                match self.refused_on_its_route(&asked, txn)? {
                    Some(told) => Ok(told),
                    None => self.run_asked_write(&asked.asked, txn),
                }
            }
            Some(b'q') => {
                self.rule_on_claim(&ClaimCheck::from_bytes(request)?, txn)?;
                Ok(Vec::new())
            }
            Some(b'v') => {
                self.settle_claim(&ClaimRuling::from_bytes(request)?, txn)?;
                Ok(Vec::new())
            }
            Some(b'e') => self.run_effect_ask(EffectAsk::from_bytes(request)?, txn),
            // Its app's index (S-READ-04): an actor's rows for a feed, a feed or a pass's, which of a pass's actors are
            // behind, a list and the changes after a position.
            Some(b'I') => self.run_rows_ask(request, txn),
            Some(b'F' | b'S') => self.run_feed(request, txn),
            Some(b'B') => self.run_behind(request, txn),
            Some(b'L' | b'M') => self.run_list(request, txn),
            Some(b'E') => self.run_events(request, txn),
            _ => self.run_asked_write(request, txn),
        }
    }

    fn take_told(&mut self) -> Vec<MoveTold> {
        core::mem::take(&mut self.told)
    }

    fn take_missed(&mut self) -> Vec<Missed> {
        core::mem::take(&mut self.missed)
    }

    /// A timer's payload is the move it fires, and the row that move commits spends the timer's arming. It
    /// fires only under G-LIVE and G-DUE, read here in the transaction of its own commit, so it may come any
    /// number of times and each arming fires once (S-WORK-02). A delivery the log holds no live arming for, one
    /// no commit ever armed included, finds nothing to fire and writes nothing.
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        if let Some(wake) = ClaimWake::from_payload(&timer.payload)? {
            return self.wake_for_claim(wake.at, &wake, txn);
        }
        if timer.name == WAKE_TIMER {
            return self.on_wake(txn);
        }
        let request = MoveRequest::from_bytes(&timer.payload)?;
        let fired = timer_of_row(&timer.name)?;
        let log = self.log_so_far(txn)?;
        let Some(armed) = log.live_arming(&fired, &request) else {
            return Ok(());
        };
        // Commit time is what the due check reads, and this clock may have stepped back since the host
        // read it, so the row goes back to its due time and nothing fires yet.
        if log.commit_time(txn.now()) < armed.due {
            let deadline_ms = seam_ms(&armed.due)
                .ok_or_else(|| MachineError(format!("{} is due at a time no seam takes", timer.name)))?;
            return txn.set_timer(&timer.name, deadline_ms, &timer.payload, fire_retries());
        }
        let armed_at = armed.armed_at;
        let log = self.converted_first(log.next_position, log, txn)?;
        self.commit_move(
            log.next_position,
            log,
            &request,
            Cause::TimerFire,
            Some((&fired, armed_at)),
            txn,
        )?;
        Ok(())
    }

    /// The host has spent this timer's retries (S-WORK-03): one `GiveUp` commit, with its own key, valid like a
    /// fire, that consumes the arming and moves the actor's next due time. A repeat finds the arming gone.
    fn on_give_up(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<bool, MachineError> {
        if let Some(wake) = ClaimWake::from_payload(&timer.payload)? {
            // A wake-up holds no arming to end, and its claim still has to settle, so it goes round again.
            self.wake_for_claim(wake.at, &wake, txn)?;
            return Ok(true);
        }
        if timer.name == WAKE_TIMER {
            self.wake_gave_up(txn)?;
            return Ok(true);
        }
        let delivered = MoveRequest::from_bytes(&timer.payload)?;
        let given_up = timer_of_row(&timer.name)?;
        let mut log = self.log_so_far(txn)?;
        let Some(arming) = log.live_arming(&given_up, &delivered).map(|armed| armed.armed_at) else {
            return Ok(true);
        };
        log.spend_arming(Some((&given_up, arming)));
        let key = give_up_key(arming, &given_up);
        let mut stored = Stored::at(key, log.commit_time(txn.now()), log.next_due());
        stored.fired = Some(given_up);
        stored.caused_by = Some(arming);
        stored.moved = Some((delivered.set, delivered.record));
        let request = kernel_request(delivered.trace_context)?;
        let cause = CommitCause::Kernel(KernelCause::GiveUp { arming });
        self.append_own(&request, cause, log.next_position, stored, txn)?;
        Ok(true)
    }
}
