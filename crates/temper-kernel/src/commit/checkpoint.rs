//! A record actor's checkpoint (S-LOG-10): the fold of its log as of one commit, kept as a read-model row beside the log
//! (`read_models::checkpoint_key`), from which a fold of the log starts instead of its first commit. Every commit of the
//! actor's that is due one (`checkpoint_due`, the rule an app's index keeps too) stores it in its own transaction and,
//! before its own row goes in, takes out every commit before it, so the log holds at most about 1 + 10 checkpoints and
//! its last commit, and a move folds that and no more. On 26 November a world actor wrote 4,023 commits in
//! 18 hours, each with its whole 120-180 KiB record, until its database reached `ACTOR_DATABASE` and every move on it
//! failed; and each move folded all of it (DST-FINDINGS 300).
//!
//! It holds all the fold keeps: each record and the position that last wrote it, with the bundle that wrote it, so a
//! converter of the bundle it is read under takes it as a fold from the first commit would; the timers armed; the dedup
//! entries still inside the one 30-day window, so a repeat of a key whose commit was taken out is still answered from
//! its first receipt (S-COMMIT-03); what its commits say of claims; and the intents, messages, outside effects and module
//! calls with no end yet. A fold from it and the commits after it is the fold of the whole log. What the commits taken
//! out held stays in the store's files of the transactions that wrote them, which the runtime keeps; history reads say
//! where the log now starts (S-READ-05).

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

use temper_ir::encoding::write_u64;
use temper_ir::errors::InputError;
use temper_ir::kinds::App;
use temper_ir::limits::Caps;
use temper_ir::values::{Name, OpaqueId, Time, Value};

use super::{
    ArmedFire, ArmedTimer, CommitKey, CommitRecord, LogSoFar, MadeAs, RefusedFor, converter_of, delivery::Pending,
    under_this_bundle_fields,
};
use crate::caller::CauseStanding;
use crate::chain::chain_head;
use crate::claims::ClaimsSoFar;
use crate::dedup::{DedupEntry, Settled, bucket_of, window_opens};
use crate::effects::EffectsSoFar;
use crate::log::{Reader, malformed, put_bytes, put_list, put_option, put_text, read_value, write, write_value};
use crate::module_call::CallsSoFar;
use crate::read_models::dedup_bucket_key;
use crate::{MachineError, Txn};

/// The checkpoint a log that starts at its first commit keeps at the last of these commits, in order, folding from the
/// first: what a check compares an actor's stored checkpoint row with, so the row is what folding the log gives and no
/// second journal beside it (S-LOG-04).
pub fn checkpoint_of(app: &App, commits: &[CommitRecord]) -> Result<Vec<u8>, MachineError> {
    let (log, last) = folded(app, commits)?;
    let row = log.checkpoint_row(&last.commit_time, Inline::None, |position| head_in(commits, position))?;
    row.map_err(no_head)
}

/// The dedup buckets the checkpoint a log that starts at its first commit keeps at the last of these commits writes,
/// under the profile `caps` its node runs under, with no bucket row before it, each by its number with its row: what a
/// check compares an actor's stored bucket rows with, so they are what folding the log gives (S-LOG-04). None in a
/// release that keeps its entries inline.
pub fn dedup_buckets_of(
    (app, caps): (&App, Caps),
    commits: &[CommitRecord],
) -> Result<Vec<(u64, Vec<u8>)>, MachineError> {
    dedup_buckets_after((app, caps), None, commits, |_| Ok(None))
}

/// The same from `checkpoint`, the row of the checkpoint at the commit before the first of these if the log has one,
/// with `existing` giving each bucket's row before them: what every checkpoint after an actor's first writes, merging
/// into its buckets' rows, so a check can fold a log in two checkpoints and compare what they leave with one fold.
pub fn dedup_buckets_after(
    (app, caps): (&App, Caps),
    checkpoint: Option<&[u8]>,
    commits: &[CommitRecord],
    existing: impl FnMut(u64) -> Result<Option<Vec<u8>>, MachineError>,
) -> Result<Vec<(u64, Vec<u8>)>, MachineError> {
    let mut log = checkpoint.map_or_else(|| Ok(LogSoFar::default()), |row| LogSoFar::from_checkpoint(app, row))?;
    for commit in commits {
        log.fold_commit(app, commit)?;
    }
    let last = commits.last().ok_or_else(no_commit)?;
    let rows = log.bucket_rows(&last.commit_time, caps, |position| head_in(commits, position), existing)?;
    rows.map_err(no_head)
}

