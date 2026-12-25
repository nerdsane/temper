//! A record actor's checkpoint takes the commits before it out of its log, and S-LOG-10 keeps them in the store's files
//! on the bucket. A file holds only the newest version of each page, and the commits made while an upload is in flight
//! share the next file, so a commit row a checkpoint takes out before any file holds it is in no file at all
//! (t-v2-delete-starts-a-file). The kernel takes them out only once a file its holder stored holds them
//! (`commit/trim.rs`).
//!
//! Each case drives the production kernel machine's commits through storage: the storage core and a real database on
//! disk, with every upload answered a round trip of simulated time after it is sent, as a node runs them (the capturer
//! runs when the core wants a capture, the log is checkpointed and compacted as the engine does, the core's timers fire
//! when due, and its word of what the bucket holds reaches the actor's slot as the runtime passes it on). After each
//! run every stored file's database, as the files through it rebuild it, is read for its commit rows, and a commit row
//! that any commit left in the database and no file holds is lost.
//!
//! The tests hold a record actor to that: busy, through a log from the release before the gate, through a take-over
//! while a checkpoint's commits wait, and through a bucket outage, short or long enough to fill its database, with what
//! a move reads and what a history page shows while they wait. The counts measure each case at each of `ROUND_TRIPS`, and are ignored:
//! `cargo test -p temper-sim --test durable_trim -- --ignored --nocapture --test-threads 1 --skip rows_for_the_release_before`
//! `rows_for_the_release_before` writes a database's rows for `tests/old_binary/reads_new_rows.rs`, which the release
//! before the gate reads (see that file).
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::{Debug, Write as _};

use temper_io::{ScratchDir, write_text};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect as Change, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, ReadFields, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::limits::{ACTOR_DATABASE, Caps, POLICY_WORK};
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{Name, OpaqueId, Type, Value};
use temper_kernel::asks::Asks;
use temper_kernel::caller::CauseStanding;
use temper_kernel::claims::actor_name;
use temper_kernel::commit::index::{RowsAnswer, feed_of, rows_ask_of, rows_reached};
use temper_kernel::commit::{MoveMachine, MoveReply, MoveRequest, Serving};
use temper_kernel::history::{HistoryOutcome, HistoryRequest, history_outcome};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::outcome::{CallEnded, WriteOutcome, write_outcome};
use temper_kernel::policy::Authority;
use temper_kernel::read_models::{CHECKPOINT_PREFIX, TRIM_WAIT_PREFIX};
use temper_kernel::scope::mint_running;
use temper_kernel::{ActorMachine, InFiles, MachineError, Row, Txn};
use temper_policy::CedarAuthorizer;
use temper_step::TransitionTable;
use temperd_ownership::store::{Operation, Response};
use temperd_ownership::{Activation, Now, Process, Request, RequestId};
use temperd_storage::Config;
use temperd_storage::core::{Effect, Event, Storage};
use temperd_storage::db::{LocalDisk, Txn as DbTxn, image_kv, open_image};
use temperd_storage::failure::{Failure, FailureKind};
use temperd_storage::local::LocalActors;
use temperd_storage::ltx::{ChangeFile, rebuild};
use temperd_storage::names::parse_key;

/// How long the bucket takes to answer an upload, in simulated time, where a test names no other.
const RTT_MS: u64 = 120;
/// The round trips each count runs at: the one before, and the live p50 and p95 of `bucket.confirm`.
const ROUND_TRIPS: [u64; 3] = [120, 290, 550];
/// A snapshot after this many change files. Production's is 256 (`Config::default`); a small one shows snapshots
/// within a short run.
const SNAPSHOT_FILES: u64 = 16;
/// The actor on storage, as the runtime names it.
const ACTOR: &str = "counted-actor";
const TENANT: &str = "t00000000000000000000000000000001-a00000000000000000000000000000002";
/// The two holders a take-over runs on.
const NODE_A: Process = Process { node: 1, boot: 1 };
const NODE_B: Process = Process { node: 2, boot: 1 };

fn debug(why: impl Debug) -> String {
    format!("{why:?}")
}

fn name(text: &str) -> Result<Name, String> {
    Name::parse(text).map_err(|why| format!("{text}: {why:?}"))
}

/// The position a key under `prefix` names.
fn position_of(prefix: &[u8], key: &[u8]) -> Option<u64> {
    std::str::from_utf8(key.strip_prefix(prefix)?).ok()?.parse().ok()
}

/// An actor's store in memory, for the record actors an index is fed by.
#[derive(Default)]
struct Seam {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    now_ms: u64,
}

impl Txn for Seam {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        self.now_ms
    }
    fn epoch(&self) -> u64 {
        1
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(self.rows.get(key).cloned())
    }
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.rows.insert(key.to_vec(), value.to_vec());
        Ok(())
    }
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.rows.remove(key);
        Ok(())
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let from = start.max(prefix).to_vec();
        let under = self.rows.range(from..).take_while(|(key, _)| key.starts_with(prefix));
        Ok(under
            .take(most)
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect())
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(&mut self, _: &str, _: u64, _: &[u8], _: u32) -> Result<(), MachineError> {
        Ok(())
    }
    fn cancel_timer(&mut self, _name: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

/// The kernel's transaction over storage's: a handler's rows in the actor's database.
struct Kv<'t, 'c> {
    txn: &'t mut DbTxn<'c>,
    now_ms: u64,
    /// What the slot was told of the files on the bucket, asked before the handler holds the writer, as a node's
    /// handler context asks it.
    in_files: InFiles,
    /// The key of every commit row the machine read.
    log_reads: Vec<Vec<u8>>,
    /// The rows this commit's lists returned, and the rows it deleted.
    rows_listed: usize,
    rows_deleted: usize,
    /// The kind of the first failure a write met, which a node's store keeps for the handler's end as this does.
    store_failed: Option<FailureKind>,
}

fn kept<T>(done: Result<T, Failure>) -> Result<T, MachineError> {
    done.map_err(|why| MachineError(debug(why)))
}

impl Kv<'_, '_> {
    fn wrote(&mut self, done: Result<(), Failure>) -> Result<(), MachineError> {
        if let Err(why) = &done {
            self.store_failed.get_or_insert(why.kind);
        }
        kept(done)
    }
}

impl Txn for Kv<'_, '_> {
    fn in_files(&self) -> Result<InFiles, MachineError> {
        Ok(self.in_files)
    }

    fn now(&self) -> u64 {
        self.now_ms
    }
    fn epoch(&self) -> u64 {
        1
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        let row = kept(self.txn.get(key))?;
        if row.is_some() && key.starts_with(LOG_PREFIX) {
            self.log_reads.push(key.to_vec());
        }
        Ok(row)
    }
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        let done = self.txn.put(key, value);
        self.wrote(done)
    }
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.rows_deleted += 1;
        let done = self.txn.delete(key);
        self.wrote(done)
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let rows = kept(self.txn.list_page(prefix, start, most)).map(|page| page.rows)?;
        self.rows_listed += rows.len();
        let of_the_log = rows.iter().filter(|(key, _)| key.starts_with(LOG_PREFIX));
        self.log_reads.extend(of_the_log.map(|(key, _)| key.clone()));
        Ok(rows)
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(&mut self, name: &str, deadline_ms: u64, payload: &[u8], retries: u32) -> Result<(), MachineError> {
        let done = self.txn.set_timer(name, deadline_ms, payload, retries);
        self.wrote(done)
    }
    fn cancel_timer(&mut self, name: &str) -> Result<(), MachineError> {
        let done = self.txn.cancel_timer(name);
        self.wrote(done)
    }
}

