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

use crate::interpret::{Frame, Refusal, Tables, Transition, evaluate};
use crate::value_side::{Step, ValueSide};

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

impl Reads {
    fn of(holds: &Expr) -> Self {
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
    fn record_types(&self) -> impl Iterator<Item = &Name> {
        let fields = self.fields.iter().map(|(record, _)| record);
        fields.chain(&self.tables).chain(&self.next_tables)
    }
}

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

    fn runs_on(&self, app: &App, action: &Action) -> bool {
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
    pub(crate) fn run<S: ValueSide>(
        &self,
        side: &mut S,
        app: &App,
        action: &Action,
        before: &Tables<S::Term>,
        moved: &Transition<S::Term>,
    ) -> Option<Refusal> {
        if !self.runs_on(app, action) {
            return None;
        }
        self.run_on_it(side, app, before, moved).unwrap_or_else(|why| {
            Some(Refusal::RuleUnreadable {
                rule: self.rule.clone(),
                why,
            })
        })
    }

    fn run_on_it<S: ValueSide>(
        &self,
        side: &mut S,
        app: &App,
        before: &Tables<S::Term>,
        moved: &Transition<S::Term>,
    ) -> Step<Option<Refusal>> {
        match &self.over {
            CheckOver::EachRecordWritten { record } => {
                let written = moved.written.iter().filter(|(of_type, _)| of_type == record);
                for (of_type, id) in written {
                    let table = moved
                        .next
                        .get(of_type)
                        .ok_or_else(|| crate::StepError::NoSuchTable(of_type.clone()))?;
                    let row = side.get(table, id)?;
                    let frame = Frame::over(app, &moved.next).reading_this(&row, id);
                    if !self.holds_on(side, &frame)? {
                        return Ok(Some(self.broken()));
                    }
                }
                Ok(None)
            }
            CheckOver::NextTables { .. } => {
                let frame = Frame::over(app, &moved.next);
                Ok((!self.holds_on(side, &frame)?).then(|| self.broken()))
            }
            CheckOver::BeforeAndAfter { .. } => {
                let frame = Frame::over(app, before).reading_next(&moved.next);
                Ok((!self.holds_on(side, &frame)?).then(|| self.broken()))
            }
        }
    }

    fn holds_on<S: ValueSide>(&self, side: &mut S, frame: &Frame<'_, S::Term>) -> Step<bool> {
        let holds = evaluate(side, &self.holds, frame)?;
        side.may_go_on(&holds)
    }
}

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