/// The fold of these commits from the first, and the last of them.
fn folded<'a>(app: &App, commits: &'a [CommitRecord]) -> Result<(LogSoFar, &'a CommitRecord), MachineError> {
    let mut log = LogSoFar::default();
    for commit in commits {
        log.fold_commit(app, commit)?;
    }
    Ok((log, commits.last().ok_or_else(no_commit)?))
}

/// The chain head at this position, from the commit among these that holds it, if one does.
fn head_in(commits: &[CommitRecord], position: u64) -> Result<Option<Vec<u8>>, MachineError> {
    let at = commits.iter().find(|commit| commit.position == position);
    at.map(|commit| commit.to_row().map(|row| chain_head(&commit.previous_hash, &row)))
        .transpose()
}

/// A checkpoint row read under this bundle and written again with no log beside it: the row itself, if each part of
/// it reads back whole, the chain heads of its dedup entries among them, so the next release's rows read here.
pub fn checkpoint_again(app: &App, row: &[u8]) -> Result<Vec<u8>, MachineError> {
    let log = LogSoFar::from_checkpoint(app, row)?;
    let now = log.last_time.clone().ok_or_else(no_commit)?;
    log.checkpoint_row(&now, Inline::Kept, |_| Ok(None))?.map_err(no_head)
}

/// What a fold gives for a checkpoint or its buckets, or the position of a dedup entry whose chain head is in no row.
type OrNoHead<T> = Result<Result<T, u64>, MachineError>;

/// Whether a checkpoint row keeps the fold's dedup entries in itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Inline {
    /// Each entry that still answers, with its chain head: the form before dedup buckets, and a row read
    /// back as it was read.
    Kept,
    /// None: each is in its bucket's row.
    None,
}

/// Why a check's checkpoint is refused, never written with an empty head: a dedup entry's commit is in no log row
/// it can read and no checkpoint before it kept its head, so a repeat of that key could name no head (S-LOG-07).
fn no_head(position: u64) -> MachineError {
    MachineError(alloc::format!("no chain head for the dedup entry at {position}"))
}

/// The position a checkpoint row is the fold of the log at, read under this bundle, so a row of another form, or one
/// that doesn't read whole, is refused.
pub fn checkpoint_position(app: &App, row: &[u8]) -> Result<u64, MachineError> {
    let log = LogSoFar::from_checkpoint(app, row)?;
    log.next_position.checked_sub(1).ok_or_else(no_commit)
}

/// Why a checkpoint of a log with no commit is refused: it would be the fold of nothing.
fn no_commit() -> MachineError {
    MachineError(String::from("a checkpoint of no commit"))
}

/// The first thing in every checkpoint row: its form, so a row of another is refused and never read as this one. Form 3
/// keeps what each live arming's fire is made of, which the serve of a held app sets its row again from (S-EVOLVE-15);
/// form 2, which the release before wrote, is read too, its armings as ones that keep none. Form 2 keeps each piece of
/// pending work's cause's standing (log schema 7); form 1 is read too, its causes as ones that may not change apps.
const fn checkpoint_form() -> u8 {
    b'\x03'
}

/// What a checkpoint keeps of an arming's fire: its input, as one record, and who its commit's move was made as.
fn put_fire(fire: &ArmedFire, out: &mut Vec<u8>) -> Result<(), InputError> {
    write_value(&Value::Record(fire.input.clone().into()), out)?;
    write(&fire.made_as.principal, out)?;
    put_bytes(&fire.made_as.trace_context, out)?;
    fire.made_as.standing.put(out)
}

/// Reads what [`put_fire`] writes.
fn read_fire(reader: &mut Reader<'_>) -> Result<ArmedFire, InputError> {
    let Value::Record(input) = read_value(reader)? else {
        return Err(InputError::Malformed {
            reading: "an arming's input",
        });
    };
    Ok(ArmedFire {
        input: input.into_entries().into_iter().collect(),
        made_as: MadeAs {
            principal: reader.read()?,
            trace_context: reader.bytes()?,
            standing: CauseStanding::read(reader)?,
        },
    })
}

