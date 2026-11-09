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

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::kinds::action::Require;
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::principal::{Cause, Principal};
use temper_ir::values::{Name, OpaqueId, Time, Value};

use crate::policy::{Authority, PolicyDoor, ReadAnswer, ReadRequest, RequestResource};

/// What a machine asks its read decisions of, and the grants it reads.
#[derive(Debug)]
pub(crate) struct UnderPolicy {
    pub(crate) door: alloc::boxed::Box<dyn PolicyDoor>,
    pub(crate) authority: Authority,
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
pub(crate) struct ReadAt<'a> {
    pub(crate) cause: Cause,
    pub(crate) now: &'a Time,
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
    Undecided { why: String },
}

impl AuthorizedRead {
    /// The one constructor. A machine under no door has no statements to ask, which only a machine no node runs is:
    /// `checks/49-read-door` holds that what a node's crates make is under one.
    pub(crate) fn mint(
        stored: StoredRecord,
        caller: &Principal,
        at: ReadAt<'_>,
        under: Option<&UnderPolicy>,
    ) -> Minted {
        let StoredRecord {
            record,
            id,
            position,
            mut fields,
        } = stored;
        if let Some(under) = under {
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
            fields = asked.resource.fields;
            fields.retain(|field, _| readable.contains(field));
        }
        Minted::Read(Self {
            caller: caller.clone(),
            record,
            id,
            position,
            fields,
        })
    }

    /// Who the door let read this.
    pub const fn caller(&self) -> &Principal {
        &self.caller
    }

    /// The record's type.
    pub const fn record(&self) -> &Name {
        &self.record
    }

    /// The record's id.
    pub const fn id(&self) -> &OpaqueId {
        &self.id
    }

    /// The position of its actor's log this is the value at.
    pub const fn position(&self) -> u64 {
        self.position
    }

    /// What the door let through.
    pub const fn fields(&self) -> &BTreeMap<Name, Value> {
        &self.fields
    }
}

/// What a guard reads of records other than its move's own, as its expressions name them: which types' tables, and
/// which fields of each. A guard reads no other actor (S-IR-04), so these are all of this actor.
#[derive(Debug, Default)]
struct GuardReads<'a> {
    tables: BTreeSet<&'a Name>,
    fields: BTreeMap<&'a Name, BTreeSet<&'a Name>>,
}

impl<'a> GuardReads<'a> {
    fn of(guard: &'a [Require]) -> Self {
        let mut reads = Self::default();
        let mut left: Vec<&'a Expr> = guard.iter().map(|link| &link.condition).collect();
        while let Some(expr) = left.pop() {
            match expr {
                Expr::Table(record) => {
                    reads.tables.insert(record);
                }
                Expr::Field { record, field, .. } => {
                    reads.fields.entry(record).or_default().insert(field);
                }
                _ => {}
            }
            left.extend(expr.parts());
        }
        reads
    }
}

/// What the door says of a guard's reads.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum GuardRead {
    Allowed,
    /// The caller may not read something the guard reads, and this says nothing of what.
    Refused,
    /// The policy could not decide.
    Undecided { why: String },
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
    let reads = GuardReads::of(guard);
    for table in &reads.tables {
        let named = reads.fields.get(table);
        for row in stored(table) {
            let read = match AuthorizedRead::mint(row, caller, at, under) {
                Minted::Read(read) => read,
                Minted::Refused => return GuardRead::Refused,
                Minted::Undecided { why } => return GuardRead::Undecided { why },
            };
            let every_field = named.into_iter().flatten();
            if every_field.into_iter().any(|field| !read.fields().contains_key(*field)) {
                return GuardRead::Refused;
            }
        }
    }
    GuardRead::Allowed
}
