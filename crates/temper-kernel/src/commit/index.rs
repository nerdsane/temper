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
//! copy read as a read of its record would show it under the bundle the index serves (`IndexView::as_read`: each field
//! it never held at its start, and a copy sent under an earlier version as this version's converter maps it) and
//! handed to the read authorizer for the caller, so a row holds what a single read of that record at that position would,
//! and a filter is held to what the authorizer let through (S-READ-01, S-READ-02, S-LOG-03). Nothing here loads a record's
//! actor.
//!
//! What it does not do yet, said in `docs/NOT-WIRED.md`: the index has one part, however many records it holds.

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Ordering;
use core::mem::size_of;
use core::ops::Bound;

use temper_ir::hash::sha256;
use temper_ir::kinds::App;
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::principal::{Cause, Principal};
use temper_ir::kinds::record::{KERNEL_COMMIT_ACTION, Record, STAMP_NAMES, Stamp};
use temper_ir::limits::{
    CHECKPOINT_ROOM, Caps, DepthLeft, INDEX_HYDRATE_ACTORS, INDEX_INLINE_VALUE_BYTES, INDEX_SCAN_ROWS, PAGE_ROWS,
    RECURSION, ROWS_PART, SCALAR_INDEX_TEXT_BYTES, STORE_FIRST_TXID,
};
use temper_ir::values::{Int, Name, OpaqueId, Text, Time, Type, Value};
use temper_step::ActorRecords;

use super::{
    CommitCause, CommitRecord, KernelCause, MoveMachine, Stored, WrittenRecord, commit_time_after, converter_of,
    kernel_request, kernel_set, under_this_bundle_fields,
};
use crate::chain::{head_at, head_before};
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

/// The bare name of a per-record-type index actor (`index-<Record>`).
#[must_use]
pub fn index_actor(record: &Name) -> String {
    format!("{INDEX_ACTOR}-{}", record.as_str())
}

/// The record type name carried by a per-record-type index actor (`index-<Record>`), or `None` for any other bare
/// actor name (including the single-actor `"index"`, record actors such as `"index_item-1"`, and hyphenated ids).
#[must_use]
pub fn index_record(actor: &str) -> Option<&str> {
    let rest = actor.strip_prefix(INDEX_ACTOR)?.strip_prefix('-')?;
    Name::parse(rest).ok()?;
    Some(rest)
}

/// Whether `actor` (a bare actor name under its app's prefix) names either the app-wide index (`"index"`) or a
/// per-record-type index (`"index-<Record>"`).
#[must_use]
pub fn is_index_actor_name(actor: &str) -> bool {
    says(actor, INDEX_ACTOR) || index_record(actor).is_some()
}

/// Whether `app` can safely address per-record-type index actors (`index-<Record>`): true unless the app itself
/// declares a record type literally named `"index"`, whose `<Set>-<id>` actors would share the `"index-"` prefix.
#[must_use]
pub fn app_supports_per_record_indexes(app: &App) -> bool {
    Name::parse(INDEX_ACTOR)
        .ok()
        .is_none_or(|reserved| app.record(&reserved).is_none())
}

/// The field a copy in the index keeps its source under: the actor, its position and its chain head there. It is the
/// kernel's commit action's name, which no app may declare.
const FED_FROM: &str = KERNEL_COMMIT_ACTION;

/// What a message to or from an index actor is, by its first byte: each ask, feed and answer has its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Said {
    RowsAsk,
    Rows,
    /// A part of an actor's rows past what one feed carries, every part but the last ([`RowsAnswer::kept`]).
    RowsPart,
    Feed,
    PassFeed,
    Behind,
    List,
    /// A list request that also names its caller's `$select` fields so the index knows whether out-of-line fields
    /// will be hydrated (`ListAsked::to_bytes_with_select`).
    ListSelected,
    Events,
    Listed,
    /// A list page where at least one row carries permitted out-of-line field names (`ListedRow::omitted`).
    ListedOmitted,
    NotReached,
    Refused,
    PolicyRefused,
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
            Self::ListSelected => b'M',
            Self::Events => b'E',
            Self::Listed => b'P',
            Self::ListedOmitted => b'O',
            Self::NotReached => b'W',
            Self::Refused => b'X',
            Self::PolicyRefused => b'D',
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
            b'M' => Some(Self::ListSelected),
            b'E' => Some(Self::Events),
            b'P' => Some(Self::Listed),
            b'O' => Some(Self::ListedOmitted),
            b'W' => Some(Self::NotReached),
            b'X' => Some(Self::Refused),
            b'D' => Some(Self::PolicyRefused),
            _ => None,
        }
    }
}

/// The kernel's own words for what an index's log holds, the facts' kinds and their fields: no app declares anything on
/// an index's log, and its copies are under the kernel's own record.
pub(crate) mod word {
    pub(crate) const PLACE: &str = "index_place";
    pub(crate) const REACHED: &str = "index_reached";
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
    pub(crate) const BUNDLE: &str = "bundle";
    pub(crate) const PARTIAL: &str = "partial";
    pub(crate) const OMITTED: &str = "omitted";
    pub(crate) const PREFIX: &str = "prefix";
    pub(crate) const DIGEST: &str = "digest";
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

/// A rows ask kept to what its feed needs: the records of `only` when it names a type, and of those only the ones whose
/// last commit is after `since` when it names a position. An index takes rows since a position only when it already
/// reflects their actor at that position (`MoveMachine::run_feed`), so a commit costs its feeds what it wrote, not the
/// whole actor: on 11 December one write to a 35 MB actor had five per-type indexes each ask
/// for all of it, about 640 ms apiece, and the read behind them waited 4-10 s.
pub fn rows_ask_of(only: Option<&Name>, since: Option<u64>) -> Result<Vec<u8>, InputError> {
    let mut out = vec![Said::RowsAsk.byte()];
    put_optional(only, &mut out, write)?;
    put_position(since, &mut out);
    Ok(out)
}

/// What a rows ask keeps its answer to: a record type, and a position after which its records were last written. The
/// bare ask keeps nothing out.
fn rows_asked(request: &[u8]) -> Result<(Option<Name>, Option<u64>), InputError> {
    let mut reader = Reader::over(request);
    if reader.byte()? != Said::RowsAsk.byte() {
        return Err(malformed("a rows ask"));
    }
    if reader.finished().is_ok() {
        return Ok((None, None));
    }
    let only = reader.optional(Reader::name)?;
    let since = read_position(&mut reader)?;
    reader.finished()?;
    Ok((only, since))
}

/// The position an actor's answer to a rows ask reflects, if it is rows that end the actor's answer: what its feed's
/// index reflects of that actor once the feed gets through.
#[must_use]
pub fn rows_reached(answer: &[u8]) -> Option<u64> {
    let (&first, header) = answer.split_first()?;
    if Said::of(first) != Some(Said::Rows) {
        return None;
    }
    reached_in(header)
}

/// The position a header of rows names, read from its start: its actor, position, epoch and head.
fn reached_in(header: &[u8]) -> Option<u64> {
    let mut reader = Reader::over(header);
    reader.text().ok()?;
    let position = reader.number().ok()?;
    reader.number().ok()?;
    // An actor with no commit answers no head, and has reached no position: its first commit's is 0.
    (!reader.bytes().ok()?.is_empty()).then_some(position)
}

/// Whether this is a request to an index actor or of an actor's rows for one: each only reads, but a feed.
#[must_use]
pub fn only_reads(body: &[u8]) -> Option<bool> {
    match body.first().copied().and_then(Said::of) {
        Some(Said::RowsAsk | Said::List | Said::ListSelected | Said::Events | Said::Behind) => Some(true),
        Some(Said::Feed | Said::PassFeed) => Some(false),
        Some(
            Said::Rows
            | Said::RowsPart
            | Said::Listed
            | Said::ListedOmitted
            | Said::NotReached
            | Said::Refused
            | Said::PolicyRefused,
        )
        | None => None,
    }
}

/// The feed of a batch: each actor's answer to [`rows_ask`], as it came or in its parts ([`RowsAnswer::kept`]), in one
/// request of the index actor. An answer that is no actor's rows is left out, so a failed or refused ask feeds nothing.
/// It is [`feed_from`] over answers as they came.
#[must_use]
pub fn feed_of(answers: &[Vec<u8>]) -> Option<Vec<u8>> {
    let answers: Vec<FeedAnswer<'_>> = answers.iter().map(|answer| FeedAnswer::AsItCame(answer)).collect();
    feed_from(&answers)
}

/// How many answers a feed of these takes, and how many bytes the feed is: its first byte, its count, and each answer
/// it takes framed by its length. Only an actor's rows are taken ([`feed_of`]).
fn feed_size<'a, 'b: 'a>(answers: impl IntoIterator<Item = &'a FeedAnswer<'b>>) -> (usize, usize) {
    answers
        .into_iter()
        .filter(|answer| answer.is_rows())
        .fold((0, FEED_HEAD), |(taken, bytes), answer| {
            let framed = COUNT_BYTES.saturating_add(answer.encoded_len());
            (taken.saturating_add(1), bytes.saturating_add(framed))
        })
}

/// How many bytes the feed of these answers is ([`feed_from`]), found without writing it; None when it takes none.
#[must_use]
pub fn feed_len<'a, 'b: 'a>(answers: impl IntoIterator<Item = &'a FeedAnswer<'b>>) -> Option<usize> {
    let (taken, bytes) = feed_size(answers);
    (taken > 0).then_some(bytes)
}

/// The feed of these answers, the same bytes [`feed_of`] gives for them as they came, written once into as many bytes
/// as it is ([`feed_len`]), so a batch holds its rows as the actors answered them and builds each feed only to send it.
#[must_use]
pub fn feed_from<'a, 'b: 'a>(answers: impl IntoIterator<Item = &'a FeedAnswer<'b>> + Clone) -> Option<Vec<u8>> {
    let (taken, bytes) = feed_size(answers.clone());
    if taken == 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes);
    out.push(Said::Feed.byte());
    put_count(taken, &mut out);
    for answer in answers.into_iter().filter(|answer| answer.is_rows()) {
        put_count(answer.encoded_len(), &mut out);
        answer.put(&mut out);
    }
    Some(out)
}

/// How many bytes a feed's first byte and its count of answers are.
const FEED_HEAD: usize = COUNT_BYTES.saturating_add(1);

/// How many bytes a count is, or a length that frames bytes: always a `u64`'s eight (`put_count`, `put_bytes`).
const COUNT_BYTES: usize = size_of::<u64>();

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
            Some(OwnEntry::Reached(..)) => {}
            None => {
                if let Some((record, id, _)) = copied(written) {
                    entries.push((record.as_str().to_string(), id.as_str().to_string()));
                }
            }
        }
    }
    (entries, named)
}

/// What an index says to a feed: what it did with it (`done`), or, if it refused any actor's rows since a position it
/// does not reflect that actor at, those actors, in the form of an answer to [`behind_ask`], so the node asks each for
/// its whole rows ([`refused_of`]).
fn fed_reply(done: u8, refused: &[String]) -> Result<Vec<u8>, MachineError> {
    if refused.is_empty() {
        return Ok(vec![done]);
    }
    let mut out = vec![Said::Behind.byte()];
    put_list(refused, &mut out, |actor, out| put_text(actor, out))?;
    Ok(out)
}

/// The actors whose rows since a position an index refused, by its answer to a feed ([`fed_reply`]): none for an answer
/// that took every one.
#[must_use]
pub fn refused_of(reply: &[u8]) -> Vec<String> {
    behind_of(reply).unwrap_or_default()
}

/// Whether this answer to [`rows_ask`] is an actor's rows, or a part of them.
fn is_rows(answer: &[u8]) -> bool {
    matches!(
        answer.first().copied().and_then(Said::of),
        Some(Said::Rows | Said::RowsPart)
    )
}

/// An actor's answer to [`rows_ask`] as ranges of its own bytes, read once and then kept to a record type and split into
/// parts that borrow those ranges, never by writing its records again ([`Self::parts`]). Rows have one form, which
/// reading them checks, so what a part writes is what writing them again would give.
pub struct RowsAnswer<'a> {
    /// Whether it ends the actor's rows: its whole rows, or the last of their parts.
    ends: bool,
    /// Its actor, position, epoch, head and since when, as they came.
    header: &'a [u8],
    /// Each record's type, and the record's whole form: its type, id, fields and bundle.
    records: Vec<(Name, &'a [u8])>,
}

impl<'a> RowsAnswer<'a> {
    /// The ranges of an actor's rows, or None for an answer that is not rows in their one form.
    #[must_use]
    pub fn read(answer: &'a [u8]) -> Option<Self> {
        let mut reader = Reader::over(answer);
        let ends = match Said::of(reader.byte().ok()?) {
            Some(Said::Rows) => true,
            Some(Said::RowsPart) => false,
            _ => return None,
        };
        let from = reader.at();
        reader.text().ok()?;
        reader.number().ok()?;
        reader.number().ok()?;
        reader.bytes().ok()?;
        read_position(&mut reader).ok()?;
        let header = answer.get(from..reader.at())?;
        let records = reader
            .many(|reader| {
                let from = reader.at();
                let record = reader.name()?;
                reader.id()?;
                let Value::Record(_) = read_value(reader)? else {
                    return Err(malformed("a row's fields"));
                };
                reader.text()?;
                let form = answer.get(from..reader.at()).ok_or_else(|| malformed("a row"))?;
                Ok((record, form))
            })
            .ok()?;
        reader.finished().ok()?;
        Some(Self { ends, header, records })
    }

    /// This answer kept to the records of `only` (all of them when None), in the parts a feed carries, each borrowing
    /// this answer's bytes until its feed writes it. An answer that ends the actor's rows and is past `ROWS_PART` under
    /// `caps` is split into parts within it: each the same actor at the same position, epoch and head with a run of its
    /// records in their order, every part but the last a part of rows, so the index moves the actor's place only on the
    /// last (`MoveMachine::run_feed`). An answer that is a part already stays whole, as does one of whose records alone
    /// with the header is past a part, which no split can carry.
    #[must_use]
    pub fn parts(&self, only: Option<&Name>, caps: Caps) -> Vec<RowsPart<'a>> {
        let records: Vec<&'a [u8]> = self
            .records
            .iter()
            .filter(|(record, _)| only.is_none_or(|only| record == only))
            .map(|(_, form)| *form)
            .collect();
        let budget = usize::try_from(ROWS_PART.under(caps).value().0).unwrap_or(usize::MAX);
        let header_bytes = part_head(self.header);
        let whole = records
            .iter()
            .map(|form| form.len())
            .fold(header_bytes, usize::saturating_add);
        let part = |ends, records| RowsPart {
            ends,
            header: self.header,
            records,
        };
        if !self.ends || whole <= budget {
            return vec![part(self.ends, records)];
        }
        let mut runs = Vec::new();
        let (mut from, mut held) = (0, header_bytes);
        for (at, form) in records.iter().enumerate() {
            if at > from && held.saturating_add(form.len()) > budget {
                runs.push(from..at);
                (from, held) = (at, header_bytes);
            }
            held = held.saturating_add(form.len());
            if held > budget {
                return vec![part(true, records)];
            }
        }
        runs.push(from..records.len());
        let last = runs.len().saturating_sub(1);
        runs.into_iter()
            .enumerate()
            .map(|(at, run)| part(at == last, records.get(run).unwrap_or_default().to_vec()))
            .collect()
    }

    /// This answer's parts ([`Self::parts`]), each written out.
    #[must_use]
    pub fn kept(&self, only: Option<&Name>, caps: Caps) -> Vec<Vec<u8>> {
        self.parts(only, caps).iter().map(RowsPart::to_bytes).collect()
    }
}

/// How many bytes a part of rows holds besides its records: its first byte, the header, and its count of records.
fn part_head(header: &[u8]) -> usize {
    header.len().saturating_add(1).saturating_add(COUNT_BYTES)
}

/// Some of an actor's rows under its answer's header, as one feed carries them ([`RowsAnswer::parts`]): the actor's
/// whole rows, or one part of them. It borrows the answer's own bytes, so a batch holds an actor's rows once, as the
/// actor answered them, however many feeds and indexes it feeds them to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowsPart<'a> {
    /// Whether it ends the actor's rows: its whole rows, or the last of their parts.
    ends: bool,
    /// Its actor, position, epoch, head and since when, as they came.
    header: &'a [u8],
    /// The whole form of each record it holds, in their order.
    records: Vec<&'a [u8]>,
}

impl RowsPart<'_> {
    /// How many bytes it is written as ([`Self::put`]), found without writing it.
    #[must_use]
    pub fn encoded_len(&self) -> usize {
        self.records
            .iter()
            .map(|form| form.len())
            .fold(part_head(self.header), usize::saturating_add)
    }

    /// Appends it: rows that end the actor's or a part of them, its header, its count of records and each record.
    pub fn put(&self, out: &mut Vec<u8>) {
        out.push(if self.ends { Said::Rows } else { Said::RowsPart }.byte());
        out.extend_from_slice(self.header);
        put_count(self.records.len(), out);
        self.records.iter().for_each(|form| out.extend_from_slice(form));
    }

    /// It written out, in as many bytes as it is.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.encoded_len());
        self.put(&mut out);
        out
    }

    /// The position it reflects, if it ends the actor's rows: what [`rows_reached`] reads of it written out.
    #[must_use]
    pub fn reached(&self) -> Option<u64> {
        self.ends.then(|| reached_in(self.header)).flatten()
    }
}

/// An actor's answer to [`rows_ask`] as a feed carries it, borrowed from the answer as it came: some of its rows
/// ([`RowsAnswer::parts`]), or the answer as it came when it is not rows in their one form, such as an actor's word that
/// its log holds nothing. A feed takes it, or leaves it out, by what it would be written as ([`feed_of`],
/// [`pass_feed_of`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FeedAnswer<'a> {
    Rows(RowsPart<'a>),
    AsItCame(&'a [u8]),
}

impl FeedAnswer<'_> {
    /// How many bytes it is written as, found without writing it.
    #[must_use]
    pub fn encoded_len(&self) -> usize {
        match self {
            Self::Rows(part) => part.encoded_len(),
            Self::AsItCame(answer) => answer.len(),
        }
    }

    /// Appends it.
    fn put(&self, out: &mut Vec<u8>) {
        match self {
            Self::Rows(part) => part.put(out),
            Self::AsItCame(answer) => out.extend_from_slice(answer),
        }
    }

    /// Whether it is an actor's rows or a part of them, by its first byte as it is written.
    fn is_rows(&self) -> bool {
        match self {
            Self::Rows(_) => true,
            Self::AsItCame(answer) => is_rows(answer),
        }
    }

    /// Whether it is an actor's word that its log holds nothing.
    fn is_refused(&self) -> bool {
        matches!(self, Self::AsItCame(answer) if *answer == [Said::Refused.byte()])
    }

    /// The position it reflects, if it is rows that end the actor's answer ([`rows_reached`]).
    #[must_use]
    pub fn reached(&self) -> Option<u64> {
        match self {
            Self::Rows(part) => part.reached(),
            Self::AsItCame(answer) => rows_reached(answer),
        }
    }
}

