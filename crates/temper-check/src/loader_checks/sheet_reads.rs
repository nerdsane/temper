//! What the policy sheet reads of an app's effects, follow-ons and expressions (S-POLICY-08). Like the loader's
//! checks, these only read the IR's typed lists, computing no next record and no obligation.
//!
//! What this can't see: a personal value that reached a door by a way other than a read of its field in the request
//! itself or in a calling module's input: a pure module's answer taken by a later move, or a copy in a field not marked
//! personal. S-LOG-08 refuses both at admission, so what passes that leaves only these reads. A whole table read, as
//! a request that names one and a bound row of it, counts as every personal field of the type, so this errs towards
//! showing a flow.

use alloc::collections::BTreeSet;
use alloc::vec;
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, GrantChange, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::module::ModuleForm;
use temper_ir::kinds::record::{Field, Record};
use temper_ir::values::{Name, Value};

/// Where a move leaves a status field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatusAfter {
    /// One of these, whichever way the move goes.
    OneOf(BTreeSet<Name>),
    /// Whatever the move computes, which a reader of the table can't name.
    Computed,
}

/// A status a move writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusWrite<'a> {
    pub record: &'a Record,
    /// Is this the record the move is on? Otherwise it is a child of its entity group.
    pub own_record: bool,
    /// Does the move make this record here?
    pub spawned: bool,
    pub after: StatusAfter,
}

/// A personal value a move hands to a door.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonalFlow<'a> {
    pub action: &'a Name,
    pub record: &'a Name,
    pub field: &'a Name,
    pub destination: &'a Name,
    /// The calling module it goes through, if it does not go straight there.
    pub through: Option<&'a Name>,
}

/// Is this field's value personal to someone (S-LOG-08)?
pub const fn is_personal(field: &Field) -> bool {
    field.personal_to.is_some() || field.elements_owned_by.is_some() || field.third_party.is_some()
}

/// The status values this expression can come to, when each is one the expression writes out.
fn statuses_of(value: &Expr) -> StatusAfter {
    let mut found = BTreeSet::new();
    let mut waiting = vec![value];
    while let Some(one) = waiting.pop() {
        match one {
            Expr::Variant { name, payload: None } => {
                found.insert(name.clone());
            }
            Expr::Literal(Value::Sum { variant, payload: None }) => {
                found.insert(variant.clone());
            }
            Expr::If { then, otherwise, .. } => {
                waiting.push(then);
                waiting.push(otherwise);
            }
            Expr::Match { arms, .. } => waiting.extend(arms.iter().map(|arm| &arm.body)),
            Expr::Variant { .. }
            | Expr::Literal(..)
            | Expr::Bound(..)
            | Expr::This
            | Expr::OwnId
            | Expr::Sender
            | Expr::Table(..)
            | Expr::NextTable(..)
            | Expr::Input(..)
            | Expr::Context(..)
            | Expr::CausedBy(..)
            | Expr::CallerIs(..)
            | Expr::AgentKindIs(..)
            | Expr::Field { .. }
            | Expr::Stamp { .. }
            | Expr::Unary(..)
            | Expr::Binary(..)
            | Expr::Many(..)
            | Expr::MakeRecord(..)
            | Expr::With { .. }
            | Expr::MakeMap(..)
            | Expr::Put { .. }
            | Expr::Bind { .. }
            | Expr::Fold { .. }
            | Expr::Format { .. }
            | Expr::CronNext { .. }
            | Expr::Digest(..)
            | Expr::Calendar { .. } => return StatusAfter::Computed,
        }
    }
    StatusAfter::OneOf(found)
}

/// The status a record of this type has before anything writes one.
pub fn starting_status(record: &Record) -> StatusAfter {
    match record.field(&record.status).and_then(|field| field.initial.as_ref()) {
        Some(Value::Sum { variant, payload: None }) => StatusAfter::OneOf(BTreeSet::from([variant.clone()])),
        Some(_) | None => StatusAfter::Computed,
    }
}

/// Each status this move writes, on its own record or on a child of its entity group. A move with none on its own
/// record leaves it where it was.
pub fn status_writes<'a>(app: &'a App, action: &'a Action) -> Vec<StatusWrite<'a>> {
    let mut writes = Vec::new();
    for effect in &action.effects {
        match effect {
            Effect::Set { on, field, value } => {
                let (written, own_record) = match on {
                    Target::This => (&action.record, true),
                    Target::Child { record, .. } => (record, false),
                };
                if let Some(record) = app.record(written).filter(|record| record.status == *field) {
                    writes.push(StatusWrite {
                        record,
                        own_record,
                        spawned: false,
                        after: statuses_of(value),
                    });
                }
            }
            Effect::Spawn { record, fields, .. } => {
                if let Some(record) = app.record(record) {
                    let after = fields
                        .get(&record.status)
                        .map_or_else(|| starting_status(record), statuses_of);
                    writes.push(StatusWrite {
                        record,
                        own_record: false,
                        spawned: true,
                        after,
                    });
                }
            }
        }
    }
    writes
}

