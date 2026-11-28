//! The one read door (S-READ-01): record data leaves the store only as an [`AuthorizedRead`].
//!
//! [`AuthorizedRead::mint`] is its only constructor. It takes a [`StoredRecord`], one record's stored value at a
//! named position of its actor's log, and a caller, and asks the policy's read statements (S-POLICY-02) on that
//! value, every time: no type, empty attribute map or stored decision can stand in for it, and a field no statement
//! lets through stays behind. Only the fold of a log makes a [`StoredRecord`], so nothing can hand the door a value
//! it made up. An index row will be the other maker, once there is one (S-READ-04).
//!
//! A machine's reply to a read is what comes out of here and nothing else ([`ReadReply`](crate::outcome::ReadReply)),
//! and a guard's read of another record of its own actor is decided here too, for the move's principal and
//! acting_for. A read refused there refuses the move with [`Refused`](GuardRead::Refused), which says nothing of that
//! record. `checks/49-read-door` holds all of this to the compiler's own reading of the program.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::kinds::App;
use temper_ir::kinds::action::Require;
use temper_ir::kinds::principal::{Cause, Principal};
use temper_ir::values::{Name, OpaqueId, Time, Value};
use temper_step::ActorRecords;
use temper_step::rule_checks::Reads;

use crate::commit::CommitRecord;
use crate::policy::{Authority, DecidedBy, MakesDoors, PolicyDoor, ReadAnswer, ReadRequest, RequestResource};
use crate::scope::{AppScope, ScopeHandle};

/// What a machine asks its decisions of, and the grants it reads.
#[derive(Debug)]
pub struct UnderPolicy {
    pub(crate) door: alloc::boxed::Box<dyn PolicyDoor>,
    pub(crate) authority: Authority,
}

impl UnderPolicy {
    /// What a machine that answers through its host's doors decides under: the door its host makes for this app as it
    /// serves it in this scope, and no grants. A machine takes this at its start, and whatever has to know what that
    /// machine's door says asks this one.
    pub fn of_the_host(doors: &impl MakesDoors, app: &App, serving_in: &ScopeHandle<AppScope>) -> Self {
        Self {
            door: alloc::boxed::Box::new(doors.door_of(app, serving_in)),
            authority: Authority::default(),
        }
    }

    pub fn of_the_host_bundle(
        doors: &impl MakesDoors,
        bundle: &str,
        app: &App,
        serving_in: &ScopeHandle<AppScope>,
    ) -> Self {
        Self {
            door: alloc::boxed::Box::new(doors.door_of_bundle(bundle, app, serving_in)),
            authority: Authority::default(),
        }
    }

    /// What a decision is made under that is no machine's: this door, under these grants. The simulation program
    /// (S-READ-10) decides its moves and mints its answers under the door it makes of the bundle it runs.
    #[must_use]
    pub fn of(door: alloc::boxed::Box<dyn PolicyDoor>, authority: Authority) -> Self {
        Self { door, authority }
    }

    /// The same, deciding under these grants, as a machine decides once its node has adopted them (S-POLICY-04). It is
    /// public so that whatever asks the door again of a move (the DST suite's inv_door) asks it through this, the one
    /// [`temper_step::authorized::PolicySide`] a machine's writes pass through, and copies none of it.
    #[must_use]
    pub fn under(self, authority: Authority) -> Self {
        Self { authority, ..self }
    }

    /// The door every decision goes to.
    #[must_use]
    pub fn door(&self) -> &dyn PolicyDoor {
        self.door.as_ref()
    }

    /// The grants every decision is made under.
    #[must_use]
    pub const fn authority(&self) -> &Authority {
        &self.authority
    }
}

/// One record's stored value at a named position of its actor's log, which the door may be asked about.
#[derive(Debug)]
pub(crate) struct StoredRecord {
    pub(crate) record: Name,
    pub(crate) id: OpaqueId,
    pub(crate) position: u64,
    pub(crate) fields: BTreeMap<Name, Value>,
}

/// Why this read happens and when: the move's cause, or a request, and the time it is decided at.
#[derive(Clone, Copy, Debug)]
pub struct ReadAt<'a> {
    pub cause: Cause,
    pub now: &'a Time,
}

/// One record of a simulation's run (S-READ-10), as the run's fold of its actor's snapshot and its simulated moves
/// left it at this simulated position: the only other maker of a [`StoredRecord`], so what a simulation answers or a
/// guard there reads is decided by the door as a node's read is. Its records start as an `ActorSnapshot`, which only an
/// actor's machine makes, and change only by the step's moves the program decides. It stays in this module, so a
/// simulation's record reaches nothing but the door.
fn of_a_simulation(records: &ActorRecords, (record, id): (&Name, &OpaqueId), position: u64) -> Option<StoredRecord> {
    Some(StoredRecord {
        record: record.clone(),
        id: id.clone(),
        position,
        fields: records.record(record, id)?,
    })
}

