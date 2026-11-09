//! Lean's checker, as Verus specifications. What is here says what `proofs/lean/checker/Checker/Proof.lean`
//! and `Checker/Rules/` say, under the same names as far as Rust's case allows, and it holds no code: rustc reads
//! this file as comments. `mod.rs`, `judge.rs`, `apply.rs`, `arith.rs` and `schema.rs` prove that they do what is here.
//!
//! So the theorem `accepted_proof_means_the_claim_holds` reaches the Rust as far as what is here says what the
//! Lean says. That is compared by reading, side by side. `checks/core-proofs/mirror.py` makes sure the reading
//! happens, and doesn't do it: `proofs/lean/checker/README.md` says what holds them together, and which rows are proved.
//!
//! Lean's `List` is a `Seq` here, `Option` is `Option`, and `Term` is `Tm` from `temper_step::terms`.

/*@ verus! { @*/

/*@
use alloc::boxed::Box;
use alloc::string::String;
use super::table::Computed;
use super::text::Sexp;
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

/// Lean's `Rule`: a row written by hand, or a row of data as its text says it.
pub ghost enum Rule<'r> {
    Computed(Computed),
    Row(RowText<'r>),
}

/// Lean's `Command`, but for `.read` and `.lemma`. A proof's `let` is `.read`: it changes nothing but the next number,
/// and a number here is the proof's own, so a run with no `.read` is the same run. And `.lemma` is a step of the row
/// `lemma` here, whose argument is the lemma's name where Lean's is its place in `known`, so `given` holds that.
pub ghost enum Command<'r> {
    Assume(Tm),
    Suppose(Tm),
    Discharge(nat),
    Step { rule: Rule<'r>, premises: Seq<nat>, given: Seq<Arg>, args: Seq<Tm>, stated: Option<Tm> },
}

/// Lean's `checkCommand` for what opens and closes scopes and takes facts.
pub open spec fn check_plain<'r>(sig: Sig, facts: Set<Tm>, s: State, command: Command<'r>) -> Option<State> {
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
        Command::Step { .. } => None,
    }
}

/// Lean's `argumentExists`.
pub open spec fn argument_exists(sig: Sig, t: Tm) -> bool {
    match t {
        Tm::App(Head::List, ts) => forall|i: int| 0 <= i < ts.len() ==> sort_of(sig, #[trigger] ts[i]) is Some,
        _ => sort_of(sig, t) is Some,
    }
}

/// Lean's `stepConclusion`, over either kind of row, with `.lemma` as the row `lemma`.
pub open spec fn step_conclusion<'r>(
    rule: Rule<'r>,
    sig: Sig,
    opens: Seq<Tm>,
    known: Map<String, Seq<Tm>>,
    ps: Seq<Tm>,
    given: Seq<Arg>,
    args: Seq<Tm>,
) -> Option<Tm> {
    match rule {
        Rule::Computed(computed) => computed_conclude(computed, sig, opens, known, ps, given, args),
        Rule::Row(row) => row_apply(row, sig, ps, args),
    }
}

/// Lean's `checkCommand`.
pub open spec fn check_command<'r>(sig: Sig, known: Map<String, Seq<Tm>>, facts: Set<Tm>, s: State, command: Command<'r>) -> Option<State> {
    match command {
        Command::Step { rule, premises, given, args, stated } => {
            match premises_of(s, premises) {
                None => None,
                Some(ps) => {
                    if forall|i: int| 0 <= i < args.len() ==> argument_exists(sig, #[trigger] args[i]) {
                        match step_conclusion(rule, sig, opens(s), known, ps, given, args) {
                            None => None,
                            Some(c) => {
                                match checked_conclusion(sig, stated, c) {
                                    None => None,
                                    Some(kept) => Some(conclude(s, kept)),
                                }
                            }
                        }
                    } else {
                        None
                    }
                }
            }
        }
        _ => check_plain(sig, facts, s, command),
    }
}

/// Lean's `runCommands`.
pub open spec fn run_commands<'r>(sig: Sig, known: Map<String, Seq<Tm>>, facts: Set<Tm>, s: State, commands: Seq<Command<'r>>) -> Option<State>
    decreases commands.len(),
{
    if commands.len() == 0 {
        Some(s)
    } else {
        match check_command(sig, known, facts, s, commands[0]) {
            None => None,
            Some(next) => run_commands(sig, known, facts, next, commands.drop_first()),
        }
    }
}

/// Lean's `Term.isPlainFact.noSkolem`.
pub open spec fn no_skolem(t: Tm) -> bool
    decreases t,
{
    match t {
        Tm::Var(_) | Tm::Bool(_) | Tm::Int(_) => true,
        Tm::Witness(..) => false,
        Tm::App(head, args) => !(head is Purify) && !(head is List) && no_skolem_list(args),
        Tm::Quant(_, _, body) => no_skolem(*body),
    }
}

/// Lean's `Term.isPlainFact.noSkolemList`.
pub open spec fn no_skolem_list(ts: Seq<Tm>) -> bool
    decreases ts,
{
    ts.len() == 0 || (no_skolem(ts[0]) && no_skolem_list(ts.drop_first()))
}

/// Lean's `Term.isPlainFact`.
pub open spec fn is_plain_fact(t: Tm) -> bool {
    free_vars(t).len() == 0 && no_skolem(t)
}

/// What Lean's `accepts` asks of how a run ends: no scope open, and it ended on `false`.
pub open spec fn ends_as_a_proof_must(s: State) -> bool {
    s.frames.len() == 0 && s.last_at_top == Some(Tm::Bool(false))
}

/// Lean's `accepts`, for what a run reads: every command checks, it ends on `false`, and no scope is open. The rest of
/// what `accepts` asks, `isQuestion`, is what the reader promises of what it read.
pub open spec fn accepts<'r>(sig: Sig, known: Map<String, Seq<Tm>>, facts: Set<Tm>, commands: Seq<Command<'r>>) -> bool {
    match run_commands(sig, known, facts, state_start(), commands) {
        None => false,
        Some(s) => ends_as_a_proof_must(s),
    }
}

/// What one more command does to a run: `runCommands` goes from the front, and a run from the back.
pub proof fn lemma_run_one_more<'r>(sig: Sig, known: Map<String, Seq<Tm>>, facts: Set<Tm>, s: State, commands: Seq<Command<'r>>, one: Command<'r>, reached: State)
    requires
        run_commands(sig, known, facts, s, commands) == Some(reached),
    ensures
        run_commands(sig, known, facts, s, commands.push(one)) == check_command(sig, known, facts, reached, one),
    decreases commands.len(),
{
    let whole = commands.push(one);
    assert(whole[0] == if commands.len() == 0 { one } else { commands[0] });
    if commands.len() == 0 {
        assert(whole.drop_first() =~= Seq::<Command<'r>>::empty());
        assert(reached == s);
        assert(whole[0] == one);
        if let Some(next) = check_command(sig, known, facts, s, one) {
            assert(run_commands(sig, known, facts, next, whole.drop_first()) == Some(next));
        }
    } else {
        assert(whole.drop_first() =~= commands.drop_first().push(one));
        let next = check_command(sig, known, facts, s, commands[0])->0;
        lemma_run_one_more(sig, known, facts, next, commands.drop_first(), one, reached);
    }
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

/// Lean's `readClause`.
pub open spec fn read_clause(pivot: Option<Tm>, c: Tm) -> Seq<Tm> {
    if pivot == Some(c) { seq![c] } else { literals_of(c) }
}

/// Lean's `(· ≠ x)`.
pub open spec fn other_than(x: Tm) -> spec_fn(Tm) -> bool {
    |t: Tm| t != x
}

/// Lean's `chainStep`.
pub open spec fn chain_step(acc: Seq<Tm>, clause: Tm, sides: (Tm, Tm)) -> Seq<Tm> {
    acc.filter(other_than(sides.0)) + read_clause(Some(sides.1), clause).filter(other_than(sides.1))
}

/// Lean's `chainLeft`.
pub open spec fn chain_left(sig: Sig, acc: Seq<Tm>, cs: Seq<Tm>, pols: Seq<Tm>, ls: Seq<Tm>) -> Option<Seq<Tm>>
    decreases cs.len(),
{
    if cs.len() == 0 {
        if pols.len() == 0 && ls.len() == 0 { Some(acc) } else { None }
    } else if pols.len() == 0 || ls.len() == 0 {
        None
    } else if pols[0] is Bool && sort_of(sig, ls[0]) == Some(BOOL) {
        chain_left(sig, chain_step(acc, cs[0], pivot_sides(pols[0]->Bool_0, ls[0])),
            cs.drop_first(), pols.drop_first(), ls.drop_first())
    } else {
        None
    }
}

/// `t` is a step's `(list ..)`.
pub open spec fn is_list(t: Tm) -> bool {
    t is App && t->App_0 == Head::List
}

/// What Lean's `chainMResolution` asks of what is left: all of it is the conclusion, or among its literals.
pub open spec fn chain_ends_in(left: Seq<Tm>, concluded: Tm) -> bool {
    (left.len() > 0 && forall|i: int| 0 <= i < left.len() ==> #[trigger] left[i] == concluded)
        || (forall|i: int| 0 <= i < left.len() ==> literals_of(concluded).contains(#[trigger] left[i]))
}

/// Lean's `chainMResolution`.
pub open spec fn chain_m_resolution(sig: Sig, ps: Seq<Tm>, args: Seq<Tm>) -> Option<Tm> {
    if ps.len() >= 1 && args.len() == 3 && is_list(args[1]) && is_list(args[2]) {
        let pols = args[1]->App_1;
        let ls = args[2]->App_1;
        let first_pivot = if pols.len() > 0 && pols[0] is Bool && ls.len() > 0 {
            Some(pivot_sides(pols[0]->Bool_0, ls[0]).0)
        } else {
            None
        };
        match chain_left(sig, read_clause(first_pivot, ps[0]), ps.drop_first(), pols, ls) {
            Some(left) => {
                if chain_ends_in(left, args[0]) {
                    Some(args[0])
                } else {
                    None
                }
            }
            None => None,
        }
    } else {
        None
    }
}

/// Lean's `clauseList`.
pub open spec fn clause_list(t: Tm) -> Option<Seq<Tm>> {
    match t {
        Tm::App(Head::Op(Op::Or), ls) => Some(ls),
        Tm::Bool(false) => Some(seq![]),
        _ => None,
    }
}

/// Lean's `listDiff`.
pub open spec fn list_diff(items: Seq<Tm>, takes: Seq<Tm>) -> Seq<Tm>
    decreases items.len(),
{
    if items.len() == 0 {
        seq![]
    } else if takes.contains(items[0]) {
        list_diff(items.drop_first(), erase(takes, items[0]))
    } else {
        seq![items[0]] + list_diff(items.drop_first(), takes)
    }
}

/// Lean's `chainBack`.
pub open spec fn chain_back(sig: Sig, cs: Seq<Tm>, pols: Seq<Tm>, ls: Seq<Tm>) -> Option<(Seq<Tm>, Seq<Tm>)>
    decreases cs.len(),
{
    if cs.len() == 0 {
        if pols.len() == 0 && ls.len() == 0 { Some((seq![], seq![])) } else { None }
    } else if pols.len() == 0 || ls.len() == 0 {
        None
    } else if pols[0] is Bool && sort_of(sig, ls[0]) == Some(BOOL) {
        let (here, there) = pivot_sides(pols[0]->Bool_0, ls[0]);
        match chain_back(sig, cs.drop_first(), pols.drop_first(), ls.drop_first()) {
            Some((left, pivots)) => {
                if cs[0] == there {
                    Some((left, seq![here] + pivots))
                } else {
                    match clause_list(cs[0]) {
                        Some(items) => Some((list_diff(items, seq![there] + pivots) + left, seq![here] + pivots)),
                        None => None,
                    }
                }
            }
            None => None,
        }
    } else {
        None
    }
}

/// Lean's `chainResolution`.
pub open spec fn chain_resolution(sig: Sig, ps: Seq<Tm>, args: Seq<Tm>) -> Option<Tm> {
    if ps.len() >= 1 && args.len() == 2 && is_list(args[0]) && is_list(args[1]) {
        match chain_back(sig, ps.drop_first(), args[0]->App_1, args[1]->App_1) {
            Some((left, pivots)) => {
                if pivots.len() == 0 {
                    None
                } else if ps[0] == pivots[0] {
                    Some(clause_of(left))
                } else {
                    match clause_list(ps[0]) {
                        Some(items) => Some(clause_of(list_diff(items, pivots) + left)),
                        None => None,
                    }
                }
            }
            None => None,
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


// ---- Checker/Rules/Equality.lean ----

/// `t` is `(= a b)`.
pub open spec fn is_eq(t: Tm) -> bool {
    is_op(t, Op::Eq) && t->App_1.len() == 2
}

/// `(= a b)`'s `a`.
pub open spec fn eq_left(t: Tm) -> Tm {
    t->App_1[0]
}

/// `(= a b)`'s `b`.
pub open spec fn eq_right(t: Tm) -> Tm {
    t->App_1[1]
}

/// Lean's `symm`.
pub open spec fn symm(ps: Seq<Tm>) -> Option<Tm> {
    if ps.len() == 1 && is_eq(ps[0]) {
        Some(tm_eq(eq_right(ps[0]), eq_left(ps[0])))
    } else if ps.len() == 1 && is_not_of(ps[0], Op::Eq) && is_eq(under_not(ps[0])) {
        Some(tm_not(tm_eq(eq_right(under_not(ps[0])), eq_left(under_not(ps[0])))))
    } else {
        None
    }
}

/// Lean's `endOfChain`.
pub open spec fn end_of_chain(b: Tm, rest: Seq<Tm>) -> Option<Tm>
    decreases rest.len(),
{
    if rest.len() == 0 {
        Some(b)
    } else if is_eq(rest[0]) && eq_left(rest[0]) == b {
        end_of_chain(eq_right(rest[0]), rest.drop_first())
    } else {
        None
    }
}

/// Lean's `trans`.
pub open spec fn trans(ps: Seq<Tm>) -> Option<Tm> {
    if ps.len() >= 1 && is_eq(ps[0]) {
        match end_of_chain(eq_right(ps[0]), ps.drop_first()) {
            Some(end) => Some(tm_eq(eq_left(ps[0]), end)),
            None => None,
        }
    } else {
        None
    }
}

/// Lean's `rightSides`.
pub open spec fn right_sides(lefts: Seq<Tm>, eqs: Seq<Tm>) -> Option<Seq<Tm>>
    decreases lefts.len(),
{
    if lefts.len() == 0 && eqs.len() == 0 {
        Some(seq![])
    } else if lefts.len() > 0 && eqs.len() > 0 && is_eq(eqs[0]) && lefts[0] == eq_left(eqs[0]) {
        match right_sides(lefts.drop_first(), eqs.drop_first()) {
            Some(rights) => Some(seq![eq_right(eqs[0])] + rights),
            None => None,
        }
    } else {
        None
    }
}

/// Lean's `Head.notForCong`.
pub open spec fn not_for_cong(h: Head) -> bool {
    match h {
        Head::Op(Op::And) | Head::Op(Op::Or) | Head::Op(Op::Add) | Head::Op(Op::Mul) | Head::Op(Op::Distinct)
        | Head::Purify | Head::List => true,
        _ => false,
    }
}

/// Lean's `cong`, for an application.
pub open spec fn cong(eqs: Seq<Tm>, args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && args[0] is App {
        let f = args[0]->App_0;
        let lefts = args[0]->App_1;
        if not_for_cong(f) || lefts.len() < eqs.len() {
            None
        } else {
            let kept = lefts.len() - eqs.len();
            match right_sides(lefts.skip(kept as int), eqs) {
                Some(rights) => Some(tm_eq(args[0], Tm::App(f, lefts.take(kept as int) + rights))),
                None => None,
            }
        }
    } else {
        None
    }
}

/// Lean's `naryCong`.
pub open spec fn nary_cong(eqs: Seq<Tm>, args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && args[0] is App {
        let f = args[0]->App_0;
        let lefts = args[0]->App_1;
        match f {
            Head::Op(Op::And) | Head::Op(Op::Or) | Head::Op(Op::Add) | Head::Op(Op::Mul) => match right_sides(lefts, eqs) {
                Some(rights) => Some(tm_eq(args[0], Tm::App(f, rights))),
                None => None,
            },
            _ => None,
        }
    } else {
        None
    }
}

/// Lean's `congUnderQuantifier`.
pub open spec fn cong_under_quantifier(opens: Seq<Tm>, q: Quantifier, vs: Seq<V>, body: Tm, ps: Seq<Tm>) -> Option<Tm> {
    let closed = forall|i: int, j: int| 0 <= i < vs.len() && 0 <= j < opens.len()
        ==> !has_free(#[trigger] vs[i], #[trigger] opens[j]);
    let whole = Tm::Quant(q, vs, Box::new(body));
    if ps.len() == 0 {
        if closed { Some(tm_eq(whole, whole)) } else { None }
    } else if ps.len() == 1 && is_eq(ps[0]) && eq_left(ps[0]) == body && closed {
        Some(tm_eq(whole, Tm::Quant(q, vs, Box::new(eq_right(ps[0])))))
    } else {
        None
    }
}

// ---- Checker/Rules/Boolean.lean: reading a discharged assumption ----

/// Lean's `antecedents`.
pub open spec fn antecedents(c: Tm, t: Tm) -> Option<Seq<Tm>>
    decreases t,
{
    if t == c {
        Some(seq![])
    } else {
        match t {
            Tm::App(Head::Op(Op::Implies), args) => {
                if args.len() == 2 {
                    match antecedents(c, args[1]) {
                        Some(gs) => Some(seq![args[0]] + gs),
                        None => None,
                    }
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

/// Lean's `conjunctionOf`.
pub open spec fn conjunction_of(gs: Seq<Tm>) -> Tm {
    if gs.len() == 1 { gs[0] } else { tm_and(gs) }
}

/// Lean's `processScope`.
pub open spec fn process_scope(ps: Seq<Tm>, args: Seq<Tm>) -> Option<Tm> {
    if ps.len() == 1 && args.len() == 1 {
        match antecedents(args[0], ps[0]) {
            Some(gs) => {
                if gs.len() == 0 {
                    None
                } else if args[0] == Tm::Bool(false) {
                    Some(tm_not(conjunction_of(gs)))
                } else {
                    Some(tm_implies(conjunction_of(gs), args[0]))
                }
            }
            None => None,
        }
    } else {
        None
    }
}

// ---- Checker/Rules/Evaluate.lean: `distinct_values` and `distinct-elim` ----

/// `name` is a constructor, which Lean's `Head.ctor` says outright.
pub open spec fn is_ctor(sig: Sig, name: NameId) -> bool {
    sig.symbols.contains_key(name) && sig.symbols[name] is Constructor
}

/// Lean's `areDistinct`.
pub open spec fn are_distinct(sig: Sig, a: Tm, b: Tm) -> bool
    decreases a,
{
    match (a, b) {
        (Tm::Int(x), Tm::Int(y)) => x != y,
        (Tm::Bool(x), Tm::Bool(y)) => x != y,
        (Tm::App(Head::Symbol(c), xs), Tm::App(Head::Symbol(d), ys)) => {
            is_ctor(sig, c) && is_ctor(sig, d) && (c != d || are_distinct_list(sig, xs, ys))
        }
        _ => false,
    }
}

/// Lean's `areDistinctList`.
pub open spec fn are_distinct_list(sig: Sig, xs: Seq<Tm>, ys: Seq<Tm>) -> bool
    decreases xs,
{
    if xs.len() > 0 && ys.len() > 0 {
        are_distinct(sig, xs[0], ys[0]) || are_distinct_list(sig, xs.drop_first(), ys.drop_first())
    } else {
        false
    }
}

/// Lean's `distinctValues`.
pub open spec fn distinct_values(sig: Sig, args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 2 && are_distinct(sig, args[0], args[1]) {
        Some(tm_not(tm_eq(args[0], args[1])))
    } else {
        None
    }
}

/// `xᵢ ≠ yⱼ` for one `x` against a list, as Lean's `xs.map (fun y => .not (.eq x y))`.
pub open spec fn differing_from(x: Tm, ys: Seq<Tm>) -> Seq<Tm> {
    ys.map_values(|y: Tm| tm_not(tm_eq(x, y)))
}

/// Lean's `differingPairs`.
pub open spec fn differing_pairs(xs: Seq<Tm>) -> Seq<Tm>
    decreases xs.len(),
{
    if xs.len() == 0 {
        seq![]
    } else {
        differing_from(xs[0], xs.drop_first()) + differing_pairs(xs.drop_first())
    }
}

/// Lean's `distinctElim`.
pub open spec fn distinct_elim(args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && is_eq(args[0]) && is_op(eq_left(args[0]), Op::Distinct)
        && and_of(differing_pairs(eq_left(args[0])->App_1)) == eq_right(args[0]) {
        Some(args[0])
    } else {
        None
    }
}

// ---- Checker/Rules/Clauses.lean: flattening ----

/// Lean's `flattenOr` and `flattenAnd`, as a set of what they list: `sameMembers` only asks that.
pub open spec fn flatten(op: Op, identity: bool, t: Tm) -> Set<Tm>
    decreases t,
{
    if t == Tm::Bool(identity) {
        Set::empty()
    } else {
        match t {
            Tm::App(Head::Op(found), ls) if found == op => flatten_list(op, identity, ls),
            _ => Set::empty().insert(t),
        }
    }
}

/// Lean's `flattenOrList` and `flattenAndList`, as a set.
pub open spec fn flatten_list(op: Op, identity: bool, ts: Seq<Tm>) -> Set<Tm>
    decreases ts,
{
    if ts.len() == 0 {
        Set::empty()
    } else {
        flatten(op, identity, ts[0]).union(flatten_list(op, identity, ts.drop_first()))
    }
}

/// Lean's `sameUnderAci`.
pub open spec fn same_under_aci(a: Tm, b: Tm) -> bool {
    ((is_op(a, Op::And) || is_op(b, Op::And)) && flatten(Op::And, true, a) == flatten(Op::And, true, b))
        || ((is_op(a, Op::Or) || is_op(b, Op::Or)) && flatten(Op::Or, false, a) == flatten(Op::Or, false, b))
}

/// Lean's `aciNorm`.
pub open spec fn aci_norm(sig: Sig, args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && is_eq(args[0]) && sort_of(sig, eq_left(args[0])) == Some(BOOL)
        && same_under_aci(eq_left(args[0]), eq_right(args[0])) {
        Some(args[0])
    } else {
        None
    }
}

/// Lean's `absorb`.
pub open spec fn absorb(args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && is_eq(args[0]) && (
        (eq_right(args[0]) == Tm::Bool(false) && is_op(eq_left(args[0]), Op::And)
            && flatten(Op::And, true, eq_left(args[0])).contains(Tm::Bool(false)))
        || (eq_right(args[0]) == Tm::Bool(true) && is_op(eq_left(args[0]), Op::Or)
            && flatten(Op::Or, false, eq_left(args[0])).contains(Tm::Bool(true)))
    ) {
        Some(args[0])
    } else {
        None
    }
}

// ---- Checker/Rules/Quantifiers.lean ----

/// `t` is `(forall ..)`.
pub open spec fn is_forall(t: Tm) -> bool {
    t is Quant && t->Quant_0 == Quantifier::Forall
}

/// Lean's `fitsVars`.
pub open spec fn fits_vars(sig: Sig, vs: Seq<V>, ts: Seq<Tm>) -> bool {
    vs.len() == ts.len() && forall|i: int| 0 <= i < vs.len() ==> sort_of(sig, #[trigger] ts[i]) == Some(vs[i].sort)
}

/// Lean's `instantiate`.
pub open spec fn instantiate(sig: Sig, ps: Seq<Tm>, args: Seq<Tm>) -> Option<Tm> {
    if ps.len() == 1 && args.len() == 1 && is_forall(ps[0]) && is_list(args[0])
        && fits_vars(sig, ps[0]->Quant_1, args[0]->App_1) && distinct_vars(ps[0]->Quant_1) {
        subst(zip_subst(ps[0]->Quant_1, args[0]->App_1), *ps[0]->Quant_2)
    } else {
        None
    }
}

/// Lean's `witnessesOf`.
pub open spec fn witnesses_of(q: Tm, count: nat) -> Seq<Tm> {
    Seq::new(count, |i: int| Tm::Witness(Box::new(q), i as nat))
}

/// Lean's `skolemize`.
pub open spec fn skolemize(ps: Seq<Tm>) -> Option<Tm> {
    if ps.len() == 1 && ps[0] is App && ps[0]->App_0 == Head::Op(Op::Not) && ps[0]->App_1.len() == 1
        && is_forall(under_not(ps[0])) && free_vars(under_not(ps[0])).len() == 0 {
        let q = under_not(ps[0]);
        subst(zip_subst(q->Quant_1, witnesses_of(q, q->Quant_1.len())), tm_not(*q->Quant_2))
    } else {
        None
    }
}

/// Lean's `skolemIntro`.
pub open spec fn skolem_intro(args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && args[0] is App && args[0]->App_0 == Head::Purify && args[0]->App_1.len() == 1 {
        Some(tm_eq(args[0], args[0]->App_1[0]))
    } else {
        None
    }
}

/// Lean's `existsElim`.
pub open spec fn exists_elim(args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && is_eq(args[0]) && eq_left(args[0]) is Quant && eq_left(args[0])->Quant_0 == Quantifier::Exists {
        let q = eq_left(args[0]);
        if eq_right(args[0]) == tm_not(Tm::Quant(Quantifier::Forall, q->Quant_1, Box::new(tm_not(*q->Quant_2)))) {
            Some(args[0])
        } else {
            None
        }
    } else {
        None
    }
}

/// `f` under `forall vs`, as Lean's `.forall_ vs`.
pub open spec fn each_forall(vs: Seq<V>, fs: Seq<Tm>) -> Seq<Tm> {
    fs.map_values(|f: Tm| Tm::Quant(Quantifier::Forall, vs, Box::new(f)))
}

/// Lean's `quantMiniscopeAnd`.
pub open spec fn quant_miniscope_and(args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && is_eq(args[0]) && is_forall(eq_left(args[0])) && is_op(*eq_left(args[0])->Quant_2, Op::And) {
        let q = eq_left(args[0]);
        if eq_right(args[0]) == tm_and(each_forall(q->Quant_1, (*q->Quant_2)->App_1)) {
            Some(args[0])
        } else {
            None
        }
    } else {
        None
    }
}

/// Lean's `firstLiteral`.
pub open spec fn first_literal(body: Tm) -> (Tm, Tm) {
    if is_op(body, Op::Or) && body->App_1.len() >= 1 {
        (body->App_1[0], clause_of(body->App_1.drop_first()))
    } else {
        (body, Tm::Bool(false))
    }
}

/// Lean's `quantVarElimEq`.
pub open spec fn quant_var_elim_eq(sig: Sig, args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && is_eq(args[0]) && is_forall(eq_left(args[0])) && eq_left(args[0])->Quant_1.len() == 1 {
        let x = eq_left(args[0])->Quant_1[0];
        let (disequality, remaining) = first_literal(*eq_left(args[0])->Quant_2);
        if is_not_of(disequality, Op::Eq) && is_eq(under_not(disequality)) {
            let t = eq_right(under_not(disequality));
            if eq_left(under_not(disequality)) == Tm::Var(x) && !has_free(x, t) && sort_of(sig, t) == Some(x.sort)
                && subst(Map::empty().insert(x, t), remaining) == Some(eq_right(args[0])) {
                Some(args[0])
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    }
}

/// Lean's `renameVar`.
pub open spec fn rename_var(rho: Map<V, V>, v: V) -> V {
    if rho.contains_key(v) { rho[v] } else { v }
}

/// Lean's `renamed`.
pub open spec fn renamed(rho: Map<V, V>, t: Tm) -> Option<Tm>
    decreases t,
{
    match t {
        Tm::Var(v) => Some(Tm::Var(rename_var(rho, v))),
        Tm::Bool(_) | Tm::Int(_) | Tm::Witness(..) => Some(t),
        Tm::App(head, args) => match renamed_list(rho, args) {
            Some(ts) => Some(Tm::App(head, ts)),
            None => None,
        },
        Tm::Quant(q, vs, body) => {
            if exists|v: V, x: V| #[trigger] vs.contains(v) && #[trigger] rho.contains_key(x) && rho[x] == v {
                None
            } else {
                match renamed(rho, *body) {
                    Some(b) => Some(Tm::Quant(q, vs.map_values(|v: V| rename_var(rho, v)), Box::new(b))),
                    None => None,
                }
            }
        }
    }
}

/// Lean's `renamedList`.
pub open spec fn renamed_list(rho: Map<V, V>, ts: Seq<Tm>) -> Option<Seq<Tm>>
    decreases ts,
{
    if ts.len() == 0 {
        Some(seq![])
    } else {
        match (renamed(rho, ts[0]), renamed_list(rho, ts.drop_first())) {
            (Some(t), Some(rest)) => Some(seq![t] + rest),
            _ => None,
        }
    }
}

/// Lean's `fs.zip gs`, and its `lookup`: the first entry for a variable counts.
pub open spec fn zip_vars(fs: Seq<V>, gs: Seq<V>) -> Map<V, V>
    decreases fs.len(),
{
    if fs.len() == 0 || gs.len() == 0 {
        Map::empty()
    } else {
        zip_vars(fs.drop_first(), gs.drop_first()).insert(fs[0], gs[0])
    }
}

/// Lean's `renames`.
pub open spec fn renames(fs: Seq<V>, gs: Seq<V>, t: Tm) -> bool {
    &&& fs.len() == gs.len()
    &&& forall|i: int| 0 <= i < fs.len() ==> #[trigger] fs[i].sort == gs[i].sort
    &&& distinct_vars(fs)
    &&& distinct_vars(gs)
    &&& forall|i: int| 0 <= i < fs.len() ==> !has_free(#[trigger] fs[i], t)
    &&& forall|i: int| 0 <= i < gs.len() ==> !has_free(#[trigger] gs[i], t)
}

/// Lean's `alphaEquiv`.
pub open spec fn alpha_equiv(args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 3 && is_list(args[1]) && is_list(args[2]) && all_vars(args[1]->App_1) && all_vars(args[2]->App_1) {
        let fs = vars_of(args[1]->App_1);
        let gs = vars_of(args[2]->App_1);
        if renames(fs, gs, args[0]) {
            match renamed(zip_vars(fs, gs), args[0]) {
                Some(other) => Some(tm_eq(args[0], other)),
                None => None,
            }
        } else {
            None
        }
    } else {
        None
    }
}

/// Lean's `(Term.hasFree · f)`.
pub open spec fn free_in(f: Tm) -> spec_fn(V) -> bool {
    |v: V| has_free(v, f)
}

/// Lean's `withoutUnused`.
pub open spec fn without_unused(q: Quantifier, vs: Seq<V>, f: Tm) -> Tm {
    let used = vs.filter(free_in(f));
    if used.len() == 0 { f } else { Tm::Quant(q, used, Box::new(f)) }
}

/// Lean's `quantUnusedVars`.
pub open spec fn quant_unused_vars(args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && is_eq(args[0]) && eq_left(args[0]) is Quant {
        let q = eq_left(args[0]);
        if eq_right(args[0]) == without_unused(q->Quant_0, q->Quant_1, *q->Quant_2) {
            Some(args[0])
        } else {
            None
        }
    } else {
        None
    }
}

/// Lean's `mergedPrenex`.
pub open spec fn merged_prenex(q: Quantifier, t: Tm) -> (Seq<V>, Tm)
    decreases t,
{
    match t {
        Tm::Quant(p, vs, f) => {
            if p == q {
                (vs + merged_prenex(q, *f).0, merged_prenex(q, *f).1)
            } else {
                (seq![], t)
            }
        }
        _ => (seq![], t),
    }
}

/// Lean's `quantMergePrenex`.
pub open spec fn quant_merge_prenex(args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && is_eq(args[0]) && eq_left(args[0]) is Quant {
        let q = eq_left(args[0]);
        let merged = merged_prenex(q->Quant_0, *q->Quant_2);
        if eq_right(args[0]) == Tm::Quant(q->Quant_0, q->Quant_1 + merged.0, Box::new(merged.1)) {
            Some(args[0])
        } else {
            None
        }
    } else {
        None
    }
}

// ---- Checker/Rules/Datatypes.lean ----

/// Lean's `dtSplit`.
pub open spec fn dt_split(sig: Sig, args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && sort_of(sig, args[0]) is Some {
        let s = sort_of(sig, args[0])->0;
        match sort_node_of(sig, s) {
            Some(SortNode::Datatype(_)) => {
                Some(clause_of(ctors_of(sig, s).map_values(|c: NameId| Tm::App(Head::Is(c), seq![args[0]]))))
            }
            _ => None,
        }
    } else {
        None
    }
}

/// The selectors of a constructor, which is what Lean's `.field d c i` names at each `i`.
pub open spec fn selectors_of(sig: Sig, c: NameId) -> Seq<NameId> {
    sig.symbols[c]->selectors@
}

/// The datatype of a constructor, which Lean's `Head.ctor d c` says outright.
pub open spec fn ctor_datatype(sig: Sig, c: NameId) -> SortId {
    match sig.symbols[c] {
        Symbol::Constructor { datatype, .. } => datatype,
        Symbol::Function { result, .. } => result,
        Symbol::Selector { datatype, .. } => datatype,
    }
}

/// `t` is `(is c x)`.
pub open spec fn is_tester(t: Tm) -> bool {
    t is App && t->App_0 is Is && t->App_1.len() == 1
}

/// Lean's `fieldReads`: a selector of `c` over `x`, for each of its fields.
pub open spec fn field_reads(selectors: Seq<NameId>, x: Tm) -> Seq<Tm> {
    selectors.map_values(|s: NameId| Tm::App(Head::Symbol(s), seq![x]))
}

/// Lean's `dtInst`.
pub open spec fn dt_inst(sig: Sig, args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && is_eq(args[0]) && is_tester(eq_left(args[0])) {
        let c = eq_left(args[0])->App_0->Is_0;
        let x = eq_left(args[0])->App_1[0];
        if is_ctor(sig, c) && sort_of(sig, x) == Some(ctor_datatype(sig, c))
            && eq_right(args[0]) == tm_eq(x, Tm::App(Head::Symbol(c), field_reads(selectors_of(sig, c), x))) {
            Some(args[0])
        } else {
            None
        }
    } else {
        None
    }
}

/// `t` is a call of a constructor.
pub open spec fn is_ctor_call(sig: Sig, t: Tm) -> bool {
    t is App && t->App_0 is Symbol && is_ctor(sig, t->App_0->Symbol_0)
}

/// Lean's `dtCollapseSelector`. Its `.field d c i` over a term of constructor `c'`, with `c' = c`, is the `i`th
/// selector of `c'`: a name is one selector of one constructor, which is what Lean's `Signature` can say.
pub open spec fn dt_collapse_selector(sig: Sig, args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && is_eq(args[0]) && eq_left(args[0]) is App && eq_left(args[0])->App_0 is Symbol
        && eq_left(args[0])->App_1.len() == 1 && is_ctor_call(sig, eq_left(args[0])->App_1[0]) {
        let selector = eq_left(args[0])->App_0->Symbol_0;
        let built = eq_left(args[0])->App_1[0];
        if exists|i: int| 0 <= i < built->App_1.len() && 0 <= i < selectors_of(sig, built->App_0->Symbol_0).len()
            && selectors_of(sig, built->App_0->Symbol_0)[i] == selector
            && #[trigger] built->App_1[i] == eq_right(args[0]) {
            Some(args[0])
        } else {
            None
        }
    } else {
        None
    }
}

/// Lean's `dtCollapseTester`.
pub open spec fn dt_collapse_tester(sig: Sig, args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && is_eq(args[0]) && is_tester(eq_left(args[0])) && is_ctor_call(sig, eq_left(args[0])->App_1[0])
        && eq_right(args[0]) is Bool {
        let c = eq_left(args[0])->App_0->Is_0;
        let k = eq_left(args[0])->App_1[0]->App_0->Symbol_0;
        if eq_right(args[0])->Bool_0 == (k == c) { Some(args[0]) } else { None }
    } else {
        None
    }
}

/// Lean's `equationsBetween`.
pub open spec fn equations_between(xs: Seq<Tm>, ys: Seq<Tm>) -> Option<Seq<Tm>>
    decreases xs.len(),
{
    if xs.len() == 0 && ys.len() == 0 {
        Some(seq![])
    } else if xs.len() > 0 && ys.len() > 0 {
        match equations_between(xs.drop_first(), ys.drop_first()) {
            Some(eqs) => Some(seq![tm_eq(xs[0], ys[0])] + eqs),
            None => None,
        }
    } else {
        None
    }
}

/// Lean's `dtConsEq`.
pub open spec fn dt_cons_eq(sig: Sig, args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && is_eq(args[0]) && is_eq(eq_left(args[0]))
        && is_ctor_call(sig, eq_left(eq_left(args[0]))) && is_ctor_call(sig, eq_right(eq_left(args[0])))
        && eq_left(eq_left(args[0]))->App_0 == eq_right(eq_left(args[0]))->App_0 {
        match equations_between(eq_left(eq_left(args[0]))->App_1, eq_right(eq_left(args[0]))->App_1) {
            Some(eqs) => if and_of(eqs) == eq_right(args[0]) { Some(args[0]) } else { None },
            None => None,
        }
    } else {
        None
    }
}

/// Lean's `dtConsEqClash`.
pub open spec fn dt_cons_eq_clash(sig: Sig, args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && is_eq(args[0]) && is_eq(eq_left(args[0])) && eq_right(args[0]) == Tm::Bool(false)
        && are_distinct(sig, eq_left(eq_left(args[0])), eq_right(eq_left(args[0]))) {
        Some(args[0])
    } else {
        None
    }
}

// ---- Checker/Proof.lean: `.lemma` ----

/// What `.lemma` concludes of what another accepted proof refuted.
pub open spec fn lemma_conclusion(refuted: Seq<Tm>) -> Tm {
    tm_not(and_of(refuted))
}

// ---- Checker/Rules/Evaluate.lean: `evaluate` ----

/// Lean's `Literal`.
pub ghost enum Literal {
    Bool(bool),
    Int(int),
}

/// Lean's `Literal.toTerm`.
pub open spec fn literal_term(l: Literal) -> Tm {
    match l {
        Literal::Bool(b) => Tm::Bool(b),
        Literal::Int(n) => Tm::Int(n),
    }
}

/// Lean's `ls.mapM Literal.asBool?`, and then `bs.all id`.
pub open spec fn all_true(ls: Seq<Literal>) -> Option<bool>
    decreases ls.len(),
{
    if ls.len() == 0 {
        Some(true)
    } else {
        match (ls[0], all_true(ls.drop_first())) {
            (Literal::Bool(b), Some(rest)) => Some(b && rest),
            _ => None,
        }
    }
}

/// Lean's `ls.mapM Literal.asBool?`, and then `bs.any id`.
pub open spec fn any_true(ls: Seq<Literal>) -> Option<bool>
    decreases ls.len(),
{
    if ls.len() == 0 {
        Some(false)
    } else {
        match (ls[0], any_true(ls.drop_first())) {
            (Literal::Bool(b), Some(rest)) => Some(b || rest),
            _ => None,
        }
    }
}

/// Lean's `ls.mapM Literal.asInt?`, and then `ns.foldr (· + ·) 0`.
pub open spec fn sum_of(ls: Seq<Literal>) -> Option<int>
    decreases ls.len(),
{
    if ls.len() == 0 {
        Some(0)
    } else {
        match (ls[0], sum_of(ls.drop_first())) {
            (Literal::Int(n), Some(rest)) => Some(n + rest),
            _ => None,
        }
    }
}

/// Lean's `ls.mapM Literal.asInt?`, and then `ns.foldr (· * ·) 1`.
pub open spec fn product_of(ls: Seq<Literal>) -> Option<int>
    decreases ls.len(),
{
    if ls.len() == 0 {
        Some(1)
    } else {
        match (ls[0], product_of(ls.drop_first())) {
            (Literal::Int(n), Some(rest)) => Some(n * rest),
            _ => None,
        }
    }
}

/// Lean's `literalsApplied`.
pub open spec fn literals_applied(head: Head, ls: Seq<Literal>) -> Option<Literal> {
    match head {
        Head::Op(op) => match op {
            Op::Not => if ls.len() == 1 && ls[0] is Bool { Some(Literal::Bool(!ls[0]->Bool_0)) } else { None },
            Op::And => match all_true(ls) { Some(b) => Some(Literal::Bool(b)), None => None },
            Op::Or => match any_true(ls) { Some(b) => Some(Literal::Bool(b)), None => None },
            Op::Implies => if ls.len() == 2 && ls[0] is Bool && ls[1] is Bool {
                Some(Literal::Bool(!ls[0]->Bool_0 || ls[1]->Bool_0))
            } else {
                None
            },
            Op::Xor => if ls.len() == 2 && ls[0] is Bool && ls[1] is Bool {
                Some(Literal::Bool(ls[0]->Bool_0 != ls[1]->Bool_0))
            } else {
                None
            },
            Op::Eq => if ls.len() == 2 { Some(Literal::Bool(ls[0] == ls[1])) } else { None },
            Op::Add => match sum_of(ls) { Some(n) => Some(Literal::Int(n)), None => None },
            Op::Mul => match product_of(ls) { Some(n) => Some(Literal::Int(n)), None => None },
            Op::Neg => if ls.len() == 1 && ls[0] is Int { Some(Literal::Int(-ls[0]->Int_0)) } else { None },
            Op::Sub => if ls.len() == 2 && ls[0] is Int && ls[1] is Int {
                Some(Literal::Int(ls[0]->Int_0 - ls[1]->Int_0))
            } else {
                None
            },
            Op::Lt => if ls.len() == 2 && ls[0] is Int && ls[1] is Int {
                Some(Literal::Bool(ls[0]->Int_0 < ls[1]->Int_0))
            } else {
                None
            },
            Op::Le => if ls.len() == 2 && ls[0] is Int && ls[1] is Int {
                Some(Literal::Bool(ls[0]->Int_0 <= ls[1]->Int_0))
            } else {
                None
            },
            Op::Gt => if ls.len() == 2 && ls[0] is Int && ls[1] is Int {
                Some(Literal::Bool(ls[0]->Int_0 > ls[1]->Int_0))
            } else {
                None
            },
            Op::Ge => if ls.len() == 2 && ls[0] is Int && ls[1] is Int {
                Some(Literal::Bool(ls[0]->Int_0 >= ls[1]->Int_0))
            } else {
                None
            },
            _ => None,
        },
        _ => None,
    }
}

/// Lean's `workedOut`, with `workedOutIte` and `workedOutBranch`.
pub open spec fn worked_out(t: Tm) -> Option<Literal>
    decreases t,
{
    match t {
        Tm::Bool(b) => Some(Literal::Bool(b)),
        Tm::Int(n) => Some(Literal::Int(n)),
        Tm::App(Head::Op(Op::Ite), args) => {
            if args.len() == 3 {
                match worked_out(args[0]) {
                    Some(Literal::Bool(pick)) => if pick { worked_out(args[1]) } else { worked_out(args[2]) },
                    _ => None,
                }
            } else {
                None
            }
        }
        Tm::App(head, args) => match worked_out_list(args) {
            Some(ls) => literals_applied(head, ls),
            None => None,
        },
        _ => None,
    }
}

/// Lean's `workedOutList`.
pub open spec fn worked_out_list(ts: Seq<Tm>) -> Option<Seq<Literal>>
    decreases ts,
{
    if ts.len() == 0 {
        Some(seq![])
    } else {
        match (worked_out(ts[0]), worked_out_list(ts.drop_first())) {
            (Some(l), Some(ls)) => Some(seq![l] + ls),
            _ => None,
        }
    }
}

/// Lean's `evaluate`.
pub open spec fn evaluate(args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 {
        match worked_out(args[0]) {
            Some(l) => Some(tm_eq(args[0], literal_term(l))),
            None => None,
        }
    } else {
        None
    }
}

// ---- Checker/Rules/Arithmetic.lean: what is not a normal form ----

/// `t` is an application of this operator to two terms.
pub open spec fn is_binary(t: Tm, op: Op) -> bool {
    is_op(t, op) && t->App_1.len() == 2
}

/// Lean's `sumOfBounds`.
pub open spec fn sum_of_bounds(ps: Seq<Tm>) -> Option<(bool, Seq<Tm>, Seq<Tm>)>
    decreases ps.len(),
{
    if ps.len() == 0 {
        Some((false, seq![], seq![]))
    } else {
        match sum_of_bounds(ps.drop_first()) {
            Some((strict, lefts, rights)) => {
                let (a, b) = (ps[0]->App_1[0], ps[0]->App_1[1]);
                if is_binary(ps[0], Op::Lt) {
                    Some((true, seq![a] + lefts, seq![b] + rights))
                } else if is_binary(ps[0], Op::Le) || is_binary(ps[0], Op::Eq) {
                    Some((strict, seq![a] + lefts, seq![b] + rights))
                } else {
                    None
                }
            }
            None => None,
        }
    }
}

/// `(+ ts)`.
pub open spec fn tm_add(ts: Seq<Tm>) -> Tm {
    Tm::App(Head::Op(Op::Add), ts)
}

/// `(* ts)`.
pub open spec fn tm_mul(ts: Seq<Tm>) -> Tm {
    Tm::App(Head::Op(Op::Mul), ts)
}

/// Lean's `arithSumUb`.
pub open spec fn arith_sum_ub(ps: Seq<Tm>) -> Option<Tm> {
    match sum_of_bounds(ps) {
        Some((strict, lefts, rights)) => Some(Tm::App(
            Head::Op(if strict { Op::Lt } else { Op::Le }),
            seq![tm_add(lefts), tm_add(rights)],
        )),
        None => None,
    }
}

/// Which relation `op` becomes when both sides are multiplied by a number of this sign.
pub open spec fn turned(op: Op, pos: bool) -> Option<Op> {
    match op {
        Op::Eq => Some(Op::Eq),
        Op::Lt => Some(if pos { Op::Lt } else { Op::Gt }),
        Op::Le => Some(if pos { Op::Le } else { Op::Ge }),
        Op::Gt => Some(if pos { Op::Gt } else { Op::Lt }),
        Op::Ge => Some(if pos { Op::Ge } else { Op::Le }),
        _ => None,
    }
}

/// Lean's `scaledRelation`.
pub open spec fn scaled_relation(pos: bool, k: Tm, t: Tm) -> Option<Tm> {
    if t is App && t->App_0 is Op && t->App_1.len() == 2 {
        match turned(t->App_0->Op_0, pos) {
            Some(op) => Some(Tm::App(Head::Op(op), seq![tm_mul(seq![k, t->App_1[0]]), tm_mul(seq![k, t->App_1[1]])])),
            None => None,
        }
    } else {
        None
    }
}

/// Lean's `arithMultPos` and `arithMultNeg`.
pub open spec fn arith_mult(pos: bool, args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 2 {
        match scaled_relation(pos, args[0], args[1]) {
            Some(g) => Some(tm_implies(
                tm_and(seq![Tm::App(Head::Op(if pos { Op::Gt } else { Op::Lt }), seq![args[0], Tm::Int(0)]), args[1]]),
                g,
            )),
            None => None,
        }
    } else {
        None
    }
}

/// Lean's `intTightUb` and `intTightLb`.
pub open spec fn int_tight(upper: bool, ps: Seq<Tm>) -> Option<Tm> {
    if ps.len() == 1 && is_binary(ps[0], if upper { Op::Lt } else { Op::Gt }) && ps[0]->App_1[1] is Int {
        let t = ps[0]->App_1[1]->Int_0;
        if upper {
            Some(Tm::App(Head::Op(Op::Le), seq![ps[0]->App_1[0], Tm::Int(t - 1)]))
        } else {
            Some(Tm::App(Head::Op(Op::Ge), seq![ps[0]->App_1[0], Tm::Int(t + 1)]))
        }
    } else {
        None
    }
}

/// Lean's `relationDenied`.
pub open spec fn relation_denied(t: Tm) -> Option<(Op, Tm, Tm)> {
    if is_binary(t, Op::Ge) {
        Some((Op::Lt, t->App_1[0], t->App_1[1]))
    } else if is_binary(t, Op::Le) {
        Some((Op::Gt, t->App_1[0], t->App_1[1]))
    } else if is_op(t, Op::Not) && t->App_1.len() == 1 {
        let u = under_not(t);
        if is_binary(u, Op::Eq) {
            Some((Op::Eq, u->App_1[0], u->App_1[1]))
        } else if is_binary(u, Op::Lt) {
            Some((Op::Lt, u->App_1[0], u->App_1[1]))
        } else if is_binary(u, Op::Gt) {
            Some((Op::Gt, u->App_1[0], u->App_1[1]))
        } else {
            None
        }
    } else {
        None
    }
}

/// Lean's `thirdRelation`.
pub open spec fn third_relation(r: Op, s: Op) -> Option<Op> {
    if r == Op::Eq && s == Op::Lt {
        Some(Op::Gt)
    } else if r == Op::Eq && s == Op::Gt {
        Some(Op::Lt)
    } else if r == Op::Lt && s == Op::Gt {
        Some(Op::Eq)
    } else {
        None
    }
}

/// Lean's `arithTrichotomy`.
pub open spec fn arith_trichotomy(ps: Seq<Tm>) -> Option<Tm> {
    if ps.len() == 2 {
        match (relation_denied(ps[0]), relation_denied(ps[1])) {
            (Some((r, a, b)), Some((s, c, d))) => {
                if a == c && b == d {
                    match third_relation(r, s) {
                        Some(t) => Some(Tm::App(Head::Op(t), seq![a, b])),
                        None => None,
                    }
                } else {
                    None
                }
            }
            _ => None,
        }
    } else {
        None
    }
}

/// Lean's `intGeqScaled`.
pub open spec fn int_geq_scaled(sig: Sig, args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && is_eq(args[0]) && is_binary(eq_left(args[0]), Op::Ge) && is_binary(eq_right(args[0]), Op::Ge)
        && is_binary(eq_left(args[0])->App_1[0], Op::Mul) && eq_left(args[0])->App_1[0]->App_1[0] is Int
        && eq_left(args[0])->App_1[1] is Int && eq_right(args[0])->App_1[1] is Int {
        let c = eq_left(args[0])->App_1[0]->App_1[0]->Int_0;
        let x = eq_left(args[0])->App_1[0]->App_1[1];
        let k = eq_left(args[0])->App_1[1]->Int_0;
        let n = eq_right(args[0])->App_1[1]->Int_0;
        if eq_right(args[0])->App_1[0] == x && k <= c * n && c * (n - 1) < k && sort_of(sig, x) == Some(INT) {
            Some(args[0])
        } else {
            None
        }
    } else {
        None
    }
}

/// Lean's `intEqScaled`.
pub open spec fn int_eq_scaled(sig: Sig, args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 2 && is_eq(args[0]) && eq_right(args[0]) == Tm::Bool(false) && args[1] is Int
        && is_binary(eq_left(args[0]), Op::Eq)
        && is_binary(eq_left(args[0])->App_1[0], Op::Mul) && eq_left(args[0])->App_1[0]->App_1[0] is Int
        && eq_left(args[0])->App_1[1] is Int {
        let c = eq_left(args[0])->App_1[0]->App_1[0]->Int_0;
        let x = eq_left(args[0])->App_1[0]->App_1[1];
        let k = eq_left(args[0])->App_1[1]->Int_0;
        let n = args[1]->Int_0;
        if c * n < k && k < c * (n + 1) && sort_of(sig, x) == Some(INT) {
            Some(args[0])
        } else {
            None
        }
    } else {
        None
    }
}

/// Lean's `scaledDifference`.
pub open spec fn scaled_difference(t: Tm) -> Option<(int, Tm, Tm)> {
    if is_op(t, Op::Mul) && t->App_1.len() >= 1 && t->App_1[0] is Int && t->App_1[0]->Int_0 != 0
        && (t->App_1.len() == 2 || (t->App_1.len() == 3 && t->App_1[2] == Tm::Int(1)))
        && is_binary(t->App_1[1], Op::Sub) {
        let difference = t->App_1[1];
        Some((t->App_1[0]->Int_0, difference->App_1[0], difference->App_1[1]))
    } else {
        None
    }
}

/// Lean's `relationKeptBy`.
pub open spec fn relation_kept_by(op: Op, cx: int, cy: int) -> bool {
    match op {
        Op::Lt | Op::Le | Op::Gt | Op::Ge => (cx > 0 && cy > 0) || (cx < 0 && cy < 0),
        Op::Eq => cx != 0 && cy != 0,
        _ => false,
    }
}

/// Lean's `arithPolyNormRel`.
pub open spec fn arith_poly_norm_rel(sig: Sig, ps: Seq<Tm>, args: Seq<Tm>) -> Option<Tm> {
    if ps.len() == 1 && args.len() == 1 && is_eq(ps[0]) && is_eq(args[0]) {
        let left = eq_left(args[0]);
        let right = eq_right(args[0]);
        match (scaled_difference(eq_left(ps[0])), scaled_difference(eq_right(ps[0]))) {
            (Some((cx, x1, x2)), Some((cy, y1, y2))) => {
                if left is App && right is App && left->App_0 is Op && left->App_0 == right->App_0
                    && left->App_1 == seq![x1, x2] && right->App_1 == seq![y1, y2]
                    && relation_kept_by(left->App_0->Op_0, cx, cy)
                    && sort_of(sig, x1) == Some(INT) && sort_of(sig, x2) == Some(INT)
                    && sort_of(sig, y1) == Some(INT) && sort_of(sig, y2) == Some(INT) {
                    Some(args[0])
                } else {
                    None
                }
            }
            _ => None,
        }
    } else {
        None
    }
}

// ---- Checker/Rules/Schema.lean, and how `translate/rows_from_table.py` reads a row's text ----

/// Lean's `Kind`, as `KINDS` in `rows_from_table.py` takes it from a row's word. `List` is what
/// `Checker/Rules/Lists.lean` writes out by hand: a Boolean the row spreads into the list it is written in.
pub ghost enum RowKind {
    Bool,
    Int,
    Any,
    Array,
    Index,
    List,
}

/// `KINDS` in `rows_from_table.py`.
pub open spec fn kind_named(word: Seq<char>) -> Option<RowKind> {
    if word == "Bool"@ {
        Some(RowKind::Bool)
    } else if word == "Int"@ {
        Some(RowKind::Int)
    } else if word == "Any"@ || word == "Element"@ {
        Some(RowKind::Any)
    } else if word == "Array"@ {
        Some(RowKind::Array)
    } else if word == "Index"@ {
        Some(RowKind::Index)
    } else if word == "List"@ {
        Some(RowKind::List)
    } else {
        None
    }
}

/// This word is a variable of the row.
pub open spec fn is_row_var<'r>(vars: Seq<(&'r str, RowKind)>, word: &'r str) -> bool {
    exists|i: int| 0 <= i < vars.len() && #[trigger] vars[i].0 == word
}

/// This word is a variable of the row that is a `List`.
pub open spec fn is_list_var<'r>(vars: Seq<(&'r str, RowKind)>, word: &'r str) -> bool {
    exists|i: int| 0 <= i < vars.len() && #[trigger] vars[i].0 == word && vars[i].1 == RowKind::List
}

/// A shape, which is Lean's `Term` holding `rowVar`s, no quantifier and no witness. `Singleton` is the
/// `singleton_elim` the list rows write, which `andOfList` and `orOfList` are in Lean.
pub ghost enum Shape<'r> {
    Var(&'r str),
    Bool(bool),
    Int(int),
    App(Op, Seq<Shape<'r>>),
    Singleton(Box<Shape<'r>>),
}

/// `lean_term` in `rows_from_table.py`: what a row's text says, given which words are its variables.
pub open spec fn shape_of<'r>(e: Sexp<'r>, vars: Seq<(&'r str, RowKind)>) -> Option<Shape<'r>>
    decreases e,
{
    match e {
        Sexp::Word(word) => {
            if is_row_var(vars, word) {
                Some(Shape::Var(word))
            } else if word@ == "true"@ {
                Some(Shape::Bool(true))
            } else if word@ == "false"@ {
                Some(Shape::Bool(false))
            } else if word@ == "0"@ {
                Some(Shape::Int(0))
            } else if word@ == "1"@ {
                Some(Shape::Int(1))
            } else {
                None
            }
        }
        Sexp::Quoted(_) => None,
        Sexp::List(items) => {
            if items@.len() >= 1 && items@[0] is Word {
                let head = items@[0]->Word_0;
                if head@ == "singleton_elim"@ {
                    if items@.len() == 2 {
                        match shape_of(items@[1], vars) {
                            Some(inner) => Some(Shape::Singleton(Box::new(inner))),
                            None => None,
                        }
                    } else {
                        None
                    }
                } else {
                    match (op_named(head@), shapes_of(items@.drop_first(), vars)) {
                        (Some(op), Some(shapes)) => Some(Shape::App(op, shapes)),
                        _ => None,
                    }
                }
            } else {
                None
            }
        }
    }
}

/// Each of a row's shapes.
pub open spec fn shapes_of<'r>(es: Seq<Sexp<'r>>, vars: Seq<(&'r str, RowKind)>) -> Option<Seq<Shape<'r>>>
    decreases es,
{
    if es.len() == 0 {
        Some(seq![])
    } else {
        match (shape_of(es[0], vars), shapes_of(es.drop_first(), vars)) {
            (Some(s), Some(rest)) => Some(seq![s] + rest),
            _ => None,
        }
    }
}

/// Lean's `Row`.
pub ghost struct RowText<'r> {
    pub vars: Seq<(&'r str, RowKind)>,
    pub premises: Seq<Shape<'r>>,
    pub args: Seq<Shape<'r>>,
    pub conclusion: Shape<'r>,
}

/// A row's variables with their kinds, from its text.
pub open spec fn vars_of_row<'r>(es: Seq<Sexp<'r>>) -> Option<Seq<(&'r str, RowKind)>>
    decreases es.len(),
{
    if es.len() == 0 {
        Some(seq![])
    } else {
        match (es[0], vars_of_row(es.drop_first())) {
            (Sexp::List(items), Some(rest)) => {
                if items@.len() == 2 && items@[0] is Word && items@[1] is Word {
                    match kind_named(items@[1]->Word_0@) {
                        Some(kind) => Some(seq![(items@[0]->Word_0, kind)] + rest),
                        None => None,
                    }
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

/// Lean's `Row`, from a row's text.
pub open spec fn row_of<'r>(vars: Seq<Sexp<'r>>, premises: Seq<Sexp<'r>>, args: Seq<Sexp<'r>>, conclusions: Seq<Sexp<'r>>) -> Option<RowText<'r>> {
    match vars_of_row(vars) {
        Some(vs) => {
            match (shapes_of(premises, vs), shapes_of(args, vs)) {
                (Some(ps), Some(rs)) => {
                    if conclusions.len() == 1 {
                        match shape_of(conclusions[0], vs) {
                            Some(c) => Some(RowText { vars: vs, premises: ps, args: rs, conclusion: c }),
                            None => None,
                        }
                    } else {
                        None
                    }
                }
                _ => None,
            }
        }
        None => None,
    }
}

/// Lean's `matchShape`. Lean's `Matching` is a list that never holds a variable twice, so it is a map here.
pub open spec fn match_shape<'r>(shape: Shape<'r>, t: Tm, sigma: Map<&'r str, Tm>) -> Option<Map<&'r str, Tm>>
    decreases shape,
{
    match shape {
        Shape::Var(x) => {
            if sigma.contains_key(x) {
                if sigma[x] == t { Some(sigma) } else { None }
            } else {
                Some(sigma.insert(x, t))
            }
        }
        Shape::Bool(a) => if t == Tm::Bool(a) { Some(sigma) } else { None },
        Shape::Int(a) => if t == Tm::Int(a) { Some(sigma) } else { None },
        Shape::App(op, shapes) => {
            if t is App && t->App_0 == Head::Op(op) { match_shapes(shapes, t->App_1, sigma) } else { None }
        }
        Shape::Singleton(_) => None,
    }
}

/// Lean's `matchShapes`.
pub open spec fn match_shapes<'r>(shapes: Seq<Shape<'r>>, ts: Seq<Tm>, sigma: Map<&'r str, Tm>) -> Option<Map<&'r str, Tm>>
    decreases shapes,
{
    if shapes.len() == 0 && ts.len() == 0 {
        Some(sigma)
    } else if shapes.len() > 0 && ts.len() > 0 {
        match match_shape(shapes[0], ts[0], sigma) {
            Some(next) => match_shapes(shapes.drop_first(), ts.drop_first(), next),
            None => None,
        }
    } else {
        None
    }
}

/// What a `List` under this operator holds: Lean's `listUnderOr` and `listUnderAnd`, which no other has.
pub open spec fn list_items(op: Op, t: Tm) -> Option<Seq<Tm>> {
    match op {
        Op::And => match t {
            Tm::App(Head::Op(Op::And), zs) => Some(zs),
            Tm::Bool(true) => Some(seq![]),
            _ => None,
        },
        Op::Or => match t {
            Tm::App(Head::Op(Op::Or), zs) => Some(zs),
            Tm::Bool(false) => Some(seq![]),
            _ => None,
        },
        _ => None,
    }
}

/// What a list of no items of this operator is, if it has one.
pub open spec fn identity_of(op: Op) -> Option<Tm> {
    match op {
        Op::And => Some(Tm::Bool(true)),
        Op::Or => Some(Tm::Bool(false)),
        _ => None,
    }
}

/// What `singleton_elim` makes of a term: Lean's `andOfList` and `orOfList`.
pub open spec fn singleton_elim(t: Tm) -> Tm {
    if (is_op(t, Op::And) || is_op(t, Op::Or)) && t->App_1.len() == 1 { t->App_1[0] } else { t }
}

/// Lean's `buildShape`. Past what Lean's says of a row of data: a `List` spreads and `singleton_elim` takes a list
/// of one back, as `Lists.lean` says of the six rows that write them, and a list that ends with no item is its
/// operator's identity, which only those rows can reach.
pub open spec fn build_shape<'r>(sigma: Map<&'r str, Tm>, vars: Seq<(&'r str, RowKind)>, shape: Shape<'r>) -> Option<Tm>
    decreases shape,
{
    match shape {
        Shape::Var(x) => if sigma.contains_key(x) { Some(sigma[x]) } else { None },
        Shape::Bool(b) => Some(Tm::Bool(b)),
        Shape::Int(n) => Some(Tm::Int(n)),
        Shape::App(op, shapes) => match build_shapes(sigma, vars, op, shapes) {
            Some(ts) => if ts.len() == 0 { identity_of(op) } else { Some(Tm::App(Head::Op(op), ts)) },
            None => None,
        },
        Shape::Singleton(inner) => match build_shape(sigma, vars, *inner) {
            Some(t) => Some(singleton_elim(t)),
            None => None,
        },
    }
}

/// Lean's `buildShapes`, with what a `List` spreads into.
pub open spec fn build_shapes<'r>(sigma: Map<&'r str, Tm>, vars: Seq<(&'r str, RowKind)>, op: Op, shapes: Seq<Shape<'r>>) -> Option<Seq<Tm>>
    decreases shapes,
{
    if shapes.len() == 0 {
        Some(seq![])
    } else {
        match build_shapes(sigma, vars, op, shapes.drop_first()) {
            Some(rest) => match shapes[0] {
                Shape::Var(x) if is_list_var(vars, x) => {
                    if sigma.contains_key(x) {
                        match list_items(op, sigma[x]) {
                            Some(items) => Some(items + rest),
                            None => None,
                        }
                    } else {
                        None
                    }
                }
                _ => match build_shape(sigma, vars, shapes[0]) {
                    Some(t) => Some(seq![t] + rest),
                    None => None,
                },
            },
            None => None,
        }
    }
}

/// Lean's `Kind.fits`. A list is a Boolean.
pub open spec fn kind_fits(sig: Sig, t: Tm, kind: RowKind) -> bool {
    match kind {
        RowKind::Bool | RowKind::List => sort_of(sig, t) == Some(BOOL),
        RowKind::Int => sort_of(sig, t) == Some(INT),
        RowKind::Any => sort_of(sig, t) is Some,
        RowKind::Array => sort_of(sig, t) is Some && sort_node_of(sig, sort_of(sig, t)->0) matches Some(SortNode::Array { .. }),
        RowKind::Index => sort_of(sig, t) is Some && is_key(sig, sort_of(sig, t)->0),
    }
}

/// Lean's `Row.kindsFit`.
pub open spec fn kinds_fit<'r>(vars: Seq<(&'r str, RowKind)>, sig: Sig, sigma: Map<&'r str, Tm>) -> bool {
    forall|i: int| 0 <= i < vars.len() ==> sigma.contains_key(#[trigger] vars[i].0) && kind_fits(sig, sigma[vars[i].0], vars[i].1)
}

/// Lean's `Row.apply`.
pub open spec fn row_apply<'r>(row: RowText<'r>, sig: Sig, premises: Seq<Tm>, args: Seq<Tm>) -> Option<Tm> {
    match match_shapes(row.premises, premises, Map::empty()) {
        Some(sigma) => match match_shapes(row.args, args, sigma) {
            Some(sigma2) => {
                if kinds_fit(row.vars, sig, sigma2) {
                    build_shape(sigma2, row.vars, row.conclusion)
                } else {
                    None
                }
            }
            None => None,
        },
        None => None,
    }
}

/// `Row.apply` on what a row's text says.
pub open spec fn row_text_apply<'r>(
    vars: Seq<Sexp<'r>>,
    premises: Seq<Sexp<'r>>,
    args: Seq<Sexp<'r>>,
    conclusions: Seq<Sexp<'r>>,
    sig: Sig,
    ps: Seq<Tm>,
    given: Seq<Tm>,
) -> Option<Tm> {
    match row_of(vars, premises, args, conclusions) {
        Some(row) => row_apply(row, sig, ps, given),
        None => None,
    }
}

// ---- Checker/RuleTable.lean, and `stepConclusion` in Checker/Proof.lean ----

/// What `cong` concludes: `congUnderQuantifier` if its term is a quantifier, and else what its row says.
pub open spec fn cong_step(opens: Seq<Tm>, ps: Seq<Tm>, args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && args[0] is Quant {
        cong_under_quantifier(opens, args[0]->Quant_0, args[0]->Quant_1, *args[0]->Quant_2, ps)
    } else {
        cong(ps, args)
    }
}

/// What a lemma this step cites refuted, by the text of its hash: Lean's `known[which]`.
pub open spec fn lemma_step(lemmas: Map<String, Seq<Tm>>, args: Seq<Arg>) -> Option<Tm> {
    if args.len() == 1 && args[0] is Named && lemmas.contains_key(args[0]->Named_0) {
        Some(lemma_conclusion(lemmas[args[0]->Named_0]))
    } else {
        None
    }
}

/// Lean's `Rule.conclude` for the rows written by hand, with `stepConclusion` for `cong` and `.lemma` for `lemma`.
pub open spec fn computed_conclude(
    rule: Computed,
    sig: Sig,
    opens: Seq<Tm>,
    lemmas: Map<String, Seq<Tm>>,
    ps: Seq<Tm>,
    given: Seq<Arg>,
    args: Seq<Tm>,
) -> Option<Tm> {
    match rule {
        Computed::Resolution => resolution(sig, ps, args),
        Computed::ChainMResolution => chain_m_resolution(sig, ps, args),
        Computed::ChainResolution => chain_resolution(sig, ps, args),
        Computed::Factoring => factoring(ps),
        Computed::Reordering => reordering(ps, args),
        Computed::AndElim => and_elim(ps, args),
        Computed::AndIntro => and_intro(ps),
        Computed::NotOrElim => not_or_elim(ps, args),
        Computed::NotAnd => not_and(ps),
        Computed::CnfAndPos => cnf_and_pos(args),
        Computed::CnfAndNeg => cnf_and_neg(args),
        Computed::CnfOrPos => cnf_or_pos(args),
        Computed::CnfOrNeg => cnf_or_neg(args),
        Computed::Symm => symm(ps),
        Computed::Trans => trans(ps),
        Computed::Cong => cong_step(opens, ps, args),
        Computed::NaryCong => nary_cong(ps, args),
        Computed::ProcessScope => process_scope(ps, args),
        Computed::DistinctElim => distinct_elim(args),
        Computed::DistinctValues => distinct_values(sig, args),
        Computed::AciNorm => aci_norm(sig, args),
        Computed::Absorb => absorb(args),
        Computed::Evaluate => evaluate(args),
        Computed::ArithSumUb => arith_sum_ub(ps),
        Computed::ArithMultPos => arith_mult(true, args),
        Computed::ArithMultNeg => arith_mult(false, args),
        Computed::ArithPolyNorm => arith_poly_norm(sig, args),
        Computed::ArithPolyNormRel => arith_poly_norm_rel(sig, ps, args),
        Computed::ArithTrichotomy => arith_trichotomy(ps),
        Computed::IntTightUb => int_tight(true, ps),
        Computed::IntTightLb => int_tight(false, ps),
        Computed::IntGeqScaled => int_geq_scaled(sig, args),
        Computed::IntEqScaled => int_eq_scaled(sig, args),
        Computed::Instantiate => instantiate(sig, ps, args),
        Computed::Skolemize => skolemize(ps),
        Computed::SkolemIntro => skolem_intro(args),
        Computed::AlphaEquiv => alpha_equiv(args),
        Computed::ExistsElim => exists_elim(args),
        Computed::QuantVarElimEq => quant_var_elim_eq(sig, args),
        Computed::QuantMiniscopeAnd => quant_miniscope_and(args),
        Computed::QuantUnusedVars => quant_unused_vars(args),
        Computed::QuantMergePrenex => quant_merge_prenex(args),
        Computed::DtSplit => dt_split(sig, args),
        Computed::DtInst => dt_inst(sig, args),
        Computed::DtCollapseSelector => dt_collapse_selector(sig, args),
        Computed::DtCollapseTester => dt_collapse_tester(sig, args),
        Computed::DtConsEq => dt_cons_eq(sig, args),
        Computed::DtConsEqClash => dt_cons_eq_clash(sig, args),
        Computed::Lemma => lemma_step(lemmas, given),
    }
}

/// Lean's `State.premisesOf`.
pub open spec fn premises_of(s: State, numbers: Seq<nat>) -> Option<Seq<Tm>>
    decreases numbers.len(),
{
    if numbers.len() == 0 {
        Some(seq![])
    } else {
        match (visible(s, numbers[0]), premises_of(s, numbers.drop_first())) {
            (Some(p), Some(ps)) => Some(seq![p] + ps),
            _ => None,
        }
    }
}

// ---- Checker/Rules/Arithmetic.lean: the normal form ----

/// Lean's `Polynomial`: its monomials, each a list of atoms in any order, with their coefficients.
pub type Poly = Seq<(Seq<Tm>, int)>;

/// Lean's `List.isPerm`.
pub open spec fn is_perm(a: Seq<Tm>, b: Seq<Tm>) -> bool {
    a.to_multiset() == b.to_multiset()
}

/// Lean's `addMonomial`.
pub open spec fn add_monomial(p: Poly, a: Seq<Tm>, k: int) -> Poly
    decreases p.len(),
{
    if p.len() == 0 {
        seq![(a, k)]
    } else if is_perm(a, p[0].0) {
        seq![(p[0].0, p[0].1 + k)] + p.drop_first()
    } else {
        seq![p[0]] + add_monomial(p.drop_first(), a, k)
    }
}

/// Lean's `Polynomial.add`, whose `foldl` runs along `q`.
pub open spec fn poly_add(p: Poly, q: Poly) -> Poly
    decreases q.len(),
{
    if q.len() == 0 {
        p
    } else {
        poly_add(add_monomial(p, q[0].0, q[0].1), q.drop_first())
    }
}

/// Lean's `Polynomial.scale`.
pub open spec fn poly_scale(k: int, p: Poly) -> Poly {
    p.map_values(|t: (Seq<Tm>, int)| (t.0, k * t.1))
}

/// Lean's `Polynomial.addProduct`, whose `foldl` runs along `q`.
pub open spec fn add_product(acc: Poly, a: Seq<Tm>, k: int, q: Poly) -> Poly
    decreases q.len(),
{
    if q.len() == 0 {
        acc
    } else {
        add_product(add_monomial(acc, a + q[0].0, k * q[0].1), a, k, q.drop_first())
    }
}

/// Lean's `Polynomial.mul`, whose `foldl` runs along `p` from `acc`.
pub open spec fn mul_from(acc: Poly, p: Poly, q: Poly) -> Poly
    decreases p.len(),
{
    if p.len() == 0 {
        acc
    } else {
        mul_from(add_product(acc, p[0].0, p[0].1, q), p.drop_first(), q)
    }
}

/// Lean's `Polynomial.mul`.
pub open spec fn poly_mul(p: Poly, q: Poly) -> Poly {
    mul_from(seq![], p, q)
}

/// Lean's `Polynomial.isZero`.
pub open spec fn poly_is_zero(p: Poly) -> bool {
    forall|i: int| 0 <= i < p.len() ==> #[trigger] p[i].1 == 0
}

/// A term as one monomial of itself.
pub open spec fn poly_atom(t: Tm) -> Poly {
    seq![(seq![t], 1int)]
}

/// Lean's `normalForm`, with `differenceForm` and `onlyForm` written out.
pub open spec fn normal_form(t: Tm) -> Poly
    decreases t,
{
    match t {
        Tm::Int(n) => seq![(Seq::<Tm>::empty(), n)],
        Tm::App(Head::Op(Op::Add), ts) => sum_form(ts),
        Tm::App(Head::Op(Op::Mul), ts) => product_form(ts),
        Tm::App(Head::Op(Op::Sub), ts) => {
            if ts.len() == 2 {
                poly_add(normal_form(ts[0]), poly_scale(-1, normal_form(ts[1])))
            } else {
                poly_atom(t)
            }
        }
        Tm::App(Head::Op(Op::Neg), ts) => {
            if ts.len() == 1 {
                poly_scale(-1, normal_form(ts[0]))
            } else {
                poly_atom(t)
            }
        }
        _ => poly_atom(t),
    }
}

/// Lean's `sumForm`.
pub open spec fn sum_form(ts: Seq<Tm>) -> Poly
    decreases ts,
{
    if ts.len() == 0 {
        seq![]
    } else {
        poly_add(normal_form(ts[0]), sum_form(ts.drop_first()))
    }
}

/// Lean's `productForm`.
pub open spec fn product_form(ts: Seq<Tm>) -> Poly
    decreases ts,
{
    if ts.len() == 0 {
        seq![(Seq::<Tm>::empty(), 1int)]
    } else {
        poly_mul(normal_form(ts[0]), product_form(ts.drop_first()))
    }
}

/// Lean's `arithPolyNorm`.
pub open spec fn arith_poly_norm(sig: Sig, args: Seq<Tm>) -> Option<Tm> {
    if args.len() == 1 && is_eq(args[0]) && sort_of(sig, eq_left(args[0])) == Some(INT)
        && sort_of(sig, eq_right(args[0])) == Some(INT)
        && poly_is_zero(poly_add(normal_form(eq_left(args[0])), poly_scale(-1, normal_form(eq_right(args[0]))))) {
        Some(args[0])
    } else {
        None
    }
}
@*/

/*@ } @*/
