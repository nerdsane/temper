//! Retries return the first receipt (S-COMMIT-03): the dedup index of an actor's log, and the keys the kernel
//! makes for what a commit leaves for later.
//!
//! The index is what folding the log gives, as the kernel's model has it (`fold`'s `seen`): each commit holds its
//! own [`DedupEntry`], so nothing about a move is written beside its one append (S-COMMIT-01). The fold reads the
//! commits in order, so a key that committed again past its window answers from its later commit. A repeat is
//! answered from its entry, in the transaction it runs in.

use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;

use temper_ir::encoding::write_u64;
use temper_ir::errors::InputError;
use temper_ir::hash::sha256;
use temper_ir::kinds::principal::Principal;
use temper_ir::limits::HISTORY_WINDOW;
use temper_ir::values::{Int, Name, OpaqueId, Time, Value};
use temper_step::integers::{add, subtract};

use crate::MachineError;
use crate::commit::{CommitKey, CommitRecord, KernelCause, KernelMove, MoveReply, MoveRequest, RefusedFor};
pub use crate::log::DEDUP_PREFIX;
use crate::log::{feed, put_bytes, put_list, put_text, write};

/// How many buckets a record actor's dedup entries past its checkpoint are kept in, one row each: at 80,000 keys in the
/// window, about 80 to a row, so a lookup reads one row of a few KiB and never the whole index (focus, Forum
/// a Forum post). On 4 December a MemberActivityDay record's 82,933 entries made a 12.35 MB checkpoint that every
/// move decoded, 674 ms each.
pub const DEDUP_BUCKETS: u64 = 1024;

/// The bucket this key's entry is kept in: the first eight bytes of the SHA-256 of its encoding, as a number, modulo
/// [`DEDUP_BUCKETS`], so every build, platform and simulation puts it in the same one.
pub fn bucket_of(key: &CommitKey) -> Result<u64, MachineError> {
    let mut fed = Vec::new();
    key.put(&mut fed)?;
    let digest = sha256(&fed).0;
    let first = digest.first_chunk::<8>().copied().unwrap_or_default();
    u64::from_be_bytes(first)
        .checked_rem(DEDUP_BUCKETS)
        .ok_or_else(|| MachineError(String::from("no dedup buckets")))
}

/// The first time inside the one window dedup and history reads share (S-LOG-10), as of this time.
pub(crate) fn window_opens(now: &Time) -> Result<Time, MachineError> {
    Ok(first_inside(now, HISTORY_WINDOW.value().0)?)
}

/*@ data { @*/

/// What a record settled, which an entry keeps so a holder whose view starts past the record can answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Settled {
    Applied,
    /// A kernel move or a message that was refused: its commit holds its key and why, and no record.
    Refused(RefusedFor),
}

/// One entry of the dedup index: what a repeat of this key is answered from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DedupEntry {
    pub key: CommitKey,
    /// Where the commit that holds this key sits in the actor's log.
    pub position: u64,
    /// A fixed-size digest of the commit's action, params digest and principal.
    pub fingerprint: Vec<u8>,
    /// The commit's time, which the window is counted from.
    pub time: Time,
    pub settled: Settled,
}

/*@ } @*/

/*@ verus! { @*/

/// The first time inside a window this long, as of this time.
fn first_inside(now: &Time, window: u64) -> Result<Time, InputError> /*@ named opens @*/
/*@
    requires
        now.0.is_well(),
    ensures
        opens matches Ok(opens) ==> opens.0.is_well() && opens.0.number() == now.0.number() - window as int + 1,
@*/
{
    let back = subtract(&now.0, &Int::of_count(window))?;
    Ok(Time(add(&back, &Int::of_count(1))?))
}

/// Whether a move at this time is before this long past a stored time: the commit's own time decides it, and no
/// clock does.
fn inside_the_window(stored: &Time, window: u64, now: &Time) -> Result<bool, InputError> /*@ named inside @*/
/*@
    requires
        stored.0.is_well(),
        now.0.is_well(),
    ensures
        inside matches Ok(inside) ==> inside == (stored.0.number() + window as int > now.0.number()),
@*/
{
    let opens = first_inside(now, window)?;
    Ok(!matches!(stored.0.compared(&opens.0), Ordering::Less))
}

/// Which answer a receipt is: all the first answer and a repeat differ by.
#[derive(Clone, Copy)]
pub(crate) enum Mark {
    Recorded,
    Replayed,
}