/// A pass's feed: each actor it asked, where its files stood when it was listed, and its answer to [`rows_ask`] as it
/// came or in its parts ([`RowsAnswer::kept`]), in one request of the index actor. An answer that is neither an actor's
/// rows nor its word that its log holds nothing is left out; an ask that failed is asked again by the pass, on the
/// feed's rule (`temper_host::node_task`). It is [`pass_feed_from`] over answers as they came.
#[must_use]
pub fn pass_feed_of(answers: &[(String, StoredAt, Vec<u8>)]) -> Option<Vec<u8>> {
    let answers: Vec<(&str, StoredAt, FeedAnswer<'_>)> = answers
        .iter()
        .map(|(actor, at, answer)| (actor.as_str(), *at, FeedAnswer::AsItCame(answer)))
        .collect();
    pass_feed_from(answers.iter().map(|(actor, at, answer)| (*actor, *at, answer)))
}

/// How many answers a pass's feed of these takes, and how many bytes the feed is: its first byte, its count, and for
/// each answer it takes its actor framed by its length, where its files stood, and the answer framed by its length.
/// Only an actor's rows, or its word that its log holds nothing, are taken ([`pass_feed_of`]).
fn pass_feed_size<'a, 'b: 'a>(
    answers: impl IntoIterator<Item = (&'a str, StoredAt, &'a FeedAnswer<'b>)>,
) -> (usize, usize) {
    answers
        .into_iter()
        .filter(|(_, _, answer)| answer.is_rows() || answer.is_refused())
        .fold((0, FEED_HEAD), |(taken, bytes), (actor, _, answer)| {
            let framed = [
                COUNT_BYTES,
                actor.len(),
                COUNT_BYTES,
                COUNT_BYTES,
                COUNT_BYTES,
                answer.encoded_len(),
            ]
            .into_iter()
            .fold(0, usize::saturating_add);
            (taken.saturating_add(1), bytes.saturating_add(framed))
        })
}

/// How many bytes a pass's feed of these answers is ([`pass_feed_from`]), found without writing it; None when it takes
/// none.
#[must_use]
pub fn pass_feed_len<'a, 'b: 'a>(
    answers: impl IntoIterator<Item = (&'a str, StoredAt, &'a FeedAnswer<'b>)>,
) -> Option<usize> {
    let (taken, bytes) = pass_feed_size(answers);
    (taken > 0).then_some(bytes)
}

/// A pass's feed of these answers, each with its actor and where its files stood: the same bytes [`pass_feed_of`]
/// gives for them as they came, written once into as many bytes as it is ([`pass_feed_len`]), so a pass's batch holds
/// its rows as the actors answered them and builds each feed only to send it.
#[must_use]
pub fn pass_feed_from<'a, 'b: 'a>(
    answers: impl IntoIterator<Item = (&'a str, StoredAt, &'a FeedAnswer<'b>)> + Clone,
) -> Option<Vec<u8>> {
    let (taken, bytes) = pass_feed_size(answers.clone());
    if taken == 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes);
    out.push(Said::PassFeed.byte());
    put_count(taken, &mut out);
    let taken = answers
        .into_iter()
        .filter(|(_, _, answer)| answer.is_rows() || answer.is_refused());
    for (actor, at, answer) in taken {
        put_count(actor.len(), &mut out);
        out.extend_from_slice(actor.as_bytes());
        write_u64(at.epoch, &mut out);
        write_u64(at.txid, &mut out);
        put_count(answer.encoded_len(), &mut out);
        answer.put(&mut out);
    }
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
    /// The position after which these are every record its actor last wrote, when they are only those
    /// ([`rows_ask_of`]); none when they are all its records. An index takes them only if it reflects the actor there.
    since: Option<u64>,
    /// Whether this ends the actor's answer: its whole rows, or the last of their parts ([`RowsAnswer::kept`]). Only an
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
    /// Minimum positions this list waits for the index to reflect, each naming a bare actor id (or [`INDEX_ACTOR`])
    /// and the least log position it must have reached (S-LOG-03). Empty when `x-temper-min-position` was not sent.
    pub least: Vec<(String, u64)>,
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
    /// Permitted fields stored out-of-line in the record's own actor (S-READ-04) that `temper-api` must hydrate
    /// when requested by the caller. Empty when every permitted field is held inline in `fields`.
    pub omitted: Vec<Name>,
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
    /// At least one minimum position in `ListAsked::least` has not been reached by the index yet (S-LOG-03);
    /// `actor` is the bare actor name (or [`INDEX_ACTOR`]) that is still behind.
    NotReached { actor: String },
    /// What the list may not ask, typed, with the name it refused.
    Refused { code: String, named: String },
    /// The policy does not let this caller act here (S-AUTH-02, S-POLICY-11), decided before any IR or index read.
    PolicyRefused,
}

/*@ } @*/

impl ListedRow {
    /// Whether this row carries at least one out-of-line field that the caller's `$select` requests (or any
    /// out-of-line field when `select` is empty, or when `fields` is empty because policy/converter evolution forced
    /// full record-actor hydration).
    #[must_use]
    pub fn needs_hydration(&self, select: &[String]) -> bool {
        if self.omitted.is_empty() {
            return false;
        }
        if select.is_empty() || self.fields.is_empty() {
            return true;
        }
        self.omitted
            .iter()
            .any(|field| select.iter().any(|wanted| wanted == field.as_str()))
    }