/// What the door lets this caller read of a simulation's record, as the run's records left it at this position, or none
/// when the run holds no such record, or the door lets nothing through or could not decide (S-AUTH-11).
#[must_use]
pub fn read_of_a_simulation(
    (records, position): (&ActorRecords, u64),
    record: (&Name, &OpaqueId),
    caller: &Principal,
    at: ReadAt<'_>,
    under: &UnderPolicy,
) -> Option<AuthorizedRead> {
    let stored = of_a_simulation(records, record, position)?;
    match AuthorizedRead::mint(stored, caller, at, Some(under)) {
        Minted::Read(read) => Some(read),
        Minted::Refused | Minted::Undecided { .. } => None,
    }
}

/// Record data on its way out: what the door let one caller have of one record's stored value at one position of its
/// actor's log. Its fields are private and it has no other constructor, so holding one means the door decided.
#[derive(Debug, PartialEq, Eq)]
pub struct AuthorizedRead {
    caller: Principal,
    record: Name,
    id: OpaqueId,
    position: u64,
    fields: BTreeMap<Name, Value>,
}

/// What the door makes of one read.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Minted {
    Read(AuthorizedRead),
    /// The policy decided, and this caller may read nothing of it.
    Refused,
    /// The policy could not decide, which withholds everything (S-AUTH-11).
    Undecided {
        why: String,
    },
}

impl AuthorizedRead {
    /// The one constructor. A machine under no door has no statements to ask, so nothing has let this caller through and
    /// it reads nothing, as it moves nothing (S-POLICY-01). `checks/49-read-door` holds that what a node's crates make
    /// has one.
    pub(crate) fn mint(
        stored: StoredRecord,
        caller: &Principal,
        at: ReadAt<'_>,
        under: Option<&UnderPolicy>,
    ) -> Minted {
        let Some(under) = under else {
            return Minted::Undecided {
                why: String::from("no host has handed this machine a policy door"),
            };
        };
        let StoredRecord {
            record,
            id,
            position,
            fields,
        } = stored;
        let resource = RequestResource {
            record: record.clone(),
            id: id.clone(),
            fields,
        };
        let asked = ReadRequest::for_record(caller, at.cause, at.now.clone(), resource, &under.authority);
        let readable = match under.door.readable(&asked) {
            ReadAnswer::Fields(readable) => readable,
            ReadAnswer::EngineError { why } => return Minted::Undecided { why },
        };
        if readable.is_empty() {
            return Minted::Refused;
        }
        let mut fields = asked.resource.fields;
        fields.retain(|field, _| readable.contains(field));
        Minted::Read(Self {
            caller: caller.clone(),
            record,
            id,
            position,
            fields,
        })
    }

    /// The position of its actor's log this is the value at.
    pub const fn position(&self) -> u64 {
        self.position
    }

    /// What the door let through.
    pub const fn fields(&self) -> &BTreeMap<Name, Value> {
        &self.fields
    }

    /// What this decision lets through of its record as this commit left it, which is what a page of history holds
    /// (S-READ-05): nothing, if the commit comes after the position this was decided at or wrote no such record, and
    /// otherwise only the fields this decision let through.
    pub(crate) fn as_left_by(&self, commit: &CommitRecord) -> Option<BTreeMap<Name, Value>> {
        if commit.position > self.position {
            return None;
        }
        let mut written = commit.written.iter();
        let left = written.find(|one| one.record == self.record && one.id == self.id)?;
        let mut fields = left.fields.clone();
        fields.retain(|field, _| self.fields.contains_key(field));
        Some(fields)
    }
}

/// What decided a read the door refused this caller, which is all its refusal may say of it (S-POLICY-06).
pub(crate) fn decided_read(stored: StoredRecord, caller: &Principal, at: ReadAt<'_>, under: &UnderPolicy) -> DecidedBy {
    let resource = RequestResource {
        record: stored.record,
        id: stored.id,
        fields: stored.fields,
    };
    let asked = ReadRequest::for_record(caller, at.cause, at.now.clone(), resource, &under.authority);
    under.door.read_decided_by(&asked)
}

/// What the door makes of a read of a record its actor's log doesn't hold.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ReadOfNothing {
    /// This caller may read such a record, so it may hear that it isn't there.
    MayHear,
    /// This caller may not, and hears what it would of a record it may not read.
    Refused,
    /// The policy could not decide, which withholds everything (S-AUTH-11).
    Undecided,
}