/*@
/// The one answer a commit's key ever gets (S-COMMIT-03): what its commit says to whoever asked (S-COMMIT-02), and to
/// every repeat the same, but that a move it applied is marked as a repeat.
pub(crate) open spec fn receipt_of(position: u64, refused: Option<RefusedFor>, mark: Mark) -> MoveReply {
    match (refused, mark) {
        (Some(reason), _) => MoveReply::Refused { reason },
        (None, Mark::Recorded) => MoveReply::Applied { position },
        (None, Mark::Replayed) => MoveReply::Replayed { position },
    }
}

/// What an entry says its commit refused, if it refused anything.
pub open spec fn refused_by(settled: Settled) -> Option<RefusedFor> {
    match settled {
        Settled::Applied => None,
        Settled::Refused(reason) => Some(reason),
    }
}
@*/

/// What an entry keeps of what its commit refused, if it refused anything.
fn settled_of(refused: Option<RefusedFor>) -> Settled /*@ named settled @*/
/*@ ensures refused_by(settled) == refused, @*/
{
    match refused {
        Some(reason) => Settled::Refused(reason),
        None => Settled::Applied,
    }
}

/// What a key whose commit sits at this position and settled so is told, the first time or as a repeat.
fn told(position: u64, settled: Settled, mark: Mark) -> MoveReply /*@ named reply @*/
/*@ ensures reply == receipt_of(position, refused_by(settled), mark), @*/
{
    let refused = match settled {
        Settled::Refused(reason) => Some(reason),
        Settled::Applied => None,
    };
    match (MoveReply::of_commit(position, refused), mark) {
        (MoveReply::Applied { position }, Mark::Replayed) => MoveReply::Replayed { position },
        (reply, Mark::Recorded | Mark::Replayed) => reply,
    }
}

/// What a request whose key this commit holds hears (S-COMMIT-03): if it is the same write, its first receipt as a
/// repeat, and if its action, params or principal differ, the typed conflict, which says nothing of that commit.
fn heard_again(position: u64, settled: Settled, same: bool) -> MoveReply /*@ named reply @*/
/*@
    ensures
        reply == if same {
            receipt_of(position, refused_by(settled), Mark::Replayed)
        } else {
            MoveReply::Refused { reason: RefusedFor::KeyConflict }
        },
@*/
{
    if same {
        told(position, settled, Mark::Replayed)
    } else {
        MoveReply::Refused {
            reason: RefusedFor::KeyConflict,
        }
    }
}

/*@ } @*/

impl DedupEntry {
    /// The entry a commit holds.
    pub fn of(commit: &CommitRecord) -> Result<Self, MachineError> {
        Ok(Self {
            key: commit.key.clone(),
            position: commit.position,
            fingerprint: fingerprint(&commit.action, &commit.params_digest, &commit.principal)?,
            time: commit.commit_time.clone(),
            settled: settled_of(commit.refused.clone()),
        })
    }

    /// Reads an entry from its row's value, which is its commit's.
    pub fn from_row(row: &[u8]) -> Result<Self, MachineError> {
        Self::of(&CommitRecord::from_row(row)?)
    }

    /// Whether a move at this time is inside the entry's window. Stored times decide it, and no clock does: past
    /// the window (S-LOG-10) a repeat is treated as new, and may apply again.
    pub(crate) fn answers_at(&self, now: &Time) -> Result<bool, MachineError> {
        Ok(inside_the_window(&self.time, HISTORY_WINDOW.value().0, now)?)
    }

    /// The one answer a commit's key ever gets: the first answer and every repeat are this, a mark aside.
    pub(crate) fn receipt(&self, mark: Mark) -> MoveReply {
        told(self.position, self.settled.clone(), mark)
    }

    /// What a request under this entry's key hears, by whether it is the same write: its action, params digest and
    /// principal digest to this entry's fingerprint.
    pub(crate) fn heard_by(&self, same: bool) -> MoveReply {
        heard_again(self.position, self.settled.clone(), same)
    }
}

/// A digest of the params of a write, in one order however they came, with the record they are for by its type and
/// its id, so that a repeat that names another type's action of one name is another write (S-COMMIT-03, S-IR-05). It
/// takes them as sent, since a repeat must match its first attempt under whatever bundle serves by then, and no schema
/// of a later version can read what an earlier one took. Every repeat check and every commit takes it from here, with
/// the set the commit names, so no try under a key digests another set than the one its first try committed.
pub(crate) fn params_digest(set: &Name, record: &OpaqueId, input: &[(String, Value)]) -> Result<Vec<u8>, MachineError> {
    let mut ordered: Vec<_> = input.iter().collect();
    ordered.sort_by(|one, two| one.0.cmp(&two.0));
    let mut fed = Vec::new();
    write(set, &mut fed)?;
    write(record, &mut fed)?;
    put_list(ordered, &mut fed, |(key, value), out| {
        put_text(key, out)?;
        write(value, out)
    })?;
    Ok(sha256(&fed).0.to_vec())
}

