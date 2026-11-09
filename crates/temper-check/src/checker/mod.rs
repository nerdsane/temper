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
mod coefficients;
mod grows;
mod judge;
mod ledger;
mod plain;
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
use temper_ir::limits::{Count, Levels, Limit, RECURSION};
use temper_step::terms::{TermError, TermId, Terms, id_at};

use hash::{Hash, sha256};
use judge::Judge;
use table::{CheckerId, Form, RULES, Row, row_among, this_checker};
use text::{BySlicing, Cut, Sexp, read_proof_term, read_question_by, read_sexps_by};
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

/*@ verus! { @*/

/// A refused proof: the command that failed, counted from the first, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub command: usize,
    pub why: Why,
}

/*@ } @*/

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

/*@ data { @*/

/// A proof `check` accepted: the only way to hold the token `verdict` asks for. It names what it proves
/// and which checker said so.
#[derive(Debug, PartialEq, Eq)]
pub struct Acceptance {
    token: ProofAccepted,
    obligation: Hash,
    checker: CheckerId,
}

/// A lemma a proof may cite: a question, with what the checker said of a proof of it.
pub struct Lemma<'a> {
    pub question: &'a str,
    pub accepted: &'a Acceptance,
}

/*@ } @*/

impl Acceptance {
    /// The hash of the question this proves.
    pub fn obligation(&self) -> Hash {
        self.obligation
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

/*@ verus! { @*/

/// One rule applied in a proof.
pub struct TracedStep {
    pub rule: &'static str,
    pub premises: Vec<TermId>,
    pub conclusion: TermId,
}

/*@ } @*/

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
    check_by(ThisChecker::worked_out(), question, proof, lemmas, trace, most_steps)
}

/// Which checker this is, worked out once, for whoever checks many proofs: `this_checker` hashes the whole table, which
/// costs more than checking a small proof does. Only this file can make one, so it is always the truth.
#[derive(Clone, Copy)]
pub struct ThisChecker(CheckerId);

impl ThisChecker {
    pub fn worked_out() -> Self {
        Self(this_checker())
    }

    /// Which checker that is.
    pub fn id(&self) -> CheckerId {
        self.0
    }
}

/// `check_within`, as a checker that knows which it is.
pub fn check_by(
    checker: ThisChecker,
    question: &str,
    proof: &str,
    lemmas: &[Lemma<'_>],
    trace: &mut Trace,
    most_steps: Count,
) -> Result<Acceptance, Refusal> {
    let hashing = BySha256 { checker: checker.0 };
    let outside = GivenLemmas {
        lemmas,
        hashing: &hashing,
    };
    let Trace {
        terms,
        steps,
        commands_run,
    } = trace;
    let world = World {
        cut: &BySlicing,
        outside: &outside,
        rows: &RULES,
        top: RECURSION,
    };
    let earned = run_proof(world, terms, steps, commands_run, question, proof, most_steps)?;
    // This is the hex of the hash `run_proof` asked for. Hex that reads as no hash can't come of it, and if it ever
    // did, what it would cost is this proof.
    let Some(obligation) = Hash::of_hex(earned.named_by.as_str()) else {
        return Err(Refusal {
            command: 0,
            why: Why::ObligationDiffers,
        });
    };
    Ok(Acceptance {
        token: earned.token,
        obligation,
        checker: checker.0,
    })
}

/// What the proof of `GivenLemmas` doesn't read: SHA-256 and which checker this is.
struct BySha256 {
    checker: CheckerId,
}

impl Hashing for BySha256 {
    fn hash(&self, text: &str) -> Hash {
        sha256(text.as_bytes())
    }

    fn hex(&self, hash: &Hash) -> String {
        hash.hex()
    }

    fn checker(&self) -> CheckerId {
        self.checker
    }
}

/*@ use grows::*; @*/
/*@ use lean::*; @*/
/*@ use ledger::*; @*/
/*@ use plain::*; @*/
/*@ use steps::names_are_ordered; @*/
/*@ use temper_step::terms::*; @*/
/*@ use text::{Read, a_list_reads_as_its_items, a_word_reads_as_itself, all_at, are_the_facts_of, is_a_question, lets_are_held, reading_is_ordered, says, shapes_hold_each}; @*/
/*@ use vstd::string::*; @*/

/*@ verus! { @*/

/// What a run asks of what is outside the proof it is checking: a text's hash, and what a stored lemma is. Whatever
/// these answer, what `run_proof` promises holds: an answer can only say which question a lemma is and whether it counts.
trait Outside {
    /*@
    /// The hash in hex that names a question read as this.
    spec fn named_by(&self, canonical: Seq<char>) -> Seq<char>;

    /// A proof of the question this hash names, read as this, counts as proved.
    spec fn counts(&self, hash: Seq<char>, canonical: Seq<char>) -> bool;
    @*/

    /// The hash of a question as it was read, in hex.
    fn obligation(&self, canonical: &str) -> String /*@ named hash @*/
    /*@ ensures hash@ == self.named_by(canonical@), @*/;
    /// The text of the question this hash names.
    fn question_named(&self, hash: &str) -> Option<&str>;
    /// Whether a proof of a question with this hash was accepted by this checker, the question being read as this.
    fn accepted(&self, hash: &str, canonical: &str) -> bool /*@ named counted @*/
    /*@ ensures counted ==> self.counts(hash@, canonical@), @*/;
}

/// What Verus can't read of a stored lemma: what a text's hash is, how it is written and which checker this is. The
/// proof takes each to be a function of what it reads, and nothing else of it, as `docs/TRUSTED-BASE.md` says.
trait Hashing {
    /*@
    closed spec fn hash_of(&self, text: Seq<char>) -> Hash {
        vstd::pervasive::arbitrary()
    }

    closed spec fn hex_of(&self, hash: Hash) -> Seq<char> {
        vstd::pervasive::arbitrary()
    }

    closed spec fn this_checker(&self) -> CheckerId {
        vstd::pervasive::arbitrary()
    }
    @*/

    fn hash(&self, text: &str) -> Hash /*@ named made @*/
    /*@ ensures made == self.hash_of(text@), @*/;
    fn hex(&self, hash: &Hash) -> String /*@ named made @*/
    /*@ ensures made@ == self.hex_of(*hash), @*/;
    fn checker(&self) -> CheckerId /*@ named made @*/
    /*@ ensures made == self.this_checker(), @*/;
}

/// A run's lemmas, as the stored proofs a caller gives it. `Acceptance` can be made nowhere else.
struct GivenLemmas<'l, 'a, H> {
    lemmas: &'l [Lemma<'a>],
    hashing: &'l H,
}

/*@
/// Two hashes are the same bytes.
spec fn same_hash(one: Hash, two: Hash) -> bool {
    one.0@ == two.0@
}

/// This lemma is named by this hash, its question read as this has the hash it says was accepted, and this checker is
/// the one that accepted it: S-VERIFY-03's stored proof, held under the same obligation hash and checker.
spec fn lemma_counts<H: Hashing>(hashing: &H, lemma: Lemma<'_>, hash: Seq<char>, canonical: Seq<char>) -> bool {
    &&& hashing.hex_of(lemma.accepted.obligation) == hash
    &&& same_hash(hashing.hash_of(canonical), lemma.accepted.obligation)
    &&& lemma.accepted.checker.version@ == hashing.this_checker().version@
    &&& same_hash(lemma.accepted.checker.table, hashing.this_checker().table)
}
@*/

fn hashes_agree(one: &Hash, two: &Hash) -> bool /*@ named same @*/
/*@ ensures same == same_hash(*one, *two), @*/
{
    let (first, second) = (one.0.as_slice(), two.0.as_slice());
    let same = first == second;
    /*@
    proof {
        if same {
            assert(first@ =~= second@);
        }
        assert(first@ == one.0@);
        assert(second@ == two.0@);
    }
    @*/
    same
}

fn is_this_checker<H: Hashing>(hashing: &H, checker: &CheckerId) -> bool /*@ named same @*/
/*@
    ensures
        same == (checker.version@ == hashing.this_checker().version@
            && same_hash(checker.table, hashing.this_checker().table)),
@*/
{
    let this = hashing.checker();
    checker.version == this.version && hashes_agree(&checker.table, &this.table)
}

impl<'a, H: Hashing> GivenLemmas<'_, 'a, H> {
    /// The first lemma this hash names.
    fn lemma_named(&self, hash: &str) -> Option<&Lemma<'a>> /*@ named found @*/
    /*@
        ensures
            found matches Some(lemma) ==> self.lemmas@.contains(*lemma) && self.hashing.hex_of(lemma.accepted.obligation) == hash@,
    @*/ {
        let mut at: usize = 0;
        while at < self.lemmas.len()
        /*@ decreases self.lemmas@.len() - at, @*/
        {
            let lemma = self.lemmas.get(at)?;
            /*@ proof { assert(self.lemmas@[at as int] == *lemma); } @*/
            if self.hashing.hex(&lemma.accepted.obligation).as_str() == hash {
                return Some(lemma);
            }
            at = at.saturating_add(1);
        }
        None
    }
}

