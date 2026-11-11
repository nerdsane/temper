//! covers = ["S-COMMIT-04"]
//! route = "dst"
//!
//! A record is committed in the actor its id names, and a child's id holds its parent's, so a move makes a child only
//! of its own record: a record of another actor is made by a make. Here an order's move puts a line under whichever
//! order its input names. Under its own order's id the line goes, in that order's actor. Under an order no one made it
//! is refused, typed, and writes nothing, so no line sits where its id doesn't lead, and so is one under an id that
//! only spells its own order's actor's name. Under an order whose own line holds that id, it is refused as a typed
//! conflict and leaves both orders as they were. Each line reads where its id leads, and what no commit wrote is
//! absent. Under the seed's faults a line asked for under another order's id never goes, and each line its own order
//! made reads as that order made it.
use super::groups::{get, in_a_path, its_actor, record_path, status_said};
use super::world::{
    Claims, Issuer, SIGNS_PEOPLE, Stop, Work, World, code_of, goes, loaded, move_path, name, ran_on, refused, shown,
    text, written,
};
use crate::Ending;
use std::sync::OnceLock;
use temper_api::ApiAnswer;
use temper_check::gate::bundle_hash;
use temper_ir::kinds::App;
use temper_ir::kinds::record::KERNEL_COMMIT_ACTION;
use temper_ir::limits::POLICY_WORK;
use temper_ir::values::Value;
use temper_kernel::commit::{MachineFrom, MoveTable, Serving};
use temper_kernel::policy::{Authority, PolicyDoor};
use temper_policy::CedarDoor;
use temper_step::TransitionTable;

const ANN: &str = "subject-ann-6161";
const WORK: u64 = 3;

/// Orders with lines, as in `groups.rs`, but an order's `add_line` puts its line under the order its input names, where
/// `groups.rs` puts it under the moving order's own id.
const SPAWNS_SPEC: &str = r#"
module line_record {
  import temper.* from "./temper"

  type LineId = Id
  type Status = Placed | Packed
  type Row = { status: Status, note: str }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Line", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "pack", from: Statuses([Placed]) }]
  pure val marks: List[Mark] = [ChildOf("Order")]

  pure def pack_guard(t: Row, i: NoInput, c: Ctx): bool = true
  pure def pack_apply(t: Row, i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { ...t, status: Packed }, follow: [] }
  // temper:generated begin
  // temper:generated end
}

module order_record {
  import temper.* from "./temper"
  import line_record as line_record

  type OrderId = Id
  type Status = | Standing
  type Row = { status: Status }
  type Msg = NoMsgs
  type Ask = NoAsks
  type AddIn = { under: OrderId, note: str }

  pure val record: RecordDecl = { name: "Order", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "open_order", from: FirstMove },
    { name: "add_line", from: Statuses([Standing]) },
  ]

  pure def open_order_guard(i: NoInput, c: Ctx): bool = true
  pure def open_order_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Standing }, follow: [] }
  pure def add_line_guard(v: View, i: AddIn, c: Ctx): bool = true
  pure def add_line_apply(v: View, i: AddIn, c: Ctx): Move[View, Do, Msg, Ask] = {
    next: {
      ...v,
      line_record_rows: v.line_record_rows.put(child_id(i.under, "l1"), { status: line_record::Placed, note: i.note }),
    },
    follow: [],
  }
  // temper:generated begin
  // temper:generated end
}

module spawns {
  import temper.* from "./temper"
  import line_record as line_record
  import order_record as order_record

  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Order", moves: ["open_order", "add_line"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Line", moves: ["pack"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Order", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Line", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
"#;

fn spawns_bundle() -> &'static str {
    static HELD: OnceLock<String> = OnceLock::new();
    HELD.get_or_init(|| written(SPAWNS_SPEC))
}

fn spawns_app() -> &'static App {
    static HELD: OnceLock<App> = OnceLock::new();
    HELD.get_or_init(|| loaded(spawns_bundle()))
}

