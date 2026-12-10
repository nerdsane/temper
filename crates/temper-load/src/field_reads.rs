//! What an app's moves and rules read of its records, field by field: what vacuity asks of a rule and an input, and
//! what the proof receipt says of a field. It reads only the IR, so the serving crates may link it (C-15).

use alloc::collections::BTreeSet;
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::rule::{Rule, RuleForm};
use temper_ir::values::Name;
use temper_step::interpret::reads_and_writes::{ActionParts, Reads};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuleReads {
    pub fields: BTreeSet<(Name, Name)>,
    pub tables: BTreeSet<Name>,
    pub whole: BTreeSet<Name>,
    pub unsure: bool,
    pub bound_whole: bool,
}

impl RuleReads {
    pub fn of(rule: &Rule) -> Self {
        let this = match &rule.form {
            RuleForm::SingleRecord { record, .. }
            | RuleForm::Step { record, .. }
            | RuleForm::RecordLiveness { record, .. } => Some(record),
            RuleForm::CrossRecord { .. } | RuleForm::Liveness { .. } | RuleForm::Policy { .. } => None,
        };
        let mut held: Vec<&Expr> = match &rule.form {
            RuleForm::SingleRecord { holds, .. } | RuleForm::CrossRecord { holds } | RuleForm::Step { holds, .. } => {
                Vec::from([holds])
            }
            RuleForm::Liveness { when, leads_to } | RuleForm::RecordLiveness { when, leads_to, .. } => {
                Vec::from([when, leads_to])
            }
            RuleForm::Policy { .. } => Vec::new(),
        };
        held.extend(rule.helper_facts.iter().map(|fact| &fact.holds));
        let read = Reads::of(held);
        let mut reads = RuleReads {
            fields: read.fields,
            tables: read.tables,
            unsure: read.stamp,
            bound_whole: read.bound_whole,
            ..RuleReads::default()
        };
        if read.this_whole {
            match this {
                Some(record) => {
                    reads.whole.insert(record.clone());
                }
                None => reads.unsure = true,
            }
        }
        reads
    }
}

/// What the app's moves and rules read of its records: each field by its record type, each table, and each type read
/// whole, or none when one of those reads can't be tied to its fields.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldsRead {
    pub fields: BTreeSet<(Name, Name)>,
    pub tables: BTreeSet<Name>,
    pub whole: BTreeSet<Name>,
}

impl FieldsRead {
    pub fn of(app: &App) -> Option<Self> {
        let mut fields: BTreeSet<(Name, Name)> = BTreeSet::new();
        let mut tables: BTreeSet<Name> = BTreeSet::new();
        let mut whole: BTreeSet<Name> = BTreeSet::new();
        let mut unsure = false;
        for action in &app.actions {
            let parts = ActionParts::of(action);
            let exprs = parts
                .guards
                .iter()
                .chain(parts.sets.iter().map(|(_, value)| value))
                .chain(&parts.picks)
                .chain(&parts.follow_ons)
                .copied();
            let reads = Reads::of(exprs);
            if reads.this_whole {
                whole.insert(action.record.clone());
            }
            fields.extend(reads.fields);
            tables.extend(reads.tables);
            unsure |= reads.bound_whole || reads.stamp;
        }
        for rule in &app.rules {
            let reads = RuleReads::of(rule);
            fields.extend(reads.fields);
            tables.extend(reads.tables);
            whole.extend(reads.whole);
            unsure |= reads.unsure || reads.bound_whole;
        }
        (!unsure).then_some(FieldsRead { fields, tables, whole })
    }

    /// Whether one of those reads reads this field.
    pub fn reads(&self, record: &Name, field: &Name) -> bool {
        self.fields.contains(&(record.clone(), field.clone()))
            || self.tables.contains(record)
            || self.whole.contains(record)
    }
}
