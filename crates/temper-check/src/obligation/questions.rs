use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Sources};
use temper_ir::kinds::expr::{BinaryOp, BindOp, Expr, ManyOp, UnaryOp};
use temper_ir::kinds::rule::{Rule, RuleForm};
/*@ use temper_ir::kinds::rule::HelperFact; @*/
use temper_ir::limits::{Below, DepthLeft, RECURSION};
use temper_ir::values::Name;
use temper_step::interpret::{Decided, Frame, Tables, Transition, evaluate, transition};
/*@ use temper_step::interpret::{decides_as, frame_over, has_written, means, names_are_ordered, reading_after_move, reading_own, table_in}; @*/
use temper_step::value_side::ValueSide;
/*@ use temper_step::value_side::{Asked, side_terms_behave}; @*/

use super::model::ModelQuestion;
use super::policy::{Asker, questions_of_policy};
use super::sorted_terms::{OnSortedTerms, Term, rows_before};
use super::truth_text::{all_of, any_of, as_texts, implies_text, not_text};
use crate::checker::verdict::{Reach, RuleKind};

/*@ data { @*/

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleObligation {
    pub rule: Name,
    pub kind: RuleKind,
    pub questions: Result<Vec<String>, NoQuestion>,
}

/*@ } @*/

/*@ verus! { @*/

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoQuestion {
    LivenessHasNoOutlineLowering,
    PolicyIsReadByItsOwnCheck,
    ReadsWhatHasNoForm,
    /// It reads this construct, which the solver terms have no form for (`OnSortedTerms`), so admission names it.
    Untranslatable(Gap),
    StepCouldNotRun,
}

/// A construct the solver terms have no form for. Every unknown term carries one, so a rule that reads it gets no
/// question by name, not in silence: admission says it as a `platform_gap`. The first group is the IR's own operators, named as the IR names them; the second, what these
/// terms can't say of operators they do translate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    Divide,
    Remainder,
    Size,
    Length,
    Head,
    Tail,
    At,
    Append,
    Concat,
    Transform,
    Fold,
    Format,
    Digest,
    Calendar,
    CronNext,
    /// A filter, fold, subset or join over the keys of a whole table.
    TableKeys,
    /// A literal of a kind with no solver value: a blob, bytes, an id, a foreign id, a user or a principal.
    OpaqueLiteral,
    /// Two different texts that would take one name in the solver.
    TextsShareAName,
    /// Two values these terms can't set side by side, or a truth or number asked of what is neither.
    ShapesDiffer,
    /// A map or set read these terms can't say: its key's sort unknown, a fold's total, or a value where it holds none.
    MapOrSetRead,
    /// A step in a fold's body that can stop on the total so far, which turns on the order the fold goes through the
    /// items in.
    StopsInABody,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asking {
    OnePerRule,
    OnePerMove,
}

/*@
/// Each of these as text.
pub open spec fn texts(items: Seq<String>) -> Seq<Seq<char>> {
    items.map_values(|item: String| item@)
}
@*/

pub trait Texts: ValueSide {
    /*@
    /// A solver's text for these together, for any one of them, for not this and for this only if that.
    closed spec fn all_are(items: Seq<Seq<char>>) -> Seq<char> {
        vstd::pervasive::arbitrary()
    }

    closed spec fn any_is(items: Seq<Seq<char>>) -> Seq<char> {
        vstd::pervasive::arbitrary()
    }

    closed spec fn not_it(one: Seq<char>) -> Seq<char> {
        vstd::pervasive::arbitrary()
    }

    closed spec fn only_if(when: Seq<char>, then: Seq<char>) -> Seq<char> {
        vstd::pervasive::arbitrary()
    }

    /// A whole question that says this can hold, with all it declares.
    closed spec fn question_of_fact(fact: Seq<char>) -> Seq<char> {
        vstd::pervasive::arbitrary()
    }

    /// The text of what is always true, and of what never is.
    closed spec fn always() -> Seq<char> {
        vstd::pervasive::arbitrary()
    }

    closed spec fn never() -> Seq<char> {
        vstd::pervasive::arbitrary()
    }

    /// The answers this side gives on this move of this action.
    closed spec fn answers_on_move(action: Action, own: Option<bool>) -> spec_fn(Asked<Self::Term>) -> Option<Self::Term> {
        vstd::pervasive::arbitrary()
    }

    /// The id every question's move is on, one that stands for any.
    closed spec fn the_moved_id() -> Self::Term {
        vstd::pervasive::arbitrary()
    }

    /// A term that says something true or false, as text, if this language can write it.
    closed spec fn truth_of(term: Self::Term) -> Option<Seq<char>> {
        vstd::pervasive::arbitrary()
    }

    /// That the move's own record is there, or is not.
    closed spec fn own_record_is(record: Name, exists: bool) -> Seq<char> {
        vstd::pervasive::arbitrary()
    }
    @*/

    fn all_of_these(items: &[String]) -> String /*@ named text @*/
    /*@ ensures text@ == Self::all_are(texts(items@)), @*/;

    fn any_of_these(items: &[String]) -> String /*@ named text @*/
    /*@ ensures text@ == Self::any_is(texts(items@)), @*/;

    fn not_this(one: &str) -> String /*@ named text @*/
    /*@ ensures text@ == Self::not_it(one@), @*/;

    fn this_only_if(when: &str, then: &str) -> String /*@ named text @*/
    /*@ ensures text@ == Self::only_if(when@, then@), @*/;

    fn says_always(text: &str) -> bool /*@ named says @*/
    /*@ ensures says == (text@ == Self::always()), @*/;

    fn says_never(text: &str) -> bool /*@ named says @*/
    /*@ ensures says == (text@ == Self::never()), @*/;

    fn same_text(one: &str, other: &str) -> bool /*@ named same @*/
    /*@ ensures same == (one@ == other@), @*/;
}

pub trait Asks<'a>: Texts {
    fn moved_id_of(&mut self) -> Self::Term /*@ named id @*/
    /*@ ensures id == Self::the_moved_id(), @*/;

    fn beginning_move(&mut self, action: &'a Action, own: Option<bool>)
    /*@ ensures final(self).answers() == Self::answers_on_move(*action, own), @*/;

    fn ending_move(&mut self) -> Vec<String>;

    fn reading_after(&mut self, action: &'a Action, own: Option<bool>)
    /*@ ensures final(self).answers() == Self::answers_on_move(*action, own), @*/;

    fn beginning_reading(&mut self)
    /*@ ensures final(self).answers() == old(self).answers(), @*/;

    fn truth_as_text(&self, term: &Self::Term) -> Option<String> /*@ named text @*/
    /*@ ensures text matches Some(text) ==> Self::truth_of(*term) == Some(text@), @*/;

    fn own_record_as_text(&mut self, record: &Name, exists: bool) -> String /*@ named text @*/
    /*@
        ensures
            final(self).answers() == old(self).answers(),
            text@ == Self::own_record_is(*record, exists),
    @*/;

    fn question_saying(&self, fact: &str) -> String /*@ named text @*/
    /*@ ensures text@ == Self::question_of_fact(fact@), @*/;
}

struct OneMove<'a, T> {
    action: &'a Action,
    own: Option<bool>,
    moved: Transition<T>,
    conditions: Vec<String>,
}

