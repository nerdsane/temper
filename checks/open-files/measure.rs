//! `checks/83-open-files` (S-CLUSTER-06): what a node's open files come to as its records grow, measured on v2's
//! machine for a transition table, on v2's nodes over the pinned runtime's own engine and its simulated disk, whose
//! file table counts each file SQLite opens, its shared memory among them, as a process's does. Nothing else runs and
//! no fault is on, so each number is the same on every run.
//!
//! Each node's process may hold `OPEN_FILES` files, too few to hold every record's store open. A client moves each of
//! `RECORDS` records once, more each time, and this reads the most files each node held open at once. A node's open
//! files follow the actors it keeps loaded, which its file table bounds, not the records it holds: at every count the
//! most stays within the table, no open is refused for a full one, every move commits, and a node put an idle actor
//! out to make room, so the count did press on the table. The production node's share of its table is printed beside
//! (the parts `temper-serve` keeps beside its actors, from `temper_ir::limits`), and on the staging node, 21 November,
//! 20,000 records more took it to a most of 63,713 open files under 65,536 (STATE.md, W-kernel-a 17:08Z).
//!
//! Exit 1 means a budget is broken, and exit 2 means this could not run.
use std::collections::BTreeMap;
use std::process::ExitCode;

use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Effect, Sources, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::kinds::policy::{ActionRef, Decision, Policy, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::kinds::record::{Field, Record};
use temper_ir::limits::{NODE_OWN_FILES, OUTSIDE_CONNECTIONS_AT_ONCE, REQUESTS_AT_ONCE, BUCKET_CONNECTIONS};
use temper_ir::schema::InputSchema;
use temper_ir::values::{Name, OpaqueId, Type};
use temper_kernel::caller::CauseStanding;
use temper_kernel::claims::actor_name;
use temper_kernel::commit::{MachineFrom, MoveReply, MoveRequest, MoveTable, Serving};
use temper_sim::{Event, Failure, Options, Scenario, Sim, World};
use temper_step::TransitionTable;

/// The seed measured: one schedule, with no faults, the same on every run.
const SEED: u64 = 21;
const NODES: [u64; 2] = [1, 2];
/// The files each node's process may hold open: what 20 loaded actors hold at the 8 files each the vendored storage
/// holds at most (`temperd_storage::FILES_PER_LOADED_ACTOR`).
const OPEN_FILES: u64 = 160;
/// How many records are moved, in each run: past what both nodes together hold loaded, and twice that.
const RECORDS: [usize; 2] = [60, 120];
/// How many times a client sends a move that was not answered, under its one key, before it gives up.
const ATTEMPTS: usize = 6;
/// The record type, its one status, and the bundle the one machine says it serves: any hash, since it serves the table.
const RECORD: &str = "Thing";
const STATUS: &str = "Here";
const MOVE: &str = "touch";
const BUNDLE: &str = "6f70656e2d66696c6573206d65617375726573206f6e65206d616368696e6521";
/// The production node's soft limit of open files on staging (`/proc/<pid>/limits`, 21 November).
const STAGING_OPEN_FILES: u64 = 65_536;

type Done<T> = Result<T, String>;

fn name(text: &str) -> Name {
    Name::parse(text).expect("a name of this app is a name")
}

/// One record type with one move that opens a record or moves it again.
fn app() -> App {
    let action = Action {
        name: name(MOVE),
        record: name(RECORD),
        sources: Sources::Opening(vec![name(STATUS)]),
        input: InputSchema { keys: vec![] },
        guard: vec![],
        effects: vec![Effect::Set {
            on: Target::This,
            field: name("status"),
            value: Expr::Variant {
                name: name(STATUS),
                payload: None,
            },
        }],
        follow_ons: vec![],
        published: false,
        sentence: None,
    };
    let statement = Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::Person),
        what: What::Moves {
            record: RecordRef(name(RECORD)),
            actions: vec![ActionRef(name(MOVE))],
        },
        condition: None,
    };
    App {
        records: vec![Record {
            name: name(RECORD),
            fields: vec![Field {
                name: name("status"),
                ty: Type::Sum(std::iter::once((name(STATUS), None)).collect()),
                index: false,
                server_derived: false,
                personal_to: None,
                initial: None,
                elements_owned_by: None,
                third_party: None,
                short_lived: None,
                sentence: None,
            }],
            status: name("status"),
            status_sentences: Default::default(),
            superstates: vec![],
            alternate_ids: vec![],
            parent: None,
        }],
        policy: Policy {
            groups: vec![],
            roles: vec![],
            statements: vec![statement],
        },
        actions: vec![action],
        rules: vec![],
        timers: vec![],
        imports: vec![],
        integrations: vec![],
        module_contracts: vec![],
        converters: vec![],
        limits: vec![],
    }
}

#[derive(Debug)]
struct Things;
impl MoveTable for Things {
    fn table() -> TransitionTable {
        TransitionTable::new(app())
    }
    fn serving() -> Serving {
        Serving {
            bundle: BUNDLE.to_owned(),
            control_position: 1,
        }
    }
}