    /// Only the inline fields the caller's `$select` names, once the row's filter has matched on all of them and
    /// whether it needs hydration is decided: the authorizer keeps only those (`temper-api`'s `row_form`), so each other one
    /// was encoded here, read back, sent and decoded at the authorizer to be dropped. A page of short fields carried the
    /// type's whole inline records: 402 ms at the index and 136 ms at the authorizer for 112 KB of answer.
    fn keep_selected(&mut self, select: &[String]) {
        if !select.is_empty() {
            self.fields
                .retain(|name, _| select.iter().any(|wanted| wanted == name.as_str()));
        }
    }
}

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
                // Rolling-upgrade safe: emit the original `Said::Listed` tag byte-for-byte whenever every row has no
                // out-of-line fields, and `Said::ListedOmitted` only when at least one row names omitted fields.
                let has_omitted = rows.iter().any(|row| !row.omitted.is_empty());
                out.push(if has_omitted {
                    Said::ListedOmitted.byte()
                } else {
                    Said::Listed.byte()
                });
                put_list(rows, out, |row, out| {
                    put_text(&row.actor, out)?;
                    put_text(&row.id, out)?;
                    write_u64(row.position, out);
                    put_bytes(&row.head, out)?;
                    write_value(&Value::Record(row.fields.clone().into()), out)?;
                    if has_omitted {
                        put_list(&row.omitted, out, |name, out| put_text(name.as_str(), out))?;
                    }
                    Ok::<(), InputError>(())
                })?;
                put_optional(next.as_deref(), out, put_bytes)?;
                put_position(*count, out);
                put_position(*index_at, out);
            }
            Self::NotReached { actor } => {
                out.push(Said::NotReached.byte());
                put_text(actor, out)?;
            }
            Self::Refused { code, named } => {
                out.push(Said::Refused.byte());
                put_text(code, out)?;
                put_text(named, out)?;
            }
            Self::PolicyRefused => {
                out.push(Said::PolicyRefused.byte());
            }
        }
        Ok(())
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, InputError> {
        let mut reader = Reader::over(bytes);
        let reply = match Said::of(reader.byte()?) {
            Some(tag @ (Said::Listed | Said::ListedOmitted)) => {
                let has_omitted = tag == Said::ListedOmitted;
                let rows = reader.many(|reader| {
                    let actor = reader.text()?;
                    let id = reader.text()?;
                    let position = reader.number()?;
                    let head = reader.bytes()?;
                    let Value::Record(fields) = read_value(reader)? else {
                        return Err(malformed("a listed row's fields"));
                    };
                    let omitted = if has_omitted {
                        reader.many(|reader| Name::parse(&reader.text()?))?
                    } else {
                        Vec::new()
                    };
                    Ok(ListedRow {
                        actor,
                        id,
                        position,
                        head,
                        fields: fields.into_entries().into_iter().collect(),
                        omitted,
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
            Some(Said::NotReached) => Self::NotReached { actor: reader.text()? },
            Some(Said::Refused) => Self::Refused {
                code: reader.text()?,
                named: reader.text()?,
            },
            Some(Said::PolicyRefused) => Self::PolicyRefused,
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

    /// Whether withholding one or more fields at the read authorizer can only turn a match into a non-match (never turn a
    /// pre-authorization non-match into a post-authorization match). Filters containing `not(...)`, `eq null`, or `in (null, ...)` are
    /// non-monotone because a withheld field becomes absent post-authorization and then matches `eq null` / `not(...)`; they
    /// must never prune candidates on pre-authorization `stored` fields (S-READ-02).
    fn is_monotone_under_withholding(&self) -> bool {
        match self {
            Self::Every(all) | Self::Either(all) => all.iter().all(Self::is_monotone_under_withholding),
            Self::Not(_) => false,
            Self::Compare {
                compared: Compared::Eq,
                literal: Literal::Null,
                ..
            } => false,
            Self::Compare { .. } => true,
            Self::Within { among, .. } => !among.iter().any(|literal| matches!(literal, Literal::Null)),
            Self::Search { .. } => true,
        }
    }

    /// Whether a row with these fields and this id meets this filter (public entry point for re-checking a row
    /// hydrated from its record actor).
    #[must_use]
    pub fn matches(&self, record: &Record, id: &str, fields: &BTreeMap<Name, Value>) -> bool {
        self.holds(record, id, fields)
    }

    /// Whether evaluating this filter on a row carrying these permitted out-of-line fields may require actor
    /// hydration (`contains`, long `startswith`, or ordered text range comparisons on an omitted field). Exact
    /// `eq`, `ne`, and `in` filters are already resolved by the index's stored prefix + SHA-256 digest.
    #[must_use]
    pub fn needs_hydration_for(&self, omitted: &[Name]) -> bool {
        if omitted.is_empty() {
            return false;
        }
        match self {
            Self::Every(all) | Self::Either(all) => all.iter().any(|one| one.needs_hydration_for(omitted)),
            Self::Not(one) => one.needs_hydration_for(omitted),
            Self::Compare {
                field,
                compared,
                literal,
            } => {
                matches!(compared, Compared::Gt | Compared::Ge | Compared::Lt | Compared::Le)
                    && matches!(literal, Literal::Text(_))
                    && omitted.iter().any(|om| om.as_str() == field.as_str())
            }
            Self::Within { .. } => false,
            Self::Search { fields, .. } => fields
                .iter()
                .any(|field| omitted.iter().any(|om| om.as_str() == field.as_str())),
        }
    }

    /// Whether a row with these fields and this id meets it. A field the row doesn't hold (or an `Opt[T]` holding
    /// `None`) meets no comparison but `eq null`, so a field the authorizer withheld never matches as anything.
    fn holds(&self, record: &Record, id: &str, fields: &BTreeMap<Name, Value>) -> bool {
        self.match_with_omitted(record, id, fields, &[]) == FilterMatch::Yes
    }

    /// Evaluates this filter against inline `fields` and permitted out-of-line field stubs `omitted`.
    fn match_with_omitted(
        &self,
        record: &Record,
        id: &str,
        fields: &BTreeMap<Name, Value>,
        omitted: &[OmittedField],
    ) -> FilterMatch {
        match self {
            Self::Every(all) => {
                let mut uncertain = false;
                for one in all {
                    match one.match_with_omitted(record, id, fields, omitted) {
                        FilterMatch::No => return FilterMatch::No,
                        FilterMatch::NeedsHydration => uncertain = true,
                        FilterMatch::Yes => {}
                    }
                }
                if uncertain {
                    FilterMatch::NeedsHydration
                } else {
                    FilterMatch::Yes
                }
            }
            Self::Either(all) => {
                let mut uncertain = false;
                for one in all {
                    match one.match_with_omitted(record, id, fields, omitted) {
                        FilterMatch::Yes => return FilterMatch::Yes,
                        FilterMatch::NeedsHydration => uncertain = true,
                        FilterMatch::No => {}
                    }
                }
                if uncertain {
                    FilterMatch::NeedsHydration
                } else {
                    FilterMatch::No
                }
            }
            Self::Not(one) => match one.match_with_omitted(record, id, fields, omitted) {
                FilterMatch::Yes => FilterMatch::No,
                FilterMatch::No => FilterMatch::Yes,
                FilterMatch::NeedsHydration => FilterMatch::NeedsHydration,
            },
            Self::Compare {
                field,
                compared,
                literal,
            } => {
                if let Some(om) = omitted.iter().find(|om| om.name.as_str() == field.as_str()) {
                    return match (om.text.as_ref(), literal) {
                        (_, Literal::Null) => FilterMatch::of(*compared == Compared::Ne),
                        (Some(om_text), Literal::Text(other)) => match compared {
                            Compared::Eq => FilterMatch::of(om_text.equals(other)),
                            Compared::Ne => FilterMatch::of(!om_text.equals(other)),
                            Compared::Gt | Compared::Ge | Compared::Lt | Compared::Le => {
                                if other.as_str() == om_text.prefix.as_str() {
                                    FilterMatch::of(compared.holds(Ordering::Greater))
                                } else if other.starts_with(om_text.prefix.as_str()) {
                                    FilterMatch::NeedsHydration
                                } else {
                                    FilterMatch::of(compared.holds(om_text.prefix.as_str().cmp(other.as_str())))
                                }
                            }
                        },
                        (None, Literal::Text(_) | Literal::Number(_) | Literal::Yes(_)) => FilterMatch::NeedsHydration,
                        (Some(_), Literal::Number(_) | Literal::Yes(_)) => FilterMatch::No,
                    };
                }
                FilterMatch::of(match (effective_value(record, id, fields, field), literal) {
                    (None, Literal::Null) => *compared == Compared::Eq,
                    (Some(_), Literal::Null) => *compared == Compared::Ne,
                    (None, _) => false,
                    (Some(value), literal) => {
                        compare_effective(value, literal).is_some_and(|ordering| compared.holds(ordering))
                    }
                })
            }
            Self::Within { field, among } => {
                if let Some(om) = omitted.iter().find(|om| om.name.as_str() == field.as_str()) {
                    return match om.text.as_ref() {
                        Some(om_text) => FilterMatch::of(
                            among
                                .iter()
                                .any(|literal| matches!(literal, Literal::Text(other) if om_text.equals(other))),
                        ),
                        None => {
                            if among.iter().any(|literal| !matches!(literal, Literal::Null)) {
                                FilterMatch::NeedsHydration
                            } else {
                                FilterMatch::No
                            }
                        }
                    };
                }
                let eff = effective_value(record, id, fields, field);
                FilterMatch::of(among.iter().any(|literal| match literal {
                    Literal::Null => eff.is_none(),
                    other @ (Literal::Text(_) | Literal::Number(_) | Literal::Yes(_)) => {
                        eff.is_some_and(|value| compare_effective(value, other) == Some(Ordering::Equal))
                    }
                }))
            }
            Self::Search {
                fields: searched,
                text,
                how,
            } => {
                let mut uncertain = false;
                for field in searched {
                    if let Some(om) = omitted.iter().find(|om| om.name.as_str() == field.as_str()) {
                        let Some(om_text) = om.text.as_ref() else {
                            uncertain = true;
                            continue;
                        };
                        match how {
                            Searched::StartsWith => {
                                let folded_prefix = om_text.prefix.to_lowercase();
                                let folded_needle = text.to_lowercase();
                                if folded_needle.len() < folded_prefix.len() {
                                    if folded_prefix.starts_with(folded_needle.as_str()) {
                                        return FilterMatch::Yes;
                                    }
                                } else if folded_needle.starts_with(folded_prefix.as_str())
                                    || om_text.prefix.ends_with('Σ')
                                {
                                    uncertain = true;
                                }
                            }
                            Searched::Contains => {
                                if Text::new(&om_text.prefix).holds_folded(text) {
                                    return FilterMatch::Yes;
                                }
                                uncertain = true;
                            }
                        }
                        continue;
                    }
                    let matched = match effective_value(record, id, fields, field) {
                        Some(Effective::Value(value)) => {
                            let Value::Text(held) = value else {
                                continue;
                            };
                            match how {
                                Searched::Contains => held.holds_folded(text),
                                Searched::StartsWith => held.starts_folded(text),
                            }
                        }
                        Some(Effective::Id(id_str)) => {
                            let held = Text::new(id_str);
                            match how {
                                Searched::Contains => held.holds_folded(text),
                                Searched::StartsWith => held.starts_folded(text),
                            }
                        }
                        None => false,
                    };
                    if matched {
                        return FilterMatch::Yes;
                    }
                }
                if uncertain {
                    FilterMatch::NeedsHydration
                } else {
                    FilterMatch::No
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FilterMatch {
    No,
    Yes,
    NeedsHydration,
}

impl FilterMatch {
    const fn of(matched: bool) -> Self {
        if matched { Self::Yes } else { Self::No }
    }
}

#[derive(Clone, Copy)]
enum Effective<'a> {
    Id(&'a str),
    Value(&'a Value),
}

/// Effective value of `name` on a row without cloning: `None` if absent or `Opt::None` on an `Opt[T]` field;
/// `Some(Effective::Value(inner))` when present (unwrapping `Opt::Some(inner)` only when the declared field type is
/// `Opt[T]`), or `Some(Effective::Id(id))` for the record id.
fn effective_value<'a>(
    record: &Record,
    id: &'a str,
    fields: &'a BTreeMap<Name, Value>,
    name: &str,
) -> Option<Effective<'a>> {
    if says(name, word::ID) {
        return Some(Effective::Id(id));
    }
    let held = held(fields.iter(), name)?;
    if !matches!(held, Value::Sum { .. }) {
        return Some(Effective::Value(held));
    }
    let declared = record.fields.iter().find(|field| field.name.as_str() == name);
    match declared.and_then(|field| field.ty.unwrap_optional_value(held)) {
        Some(None) => None,
        Some(Some(inner)) => Some(Effective::Value(inner)),
        None => Some(Effective::Value(held)),
    }
}

fn compare_effective(value: Effective<'_>, literal: &Literal) -> Option<Ordering> {
    match value {
        Effective::Id(id) => match literal {
            Literal::Text(other) => Some(id.cmp(other.as_str())),
            Literal::Number(_) | Literal::Yes(_) | Literal::Null => None,
        },
        Effective::Value(val) => compare(val, literal),
    }
}

/// The value a row holds under a name a list may say: its id, or one of its fields, its stamps among them.
fn field_value(id: &str, fields: &BTreeMap<Name, Value>, name: &str) -> Option<Value> {
    if says(name, word::ID) {
        return Some(Value::Text(Text::new(id)));
    }
    held(fields.iter(), name).cloned()
}

/// The value a row orders by under `name`, using the stored UTF-8 prefix when `name` is an out-of-line `Text` or
/// `Opt[Text]` field so `$orderby` never treats a TOASTed text field as missing.
fn order_field_value(
    record: &Record,
    id: &str,
    fields: &BTreeMap<Name, Value>,
    source: &Source,
    name: &str,
) -> Option<Value> {
    if let Some(om) = source.omitted.iter().find(|om| om.name.as_str() == name) {
        let text = om.text.as_ref()?;
        let val = Value::Text(Text::new(&text.prefix));
        if let Some(some_variant) = Name::parse(name)
            .ok()
            .and_then(|parsed| record.field(&parsed))
            .and_then(|field| field.ty.optional_some_variant())
        {
            return Some(Value::Sum {
                variant: some_variant,
                payload: Some(Box::new(val)),
            });
        }
        return Some(val);
    }
    field_value(id, fields, name)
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
            Some(number.cmp(&Int::from_i128(*other)))
        }
        (Value::Time(time), Literal::Number(other)) => Some(time.0.cmp(&Int::from_i128(*other))),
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

    /// Encodes this list request together with the caller's `$select` field names so the index knows whether any
    /// out-of-line fields will need actor hydration. Emits the original `Said::List` wire format byte-for-byte
    /// when `select` is empty.
    pub fn to_bytes_with_select(&self, select: &[String]) -> Result<Vec<u8>, InputError> {
        if select.is_empty() {
            return self.to_bytes();
        }
        let mut out = vec![Said::ListSelected.byte()];
        self.put_base(&mut out)?;
        put_count(self.least.len(), &mut out);
        for (actor, position) in &self.least {
            put_text(actor, &mut out)?;
            write_u64(*position, &mut out);
        }
        put_list(select, &mut out, |field, out| put_text(field, out))?;
        Ok(out)
    }

    fn put_base(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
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

    fn put(&self, out: &mut Vec<u8>) -> Result<(), InputError> {
        self.put_base(out)?;
        // Rolling-upgrade safe (S-EVOLVE-04): an empty `least` encodes identically to before, while a non-empty
        // `least` appends trailing entries that an older node refuses via `reader.finished()?` instead of serving stale.
        if !self.least.is_empty() {
            put_count(self.least.len(), out);
            for (actor, position) in &self.least {
                put_text(actor, out)?;
                write_u64(*position, out);
            }
        }
        Ok(())
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, InputError> {
        Self::from_bytes_with_select(bytes).map(|(asked, _)| asked)
    }

    /// Decodes either a plain `Said::List` request (`select = []`) or a `Said::ListSelected` request carrying
    /// the caller's `$select` field names.
    pub fn from_bytes_with_select(bytes: &[u8]) -> Result<(Self, Vec<String>), InputError> {
        let mut reader = Reader::over(bytes);
        let with_select = match Said::of(reader.byte()?) {
            Some(Said::List) => false,
            Some(Said::ListSelected) => true,
            _ => return Err(malformed("a list's request")),
        };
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
        let (least, select) = if with_select {
            let least = reader.many(|reader| {
                let actor = reader.text()?;
                let position = reader.number()?;
                Ok((actor, position))
            })?;
            let select = reader.many(Reader::text)?;
            (least, select)
        } else {
            let least = if reader.at_end() {
                Vec::new()
            } else {
                let parsed = reader.many(|reader| {
                    let actor = reader.text()?;
                    let position = reader.number()?;
                    Ok((actor, position))
                })?;
                if parsed.is_empty() {
                    return Err(malformed("a list's minimum positions"));
                }
                parsed
            };
            (least, Vec::new())
        };
        reader.finished()?;
        Ok((
            Self {
                principal,
                record,
                filter,
                order,
                top,
                after,
                count,
                least,
            },
            select,
        ))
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
        put_position(self.since, out);
        put_list(&self.records, out, put_copied)?;
        Ok(())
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
        let since = read_position(&mut reader)?;
        let records = reader.many(|reader| {
            let record = reader.name()?;
            let id = reader.id()?;
            let Value::Record(fields) = read_value(reader)? else {
                return Err(malformed("a row's fields"));
            };
            let bundle = reader.text()?;
            Ok((record, id, fields.into_entries().into_iter().collect(), bundle))
        })?;
        reader.finished()?;
        Ok(Self {
            actor,
            position,
            epoch,
            head,
            records,
            since,
            ends,
        })
    }
}

/// One record as an actor's rows hold it: its type, its id, its fields, and the hash's text of the bundle its last
/// commit wrote it under, which the index reads it by (`IndexView::as_read`).
type Copied = (Name, OpaqueId, BTreeMap<Name, Value>, String);

/// One record of an actor's rows, as they hold it.
fn put_copied((record, id, fields, bundle): &Copied, out: &mut Vec<u8>) -> Result<(), InputError> {
    write(record, out)?;
    write(id, out)?;
    write_value(&Value::Record(fields.clone().into()), out)?;
    put_text(bundle, out)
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

/// Prefix + SHA-256 digest stub kept in [`Source::omitted`] for an out-of-line `Text` (or `Opt[Text]`) field so
/// `eq`/`ne`, `in`, `startswith`, `$orderby`, and prefix-bounded filters stay exact without storing full text.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OmittedText {
    prefix: String,
    sha256: Vec<u8>,
}

impl OmittedText {
    fn equals(&self, candidate: &str) -> bool {
        candidate.len() > self.prefix.len()
            && candidate.starts_with(self.prefix.as_str())
            && sha256(candidate.as_bytes()).0.as_slice() == self.sha256.as_slice()
    }
}

/// Metadata for one field stored out-of-line in the record's own actor instead of inline in the index copy.
#[derive(Clone, Debug, PartialEq, Eq)]
struct OmittedField {
    name: Name,
    text: Option<OmittedText>,
}

/// Where a copy in the index came from: its actor, the position there, that actor's chain head at it, the position of
/// the index's own log that last moved it, which a page of changes after a position reads, and the hash's text of the
/// bundle the record's last commit wrote it under, which a read of the copy converts it from (`IndexView::as_read`).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Source {
    actor: String,
    position: u64,
    head: Vec<u8>,
    moved_at: u64,
    bundle: String,
    /// Whether the feed that wrote this copy ended its actor's rows (whole answer or final part of [`RowsAnswer::kept`]).
    /// Only written into the stored record when `false` (`word::PARTIAL`), so normal unsplit feeds keep their exact
    /// stored form and older commits read as complete (`true`).
    ends: bool,
    /// Non-policy-condition, non-converter fields whose encoded byte size exceeded `INDEX_INLINE_VALUE_BYTES` and
    /// were stripped from the stored index copy to stay out-of-line in the record's own actor. Only written into the
    /// stored record when non-empty (`word::OMITTED`), so inline copies keep their exact stored form.
    omitted: Vec<OmittedField>,
}

impl Source {
    fn field() -> Result<Name, InputError> {
        Name::parse(FED_FROM)
    }

    fn omits(&self, name: &Name) -> bool {
        self.omitted.iter().any(|om| om.name == *name)
    }

    fn permitted_omitted(&self, allowed: &[Name]) -> Vec<OmittedField> {
        if self.omitted.is_empty() || allowed.is_empty() {
            return Vec::new();
        }
        self.omitted
            .iter()
            .filter(|om| allowed.contains(&om.name))
            .cloned()
            .collect()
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
        fields.insert(Name::parse(word::BUNDLE)?, Value::Text(Text::new(&self.bundle)));
        if !self.ends {
            fields.insert(Name::parse(word::PARTIAL)?, Value::Bool(true));
        }
        if !self.omitted.is_empty() {
            let mut list = Vec::with_capacity(self.omitted.len());
            for om in &self.omitted {
                let mut entry = BTreeMap::new();
                entry.insert(Name::parse(word::OF)?, Value::Text(Text::new(om.name.as_str())));
                if let Some(text) = &om.text {
                    entry.insert(Name::parse(word::PREFIX)?, Value::Text(Text::new(&text.prefix)));
                    entry.insert(
                        Name::parse(word::DIGEST)?,
                        Value::Text(Text::new(&crate::keys::hex_of(&text.sha256))),
                    );
                }
                list.push(Value::Record(entry.into()));
            }
            fields.insert(Name::parse(word::OMITTED)?, Value::List(list));
        }
        Ok(Value::Record(fields.into()))
    }

    /// What a copy's fields say of its source, which comes out of them, so the authorizer and the caller see the record's own.
    /// A copy written before the index kept the position that moved it reads as moved at the start of the index's log,
    /// and one written before it kept the bundle its record was written under reads as written under the bundle of the
    /// index's commit that wrote it, `written_under`: its record's actor sent it at or before that commit, and every
    /// commit of that copy's since names its own.
    fn taken_from(fields: &mut BTreeMap<Name, Value>, written_under: &str) -> Option<Self> {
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
        let bundle = match part(word::BUNDLE) {
            Some(Value::Text(bundle)) => bundle.as_str(),
            _ => written_under,
        };
        let ends = !matches!(part(word::PARTIAL), Some(Value::Bool(true)));
        let mut omitted = Vec::new();
        if let Some(Value::List(items)) = part(word::OMITTED) {
            for item in items {
                let Value::Record(entry) = item else {
                    return None;
                };
                let entry_part = |name: &str| held(entry.iter(), name);
                let Some(Value::Text(field_name)) = entry_part(word::OF) else {
                    return None;
                };
                let name = Name::parse(field_name.as_str()).ok()?;
                let text = match (entry_part(word::PREFIX), entry_part(word::DIGEST)) {
                    (Some(Value::Text(prefix)), Some(Value::Text(digest))) => Some(OmittedText {
                        prefix: prefix.as_str().to_string(),
                        sha256: crate::keys::bytes_of_hex(digest.as_str())?,
                    }),
                    (None, None) => None,
                    _ => return None,
                };
                omitted.push(OmittedField { name, text });
            }
        }
        Some(Self {
            actor: actor.as_str().to_string(),
            position: u64::try_from(position.small()?).ok()?,
            head: crate::keys::bytes_of_hex(head.as_str())?,
            moved_at,
            bundle: bundle.to_string(),
            ends,
            omitted,
        })
    }
}

/// Collects every `(record, field)` referenced by an IR expression so fields read by Cedar policy conditions or
/// converters are always kept inline in index copies.
fn expr_record_fields(expr: &Expr, out: &mut BTreeSet<(Name, Name)>) {
    match expr {
        Expr::Literal(_)
        | Expr::Bound(_)
        | Expr::This
        | Expr::OwnId
        | Expr::Sender
        | Expr::Table(_)
        | Expr::NextTable(_)
        | Expr::Input(_)
        | Expr::Context(_)
        | Expr::CausedBy(_)
        | Expr::CallerIs(_)
        | Expr::AgentKindIs(_) => {}
        Expr::Field { of, record, field } => {
            out.insert((record.clone(), field.clone()));
            expr_record_fields(of, out);
        }
        Expr::Stamp { of, .. }
        | Expr::Unary(_, of)
        | Expr::Digest(of)
        | Expr::Calendar { of, .. }
        | Expr::CronNext { after: of, .. } => expr_record_fields(of, out),
        Expr::Binary(_, left, right) => {
            expr_record_fields(left, out);
            expr_record_fields(right, out);
        }
        Expr::Many(_, items) | Expr::Format { values: items, .. } => {
            for item in items {
                expr_record_fields(item, out);
            }
        }
        Expr::If {
            condition,
            then,
            otherwise,
        } => {
            expr_record_fields(condition, out);
            expr_record_fields(then, out);
            expr_record_fields(otherwise, out);
        }
        Expr::MakeRecord(entries) => {
            for value in entries.values() {
                expr_record_fields(value, out);
            }
        }
        Expr::With { of, value, .. } => {
            expr_record_fields(of, out);
            expr_record_fields(value, out);
        }
        Expr::MakeMap(pairs) => {
            for (key, value) in pairs {
                expr_record_fields(key, out);
                expr_record_fields(value, out);
            }
        }
        Expr::Put { map, key, value } => {
            expr_record_fields(map, out);
            expr_record_fields(key, out);
            expr_record_fields(value, out);
        }
        Expr::Variant { payload, .. } => {
            if let Some(payload) = payload {
                expr_record_fields(payload, out);
            }
        }
        Expr::Match { on, arms } => {
            expr_record_fields(on, out);
            for arm in arms {
                expr_record_fields(&arm.body, out);
            }
        }
        Expr::Bind { over, body, .. } => {
            expr_record_fields(over, out);
            expr_record_fields(body, out);
        }
        Expr::Fold { over, start, body, .. } => {
            expr_record_fields(over, out);
            expr_record_fields(start, out);
            expr_record_fields(body, out);
        }
    }
}

/// Every `(record, field)` read by any Cedar policy condition or converter in `app`: never stripped out-of-line so
/// policy decisions and schema conversions evaluate locally without loading record actors.
fn inline_pinned_fields(app: &App) -> BTreeSet<(Name, Name)> {
    let mut pinned = BTreeSet::new();
    for statement in &app.policy.statements {
        if let Some(condition) = &statement.condition {
            expr_record_fields(condition, &mut pinned);
        }
    }
    for converter in &app.converters {
        for expr in converter.fields.values() {
            expr_record_fields(expr, &mut pinned);
        }
    }
    pinned
}

fn utf8_prefix(text: &str, within: usize) -> &str {
    if text.len() <= within {
        return text;
    }
    let mut end = within;
    while end > 0 && !text.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    &text[..end]
}

fn text_value_of<'a>(record: Option<&Record>, name: &Name, value: &'a Value) -> Option<&'a str> {
    match value {
        Value::Text(text) => Some(text.as_str()),
        Value::Sum { .. } => {
            let declared = record.and_then(|record| record.field(name))?;
            if let Some(Some(Value::Text(text))) = declared.ty.unwrap_optional_value(value) {
                Some(text.as_str())
            } else {
                None
            }
        }
        Value::Bool(_)
        | Value::Int(_)
        | Value::Time(_)
        | Value::Milliseconds(_)
        | Value::Blob(_)
        | Value::Bytes(_)
        | Value::Record(_)
        | Value::List(_)
        | Value::Set(_)
        | Value::Map(_)
        | Value::Id { .. }
        | Value::ForeignId { .. }
        | Value::User(_)
        | Value::Principal(_) => None,
    }
}

/// Whether a field value is eligible for out-of-line TOAST stripping. Indexable scalars (`Bool`, `Int`, `Time`,
/// `Milliseconds`, `Id`, `ForeignId`, `User`, `Principal`, `Blob`, and payload-free `Sum` enums) always stay inline so
/// exact/range filters and `$orderby` remain indexed even under `Caps::Small`; only `Text`, `Bytes`, compound
/// containers, and `Sum` variants carrying a TOAST-eligible payload (such as `Opt[Text]`) may move out-of-line.
fn is_toast_eligible(value: &Value) -> bool {
    match value {
        Value::Text(_) | Value::Bytes(_) | Value::List(_) | Value::Set(_) | Value::Map(_) | Value::Record(_) => true,
        Value::Sum {
            payload: Some(inner), ..
        } => is_toast_eligible(inner),
        Value::Bool(_)
        | Value::Int(_)
        | Value::Time(_)
        | Value::Milliseconds(_)
        | Value::Blob(_)
        | Value::Id { .. }
        | Value::ForeignId { .. }
        | Value::User(_)
        | Value::Principal(_)
        | Value::Sum { payload: None, .. } => false,
    }
}

/// Strips non-pinned TOAST-eligible fields whose canonical encoded size exceeds `INDEX_INLINE_VALUE_BYTES` under
/// `caps`, returning their out-of-line metadata stubs (including UTF-8 prefix + SHA-256 digest for `Text` /
/// `Opt[Text]`).
fn toast_strip_fields(
    app: &App,
    record: &Name,
    bundle: &str,
    fields: &mut BTreeMap<Name, Value>,
    pinned: &BTreeSet<(Name, Name)>,
    caps: Caps,
) -> Result<Vec<OmittedField>, MachineError> {
    if !app.converters.is_empty() && converter_of(app, record, bundle).is_some() {
        return Ok(Vec::new());
    }
    let inline_bytes = usize::try_from(INDEX_INLINE_VALUE_BYTES.under(caps).value().0).unwrap_or(usize::MAX);
    let prefix_bytes = scalar_text_cap().min(inline_bytes >> 1);
    let declared = app.record(record);
    let mut omitted = Vec::new();
    let mut encoded = Vec::new();
    for (name, value) in fields.iter() {
        if pinned.contains(&(record.clone(), name.clone())) || !is_toast_eligible(value) {
            continue;
        }
        encoded.clear();
        write_value(value, &mut encoded)?;
        if encoded.len() <= inline_bytes {
            continue;
        }
        let text = text_value_of(declared, name, value).map(|raw| OmittedText {
            prefix: utf8_prefix(raw, prefix_bytes).to_string(),
            sha256: sha256(raw.as_bytes()).0.to_vec(),
        });
        omitted.push(OmittedField {
            name: name.clone(),
            text,
        });
    }
    for om in &omitted {
        fields.remove(&om.name);
    }
    Ok(omitted)
}

fn merge_omitted(existing: &mut Vec<OmittedField>, added: Vec<OmittedField>) {
    if added.is_empty() {
        return;
    }
    for om in added {
        if let Some(slot) = existing.iter_mut().find(|held| held.name == om.name) {
            *slot = om;
        } else {
            existing.push(om);
        }
    }
    existing.sort_by(|a, b| a.name.cmp(&b.name));
}

fn approx_value_bytes(value: &Value) -> u64 {
    let tag = 1_u64;
    let word = u64::try_from(size_of::<u64>()).unwrap_or(u64::MAX);
    let frame = tag.saturating_add(word);
    match value {
        Value::Bool(_) => tag.saturating_add(1),
        Value::Int(number) => frame
            .saturating_add(tag)
            .saturating_add(u64::try_from(number.magnitude().len()).unwrap_or(u64::MAX)),
        Value::Time(_) | Value::Milliseconds(_) => frame,
        Value::Text(text) => u64::try_from(text.as_bytes().len())
            .unwrap_or(u64::MAX)
            .saturating_add(frame),
        Value::Bytes(bytes) => u64::try_from(bytes.len()).unwrap_or(u64::MAX).saturating_add(frame),
        Value::Id { id, .. } | Value::ForeignId { id, .. } | Value::User(id) => u64::try_from(id.as_str().len())
            .unwrap_or(u64::MAX)
            .saturating_add(frame),
        Value::Blob(blob) => u64::try_from(blob.hash.len())
            .unwrap_or(u64::MAX)
            .saturating_add(frame)
            .saturating_add(word),
        Value::Principal(principal) => u64::try_from(principal.id().as_str().len())
            .unwrap_or(u64::MAX)
            .saturating_add(frame)
            .saturating_add(word),
        Value::List(items) => items
            .iter()
            .fold(frame, |acc, item| acc.saturating_add(approx_value_bytes(item))),
        Value::Set(items) => items
            .iter()
            .fold(frame, |acc, item| acc.saturating_add(approx_value_bytes(item))),
        Value::Map(entries) => entries.iter().fold(frame, |acc, (k, v)| {
            acc.saturating_add(approx_value_bytes(k))
                .saturating_add(approx_value_bytes(v))
        }),
        Value::Record(entries) => entries.iter().fold(frame, |acc, (k, v)| {
            acc.saturating_add(frame)
                .saturating_add(u64::try_from(k.as_str().len()).unwrap_or(u64::MAX))
                .saturating_add(approx_value_bytes(v))
        }),
        Value::Sum { variant, payload } => u64::try_from(variant.as_str().len())
            .unwrap_or(u64::MAX)
            .saturating_add(frame)
            .saturating_add(tag)
            .saturating_add(payload.as_deref().map_or(0, approx_value_bytes)),
    }
}

fn approx_copy_bytes_after_toast(
    app: &App,
    record: &Name,
    id: &OpaqueId,
    fields: &BTreeMap<Name, Value>,
    source: &Source,
    pinned: &BTreeSet<(Name, Name)>,
    inline_bytes: u64,
) -> (u64, bool) {
    let stub = SCALAR_INDEX_TEXT_BYTES.value().0;
    let frame = 1_u64.saturating_add(u64::try_from(size_of::<u64>()).unwrap_or(u64::MAX));
    let has_converter = !app.converters.is_empty() && converter_of(app, record, &source.bundle).is_some();
    let inline_usize = usize::try_from(inline_bytes).unwrap_or(usize::MAX);
    let mut total = u64::try_from(record.as_str().len())
        .unwrap_or(u64::MAX)
        .saturating_add(u64::try_from(id.as_str().len()).unwrap_or(u64::MAX))
        .saturating_add(u64::try_from(source.actor.len()).unwrap_or(u64::MAX))
        .saturating_add(u64::try_from(source.bundle.len()).unwrap_or(u64::MAX))
        .saturating_add(u64::try_from(source.head.len()).unwrap_or(u64::MAX))
        .saturating_add(stub);
    let mut has_strippable = false;
    let mut encoded = Vec::new();
    for (name, value) in fields {
        let name_len = u64::try_from(name.as_str().len()).unwrap_or(u64::MAX);
        let value_len = approx_value_bytes(value);
        let eligible = !has_converter
            && is_toast_eligible(value)
            && !pinned.contains(&(record.clone(), name.clone()))
            && value_len > inline_bytes;
        let will_strip = if eligible {
            encoded.clear();
            write_value(value, &mut encoded).is_ok() && encoded.len() > inline_usize
        } else {
            false
        };
        let kept = if will_strip {
            has_strippable = true;
            stub
        } else {
            value_len
        };
        total = total
            .saturating_add(frame)
            .saturating_add(name_len)
            .saturating_add(kept);
    }
    for om in &source.omitted {
        total = total
            .saturating_add(frame)
            .saturating_add(u64::try_from(om.name.as_str().len()).unwrap_or(u64::MAX))
            .saturating_add(om.text.as_ref().map_or(0, |text| {
                frame
                    .saturating_add(u64::try_from(text.prefix.len()).unwrap_or(u64::MAX))
                    .saturating_add(u64::try_from(text.sha256.len()).unwrap_or(u64::MAX))
            }));
    }
    (total, has_strippable)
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

/// The fact a per-record index's commit records when a same-root actor is completely observed at `position` with zero
/// matching rows of that record type, so `X-Temper-Min-Position` does not stall on parent-only commits (S-LOG-03).
fn reached_entry(actor: &str, position: u64) -> Result<WrittenRecord, MachineError> {
    Ok(written_fact(&Fact::IndexReached {
        actor: OpaqueId::parse(actor)?,
        position,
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
    Reached(String, u64),
    Checkpoint(u64),
}

/// What a record of an index's commit says, if it is one of the index's own facts, by its kind: a copy, and a record
/// of a log written before the index's places and checkpoints were facts, is none (S-READ-04). So a log in that form
/// reads as copies with no place and no checkpoint: the fold reads it whole, and the next pass asks every actor and
/// writes a checkpoint of the new form.
fn own_entry(written: &WrittenRecord) -> Option<OwnEntry> {
    let number = |name| number_in(&written.fields, name);
    let actor = || written.id.as_str().to_string();
    let place = || Some(StoredAt::of(number(word::EPOCH)?, number(word::TXID)?));
    match written.record.as_str() {
        word::CHECKPOINT => Some(OwnEntry::Checkpoint(number(word::AT)?)),
        word::REACHED => Some(OwnEntry::Reached(actor(), number(word::AT)?)),
        word::PLACE => Some(OwnEntry::StoredAt(actor(), place()?)),
        _ => None,
    }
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

/// Canonical scalar value inside a `Sum` payload (e.g. `Opt::Some(...)`), ordered identically to [`Value`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum BareKey {
    Bool(bool),
    Int(Int),
    Text(Text),
    SumUnit(Name),
    Id(OpaqueId),
}

/// Canonical scalar key for in-memory secondary B-trees on [`IndexView`], ordered identically to [`Value`] so
/// `$filter` range lookups and `$orderby` B-tree walks match `compare()` and `ordered()` with zero full-set scans.
/// `Sum(variant, payload)` compares `variant` then `Option<Box<BareKey>>` (`None < Some`), matching `Value::Sum`
/// while keeping `ScalarKey` compact in B-tree leaf nodes.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ScalarKey {
    Bool(bool),
    Int(Int),
    Text(Text),
    Sum(Name, Option<Box<BareKey>>),
    Id(OpaqueId),
}

enum IndexedValue {
    Key(ScalarKey),
    LongText,
    NotScalar,
}

fn scalar_text_cap() -> usize {
    usize::try_from(SCALAR_INDEX_TEXT_BYTES.value().0).unwrap_or(usize::MAX)
}

fn index_scan_cap() -> usize {
    usize::try_from(INDEX_SCAN_ROWS.value().0).unwrap_or(usize::MAX)
}

fn classify_bare(value: &Value, enforce_text_cap: bool) -> Option<Result<BareKey, ()>> {
    match value {
        Value::Bool(yes) => Some(Ok(BareKey::Bool(*yes))),
        Value::Int(number) | Value::Milliseconds(number) => Some(Ok(BareKey::Int(number.clone()))),
        Value::Time(time) => Some(Ok(BareKey::Int(time.0.clone()))),
        Value::Text(text) => {
            if !enforce_text_cap || text.as_bytes().len() <= scalar_text_cap() {
                Some(Ok(BareKey::Text(text.clone())))
            } else {
                Some(Err(()))
            }
        }
        Value::Sum { variant, payload: None } => Some(Ok(BareKey::SumUnit(variant.clone()))),
        Value::Id { id, .. } | Value::ForeignId { id, .. } | Value::User(id) => Some(Ok(BareKey::Id(id.clone()))),
        Value::Blob(_)
        | Value::Bytes(_)
        | Value::Record(_)
        | Value::List(_)
        | Value::Set(_)
        | Value::Map(_)
        | Value::Principal(_)
        | Value::Sum { payload: Some(_), .. } => None,
    }
}

fn classify_value(value: &Value) -> IndexedValue {
    if let Value::Sum {
        variant,
        payload: Some(inner),
    } = value
    {
        return match classify_bare(inner, true) {
            Some(Ok(bare)) => IndexedValue::Key(ScalarKey::Sum(variant.clone(), Some(Box::new(bare)))),
            Some(Err(())) => IndexedValue::LongText,
            None => IndexedValue::NotScalar,
        };
    }
    match classify_bare(value, true) {
        Some(Ok(BareKey::Bool(yes))) => IndexedValue::Key(ScalarKey::Bool(yes)),
        Some(Ok(BareKey::Int(number))) => IndexedValue::Key(ScalarKey::Int(number)),
        Some(Ok(BareKey::Text(text))) => IndexedValue::Key(ScalarKey::Text(text)),
        Some(Ok(BareKey::SumUnit(variant))) => IndexedValue::Key(ScalarKey::Sum(variant, None)),
        Some(Ok(BareKey::Id(id))) => IndexedValue::Key(ScalarKey::Id(id)),
        Some(Err(())) => IndexedValue::LongText,
        None => IndexedValue::NotScalar,
    }
}

/// Converts any scalar cursor value (including `> SCALAR_INDEX_TEXT_BYTES` text) into a temporary [`ScalarKey`] for
/// O(log N) `BTreeMap::range` seeking without copying string bytes or inserting long keys into `FieldIndex`.
fn classify_search_key(value: &Value) -> Option<ScalarKey> {
    if let Value::Sum {
        variant,
        payload: Some(inner),
    } = value
    {
        return match classify_bare(inner, false) {
            Some(Ok(bare)) => Some(ScalarKey::Sum(variant.clone(), Some(Box::new(bare)))),
            Some(Err(())) | None => None,
        };
    }
    match classify_bare(value, false) {
        Some(Ok(BareKey::Bool(yes))) => Some(ScalarKey::Bool(yes)),
        Some(Ok(BareKey::Int(number))) => Some(ScalarKey::Int(number)),
        Some(Ok(BareKey::Text(text))) => Some(ScalarKey::Text(text)),
        Some(Ok(BareKey::SumUnit(variant))) => Some(ScalarKey::Sum(variant, None)),
        Some(Ok(BareKey::Id(id))) => Some(ScalarKey::Id(id)),
        Some(Err(())) | None => None,
    }
}

/// Ids sharing one [`ScalarKey`] in [`FieldIndex`]: avoids allocating a `BTreeSet` on the heap for unique keys such
/// as `created`/`updated` timestamps or unique ids while preserving ascending `OpaqueId` iteration order.
enum KeyBucket {
    One(OpaqueId),
    Many(BTreeSet<OpaqueId>),
}

enum BucketIter<'a> {
    One(core::option::IntoIter<&'a OpaqueId>),
    Many(alloc::collections::btree_set::Range<'a, OpaqueId>),
}

impl<'a> Iterator for BucketIter<'a> {
    type Item = &'a OpaqueId;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::One(iter) => iter.next(),
            Self::Many(iter) => iter.next(),
        }
    }
}

impl KeyBucket {
    fn len(&self) -> usize {
        match self {
            Self::One(_) => 1,
            Self::Many(ids) => ids.len(),
        }
    }

    fn insert(&mut self, id: OpaqueId) -> bool {
        match self {
            Self::One(existing) => {
                if *existing == id {
                    return false;
                }
                let mut ids = BTreeSet::new();
                ids.insert(existing.clone());
                ids.insert(id);
                *self = Self::Many(ids);
                true
            }
            Self::Many(ids) => ids.insert(id),
        }
    }

    /// Removes `id` and returns `(was_present, is_now_empty)`.
    fn remove(&mut self, id: &OpaqueId) -> (bool, bool) {
        match self {
            Self::One(existing) => {
                if existing == id {
                    (true, true)
                } else {
                    (false, false)
                }
            }
            Self::Many(ids) => {
                let removed = ids.remove(id);
                (removed, ids.is_empty())
            }
        }
    }

    fn iter_after(&self, after: Option<&OpaqueId>) -> BucketIter<'_> {
        match self {
            Self::One(id) => BucketIter::One(after.is_none_or(|cursor| id > cursor).then_some(id).into_iter()),
            Self::Many(ids) => match after {
                Some(cursor) => BucketIter::Many(ids.range((Bound::Excluded(cursor.clone()), Bound::Unbounded))),
                None => BucketIter::Many(ids.range::<OpaqueId, _>(..)),
            },
        }
    }

    fn extend_into(&self, out: &mut BTreeSet<OpaqueId>) {
        match self {
            Self::One(id) => {
                out.insert(id.clone());
            }
            Self::Many(ids) => out.extend(ids.iter().cloned()),
        }
    }
}

/// Secondary scalar B-tree for one `(record_type, field_name)` pair inside [`IndexView`].
/// Grouping ids per distinct `ScalarKey` avoids duplicating keys on low-cardinality fields, avoids heap-allocating
/// `BTreeSet`s on unique keys (`created`, `updated`, unique ids), and preserves ascending `OpaqueId` tie-breaking on
/// both ascending and descending `$orderby` walks.
#[derive(Default)]
struct FieldIndex {
    entries: BTreeMap<ScalarKey, KeyBucket>,
    /// Record ids whose value for this field is a `Text` (or `Opt::Some(Text)`) exceeding `SCALAR_INDEX_TEXT_BYTES`.
    long_text: BTreeSet<OpaqueId>,
    indexed_count: usize,
}

impl FieldIndex {
    fn insert_value(&mut self, value: &Value, id: &OpaqueId) {
        match classify_value(value) {
            IndexedValue::Key(key) => {
                let inserted = match self.entries.get_mut(&key) {
                    Some(bucket) => bucket.insert(id.clone()),
                    None => {
                        self.entries.insert(key, KeyBucket::One(id.clone()));
                        true
                    }
                };
                if inserted {
                    self.indexed_count = self.indexed_count.saturating_add(1);
                }
            }
            IndexedValue::LongText => {
                self.long_text.insert(id.clone());
            }
            IndexedValue::NotScalar => {}
        }
    }

    fn remove_value(&mut self, value: &Value, id: &OpaqueId) {
        match classify_value(value) {
            IndexedValue::Key(key) => {
                let empty = match self.entries.get_mut(&key) {
                    Some(bucket) => {
                        let (removed, empty) = bucket.remove(id);
                        if removed {
                            self.indexed_count = self.indexed_count.saturating_sub(1);
                        }
                        empty
                    }
                    None => false,
                };
                if empty {
                    self.entries.remove(&key);
                }
            }
            IndexedValue::LongText => {
                self.long_text.remove(id);
            }
            IndexedValue::NotScalar => {}
        }
    }

    fn total_tracked(&self) -> usize {
        self.indexed_count.saturating_add(self.long_text.len())
    }
}

/// What the index actor's machine keeps between runs: the fold of its log from its latest checkpoint, as of the position
/// after its last commit, and what a list, a pass and a page of changes read of it.
#[derive(Default)]
pub(crate) struct IndexView {
    /// The position the next commit of the index's log will fill.
    next_position: u64,
    /// The commit time of the index's last folded commit, which keeps later commit times monotonic.
    last_time: Option<Time>,
    /// Each copy's fields and source by its type, then its id, as the fold holds it: what a list sorts, filters and
    /// reads from directly in O(log N) without maintaining a duplicate Vec-backed `ActorRecords` table.
    copies: BTreeMap<Name, BTreeMap<OpaqueId, HeldCopy>>,
    /// Automatic in-memory secondary B-tree indexes per `(record_type, field_name)` (including `created` and
    /// `updated` stamps), maintained incrementally in [`Self::fold_on`].
    by_field: BTreeMap<Name, BTreeMap<Name, FieldIndex>>,
    /// Each copy by `(record_type, source.bundle)` so converter-bearing evolution rollouts only touch unconverted
    /// records via `as_read`.
    by_bundle: BTreeMap<Name, BTreeMap<String, BTreeSet<OpaqueId>>>,
    /// Each copy by the position of the index's log that last moved it: what a page of changes after a position walks.
    moved: BTreeMap<u64, BTreeSet<(Name, OpaqueId)>>,
    /// Each copy by its record's actor: the records a converter of that actor's group reads beside it (`as_read`).
    by_actor: BTreeMap<String, BTreeSet<(Name, OpaqueId)>>,
    /// Where each actor's files stood when a pass last caught it up.
    stored_at: BTreeMap<String, StoredAt>,
    /// Highest log position observed completely for a same-root actor with zero matching rows on a per-record index.
    reached: BTreeMap<String, u64>,
    /// The position of the latest checkpoint, if the log holds one.
    checkpoint: Option<u64>,
    /// That checkpoint's row, in bytes.
    checkpoint_bytes: u64,
    /// What the commits after that checkpoint wrote: their entries, copies and actors' places, and their rows' bytes.
    since_checkpoint: SinceCheckpoint,
}

impl IndexView {
    fn add_bundle(&mut self, record: &Name, bundle: &str, id: &OpaqueId) {
        self.by_bundle
            .entry(record.clone())
            .or_default()
            .entry(bundle.to_string())
            .or_default()
            .insert(id.clone());
    }

    fn remove_bundle(&mut self, record: &Name, bundle: &str, id: &OpaqueId) {
        let Some(of_type) = self.by_bundle.get_mut(record) else {
            return;
        };
        let empty = match of_type.get_mut(bundle) {
            Some(ids) => {
                ids.remove(id);
                ids.is_empty()
            }
            None => false,
        };
        if empty {
            of_type.remove(bundle);
        }
    }

    fn index_fields(&mut self, record: &Name, id: &OpaqueId, fields: &BTreeMap<Name, Value>, omitted: &[OmittedField]) {
        let of_type = self.by_field.entry(record.clone()).or_default();
        for (name, value) in fields {
            if matches!(classify_value(value), IndexedValue::NotScalar) {
                continue;
            }
            of_type.entry(name.clone()).or_default().insert_value(value, id);
        }
        for om in omitted {
            if om.text.is_some() {
                of_type.entry(om.name.clone()).or_default().long_text.insert(id.clone());
            }
        }
    }

    fn update_fields(
        &mut self,
        record: &Name,
        id: &OpaqueId,
        old_fields: &BTreeMap<Name, Value>,
        old_omitted: &[OmittedField],
        new_fields: &BTreeMap<Name, Value>,
        new_omitted: &[OmittedField],
    ) {
        let of_type = self.by_field.entry(record.clone()).or_default();
        for (name, old_val) in old_fields {
            if new_fields.get(name) != Some(old_val)
                && let Some(fi) = of_type.get_mut(name)
            {
                fi.remove_value(old_val, id);
            }
        }
        for om in old_omitted {
            if om.text.is_some()
                && !new_omitted.iter().any(|cur| cur.name == om.name && cur.text.is_some())
                && let Some(fi) = of_type.get_mut(&om.name)
            {
                fi.long_text.remove(id);
            }
        }
        for (name, new_val) in new_fields {
            if old_fields.get(name) != Some(new_val) {
                if matches!(classify_value(new_val), IndexedValue::NotScalar) {
                    continue;
                }
                of_type.entry(name.clone()).or_default().insert_value(new_val, id);
            }
        }
        for om in new_omitted {
            if om.text.is_some() && !old_omitted.iter().any(|was| was.name == om.name && was.text.is_some()) {
                of_type.entry(om.name.clone()).or_default().long_text.insert(id.clone());
            }
        }
    }

    fn unconverted_ids(&self, app: &App, record: &Name) -> BTreeSet<OpaqueId> {
        let mut out = BTreeSet::new();
        if app.converters.is_empty() {
            return out;
        }
        let Some(bundles) = self.by_bundle.get(record) else {
            return out;
        };
        for (bundle, ids) in bundles {
            if converter_of(app, record, bundle).is_some() {
                out.extend(ids.iter().cloned());
            }
        }
        out
    }

    /// The last position the index's log holds.
    fn last_position(&self) -> Option<u64> {
        self.next_position.checked_sub(1)
    }

    /// The index's commit time at `clock_ms`, never earlier than its last folded commit.
    fn commit_time(&self, clock_ms: u64) -> Time {
        commit_time_after(self.last_time.as_ref(), clock_ms)
    }

    /// The index as its log stands: the fold from the checkpoint its last commit names, or of the whole log if no
    /// commit names one. A checkpoint holds every copy and every actor's place as the index stood there, so folding it
    /// and the commits after it gives what folding every commit would.
    fn read(txn: &mut impl Txn) -> Result<Self, MachineError> {
        // A checkpoint atomically removes earlier rows (run_feed). Read the retained log once: every
        // queued list waits for this fold. Still honor the last commit's checkpoint on older stores.
        let mut rows = commit_rows_from(0, txn)?;
        let mut view = Self::default();
        let Some((_, row)) = rows.pop() else { return Ok(view) };
        let last = CommitRecord::from_row(&row)?;
        let named = last.written.iter().rev().find_map(|written| match own_entry(written) {
            Some(OwnEntry::Checkpoint(at)) => Some(at),
            _ => None,
        });
        let start = log_key(named.unwrap_or(0));
        for (_, prior) in rows.into_iter().filter(|(key, _)| *key >= start) {
            view.fold_on(&CommitRecord::from_row(&prior)?, row_bytes(&prior))?;
        }
        view.fold_on(&last, row_bytes(&row))?;
        Ok(view)
    }

    /// This commit of the index's log, whose row is `bytes` long, folded on, and its copies and its actors' places into
    /// what the view keeps.
    fn fold_on(&mut self, commit: &CommitRecord, bytes: u64) -> Result<(), MachineError> {
        self.next_position = commit
            .position
            .checked_add(1)
            .ok_or_else(|| MachineError(format!("the log is full at {}", commit.position)))?;
        self.last_time = Some(commit.commit_time.clone());
        let mut is_a_checkpoint = false;
        let mut entries_written = 0_u64;
        for written in &commit.written {
            if let Some((record, id, mut fields)) = copied(written) {
                if let Some(source) = Source::taken_from(&mut fields, &commit.bundle) {
                    let prev = self.copies.get_mut(&record).and_then(|of_type| of_type.remove(&id));
                    if let Some((old_fields, was)) = prev {
                        let at = was.moved_at;
                        if let Some(moved_then) = self.moved.get_mut(&at) {
                            moved_then.remove(&(record.clone(), id.clone()));
                            if moved_then.is_empty() {
                                self.moved.remove(&at);
                            }
                        }
                        if was.bundle != source.bundle {
                            self.remove_bundle(&record, &was.bundle, &id);
                            self.add_bundle(&record, &source.bundle, &id);
                        }
                        self.update_fields(&record, &id, &old_fields, &was.omitted, &fields, &source.omitted);
                    } else {
                        self.add_bundle(&record, &source.bundle, &id);
                        self.index_fields(&record, &id, &fields, &source.omitted);
                    }
                    self.moved
                        .entry(source.moved_at)
                        .or_default()
                        .insert((record.clone(), id.clone()));
                    self.by_actor
                        .entry(source.actor.clone())
                        .or_default()
                        .insert((record.clone(), id.clone()));
                    self.copies.entry(record).or_default().insert(id, (fields, source));
                    entries_written = entries_written.saturating_add(1);
                }
                continue;
            }
            match own_entry(written) {
                Some(OwnEntry::StoredAt(actor, at)) => {
                    self.stored_at.insert(actor, at);
                    entries_written = entries_written.saturating_add(1);
                }
                Some(OwnEntry::Reached(actor, position)) => {
                    self.reached
                        .entry(actor)
                        .and_modify(|prev| *prev = (*prev).max(position))
                        .or_insert(position);
                    entries_written = entries_written.saturating_add(1);
                }
                Some(OwnEntry::Checkpoint(at)) => is_a_checkpoint |= at == commit.position,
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
                commits: self.since_checkpoint.commits.saturating_add(1),
            };
        }
        Ok(())
    }

    /// The newest log position this index completely reflects for `actor` (S-LOG-03): for [`INDEX_ACTOR`] or this
    /// index actor itself (`own_name`), the index's own log position; for a record actor, the highest position among
    /// copies of that actor whose feed ended its rows (`source.ends`) and any recorded zero-row reached watermark, so
    /// a split feed's incomplete parts do not satisfy a minimum position early while parent-only commits do not stall.
    fn actor_reached(&self, own_name: Option<&str>, actor: &str) -> Option<u64> {
        if actor == INDEX_ACTOR || own_name == Some(actor) {
            return self.last_position();
        }
        let mut reached: Option<u64> = self.reached.get(actor).copied();
        if let Some(entries) = self.by_actor.get(actor) {
            for (record, id) in entries {
                let Some((_, source)) = self.copies.get(record).and_then(|of_type| of_type.get(id)) else {
                    continue;
                };
                if source.ends {
                    reached = Some(reached.map_or(source.position, |best| best.max(source.position)));
                }
            }
        }
        reached
    }

    /// Estimates the logical post-TOAST byte size of a fresh checkpoint of this index view and whether at least one
    /// held copy still carries an unstripped TOAST-eligible field (`has_strippable`).
    fn estimated_live_bytes(&self, app: &App, pinned: &BTreeSet<(Name, Name)>, caps: Caps) -> (u64, bool) {
        let inline_bytes = INDEX_INLINE_VALUE_BYTES.under(caps).value().0;
        let place_overhead = SCALAR_INDEX_TEXT_BYTES.value().0;
        let mut total = 0_u64;
        let mut has_strippable = false;
        for (record, of_type) in &self.copies {
            for (id, (fields, source)) in of_type {
                let (copy_bytes, copy_strippable) =
                    approx_copy_bytes_after_toast(app, record, id, fields, source, pinned, inline_bytes);
                total = total.saturating_add(copy_bytes);
                has_strippable |= copy_strippable;
            }
        }
        for actor in self.stored_at.keys() {
            total = total
                .saturating_add(u64::try_from(actor.len()).unwrap_or(u64::MAX))
                .saturating_add(place_overhead);
        }
        for actor in self.reached.keys() {
            total = total
                .saturating_add(u64::try_from(actor.len()).unwrap_or(u64::MAX))
                .saturating_add(place_overhead);
        }
        (total, has_strippable)
    }

    /// Whether the next commit is to be a checkpoint, by the one rule an actor's checkpoint keeps (`checkpoint_due`):
    /// what the index would hold is a copy for each record and a place for each actor, so a start folds at most about
    /// 1 + 10 times that. A place costs a fold as a copy does, so a rule that counted copies alone would let places that
    /// no move came with pile up past every checkpoint (DST-FINDINGS 249); and the bytes since are counted too, since the
    /// copies that move most can be the largest (DST-FINDINGS 299). When the latest checkpoint itself reached
    /// `CHECKPOINT_ROOM`, also computes `(estimated_live_bytes, has_strippable)` so shrink-compaction collapses a
    /// pre-TOAST or shrunken shard in place immediately without looping.
    fn checkpoint_due(&self, app: &App, pinned: &BTreeSet<(Name, Name)>, caps: Caps) -> bool {
        let copies: usize = self.copies.values().map(BTreeMap::len).sum();
        let holds = u64::try_from(
            copies
                .saturating_add(self.stored_at.len())
                .saturating_add(self.reached.len()),
        )
        .unwrap_or(u64::MAX);
        let room = CHECKPOINT_ROOM.under(caps).value().0;
        let shrink_live = (self.checkpoint_bytes >= room).then(|| self.estimated_live_bytes(app, pinned, caps));
        checkpoint_due(
            caps,
            self.checkpoint,
            holds,
            self.checkpoint_bytes,
            self.since_checkpoint,
            shrink_live,
        )
    }

    /// Whether an already-TOASTed copy cannot be safely converted or authorized at the index under the current bundle:
    /// either a newly deployed policy/converter now pins a field that an earlier bundle already stripped into
    /// `source.omitted`, or a converter applies to this copy while it or any sibling in its actor group has omitted
    /// fields. In either case the index fails closed by returning a forced-hydration sentinel so `temper-api` delegates
    /// full conversion + `AuthorizedRead::mint` to the owning record actor.
    fn needs_forced_hydration(
        &self,
        app: &App,
        record: &Name,
        source: &Source,
        pinned: &BTreeSet<(Name, Name)>,
    ) -> bool {
        if source
            .omitted
            .iter()
            .any(|om| pinned.contains(&(record.clone(), om.name.clone())))
        {
            return true;
        }
        if !app.converters.is_empty() && converter_of(app, record, &source.bundle).is_some() {
            if !source.omitted.is_empty() {
                return true;
            }
            for (of, other) in self.by_actor.get(&source.actor).into_iter().flatten() {
                if let Some((_, their_source)) = self.copies.get(of).and_then(|of_type| of_type.get(other))
                    && !their_source.omitted.is_empty()
                {
                    return true;
                }
            }
        }
        false
    }

    /// One copy as the fold holds it, its source already taken out of its fields, and its fields as a read of its
    /// record would show them under this bundle ([`Self::as_read`]), for the authorizer. Out-of-line fields carry a small
    /// placeholder key into the read authorizer so Cedar decides per-field read permission for them without leaking
    /// unauthorized field names (`authorized_read` strips the placeholders back into `ListedRow::omitted`).
    /// Returns [`StoredCopy::ForceHydrate`] whenever bundle evolution added a policy condition or converter over a
    /// previously TOASTed field.
    fn stored<'a>(
        &'a self,
        app: &App,
        record: &Name,
        id: &OpaqueId,
        known: Option<&'a HeldCopy>,
        at: (&Time, &Principal),
        pinned: &BTreeSet<(Name, Name)>,
    ) -> Result<Option<StoredCopy<'a>>, MachineError> {
        let Some(position) = self.last_position() else {
            return Ok(None);
        };
        let Some((held, source)) = known.or_else(|| self.copies.get(record).and_then(|of_type| of_type.get(id))) else {
            return Ok(None);
        };
        if self.needs_forced_hydration(app, record, source, pinned) {
            return Ok(Some(StoredCopy::ForceHydrate { id: id.clone(), source }));
        }
        let mut fields = self.as_read(app, (record, id), held.clone(), source, at)?;
        let mut placeholders = Vec::new();
        for om in &source.omitted {
            if !fields.contains_key(&om.name) {
                fields.insert(om.name.clone(), Value::Bool(false));
                placeholders.push(om.name.clone());
            }
        }
        Ok(Some(StoredCopy::Ready {
            stored: crate::read::StoredRecord {
                record: record.clone(),
                id: id.clone(),
                position,
                fields,
            },
            source,
            placeholders,
        }))
    }

    /// A copy's fields as a read of its record by its id would show them under this bundle, and nothing kept: each field
    /// its record never held as the bundle declares it starts, and, if a converter of this bundle takes a record of its
    /// type written under the bundle its source names, as that converter maps it, over the copies of its actor's records
    /// as the record's own actor converts it before its next move (S-EVOLVE-03, S-LOG-03: an index holds "a record not
    /// yet converted after a deploy held as its converters map it"). A deploy sends the index nothing, so a copy its
    /// actor sent under the version before stays so until a move on its record converts it and its actor sends it again.
    fn as_read(
        &self,
        app: &App,
        (record, id): (&Name, &OpaqueId),
        fields: BTreeMap<Name, Value>,
        source: &Source,
        at: (&Time, &Principal),
    ) -> Result<BTreeMap<Name, Value>, MachineError> {
        let mut fields = under_this_bundle_fields(app, record, fields);
        for om in &source.omitted {
            fields.remove(&om.name);
        }
        if app.converters.is_empty() {
            return Ok(fields);
        }
        let Some(converter) = converter_of(app, record, &source.bundle).and_then(|place| app.converters.get(place))
        else {
            return Ok(fields);
        };
        let mut group = ActorRecords::new().with_stored(record, id, fields);
        for (of, other) in self.by_actor.get(&source.actor).into_iter().flatten() {
            let held = self.copies.get(of).and_then(|of_type| of_type.get(other));
            if let Some((theirs, _)) = held.filter(|_| (of, other) != (record, id)) {
                group = group.with_stored(of, other, under_this_bundle_fields(app, of, theirs.clone()));
            }
        }
        let converted = group
            .converted(app, converter, id, at)
            .map_err(|why| MachineError(format!("a converter could not run on a copy: {why:?}")))?;
        let Value::Record(converted) = converted else {
            return Err(MachineError(String::from("a converter made a copy no record")));
        };
        Ok(converted.into_entries().into_iter().collect())
    }
}

impl core::fmt::Debug for IndexView {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "IndexView(next {})", self.next_position)
    }
}

/// A copy read from [`IndexView::stored`]: either ready for the index read authorization, or requiring full record-actor
/// hydration because policy/converter evolution reads a field an earlier bundle already stripped out-of-line.
enum StoredCopy<'a> {
    Ready {
        stored: crate::read::StoredRecord,
        source: &'a Source,
        placeholders: Vec<Name>,
    },
    ForceHydrate {
        id: OpaqueId,
        source: &'a Source,
    },
}

/// Builds a fail-closed forced-hydration sentinel row with empty `fields` and all declared schema field names in
/// `omitted` (falling back to [`Stamp::BOTH`] if the record declares zero fields), causing `temper-api` to delegate
/// conversion, Cedar authorization, and filtering to the record actor.
fn forced_hydrate_row(record: &Record, id: &OpaqueId, source: &Source) -> ListedRow {
    let mut omitted: Vec<Name> = record.fields.iter().map(|field| field.name.clone()).collect();
    if omitted.is_empty() {
        omitted.extend(Stamp::BOTH.into_iter().map(Stamp::name));
    }
    ListedRow {
        actor: source.actor.clone(),
        id: id.as_str().to_string(),
        position: source.position,
        head: source.head.clone(),
        fields: BTreeMap::new(),
        omitted,
    }
}

/// A row of the index as a list sorts it: its order values and id.
struct Candidate {
    key: Vec<Option<Value>>,
    id: OpaqueId,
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

/// Whether a list may name this field of this record: its id, its stamps, or any indexable scalar field (S-READ-04).
fn is_indexed(record: &Record, name: &str) -> Result<(), (&'static str, String)> {
    if says(name, word::ID) || STAMP_NAMES.contains(&name) {
        return Ok(());
    }
    let field = Name::parse(name)
        .ok()
        .and_then(|parsed| record.field(&parsed).cloned())
        .ok_or(("unknown_property", name.to_string()))?;
    if field.ty.is_indexable_scalar() {
        return Ok(());
    }
    Err(("bad_query_value", name.to_string()))
}

/// Whether a text search may read this field: a field holding `Text` or `Opt[Text]`.
fn is_text(record: &Record, name: &str) -> bool {
    Name::parse(name)
        .ok()
        .and_then(|parsed| record.field(&parsed).cloned())
        .is_some_and(|field| field.ty.is_text_searchable())
}

impl MoveMachine {
    /// The record type this index actor is scoped to (`index-<Record>`), or `None` for the app-wide `"index"` or any
    /// non-index actor.
    fn own_index_record(&self) -> Option<&str> {
        let me = self.own_name.as_deref()?;
        if !app_supports_per_record_indexes(self.table.app()) {
            return None;
        }
        index_record(me)
    }

    /// Whether this machine runs an app-wide or per-record-type index actor.
    pub(super) fn runs_the_index(&self) -> bool {
        self.own_name.as_deref() == Some(INDEX_ACTOR) || self.own_index_record().is_some()
    }

    /// An actor's records as they stand, for its app's index: what the end of its log holds of each, at its last
    /// position, with its chain head there, and the bundle each was last written under. It writes nothing. An actor whose
    /// log holds nothing answers no rows.
    ///
    /// Each record with the fields its last commit wrote and no start a bundle gave the rest, as a checkpoint keeps it:
    /// the index fills those under the bundle it reads them under (`IndexView::as_read`), so a later bundle's start
    /// reaches a copy no commit has moved since (S-READ-02, S-EVOLVE-02).
    ///
    /// An ask that names a record type gets only its records, and one that names a position only those whose last commit
    /// is after it ([`rows_ask_of`]), each read only once chosen; its rows say since when, so no index takes them for the
    /// actor's whole rows. A position past the log's end is no position this log reached, so it gets the type's whole
    /// rows.
    pub(super) fn run_rows_ask(&self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let Some(actor) = self.own_name.clone().filter(|_| !self.runs_the_index()) else {
            return Ok(vec![Said::Refused.byte()]);
        };
        let (only, since) = rows_asked(request)?;
        let log = self.log_so_far(txn)?;
        // An actor with no commit holds no rows, and says so with its epoch: a pass that took it up then holds it caught
        // up to that take-up's first snapshot, where a refusal left it behind, taken up again by every pass (a production app,
        // 10 December: actors made by reads of missing ids, taken up every 5 minutes). With no head it reaches no
        // position, as its first commit's is 0 ([`Self::run_feed`]).
        let Some(position) = log.last_position() else {
            let rows = ActorRows {
                actor,
                position: 0,
                epoch: txn.epoch(),
                head: Vec::new(),
                records: Vec::new(),
                since: None,
                ends: true,
            };
            let mut out = Vec::new();
            rows.put(&mut out)?;
            return Ok(out);
        };
        let since = since.filter(|since| *since <= position);
        let mut records = Vec::new();
        let declared = self.table.app().records.iter();
        for record in declared.filter(|record| only.as_ref().is_none_or(|only| *only == record.name)) {
            for mut stored in log.of_type_since(&record.name, since) {
                let key = (stored.record, stored.id);
                let Some((bundle, named)) = log.wrote_as.get(&key) else {
                    return Err(MachineError(format!(
                        "the fold holds {} {} with no bundle it was written under",
                        key.0.as_str(),
                        key.1.as_str()
                    )));
                };
                stored.fields.retain(|name, _| named.contains(name));
                records.push((key.0, key.1, stored.fields, bundle.clone()));
            }
        }
        let head = head_at(position, txn)?.unwrap_or_default();
        let rows = ActorRows {
            actor,
            position,
            epoch: txn.epoch(),
            head,
            records,
            since,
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
                let next = view.next_position;
                let last_there = match next.checked_sub(1) {
                    Some(last) => commit_row_at(last, txn)?.is_some(),
                    None => true,
                };
                last_there && commit_row_at(next, txn)?.is_none()
            }
            None => false,
        };
        if !kept_is_the_end {
            self.index_view = Some(IndexView::read(txn)?);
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
        if self.own_name.is_some() && !self.runs_the_index() {
            return Err(MachineError(String::from(
                "a feed reached an actor that is not its app's index",
            )));
        }
        let fed = feed_read(request)?;
        // The bundle is shared: holding it is a count, where a copy of its app is the whole IR.
        let held = self.table.clone();
        let app = held.app();
        let only_record: Option<Name> = self.own_index_record().and_then(|record| Name::parse(record).ok());
        let only_root: Option<&Name> = only_record.as_ref().and_then(|record| {
            app.record(record)
                .map(|declared| crate::claims::root_type_of(app, &declared.name))
        });
        let now = txn.now();
        let caps = self.caps;
        let own_name = self.own_name.clone();
        let pinned = inline_pinned_fields(app);
        let view = self.index_view(txn)?;
        let position = view.next_position;
        let mut newest: BTreeMap<(Name, OpaqueId), (BTreeMap<Name, Value>, Source)> = BTreeMap::new();
        let mut places: BTreeMap<String, StoredAt> = BTreeMap::new();
        let mut reached_updates: BTreeMap<String, u64> = BTreeMap::new();
        let mut refused: Vec<String> = Vec::new();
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
                && (only_record.is_none() || only_root.is_some_and(|root| of_root_type(root, &actor)))
                && view.stored_at.get(&actor).is_none_or(|held| *held < at)
                && places.get(&actor).is_none_or(|pending| *pending < at)
            {
                places.insert(actor, at);
            }
            let Some(rows) = rows else {
                continue;
            };
            // Rows since a position hold only what their actor wrote after it, so they leave this index reflecting the
            // actor at their position only where it reflected it at that one already (S-LOG-03). Elsewhere they are
            // refused, and the feed's answer names the actor for its node to ask its whole rows (`rows_ask_of`).
            if let Some(since) = rows.since
                && view
                    .actor_reached(own_name.as_deref(), &rows.actor)
                    .is_none_or(|at| at < since)
            {
                refused.push(rows.actor);
                continue;
            }
            let mut matched_any = false;
            for (record, id, mut fields, bundle) in rows.records {
                if only_record.as_ref().is_some_and(|wanted| *wanted != record) {
                    continue;
                }
                if app.record(&record).is_none() {
                    continue;
                }
                matched_any = true;
                let key = (record, id);
                let held = view.copies.get(&key.0).and_then(|of_type| of_type.get(&key.1));
                let behind = |copy: Option<&Source>| {
                    copy.is_some_and(|copy| {
                        copy.position > rows.position || (copy.position == rows.position && (copy.ends || !rows.ends))
                    })
                };
                if behind(held.map(|(_, held)| held)) || behind(newest.get(&key).map(|(_, pending)| pending)) {
                    continue;
                }
                let omitted = toast_strip_fields(app, &key.0, &bundle, &mut fields, &pinned, caps)?;
                let source = Source {
                    actor: rows.actor.clone(),
                    position: rows.position,
                    head: rows.head.clone(),
                    moved_at: position,
                    bundle,
                    ends: rows.ends,
                    omitted,
                };
                newest.insert(key, (fields, source));
            }
            // Record the reached log position for an actor this index keeps whose complete feed carries no row it keeps, so
            // `X-Temper-Min-Position` on a commit that wrote none does not stall: a per-record index's same-root actor
            // with no child of its type, or rows since a position that hold nothing new, on any index, since the next
            // rows since a position are taken only from where it reached. An actor with no commit answers no head, and
            // has reached no position: its first commit's is 0.
            let keeps_actor = match only_root {
                Some(root) => of_root_type(root, &rows.actor),
                None => only_record.is_none() && rows.since.is_some() && of_a_record_type(app, &rows.actor),
            };
            if keeps_actor
                && !matched_any
                && rows.ends
                && !rows.head.is_empty()
                && view
                    .actor_reached(own_name.as_deref(), &rows.actor)
                    .is_none_or(|at| at < rows.position)
                && reached_updates
                    .get(&rows.actor)
                    .is_none_or(|pending| *pending < rows.position)
            {
                reached_updates.insert(rows.actor, rows.position);
            }
        }
        if newest.is_empty() && places.is_empty() && reached_updates.is_empty() {
            return fed_reply(b'n', &refused);
        }
        let checkpoint = view.checkpoint_due(app, &pinned, caps);
        let mut written: BTreeMap<(Name, OpaqueId), WrittenRecord> = BTreeMap::new();
        if checkpoint {
            // Every copy as the index holds it, with what moved it then, and every actor's place, so this commit and those
            // after it fold to what the whole log would. Re-running TOAST stripping here collapses any pre-TOAST inline
            // values held by an older checkpoint in place.
            for (record, of_type) in &view.copies {
                for (id, (fields, source)) in of_type {
                    let key = (record.clone(), id.clone());
                    if newest.contains_key(&key) {
                        continue;
                    }
                    let mut copy_fields = fields.clone();
                    let mut copy_source = source.clone();
                    let stripped = toast_strip_fields(app, record, &source.bundle, &mut copy_fields, &pinned, caps)?;
                    merge_omitted(&mut copy_source.omitted, stripped);
                    written.insert(key, copied_out(record, id, copy_fields, &copy_source)?);
                }
            }
            for (actor, at) in &view.stored_at {
                let entry = stored_at_entry(actor, *at)?;
                written.insert((entry.record.clone(), entry.id.clone()), entry);
            }
            for (actor, at) in &view.reached {
                let entry = reached_entry(actor, *at)?;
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
        for (actor, at) in reached_updates {
            let entry = reached_entry(&actor, at)?;
            written.insert((entry.record.clone(), entry.id.clone()), entry);
        }
        let named = if checkpoint { Some(position) } else { view.checkpoint };
        if let Some(at) = named {
            let entry = checkpoint_entry(at)?;
            written.insert((entry.record.clone(), entry.id.clone()), entry);
        }
        let commit_time = view.commit_time(now);
        let cause = CommitCause::Kernel(KernelCause::Index { at: position });
        let request = kernel_request(Vec::new())?;
        let key = request.commit_key(cause)?;
        let mut stored = Stored::at(key, commit_time, None);
        stored.written = written.into_values().collect();
        // A checkpoint takes out the index's log before it, in its own transaction, so a crash keeps both or neither: a
        // take-up folds from the latest checkpoint and reads nothing before it, and a log that kept them grew by the
        // whole index at each checkpoint until its database reached the runtime's cap on one actor's, where every feed
        // failed (DST-FINDINGS 255). Only a checkpoint: a commit after one finds nothing before it, since that
        // checkpoint took it all out, and looking read every commit since it and the checkpoint's whole index, a fifth
        // of a node's CPU with each list of the index waiting behind it. Reading the previous
        // commit's chain head first lets a checkpoint delete the prior checkpoint row before writing its own, so SQLite
        // reuses the freed pages in place within the same atomic transaction instead of doubling peak database pages.
        let previous_hash = head_before(position, txn)?;
        if checkpoint {
            taken_out_before(LOG_PREFIX, &log_key(position), txn)?;
            taken_out_before(CHECKPOINT_PREFIX, &checkpoint_key(position), txn)?;
        }
        self.append_own_after(&request, cause, position, stored, previous_hash, txn)?;
        let row = commit_row_at(position, txn)?
            .ok_or_else(|| MachineError(String::from("the feed's commit is not there")))?;
        let commit = CommitRecord::from_row(&row)?;
        // The view was the log's end before this commit, so this commit folds onto it, and no fold of the log runs.
        if let Some(view) = self.index_view.as_mut() {
            view.fold_on(&commit, row_bytes(&row))?;
        }
        fed_reply(b'w', &refused)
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
        // The bundle is shared: holding it is a count, where a copy of its app is the whole IR.
        let held = self.table.clone();
        let app = held.app();
        let scoped_record = self.own_index_record().map(String::from);
        let only_root = scoped_record
            .as_deref()
            .and_then(|record| Name::parse(record).ok())
            .and_then(|record| {
                app.record(&record)
                    .map(|declared| crate::claims::root_type_of(app, &declared.name))
            });
        let view = self.index_view(txn)?;
        let mut out = vec![Said::Behind.byte()];
        let behind: Vec<&String> = listed
            .iter()
            .filter(|(actor, at)| {
                let matching = if scoped_record.is_some() {
                    only_root.is_some_and(|root| of_root_type(root, actor))
                } else {
                    of_a_record_type(app, actor)
                };
                matching && view.stored_at.get(actor).is_none_or(|held| held < at)
            })
            .map(|(actor, _)| actor)
            .collect();
        put_list(behind, &mut out, |actor, out| put_text(actor, out))?;
        Ok(out)
    }

    /// One page of a list, decided on the index's copies for this caller.
    pub(super) fn run_list(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let (asked, select) = ListAsked::from_bytes_with_select(request)?;
        if let Some(under) = &self.authorizer
            && !under.authority.lets_act(&asked.principal)
        {
            return Ok(ListReply::PolicyRefused.to_bytes()?);
        }
        // The bundle is shared: holding it is a count, where a copy of its app is the whole IR.
        let held = self.table.clone();
        let app = held.app();
        if self.own_index_record().is_some_and(|own| own != asked.record.as_str()) {
            return refused("undeclared_set", asked.record.as_str());
        }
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
        let own_name = self.own_name.clone();
        let only_root = self
            .own_index_record()
            .and_then(|own| Name::parse(own).ok())
            .and_then(|own| {
                app.record(&own)
                    .map(|declared| crate::claims::root_type_of(app, &declared.name))
            });
        let caps = self.caps;
        let view = self.index_view(txn)?;
        for (actor, least) in &asked.least {
            if let Some(root) = only_root
                && actor != INDEX_ACTOR
                && own_name.as_deref() != Some(actor.as_str())
                && !of_root_type(root, actor)
            {
                continue;
            }
            if view
                .actor_reached(own_name.as_deref(), actor)
                .is_none_or(|at| at < *least)
            {
                return Ok(ListReply::NotReached { actor: actor.clone() }.to_bytes()?);
            }
        }
        let index_at = view.last_position();
        let now = view.commit_time(now_ms);
        let kernel = kernel_request(Vec::new())?;
        let read_as = (&now, &kernel.principal);
        let top = usize::try_from(asked.top.min(PAGE_ROWS.value().0)).unwrap_or(usize::MAX);
        let order = if top == 0 { &[][..] } else { asked.order.as_slice() };
        let at = ReadAt {
            cause: Cause::Request,
            now: &now,
        };
        let Some(of_type_len) = view.copies.get(&record.name).map(BTreeMap::len) else {
            return Ok(ListReply::Page {
                rows: Vec::new(),
                next: None,
                count: asked.count.then_some(0),
                index_at,
            }
            .to_bytes()?);
        };
        let unconverted = view.unconverted_ids(app, &record.name);
        let pinned = inline_pinned_fields(app);
        let planned_ids = asked
            .filter
            .as_ref()
            .and_then(|filter| plan_filter_ids(view, record, filter, &unconverted, caps));
        let scan_cap = index_scan_cap();
        let toast_rows = usize::try_from(INDEX_HYDRATE_ACTORS.under(caps).value().0).unwrap_or(usize::MAX);

        // Single-pass count-only path (`$top=0`): avoids materializing `Vec<Candidate>`, duplicate `as_read` clones,
        // `OpaqueId::parse`, and `ListedRow` allocations while enforcing the exact same read authorization and post-authorization filter.
        if top == 0 {
            let count = if asked.count {
                let list_under = if of_type_len > 1 {
                    self.authorizer
                        .as_ref()
                        .and_then(|under| under.for_list(&record.name, &asked.principal, at))
                } else {
                    None
                };
                let under = list_under.as_ref().or(self.authorizer.as_ref());
                let view = self
                    .index_view
                    .as_ref()
                    .ok_or_else(|| MachineError(String::from("the index's fold was not kept")))?;
                Some(count_matching(
                    StreamView {
                        app,
                        view,
                        record,
                        pinned: &pinned,
                    },
                    planned_ids.as_ref(),
                    asked.filter.as_ref(),
                    StreamCaller {
                        principal: &asked.principal,
                        read_as,
                        at,
                        under,
                    },
                )?)
            } else {
                None
            };
            return Ok(ListReply::Page {
                rows: Vec::new(),
                next: None,
                count,
                index_at,
            }
            .to_bytes()?);
        }

        // Fast streaming path: no selective filter narrowed the set (unfiltered `$orderby`, default `id` order,
        // or non-selective `contains`/`ne`/`not`), paginated (`top > 0`), and no full `$count` requested.
        if planned_ids.is_none() && top > 0 && !asked.count {
            let list_under = if of_type_len > 1 {
                self.authorizer
                    .as_ref()
                    .and_then(|under| under.for_list(&record.name, &asked.principal, at))
            } else {
                None
            };
            let under = list_under.as_ref().or(self.authorizer.as_ref());
            if let Some(view) = self.index_view.as_ref()
                && let Some((rows, next)) = stream_ordered_page(
                    StreamView {
                        app,
                        view,
                        record,
                        pinned: &pinned,
                    },
                    StreamAsk {
                        order,
                        filter: asked.filter.as_ref(),
                        after: after.as_ref(),
                        top,
                        select: &select,
                        caps: self.caps,
                    },
                    StreamCaller {
                        principal: &asked.principal,
                        read_as,
                        at,
                        under,
                    },
                    &unconverted,
                )?
            {
                return Ok(ListReply::Page {
                    rows,
                    next,
                    count: None,
                    index_at,
                }
                .to_bytes()?);
            }
        }

        let view = self
            .index_view
            .as_ref()
            .ok_or_else(|| MachineError(String::from("the index's fold was not kept")))?;
        let sv = StreamView {
            app,
            view,
            record,
            pinned: &pinned,
        };
        let mut candidates = match planned_ids {
            Some(ids) => candidates_for_ids(&sv, &ids, (order, asked.filter.as_ref()), read_as)?,
            None => candidates_of(&sv, (order, asked.filter.as_ref()), read_as)?,
        };
        if top > 0 {
            candidates.sort_by(|one, other| {
                ordered(
                    &asked.order,
                    (&one.key, one.id.as_str()),
                    (&other.key, other.id.as_str()),
                )
            });
        }
        let list_under = if candidates.len() > 1 {
            self.authorizer
                .as_ref()
                .and_then(|under| under.for_list(&record.name, &asked.principal, at))
        } else {
            None
        };
        let under = list_under.as_ref().or(self.authorizer.as_ref());
        let mut rows = Vec::new();
        let mut next = None;
        let mut count = 0_u64;
        let mut walked = 0_usize;
        let mut hydrated_rows = 0_usize;
        let mut hit_scan_limit = false;
        let mut hit_toast_limit = false;
        let mut last_walked: Option<(Vec<Option<Value>>, OpaqueId)> = None;
        for candidate in candidates {
            let past_cursor = top > 0
                && after.as_ref().is_none_or(|(key, id)| {
                    ordered(&asked.order, (&candidate.key, candidate.id.as_str()), (key, id)) == Ordering::Greater
                });
            if !past_cursor && !asked.count {
                continue;
            }
            if !asked.count && past_cursor {
                if walked >= scan_cap {
                    if let Some((last_key, last_id)) = last_walked {
                        next = Some(cursor_of(&last_key, last_id.as_str())?);
                        hit_scan_limit = true;
                    }
                    break;
                }
                walked = walked.saturating_add(1);
                last_walked = Some((candidate.key.clone(), candidate.id.clone()));
            }
            let stored = match self.index_view.as_ref() {
                Some(view) => view.stored(app, &record.name, &candidate.id, None, read_as, &pinned)?,
                None => None,
            };
            let (mut row, filter_match) = match stored {
                Some(StoredCopy::Ready {
                    stored,
                    source,
                    placeholders,
                }) => {
                    let Some(row) = authorized_read(stored, source, &placeholders, &asked.principal, at, under) else {
                        continue;
                    };
                    let filter_match = match asked.filter.as_ref() {
                        Some(filter) => {
                            let permitted = source.permitted_omitted(&row.omitted);
                            filter.match_with_omitted(record, &row.id, &row.fields, &permitted)
                        }
                        None => FilterMatch::Yes,
                    };
                    (row, filter_match)
                }
                Some(StoredCopy::ForceHydrate { id, source }) => {
                    (forced_hydrate_row(record, &id, source), FilterMatch::NeedsHydration)
                }
                None => continue,
            };
            if filter_match == FilterMatch::No {
                continue;
            }
            let included_in_page = past_cursor && rows.len() < top && !hit_toast_limit;
            // Fail closed when `$count=true` encounters a `ForceHydrate` or `FilterMatch::NeedsHydration` row outside
            // this page's hydration budget (`INDEX_HYDRATE_ACTORS`): never leak
            // unauthorized existence across policy/converter evolution (S-READ-01) and never report an unverified
            // upper bound as exact `@odata.count` (S-READ-02). Rows included on this page are hydrated by `temper-api`,
            // which runs Cedar + `filter.matches` and decrements `count` for every dropped row.
            if asked.count && filter_match == FilterMatch::NeedsHydration && !included_in_page {
                return Err(MachineError(String::from(
                    "exact count requires actor hydration beyond this page",
                )));
            }
            count = count.saturating_add(1);
            if !past_cursor {
                continue;
            }
            if included_in_page {
                if filter_match == FilterMatch::Yes && !select.is_empty() && !row.fields.is_empty() {
                    row.omitted
                        .retain(|field| select.iter().any(|wanted| wanted == field.as_str()));
                }
                if row.needs_hydration(&select) || filter_match == FilterMatch::NeedsHydration {
                    hydrated_rows = hydrated_rows.saturating_add(1);
                }
                if filter_match == FilterMatch::Yes {
                    row.keep_selected(&select);
                }
                let page_full = rows.len().saturating_add(1) == top;
                let toast_full = hydrated_rows >= toast_rows;
                if page_full || toast_full {
                    next = Some(cursor_of(&candidate.key, &row.id)?);
                    if toast_full && !page_full {
                        hit_toast_limit = true;
                    }
                }
                rows.push(row);
                if (page_full || toast_full) && !asked.count {
                    break;
                }
            } else if !asked.count {
                break;
            }
        }
        // A page that came out short has nothing after it unless it stopped at the walk or hydration budget.
        if rows.len() < top && !hit_scan_limit && !hit_toast_limit {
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
        if let Some(under) = &self.authorizer
            && !under.authority.lets_act(&asked.principal)
        {
            return Ok(ListReply::PolicyRefused.to_bytes()?);
        }
        // The bundle is shared: holding it is a count, where a copy of its app is the whole IR.
        let held = self.table.clone();
        let app = held.app();
        if self.own_index_record().is_some_and(|own| own != asked.record.as_str()) {
            return refused("undeclared_set", asked.record.as_str());
        }
        let Some(record) = app.record(&asked.record) else {
            return refused("undeclared_set", asked.record.as_str());
        };
        if let Err((code, named)) = held_to(record, asked.filter.as_ref(), &[]) {
            return refused(code, &named);
        }
        let now_ms = txn.now();
        let caps = self.caps;
        let view = self.index_view(txn)?;
        let last = view.last_position();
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
                changed.push((*at, id.clone()));
            }
        }
        let now = view.commit_time(now_ms);
        let at = ReadAt {
            cause: Cause::Request,
            now: &now,
        };
        let kernel = kernel_request(Vec::new())?;
        let top = usize::try_from(asked.top.min(PAGE_ROWS.value().0)).unwrap_or(usize::MAX);
        let toast_rows = usize::try_from(INDEX_HYDRATE_ACTORS.under(caps).value().0).unwrap_or(usize::MAX);
        let list_under = if changed.len() > 1 {
            self.authorizer
                .as_ref()
                .and_then(|under| under.for_list(&asked.record, &asked.principal, at))
        } else {
            None
        };
        let under = list_under.as_ref().or(self.authorizer.as_ref());
        let pinned = inline_pinned_fields(app);
        let mut rows = Vec::new();
        let mut hydrated_rows = 0_usize;
        let mut prev_pos: Option<u64> = None;
        if let Some(view) = self.index_view.as_ref() {
            for (pos, id) in &changed {
                if prev_pos.is_some_and(|last_at| last_at != *pos) && (hydrated_rows >= toast_rows || rows.len() >= top)
                {
                    read_to = pos.saturating_sub(1);
                    break;
                }
                prev_pos = Some(*pos);
                let (row, matched) =
                    match view.stored(app, &asked.record, id, None, (&now, &kernel.principal), &pinned)? {
                        Some(StoredCopy::Ready {
                            stored,
                            source,
                            placeholders,
                        }) => {
                            let Some(row) = authorized_read(stored, source, &placeholders, &asked.principal, at, under)
                            else {
                                continue;
                            };
                            let matched = match asked.filter.as_ref() {
                                Some(filter) => {
                                    let permitted = source.permitted_omitted(&row.omitted);
                                    filter.match_with_omitted(record, &row.id, &row.fields, &permitted)
                                        != FilterMatch::No
                                }
                                None => true,
                            };
                            (row, matched)
                        }
                        Some(StoredCopy::ForceHydrate { id, source }) => {
                            (forced_hydrate_row(record, &id, source), true)
                        }
                        None => continue,
                    };
                if matched && rows.len() < top {
                    if !row.omitted.is_empty() {
                        hydrated_rows = hydrated_rows.saturating_add(1);
                    }
                    rows.push(row);
                }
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
}

/// A copy handed to the authorizer for this caller: the row it reads, or none if it may read nothing of it. Any out-of-line
/// placeholder key that the authorizer permitted is moved from `fields` into `ListedRow::omitted`, and any out-of-line field
/// the authorizer withheld is dropped completely (S-READ-01).
fn authorized_read(
    stored: crate::read::StoredRecord,
    source: &Source,
    placeholders: &[Name],
    caller: &Principal,
    at: ReadAt<'_>,
    under: Option<&crate::read::UnderPolicy>,
) -> Option<ListedRow> {
    let id = stored.id.as_str().to_string();
    match AuthorizedRead::mint(stored, caller, at, under) {
        Minted::Read(read) => {
            let mut fields = read.fields().clone();
            let mut omitted = Vec::new();
            for name in placeholders {
                if fields.remove(name).is_some() {
                    omitted.push(name.clone());
                }
            }
            Some(ListedRow {
                actor: source.actor.clone(),
                id,
                position: source.position,
                head: source.head.clone(),
                fields,
                omitted,
            })
        }
        Minted::Refused | Minted::Undecided { .. } => None,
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

/// Builds a [`Candidate`] for a single stored copy if it passes the pre-authorization `filter`, using raw `stored` fields when
/// no converter applies and every field with a declared initial is already held.
fn candidate_for_copy(
    sv: &StreamView<'_>,
    id: &OpaqueId,
    (stored, source): &HeldCopy,
    (order, filter): (&[(String, bool)], Option<&Filter>),
    at: (&Time, &Principal),
) -> Result<Option<Candidate>, MachineError> {
    if sv
        .view
        .needs_forced_hydration(sv.app, &sv.record.name, source, sv.pinned)
    {
        let key = order
            .iter()
            .map(|(field, _)| order_field_value(sv.record, id.as_str(), stored, source, field))
            .collect();
        return Ok(Some(Candidate { key, id: id.clone() }));
    }
    let pre_filter = filter.filter(|filter| filter.is_monotone_under_withholding());
    let as_is = (sv.app.converters.is_empty() || converter_of(sv.app, &sv.record.name, &source.bundle).is_none())
        && sv
            .record
            .fields
            .iter()
            .all(|field| field.initial.is_none() || stored.contains_key(&field.name) || source.omits(&field.name));
    let key = if as_is {
        if pre_filter.is_some_and(|filter| {
            filter.match_with_omitted(sv.record, id.as_str(), stored, &source.omitted) == FilterMatch::No
        }) {
            return Ok(None);
        }
        order
            .iter()
            .map(|(field, _)| order_field_value(sv.record, id.as_str(), stored, source, field))
            .collect()
    } else {
        let fields = sv
            .view
            .as_read(sv.app, (&sv.record.name, id), stored.clone(), source, at)?;
        if pre_filter.is_some_and(|filter| {
            filter.match_with_omitted(sv.record, id.as_str(), &fields, &source.omitted) == FilterMatch::No
        }) {
            return Ok(None);
        }
        order
            .iter()
            .map(|(field, _)| order_field_value(sv.record, id.as_str(), &fields, source, field))
            .collect()
    };
    Ok(Some(Candidate { key, id: id.clone() }))
}

/// Every copy of this record type the index holds that its filter may match, each as a read of its record would show it
/// under this bundle (`IndexView::as_read`), with the values a list orders it by. Monotone filters are tried on those
/// fields first, which hold all the authorizer could let through, so what the authorizer lets through can only match less;
/// non-monotone filters (`not(...)`, `eq null`, `in (null, ...)`) defer to post-authorization evaluation (S-READ-02).
fn candidates_of(
    sv: &StreamView<'_>,
    (order, filter): (&[(String, bool)], Option<&Filter>),
    at: (&Time, &Principal),
) -> Result<Vec<Candidate>, MachineError> {
    let mut found = Vec::new();
    let Some(of_type) = sv.view.copies.get(&sv.record.name) else {
        return Ok(found);
    };
    for (id, held_copy) in of_type {
        if let Some(candidate) = candidate_for_copy(sv, id, held_copy, (order, filter), at)? {
            found.push(candidate);
        }
    }
    Ok(found)
}

/// Evaluates `candidate_for_copy` only over the pre-narrowed `ids` returned by [`plan_filter_ids`].
fn candidates_for_ids(
    sv: &StreamView<'_>,
    ids: &BTreeSet<OpaqueId>,
    (order, filter): (&[(String, bool)], Option<&Filter>),
    at: (&Time, &Principal),
) -> Result<Vec<Candidate>, MachineError> {
    let mut found = Vec::new();
    let Some(of_type) = sv.view.copies.get(&sv.record.name) else {
        return Ok(found);
    };
    for id in ids {
        let Some(held_copy) = of_type.get(id) else {
            continue;
        };
        if let Some(candidate) = candidate_for_copy(sv, id, held_copy, (order, filter), at)? {
            found.push(candidate);
        }
    }
    Ok(found)
}

enum LiteralKey {
    Key(ScalarKey),
    LongText,
    NoMatch,
    Unindexed,
}

fn bare_key_for_literal(ty: &Type, literal: &Literal) -> Result<BareKey, LiteralKey> {
    match ty {
        Type::Bool => match literal {
            Literal::Yes(yes) => Ok(BareKey::Bool(*yes)),
            Literal::Text(_) | Literal::Number(_) | Literal::Null => Err(LiteralKey::NoMatch),
        },
        Type::Int | Type::Time | Type::Milliseconds => match literal {
            Literal::Number(number) => Ok(BareKey::Int(Int::from_i128(*number))),
            Literal::Text(_) | Literal::Yes(_) | Literal::Null => Err(LiteralKey::NoMatch),
        },
        Type::Text => match literal {
            Literal::Text(text) => {
                if text.len() <= scalar_text_cap() {
                    Ok(BareKey::Text(Text::new(text)))
                } else {
                    Err(LiteralKey::LongText)
                }
            }
            Literal::Number(_) | Literal::Yes(_) | Literal::Null => Err(LiteralKey::NoMatch),
        },
        Type::Id(_) | Type::ForeignId(_) | Type::User => match literal {
            Literal::Text(text) => Ok(BareKey::Id(OpaqueId::new(text.clone()))),
            Literal::Number(_) | Literal::Yes(_) | Literal::Null => Err(LiteralKey::NoMatch),
        },
        Type::Sum(_) => match literal {
            Literal::Text(text) => match Name::parse(text) {
                Ok(variant) => Ok(BareKey::SumUnit(variant)),
                Err(_) => Err(LiteralKey::Unindexed),
            },
            Literal::Number(_) | Literal::Yes(_) | Literal::Null => Err(LiteralKey::NoMatch),
        },
        Type::Blob | Type::Bytes | Type::Record(_) | Type::List(_) | Type::Set(_) | Type::Map(..) | Type::Principal => {
            Err(LiteralKey::NoMatch)
        }
    }
}

fn field_type_of(record: &Record, name: &str) -> Option<Type> {
    if let Some(ty) = Name::parse(name)
        .ok()
        .and_then(|parsed| record.field(&parsed))
        .map(|field| field.ty.clone())
    {
        return Some(ty);
    }
    (!says(name, word::ID) && is_indexed(record, name).is_ok()).then_some(Type::Time)
}

fn optional_none_key(ty: &Type) -> Option<ScalarKey> {
    let none_val = ty.left_out_value()?;
    match classify_value(&none_val) {
        IndexedValue::Key(key) => Some(key),
        IndexedValue::LongText | IndexedValue::NotScalar => None,
    }
}

fn key_for_literal(record: &Record, field: &str, literal: &Literal) -> LiteralKey {
    let Some(ty) = field_type_of(record, field) else {
        return LiteralKey::Unindexed;
    };
    if let Some(inner) = ty.optional_inner() {
        if matches!(literal, Literal::Null) {
            return optional_none_key(&ty).map_or(LiteralKey::Unindexed, LiteralKey::Key);
        }
        let Some(some_variant) = ty.optional_some_variant() else {
            return LiteralKey::Unindexed;
        };
        return match bare_key_for_literal(inner, literal) {
            Ok(bare) => LiteralKey::Key(ScalarKey::Sum(some_variant, Some(Box::new(bare)))),
            Err(other) => other,
        };
    }
    if matches!(literal, Literal::Null) {
        return LiteralKey::NoMatch;
    }
    match bare_key_for_literal(&ty, literal) {
        Ok(BareKey::Bool(yes)) => LiteralKey::Key(ScalarKey::Bool(yes)),
        Ok(BareKey::Int(number)) => LiteralKey::Key(ScalarKey::Int(number)),
        Ok(BareKey::Text(text)) => LiteralKey::Key(ScalarKey::Text(text)),
        Ok(BareKey::SumUnit(variant)) => LiteralKey::Key(ScalarKey::Sum(variant, None)),
        Ok(BareKey::Id(id)) => LiteralKey::Key(ScalarKey::Id(id)),
        Err(other) => other,
    }
}

/// Whether a record missing `field_name` from its stored map (e.g. a field added in a newer bundle with `initial`)
/// would match `filter` after `under_this_bundle_fields` supplies its initial value.
fn missing_matches_filter(record: &Record, field_name: &Name, filter: &Filter) -> bool {
    let mut synthetic = BTreeMap::new();
    if let Some(initial) = record.field(field_name).and_then(|field| field.initial.as_ref()) {
        synthetic.insert(field_name.clone(), initial.clone());
    }
    filter.holds(record, "", &synthetic)
}

/// Returns `true` when `matched` is at least half of `total` (non-empty), so copying those ids into a `BTreeSet`
/// and doing random lookups is slower than streaming the primary/order B-tree directly.
fn is_too_broad(matched: usize, total: usize) -> bool {
    matched > 0 && matched >= total.saturating_sub(matched)
}

fn narrow_or_unconverted(unconverted: &BTreeSet<OpaqueId>, total: usize) -> Option<BTreeSet<OpaqueId>> {
    (!is_too_broad(unconverted.len(), total)).then(|| unconverted.clone())
}

/// Uses [`IndexView::by_field`] (and [`IndexView::copies`] for `id`) to narrow a filter to a guaranteed superset of
/// matching record ids in O(log N + M), or returns `None` when the filter is non-selective (`contains`, `ne`, `not`,
/// `eq null`, `in (null, ...)`, matches at least half the set, or matches missing records). Exact [`Filter::holds`]
/// still runs post-authorization on every row (S-READ-02).
fn plan_filter_ids(
    view: &IndexView,
    record: &Record,
    filter: &Filter,
    unconverted: &BTreeSet<OpaqueId>,
    caps: Caps,
) -> Option<BTreeSet<OpaqueId>> {
    let of_type = view.copies.get(&record.name)?;
    let total = of_type.len();
    let inline_prefix = usize::try_from(INDEX_INLINE_VALUE_BYTES.under(caps).value().0).unwrap_or(usize::MAX) >> 1;
    match filter {
        Filter::Every(all) => {
            let mut sets: Vec<BTreeSet<OpaqueId>> = all
                .iter()
                .filter_map(|one| plan_filter_ids(view, record, one, unconverted, caps))
                .collect();
            if sets.is_empty() {
                return None;
            }
            sets.sort_by_key(BTreeSet::len);
            let mut rest = sets.into_iter();
            let mut acc = rest.next()?;
            for other in rest {
                if acc.is_empty() {
                    break;
                }
                acc.retain(|id| other.contains(id));
            }
            Some(acc)
        }
        Filter::Either(all) => {
            let mut out = BTreeSet::new();
            for one in all {
                let branch = plan_filter_ids(view, record, one, unconverted, caps)?;
                out.extend(branch);
                if is_too_broad(out.len(), total) {
                    return None;
                }
            }
            Some(out)
        }
        Filter::Not(_) | Filter::Search { .. } => None,
        Filter::Compare {
            field,
            compared,
            literal,
        } => {
            if *compared == Compared::Ne || (*compared == Compared::Eq && matches!(literal, Literal::Null)) {
                return None;
            }
            if says(field, word::ID) {
                let Literal::Text(text) = literal else {
                    return Some(BTreeSet::new());
                };
                let target = OpaqueId::new(text.clone());
                if *compared == Compared::Eq {
                    return Some(of_type.contains_key(&target).then_some(target).into_iter().collect());
                }
                let range = match compared {
                    Compared::Gt => of_type.range((Bound::Excluded(target), Bound::Unbounded)),
                    Compared::Ge => of_type.range((Bound::Included(target), Bound::Unbounded)),
                    Compared::Lt => of_type.range((Bound::Unbounded, Bound::Excluded(target))),
                    Compared::Le => of_type.range((Bound::Unbounded, Bound::Included(target))),
                    Compared::Eq | Compared::Ne => return None,
                };
                let mut out = BTreeSet::new();
                for (id, _) in range {
                    out.insert(id.clone());
                    if is_too_broad(out.len(), total) {
                        return None;
                    }
                }
                return Some(out);
            }
            let field_name = Name::parse(field).ok()?;
            let fi = view.by_field.get(&record.name).and_then(|m| m.get(&field_name));
            let has_missing = fi.map_or(!of_type.is_empty(), |fi| fi.total_tracked() < total);
            if has_missing && missing_matches_filter(record, &field_name, filter) {
                return None;
            }
            match key_for_literal(record, field, literal) {
                LiteralKey::Unindexed => None,
                LiteralKey::NoMatch => narrow_or_unconverted(unconverted, total),
                LiteralKey::LongText => {
                    if *compared != Compared::Eq {
                        return None;
                    }
                    let mut out = narrow_or_unconverted(unconverted, total)?;
                    if let Some(fi) = fi {
                        if is_too_broad(fi.long_text.len().saturating_add(out.len()), total) {
                            return None;
                        }
                        out.extend(fi.long_text.iter().cloned());
                    }
                    Some(out)
                }
                LiteralKey::Key(key) => {
                    let Some(fi) = fi else {
                        return narrow_or_unconverted(unconverted, total);
                    };
                    if *compared == Compared::Eq {
                        let may_be_toasted = matches!(literal, Literal::Text(text) if text.len() > inline_prefix);
                        let matched = fi.entries.get(&key).map_or(0, KeyBucket::len);
                        let extra = if may_be_toasted { fi.long_text.len() } else { 0 };
                        if is_too_broad(matched.saturating_add(extra).saturating_add(unconverted.len()), total) {
                            return None;
                        }
                        let mut out = unconverted.clone();
                        if let Some(bucket) = fi.entries.get(&key) {
                            bucket.extend_into(&mut out);
                        }
                        if may_be_toasted {
                            out.extend(fi.long_text.iter().cloned());
                        }
                        return Some(out);
                    }
                    if matches!(literal, Literal::Null) {
                        return narrow_or_unconverted(unconverted, total);
                    }
                    let opt_lower = field_type_of(record, field)
                        .filter(|ty| ty.optional_inner().is_some())
                        .and_then(|ty| optional_none_key(&ty))
                        .map_or(Bound::Unbounded, Bound::Excluded);
                    let range = match compared {
                        Compared::Gt => fi.entries.range((Bound::Excluded(key), Bound::Unbounded)),
                        Compared::Ge => fi.entries.range((Bound::Included(key), Bound::Unbounded)),
                        Compared::Lt => fi.entries.range((opt_lower, Bound::Excluded(key))),
                        Compared::Le => fi.entries.range((opt_lower, Bound::Included(key))),
                        Compared::Eq | Compared::Ne => return None,
                    };
                    let mut out = narrow_or_unconverted(unconverted, total)?;
                    for (_, bucket) in range {
                        if is_too_broad(out.len().saturating_add(bucket.len()), total) {
                            return None;
                        }
                        bucket.extend_into(&mut out);
                    }
                    if is_too_broad(out.len().saturating_add(fi.long_text.len()), total) {
                        return None;
                    }
                    out.extend(fi.long_text.iter().cloned());
                    Some(out)
                }
            }
        }
        Filter::Within { field, among } => {
            if among.is_empty() {
                return Some(BTreeSet::new());
            }
            if among.iter().any(|literal| matches!(literal, Literal::Null)) {
                return None;
            }
            if says(field, word::ID) {
                let mut out = BTreeSet::new();
                for literal in among {
                    if let Literal::Text(text) = literal {
                        let target = OpaqueId::new(text.clone());
                        if of_type.contains_key(&target) {
                            out.insert(target);
                        }
                    }
                }
                return (!is_too_broad(out.len(), total)).then_some(out);
            }
            let field_name = Name::parse(field).ok()?;
            let fi = view.by_field.get(&record.name).and_then(|m| m.get(&field_name));
            let has_missing = fi.map_or(!of_type.is_empty(), |fi| fi.total_tracked() < total);
            if has_missing && missing_matches_filter(record, &field_name, filter) {
                return None;
            }
            let mut out = narrow_or_unconverted(unconverted, total)?;
            for literal in among {
                match key_for_literal(record, field, literal) {
                    LiteralKey::Key(key) => {
                        if let Some(bucket) = fi.and_then(|fi| fi.entries.get(&key)) {
                            if is_too_broad(out.len().saturating_add(bucket.len()), total) {
                                return None;
                            }
                            bucket.extend_into(&mut out);
                        }
                        if matches!(literal, Literal::Text(text) if text.len() > inline_prefix)
                            && let Some(fi) = fi
                        {
                            if is_too_broad(out.len().saturating_add(fi.long_text.len()), total) {
                                return None;
                            }
                            out.extend(fi.long_text.iter().cloned());
                        }
                    }
                    LiteralKey::LongText => {
                        if let Some(fi) = fi {
                            if is_too_broad(out.len().saturating_add(fi.long_text.len()), total) {
                                return None;
                            }
                            out.extend(fi.long_text.iter().cloned());
                        }
                    }
                    LiteralKey::NoMatch => {}
                    LiteralKey::Unindexed => return None,
                }
            }
            Some(out)
        }
    }
}

struct StreamView<'a> {
    app: &'a App,
    view: &'a IndexView,
    record: &'a Record,
    pinned: &'a BTreeSet<(Name, Name)>,
}

struct StreamAsk<'a> {
    order: &'a [(String, bool)],
    filter: Option<&'a Filter>,
    after: Option<&'a (Vec<Option<Value>>, String)>,
    top: usize,
    select: &'a [String],
    caps: Caps,
}

struct StreamCaller<'a> {
    principal: &'a Principal,
    read_as: (&'a Time, &'a Principal),
    at: ReadAt<'a>,
    under: Option<&'a crate::read::UnderPolicy>,
}

type StreamPage = (Vec<ListedRow>, Option<Vec<u8>>);

enum Step {
    Continue,
    Stop,
}

enum DirRange<'a, K, V> {
    Forward(alloc::collections::btree_map::Range<'a, K, V>),
    Backward(core::iter::Rev<alloc::collections::btree_map::Range<'a, K, V>>),
}

impl<'a, K, V> Iterator for DirRange<'a, K, V> {
    type Item = (&'a K, &'a V);

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Forward(iter) => iter.next(),
            Self::Backward(iter) => iter.next(),
        }
    }
}

struct ShortStream<'a> {
    buckets: DirRange<'a, ScalarKey, KeyBucket>,
    current_ids: Option<BucketIter<'a>>,
    skip_id_at: Option<(ScalarKey, OpaqueId)>,
}

impl<'a> Iterator for ShortStream<'a> {
    type Item = &'a OpaqueId;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(ids) = self.current_ids.as_mut()
                && let Some(id) = ids.next()
            {
                return Some(id);
            }
            let (key, bucket) = self.buckets.next()?;
            let after = self
                .skip_id_at
                .as_ref()
                .filter(|(cursor_key, _)| key == cursor_key)
                .map(|(_, cursor_id)| cursor_id);
            self.current_ids = Some(bucket.iter_after(after));
        }
    }
}

struct PageCollector<'a> {
    sv: StreamView<'a>,
    ask: StreamAsk<'a>,
    caller: StreamCaller<'a>,
    rows: Vec<ListedRow>,
    next: Option<Vec<u8>>,
    walked: usize,
    hydrated_rows: usize,
    hit_scan_limit: bool,
    hit_toast_limit: bool,
    last_walked: Option<(Vec<Option<Value>>, OpaqueId)>,
}

impl<'a> PageCollector<'a> {
    fn new(sv: StreamView<'a>, ask: StreamAsk<'a>, caller: StreamCaller<'a>) -> Self {
        Self {
            sv,
            ask,
            caller,
            rows: Vec::new(),
            next: None,
            walked: 0,
            hydrated_rows: 0,
            hit_scan_limit: false,
            hit_toast_limit: false,
            last_walked: None,
        }
    }

    fn push_candidate(
        &mut self,
        id: &OpaqueId,
        cand_key: Vec<Option<Value>>,
        held_copy: &'a HeldCopy,
    ) -> Result<Step, MachineError> {
        let past_cursor = self.ask.after.is_none_or(|(after_key, after_id)| {
            ordered(self.ask.order, (&cand_key, id.as_str()), (after_key, after_id)) == Ordering::Greater
        });
        if !past_cursor {
            return Ok(Step::Continue);
        }
        if self.walked >= index_scan_cap() {
            if let Some((last_key, last_id)) = self.last_walked.take() {
                self.next = Some(cursor_of(&last_key, last_id.as_str())?);
                self.hit_scan_limit = true;
            }
            return Ok(Step::Stop);
        }
        self.walked = self.walked.saturating_add(1);
        self.last_walked = Some((cand_key.clone(), id.clone()));

        let (stored, held_source) = held_copy;
        let forced =
            self.sv
                .view
                .needs_forced_hydration(self.sv.app, &self.sv.record.name, held_source, self.sv.pinned);
        let fields_as_is = !forced
            && self.sv.record.fields.iter().all(|field| {
                field.initial.is_none() || stored.contains_key(&field.name) || held_source.omits(&field.name)
            });
        if fields_as_is
            && self
                .ask
                .filter
                .filter(|filter| filter.is_monotone_under_withholding())
                .is_some_and(|filter| {
                    filter.match_with_omitted(self.sv.record, id.as_str(), stored, &held_source.omitted)
                        == FilterMatch::No
                })
        {
            return Ok(Step::Continue);
        }
        let stored_copy = self.sv.view.stored(
            self.sv.app,
            &self.sv.record.name,
            id,
            Some(held_copy),
            self.caller.read_as,
            self.sv.pinned,
        )?;
        let (mut row, filter_match) = match stored_copy {
            Some(StoredCopy::Ready {
                stored: stored_rec,
                source,
                placeholders,
            }) => {
                let Some(row) = authorized_read(
                    stored_rec,
                    source,
                    &placeholders,
                    self.caller.principal,
                    self.caller.at,
                    self.caller.under,
                ) else {
                    return Ok(Step::Continue);
                };
                let filter_match = match self.ask.filter {
                    Some(filter) => {
                        let permitted = source.permitted_omitted(&row.omitted);
                        filter.match_with_omitted(self.sv.record, &row.id, &row.fields, &permitted)
                    }
                    None => FilterMatch::Yes,
                };
                (row, filter_match)
            }
            Some(StoredCopy::ForceHydrate { id, source }) => (
                forced_hydrate_row(self.sv.record, &id, source),
                FilterMatch::NeedsHydration,
            ),
            None => return Ok(Step::Continue),
        };
        if filter_match == FilterMatch::No {
            return Ok(Step::Continue);
        }
        if filter_match == FilterMatch::Yes && !self.ask.select.is_empty() && !row.fields.is_empty() {
            row.omitted
                .retain(|field| self.ask.select.iter().any(|wanted| wanted == field.as_str()));
        }
        let needs_hydrate = row.needs_hydration(self.ask.select) || filter_match == FilterMatch::NeedsHydration;
        if filter_match == FilterMatch::Yes {
            row.keep_selected(self.ask.select);
        }
        let toast_full = if needs_hydrate {
            self.hydrated_rows = self.hydrated_rows.saturating_add(1);
            let toast_rows = usize::try_from(INDEX_HYDRATE_ACTORS.under(self.ask.caps).value().0).unwrap_or(usize::MAX);
            self.hydrated_rows >= toast_rows
        } else {
            false
        };
        let page_full = self.rows.len().saturating_add(1) == self.ask.top;
        if page_full || toast_full {
            self.next = Some(cursor_of(&cand_key, &row.id)?);
            if toast_full && !page_full {
                self.hit_toast_limit = true;
            }
            self.rows.push(row);
            return Ok(Step::Stop);
        }
        self.rows.push(row);
        Ok(Step::Continue)
    }

    fn finish(mut self) -> StreamPage {
        if self.rows.len() < self.ask.top && !self.hit_scan_limit && !self.hit_toast_limit {
            self.next = None;
        }
        (self.rows, self.next)
    }
}

fn order_key_of(
    sv: &StreamView<'_>,
    id: &OpaqueId,
    (stored, source): &HeldCopy,
    order: &[(String, bool)],
    read_as: (&Time, &Principal),
) -> Result<Vec<Option<Value>>, MachineError> {
    if order.is_empty() {
        return Ok(Vec::new());
    }
    let forced = sv
        .view
        .needs_forced_hydration(sv.app, &sv.record.name, source, sv.pinned);
    let fields_as_is = forced
        || sv
            .record
            .fields
            .iter()
            .all(|field| field.initial.is_none() || stored.contains_key(&field.name) || source.omits(&field.name));
    if fields_as_is {
        Ok(order
            .iter()
            .map(|(field, _)| order_field_value(sv.record, id.as_str(), stored, source, field))
            .collect())
    } else {
        let fields = sv
            .view
            .as_read(sv.app, (&sv.record.name, id), stored.clone(), source, read_as)?;
        Ok(order
            .iter()
            .map(|(field, _)| order_field_value(sv.record, id.as_str(), &fields, source, field))
            .collect())
    }
}

fn bucket_range<'a>(
    entries: &'a BTreeMap<ScalarKey, KeyBucket>,
    down: bool,
    cursor_key: Option<ScalarKey>,
) -> DirRange<'a, ScalarKey, KeyBucket> {
    match (down, cursor_key) {
        (false, None) => DirRange::Forward(entries.range(..)),
        (true, None) => DirRange::Backward(entries.range(..).rev()),
        (false, Some(ck)) => DirRange::Forward(entries.range((Bound::Included(ck), Bound::Unbounded))),
        (true, Some(ck)) => DirRange::Backward(entries.range((Bound::Unbounded, Bound::Included(ck))).rev()),
    }
}