impl<H: Hashing> Outside for GivenLemmas<'_, '_, H> {
    /*@
    closed spec fn named_by(&self, canonical: Seq<char>) -> Seq<char> {
        self.hashing.hex_of(self.hashing.hash_of(canonical))
    }

    closed spec fn counts(&self, hash: Seq<char>, canonical: Seq<char>) -> bool {
        exists|lemma: Lemma<'_>| self.lemmas@.contains(lemma) && lemma_counts(self.hashing, lemma, hash, canonical)
    }
    @*/

    fn obligation(&self, canonical: &str) -> String {
        self.hashing.hex(&self.hashing.hash(canonical))
    }

    fn question_named(&self, hash: &str) -> Option<&str> {
        match self.lemma_named(hash) {
            Some(lemma) => Some(lemma.question),
            None => None,
        }
    }

    fn accepted(&self, hash: &str, canonical: &str) -> bool {
        let Some(lemma) = self.lemma_named(hash) else {
            return false;
        };
        hashes_agree(&self.hashing.hash(canonical), &lemma.accepted.obligation)
            && is_this_checker(self.hashing, &lemma.accepted.checker)
    }
}

/// What a run works with that isn't the text it reads: how to cut words, what is outside, the table, and how deep to read.
struct World<'l, C, O> {
    cut: &'l C,
    outside: &'l O,
    rows: &'l [Row],
    top: Limit<Levels>,
}

/// What a run earned: the token, and what it proved.
struct Earned {
    token: ProofAccepted,
    // The question as it was read, which its hash is of.
    /*@ canonical: Ghost<Seq<char>>, @*/
    /*@ ledger: Ghost<Ledger>, @*/
    // The question's facts, in the arena as it stood when it had read them.
    /*@ facts: Ghost<Seq<TermId>>, @*/
    /*@ read_into: Ghost<Terms>, @*/
    // The hash the world gave for the question as it was read, which the proof's first line must name.
    /*@ hash: Ghost<String>, @*/
    /// That hash, for what the run gives back.
    named_by: String,
    // The arena the run ended with, whose signature Lean's `accepts` is held to, and what it knew of lemmas.
    /*@ ended_in: Ghost<Terms>, @*/
    /*@ known: Ghost<Map<String, Seq<Tm>>>, @*/
}

/// One proof being checked.
struct Run<'t, 'l, C, O> {
    judge: Judge<'t, 'l>,
    /// What `let` named.
    names: BTreeMap<String, TermId>,
    lemma_facts: BTreeMap<String, Vec<TermId>>,
    steps: &'l mut Vec<TracedStep>,
    rows: &'l [Row],
    cut: &'l C,
    outside: &'l O,
    top: Limit<Levels>,
    /*@ ledger: Ghost<Ledger>, @*/
    /*@ last: Ghost<Command<'static>>, @*/
    /*@ started: Ghost<Terms>, @*/
}

