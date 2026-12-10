//! The proof receipt (t-temper-v2-proof-receipt): what an admitted bundle's verdict and IR already say, as data a page
//! shows without reading the sheet's words. It decides nothing and adds nothing to the verdict: each rule's outcome is
//! the verdict's own (S-VERIFY-03, which has no other verdict), and each bound is the basis's line as admission wrote it.

use alloc::string::String;
use alloc::vec::Vec;

use alloc::collections::BTreeSet;
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Effect, Sources, Target};
use temper_ir::kinds::module::ModuleForm;
use temper_ir::kinds::policy::{Statement, What};
use temper_ir::kinds::rule::RuleForm;
use temper_ir::kinds::timer::TimerWhen;
use temper_ir::values::Name;
use temper_ir::verdict_record::{Basis, RuleOutcome, VerdictRecord};
use temper_step::interpret::reads_and_writes::Reads;

use crate::field_reads::FieldsRead;

/// One rule: its sentence, its form, and the verdict's outcome for it, none when the step that gives one did not run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleFact {
    pub name: Name,
    pub sentence: String,
    pub form: &'static str,
    pub outcome: Option<RuleOutcome>,
}

/// One field of a record type: whether any guard, effect, follow-on, rule, policy condition or timer of the app reads
/// it (none when one of those reads can't be tied to its fields; a status field is read by every action that starts
/// from a status), and whether a move on a record that exists sets it. A field nothing reads is still served to whoever may read its record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldFact {
    pub record: Name,
    pub field: Name,
    pub read: Option<bool>,
    pub changed: bool,
}

/// One module the app's contracts name: its form, and whether the verdict lets a node run what admission compiled of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleFact {
    pub name: Name,
    pub form: &'static str,
    pub admitted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub rules: Vec<RuleFact>,
    pub fields: Vec<FieldFact>,
    pub modules: Vec<ModuleFact>,
    pub basis: Basis,
}

pub fn receipt_of(app: &App, record: &VerdictRecord) -> Receipt {
    let outcome = |name: &Name| {
        record
            .rules
            .iter()
            .find(|verdict| verdict.rule == name.as_str())
            .map(|verdict| verdict.outcome)
    };
    let rules = app
        .rules
        .iter()
        .map(|rule| RuleFact {
            name: rule.name.clone(),
            sentence: String::from(rule.sentence.0.trim()),
            form: form_of(&rule.form),
            outcome: outcome(&rule.name),
        })
        .collect();
    let read = every_read(app);
    let changed = changed_after_made(app);
    let fields = app
        .records
        .iter()
        .flat_map(|of| {
            of.fields.iter().map(|field| FieldFact {
                record: of.name.clone(),
                field: field.name.clone(),
                read: read.as_ref().map(|read| read.reads(&of.name, &field.name)),
                changed: changed.contains(&(of.name.clone(), field.name.clone())),
            })
        })
        .collect();
    let admitted = |name: &Name| {
        record
            .modules
            .iter()
            .any(|line| line.split(' ').next() == Some(name.as_str()))
    };
    let modules = app
        .module_contracts
        .iter()
        .map(|contract| ModuleFact {
            name: contract.name.clone(),
            form: module_form(&contract.form),
            admitted: admitted(&contract.name),
        })
        .collect();
    Receipt {
        rules,
        fields,
        modules,
        basis: record.basis.clone(),
    }
}

/// What the app's moves and rules read ([`FieldsRead`]), with what its policy's conditions and its timers' waits read.
fn every_read(app: &App) -> Option<FieldsRead> {
    let mut read = FieldsRead::of(app)?;
    for record in &app.records {
        if app
            .actions
            .iter()
            .any(|action| action.record == record.name && on_a_record_that_exists(&action.sources))
        {
            read.fields.insert((record.name.clone(), record.status.clone()));
        }
    }
    let conditions = app
        .policy
        .statements
        .iter()
        .filter_map(|statement| Some((statement_record(statement), statement.condition.as_ref()?)));
    let waits = app.timers.iter().filter_map(|timer| match &timer.when {
        TimerWhen::Wait { after } | TimerWhen::WhileIn { after, .. } => Some((Some(&timer.record), after)),
        TimerWhen::Cron { .. } => None,
    });
    for (record, expr) in conditions.chain(waits) {
        let reads = Reads::of([expr]);
        if reads.bound_whole || reads.stamp {
            return None;
        }
        if reads.this_whole {
            read.whole.insert(record?.clone());
        }
        read.fields.extend(reads.fields);
        read.tables.extend(reads.tables);
    }
    Some(read)
}

/// The fields some move sets on a record that already exists: any field an action that starts from a status sets, its
/// own record's or a child's. A field set only as its record is made, a spawned child's included, is not among them.
fn changed_after_made(app: &App) -> BTreeSet<(Name, Name)> {
    let mut changed = BTreeSet::new();
    for action in app
        .actions
        .iter()
        .filter(|action| on_a_record_that_exists(&action.sources))
    {
        for effect in &action.effects {
            match effect {
                Effect::Set { on, field, .. } => {
                    let record = match on {
                        Target::This => &action.record,
                        Target::Child { record, .. } => record,
                    };
                    changed.insert((record.clone(), field.clone()));
                }
                Effect::Spawn { .. } => {}
            }
        }
    }
    changed
}

/// Whether a move of this action may run on a record that exists, so its status chose it.
fn on_a_record_that_exists(sources: &Sources) -> bool {
    match sources {
        Sources::Statuses(_) | Sources::Opening(_) => true,
        Sources::Absent | Sources::Imported => false,
    }
}

fn statement_record(statement: &Statement) -> Option<&Name> {
    match &statement.what {
        What::Moves { record, .. } | What::Reads { record, .. } => Some(&record.0),
        What::ReadsOfApp(_) | What::ChangesOfApp(_) => None,
    }
}

fn form_of(form: &RuleForm) -> &'static str {
    match form {
        RuleForm::SingleRecord { .. } => "single-record",
        RuleForm::CrossRecord { .. } => "cross-record",
        RuleForm::Liveness { .. } => "liveness",
        RuleForm::RecordLiveness { .. } => "record-liveness",
        RuleForm::Step { .. } => "step",
        RuleForm::Policy { .. } => "policy",
    }
}

fn module_form(form: &ModuleForm) -> &'static str {
    match form {
        ModuleForm::Pure => "pure",
        ModuleForm::Calling { .. } => "calling",
        ModuleForm::Signing => "signing",
        ModuleForm::Verifying => "verifying",
    }
}