/// Each personal field of a record type, as what it is read from.
fn personal_fields_of<'a>(app: &'a App, record: &'a Name) -> Vec<(&'a Name, &'a Name)> {
    let fields = app.record(record).into_iter().flat_map(|record| &record.fields);
    let personal = fields.filter(|field| is_personal(field));
    personal.map(|field| (record, &field.name)).collect()
}

/// Each personal field this expression reads, by its record type and its name. A record read whole reads them all.
fn personal_reads<'a>(app: &'a App, action: &'a Action, expr: &'a Expr) -> BTreeSet<(&'a Name, &'a Name)> {
    let mut found = BTreeSet::new();
    let mut waiting = vec![(expr, false)];
    while let Some((one, field_of_it)) = waiting.pop() {
        if let Expr::Field { of, record, field } = one {
            let is_it = app
                .record(record)
                .and_then(|held| held.field(field))
                .is_some_and(is_personal);
            if is_it {
                found.insert((record, field));
            }
            waiting.push((&**of, true));
            continue;
        }
        if !field_of_it {
            if matches!(one, Expr::This) {
                found.extend(personal_fields_of(app, &action.record));
            }
            if let Expr::Table(record) = one {
                found.extend(personal_fields_of(app, record));
            }
        }
        waiting.extend(one.parts().into_iter().map(|part| (part, field_of_it)));
    }
    found
}

/// Every flow of a personal value into a door: a read of one in the request of an outside call, or in the input of a
/// calling module, which counts as reaching each destination the module may call.
pub fn personal_flows(app: &App) -> Vec<PersonalFlow<'_>> {
    let mut flows = Vec::new();
    for action in &app.actions {
        for follow_on in &action.follow_ons {
            match follow_on {
                FollowOn::OutsideCall {
                    destination, request, ..
                } => {
                    for (record, field) in personal_reads(app, action, request) {
                        flows.push(PersonalFlow {
                            action: &action.name,
                            record,
                            field,
                            destination,
                            through: None,
                        });
                    }
                }
                FollowOn::ModuleCall { module, input, .. } => {
                    let contract = app.module_contracts.iter().find(|contract| contract.name == *module);
                    let destinations = contract.into_iter().flat_map(|contract| match &contract.form {
                        ModuleForm::Calling { destinations } => destinations.as_slice(),
                        ModuleForm::Pure => &[],
                    });
                    for destination in destinations {
                        for (record, field) in personal_reads(app, action, input) {
                            flows.push(PersonalFlow {
                                action: &action.name,
                                record,
                                field,
                                destination,
                                through: Some(module),
                            });
                        }
                    }
                }
                FollowOn::Intent { .. }
                | FollowOn::Message { .. }
                | FollowOn::ToOtherApp(_)
                | FollowOn::ArmTimer { .. }
                | FollowOn::CancelTimer { .. }
                | FollowOn::Grant(_)
                | FollowOn::Make { .. }
                | FollowOn::WhenLeft { .. }
                | FollowOn::WhenHolds { .. } => {}
            }
        }
    }
    flows
}

/// Each input key whose value this expression reads.
fn inputs_read(expr: &Expr) -> BTreeSet<&Name> {
    let mut found = BTreeSet::new();
    let mut waiting = vec![expr];
    while let Some(one) = waiting.pop() {
        if let Expr::Input(key) = one {
            found.insert(key);
        }
        waiting.extend(one.parts());
    }
    found
}

/// The input keys this move keeps in a personal field, which are what its shape marks personal.
pub fn personal_inputs<'a>(app: &'a App, action: &'a Action) -> BTreeSet<&'a Name> {
    let personal_in = |record: &Name, field: &Name| {
        let held = app.record(record).and_then(|record| record.field(field));
        held.is_some_and(is_personal)
    };
    let mut found = BTreeSet::new();
    for effect in &action.effects {
        match effect {
            Effect::Set { on, field, value } => {
                let record = match on {
                    Target::This => &action.record,
                    Target::Child { record, .. } => record,
                };
                if personal_in(record, field) {
                    found.extend(inputs_read(value));
                }
            }
            Effect::Spawn { record, fields, .. } => {
                let personal = fields.iter().filter(|(field, _)| personal_in(record, field));
                found.extend(personal.flat_map(|(_, value)| inputs_read(value)));
            }
        }
    }
    found
}

/// Each grant this move asks for, given or taken.
pub fn grant_changes(action: &Action) -> Vec<&GrantChange> {
    let mut changes = Vec::new();
    for follow_on in &action.follow_ons {
        if let FollowOn::Grant(change) = follow_on {
            changes.push(&**change);
        }
    }
    changes
}