/// A request's digest: its set, its record and its params as asked (`MoveRequest::asked`, else its input), as
/// [`params_digest`] takes them, and an upload's stored bytes, so that other bytes under its key are another request, a
/// conflict (S-READ-08). Only a request has one.
pub(crate) fn move_digest(request: &MoveRequest) -> Result<Vec<u8>, MachineError> {
    let asked = request.asked.as_deref().unwrap_or(&request.input);
    let params = params_digest(&request.set, &request.record, asked)?;
    let Some(blob) = &request.stored_bytes else {
        return Ok(params);
    };
    let mut fed = alloc::vec![b'u'];
    put_bytes(&params, &mut fed)?;
    write(&Value::Blob(blob.clone()), &mut fed)?;
    Ok(sha256(&fed).0.to_vec())
}

/// What a repeat is compared by: the action, the digest of the params and the principal.
pub(crate) fn fingerprint(action: &Name, params: &[u8], principal: &Principal) -> Result<Vec<u8>, MachineError> {
    let mut fed = Vec::new();
    write(action, &mut fed)?;
    put_bytes(params, &mut fed)?;
    write(principal, &mut fed)?;
    Ok(sha256(&fed).0.to_vec())
}

/// The key of a commit's follow-on at this step: a fixed-size digest of the sending actor, the commit's own key
/// and its position in that actor's log, and the step. A commit stores it, and nothing derives it again.
pub fn follow_on_key(sender: &str, parent: &CommitKey, position: u64, step: u64) -> CommitKey {
    // A kernel move's digest starts with its own form's kind, and this kind is not it, so the two never meet.
    let mut fed = alloc::vec![b'f'];
    feed(sender.as_bytes(), &mut fed);
    match parent {
        CommitKey::Caller(key) => {
            fed.push(b'c');
            feed(key.as_bytes(), &mut fed);
        }
        CommitKey::Kernel(key) => {
            fed.push(b'k');
            feed(key, &mut fed);
        }
    }
    write_u64(position, &mut fed);
    write_u64(step, &mut fed);
    CommitKey::Kernel(sha256(&fed).0.to_vec())
}

/// What starts an id the kernel mints, which no id a caller gives may take (decisions 174 and 191 (p)).
pub const MINTED_MARK: char = '~';

/// The id the kernel mints for a make that leaves its id to it: its mark, then the hex of that make's stored key, so the
/// record it names is a digest of the sending actor by its type and id (`follow_on_key`'s sender, DST findings 173), the
/// commit's own key, its position in that actor's log and the make's step, and a replay or a retry names the same record
/// (decision 174). The commit stores that key, so every holder that reads the commit sends the make to this same id.
pub fn minted_id(make_key: &CommitKey) -> Result<OpaqueId, InputError> {
    let CommitKey::Kernel(digest) = make_key else {
        return Err(InputError::Malformed {
            reading: "a make's key, which the kernel makes",
        });
    };
    let mut text = String::from(MINTED_MARK);
    text.push_str(&crate::effects::effect_key_text(digest));
    OpaqueId::parse(&text).map_err(|_| InputError::Malformed {
        reading: "an id the kernel mints",
    })
}

/// Whether this id has the form the kernel mints: its mark and a digest's hex, as `minted_id` writes it. A caller's
/// first move under one is refused, so a minted id names no record but its make's (decision 191 (p)).
pub fn is_minted_form(id: &OpaqueId) -> bool {
    let digest_text = sha256(&[]).hex().len();
    let mut written = id.as_str().chars();
    let marked = written.next() == Some(MINTED_MARK);
    let rest: Vec<char> = written.collect();
    marked
        && rest.len() == digest_text
        && rest
            .iter()
            .all(|one| one.is_ascii_hexdigit() && !one.is_ascii_uppercase())
}

/// The key of the commit that journals how the message under this key ended: a fixed-size digest of that key, so one
/// message has one outcome however many answers come back.
pub(crate) fn outcome_key(message: &CommitKey) -> Result<CommitKey, InputError> {
    let mut fed = alloc::vec![b'o'];
    message.put(&mut fed)?;
    Ok(CommitKey::Kernel(sha256(&fed).0.to_vec()))
}

/// The key of a move the kernel makes on its own: a fixed-size digest of its cause.
pub(crate) fn kernel_move_key(asked: &KernelMove) -> CommitKey {
    CommitKey::Kernel(sha256(&asked.to_bytes()).0.to_vec())
}

/// The key of a give-up: a fixed-size digest of its cause and its timer, since one commit may arm several.
pub(crate) fn give_up_key(arming: u64, timer: &Name) -> CommitKey {
    let cause = KernelCause::GiveUp { arming };
    let mut fed = KernelMove { cause }.to_bytes();
    feed(timer.as_str().as_bytes(), &mut fed);
    CommitKey::Kernel(sha256(&fed).0.to_vec())
}
