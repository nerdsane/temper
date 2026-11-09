//! The verdict code (S-VERIFY-03): what a rule's checks gave, and the one verdict that claims no more.
//! `checks/43-small-checker` proves this file with Verus, as it stands.
//!
//! A core crate depends on nothing outside the core, Verus's own library included, and rustc must build
//! it alone. So the specifications live here in comments that open with `/*@` and close with `@*/`, and
//! the check takes those two marks away and hands Verus the rest, which those comments wrap in `verus!`.
//! `/*@ named x @*/` after a return type names what a function returns, as Verus writes it. rustc reads
//! the same executable text, and a change to it that breaks a promise below fails that proof.
//!
//! The check pins what the comments say, so a promise can't be loosened by editing this file, and it
//! refuses a trust escape in them, as `checks/42-no-escapes` does in the code.
//!
//! This file holds what decides, with no payload. What a verdict carries is in `basis.rs`.

/*@ use vstd::prelude::*; verus! { @*/

/// Whether a rule speaks of each state or of what must eventually happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleKind {
    Safety,
    Liveness,
}

/// How far a rule's reads reach, and what covers them if they cross actors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// They stay inside one actor: a single record or an entity group.
    OneActor,
    /// They cross actors, and a unique key's or a grant budget's claim covers them.
    AcrossActorsUnderAClaim,
    /// They cross actors, and no entity group or claim covers them.
    AcrossActorsUncovered,
}

/// What the explorer, which goes first, gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exploration {
    /// A concrete run on which the rule is false, replayed through the step.
    FoundARun,
    /// No such run within its printed bounds. This is "explored to depth N", and it proves nothing.
    NoRunWithinItsBounds,
    /// A budget stopped it with no run found. That says nothing of the rule, so the proof goes on after it, and
    /// the verdict prints that budget as one of its bounds.
    StoppedOnABudget,
    /// It did not run, or it ended on a defect of its own, so it gave nothing a verdict can stand on.
    DidNotRun,
}

/// What a liveness proof assumes happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Assumes {
    /// Only what the kernel does by itself, as the one fairness predicate states it.
    OnlyWhatTheKernelDoes,
    /// That a person or an agent acts.
    SomeoneActs,
}

/// That the checker accepted a proof. Only `accept` below makes one, and only the checker calls it, so
/// no solver answer and no agent's word can stand in for it.
#[derive(Debug, PartialEq, Eq)]
pub struct ProofAccepted {
    only_accept_makes_this: (),
}

/// What became of proving a rule. Every outcome but the first says no proof was accepted, and that is
/// why each stays apart: a verdict says which.
#[derive(Debug, PartialEq, Eq)]
pub enum ProofOutcome {
    /// The checker accepted a proof of this rule's obligation.
    Accepted(ProofAccepted),
    /// The checker refused the proof it was given.
    CheckerRefused,
    /// A solver said unsat and gave no proof the checker accepted.
    SolverSaidUnsatWithNoProof,
    /// A solver said unknown.
    SolverSaidUnknown,
    /// A solver found a model of the question's negation. This says the induction does not go through,
    /// and not that the rule is false: only a run says that.
    SolverFoundAModel,
    /// A type or construct the language does not have.
    Unsupported,
    /// A budget ran out.
    BudgetExhausted,
    /// Nothing has tried to prove it yet.
    NotTried,
}

/// All that decides one rule's verdict.
#[derive(Debug, PartialEq, Eq)]
pub struct Facts {
    pub kind: RuleKind,
    pub reach: Reach,
    pub exploration: Exploration,
    pub proof: ProofOutcome,
    pub assumes: Assumes,
}

/// Which of the three kinds of refusal this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusedAs {
    /// The rule is false, and here is a run.
    False,
    /// It may be true, but it needs coordination, which an entity group or a claim gives.
    NeedsCoordination,
    /// It may be true, but it is not proven, which helper facts may fix.
    NotYetProven,
}

/// The one verdict a rule gets. No warning or other verdict exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Proven,
    RuntimeEnforced,
    Rejected(RefusedAs),
}

