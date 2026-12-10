//! What kernel code says instead of panicking (C-03).
//!
//! No bundle, record or request can crash kernel code. What can't go on gets one of these, and the
//! caller hands it back to the one app whose input it read. These hold no text from that input, so
//! showing one can't be read as code, but for [`SeedStepError`], which is told only as a verdict's
//! reason. `checks/45-app-input` refuses what would panic instead.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use crate::limits::{Reason, Unit};
use crate::values::Name;
//@ use vstd::prelude::*;

//@ verus! {

/*~ verus! { ~*/

/// An amount past its limit, with the reason written for that limit (C-04).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitReached {
    pub resource: &'static str,
    pub unit: Unit,
    pub limit: u64,
    pub amount: u64,
    pub reason: Reason,
}

/// Why one app's bundle, record or request can't go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputError {
    /// It went past a limit, a depth limit included.
    Limit(LimitReached),
    /// Its bytes are not what they should be, such as a corrupt row or a bad bundle. This says what
    /// was being read.
    Malformed { reading: &'static str },
}

/*~ } ~*/
//@ } // verus!

impl From<LimitReached> for InputError {
    fn from(reached: LimitReached) -> Self {
        Self::Limit(reached)
    }
}

/// Why the install checks' last step, the vacuity and seed checks (S-VERIFY-10), refuses a bundle, or why what
/// admission and the seed program hand each other does not read. Unlike [`InputError`] it holds what it names: a rule's
/// or an action's name, a search's lines and what the seed program said, each told only as the verdict's reason to the
/// author whose bundle it is, and read back by no code. Its `Display` is those words, each the whole sentence, so a
/// caller adds nothing to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SeedStepError {
    /// A rule no action can affect, with what it reads, none of which a move changes.
    Vacuous { rule: String, reads: String },
    /// An action no state within the explorer's bounds enables, by its name, and that search's lines.
    NeverEnabled {
        action: Option<Name>,
        /// Its record type, where another type declares a move of that name too, so the refusal names one move (decision
        /// 191 (o); DST findings 197). Where its name names one move, none.
        record: Option<Name>,
        search: Vec<String>,
    },
    /// The app has no canonical bytes to hand the seed program.
    NoCanonicalBytes,
    /// Admission holds nothing it compiled of a module under the hash the verdict names: the module and that hash, as its
    /// line names them.
    ModuleNotHeld(String),
    /// The seed program could not be started, or its output not read: what was being done, and the system's word for
    /// how it failed.
    CouldNotStart { doing: &'static str, kind: String },
    /// The seed program ended neither passing every seed nor failing one: its exit code, if it had one, and the last
    /// line it said.
    EndedOtherwise { code: Option<i32>, said: String },
    /// The seed program's answer is not hex.
    AnswerNotHex,
    /// A part of the seed program's answer does not read through the IR's decoder.
    AnswerPart(InputError),
    /// The seed program's answer goes on past its last part.
    AnswerPastItsEnd,
    /// The seed program's lists of runs, or of faults, are not of one length.
    AnswerUnpaired,
    /// The seed program's answer says where a seed failed without why, or why without where.
    FailedInPart { seed: u64 },
    /// The seed program answered of another bundle, by the hash it read.
    OtherBundle { answered: String },
    /// The seed program ran other seeds than admission asked for: the set's, and any past it (decision 202).
    OtherSeeds { ran: Vec<u64>, asked: Vec<u64> },
    /// A seed failed: at which transition, its trace, and why.
    SeedFailed {
        seed: u64,
        transition: u64,
        trace: String,
        why: String,
    },
    /// The runs of seeds 1 to `ran` never reached faults they must: each by the simulator's kind, and in words.
    FaultNotReached {
        missed: Vec<(&'static str, &'static str)>,
        ran: u64,
    },
    /// The seed program said a seed failed, and its answer names none.
    FailedUnnamed,
    /// The seed program's steady-input check, which it runs before the seeds, did not pass: what it said
    /// (`temper_simulate::steady`, t-temper-v2-steady-input-dst).
    Steady(String),
    /// The seed set's runs of an app with modules ran no call of one, so they say nothing of its modules.
    NoModuleCall,
    /// The seed program's input has no bundle hash on its first line.
    InputNoHash,
    /// The seed program's input has no app after the hash.
    InputNoApp,
    /// A line of the seed program's input past the hash and the app is no `<name> <hash> <hex>` line.
    InputPastTheApp,
    /// The app in the seed program's input is not hex.
    InputAppNotHex,
    /// The app in the seed program's input does not read through the IR's decoder.
    InputApp(InputError),
}

