//! The app's index actor (S-READ-04): one kernel-run actor per app, named [`INDEX_ACTOR`], that holds a copy of each
//! record as its own actor last confirmed it, and answers lists, their totals and the changes since a position from
//! those copies, through the one read authorizer.
//!
//! How it is fed. Each node's task off its handlers hears every commit an actor it holds confirms (section 0) and, a
//! batch at a time, asks each actor it heard of for its records as they stand ([`rows_ask`]), once however many moves
//! that actor made since, and hands the answers to the index actor in one feed ([`feed_of`]). The index actor keeps,
//! for each record, the newest copy by its own actor's position, and writes what is newer as one commit of its own
//! log: one row for the whole batch, whatever it holds (`KernelCause::Index`). Its log is the index: a copy is a
//! record of the app's type and id, written by a kernel commit, its source (the actor and position it reflects, that
//! actor's chain head there, and the index's position that last moved it) beside its fields under [`FED_FROM`], a name
//! no app may declare.
//!
//! How it converges. What a node holds of a feed dies with the node, and records written before the index existed were
//! never fed. So the truth is the actors' logs, and the index is caught up from them: each node's pass over an app
//! (`temper_host::node_task`) lists the app's actors as the store names their files, each with its newest file
//! ([`StoredAt`]), asks the index which of those it has not caught up with ([`behind_ask`]), asks each of those for its
//! records as they stand, and feeds them with where their files stood ([`pass_feed_of`]). The index keeps, for each
//! actor, the newest file a pass caught it up at, so a later pass asks only an actor with a newer file since: a commit,
//! or a new holder's first file, which a pass asks once more for nothing. A feed lost
//! with its node and a record older than the index are the same thing to it: an actor behind, which the next pass
//! catches up.
//!
//! How it starts. Every commit of the index names its latest checkpoint, a commit that holds every copy and every actor's
//! place, written once the entries written since the last one, copies and places, are as many as it would hold, so a
//! checkpoint costs its size once for each as many changes. Its holder folds its log from the checkpoint the last commit names, and never its whole history (the
//! one fold, `LogSoFar`, over that commit and those after it, which give every copy as the whole log would); the machine
//! keeps that fold between runs, folding each new commit onto it.
//!
//! How it answers. A list, a total and a page of changes are decided from the copies at the index's position, each
//! copy handed to the read authorizer as the fold gives it (`LogSoFar::stored`), for the caller, so a row holds what a
//! single read of that record at that position would, and a filter is held to what the authorizer let through
//! (S-READ-01, S-READ-02). Nothing here loads a record's actor.
//!
//! What it does not do yet, said in `docs/NOT-WIRED.md`: the index has one part, however many records it holds.

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Ordering;

use temper_ir::kinds::policy::What;
use temper_ir::kinds::principal::{Cause, Principal};
use temper_ir::kinds::record::{KERNEL_COMMIT_ACTION, Record, STAMP_NAMES};
use temper_ir::limits::{Caps, DepthLeft, PAGE_ROWS, RECURSION, ROWS_PART, STORE_FIRST_TXID};
use temper_ir::values::{Int, Name, OpaqueId, Text, Type, Value};

use super::{
    CommitCause, CommitRecord, KernelCause, LogSoFar, MoveMachine, Stored, WrittenRecord, kernel_request, kernel_set,
};
use crate::chain::head_at;
use crate::facts::Fact;
use crate::log::{
    LOG_PREFIX, Reader, SinceCheckpoint, checkpoint_due, commit_row_at, commit_rows_from, log_key, put_bytes,
    put_count, put_list, put_option, put_position, put_text, read_position, read_value, write, write_value,
};
use crate::platform::written as written_fact;
use crate::read::{AuthorizedRead, Minted, ReadAt};
use crate::read_models::{CHECKPOINT_PREFIX, checkpoint_key};
use crate::scope::RunningScope;
use crate::{MachineError, Txn};
use temper_ir::encoding::write_u64;
use temper_ir::errors::InputError;

/// The bare name of an app's index actor. No record's actor has it: a record's actor is named for its set and id,
/// with a dash between (`claims::actor_name`).
pub const INDEX_ACTOR: &str = "index";

/// The field a copy in the index keeps its source under: the actor, its position and its chain head there. It is the
/// kernel's commit action's name, which no app may declare.
const FED_FROM: &str = KERNEL_COMMIT_ACTION;

/// What a message to or from an index actor is, by its first byte: each ask, feed and answer has its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Said {
    RowsAsk,
    Rows,
    /// A part of an actor's rows past what one feed carries, every part but the last ([`rows_in_parts`]).
    RowsPart,
    Feed,
    PassFeed,
    Behind,
    List,
    Events,
    Listed,
    Refused,
}

impl Said {
    const fn byte(self) -> u8 {
        match self {
            Self::RowsAsk => b'I',
            Self::Rows => b'R',
            Self::RowsPart => b'Q',
            Self::Feed => b'F',
            Self::PassFeed => b'S',
            Self::Behind => b'B',
            Self::List => b'L',
            Self::Events => b'E',
            Self::Listed => b'P',
            Self::Refused => b'X',
        }
    }

    const fn of(byte: u8) -> Option<Self> {
        match byte {
            b'I' => Some(Self::RowsAsk),
            b'R' => Some(Self::Rows),
            b'Q' => Some(Self::RowsPart),
            b'F' => Some(Self::Feed),
            b'S' => Some(Self::PassFeed),
            b'B' => Some(Self::Behind),
            b'L' => Some(Self::List),
            b'E' => Some(Self::Events),
            b'P' => Some(Self::Listed),
            b'X' => Some(Self::Refused),
            _ => None,
        }
    }
}

/// The kernel's own words for what an index's log holds, the facts' kinds and their fields: no app declares anything on
/// an index's log, and its copies are under the kernel's own record.
pub(crate) mod word {
    pub(crate) const PLACE: &str = "index_place";
    pub(crate) const CHECKPOINT: &str = "index_checkpoint";
    pub(crate) const ACTOR: &str = "actor";
    pub(crate) const EPOCH: &str = "epoch";
    pub(crate) const TXID: &str = "txid";
    pub(crate) const AT: &str = "at";
    pub(crate) const OF: &str = "of";
    pub(crate) const ID: &str = "id";
    pub(crate) const ROW: &str = "row";
    pub(crate) const POSITION: &str = "position";
    pub(crate) const HEAD: &str = "head";
    pub(crate) const MOVED_AT: &str = "moved_at";
}

/// Whether this text says one of the kernel's own words: a list's word for a row's id ([`word::ID`]), or what the
/// kernel calls an app's index actor ([`INDEX_ACTOR`]). No app declares either, so nothing here keys on a name an app
/// chose.
fn says(text: &str, word: &str) -> bool {
    text == word
}

/// What a node-local task asks a record's actor for its records as they stand, to feed its app's index.
#[must_use]
pub fn rows_ask() -> Vec<u8> {
    vec![Said::RowsAsk.byte()]
}

/// Whether this is a request to an index actor or of an actor's rows for one: each only reads, but a feed.
#[must_use]
pub fn only_reads(body: &[u8]) -> Option<bool> {
    match body.first().copied().and_then(Said::of) {
        Some(Said::RowsAsk | Said::List | Said::Events | Said::Behind) => Some(true),
        Some(Said::Feed | Said::PassFeed) => Some(false),
        Some(Said::Rows | Said::RowsPart | Said::Listed | Said::Refused) | None => None,
    }
}

/// The feed of a batch: each actor's answer to [`rows_ask`], as it came or in its parts ([`rows_in_parts`]), in one
/// request of the index actor. An answer that is no actor's rows is left out, so a failed or refused ask feeds nothing.
#[must_use]
pub fn feed_of(answers: &[Vec<u8>]) -> Option<Vec<u8>> {
    let rows: Vec<&Vec<u8>> = answers.iter().filter(|answer| is_rows(answer)).collect();
    if rows.is_empty() {
        return None;
    }
    let mut out = vec![Said::Feed.byte()];
    put_list(rows, &mut out, |answer, out| put_bytes(answer, out)).ok()?;
    Some(out)
}

/// Where an actor's files stood in the store when a pass listed them: its holder's epoch and its newest transaction, as
/// the name of its newest file says (`actors/<actor>/e<epoch>/<txid>`). Each commit an actor confirms is a newer file
/// before its answer leaves, and a new holder's files are under a later epoch, so an actor whose newest file is no newer
/// than where a pass last caught it up has confirmed no commit since.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct StoredAt {
    pub epoch: u64,
    pub txid: u64,
}