/// Single-pass count of records matching `filter` through the read authorization for `$top=0&$count=true`, avoiding
/// `Vec<Candidate>`, duplicate `as_read` passes, and `ListedRow` allocations while reading every record through
/// [`IndexView::stored`] and [`AuthorizedRead::mint`].
fn count_matching(
    sv: StreamView<'_>,
    planned_ids: Option<&BTreeSet<OpaqueId>>,
    filter: Option<&Filter>,
    caller: StreamCaller<'_>,
) -> Result<u64, MachineError> {
    let Some(of_type) = sv.view.copies.get(&sv.record.name) else {
        return Ok(0);
    };
    let pre_filter = filter.filter(|filter| filter.is_monotone_under_withholding());
    let has_converters = !sv.app.converters.is_empty();
    let has_initials = sv.record.fields.iter().any(|field| field.initial.is_some());
    let mut count = 0_u64;
    let mut visit = |id: &OpaqueId, held_copy: &HeldCopy| -> Result<(), MachineError> {
        let (stored, source) = held_copy;
        let forced = sv
            .view
            .needs_forced_hydration(sv.app, &sv.record.name, source, sv.pinned);
        if let Some(pre) = pre_filter
            && !forced
        {
            let as_is = (!has_converters || converter_of(sv.app, &sv.record.name, &source.bundle).is_none())
                && (!has_initials
                    || sv.record.fields.iter().all(|field| {
                        field.initial.is_none() || stored.contains_key(&field.name) || source.omits(&field.name)
                    }));
            if as_is && pre.match_with_omitted(sv.record, id.as_str(), stored, &source.omitted) == FilterMatch::No {
                return Ok(());
            }
        }
        match sv
            .view
            .stored(sv.app, &sv.record.name, id, Some(held_copy), caller.read_as, sv.pinned)?
        {
            Some(StoredCopy::Ready {
                stored: stored_rec,
                source,
                placeholders,
            }) => {
                if let Some(row) = authorized_read(
                    stored_rec,
                    source,
                    &placeholders,
                    caller.principal,
                    caller.at,
                    caller.under,
                ) {
                    let filter_match = match filter {
                        Some(filter) => {
                            let permitted = source.permitted_omitted(&row.omitted);
                            filter.match_with_omitted(sv.record, id.as_str(), &row.fields, &permitted)
                        }
                        None => FilterMatch::Yes,
                    };
                    match filter_match {
                        FilterMatch::Yes => count = count.saturating_add(1),
                        FilterMatch::No => {}
                        FilterMatch::NeedsHydration => {
                            return Err(MachineError(String::from(
                                "exact count requires actor hydration for out-of-line filter",
                            )));
                        }
                    }
                }
            }
            Some(StoredCopy::ForceHydrate { .. }) => {
                return Err(MachineError(String::from(
                    "exact count requires actor hydration after a deploy",
                )));
            }
            None => {}
        }
        Ok(())
    };
    match planned_ids {
        Some(ids) => {
            for id in ids {
                if let Some(held_copy) = of_type.get(id) {
                    visit(id, held_copy)?;
                }
            }
        }
        None => {
            for (id, held_copy) in of_type {
                visit(id, held_copy)?;
            }
        }
    }
    Ok(count)
}

