//! A record's history, a page at a time (S-READ-05): read from its actor's log, within the one window it shares with
//! dedup (S-LOG-10), oldest move first.
//!
//! A page is decided at one position of the log, through the read authorizer, and holds only moves up to there. The next
//! page is decided again, whatever cursor it comes with, so a reader who lost access through a later transfer is
//! refused and sees none of the moves after it. A page never holds a move's inputs. A page the store can't serve is
//! [`HistoryOutcome::Unavailable`], which a caller may retry, never an empty page. A page at the window's edge holds
//! an [`EndOfWindow`], which retrying can't change, and the first page says how far back it reaches. A page whose log
//! now starts past where it began holds a [`TakenOut`], naming the position it starts from: the moves before it were
//! taken out behind a checkpoint (S-LOG-10), so a page is never silently shorter than the log once was.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use temper_ir::encoding::write_u64;
use temper_ir::errors::InputError;
use temper_ir::kinds::principal::Principal;
use temper_ir::limits::HISTORY_PAGE;
use temper_ir::values::{Name, OpaqueId, Time, Value};

use crate::commit::CommitRecord;
use crate::dedup::window_opens;
use crate::log::{Reader, commit_rows, put_list, put_position, put_text, read_position, read_value, write_value};
use crate::outcome::{CallEnded, FailureCode, Reflects, reflecting};
use crate::read::AuthorizedRead;
use crate::refusal::{TypedRefusal, put_told, read_told};
use crate::{MachineError, Txn};

/*@ data { @*/

/// Where a page left off: the next page starts after this position. It carries no decision, since each page is
/// decided again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoryCursor {
    pub after: u64,
}

/*@ } @*/

/// What a caller asks of an actor to read a page of one of its records' history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryRequest {
    pub record: Name,
    pub id: OpaqueId,
    /// Who it reads as, from the credential the authenticator verified.
    pub principal: Principal,
    /// Where the last page left off, or none for the first page.
    pub after: Option<HistoryCursor>,
    /// The most moves this page may hold, which the kernel's own limit caps too.
    pub most: u64,
    /// The position of its app's control log its front read the pointer at, as a single read's
    /// (`ReadRequest::under`). Zero for none.
    pub under: u64,
}

impl HistoryRequest {
    pub fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = alloc::vec![b'h'];
        put_text(self.record.as_str(), &mut out)?;
        put_text(self.id.as_str(), &mut out)?;
        write_value(&Value::Principal(self.principal.clone()), &mut out)?;
        put_position(self.after.map(|cursor| cursor.after), &mut out);
        write_u64(self.most, &mut out);
        write_u64(self.under, &mut out);
        Ok(out)
    }

    /// Its form gained `under` on 3 December 2026, with no reader for the form before it, as `ReadRequest`'s.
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
        let under = reader.number()?;
        reader.finished()?;
        Ok(Self {
            record,
            id,
            principal,
            after,
            most,
            under,
        })
    }
}

/*@ data { @*/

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
    /// No move before this time can be read: the oldest move's own time, which asking again doesn't change, or with
    /// none left inside the window, when it opens.
    pub since: Time,
    /// The position of the record's oldest move inside the window, if one is.
    pub oldest: Option<u64>,
}

/// Moves of this record sit past the window's edge, between this page and where it began. No retry reads them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndOfWindow;

/// The log this page was read from starts at this position, past where the page began: every move before it was taken
/// out behind the actor's checkpoint (S-LOG-10), and no retry reads them. Moves of this record may have been among them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TakenOut {
    pub from_position: u64,
}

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
    pub taken_out: Option<TakenOut>,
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

/*@ } @*/

/*@ data { @*/

/// What a machine replies to a request for a page, on the log as it stood in that handler, with what a refused caller
/// reads, which is an `Option<TypedRefusal>` ([`HistoryReply`]). A page holds record data only as what
/// [`AuthorizedRead::as_left_by`] gave it. The caller's side names the actor it asked.
#[derive(Debug)]
pub(crate) enum HistoryAnswer<R> {
    Page {
        moves: Vec<HistoryMove>,
        decided: u64,
        next: Option<HistoryCursor>,
        reach: Option<HistoryReach>,
        end_of_window: Option<EndOfWindow>,
        taken_out: Option<TakenOut>,
    },
    /// The log holds no such record, and this is its last position, if it holds any.
    Absent { position: Option<u64> },
    /// With what a refused caller reads of why (S-POLICY-06), as a refused read says.
    Refused { told: R },
    /// Why goes only to telemetry.
    Undecided,
}

/*@ } @*/

/// What a machine replies to a request for a page.
pub(crate) type HistoryReply = HistoryAnswer<Option<TypedRefusal>>;