impl StoredAt {
    /// A file's place: its holder's epoch, then its transaction, the order places sort in.
    #[must_use]
    pub const fn of(epoch: u64, txid: u64) -> Self {
        Self { epoch, txid }
    }
}

/// What a pass asks an index: which of these actors, each with where its files stand, it has not caught up with.
pub fn behind_ask(listed: &[(String, StoredAt)]) -> Result<Vec<u8>, InputError> {
    let mut out = vec![Said::Behind.byte()];
    put_count(listed.len(), &mut out);
    for (actor, at) in listed {
        put_text(actor, &mut out)?;
        write_u64(at.epoch, &mut out);
        write_u64(at.txid, &mut out);
    }
    Ok(out)
}

/// The actors an index's answer to [`behind_ask`] names, or none for an answer that is not one.
#[must_use]
pub fn behind_of(reply: &[u8]) -> Option<Vec<String>> {
    let mut reader = Reader::over(reply);
    if reader.byte().ok()? != Said::Behind.byte() {
        return None;
    }
    let actors = reader.many(Reader::text).ok()?;
    reader.finished().ok()?;
    Some(actors)
}

/// What one commit of an index's log holds, as the index's own fold reads it: the key of each entry it writes, a copy's
/// type and id or an actor's place, and the position of the checkpoint it names, if it names one. For whoever reads the
/// log from outside the index, as a scenario does.
#[must_use]
pub fn entries_of(commit: &CommitRecord) -> (Vec<(String, String)>, Option<u64>) {
    let mut entries = Vec::new();
    let mut named = None;
    for written in &commit.written {
        match own_entry(written) {
            Some(OwnEntry::Checkpoint(at)) => named = Some(at),
            Some(OwnEntry::StoredAt(actor, _)) => entries.push((String::from(word::PLACE), actor)),
            None => {
                if let Some((record, id, _)) = copied(written) {
                    entries.push((record.as_str().to_string(), id.as_str().to_string()));
                }
            }
        }
    }
    (entries, named)
}

/// Whether this answer to [`rows_ask`] is an actor's rows, or a part of them.
fn is_rows(answer: &[u8]) -> bool {
    matches!(
        answer.first().copied().and_then(Said::of),
        Some(Said::Rows | Said::RowsPart)
    )
}

/// An actor's answer to [`rows_ask`] split into parts, each encoding to at most `ROWS_PART` bytes, for a feed that must
/// fit in one ask: each part is the same actor at the same position, epoch and head, with a run of its records in their
/// order. Every part but the last is a part of rows, and the last is its rows, so the index takes each part's records
/// as rows and moves the actor's place only on the last (`MoveMachine::run_feed`). None for an answer that fits in one
/// part already, one that is not rows, or one of whose records alone with the actor's header encodes past a part, which
/// no split can carry. `caps` is the profile its node runs under.
#[must_use]
pub fn rows_in_parts(answer: &[u8], caps: Caps) -> Option<Vec<Vec<u8>>> {
    let budget = usize::try_from(ROWS_PART.under(caps).value().0).unwrap_or(usize::MAX);
    if answer.len() <= budget || answer.first() != Some(&Said::Rows.byte()) {
        return None;
    }
    let rows = ActorRows::read(answer).ok()?;
    let header = rows.clone_header();
    let mut bytes = Vec::new();
    header.put(&mut bytes).ok()?;
    let header_bytes = bytes.len();
    let mut parts: Vec<Vec<Copied>> = Vec::new();
    let (mut part, mut held) = (Vec::new(), header_bytes);
    for record in rows.records {
        bytes.clear();
        put_copied(&record, &mut bytes).ok()?;
        if !part.is_empty() && held.saturating_add(bytes.len()) > budget {
            parts.push(core::mem::take(&mut part));
            held = header_bytes;
        }
        held = held.saturating_add(bytes.len());
        if held > budget {
            return None;
        }
        part.push(record);
    }
    parts.push(part);
    let last = parts.len().saturating_sub(1);
    let mut out = Vec::new();
    for (at, records) in parts.into_iter().enumerate() {
        let one = ActorRows {
            records,
            ends: at == last,
            ..header.clone_header()
        };
        let mut encoded = Vec::new();
        one.put(&mut encoded).ok()?;
        out.push(encoded);
    }
    Some(out)
}

/// A pass's feed: each actor it asked, where its files stood when it was listed, and its answer to [`rows_ask`] as it
/// came or in its parts ([`rows_in_parts`]), in one request of the index actor. An answer that is neither an actor's
/// rows nor its word that its log holds nothing is left out; an ask that failed is asked again by the pass, on the
/// feed's rule (`temper_host::node_task`).
#[must_use]
pub fn pass_feed_of(answers: &[(String, StoredAt, Vec<u8>)]) -> Option<Vec<u8>> {
    let taken: Vec<&(String, StoredAt, Vec<u8>)> = answers
        .iter()
        .filter(|(_, _, answer)| is_rows(answer) || answer.as_slice() == [Said::Refused.byte()])
        .collect();
    if taken.is_empty() {
        return None;
    }
    let mut out = vec![Said::PassFeed.byte()];
    put_list(taken, &mut out, |(actor, at, answer), out| {
        put_text(actor, out)?;
        write_u64(at.epoch, out);
        write_u64(at.txid, out);
        put_bytes(answer, out)
    })
    .ok()?;
    Some(out)
}

/*@ data { @*/

/// One actor's records as it stands at a position, as its answer to [`rows_ask`] holds them.
struct ActorRows {
    actor: String,
    position: u64,
    /// The epoch its holder answered under. A holder's first file of its epoch is the snapshot it stores before its first
    /// reply (SPEC section 0, the host's facts), so where the actor's files stand is that file or later.
    epoch: u64,
    head: Vec<u8>,
    records: Vec<Copied>,
    /// Whether this ends the actor's answer: its whole rows, or the last of their parts ([`rows_in_parts`]). Only an
    /// answer that ends it moves the actor's place in the index.
    ends: bool,
}

/// How a list asks to compare a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compared {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
}

/// A literal a filter compares with, as the API read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Literal {
    Text(String),
    Number(i128),
    Yes(bool),
    Null,
}

/// A list's filter, over declared indexes (S-READ-04's grammar, with membership and a text's part).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Filter {
    Every(Vec<Filter>),
    Either(Vec<Filter>),
    Not(Box<Filter>),
    Compare {
        field: String,
        compared: Compared,
        literal: Literal,
    },
    /// `field in ('a', 'b')`: the field is one of these.
    Within {
        field: String,
        among: Vec<Literal>,
    },
    /// `contains(field, 'text')` and `startswith(field, 'text')`, each ignoring case, and each over a list of fields
    /// too, `contains((a, b), 'text')`: one of these declared text fields holds this text, or begins with it. The list
    /// is never empty and names no field twice.
    Search {
        fields: Vec<String>,
        text: String,
        how: Searched,
    },
}

/// How a search tests a text field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Searched {
    /// The field holds the text anywhere.
    Contains,
    /// The field begins with the text.
    StartsWith,
}

/// What a caller asks of an index: one page of one record type's list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListAsked {
    pub principal: Principal,
    pub record: Name,
    pub filter: Option<Filter>,
    /// Each field to order by, and whether downward. The id breaks ties, upward.
    pub order: Vec<(String, bool)>,
    pub top: u64,
    /// Where the page before ended (its `next`), if this is not the first.
    pub after: Option<Vec<u8>>,
    pub count: bool,
}

/// What a caller asks of an index: the changes to records of one type after a position of the index's log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventsAsked {
    pub principal: Principal,
    pub record: Name,
    pub filter: Option<Filter>,
    /// The index's position its caller last heard, and none for where it stands now.
    pub after: Option<u64>,
    pub top: u64,
}

/// One row of a list or a page of changes: a record as the authorizer let this caller read it, at its actor's position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedRow {
    pub actor: String,
    pub id: String,
    pub position: u64,
    pub head: Vec<u8>,
    pub fields: BTreeMap<Name, Value>,
}

/// An index's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListReply {
    Page {
        rows: Vec<ListedRow>,
        /// Where the next page starts, if one may follow.
        next: Option<Vec<u8>>,
        count: Option<u64>,
        /// The index's own position this answer reflects, and none for an index that holds nothing yet.
        index_at: Option<u64>,
    },
    /// What the list may not ask, typed, with the name it refused.
    Refused { code: String, named: String },
}

/*@ } @*/

impl ListReply {
    pub fn to_bytes(&self) -> Result<Vec<u8>, InputError> {
        let mut out = Vec::new();
        self.put(&mut out)?;
        Ok(out)
    }

    fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        match self {
            Self::Page {
                rows,
                next,
                count,
                index_at,
            } => {
                out.push(Said::Listed.byte());
                put_list(rows, out, |row, out| {
                    put_text(&row.actor, out)?;
                    put_text(&row.id, out)?;
                    write_u64(row.position, out);
                    put_bytes(&row.head, out)?;
                    write_value(&Value::Record(row.fields.clone().into()), out)
                })?;
                put_optional(next.as_deref(), out, put_bytes)?;
                put_position(*count, out);
                put_position(*index_at, out);
            }
            Self::Refused { code, named } => {
                out.push(Said::Refused.byte());
                put_text(code, out)?;
                put_text(named, out)?;
            }
        }
        Ok(())
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, InputError> {
        let mut reader = Reader::over(bytes);
        let reply = match Said::of(reader.byte()?) {
            Some(Said::Listed) => {
                let rows = reader.many(|reader| {
                    let actor = reader.text()?;
                    let id = reader.text()?;
                    let position = reader.number()?;
                    let head = reader.bytes()?;
                    let Value::Record(fields) = read_value(reader)? else {
                        return Err(malformed("a listed row's fields"));
                    };
                    Ok(ListedRow {
                        actor,
                        id,
                        position,
                        head,
                        fields: fields.into_entries().into_iter().collect(),
                    })
                })?;
                let next = read_optional_bytes(&mut reader)?;
                let count = read_position(&mut reader)?;
                let index_at = read_position(&mut reader)?;
                Self::Page {
                    rows,
                    next,
                    count,
                    index_at,
                }
            }
            Some(Said::Refused) => Self::Refused {
                code: reader.text()?,
                named: reader.text()?,
            },
            _ => return Err(malformed("an index's answer")),
        };
        reader.finished()?;
        Ok(reply)
    }
}

fn malformed(reading: &'static str) -> InputError {
    InputError::Malformed { reading }
}

fn read_optional_bytes(reader: &mut Reader<'_>) -> Result<Option<Vec<u8>>, InputError> {
    reader.optional(Reader::bytes)
}

/// Something that may be absent, as the log writes one: a byte saying whether it is there, then it, as `put` writes it.
fn put_optional<T: ?Sized>(
    held: Option<&T>,
    out: &mut Vec<u8>,
    put: impl FnOnce(&T, &mut Vec<u8>) -> Result<(), InputError>,
) -> Result<(), InputError> {
    out.push(u8::from(held.is_some()));
    held.map_or(Ok(()), |held| put(held, out))
}

fn read_filter(reader: &mut Reader<'_>) -> Result<Option<Filter>, InputError> {
    reader
        .present()?
        .then(|| Filter::read(reader, DepthLeft::of(RECURSION)))
        .transpose()
}

impl Literal {
    fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        match self {
            Self::Text(text) => {
                out.push(b't');
                put_text(text, out)
            }
            Self::Number(number) => {
                out.push(b'n');
                write_value(&Value::Int(Int::from_i128(*number)), out)
            }
            Self::Yes(yes) => {
                out.push(if *yes { b'y' } else { b'f' });
                Ok(())
            }
            Self::Null => {
                out.push(b'0');
                Ok(())
            }
        }
    }

    fn read(reader: &mut Reader<'_>) -> Result<Self, InputError> {
        Ok(match reader.byte()? {
            b't' => Self::Text(reader.text()?),
            b'n' => {
                let Value::Int(number) = read_value(reader)? else {
                    return Err(malformed("a filter's number"));
                };
                Self::Number(number.small().ok_or_else(|| malformed("a filter's number"))?)
            }
            b'y' => Self::Yes(true),
            b'f' => Self::Yes(false),
            b'0' => Self::Null,
            _ => return Err(malformed("a filter's literal")),
        })
    }
}

impl Compared {
    const fn tag(self) -> u8 {
        match self {
            Self::Eq => b'=',
            Self::Ne => b'!',
            Self::Gt => b'>',
            Self::Ge => b'g',
            Self::Lt => b'<',
            Self::Le => b'l',
        }
    }

    fn of_tag(tag: u8) -> Result<Self, InputError> {
        Ok(match tag {
            b'=' => Self::Eq,
            b'!' => Self::Ne,
            b'>' => Self::Gt,
            b'g' => Self::Ge,
            b'<' => Self::Lt,
            b'l' => Self::Le,
            _ => return Err(malformed("a filter's comparison")),
        })
    }

    fn holds(self, ordering: Ordering) -> bool {
        match self {
            Self::Eq => ordering == Ordering::Equal,
            Self::Ne => ordering != Ordering::Equal,
            Self::Gt => ordering == Ordering::Greater,
            Self::Ge => ordering != Ordering::Less,
            Self::Lt => ordering == Ordering::Less,
            Self::Le => ordering != Ordering::Greater,
        }
    }
}

impl Searched {
    const fn tag(self) -> u8 {
        match self {
            Self::Contains => b's',
            Self::StartsWith => b'p',
        }
    }

    fn of_tag(tag: u8) -> Result<Self, InputError> {
        Ok(match tag {
            b's' => Self::Contains,
            b'p' => Self::StartsWith,
            _ => return Err(malformed("a search's test")),
        })
    }
}

impl Filter {
    fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        match self {
            Self::Every(all) | Self::Either(all) => {
                out.push(if matches!(self, Self::Every(_)) { b'&' } else { b'|' });
                put_list(all, out, |one, out| one.put(out))?;
            }
            Self::Not(one) => {
                out.push(b'~');
                one.put(out)?;
            }
            Self::Compare {
                field,
                compared,
                literal,
            } => {
                out.push(b'c');
                put_text(field, out)?;
                out.push(compared.tag());
                literal.put(out)?;
            }
            Self::Within { field, among } => {
                out.push(b'i');
                put_text(field, out)?;
                put_list(among, out, |one, out| one.put(out))?;
            }
            // A search of one field keeps the form a release before wrote, since a list ask crosses nodes to the
            // index's holder and a cluster takes a release one node at a time (S-EVOLVE-04); only a search of several
            // fields takes the new one.
            Self::Search { fields, text, how } => {
                if let [field] = fields.as_slice() {
                    out.push(how.tag());
                    put_text(field, out)?;
                } else {
                    out.extend([b'x', how.tag()]);
                    put_list(fields, out, |field, out| put_text(field, out))?;
                }
                put_text(text, out)?;
            }
        }
        Ok(())
    }

    fn read(reader: &mut Reader<'_>, depth: DepthLeft) -> Result<Self, InputError> {
        let below = depth.deeper()?;
        Ok(match reader.byte()? {
            tag @ (b'&' | b'|') => {
                let all = reader.many(|reader| Self::read(reader, below.child()))?;
                if tag == b'&' {
                    Self::Every(all)
                } else {
                    Self::Either(all)
                }
            }
            b'~' => Self::Not(Box::new(Self::read(reader, below.child())?)),
            b'c' => Self::Compare {
                field: reader.text()?,
                compared: Compared::of_tag(reader.byte()?)?,
                literal: Literal::read(reader)?,
            },
            b'i' => {
                let field = reader.text()?;
                let among = reader.many(Literal::read)?;
                Self::Within { field, among }
            }
            tag @ (b's' | b'p') => Self::Search {
                fields: vec![reader.text()?],
                text: reader.text()?,
                how: Searched::of_tag(tag)?,
            },
            b'x' => {
                let how = Searched::of_tag(reader.byte()?)?;
                let fields = reader.many(Reader::text)?;
                let mut seen = BTreeSet::new();
                if fields.is_empty() || !fields.iter().all(|field| seen.insert(field.as_str())) {
                    return Err(malformed("a search's fields"));
                }
                let text = reader.text()?;
                Self::Search { fields, text, how }
            }
            _ => return Err(malformed("a filter")),
        })
    }

    /// Every field this filter reads.
    fn fields<'a>(&'a self, into: &mut Vec<&'a str>) {
        match self {
            Self::Every(all) | Self::Either(all) => all.iter().for_each(|one| one.fields(into)),
            Self::Not(one) => one.fields(into),
            Self::Compare { field, .. } | Self::Within { field, .. } => into.push(field.as_str()),
            Self::Search { fields, .. } => into.extend(fields.iter().map(String::as_str)),
        }
    }

    /// Whether a row with these fields and this id meets it. A field the row doesn't hold meets no comparison but
    /// `eq null`, so a field the authorizer withheld never matches as anything.
    fn holds(&self, id: &str, fields: &BTreeMap<Name, Value>) -> bool {
        match self {
            Self::Every(all) => all.iter().all(|one| one.holds(id, fields)),
            Self::Either(all) => all.iter().any(|one| one.holds(id, fields)),
            Self::Not(one) => !one.holds(id, fields),
            Self::Compare {
                field,
                compared,
                literal,
            } => match (field_value(id, fields, field), literal) {
                (None, Literal::Null) => *compared == Compared::Eq,
                (Some(_), Literal::Null) => *compared == Compared::Ne,
                (None, _) => false,
                (Some(value), literal) => compare(&value, literal).is_some_and(|ordering| compared.holds(ordering)),
            },
            Self::Within { field, among } => field_value(id, fields, field).is_some_and(|value| {
                among
                    .iter()
                    .any(|literal| compare(&value, literal) == Some(Ordering::Equal))
            }),
            Self::Search {
                fields: searched,
                text,
                how,
            } => searched.iter().any(|field| match field_value(id, fields, field) {
                Some(Value::Text(held)) => match how {
                    Searched::Contains => held.holds_folded(text),
                    Searched::StartsWith => held.starts_folded(text),
                },
                _ => false,
            }),
        }
    }
}

