//! covers = ["S-TENANT-05", "S-CLUSTER-03"]
//! route = "dst"
//!
//! One tenant's bad row stopped serve for all (L2-188). Whole files gone bad are the runtime's to catch, so this is the
//! other kind: every file reads, and one row of the log does not. A new holder has restored a log too long for its
//! page cache, and it is about to run its start, when one byte of the row changes on that node's disk.
//!
//! That start reports a corrupt record, typed, and reads through the read door fail rather than answer around the row.
//! The actor beside it, in its app, serves, the seed's faults run past it, and the app, whose control actor is well,
//! stands ready.
use super::starting::{
    BUNDLE, CONTROL_POSITION, Heard, NODES, PAST_ANY_LEASE_MS, Run, actor_of, app, app_prefix, field_of, name,
    on_the_seam, read_of, scripted, the_agent,
};
use crate::Ending;
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Effect, Target};
use temper_ir::kinds::expr::Expr;
use temper_ir::schema::{InputKey, InputSchema, InputSource};
use temper_ir::values::{OpaqueId, Type, Value};
use temper_kernel::commit::{MachineFrom, MoveRequest, MoveTable, Serving};
use temper_kernel::log::{LOG_PREFIX, LOG_SCHEMA_VERSION, log_key};
use temper_kernel::outcome::{ReadOutcome, WriteOutcome};
use temper_kernel::start::{AppStatus, StartFailure, StartStatus};
use temper_sim::{Failure, FaultKind, NodeView, Request, Step};
use temper_step::TransitionTable;

/// The app these orders serve, whose `Note` takes a text that its commit holds.
fn app_with_long_notes() -> App {
    let mut app = app();
    for record in &mut app.records {
        let mut note = field_of("note", Type::Text);
        note.initial = Some(Value::Text(String::new()));
        record.fields.push(note);
    }
    for action in &mut app.actions {
        if action.name == name("Note") {
            action.input = InputSchema {
                keys: vec![InputKey {
                    name: name("text"),
                    ty: Type::Text,
                    source: InputSource::Caller,
                }],
            };
            action.effects = vec![Effect::Set {
                on: Target::This,
                field: name("note"),
                value: Expr::Input(name("text")),
            }];
        }
    }
    app
}

#[derive(Debug)]
pub struct LongNotes;
impl MoveTable for LongNotes {
    fn table() -> TransitionTable {
        TransitionTable::new(app_with_long_notes())
    }
    fn serving() -> Serving {
        Serving {
            bundle: BUNDLE.to_owned(),
            control_position: CONTROL_POSITION,
        }
    }
}

type Script = Run<MachineFrom<LongNotes>>;

/// A note on this order, of this long a text.
fn note(order: &str, key: &str, bytes: usize) -> Vec<u8> {
    let request = MoveRequest {
        action: name("Note"),
        record: OpaqueId::new(order.to_owned()),
        input: vec![("text".to_owned(), Value::Text("x".repeat(bytes)))],
        principal: the_agent(),
        key: key.to_owned(),
        trace_context: vec![],
        platform_positions: vec![],
    };
    request.to_bytes().expect("a request of this app has a form")
}

const TENANT: u128 = 3;
const APP: u128 = 11;
/// What an app's control actor is called, under its prefix.
const CONTROL: &str = "control";
/// The node that first holds the record, the node whose disk goes bad, and the node that holds what stands beside it.
const FIRST_HOLDER: u64 = NODES[0];
const BAD_DISK: u64 = NODES[1];
const BESIDE_ON: u64 = NODES[2];
/// The position of the row that goes bad, the log's last: the first thing a restore's check reads, so the first its
/// page cache lets go of. Every row before it says something a lenient replay could answer from.
const BAD_ROW: u64 = 1 + NOTES as u64;
/// How many moves the seed's workload asks for under its faults.
const WORKLOAD: usize = 20;
/// How many notes come after the row that goes bad, and how long each is. Each fills a page of its own and spills into
/// no other, since SQLite reads a long value past its cache. What a restore reads in checking the log has then pushed
/// that row's page out of a database's page cache, 256 KiB, long before the end.
const NOTES: usize = 80;
const NOTE_BYTES: usize = 3_000;