/// The verdict these facts allow, and no more (S-VERIFY-03).
pub fn verdict_of(facts: &Facts) -> Verdict /*@ named verdict @*/
/*@
    ensures
        // The checker is the only judge: nothing else makes a rule proven. So no "unknown", no bare
        // "unsat", no unsupported construct and no exhausted budget can.
        (verdict is Proven) ==> (facts.proof is Accepted),
        // The explorer goes first, and finding nothing, whether its search finished or stopped on a budget, is
        // required before any claim.
        (verdict is Proven || verdict is RuntimeEnforced)
            ==> (facts.exploration is NoRunWithinItsBounds || facts.exploration is StoppedOnABudget),
        // A run means the rule is false, and the refusal says so.
        (facts.exploration is FoundARun) ==> (verdict == Verdict::Rejected(RefusedAs::False)),
        // A liveness proof may assume only what the kernel does by itself.
        (verdict is Proven && facts.kind is Liveness) ==> (facts.assumes is OnlyWhatTheKernelDoes),
        // Runtime-enforced is only for a safety rule whose reads stay inside one actor.
        (verdict is RuntimeEnforced) ==> (facts.kind is Safety && facts.reach is OneActor),
        // A liveness rule not proven is refused at install.
        (facts.kind is Liveness && !(verdict is Proven)) ==> (verdict is Rejected),
        // A cross-record rule that no entity group, claim or proof covers is refused at install, and
        // says what would fix it.
        (facts.reach is AcrossActorsUncovered && !(facts.proof is Accepted) && !(facts.exploration is FoundARun))
            ==> (verdict == Verdict::Rejected(RefusedAs::NeedsCoordination)),
        // And a proof that does all it should is worth what it says. A search that stopped on a budget found no
        // run and says nothing of the rule, so the proof goes on after it.
        (facts.proof is Accepted
            && (facts.exploration is NoRunWithinItsBounds || facts.exploration is StoppedOnABudget)
            && (facts.kind is Safety || facts.assumes is OnlyWhatTheKernelDoes)) ==> (verdict is Proven),
        // A safety rule inside one actor, explored and unproven, is checked on every move instead, whether its
        // search finished or stopped on a budget.
        (facts.kind is Safety && facts.reach is OneActor
            && (facts.exploration is NoRunWithinItsBounds || facts.exploration is StoppedOnABudget))
            ==> (verdict is Proven || verdict is RuntimeEnforced),
@*/
{
    if matches!(facts.exploration, Exploration::FoundARun) {
        return Verdict::Rejected(RefusedAs::False);
    }
    let accepted = matches!(facts.proof, ProofOutcome::Accepted(_));
    // A search that stopped on a budget found no run, as one that finished found none, and says no more of the rule.
    let explored = matches!(
        facts.exploration,
        Exploration::NoRunWithinItsBounds | Exploration::StoppedOnABudget
    );
    let assumes_only_the_kernel = match facts.kind {
        RuleKind::Safety => true,
        RuleKind::Liveness => matches!(facts.assumes, Assumes::OnlyWhatTheKernelDoes),
    };
    if accepted && explored && assumes_only_the_kernel {
        return Verdict::Proven;
    }
    match (facts.kind, facts.reach) {
        (RuleKind::Safety, Reach::OneActor) if explored => Verdict::RuntimeEnforced,
        (RuleKind::Safety, Reach::AcrossActorsUncovered) if !accepted => {
            Verdict::Rejected(RefusedAs::NeedsCoordination)
        }
        (RuleKind::Liveness, Reach::AcrossActorsUncovered) if !accepted => {
            Verdict::Rejected(RefusedAs::NeedsCoordination)
        }
        (
            RuleKind::Safety | RuleKind::Liveness,
            Reach::OneActor | Reach::AcrossActorsUnderAClaim | Reach::AcrossActorsUncovered,
        ) => Verdict::Rejected(RefusedAs::NotYetProven),
    }
}

/// How a run of the checker over a proof ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunEnd {
    /// The proof names the question it was checked against.
    pub names_this_obligation: bool,
    /// Every scope it opened, it closed.
    pub no_scope_open: bool,
    /// Its last step outside any scope concluded `false`.
    pub ends_on_false: bool,
}

/// The token a proof earns, if it ended as a proof must: named for this question, with no scope open and
/// on `false`. A proof cut short ends any other way.
pub(crate) fn accept(end: &RunEnd) -> Option<ProofAccepted> /*@ named token @*/
/*@
    ensures
        (token is Some) <==> (end.names_this_obligation && end.no_scope_open && end.ends_on_false),
@*/
{
    if end.names_this_obligation && end.no_scope_open && end.ends_on_false {
        Some(ProofAccepted {
            only_accept_makes_this: (),
        })
    } else {
        None
    }
}

/*@ } @*/
