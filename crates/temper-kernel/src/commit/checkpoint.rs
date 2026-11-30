//! A record actor's checkpoint (S-LOG-10): the fold of its log as of one commit, kept as a read-model row beside the log
//! (`read_models::checkpoint_key`), from which a fold of the log starts instead of its first commit. Every commit of the
//! actor's that is due one (`checkpoint_due`, the rule an app's index keeps too) stores it in its own transaction and,
//! before its own row goes in, takes out every commit before it, so the log holds at most about 1 + 10 checkpoints and
//! its last commit, and a move folds that and no more. On 26 November a World actor on Rita's node wrote 4,023 commits in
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

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use temper_ir::encoding::write_u64;
use temper_ir::errors::InputError;
use temper_ir::kinds::App;
use temper_ir::values::{Name, OpaqueId, Time, Value};

use super::{ArmedTimer, CommitKey, CommitRecord, LogSoFar, RefusedFor, delivery::Pending, under_this_bundle_fields};
use crate::MachineError;
use crate::chain::chain_head;
use crate::claims::ClaimsSoFar;
use crate::dedup::{DedupEntry, Settled, window_opens};
use crate::effects::EffectsSoFar;
use crate::log::{Reader, malformed, put_bytes, put_list, put_option, put_text, read_value, write, write_value};
use crate::module_call::CallsSoFar;

/// The checkpoint a log that starts at its first commit keeps at the last of these commits, in order, folding from the
/// first: what a check compares an actor's stored checkpoint row with, so the row is what folding the log gives and no
/// second journal beside it (S-LOG-04).
pub fn checkpoint_of(app: &App, commits: &[CommitRecord]) -> Result<Vec<u8>, MachineError> {
    let mut log = LogSoFar::default();
    for commit in commits {
        log.fold_commit(app, commit)?;
    }
    let last = commits.last().ok_or_else(no_commit)?;
    let row = log.checkpoint_row(&last.commit_time, |position| {
        let at = commits.iter().find(|commit| commit.position == position);
        at.map(|commit| commit.to_row().map(|row| chain_head(&commit.previous_hash, &row)))
            .transpose()
    })?;
    row.map_err(no_head)
}

/// A checkpoint row read under this bundle and written again with no log beside it: the row itself, if each part of
/// it reads back whole, the chain heads of its dedup entries among them, so the next release's rows read here.
pub fn checkpoint_again(app: &App, row: &[u8]) -> Result<Vec<u8>, MachineError> {
    let log = LogSoFar::from_checkpoint(app, row)?;
    let now = log.last_time.clone().ok_or_else(no_commit)?;
    log.checkpoint_row(&now, |_| Ok(None))?.map_err(no_head)
}

/// Each record a checkpoint row holds, by its record type and id: the position of the last commit at or before the
/// checkpoint that wrote it, and the fields that commit wrote, as the row keeps them (`checkpoint_row`).
pub type CheckpointRecords = BTreeMap<(Name, OpaqueId), (u64, BTreeMap<Name, Value>)>;

/// The records a checkpoint row holds, read under this bundle, as [`CheckpointRecords`] says. It decodes the row it is
/// given and nothing more, and keeps nothing: so a judge outside the kernel can hold a read at or after the checkpoint's
/// position to what the log gives there, when the commits before that position were taken out (S-LOG-03, S-LOG-10).
/// A record no commit up to the checkpoint wrote is in none of it, since a fold forgets no record it wrote.
pub fn checkpoint_records(app: &App, row: &[u8]) -> Result<CheckpointRecords, MachineError> {
    let log = LogSoFar::from_checkpoint(app, row)?;
    let mut records = CheckpointRecords::new();
    for ((record, id), at) in &log.wrote {
        let mut fields = log.records.record(record, id).unwrap_or_default();
        let wrote_as = log.wrote_as.get(&(record.clone(), id.clone()));
        fields.retain(|name, _| wrote_as.is_some_and(|(_, named)| named.contains(name)));
        records.insert((record.clone(), id.clone()), (*at, fields));
    }
    Ok(records)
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

/// Whether a record actor's commit that is due a checkpoint writes it and takes out the log before it. This release,
/// release 2, writes them: release 1 reads a checkpoint and folds from it, a log that already starts at one included,
/// and is live, so a rollback from here lands on a reader and keeps the state the commits taken out held (timers, dedup
/// keys, claims, pending work), as the hub ruled (v2-models-proofs, Forum a Forum post, 28 Nov). Release 1 wrote
/// none, and on production its record actors reached `ACTOR_DATABASE` with every commit kept and failed every move
/// (focus, Forum a Forum post); each one's next commit here is due one and takes its log out. The log schema's
/// check reads it, so it holds this release to storing one.
pub const WRITES_CHECKPOINTS: bool = true;

/// The first thing in every checkpoint row: its form, so a row of another is refused and never read as this one.
const fn checkpoint_form() -> u8 {
    1
}

impl LogSoFar {
    /// The checkpoint of the log as this fold holds it, at its last commit, whose time is `now`: what a fold of the log
    /// from there needs, and of the dedup index only the entries that still answer then, each with the chain head at
    /// its commit, as the checkpoint this fold started from kept it or else as `head_of` reads it from the log; or the
    /// position of an entry whose head neither has, since a row with an empty head only looks valid.
    pub(super) fn checkpoint_row(
        &self,
        now: &Time,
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
            armed.key.put(out)
        })?;
        let mut answering: Vec<(&DedupEntry, Vec<u8>)> = Vec::new();
        for entry in self.seen.values().filter(|entry| entry.time >= opens) {
            let head = self.heads.get(&entry.position).cloned();
            let Some(head) = head.map_or_else(|| head_of(entry.position), |head| Ok(Some(head)))? else {
                return Ok(Err(entry.position));
            };
            answering.push((entry, head));
        }
        put_list(answering, &mut out, |(entry, head), out| {
            entry.key.put(out)?;
            write_u64(entry.position, out);
            put_bytes(&entry.fingerprint, out)?;
            write(&entry.time, out)?;
            match &entry.settled {
                Settled::Applied => {
                    out.push(0);
                    Ok(())
                }
                Settled::Refused(why) => {
                    out.push(1);
                    why.write(out)
                }
            }?;
            put_bytes(&head, out)
        })?;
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
        if reader.byte()? != checkpoint_form() {
            return Err(InputError::Malformed {
                reading: "a checkpoint's form",
            }
            .into());
        }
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
            for (place, converter) in app.converters.iter().enumerate() {
                if converter.record == record && converter.from_version.as_slice() == bundle.as_bytes() {
                    log.converts.insert((record.clone(), id.clone()), place);
                }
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
            };
            log.timers.insert((record, name), armed);
        }
        for _ in 0..reader.number()? {
            let key = CommitKey::read(&mut reader)?;
            let entry = DedupEntry {
                key: key.clone(),
                position: reader.number()?,
                fingerprint: reader.bytes()?,
                time: reader.read()?,
                settled: if reader.present()? {
                    Settled::Refused(RefusedFor::read(&mut reader)?)
                } else {
                    Settled::Applied
                },
            };
            let head = reader.bytes()?;
            if head.is_empty() {
                return Err(malformed("a checkpoint's chain head").into());
            }
            log.heads.insert(entry.position, head);
            log.seen.insert(key, entry);
        }
        log.claims = ClaimsSoFar::read(&mut reader)?;
        for one in reader.many(Pending::read)? {
            log.pending.insert(one.place(), one);
        }
        log.effects = EffectsSoFar::read(&mut reader)?;
        log.calls = CallsSoFar::read(&mut reader)?;
        reader.finished()?;
        Ok(log)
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
