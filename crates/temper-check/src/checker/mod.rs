//! The small proof checker, the only judge of a proof (S-VERIFY-03).
//!
//! A question states facts, and a proof shows they can't all hold, so whatever was negated into them is
//! proved. A solver's proof, translated by untrusted code, and an agent's proof are the same thing here:
//! text in the one proof language, worth nothing until `check` accepts it. A proof's lines are in the
//! comment under this one.
//!
//! A step's rule is a row of `table.rs`, or the step is refused. Its conclusion is what the rule computes,
//! and if the step states one too they must be the same term. A scope's steps can't be named after it
//! closes. A proof counts when it ends on `false` with no scope open, and it names the question it proves
//! by hash, so it can't be taken for another's or restate what it proves: the statement comes from the
//! question, and nothing in a proof can add a fact to it.
//!
//! An argument is a term, a `(list ...)` of terms, or `(hash <hex>)` naming a lemma: a question a proof
//! of which this checker has accepted in this run. A stored proof goes through `check` again when it is
//! loaded, and so becomes one of these.

// A proof's lines:
//
// (proves <the question's hash>)
// (let @t1 <term>)                     ; a name for a term, for this proof
// (assume @p1 <term>)                  ; must be one of the question's facts, as it stands
// (suppose @p2 <term>)                 ; opens a scope: the term holds until it closes
// (step @p3 <rule> (<premises>) (<arguments>) [<conclusion>])
// (discharge @p4 @p3)                  ; closes the scope: (=> supposed concluded)

mod apply;
mod arith;
pub mod basis;
pub use temper_ir::hash;
mod lean;
pub mod schema;
mod steps;
pub mod table;
pub mod text;
pub mod verdict;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use temper_ir::errors::LimitReached;
use temper_ir::limits::{Count, DepthLeft, RECURSION};
use temper_step::terms::{BOOL, Op, TermError, TermId, Terms};

use apply::{Context, apply_proved};
use hash::Hash;
use schema::apply_row;
use steps::Steps;
use table::{CheckerId, Computed, Form, row_named, this_checker};
use text::{Sexp, TermReader, read_question, read_sexps};
use verdict::ProofAccepted;

/*@ verus! { @*/

/// Why a proof was refused. These hold no text from what was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The text is not in the language.
    Malformed,
    /// A sort, an operator or a command the language does not have, or a name no declaration gave.
    Unsupported,
    /// A question tried to declare a word the language reserves.
    ReservedName,
    /// A term that can't exist.
    Term(TermError),
    /// The proof names another question.
    ObligationDiffers,
    /// An `assume` of what is not one of the question's facts.
    AssumptionNotInQuestion,
    /// A rule the table does not have.
    UnknownRule,
    /// A premise that names no step visible here.
    UnknownStep,
    /// One name given twice among what is visible.
    RepeatedName,
    /// Premises of the wrong number or shape for the rule.
    PremisesDoNotFit,
    /// Arguments of the wrong number or shape for the rule.
    ArgumentsDoNotFit,
    /// What the rule requires does not hold.
    SideConditionFails,
    /// The step states a conclusion the rule does not give.
    ConclusionDiffers,
    /// A lemma not accepted in this run, or not by this checker.
    LemmaNotHeld,
    /// A `discharge` with no scope open.
    NoScopeOpen,
    /// A number past what the checker's arithmetic holds.
    NumberTooLarge,
    /// The proof ended without reaching `false` at the top, or with a scope open.
    NoRefutation,
    /// A shape that a row's matching did not find. A rule says which of its parts this means.
    DoesNotMatch,
    /// Went past a limit, a depth limit included.
    Limit(LimitReached),
    /// The proof has more commands than its budget holds, so the rest were not run (B-04).
    StepsPastBudget,
}

impl From<TermError> for Why {
    fn from(error: TermError) -> Self {
        Self::Term(error)
    }
}

impl From<LimitReached> for Why {
    fn from(reached: LimitReached) -> Self {
        Self::Limit(reached)
    }
}

/*@
impl vstd::std_specs::convert::FromSpecImpl<TermError> for Why {
    open spec fn obeys_from_spec() -> bool { true }
    open spec fn from_spec(error: TermError) -> Why { Why::Term(error) }
}

impl vstd::std_specs::convert::FromSpecImpl<LimitReached> for Why {
    open spec fn obeys_from_spec() -> bool { true }
    open spec fn from_spec(reached: LimitReached) -> Why { Why::Limit(reached) }
}
@*/

/*@ } @*/

/// A refused proof: the command that failed, counted from the first, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub command: usize,
    pub why: Why,
}

/*@ data { @*/

/// What a rule's argument is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arg {
    Term(TermId),
    List(Vec<TermId>),
    /// A lemma's question, by the text of its hash.
    Named(String),
}

/*@ } @*/

/// A proof `check` accepted: the only way to hold the token `verdict` asks for. It names what it proves
/// and which checker said so.
#[derive(Debug, PartialEq, Eq)]
pub struct Acceptance {
    token: ProofAccepted,
    obligation: Hash,
    checker: CheckerId,
}

impl Acceptance {
    /// The hash of the question this proves.
    pub fn obligation(&self) -> Hash {
        self.obligation
    }

    /// The checker that accepted it.
    pub fn checker(&self) -> CheckerId {
        self.checker
    }

    /// The token a verdict asks for, if this is a proof of this obligation and by this checker. Any
    /// other proof is no proof of it, whatever the checker said of that one.
    pub fn token_for(self, obligation: Hash) -> Option<ProofAccepted> {
        (self.obligation == obligation && self.checker == this_checker()).then_some(self.token)
    }

    /// This acceptance as another checker would hold it, for a gate to show it then counts for nothing:
    /// no token and no lemma. It can only take an acceptance away, so it forges nothing.
    pub fn as_another_checkers(self) -> Acceptance {
        Acceptance {
            checker: CheckerId {
                version: "another checker",
                ..self.checker
            },
            ..self
        }
    }
}

/// A lemma a proof may cite: a question, with what the checker said of a proof of it.
pub struct Lemma<'a> {
    pub question: &'a str,
    pub accepted: &'a Acceptance,
}

/// One rule applied in a proof.
pub struct TracedStep {
    pub rule: &'static str,
    pub premises: Vec<TermId>,
    pub conclusion: TermId,
}

/// What a proof's run did, for a gate that re-judges its steps with no trust in this code: the rules it
/// applied, and the arena its terms are in.
#[derive(Default)]
pub struct Trace {
    pub terms: Terms,
    pub steps: Vec<TracedStep>,
    /// The proof's commands it ran, which is what B-04 counts as proof-checker steps.
    pub commands_run: u64,
}