impl HistoryReply {
    pub(crate) fn to_bytes(&self) -> Result<Vec<u8>, MachineError> {
        let mut out = Vec::new();
        match self {
            Self::Page {
                moves,
                decided,
                next,
                reach,
                end_of_window,
                taken_out,
            } => {
                out.push(b'p');
                write_u64(*decided, &mut out);
                put_list(moves, &mut out, |one, out| {
                    write_u64(one.position, out);
                    put_text(one.action.as_str(), out)?;
                    write_value(&Value::Time(one.time.clone()), out)?;
                    write_value(&Value::Record(one.fields.clone().into()), out)
                })?;
                put_position(next.map(|cursor| cursor.after), &mut out);
                match reach {
                    Some(reach) => {
                        out.push(1);
                        write_value(&Value::Time(reach.since.clone()), &mut out)?;
                        put_position(reach.oldest, &mut out);
                    }
                    None => out.push(0),
                }
                out.push(u8::from(end_of_window.is_some()));
                put_position(taken_out.map(|taken| taken.from_position), &mut out);
            }
            Self::Absent { position } => {
                out.push(b'n');
                put_position(*position, &mut out);
            }
            Self::Refused { told } => {
                out.push(b'x');
                put_told(told.as_ref(), &mut out)?;
            }
            Self::Undecided => out.push(b'u'),
        }
        Ok(out)
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, MachineError> {
        let malformed = |reading| MachineError::from(InputError::Malformed { reading });
        let mut reader = Reader::over(bytes);
        let time = |reader: &mut Reader<'_>| {
            let Value::Time(time) = read_value(reader)? else {
                return Err(malformed("a page's time"));
            };
            Ok(time)
        };
        let reply = match reader.byte()? {
            b'p' => {
                let decided = reader.number()?;
                let mut moves = Vec::new();
                for _ in 0..reader.number()? {
                    let position = reader.number()?;
                    let action = reader.name()?;
                    let at = time(&mut reader)?;
                    let Value::Record(fields) = read_value(&mut reader)? else {
                        return Err(malformed("a move's fields"));
                    };
                    moves.push(HistoryMove {
                        position,
                        action,
                        time: at,
                        fields: fields.into_entries().into_iter().collect(),
                    });
                }
                let next = read_position(&mut reader)?.map(|after| HistoryCursor { after });
                let reach = if reader.present()? {
                    let since = time(&mut reader)?;
                    let oldest = read_position(&mut reader)?;
                    Some(HistoryReach { since, oldest })
                } else {
                    None
                };
                let end_of_window = reader.present()?.then_some(EndOfWindow);
                let taken_out = read_position(&mut reader)?.map(|from_position| TakenOut { from_position });
                Self::Page {
                    moves,
                    decided,
                    next,
                    reach,
                    end_of_window,
                    taken_out,
                }
            }
            b'n' => Self::Absent {
                position: read_position(&mut reader)?,
            },
            b'x' => Self::Refused {
                told: read_told(&mut reader)?,
            },
            b'u' => Self::Undecided,
            _ => return Err(malformed("a page's reply")),
        };
        reader.finished()?;
        Ok(reply)
    }
}

/// The page this read decision lets its caller read, from the rows of the log as this transaction sees them and nothing
/// a machine holds, so it says the same on any holder. Oldest first, and each move is what [`AuthorizedRead`] lets
/// through of what its commit left. Commit time never goes back, so moves past the window's edge come first, and a
/// page says so if any lay between where it began and its first move. Nothing past the decision's position is on a
/// page, so its cursor can't be past it either.
pub(crate) fn history_page(
    asked: &HistoryRequest,
    read: &AuthorizedRead,
    now: &Time,
    txn: &mut impl Txn,
) -> Result<HistoryReply, MachineError> {
    let room = usize::try_from(asked.most.min(HISTORY_PAGE.value().0)).unwrap_or(usize::MAX);
    let opens = window_opens(now)?;
    let mut moves: Vec<HistoryMove> = Vec::new();
    let mut oldest = None;
    let mut past_the_edge = false;
    let mut next = None;
    let mut starts = None;
    for (_, row) in commit_rows(txn)? {
        let commit = CommitRecord::from_row(&row)?;
        starts.get_or_insert(commit.position);
        if asked.after.is_some_and(|cursor| commit.position <= cursor.after) {
            continue;
        }
        let Some(fields) = read.as_left_by(&commit) else {
            continue;
        };
        if commit.commit_time < opens {
            past_the_edge = true;
            continue;
        }
        oldest.get_or_insert_with(|| (commit.position, commit.commit_time.clone()));
        if moves.len() == room {
            let filled = moves.last().map(|one| HistoryCursor { after: one.position });
            next = filled.or(asked.after);
            break;
        }
        moves.push(HistoryMove {
            position: commit.position,
            action: commit.action,
            time: commit.commit_time,
            fields,
        });
    }
    let began = asked.after.map_or(0, |cursor| cursor.after.saturating_add(1));
    let taken_out = starts
        .filter(|from_position| *from_position > began)
        .map(|from_position| TakenOut { from_position });
    let reach = asked.after.is_none().then_some(match oldest {
        Some((position, time)) => HistoryReach {
            since: time,
            oldest: Some(position),
        },
        None => HistoryReach {
            since: opens,
            oldest: None,
        },
    });
    Ok(HistoryReply::Page {
        moves,
        decided: read.position(),
        next,
        reach,
        end_of_window: past_the_edge.then_some(EndOfWindow),
        taken_out,
    })
}

