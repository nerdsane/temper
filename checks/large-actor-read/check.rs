//! `checks/49-large-actor-read` (S-READ-01): a read of one record on a large record actor, by a machine started for that
//! read alone, as a node starts an idle actor to read it and lets it go after, decodes the log back to the commit that
//! last wrote the record, and not the checkpoint, while the log since the checkpoint holds that commit.
//!
//! On a world of 546 child records (world.qnt), through the one generator, the one loader and the production machine
//! under the app's own Cedar authorizer:
//! 1. Once the world was last written after the latest checkpoint and before where a read of the log's end starts, a
//!    fresh machine's read of it reads no checkpoint row. Until 11 December 2026 it folded the checkpoint and every
//!    commit after it, which was three quarters of such a read's time on this world (t-v2-large-actor-read).
//! 2. Every read says what it said before, byte for byte: a fresh machine's read is the read of the machine that made
//!    the commits, which holds the fold of the whole log, when the tail wrote the world, when only the log since the
//!    checkpoint did, and when only the checkpoint holds it.
//!
//! Exit 1 means a promise is broken; anything else that stops this is no finding, and exits 2.

use std::collections::BTreeMap;
use std::process::ExitCode;

use temper_check::loader::{BundleFile, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{DESTINATION_DEADLINE_CEILING, POLICY_WORK};
use temper_ir::values::{Int, Name, OpaqueId, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::commit::{MoveMachine, MoveReply, MoveRequest, Serving};
use temper_kernel::outcome::{CallEnded, ReadOutcome, ReadRequest, read_outcome};
use temper_kernel::policy::Authority;
use temper_kernel::{ActorMachine, MachineError, Row, Txn};
use temper_policy::CedarAuthorizer;
use temper_step::TransitionTable;

const WORLD: &str = include_str!("world.qnt");
/// The world's own moves come one in this many, more than a read of the log's end reads, so its tail can miss it.
const WORLD_EVERY: usize = 40;
const CHECKPOINT: &[u8] = b"checkpoint/";
const COMMIT: &[u8] = b"commit/";

struct Stopped(String);

impl From<MachineError> for Stopped {
    fn from(why: MachineError) -> Self {
        Self(format!("{why:?}"))
    }
}

/// An actor's store in memory, counting the checkpoint rows a run reads.
#[derive(Default, Clone)]
struct Seam {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    now_ms: u64,
    checkpoint_reads: usize,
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
        self.checkpoint_reads += usize::from(key.starts_with(CHECKPOINT));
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
        let mut out = Vec::new();
        for (key, value) in self.rows.range(start.max(prefix).to_vec()..) {
            if !key.starts_with(prefix) || out.len() >= most {
                break;
            }
            self.checkpoint_reads += usize::from(key.starts_with(CHECKPOINT));
            out.push((key.clone(), value.clone()));
        }
        Ok(out)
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

impl Seam {
    /// The position in the key of the first row under this prefix, or of the last.
    fn position(&self, prefix: &[u8], last: bool) -> Option<u64> {
        let mut under = self.rows.keys().filter(|key| key.starts_with(prefix));
        let key = if last { under.next_back() } else { under.next() }?;
        std::str::from_utf8(&key[prefix.len()..]).ok()?.parse().ok()
    }

    /// Where a read of the log's end starts.
    fn tail_from(&self) -> u64 {
        let row = self.rows.get(b"tail-from".as_slice());
        row.and_then(|row| <[u8; 8]>::try_from(row.as_slice()).ok())
            .map_or(0, u64::from_be_bytes)
    }
}

fn person() -> Principal {
    let id = OpaqueId::new("person".to_string());
    Principal::verified(CallerKind::Person, id.clone(), Some(id))
}

fn name(text: &str) -> Result<Name, Stopped> {
    Name::parse(text).map_err(|why| Stopped(format!("{text} is no name: {why:?}")))
}

fn text(value: &str) -> Value {
    Value::Text(value.to_string().into())
}

fn int(value: i128) -> Value {
    Value::Int(Int::from_i128(value))
}

fn loaded(text: &str) -> Result<App, Stopped> {
    let written = text.to_string();
    let files = [BundleFile {
        path: "world.qnt".to_string(),
        text: written,
    }];
    let ceilings = Ceilings {
        destination_deadline: DESTINATION_DEADLINE_CEILING.value(),
    };
    load(&files, &ceilings)
        .map(|admitted| admitted.ir)
        .map_err(|why| Stopped(format!("the one loader refused it: {why:?}")))
}

fn machine(app: &App) -> MoveMachine {
    let serving = Serving {
        bundle: "a fixture's bundle".to_string(),
        control_position: 0,
    };
    MoveMachine::new(TransitionTable::new(app.clone()), serving)
        .under_policy(Box::new(CedarAuthorizer::new(app, POLICY_WORK.value())), Authority::default())
}

/// Where the world's last write is: in the commits a read of the log's end reads, in the log since the latest
/// checkpoint, or in that checkpoint alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    Tail,
    SinceCheckpoint,
    Checkpoint,
}

struct World {
    app: App,
    machine: MoveMachine,
    seam: Seam,
    moves: usize,
    /// The position of the world's last commit.
    written_at: u64,
}

impl World {
    fn applied(&mut self, set: &str, action: &str, record: &str, input: Vec<(String, Value)>) -> Result<(), Stopped> {
        self.seam.now_ms += 1_000;
        self.moves += 1;
        let request = MoveRequest {
            set: name(set)?,
            action: name(action)?,
            record: OpaqueId::new(record.to_string()),
            input,
            principal: person(),
            key: format!("move-{}", self.moves),
            trace_context: Vec::new(),
            platform_positions: Vec::new(),
            stored_bytes: None,
            only_roles: None,
            standing: CauseStanding::MayNot,
            asked: None,
        };
        let reply = MoveReply::from_bytes(&self.machine.handle(&request.to_bytes()?, &mut self.seam)?)?;
        if !matches!(reply, MoveReply::Applied { .. }) {
            return Err(Stopped(format!("{set} {record}'s {action} was not applied: {reply:?}")));
        }
        if set == "World" {
            self.written_at = self.seam.position(COMMIT, true).unwrap_or(0);
        }
        Ok(())
    }

    /// The workload's next move: the world's one in `WORLD_EVERY` while `world` says it moves, else a play's.
    fn step(&mut self, world: bool) -> Result<(), Stopped> {
        let at = self.moves;
        if world && at % WORLD_EVERY == 0 {
            let input = vec![
                ("persona_sim".to_string(), text(&format!("debate {at}"))),
                (
                    "debated_tickers".to_string(),
                    Value::List(vec![text("NVDA"), text("AMD")]),
                ),
            ];
            return self.applied("World", "debated", "w", input);
        }
        let i = at as i128;
        let input = vec![
            ("ev_c".to_string(), int(i % 997)),
            ("win_bp".to_string(), int(i % 5000)),
            (
                "proj_p50_c".to_string(),
                Value::List((0..8).map(|k| int(14_000 + i % 300 + k)).collect()),
            ),
            ("why".to_string(), text(&format!("{at:08}"))),
        ];
        self.applied("Play", "price", &format!("w.p{}", at % 220), input)
    }

    fn place(&self) -> Place {
        let checkpoint = self.seam.position(CHECKPOINT, false).unwrap_or(0);
        if self.written_at >= self.seam.tail_from() {
            Place::Tail
        } else if self.written_at > checkpoint {
            Place::SinceCheckpoint
        } else {
            Place::Checkpoint
        }
    }

    /// The world as the machine that made the commits reads it, and as a machine started for this read alone does, with
    /// the checkpoint rows the second read.
    fn reads(&mut self) -> Result<(Vec<u8>, Vec<u8>, usize), Stopped> {
        let asked = ReadRequest {
            record: name("World")?,
            id: OpaqueId::new("w".to_string()),
            principal: person(),
            under: 0,
        }
        .to_bytes()?;
        let mut fresh = machine(&self.app);
        let mut seam = self.seam.clone();
        seam.checkpoint_reads = 0;
        let started = fresh.handle(&asked, &mut seam)?;
        let held = self.machine.handle(&asked, &mut self.seam)?;
        Ok((held, started, seam.checkpoint_reads))
    }
}

fn check(broken: &mut Vec<String>) -> Result<(), Stopped> {
    let app = loaded(WORLD)?;
    let mut world = World {
        machine: machine(&app),
        app,
        seam: Seam {
            now_ms: 1_000_000,
            ..Seam::default()
        },
        moves: 0,
        written_at: 0,
    };
    let part = |p: String| vec![("part".to_string(), text(&p))];
    world.applied("World", "open", "w", vec![("title".to_string(), text("AI compute"))])?;
    let kinds = [
        ("add_event", "e", 31),
        ("add_edge", "c", 75),
        ("record_sim_run", "r", 220),
        ("propose_play", "p", 220),
    ];
    for (action, prefix, count) in kinds {
        for at in 0..count {
            world.applied("World", action, "w", part(format!("{prefix}{at}")))?;
        }
    }
    // Each place the world's last write can be, in turn: the world moves until a read has met it in the tail and since
    // the checkpoint, then only its plays move until the checkpoint alone holds it.
    let mut seen = Vec::new();
    while seen.len() < 3 && world.moves < 2_000 {
        world.step(seen.len() < 2)?;
        let place = world.place();
        if seen.contains(&place) || (seen.len() < 2 && place == Place::Checkpoint) {
            continue;
        }
        seen.push(place);
        let (held, started, checkpoint_reads) = world.reads()?;
        println!(
            "large-actor-read: world last written at {} ({place:?}), after {} moves: a fresh machine's read took {} \
             checkpoint rows, {} reply bytes",
            world.written_at,
            world.moves,
            checkpoint_reads,
            held.len()
        );
        if !matches!(read_outcome("", CallEnded::Replied(&held)), ReadOutcome::Found { .. }) {
            broken.push(format!("the world read as no record found ({place:?})"));
        }
        if started != held {
            broken.push(format!(
                "a fresh machine read the world otherwise than the machine holding the fold ({place:?})"
            ));
        }
        if place == Place::SinceCheckpoint && checkpoint_reads > 0 {
            broken.push(format!(
                "a fresh machine read {checkpoint_reads} checkpoint rows for a record the log since the checkpoint wrote"
            ));
        }
    }
    if seen.len() < 3 {
        return Err(Stopped(format!("the workload reached only {seen:?}")));
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut broken = Vec::new();
    if let Err(Stopped(why)) = check(&mut broken) {
        eprintln!("large-actor-read: could not run: {why}");
        return ExitCode::from(2);
    }
    if broken.is_empty() {
        println!("large-actor-read: ok");
        return ExitCode::SUCCESS;
    }
    for why in &broken {
        println!("large-actor-read: {why}");
    }
    ExitCode::from(1)
}