/// What one run came to.
#[derive(Default)]
struct Count {
    commits: u64,
    /// Commits after which the log's first row was a later one: they took commit rows out.
    trims: u64,
    files: u64,
    snapshots: u64,
    /// Change files since the last snapshot, and the most there ever were.
    run: u64,
    longest_run: u64,
    /// The work of each commit that took rows out, and of each other one: the rows its lists returned and the rows it
    /// deleted. A count, as the harness reads no clock.
    trim_work: Vec<Work>,
    other_work: Vec<Work>,
    /// The most commit rows the database held at once, and the most bytes of them.
    most_rows: usize,
    most_bytes: usize,
    /// The most checkpoints whose commits waited for a file at once.
    most_waits: usize,
    /// The most commit rows before the latest checkpoint that a commit taking nothing out read.
    most_leftover_reads: usize,
}

/// The rows one commit's lists returned and the rows it deleted.
#[derive(Clone, Copy)]
struct Work {
    listed: usize,
    deleted: usize,
}

/// What one commit left.
struct Seen {
    /// The work the commit did.
    work: Work,
    /// The log's first row after it.
    first: Option<Vec<u8>>,
    /// The rows after the last the harness knew, with their sizes.
    newer: Vec<(Vec<u8>, usize)>,
    /// Checkpoints whose commits wait for a file.
    waits: usize,
    /// Commit rows before the latest checkpoint as the commit began that it read.
    leftover_reads: usize,
}

/// An upload on its way to the bucket.
struct Upload {
    due: u64,
    id: RequestId,
    key: String,
    bytes: Vec<u8>,
    /// Sent while the bucket is down: it answers as failed.
    fails: bool,
}

/// One actor on storage, its uploads answered in simulated time.
struct Stored {
    core: Storage,
    local: LocalActors,
    a: Activation,
    _folder: ScratchDir,
    now_ms: u64,
    rtt_ms: u64,
    /// While simulated time is in this span, the bucket is down: each upload sent then fails a round trip later.
    outage: Option<(u64, u64)>,
    /// While set the bucket answers nothing, as one slower than the run.
    held: bool,
    /// Whether a handler hears what the files on the bucket hold; unset it trims at once, as the release before the
    /// gate did, which kept no waits.
    gated: bool,
    restored: bool,
    bucket: BTreeMap<String, Vec<u8>>,
    uploads: VecDeque<Upload>,
    replies: u64,
    seq: u64,
    count: Count,
    /// Every commit row any commit left in the database, with its size.
    logged: BTreeMap<Vec<u8>, usize>,
    /// The commit rows in the database after its last commit, and their bytes.
    rows: BTreeMap<Vec<u8>, usize>,
    row_bytes: usize,
    /// Checkpoints whose commits wait for a file, after the last commit.
    waits: usize,
}

impl Stored {
    fn new(label: &str, rtt_ms: u64) -> Result<Self, String> {
        Self::activate(
            label,
            rtt_ms,
            NODE_A,
            1,
            BTreeMap::new(),
            Config::default().max_db_bytes,
        )
    }

    /// The actor claimed by `holder` under `epoch`, restored from what `bucket` holds of it, its database capped at
    /// `max_db_bytes` as a node caps it.
    fn activate(
        label: &str,
        rtt_ms: u64,
        holder: Process,
        epoch: u64,
        bucket: BTreeMap<String, Vec<u8>>,
        max_db_bytes: u64,
    ) -> Result<Self, String> {
        let folder = ScratchDir::in_temp(&format!("temper-durable-trim-{label}")).map_err(debug)?;
        let mut disk = LocalDisk::real();
        disk.vfs = Some("unix".into());
        let config = Config {
            snapshot_files: SNAPSHOT_FILES,
            max_db_bytes,
            ..Config::default()
        };
        let root = folder.path().to_owned();
        let mut stored = Self {
            core: Storage::new(holder, config),
            local: LocalActors::new(disk, root, config),
            a: Activation {
                actor: ACTOR.into(),
                holder,
                epoch,
            },
            _folder: folder,
            now_ms: 1_000,
            rtt_ms,
            outage: None,
            held: false,
            gated: true,
            restored: false,
            bucket,
            uploads: VecDeque::new(),
            replies: 0,
            seq: 0,
            count: Count::default(),
            logged: BTreeMap::new(),
            rows: BTreeMap::new(),
            row_bytes: 0,
            waits: 0,
        };
        stored.step(Event::Activate(stored.a.clone()))?;
        if !stored.restored {
            return Err(format!("the actor was not restored: {:?}", stored.core.status(ACTOR)));
        }
        stored.seq = stored.in_files()?.last;
        Ok(stored)
    }

    fn now(&self) -> Now {
        Now {
            wall_ms: self.now_ms,
            mono_ms: self.now_ms,
        }
    }

    /// What the actor's slot says of the files on the bucket, as a handler of this holder hears it.
    fn in_files(&self) -> Result<InFiles, String> {
        let told = self.local.slot(ACTOR).and_then(|slot| slot.in_files(self.a.epoch));
        let told = told.map_err(debug)?;
        Ok(InFiles {
            last: told.last,
            stored: told.stored,
        })
    }

    /// The core told this, and each effect carried out: an upload sent on its round trip, a listing, a read or a
    /// delete answered at once, an install made, and what the bucket holds told to the slot, as the runtime does.
    fn step(&mut self, event: Event) -> Result<(), String> {
        let mut events = VecDeque::from([event]);
        while let Some(event) = events.pop_front() {
            for effect in self.core.step(self.now(), event) {
                match effect {
                    Effect::Send(Request { id, operation }) => match operation {
                        Operation::Put { key, bytes, .. } => {
                            let fails = self
                                .outage
                                .is_some_and(|(from, until)| (from..until).contains(&self.now_ms));
                            let due = self.now_ms + self.rtt_ms;
                            self.uploads.push_back(Upload {
                                due,
                                id,
                                key,
                                bytes,
                                fails,
                            });
                        }
                        Operation::List { prefix, .. } => {
                            let keys = self.bucket.keys().filter(|key| key.starts_with(&prefix));
                            let keys = keys.cloned().collect();
                            events.push_back(Event::Completed(id, Response::Listed { keys, next: None }));
                        }
                        Operation::Get { key } => {
                            let found = self
                                .bucket
                                .get(&key)
                                .map_or(Response::Missing, |bytes| Response::Found {
                                    etag: "x".into(),
                                    bytes: bytes.clone(),
                                });
                            events.push_back(Event::Completed(id, found));
                        }
                        Operation::Delete { key } => {
                            self.bucket.remove(&key);
                            events.push_back(Event::Completed(id, Response::Deleted));
                        }
                    },
                    Effect::Install {
                        activation,
                        plan,
                        objects,
                    } => {
                        let file = self
                            .local
                            .install(&activation, plan.as_ref(), &objects, self.now_ms)
                            .map_err(debug)?;
                        events.push_back(Event::Installed { activation, file });
                    }
                    Effect::Durable { activation, seq, .. } => self.local.stored_through(&activation, seq),
                    Effect::Restored { .. } => self.restored = true,
                    Effect::Bound { .. } => {}
                    other => return Err(format!("unexpected: {other:?}")),
                }
            }
        }
        Ok(())
    }

