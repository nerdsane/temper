//! What a verdict carries (S-VERIFY-03): its basis, its evidence and a fix. A verdict's reader can see
//! what it rests on, so it can't claim more than its checks gave.

use alloc::string::String;
use alloc::vec::Vec;

use super::Refusal;
use super::table::CheckerId;
use super::verdict::{Exploration, Facts, ProofOutcome, RefusedAs, Verdict, verdict_of};

/// What the kernel's proofs, and so every proven verdict, rest on (C-12).
pub const TRUSTED_BASE: [&str; 11] = [
    "every kernel crate outside the core, checked by simulation and QA",
    "the crates on C-02's list",
    "the pinned runtime, held by S-LOG-06's kit, C-13 and B-13",
    "Verus with its bundled solver",
    "rustc",
    "cedar-policy",
    "wasmtime",
    "Lean with its kernel",
    "the rule table's Lean statement",
    "the Lean definition of the IR's meaning",
    "the small checker's Rust, until C-12's Verus proof of it lands",
];

/// What of C-12 has not yet been proven, each line saying what is proved of that part, by which check, and what is
/// left. This list only gets shorter, and a verdict says what is on it. That the table's rules are sound as Lean states
/// them left it when `checks/49-lean-checker` proved it. What that rests on is in `TRUSTED_BASE`.
pub const NOT_YET_PROVEN: [&str; 4] = [
    "that the checker's Rust applies exactly the rule table: checks/49-core-proofs proves one way, that a proof it \
     accepts Lean's checker accepts; left: that lean.rs says what Lean says, compared only by reading, that the reader \
     takes all its grammar and reads it as cvc5 and Z3 do, and the calls around run_proof that name SHA-256 and the table",
    "the translation from an app to its logic questions: checks/49-lean-translation proves valid questions mean the \
     rule holds in Lean's model of the IR, checks/49-lean-link that an accepted proof makes a question valid, and \
     checks/49-core-proofs which moves each question asks about and what it asks; left: that sorted_terms.rs writes each \
     operation's meaning as its text, and that Lean's model is the Rust step, which checks/49-lean-meaning only samples",
    "the step function: checks/49-core-proofs proves what one action decides and what each check reads, in terms of its \
     operations, and integers.rs's arithmetic; left: what each other operation gives, in on_values.rs, on_terms.rs and \
     sorted_terms.rs",
    "the explorer's search: checks/49-lean-explorer proves the search and its shortcuts for any step function, and \
     checks/49-core-proofs that the Rust does it as far as its reported runs, what it covers, what its reports hold, \
     what a liveness search that finds no run has missed, what one search runs over, what each is left of the app's \
     budget and that it renames only by renamings; left: how a report prints what it holds, Setting::of and OnThisApp, \
     and explore_app, which tells the search what an app's moves, states and rules are",
];

/// How strongly a kernel fact is known today.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strength {
    /// Assumed, with no running kernel yet checked against it.
    Assumed,
}

/// A fact about what the kernel does by itself, which a liveness proof may assume, as the one fairness
/// predicate states them (S-VERIFY-04).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KernelFact {
    DueTimerFiresOrGiveUpIsJournaled,
    QueuedFollowOnIsDeliveredOrEndsInAJournaledOutcome,
    EveryOutsideCallEndsInAnOutcome,
}

/// One bound of a finite result. A search is reported only as "explored to depth N".
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bound {
    ExploredToDepth(u64),
    /// Anything else with a limit, as the part that holds it prints it.
    Printed(String),
}

/// What a verdict rests on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Basis {
    /// The solver's version, or empty if no solver wrote the proof.
    pub solver: String,
    pub checker: CheckerId,
    pub trusted_base: &'static [&'static str],
    pub not_yet_proven: &'static [&'static str],
    pub kernel_facts: Vec<(KernelFact, Strength)>,
    pub bounds: Vec<Bound>,
}

impl Basis {
    /// The basis of a verdict from this solver and this checker, with what C-12 stands on today.
    pub fn today(solver: String, checker: CheckerId, kernel_facts: Vec<KernelFact>, bounds: Vec<Bound>) -> Self {
        Basis {
            solver,
            checker,
            trusted_base: &TRUSTED_BASE,
            not_yet_proven: &NOT_YET_PROVEN,
            kernel_facts: kernel_facts.into_iter().map(|fact| (fact, Strength::Assumed)).collect(),
            bounds,
        }
    }
}

/// A verdict as admission gives it. There is no other way to have one with a basis, and no field for a
/// warning. Its verdict is not held: `verdict_of`, which Verus proves, works it out from its facts each
/// time it is asked, so nothing here can say more than those facts allow.
#[derive(Debug, PartialEq, Eq)]
pub struct Issued {
    facts: Facts,
    basis: Basis,
    run: Option<String>,
    refusal: Option<Refusal>,
}

impl Issued {
    /// The one verdict its facts allow.
    pub fn verdict(&self) -> Verdict {
        verdict_of(&self.facts)
    }

    /// What it rests on.
    pub fn basis(&self) -> &Basis {
        &self.basis
    }

    /// The run that shows the rule false, as the explorer printed it, when the verdict says so.
    pub fn run(&self) -> Option<&str> {
        self.run.as_deref()
    }

    /// Which command of the proof the checker refused, and why, when its facts say it refused one.
    pub fn refusal(&self) -> Option<Refusal> {
        self.refusal
    }

    /// What would fix a refusal.
    pub fn suggested_fix(&self) -> Option<&'static str> {
        suggested_fix(self.verdict())
    }
}

/// Evidence handed in with facts that say there is none, or none with facts that say there is. A run goes
/// with a verdict of false, whose facts say the explorer found it, and no other verdict has one. A
/// checker's refusal goes with facts that say it refused. So this is a fault in what called `issue`, and no
/// verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvidenceDoesNotFit;

/// A rule's verdict, with what it rests on and the evidence for it.
pub fn issue(
    facts: Facts,
    basis: Basis,
    run: Option<String>,
    refusal: Option<Refusal>,
) -> Result<Issued, EvidenceDoesNotFit> {
    let found_a_run = matches!(facts.exploration, Exploration::FoundARun);
    let called_false = verdict_of(&facts) == Verdict::Rejected(RefusedAs::False);
    let checker_refused = matches!(facts.proof, ProofOutcome::CheckerRefused);
    if found_a_run != run.is_some() || called_false != run.is_some() || checker_refused != refusal.is_some() {
        return Err(EvidenceDoesNotFit);
    }
    Ok(Issued {
        facts,
        basis,
        run,
        refusal,
    })
}

/// What would fix a refusal of each kind.
fn suggested_fix(verdict: Verdict) -> Option<&'static str> {
    match verdict {
        Verdict::Proven | Verdict::RuntimeEnforced => None,
        Verdict::Rejected(RefusedAs::False) => {
            Some("the run shows the rule false: change the rule, or the moves that break it")
        }
        Verdict::Rejected(RefusedAs::NeedsCoordination) => Some(
            "the rule reads across actors with nothing covering it: put the records in one entity group, or, for \
             a unique key or a grant budget, use a claim",
        ),
        Verdict::Rejected(RefusedAs::NotYetProven) => {
            Some("add helper facts or proof steps in the proof language; the checker checks everything")
        }
    }
}
