//! What a search claims. A claim here is exactly true or the report says it is not (S-VERIFY-04): an
//! ending never overstates how far the search got, every bound is printed, and so is everything it
//! never reached. Search gives no verdict, so the only words it has for how far it went are "explored
//! to depth N" (S-VERIFY-03).

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::{self, Debug, Display, Formatter};

use temper_ir::limits::{Bytes, Count, Levels};

/// A real run that breaks a safety rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrokenRun<M> {
    /// The start state's bytes.
    pub start: Vec<u8>,
    pub moves: Vec<M>,
}

/// A real, fair run on which what a liveness rule asks for never comes: `to_cycle`, and then `cycle`
/// for ever. An empty cycle means the run stops there, with nothing the kernel owes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeverAnsweredRun<M> {
    /// The start state's bytes.
    pub start: Vec<u8>,
    pub to_cycle: Vec<M>,
    pub cycle: Vec<M>,
}

/// Which budget ran out. A refusal names it, and its rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BudgetKind {
    StatesPerRule,
    StatesPerApp,
    BytesPerState,
}

/// Why a reported run or state can't stand, which refuses the bundle as a defect in the checker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Defect {
    /// Stored bytes do not decode to a state.
    StateDoesNotDecode,
    /// No renaming gives the bytes stored for a state the run reaches.
    NoRenamingFits,
    /// The store has no record of a state the search reached.
    StateNotStored,
    /// The search reached more states than it can number.
    StoreFull,
    /// A move of the run is not offered at that point, or the step refuses it.
    DoesNotReplay { move_number: u64 },
    /// The run replays but ends in a state where the rule holds.
    RuleNotBroken,
    /// The run replays, but what the rule asks for comes after all, or was never asked.
    RuleNotWaiting,
    /// The cycle does not come back to the state it left.
    CycleDoesNotClose,
    /// The run replays but is not fair, so it is no counterexample.
    RunNotFair,
}

/// Why a search stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending<M> {
    /// A safety rule is false, and this run, already replayed, shows it.
    Broken(BrokenRun<M>),
    /// A liveness rule is false, and this run, already replayed, shows it.
    NeverAnswered(NeverAnsweredRun<M>),
    /// Nothing new was left.
    Exhausted,
    /// It stopped at the depth bound.
    HitDepthBound,
    /// The next level would have gone over this budget.
    RanOutOfBudget(BudgetKind),
    /// What it found can't stand, so the bundle is refused and the checker is what is wrong.
    CheckerDefect(Defect),
}

/// Every bound of one search, as it printed them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bounds {
    /// The name of each record type, and how many records of it.
    pub records: Vec<(String, usize)>,
    /// The name of each input, and the values tried, printed.
    pub inputs: Vec<(String, String)>,
    /// The types whose records count as one when renamed.
    pub renamed: Vec<String>,
    /// The types the search holds records of and did not rename.
    pub not_renamed: Vec<String>,
    pub max_depth: Levels,
    pub max_states: Count,
    pub bytes_per_state: Bytes,
}

/// All that one search says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report<M> {
    /// The rule it checked. A search for a state set alone checks none.
    pub rule: Option<String>,
    pub ending: Ending<M>,
    /// The deepest level it finished: the claim "explored to depth N".
    pub depth_reached: u64,
    /// The states in the levels it finished, each counted once.
    pub states: u64,
    /// How many times a move gave a next state, including the states it had seen.
    pub generated: u64,
    /// What the budget counted as stored, at the end.
    pub stored_bytes: u64,
    pub bounds: Bounds,
    /// The actions no state it stored enables.
    pub never_enabled: Vec<String>,
    /// The branches no move it tried went down.
    pub never_taken: Vec<String>,
}

impl<M> Report<M> {
    /// The budget it ran out of, if it did.
    pub fn out_of_budget(&self) -> Option<BudgetKind> {
        if let Ending::RanOutOfBudget(kind) = self.ending {
            Some(kind)
        } else {
            None
        }
    }

    /// What the budget counted per state, rounded down.
    pub fn bytes_per_state(&self) -> u64 {
        self.stored_bytes.checked_div(self.states).unwrap_or(0)
    }
}

impl Display for BudgetKind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::StatesPerRule => "states per rule",
            Self::StatesPerApp => "states per app",
            Self::BytesPerState => "bytes per state",
        })
    }
}

fn names(list: &[String]) -> String {
    if list.is_empty() {
        return String::from("none");
    }
    list.join(", ")
}

impl<M: Debug> Display for Report<M> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let rule = self.rule.as_deref().unwrap_or("(no rule: the state set)");
        match &self.ending {
            Ending::Broken(run) => writeln!(f, "{rule}: false, on this run: {:?}", run.moves)?,
            Ending::NeverAnswered(run) if run.cycle.is_empty() => {
                writeln!(f, "{rule}: false, on this run, which then stops: {:?}", run.to_cycle)?;
            }
            Ending::NeverAnswered(run) => {
                writeln!(
                    f,
                    "{rule}: false, on this run: {:?}, then for ever {:?}",
                    run.to_cycle, run.cycle
                )?;
            }
            Ending::Exhausted => writeln!(f, "{rule}: nothing new was left")?,
            Ending::HitDepthBound => writeln!(f, "{rule}: stopped at the depth bound")?,
            Ending::RanOutOfBudget(kind) => writeln!(f, "{rule}: refused: it ran out of {kind}")?,
            Ending::CheckerDefect(defect) => writeln!(f, "{rule}: refused as a checker defect: {defect:?}")?,
        }
        writeln!(
            f,
            "  explored to depth {}: {} states, {} generated, {} bytes per state",
            self.depth_reached,
            self.states,
            self.generated,
            self.bytes_per_state()
        )?;
        let bounds = &self.bounds;
        f.write_str("  bounds:")?;
        for (record_type, count) in &bounds.records {
            write!(f, " {count} records of {record_type};")?;
        }
        for (input, values) in &bounds.inputs {
            write!(f, " {input} in {values};")?;
        }
        writeln!(
            f,
            " renamed: {}; not renamed: {}; depth at most {}, states at most {}, bytes per state under {}",
            names(&bounds.renamed),
            names(&bounds.not_renamed),
            bounds.max_depth.0,
            bounds.max_states.0,
            bounds.bytes_per_state.0
        )?;
        writeln!(f, "  actions never enabled: {}", names(&self.never_enabled))?;
        writeln!(f, "  branches never taken: {}", names(&self.never_taken))
    }
}