/// The value a row holds under a name a list may say: its id, or one of its fields, its stamps among them.
fn field_value(id: &str, fields: &BTreeMap<Name, Value>, name: &str) -> Option<Value> {
    if says(name, word::ID) {
        return Some(Value::Text(Text::new(id)));
    }
    held(fields.iter(), name).cloned()
}

/// The value of the field of this name among these, if one has it.
fn held<'a>(fields: impl IntoIterator<Item = (&'a Name, &'a Value)>, name: &str) -> Option<&'a Value> {
    fields
        .into_iter()
        .find(|(held, _)| held.as_str() == name)
        .map(|(_, value)| value)
}

/// How a value compares with a literal of its own form, or nothing for a literal of another form.
fn compare(value: &Value, literal: &Literal) -> Option<Ordering> {
    match (value, literal) {
        (Value::Text(text), Literal::Text(other)) => Some(text.as_str().cmp(other.as_str())),
        (Value::Sum { variant, payload: None }, Literal::Text(other)) => Some(variant.as_str().cmp(other.as_str())),
        (Value::Id { id, .. } | Value::ForeignId { id, .. } | Value::User(id), Literal::Text(other)) => {
            Some(id.as_str().cmp(other.as_str()))
        }
        (Value::Int(number) | Value::Milliseconds(number), Literal::Number(other)) => {
            number.small().map(|number| number.cmp(other))
        }
        (Value::Time(time), Literal::Number(other)) => time.0.small().map(|number| number.cmp(other)),
        (Value::Bool(yes), Literal::Yes(other)) => Some(yes.cmp(other)),
        _ => None,
    }
}

impl ListAsked {
    pub fn to_bytes(&self) -> Result<Vec<u8>, InputError> {
        let mut out = vec![Said::List.byte()];
        self.put(&mut out)?;
        Ok(out)
    }

    fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        write(&self.principal, out)?;
        write(&self.record, out)?;
        put_optional(self.filter.as_ref(), out, Filter::put)?;
        put_count(self.order.len(), out);
        for (field, down) in &self.order {
            put_text(field, out)?;
            out.push(u8::from(*down));
        }
        write_u64(self.top, out);
        put_optional(self.after.as_deref(), out, put_bytes)?;
        out.push(u8::from(self.count));
        Ok(())
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, InputError> {
        let mut reader = Reader::over(bytes);
        if reader.byte()? != Said::List.byte() {
            return Err(malformed("a list's request"));
        }
        let principal = reader.read()?;
        let record = reader.name()?;
        let filter = read_filter(&mut reader)?;
        let order = reader.many(|reader| {
            let field = reader.text()?;
            Ok((field, reader.byte()? == 1))
        })?;
        let top = reader.number()?;
        let after = read_optional_bytes(&mut reader)?;
        let count = reader.byte()? == 1;
        reader.finished()?;
        Ok(Self {
            principal,
            record,
            filter,
            order,
            top,
            after,
            count,
        })
    }
}

impl EventsAsked {
    pub fn to_bytes(&self) -> Result<Vec<u8>, InputError> {
        let mut out = vec![Said::Events.byte()];
        self.put(&mut out)?;
        Ok(out)
    }

    fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        write(&self.principal, out)?;
        write(&self.record, out)?;
        put_optional(self.filter.as_ref(), out, Filter::put)?;
        put_position(self.after, out);
        write_u64(self.top, out);
        Ok(())
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, InputError> {
        let mut reader = Reader::over(bytes);
        if reader.byte()? != Said::Events.byte() {
            return Err(malformed("a request of changes"));
        }
        let principal = reader.read()?;
        let record = reader.name()?;
        let filter = read_filter(&mut reader)?;
        let after = read_position(&mut reader)?;
        let top = reader.number()?;
        reader.finished()?;
        Ok(Self {
            principal,
            record,
            filter,
            after,
            top,
        })
    }
}

impl ActorRows {
    fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        out.push(if self.ends { Said::Rows } else { Said::RowsPart }.byte());
        put_text(&self.actor, out)?;
        write_u64(self.position, out);
        write_u64(self.epoch, out);
        put_bytes(&self.head, out)?;
        put_list(&self.records, out, put_copied)?;
        Ok(())
    }

    /// The same actor, position, epoch and head, holding no records, as the whole of its rows.
    fn clone_header(&self) -> Self {
        Self {
            actor: self.actor.clone(),
            position: self.position,
            epoch: self.epoch,
            head: self.head.clone(),
            records: Vec::new(),
            ends: true,
        }
    }

    fn read(bytes: &[u8]) -> Result<Self, InputError> {
        let mut reader = Reader::over(bytes);
        let ends = match Said::of(reader.byte()?) {
            Some(Said::Rows) => true,
            // No older release reads this form: each sandbox and bucket runs one temper-serve, its messaging bound to
            // 127.0.0.1 (deploy/node/serve.sh), killed whole before a release starts (deploy/node/put.sh), and temperd
            // keeps no request across a crash (vendor/temperd/crates/temperd/src/requests.rs). DST-FINDINGS 301.
            Some(Said::RowsPart) => false,
            _ => return Err(malformed("an actor's rows")),
        };
        let actor = reader.text()?;
        let position = reader.number()?;
        let epoch = reader.number()?;
        let head = reader.bytes()?;
        let records = reader.many(|reader| {
            let record = reader.name()?;
            let id = reader.id()?;
            let Value::Record(fields) = read_value(reader)? else {
                return Err(malformed("a row's fields"));
            };
            Ok((record, id, fields.into_entries().into_iter().collect()))
        })?;
        reader.finished()?;
        Ok(Self {
            actor,
            position,
            epoch,
            head,
            records,
            ends,
        })
    }
}

/// One record as an actor's rows hold it: its type, its id and its fields.
type Copied = (Name, OpaqueId, BTreeMap<Name, Value>);

/// One record of an actor's rows, as they hold it.
fn put_copied((record, id, fields): &Copied, out: &mut Vec<u8>) -> Result<(), InputError> {
    write(record, out)?;
    write(id, out)?;
    write_value(&Value::Record(fields.clone().into()), out)
}

/// A copy as an index's commit holds it: a record of the kernel's own, named for the record it copies, holding that
/// record's type, id and fields, its source among them. So no reader of a commit takes it for a record the index's
/// actor holds of the app's, and the fold holds it as the record it copies ([`copied`]).
fn copy_of(record: &Name, id: &OpaqueId, fields: BTreeMap<Name, Value>) -> Result<WrittenRecord, MachineError> {
    let mut held = BTreeMap::new();
    held.insert(Name::parse(word::OF)?, Value::Text(Text::new(record.as_str())));
    held.insert(Name::parse(word::ID)?, Value::Text(Text::new(id.as_str())));
    held.insert(Name::parse(word::ROW)?, Value::Record(fields.into()));
    Ok(WrittenRecord {
        record: kernel_set()?,
        id: OpaqueId::parse(&crate::claims::actor_name(record, id.as_str()))?,
        fields: held,
    })
}

/// The record a copy in an index's commit copies: its type, id and fields, its source among them.
pub(super) fn copied(written: &WrittenRecord) -> Option<(Name, OpaqueId, BTreeMap<Name, Value>)> {
    if written.record.as_str() != KERNEL_COMMIT_ACTION {
        return None;
    }
    let part = |name: &str| held(written.fields.iter(), name);
    let (Some(Value::Text(record)), Some(Value::Text(id)), Some(Value::Record(row))) =
        (part(word::OF), part(word::ID), part(word::ROW))
    else {
        return None;
    };
    let fields = row.clone().into_entries().into_iter().collect();
    Some((
        Name::parse(record.as_str()).ok()?,
        OpaqueId::parse(id.as_str()).ok()?,
        fields,
    ))
}