/// Which of the checkpoint forms this build reads a row was written in, as what the pieces of pending work keep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CheckpointForm {
    /// [`checkpoint_form`], this build's, or form 2, whose pending work it keeps as this one does.
    Ours,
    /// Form 1, before a cause's standing was kept.
    Before,
}

impl LogSoFar {
    /// The checkpoint of the log as this fold holds it, at its last commit, whose time is `now`: what a fold of the log
    /// from there needs, and of the dedup index only the entries that still answer then, each with the chain head at
    /// its commit, as the checkpoint this fold started from kept it or else as `head_of` reads it from the log; or the
    /// position of an entry whose head neither has, since a row with an empty head only looks valid.
    pub(super) fn checkpoint_row(
        &self,
        now: &Time,
        inline: Inline,
        mut head_of: impl FnMut(u64) -> Result<Option<Vec<u8>>, MachineError>,
    ) -> Result<Result<Vec<u8>, u64>, MachineError> {
        let opens = window_opens(now)?;
        let mut out = alloc::vec![checkpoint_form()];
        write_u64(self.next_position, &mut out);
        put_option(self.last_time.as_ref(), &mut out, write)?;
        put_option(self.own_name.as_ref(), &mut out, write)?;
        put_list(&self.wrote, &mut out, |((record, id), at), out| {
            write(record, out)?;
            write(id, out)?;
            write_u64(*at, out);
            let wrote_as = self.wrote_as.get(&(record.clone(), id.clone()));
            put_text(wrote_as.map_or("", |(bundle, _)| bundle.as_str()), out)?;
            // The fields its last commit wrote, and no start a bundle gave the rest: a fold from here fills those under
            // the bundle it is read under, as one from the first commit does.
            let mut fields = self.records.record(record, id).unwrap_or_default();
            fields.retain(|name, _| wrote_as.is_some_and(|(_, named)| named.contains(name)));
            write_value(&Value::Record(fields.into()), out)
        })?;
        // A timer is keyed by the record whose move armed it, when one did (sibling timers, log schema 6), and its name.
        put_list(self.timers.iter(), &mut out, |((record, name), armed), out| {
            put_option(record.as_ref(), out, |(record, id), out| {
                write(record, out)?;
                write(id, out)
            })?;
            write(name, out)?;
            write(&armed.due, out)?;
            write_u64(armed.armed_at, out);
            armed.key.put(out)?;
            put_option(armed.fire.as_ref(), out, put_fire)
        })?;
        // A release that writes dedup buckets keeps no entry here: each is in its bucket's row (`bucket_rows`), so the
        // checkpoint a move decodes stays the size of what the log holds and not of its keys.
        let answering = match inline {
            Inline::Kept => match self.answering_with_heads(&opens, &mut head_of)? {
                Ok(answering) => answering,
                Err(position) => return Ok(Err(position)),
            },
            Inline::None => Vec::new(),
        };
        put_list(answering, &mut out, |(entry, head), out| put_entry(entry, &head, out))?;
        self.claims.put(&mut out)?;
        put_list(self.pending.values(), &mut out, Pending::put)?;
        self.effects.put(&mut out)?;
        self.calls.put(&mut out)?;
        Ok(Ok(out))
    }