/*@
/// The world said a proof of the question each of these hashes names counts, however that question was read.
spec fn lemmas_count<O: Outside>(outside: &O, told: Set<String>) -> bool {
    forall|hash: String| #[trigger] told.contains(hash) ==> exists|canonical: Seq<char>| outside.counts(hash@, canonical)
}

/// This is the line a proof starts with, and it names this hash.
spec fn proves_this(read: Read, hash: Seq<char>) -> bool {
    &&& read is List
    &&& read->List_0.len() == 2
    &&& says(read->List_0[0], "proves"@)
    &&& says(read->List_0[1], hash)
}

/// Each argument of a step is something Lean's `argumentExists` takes.
proof fn lemma_args_exist(terms: Terms, given: Seq<Arg>)
    requires
        terms.well(),
        args_held(terms, given),
    ensures
        forall|i: int| 0 <= i < given.len() ==> argument_exists(terms.sig(), #[trigger] arg_trees(terms, given)[i]),
{
    assert forall|i: int| 0 <= i < given.len() implies argument_exists(terms.sig(), #[trigger] arg_trees(terms, given)[i]) by {
        let t = arg_trees(terms, given)[i];
        assert(t == arg_tree(terms, given[i]));
        match given[i] {
            Arg::Term(id) => {
                assert(terms.holds(id));
                terms.lemma_held_sorted(id);
            }
            Arg::List(ids) => {
                assert(terms.all_held(ids@));
                assert forall|k: int| 0 <= k < terms.tms(ids@).len() implies sort_of(terms.sig(), #[trigger] terms.tms(ids@)[k]) is Some by {
                    assert(terms.holds(ids@[k]));
                    terms.lemma_held_sorted(ids@[k]);
                }
            }
            Arg::Named(_) => {}
        }
    }
}

/// What an arena held, one that grew from it holds.
proof fn lemma_args_stay(before: Terms, after: Terms, given: Seq<Arg>)
    requires
        args_held(before, given),
        after.keeps_terms_of(&before),
    ensures
        args_held(after, given),
{
    assert forall|i: int| 0 <= i < given.len() implies match #[trigger] given[i] {
        Arg::Term(t) => after.holds(t),
        Arg::List(ids) => after.all_held(ids@),
        Arg::Named(_) => true,
    } by {
        match given[i] {
            Arg::Term(t) => {
                assert(before.holds(t));
            }
            Arg::List(ids) => {
                assert(before.all_held(ids@));
                assert forall|k: int| 0 <= k < ids@.len() implies after.holds(#[trigger] ids@[k]) by {
                    assert(before.holds(ids@[k]));
                }
            }
            Arg::Named(_) => {}
        }
    }
}

/// These ids are held, in an arena that grew from one that held them.
proof fn lemma_ids_stay(before: Terms, after: Terms, ids: Seq<TermId>)
    requires
        before.all_held(ids),
        after.keeps_terms_of(&before),
    ensures
        after.all_held(ids),
        after.tms(ids) == before.tms(ids),
{
    assert forall|i: int| 0 <= i < ids.len() implies after.holds(#[trigger] ids[i]) by {
        assert(before.holds(ids[i]));
    }
    assert forall|i: int| 0 <= i < ids.len() implies #[trigger] after.tms(ids)[i] == before.tms(ids)[i] by {
        assert(before.holds(ids[i]));
    }
    assert(after.tms(ids) =~= before.tms(ids));
}

/// What the lemmas a run holds say, in this arena.
spec fn known_in(terms: Terms, lemmas: Map<String, Vec<TermId>>) -> Map<String, Seq<Tm>> {
    lemmas.map_values(|facts: Vec<TermId>| terms.tms(facts@))
}

/// Each lemma a run holds is this arena's.
spec fn lemmas_held(terms: Terms, lemmas: Map<String, Vec<TermId>>) -> bool {
    forall|hash: String| #[trigger] lemmas.contains_key(hash) ==> terms.all_held(lemmas[hash]@)
}

proof fn lemma_lemmas_stay(before: Terms, after: Terms, lemmas: Map<String, Vec<TermId>>)
    requires
        lemmas_held(before, lemmas),
        after.keeps_terms_of(&before),
    ensures
        lemmas_held(after, lemmas),
{
    assert forall|hash: String| #[trigger] lemmas.contains_key(hash) implies after.all_held(lemmas[hash]@) by {
        lemma_ids_stay(before, after, lemmas[hash]@);
    }
}

impl<'t, 'l, C, O: Outside> Run<'t, 'l, C, O> {
    /// What this arena declares.
    spec fn sig(&self) -> Sig {
        self.judge.terms.sig()
    }

    /// What these lemmas say in this arena.
    spec fn known(&self) -> Map<String, Seq<Tm>> {
        known_in(*self.judge.terms, self.lemma_facts@)
    }

    /// A run says what Lean's says on the commands it has run.
    spec fn ran_well(&self) -> bool {
        &&& self.judge.mirrors()
        &&& self.judge.terms.ready()
        &&& reading_is_ordered()
        &&& lemmas_held(*self.judge.terms, self.lemma_facts@)
        &&& lets_are_held(self.names@, self.judge.terms)
        &&& self.lemma_facts@.dom().subset_of(self.ledger@.told)
        &&& lemmas_count(self.outside, self.ledger@.told)
        &&& self.ledger@.said == self.judge.facts_said()
        &&& self.started@.ready()
        &&& self.judge.terms.extends(&self.started@)
        &&& ledger_holds(self.ledger@, self.judge.terms.sig(), self.known(), self.rows@, self.top.levels(), self.judge.state@)
    }

    /// The arena read more, or a rule made terms in it, and nothing else changed. So all that has run still checks.
    proof fn lemma_arena_grew(&self, before: Self)
        requires
            before.ran_well(),
            self.judge.terms.ready(),
            self.judge.terms.extends(before.judge.terms),
            self.judge.terms.keeps_terms_of(before.judge.terms),
            self.judge.facts == before.judge.facts,
            self.judge.shown == before.judge.shown,
            self.judge.state == before.judge.state,
            self.judge.numbers == before.judge.numbers,
            self.lemma_facts == before.lemma_facts,
            self.names == before.names,
            self.rows == before.rows,
            self.outside == before.outside,
            self.top == before.top,
            self.ledger == before.ledger,
            self.started == before.started,
        ensures
            self.ran_well(),
            sig_grows(before.sig(), self.sig()),
            self.known() == before.known(),
    {
        self.judge.terms.ready_holds();
        before.judge.terms.ready_holds();
        self.judge.lemma_terms_grew(before.judge);
        lemma_lemmas_stay(*before.judge.terms, *self.judge.terms, self.lemma_facts@);
        assert forall|key: String| #[trigger] self.names@.contains_key(key) implies self.judge.terms.holds(self.names@[key]) by {
            assert(before.judge.terms.holds(self.names@[key]));
        }
        self.judge.terms.sig_grew_from(before.judge.terms);
        self.judge.terms.extends_on(before.judge.terms, &self.started@);
        let (lemmas, was, now) = (self.lemma_facts@, *before.judge.terms, *self.judge.terms);
        assert(self.known() =~= before.known()) by {
            assert forall|hash: String| #[trigger] lemmas.contains_key(hash) implies self.known()[hash] == before.known()[hash] by {
                lemma_ids_stay(was, now, lemmas[hash]@);
            }
        }
        lemma_ledger_grows(self.ledger@, self.ledger@.told, was.sig(), now.sig(), self.known(), self.known(), self.rows@, self.top.levels(), self.judge.state@);
        assert(Ledger { told: self.ledger@.told, ..self.ledger@ } == self.ledger@);
    }

    /// It ran on, over the table it was running over.
    spec fn ran_on(&self, before: Self) -> bool {
        &&& self.ran_well()
        &&& self.rows == before.rows
        &&& self.outside == before.outside
        &&& self.top == before.top
        &&& self.ledger@.said == before.ledger@.said
        &&& self.started == before.started
    }

    /// Nothing changed that a command answers to, and the arena has grown from what it was.
    spec fn grew_from(&self, before: Self) -> bool {
        &&& self.judge.facts == before.judge.facts
        &&& self.judge.shown == before.judge.shown
        &&& self.judge.state == before.judge.state
        &&& self.judge.numbers == before.judge.numbers
        &&& self.rows == before.rows
        &&& self.outside == before.outside
        &&& self.top == before.top
        &&& self.ledger@.said == before.ledger@.said
        &&& self.ledger@.commands == before.ledger@.commands
        &&& before.ledger@.told.subset_of(self.ledger@.told)
        &&& self.judge.terms.keeps_terms_of(before.judge.terms)
        &&& self.started == before.started
    }
}
@*/