#[derive(Debug)]
pub struct Spawns;
impl MoveTable for Spawns {
    fn table() -> TransitionTable {
        TransitionTable::new(spawns_app().clone())
    }
    fn serving() -> Serving {
        Serving {
            bundle: bundle_hash(spawns_bundle().as_bytes()),
            control_position: 0,
        }
    }
    fn policy() -> Option<(Box<dyn PolicyDoor>, Authority)> {
        let door = CedarDoor::new(spawns_app(), POLICY_WORK.value());
        Some((Box::new(door), Authority::default()))
    }
}
type SpawnsWorld = World<MachineFrom<Spawns>>;

/// The caller, with this app installed and served as a real program serves one: its credential and the app's id.
fn served(world: &mut SpawnsWorld, seed: u64) -> Result<(String, String), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    world.bind(&tenant, &site, "records", &[SIGNS_PEOPLE])?;
    let ann = site.signed(&Claims::of("records", ANN, world.now_ms()));
    let app = world.installed(&ann, spawns_bundle())?;
    world.holds_ir(spawns_bundle(), spawns_app().clone());
    Ok((ann, app))
}

/// A move on this record, by its id alone.
fn moved(world: &mut SpawnsWorld, app: &str, on: (&str, &str, &str), who: &str, body: &str) -> Result<ApiAnswer, Stop> {
    let (set, id, action) = on;
    let request = world.post(&move_path(app, set, &in_a_path(id), action), Some(who), body);
    world.http_until_told(&request)
}

/// An order, by its first move, and the actor that move ran in.
fn opened(world: &mut SpawnsWorld, app: &str, who: &str, order: &str) -> Result<String, Stop> {
    let opened = moved(world, app, ("Order", order, "open_order"), who, "{}")?;
    goes(&opened, &format!("the first move of the order {order}"))?;
    its_actor(&opened)
}