/*@
/// The cases of an action: an opening action moves a record that is there, and makes one that is not.
pub open spec fn cases_of(action: Action) -> Seq<Option<bool>> {
    match action.sources {
        Sources::Absent => seq![Some(false)],
        Sources::Statuses(_) => seq![Some(true)],
        Sources::Opening(_) => seq![Some(true), Some(false)],
        Sources::Imported => seq![Some(false)],
    }
}

/// Every case of every action, in their order.
pub open spec fn all_cases(actions: Seq<Action>) -> Seq<(Action, Option<bool>)>
    decreases actions.len(),
{
    if actions.len() == 0 {
        Seq::empty()
    } else {
        all_cases(actions.drop_last()) + cases_of(actions.last()).map_values(|own: Option<bool>| (actions.last(), own))
    }
}

/// This move is what the one step decided for this case of this action, on the records before any move, over the
/// terms this side runs over: S-VERIFY-05's one step, and no second.
spec fn is_the_move<'a, S: Texts>(
    app: App,
    case: (Action, Option<bool>),
    before: Tables<S::Term>,
    levels: nat,
    one: OneMove<'a, S::Term>,
) -> bool {
    &&& *one.action == case.0
    &&& one.own == case.1
    &&& decides_as::<S>(
        S::answers_on_move(case.0, case.1), app, case.0, before, S::the_moved_id(), levels, Decided::Applied(one.moved),
    )
}

/// What a rule's expression says, as text, on these tables and these after them.
spec fn says_on_tables<S: Texts>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    truth: spec_fn(S::Term) -> Option<Seq<char>>,
    holds: Expr,
    tables: Tables<S::Term>,
    next: Option<Tables<S::Term>>,
    levels: nat,
) -> Option<Seq<char>> {
    let frame = match next {
        Some(next) => reading_after_move(frame_over(&app, &tables), &next),
        None => frame_over(&app, &tables),
    };
    match means::<S>(answers, holds, frame, levels) {
        Some(said) => truth(said),
        None => None,
    }
}

/// What a rule on one record says, as text, of this row and id among these tables.
spec fn says_on_row<S: Texts>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    truth: spec_fn(S::Term) -> Option<Seq<char>>,
    holds: Expr,
    tables: Tables<S::Term>,
    row: S::Term,
    id: S::Term,
    levels: nat,
) -> Option<Seq<char>> {
    match means::<S>(answers, holds, reading_own(frame_over(&app, &tables), &row, &id), levels) {
        Some(said) => truth(said),
        None => None,
    }
}

/// What each helper fact says on these tables, each of them to hold.
spec fn helpers_say<S: Texts>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    truth: spec_fn(S::Term) -> Option<Seq<char>>,
    helpers: Seq<HelperFact>,
    tables: Tables<S::Term>,
    levels: nat,
    count: nat,
) -> Option<Seq<Seq<char>>>
    decreases count,
{
    if count == 0 || count > helpers.len() {
        Some(Seq::empty())
    } else {
        match (
            helpers_say::<S>(answers, app, truth, helpers, tables, levels, (count - 1) as nat),
            says_on_tables::<S>(answers, app, truth, helpers[count - 1].holds, tables, None, levels),
        ) {
            (Some(before), Some(said)) => Some(before.push(said)),
            _ => None,
        }
    }
}

/// What a move owes of a rule on one record: the rule, on what it left of each record of that type it wrote, the
/// first `count` of what it wrote.
spec fn owes_of_each_row<S: Texts>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    truth: spec_fn(S::Term) -> Option<Seq<char>>,
    record: Name,
    holds: Expr,
    next: Tables<S::Term>,
    written: Seq<(Name, S::Term)>,
    levels: nat,
    count: nat,
) -> Option<Seq<Seq<char>>>
    decreases count,
{
    if count == 0 || count > written.len() {
        Some(Seq::empty())
    } else {
        let (name, id) = written[count - 1];
        match owes_of_each_row::<S>(answers, app, truth, record, holds, next, written, levels, (count - 1) as nat) {
            Some(before) => if name@ != record@ {
                Some(before)
            } else {
                match table_in(next, record) {
                    Some(table) => match answers(Asked::Get(table, id)) {
                        Some(row) => match says_on_row::<S>(answers, app, truth, holds, next, row, id, levels) {
                            Some(said) => Some(before.push(said)),
                            None => None,
                        },
                        None => None,
                    },
                    None => None,
                }
            },
            None => None,
        }
    }
}

/// What a move may assume of a rule on one record, of one record of that type it wrote: the rule as it was before, if
/// the record was there. It is `only_if` it was, and so says nothing of a record that was not.
spec fn assumed_of_row<S: Texts>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    truth: spec_fn(S::Term) -> Option<Seq<char>>,
    record: Name,
    holds: Expr,
    before: Tables<S::Term>,
    id: S::Term,
    levels: nat,
) -> Option<Seq<char>> {
    match table_in(before, record) {
        Some(table) => match answers(Asked::HasKey(table, id)) {
            Some(is_there) => match (truth(is_there), answers(Asked::Get(table, id))) {
                (Some(there), Some(row)) => match says_on_row::<S>(answers, app, truth, holds, before, row, id, levels) {
                    Some(held) => Some(S::only_if(there, held)),
                    None => None,
                },
                _ => None,
            },
            None => None,
        },
        None => None,
    }
}

/// Each of these is what a move may assume of one record of this type that it wrote.
spec fn holds_of_each_row<S: Texts>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    truth: spec_fn(S::Term) -> Option<Seq<char>>,
    record: Name,
    holds: Expr,
    before: Tables<S::Term>,
    written: Seq<(Name, S::Term)>,
    levels: nat,
    assumed: Seq<Seq<char>>,
) -> bool {
    forall|at: int| 0 <= at < assumed.len() ==> exists|place: int| {
        &&& 0 <= place < written.len()
        &&& (#[trigger] written[place]).0@ == record@
        &&& assumed_of_row::<S>(answers, app, truth, record, holds, before, written[place].1, levels) == Some(#[trigger] assumed[at])
    }
}

/// What a move may assume and what it owes for this rule, on the records before it and what it left (S-VERIFY-03):
/// the rule before it, and the rule on what it left, and nothing else, helper facts apart.
spec fn asks_of_move<S: Texts>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    truth: spec_fn(S::Term) -> Option<Seq<char>>,
    own_fact: Option<Seq<char>>,
    form: RuleForm,
    before: Tables<S::Term>,
    moved: Transition<S::Term>,
    levels: nat,
    assumed: Seq<Seq<char>>,
    owed: Seq<Seq<char>>,
) -> bool {
    match form {
        RuleForm::SingleRecord { record, holds } => {
            &&& holds_of_each_row::<S>(answers, app, truth, record, holds, before, moved.written@, levels, assumed)
            &&& owes_of_each_row::<S>(answers, app, truth, record, holds, moved.next, moved.written@, levels, moved.written@.len()) == Some(owed)
        },
        RuleForm::CrossRecord { holds } => {
            &&& says_on_tables::<S>(answers, app, truth, holds, before, None, levels) matches Some(held)
            &&& assumed == (match own_fact { Some(fact) => seq![held, fact], None => seq![held] })
            &&& says_on_tables::<S>(answers, app, truth, holds, moved.next, None, levels) matches Some(after)
            &&& owed == seq![after]
        },
        RuleForm::Step { record, holds } => {
            if has_written(moved.written@, record) {
                &&& assumed == (match own_fact { Some(fact) => seq![fact], None => Seq::<Seq<char>>::empty() })
                &&& says_on_tables::<S>(answers, app, truth, holds, before, Some(moved.next), levels) matches Some(said)
                &&& owed == seq![said]
            } else {
                assumed.len() == 0 && owed.len() == 0
            }
        },
        RuleForm::Liveness { .. } | RuleForm::RecordLiveness { .. } | RuleForm::Policy { .. } => false,
    }
}

/// These are all a move may assume and all it owes for this rule: as `asks_of_move` says, with the helper facts on
/// the records before it to assume, and on what it left to owe.
spec fn parts_of_what_is_asked<S: Texts>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    truth: spec_fn(S::Term) -> Option<Seq<char>>,
    own_fact: Option<Seq<char>>,
    rule: Rule,
    before: Tables<S::Term>,
    moved: Transition<S::Term>,
    levels: nat,
    all_assumed: Seq<Seq<char>>,
    all_owed: Seq<Seq<char>>,
    assumed: Seq<Seq<char>>,
    owed: Seq<Seq<char>>,
    helpers_before: Seq<Seq<char>>,
    helpers_after: Seq<Seq<char>>,
) -> bool {
    &&& asks_of_move::<S>(answers, app, truth, own_fact, rule.form, before, moved, levels, assumed, owed)
    &&& helpers_say::<S>(answers, app, truth, rule.helper_facts@, before, levels, rule.helper_facts@.len()) == Some(helpers_before)
    &&& helpers_say::<S>(answers, app, truth, rule.helper_facts@, moved.next, levels, rule.helper_facts@.len()) == Some(helpers_after)
    &&& all_assumed == assumed + helpers_before
    &&& all_owed == owed + helpers_after
}

spec fn is_what_is_asked<S: Texts>(
    answers: spec_fn(Asked<S::Term>) -> Option<S::Term>,
    app: App,
    truth: spec_fn(S::Term) -> Option<Seq<char>>,
    own_fact: Option<Seq<char>>,
    rule: Rule,
    before: Tables<S::Term>,
    moved: Transition<S::Term>,
    levels: nat,
    all_assumed: Seq<Seq<char>>,
    all_owed: Seq<Seq<char>>,
) -> bool {
    exists|assumed: Seq<Seq<char>>, owed: Seq<Seq<char>>, helpers_before: Seq<Seq<char>>, helpers_after: Seq<Seq<char>>|
        #[trigger] parts_of_what_is_asked::<S>(
            answers, app, truth, own_fact, rule, before, moved, levels, all_assumed, all_owed, assumed, owed, helpers_before, helpers_after,
        )
}

/// What this move may assume and owes for this rule, on the answers its own case gives.
spec fn move_asks<'a, S: Texts>(
    app: App,
    truth: spec_fn(S::Term) -> Option<Seq<char>>,
    rule: Rule,
    before: Tables<S::Term>,
    one: OneMove<'a, S::Term>,
    levels: nat,
    all_assumed: Seq<Seq<char>>,
    all_owed: Seq<Seq<char>>,
) -> bool {
    is_what_is_asked::<S>(
        S::answers_on_move(*one.action, one.own),
        app,
        truth,
        match one.own { Some(exists) => Some(S::own_record_is(one.action.record, exists)), None => None },
        rule,
        before,
        one.moved,
        levels,
        all_assumed,
        all_owed,
    )
}

/// What would break the rule under this move, for what it may assume and owes.
spec fn breaks_under<'a, S: Texts>(
    app: App,
    truth: spec_fn(S::Term) -> Option<Seq<char>>,
    rule: Rule,
    before: Tables<S::Term>,
    one: OneMove<'a, S::Term>,
    levels: nat,
    fact: Option<Seq<char>>,
) -> bool {
    exists|all_assumed: Seq<Seq<char>>, all_owed: Seq<Seq<char>>| {
        &&& #[trigger] move_asks::<S>(app, truth, rule, before, one, levels, all_assumed, all_owed)
        &&& what_breaks_it::<S>(texts(one.conditions@), all_assumed, all_owed) == fact
    }
}

/// Of what a move owes, what it has not already assumed and is not simply true.
spec fn still_owed<S: Texts>(owed: Seq<Seq<char>>, assumed: Seq<Seq<char>>, count: nat) -> Seq<Seq<char>>
    decreases count,
{
    if count == 0 || count > owed.len() {
        Seq::empty()
    } else {
        let said = owed[count - 1];
        let before = still_owed::<S>(owed, assumed, (count - 1) as nat);
        if said == S::always() || assumed.contains(said) { before } else { before.push(said) }
    }
}

/// What would break the rule under one move: all it must meet to go through, all it may assume, and not all it owes.
/// That is S-VERIFY-03's question, no weaker: nothing else is assumed, and all that is owed is asked.
spec fn what_breaks_it<S: Texts>(conditions: Seq<Seq<char>>, assumed: Seq<Seq<char>>, owed: Seq<Seq<char>>) -> Option<Seq<char>> {
    let left = still_owed::<S>(owed, assumed, owed.len());
    if left.len() == 0 {
        None
    } else {
        Some(S::all_are(conditions + assumed + seq![S::any_is(left.map_values(|said: Seq<char>| S::not_it(said)))]))
    }
}
@*/

