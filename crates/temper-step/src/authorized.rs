use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::marker::PhantomData;

use temper_ir::values::{Name, OpaqueId, Value};

use crate::interpret::Planned;
use crate::one_move::{ActorRecords, Move, Moved};

/*@ data { @*/

#[derive(Debug, PartialEq, Eq)]
pub struct Authorized<Op> {
    record: Name,
    id: OpaqueId,
    position: u64,
    op: PhantomData<Op>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct WriteRecord;

/*@ } @*/

impl<Op> Authorized<Op> {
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

#[derive(Clone, Copy, Debug)]
pub struct WriteAsked<'a> {
    pub one: &'a Move,
    pub record: &'a Name,
    pub id: &'a OpaqueId,
    pub fields: &'a BTreeMap<Name, Value>,
    pub position: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotAuthorized {
    Refused,
    Undecided { why: String },
}

pub trait PolicySide {
    fn authorize(&self, asked: &WriteAsked<'_>) -> Result<Authorized<WriteRecord>, NotAuthorized>;
}

/*@ data { @*/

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

    pub const fn position(&self) -> u64 {
        self.position
    }

    pub fn each(&self) -> &[Authorized<WriteRecord>] {
        self.each.as_slice()
    }
}

pub fn authorize<Side: PolicySide>(
    moved: Moved,
    before: &ActorRecords,
    one: &Move,
    position: u64,
    authorizer: &Side,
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
        let value = authorizer.authorize(&WriteAsked {
            one,
            record,
            id,
            fields: &fields,
            position,
        })?;
        if value.record() != record || value.id() != id || value.position() != position {
            return Err(NotAuthorized::Undecided {
                why: String::from("the authorizer answered for another write"),
            });
        }
        each.push(value);
    }
    Ok(AuthorizedMove { moved, position, each })
}
