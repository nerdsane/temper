//! The one authorization door (S-AUTH-04): what a move needs before it can write a record of the app.
//!
//! [`step`](crate::one_move::step) computes what a move would leave, and that is all it can do: a [`Moved`] writes
//! nothing. What a commit writes is an [`AuthorizedMove`], which only [`through_the_door`] makes, by asking the
//! policy engine about each record the move wrote through [`PolicySide`], the value trait this step takes the
//! decision by. Each answer it can go on with is an [`Authorized`] value bound to that record and to the position
//! the commit fills, and a core crate can make none: [`Authorized::mint`] is public because the policy crate sits
//! outside the core, and `checks/49-one-door` lets only that crate call it.
//!
//! The step over solver terms asks no door, so a rule's proof holds whatever the policy decides.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::marker::PhantomData;

use temper_ir::values::{Name, OpaqueId, Value};

use crate::interpret::Planned;
use crate::one_move::{ActorRecords, Move, Moved};

/*@ data { @*/

/// The right to do this to this record at this log position, and nothing else. Only the policy engine makes one,
/// and it can't be copied.
#[derive(Debug, PartialEq, Eq)]
pub struct Authorized<Op> {
    record: Name,
    id: OpaqueId,
    position: u64,
    op: PhantomData<Op>,
}

/// A move's write of one record of the app.
#[derive(Debug, PartialEq, Eq)]
pub struct WriteRecord;

/*@ } @*/

impl<Op> Authorized<Op> {
    /// The one mint function. It says yes to nothing by itself: its one caller is the policy engine, once the app's
    /// policy has permitted what this names.
    pub const fn mint(record: Name, id: OpaqueId, position: u64) -> Self {
        Self {
            record,
            id,
            position,
            op: PhantomData,
        }
    }

    pub const fn record(&self) -> &Name {
        &self.record
    }

    pub const fn id(&self) -> &OpaqueId {
        &self.id
    }

    pub const fn position(&self) -> u64 {
        self.position
    }
}

/// One write a move asks for, with all the app's policy reads of it.
#[derive(Clone, Copy, Debug)]
pub struct WriteAsked<'a> {
    pub one: &'a Move,
    pub record: &'a Name,
    pub id: &'a OpaqueId,
    /// The record as the move loaded it, or if this move makes it, what the step computed on the blank record.
    pub fields: &'a BTreeMap<Name, Value>,
    /// The log position the commit fills.
    pub position: u64,
}

/// Why a move has no [`Authorized`] value for a write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotAuthorized {
    /// The app's policy decided, and it did not permit.
    Refused,
    /// The app's policy could not decide, which is never a permit (S-AUTH-11).
    Undecided { why: String },
}

/// What the step asks of the policy engine: the decision on one write, as the one value a commit can write it with.
/// Over values the kernel hands the app's door in here. The step names no engine, so a core crate links none.
pub trait PolicySide {
    fn authorize(&self, asked: &WriteAsked<'_>) -> Result<Authorized<WriteRecord>, NotAuthorized>;
}

/*@ data { @*/

/// A move the app's policy has let through: what the step computed, with one [`Authorized`] value for each record
/// it wrote. Only [`through_the_door`] makes one, and nothing else gets a move's records into a commit.
#[derive(Debug, PartialEq, Eq)]
pub struct AuthorizedMove {
    moved: Moved,
    position: u64,
    each: Vec<Authorized<WriteRecord>>,
}

/*@ } @*/

/*@ verus! { @*/

impl AuthorizedMove {
    /*@
    /// What the move it holds left for after its commit.
    pub closed spec fn planned(&self) -> Seq<Planned<Value>> {
        self.moved.planned()
    }
    @*/

    /// The move it holds, as the step left it.
    pub fn into_moved(self) -> Moved /*@ named moved @*/
    /*@ ensures moved.planned() == self.planned(), @*/ {
        self.moved
    }
}

/*@ } @*/

impl AuthorizedMove {
    pub const fn moved(&self) -> &Moved {
        &self.moved
    }

    pub fn follow_ons(&self) -> &[Planned<Value>] {
        self.moved.follow_ons()
    }

    /// The one log position the commit of this move may fill.
    pub const fn position(&self) -> u64 {
        self.position
    }

    /// One value for each record the move wrote, in the order it wrote them.
    pub fn each(&self) -> &[Authorized<WriteRecord>] {
        self.each.as_slice()
    }
}

/// The last of a move's step: asks the app's policy about each record `moved` wrote, on `before`, the records the
/// move loaded, for the commit at `position`. Any answer but a permit stops the whole move, and so does a value bound
/// to anything but what was asked.
pub fn through_the_door<Side: PolicySide>(
    moved: Moved,
    before: &ActorRecords,
    one: &Move,
    position: u64,
    door: &Side,
) -> Result<AuthorizedMove, NotAuthorized> {
    let mut each = Vec::new();
    for (record, id) in moved.written() {
        let Value::Id { id, .. } = id else {
            return Err(NotAuthorized::Undecided {
                why: String::from("a move wrote a record under what is no id"),
            });
        };
        let loaded = before.record(record, id);
        let Some(fields) = loaded.or_else(|| moved.next_records().record(record, id)) else {
            return Err(NotAuthorized::Undecided {
                why: String::from("a move wrote a record and left none"),
            });
        };
        let value = door.authorize(&WriteAsked {
            one,
            record,
            id,
            fields: &fields,
            position,
        })?;
        if value.record() != record || value.id() != id || value.position() != position {
            return Err(NotAuthorized::Undecided {
                why: String::from("the door answered for another write"),
            });
        }
        each.push(value);
    }
    Ok(AuthorizedMove { moved, position, each })
}