/// Where a copy in the index came from: its actor, the position there, that actor's chain head at it, and the position
/// of the index's own log that last moved it, which a page of changes after a position reads.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Source {
    actor: String,
    position: u64,
    head: Vec<u8>,
    moved_at: u64,
}

impl Source {
    fn field() -> Result<Name, InputError> {
        Name::parse(FED_FROM)
    }

    fn as_value(&self) -> Result<Value, InputError> {
        let mut fields = BTreeMap::new();
        fields.insert(Name::parse(word::ACTOR)?, Value::Text(Text::new(&self.actor)));
        fields.insert(Name::parse(word::POSITION)?, number_value(self.position));
        fields.insert(
            Name::parse(word::HEAD)?,
            Value::Text(Text::new(&crate::keys::hex_of(&self.head))),
        );
        fields.insert(Name::parse(word::MOVED_AT)?, number_value(self.moved_at));
        Ok(Value::Record(fields.into()))
    }

    /// What a copy's fields say of its source, which comes out of them, so the authorizer and the caller see the record's own.
    /// A copy written before the index kept the position that moved it reads as moved at the start of the index's log.
    fn taken_from(fields: &mut BTreeMap<Name, Value>) -> Option<Self> {
        let Value::Record(source) = fields.remove(&Self::field().ok()?)? else {
            return None;
        };
        let part = |name: &str| held(source.iter(), name);
        let (Some(Value::Text(actor)), Some(Value::Int(position)), Some(Value::Text(head))) =
            (part(word::ACTOR), part(word::POSITION), part(word::HEAD))
        else {
            return None;
        };
        let moved_at = match part(word::MOVED_AT) {
            Some(Value::Int(at)) => u64::try_from(at.small()?).ok()?,
            _ => 0,
        };
        Some(Self {
            actor: actor.as_str().to_string(),
            position: u64::try_from(position.small()?).ok()?,
            head: crate::keys::bytes_of_hex(head.as_str())?,
            moved_at,
        })
    }
}

fn number_value(number: u64) -> Value {
    Value::Int(Int::from_i128(i128::from(number)))
}

fn number_in(fields: &BTreeMap<Name, Value>, name: &str) -> Option<u64> {
    let (_, Value::Int(number)) = fields.iter().find(|(held, _)| held.as_str() == name)? else {
        return None;
    };
    u64::try_from(number.small()?).ok()
}

/// The fact an index's commit says where an actor's files stood when a pass caught it up by.
fn stored_at_entry(actor: &str, at: StoredAt) -> Result<WrittenRecord, MachineError> {
    Ok(written_fact(&Fact::IndexPlace {
        actor: OpaqueId::parse(actor)?,
        epoch: at.epoch,
        txid: at.txid,
    })?)
}

/// The fact each commit of an index names its latest checkpoint by: the position of a commit that holds every copy and
/// every actor's files' place, as the index stood there.
fn checkpoint_entry(at: u64) -> Result<WrittenRecord, MachineError> {
    Ok(written_fact(&Fact::IndexCheckpoint { at })?)
}

/// What a kernel record of an index's commit says, if it is one of its own and not a copy.
enum OwnEntry {
    StoredAt(String, StoredAt),
    Checkpoint(u64),
}

/// What a record of an index's commit says, if it is one of the index's own facts, by its kind: a copy, and a record
/// of a log written before the index's places and checkpoints were facts, is none (S-READ-04). So a log in that form
/// reads as copies with no place and no checkpoint: the fold reads it whole, and the next pass asks every actor and
/// writes a checkpoint of the new form.
fn own_entry(written: &WrittenRecord) -> Option<OwnEntry> {
    if written.record == Name::parse(word::CHECKPOINT).ok()? {
        return number_in(&written.fields, word::AT).map(OwnEntry::Checkpoint);
    }
    if written.record != Name::parse(word::PLACE).ok()? {
        return None;
    }
    let at = StoredAt::of(
        number_in(&written.fields, word::EPOCH)?,
        number_in(&written.fields, word::TXID)?,
    );
    Some(OwnEntry::StoredAt(written.id.as_str().to_string(), at))
}

/// Whether this record of an index's commit is a place or a checkpoint as the index wrote them before they were facts: a
/// record of the kernel's own holding only an actor, an epoch and a transaction, or only a position. Those two forms, and
/// no other record the index does not know, are left out of the fold, so a log written before reads as its copies with
/// no place and no checkpoint (S-READ-04).
fn written_before_facts(written: &WrittenRecord) -> Result<bool, InputError> {
    if written.record != Name::parse(KERNEL_COMMIT_ACTION)? {
        return Ok(false);
    }
    let holds_only = |words: &[&str]| -> Result<bool, InputError> {
        let wanted = words
            .iter()
            .map(|word| Name::parse(word))
            .collect::<Result<BTreeSet<Name>, _>>()?;
        Ok(written.fields.keys().eq(wanted.iter()))
    };
    Ok(holds_only(&[word::ACTOR, word::EPOCH, word::TXID])? || holds_only(&[word::AT])?)
}

/// A copy as the index's view holds it: its fields, and where it was taken from.
type HeldCopy = (BTreeMap<Name, Value>, Source);

/// What the index actor's machine keeps between runs: the fold of its log from its latest checkpoint, as of the position
/// after its last commit, and what a list, a pass and a page of changes read of it.
#[derive(Default)]
pub(crate) struct IndexView {
    log: LogSoFar,
    /// Each copy's fields and source by its type, then its id, as the fold holds it: what a list sorts and filters on,
    /// since the fold's own records are found one by one, which grows with the index (`ActorRecords` is a list of rows).
    /// A type's copies are one map, so a list of it reads that map alone.
    copies: BTreeMap<Name, BTreeMap<OpaqueId, HeldCopy>>,
    /// Each copy by the position of the index's log that last moved it: what a page of changes after a position walks.
    moved: BTreeMap<u64, BTreeSet<(Name, OpaqueId)>>,
    /// Where each actor's files stood when a pass last caught it up.
    stored_at: BTreeMap<String, StoredAt>,
    /// The position of the latest checkpoint, if the log holds one.
    checkpoint: Option<u64>,
    /// That checkpoint's row, in bytes.
    checkpoint_bytes: u64,
    /// What the commits after that checkpoint wrote: their entries, copies and actors' places, and their rows' bytes.
    since_checkpoint: SinceCheckpoint,
}

impl IndexView {
    /// The index as its log stands: the fold from the checkpoint its last commit names, or of the whole log if no
    /// commit names one. A checkpoint holds every copy and every actor's place as the index stood there, so folding it
    /// and the commits after it gives what folding every commit would.
    fn read(app: &temper_ir::kinds::App, txn: &mut impl Txn) -> Result<Self, MachineError> {
        let tail = super::commits_of_the_tail(txn)?;
        let named = tail.last().and_then(|last| entries_of(last).1);
        let mut view = Self::default();
        for (_, row) in commit_rows_from(named.unwrap_or(0), txn)? {
            view.fold_on(app, &CommitRecord::from_row(&row)?, row_bytes(&row))?;
        }
        Ok(view)
    }

    /// This commit of the index's log, whose row is `bytes` long, folded on, and its copies and its actors' places into
    /// what the view keeps.
    fn fold_on(&mut self, app: &temper_ir::kinds::App, commit: &CommitRecord, bytes: u64) -> Result<(), MachineError> {
        self.log.fold_commit(app, commit)?;
        let is_a_checkpoint = commit
            .written
            .iter()
            .any(|written| matches!(own_entry(written), Some(OwnEntry::Checkpoint(at)) if at == commit.position));
        let mut entries_written = 0_u64;
        for written in &commit.written {
            if let Some((record, id, mut fields)) = copied(written) {
                if let Some(source) = Source::taken_from(&mut fields) {
                    let of_type = self.copies.entry(record.clone()).or_default();
                    if let Some((_, was)) = of_type.get(&id) {
                        let at = was.moved_at;
                        if let Some(moved_then) = self.moved.get_mut(&at) {
                            moved_then.remove(&(record.clone(), id.clone()));
                            if moved_then.is_empty() {
                                self.moved.remove(&at);
                            }
                        }
                    }
                    self.moved
                        .entry(source.moved_at)
                        .or_default()
                        .insert((record, id.clone()));
                    of_type.insert(id, (fields, source));
                    entries_written = entries_written.saturating_add(1);
                }
                continue;
            }
            match own_entry(written) {
                Some(OwnEntry::StoredAt(actor, at)) => {
                    self.stored_at.insert(actor, at);
                    entries_written = entries_written.saturating_add(1);
                }
                Some(OwnEntry::Checkpoint(_)) => {}
                None if written_before_facts(written)? => {}
                None => {
                    return Err(MachineError(format!(
                        "the index's commit at {} holds a record it does not know, of {}",
                        commit.position,
                        written.record.as_str()
                    )));
                }
            }
        }
        if is_a_checkpoint {
            self.checkpoint = Some(commit.position);
            self.checkpoint_bytes = bytes;
            self.since_checkpoint = SinceCheckpoint::default();
        } else {
            self.since_checkpoint = SinceCheckpoint {
                entries: self.since_checkpoint.entries.saturating_add(entries_written),
                bytes: self.since_checkpoint.bytes.saturating_add(bytes),
            };
        }
        Ok(())
    }