fn request_of_nothing(
    record: &Name,
    id: &OpaqueId,
    caller: &Principal,
    at: ReadAt<'_>,
    under: &UnderPolicy,
) -> ReadRequest {
    let resource = RequestResource {
        record: record.clone(),
        id: id.clone(),
        fields: BTreeMap::new(),
    };
    ReadRequest::for_record(caller, at.cause, at.now.clone(), resource, &under.authority)
}

/// May this caller hear that this record isn't there? It is asked of the policy first, as a read of a record that is
/// there, so what a caller it refuses hears says nothing of which it is, or of how far its log has come. A machine under
/// no door has no statements to ask, as in [`AuthorizedRead::mint`].
pub(crate) fn read_of_nothing(
    (record, id): (&Name, &OpaqueId),
    caller: &Principal,
    at: ReadAt<'_>,
    under: Option<&UnderPolicy>,
) -> ReadOfNothing {
    let Some(under) = under else {
        return ReadOfNothing::MayHear;
    };
    let asked = request_of_nothing(record, id, caller, at, under);
    match under.door.of_nothing().door().readable(&asked) {
        ReadAnswer::Fields(readable) if readable.is_empty() => ReadOfNothing::Refused,
        ReadAnswer::Fields(_) => ReadOfNothing::MayHear,
        ReadAnswer::EngineError { .. } => ReadOfNothing::Undecided,
    }
}

/// Is this caller refused a read of every record of this type, whatever any of them holds, by the door asked of any
/// record ([`crate::policy::PolicyDoor::of_any_record`])? A door that can't say, or can't decide, refuses nothing here.
pub(crate) fn refused_on_any_record(
    (record, id): (&Name, &OpaqueId),
    caller: &Principal,
    at: ReadAt<'_>,
    under: &UnderPolicy,
) -> bool {
    let Some(any) = under.door.of_any_record().map(crate::commit::DoorOfAnyRecord::door) else {
        return false;
    };
    let asked = request_of_nothing(record, id, caller, at, under);
    matches!(any.readable(&asked), ReadAnswer::Fields(readable) if readable.is_empty())
}

/// What decided a read of a record that isn't there, which is all its refusal may say of it (S-POLICY-06).
pub(crate) fn decided_read_of_nothing(
    (record, id): (&Name, &OpaqueId),
    caller: &Principal,
    at: ReadAt<'_>,
    under: &UnderPolicy,
) -> DecidedBy {
    let asked = request_of_nothing(record, id, caller, at, under);
    under.door.of_nothing().door().read_decided_by(&asked)
}

/// What the door says of a guard's reads.
#[derive(Debug, PartialEq, Eq)]
pub enum GuardRead {
    Allowed,
    /// The caller may not read something the guard reads, and this says nothing of what.
    Refused,
    /// The policy could not decide.
    Undecided {
        why: String,
    },
}

/// Is a guard's read of every other record its expressions can reach allowed, for this caller? A guard names a table
/// and the value of a reference picks the row, which only the step knows, so this asks of every row the table holds
/// but the move's own: a caller who may not read one row of a table the guard reads can't make the move. `stored`
/// gives those rows.
pub(crate) fn guard_may_read(
    guard: &[Require],
    stored: impl Fn(&Name) -> Vec<StoredRecord>,
    caller: &Principal,
    at: ReadAt<'_>,
    under: Option<&UnderPolicy>,
) -> GuardRead {
    for link in guard {
        let reads = Reads::of(&link.condition);
        for table in &reads.tables {
            for row in stored(table) {
                let read = match AuthorizedRead::mint(row, caller, at, under) {
                    Minted::Read(read) => read,
                    Minted::Refused => return GuardRead::Refused,
                    Minted::Undecided { why } => return GuardRead::Undecided { why },
                };
                let mut named = reads.fields.iter().filter(|(record, _)| record == table);
                if named.any(|(_, field)| !read.fields().contains_key(field)) {
                    return GuardRead::Refused;
                }
            }
        }
    }
    GuardRead::Allowed
}

/// `guard_may_read` in a simulation's run (S-READ-10): the rows are the records `others` names of each table, as the
/// run's records left them at this position.
pub fn guard_may_read_in_a_simulation(
    guard: &[Require],
    (records, position): (&ActorRecords, u64),
    others: impl Fn(&Name) -> Vec<OpaqueId>,
    caller: &Principal,
    at: ReadAt<'_>,
    under: &UnderPolicy,
) -> GuardRead {
    let stored = |table: &Name| {
        others(table)
            .iter()
            .filter_map(|id| of_a_simulation(records, (table, id), position))
            .collect()
    };
    guard_may_read(guard, stored, caller, at, Some(under))
}
