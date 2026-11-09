//! The generated runtime checks: every move, a kernel move included, checks each safety rule whose reads
//! stay inside its own actor, on the exact next records the one step computed (S-VERIFY-06).
//!
//! A check comes only from `generate_checks`, which only reads the IR's list of rules and copies what
//! each says, so none is written by hand and it can't read another field than its rule does. It takes no
//! verdict, so a proven rule is checked like any other: this also catches the prover's mistakes.
//! `Reads` is what a check reads, which the gate compares with what the rule reads in the IR.
//!
//! A rule on one record is checked on each record the move wrote, and those are what can have changed.
//! A rule that reads the tables of another actor's types has no check: it can't be read in one actor's
//! transaction, and S-VERIFY-03's proof is what holds it.

use alloc::collections::BTreeSet;
use alloc::vec;
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::Sentence;
use temper_ir::kinds::action::Action;
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::rule::RuleForm;
use temper_ir::values::Name;

use crate::interpret::{Evaluates, Frame, Refusal, Tables, Transition, table_of};
use crate::value_side::Step;
/*@ use crate::interpret::names_are_ordered; @*/
/*@ use crate::value_side::{StepError, ValueSide}; @*/
/*@ use temper_ir::kinds::group_top; @*/

/*@ data { @*/

/// What an expression reads of an actor's records.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reads {
    /// Each field read, by record type and name.
    pub fields: BTreeSet<(Name, Name)>,
    /// Each table read as it stands: the records a rule is about.
    pub tables: BTreeSet<Name>,
    /// Each table read after the move, by a step rule.
    pub next_tables: BTreeSet<Name>,
}

/*@ } @*/

impl Reads {
    pub fn of(holds: &Expr) -> Self {
        let mut reads = Self::default();
        let mut pending = vec![holds];
        while let Some(current) = pending.pop() {
            match current {
                Expr::Field { record, field, .. } => {
                    reads.fields.insert((record.clone(), field.clone()));
                }
                Expr::Table(record) => {
                    reads.tables.insert(record.clone());
                }
                Expr::NextTable(record) => {
                    reads.next_tables.insert(record.clone());
                }
                Expr::Literal(_)
                | Expr::Bound(_)
                | Expr::This
                | Expr::Input(_)
                | Expr::Context(_)
                | Expr::CausedBy(_)
                | Expr::CallerIs(_)
                | Expr::AgentKindIs(_)
                | Expr::Stamp { .. }
                | Expr::Unary(..)
                | Expr::Binary(..)
                | Expr::Many(..)
                | Expr::If { .. }
                | Expr::MakeRecord(_)
                | Expr::With { .. }
                | Expr::MakeMap(_)
                | Expr::Put { .. }
                | Expr::Variant { .. }
                | Expr::Match { .. }
                | Expr::Bind { .. }
                | Expr::Fold { .. }
                | Expr::Format { .. }
                | Expr::CronNext { .. }
                | Expr::Digest(_)
                | Expr::Calendar { .. } => {}
            }
            pending.extend(current.parts());
        }
        reads
    }

    /// Every record type these reads touch.
    pub fn record_types(&self) -> impl Iterator<Item = &Name> {
        let fields = self.fields.iter().map(|(record, _)| record);
        fields.chain(&self.tables).chain(&self.next_tables)
    }
}

/*@ data { @*/

/// Which moves a check runs on, and on what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckOver {
    /// Each record of this type the move wrote, as `Expr::This`.
    EachRecordWritten { record: Name },
    /// The next records of the actor of this entity group, whose top type this names, as the tables. A
    /// rule that reads no record names none, and it runs on every move.
    NextTables { group: Option<Name> },
    /// The actor's records before the move and after it, on moves of this entity group.
    BeforeAndAfter { group: Name },
}

/// One rule's check on every move. Only `generate_checks` makes one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedCheck {
    rule: Name,
    sentence: Sentence,
    over: CheckOver,
    holds: Expr,
    reads: Reads,
}

/*@ } @*/

impl GeneratedCheck {
    pub fn rule(&self) -> &Name {
        &self.rule
    }

    pub fn over(&self) -> &CheckOver {
        &self.over
    }

    pub fn holds(&self) -> &Expr {
        &self.holds
    }

    pub fn reads(&self) -> &Reads {
        &self.reads
    }
}

/*@ verus! { @*/

