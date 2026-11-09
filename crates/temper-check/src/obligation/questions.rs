//! An app's rules as questions for the solvers (S-VERIFY-03, S-VERIFY-05), in the language the small checker reads.
//! What each question means is what `proofs/lean/translation/Translation/Questions.lean` says: by induction over moves, each action on what
//! a rule reads keeps the rule, with other records standing as functions of an id, so one question covers any
//! number of records. The moves are the one step's own, run over solver terms (`sorted_terms`), so nothing here
//! says what an action does.
//!
//! A question is what would be false of a rule: a fact that can hold only if some move breaks it. So `unsat`
//! says no move does, and only a proof the checker accepts makes that count.
//!
//! This differs from Lean's model where the IR is richer than it, and in how it asks:
//!
//! - One question per rule, not one per action. The disjunction of what would break the rule under each move
//!   is unsatisfiable exactly when each is, each action having inputs of its own. A move that leaves what the
//!   rule reads as it was has no disjunct, since it could only say a thing and its negation. B-04 charges each
//!   start of a solver, and its numbers leave a rule room for two.
//! - A status and any other sum are closed datatypes. Lean's `Valid` takes any string for a status, so a proof
//!   here is not yet a proof of that: `a_question_about_declared_statuses_is_not_valid`.
//! - A cross-record rule is one formula over whole tables with quantifiers, as `temper-ir` holds it, where Lean
//!   has "for any two different records". Its hypothesis and conclusion are the whole rule.
//! - A move may write children of its entity group, and each record of the rule's type it writes is asked about.
//!   Lean's moves write one record.
//! - Text is a declared sort, with its literals distinct by an assert, as Lean's strings are.
//! - A value this language has no form for is left unknown (`sorted_terms`), which can only lose a proof.
//! - A liveness rule has no question yet. `leads_to_outline` in the IR is a list of states, and Lean's outline
//!   names a follow-on and the actions that arrive, and nothing lowers one to the other. So none is proven.

use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Sources};
use temper_ir::kinds::expr::{BindOp, Expr, UnaryOp};
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::values::Name;
use temper_step::interpret::{Decided, Frame, Tables, Transition, evaluate, transition};
use temper_step::value_side::ValueSide;

use super::sorted_terms::{OnSortedTerms, Term, all_of, any_of, implies_text, not_text, rows_before};
use crate::checker::verdict::{Reach, RuleKind};

/// Why a rule has no question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoQuestion {
    /// A liveness rule: nothing lowers the IR's outline to what Lean's questions read.
    LivenessHasNoOutlineLowering,
    /// A rule about the policy reads no record, so it is the policy's own check that holds it (S-VERIFY-10).
    PolicyIsReadByItsOwnCheck,
    /// Its value on the records after a move is one this language has no form for.
    ReadsWhatHasNoForm,
    /// The step could not run on one of its moves over solver terms.
    StepCouldNotRun,
}

/// One rule, as the solvers are asked about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleObligation {
    pub rule: Name,
    pub kind: RuleKind,
    /// The questions that prove it, each to come back unsatisfiable, or why it has none.
    pub questions: Result<Vec<String>, NoQuestion>,
}

/// How the moves of a rule go into questions. The gate asks one per rule. `checks/explorer` also measures one
/// per move, which is how Lean's model says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asking {
    OnePerRule,
    OnePerMove,
}

/// One case of one action, over solver terms.
struct OneMove<'a> {
    action: &'a Action,
    /// Whether its own record is there before it.
    own: Option<bool>,
    moved: Transition<Term>,
    /// All it must meet to go through.
    conditions: Vec<Rc<str>>,
}

/// The cases of an action: an opening action moves a record that is there, and makes one that is not.
fn own_record_cases(action: &Action) -> &'static [Option<bool>] {
    const THERE: &[Option<bool>] = &[Some(true)];
    const NOT_THERE: &[Option<bool>] = &[Some(false)];
    const BOTH: &[Option<bool>] = &[Some(true), Some(false)];
    match &action.sources {
        Sources::Absent => NOT_THERE,
        Sources::Statuses(_) => THERE,
        Sources::Opening(_) => BOTH,
    }
}

/// Every move of an app over solver terms, and the actions whose step could not run. A move that can't run is
/// no proof of anything, so a rule gets no question while one is left out.
fn moves_of<'a>(app: &'a App, side: &mut OnSortedTerms<'a>, before: &Tables<Term>) -> (Vec<OneMove<'a>>, Vec<Name>) {
    let mut moves = Vec::new();
    let mut could_not_run = Vec::new();
    let moved_id = side.moved_id();
    for action in &app.actions {
        for case in own_record_cases(action) {
            side.begin_move(action, *case);
            let decided = transition(side, app, action, before, &moved_id);
            let conditions = side.end_move();
            match decided {
                Ok(Decided::Applied(moved)) => moves.push(OneMove {
                    action,
                    own: *case,
                    moved,
                    conditions,
                }),
                Ok(Decided::Refused(_)) | Err(_) => could_not_run.push(action.name.clone()),
            }
        }
    }
    (moves, could_not_run)
}