fn own_record_cases(action: &Action) -> Vec<Option<bool>> /*@ named cases @*/
/*@ ensures cases@ == cases_of(*action), @*/
{
    match &action.sources {
        Sources::Absent => {
            let cases = alloc::vec![Some(false)];
            /*@ proof { assert(cases@ =~= cases_of(*action)); } @*/
            cases
        }
        Sources::Statuses(_) => {
            let cases = alloc::vec![Some(true)];
            /*@ proof { assert(cases@ =~= cases_of(*action)); } @*/
            cases
        }
        Sources::Opening(_) => {
            let cases = alloc::vec![Some(true), Some(false)];
            /*@ proof { assert(cases@ =~= cases_of(*action)); } @*/
            cases
        }
        Sources::Imported => {
            let cases = alloc::vec![Some(false)];
            /*@ proof { assert(cases@ =~= cases_of(*action)); } @*/
            cases
        }
    }
}

fn moves_of<'a, S: Asks<'a>>(
    app: &'a App,
    side: &mut S,
    before: &Tables<S::Term>,
    depth: &Below,
) -> (Vec<OneMove<'a, S::Term>>, Vec<Name>) /*@ named all @*/
/*@
    requires
        names_are_ordered(),
        side_terms_behave::<S>(),
    ensures
        // No action and no case of one is left out, or there is no question at all.
        all.1@.len() == 0 ==> all.0@.len() == all_cases(app.actions@).len(),
        all.1@.len() == 0 ==> forall|at: int| 0 <= at < all.0@.len()
            ==> is_the_move::<S>(*app, all_cases(app.actions@)[at], *before, depth.levels(), #[trigger] all.0@[at]),
@*/
{
    let mut moves: Vec<OneMove<'a, S::Term>> = Vec::new();
    let mut could_not_run: Vec<Name> = Vec::new();
    let moved_id = side.moved_id_of();
    for action in /*@ acted: @*/ app.actions.iter()
    /*@
        invariant
            names_are_ordered(),
            side_terms_behave::<S>(),
            moved_id == S::the_moved_id(),
            could_not_run@.len() == 0 ==> moves@.len() == all_cases(app.actions@.take(acted.index@ as int)).len(),
            could_not_run@.len() == 0 ==> forall|at: int| 0 <= at < moves@.len()
                ==> is_the_move::<S>(*app, all_cases(app.actions@.take(acted.index@ as int))[at], *before, depth.levels(), #[trigger] moves@[at]),
    @*/
    {
        let cases = own_record_cases(action);
        /*@ let ghost done_so_far = all_cases(app.actions@.take(acted.index@ as int)); @*/
        /*@ let ghost could_run = could_not_run@.len() == 0; @*/
        /*@ let ghost held_before = moves@; @*/
        for case in /*@ it: @*/ cases.iter()
        /*@
            invariant
                names_are_ordered(),
                side_terms_behave::<S>(),
                moved_id == S::the_moved_id(),
                cases@ == cases_of(*action),
                could_not_run@.len() == 0 ==> could_run,
                could_not_run@.len() == 0 ==> moves@.len() == done_so_far.len() + it.index@,
                could_not_run@.len() == 0 ==> forall|at: int| 0 <= at < done_so_far.len() ==> moves@[at] == held_before[at],
                could_not_run@.len() == 0 ==> forall|at: int| 0 <= at < it.index@
                    ==> is_the_move::<S>(*app, (*action, cases@[at]), *before, depth.levels(), #[trigger] moves@[done_so_far.len() + at]),
                could_run ==> held_before.len() == done_so_far.len(),
                could_run ==> forall|at: int| 0 <= at < held_before.len()
                    ==> is_the_move::<S>(*app, done_so_far[at], *before, depth.levels(), #[trigger] held_before[at]),
        @*/
        {
            side.beginning_move(action, *case);
            let decided = transition(side, app, action, before, &moved_id, depth);
            let conditions = side.ending_move();
            match decided {
                Ok(Decided::Applied(moved)) => {
                    /*@ proof { assert(cases@[it.index@ as int] == *case); } @*/
                    /*@ let ghost moves_before = moves@; @*/
                    moves.push(OneMove {
                        action,
                        own: *case,
                        moved,
                        conditions,
                    });
                    /*@
                    proof {
                        if could_not_run@.len() == 0 {
                            assert forall|at: int| 0 <= at < done_so_far.len() implies moves@[at] == held_before[at] by {
                                assert(moves@[at] == moves_before[at]);
                            }
                            assert forall|at: int| 0 <= at < it.index@ + 1
                                implies is_the_move::<S>(*app, (*action, cases@[at]), *before, depth.levels(), #[trigger] moves@[done_so_far.len() + at]) by {
                                if at < it.index@ {
                                    assert(moves@[done_so_far.len() + at] == moves_before[done_so_far.len() + at]);
                                    assert(is_the_move::<S>(*app, (*action, cases@[at]), *before, depth.levels(), moves_before[done_so_far.len() + at]));
                                }
                            }
                        }
                    }
                    @*/
                }
                Ok(Decided::Refused(_)) | Err(_) => could_not_run.push(action.name.clone()),
            }
        }
        /*@
        proof {
            let at = acted.index@ as int;
            let upto = app.actions@.take(at + 1);
            assert(upto.drop_last() =~= app.actions@.take(at));
            assert(upto.last() == *action);
            let all_now = all_cases(upto);
            let these = cases_of(*action).map_values(|own: Option<bool>| (*action, own));
            assert(all_now == done_so_far + these);
            if could_not_run@.len() == 0 {
                assert forall|place: int| 0 <= place < moves@.len()
                    implies is_the_move::<S>(*app, all_now[place], *before, depth.levels(), #[trigger] moves@[place]) by {
                    if place < done_so_far.len() {
                        assert(all_now[place] == done_so_far[place]);
                        assert(moves@[place] == held_before[place]);
                    } else {
                        let case_at = place - done_so_far.len();
                        assert(all_now[place] == these[case_at]);
                        assert(these[case_at] == (*action, cases@[case_at]));
                        assert(moves@[done_so_far.len() + case_at] == moves@[place]);
                    }
                }
            }
        }
        @*/
    }
    /*@ proof { assert(app.actions@.take(app.actions@.len() as int) =~= app.actions@); } @*/
    (moves, could_not_run)
}

struct Reading<'a, S> {
    app: &'a App,
    side: S,
}