    /// One handler's commit, told to the core, and a capture if the core wants one.
    fn commit<F>(&mut self, handler: F) -> Result<(), String>
    where
        F: for<'t, 'c> FnOnce(&mut Kv<'t, 'c>) -> Result<(), MachineError>,
    {
        self.try_commit(handler)?.map_err(debug)
    }

    /// [`Self::commit`], or the failure its handler ended in, its transaction rolled back and nothing told the core, as
    /// a node's store ends a handler that fails.
    fn try_commit<F>(&mut self, handler: F) -> Result<Result<(), Failure>, String>
    where
        F: for<'t, 'c> FnOnce(&mut Kv<'t, 'c>) -> Result<(), MachineError>,
    {
        let now_ms = self.now_ms;
        let in_files = if self.gated { self.in_files()? } else { InFiles::AT_ONCE };
        let after = self
            .rows
            .keys()
            .next_back()
            .map_or_else(Vec::new, |last| [last.as_slice(), &[0]].concat());
        let done = self.local.handle(ACTOR, |txn| {
            let checkpoint = txn.list_page(CHECKPOINT_PREFIX, b"", 1)?.rows;
            let below = checkpoint
                .first()
                .and_then(|(key, _)| position_of(CHECKPOINT_PREFIX, key))
                .map(log_key);
            let mut kv = Kv {
                txn,
                now_ms,
                in_files,
                log_reads: Vec::new(),
                rows_listed: 0,
                rows_deleted: 0,
                store_failed: None,
            };
            if let Err(why) = handler(&mut kv) {
                return Err(match kv.store_failed {
                    Some(kind) => Failure::new(kind, why.0),
                    None => Failure::from(why.0),
                });
            }
            let work = Work {
                listed: kv.rows_listed,
                deleted: kv.rows_deleted,
            };
            let leftover_reads = below.map_or(0, |below| kv.log_reads.iter().filter(|key| **key < below).count());
            let first = kv.txn.list_page(LOG_PREFIX, b"", 1)?.rows.into_iter().next();
            let newer = kv.txn.list_page(LOG_PREFIX, &after, usize::MAX)?.rows;
            let waits = kv.txn.list_page(TRIM_WAIT_PREFIX, b"", usize::MAX)?.rows.len();
            Ok(Seen {
                work,
                first: first.map(|(key, _)| key),
                newer: newer.into_iter().map(|(key, row)| (key, row.len())).collect(),
                waits,
                leftover_reads,
            })
        });
        let (seen, seq) = match done {
            Ok(done) => done,
            Err(failure) => return Ok(Err(failure)),
        };
        if seq == self.seq {
            return Ok(Ok(()));
        }
        self.seq = seq;
        let work = seen.work;
        let trimmed = self.saw(seen);
        if trimmed {
            self.count.trim_work.push(work);
        } else {
            self.count.other_work.push(work);
        }
        self.replies += 1;
        self.step(Event::Handled {
            activation: self.a.clone(),
            reply: self.replies,
            seq,
        })?;
        self.capture()?;
        Ok(Ok(()))
    }

    /// What a commit left, counted: whether it took commit rows out.
    fn saw(&mut self, seen: Seen) -> bool {
        let c = &mut self.count;
        c.commits += 1;
        let before = self.rows.keys().next().cloned();
        for (key, size) in seen.newer {
            self.row_bytes += size;
            self.logged.insert(key.clone(), size);
            self.rows.insert(key, size);
        }
        let first = seen.first.unwrap_or_default();
        let kept = self.rows.split_off(&first);
        self.row_bytes -= self.rows.values().sum::<usize>();
        self.rows = kept;
        let trimmed = matches!((&before, self.rows.keys().next()), (Some(before), Some(first)) if first > before);
        if trimmed {
            c.trims += 1;
        } else {
            c.most_leftover_reads = c.most_leftover_reads.max(seen.leftover_reads);
        }
        c.most_rows = c.most_rows.max(self.rows.len());
        c.most_bytes = c.most_bytes.max(self.row_bytes);
        c.most_waits = c.most_waits.max(seen.waits);
        self.waits = seen.waits;
        trimmed
    }

    /// A pass of the capturer whenever the core wants one, and the log checkpointed and compacted as the engine does.
    fn capture(&mut self) -> Result<(), String> {
        while self.core.wants_capture(ACTOR) {
            let Some((txid, snapshot)) = self.core.next_file(&self.a, false) else {
                break;
            };
            let Some(file) = self
                .local
                .capture(&self.a, txid, snapshot, self.now_ms)
                .map_err(debug)?
            else {
                break;
            };
            self.count.files += 1;
            if file.snapshot {
                self.count.snapshots += 1;
                self.count.run = 0;
            } else {
                self.count.run += 1;
                self.count.longest_run = self.count.longest_run.max(self.count.run);
            }
            self.step(Event::Built {
                activation: self.a.clone(),
                file,
            })?;
        }
        let now = self.now();
        if self.local.wants_checkpoint(now, ACTOR) {
            self.local.checkpoint(now, ACTOR).map_err(debug)?;
        }
        let status = self.core.status(ACTOR);
        if status.committed_seq == status.built_seq {
            self.local.slot(ACTOR).and_then(|slot| slot.compact()).map_err(debug)?;
        }
        Ok(())
    }

    /// Simulated time moves on by `ms`: the bucket answers every upload due by then and the core's timers fire when
    /// due, each in time order.
    fn advance(&mut self, ms: u64) -> Result<(), String> {
        let until = self.now_ms + ms;
        loop {
            let answer = self.uploads.front().filter(|_| !self.held).map(|upload| upload.due);
            let timer = self.core.next_wakeup_ms(self.now()).map(|delay| self.now_ms + delay);
            let Some(next) = answer.into_iter().chain(timer).min().filter(|next| *next <= until) else {
                break;
            };
            self.now_ms = self.now_ms.max(next);
            if answer == Some(next) {
                self.answer_one()?;
            } else {
                self.step(Event::Timer)?;
                self.capture()?;
            }
        }
        self.now_ms = until;
        Ok(())
    }

    fn answer_one(&mut self) -> Result<(), String> {
        let Some(upload) = self.uploads.pop_front() else {
            return Ok(());
        };
        self.now_ms = self.now_ms.max(upload.due);
        let answer = if upload.fails {
            Response::Failed("the bucket is down".into())
        } else {
            self.bucket.insert(upload.key, upload.bytes);
            Response::Stored { etag: "x".into() }
        };
        self.step(Event::Completed(upload.id, answer))?;
        self.capture()
    }

    /// Every upload answered and every retry made, and each commit in a stored file.
    fn settle(&mut self) -> Result<(), String> {
        self.held = false;
        for _ in 0..100_000 {
            let status = self.core.status(ACTOR);
            if self.uploads.is_empty() && status.durable_seq == status.committed_seq {
                return Ok(());
            }
            self.advance(self.rtt_ms.max(100))?;
        }
        Err(format!("never settled: {:?}", self.core.status(ACTOR)))
    }