/// What a move may assume, and what it owes.
type Owed = (Vec<Rc<str>>, Vec<Rc<str>>);

/// What the rules say on these records.
struct Reading<'a> {
    app: &'a App,
    side: OnSortedTerms<'a>,
}

impl<'a> Reading<'a> {
    fn on_tables(&mut self, holds: &Expr, tables: &Tables<Term>, next: Option<&Tables<Term>>) -> Option<Rc<str>> {
        self.side.begin_reading();
        let frame = Frame::over(self.app, tables);
        let frame = match next {
            Some(next) => frame.reading_next(next),
            None => frame,
        };
        let said = evaluate(&mut self.side, holds, &frame).ok()?;
        self.side.truth_text(&said)
    }

    fn on_row(&mut self, holds: &Expr, tables: &Tables<Term>, row: &Term, id: &Term) -> Option<Rc<str>> {
        self.side.begin_reading();
        let frame = Frame::over(self.app, tables).reading_this(row, id);
        let said = evaluate(&mut self.side, holds, &frame).ok()?;
        self.side.truth_text(&said)
    }

    /// The helper facts on these tables: each can be assumed before a move, and each must hold after it.
    fn helpers_on(&mut self, rule: &Rule, tables: &Tables<Term>) -> Option<Vec<Rc<str>>> {
        let mut said = Vec::new();
        for helper in &rule.helper_facts {
            said.push(self.on_tables(&helper.holds, tables, None)?);
        }
        Some(said)
    }

    /// What a move may assume and what it owes for a rule on one record: every record of its type the move wrote.
    /// `None` if the rule can't be written on what the move left.
    fn single_record(&mut self, record: &Name, holds: &Expr, one: &OneMove<'_>, before: &Tables<Term>) -> Option<Owed> {
        let mut assumed = Vec::new();
        let mut owed = Vec::new();
        let (table_before, table_after) = (before.get(record)?, one.moved.next.get(record)?);
        for (written, id) in &one.moved.written {
            if written != record {
                continue;
            }
            let there_before = self.side.has_key(table_before, id).ok()?;
            let there_before = self.side.truth_text(&there_before)?;
            if &*there_before != "false" {
                let row = self.side.get(table_before, id).ok()?;
                if let Some(held) = self.on_row(holds, before, &row, id) {
                    assumed.push(Rc::from(implies_text(&there_before, &held)));
                }
            }
            let row = self.side.get(table_after, id).ok()?;
            owed.push(self.on_row(holds, &one.moved.next, &row, id)?);
        }
        Some((assumed, owed))
    }

    /// What this move may assume and what it owes for this rule.
    fn of_move(&mut self, rule: &Rule, one: &OneMove<'a>, before: &Tables<Term>) -> Option<Owed> {
        self.side.reading_of(one.action, one.own);
        let (mut assumed, mut owed) = match &rule.form {
            RuleForm::SingleRecord { record, holds } => self.single_record(record, holds, one, before)?,
            RuleForm::CrossRecord { holds } => {
                let mut assumed = alloc::vec![self.on_tables(holds, before, None)?];
                if let Some(exists) = one.own {
                    assumed.push(self.side.own_record_fact(&one.action.record, exists));
                }
                (assumed, alloc::vec![self.on_tables(holds, &one.moved.next, None)?])
            }
            RuleForm::Step { record, holds } => {
                if one.moved.written.iter().any(|(written, _)| written == record) {
                    let mut assumed = Vec::new();
                    if let Some(exists) = one.own {
                        assumed.push(self.side.own_record_fact(&one.action.record, exists));
                    }
                    (
                        assumed,
                        alloc::vec![self.on_tables(holds, before, Some(&one.moved.next))?],
                    )
                } else {
                    (Vec::new(), Vec::new())
                }
            }
            RuleForm::Liveness { .. } | RuleForm::Policy { .. } => return None,
        };
        assumed.extend(self.helpers_on(rule, before)?);
        owed.extend(self.helpers_on(rule, &one.moved.next)?);
        Some((assumed, owed))
    }
}

/// What would break the rule under one move, or nothing if this move can't: it wrote none of what the rule reads,
/// or what it owes is what it may assume.
fn breaking(conditions: &[Rc<str>], assumed: &[Rc<str>], owed: &[Rc<str>]) -> Option<String> {
    let left: Vec<&str> = owed
        .iter()
        .map(|said| &**said)
        .filter(|said| *said != "true" && !assumed.iter().any(|held| &**held == *said))
        .collect();
    if left.is_empty() {
        return None;
    }
    let broken: Vec<String> = left.iter().map(|said| not_text(said)).collect();
    let broken = any_of(broken.iter().map(String::as_str));
    let facts = conditions.iter().chain(assumed).map(|fact| &**fact);
    let facts = facts.chain(core::iter::once(broken.as_str()));
    Some(all_of(facts))
}