impl<'a, S: Asks<'a>> Reading<'a, S> {
    /*@
    /// `truth_of`, as what the specifications above take.
    spec fn truth() -> spec_fn(S::Term) -> Option<Seq<char>> {
        |term: S::Term| S::truth_of(term)
    }
    @*/

    fn on_tables(
        &mut self,
        holds: &Expr,
        tables: &Tables<S::Term>,
        next: Option<&Tables<S::Term>>,
        depth: &Below,
    ) -> Option<String> /*@ named said @*/
    /*@
        requires
            names_are_ordered(),
            side_terms_behave::<S>(),
        ensures
            final(self).app == old(self).app,
            final(self).side.answers() == old(self).side.answers(),
            said matches Some(said) ==> says_on_tables::<S>(
                old(self).side.answers(), *old(self).app, Self::truth(), *holds, *tables,
                match next { Some(next) => Some(*next), None => None }, depth.levels(),
            ) == Some(said@),
    @*/ {
        self.side.beginning_reading();
        let frame = Frame::over(self.app, tables);
        let frame = match next {
            Some(next) => frame.reading_next(next),
            None => frame,
        };
        match evaluate(&mut self.side, holds, &frame, depth.child()) {
            Ok(said) => self.side.truth_as_text(&said),
            Err(_) => None,
        }
    }

    fn on_row(
        &mut self,
        holds: &Expr,
        tables: &Tables<S::Term>,
        row: &S::Term,
        id: &S::Term,
        depth: &Below,
    ) -> Option<String> /*@ named said @*/
    /*@
        requires
            names_are_ordered(),
            side_terms_behave::<S>(),
        ensures
            final(self).app == old(self).app,
            final(self).side.answers() == old(self).side.answers(),
            said matches Some(said) ==> says_on_row::<S>(
                old(self).side.answers(), *old(self).app, Self::truth(), *holds, *tables, *row, *id, depth.levels(),
            ) == Some(said@),
    @*/ {
        self.side.beginning_reading();
        let frame = Frame::over(self.app, tables).reading_this(row, id);
        match evaluate(&mut self.side, holds, &frame, depth.child()) {
            Ok(said) => self.side.truth_as_text(&said),
            Err(_) => None,
        }
    }

    fn helpers_on(&mut self, rule: &Rule, tables: &Tables<S::Term>, depth: &Below) -> Option<Vec<String>> /*@ named said @*/
    /*@
        requires
            names_are_ordered(),
            side_terms_behave::<S>(),
        ensures
            final(self).app == old(self).app,
            final(self).side.answers() == old(self).side.answers(),
            said matches Some(said) ==> helpers_say::<S>(
                old(self).side.answers(), *old(self).app, Self::truth(), rule.helper_facts@, *tables, depth.levels(), rule.helper_facts@.len(),
            ) == Some(texts(said@)),
    @*/ {
        let mut said: Vec<String> = Vec::new();
        for helper in /*@ it: @*/ rule.helper_facts.iter()
        /*@
            invariant
                names_are_ordered(),
                side_terms_behave::<S>(),
                self.app == old(self).app,
                self.side.answers() == old(self).side.answers(),
                helpers_say::<S>(
                    old(self).side.answers(), *old(self).app, Self::truth(), rule.helper_facts@, *tables, depth.levels(), it.index@ as nat,
                ) == Some(texts(said@)),
        @*/
        {
            /*@ let ghost so_far = said@; @*/
            let one = self.on_tables(&helper.holds, tables, None, depth)?;
            said.push(one);
            /*@
            proof {
                assert(rule.helper_facts@[it.index@ as int] == *helper);
                assert(texts(said@) =~= texts(so_far).push(said@.last()@));
            }
            @*/
        }
        Some(said)
    }

    fn single_record(
        &mut self,
        record: &Name,
        holds: &Expr,
        moved: &Transition<S::Term>,
        before: &Tables<S::Term>,
        depth: &Below,
    ) -> Option<(Vec<String>, Vec<String>)> /*@ named said @*/
    /*@
        requires
            names_are_ordered(),
            side_terms_behave::<S>(),
        ensures
            final(self).app == old(self).app,
            final(self).side.answers() == old(self).side.answers(),
            said matches Some(said) ==> holds_of_each_row::<S>(
                old(self).side.answers(), *old(self).app, Self::truth(), *record, *holds, *before, moved.written@, depth.levels(), texts(said.0@),
            ),
            said matches Some(said) ==> owes_of_each_row::<S>(
                old(self).side.answers(), *old(self).app, Self::truth(), *record, *holds, moved.next, moved.written@, depth.levels(), moved.written@.len(),
            ) == Some(texts(said.1@)),
    @*/ {
        /*@ let ghost answers = self.side.answers(); @*/
        let mut assumed: Vec<String> = Vec::new();
        let mut owed: Vec<String> = Vec::new();
        let table_before = before.get(record)?;
        let table_after = moved.next.get(record)?;
        for entry in /*@ it: @*/ moved.written.iter()
        /*@
            invariant
                names_are_ordered(),
                side_terms_behave::<S>(),
                self.app == old(self).app,
                self.side.answers() == answers,
                answers == old(self).side.answers(),
                table_in(*before, *record) == Some(*table_before),
                table_in(moved.next, *record) == Some(*table_after),
                holds_of_each_row::<S>(answers, *self.app, Self::truth(), *record, *holds, *before, moved.written@, depth.levels(), texts(assumed@)),
                owes_of_each_row::<S>(answers, *self.app, Self::truth(), *record, *holds, moved.next, moved.written@, depth.levels(), it.index@ as nat) == Some(texts(owed@)),
        @*/
        {
            /*@ proof { assert(moved.written@[it.index@ as int] == *entry); } @*/
            /*@ let ghost owed_so_far = owed@; @*/
            if entry.0.same(record) {
                let id = &entry.1;
                let Ok(there_before) = self.side.has_key(table_before, id) else {
                    return None;
                };
                let there_before_text = self.side.truth_as_text(&there_before)?;
                if !S::says_never(there_before_text.as_str()) {
                    let Ok(row) = self.side.get(table_before, id) else {
                        return None;
                    };
                    if let Some(held) = self.on_row(holds, before, &row, id, depth) {
                        /*@ let ghost assumed_so_far = assumed@; @*/
                        let one = S::this_only_if(there_before_text.as_str(), held.as_str());
                        assumed.push(one);
                        /*@
                        proof {
                            let place = it.index@ as int;
                            assert(moved.written@[place].1 == *id);
                            assert(moved.written@[place].0@ == record@);
                            assert(assumed_of_row::<S>(answers, *self.app, Self::truth(), *record, *holds, *before, *id, depth.levels()) == Some(assumed@.last()@));
                            assert forall|at: int| 0 <= at < texts(assumed@).len() implies exists|one_place: int| {
                                &&& 0 <= one_place < moved.written@.len()
                                &&& (#[trigger] moved.written@[one_place]).0@ == record@
                                &&& assumed_of_row::<S>(answers, *self.app, Self::truth(), *record, *holds, *before, moved.written@[one_place].1, depth.levels()) == Some(#[trigger] texts(assumed@)[at])
                            } by {
                                if at < assumed_so_far.len() {
                                    assert(texts(assumed@)[at] == texts(assumed_so_far)[at]);
                                } else {
                                    assert(texts(assumed@)[at] == assumed@.last()@);
                                }
                            }
                        }
                        @*/
                    }
                }
                let Ok(row) = self.side.get(table_after, id) else {
                    return None;
                };
                let after = self.on_row(holds, &moved.next, &row, id, depth)?;
                owed.push(after);
                /*@
                proof {
                    assert(texts(owed@) =~= texts(owed_so_far).push(owed@.last()@));
                }
                @*/
            }
        }
        Some((assumed, owed))
    }

    fn of_move(
        &mut self,
        rule: &Rule,
        one: &OneMove<'a, S::Term>,
        before: &Tables<S::Term>,
        depth: &Below,
    ) -> Option<(Vec<String>, Vec<String>)> /*@ named said @*/
    /*@
        requires
            names_are_ordered(),
            side_terms_behave::<S>(),
        ensures
            final(self).app == old(self).app,
            said matches Some(said) ==> move_asks::<S>(*old(self).app, Self::truth(), *rule, *before, *one, depth.levels(), texts(said.0@), texts(said.1@)),
    @*/ {
        self.side.reading_after(one.action, one.own);
        /*@ let ghost answers = self.side.answers(); @*/
        /*@ let ghost own_fact = match one.own { Some(exists) => Some(S::own_record_is(one.action.record, exists)), None => None }; @*/
        let mut asks = match &rule.form {
            RuleForm::SingleRecord { record, holds } => self.single_record(record, holds, &one.moved, before, depth)?,
            RuleForm::CrossRecord { holds } => {
                let held = self.on_tables(holds, before, None, depth)?;
                /*@ let ghost held_text = held@; @*/
                let mut assumed = alloc::vec![held];
                if let Some(exists) = one.own {
                    assumed.push(self.side.own_record_as_text(&one.action.record, exists));
                }
                let after = self.on_tables(holds, &one.moved.next, None, depth)?;
                /*@ let ghost after_text = after@; @*/
                let owed = alloc::vec![after];
                /*@
                proof {
                    assert(assumed@[0]@ == held_text);
                    assert(texts(assumed@) =~= (match own_fact { Some(fact) => seq![held_text, fact], None => seq![held_text] }));
                    assert(texts(owed@) =~= seq![after_text]);
                }
                @*/
                (assumed, owed)
            }
            RuleForm::Step { record, holds } => {
                if wrote_one_of(one.moved.written.as_slice(), record) {
                    let mut assumed = Vec::new();
                    if let Some(exists) = one.own {
                        assumed.push(self.side.own_record_as_text(&one.action.record, exists));
                    }
                    let said = self.on_tables(holds, before, Some(&one.moved.next), depth)?;
                    /*@ let ghost said_text = said@; @*/
                    let owed = alloc::vec![said];
                    /*@
                    proof {
                        assert(texts(assumed@) =~= (match own_fact { Some(fact) => seq![fact], None => Seq::<Seq<char>>::empty() }));
                        assert(texts(owed@) =~= seq![said_text]);
                    }
                    @*/
                    (assumed, owed)
                } else {
                    let nothing = (Vec::new(), Vec::new());
                    /*@ proof { assert(texts(nothing.0@).len() == 0 && texts(nothing.1@).len() == 0); } @*/
                    nothing
                }
            }
            RuleForm::Liveness { .. } | RuleForm::RecordLiveness { .. } | RuleForm::Policy { .. } => return None,
        };
        /*@ let ghost (asked_assumed, asked_owed) = (texts(asks.0@), texts(asks.1@)); @*/
        /*@
        proof {
            assert(asks_of_move::<S>(answers, *self.app, Self::truth(), own_fact, rule.form, *before, one.moved, depth.levels(), asked_assumed, asked_owed));
        }
        @*/
        let mut helpers_before = self.helpers_on(rule, before, depth)?;
        let mut helpers_after = self.helpers_on(rule, &one.moved.next, depth)?;
        /*@ let ghost (said_before, said_after) = (texts(helpers_before@), texts(helpers_after@)); @*/
        asks.0.append(&mut helpers_before);
        asks.1.append(&mut helpers_after);
        /*@
        proof {
            assert(texts(asks.0@) =~= asked_assumed + said_before);
            assert(texts(asks.1@) =~= asked_owed + said_after);
            assert(parts_of_what_is_asked::<S>(
                answers, *self.app, Self::truth(), own_fact, *rule, *before, one.moved, depth.levels(),
                texts(asks.0@), texts(asks.1@), asked_assumed, asked_owed, said_before, said_after,
            ));
        }
        @*/
        Some(asks)
    }
}

