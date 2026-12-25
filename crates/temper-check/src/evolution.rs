use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::action::Action;
use temper_ir::kinds::record::Record;
use temper_ir::kinds::timer::TimerWhen;
use temper_ir::values::Name;
use temper_step::interpret::{FollowOnName, names_of_a_follow_on};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    Regrouped {
        record: Name,
        was: Option<Name>,
        now: Option<Name>,
    },
    NewUniqueKey {
        record: Name,
        key: Name,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Strands {
    TypeNotDeclared,
    StateNotDeclared { status: Name },
    FieldDoesNotFit { field: Name },
    FieldNotStarted { field: Name },
    NamesAMissingAction { action: Name },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strand {
    pub record: Name,
    pub strands: Strands,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Compared {
    pub refused: Vec<Refused>,
    pub strands: Vec<Strand>,
}

pub const NOT_CHECKED: &str = "a rule of the new version false for a state of the old one, and a state that can never move although it has an outgoing action, need the prover over both versions, which has not landed";

impl Refused {
    pub fn says(&self) -> String {
        match self {
            Self::Regrouped { record, was, now } => format!(
                "{} is owned by {} in the old version and by {} in this one, which would move its stored records to another actor: keep its parent, and regroup through a new record type with a converter, or a new app",
                record.as_str(),
                was.as_ref().map_or("no parent", Name::as_str),
                now.as_ref().map_or("no parent", Name::as_str),
            ),
            Self::NewUniqueKey { record, key } => format!(
                "{} gains the unique key {}, and its stored values hold no claim, so a create could take one a stored record holds: declare the key on a new record type, with a converter that moves the records there",
                record.as_str(),
                key.as_str(),
            ),
        }
    }
}

impl Strand {
    pub fn says(&self) -> String {
        let record = self.record.as_str();
        match &self.strands {
            Strands::TypeNotDeclared => format!(
                "{record}: this version declares no such type, so its stored records go to Quarantine: keep the type, or convert them into one this version declares"
            ),
            Strands::StateNotDeclared { status } => format!(
                "{record} in {}: this version declares no such status, so those records go to Quarantine: add a converter on {record} from the old version that sets its status to one this version declares",
                status.as_str()
            ),
            Strands::FieldDoesNotFit { field } => format!(
                "{record}'s {}: its stored values would not be of its type here, so those records go to Quarantine: give the field an initial value, or add a converter on {record} from the old version that sets it",
                field.as_str()
            ),
            Strands::FieldNotStarted { field } => format!(
                "{record}'s {}: this version adds it with no initial value, and no stored {record} holds it, so any move that reads it on one of them stops: give the field an initial value, or add a converter on {record} from the old version that sets it",
                field.as_str()
            ),
            Strands::NamesAMissingAction { action } => format!(
                "{record}: work its moves leave names {}, which this version lacks, so a record with that work pending goes to Quarantine: keep {}",
                action.as_str(),
                action.as_str()
            ),
        }
    }
}

fn converts(new: &App, old_hash: &[u8], record: &Name, field: &Name) -> bool {
    new.converters.iter().any(|converter| {
        converter.record == *record
            && converter.from_version.as_slice() == old_hash
            && converter.fields.get(field).is_some()
    })
}

pub fn compare(old: &App, new: &App, old_hash: &[u8]) -> Compared {
    let mut compared = Compared::default();
    for was in &old.records {
        let Some(now) = new.record(&was.name) else {
            compared.strands.push(Strand {
                record: was.name.clone(),
                strands: Strands::TypeNotDeclared,
            });
            continue;
        };
        refusals_of(was, now, &mut compared.refused);
        compared
            .strands
            .extend(strands_of(was, now, new, old_hash).into_iter().map(|strands| Strand {
                record: was.name.clone(),
                strands,
            }));
    }
    for action in &old.actions {
        for missing in missing_names(action, new) {
            let strand = Strand {
                record: action.record.clone(),
                strands: Strands::NamesAMissingAction { action: missing },
            };
            if !compared.strands.contains(&strand) {
                compared.strands.push(strand);
            }
        }
    }
    for timer in &old.timers {
        let on_a_status = matches!(timer.when, TimerWhen::WhileIn { .. });
        if on_a_status && new.timer(&timer.name).is_none() && new.action(&timer.record, &timer.name).is_none() {
            let strand = Strand {
                record: timer.record.clone(),
                strands: Strands::NamesAMissingAction {
                    action: timer.name.clone(),
                },
            };
            if !compared.strands.contains(&strand) {
                compared.strands.push(strand);
            }
        }
    }
    compared
}

fn refusals_of(was: &Record, now: &Record, refused: &mut Vec<Refused>) {
    if was.parent != now.parent {
        refused.push(Refused::Regrouped {
            record: was.name.clone(),
            was: was.parent.clone(),
            now: now.parent.clone(),
        });
    }
    for key in &now.alternate_ids {
        if !was.alternate_ids.iter().any(|old| old.name == key.name) {
            refused.push(Refused::NewUniqueKey {
                record: was.name.clone(),
                key: key.name.clone(),
            });
        }
    }
}

fn strands_of(was: &Record, now: &Record, new: &App, old_hash: &[u8]) -> Vec<Strands> {
    let mut found = Vec::new();
    let declared = now.statuses();
    let status_converted = converts(new, old_hash, &now.name, &now.status);
    for (status, _) in was.statuses().into_iter().flat_map(|statuses| statuses.iter()) {
        let still = declared.is_some_and(|declared| declared.get(status).is_some());
        if !still && !status_converted {
            found.push(Strands::StateNotDeclared { status: status.clone() });
        }
    }
    for field in &now.fields {
        if field.name == now.status || converts(new, old_hash, &now.name, &field.name) {
            continue;
        }
        let named = field.name.clone();
        match was.field(&field.name) {
            Some(old) if old.ty != field.ty => found.push(Strands::FieldDoesNotFit { field: named }),
            None if field.initial.is_none() => found.push(Strands::FieldNotStarted { field: named }),
            Some(_) | None => {}
        }
    }
    found
}

fn missing_names(action: &Action, new: &App) -> Vec<Name> {
    let mut missing: Vec<Name> = Vec::new();
    let mut lacks = |name: &Name| {
        if !missing.contains(name) {
            missing.push(name.clone());
        }
    };
    for follow_on in &action.follow_ons {
        for one in names_of_a_follow_on(action, follow_on) {
            match one {
                FollowOnName::Action(record, name) => {
                    if new.action(record, name).is_none() {
                        lacks(name);
                    }
                }
                FollowOnName::Timer(timer) => match new.timer(timer) {
                    None => lacks(timer),
                    Some(now) => {
                        if new.action(&now.record, &now.fires).is_none() {
                            lacks(&now.fires);
                        }
                    }
                },
            }
        }
    }
    missing
}