    /// The commit rows no file on the bucket holds: each file's database, as a restore through it rebuilds it (the
    /// newest snapshot of its epoch at or before it and the files after it, `plan_restore`'s rule), is read for its
    /// commit rows. Each file is decoded once, and the TXIDs of each epoch must run unbroken from 1.
    fn in_no_file(&self) -> Result<BTreeSet<Vec<u8>>, String> {
        let mut epochs: BTreeMap<u64, BTreeMap<u64, (bool, ChangeFile)>> = BTreeMap::new();
        for (key, bytes) in &self.bucket {
            let parsed = parse_key(ACTOR, key).ok_or_else(|| format!("{key} is no file of the actor's"))?;
            let file = ChangeFile::decode(bytes)?;
            epochs
                .entry(parsed.epoch)
                .or_default()
                .insert(parsed.txid, (parsed.snapshot, file));
        }
        let mut held = BTreeSet::new();
        for (epoch, files) in epochs {
            let txids: Vec<u64> = files.keys().copied().collect();
            if !txids.iter().copied().eq(1..=txids.len() as u64) {
                return Err(format!("epoch {epoch}'s TXIDs do not run unbroken from 1: {txids:?}"));
            }
            let (snapshots, decoded): (Vec<bool>, Vec<ChangeFile>) = files.into_values().unzip();
            let mut from = 0;
            for at in 0..decoded.len() {
                if snapshots[at] {
                    from = at;
                }
                let image = rebuild(&decoded[from..=at])?;
                let rows = image_kv(&open_image(image).map_err(debug)?, LOG_PREFIX).map_err(debug)?;
                held.extend(rows.into_iter().map(|(key, _)| key));
            }
        }
        Ok(self.logged.keys().filter(|key| !held.contains(*key)).cloned().collect())
    }

    /// That none of the commit rows is in no file, or which are.
    fn none_lost(&self) -> Result<(), String> {
        let lost = self.in_no_file()?;
        if lost.is_empty() {
            return Ok(());
        }
        let shown: Vec<String> = lost
            .iter()
            .take(5)
            .map(|key| String::from_utf8_lossy(key).into_owned())
            .collect();
        Err(format!(
            "{} of {} commit rows are in no file on the bucket, though each commit's reply was acknowledged, among \
             them {shown:?}",
            lost.len(),
            self.logged.len()
        ))
    }

    /// The position of the log's first row now.
    fn first_position(&self) -> Option<u64> {
        self.rows.keys().next().and_then(|key| position_of(LOG_PREFIX, key))
    }

    /// A page of note n1's history from its start, as `machine` answers it on the database as it stands: the position
    /// of its first move, and where it says the log it read starts if past that.
    fn history(&self, machine: &mut MoveMachine) -> Result<(Option<u64>, Option<u64>), String> {
        let asked = HistoryRequest {
            record: name("Note")?,
            id: OpaqueId::new(String::from("n1")),
            principal: person(),
            after: None,
            most: 1_000,
            under: 0,
        };
        let asked = asked.to_bytes().map_err(debug)?;
        let now_ms = self.now_ms;
        let reply = self
            .local
            .inspect(ACTOR, |txn| {
                let mut kv = Kv {
                    txn,
                    now_ms,
                    in_files: InFiles::AT_ONCE,
                    log_reads: Vec::new(),
                    rows_listed: 0,
                    rows_deleted: 0,
                    store_failed: None,
                };
                machine.handle(&asked, &mut kv).map_err(|why| Failure::from(why.0))
            })
            .map_err(debug)?;
        match history_outcome(ACTOR, CallEnded::Replied(&reply)) {
            HistoryOutcome::Page(page) => Ok((
                page.moves.first().map(|one| one.position),
                page.taken_out.map(|taken| taken.from_position),
            )),
            other => Err(format!("note n1's history was no page: {other:?}")),
        }
    }

    /// The note's machine rebuilt under these caps after a handler failed, started on the actor's database as it stands,
    /// as the engine starts it (`Stage::Rebuilding`).
    fn rebuilt(&self, caps: Caps) -> Result<MoveMachine, String> {
        let serving = Serving {
            bundle: String::from("a count's bundle"),
            control_position: 0,
        };
        let mut machine = with_authorizer(&app()?, serving);
        let running = mint_running(&format!("{TENANT}-{}", actor_name(&name("Note")?, "n1"))).map_err(debug)?;
        let now_ms = self.now_ms;
        let started = self
            .local
            .inspect(ACTOR, |txn| {
                let mut kv = Kv {
                    txn,
                    now_ms,
                    in_files: InFiles::AT_ONCE,
                    log_reads: Vec::new(),
                    rows_listed: 0,
                    rows_deleted: 0,
                    store_failed: None,
                };
                Ok(machine.recovered(Some(&running), &mut kv).map_err(debug))
            })
            .map_err(debug)?;
        started?;
        Ok(machine.under_caps(caps))
    }

    /// Every row of the actor's database, as a node that opens it reads it.
    fn all_rows(&self) -> Result<Vec<Row>, String> {
        let rows = self
            .local
            .inspect(ACTOR, |txn| Ok(txn.list_page(b"", b"", usize::MAX)?.rows));
        rows.map_err(debug)
    }
}

/// One record type, `Note`, opened and then written with a body of the caller's.
fn app() -> Result<App, String> {
    let open = name("Open")?;
    let to_open = Change::Set {
        on: Target::This,
        field: name("status")?,
        value: Expr::Variant {
            name: open.clone(),
            payload: None,
        },
    };
    let write = Change::Set {
        on: Target::This,
        field: name("body")?,
        value: Expr::Input(name("body")?),
    };
    let action = |called: &str, sources: Sources| -> Result<Action, String> {
        Ok(Action {
            name: name(called)?,
            record: name("Note")?,
            sources,
            input: InputSchema {
                keys: vec![InputKey {
                    name: name("body")?,
                    ty: Type::Text,
                    source: InputSource::Caller,
                }],
            },
            guard: Vec::new(),
            effects: vec![to_open.clone(), write.clone()],
            follow_ons: Vec::new(),
            published: false,
            sentence: None,
        })
    };
    let field = |called: &str, ty: Type| -> Result<Field, String> {
        Ok(Field {
            name: name(called)?,
            ty,
            index: false,
            server_derived: false,
            personal_to: None,
            initial: None,
            elements_owned_by: None,
            third_party: None,
            short_lived: None,
            sentence: None,
        })
    };
    Ok(App {
        records: vec![Record {
            name: name("Note")?,
            fields: vec![
                field("status", Type::Sum([(open, None)].into()))?,
                field("body", Type::Text)?,
            ],
            status: name("status")?,
            superstates: Vec::new(),
            alternate_ids: Vec::new(),
            parent: None,
            status_sentences: BTreeMap::new().into(),
        }],
        actions: vec![
            action("Open", Sources::Absent)?,
            action("Write", Sources::Statuses(vec![name("Open")?]))?,
        ],
        rules: Vec::new(),
        timers: Vec::new(),
        imports: Vec::new(),
        integrations: Vec::new(),
        module_contracts: Vec::new(),
        converters: Vec::new(),
        policy: Policy::default(),
        limits: Vec::new(),
    })
}

/// Every kind of caller, each let make every move.
const EVERY_CALLER: [CallerKind; 5] = [
    CallerKind::Person,
    CallerKind::AgentForPerson,
    CallerKind::App,
    CallerKind::Platform,
    CallerKind::Anonymous,
];