fn wrote_one_of<T>(written: &[(Name, T)], record: &Name) -> bool /*@ named wrote @*/
/*@ ensures wrote == has_written(written@, *record), @*/
{
    for entry in /*@ it: @*/ written.iter()
    /*@ invariant forall|at: int| 0 <= at < it.index@ ==> (#[trigger] written@[at]).0@ != record@, @*/
    {
        if entry.0.same(record) {
            /*@ proof { assert(written@[it.index@ as int].0@ == record@); } @*/
            return true;
        }
        /*@ proof { assert(written@[it.index@ as int] == *entry); } @*/
    }
    false
}

fn breaking<S: Texts>(conditions: &[String], assumed: &[String], owed: &[String]) -> Option<String> /*@ named broken @*/
/*@
    ensures
        match broken {
            Some(broken) => what_breaks_it::<S>(texts(conditions@), texts(assumed@), texts(owed@)) == Some(broken@),
            None => what_breaks_it::<S>(texts(conditions@), texts(assumed@), texts(owed@)) is None,
        },
@*/
{
    let mut left: Vec<String> = Vec::new();
    let mut nots: Vec<String> = Vec::new();
    for said in /*@ it: @*/ owed.iter()
    /*@
        invariant
            texts(left@) == still_owed::<S>(texts(owed@), texts(assumed@), it.index@ as nat),
            nots@.len() == left@.len(),
            forall|at: int| 0 <= at < left@.len() ==> nots@[at]@ == S::not_it(left@[at]@),
    @*/
    {
        /*@ let ghost (left_before, nots_before) = (left@, nots@); @*/
        /*@ proof { assert(owed@[it.index@ as int] == *said); assert(texts(owed@)[it.index@ as int] == said@); } @*/
        let mut already = S::says_always(said.as_str());
        for held in /*@ looked: @*/ assumed.iter()
        /*@
            invariant
                already == (said@ == S::always() || exists|at: int| 0 <= at < looked.index@ && texts(assumed@)[at] == said@),
        @*/
        {
            /*@ proof { assert(assumed@[looked.index@ as int] == *held); assert(texts(assumed@)[looked.index@ as int] == held@); } @*/
            if S::same_text(held.as_str(), said.as_str()) {
                already = true;
            }
        }
        /*@
        proof {
            if texts(assumed@).contains(said@) {
                let at = choose|at: int| 0 <= at < texts(assumed@).len() && texts(assumed@)[at] == said@;
                assert(0 <= at < assumed@.len());
            }
        }
        @*/
        if !already {
            left.push(said.clone());
            nots.push(S::not_this(said.as_str()));
            /*@
            proof {
                assert(texts(left@) =~= texts(left_before).push(said@));
                assert forall|at: int| 0 <= at < left@.len() implies nots@[at]@ == S::not_it(left@[at]@) by {
                    if at < left_before.len() {
                        assert(nots@[at] == nots_before[at]);
                        assert(left@[at] == left_before[at]);
                    }
                }
            }
            @*/
        }
    }
    /*@ proof { assert(texts(left@).len() == left@.len()); } @*/
    if left.is_empty() {
        return None;
    }
    let broken = S::any_of_these(nots.as_slice());
    let mut facts: Vec<String> = Vec::new();
    for fact in /*@ it: @*/ conditions.iter()
    /*@
        invariant
            facts@ == conditions@.take(it.index@ as int),
    @*/
    {
        facts.push(fact.clone());
        /*@
        proof {
            assert(conditions@[it.index@ as int] == *fact);
            assert(facts@ =~= conditions@.take(it.index@ + 1));
        }
        @*/
    }
    /*@ proof { assert(conditions@.take(conditions@.len() as int) =~= conditions@); } @*/
    for fact in /*@ it: @*/ assumed.iter()
    /*@
        invariant
            facts@ == conditions@ + assumed@.take(it.index@ as int),
    @*/
    {
        facts.push(fact.clone());
        /*@
        proof {
            assert(assumed@[it.index@ as int] == *fact);
            assert(facts@ =~= conditions@ + assumed@.take(it.index@ + 1));
        }
        @*/
    }
    /*@ proof { assert(assumed@.take(assumed@.len() as int) =~= assumed@); } @*/
    /*@ let ghost broken_text = broken@; @*/
    facts.push(broken);
    /*@
    proof {
        let (c, a) = (texts(conditions@), texts(assumed@));
        assert(texts(nots@) =~= still_owed::<S>(texts(owed@), a, owed@.len() as nat).map_values(|said: Seq<char>| S::not_it(said)));
        assert(broken_text == S::any_is(texts(nots@)));
        assert(texts(facts@) =~= c + a + seq![S::any_is(texts(nots@))]);
    }
    @*/
    Some(S::all_of_these(facts.as_slice()))
}

/*@
/// What would break the rule under some move: each move's, in their order, for the first `count` of them.
spec fn each_breaking(broken: Seq<Seq<char>>, facts: Seq<Option<Seq<char>>>, count: nat) -> bool
    decreases count,
{
    if count == 0 || count > facts.len() {
        count == 0 && broken.len() == 0
    } else {
        match facts[count - 1] {
            Some(fact) => broken.len() > 0 && broken.last() == fact && each_breaking(broken.drop_last(), facts, (count - 1) as nat),
            None => each_breaking(broken, facts, (count - 1) as nat),
        }
    }
}
@*/