fn a_move(id: &str) -> Vec<u8> {
    let request = MoveRequest {
        set: name(RECORD),
        action: name(MOVE),
        record: OpaqueId::new(id.to_owned()),
        input: vec![],
        principal: Principal::verified(CallerKind::Person, OpaqueId::new("caller".to_owned()), None),
        key: format!("{id}-{MOVE}"),
        trace_context: vec![],
        platform_positions: vec![],
        stored_bytes: None,
        only_roles: None,
        standing: CauseStanding::MayChangeApps,
        asked: None,
    };
    request.to_bytes().expect("a request of this app has a form")
}

/// What each answered call was told, by its id.
#[derive(Default)]
struct Calls {
    replies: BTreeMap<u64, Vec<u8>>,
}
impl Scenario for Calls {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if let Event::Answered { call, reply, .. } = event {
            self.replies.insert(*call, reply.clone());
        }
        Ok(())
    }
}

fn said(failure: Failure) -> String {
    format!("transition {}: {}", failure.transition, failure.message)
}

/// What one run came to: the most files each node held open at once, the opens refused, the moves that committed, and
/// whether a node put an idle actor out to make room.
struct Measured {
    most_open: Vec<(u64, u64)>,
    refused: u64,
    committed: usize,
    made_room: bool,
}

fn run(records: usize) -> Done<Measured> {
    let options = Options {
        nodes: NODES.to_vec(),
        faults: vec![],
        ..Options::default()
    };
    let mut calls = Calls::default();
    let mut sim = Sim::<MachineFrom<Things>>::start(SEED, options, &mut calls).map_err(said)?;
    sim.restart_holding_open_files(OPEN_FILES, &mut calls).map_err(said)?;
    let mut committed = BTreeMap::new();
    for _ in 0..ATTEMPTS {
        let mut sent = vec![];
        for at in (0..records).filter(|at| !committed.contains_key(at)) {
            let id = format!("o{at}");
            let actor = actor_name(&name(RECORD), &id);
            let call = sim.send(NODES[at % NODES.len()], &actor, &a_move(&id), &mut calls).map_err(said)?;
            sent.push((at, call));
        }
        if sent.is_empty() {
            break;
        }
        sim.drive(&mut calls, |_| true, |_| false).map_err(said)?;
        for (at, call) in sent {
            let Some(reply) = calls.replies.get(&call) else { continue };
            match MoveReply::from_bytes(reply).map_err(|why| format!("o{at}'s reply reads as {why:?}"))? {
                MoveReply::Applied { position } | MoveReply::Replayed { position } => {
                    committed.insert(at, position);
                }
                MoveReply::BeforeItsKey { .. } => {}
                refused @ MoveReply::Refused { .. } => return Err(format!("o{at}'s move was refused: {refused:?}")),
            }
        }
    }
    Ok(Measured {
        most_open: sim.most_open_files_on_each_node(),
        refused: sim.take_refused_opens(),
        committed: committed.len(),
        made_room: sim.closed_an_idle_actor_to_make_room(),
    })
}

fn main() -> ExitCode {
    let beside = [REQUESTS_AT_ONCE, BUCKET_CONNECTIONS, OUTSIDE_CONNECTIONS_AT_ONCE, NODE_OWN_FILES]
        .iter()
        .fold(0, |files, part| files + part.value().0);
    println!(
        "open-files: a production node keeps {beside} of its files beside its actors (requests, bucket and outside \
         connections, its own); under staging's {STAGING_OPEN_FILES}, {} actors loaded at 8 files each",
        (STAGING_OPEN_FILES - beside) / 8
    );
    let mut broken = vec![];
    let mut mosts = vec![];
    for records in RECORDS {
        let measured = match run(records) {
            Ok(measured) => measured,
            Err(why) => {
                eprintln!("open-files: {records} records could not be measured: {why}");
                return ExitCode::from(2);
            }
        };
        let most = measured.most_open.iter().map(|(_, files)| *files).max().unwrap_or(0);
        mosts.push(most);
        println!(
            "open-files: {records} records under a file table of {OPEN_FILES} on each node: most open at once {:?} \
             (node, files), {} opens refused, {} of {records} moves committed, an idle actor put out to make room: {}",
            measured.most_open, measured.refused, measured.committed, measured.made_room
        );
        if most > OPEN_FILES {
            broken.push(format!("{records} records: a node held {most} files open, past its table of {OPEN_FILES}"));
        }
        if measured.refused > 0 {
            broken.push(format!("{records} records: {} opens were refused for a full file table", measured.refused));
        }
        if measured.committed < records {
            broken.push(format!("{records} records: {} of their moves committed", measured.committed));
        }
        if !measured.made_room {
            broken.push(format!(
                "{records} records: no node put an idle actor out to make room, so the table was not pressed"
            ));
        }
    }
    if broken.is_empty() {
        println!("open-files: the most open at once was {mosts:?} for {RECORDS:?} records, within {OPEN_FILES}: ok");
        return ExitCode::SUCCESS;
    }
    for why in broken {
        println!("open-files: {why}");
    }
    ExitCode::from(1)
}