/// The bytes a holder's database file holds that start the row at this position, up to the end of its version.
fn start_of_row(run: &Script, node: u64, actor: &str, position: u64) -> Result<Vec<u8>, Failure> {
    let world = run.sim.world();
    let nodes = world.nodes();
    let view = nodes.iter().find(|view| NodeView::id(view) == node);
    let Some(Ok(Some(rows))) = view.map(|view| view.rows(actor, LOG_PREFIX)) else {
        return run.fail(format!("node {node} has no log of {actor} to damage"));
    };
    let key = log_key(position);
    let Some((_, value)) = rows.iter().find(|(row, _)| *row == key) else {
        return run.fail(format!("node {node} holds no row at position {position}"));
    };
    let Some(at) = value
        .windows(LOG_SCHEMA_VERSION.len())
        .position(|bytes| bytes == LOG_SCHEMA_VERSION)
    else {
        return run.fail("a commit row holds no version of the log's schema");
    };
    Ok([&key[..], &value[..at + LOG_SCHEMA_VERSION.len()]].concat())
}

/// One byte of the row's version changes on this node's disk, wherever the row lies. A page keeps old copies of what
/// moved to another, and only one copy is the row, so this goes on until no copy is left.
fn goes_bad(run: &mut Script, node: u64, start: &[u8]) -> Result<(), Failure> {
    let landed_so_far = |run: &Script| {
        let landed = run.sim.landed();
        landed.get(&FaultKind::DiskCorrupted).map_or(0, |landed| landed.times)
    };
    let before = landed_so_far(run);
    let mut last = before;
    loop {
        run.sim
            .apply(Step::CorruptDiskBytes(node, start.to_vec()), &mut run.heard)?;
        let now = landed_so_far(run);
        if now == last {
            break;
        }
        last = now;
    }
    if last == before {
        return run.fail(format!("no byte changed on node {node}'s disk, so nothing is tested"));
    }
    Ok(())
}