    /// The fold a checkpoint row holds, under this bundle: each record as a fold from the first commit would hold it read
    /// under it, with the fields it declares since and their first values, and each converter of it set again.
    pub(super) fn from_checkpoint(app: &App, row: &[u8]) -> Result<Self, MachineError> {
        let mut reader = Reader::over(row);
        // Form 2 is form 3 without what each arming's fire is made of.
        let (form, keeps_fires) = match reader.byte()? {
            3 => (CheckpointForm::Ours, true),
            2 => (CheckpointForm::Ours, false),
            1 => (CheckpointForm::Before, false),
            _ => {
                return Err(InputError::Malformed {
                    reading: "a checkpoint's form",
                }
                .into());
            }
        };
        let mut log = Self {
            next_position: reader.number()?,
            last_time: reader.optional(Reader::read)?,
            own_name: reader.optional(Reader::id)?,
            ..Self::default()
        };
        for _ in 0..reader.number()? {
            let record: Name = reader.name()?;
            let id: OpaqueId = reader.id()?;
            let at = reader.number()?;
            let bundle = reader.text()?;
            let Value::Record(fields) = read_value(&mut reader)? else {
                return Err(InputError::Malformed {
                    reading: "a checkpoint's record",
                }
                .into());
            };
            let fields: BTreeMap<Name, Value> = fields.into_entries().into_iter().collect();
            let named = fields.keys().cloned().collect();
            let fields = under_this_bundle_fields(app, &record, fields);
            let records = core::mem::take(&mut log.records);
            log.records = records.with_stored(&record, &id, fields);
            if let Some(place) = converter_of(app, &record, &bundle) {
                log.converts.insert((record.clone(), id.clone()), place);
            }
            log.wrote_as.insert((record.clone(), id.clone()), (bundle, named));
            log.wrote.insert((record, id), at);
        }
        for _ in 0..reader.number()? {
            let record = reader.optional(|reader| Ok((reader.name()?, reader.id()?)))?;
            let name: Name = reader.name()?;
            let armed = ArmedTimer {
                due: reader.read()?,
                armed_at: reader.number()?,
                key: CommitKey::read(&mut reader)?,
                fire: if keeps_fires { reader.optional(read_fire)? } else { None },
            };
            log.timers.insert((record, name), armed);
        }
        let seen = Arc::make_mut(&mut log.seen);
        for _ in 0..reader.number()? {
            let (entry, head) = read_entry(&mut reader)?;
            log.heads.insert(entry.position, head);
            seen.insert(entry.key.clone(), entry);
        }
        log.claims = ClaimsSoFar::read(&mut reader)?;
        for one in reader.many(|reader| Pending::read(reader, form))? {
            log.pending.insert(one.place(), one);
        }
        log.effects = EffectsSoFar::read(&mut reader, form)?;
        log.calls = CallsSoFar::read(&mut reader, form)?;
        reader.finished()?;
        Ok(log)
    }

    /// Each dedup entry that still answers once the window opens at `opens`, with the chain head at its commit, as the
    /// checkpoint this fold started from kept it or else as `head_of` reads it from the log; or the position of an
    /// entry whose head neither has, since a row with an empty head only looks valid.
    fn answering_with_heads(
        &self,
        opens: &Time,
        head_of: &mut impl FnMut(u64) -> Result<Option<Vec<u8>>, MachineError>,
    ) -> OrNoHead<Vec<(&DedupEntry, Vec<u8>)>> {
        let mut answering = Vec::new();
        for entry in self.seen.values().filter(|entry| entry.time >= *opens) {
            let head = self.heads.get(&entry.position).cloned();
            let Some(head) = head.map_or_else(|| head_of(entry.position), |head| Ok(Some(head)))? else {
                return Ok(Err(entry.position));
            };
            answering.push((entry, head));
        }
        Ok(Ok(answering))
    }

    /// The numbers of the dedup buckets an entry of the fold that still answers at `now` falls in: those
    /// [`Self::bucket_rows`] writes, so their rows can be read first.
    pub(super) fn buckets_touched(&self, now: &Time, caps: Caps) -> Result<BTreeSet<u64>, MachineError> {
        let opens = window_opens(now)?;
        let answering = self.seen.values().filter(|entry| entry.time >= opens);
        answering.map(|entry| bucket_of(&entry.key, caps)).collect()
    }

    /// The dedup buckets a checkpoint at this fold writes, each by its number with its whole new row: every bucket an
    /// entry of the fold that still answers at `now` falls in, holding that bucket's entries as `existing` gives its
    /// row, less those the window has closed on, with the fold's on top. A fold read from a checkpoint that keeps no
    /// entry holds only the commits since it, so a checkpoint writes the buckets of at most those commits; one read
    /// from a checkpoint that kept its entries inline writes them all, once. Or the position of an entry with no head.
    pub(super) fn bucket_rows(
        &self,
        now: &Time,
        caps: Caps,
        mut head_of: impl FnMut(u64) -> Result<Option<Vec<u8>>, MachineError>,
        mut existing: impl FnMut(u64) -> Result<Option<Vec<u8>>, MachineError>,
    ) -> OrNoHead<Vec<(u64, Vec<u8>)>> {
        let opens = window_opens(now)?;
        let answering = match self.answering_with_heads(&opens, &mut head_of)? {
            Ok(answering) => answering,
            Err(position) => return Ok(Err(position)),
        };
        let mut touched: BTreeMap<u64, Vec<(DedupEntry, Vec<u8>)>> = BTreeMap::new();
        for (entry, head) in answering {
            touched
                .entry(bucket_of(&entry.key, caps)?)
                .or_default()
                .push((entry.clone(), head));
        }
        let mut rows = Vec::new();
        for (bucket, fresh) in touched {
            let mut held: BTreeMap<CommitKey, (DedupEntry, Vec<u8>)> = BTreeMap::new();
            if let Some(row) = existing(bucket)? {
                for (entry, head) in dedup_bucket_entries(&row)? {
                    if entry.time >= opens {
                        held.insert(entry.key.clone(), (entry, head));
                    }
                }
            }
            for (entry, head) in fresh {
                held.insert(entry.key.clone(), (entry, head));
            }
            let entries: Vec<(DedupEntry, Vec<u8>)> = held.into_values().collect();
            rows.push((bucket, dedup_bucket_row(&entries)?));
        }
        Ok(Ok(rows))
    }