/// Streams one paginated page directly from the primary `id` map or secondary scalar B-tree in O(log N + top)
/// (bounded by `INDEX_SCAN_ROWS`), avoiding full-set materialization and sorting whenever possible.
/// Returns `Ok(None)` to fall back to `candidates_of` for converter-pending records, missing-field evolution, or
/// non-matching cursors.
fn stream_ordered_page(
    sv: StreamView<'_>,
    ask: StreamAsk<'_>,
    caller: StreamCaller<'_>,
    unconverted: &BTreeSet<OpaqueId>,
) -> Result<Option<StreamPage>, MachineError> {
    if !unconverted.is_empty() {
        return Ok(None);
    }
    if let Some((after_key, _)) = ask.after
        && after_key.len() != ask.order.len()
    {
        return Ok(None);
    }
    let Some(of_type) = sv.view.copies.get(&sv.record.name) else {
        return Ok(Some((Vec::new(), None)));
    };

    // Case 1: default `id` order or `$orderby=id ...` — stream directly from `of_type`.
    let primary = ask.order.first();
    if primary.is_none_or(|(field, _)| says(field, word::ID)) {
        let down = primary.is_some_and(|(_, down)| *down);
        let range = match ask.after {
            None => {
                if down {
                    DirRange::Backward(of_type.range(..).rev())
                } else {
                    DirRange::Forward(of_type.range(..))
                }
            }
            Some((_, after_id)) if ask.order.is_empty() => {
                DirRange::Forward(of_type.range((Bound::Excluded(OpaqueId::new(after_id.clone())), Bound::Unbounded)))
            }
            Some((after_key, _)) => {
                let Some(Value::Text(text)) = after_key.first().and_then(Option::as_ref) else {
                    return Ok(None);
                };
                let target = OpaqueId::new(text.as_str().to_string());
                if down {
                    DirRange::Backward(of_type.range((Bound::Unbounded, Bound::Included(target))).rev())
                } else {
                    DirRange::Forward(of_type.range((Bound::Included(target), Bound::Unbounded)))
                }
            }
        };
        let mut collector = PageCollector::new(sv, ask, caller);
        for (id, held_copy) in range {
            let cand_key = order_key_of(
                &collector.sv,
                id,
                held_copy,
                collector.ask.order,
                collector.caller.read_as,
            )?;
            if matches!(collector.push_candidate(id, cand_key, held_copy)?, Step::Stop) {
                break;
            }
        }
        return Ok(Some(collector.finish()));
    }

    let Some((primary_str, down)) = primary else {
        return Ok(None);
    };
    let down = *down;
    let Ok(primary_name) = Name::parse(primary_str) else {
        return Ok(None);
    };
    let fi = sv.view.by_field.get(&sv.record.name).and_then(|m| m.get(&primary_name));
    let has_missing = fi.map_or(!of_type.is_empty(), |fi| fi.total_tracked() < of_type.len());
    if has_missing {
        return Ok(None);
    }
    let Some(fi) = fi else {
        return Ok(Some((Vec::new(), None)));
    };

    let cursor_start: Option<ScalarKey> = match ask.after {
        None => None,
        Some((after_key, _)) => match after_key.first().and_then(Option::as_ref).and_then(classify_search_key) {
            Some(key) => Some(key),
            None => return Ok(None),
        },
    };

    // Case 2: single-field scalar `$orderby` (including `created`/`updated`) with 2-way merge for any `long_text`.
    if ask.order.len() == 1 {
        let skip_id_at = ask
            .after
            .and_then(|(_, after_id)| cursor_start.clone().map(|ck| (ck, OpaqueId::new(after_id.clone()))));
        let mut short = ShortStream {
            buckets: bucket_range(&fi.entries, down, cursor_start),
            current_ids: None,
            skip_id_at,
        }
        .peekable();
        let mut long_sorted: Vec<(Option<Value>, OpaqueId)> = Vec::new();
        for id in &fi.long_text {
            let Some((stored, source)) = of_type.get(id) else {
                continue;
            };
            let val = order_field_value(sv.record, id.as_str(), stored, source, primary_str);
            if let Some((after_key, after_id)) = ask.after
                && ordered(
                    ask.order,
                    (core::slice::from_ref(&val), id.as_str()),
                    (after_key, after_id),
                ) != Ordering::Greater
            {
                continue;
            }
            long_sorted.push((val, id.clone()));
        }
        if long_sorted.len() > 1 {
            long_sorted.sort_by(|one, other| {
                ordered(
                    ask.order,
                    (core::slice::from_ref(&one.0), one.1.as_str()),
                    (core::slice::from_ref(&other.0), other.1.as_str()),
                )
            });
        }
        let mut long_idx = 0_usize;
        let mut collector = PageCollector::new(sv, ask, caller);
        loop {
            let short_peek = short.peek().copied();
            let long_peek = long_sorted.get(long_idx);
            let pick_long = match (short_peek, long_peek) {
                (None, None) => break,
                (None, Some(_)) => true,
                (Some(_), None) => false,
                (Some(short_id), Some((long_val, long_id))) => {
                    let short_val = of_type
                        .get(short_id)
                        .and_then(|(stored, _)| stored.get(&primary_name).cloned());
                    ordered(
                        collector.ask.order,
                        (core::slice::from_ref(long_val), long_id.as_str()),
                        (&[short_val], short_id.as_str()),
                    ) == Ordering::Less
                }
            };
            let (id, val, held_copy) = if pick_long {
                let Some((long_val, long_id)) = long_sorted.get(long_idx) else {
                    break;
                };
                long_idx = long_idx.saturating_add(1);
                let Some(held_copy) = of_type.get(long_id) else {
                    continue;
                };
                (long_id, long_val.clone(), held_copy)
            } else {
                let Some(short_id) = short.next() else {
                    break;
                };
                let Some(held_copy) = of_type.get(short_id) else {
                    continue;
                };
                (short_id, held_copy.0.get(&primary_name).cloned(), held_copy)
            };
            if matches!(collector.push_candidate(id, vec![val], held_copy)?, Step::Stop) {
                break;
            }
        }
        return Ok(Some(collector.finish()));
    }

    // Case 3: multi-field `$orderby` — stream one primary scalar bucket at a time when `long_text` is empty.
    if !fi.long_text.is_empty() {
        return Ok(None);
    }
    let buckets = bucket_range(&fi.entries, down, cursor_start);
    let mut collector = PageCollector::new(sv, ask, caller);
    'buckets: for (_, ids) in buckets {
        let mut bucket: Vec<Candidate> = Vec::with_capacity(ids.len());
        for id in ids.iter_after(None) {
            let Some(held_copy) = of_type.get(id) else {
                continue;
            };
            let key = order_key_of(
                &collector.sv,
                id,
                held_copy,
                collector.ask.order,
                collector.caller.read_as,
            )?;
            bucket.push(Candidate { key, id: id.clone() });
        }
        if bucket.len() > 1 {
            bucket.sort_by(|one, other| {
                ordered(
                    collector.ask.order,
                    (&one.key, one.id.as_str()),
                    (&other.key, other.id.as_str()),
                )
            });
        }
        for cand in bucket {
            let Some(held_copy) = of_type.get(&cand.id) else {
                continue;
            };
            if matches!(collector.push_candidate(&cand.id, cand.key, held_copy)?, Step::Stop) {
                break 'buckets;
            }
        }
    }
    Ok(Some(collector.finish()))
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

