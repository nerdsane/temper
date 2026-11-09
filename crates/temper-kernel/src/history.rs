//! A record's history, a page at a time (S-READ-05): read from its actor's log, within the one window it shares with
//! dedup (S-LOG-10), oldest move first.
//!
//! A page is decided at one position of the log, through the read door, and holds only moves up to there. The next
//! page is decided again, whatever cursor it comes with, so a reader who lost access through a later transfer is
//! refused and sees none of the moves after it. A page never holds a move's inputs. A page the store can't serve is
//! [`HistoryOutcome::Unavailable`], which a caller may retry, never an empty page. A page at the window's edge holds
//! an [`EndOfWindow`], which retrying can't change, and the first page says how far back it reaches.
//!
//! Not built yet: [`history_page`] refuses every request, and [`history_outcome`] reads only that.

use alloc::collections::BTreeMap;
use alloc::string::ToString;
use alloc::vec::Vec;

use temper_ir::encoding::Canonical;
use temper_ir::errors::InputError;
use temper_ir::kinds::principal::Principal;
use temper_ir::values::{Name, OpaqueId, Time, Value};

use crate::log::{Reader, put_position, put_text, read_position, read_value, write_value};
use crate::outcome::{CallEnded, FailureCode, Reflects};
use crate::{MachineError, Txn};

/// Where a page left off: the next page starts after this position. It carries no decision, since each page is
/// decided again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoryCursor {
    pub after: u64,
}

/// What a caller asks of an actor to read a page of one of its records' history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryRequest {
    pub record: Name,
    pub id: OpaqueId,
    /// Who it reads as, from the credential the door verified.
    pub principal: Principal,
    /// Where the last page left off, or none for the first page.
    pub after: Option<HistoryCursor>,
    /// The most moves this page may hold, which the kernel's own limit caps too.
    pub most: u64,
}

impl HistoryRequest {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = alloc::vec![b'h'];
        put_text(self.record.as_str(), &mut out);
        put_text(self.id.as_str(), &mut out);
        write_value(&Value::Principal(self.principal.clone()), &mut out)?;
        put_position(self.after.map(|cursor| cursor.after), &mut out);
        self.most.encode(&mut out);
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let malformed = |reading| MachineError::from(InputError::Malformed { reading });
        let mut reader = Reader::over(bytes);
        let b'h' = reader.byte()? else {
            return Err(malformed("a history request's kind"));
        };
        let record = reader.name()?;
        let id = reader.id()?;
        let Value::Principal(principal) = read_value(&mut reader)? else {
            return Err(malformed("a history request's principal"));
        };
        let after = read_position(&mut reader)?.map(|after| HistoryCursor { after });
        let most = reader.number()?;
        reader.finished()?;
        Ok(Self {
            record,
            id,
            principal,
            after,
            most,
        })
    }
}

/// One move of a record's history, as one caller may read it. It holds no input of the move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryMove {
    pub position: u64,
    pub action: Name,
    /// The move's commit time.
    pub time: Time,
    /// The record as this move left it, as far as the page's read decision lets this caller read it.
    pub fields: BTreeMap<Name, Value>,
}

/// How far back a record's history reaches, as of a page's read decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryReach {
    /// When the window opens: no move before this can be read.
    pub since: Time,
    /// The position of the record's oldest move inside the window, if one is.
    pub oldest: Option<u64>,
}

/// Moves of this record lie past the window's edge, between this page and where it began. No retry reads them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndOfWindow;

/// One page of a record's history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryPage {
    /// In the order of their positions, each no later than the position the page reflects.
    pub moves: Vec<HistoryMove>,
    /// The actor, and the position of its log this page's read decision was made at.
    pub reflects: Reflects,
    /// Where the next page starts, if moves up to that position wait. Never past the position this page reflects.
    pub next: Option<HistoryCursor>,
    /// How far back the history reaches, on the first page.
    pub reach: Option<HistoryReach>,
    pub end_of_window: Option<EndOfWindow>,
}

/// What a caller hears of a page of history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HistoryOutcome {
    Page(HistoryPage),
    /// The log says there is no such record, which no error ever does.
    Absent {
        reflects: Reflects,
    },
    /// The policy decided, and this caller may read nothing of this record. It names no position, since how far a
    /// record's log has come is something of that record.
    Refused {
        reflects: Reflects,
    },
    /// This page can't be served now, and asking again may serve it.
    Unavailable {
        code: FailureCode,
        reflects: Reflects,
    },
}

impl HistoryOutcome {
    /// Whether asking again may give another answer. A page at the window's edge is a page, so it says no.
    #[must_use]
    pub const fn retryable(&self) -> bool {
        matches!(self, Self::Unavailable { .. })
    }
}

/// What a machine replies to a request for a page, on the log as it stands in this transaction. Not built yet: it
/// refuses every request.
pub(crate) fn history_page(_asked: &HistoryRequest, _txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
    Ok(alloc::vec![b'x'])
}

/// What the caller of a page of this actor's record hears. Not built yet: a reply is only ever a refusal.
#[must_use]
pub fn history_outcome(actor: &str, ended: CallEnded<'_>) -> HistoryOutcome {
    let reflects = Reflects {
        actor: actor.to_string(),
        position: None,
    };
    match ended {
        CallEnded::Replied(_) => HistoryOutcome::Refused { reflects },
        CallEnded::HandlerFailed => HistoryOutcome::Unavailable {
            code: FailureCode::Store,
            reflects,
        },
        CallEnded::NeverRan | CallEnded::MayHaveRun => HistoryOutcome::Unavailable {
            code: FailureCode::Runtime,
            reflects,
        },
    }
}