    /// What a checkpoint holds, counted as a start's fold counts it: each record, timer, dedup entry and piece of work.
    pub(super) fn entries_held(&self) -> u64 {
        let held = self
            .wrote
            .len()
            .saturating_add(self.timers.len())
            .saturating_add(self.seen.len())
            .saturating_add(self.pending.len());
        u64::try_from(held).unwrap_or(u64::MAX)
    }
}

/// One dedup entry with the chain head at its commit, as a checkpoint and a dedup bucket's row both keep it.
fn put_entry(entry: &DedupEntry, head: &[u8], out: &mut Vec<u8>) -> Result<(), InputError> {
    entry.key.put(out)?;
    write_u64(entry.position, out);
    put_bytes(&entry.fingerprint, out)?;
    write(&entry.time, out)?;
    match &entry.settled {
        Settled::Applied => out.push(0),
        Settled::Refused(why) => {
            out.push(1);
            why.write(out)?;
        }
    }
    put_bytes(head, out)
}

/// One dedup entry and its chain head, as [`put_entry`] wrote them; an empty head is refused, since a repeat could
/// name none (S-LOG-07).
fn read_entry(reader: &mut Reader<'_>) -> Result<(DedupEntry, Vec<u8>), InputError> {
    let entry = DedupEntry {
        key: CommitKey::read(reader)?,
        position: reader.number()?,
        fingerprint: reader.bytes()?,
        time: reader.read()?,
        settled: if reader.present()? {
            Settled::Refused(RefusedFor::read(reader)?)
        } else {
            Settled::Applied
        },
    };
    let head = reader.bytes()?;
    if head.is_empty() {
        return Err(malformed("a dedup entry's chain head"));
    }
    Ok((entry, head))
}

/// The first byte of every dedup bucket's row: its form, so a row of another is refused and never read as this one.
const BUCKET_FORM: u8 = 1;

/// A dedup bucket's row (`read_models::dedup_bucket_key`): its form, then each entry with its chain head.
pub fn dedup_bucket_row(entries: &[(DedupEntry, Vec<u8>)]) -> Result<Vec<u8>, MachineError> {
    let mut out = alloc::vec![BUCKET_FORM];
    put_list(entries, &mut out, |(entry, head), out| put_entry(entry, head, out))?;
    Ok(out)
}

/// Every entry a dedup bucket's row holds, each with its chain head; a row of another form, or one that doesn't
/// read whole, is refused.
pub fn dedup_bucket_entries(row: &[u8]) -> Result<Vec<(DedupEntry, Vec<u8>)>, MachineError> {
    let mut reader = Reader::over(row);
    if reader.byte()? != BUCKET_FORM {
        return Err(malformed("a dedup bucket's form").into());
    }
    let entries = reader.many(read_entry)?;
    reader.finished()?;
    Ok(entries)
}

/// This key's entry, with its chain head, as its dedup bucket's row keeps it, if the row is there and holds it: one
/// row read, whatever the window holds.
pub(super) fn bucket_entry(
    key: &CommitKey,
    caps: Caps,
    txn: &mut impl Txn,
) -> Result<Option<(DedupEntry, Vec<u8>)>, MachineError> {
    let Some(row) = txn.get(&dedup_bucket_key(bucket_of(key, caps)?))? else {
        return Ok(None);
    };
    let entries = dedup_bucket_entries(&row)?;
    Ok(entries.into_iter().find(|(entry, _)| entry.key == *key))
}
