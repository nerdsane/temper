use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::expr_walk::subexpressions;
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, FollowOn, GrantChange, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::module::ModuleForm;
use temper_ir::kinds::record::{Field, Record};
use temper_ir::values::{Name, Value};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatusAfter {
    OneOf(BTreeSet<Name>),
    /// Where the move computes it, with each status an arm of it names.
    Computed(BTreeSet<Name>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FromState {
    Absent,
    Status(Name),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToState {
    Status(Name),
    Computed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transition {
    pub from: FromState,
    pub action: Name,
    pub to: ToState,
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
    let mut computed = false;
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
            | Expr::Calendar { .. } => computed = true,
        }
    }
    if computed {
        StatusAfter::Computed(found)
    } else {
        StatusAfter::OneOf(found)
    }
}

pub fn starting_status(record: &Record) -> StatusAfter {
    match record.field(&record.status).and_then(|field| field.initial.as_ref()) {
        Some(Value::Sum { variant, payload: None }) => StatusAfter::OneOf(BTreeSet::from([variant.clone()])),
        Some(_) | None => StatusAfter::Computed(BTreeSet::new()),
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
                        ModuleForm::Pure | ModuleForm::Signing | ModuleForm::Verifying => &[],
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

/// A follow-on whose outcome comes back by its paths: what it asks, its applied paths, and the statuses a `WhenLeft`
/// before it names, through any `WhenHolds` between them, since each conditions the next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskedOutcome<'a> {
    pub asks: String,
    pub applied: Vec<&'a Name>,
    pub when_left: Option<&'a Vec<Name>>,
}

/// Each follow-on of this action whose outcome comes back by its paths.
pub fn asked_outcomes(action: &Action) -> Vec<AskedOutcome<'_>> {
    let mut asked = Vec::new();
    let mut when_left = None;
    for follow_on in &action.follow_ons {
        let asks: Option<(Vec<&str>, Vec<&Name>)> = match follow_on {
            FollowOn::ModuleCall { module, paths, .. } => {
                let words = vec!["module", module.as_str()];
                Some((words, paths.applied.iter().collect()))
            }
            FollowOn::OutsideCall { destination, paths, .. } => {
                let words = vec!["call", destination.as_str()];
                Some((words, paths.applied.iter().collect()))
            }
            FollowOn::Message {
                record, action, paths, ..
            } => {
                let words = vec!["message", record.as_str(), action.as_str()];
                Some((words, paths.applied.iter().collect()))
            }
            FollowOn::ToOtherApp(sent) => {
                let words = vec!["message", sent.alias.as_str(), sent.action.as_str()];
                Some((words, sent.paths.applied.iter().collect()))
            }
            FollowOn::Make { record, paths, .. } => {
                let words = vec!["make", record.as_str()];
                Some((words, paths.applied.iter().collect()))
            }
            FollowOn::Grant(change) => Some((vec!["grant"], change.paths.applied.iter().collect())),
            FollowOn::Intent { .. }
            | FollowOn::ArmTimer { .. }
            | FollowOn::CancelTimer { .. }
            | FollowOn::WhenLeft { .. }
            | FollowOn::WhenHolds { .. } => None,
        };
        if let Some((words, applied)) = asks {
            asked.push(AskedOutcome {
                asks: words.join(" "),
                applied,
                when_left,
            });
        }
        match follow_on {
            FollowOn::WhenLeft { statuses } => when_left = Some(statuses),
            FollowOn::WhenHolds { .. } => {}
            FollowOn::Intent { .. }
            | FollowOn::Message { .. }
            | FollowOn::ToOtherApp(_)
            | FollowOn::ArmTimer { .. }
            | FollowOn::CancelTimer { .. }
            | FollowOn::OutsideCall { .. }
            | FollowOn::ModuleCall { .. }
            | FollowOn::Grant(_)
            | FollowOn::Make { .. } => when_left = None,
        }
    }
    asked
}

fn inputs_read(expr: &Expr) -> BTreeSet<&Name> {
    let mut found = BTreeSet::new();
    for one in subexpressions(expr) {
        if let Expr::Input(key) = one {
            found.insert(key);
        }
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

pub fn from_states(sources: &Sources) -> Vec<FromState> {
    let statuses = |list: &[Name]| list.iter().cloned().map(FromState::Status).collect::<Vec<_>>();
    match sources {
        Sources::Absent | Sources::Imported => vec![FromState::Absent],
        Sources::Statuses(list) => statuses(list),
        Sources::Opening(list) => {
            let mut all = vec![FromState::Absent];
            all.extend(statuses(list));
            all
        }
    }
}

fn edges(action: &Name, from: &[FromState], after: &StatusAfter, out: &mut Vec<Transition>) {
    for start in from {
        let targets: Vec<ToState> = match after {
            StatusAfter::OneOf(statuses) => statuses.iter().cloned().map(ToState::Status).collect(),
            StatusAfter::Computed(named) => {
                let named = named.iter().cloned().map(ToState::Status);
                named.chain([ToState::Computed]).collect()
            }
        };
        for to in targets {
            out.push(Transition {
                from: start.clone(),
                action: action.clone(),
                to,
            });
        }
    }
}

/// Each move of the record from a status, or from before it exists, to a status, or to one computed. A computed status
/// also leads to each status its arms name.
pub fn transitions_of(app: &App, record: &Record) -> Vec<Transition> {
    let mut out = Vec::new();
    let every_status: Vec<FromState> = record
        .statuses()
        .into_iter()
        .flat_map(|statuses| statuses.keys().cloned().map(FromState::Status))
        .collect();
    for action in &app.actions {
        let writes = status_writes(app, action);
        if action.record == record.name {
            let own = writes.iter().find(|write| write.own_record);
            let from = from_states(&action.sources);
            match own {
                Some(write) => edges(&action.name, &from, &write.after, &mut out),
                None => {
                    for start in from {
                        let to = match &start {
                            FromState::Status(status) => ToState::Status(status.clone()),
                            FromState::Absent => match starting_status(record) {
                                StatusAfter::OneOf(statuses) => {
                                    statuses.into_iter().next().map_or(ToState::Computed, ToState::Status)
                                }
                                StatusAfter::Computed(_) => ToState::Computed,
                            },
                        };
                        out.push(Transition {
                            from: start,
                            action: action.name.clone(),
                            to,
                        });
                    }
                }
            }
        }
        let of_a_child = writes
            .iter()
            .filter(|write| !write.own_record && write.record.name == record.name);
        for write in of_a_child {
            if write.spawned {
                edges(&action.name, &[FromState::Absent], &write.after, &mut out);
            } else {
                edges(&action.name, &every_status, &write.after, &mut out);
            }
        }
    }
    out
}