    /// Whether the next commit is to be a checkpoint, by the one rule an actor's checkpoint keeps (`checkpoint_due`):
    /// what the index would hold is a copy for each record and a place for each actor, so a start folds at most about
    /// 1 + 10 times that. A place costs a fold as a copy does, so a rule that counted copies alone would let places that
    /// no move came with pile up past every checkpoint (DST-FINDINGS 249); and the bytes since are counted too, since the
    /// copies that move most can be the largest (DST-FINDINGS 299).
    fn checkpoint_due(&self, caps: Caps) -> bool {
        let copies: usize = self.copies.values().map(BTreeMap::len).sum();
        let holds = u64::try_from(copies.saturating_add(self.stored_at.len())).unwrap_or(u64::MAX);
        checkpoint_due(
            caps,
            self.checkpoint,
            holds,
            self.checkpoint_bytes,
            self.since_checkpoint,
        )
    }

    /// One copy as the fold holds it, its source taken out of its fields, for the authorizer.
    fn stored(&self, record: &Name, id: &str) -> Option<(crate::read::StoredRecord, Source)> {
        let mut stored = self.log.stored(record, &OpaqueId::parse(id).ok()?)?;
        let source = Source::taken_from(&mut stored.fields)?;
        Some((stored, source))
    }
}

impl core::fmt::Debug for IndexView {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "IndexView(next {})", self.log.next_position)
    }
}

/// A row of the index as a list sorts it: its order values, its id, and the copy as the fold holds it.
struct Candidate {
    key: Vec<Option<Value>>,
    id: String,
    fields: BTreeMap<Name, Value>,
}