/*@
/// The step evaluated this expression in this frame, and its side said a run may go on past what came
/// back: the rule held there. What an expression means is the step's, so this says what was asked, on
/// exactly what, and what came back.
pub open spec fn held_in<S: Evaluates>(holds: Expr, frame: Frame<'_, S::Term>) -> bool {
    exists|made: S::Term, evaluating: &mut S, asking: &mut S| {
        &&& #[trigger] call_ensures(S::evaluated, (evaluating, &holds, &frame), Ok::<S::Term, StepError>(made))
        &&& #[trigger] call_ensures(S::may_go_on, (asking, &made), Ok::<bool, StepError>(true))
    }
}

/// A move of this action is one this check runs on: its records are in the check's entity group, and a
/// rule that reads no record runs on every move.
pub open spec fn runs_on_it(over: CheckOver, app: App, action: Action) -> bool {
    match over {
        CheckOver::EachRecordWritten { record } => group_top(app, record)@ == group_top(app, action.record)@,
        CheckOver::NextTables { group: None } => true,
        CheckOver::NextTables { group: Some(group) } => group_top(app, group)@ == group_top(app, action.record)@,
        CheckOver::BeforeAndAfter { group } => group_top(app, group)@ == group_top(app, action.record)@,
    }
}

/// This frame reads this app, these records as `Expr::Table`, those as `Expr::NextTable` and this one as
/// `Expr::This`, and nothing else.
pub open spec fn reads_exactly<T>(
    frame: Frame<'_, T>,
    app: App,
    tables: Tables<T>,
    next: Option<Tables<T>>,
    own: Option<(T, T)>,
) -> bool {
    &&& frame.reads_app() == app
    &&& frame.reads_tables() == tables
    &&& frame.reads_next() == next
    &&& frame.reads_own() == own
    &&& frame.binds_nothing()
}

/// The rule held on what the move left of this record, read as the rule's own record.
pub open spec fn held_on_record<S: Evaluates>(holds: Expr, app: App, next: Tables<S::Term>, id: S::Term) -> bool {
    exists|row: S::Term, frame: Frame<'_, S::Term>| {
        &&& #[trigger] reads_exactly(frame, app, next, None, Some((row, id)))
        &&& held_in::<S>(holds, frame)
    }
}

/// The rule held in a frame that reads these records.
pub open spec fn held_on_tables<S: Evaluates>(
    holds: Expr,
    app: App,
    tables: Tables<S::Term>,
    next: Option<Tables<S::Term>>,
) -> bool {
    exists|frame: Frame<'_, S::Term>| {
        &&& #[trigger] reads_exactly(frame, app, tables, next, None)
        &&& held_in::<S>(holds, frame)
    }
}

/// What a check that found nothing wrong has done: if it runs on this move, the rule held on each record
/// of its type the move wrote, or on the records the move leaves, or on those and the records before them.
pub closed spec fn passed<S: Evaluates>(
    check: GeneratedCheck,
    app: App,
    action: Action,
    before: Tables<S::Term>,
    next: Tables<S::Term>,
    written: Seq<(Name, S::Term)>,
) -> bool {
    runs_on_it(check.over, app, action) ==> match check.over {
        CheckOver::EachRecordWritten { record } => forall|at: int|
            0 <= at < written.len() && (#[trigger] written[at]).0@ == record@
            ==> held_on_record::<S>(check.holds, app, next, written[at].1),
        CheckOver::NextTables { .. } => held_on_tables::<S>(check.holds, app, next, None),
        CheckOver::BeforeAndAfter { .. } => held_on_tables::<S>(check.holds, app, before, Some(next)),
    }
}

/// Every one of these checks found nothing wrong.
pub open spec fn all_passed<S: Evaluates>(
    checks: Seq<GeneratedCheck>,
    app: App,
    action: Action,
    before: Tables<S::Term>,
    next: Tables<S::Term>,
    written: Seq<(Name, S::Term)>,
) -> bool {
    forall|at: int| 0 <= at < checks.len() ==> passed::<S>(#[trigger] checks[at], app, action, before, next, written)
}
@*/

impl GeneratedCheck {
    fn runs_on(&self, app: &App, action: &Action) -> bool /*@ named runs @*/
    /*@ ensures runs == runs_on_it(self.over, *app, *action), @*/ {
        match &self.over {
            CheckOver::EachRecordWritten { record } => app.same_group(record, &action.record),
            CheckOver::NextTables { group: None } => true,
            CheckOver::NextTables { group: Some(group) } | CheckOver::BeforeAndAfter { group } => {
                app.same_group(group, &action.record)
            }
        }
    }

    fn broken(&self) -> Refusal {
        Refusal::RuleBroken {
            rule: self.rule.clone(),
            sentence: self.sentence.clone(),
        }
    }

    /// What is wrong with these next records, if anything.
    pub fn run<S: Evaluates>(
        &self,
        side: &mut S,
        app: &App,
        action: &Action,
        before: &Tables<S::Term>,
        moved: &Transition<S::Term>,
    ) -> Option<Refusal> /*@ named wrong @*/
    /*@
        requires
            names_are_ordered(),
        ensures
            wrong is None ==> passed::<S>(*self, *app, *action, *before, moved.next, moved.written@),
    @*/ {
        if !self.runs_on(app, action) {
            return None;
        }
        match self.run_on_it(side, app, before, moved) {
            Ok(found) => found,
            Err(why) => Some(Refusal::RuleUnreadable {
                rule: self.rule.clone(),
                why,
            }),
        }
    }