/// Every row under `prefix` whose key is below `end`, taken out a page at a time from the first: the kernel's one call of
/// the store's delete. A checkpoint takes out the log and checkpoints before it with it before its own row goes in, so
/// the rows it takes out give it their room in a database at its cap: an app's index at once, whose checkpoints are its
/// commits, and a record actor's as its trim says (`trim::at_checkpoint`, `trim::when_held`).
///
/// A page, not a row: the store checks each list against every row the prefix holds, so a list per row made taking out
/// a long log quadratic. A record due its first checkpoint after 51,747 commits on 4 Dec, spent minutes
/// of one core and 160 GB of reads in this loop.
pub(super) fn taken_out_before(prefix: &[u8], end: &[u8], txn: &mut impl Txn) -> Result<(), MachineError> {
    // Rows read at once: enough that a long log takes few lists, few enough that a page stays small in memory.
    const PAGE: usize = 1024;
    loop {
        let before: Vec<Vec<u8>> = txn
            .list(prefix, b"", PAGE)?
            .into_iter()
            .map(|(key, _)| key)
            .take_while(|key| key.as_slice() < end)
            .collect();
        for key in &before {
            txn.delete(key)?;
        }
        // A page short of full, by the prefix's end or by `end`, is the last.
        if before.len() < PAGE {
            return Ok(());
        }
    }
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

/// Whether an actor's bare name (`<Set>-<id>`) belongs to root record type `root`.
fn of_root_type(root: &Name, actor: &str) -> bool {
    actor.split_once('-').is_some_and(|(set, _)| set == root.as_str())
}

/// Whether an actor's name, as encoded by `actor_name` (`<Set>-<id>`), names one of the app's record
/// types, so its index keeps copies of what it holds; the app's control, registry and index actors are named otherwise.
fn of_a_record_type(app: &temper_ir::kinds::App, actor: &str) -> bool {
    if is_index_actor_name(actor) && app_supports_per_record_indexes(app) {
        return false;
    }
    actor
        .split_once('-')
        .and_then(|(set, _)| Name::parse(set).ok())
        .is_some_and(|set| app.record(&set).is_some())
}

/// Whether this run is an app-wide or per-record-type index actor's, by the name the runtime holds it under.
#[must_use]
pub fn is_index_actor(running: Option<&RunningScope>) -> bool {
    matches!(running, Some(RunningScope::Actor(actor)) if is_index_actor_name(actor.scope().actor().as_str()))
}
