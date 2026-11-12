//! A core crate depends on nothing outside the core, Verus's own library included, and rustc must build
//! it alone. So the specifications live here in comments that open with `/*@` and close with `@*/`, and
//! the check takes those two marks away and hands Verus the rest, which those comments wrap in `verus!`.
//! `/*@ named x @*/` after a return type names what a function returns, as Verus writes it. rustc reads
//! the same executable text, and a change to it that breaks a promise below fails that proof.

/*@ use vstd::prelude::*; verus! { @*/

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleKind {
    Safety,
    Liveness,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    OneActor,
    AcrossActorsUnderAClaim,
    AcrossActorsUncovered,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exploration {
    FoundARun,
    NoRunWithinItsBounds,
    StoppedOnABudget,
    DidNotFinish,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Assumes {
    OnlyWhatTheKernelDoes,
    SomeoneActs,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ProofAccepted {
    only_accept_makes_this: (),
}

#[derive(Debug, PartialEq, Eq)]
pub enum ProofOutcome {
    Accepted(ProofAccepted),
    CheckerRefused,
    SolverSaidUnsatWithNoProof,
    SolverSaidUnknown,
    SolverFoundAModel,
    Unsupported,
    BudgetExhausted,
    NotTried,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Facts {
    pub kind: RuleKind,
    pub reach: Reach,
    pub exploration: Exploration,
    pub proof: ProofOutcome,
    pub assumes: Assumes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusedAs {
    False,
    NeedsCoordination,
    NotYetProven,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Proven,
    RuntimeEnforced,
    Rejected(RefusedAs),
}

pub fn verdict_of(facts: &Facts) -> Verdict /*@ named verdict @*/
/*@
    ensures
        // The checker is the only judge: nothing else makes a rule proven. So no "unknown", no bare
        // "unsat", no unsupported construct and no exhausted budget can.
        (verdict is Proven) ==> (facts.proof is Accepted),
        // The explorer goes first, and a run decides. A search that stopped on a budget found none and says nothing,
        // so a proof may speak, for any number of records, and nothing less than a finished search may.
        (verdict is Proven) ==> (facts.exploration is NoRunWithinItsBounds || facts.exploration is StoppedOnABudget),
        (verdict is RuntimeEnforced) ==> (facts.exploration is NoRunWithinItsBounds || facts.exploration is StoppedOnABudget),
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
        // And a proof that does all it should is worth what it says.
        (facts.proof is Accepted && (facts.exploration is NoRunWithinItsBounds || facts.exploration is StoppedOnABudget)
            && (facts.kind is Safety || facts.assumes is OnlyWhatTheKernelDoes)) ==> (verdict is Proven),
        // A safety rule inside one actor, not shown false and unproven, is checked on every move instead, as every move
        // checks it anyway (S-VERIFY-06). So a search that stopped on a budget doesn't stop this verdict either.
        (facts.kind is Safety && facts.reach is OneActor
            && (facts.exploration is NoRunWithinItsBounds || facts.exploration is StoppedOnABudget))
            ==> (verdict is Proven || verdict is RuntimeEnforced),
@*/
{
    if matches!(facts.exploration, Exploration::FoundARun) {
        return Verdict::Rejected(RefusedAs::False);
    }
    let accepted = matches!(facts.proof, ProofOutcome::Accepted(_));
    let no_run_yet = matches!(
        facts.exploration,
        Exploration::NoRunWithinItsBounds | Exploration::StoppedOnABudget
    );
    let assumes_only_the_kernel = match facts.kind {
        RuleKind::Safety => true,
        RuleKind::Liveness => matches!(facts.assumes, Assumes::OnlyWhatTheKernelDoes),
    };
    if accepted && no_run_yet && assumes_only_the_kernel {
        return Verdict::Proven;
    }
    match (facts.kind, facts.reach) {
        (RuleKind::Safety, Reach::OneActor) if no_run_yet => Verdict::RuntimeEnforced,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunEnd {
    pub names_this_obligation: bool,
    pub no_scope_open: bool,
    pub ends_on_false: bool,
}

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