/// Checks a proof of a question, in a fresh arena. This is the only judge.
pub fn check(question: &str, proof: &str, lemmas: &[Lemma<'_>]) -> Result<Acceptance, Refusal> {
    check_traced(question, proof, lemmas, &mut Trace::default())
}

/// `check`, also saying what it did. What is in `trace` when it refuses is what it had got to.
pub fn check_traced(
    question: &str,
    proof: &str,
    lemmas: &[Lemma<'_>],
    trace: &mut Trace,
) -> Result<Acceptance, Refusal> {
    check_within(question, proof, lemmas, trace, Count(u64::MAX))
}

/// `check_traced`, stopping before the command past `most_steps` (B-04). This runs in the caller's process
/// and starts nothing, and what it spent is `trace.commands_run`.
pub fn check_within(
    question: &str,
    proof: &str,
    lemmas: &[Lemma<'_>],
    trace: &mut Trace,
    most_steps: Count,
) -> Result<Acceptance, Refusal> {
    let at_start = |why: Why| Refusal { command: 0, why };
    let terms = &mut trace.terms;
    let read = read_question(terms, question).map_err(at_start)?;
    let commands = read_sexps(proof).map_err(at_start)?;
    let mut run = Run {
        judge: Judge::starting(terms, read.facts.iter().copied().collect()),
        names: BTreeMap::new(),
        lemma_facts: BTreeMap::new(),
        lemmas,
        steps: &mut trace.steps,
    };
    let [first, rest @ ..] = commands.as_slice() else {
        return Err(at_start(Why::NoRefutation));
    };
    let names_this_obligation = match first.list() {
        Some([Sexp::Word("proves"), Sexp::Word(hash)]) => *hash == read.obligation.hex(),
        _ => return Err(at_start(Why::Malformed)),
    };
    if !names_this_obligation {
        return Err(at_start(Why::ObligationDiffers));
    }
    for (index, command) in rest.iter().enumerate() {
        let command_number = index.saturating_add(1);
        if trace.commands_run >= most_steps.0 {
            return Err(Refusal {
                command: command_number,
                why: Why::StepsPastBudget,
            });
        }
        trace.commands_run = trace.commands_run.saturating_add(1);
        run.command(command).map_err(|why| Refusal {
            command: command_number,
            why,
        })?;
    }
    let token = run.judge.earned(names_this_obligation).ok_or(Refusal {
        command: commands.len(),
        why: Why::NoRefutation,
    })?;
    Ok(Acceptance {
        token,
        obligation: read.obligation,
        checker: this_checker(),
    })
}

/*@ verus! { @*/

/*@
use lean::*;
use steps::{Scope, names_are_ordered};
use temper_step::terms::*;
@*/

/// What a proof has shown so far, with what each command does to it. The rest of a run reads text and works out
/// what a rule concludes. What is here is what `checkCommand` in `Checker/Proof.lean` does with that, and
/// `Judge::mirrors` holds the two together.
struct Judge<'t, 'l> {
    terms: &'l mut Terms,
    facts: BTreeSet<TermId>,
    shown: Steps<'t>,
    /*@ state: Ghost<State>, @*/
    /*@ numbers: Ghost<Map<&'t str, nat>>, @*/
}

/*@
/// A list's first number with this number is what `lookup` finds.
proof fn lemma_lookup_in(lines: Seq<(nat, Tm)>, i: nat)
    requires
        lookup(lines, i) is Some,
    ensures
        exists|j: int| 0 <= j < lines.len() && #[trigger] lines[j].0 == i,
    decreases lines.len(),
{
    if lines[0].0 != i {
        lemma_lookup_in(lines.drop_first(), i);
        let j = choose|j: int| 0 <= j < lines.drop_first().len() && #[trigger] lines.drop_first()[j].0 == i;
        assert(lines[j + 1].0 == i);
    }
}

/// A list of visible steps is what `premisesOf` gives.
proof fn lemma_premises_of(s: State, numbers: Seq<nat>, ts: Seq<Tm>)
    requires
        numbers.len() == ts.len(),
        forall|i: int| 0 <= i < numbers.len() ==> visible(s, #[trigger] numbers[i]) == Some(ts[i]),
    ensures
        premises_of(s, numbers) == Some(ts),
    decreases numbers.len(),
{
    if numbers.len() > 0 {
        let (n, t) = (numbers.drop_first(), ts.drop_first());
        assert forall|i: int| 0 <= i < n.len() implies visible(s, #[trigger] n[i]) == Some(t[i]) by {
            assert(n[i] == numbers[i + 1]);
            assert(t[i] == ts[i + 1]);
        }
        lemma_premises_of(s, n, t);
        assert(visible(s, numbers[0]) == Some(ts[0]));
        assert(seq![ts[0]] + t =~= ts);
    }
}

/// `cong` asks only whether each variable is free in some open scope, so which order they are read in makes no
/// difference, and no other row asks.
proof fn lemma_lean_rule_reads_any_order(
    rule: Computed,
    sig: Sig,
    open: Seq<Tm>,
    frames: Seq<Tm>,
    lemmas: Map<String, Seq<Tm>>,
    ps: Seq<Tm>,
    given: Seq<Arg>,
    args: Seq<Tm>,
)
    requires
        frames =~= open.reverse(),
    ensures
        computed_conclude(rule, sig, open, lemmas, ps, given, args) == computed_conclude(rule, sig, frames, lemmas, ps, given, args),
{
    if rule is Cong && args.len() == 1 && args[0] is Quant {
        let vs = args[0]->Quant_1;
        assert((forall|i: int, j: int| 0 <= i < vs.len() && 0 <= j < open.len() ==> !has_free(#[trigger] vs[i], #[trigger] open[j]))
            == (forall|i: int, j: int| 0 <= i < vs.len() && 0 <= j < frames.len() ==> !has_free(#[trigger] vs[i], #[trigger] frames[j]))) by {
            assert forall|j: int| 0 <= j < frames.len() implies #[trigger] frames[j] == open[open.len() - 1 - j] by {}
            assert forall|j: int| 0 <= j < open.len() implies #[trigger] open[j] == frames[frames.len() - 1 - j] by {}
        }
    }
}

/// What a scope's lookup finds is on one of its lines.
proof fn lemma_frames_lookup_in(frames: Seq<Frame>, i: nat)
    requires
        frames_lookup(frames, i) is Some,
    ensures
        exists|k: int, j: int| 0 <= k < frames.len() && 0 <= j < frames[k].lines.len() && #[trigger] frames[k].lines[j].0 == i,
    decreases frames.len(),
{
    if lookup(frames[0].lines, i) is Some {
        lemma_lookup_in(frames[0].lines, i);
        let j = choose|j: int| 0 <= j < frames[0].lines.len() && #[trigger] frames[0].lines[j].0 == i;
        assert(frames[0].lines[j].0 == i);
    } else {
        lemma_frames_lookup_in(frames.drop_first(), i);
        let (k, j) = choose|k: int, j: int| 0 <= k < frames.drop_first().len() && 0 <= j < frames.drop_first()[k].lines.len()
            && #[trigger] frames.drop_first()[k].lines[j].0 == i;
        assert(frames[k + 1] == frames.drop_first()[k]);
        assert(frames[k + 1].lines[j].0 == i);
    }
}

/// Recording a conclusion changes what no other number names.
proof fn lemma_conclude_visible(s: State, c: Tm, i: nat)
    ensures
        i != s.next ==> visible(conclude(s, c), i) == visible(s, i),
        i == s.next && frames_lookup(s.frames, i) is None ==> visible(conclude(s, c), i) == Some(c),
{
    if s.frames.len() > 0 {
        let f = s.frames[0];
        let new_head = Frame { lines: seq![(s.next, c)] + f.lines, ..f };
        let after = seq![new_head] + s.frames.drop_first();
        assert(after[0] == new_head);
        assert(after.drop_first() =~= s.frames.drop_first());
        assert(new_head.lines[0] == (s.next, c));
        assert(new_head.lines.drop_first() =~= f.lines);
    } else {
        let after = seq![(s.next, c)] + s.top;
        assert(after[0] == (s.next, c));
        assert(after.drop_first() =~= s.top);
    }
}

/// Opening a scope whose one line is the next number changes what no other number names.
proof fn lemma_open_visible(s: State, f: Tm, i: nat)
    ensures
        i != s.next ==> visible(State { frames: seq![Frame { assumption: f, lines: seq![(s.next, f)] }] + s.frames, next: s.next + 1, ..s }, i)
            == visible(s, i),
        i == s.next ==> visible(State { frames: seq![Frame { assumption: f, lines: seq![(s.next, f)] }] + s.frames, next: s.next + 1, ..s }, i)
            == Some(f),
{
    let head = Frame { assumption: f, lines: seq![(s.next, f)] };
    let after = seq![head] + s.frames;
    assert(after[0] == head);
    assert(after.drop_first() =~= s.frames);
    assert(head.lines[0] == (s.next, f));
    assert(head.lines.drop_first() =~= Seq::<(nat, Tm)>::empty());
    assert(lookup(Seq::<(nat, Tm)>::empty(), i) is None);
    if i != s.next {
        assert(lookup(head.lines, i) == lookup(head.lines.drop_first(), i));
    }
}

/// A step of a scope that stays open stays visible when another scope closes.
proof fn lemma_kept_when_not_closed<'t>(before: Steps<'t>, after: Steps<'t>, closed: Scope<'t>, name: &'t str, at: int)
    requires
        before.visible@.contains_key(name),
        0 <= at < before.scopes@.len() - 1,
        closed == before.scopes@.last(),
        before.scopes@[at].names@.contains(name),
        !closed.names@.contains(name),
        forall|kept: &'t str| before.visible@.contains_key(kept) && !closed.names@.contains(kept)
            ==> #[trigger] after.visible@.contains_key(kept),
    ensures
        after.visible@.contains_key(name),
{
}

/// Closing the innermost scope changes what no line of it names.
proof fn lemma_close_visible(s: State, i: nat)
    requires
        s.frames.len() > 0,
        forall|j: int| 0 <= j < s.frames[0].lines.len() ==> #[trigger] s.frames[0].lines[j].0 != i,
    ensures
        visible(State { frames: s.frames.drop_first(), ..s }, i) == visible(s, i),
{
    if lookup(s.frames[0].lines, i) is Some {
        lemma_lookup_in(s.frames[0].lines, i);
    }
}

impl<'t, 'l> Judge<'t, 'l> {
    /// This id is the arena's.
    spec fn holds_term(&self, id: TermId) -> bool {
        self.terms.holds(id)
    }

    /// What this id stands for.
    spec fn tree_of(&self, id: TermId) -> Tm {
        self.terms.tm(id)
    }

    /// These ids are the arena's.
    spec fn holds_all(&self, ids: Seq<TermId>) -> bool {
        self.terms.all_held(ids)
    }

    /// The trees these ids stand for.
    spec fn trees_of(&self, ids: Seq<TermId>) -> Seq<Tm> {
        self.terms.tms(ids)
    }

    /// What is open here, as Lean's `opens` says it, innermost first. A rule asks only whether a variable is free in
    /// one of them, so their order makes no difference.
    proof fn lemma_opens_say(&self, open: Seq<TermId>)
        requires
            self.mirrors(),
            open.len() == self.shown.scopes@.len(),
            forall|at: int| 0 <= at < open.len() ==> open[at] == #[trigger] self.shown.scopes@[at].assumption,
        ensures
            opens(self.state@) =~= self.trees_of(open).reverse(),
    {
        assert forall|k: int| 0 <= k < self.state@.frames.len() implies opens(self.state@)[k] == self.trees_of(open).reverse()[k] by {
            assert(self.scope_of(k) == self.shown.scopes@[self.shown.scopes@.len() - 1 - k]);
            assert(self.terms.holds(self.scope_of(k).assumption));
        }
    }

    /// What these question's facts say.
    spec fn facts_said(&self) -> Set<Tm> {
        self.facts@.map(|id: TermId| self.terms.tm(id))
    }

    /// Which scope the `k`th of Lean's frames is: Lean keeps the innermost first, and a run the last.
    spec fn scope_of(&self, k: int) -> Scope<'t> {
        self.shown.scopes@[self.shown.scopes@.len() - 1 - k]
    }

    /// The arena growing changes nothing this says of what it already held.
    proof fn lemma_terms_grew(&self, before: Judge<'t, 'l>)
        requires
            before.mirrors(),
            self.terms.well(),
            before.terms.keeps(self.terms),
            self.facts == before.facts,
            self.shown == before.shown,
            self.state == before.state,
            self.numbers == before.numbers,
        ensures
            self.mirrors(),
            self.facts_said() == before.facts_said(),
    {
        let keeps = before.terms.keeps(self.terms);
        assert forall|k: int| 0 <= k < self.state@.frames.len() implies self.terms.holds(#[trigger] self.scope_of(k).assumption)
            && self.state@.frames[k].assumption == self.terms.tm(self.scope_of(k).assumption) by {
            assert(self.scope_of(k) == before.scope_of(k));
            assert(before.terms.holds(before.scope_of(k).assumption));
        }
        assert forall|k: int, j: int| #[trigger] self.has_line(k, j) implies self.line_is_a_step(k, j) by {
            assert(before.has_line(k, j));
            assert(before.line_is_a_step(k, j));
            let witness = choose|witness: &'t str| {
                &&& #[trigger] before.shown.visible@.contains_key(witness)
                &&& before.scope_of(k).names@.contains(witness)
                &&& before.numbers@[witness] == before.state@.frames[k].lines[j].0
            };
            assert(self.shown.visible@.contains_key(witness));
        }
        assert forall|name: &'t str| #[trigger] self.shown.visible@.contains_key(name) implies {
            &&& self.numbers@.contains_key(name)
            &&& self.numbers@[name] < self.state@.next
            &&& self.terms.holds(self.shown.visible@[name])
            &&& visible(self.state@, self.numbers@[name]) == Some(self.terms.tm(self.shown.visible@[name]))
        } by {
            assert(before.shown.visible@.contains_key(name));
            assert(before.terms.holds(before.shown.visible@[name]));
        }
        assert(self.facts_said() =~= before.facts_said()) by {
            assert forall|t: Tm| self.facts_said().contains(t) <==> before.facts_said().contains(t) by {
                if self.facts_said().contains(t) {
                    let id = choose|id: TermId| self.facts@.contains(id) && self.terms.tm(id) == t;
                    assert(before.terms.holds(id));
                    assert(before.facts@.contains(id) && before.terms.tm(id) == t);
                }
                if before.facts_said().contains(t) {
                    let id = choose|id: TermId| before.facts@.contains(id) && before.terms.tm(id) == t;
                    assert(before.terms.holds(id));
                    assert(self.facts@.contains(id) && self.terms.tm(id) == t);
                }
            }
        }
        assert(self.shown.last_at_top == before.shown.last_at_top);
        if self.shown.last_at_top is Some {
            assert(before.terms.holds(self.shown.last_at_top->0));
        }
    }

    /// The `k`th frame has this line.
    spec fn has_line(&self, k: int, j: int) -> bool {
        0 <= k < self.state@.frames.len() && 0 <= j < self.state@.frames[k].lines.len()
    }

    /// Some step of the `k`th frame's scope is this line of it.
    spec fn line_is_a_step(&self, k: int, j: int) -> bool {
        exists|name: &'t str| {
            &&& #[trigger] self.shown.visible@.contains_key(name)
            &&& self.scope_of(k).names@.contains(name)
            &&& self.numbers@[name] == self.state@.frames[k].lines[j].0
        }
    }

    /// A run's steps say what Lean's state says.
    spec fn mirrors(&self) -> bool {
        let state = self.state@;
        let numbers = self.numbers@;
        let shown = self.shown;
        &&& self.terms.well()
        &&& names_are_ordered()
        &&& forall|id: TermId| #[trigger] self.facts@.contains(id) ==> self.terms.holds(id)
        // Each scope is its frame.
        &&& state.frames.len() == shown.scopes@.len()
        &&& forall|k: int| 0 <= k < state.frames.len() ==> self.terms.holds(#[trigger] self.scope_of(k).assumption)
            && state.frames[k].assumption == self.terms.tm(self.scope_of(k).assumption)
        // The last conclusion at the top is Lean's.
        &&& match shown.last_at_top {
            Some(last) => self.terms.holds(last) && state.last_at_top == Some(self.terms.tm(last)),
            None => state.last_at_top is None,
        }
        // Each step visible is a line Lean can see, under a number of its own.
        &&& forall|name: &'t str| #[trigger] shown.visible@.contains_key(name) ==> {
            &&& numbers.contains_key(name)
            &&& numbers[name] < state.next
            &&& self.terms.holds(shown.visible@[name])
            &&& visible(state, numbers[name]) == Some(self.terms.tm(shown.visible@[name]))
        }
        &&& forall|a: &'t str, b: &'t str| #[trigger] shown.visible@.contains_key(a) && #[trigger] shown.visible@.contains_key(b)
            && numbers[a] == numbers[b] ==> a == b
        // Each line of a scope is a step of it.
        &&& forall|k: int, j: int| #[trigger] self.has_line(k, j) ==> self.line_is_a_step(k, j)
        // Each step of a scope is visible, and of that scope alone.
        &&& forall|at: int, name: &'t str| 0 <= at < shown.scopes@.len() && #[trigger] shown.scopes@[at].names@.contains(name)
            ==> shown.visible@.contains_key(name)
        &&& forall|a: int, b: int, name: &'t str| 0 <= a < b < shown.scopes@.len()
            && #[trigger] shown.scopes@[a].names@.contains(name) ==> !#[trigger] shown.scopes@[b].names@.contains(name)
        // Numbers given are behind the next one.
        &&& forall|j: int| 0 <= j < state.top.len() ==> #[trigger] state.top[j].0 < state.next
    }
}
@*/

impl<'t, 'l> Judge<'t, 'l> {
    /// A proof at its start, over a question's facts.
    fn starting(terms: &'l mut Terms, facts: BTreeSet<TermId>) -> Self /*@ named fresh @*/
    /*@
        requires
            old(terms).well(),
            names_are_ordered(),
            forall|id: TermId| #[trigger] facts@.contains(id) ==> old(terms).holds(id),
        ensures
            fresh.mirrors(),
            fresh.state@ == state_start(),
    @*/ {
        /*@ let ghost state = state_start(); let ghost numbers = Map::<&'t str, nat>::empty(); @*/
        let shown = Steps::new();
        Judge {
            terms,
            facts,
            shown,
            /*@ state: Ghost(state), @*/
            /*@ numbers: Ghost(numbers), @*/
        }
    }

    /// Records a step's conclusion under its name, in the innermost scope open.
    fn conclude(&mut self, name: &'t str, concluded: TermId) -> Result<(), Why> /*@ named done @*/
    /*@
        requires
            old(self).mirrors(),
            old(self).terms.holds(concluded),
        ensures
            done is Ok ==> final(self).mirrors()
                && old(self).terms.keeps(final(self).terms)
                && final(self).state@ == conclude(old(self).state@, old(self).terms.tm(concluded))
                && final(self).numbers@ == old(self).numbers@.insert(name, old(self).state@.next),
            done is Ok <==> !old(self).shown.visible@.contains_key(name),
            old(self).terms == final(self).terms,
            final(self).facts == old(self).facts,
    @*/ {
        /*@ let ghost before = *self; @*/
        if !self.shown.conclude(name, concluded) {
            return Err(Why::RepeatedName);
        }
        /*@
        proof {
            let next = before.state@.next;
            let c = before.terms.tm(concluded);
            let state = conclude(before.state@, c);
            let numbers = before.numbers@.insert(name, next);
            self.state = Ghost(state);
            self.numbers = Ghost(numbers);
            assert(state.frames.len() == self.shown.scopes@.len());
            let n = self.shown.scopes@.len() as int;
            if n > 0 {
                assert forall|k: int| 0 <= k < n implies #[trigger] self.scope_of(k).assumption == before.scope_of(k).assumption by {
                    if k > 0 {
                        assert(self.shown.scopes@[n - 1 - k] == self.shown.scopes@.drop_last()[n - 1 - k]);
                        assert(before.shown.scopes@[n - 1 - k] == before.shown.scopes@.drop_last()[n - 1 - k]);
                    }
                }
                assert forall|k: int| 1 <= k < state.frames.len() implies state.frames[k] == #[trigger] before.state@.frames[k] by {
                    assert(state.frames[k] == before.state@.frames.drop_first()[k - 1]);
                }
                assert forall|at: int| 0 <= at < n - 1 implies #[trigger] self.shown.scopes@[at] == before.shown.scopes@[at] by {
                    assert(self.shown.scopes@[at] == self.shown.scopes@.drop_last()[at]);
                    assert(before.shown.scopes@[at] == before.shown.scopes@.drop_last()[at]);
                }
                assert(state.frames[0].assumption == before.state@.frames[0].assumption);
            }
            assert forall|other: &'t str| #[trigger] self.shown.visible@.contains_key(other)
                implies visible(state, numbers[other]) == Some(self.terms.tm(self.shown.visible@[other])) by {
                if other == name {
                    assert(self.shown.visible@[other] == concluded);
                    if frames_lookup(before.state@.frames, next) is Some {
                        lemma_frames_lookup_in(before.state@.frames, next);
                        let (k, j) = choose|k: int, j: int| 0 <= k < before.state@.frames.len() && 0 <= j < before.state@.frames[k].lines.len()
                            && #[trigger] before.state@.frames[k].lines[j].0 == next;
                        assert(before.has_line(k, j));
                        assert(before.line_is_a_step(k, j));
                        let witness = choose|witness: &'t str| {
                            &&& #[trigger] before.shown.visible@.contains_key(witness)
                            &&& before.scope_of(k).names@.contains(witness)
                            &&& before.numbers@[witness] == before.state@.frames[k].lines[j].0
                        };
                        assert(before.shown.visible@.contains_key(witness));
                    }
                    lemma_conclude_visible(before.state@, c, next);
                } else {
                    assert(before.shown.visible@.contains_key(other));
                    lemma_conclude_visible(before.state@, c, numbers[other]);
                }
            }
            assert forall|k: int, j: int| #[trigger] self.has_line(k, j) implies self.line_is_a_step(k, j) by {
                if k == 0 && j == 0 {
                    assert(self.shown.visible@.contains_key(name));
                    assert(self.scope_of(0).names@ == before.scope_of(0).names@.push(name));
                    assert(self.scope_of(0).names@[before.scope_of(0).names@.len() as int] == name);
                    assert(self.scope_of(k).names@.contains(name));
                    assert(numbers[name] == state.frames[k].lines[j].0);
                } else {
                    let (k0, j0) = if k == 0 { (0, j - 1) } else { (k, j) };
                    if k == 0 {
                        assert(state.frames[0].lines[j] == before.state@.frames[0].lines[j - 1]);
                        assert(before.scope_of(0).names@ =~= self.scope_of(0).names@.drop_last());
                    } else {
                        assert(state.frames[k] == before.state@.frames[k]);
                    }
                    assert(before.has_line(k0, j0));
                    assert(before.line_is_a_step(k0, j0));
                    let other = choose|other: &'t str| {
                        &&& #[trigger] before.shown.visible@.contains_key(other)
                        &&& before.scope_of(k0).names@.contains(other)
                        &&& before.numbers@[other] == before.state@.frames[k0].lines[j0].0
                    };
                    assert(other != name);
                    assert(self.shown.visible@.contains_key(other));
                    assert(numbers[other] == state.frames[k].lines[j].0);
                    if k == 0 {
                        let p = choose|p: int| 0 <= p < before.scope_of(0).names@.len() && before.scope_of(0).names@[p] == other;
                        assert(self.scope_of(0).names@[p] == other);
                    } else {
                        assert(self.scope_of(k) == before.scope_of(k)) by {
                            assert(self.shown.scopes@[n - 1 - k] == self.shown.scopes@.drop_last()[n - 1 - k]);
                            assert(before.shown.scopes@[n - 1 - k] == before.shown.scopes@.drop_last()[n - 1 - k]);
                        }
                    }
                    assert(self.scope_of(k).names@.contains(other));
                }
            }
            assert forall|at: int, other: &'t str| 0 <= at < self.shown.scopes@.len() && #[trigger] self.shown.scopes@[at].names@.contains(other)
                implies self.shown.visible@.contains_key(other) by {
                if at == n - 1 {
                    assert(self.shown.scopes@.last().names@ == before.shown.scopes@.last().names@.push(name));
                    if other != name {
                        let p = choose|p: int| 0 <= p < self.shown.scopes@.last().names@.len() && self.shown.scopes@.last().names@[p] == other;
                        assert(before.shown.scopes@.last().names@[p] == other);
                        assert(before.shown.scopes@[at].names@.contains(other));
                    }
                } else {
                    assert(before.shown.scopes@[at] == self.shown.scopes@[at]);
                }
            }
            assert forall|a: int, b: int, other: &'t str| 0 <= a < b < self.shown.scopes@.len()
                && #[trigger] self.shown.scopes@[a].names@.contains(other)
                implies !#[trigger] self.shown.scopes@[b].names@.contains(other) by {
                assert(before.shown.scopes@[a] == self.shown.scopes@[a]);
                assert(before.shown.scopes@[a].names@.contains(other));
                assert(before.shown.visible@.contains_key(other));
                if b == n - 1 {
                    assert(self.shown.scopes@.last().names@ == before.shown.scopes@.last().names@.push(name));
                    if self.shown.scopes@[b].names@.contains(other) {
                        let p = choose|p: int| 0 <= p < self.shown.scopes@[b].names@.len() && self.shown.scopes@[b].names@[p] == other;
                        if p < before.shown.scopes@[b].names@.len() {
                            assert(before.shown.scopes@[b].names@[p] == other);
                            assert(before.shown.scopes@[b].names@.contains(other));
                        } else {
                            assert(other == name);
                        }
                    }
                } else {
                    assert(before.shown.scopes@[b] == self.shown.scopes@[b]);
                }
            }
            assert forall|j: int| 0 <= j < state.top.len() implies #[trigger] state.top[j].0 < state.next by {
                if n == 0 && j > 0 {
                    assert(state.top[j] == before.state@.top[j - 1]);
                }
            }
        }
        @*/
        Ok(())
    }

    /// What this visible step concluded.
    fn premise(&self, name: &'t str) -> Result<TermId, Why> /*@ named found @*/
    /*@
        requires
            self.mirrors(),
        ensures
            found matches Ok(concluded) ==> self.holds_term(concluded)
                && self.numbers@.contains_key(name)
                && visible(self.state@, self.numbers@[name]) == Some(self.tree_of(concluded)),
    @*/ {
        match self.shown.visible(name) {
            Some(concluded) => Ok(concluded),
            None => Err(Why::UnknownStep),
        }
    }

    /// `assume`: only what is one of the question's facts.
    fn take_fact(&mut self, name: &'t str, fact: TermId) -> Result<(), Why> /*@ named done @*/
    /*@
        requires
            old(self).mirrors(),
            old(self).terms.holds(fact),
        ensures
            done is Ok ==> final(self).mirrors()
                && check_command(old(self).terms.sig(), old(self).facts_said(), old(self).state@,
                    Command::Assume(old(self).terms.tm(fact))) == Some(final(self).state@),
    @*/ {
        /*@ proof { term_ids_are_ordered(); } @*/
        if !self.facts.contains(&fact) {
            return Err(Why::AssumptionNotInQuestion);
        }
        /*@
        proof {
            assert(self.facts_said().contains(self.terms.tm(fact))) by {
                assert(self.facts@.contains(fact));
            }
        }
        @*/
        self.conclude(name, fact)
    }

    /// `suppose`: opens a scope, and the supposed term is its first step.
    fn suppose(&mut self, name: &'t str, supposed: TermId) -> Result<(), Why> /*@ named done @*/
    /*@
        requires
            old(self).mirrors(),
            old(self).terms.holds(supposed),
        ensures
            done is Ok ==> final(self).mirrors()
                && check_command(old(self).terms.sig(), old(self).facts_said(), old(self).state@,
                    Command::Suppose(old(self).terms.tm(supposed))) == Some(final(self).state@),
    @*/ {
        /*@ let ghost before = *self; @*/
        if self.terms.sort_of(supposed)? != BOOL {
            return Err(Why::Term(TermError::IllSorted));
        }
        self.shown.open(supposed);
        if !self.shown.conclude(name, supposed) {
            return Err(Why::RepeatedName);
        }
        /*@
        proof {
            let next = before.state@.next;
            let c = before.terms.tm(supposed);
            let head = Frame { assumption: c, lines: seq![(next, c)] };
            let state = State { frames: seq![head] + before.state@.frames, next: next + 1, ..before.state@ };
            let numbers = before.numbers@.insert(name, next);
            self.state = Ghost(state);
            self.numbers = Ghost(numbers);
            let n = self.shown.scopes@.len() as int;
            assert(n == before.shown.scopes@.len() + 1);
            assert(self.shown.scopes@.drop_last() == before.shown.scopes@);
            assert forall|at: int| 0 <= at < n - 1 implies #[trigger] self.shown.scopes@[at] == before.shown.scopes@[at] by {
                assert(self.shown.scopes@[at] == self.shown.scopes@.drop_last()[at]);
            }
            assert(self.scope_of(0).assumption == supposed);
            assert(self.scope_of(0).names@ =~= seq![name]);
            assert forall|k: int| 0 <= k < state.frames.len() implies self.terms.holds(#[trigger] self.scope_of(k).assumption)
                && state.frames[k].assumption == self.terms.tm(self.scope_of(k).assumption) by {
                if k > 0 {
                    assert(self.scope_of(k) == before.scope_of(k - 1));
                    assert(state.frames[k] == before.state@.frames[k - 1]);
                    assert(before.terms.holds(before.scope_of(k - 1).assumption));
                }
            }
            assert forall|other: &'t str| #[trigger] self.shown.visible@.contains_key(other)
                implies visible(state, numbers[other]) == Some(self.terms.tm(self.shown.visible@[other])) by {
                if other == name {
                    assert(self.shown.visible@[other] == supposed);
                    lemma_open_visible(before.state@, c, next);
                } else {
                    assert(before.shown.visible@.contains_key(other));
                    lemma_open_visible(before.state@, c, numbers[other]);
                }
            }
            assert forall|k: int, j: int| #[trigger] self.has_line(k, j) implies self.line_is_a_step(k, j) by {
                if k == 0 {
                    assert(j == 0);
                    assert(self.shown.visible@.contains_key(name));
                    assert(self.scope_of(0).names@.contains(name)) by {
                        assert(self.scope_of(0).names@[0] == name);
                    }
                    assert(numbers[name] == state.frames[k].lines[j].0);
                } else {
                    assert(state.frames[k] == before.state@.frames[k - 1]);
                    assert(before.has_line(k - 1, j));
                    assert(before.line_is_a_step(k - 1, j));
                    let other = choose|other: &'t str| {
                        &&& #[trigger] before.shown.visible@.contains_key(other)
                        &&& before.scope_of(k - 1).names@.contains(other)
                        &&& before.numbers@[other] == before.state@.frames[k - 1].lines[j].0
                    };
                    assert(self.shown.visible@.contains_key(other));
                    assert(other != name);
                    assert(self.scope_of(k) == before.scope_of(k - 1));
                    assert(numbers[other] == state.frames[k].lines[j].0);
                }
            }
            assert forall|at: int, other: &'t str| 0 <= at < self.shown.scopes@.len() && #[trigger] self.shown.scopes@[at].names@.contains(other)
                implies self.shown.visible@.contains_key(other) by {
                if at == n - 1 {
                    assert(self.shown.scopes@[at].names@ =~= seq![name]);
                } else {
                    assert(before.shown.scopes@[at] == self.shown.scopes@[at]);
                }
            }
            assert forall|a: int, b: int, other: &'t str| 0 <= a < b < self.shown.scopes@.len()
                && #[trigger] self.shown.scopes@[a].names@.contains(other)
                implies !#[trigger] self.shown.scopes@[b].names@.contains(other) by {
                assert(before.shown.scopes@[a] == self.shown.scopes@[a]);
                if b == n - 1 {
                    assert(self.shown.scopes@[b].names@ =~= seq![name]);
                    if self.shown.scopes@[b].names@.contains(other) {
                        assert(other == name);
                        assert(before.shown.scopes@[a].names@.contains(other));
                        assert(before.shown.visible@.contains_key(name));
                    }
                } else {
                    assert(before.shown.scopes@[b] == self.shown.scopes@[b]);
                }
            }
        }
        @*/
        Ok(())
    }

    /// `discharge`: closes the innermost scope. What it held is gone, and what it showed is now conditional.
    fn discharge(&mut self, name: &'t str, premise: &'t str) -> Result<(), Why> /*@ named done @*/
    /*@
        requires
            old(self).mirrors(),
        ensures
            done is Ok ==> final(self).mirrors()
                && check_command(old(self).terms.sig(), old(self).facts_said(), old(self).state@,
                    Command::Discharge(old(self).numbers@[premise])) == Some(final(self).state@),
    @*/ {
        /*@ let ghost before = *self; @*/
        let concluded = self.premise(premise)?;
        let assumption = match self.shown.close() {
            Some(assumption) => assumption,
            None => return Err(Why::NoScopeOpen),
        };
        /*@
        proof {
            let n = before.shown.scopes@.len() as int;
            let state = State { frames: before.state@.frames.drop_first(), ..before.state@ };
            let closed = before.shown.scopes@[n - 1];
            assert(closed == before.scope_of(0));
            assert(self.shown.scopes@ =~= before.shown.scopes@.drop_last());
            assert forall|at: int| 0 <= at < n - 1 implies #[trigger] self.shown.scopes@[at] == before.shown.scopes@[at] by {
                assert(self.shown.scopes@[at] == before.shown.scopes@.drop_last()[at]);
            }
            self.state = Ghost(state);
            assert forall|k: int| 0 <= k < state.frames.len() implies #[trigger] self.scope_of(k) == before.scope_of(k + 1) by {
                assert(self.shown.scopes@[n - 2 - k] == before.shown.scopes@[n - 2 - k]);
            }
            assert forall|k: int| 0 <= k < state.frames.len() implies self.terms.holds(#[trigger] self.scope_of(k).assumption)
                && state.frames[k].assumption == self.terms.tm(self.scope_of(k).assumption) by {
                assert(self.scope_of(k) == before.scope_of(k + 1));
                assert(state.frames[k] == before.state@.frames[k + 1]);
            }
            assert forall|other: &'t str| #[trigger] self.shown.visible@.contains_key(other)
                implies visible(state, self.numbers@[other]) == Some(self.terms.tm(self.shown.visible@[other])) by {
                assert(before.shown.visible@.contains_key(other));
                assert(self.shown.visible@[other] == before.shown.visible@[other]);
                let i = before.numbers@[other];
                assert forall|j: int| 0 <= j < before.state@.frames[0].lines.len() implies #[trigger] before.state@.frames[0].lines[j].0 != i by {
                    assert(before.has_line(0, j));
                    assert(before.line_is_a_step(0, j));
                    let witness = choose|witness: &'t str| {
                        &&& #[trigger] before.shown.visible@.contains_key(witness)
                        &&& before.scope_of(0).names@.contains(witness)
                        &&& before.numbers@[witness] == before.state@.frames[0].lines[j].0
                    };
                    if before.state@.frames[0].lines[j].0 == i {
                        assert(witness == other);
                        assert(closed.names@.contains(other));
                        assert(!self.shown.visible@.contains_key(other));
                    }
                }
                lemma_close_visible(before.state@, i);
            }
            assert forall|k: int, j: int| #[trigger] self.has_line(k, j) implies self.line_is_a_step(k, j) by {
                assert(state.frames[k] == before.state@.frames[k + 1]);
                assert(before.has_line(k + 1, j));
                assert(before.line_is_a_step(k + 1, j));
                let witness = choose|witness: &'t str| {
                    &&& #[trigger] before.shown.visible@.contains_key(witness)
                    &&& before.scope_of(k + 1).names@.contains(witness)
                    &&& before.numbers@[witness] == before.state@.frames[k + 1].lines[j].0
                };
                assert(self.scope_of(k) == before.scope_of(k + 1));
                assert(self.shown.visible@.contains_key(witness)) by {
                    assert(before.shown.scopes@[n - 2 - k].names@.contains(witness));
                    assert(!closed.names@.contains(witness)) by {
                        assert(!before.shown.scopes@[n - 1].names@.contains(witness));
                    }
                    lemma_kept_when_not_closed(before.shown, self.shown, closed, witness, n - 2 - k);
                }
            }
            assert forall|at: int, other: &'t str| 0 <= at < self.shown.scopes@.len() && #[trigger] self.shown.scopes@[at].names@.contains(other)
                implies self.shown.visible@.contains_key(other) by {
                assert(before.shown.scopes@[at] == self.shown.scopes@[at]);
                assert(before.shown.scopes@[at].names@.contains(other));
                assert(!closed.names@.contains(other)) by {
                    assert(!before.shown.scopes@[n - 1].names@.contains(other));
                }
                lemma_kept_when_not_closed(before.shown, self.shown, closed, other, at);
            }
            assert forall|a: int, b: int, other: &'t str| 0 <= a < b < self.shown.scopes@.len()
                && #[trigger] self.shown.scopes@[a].names@.contains(other)
                implies !#[trigger] self.shown.scopes@[b].names@.contains(other) by {
                assert(before.shown.scopes@[a] == self.shown.scopes@[a]);
                assert(before.shown.scopes@[b] == self.shown.scopes@[b]);
            }
        }
        @*/
        let parts = Terms::list_of(&[assumption, concluded]);
        /*@ let ghost after_close = *self; let ghost a0 = self.terms.tm(assumption); let ghost c0 = self.terms.tm(concluded); @*/
        let implication = self.terms.op(Op::Implies, parts)?;
        /*@
        proof {
            let terms_before = after_close.terms;
            assert(terms_before.tms(parts@) =~= seq![a0, c0]);
            assert(self.terms.tm(implication) == tm_implies(a0, c0));
            self.terms.lemma_held_sorted(implication);
            self.lemma_terms_grew(after_close);
        }
        @*/
        self.conclude(name, implication)
    }

    /// What each of these visible steps concluded.
    fn premises(&self, names: &[&'t str]) -> Result<Vec<TermId>, Why> /*@ named found @*/
    /*@
        requires
            self.mirrors(),
        ensures
            found matches Ok(concluded) ==> {
                &&& self.holds_all(concluded@)
                &&& forall|i: int| 0 <= i < names@.len() ==> self.numbers@.contains_key(#[trigger] names@[i])
                &&& premises_of(self.state@, names@.map_values(|name: &'t str| self.numbers@[name])) == Some(self.trees_of(concluded@))
            },
    @*/ {
        /*@
        let ghost numbers = names@.map_values(|name: &'t str| self.numbers@[name]);
        proof { assert(numbers.skip(0) =~= numbers); }
        @*/
        let mut concluded: Vec<TermId> = Vec::new();
        let mut at: usize = 0;
        while at < names.len()
        /*@
            invariant
                self.mirrors(),
                0 <= at <= names@.len(),
                numbers == names@.map_values(|name: &'t str| self.numbers@[name]),
                self.holds_all(concluded@),
                forall|i: int| 0 <= i < at ==> self.numbers@.contains_key(#[trigger] names@[i]),
                concluded@.len() == at,
                forall|i: int| 0 <= i < at ==> visible(self.state@, numbers[i]) == Some(self.tree_of(#[trigger] concluded@[i])),
            decreases names@.len() - at,
        @*/
        {
            /*@ let ghost was = concluded@; @*/
            let one = self.premise(names[at])?;
            concluded.push(one);
            at = at.saturating_add(1);
            /*@
            proof {
                assert forall|i: int| 0 <= i < concluded@.len() implies self.holds_term(#[trigger] concluded@[i]) by {
                    if i < was.len() {
                        assert(concluded@[i] == was[i]);
                    }
                }
                assert forall|i: int| 0 <= i < at implies visible(self.state@, numbers[i]) == Some(self.tree_of(#[trigger] concluded@[i])) by {
                    if i < was.len() {
                        assert(concluded@[i] == was[i]);
                    }
                }
            }
            @*/
        }
        /*@
        proof {
            lemma_premises_of(self.state@, numbers, self.trees_of(concluded@));
        }
        @*/
        Ok(concluded)
    }

    /// What this row, written by hand, concludes on what a step gives, if it is a formula.
    fn by_computed(
        &mut self,
        rule: Computed,
        given_premises: &[TermId],
        given_args: &[Arg],
        lemmas: &BTreeMap<String, Vec<TermId>>,
    ) -> Result<TermId, Why> /*@ named made @*/
    /*@
        requires
            old(self).mirrors(),
            old(self).holds_all(given_premises@),
            args_held(*old(self).terms, given_args@),
            vstd::std_specs::btree::key_obeys_cmp_spec::<String>(),
            forall|hash: String| #[trigger] lemmas@.contains_key(hash) ==> old(self).holds_all(lemmas@[hash]@),
        ensures
            made is Ok ==> final(self).mirrors(),
            made is Ok ==> old(self).terms.keeps(final(self).terms),
            made is Ok ==> final(self).shown == old(self).shown,
            made is Ok ==> final(self).state == old(self).state,
            made is Ok ==> final(self).numbers == old(self).numbers,
            made is Ok ==> final(self).facts == old(self).facts,
            made matches Ok(c) ==> {
                &&& final(self).holds_term(c)
                &&& sort_of(final(self).terms.sig(), final(self).tree_of(c)) == Some(BOOL)
                &&& computed_conclude(
                    rule,
                    old(self).terms.sig(),
                    opens(old(self).state@),
                    lemmas@.map_values(|facts: Vec<TermId>| old(self).trees_of(facts@)),
                    old(self).trees_of(given_premises@),
                    given_args@,
                    arg_trees(*old(self).terms, given_args@),
                ) == Some(final(self).tree_of(c))
            },
    @*/ {
        /*@ let ghost before = *self; @*/
        let open = self.shown.open_assumptions();
        /*@
        proof {
            assert forall|i: int| 0 <= i < open@.len() implies self.terms.holds(#[trigger] open@[i]) by {
                assert(open@[i] == self.shown.scopes@[i].assumption);
                let k = open@.len() - 1 - i;
                assert(self.scope_of(k) == self.shown.scopes@[i]);
                assert(self.terms.holds(self.scope_of(k).assumption));
            }
        }
        @*/
        let context = Context {
            open_assumptions: open.as_slice(),
            lemmas,
        };
        let concluded = apply_proved(self.terms, rule, given_premises, given_args, &context)?;
        /*@
        proof {
            self.lemma_terms_grew(before);
            before.lemma_opens_say(open@);
            lemma_lean_rule_reads_any_order(rule, before.terms.sig(), before.terms.tms(open@), opens(before.state@),
                lemmas@.map_values(|facts: Vec<TermId>| before.trees_of(facts@)), before.trees_of(given_premises@), given_args@, arg_trees(*before.terms, given_args@));
        }
        @*/
        // `reordering` and `chain_m_resolution` return their argument, of any sort. What is no formula
        // is no conclusion, as Lean's checker has it.
        if self.terms.sort_of(concluded)? != BOOL {
            return Err(Why::Term(TermError::IllSorted));
        }
        Ok(concluded)
    }

    /// What this row of data concludes on what a step gives, if it is a formula.
    fn by_row<'r>(
        &mut self,
        var_sexps: &[Sexp<'r>],
        premise_shapes: &[Sexp<'r>],
        arg_shapes: &[Sexp<'r>],
        conclusions: &[Sexp<'r>],
        given_premises: &[TermId],
        given_args: &[Arg],
    ) -> Result<TermId, Why> /*@ named made @*/
    /*@
        requires
            old(self).mirrors(),
            old(self).holds_all(given_premises@),
            args_held(*old(self).terms, given_args@),
        ensures
            made is Ok ==> final(self).mirrors(),
            made is Ok ==> old(self).terms.keeps(final(self).terms),
            made is Ok ==> final(self).shown == old(self).shown,
            made is Ok ==> final(self).state == old(self).state,
            made is Ok ==> final(self).numbers == old(self).numbers,
            made is Ok ==> final(self).facts == old(self).facts,
            made matches Ok(c) ==> {
                &&& final(self).holds_term(c)
                &&& sort_of(final(self).terms.sig(), final(self).tree_of(c)) == Some(BOOL)
                &&& lean::row_text_apply(
                    var_sexps@,
                    premise_shapes@,
                    arg_shapes@,
                    conclusions@,
                    old(self).terms.sig(),
                    old(self).trees_of(given_premises@),
                    arg_trees(*old(self).terms, given_args@),
                ) == Some(final(self).tree_of(c))
            },
    @*/ {
        /*@ let ghost before = *self; @*/
        let concluded = apply_row(
            self.terms,
            var_sexps,
            premise_shapes,
            arg_shapes,
            conclusions,
            given_premises,
            given_args,
        )?;
        /*@ proof { self.lemma_terms_grew(before); } @*/
        if self.terms.sort_of(concluded)? != BOOL {
            return Err(Why::Term(TermError::IllSorted));
        }
        Ok(concluded)
    }

    /// The token a proof earns, if it has ended as a proof must.
    fn earned(&self, names_this_obligation: bool) -> Option<ProofAccepted> /*@ named token @*/
    /*@
        requires
            self.mirrors(),
        ensures
            token is Some ==> names_this_obligation && ends_as_a_proof_must(self.state@),
    @*/ {
        /*@ proof { self.terms.lemma_truths(); } @*/
        self.shown.earned(names_this_obligation)
    }
}

/*@ } @*/

impl Judge<'_, '_> {
    /// What `arith_poly_norm` concludes, if it is a formula. Its proof doesn't stand yet, so this is outside what
    /// `checks/49-core-proofs` proves.
    fn by_normal_form(&mut self, given_args: &[Arg]) -> Result<TermId, Why> {
        let concluded = arith::arith_poly_norm(self.terms, given_args)?;
        if self.terms.sort_of(concluded)? != BOOL {
            return Err(Why::Term(TermError::IllSorted));
        }
        Ok(concluded)
    }
}

/// One proof being checked.
struct Run<'t, 'l> {
    judge: Judge<'t, 'l>,
    /// What `let` named.
    names: BTreeMap<String, TermId>,
    lemma_facts: BTreeMap<String, Vec<TermId>>,
    lemmas: &'l [Lemma<'l>],
    steps: &'l mut Vec<TracedStep>,
}

impl<'t> Run<'t, '_> {
    fn command(&mut self, command: &Sexp<'t>) -> Result<(), Why> {
        match command.list().ok_or(Why::Malformed)? {
            [Sexp::Word("let"), Sexp::Word(name), term] => {
                let term = self.term(term)?;
                if self.names.insert((*name).to_string(), term).is_some() {
                    return Err(Why::RepeatedName);
                }
                Ok(())
            }
            [Sexp::Word("assume"), Sexp::Word(name), fact] => {
                let fact = self.term(fact)?;
                self.judge.take_fact(name, fact)
            }
            [Sexp::Word("suppose"), Sexp::Word(name), supposed] => {
                let supposed = self.term(supposed)?;
                self.judge.suppose(name, supposed)
            }
            [
                Sexp::Word("step"),
                Sexp::Word(name),
                Sexp::Word(rule),
                Sexp::List(premises),
                Sexp::List(args),
            ] => {
                let concluded = self.rule_conclusion(rule, premises, args)?;
                self.judge.conclude(name, concluded)
            }
            [
                Sexp::Word("step"),
                Sexp::Word(name),
                Sexp::Word(rule),
                Sexp::List(premises),
                Sexp::List(args),
                stated,
            ] => {
                let concluded = self.rule_conclusion(rule, premises, args)?;
                if self.term(stated)? != concluded {
                    return Err(Why::ConclusionDiffers);
                }
                self.judge.conclude(name, concluded)
            }
            [Sexp::Word("discharge"), Sexp::Word(name), Sexp::Word(premise)] => self.judge.discharge(name, premise),
            _ => Err(Why::Malformed),
        }
    }

    fn term(&mut self, sexp: &Sexp<'_>) -> Result<TermId, Why> {
        let mut reader = TermReader {
            terms: self.judge.terms,
            lets: &self.names,
            in_question: false,
        };
        reader.read(sexp, &mut Vec::new(), DepthLeft::of(RECURSION))
    }

    fn rule_conclusion(&mut self, rule: &str, premises: &[Sexp<'t>], args: &[Sexp<'_>]) -> Result<TermId, Why> {
        let row = row_named(rule).ok_or(Why::UnknownRule)?;
        let mut names = Vec::new();
        for premise in premises {
            names.push(premise.word().ok_or(Why::Malformed)?);
        }
        let given_premises = self.judge.premises(&names)?;
        let mut given_args = Vec::new();
        for arg in args {
            given_args.push(self.argument(arg)?);
        }
        let concluded = match row.form {
            Form::Schema {
                vars,
                premises,
                args,
                conclusion,
            } => {
                let var_sexps = read_sexps(vars)?;
                let premise_shapes = read_sexps(premises)?;
                let arg_shapes = read_sexps(args)?;
                let conclusions = read_sexps(conclusion)?;
                self.judge.by_row(
                    &var_sexps,
                    &premise_shapes,
                    &arg_shapes,
                    &conclusions,
                    &given_premises,
                    &given_args,
                )?
            }
            Form::Computed {
                rule: Computed::ArithPolyNorm,
                ..
            } => self.judge.by_normal_form(&given_args)?,
            Form::Computed { rule, .. } => {
                self.judge
                    .by_computed(rule, &given_premises, &given_args, &self.lemma_facts)?
            }
        };
        self.steps.push(TracedStep {
            rule: row.name,
            premises: given_premises,
            conclusion: concluded,
        });
        Ok(concluded)
    }

    fn argument(&mut self, arg: &Sexp<'_>) -> Result<Arg, Why> {
        match arg.list() {
            Some([Sexp::Word("list"), items @ ..]) => {
                let mut read = Vec::new();
                for item in items {
                    read.push(self.term(item)?);
                }
                Ok(Arg::List(read))
            }
            Some([Sexp::Word("hash"), Sexp::Word(hash)]) => {
                self.hold_lemma(hash)?;
                Ok(Arg::Named((*hash).to_string()))
            }
            _ => Ok(Arg::Term(self.term(arg)?)),
        }
    }

    /// Reads a cited lemma's question into this arena. It counts only if this checker accepted a proof
    /// of exactly this question in this run, and a declaration it can't share with this question refuses
    /// it, so it can't be read as being about something else.
    fn hold_lemma(&mut self, hash: &str) -> Result<(), Why> {
        if self.lemma_facts.contains_key(hash) {
            return Ok(());
        }
        let lemma = self
            .lemmas
            .iter()
            .find(|lemma| lemma.accepted.obligation.hex() == hash)
            .ok_or(Why::LemmaNotHeld)?;
        let read = read_question(self.judge.terms, lemma.question).map_err(|_| Why::LemmaNotHeld)?;
        if read.obligation != lemma.accepted.obligation || lemma.accepted.checker != this_checker() {
            return Err(Why::LemmaNotHeld);
        }
        self.lemma_facts.insert(hash.to_string(), read.facts);
        Ok(())
    }
}