fn script(run: &mut Script) -> Result<(), Failure> {
    let bad = actor_of(TENANT, APP, "bad-row");
    let beside = actor_of(TENANT, APP, "beside-it");
    run.committed(FIRST_HOLDER, &bad, "Open")?;
    for at in 0..NOTES {
        let ended = run.ask(FIRST_HOLDER, &bad, &note(&bad, &format!("note-{at}"), NOTE_BYTES))?;
        if !matches!(ended.write_outcome(), Some(WriteOutcome::Committed { .. })) {
            return run.fail(format!("a note on {bad} was told {:?}", ended.write_outcome()));
        }
    }
    run.committed(BESIDE_ON, &beside, "Open")?;
    let start = start_of_row(run, FIRST_HOLDER, &bad, BAD_ROW)?;

    run.sim.apply(Step::Crash(FIRST_HOLDER), &mut run.heard)?;
    run.heard.damaged(&bad, StartFailure::CorruptRecord);
    run.pass(PAST_ANY_LEASE_MS)?;
    run.sim.apply(Step::Load(BAD_DISK, bad.clone()), &mut run.heard)?;
    let on_the_bad_disk = |view: &NodeView<'_>| NodeView::id(view) == BAD_DISK && view.in_its_hook(&bad);
    let about_to_start = run.sim.drive(
        &mut run.heard,
        |_| true,
        |world| world.nodes().iter().any(on_the_bad_disk),
    )?;
    if !about_to_start {
        return run.fail(format!(
            "{bad} never came to its start hook on node {BAD_DISK}: {:?}",
            run.statuses(&bad)
        ));
    }
    {
        let world = run.sim.world();
        let nodes = world.nodes();
        for v in nodes.iter() { eprintln!("DEBUG before node {} in_hook {} status {:?}", v.id(), v.in_its_hook(&bad), v.start_status(&bad)); }
        eprintln!("DEBUG start bytes {} : {:?}", start.len(), String::from_utf8_lossy(&start));
    }
    let landed_before = run.sim.landed().get(&FaultKind::DiskCorrupted).map_or(0, |l| l.times);
    goes_bad(run, BAD_DISK, &start)?;
    let landed_after = run.sim.landed().get(&FaultKind::DiskCorrupted).map_or(0, |l| l.times);
    eprintln!("DEBUG landed {landed_before} -> {landed_after}");
    {
        let world = run.sim.world();
        let nodes = world.nodes();
        for v in nodes.iter() { if v.id()==BAD_DISK { let r = v.rows(&bad, LOG_PREFIX); match &r { Ok(Some(rows)) => { let bad_rows = rows.iter().filter(|(_, row)| temper_kernel::commit::CommitRecord::from_row(row).is_err()).count(); eprintln!("DEBUG rows {} bad {}", rows.len(), bad_rows); } other => eprintln!("DEBUG rows other {:?}", other.as_ref().map(|o| o.is_some())) } } }
    }
    run.sim.drive(&mut run.heard, |_| true, |_| false)?;
    {
        let world = run.sim.world();
        let nodes = world.nodes();
        for v in nodes.iter() { eprintln!("DEBUG after node {} status {:?}", v.id(), v.start_status(&bad)); if v.id()==BAD_DISK { let r = v.rows(&bad, LOG_PREFIX); match &r { Ok(Some(rows)) => { let bad_rows = rows.iter().filter(|(_, row)| temper_kernel::commit::CommitRecord::from_row(row).is_err()).count(); eprintln!("DEBUG rows {} bad {}", rows.len(), bad_rows); } other => eprintln!("DEBUG rows other {:?}", other.as_ref().map(|o| o.is_some())) } } }
    }

    let statuses = run.statuses(&bad);
    let said = StartStatus::Failed {
        why: StartFailure::CorruptRecord,
    };
    if !statuses.iter().any(|(node, status)| *node == BAD_DISK && *status == said) {
        return run.fail(format!(
            "{bad}'s row went bad before its start read it, and the nodes say {statuses:?}"
        ));
    }

    let outcome = run.ask_once(BAD_DISK, &bad, &read_of(&bad))?.and_then(|ended| ended.read_outcome());
    if !matches!(outcome, Some(ReadOutcome::Failed { .. })) {
        return run.fail(format!("a read of a log with a bad row was told {outcome:?}"));
    }
    let key = run.next_key();
    let moved = run.ask_once(BAD_DISK, &bad, &note(&bad, &key, 1))?;
    let outcome = moved.and_then(|ended| ended.write_outcome());
    if !matches!(outcome, Some(WriteOutcome::Failed { .. })) {
        return run.fail(format!("a move on a log with a bad row was told {outcome:?}"));
    }

    let told = run.read(BAD_DISK, &beside)?;
    if !matches!(told, ReadOutcome::Found { .. }) || !run.is_ready(&beside) {
        return run.fail(format!(
            "{beside} stands beside a bad row, and a read was told {told:?}, with the nodes saying {:?}",
            run.statuses(&beside)
        ));
    }

    for at in 0..WORKLOAD {
        run.heard.sends(Request {
            actor: beside.clone(),
            body: note(&beside, &format!("work-{at}"), 1),
        });
    }
    run.under_the_seeds_faults()?;
    let told = run.read(BESIDE_ON, &beside)?;
    if !matches!(told, ReadOutcome::Found { .. }) {
        return run.fail(format!("{beside} was read after the faults and told {told:?}"));
    }

    let app = app_prefix(TENANT, APP);
    let on = run.a_node_up();
    run.sim.apply(Step::Load(on, format!("{app}{CONTROL}")), &mut run.heard)?;
    run.sim.drive(&mut run.heard, |_| true, |_| false)?;
    let stands = run.sim.world().app_status(&app);
    if stands != AppStatus::Ready {
        return run.fail(format!(
            "app {app}'s control actor is well, and the app stands as {stands:?}"
        ));
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted::<MachineFrom<LongNotes>>(seed, on_the_seam(), Heard::holding_ready_to_its_word(), script)
}
