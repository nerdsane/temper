//! What a search claims. A claim here is exactly true or the report says it is not (S-VERIFY-04): an
//! ending never overstates how far the search got, every bound is printed, and so is everything it
//! never reached among the states it went on from, each such line saying how many that is. Search gives
//! no verdict, so the only words it has for how far it went are "explored to depth N" (S-VERIFY-03).

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::{self, Debug, Display, Formatter};

use temper_ir::limits::{Bytes, Count, Levels};

/*@ data { @*/

/// A real run that breaks a safety rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrokenRun<M> {
    /// The start state's bytes.
    pub start: Vec<u8>,
    pub moves: Vec<M>,
}

/*@ } @*/

/*@ data { @*/

/// A real, fair run on which what a liveness rule asks for never comes: `to_cycle`, and then `cycle`
/// for ever. An empty cycle means the run stops there, with nothing the kernel owes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeverAnsweredRun<M> {
    /// The start state's bytes.
    pub start: Vec<u8>,
    pub to_cycle: Vec<M>,
    pub cycle: Vec<M>,
}

/// A run that ends in a send its receiver refuses. A journal-only send makes no claim, and its run is shown
/// on the policy sheet. Any other send claims it is never refused, so its run is false.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedSend<M> {
    /// A journal-only send's sentence.
    pub journal_only: Option<String>,
    pub run: BrokenRun<M>,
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
    /// The run replays, but the receiver takes the send it says is refused.
    SendNotRefused,
    /// The search's end names an action the step's facts don't list.
    ActionNotNamed,
    /// A liveness search found no run, and what it went by does not show that none is there.
    NoRunNotShown,
}

/// Why a search stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending<M> {
    /// A safety rule is false, and this run, already replayed, shows it.
    Broken(BrokenRun<M>),
    /// A liveness rule is false, and this run, already replayed, shows it.
    NeverAnswered(NeverAnsweredRun<M>),
    /// A send claims its receiver never refuses it, and this run, already replayed, ends in a refusal. The
    /// report's `refused_sends` holds any other such send's.
    SendRefused(BrokenRun<M>),
    /// Nothing new was left.
    Exhausted,
    /// It stopped at the depth bound.
    HitDepthBound,
    /// The next level would have gone over this budget.
    RanOutOfBudget(BudgetKind),
    /// One action has more assignments of its inputs than this budget holds, each counting as one
    /// explored state, so nothing ran. `product` is `None` when it does not fit in 64 bits.
    AssignmentsPastBudget {
        action: StepAction,
        product: Option<u64>,
        budget: BudgetKind,
    },
    /// What it found can't stand, so the bundle is refused and the checker is what is wrong.
    CheckerDefect(Defect),
}

/// An action as a search's step names it in its facts: its name, or where another record type declares a move of that
/// name too, its name and its type (DST findings 197). It is what a report prints, and no identifier is read from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepAction(String);

impl StepAction {
    /// As the step's facts list it.
    pub fn of_facts(listed: &str) -> Self {
        Self(String::from(listed))
    }

    /// As a report prints it.
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

/// A step's action reads the same as its facts' text.
impl PartialEq<str> for StepAction {
    fn eq(&self, text: &str) -> bool {
        self.0 == text
    }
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
    /// Explored states, each stored state and each move tried counting as one.
    pub max_states: Count,
    pub bytes_per_state: Bytes,
}

/// All that one search says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report<M> {
    /// The rule it checked. A search for a state set alone checks none, and a search of sends no rule's
    /// search holds names them here.
    pub rule: Option<String>,
    pub ending: Ending<M>,
    /// The deepest level it finished: the claim "explored to depth N".
    pub depth_reached: u64,
    /// The states in the levels it finished, each counted once.
    pub states: u64,
    /// How many of those it went on from, every move of each tried: all of them when it ended with nothing left,
    /// and short of them by the last level otherwise. What it says it never reached reads these and no others.
    pub expanded: u64,
    /// How many times a move gave a next state, including the states it had seen.
    pub generated: u64,
    /// How many moves it tried, refused ones included: each assignment of an action's inputs counts as
    /// one explored state, wherever it leads.
    pub tried: u64,
    /// What the budget counted as stored, at the end: the states, a liveness search's graph, and each kept
    /// refused send with its run.
    pub stored_bytes: u64,
    pub bounds: Bounds,
    /// The actions no state it expanded enables.
    pub never_enabled: Vec<String>,
    /// The branches no move of a state it expanded went down.
    pub never_taken: Vec<String>,
    /// Each run it found where a journal-only send is refused, and for each action whose send claims it
    /// never is, the first run where it is.
    pub refused_sends: Vec<RefusedSend<M>>,
}

