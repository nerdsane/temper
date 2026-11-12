//! The evolution check (S-EVOLVE-02): a proposed version against the version it replaces, over every state the old one
//! allows. Every move is checked against its version's rules, so every stored record, pending timer and intent is a
//! state the old version allows, and what holds of those states holds of them with no scan of a log.
//!
//! What it reads is the two versions' IR and the old one's hash, which a converter of the new one names as what it
//! converts from. What it says, for each record type of the old version:
//!
//! - refused, with a typed reason naming the type: its owning parent changed, or it became owned or unowned, since that
//!   would move its records to another actor; or it gained a unique key, whose stored values hold no claim;
//! - strands, with which part of the strand definition: a status the new version does not declare, a field that would
//!   not be of its new type, or no longer there with a value for a new field, or a timer, intent, message or outcome
//!   path its moves leave that names an action or timer the new version lacks. A converter of the new version from the
//!   old one that sets the status, or the field, takes that record to the new version instead.
//!
//! A record that strands goes to Quarantine (S-EVOLVE-15) and nothing is refused for it. Two clauses of the strand
//! definition need the prover over both versions, a rule of the new version false for a state of the old one and a
//! state that can never move although it has an outgoing action, and this names them as not checked, so a verdict never
//! claims them (S-VERIFY-03).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::action::Action;
use temper_ir::kinds::record::Record;
use temper_ir::kinds::timer::TimerWhen;
use temper_ir::values::Name;
use temper_step::interpret::{FollowOnName, names_of_a_follow_on};

/// Why admission refuses a version over stored records, by type (S-EVOLVE-02).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// This type's owning parent changed, or it became owned or unowned, which would move its records to another actor.
    Regrouped {
        record: Name,
        was: Option<Name>,
        now: Option<Name>,
    },
    /// This type gained this unique key, and its stored values hold no claim in the key's registry actor.
    NewUniqueKey { record: Name, key: Name },
}

/// Which part of the strand definition a record of this type fails, and so goes to Quarantine (S-EVOLVE-02).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Strands {
    /// The new version declares no such type, so none of its states is declared.
    TypeNotDeclared,
    /// A record in this status is in a state the new version does not declare.
    StateNotDeclared { status: Name },
    /// This field would not be of its type: its type changed, or it is new with no initial value.
    FieldDoesNotFit { field: Name },
    /// A timer, intent, message or outcome path its moves leave names this action or timer, which the new version lacks.
    NamesAMissingAction { action: Name },
}

/// One record type whose records strand in some state, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strand {
    pub record: Name,
    pub strands: Strands,
}

/// What the comparison found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Compared {
    pub refused: Vec<Refused>,
    pub strands: Vec<Strand>,
}

/// The clauses of the strand definition this does not check, which a verdict names as not run.
pub const NOT_CHECKED: &str = "a rule of the new version false for a state of the old one, and a state that can never move although it has an outgoing action, need the prover over both versions, which has not landed";

impl Refused {
    /// The refusal in words an agent can act on: what it names, why, and what to do instead (S-EVOLVE-13).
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
    /// What strands in words, with the converter that would take those records to this version instead (S-EVOLVE-13).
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
            Strands::NamesAMissingAction { action } => format!(
                "{record}: work its moves leave names {}, which this version lacks, so a record with that work pending goes to Quarantine: keep {}",
                action.as_str(),
                action.as_str()
            ),
        }
    }
}

/// Does the new version hold a converter on this type from the old version that sets this field?
fn converts(new: &App, old_hash: &[u8], record: &Name, field: &Name) -> bool {
    new.converters.iter().any(|converter| {
        converter.record == *record
            && converter.from_version.as_slice() == old_hash
            && converter.fields.get(field).is_some()
    })
}

/// The new version against the old one, whose hash is this, as the head of this file says.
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
    // An arming the step made for a timer on a status leaves work naming that timer, as an arming follow-on does, and
    // its fire after the deploy runs the new version's timer of that name (S-WORK-01).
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

/// What the new version refuses of this type: a change of its group, and a new unique key.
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

/// Where a record of this type strands in the new version, by its statuses and fields.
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
        let fits = match was.field(&field.name) {
            Some(old) => old.ty == field.ty,
            None => field.initial.is_some(),
        };
        if !fits {
            found.push(Strands::FieldDoesNotFit {
                field: field.name.clone(),
            });
        }
    }
    found
}

/// The actions and timers that this action of the old version leaves work naming, which the new version lacks. What a
/// follow-on names is the step's to say (temper_step::interpret::names_of_a_follow_on).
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
                // An action is named by its record type and its name (S-IR-05).
                FollowOnName::Action(record, name) => {
                    if new.action(record, name).is_none() {
                        lacks(name);
                    }
                }
                // A fire after the deploy runs the new version's timer of that name.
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
