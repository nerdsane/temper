use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::{self, Debug, Display, Formatter};

use temper_ir::limits::{Bytes, Count, Levels};
use temper_ir::values::Name;

/*@ data { @*/

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrokenRun<M> {
    pub start: Vec<u8>,
    pub moves: Vec<M>,
}

/*@ } @*/

/*@ data { @*/

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeverAnsweredRun<M> {
    pub start: Vec<u8>,
    pub to_cycle: Vec<M>,
    pub cycle: Vec<M>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefusedSend<M> {
    pub journal_only: Option<String>,
    pub run: BrokenRun<M>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BudgetKind {
    StatesPerRule,
    StatesPerApp,
    BytesPerState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Defect {
    StateDoesNotDecode,
    NoRenamingFits,
    StateNotStored,
    StoreFull,
    DoesNotReplay { move_number: u64 },
    RuleNotBroken,
    RuleNotWaiting,
    CycleDoesNotClose,
    RunNotFair,
    SendNotRefused,
    ActionNotNamed,
    NoRunNotShown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending<M> {
    Broken(BrokenRun<M>),
    NeverAnswered(NeverAnsweredRun<M>),
    SendRefused(BrokenRun<M>),
    Exhausted,
    HitDepthBound,
    RanOutOfBudget(BudgetKind),
    AssignmentsPastBudget {
        action: Name,
        product: Option<u64>,
        budget: BudgetKind,
    },
    CheckerDefect(Defect),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub records: Vec<(String, usize)>,
    pub inputs: Vec<(String, String)>,
    pub renamed: Vec<String>,
    pub not_renamed: Vec<String>,
    pub max_depth: Levels,
    pub max_states: Count,
    pub bytes_per_state: Bytes,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report<M> {
    pub rule: Option<String>,
    pub ending: Ending<M>,
    pub depth_reached: u64,
    pub states: u64,
    pub expanded: u64,
    pub generated: u64,
    pub tried: u64,
    pub stored_bytes: u64,
    pub bounds: Bounds,
    pub never_enabled: Vec<String>,
    pub never_taken: Vec<String>,
    pub refused_sends: Vec<RefusedSend<M>>,
}

/*@ } @*/

/*@ verus! { @*/

impl<M> Report<M> {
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
    pub fn out_of_budget(&self) -> Option<BudgetKind> {
        if let Ending::RanOutOfBudget(kind) | Ending::AssignmentsPastBudget { budget: kind, .. } = self.ending {
            Some(kind)
        } else {
            None
        }
    }

    pub fn bytes_per_state(&self) -> u64 {
        self.stored_bytes.checked_div(self.states).unwrap_or(0)
    }
}

impl<M: Debug> Report<M> {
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
