//! Lean's checker, as Verus specifications. What is here says what `proofs/lean/checker/Checker/Proof.lean`
//! and `Checker/Rules/` say, under the same names as far as Rust's case allows, and it holds no code: rustc reads
//! this file as comments. `mod.rs`, `apply.rs`, `arith.rs` and `schema.rs` prove that they do what is here.
//!
//! So the theorem `accepted_proof_means_the_claim_holds` reaches the Rust as far as what is here says what the
//! Lean says. That is compared by reading, side by side. Nothing mechanical ties the two yet:
//! `proofs/lean/checker/README.md` says what holds them together, and which rows are proved.
//!
//! Lean's `List` is a `Seq` here, `Option` is `Option`, and `Term` is `Tm` from `temper_step::terms`.

/*@ verus! { @*/

/*@
use super::{Arg, Why};
use temper_step::terms::*;

// ---- Checker/Proof.lean: where a proof has got to ----

/// Lean's `Frame`: a scope, what it supposes, and the steps visible only until it closes, each with its number.
pub ghost struct Frame {
    pub assumption: Tm,
    pub lines: Seq<(nat, Tm)>,
}

/// Lean's `State`.
pub ghost struct State {
    /// The steps outside any scope.
    pub top: Seq<(nat, Tm)>,
    /// The open scopes, the innermost first.
    pub frames: Seq<Frame>,
    /// The last conclusion reached outside any scope.
    pub last_at_top: Option<Tm>,
    /// The next command's number.
    pub next: nat,
}

/// Lean's `{}`, where a proof starts.
pub open spec fn state_start() -> State {
    State { top: seq![], frames: seq![], last_at_top: None, next: 0 }
}

/// Lean's `List.lookup`.
pub open spec fn lookup(lines: Seq<(nat, Tm)>, i: nat) -> Option<Tm>
    decreases lines.len(),
{
    if lines.len() == 0 {
        None
    } else if lines[0].0 == i {
        Some(lines[0].1)
    } else {
        lookup(lines.drop_first(), i)
    }
}

/// Lean's `s.frames.findSome? fun f => f.lines.lookup i`.
pub open spec fn frames_lookup(frames: Seq<Frame>, i: nat) -> Option<Tm>
    decreases frames.len(),
{
    if frames.len() == 0 {
        None
    } else {
        match lookup(frames[0].lines, i) {
            Some(t) => Some(t),
            None => frames_lookup(frames.drop_first(), i),
        }
    }
}

/// Lean's `State.visible`.
pub open spec fn visible(s: State, i: nat) -> Option<Tm> {
    match frames_lookup(s.frames, i) {
        Some(t) => Some(t),
        None => lookup(s.top, i),
    }
}

/// Lean's `State.opens`.
pub open spec fn opens(s: State) -> Seq<Tm> {
    s.frames.map_values(|f: Frame| f.assumption)
}

/// Lean's `State.conclude`.
pub open spec fn conclude(s: State, c: Tm) -> State {
    if s.frames.len() == 0 {
        State { top: seq![(s.next, c)] + s.top, last_at_top: Some(c), next: s.next + 1, ..s }
    } else {
        let f = s.frames[0];
        State {
            frames: seq![Frame { lines: seq![(s.next, c)] + f.lines, ..f }] + s.frames.drop_first(),
            next: s.next + 1,
            ..s
        }
    }
}

/// Lean's `checkedConclusion`.
pub open spec fn checked_conclusion(sig: Sig, stated: Option<Tm>, c: Tm) -> Option<Tm> {
    if sort_of(sig, c) == Some(BOOL) && (stated is None || stated == Some(c)) { Some(c) } else { None }
}

/// Lean's `Command`, but for `.read`. A proof's `let` is that: it changes nothing but the next number, and a
/// number here is the proof's own, so a run with no `.read` is the same run.
pub ghost enum Command {
    Assume(Tm),
    Suppose(Tm),
    Discharge(nat),
}

/// Lean's `checkCommand`, for what is above.
pub open spec fn check_command(sig: Sig, facts: Set<Tm>, s: State, command: Command) -> Option<State> {
    match command {
        Command::Assume(f) => if facts.contains(f) { Some(conclude(s, f)) } else { None },
        Command::Suppose(f) => {
            if sort_of(sig, f) == Some(BOOL) {
                Some(State {
                    frames: seq![Frame { assumption: f, lines: seq![(s.next, f)] }] + s.frames,
                    next: s.next + 1,
                    ..s
                })
            } else {
                None
            }
        }
        Command::Discharge(premise) => {
            if visible(s, premise) is Some && s.frames.len() > 0 {
                let c = visible(s, premise)->0;
                let f = s.frames[0];
                let implication = tm_implies(f.assumption, c);
                if sort_of(sig, implication) == Some(BOOL) {
                    Some(conclude(State { frames: s.frames.drop_first(), ..s }, implication))
                } else {
                    None
                }
            } else {
                None
            }
        }
    }
}

/// What Lean's `accepts` asks of how a run ends: no scope open, and it ended on `false`.
pub open spec fn ends_as_a_proof_must(s: State) -> bool {
    s.frames.len() == 0 && s.last_at_top == Some(Tm::Bool(false))
}

// ---- what a rule is given, and what it promises ----

/// A step's argument as Lean's `args` holds it. A lemma's hash has a command of its own in Lean, and the rules
/// that take no arguments ignore whatever they are given, so it stands for a list of nothing.
pub open spec fn arg_tree(terms: Terms, arg: Arg) -> Tm {
    match arg {
        Arg::Term(t) => terms.tm(t),
        Arg::List(ids) => tm_list(terms.tms(ids@)),
        Arg::Named(_) => tm_list(seq![]),
    }
}

/// A step's arguments as Lean's `args` holds them.
pub open spec fn arg_trees(terms: Terms, args: Seq<Arg>) -> Seq<Tm> {
    args.map_values(|arg: Arg| arg_tree(terms, arg))
}

/// All these arguments are this arena's.
pub open spec fn args_held(terms: Terms, args: Seq<Arg>) -> bool {
    forall|i: int| 0 <= i < args.len() ==> match #[trigger] args[i] {
        Arg::Term(t) => terms.holds(t),
        Arg::List(ids) => terms.all_held(ids@),
        Arg::Named(_) => true,
    }
}

/// What a rule's code needs to run.
pub open spec fn may_run(terms: Terms, premises: Seq<TermId>, args: Seq<Arg>) -> bool {
    &&& terms.well()
    &&& terms.all_held(premises)
    &&& args_held(terms, args)
}

/// What a rule's code promises, of what Lean's says on these premises and arguments: if it gives a conclusion, so
/// does Lean's, and it is the same term. Refusing promises nothing.
pub open spec fn gives(before: Terms, after: Terms, made: Result<TermId, Why>, lean: Option<Tm>) -> bool {
    &&& after.well()
    &&& before.keeps(&after)
    &&& made matches Ok(c) ==> after.holds(c) && lean == Some(after.tm(c))
}

// ---- Checker/Rules/Common.lean ----

/// Lean's `andOf`.
pub open spec fn and_of(es: Seq<Tm>) -> Tm {
    if es.len() == 0 {
        Tm::Bool(true)
    } else if es.len() == 1 {
        es[0]
    } else {
        tm_and(es)
    }
}

/// Lean's `itemAt`.
pub open spec fn item_at(fs: Seq<Tm>, i: int) -> Option<Tm> {
    if 0 <= i < fs.len() { Some(fs[i]) } else { None }
}

// ---- Checker/Rules/Clauses.lean ----

/// Lean's `literalsOf`.
pub open spec fn literals_of(t: Tm) -> Seq<Tm> {
    match t {
        Tm::App(Head::Op(Op::Or), ls) => ls,
        Tm::Bool(false) => seq![],
        _ => seq![t],
    }
}

/// Lean's `clauseOf`.
pub open spec fn clause_of(ls: Seq<Tm>) -> Tm {
    if ls.len() == 0 {
        Tm::Bool(false)
    } else if ls.len() == 1 {
        ls[0]
    } else {
        tm_or(ls)
    }
}

/// Lean's `List.erase`: without the first of these, if there is one.
pub open spec fn erase(ls: Seq<Tm>, l: Tm) -> Seq<Tm>
    decreases ls.len(),
{
    if ls.len() == 0 {
        ls
    } else if ls[0] == l {
        ls.drop_first()
    } else {
        seq![ls[0]] + erase(ls.drop_first(), l)
    }
}

/// Lean's `withoutLiteral`.
pub open spec fn without_literal(l: Tm, c: Tm) -> Seq<Tm> {
    if c == l { seq![] } else { erase(literals_of(c), l) }
}

/// Lean's `pivotSides`.
pub open spec fn pivot_sides(pol: bool, l: Tm) -> (Tm, Tm) {
    if pol { (l, tm_not(l)) } else { (tm_not(l), l) }
}

/// Lean's `resolution`.
pub open spec fn resolution(sig: Sig, ps: Seq<Tm>, args: Seq<Tm>) -> Option<Tm> {
    if ps.len() == 2 && args.len() == 2 && args[0] is Bool {
        let (here, there) = pivot_sides(args[0]->Bool_0, args[1]);
        if sort_of(sig, args[1]) == Some(BOOL) {
            Some(clause_of(without_literal(here, ps[0]) + without_literal(there, ps[1])))
        } else {
            None
        }
    } else {
        None
    }
}

/// Lean's `factoring`, with `List.eraseDups`: each literal kept at its first place.
pub open spec fn factoring(ps: Seq<Tm>) -> Option<Tm> {
    if ps.len() == 1 { Some(clause_of(erase_dups(literals_of(ps[0])))) } else { None }
}

/// Lean's `List.eraseDups`.
pub open spec fn erase_dups(ls: Seq<Tm>) -> Seq<Tm>
    decreases ls.len(),
{
    if ls.len() == 0 {
        ls
    } else {
        let last = ls.last();
        let front = erase_dups(ls.drop_last());
        if ls.drop_last().contains(last) { front } else { front.push(last) }
    }
}

/// Lean's `reordering`.
pub open spec fn reordering(ps: Seq<Tm>, args: Seq<Tm>) -> Option<Tm> {
    if ps.len() == 1 && args.len() == 1 {
        if forall|l: Tm| #[trigger] literals_of(ps[0]).contains(l) ==> literals_of(args[0]).contains(l) {
            Some(args[0])
        } else {
            None
        }
    } else {
        None
    }
}

// ---- Checker/Rules/Boolean.lean ----

/// Lean's `andElim`.
pub open spec fn and_elim(ps: Seq<Tm>, args: Seq<Tm>) -> Option<Tm> {
    if ps.len() == 1 && args.len() == 1 && ps[0] is App && ps[0]->App_0 == Head::Op(Op::And) && args[0] is Int {
        item_at(ps[0]->App_1, args[0]->Int_0)
    } else {
        None
    }
}

/// Lean's `andIntro`.
pub open spec fn and_intro(ps: Seq<Tm>) -> Option<Tm> {
    Some(tm_and(ps))
}

/// Lean's `notOrElim`.
pub open spec fn not_or_elim(ps: Seq<Tm>, args: Seq<Tm>) -> Option<Tm> {
    if ps.len() == 1 && args.len() == 1 && args[0] is Int && is_not_of(ps[0], Op::Or) {
        match item_at(under_not(ps[0])->App_1, args[0]->Int_0) {
            Some(f) => Some(tm_not(f)),
            None => None,
        }
    } else {
        None
    }
}

/// `t` is `(not (op ..))`.
pub open spec fn is_not_of(t: Tm, op: Op) -> bool {
    &&& t is App
    &&& t->App_0 == Head::Op(Op::Not)
    &&& t->App_1.len() == 1
    &&& t->App_1[0] is App
    &&& t->App_1[0]->App_0 == Head::Op(op)
}

/// What `t` is the `not` of.
pub open spec fn under_not(t: Tm) -> Tm {
    t->App_1[0]
}

/// Each of these under a `not`, as Lean's `fs.map .not`.
pub open spec fn each_not(fs: Seq<Tm>) -> Seq<Tm> {
    fs.map_values(|f: Tm| tm_not(f))
}

/// Lean's `notAnd`.
pub open spec fn not_and(ps: Seq<Tm>) -> Option<Tm> {
    if ps.len() == 1 && is_not_of(ps[0], Op::And) {
        Some(tm_or(each_not(under_not(ps[0])->App_1)))
    } else {
        None
    }
}

/// `t` is `(op ..)`.
pub open spec fn is_op(t: Tm, op: Op) -> bool {
    t is App && t->App_0 == Head::Op(op)
}

/// Lean's `cnfAndPos`.
pub open spec fn cnf_and_pos(args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 2 && is_op(args[0], Op::And) && args[1] is Int {
        match item_at(args[0]->App_1, args[1]->Int_0) {
            Some(f) => Some(tm_or(seq![tm_not(args[0]), f])),
            None => None,
        }
    } else {
        None
    }
}

/// Lean's `cnfAndNeg`.
pub open spec fn cnf_and_neg(args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && is_op(args[0], Op::And) {
        Some(tm_or(seq![args[0]] + each_not(args[0]->App_1)))
    } else {
        None
    }
}

/// Lean's `cnfOrPos`.
pub open spec fn cnf_or_pos(args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && is_op(args[0], Op::Or) {
        Some(tm_or(seq![tm_not(args[0])] + args[0]->App_1))
    } else {
        None
    }
}

/// Lean's `cnfOrNeg`.
pub open spec fn cnf_or_neg(args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 2 && is_op(args[0], Op::Or) && args[1] is Int {
        match item_at(args[0]->App_1, args[1]->Int_0) {
            Some(f) => Some(tm_or(seq![args[0], tm_not(f)])),
            None => None,
        }
    } else {
        None
    }
}

@*/

/*@ } @*/