fn questions_of_rule<'a, S: Asks<'a>>(
    reading: &mut Reading<'a, S>,
    rule: &Rule,
    moves: &[OneMove<'a, S::Term>],
    could_not_run: &[Name],
    before: &Tables<S::Term>,
    asking: Asking,
    depth: &Below,
) -> Result<Vec<String>, NoQuestion> /*@ named asked @*/
/*@
    requires
        names_are_ordered(),
        side_terms_behave::<S>(),
    ensures
        final(reading).app == old(reading).app,
        // A question only if the step ran on every move, and what would break the rule under each move is asked.
        asked is Ok ==> could_not_run@.len() == 0,
        asked matches Ok(asked) ==> exists|broken: Seq<Seq<char>>, each: Seq<Option<Seq<char>>>| {
            &&& #[trigger] each_breaking(broken, each, moves@.len() as nat)
            &&& each.len() == moves@.len()
            &&& forall|at: int| 0 <= at < moves@.len()
                ==> breaks_under::<S>(*old(reading).app, Reading::<'a, S>::truth(), *rule, *before, moves@[at], depth.levels(), #[trigger] each[at])
            &&& match asking {
                Asking::OnePerRule => asked@.len() == 1 && asked@[0]@ == S::question_of_fact(S::any_is(broken)),
                Asking::OnePerMove => {
                    &&& asked@.len() == broken.len()
                    &&& forall|at: int| 0 <= at < broken.len() ==> (#[trigger] asked@[at])@ == S::question_of_fact(broken[at])
                },
            }
        },
@*/
{
    if !could_not_run.is_empty() {
        return Err(NoQuestion::StepCouldNotRun);
    }
    let mut broken: Vec<String> = Vec::new();
    /*@ let ghost mut each: Seq<Option<Seq<char>>> = Seq::empty(); @*/
    for one in /*@ it: @*/ moves.iter()
    /*@
        invariant
            names_are_ordered(),
            side_terms_behave::<S>(),
            reading.app == old(reading).app,
            could_not_run@.len() == 0,
            each.len() == it.index@,
            each_breaking(texts(broken@), each, it.index@ as nat),
            forall|at: int| 0 <= at < it.index@
                ==> breaks_under::<S>(*old(reading).app, Reading::<'a, S>::truth(), *rule, *before, moves@[at], depth.levels(), #[trigger] each[at]),
    @*/
    {
        let Some((assumed, owed)) = reading.of_move(rule, one, before, depth) else {
            return Err(NoQuestion::ReadsWhatHasNoForm);
        };
        let this = breaking::<S>(one.conditions.as_slice(), assumed.as_slice(), owed.as_slice());
        /*@ let ghost before_broken = broken@; @*/
        /*@ let ghost before_each = each; @*/
        /*@ let ghost fact_here = what_breaks_it::<S>(texts(one.conditions@), texts(assumed@), texts(owed@)); @*/
        if let Some(fact) = this {
            broken.push(fact);
        }
        /*@
        proof {
            each = each.push(fact_here);
            assert(moves@[it.index@ as int] == *one);
            assert(texts(broken@).len() == broken@.len());
            match fact_here {
                Some(fact) => {
                    assert(texts(broken@) =~= texts(before_broken).push(fact));
                    assert(texts(broken@).drop_last() =~= texts(before_broken));
                },
                None => {
                    assert(broken@ == before_broken);
                },
            }
            lemma_each_breaking_stays(texts(before_broken), before_each, each, it.index@ as nat);
            assert(breaks_under::<S>(*old(reading).app, Reading::<'a, S>::truth(), *rule, *before, *one, depth.levels(), fact_here)
                || !move_asks::<S>(*old(reading).app, Reading::<'a, S>::truth(), *rule, *before, *one, depth.levels(), texts(assumed@), texts(owed@)));
            assert(move_asks::<S>(*old(reading).app, Reading::<'a, S>::truth(), *rule, *before, *one, depth.levels(), texts(assumed@), texts(owed@)));
            assert forall|at: int| 0 <= at < it.index@ + 1
                implies breaks_under::<S>(*old(reading).app, Reading::<'a, S>::truth(), *rule, *before, moves@[at], depth.levels(), #[trigger] each[at]) by {
                if at < it.index@ {
                    assert(each[at] == before_each[at]);
                }
            }
        }
        @*/
    }
    match asking {
        Asking::OnePerRule => {
            let fact = S::any_of_these(broken.as_slice());
            let question = reading.side.question_saying(fact.as_str());
            Ok(alloc::vec![question])
        }
        Asking::OnePerMove => {
            let mut asked: Vec<String> = Vec::new();
            for fact in /*@ it: @*/ broken.iter()
            /*@
                invariant
                    asked@.len() == it.index@,
                    forall|at: int| 0 <= at < it.index@ ==> (#[trigger] asked@[at])@ == S::question_of_fact(texts(broken@)[at]),
            @*/
            {
                /*@ let ghost before = asked@; @*/
                asked.push(reading.side.question_saying(fact.as_str()));
                /*@
                proof {
                    assert(broken@[it.index@ as int] == *fact);
                    assert(texts(broken@)[it.index@ as int] == fact@);
                    assert forall|at: int| 0 <= at < it.index@ + 1 implies (#[trigger] asked@[at])@ == S::question_of_fact(texts(broken@)[at]) by {
                        if at < it.index@ {
                            assert(asked@[at] == before[at]);
                        }
                    }
                }
                @*/
            }
            Ok(asked)
        }
    }
}

/*@
proof fn lemma_each_breaking_stays(broken: Seq<Seq<char>>, facts: Seq<Option<Seq<char>>>, more: Seq<Option<Seq<char>>>, count: nat)
    requires
        each_breaking(broken, facts, count),
        more.len() >= facts.len(),
        count <= facts.len(),
        forall|at: int| 0 <= at < facts.len() ==> more[at] == facts[at],
    ensures
        each_breaking(broken, more, count),
    decreases count,
{
    if count > 0 {
        match facts[count - 1] {
            Some(_) => lemma_each_breaking_stays(broken.drop_last(), facts, more, (count - 1) as nat),
            None => lemma_each_breaking_stays(broken, facts, more, (count - 1) as nat),
        }
    }
}
@*/

/*@ } @*/

mod liveness;
pub use liveness::progress_obligations_of;

impl Gap {
    /// Its name in a receipt: one word, as the IR or these terms name it.
    pub fn name(self) -> &'static str {
        match self {
            Gap::Divide => "divide",
            Gap::Remainder => "remainder",
            Gap::Size => "size",
            Gap::Length => "length",
            Gap::Head => "head",
            Gap::Tail => "tail",
            Gap::At => "at",
            Gap::Append => "append",
            Gap::Concat => "concat",
            Gap::Transform => "transform",
            Gap::Fold => "fold",
            Gap::Format => "format",
            Gap::Digest => "digest",
            Gap::Calendar => "calendar",
            Gap::CronNext => "cron_next",
            Gap::TableKeys => "table_keys",
            Gap::OpaqueLiteral => "opaque_literal",
            Gap::TextsShareAName => "texts_share_a_name",
            Gap::ShapesDiffer => "shapes_differ",
            Gap::MapOrSetRead => "map_or_set_read",
            Gap::StopsInABody => "stops_in_a_body",
        }
    }

    /// What it is, for the person who reads the receipt.
    pub fn what(self) -> &'static str {
        match self {
            Gap::Divide => "a quotient of two numbers",
            Gap::Remainder => "a remainder of two numbers",
            Gap::Size => "the size of a set said only by which items it holds",
            Gap::Length => "a list's length",
            Gap::Head => "a list's first item",
            Gap::Tail => "a list without its first item",
            Gap::At => "a list's item at a position",
            Gap::Append => "a list with one more item",
            Gap::Concat => "two lists one after the other",
            Gap::Transform => "a set mapped item by item",
            Gap::Fold => "a fold other than mapBy's, which puts each item at itself",
            Gap::Format => "text the library's format builds",
            Gap::Digest => "the library's digest of a text",
            Gap::Calendar => "a calendar part of a time",
            Gap::CronNext => "a cron timer's next time",
            Gap::TableKeys => "a filter, fold, subset or join over a whole table's keys",
            Gap::OpaqueLiteral => "a literal blob, bytes, id, user or principal",
            Gap::TextsShareAName => "two texts that would take one name",
            Gap::ShapesDiffer => "two values of shapes that can't be set side by side",
            Gap::MapOrSetRead => "a map or set read whose key, item or value has no form",
            Gap::StopsInABody => "a step in a fold's body that can stop on the total so far",
        }
    }
}

fn question(side: &OnSortedTerms<'_>, fact: &str) -> String {
    let fact = side.unread_namings_dropped(fact);
    side.question_of(&format!("(assert {fact})\n"))
}

