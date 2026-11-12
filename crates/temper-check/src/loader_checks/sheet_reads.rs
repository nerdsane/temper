use alloc::collections::BTreeSet;
use alloc::vec;
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, GrantChange, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::module::ModuleForm;
use temper_ir::kinds::record::{Field, Record};
use temper_ir::values::{Name, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatusAfter {
    OneOf(BTreeSet<Name>),
    Computed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusWrite<'a> {
    pub record: &'a Record,
    pub own_record: bool,
    pub spawned: bool,
    pub after: StatusAfter,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonalFlow<'a> {
    pub action: &'a Name,
    pub record: &'a Name,
    pub field: &'a Name,
    pub destination: &'a Name,
    pub through: Option<&'a Name>,
}

pub const fn is_personal(field: &Field) -> bool {
    field.personal_to.is_some() || field.elements_owned_by.is_some() || field.third_party.is_some()
}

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

pub fn starting_status(record: &Record) -> StatusAfter {
    match record.field(&record.status).and_then(|field| field.initial.as_ref()) {
        Some(Value::Sum { variant, payload: None }) => StatusAfter::OneOf(BTreeSet::from([variant.clone()])),
        Some(_) | None => StatusAfter::Computed,
    }
}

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

fn personal_fields_of<'a>(app: &'a App, record: &'a Name) -> Vec<(&'a Name, &'a Name)> {
    let fields = app.record(record).into_iter().flat_map(|record| &record.fields);
    let personal = fields.filter(|field| is_personal(field));
    personal.map(|field| (record, &field.name)).collect()
}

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

pub fn grant_changes(action: &Action) -> Vec<&GrantChange> {
    let mut changes = Vec::new();
    for follow_on in &action.follow_ons {
        if let FollowOn::Grant(change) = follow_on {
            changes.push(&**change);
        }
    }
    changes
}
