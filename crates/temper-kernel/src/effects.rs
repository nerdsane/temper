//! What a commit says of an outside effect (S-WORK-07, S-DOOR-12): the effects its move asks for, each with
//! the key that commit stores, and what it journals of an attempt, a status query or a final outcome. Nothing
//! reads an effect any other way, so a reader needs no node's memory and no key is ever worked out again.
//!
//! Not yet: no commit stores an effect's key and nothing journals an attempt, so a commit says nothing here.

use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::values::Name;

use crate::commit::CommitRecord;

/// One outside effect a commit asks for, in the order its follow-ons name them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskedEffect {
    pub destination: Name,
    /// A digest of the sending actor, the move's key, this commit's position in that actor's log and the step.
    /// Every attempt and every status query reads it from here (S-COMMIT-03).
    pub key: String,
    /// The "may repeat" label: its destination does not honour the key, so a resend may run it twice
    /// (S-DOOR-12).
    pub may_repeat: bool,
}

/// How one attempt ended (S-WORK-07).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttemptEnd {
    /// A 2xx that decoded into its contract's typed values.
    Answered,
    /// A 429 or a 503, which means nothing was performed.
    Transient,
    /// A timeout, a broken connection or another 5xx, so what it did there is not known.
    Unknown,
    /// Any other answer that is not a 2xx, or a response that does not decode.
    Failed,
    /// The door refused it, so nothing left on the hop it names.
    Refused,
}

/// An effect's final outcome, which goes with the declared move it feeds. The move on the `failed` and `unknown`
/// paths takes no input. The `refused` path's takes what `Refused::next_move` gives, and the `applied` path's takes
/// the keys of its input schema, decoded from the answer's JSON object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectOutcome {
    Answered,
    Failed,
    Refused,
    Unknown,
}

/// What a commit journals of one effect, named by the key its asking commit stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectEntry {
    /// An attempt starts. The gated reply to this commit is its node's go-ahead, and only that node sends it,
    /// once. Attempts count from 1.
    Started { key: String, attempt: u32 },
    /// That attempt ended, as its own node said, or as `Unknown` from a new holder that found no end.
    Ended { key: String, attempt: u32, end: AttemptEnd },
    /// A status query about this attempt ended, and whether it said the effect was done.
    Queried { key: String, attempt: u32, done: bool },
    /// The effect's final outcome, in the commit of the declared move it feeds (`Cause::EffectAnswer`).
    Outcome { key: String, outcome: EffectOutcome },
}

impl CommitRecord {
    /// The outside effects this commit's move asks for, each as the commit stores it.
    pub fn effects_asked(&self) -> Vec<AskedEffect> {
        Vec::new()
    }

    /// What this commit journals of outside effects. One commit may hold several, such as an attempt's end
    /// and the outcome it comes to.
    pub fn effect_entries(&self) -> Vec<EffectEntry> {
        Vec::new()
    }
}