/// The one kernel machine serving this app through the one authorizer, with a policy that lets every caller make every move,
/// as checks/one-authorizer's fixture does, and lets a person read every field of every record: a page of a record's history
/// is a read of it, which a policy of moves alone refuses (S-POLICY-06).
fn with_authorizer(app: &App, serving: Serving) -> MoveMachine {
    let mut app = app.clone();
    let mut statements = Vec::new();
    for action in &app.actions {
        for caller in EVERY_CALLER {
            statements.push(Statement {
                decision: Decision::Permit,
                who: Who::Caller(caller),
                what: What::Moves {
                    record: RecordRef(action.record.clone()),
                    actions: vec![ActionRef(action.name.clone())],
                },
                condition: None,
            });
        }
    }
    for record in &app.records {
        statements.push(Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Reads {
                record: RecordRef(record.name.clone()),
                fields: ReadFields::All,
            },
            condition: None,
        });
    }
    app.policy = Policy {
        groups: Vec::new(),
        roles: Vec::new(),
        statements,
    };
    let authorizer = CedarAuthorizer::new(&app, POLICY_WORK.value());
    MoveMachine::new(TransitionTable::new(app), serving).under_policy(Box::new(authorizer), Authority::default())
}

/// The production machine under its one authorizer, started under this bare name, on an empty log.
fn machine(app: &App, bare: &str) -> Result<MoveMachine, String> {
    let serving = Serving {
        bundle: String::from("a count's bundle"),
        control_position: 0,
    };
    let mut machine = with_authorizer(app, serving);
    let running = mint_running(&format!("{TENANT}-{bare}")).map_err(debug)?;
    machine.recovered(Some(&running), &mut Seam::default()).map_err(debug)?;
    Ok(machine)
}

/// The note record actor's machine.
fn note_machine() -> Result<MoveMachine, String> {
    machine(&app()?, &actor_name(&name("Note")?, "n1"))
}

fn person() -> Principal {
    let person = OpaqueId::new(String::from("person"));
    Principal::verified(CallerKind::Person, person.clone(), Some(person))
}

/// Note `id`'s move number `at`, its body this long.
fn move_of(at: usize, id: &str, opens: bool, body_bytes: usize) -> Result<Vec<u8>, String> {
    let body: String = format!("{at:08}").chars().cycle().take(body_bytes.max(8)).collect();
    let request = MoveRequest {
        set: name("Note")?,
        action: name(if opens { "Open" } else { "Write" })?,
        record: OpaqueId::new(id.to_owned()),
        input: vec![(String::from("body"), Value::Text(body.into()))],
        principal: person(),
        key: format!("move-{at}"),
        trace_context: Vec::new(),
        platform_positions: Vec::new(),
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayNot,
        asked: None,
    };
    request.to_bytes().map_err(debug)
}

fn applied(machine: &mut MoveMachine, asked: &[u8], txn: &mut impl Txn) -> Result<(), MachineError> {
    let reply = machine.handle(asked, txn)?;
    match MoveReply::from_bytes(&reply)? {
        MoveReply::Applied { .. } => Ok(()),
        other => Err(MachineError(format!("the move was not applied: {other:?}"))),
    }
}

/// Note n1's writes, one every `gap_ms` with a body this long, numbered from `from`, the first opening it.
struct Writer {
    machine: MoveMachine,
    at: usize,
    body_bytes: usize,
    gap_ms: u64,
}

impl Writer {
    fn new(gap_ms: u64, body_bytes: usize) -> Result<Self, String> {
        Ok(Self {
            machine: note_machine()?,
            at: 0,
            body_bytes,
            gap_ms,
        })
    }

    /// One more write, `gap_ms` after the last.
    fn write(&mut self, stored: &mut Stored) -> Result<(), String> {
        self.try_write(stored)?.map_err(debug)
    }

    /// [`Self::write`], or the failure it ended in.
    fn try_write(&mut self, stored: &mut Stored) -> Result<Result<(), Failure>, String> {
        stored.advance(self.gap_ms)?;
        let asked = move_of(self.at, "n1", self.at == 0, self.body_bytes)?;
        self.at += 1;
        let machine = &mut self.machine;
        stored.try_commit(|kv| applied(machine, &asked, kv))
    }

    /// Writes until the last left a checkpoint whose commits wait for a file, at most `most` of them.
    fn until_a_wait(&mut self, stored: &mut Stored, most: usize) -> Result<(), String> {
        for _ in 0..most {
            let waits = stored.waits;
            self.write(stored)?;
            if stored.waits > waits {
                return Ok(());
            }
        }
        Err(format!("no checkpoint's commits waited for a file in {most} writes"))
    }
}

/// A record actor on storage: one note, opened, then written every `gap_ms` with a body this long.
fn record_actor(stored: &mut Stored, commits: usize, gap_ms: u64, body_bytes: usize) -> Result<(), String> {
    let mut writer = Writer::new(gap_ms, body_bytes)?;
    for _ in 0..commits {
        writer.write(stored)?;
    }
    stored.settle()
}

/// An app's index on storage, fed as a node feeds it: after each write to one of `records` record actors (in memory),
/// that actor's rows since it was last fed, one feed a commit, every `gap_ms`.
fn app_index(stored: &mut Stored, feeds: usize, gap_ms: u64, records: usize) -> Result<(), String> {
    let app = app()?;
    let note = name("Note")?;
    let mut actors = Vec::new();
    for k in 0..records {
        let id = format!("n{k}");
        let machine = machine(&app, &actor_name(&note, &id))?;
        actors.push((id, machine, Seam::default(), None::<u64>));
    }
    let mut index = machine(&app, "index")?;
    for at in 0..feeds {
        stored.advance(gap_ms)?;
        let (id, actor, seam, fed_at) = &mut actors[at % records];
        seam.now_ms = stored.now_ms;
        applied(actor, &move_of(at, id, at < records, 64)?, seam).map_err(debug)?;
        let answer = actor
            .handle(&rows_ask_of(None, *fed_at).map_err(debug)?, seam)
            .map_err(debug)?;
        let rows = RowsAnswer::read(&answer).ok_or_else(|| format!("{id} answered no rows"))?;
        let body = feed_of(&rows.kept(None, Caps::Production)).ok_or_else(|| format!("{id}'s rows made no feed"))?;
        stored.commit(|kv| index.handle(&body, kv).map(drop))?;
        if let Some(reached) = rows_reached(&answer) {
            *fed_at = Some(reached);
        }
    }
    stored.settle()
}

/// Storage alone, at the far end: every commit writes a commit row and takes out the one before it.
fn every_commit_deletes(stored: &mut Stored, commits: usize, gap_ms: u64) -> Result<(), String> {
    for at in 0..commits {
        stored.advance(gap_ms)?;
        let position = u64::try_from(at).map_err(debug)?;
        stored.commit(|kv| {
            kv.put(&log_key(position + 1), b"a commit's row")?;
            if position > 0 {
                kv.delete(&log_key(position))?;
            }
            Ok(())
        })?;
    }
    stored.settle()
}