    fn run_on_it<S: Evaluates>(
        &self,
        side: &mut S,
        app: &App,
        before: &Tables<S::Term>,
        moved: &Transition<S::Term>,
    ) -> Step<Option<Refusal>> /*@ named found @*/
    /*@
        requires
            names_are_ordered(),
        ensures
            found matches Ok(None) ==> match self.over {
                CheckOver::EachRecordWritten { record } => forall|at: int|
                    0 <= at < moved.written@.len() && (#[trigger] moved.written@[at]).0@ == record@
                    ==> held_on_record::<S>(self.holds, *app, moved.next, moved.written@[at].1),
                CheckOver::NextTables { .. } => held_on_tables::<S>(self.holds, *app, moved.next, None),
                CheckOver::BeforeAndAfter { .. } => held_on_tables::<S>(self.holds, *app, *before, Some(moved.next)),
            },
    @*/ {
        match &self.over {
            CheckOver::EachRecordWritten { record } => {
                for entry in /*@ it: @*/ moved.written.iter()
                /*@
                    invariant
                        names_are_ordered(),
                        forall|at: int| 0 <= at < it.index@ && (#[trigger] moved.written@[at]).0@ == record@
                            ==> held_on_record::<S>(self.holds, *app, moved.next, moved.written@[at].1),
                @*/
                {
                    if entry.0.same(record) {
                        let table = table_of(&moved.next, &entry.0)?;
                        let row = side.get(table, &entry.1)?;
                        let frame = Frame::over(app, &moved.next).reading_this(&row, &entry.1);
                        if !self.holds_on(side, &frame)? {
                            return Ok(Some(self.broken()));
                        }
                        /*@
                        proof {
                            assert(moved.written@[it.index@ as int] == *entry);
                            assert(reads_exactly(frame, *app, moved.next, None, Some((row, entry.1))));
                        }
                        @*/
                    }
                }
                Ok(None)
            }
            CheckOver::NextTables { .. } => {
                let frame = Frame::over(app, &moved.next);
                /*@ proof { assert(reads_exactly(frame, *app, moved.next, None, None)); } @*/
                if self.holds_on(side, &frame)? {
                    Ok(None)
                } else {
                    Ok(Some(self.broken()))
                }
            }
            CheckOver::BeforeAndAfter { .. } => {
                let frame = Frame::over(app, before).reading_next(&moved.next);
                /*@ proof { assert(reads_exactly(frame, *app, *before, Some(moved.next), None)); } @*/
                if self.holds_on(side, &frame)? {
                    Ok(None)
                } else {
                    Ok(Some(self.broken()))
                }
            }
        }
    }

    fn holds_on<S: Evaluates>(&self, side: &mut S, frame: &Frame<'_, S::Term>) -> Step<bool> /*@ named held @*/
    /*@ ensures held == Ok::<bool, StepError>(true) ==> held_in::<S>(self.holds, *frame), @*/ {
        let holds = side.evaluated(&self.holds, frame)?;
        side.may_go_on(&holds)
    }
}

/*@ } @*/

/// Each safety rule of an app whose reads stay inside one actor, as a check. This is the only way to one.
pub fn generate_checks(app: &App) -> Vec<GeneratedCheck> {
    let mut checks = Vec::new();
    for rule in &app.rules {
        let (over, holds) = match &rule.form {
            RuleForm::SingleRecord { record, holds } => {
                (Some(CheckOver::EachRecordWritten { record: record.clone() }), holds)
            }
            RuleForm::CrossRecord { holds } => (
                inside_one_actor(app, &Reads::of(holds)).map(|group| CheckOver::NextTables { group }),
                holds,
            ),
            RuleForm::Step { record, holds } => (
                Some(CheckOver::BeforeAndAfter {
                    group: app.group_root(record).clone(),
                }),
                holds,
            ),
            // What must eventually happen can't be checked on one move, and no move changes the policy.
            RuleForm::Liveness { .. } | RuleForm::Policy { .. } => continue,
        };
        let Some(over) = over else { continue };
        checks.push(GeneratedCheck {
            rule: rule.name.clone(),
            sentence: rule.sentence.clone(),
            over,
            holds: holds.clone(),
            reads: Reads::of(holds),
        });
    }
    checks
}

/// The entity group these reads stay inside, or nothing if they read more than one actor's. Inside, the
/// answer says which group's records, if any are read.
fn inside_one_actor(app: &App, reads: &Reads) -> Option<Option<Name>> {
    let mut group: Option<&Name> = None;
    for record in reads.record_types() {
        let root = app.group_root(record);
        if group.is_some_and(|found| found != root) {
            return None;
        }
        group = Some(root);
    }
    Some(group.cloned())
}