impl Texts for OnSortedTerms<'_> {
    fn all_of_these(items: &[String]) -> String {
        all_of(&as_texts(items))
    }

    fn any_of_these(items: &[String]) -> String {
        any_of(&as_texts(items))
    }

    fn not_this(one: &str) -> String {
        not_text(one)
    }

    fn this_only_if(when: &str, then: &str) -> String {
        implies_text(when, then)
    }

    fn says_always(text: &str) -> bool {
        text == "true"
    }

    fn says_never(text: &str) -> bool {
        text == "false"
    }

    fn same_text(one: &str, other: &str) -> bool {
        one == other
    }
}

impl<'a> Asks<'a> for OnSortedTerms<'a> {
    fn moved_id_of(&mut self) -> Term {
        self.moved_id()
    }

    fn beginning_move(&mut self, action: &'a Action, own: Option<bool>) {
        self.begin_move(action, own);
    }

    fn ending_move(&mut self) -> Vec<String> {
        self.end_move()
    }

    fn reading_after(&mut self, action: &'a Action, own: Option<bool>) {
        self.reading_of(action, own);
    }

    fn beginning_reading(&mut self) {
        self.begin_reading();
    }

    fn truth_as_text(&self, term: &Term) -> Option<String> {
        self.truth_read(term)
    }

    fn own_record_as_text(&mut self, record: &Name, exists: bool) -> String {
        self.own_record_fact(record, exists)
    }

    fn question_saying(&self, fact: &str) -> String {
        question(self, fact)
    }
}

/// Whether a rule is a safety rule or a liveness one, by its form: the one reading admission and the questions share.
pub fn kind_of(rule: &Rule) -> RuleKind {
    match rule.form {
        RuleForm::Liveness { .. } | RuleForm::RecordLiveness { .. } => RuleKind::Liveness,
        RuleForm::SingleRecord { .. }
        | RuleForm::CrossRecord { .. }
        | RuleForm::Step { .. }
        | RuleForm::Policy { .. } => RuleKind::Safety,
    }
}

/// A move of which the solver terms left a condition out, since a construct kept them from saying it: a question that
/// assumes the move's conditions goes through without it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DroppedCondition {
    pub record: Name,
    pub action: Name,
    /// The record types the move writes, as a rule's question over one of them reads it.
    pub written: Vec<Name>,
    pub gap: Gap,
}

/// Each move, of each case of its action, whose conditions the solver terms left one out of, as `obligations_of` reads
/// the moves.
pub fn dropped_conditions_of(app: &App) -> Vec<DroppedCondition> {
    let depth = DepthLeft::whole(RECURSION);
    let mut side = OnSortedTerms::new(app);
    let before = rows_before(app);
    let (moves, _) = moves_of(app, &mut side, &before, &depth);
    moves
        .iter()
        .filter_map(|one| {
            side.dropped_by(one.action, one.own).map(|gap| DroppedCondition {
                record: one.action.record.clone(),
                action: one.action.name.clone(),
                written: one.moved.written.iter().map(|(record, _)| record.clone()).collect(),
                gap,
            })
        })
        .collect()
}

pub fn obligations_of(app: &App, asking: Asking) -> Vec<RuleObligation> {
    let depth = DepthLeft::whole(RECURSION);
    let mut side = OnSortedTerms::new(app);
    let before = rows_before(app);
    let (moves, could_not_run) = moves_of(app, &mut side, &before, &depth);
    let mut reading = Reading { app, side };
    let mut all = Vec::new();
    for rule in &app.rules {
        let questions = match &rule.form {
            RuleForm::Liveness { .. } => Err(NoQuestion::LivenessHasNoOutlineLowering),
            // What eventually holds of a record holds at once wherever its condition does: so the questions are a
            // single-record rule's, that `when` implies `leads_to` of every record in every state, which assumes nothing
            // of what the kernel does. Where that is not so, it is not yet proven, as no fair step is asked of yet.
            RuleForm::RecordLiveness { record, when, leads_to } => {
                let at_once = Rule {
                    form: RuleForm::SingleRecord {
                        record: record.clone(),
                        holds: Expr::Binary(BinaryOp::Implies, Box::new(when.clone()), Box::new(leads_to.clone())),
                    },
                    leads_to_outline: Vec::new(),
                    ..rule.clone()
                };
                let asked = questions_of_rule(&mut reading, &at_once, &moves, &could_not_run, &before, asking, &depth);
                named_by_its_gap(asked, &reading.side)
            }
            // What the authorizer decides of every request the rule covers, over the authorizer's own statements (`policy`).
            RuleForm::Policy { who, what, decides } => {
                questions_of_policy(app, &Asker::Named(who), what, *decides, None, asking)
            }
            RuleForm::SingleRecord { .. } | RuleForm::CrossRecord { .. } | RuleForm::Step { .. } => {
                let asked = questions_of_rule(&mut reading, rule, &moves, &could_not_run, &before, asking, &depth);
                named_by_its_gap(asked, &reading.side)
            }
        };
        all.push(RuleObligation {
            rule: rule.name.clone(),
            kind: kind_of(rule),
            questions,
        });
    }
    all
}

/// A rule's question asked of the moves of the action at `place` alone, for a model of a move that breaks it: its
/// cases, as `obligations_of` asks them one per rule, each function a model can't be built of defined as its facts
/// pin it, and what each word they declare means (`OnSortedTerms::vocabulary`). None for a rule no move breaks by
/// itself: a liveness rule that has no at-once reading, or a rule about the policy. A model only proposes
/// (S-VERIFY-03).
pub fn model_question(app: &App, rule: &Rule, place: usize) -> Option<Result<ModelQuestion, NoQuestion>> {
    let action = app.actions.get(place)?;
    let asked = match &rule.form {
        RuleForm::RecordLiveness { record, when, leads_to } => Rule {
            form: RuleForm::SingleRecord {
                record: record.clone(),
                holds: Expr::Binary(BinaryOp::Implies, Box::new(when.clone()), Box::new(leads_to.clone())),
            },
            leads_to_outline: Vec::new(),
            ..rule.clone()
        },
        RuleForm::SingleRecord { .. } | RuleForm::CrossRecord { .. } | RuleForm::Step { .. } => rule.clone(),
        RuleForm::Liveness { .. } | RuleForm::Policy { .. } => return None,
    };
    let alone = App {
        actions: alloc::vec![action.clone()],
        rules: alloc::vec![asked.clone()],
        ..app.clone()
    };
    let depth = DepthLeft::whole(RECURSION);
    let mut side = OnSortedTerms::for_a_model(&alone);
    let before = rows_before(&alone);
    let (moves, could_not_run) = moves_of(&alone, &mut side, &before, &depth);
    let mut reading = Reading { app: &alone, side };
    let cases = questions_of_rule(
        &mut reading,
        &asked,
        &moves,
        &could_not_run,
        &before,
        Asking::OnePerRule,
        &depth,
    );
    let cases = match named_by_its_gap(cases, &reading.side) {
        Ok(cases) => cases,
        Err(why) => return Some(Err(why)),
    };
    let vocabulary = reading.side.vocabulary(action);
    Some(Ok(ModelQuestion { cases, vocabulary }))
}

/// One canonical SMT-LIB2 obligation together with the action or policy label that produced it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedQuestion {
    pub label: String,
    pub question: String,
}

/// Every rule's per-move canonical SMT-LIB2 obligations with their `Record.action` labels, produced by the
/// exact same symbolic step and `OnSortedTerms` translator as [`obligations_of`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedRuleObligation {
    pub rule: Name,
    pub kind: RuleKind,
    pub questions: Result<Vec<NamedQuestion>, NoQuestion>,
}

fn named_questions_of_rule<'a>(
    reading: &mut Reading<'a, OnSortedTerms<'a>>,
    rule: &Rule,
    moves: &[OneMove<'a, Term>],
    could_not_run: &[Name],
    before: &Tables<Term>,
    depth: &Below,
) -> Result<Vec<NamedQuestion>, NoQuestion> {
    if !could_not_run.is_empty() {
        return Err(NoQuestion::StepCouldNotRun);
    }
    let mut asked = Vec::new();
    for one in moves {
        let Some((assumed, owed)) = reading.of_move(rule, one, before, depth) else {
            return Err(NoQuestion::ReadsWhatHasNoForm);
        };
        if let Some(fact) =
            breaking::<OnSortedTerms<'_>>(one.conditions.as_slice(), assumed.as_slice(), owed.as_slice())
        {
            let label = format!("{}.{}", one.action.record.as_str(), one.action.name.as_str());
            asked.push(NamedQuestion {
                label,
                question: reading.side.question_saying(fact.as_str()),
            });
        }
    }
    Ok(asked)
}