/// A bucket down for `outage_ms` from the 300th write on, then up again, under note n1's writes every `gap_ms`: the
/// count, the most rows and bytes its log held, and how long after the bucket came back the log was first trimmed.
struct Outage {
    stored: Stored,
    /// The writes before the outage, during it and after.
    writes: [usize; 3],
    /// The log's first position as the outage began, and its last as it ended.
    began_at: Option<u64>,
    ended_at: Option<u64>,
    /// How long after the bucket came back the first commit that took rows out came, in simulated time.
    trimmed_after_ms: Option<u64>,
    /// The most commit rows the log held before the outage, and their bytes as it began.
    most_rows_before: usize,
    bytes_before: usize,
}

fn outage(label: &str, rtt_ms: u64, gap_ms: u64, body_bytes: usize, outage_ms: u64) -> Result<Outage, String> {
    let mut stored = Stored::new(label, rtt_ms)?;
    let mut writer = Writer::new(gap_ms, body_bytes)?;
    let before = 300;
    for _ in 0..before {
        writer.write(&mut stored)?;
    }
    let most_rows_before = stored.count.most_rows;
    let bytes_before = stored.row_bytes;
    let began_at = stored.first_position();
    let from = stored.now_ms;
    stored.outage = Some((from, from + outage_ms));
    let during = usize::try_from(outage_ms / gap_ms).map_err(debug)?;
    for _ in 0..during {
        writer.write(&mut stored)?;
    }
    let ended_at = stored
        .rows
        .keys()
        .next_back()
        .and_then(|key| position_of(LOG_PREFIX, key));
    let back = stored.now_ms;
    let trims = stored.count.trims;
    let mut trimmed_after_ms = None;
    // A failed upload is sent again after a backoff of up to `Config::retry_max_ms`, so the writes after the outage go
    // on past the bucket's catching up: 600, every retry made, and 40 more.
    let after = 640;
    for at in 0..after {
        if at == 600 {
            stored.settle()?;
        }
        writer.write(&mut stored)?;
        if trimmed_after_ms.is_none() && stored.count.trims > trims {
            trimmed_after_ms = Some(stored.now_ms - back);
        }
    }
    stored.settle()?;
    Ok(Outage {
        stored,
        writes: [before, during, after],
        began_at,
        ended_at,
        trimmed_after_ms,
        most_rows_before,
        bytes_before,
    })
}

/// The work of a set of commits: per commit, the mean rows its lists returned and rows it deleted, and the most of both
/// together any one did.
fn work_of(commits: &[Work]) -> String {
    let n = commits.len().max(1) as f64;
    let listed: usize = commits.iter().map(|w| w.listed).sum();
    let deleted: usize = commits.iter().map(|w| w.deleted).sum();
    let most = commits.iter().map(|w| w.listed + w.deleted).max().unwrap_or_default();
    format!(
        "mean {:.1} rows listed and {:.1} deleted, most {most} rows listed and deleted",
        listed as f64 / n,
        deleted as f64 / n
    )
}

/// A run's line: what it made and kept, and the commit rows no file holds.
fn said(case: &str, stored: &Stored) -> Result<(String, usize), String> {
    let lost = stored.in_no_file()?.len();
    let c = &stored.count;
    let per_100 = c.files.saturating_mul(100) / c.commits.max(1);
    let mut line = format!(
        "{case} (upload round trip {} ms, a snapshot after {SNAPSHOT_FILES} change files):\n  commits {}, commits \
         that took rows out {}, files {} ({} snapshots), {per_100} files per 100 commits, longest run of change files \
         {}, commit rows in no file {lost}\n",
        stored.rtt_ms, c.commits, c.trims, c.files, c.snapshots, c.longest_run,
    );
    let _ = writeln!(
        line,
        "  most commit rows held {} ({} bytes, {:.3}% of an actor's database), most checkpoints waiting at once {}, \
         most commit rows before the latest checkpoint read by a commit that took none out {}",
        c.most_rows,
        c.most_bytes,
        c.most_bytes as f64 * 100.0 / ACTOR_DATABASE.value().0 as f64,
        c.most_waits,
        c.most_leftover_reads,
    );
    let _ = write!(
        line,
        "  commits that took rows out: {}; the rest: {}",
        work_of(&c.trim_work),
        work_of(&c.other_work)
    );
    Ok((line, lost))
}

/// The case run at each round trip, a line for each: what it made, and the commit rows no file holds. Each run's lost
/// rows, by round trip.
fn counted(case: &str, run: impl Fn(&mut Stored) -> Result<(), String>) -> Result<Vec<(u64, usize)>, String> {
    let mut lost = Vec::new();
    for rtt_ms in ROUND_TRIPS {
        let mut stored = Stored::new(&format!("{}-{rtt_ms}", case.replace(' ', "-")), rtt_ms)?;
        run(&mut stored)?;
        let (line, in_no_file) = said(case, &stored)?;
        println!("{line}");
        lost.push((rtt_ms, in_no_file));
    }
    Ok(lost)
}

/// None of a record actor's commit rows is in no file, at any round trip.
fn none_lost_at_any(lost: &[(u64, usize)]) -> Result<(), String> {
    let some: Vec<_> = lost.iter().filter(|(_, rows)| *rows > 0).collect();
    if some.is_empty() {
        return Ok(());
    }
    Err(format!("commit rows in no file, by round trip in ms: {some:?}"))
}

/// A busy record actor's commit rows are each in some file on the bucket, the ones its checkpoints took out among them,
/// and a commit that takes nothing out reads none of those its latest checkpoint leaves waiting but the first, which a
/// checkpoint looks at to see whether there are any.
#[test]
fn a_record_actors_commits_taken_out_are_in_files() -> Result<(), String> {
    let mut stored = Stored::new("held-to-it", RTT_MS)?;
    record_actor(&mut stored, 400, 5, 200)?;
    if stored.count.trims == 0 {
        return Err(String::from("no commit took rows out, so this held nothing"));
    }
    if stored.count.most_waits == 0 {
        return Err(String::from(
            "no checkpoint's commits waited for a file, so the gate was never in the way",
        ));
    }
    if stored.count.most_leftover_reads > 1 {
        return Err(format!(
            "a commit that took nothing out read {} commit rows before the latest checkpoint",
            stored.count.most_leftover_reads
        ));
    }
    stored.none_lost()
}

/// A log the release before the gate left, which took the log before each checkpoint out at once and kept no wait, is
/// taken out by the first checkpoint after it whose wait a file meets: nothing of it is kept for good, and nothing after
/// it is in no file.
#[test]
fn a_log_from_the_release_before_is_taken_out() -> Result<(), String> {
    let mut stored = Stored::new("release-before", RTT_MS)?;
    stored.gated = false;
    let mut writer = Writer::new(5, 200)?;
    for _ in 0..300 {
        writer.write(&mut stored)?;
    }
    stored.settle()?;
    if stored.count.trims == 0 || stored.count.most_waits > 0 {
        return Err(format!(
            "the release before took rows out {} times and kept {} waits: it should trim, and keep none",
            stored.count.trims, stored.count.most_waits
        ));
    }
    let last_before = stored.rows.keys().next_back().cloned().ok_or("the log was empty")?;
    // What the release before took out before a file held it is that release's loss; this holds the rows after it.
    stored.logged.clear();
    stored.gated = true;
    for _ in 0..600 {
        writer.write(&mut stored)?;
    }
    stored.settle()?;
    for _ in 0..20 {
        writer.write(&mut stored)?;
    }
    stored.settle()?;
    if stored.rows.keys().next().is_none_or(|first| *first <= last_before) {
        return Err(format!(
            "the log from the release before is still there: it starts at {:?}, and that release's ended at {}",
            stored.first_position(),
            String::from_utf8_lossy(&last_before)
        ));
    }
    stored.none_lost()
}