/// A row's place in a list: its order values, each compared downward if asked, then its id upward.
fn ordered(
    order: &[(String, bool)],
    (key, id): (&[Option<Value>], &str),
    (other, other_id): (&[Option<Value>], &str),
) -> Ordering {
    for ((_, down), (mine, theirs)) in order.iter().zip(key.iter().zip(other)) {
        let ordering = mine.cmp(theirs);
        let ordering = if *down { ordering.reverse() } else { ordering };
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
    id.cmp(other_id)
}

/// A cursor: the order values and the id of the last row a page held.
fn cursor_of(key: &[Option<Value>], id: &str) -> Result<Vec<u8>, InputError> {
    let mut out = Vec::new();
    put_list(key, &mut out, |value, out| put_option(value.as_ref(), out, write_value))?;
    put_text(id, &mut out)?;
    Ok(out)
}

fn read_cursor(bytes: &[u8]) -> Result<(Vec<Option<Value>>, String), InputError> {
    let mut reader = Reader::over(bytes);
    let key = reader.many(|reader| reader.optional(read_value))?;
    let id = reader.text()?;
    reader.finished()?;
    Ok((key, id))
}

/// Whether a list may name this field of this record: its id, its stamps, its status, or a field it marks indexed.
fn is_indexed(record: &Record, name: &str) -> Result<(), (&'static str, String)> {
    if says(name, word::ID) || STAMP_NAMES.contains(&name) {
        return Ok(());
    }
    let field = Name::parse(name)
        .ok()
        .and_then(|parsed| record.field(&parsed).cloned())
        .ok_or(("unknown_property", name.to_string()))?;
    if field.index || field.name == record.status {
        return Ok(());
    }
    Err(("undeclared_index", name.to_string()))
}

/// Whether a text search may read this field: a field the list may name that holds text.
fn is_text(record: &Record, name: &str) -> bool {
    Name::parse(name)
        .ok()
        .and_then(|parsed| record.field(&parsed).cloned())
        .is_some_and(|field| matches!(field.ty, Type::Text))
}

impl MoveMachine {
    /// Whether this machine runs its app's index actor.
    pub(super) fn runs_the_index(&self) -> bool {
        self.own_name.as_deref() == Some(INDEX_ACTOR)
    }

    /// An actor's records as they stand, for its app's index: what the end of its log holds of each, at its last
    /// position, with its chain head there. It writes nothing. An actor whose log holds nothing answers no rows.
    pub(super) fn run_rows_ask(&self, txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let Some(actor) = self.own_name.clone().filter(|_| !self.runs_the_index()) else {
            return Ok(vec![Said::Refused.byte()]);
        };
        let log = LogSoFar::read(self.table.app(), txn)?;
        let Some(position) = log.last_position() else {
            return Ok(vec![Said::Refused.byte()]);
        };
        let kernel = kernel_set()?;
        let none = OpaqueId::new(String::new());
        let mut records = Vec::new();
        for record in &self.table.app().records {
            for stored in log.others_of_type(&record.name, &kernel, &none) {
                records.push((stored.record, stored.id, stored.fields));
            }
        }
        let head = head_at(position, txn)?.unwrap_or_default();
        let rows = ActorRows {
            actor,
            position,
            epoch: txn.epoch(),
            head,
            records,
            ends: true,
        };
        let mut out = Vec::new();
        rows.put(&mut out)?;
        Ok(out)
    }

    /// The fold of the index's log as the transaction sees it: what this machine kept, if that is still the log's end,
    /// or else the log folded again from its latest checkpoint.
    fn index_view(&mut self, txn: &mut impl Txn) -> Result<&mut IndexView, MachineError> {
        let kept_is_the_end = match &self.index_view {
            Some(view) => {
                let next = view.log.next_position;
                let last_there = match next.checked_sub(1) {
                    Some(last) => commit_row_at(last, txn)?.is_some(),
                    None => true,
                };
                last_there && commit_row_at(next, txn)?.is_none()
            }
            None => false,
        };
        if !kept_is_the_end {
            let app = self.table.app().clone();
            self.index_view = Some(IndexView::read(&app, txn)?);
        }
        self.index_view
            .as_mut()
            .ok_or_else(|| MachineError(String::from("the index's fold was not kept")))
    }

    /// A feed: what each actor's answer holds that is newer than the index's copy, by that actor's position, and, from a
    /// pass, where each actor's files stood when it was caught up, if that is newer than the index holds, written as one
    /// commit, and nothing if none is. A commit that is due to be a checkpoint holds every copy and every actor's place.
    /// It answers whether it wrote.
    pub(super) fn run_feed(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        // A machine its host has told no name runs no app's actor but on nothing, where what writes goes to the actor.
        if self.own_name.as_deref().is_some_and(|me| me != INDEX_ACTOR) {
            return Err(MachineError(String::from(
                "a feed reached an actor that is not its app's index",
            )));
        }
        let fed = feed_read(request)?;
        let app = self.table.app().clone();
        let now = txn.now();
        let caps = self.caps;
        let view = self.index_view(txn)?;
        let position = view.log.next_position;
        let mut newest: BTreeMap<(Name, OpaqueId), (BTreeMap<Name, Value>, Source)> = BTreeMap::new();
        let mut places: BTreeMap<String, StoredAt> = BTreeMap::new();
        for (listed, rows) in fed {
            // A part of an actor's rows but the last moves no place: the index holds the actor caught up only once
            // every part has come, and a part not taken is asked again with the rest, each copy kept by its own source.
            let listed = listed.filter(|_| rows.as_ref().is_none_or(|rows| rows.ends));
            // An actor asked by a pass is taken up first if no node held it, and its holder's first snapshot of that epoch
            // is newer than what the pass listed, with no commit in it but what the answer holds; so its place is that
            // snapshot, if newer, and the next pass does not take it for an actor that moved.
            let listed = listed.map(|(actor, at)| {
                let answered = rows
                    .as_ref()
                    .map(|rows| StoredAt::of(rows.epoch, STORE_FIRST_TXID.value().0));
                (actor, answered.map_or(at, |answered| at.max(answered)))
            });
            if let Some((actor, at)) = listed
                && view.stored_at.get(&actor).is_none_or(|held| *held < at)
                && places.get(&actor).is_none_or(|pending| *pending < at)
            {
                places.insert(actor, at);
            }
            let Some(rows) = rows else {
                continue;
            };
            let source = Source {
                actor: rows.actor,
                position: rows.position,
                head: rows.head,
                moved_at: position,
            };
            for (record, id, fields) in rows.records {
                if app.record(&record).is_none() {
                    continue;
                }
                let key = (record, id);
                let held = view.copies.get(&key.0).and_then(|of_type| of_type.get(&key.1));
                let behind = |copy: Option<&Source>| copy.is_some_and(|copy| copy.position >= source.position);
                if behind(held.map(|(_, held)| held)) || behind(newest.get(&key).map(|(_, pending)| pending)) {
                    continue;
                }
                newest.insert(key, (fields, source.clone()));
            }
        }
        if newest.is_empty() && places.is_empty() {
            return Ok(vec![b'n']);
        }
        let checkpoint = view.checkpoint_due(caps);
        let mut written: BTreeMap<(Name, OpaqueId), WrittenRecord> = BTreeMap::new();
        if checkpoint {
            // Every copy as the index holds it, with what moved it then, and every actor's place, so this commit and those
            // after it fold to what the whole log would.
            for (record, of_type) in &view.copies {
                for (id, (fields, source)) in of_type {
                    written.insert(
                        (record.clone(), id.clone()),
                        copied_out(record, id, fields.clone(), source)?,
                    );
                }
            }
            for (actor, at) in &view.stored_at {
                let entry = stored_at_entry(actor, *at)?;
                written.insert((entry.record.clone(), entry.id.clone()), entry);
            }
        }
        for ((record, id), (fields, source)) in newest {
            let copy = copied_out(&record, &id, fields, &source)?;
            written.insert((record, id), copy);
        }
        for (actor, at) in places {
            let entry = stored_at_entry(&actor, at)?;
            written.insert((entry.record.clone(), entry.id.clone()), entry);
        }
        let named = if checkpoint { Some(position) } else { view.checkpoint };
        if let Some(at) = named {
            let entry = checkpoint_entry(at)?;
            written.insert((entry.record.clone(), entry.id.clone()), entry);
        }
        let commit_time = view.log.commit_time(now);
        let next_due = view.log.next_due();
        let cause = CommitCause::Kernel(KernelCause::Index { at: position });
        let request = kernel_request(Vec::new())?;
        let key = request.commit_key(cause)?;
        let mut stored = Stored::at(key, commit_time, next_due);
        stored.written = written.into_values().collect();
        // Every commit takes out what is left of the index's log before its latest checkpoint, this one's if it is one, in
        // its own transaction, so a crash keeps both or neither: a take-up folds from the latest checkpoint and reads
        // nothing before it, and a log that kept them grew by the whole index at each checkpoint until its database
        // reached the runtime's cap on one actor's, where every feed failed (DST-FINDINGS 255). Every commit, not only a
        // checkpoint, so a log already at that cap is trimmed by its next commit, whatever it is. The commits before the
        // one this follows go first, so the commit has their room; that one goes once a checkpoint has read its head.
        let from = named.unwrap_or(0);
        taken_out_before(from.min(position.saturating_sub(1)), txn)?;
        self.append_own(&request, cause, position, stored, txn)?;
        taken_out_before(from, txn)?;
        let row = commit_row_at(position, txn)?
            .ok_or_else(|| MachineError(String::from("the feed's commit is not there")))?;
        let commit = CommitRecord::from_row(&row)?;
        // The view was the log's end before this commit, so this commit folds onto it, and no fold of the log runs.
        if let Some(view) = self.index_view.as_mut() {
            view.fold_on(&app, &commit, row_bytes(&row))?;
        }
        Ok(vec![b'w'])
    }

    /// Which of the actors a pass listed, each with where its files stand, this index has not caught up with: an actor of
    /// one of the app's record types whose files are newer than where a pass last caught it up, or that no pass has.
    pub(super) fn run_behind(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let mut reader = Reader::over(request);
        if reader.byte()? != Said::Behind.byte() {
            return Err(MachineError(String::from("no list of actors")));
        }
        let listed = reader.many(|reader| {
            let actor = reader.text()?;
            Ok((actor, StoredAt::of(reader.number()?, reader.number()?)))
        })?;
        reader.finished()?;
        let app = self.table.app().clone();
        let view = self.index_view(txn)?;
        let mut out = vec![Said::Behind.byte()];
        let behind: Vec<&String> = listed
            .iter()
            .filter(|(actor, at)| {
                of_a_record_type(&app, actor) && view.stored_at.get(actor).is_none_or(|held| held < at)
            })
            .map(|(actor, _)| actor)
            .collect();
        put_list(behind, &mut out, |actor, out| put_text(actor, out))?;
        Ok(out)
    }

    /// One page of a list, decided on the index's copies for this caller.
    pub(super) fn run_list(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let asked = ListAsked::from_bytes(request)?;
        let app = self.table.app().clone();
        let Some(record) = app.record(&asked.record) else {
            return refused("undeclared_set", asked.record.as_str());
        };
        if let Err((code, named)) = held_to(record, asked.filter.as_ref(), &asked.order) {
            return refused(code, &named);
        }
        let after = match asked.after.as_deref().map(read_cursor) {
            Some(Ok(after)) => Some(after),
            Some(Err(_)) => return refused("invalid_cursor", "$skiptoken"),
            None => None,
        };
        let now_ms = txn.now();
        let view = self.index_view(txn)?;
        let index_at = view.log.last_position();
        let now = view.log.commit_time(now_ms);
        let mut candidates = candidates_of(view, record, &asked.order, asked.filter.as_ref());
        candidates.sort_by(|one, other| ordered(&asked.order, (&one.key, &one.id), (&other.key, &other.id)));
        let at = ReadAt {
            cause: Cause::Request,
            now: &now,
        };
        let mut rows = Vec::new();
        let mut next = None;
        let mut count = 0_u64;
        let top = usize::try_from(asked.top.min(PAGE_ROWS.value().0)).unwrap_or(usize::MAX);
        // Where no read statement of this type has a condition, what the authorizer lets this caller read of one record it
        // lets through of every one, so a row the page does not hold is counted on what the first decision let through,
        // and no other is asked of the authorizer (S-READ-04's total within the walk).
        let uniform = reads_are_uniform(record, &app);
        let mut let_through: Option<Option<BTreeSet<Name>>> = None;
        for candidate in candidates {
            let past_cursor = after.as_ref().is_none_or(|(key, id)| {
                ordered(&asked.order, (&candidate.key, &candidate.id), (key, id)) == Ordering::Greater
            });
            if !past_cursor && !asked.count {
                continue;
            }
            let only_counted = !past_cursor || rows.len() >= top;
            if only_counted
                && uniform
                && let Some(readable) = &let_through
            {
                let counts = readable.as_ref().is_some_and(|readable| {
                    let mut fields = candidate.fields.clone();
                    fields.retain(|name, _| readable.contains(name));
                    asked
                        .filter
                        .as_ref()
                        .is_none_or(|filter| filter.holds(&candidate.id, &fields))
                });
                if counts {
                    count = count.saturating_add(1);
                }
                continue;
            }
            let stored = self
                .index_view
                .as_ref()
                .and_then(|view| view.stored(&record.name, &candidate.id));
            let row = stored.and_then(|(stored, source)| self.authorized_read(stored, &source, &asked.principal, at));
            if uniform && let_through.is_none() {
                let_through = Some(row.as_ref().map(|row| row.fields.keys().cloned().collect()));
            }
            let Some(row) = row else {
                continue;
            };
            if asked
                .filter
                .as_ref()
                .is_some_and(|filter| !filter.holds(&row.id, &row.fields))
            {
                continue;
            }
            count = count.saturating_add(1);
            if !past_cursor {
                continue;
            }
            if rows.len() < top {
                if rows.len().saturating_add(1) == top {
                    next = Some(cursor_of(&candidate.key, &candidate.id)?);
                }
                rows.push(row);
            } else if !asked.count {
                break;
            }
        }
        // A page that came out short has nothing after it.
        if rows.len() < top {
            next = None;
        }
        Ok(ListReply::Page {
            rows,
            next,
            count: asked.count.then_some(count),
            index_at,
        }
        .to_bytes()?)
    }

    /// The records of one type that changed after a position of the index's log, each as it stands now, for this
    /// caller: what a wait or a stream delivers, decided at delivery (S-READ-06). Each copy names the position of the
    /// index's log that last moved it, so this walks the copies moved after that position, in the order they moved, and
    /// reads no commit of the log.
    pub(super) fn run_events(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let asked = EventsAsked::from_bytes(request)?;
        let app = self.table.app().clone();
        let Some(record) = app.record(&asked.record) else {
            return refused("undeclared_set", asked.record.as_str());
        };
        if let Err((code, named)) = held_to(record, asked.filter.as_ref(), &[]) {
            return refused(code, &named);
        }
        let now_ms = txn.now();
        let view = self.index_view(txn)?;
        let last = view.log.last_position();
        let Some(after) = asked.after else {
            return Ok(ListReply::Page {
                rows: Vec::new(),
                next: None,
                count: None,
                index_at: last,
            }
            .to_bytes()?);
        };
        let most = usize::try_from(PAGE_ROWS.value().0).unwrap_or(usize::MAX);
        let mut changed = Vec::new();
        let mut read_to = last.unwrap_or(after).max(after);
        'positions: for (at, moved_then) in view.moved.range(after.saturating_add(1)..) {
            for (of, id) in moved_then {
                if *of != asked.record {
                    continue;
                }
                // A page holds whole positions: once it is full, it ends before the next position's copies.
                if changed.len() >= most && changed.last().is_some_and(|(last_at, _)| last_at != at) {
                    read_to = at.saturating_sub(1);
                    break 'positions;
                }
                changed.push((*at, id.as_str().to_string()));
            }
        }
        let now = view.log.commit_time(now_ms);
        let at = ReadAt {
            cause: Cause::Request,
            now: &now,
        };
        let found: Vec<_> = changed
            .iter()
            .filter_map(|(_, id)| view.stored(&asked.record, id))
            .collect();
        let top = usize::try_from(asked.top.min(PAGE_ROWS.value().0)).unwrap_or(usize::MAX);
        let mut rows = Vec::new();
        for (stored, source) in found {
            let Some(row) = self.authorized_read(stored, &source, &asked.principal, at) else {
                continue;
            };
            if asked
                .filter
                .as_ref()
                .is_none_or(|filter| filter.holds(&row.id, &row.fields))
                && rows.len() < top
            {
                rows.push(row);
            }
        }
        Ok(ListReply::Page {
            rows,
            next: None,
            count: None,
            index_at: Some(read_to),
        }
        .to_bytes()?)
    }

    /// A copy handed to the authorizer for this caller: the row it reads, or none if it may read nothing of it.
    fn authorized_read(
        &self,
        stored: crate::read::StoredRecord,
        source: &Source,
        caller: &Principal,
        at: ReadAt<'_>,
    ) -> Option<ListedRow> {
        let id = stored.id.as_str().to_string();
        match AuthorizedRead::mint(stored, caller, at, self.authorizer.as_ref()) {
            Minted::Read(read) => Some(ListedRow {
                actor: source.actor.clone(),
                id,
                position: source.position,
                head: source.head.clone(),
                fields: read.fields().clone(),
            }),
            Minted::Refused | Minted::Undecided { .. } => None,
        }
    }
}