/// A question that says this can hold.
fn question(side: &OnSortedTerms<'_>, fact: &str) -> String {
    let asserted = format!("(assert {fact})\n");
    let mut text = side.declared().for_facts(&asserted);
    text.push_str(&asserted);
    text
}

fn kind_of(rule: &Rule) -> RuleKind {
    match rule.form {
        RuleForm::Liveness { .. } => RuleKind::Liveness,
        RuleForm::SingleRecord { .. }
        | RuleForm::CrossRecord { .. }
        | RuleForm::Step { .. }
        | RuleForm::Policy { .. } => RuleKind::Safety,
    }
}

/// Every rule of an app as questions.
pub fn obligations_of(app: &App, asking: Asking) -> Vec<RuleObligation> {
    let mut side = OnSortedTerms::new(app);
    let before = rows_before(app);
    let (moves, could_not_run) = moves_of(app, &mut side, &before);
    let mut reading = Reading { app, side };
    let mut all = Vec::new();
    for rule in &app.rules {
        let questions = match &rule.form {
            RuleForm::Liveness { .. } => Err(NoQuestion::LivenessHasNoOutlineLowering),
            RuleForm::Policy { .. } => Err(NoQuestion::PolicyIsReadByItsOwnCheck),
            RuleForm::SingleRecord { .. } | RuleForm::CrossRecord { .. } | RuleForm::Step { .. } => {
                questions_of_rule(&mut reading, rule, &moves, &could_not_run, &before, asking)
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

fn questions_of_rule<'a>(
    reading: &mut Reading<'a>,
    rule: &Rule,
    moves: &[OneMove<'a>],
    could_not_run: &[Name],
    before: &Tables<Term>,
    asking: Asking,
) -> Result<Vec<String>, NoQuestion> {
    if !could_not_run.is_empty() {
        return Err(NoQuestion::StepCouldNotRun);
    }
    let mut broken = Vec::new();
    for one in moves {
        let Some((assumed, owed)) = reading.of_move(rule, one, before) else {
            return Err(NoQuestion::ReadsWhatHasNoForm);
        };
        broken.extend(breaking(&one.conditions, &assumed, &owed));
    }
    Ok(match asking {
        Asking::OnePerRule => {
            let fact = any_of(broken.iter().map(String::as_str));
            alloc::vec![question(&reading.side, &fact)]
        }
        Asking::OnePerMove => broken.iter().map(|fact| question(&reading.side, fact)).collect(),
    })
}

/// How far a rule's reads reach. The per-move check of a rule that reads no record but its own, or only inside one
/// entity group, sees all it reads. A rule over a whole table of a type with no children reads across actors, each
/// holding one such record, and so does one that compares two records at the top of a group: those two are never
/// in one actor. No claim covers a rule yet, so what crosses actors is uncovered.
pub fn reach_of(app: &App, rule: &Rule) -> Reach {
    let holds = match &rule.form {
        RuleForm::SingleRecord { .. } | RuleForm::Step { .. } | RuleForm::Policy { .. } => return Reach::OneActor,
        RuleForm::CrossRecord { holds } => holds,
        RuleForm::Liveness { when, leads_to } => {
            let mut tables = Vec::new();
            tables_read(when, &mut tables);
            tables_read(leads_to, &mut tables);
            return reach_of_tables(app, &tables, when, leads_to);
        }
    };
    let mut tables = Vec::new();
    tables_read(holds, &mut tables);
    reach_of_tables(app, &tables, holds, holds)
}

fn reach_of_tables(app: &App, tables: &[Name], one: &Expr, other: &Expr) -> Reach {
    let Some((first, rest)) = tables.split_first() else {
        return Reach::OneActor;
    };
    let root = app.group_root(first);
    let has_children = app
        .records
        .iter()
        .any(|record| record.parent.is_some() && app.group_root(&record.name) == root);
    if !has_children || rest.iter().any(|table| app.group_root(table) != root) {
        return Reach::AcrossActorsUncovered;
    }
    let mut binders = 0_u64;
    count_binders_over(root, one, &mut binders);
    if !core::ptr::eq(one, other) {
        count_binders_over(root, other, &mut binders);
    }
    if binders > 1 {
        Reach::AcrossActorsUncovered
    } else {
        Reach::OneActor
    }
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

/// How many binders range over the ids of this table.
fn count_binders_over(root: &Name, expr: &Expr, count: &mut u64) {
    let mut pending = alloc::vec![expr];
    while let Some(current) = pending.pop() {
        if let Expr::Bind {
            op: BindOp::ForAll | BindOp::Exists,
            over,
            ..
        } = current
            && let Expr::Unary(UnaryOp::Keys, table) = over.as_ref()
            && let Expr::Table(record) = table.as_ref()
            && record == root
        {
            *count = count.saturating_add(1);
        }
        pending.extend(current.parts());
    }
}