/// An `add_line` body, for a line under this order's id that says this.
fn under(order: &str, note: &str) -> String {
    format!(r#"{{"under":"{order}","note":"{note}"}}"#)
}

/// The moves of the app this actor's one log holds, in order, without the kernel's own bookkeeping.
fn moves_in_the_log(world: &mut SpawnsWorld, actor: &str) -> Result<Vec<String>, Stop> {
    let log = world.log_of(actor)?;
    let of_the_app = log
        .iter()
        .filter(|commit| commit.action.as_str() != KERNEL_COMMIT_ACTION);
    Ok(of_the_app.map(|commit| commit.action.as_str().to_owned()).collect())
}

/// What the commits of this actor's log left of a line's note, read from the log, which is the truth.
fn note_in_the_log(world: &mut SpawnsWorld, actor: &str, line: &str) -> Result<Option<Value>, Stop> {
    let log = world.log_of(actor)?;
    let wrote = log.iter().flat_map(|commit| commit.written.iter());
    let mut this = wrote.filter(|written| written.id.as_str() == line);
    let last = this
        .next_back()
        .map(|written| written.fields.get(&name("note")).cloned());
    Ok(last.flatten())
}

/// That this was refused, with a typed reason. SPEC names none for a child its move's actor is not the one to hold.
fn refused_typed(answer: &ApiAnswer, what: &str) -> Result<(), Stop> {
    if (400..500).contains(&answer.status) && code_of(answer).is_some() {
        return Ok(());
    }
    Err(format!(
        "{what} should have been refused, with a typed reason, and got {}",
        shown(answer)
    )
    .into())
}

/// That this was refused as a typed conflict.
fn conflict(answer: &ApiAnswer, what: &str) -> Result<(), Stop> {
    if answer.status == 409 && code_of(answer).is_some() {
        return Ok(());
    }
    Err(format!(
        "{what} should have been refused as a typed conflict, and got {}",
        shown(answer)
    )
    .into())
}

/// That a read of this line goes, from this actor, and says this note.
fn line_reads(
    world: &mut SpawnsWorld,
    app: &str,
    who: &str,
    line: &str,
    (actor, note): (&str, &str),
) -> Result<(), Stop> {
    let read = world.http_until_told(&get(&record_path(app, "Line", line), who))?;
    goes(&read, &format!("a read of the line {line}"))?;
    if its_actor(&read)? != actor {
        return Err(format!(
            "the line {line} should be read from {actor}, and was read {}",
            shown(&read)
        )
        .into());
    }
    if status_said(&read).as_deref() != Some("Placed") || !String::from_utf8_lossy(&read.body).contains(note) {
        return Err(format!("the line {line} should say {note:?}, and read {}", shown(&read)).into());
    }
    Ok(())
}

fn script(world: &mut SpawnsWorld, seed: u64) -> Result<(), Stop> {
    let (ann, app) = served(world, seed)?;
    let o1 = opened(world, &app, &ann, "o1")?;
    let o2 = opened(world, &app, &ann, "o2")?;
    let prefix = o1
        .strip_suffix("Order-o1")
        .ok_or_else(|| format!("the order o1's move ran in {o1}"))?
        .to_owned();

    // A line under its own order's id goes, in that order's actor, and reads there.
    let own = moved(world, &app, ("Order", "o2", "add_line"), &ann, &under("o2", "by-o2"))?;
    goes(&own, "o2's line under its own id")?;
    if its_actor(&own)? != o2 {
        return Err(format!("o2's own line was made in another actor: {}", shown(&own)).into());
    }
    line_reads(world, &app, &ann, "o2.l1", (o2.as_str(), "by-o2"))?;
    let o1_log = moves_in_the_log(world, &o1)?;
    let o2_log = moves_in_the_log(world, &o2)?;

    // Under an order no one made: Line('ghost.l1') is no child of o1, and its id leads to Order('ghost')'s actor, which
    // would never hold it. Refused, typed, and nothing is written anywhere.
    let ghost = moved(world, &app, ("Order", "o1", "add_line"), &ann, &under("ghost", "by-o1"))?;
    refused_typed(&ghost, "o1's line under the id of an order no one made")?;
    if moves_in_the_log(world, &o1)? != o1_log {
        return Err("o1's refused line under an order no one made wrote to o1's log".into());
    }
    if !moves_in_the_log(world, &format!("{prefix}Order-ghost"))?.is_empty() {
        return Err("a refused line under an order no one made wrote to that order's actor".into());
    }
    let absent = world.http_until_told(&get(&record_path(&app, "Line", "ghost.l1"), &ann))?;
    refused(
        &absent,
        "no_such_record",
        "a read of the line ghost.l1, which no commit may write",
    )?;
    let absent = world.http_until_told(&get(&record_path(&app, "Order", "ghost"), &ann))?;
    refused(
        &absent,
        "no_such_record",
        "a read of the order ghost, which no one made",
    )?;

    // Under an id that spells o1's own actor's name: Line('Order-o1.l1') is a child of Order('Order-o1'), which no one
    // made, and its id leads to that order's actor, which only shares a spelling with o1's. Refused, typed, and nothing
    // is written anywhere (DST-FINDINGS 171).
    let spelled = o1
        .strip_prefix(&prefix)
        .ok_or_else(|| format!("the order o1's move ran in {o1}"))?
        .to_owned();
    let named = moved(
        world,
        &app,
        ("Order", "o1", "add_line"),
        &ann,
        &under(&spelled, "by-o1"),
    )?;
    refused_typed(&named, "o1's line under an id that spells o1's own actor's name")?;
    if moves_in_the_log(world, &o1)? != o1_log {
        return Err("o1's refused line under an id that spells its actor's name wrote to o1's log".into());
    }
    if !moves_in_the_log(world, &format!("{prefix}Order-{spelled}"))?.is_empty() {
        return Err("a refused line under an id that spells o1's actor's name wrote to that order's actor".into());
    }
    let absent = world.http_until_told(&get(&record_path(&app, "Line", &format!("{spelled}.l1")), &ann))?;
    refused(
        &absent,
        "no_such_record",
        "a read of the line under the id that spells o1's actor's name, which no commit may write",
    )?;

    // Under o2's id, which o2's own line holds: a spawn onto an existing id, refused as a typed conflict, and every
    // record as it was.
    let taken = moved(world, &app, ("Order", "o1", "add_line"), &ann, &under("o2", "by-o1"))?;
    conflict(&taken, "o1's line under the id o2's own line holds")?;
    if moves_in_the_log(world, &o1)? != o1_log || moves_in_the_log(world, &o2)? != o2_log {
        return Err("o1's refused line under o2's id wrote to an order's log".into());
    }
    if note_in_the_log(world, &o1, "o2.l1")?.is_some() {
        return Err("o1's log holds a line under o2's id".into());
    }
    line_reads(world, &app, &ann, "o2.l1", (o2.as_str(), "by-o2"))?;

    // The refusals left nothing in the way: o1's own line goes, in o1's actor, and reads there.
    let mine = moved(world, &app, ("Order", "o1", "add_line"), &ann, &under("o1", "by-o1"))?;
    goes(&mine, "o1's line under its own id")?;
    if its_actor(&mine)? != o1 {
        return Err(format!("o1's own line was made in another actor: {}", shown(&mine)).into());
    }
    line_reads(world, &app, &ann, "o1.l1", (o1.as_str(), "by-o1"))?;

    // Under the seed's faults, each order makes its own line, and asks for one under the next order's id and one under
    // an id no one made, which never go.
    let mut work = Vec::new();
    for at in 0..WORK {
        let (order, next) = (format!("w{at}"), format!("w{}", (at + 1) % WORK));
        let path = move_path(&app, "Order", &order, "add_line");
        let open = world.post(&move_path(&app, "Order", &order, "open_order"), Some(&ann), "{}");
        let own = world.post(&path, Some(&ann), &under(&order, &format!("by-{order}")));
        let across = world.post(&path, Some(&ann), &under(&next, &format!("by-{order}")));
        let nowhere = world.post(&path, Some(&ann), &under(&format!("none-{at}"), &format!("by-{order}")));
        work.extend([
            Work::good(&open),
            Work::good(&own),
            Work::never(&across),
            Work::never(&nowhere),
        ]);
        work.extend([Work::good(&open), Work::good(&own), Work::never(&across)]);
        work.push(Work::good(&get(
            &record_path(&app, "Line", &format!("{order}.l1")),
            &ann,
        )));
    }
    world.under_faults(work)?;

    // What a read says of each line is what its own order's log holds, and a line under an id no one made is absent.
    for at in 0..WORK {
        let (order, line) = (format!("w{at}"), format!("w{at}.l1"));
        let actor = format!("{prefix}Order-{order}");
        let note = format!("by-{order}");
        match note_in_the_log(world, &actor, &line)? {
            None => {
                let read = world.http_until_told(&get(&record_path(&app, "Line", &line), &ann))?;
                refused(&read, "no_such_record", &format!("the line {line} no commit wrote"))?;
            }
            Some(held) if held == text(&note) => {
                line_reads(world, &app, &ann, &line, (actor.as_str(), note.as_str()))?;
            }
            Some(held) => {
                return Err(format!("{order}'s log holds its line as {held:?}, and only {order} makes it").into());
            }
        }
        let nowhere = format!("none-{at}.l1");
        let read = world.http_until_told(&get(&record_path(&app, "Line", &nowhere), &ann))?;
        refused(
            &read,
            "no_such_record",
            &format!("the line {nowhere}, under an order no one made"),
        )?;
    }
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    ran_on(seed, Some(spawns_app()), None, |world| script(world, seed))
}