impl<'t, 'l, C: Cut, O: Outside> Run<'t, 'l, C, O> {
    /// Reads one term of a proof, which this arena holds.
    fn term(&mut self, sexp: &Sexp<'t>) -> Result<TermId, Why> /*@ named read @*/
    /*@
        requires
            old(self).ran_well(),
        ensures
            read matches Ok(id) ==> {
                &&& final(self).ran_well()
                &&& final(self).grew_from(*old(self))
                &&& final(self).judge.holds_term(id)
                &&& final(self).ledger == old(self).ledger
                &&& final(self).lemma_facts == old(self).lemma_facts
                &&& final(self).last == old(self).last
                &&& sig_grows(old(self).judge.terms.sig(), final(self).judge.terms.sig())
                &&& final(self).known() == old(self).known()
            },
    @*/ {
        /*@ let ghost before = *self; @*/
        let depth = self.judge.terms.depth();
        let read = read_proof_term(self.judge.terms, &self.names, sexp, depth)?;
        /*@ proof { self.judge.terms.ready_holds(); self.judge.terms.a_read_extends(before.judge.terms); self.lemma_arena_grew(before); } @*/
        Ok(read)
    }

    /// Reads a cited lemma's question into this arena. It counts only if the world says a proof of exactly this
    /// question was accepted, and a declaration it can't share with this question refuses it, so it can't be read as
    /// being about something else.
    fn hold_lemma(&mut self, hash: &str) -> Result<(), Why> /*@ named done @*/
    /*@
        requires
            old(self).ran_well(),
        ensures
            done is Ok ==> final(self).ran_well() && final(self).grew_from(*old(self)),
    @*/ {
        /*@ let ghost before = *self; @*/
        let key = hash.to_string();
        if self.lemma_facts.contains_key(&key) {
            /*@ proof { assert(self.ledger@.told.subset_of(self.ledger@.told)); } @*/
            return Ok(());
        }
        let Some(question) = self.outside.question_named(hash) else {
            return Err(Why::LemmaNotHeld);
        };
        let read = read_question_by(self.cut, self.top, self.judge.terms, question);
        let Ok(read) = read else {
            return Err(Why::LemmaNotHeld);
        };
        if !self.outside.accepted(hash, read.canonical.as_str()) {
            return Err(Why::LemmaNotHeld);
        }
        /*@
        proof {
            self.judge.terms.ready_holds();
            self.lemma_arena_grew(before);
            assert forall|at: int| 0 <= at < read.facts@.len() implies self.judge.terms.holds(#[trigger] read.facts@[at]) by {
                assert(self.judge.terms.is_a_formula(read.facts@[at]));
            }
        }
        let ghost grown = *self;
        let ghost sig = self.judge.terms.sig();
        @*/
        self.lemma_facts.insert(key, read.facts);
        /*@
        proof {
            let told = self.ledger@.told.insert(key);
            assert(lemmas_count(self.outside, told)) by {
                assert(key@ == hash@);
                assert(self.outside.counts(key@, read.canonical@));
                assert forall|named: String| #[trigger] told.contains(named)
                    implies exists|canonical: Seq<char>| self.outside.counts(named@, canonical) by {
                    if named != key {
                        assert(grown.ledger@.told.contains(named));
                    }
                }
            }
            self.judge.terms.extends_itself();
            self.judge.terms.sig_grew_from(self.judge.terms);
            assert forall|hash: String| #[trigger] grown.known().contains_key(hash)
                implies self.known().contains_key(hash) && self.known()[hash] == grown.known()[hash] by {
                assert(hash != key);
            }
            lemma_ledger_grows(self.ledger@, told, sig, sig, grown.known(), self.known(), self.rows@, self.top.levels(), self.judge.state@);
            self.ledger = Ghost(Ledger { told, ..self.ledger@ });
            assert forall|other: String| #[trigger] self.lemma_facts@.contains_key(other) implies self.judge.terms.all_held(self.lemma_facts@[other]@) by {
                if other != key {
                    assert(grown.lemma_facts@.contains_key(other));
                }
            }
            assert(self.lemma_facts@.dom().subset_of(self.ledger@.told)) by {
                assert forall|other: String| self.lemma_facts@.contains_key(other) implies self.ledger@.told.contains(other) by {
                    if other != key {
                        assert(grown.lemma_facts@.dom().contains(other));
                    }
                }
            }
        }
        @*/
        Ok(())
    }

    /// One term as a step's argument.
    fn term_argument(&mut self, arg: &Sexp<'t>) -> Result<Arg, Why> /*@ named read @*/
    /*@
        requires
            old(self).ran_well(),
        ensures
            read matches Ok(given) ==> final(self).ran_well() && final(self).grew_from(*old(self))
                && args_held(*final(self).judge.terms, seq![given]),
    @*/ {
        let term = self.term(arg)?;
        /*@ proof { assert(seq![Arg::Term(term)][0] == Arg::Term(term)); } @*/
        Ok(Arg::Term(term))
    }

    /// What a step's argument is, in this arena.
    fn argument(&mut self, arg: &Sexp<'t>) -> Result<Arg, Why> /*@ named read @*/
    /*@
        requires
            old(self).ran_well(),
        ensures
            read matches Ok(given) ==> final(self).ran_well() && final(self).grew_from(*old(self))
                && args_held(*final(self).judge.terms, seq![given]),
    @*/ {
        let Some(items) = arg.list() else {
            return self.term_argument(arg);
        };
        let head = head_word(items).unwrap_or("");
        if head == "list" {
            /*@ let ghost before = *self; @*/
            let mut read: Vec<TermId> = Vec::new();
            let mut at: usize = 1;
            /*@ proof { assert(self.judge.terms.all_held(read@)); assert(before.ledger@.told.subset_of(self.ledger@.told)); } @*/
            while at < items.len()
            /*@
                invariant
                    self.ran_well(),
                    self.grew_from(before),
                    self.ledger == before.ledger,
                    self.lemma_facts == before.lemma_facts,
                    self.judge.terms.all_held(read@),
                    1 <= at,
                decreases items@.len() - at,
            @*/
            {
                /*@ let ghost was = *self; let ghost held = read@; @*/
                let Some(item) = items.get(at) else {
                    return Err(Why::Malformed);
                };
                let term = self.term(item)?;
                read.push(term);
                at = at.saturating_add(1);
                /*@
                proof {
                    lemma_ids_stay(*was.judge.terms, *self.judge.terms, held);
                    assert forall|i: int| 0 <= i < read@.len() implies self.judge.terms.holds(#[trigger] read@[i]) by {
                        if i < held.len() {
                            assert(read@[i] == held[i]);
                        }
                    }
                }
                @*/
            }
            /*@ proof { assert(seq![Arg::List(read)][0] == Arg::List(read)); } @*/
            Ok(Arg::List(read))
        } else if head == "hash" {
            let [_, Sexp::Word(hash)] = items else {
                return self.term_argument(arg);
            };
            self.hold_lemma(hash)?;
            let named = (*hash).to_string();
            /*@ proof { assert(seq![Arg::Named(named)][0] == Arg::Named(named)); } @*/
            Ok(Arg::Named(named))
        } else {
            self.term_argument(arg)
        }
    }

    /// A step's arguments, in this arena.
    fn arguments(&mut self, args: &[Sexp<'t>]) -> Result<Vec<Arg>, Why> /*@ named read @*/
    /*@
        requires
            old(self).ran_well(),
        ensures
            read matches Ok(given) ==> final(self).ran_well() && final(self).grew_from(*old(self))
                && args_held(*final(self).judge.terms, given@),
    @*/ {
        /*@ let ghost before = *self; @*/
        let mut given: Vec<Arg> = Vec::new();
        let mut next: usize = 0;
        /*@ proof { assert(before.ledger@.told.subset_of(self.ledger@.told)); } @*/
        while next < args.len()
        /*@
            invariant
                self.ran_well(),
                self.grew_from(before),
                args_held(*self.judge.terms, given@),
                0 <= next <= args@.len(),
            decreases args@.len() - next,
        @*/
        {
            /*@ let ghost was = *self; let ghost held = given@; @*/
            let Some(item) = args.get(next) else {
                return Err(Why::Malformed);
            };
            let arg = self.argument(item)?;
            given.push(arg);
            next = next.saturating_add(1);
            /*@
            proof {
                lemma_args_stay(*was.judge.terms, *self.judge.terms, held);
                assert(seq![arg][0] == arg);
                assert forall|i: int| 0 <= i < given@.len() implies match #[trigger] given@[i] {
                    Arg::Term(t) => self.judge.terms.holds(t),
                    Arg::List(ids) => self.judge.terms.all_held(ids@),
                    Arg::Named(_) => true,
                } by {
                    if i < held.len() {
                        assert(given@[i] == held[i]);
                    }
                }
            }
            @*/
        }
        Ok(given)
    }

    /// What a step concludes, by the row of that name, of the premises and arguments it gives.
    fn rule_conclusion(&mut self, rule: &str, premises: &[Sexp<'t>], args: &[Sexp<'t>]) -> Result<TermId, Why> /*@ named made @*/
    /*@
        requires
            old(self).ran_well(),
        ensures
            made matches Ok(c) ==> {
                &&& final(self).ran_well()
                &&& final(self).grew_from(*old(self))
                &&& final(self).judge.holds_term(c)
                &&& step_gives(final(self).last@, final(self).judge.terms.sig(), final(self).known(), final(self).judge.state@, final(self).judge.tree_of(c))
                &&& rule_of_table(final(self).last@, final(self).rows@, final(self).top.levels())
            },
    @*/ {
        /*@ let ghost at_start = *self; @*/
        let Some(row) = row_among(self.rows, rule) else {
            return Err(Why::UnknownRule);
        };
        let names = premise_names(premises)?;
        let given_premises = self.judge.premises(names.as_slice())?;
        /*@
        let ghost numbers = names@.map_values(|name: &'t str| self.judge.numbers@[name]);
        let ghost premise_trees = self.judge.trees_of(given_premises@);
        @*/
        let given_args = self.arguments(args)?;
        /*@
        let ghost before = *self;
        let ghost known = self.known();
        let ghost arg_terms = arg_trees(*self.judge.terms, given_args@);
        proof {
            self.judge.terms.ready_holds();
            lemma_ids_stay(*at_start.judge.terms, *self.judge.terms, given_premises@);
            lemma_args_exist(*self.judge.terms, given_args@);
        }
        @*/
        let concluded = match row.form {
            Form::Schema {
                vars,
                premises,
                args,
                conclusion,
            } => {
                let var_sexps = read_sexps_by(self.cut, self.top, vars)?;
                let premise_shapes = read_sexps_by(self.cut, self.top, premises)?;
                let arg_shapes = read_sexps_by(self.cut, self.top, args)?;
                let conclusions = read_sexps_by(self.cut, self.top, conclusion)?;
                let concluded = self.judge.by_row(
                    var_sexps.as_slice(),
                    premise_shapes.as_slice(),
                    arg_shapes.as_slice(),
                    conclusions.as_slice(),
                    given_premises.as_slice(),
                    given_args.as_slice(),
                )?;
                /*@
                proof {
                    let text = row_of(var_sexps@, premise_shapes@, arg_shapes@, conclusions@)->0;
                    self.last = Ghost(Command::Step { rule: Rule::Row(text), premises: numbers, given: given_args@, args: arg_terms, stated: None });
                    assert(row_says(*row, Rule::Row(text), self.top.levels()));
                }
                @*/
                concluded
            }
            Form::Computed { rule, .. } => {
                let concluded = self.judge.by_computed(
                    rule,
                    given_premises.as_slice(),
                    given_args.as_slice(),
                    &self.lemma_facts,
                )?;
                /*@
                proof {
                    self.last = Ghost(Command::Step { rule: Rule::Computed(rule), premises: numbers, given: given_args@, args: arg_terms, stated: None });
                    assert(row_says(*row, Rule::Computed(rule), self.top.levels()));
                    assert(known =~= self.lemma_facts@.map_values(|facts: Vec<TermId>| before.judge.trees_of(facts@)));
                }
                @*/
                concluded
            }
        };
        /*@
        proof {
            self.judge.lemma_well();
            self.judge.terms.kept_stays_ready(before.judge.terms);
            self.judge.terms.a_read_extends(before.judge.terms);
            self.lemma_arena_grew(before);
            let at_row = choose|at_row: int| 0 <= at_row < self.rows@.len() && self.rows@[at_row] == *row;
            assert(row_says(self.rows@[at_row], self.last@->rule, self.top.levels()));
        }
        @*/
        self.steps.push(TracedStep {
            rule: row.name,
            premises: given_premises,
            conclusion: concluded,
        });
        Ok(concluded)
    }

    /// Adds what a step did to what has run, and concludes it.
    fn conclude_step(
        &mut self,
        name: &'t str,
        /*@ Ghost(stated): Ghost<Option<Tm>>, @*/ concluded: TermId,
    ) -> Result<(), Why> /*@ named done @*/
    /*@
        requires
            old(self).ran_well(),
            old(self).judge.holds_term(concluded),
            step_gives(old(self).last@, old(self).judge.terms.sig(), old(self).known(), old(self).judge.state@, old(self).judge.tree_of(concluded)),
            stated is None || stated == Some(old(self).judge.tree_of(concluded)),
            rule_of_table(old(self).last@, old(self).rows@, old(self).top.levels()),
        ensures
            done is Ok ==> final(self).ran_on(*old(self)),
    @*/ {
        /*@ let ghost before = *self; @*/
        let done = self.judge.conclude(name, concluded);
        /*@
        proof {
            if done is Ok {
                let c = before.judge.tree_of(concluded);
                let one = stating(before.last@, stated);
                lemma_step_checks(before.last@, before.judge.terms.sig(), before.known(), before.ledger@.said, before.judge.state@, c, stated);
                lemma_ledger_one_more(before.ledger@, before.judge.terms.sig(), before.known(), self.rows@, self.top.levels(), before.judge.state@, one, self.judge.state@);
                self.ledger = Ghost(Ledger { commands: before.ledger@.commands.push(one), ..before.ledger@ });
            }
        }
        @*/
        done
    }

    /// `assume`, added to what has run.
    fn fact_command(&mut self, name: &'t str, fact: TermId) -> Result<(), Why> /*@ named done @*/
    /*@
        requires
            old(self).ran_well(),
            old(self).judge.holds_term(fact),
        ensures
            done is Ok ==> final(self).ran_on(*old(self)),
    @*/ {
        /*@ let ghost before = *self; @*/
        let done = self.judge.take_fact(name, fact);
        /*@
        proof {
            if done is Ok {
                let one = Command::Assume(before.judge.tree_of(fact));
                lemma_ledger_one_more(before.ledger@, before.judge.terms.sig(), before.known(), self.rows@, self.top.levels(), before.judge.state@, one, self.judge.state@);
                self.ledger = Ghost(Ledger { commands: before.ledger@.commands.push(one), ..before.ledger@ });
            }
        }
        @*/
        done
    }

    /// `suppose`, added to what has run.
    fn suppose_command(&mut self, name: &'t str, supposed: TermId) -> Result<(), Why> /*@ named done @*/
    /*@
        requires
            old(self).ran_well(),
            old(self).judge.holds_term(supposed),
        ensures
            done is Ok ==> final(self).ran_on(*old(self)),
    @*/ {
        /*@ let ghost before = *self; @*/
        let done = self.judge.suppose(name, supposed);
        /*@
        proof {
            if done is Ok {
                let one = Command::Suppose(before.judge.tree_of(supposed));
                lemma_ledger_one_more(before.ledger@, before.judge.terms.sig(), before.known(), self.rows@, self.top.levels(), before.judge.state@, one, self.judge.state@);
                self.ledger = Ghost(Ledger { commands: before.ledger@.commands.push(one), ..before.ledger@ });
            }
        }
        @*/
        done
    }

    /// `discharge`, added to what has run. Making the implication makes a term, and declares nothing.
    fn discharge_command(&mut self, name: &'t str, premise: &'t str) -> Result<(), Why> /*@ named done @*/
    /*@
        requires
            old(self).ran_well(),
        ensures
            done is Ok ==> final(self).ran_on(*old(self)),
    @*/ {
        /*@ let ghost before = *self; @*/
        let done = self.judge.discharge(name, premise);
        /*@
        proof {
            if done is Ok {
                self.judge.lemma_well();
                self.judge.terms.kept_stays_ready(before.judge.terms);
                self.judge.terms.a_read_extends(before.judge.terms);
                self.judge.terms.extends_on(before.judge.terms, &self.started@);
                lemma_lemmas_stay(*before.judge.terms, *self.judge.terms, self.lemma_facts@);
                assert forall|key: String| #[trigger] self.names@.contains_key(key) implies self.judge.terms.holds(self.names@[key]) by {
                    assert(before.judge.terms.holds(self.names@[key]));
                }
                let (lemmas, was, now) = (self.lemma_facts@, *before.judge.terms, *self.judge.terms);
                assert(self.known() =~= before.known()) by {
                    assert forall|hash: String| #[trigger] lemmas.contains_key(hash) implies self.known()[hash] == before.known()[hash] by {
                        lemma_ids_stay(was, now, lemmas[hash]@);
                    }
                }
                let one = Command::Discharge(before.judge.numbers@[premise]);
                lemma_ledger_one_more(before.ledger@, before.judge.terms.sig(), before.known(), self.rows@, self.top.levels(), before.judge.state@, one, self.judge.state@);
                self.ledger = Ghost(Ledger { commands: before.ledger@.commands.push(one), ..before.ledger@ });
            }
        }
        @*/
        done
    }

    /// A command that is a word, a name and one more thing.
    fn three_words(&mut self, head: &str, name: &'t str, third: &Sexp<'t>) -> Result<(), Why> /*@ named done @*/
    /*@
        requires
            old(self).ran_well(),
        ensures
            done is Ok ==> final(self).ran_on(*old(self)),
    @*/ {
        if head == "let" {
            let term = self.term(third)?;
            let key = name.to_string();
            /*@ let ghost names = self.names@; @*/
            if self.names.insert(key, term).is_some() {
                return Err(Why::RepeatedName);
            }
            /*@
            proof {
                assert forall|other: String| #[trigger] self.names@.contains_key(other) implies self.judge.terms.holds(self.names@[other]) by {
                    if other != key {
                        assert(names.contains_key(other));
                    }
                }
            }
            @*/
            Ok(())
        } else if head == "assume" {
            let fact = self.term(third)?;
            self.fact_command(name, fact)
        } else if head == "suppose" {
            let supposed = self.term(third)?;
            self.suppose_command(name, supposed)
        } else if head == "discharge" {
            let Sexp::Word(premise) = third else {
                return Err(Why::Malformed);
            };
            self.discharge_command(name, premise)
        } else {
            Err(Why::Malformed)
        }
    }

    /// A step that states nothing.
    fn step(&mut self, name: &'t str, rule: &str, premises: &[Sexp<'t>], args: &[Sexp<'t>]) -> Result<(), Why> /*@ named done @*/
    /*@
        requires
            old(self).ran_well(),
        ensures
            done is Ok ==> final(self).ran_on(*old(self)),
    @*/ {
        let concluded = self.rule_conclusion(rule, premises, args)?;
        self.conclude_step(name, /*@ Ghost(None), @*/ concluded)
    }

    /// A step that states what it concludes, which must be what its rule gives.
    fn step_stating(
        &mut self,
        name: &'t str,
        rule: &str,
        premises: &[Sexp<'t>],
        args: &[Sexp<'t>],
        stated: &Sexp<'t>,
    ) -> Result<(), Why> /*@ named done @*/
    /*@
        requires
            old(self).ran_well(),
        ensures
            done is Ok ==> final(self).ran_on(*old(self)),
    @*/ {
        let concluded = self.rule_conclusion(rule, premises, args)?;
        /*@ let ghost was = *self; @*/
        let said = self.term(stated)?;
        if said != concluded {
            return Err(Why::ConclusionDiffers);
        }
        /*@
        proof {
            assert(was.judge.holds_term(concluded));
            assert(self.judge.tree_of(concluded) == was.judge.tree_of(concluded));
            lemma_step_gives_grows(was.last@, was.judge.terms.sig(), self.judge.terms.sig(), was.known(), self.known(), self.judge.state@, self.judge.tree_of(concluded));
        }
        @*/
        self.conclude_step(name, /*@ Ghost(Some(self.judge.tree_of(said))), @*/ concluded)
    }

    /// One command of a proof.
    fn command(&mut self, command: &Sexp<'t>) -> Result<(), Why> /*@ named done @*/
    /*@
        requires
            old(self).ran_well(),
        ensures
            done is Ok ==> final(self).ran_on(*old(self)),
    @*/ {
        let Some(items) = command.list() else {
            return Err(Why::Malformed);
        };
        match items {
            [Sexp::Word(head), Sexp::Word(name), third] => self.three_words(head, name, third),
            [
                Sexp::Word(head),
                Sexp::Word(name),
                Sexp::Word(rule),
                Sexp::List(premises),
                Sexp::List(args),
            ] => {
                if *head != "step" {
                    return Err(Why::Malformed);
                }
                self.step(name, rule, premises.as_slice(), args.as_slice())
            }
            [
                Sexp::Word(head),
                Sexp::Word(name),
                Sexp::Word(rule),
                Sexp::List(premises),
                Sexp::List(args),
                stated,
            ] => {
                if *head != "step" {
                    return Err(Why::Malformed);
                }
                self.step_stating(name, rule, premises.as_slice(), args.as_slice(), stated)
            }
            _ => Err(Why::Malformed),
        }
    }
}

/// The names a step's premises give.
fn premise_names<'t>(premises: &[Sexp<'t>]) -> Result<Vec<&'t str>, Why> {
    let mut names: Vec<&'t str> = Vec::new();
    let mut at: usize = 0;
    while at < premises.len()
    /*@
        invariant
            0 <= at <= premises@.len(),
        decreases premises@.len() - at,
    @*/
    {
        let Some(premise) = premises.get(at) else {
            return Err(Why::Malformed);
        };
        let Some(name) = premise.word() else {
            return Err(Why::Malformed);
        };
        names.push(name);
        at = at.saturating_add(1);
    }
    Ok(names)
}

/// The word a list starts with, if it starts with one.
fn head_word<'w>(items: &[Sexp<'w>]) -> Option<&'w str> {
    match items.first() {
        Some(first) => first.word(),
        None => None,
    }
}

/// A list as a set.
fn set_of(ids: &[TermId]) -> BTreeSet<TermId> /*@ named set @*/
/*@
    ensures
        forall|id: TermId| #[trigger] set@.contains(id) ==> ids@.contains(id),
@*/ {
    /*@ proof { term_ids_are_ordered(); } @*/
    let mut set = BTreeSet::new();
    let mut at: usize = 0;
    while at < ids.len()
    /*@
        invariant
            vstd::laws_cmp::obeys_cmp::<TermId>(),
            0 <= at <= ids@.len(),
            forall|id: TermId| #[trigger] set@.contains(id) ==> ids@.take(at as int).contains(id),
        decreases ids@.len() - at,
    @*/
    {
        /*@ let ghost was = set@; let ghost upto = at as int; @*/
        set.insert(id_at(ids, at));
        at = at.saturating_add(1);
        /*@
        proof {
            assert forall|id: TermId| #[trigger] set@.contains(id) implies ids@.take(at as int).contains(id) by {
                if id == ids@[upto] {
                    assert(ids@.take(at as int)[upto] == id);
                } else {
                    assert(was.contains(id));
                    let k = choose|k: int| 0 <= k < upto && ids@.take(upto)[k] == id;
                    assert(ids@.take(at as int)[k] == id);
                }
            }
        }
        @*/
    }
    /*@ proof { assert(ids@.take(at as int) =~= ids@); } @*/
    set
}

/// Checks a proof of a question: every command does what Lean's `checkCommand` does, and it ends as `accepts` asks.
/// What the world says of a lemma is the one thing this takes on its word.
fn run_proof<'l, C: Cut, O: Outside>(
    world: World<'l, C, O>,
    terms: &'l mut Terms,
    steps: &'l mut Vec<TracedStep>,
    commands_run: &mut u64,
    question: &str,
    proof: &str,
    most_steps: Count,
) -> Result<Earned, Refusal> /*@ named out @*/
/*@
    requires
        old(terms).ready(),
        reading_is_ordered(),
    ensures
        out matches Ok(earned) ==> {
            &&& is_a_question(question, world.top.levels())
            &&& proves_this(all_at(proof.spec_bytes(), 0, world.top.levels())->0[0], earned.hash@@)
            &&& are_the_facts_of(earned.facts@, all_at(question.spec_bytes(), 0, world.top.levels())->0, &earned.read_into@)
            &&& forall|t: Tm| #[trigger] earned.ledger@.said.contains(t)
                ==> exists|at: int| 0 <= at < earned.facts@.len() && earned.read_into@.tm(earned.facts@[at]) == t
            &&& forall|at: int| 0 <= at < earned.facts@.len() ==> is_plain_fact(earned.read_into@.tm(#[trigger] earned.facts@[at]))
            &&& accepts(earned.ended_in@.sig(), earned.known@, earned.ledger@.said, earned.ledger@.commands)
            &&& earned.ended_in@.says_only_what_lean_can()
            &&& forall|t: Tm| #[trigger] earned.ledger@.said.contains(t) ==> sort_of(earned.ended_in@.sig(), t) == Some(BOOL)
            &&& each_rule_is_a_row(earned.ledger@.commands, world.rows@, world.top.levels())
            &&& earned.known@.dom().subset_of(earned.ledger@.told)
            &&& lemmas_count(world.outside, earned.ledger@.told)
            &&& earned.hash@@ == world.outside.named_by(earned.canonical@)
        },
@*/ {
    let World {
        cut,
        outside,
        rows,
        top,
    } = world;
    let read = match read_question_by(cut, top, terms, question) {
        Ok(read) => read,
        Err(why) => return Err(Refusal { command: 0, why }),
    };
    let commands = match read_sexps_by(cut, top, proof) {
        Ok(commands) => commands,
        Err(why) => return Err(Refusal { command: 0, why }),
    };
    let hash = outside.obligation(read.canonical.as_str());
    let named_by = hash.clone();
    /*@
    proof {
        terms.ready_holds();
        assert forall|id: TermId| #[trigger] read.facts@.contains(id) implies terms.holds(id) by {
            let at = choose|at: int| 0 <= at < read.facts@.len() && read.facts@[at] == id;
            assert(terms.is_a_formula(read.facts@[at]));
        }
    }
    @*/
    /*@ let ghost read_into = *terms; let ghost facts = read.facts@; @*/
    let judge = Judge::starting(terms, set_of(read.facts.as_slice()));
    /*@
    let ghost ledger = Ledger { said: judge.facts_said(), commands: Seq::empty(), told: Set::empty() };
    proof {
        lemma_ledger_starts(ledger.said, read_into.sig(), Map::empty(), rows@, top.levels());
        assert forall|t: Tm| #[trigger] ledger.said.contains(t)
            implies exists|at: int| 0 <= at < facts.len() && read_into.tm(facts[at]) == t by {
            let id = choose|id: TermId| judge.facts@.contains(id) && judge.terms.tm(id) == t;
            let at = choose|at: int| 0 <= at < facts.len() && facts[at] == id;
            assert(read_into.tm(facts[at]) == t);
        }
    }
    @*/
    let mut run = Run {
        judge,
        names: BTreeMap::new(),
        lemma_facts: BTreeMap::new(),
        steps,
        rows,
        cut,
        outside,
        top,
        /*@ ledger: Ghost(ledger), @*/
        /*@ last: Ghost(arbitrary()), @*/
        /*@ started: Ghost(read_into), @*/
    };
    /*@
    proof {
        assert(run.lemma_facts@ =~= Map::<String, Vec<TermId>>::empty());
        assert(run.lemma_facts@.dom().subset_of(ledger.told));
        assert(run.judge.terms.ready());
        assert(run.known() =~= Map::<String, Seq<Tm>>::empty());
        assert(run.names@ =~= Map::<String, TermId>::empty());
        read_into.extends_itself();
    }
    @*/
    let Some(first) = commands.first() else {
        return Err(Refusal {
            command: 0,
            why: Why::NoRefutation,
        });
    };
    let Some([Sexp::Word(head), Sexp::Word(named)]) = first.list() else {
        return Err(Refusal {
            command: 0,
            why: Why::Malformed,
        });
    };
    if *head != "proves" {
        return Err(Refusal {
            command: 0,
            why: Why::Malformed,
        });
    }
    let names_this_obligation = *named == hash.as_str();
    if !names_this_obligation {
        return Err(Refusal {
            command: 0,
            why: Why::ObligationDiffers,
        });
    }
    /*@
    proof {
        let items = first->List_0@;
        shapes_hold_each(commands@, commands@.len() as int);
        a_list_reads_as_its_items(*first);
        assert(items[0] == Sexp::Word(*head));
        assert(items[1] == Sexp::Word(*named));
        a_word_reads_as_itself(*head);
        a_word_reads_as_itself(*named);
    }
    @*/
    let mut at: usize = 1;
    while at < commands.len()
    /*@
        invariant
            proves_this(all_at(proof.spec_bytes(), 0, top.levels())->0[0], hash@),
            run.ran_well(),
            run.rows == rows,
            run.outside == outside,
            run.top == top,
            1 <= at <= commands@.len(),
            is_a_question(question, world.top.levels()),
            are_the_facts_of(facts, all_at(question.spec_bytes(), 0, world.top.levels())->0, &read_into),
            run.ledger@.said == ledger.said,
            run.started@ == read_into,
            forall|t: Tm| #[trigger] ledger.said.contains(t)
                ==> exists|at: int| 0 <= at < facts.len() && read_into.tm(facts[at]) == t,
        decreases commands@.len() - at,
    @*/
    {
        if *commands_run >= most_steps.0 {
            return Err(Refusal {
                command: at,
                why: Why::StepsPastBudget,
            });
        }
        *commands_run = commands_run.saturating_add(1);
        let Some(command) = commands.as_slice().get(at) else {
            return Err(Refusal {
                command: at,
                why: Why::Malformed,
            });
        };
        if let Err(why) = run.command(command) {
            return Err(Refusal { command: at, why });
        }
        at = at.saturating_add(1);
    }
    let Some(token) = run.judge.earned(names_this_obligation) else {
        return Err(Refusal {
            command: commands.len(),
            why: Why::NoRefutation,
        });
    };
    /*@
    let ghost ended_in = *run.judge.terms;
    let ghost sig = ended_in.sig();
    let ghost known = run.known();
    proof {
        lemma_ledger_accepts(run.ledger@, sig, known, rows@, top.levels(), run.judge.state@);
        run.judge.terms.ready_holds();
        run.judge.terms.says_it_as_lean_can();
        run.judge.terms.sig_grew_from(&read_into);
        facts_are_plain(facts, all_at(question.spec_bytes(), 0, top.levels())->0, &read_into);
        assert forall|t: Tm| #[trigger] run.ledger@.said.contains(t) implies sort_of(sig, t) == Some(BOOL) by {
            let at = choose|at: int| 0 <= at < facts.len() && read_into.tm(facts[at]) == t;
            assert(read_into.is_a_formula(facts[at]));
            sort_of_grows(read_into.sig(), sig, t);
        }
        assert(known.dom().subset_of(run.ledger@.told)) by {
            assert forall|hash: String| known.contains_key(hash) implies run.ledger@.told.contains(hash) by {
                assert(run.lemma_facts@.dom().contains(hash));
            }
        }
        assert(lemmas_count(outside, run.ledger@.told));
        assert(hash@ == outside.named_by(read.canonical@));
    }
    @*/
    Ok(Earned {
        token,
        /*@ canonical: Ghost(read.canonical@), @*/
        /*@ ledger: run.ledger, @*/
        /*@ facts: Ghost(facts), @*/
        /*@ read_into: Ghost(read_into), @*/
        /*@ hash: Ghost(hash), @*/
        named_by,
        /*@ ended_in: Ghost(ended_in), @*/
        /*@ known: Ghost(known), @*/
    })
}

/*@ } @*/