impl fmt::Display for SeedStepError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        const NO_ANSWER: &str = "the seed program gave no answer";
        const NO_INPUT: &str = "its input is no bundle's hash and app";
        match self {
            Self::Vacuous { rule, reads } => write!(
                out,
                "rule {rule} is vacuous: no action can affect it, since it reads only {reads}, which no action changes"
            ),
            Self::NeverEnabled { action, record, search } => {
                write!(out, "action {}", action.as_ref().map_or("", Name::as_str))?;
                if let Some(record) = record {
                    write!(out, " of {}", record.as_str())?;
                }
                write!(
                    out,
                    " has no enabling state within the explorer's bounds, and no witness was given: {}",
                    search.join("; ")
                )
            }
            Self::NoCanonicalBytes => out.write_str("the app has no canonical bytes, so no seed could run it"),
            Self::Steady(said) => out.write_str(said),
            Self::ModuleNotHeld(module) => write!(
                out,
                "admission holds nothing it compiled of module {module} under that hash, so no seed could run it"
            ),
            Self::CouldNotStart { doing, kind } => write!(out, "the seed program could not run: {doing} ({kind})"),
            Self::EndedOtherwise { code, said } => {
                write!(out, "the seed program could not run: it ended with {code:?}: {said}")
            }
            Self::AnswerNotHex => write!(out, "{NO_ANSWER}: the answer is not hex"),
            Self::AnswerPart(why) => write!(out, "{NO_ANSWER}: {why:?}"),
            Self::AnswerPastItsEnd => write!(out, "{NO_ANSWER}: bytes past the end of the answer"),
            Self::AnswerUnpaired => write!(out, "{NO_ANSWER}: its lists of runs or of faults do not pair up"),
            Self::FailedInPart { seed } => write!(out, "{NO_ANSWER}: seed {seed} failed only in part"),
            Self::OtherBundle { answered } => {
                write!(out, "the seed program answered of bundle {answered}, not this one")
            }
            Self::OtherSeeds { ran, asked } => write!(out, "the seed program ran seeds {ran:?}, not {asked:?}"),
            Self::SeedFailed {
                seed,
                transition,
                trace,
                why,
            } => write!(
                out,
                "seed {seed} failed at transition {transition}, trace {trace}: {why}; replay it with temper-seeds --seed {seed}"
            ),
            Self::FaultNotReached { missed, ran } => {
                let named: Vec<String> = missed.iter().map(|(kind, fault)| format!("{kind} ({fault})")).collect();
                let named = named.join(" nor ");
                write!(
                    out,
                    "the seed set's runs reached no {named} in seeds 1 to {ran}, so they say nothing of a fault they missed"
                )
            }
            Self::FailedUnnamed => out.write_str("the seed program said a seed failed, and its answer names none"),
            Self::NoModuleCall => {
                out.write_str("the seed set's runs ran no module call, so they say nothing of its modules")
            }
            Self::InputNoHash => write!(out, "{NO_INPUT}: no bundle hash"),
            Self::InputNoApp => write!(out, "{NO_INPUT}: no app"),
            Self::InputPastTheApp => write!(out, "{NO_INPUT}: a line past the app is no module line"),
            Self::InputAppNotHex => write!(out, "{NO_INPUT}: the app is not hex"),
            Self::InputApp(why) => write!(out, "{NO_INPUT}: {why:?}"),
        }
    }
}

/// Why a simulation request is no request to run (S-READ-10): the words its caller is told with the 400, which name the
/// part of the request at fault, and which no code reads back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotSimulable(pub String);

impl From<String> for NotSimulable {
    fn from(why: String) -> Self {
        Self(why)
    }
}

impl From<&str> for NotSimulable {
    fn from(why: &str) -> Self {
        Self(String::from(why))
    }
}