/// A holder that dies with a checkpoint's commits waiting, its files all stored: the next holder restores them, the
/// store's commit count going on from the restored database's, and takes nothing out until a file it stored itself holds
/// them, even though what it restored was stored. Then it trims, and no commit row of either holder is in no file.
#[test]
fn a_take_over_trims_only_on_its_own_files() -> Result<(), String> {
    let mut a = Stored::new("take-over-a", RTT_MS)?;
    let mut writer = Writer::new(5, 200)?;
    writer.until_a_wait(&mut a, 2_000)?;
    a.settle()?;
    if a.waits == 0 {
        return Err(String::from("holder A settled with no checkpoint's commits waiting"));
    }
    let a_seq = a.seq;
    let cap = Config::default().max_db_bytes;
    let mut b = Stored::activate("take-over-b", RTT_MS, NODE_B, 2, a.bucket.clone(), cap)?;
    b.logged = a.logged.clone();
    b.rows = a.rows.clone();
    b.row_bytes = a.row_bytes;
    b.waits = a.waits;
    let told = b.in_files()?;
    if told.last != a_seq || told.stored != 0 {
        return Err(format!(
            "holder B restored A's database through commit {a_seq}, and its slot says {told:?}: the count should go on \
             from it, with nothing B stored"
        ));
    }
    // The next holder's machine starts on the restored database.
    writer.machine = note_machine()?;
    let first = b.first_position();
    b.held = true;
    for _ in 0..40 {
        writer.write(&mut b)?;
    }
    if b.first_position() != first || b.count.trims > 0 {
        return Err(format!(
            "holder B took rows out before any file it stored held them: the log started at {first:?} and starts at \
             {:?}",
            b.first_position()
        ));
    }
    b.settle()?;
    for _ in 0..40 {
        writer.write(&mut b)?;
    }
    b.settle()?;
    if b.count.trims == 0 {
        return Err(String::from(
            "holder B never took the waiting rows out once its own files held them",
        ));
    }
    b.none_lost()
}

/// While the bucket is down the log keeps every commit, and once it is back the log is taken out by itself, with no
/// commit row in no file.
#[test]
fn a_bucket_outage_keeps_the_log_and_it_trims_after() -> Result<(), String> {
    let run = outage("outage", RTT_MS, 5, 200, 10_000)?;
    let stored = &run.stored;
    if stored.count.most_rows < run.writes[1] {
        return Err(format!(
            "the log held at most {} rows, though {} commits were made while the bucket was down",
            stored.count.most_rows, run.writes[1]
        ));
    }
    if run.trimmed_after_ms.is_none() || stored.first_position() <= run.ended_at {
        return Err(format!(
            "the log was not taken out after the bucket came back: it starts at {:?}, and the outage's commits ended at \
             {:?}",
            stored.first_position(),
            run.ended_at
        ));
    }
    stored.none_lost()
}

/// A large busy record actor whose bucket stays down until the checkpoints waiting on it fill its database, and what
/// comes next. It runs under the small-cap profile, as checks/49-actor-at-its-cap does (`Caps::Small`, the store capped
/// at its `ACTOR_DATABASE`), its 100 KB body scaled with the cap.
///
/// At the cap each write fails on the store as `AtItsCap`, rolled back, and its caller hears what a write under its key
/// whose handler failed hears: unknown (a node's API answers 503 "unknown"). The rule that a full store takes its next
/// write (S-LOG-10, 49) does not hold while the room is held by commits no stored file holds: the gate keeps them, so
/// nothing makes room. Once the bucket is back the actor recovers by itself: a retried upload stores the commits, the
/// store's durable count passes them, and the next write takes the waiting rows out and is accepted, as is every write
/// after, with no commit row in no file. It prints how long each step took.
#[test]
fn a_bucket_outage_fills_the_database_and_it_recovers() -> Result<(), String> {
    let caps = Caps::Small;
    let cap = ACTOR_DATABASE.under(caps).value().0;
    let body_bytes = usize::try_from(100_000 * cap / ACTOR_DATABASE.value().0).map_err(debug)?;
    let mut stored = Stored::activate("at-cap", RTT_MS, NODE_A, 1, BTreeMap::new(), cap)?;
    let mut writer = Writer::new(20, body_bytes)?;
    // A handler that failed has its actor rebuilt before its next message, as the engine does (`Stage::Rebuilding`).
    writer.machine = stored.rebuilt(caps)?;
    for _ in 0..300 {
        writer.write(&mut stored)?;
    }
    let down = stored.now_ms;
    let written = writer.at;
    stored.outage = Some((down, u64::MAX));
    let mut full = None;
    for _ in 0..100_000 {
        if let Err(failure) = writer.try_write(&mut stored)? {
            full = Some(failure);
            break;
        }
    }
    let failure = full.ok_or("the database never reached its cap while the bucket was down")?;
    if failure.kind != FailureKind::AtItsCap {
        return Err(format!(
            "the write that met the cap failed as {failure:?}, not AtItsCap"
        ));
    }
    let filled_ms = stored.now_ms - down;
    let taken_before_cap = writer.at - written - 1;
    let (rows_at_cap, bytes_at_cap, waits_at_cap) = (stored.rows.len(), stored.row_bytes, stored.waits);
    let heard = write_outcome(ACTOR, Asks::UnderItsKey, CallEnded::HandlerFailed);
    if !matches!(&heard, WriteOutcome::Unknown { reflects } if reflects.actor == ACTOR && reflects.position.is_none()) {
        return Err(format!("the caller of a write at the cap heard {heard:?}"));
    }
    // A second more of writes while the bucket is down: each fails at the cap, and nothing is taken out.
    let first_at_cap = stored.first_position();
    for _ in 0..50 {
        writer.machine = stored.rebuilt(caps)?;
        match writer.try_write(&mut stored)? {
            Err(failure) if failure.kind == FailureKind::AtItsCap => {}
            Err(failure) => return Err(format!("a write at the cap failed as {failure:?}")),
            Ok(()) => return Err(String::from("a write at the cap was taken while the bucket was down")),
        }
    }
    if stored.first_position() != first_at_cap || stored.waits != waits_at_cap {
        return Err(format!(
            "at the cap with the bucket down the log moved from {first_at_cap:?} to {:?}",
            stored.first_position()
        ));
    }
    // The bucket comes back. The writes go on every 20 ms until one is taken.
    let back = stored.now_ms;
    stored.outage = Some((down, back));
    let durable_at_back = stored.core.status(ACTOR).durable_seq;
    let trims = stored.count.trims;
    let (mut durable_ms, mut accepted_ms, mut refused_after) = (None, None, 0);
    for _ in 0..2_000 {
        writer.machine = stored.rebuilt(caps)?;
        let done = writer.try_write(&mut stored)?;
        if durable_ms.is_none() && stored.core.status(ACTOR).durable_seq > durable_at_back {
            durable_ms = Some(stored.now_ms - back);
        }
        match done {
            Ok(()) => {
                accepted_ms = Some(stored.now_ms - back);
                break;
            }
            Err(failure) if failure.kind == FailureKind::AtItsCap => refused_after += 1,
            Err(failure) => return Err(format!("a write after the bucket came back failed as {failure:?}")),
        }
    }
    let accepted_ms = accepted_ms.ok_or("no write was taken in the 40 s after the bucket came back")?;
    if durable_ms.is_none_or(|durable_ms| durable_ms > accepted_ms) {
        return Err(format!(
            "a write was taken {accepted_ms} ms after the bucket came back, but the store's durable count passed what \
             it had at {durable_ms:?}"
        ));
    }
    if stored.count.trims == trims || stored.first_position() <= first_at_cap {
        return Err(format!(
            "the write taken after the bucket came back took no waiting row out: the log starts at {:?}, and at the cap \
             it started at {first_at_cap:?}",
            stored.first_position()
        ));
    }
    for _ in 0..200 {
        writer.write(&mut stored)?;
    }
    stored.settle()?;
    println!(
        "a large busy record actor at the small-cap profile's cap ({cap} bytes), a {body_bytes}-byte body every 20 ms, \
         upload round trip {RTT_MS} ms: the bucket went down after {written} writes; {taken_before_cap} more were taken \
         and the database met its cap {filled_ms} ms later, its log holding {rows_at_cap} commit rows ({bytes_at_cap} \
         bytes) under {waits_at_cap} waiting checkpoints; every write at the cap failed as AtItsCap and its caller heard \
         {heard:?}. After the bucket came back the store's durable count moved {durable_ms:?} ms later, the first write \
         was taken {accepted_ms} ms later, {refused_after} failing at the cap before it, and the log then held {} rows",
        stored.rows.len()
    );
    stored.none_lost()
}