fn refused(code: &str, named: &str) -> Result<Vec<u8>, MachineError> {
    Ok(ListReply::Refused {
        code: code.to_string(),
        named: named.to_string(),
    }
    .to_bytes()?)
}

/// What a list may ask of this record: each field it filters or orders on is one it may name, and a text search is of a
/// text field.
fn held_to(record: &Record, filter: Option<&Filter>, order: &[(String, bool)]) -> Result<(), (&'static str, String)> {
    let mut fields = Vec::new();
    if let Some(filter) = filter {
        filter.fields(&mut fields);
        let mut searched = Vec::new();
        searches(filter, &mut searched);
        if let Some(field) = searched.into_iter().find(|field| !is_text(record, field)) {
            return Err(("not_a_text_field", field.to_string()));
        }
    }
    fields.extend(order.iter().map(|(field, _)| field.as_str()));
    fields.into_iter().try_for_each(|field| is_indexed(record, field))
}

fn searches<'a>(filter: &'a Filter, into: &mut Vec<&'a str>) {
    match filter {
        Filter::Every(all) | Filter::Either(all) => all.iter().for_each(|one| searches(one, into)),
        Filter::Not(one) => searches(one, into),
        Filter::Search { fields, .. } => into.extend(fields.iter().map(String::as_str)),
        Filter::Compare { .. } | Filter::Within { .. } => {}
    }
}

/// Every copy of this record type the index holds that its filter may match, as the fold holds it, with the values a
/// list orders it by. The filter is tried on the copy's own fields first, which hold all the authorizer could let through, so
/// what the authorizer lets through can only match less.
fn candidates_of(
    view: &IndexView,
    record: &Record,
    order: &[(String, bool)],
    filter: Option<&Filter>,
) -> Vec<Candidate> {
    let mut found = Vec::new();
    let Some(of_type) = view.copies.get(&record.name) else {
        return found;
    };
    for (id, (fields, _)) in of_type {
        let id = id.as_str();
        if filter.is_some_and(|filter| !filter.holds(id, fields)) {
            continue;
        }
        let key = order.iter().map(|(field, _)| field_value(id, fields, field)).collect();
        found.push(Candidate {
            key,
            id: id.to_string(),
            fields: fields.clone(),
        });
    }
    found
}

/// A copy and its source as an index's commit holds it.
fn copied_out(
    record: &Name,
    id: &OpaqueId,
    mut fields: BTreeMap<Name, Value>,
    source: &Source,
) -> Result<WrittenRecord, MachineError> {
    fields.insert(Source::field()?, source.as_value()?);
    copy_of(record, id, fields)
}

/// A commit row's length, as the bytes a checkpoint is due by.
fn row_bytes(row: &[u8]) -> u64 {
    u64::try_from(row.len()).unwrap_or(u64::MAX)
}

/// Every commit of this actor's log before this position, and every checkpoint before it, taken out, one row at a time
/// from the first, so no more than one row is read at once however long the log has grown: what a commit that is a
/// checkpoint does before its own row goes in, so the rows it takes out give it their room in a database at its cap. With
/// nothing before the position, as at most commits, it costs one ask of the store for each prefix's first row, never a
/// scan. It takes out a record actor's log and checkpoint rows, and an app's index, whose checkpoints are its commits.
pub(super) fn taken_out_before(position: u64, txn: &mut impl Txn) -> Result<(), MachineError> {
    for (prefix, end) in [
        (LOG_PREFIX, log_key(position)),
        (CHECKPOINT_PREFIX, checkpoint_key(position)),
    ] {
        loop {
            let first = txn.list(prefix, b"", 1)?.into_iter().next();
            let Some((key, _)) = first.filter(|(key, _)| *key < end) else {
                break;
            };
            txn.delete(&key)?;
        }
    }
    Ok(())
}

/// What a feed holds: each actor's answer, read as its rows or a part of them if it is either, and, from a pass, that
/// actor and where its files stood when it was listed.
type Fed = Vec<(Option<(String, StoredAt)>, Option<ActorRows>)>;

fn feed_read(request: &[u8]) -> Result<Fed, MachineError> {
    let mut reader = Reader::over(request);
    let from_a_pass = match Said::of(reader.byte()?) {
        Some(Said::Feed) => false,
        Some(Said::PassFeed) => true,
        _ => return Err(MachineError(String::from("no feed"))),
    };
    let fed = reader.many(|reader| {
        let listed = if from_a_pass {
            let actor = reader.text()?;
            Some((actor, StoredAt::of(reader.number()?, reader.number()?)))
        } else {
            None
        };
        let answer = reader.bytes()?;
        let rows = if is_rows(&answer) {
            Some(ActorRows::read(&answer)?)
        } else {
            None
        };
        Ok((listed, rows))
    })?;
    reader.finished()?;
    Ok(fed)
}

/// Whether an actor's name, as encoded by actor_name (`<Set>-<id>`), names one of the app's record
/// types, so its index keeps copies of what it holds; the app's control, registry and index actors are named otherwise.
fn of_a_record_type(app: &temper_ir::kinds::App, actor: &str) -> bool {
    actor
        .split_once('-')
        .and_then(|(set, _)| Name::parse(set).ok())
        .is_some_and(|set| app.record(&set).is_some())
}

/// Whether no read statement of this record type has a condition, so the authorizer's answer on one of its records is its
/// answer on every one, for the same caller at the same time.
fn reads_are_uniform(record: &Record, app: &temper_ir::kinds::App) -> bool {
    app.policy.statements.iter().all(|statement| match &statement.what {
        What::Reads { record: of, .. } => of.0 != record.name || statement.condition.is_none(),
        What::Moves { .. } | What::ReadsOfApp(_) | What::ChangesOfApp(_) => true,
    })
}

/// Whether this run is its app's index actor's, by the name the runtime holds it under.
#[must_use]
pub fn is_index_actor(running: Option<&RunningScope>) -> bool {
    matches!(running, Some(RunningScope::Actor(actor)) if says(actor.scope().actor().as_str(), INDEX_ACTOR))
}