pub fn named_obligations_of(app: &App) -> Vec<NamedRuleObligation> {
    let depth = DepthLeft::whole(RECURSION);
    let mut side = OnSortedTerms::new(app);
    let before = rows_before(app);
    let (moves, could_not_run) = moves_of(app, &mut side, &before, &depth);
    let mut reading = Reading { app, side };
    let mut all = Vec::new();
    for rule in &app.rules {
        let questions = match &rule.form {
            RuleForm::Liveness { .. } => Err(NoQuestion::LivenessHasNoOutlineLowering),
            RuleForm::RecordLiveness { record, when, leads_to } => {
                let at_once = Rule {
                    form: RuleForm::SingleRecord {
                        record: record.clone(),
                        holds: Expr::Binary(BinaryOp::Implies, Box::new(when.clone()), Box::new(leads_to.clone())),
                    },
                    leads_to_outline: Vec::new(),
                    ..rule.clone()
                };
                let asked = named_questions_of_rule(&mut reading, &at_once, &moves, &could_not_run, &before, &depth);
                named_by_its_gap_named(asked, &reading.side)
            }
            RuleForm::Policy { who, what, decides } => {
                questions_of_policy(app, &Asker::Named(who), what, *decides, None, Asking::OnePerMove).map(|qs| {
                    qs.into_iter()
                        .enumerate()
                        .map(|(i, question)| NamedQuestion {
                            label: format!("policy.{i}"),
                            question,
                        })
                        .collect()
                })
            }
            RuleForm::SingleRecord { .. } | RuleForm::CrossRecord { .. } | RuleForm::Step { .. } => {
                let asked = named_questions_of_rule(&mut reading, rule, &moves, &could_not_run, &before, &depth);
                named_by_its_gap_named(asked, &reading.side)
            }
        };
        all.push(NamedRuleObligation {
            rule: rule.name.clone(),
            kind: kind_of(rule),
            questions,
        });
    }
    all
}

/// A rule that reads what has no form, said by the construct that stopped its reading, where one did.
fn named_by_its_gap(
    asked: Result<Vec<String>, NoQuestion>,
    side: &OnSortedTerms<'_>,
) -> Result<Vec<String>, NoQuestion> {
    match (asked, side.gap_read()) {
        (Err(NoQuestion::ReadsWhatHasNoForm), Some(gap)) => Err(NoQuestion::Untranslatable(gap)),
        (asked, _) => asked,
    }
}

fn named_by_its_gap_named(
    asked: Result<Vec<NamedQuestion>, NoQuestion>,
    side: &OnSortedTerms<'_>,
) -> Result<Vec<NamedQuestion>, NoQuestion> {
    match (asked, side.gap_read()) {
        (Err(NoQuestion::ReadsWhatHasNoForm), Some(gap)) => Err(NoQuestion::Untranslatable(gap)),
        (asked, _) => asked,
    }
}

pub fn reach_of(app: &App, rule: &Rule) -> Reach {
    let holds = match &rule.form {
        RuleForm::SingleRecord { .. }
        | RuleForm::Step { .. }
        | RuleForm::Policy { .. }
        | RuleForm::RecordLiveness { .. } => return Reach::OneActor,
        RuleForm::CrossRecord { holds } => holds,
        RuleForm::Liveness { when, leads_to } => {
            let mut tables = Vec::new();
            tables_read(when, &mut tables);
            tables_read(leads_to, &mut tables);
            return reach_of_tables(app, &tables, &[when, leads_to]);
        }
    };
    let mut tables = Vec::new();
    tables_read(holds, &mut tables);
    reach_of_tables(app, &tables, &[holds])
}

fn reach_of_tables(app: &App, tables: &[Name], over: &[&Expr]) -> Reach {
    let Some((first, rest)) = tables.split_first() else {
        return Reach::OneActor;
    };
    let root = app.group_root(first);
    // A childless root's rules stay across actors, as before DST findings 205 and 206: with every lookup now keyed by
    // the bound id they could be one actor's, which is not yet decided.
    let has_children = app
        .records
        .iter()
        .any(|record| record.parent.is_some() && app.group_root(&record.name) == root);
    if !has_children || rest.iter().any(|table| app.group_root(table) != root) {
        return Reach::AcrossActorsUncovered;
    }
    // One actor holds one record of the root and its group's children of it (S-COMMIT-04), so a rule is one actor's
    // only where one binder ranges over the keys of a table of the group, the root's or, as a conjunct of the whole
    // rule, a child's, and every other read of a table is a lookup that actor holds: a Get or a keys' contains whose
    // key climbs ParentOf steps from the bound id to an ancestor and goes down as many ChildId steps from there as the
    // table is below it. A count, a sum, a lookup by any other key or of a table not written in place reads every
    // actor's records, or may (DST findings 205, 206).
    let mut read = (0_u64, None, Vec::new(), false);
    over.iter()
        .for_each(|expr| count_binders_over(app, root, expr, &mut read));
    let (binders, named, lookups, stray) = read;
    let from = |key: &Expr, (bound, anchor): (&Name, &Name), table: &Name| {
        let (mut key, mut down) = (key, 0_usize);
        while let Expr::Binary(BinaryOp::ChildId, parent, _) = key {
            (key, down) = (parent, down.saturating_add(1));
        }
        let mut up = 0_usize;
        while let Expr::Unary(UnaryOp::ParentOf, child) = key {
            (key, up) = (child, up.saturating_add(1));
        }
        let met = ancestors(app, anchor).get(up).copied();
        matches!(key, Expr::Bound(name) if name == bound)
            && met.is_some()
            && ancestors(app, table).get(down).copied() == met
    };
    if let (1, Some(bound), false) = (binders, named, stray)
        && lookups.iter().all(|(table, key)| from(key, bound, table))
    {
        Reach::OneActor
    } else {
        Reach::AcrossActorsUncovered
    }
}

/// A table and the tables above it, its parent first: as many as its group holds.
fn ancestors<'a>(app: &'a App, table: &'a Name) -> Vec<&'a Name> {
    let (mut chain, mut at) = (alloc::vec![table], table);
    for _ in &app.records {
        let Some(parent) = app.record(at).and_then(|record| record.parent.as_ref()) else {
            break;
        };
        chain.push(parent);
        at = parent;
    }
    chain
}

fn tables_read(expr: &Expr, tables: &mut Vec<Name>) {
    let mut pending = alloc::vec![expr];
    while let Some(current) = pending.pop() {
        if let Expr::Table(record) | Expr::NextTable(record) = current
            && !tables.contains(record)
        {
            tables.push(record.clone());
        }
        pending.extend(current.parts());
    }
}

/// What a rule over a group's tables reads of them: how many binders range over a group table's keys and the name the
/// last binds with that table, each lookup of a table written in place with its key, and whether a table is read
/// anywhere else.
type GroupReads<'e> = (u64, Option<(&'e Name, &'e Name)>, Vec<(&'e Name, &'e Expr)>, bool);

fn count_binders_over<'e>(
    app: &App,
    root: &Name,
    expr: &'e Expr,
    (binders, named, lookups, stray): &mut GroupReads<'e>,
) {
    // Each part with whether it is a conjunct of the whole rule: only there is a rule over every child of the group
    // the conjunction of each actor's, where a binder over a child's keys under a not or an exists would ask of all.
    let mut pending = alloc::vec![(expr, true)];
    while let Some((current, top)) = pending.pop() {
        if top && let Expr::Many(ManyOp::And, conjuncts) = current {
            pending.extend(conjuncts.iter().map(|conjunct| (conjunct, true)));
            continue;
        }
        if let Expr::Bind { op, over, bound, body } = current
            && let Expr::Unary(UnaryOp::Keys, table) = over.as_ref()
            && let Expr::Table(record) = table.as_ref()
            && app.group_root(record) == root
            && match op {
                BindOp::ForAll => record == root || top,
                BindOp::Exists => record == root,
                BindOp::Filter | BindOp::Transform => false,
            }
        {
            *binders = binders.saturating_add(1);
            *named = Some((bound, record));
            pending.push((body, false));
            continue;
        }
        if let Expr::Binary(BinaryOp::Get, table, key) = current
            && let Expr::Table(record) | Expr::NextTable(record) = table.as_ref()
        {
            lookups.push((record, key.as_ref()));
            pending.push((key, false));
            continue;
        }
        if let Expr::Binary(BinaryOp::Contains, keys, key) = current
            && let Expr::Unary(UnaryOp::Keys, table) = keys.as_ref()
            && let Expr::Table(record) | Expr::NextTable(record) = table.as_ref()
        {
            lookups.push((record, key.as_ref()));
            pending.push((key, false));
            continue;
        }
        if let Expr::Table(_) | Expr::NextTable(_) = current {
            *stray = true;
        }
        pending.extend(current.parts().into_iter().map(|part| (part, false)));
    }
}