/*@ } @*/

/*@ verus! { @*/

impl<M> Report<M> {
    /// What it spent of its budget in explored states.
    pub fn spent(&self) -> u64 /*@ named made @*/
    /*@ ensures made == (if self.tried < self.states { self.states } else { self.tried }), @*/ {
        if self.tried < self.states {
            self.states
        } else {
            self.tried
        }
    }
}

/*@ } @*/

impl<M> Report<M> {
    /// The budget it ran out of, if it did.
    pub fn out_of_budget(&self) -> Option<BudgetKind> {
        if let Ending::RanOutOfBudget(kind) | Ending::AssignmentsPastBudget { budget: kind, .. } = self.ending {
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

impl<M: Debug> Report<M> {
    /// The first line of what it prints: how it ended.
    pub fn ending_line(&self) -> String {
        let printed = alloc::format!("{self}");
        printed.lines().next().map(String::from).unwrap_or_default()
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
            Ending::SendRefused(run) => {
                writeln!(
                    f,
                    "{rule}: false: its receiver refuses a send, on this run: {:?}",
                    run.moves
                )?;
            }
            Ending::Exhausted => writeln!(f, "{rule}: nothing new was left")?,
            Ending::HitDepthBound => writeln!(f, "{rule}: stopped at the depth bound")?,
            Ending::RanOutOfBudget(kind) => writeln!(f, "{rule}: stopped, with no run found: it ran out of {kind}")?,
            Ending::AssignmentsPastBudget {
                action,
                product,
                budget,
            } => {
                let action = action.as_str();
                write!(f, "{rule}: stopped, with zero states explored: action {action} has ")?;
                match product {
                    Some(product) => write!(f, "{product}")?,
                    None => f.write_str("more than 64 bits can count")?,
                }
                writeln!(f, " assignments of its inputs, past its {budget}")?;
            }
            Ending::CheckerDefect(defect) => writeln!(f, "{rule}: refused as a checker defect: {defect:?}")?,
        }
        writeln!(
            f,
            "  explored to depth {}: {} states, {} moves tried, {} generated, {} bytes per state",
            self.depth_reached,
            self.states,
            self.tried,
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
            " renamed: {}; not renamed: {}; depth at most {}, explored states at most {}, bytes per state under {}",
            names(&bounds.renamed),
            names(&bounds.not_renamed),
            bounds.max_depth.0,
            bounds.max_states.0,
            bounds.bytes_per_state.0
        )?;
        let over = alloc::format!("only over the {} of {} states it expanded", self.expanded, self.states);
        writeln!(f, "  actions never enabled: {} ({over})", names(&self.never_enabled))?;
        writeln!(f, "  branches never taken: {} ({over})", names(&self.never_taken))?;
        for refused in &self.refused_sends {
            match &refused.journal_only {
                Some(sentence) => writeln!(f, "  journal-only send refused ({sentence}): {:?}", refused.run.moves)?,
                None => writeln!(f, "  send refused, and it claims it never is: {:?}", refused.run.moves)?,
            }
        }
        Ok(())
    }
}