/*@ verus! { @*/

/*@
/// What a history page's caller may hear of how its call ended (S-READ-05, S-COMMIT-02): what it read of the reply, if
/// it had one. Only a reply that says so is a page, absent or refused, a page holding what that reply holds and
/// reflecting the position its read was decided at, so no error is ever said as an empty page, and whatever else ended
/// the call is unavailable, which may be asked again. A refused caller hears no position, since how far a record's log
/// has come is something of that record.
pub(crate) open spec fn history_is_told<R, E>(
    actor: Seq<char>,
    ended: CallEnded<'_>,
    heard: Option<Result<HistoryAnswer<R>, E>>,
    told: HistoryOutcome,
) -> bool {
    match (ended, heard) {
        (CallEnded::Replied(_), Some(Ok(HistoryAnswer::Page { moves, decided, next, reach, end_of_window, taken_out }))) =>
            told matches HistoryOutcome::Page(page) && page.moves == moves && page.reflects.actor@ == actor
                && page.reflects.position == Some(decided) && page.next == next && page.reach == reach
                && page.end_of_window == end_of_window && page.taken_out == taken_out,
        (CallEnded::Replied(_), Some(Ok(HistoryAnswer::Absent { position }))) =>
            told matches HistoryOutcome::Absent { reflects } && reflects.actor@ == actor && reflects.position == position,
        (CallEnded::Replied(_), Some(Ok(HistoryAnswer::Refused { .. }))) =>
            told matches HistoryOutcome::Refused { reflects } && reflects.actor@ == actor && reflects.position is None,
        _ => told matches HistoryOutcome::Unavailable { code, reflects } && reflects.actor@ == actor
            && reflects.position is None && code == match (ended, heard) {
                (CallEnded::Replied(_), Some(Ok(HistoryAnswer::Undecided))) => FailureCode::PolicyEngine,
                (CallEnded::HandlerFailed, _) => FailureCode::Store,
                _ => FailureCode::Runtime,
            },
    }
}
@*/

/// What the caller of a page hears, from how its call ended and what a reply, if there was one, reads as.
fn outcome_of_history<R, E>(
    actor: &str,
    ended: CallEnded<'_>,
    heard: Option<Result<HistoryAnswer<R>, E>>,
) -> HistoryOutcome /*@ named told @*/
/*@ ensures history_is_told(actor@, ended, heard, told), @*/
{
    let code = match ended {
        CallEnded::Replied(_) => match heard {
            Some(Ok(HistoryAnswer::Page {
                moves,
                decided,
                next,
                reach,
                end_of_window,
                taken_out,
            })) => {
                return HistoryOutcome::Page(HistoryPage {
                    moves,
                    reflects: reflecting(actor, Some(decided)),
                    next,
                    reach,
                    end_of_window,
                    taken_out,
                });
            }
            Some(Ok(HistoryAnswer::Absent { position })) => {
                return HistoryOutcome::Absent {
                    reflects: reflecting(actor, position),
                };
            }
            Some(Ok(HistoryAnswer::Refused { .. })) => {
                return HistoryOutcome::Refused {
                    reflects: reflecting(actor, None),
                };
            }
            Some(Ok(HistoryAnswer::Undecided)) => FailureCode::PolicyEngine,
            Some(Err(_)) | None => FailureCode::Runtime,
        },
        CallEnded::HandlerFailed => FailureCode::Store,
        CallEnded::NeverRan | CallEnded::MayHaveRun => FailureCode::Runtime,
    };
    HistoryOutcome::Unavailable {
        code,
        reflects: reflecting(actor, None),
    }
}

/*@ } @*/

/// What the caller of a page of this actor's record hears. Only a reply that says so is a page or absent, so no error
/// is ever said as an empty page, and whatever else ended the call may be asked again.
#[must_use]
pub fn history_outcome(actor: &str, ended: CallEnded<'_>) -> HistoryOutcome {
    let heard = match ended {
        CallEnded::Replied(reply) => Some(HistoryReply::from_bytes(reply)),
        CallEnded::HandlerFailed | CallEnded::NeverRan | CallEnded::MayHaveRun => None,
    };
    outcome_of_history(actor, ended, heard)
}

/// What a refused page says its caller may read of why, if a page was refused (S-POLICY-06).
pub fn refused_page_told(ended: CallEnded<'_>) -> Option<TypedRefusal> {
    let CallEnded::Replied(reply) = ended else {
        return None;
    };
    match HistoryReply::from_bytes(reply) {
        Ok(HistoryReply::Refused { told }) => told,
        Ok(HistoryReply::Page { .. } | HistoryReply::Absent { .. } | HistoryReply::Undecided) | Err(_) => None,
    }
}