/// A page of a record's history from its start shows the moves a checkpoint keeps waiting, and once they are taken out it
/// says where the log it read starts: the same answer as before the gate, later.
#[test]
fn a_history_page_shows_what_waits() -> Result<(), String> {
    let mut stored = Stored::new("history", RTT_MS)?;
    let mut writer = Writer::new(5, 200)?;
    stored.held = true;
    writer.until_a_wait(&mut stored, 2_000)?;
    let waiting = stored.history(&mut writer.machine)?;
    if waiting != (Some(0), None) {
        return Err(format!(
            "while the checkpoint's commits wait, the page should start at the first move and name no taken-out log: \
             {waiting:?}"
        ));
    }
    stored.settle()?;
    for _ in 0..40 {
        writer.write(&mut stored)?;
    }
    let first = stored.first_position();
    let trimmed = stored.history(&mut writer.machine)?;
    if first.is_none_or(|first| first == 0) || trimmed.1 != first || trimmed.0 < first {
        return Err(format!(
            "once taken out, the page should say the log starts at {first:?} and show nothing before it: {trimmed:?}"
        ));
    }
    Ok(())
}

/// Writes a database with a checkpoint's commits waiting, as a node would leave it for the release before the gate, to
/// `DURABLE_TRIM_ROWS` (a path, read when the test is built), one row a line, its key and value in hex. `tests/old_binary/reads_new_rows.rs`, built at
/// the release before, reads it.
#[test]
#[ignore = "writes a file for the release before: run with --ignored and DURABLE_TRIM_ROWS"]
fn rows_for_the_release_before() -> Result<(), String> {
    let path = option_env!("DURABLE_TRIM_ROWS").ok_or("DURABLE_TRIM_ROWS: not set when this test was built")?;
    let mut stored = Stored::new("release-after", RTT_MS)?;
    let mut writer = Writer::new(5, 200)?;
    stored.held = true;
    writer.until_a_wait(&mut stored, 2_000)?;
    for _ in 0..20 {
        writer.write(&mut stored)?;
    }
    let hex = |bytes: &[u8]| {
        bytes.iter().fold(String::new(), |mut out, byte| {
            let _ = write!(out, "{byte:02x}");
            out
        })
    };
    let mut text = String::new();
    for (key, value) in stored.all_rows()? {
        let _ = writeln!(text, "{} {}", hex(&key), hex(&value));
    }
    write_text(path, &text).map_err(|why| format!("{path}: {why:?}"))?;
    println!(
        "wrote {path}: the note's {} writes, {} commit rows, {} checkpoints waiting, the log from {:?}",
        writer.at,
        stored.rows.len(),
        stored.waits,
        stored.first_position()
    );
    Ok(())
}

#[test]
#[ignore = "a measurement: run with --ignored --nocapture"]
fn a_small_busy_record_actor() -> Result<(), String> {
    let lost = counted("a small busy record actor, a commit every 5 ms", |stored| {
        record_actor(stored, 3_000, 5, 200)
    })?;
    none_lost_at_any(&lost)
}

#[test]
#[ignore = "a measurement: run with --ignored --nocapture"]
fn a_large_busy_record_actor() -> Result<(), String> {
    let lost = counted("a large busy record actor, 100 KB, a commit every 20 ms", |stored| {
        record_actor(stored, 400, 20, 100_000)
    })?;
    none_lost_at_any(&lost)
}

#[test]
#[ignore = "a measurement: run with --ignored --nocapture"]
fn an_apps_index() -> Result<(), String> {
    counted("an app's index over 20 notes, a feed every 5 ms", |stored| {
        app_index(stored, 3_000, 5, 20)
    })
    .map(drop)
}

#[test]
#[ignore = "a measurement: run with --ignored --nocapture"]
fn every_commit_takes_a_row_out() -> Result<(), String> {
    counted(
        "storage alone, every commit deletes a row, a commit every 5 ms",
        |stored| every_commit_deletes(stored, 1_000, 5),
    )
    .map(drop)
}

/// A bucket down for 10 s under a small and a large busy record actor, at each round trip: how far towards an actor's
/// cap its log grows, and how soon after the bucket is back it is taken out.
#[test]
#[ignore = "a measurement: run with --ignored --nocapture"]
fn a_bucket_outage() -> Result<(), String> {
    let cases = [("small", 5, 200), ("large", 20, 100_000)];
    for (size, gap_ms, body_bytes) in cases {
        for rtt_ms in ROUND_TRIPS {
            let run = outage(&format!("outage-{size}-{rtt_ms}"), rtt_ms, gap_ms, body_bytes, 10_000)?;
            let case = format!(
                "a {size} record actor, a commit every {gap_ms} ms, the bucket down 10 s after {} writes",
                run.writes[0]
            );
            let (line, lost) = said(&case, &run.stored)?;
            // What the log gained over the outage, a second, and how long an outage that fills the database would be.
            let gained = run.stored.count.most_bytes.saturating_sub(run.bytes_before);
            let rate = gained as f64 / 10.0;
            let room = ACTOR_DATABASE.value().0.saturating_sub(run.bytes_before as u64);
            println!(
                "{line}\n  before the outage at most {} commit rows, {} bytes as it began; the log from position {:?} \
                 as it began to {:?} as it ended; the first commit after the bucket came back that took rows out came \
                 {:?} ms after; the log gained {:.0} bytes a second while the bucket was down, so an outage of {:.0} s \
                 fills an actor's database",
                run.most_rows_before,
                run.bytes_before,
                run.began_at,
                run.ended_at,
                run.trimmed_after_ms,
                rate,
                room as f64 / rate.max(1.0),
            );
            if lost > 0 {
                return Err(format!("{case}: {lost} commit rows in no file"));
            }
        }
    }
    Ok(())
}
