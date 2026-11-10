//! What the scenarios of entity groups share: a real Quint app of orders, each with its lines in its own actor, and of
//! shipments, each in an actor of its own, whose move sends a message to a line of an order. A line's sku is a unique key. It is
//! served as a real program serves one: through the one loader, with the API holding what the verdict holds, so a path's id
//! is read by what its type declares. Each scenario's last part runs here too, under the seed's faults.
use super::world::{
    AGENT_KINDS, Claims, Issuer, REVIEWER, SIGNS_PEOPLE, Stop, Work, World, goes, loaded, move_path, ran_on, said,
    written,
};
use crate::Ending;
use std::sync::OnceLock;
use temper_api::{ApiAnswer, ApiRequest};
use temper_check::gate::bundle_hash;
use temper_ir::kinds::App;
use temper_ir::kinds::record::KERNEL_COMMIT_ACTION;
use temper_ir::limits::POLICY_WORK;
use temper_ir::values::Value;
use temper_kernel::commit::{MachineFrom, MoveTable, Serving};
use temper_kernel::policy::{Authority, PolicyDoor};
use temper_policy::CedarDoor;
use temper_step::TransitionTable;

const GROUPS_SPEC: &str = r#"
module line_record {
  import temper.* from "./temper"

  type LineId = Id
  type Status = Placed | Packed
  type Row = { status: Status, sku: str }
  type Msg = NoMsgs
  type Ask = NoAsks

  pure val record: RecordDecl = { name: "Line", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [{ name: "pack", from: Statuses([Placed]) }]
  pure val marks: List[Mark] = [ChildOf("Order"), AlternateId({ name: "by_sku", fields: ["sku"] })]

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
  type AddIn = { part: str, sku: str }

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
      line_record_rows: v.line_record_rows.put(child_id(v.id, i.part), { status: line_record::Placed, sku: i.sku }),
    },
    follow: [],
  }
  // temper:generated begin
  // temper:generated end
}

module shipment_record {
  import temper.* from "./temper"
  import line_record as line_record

  type ShipmentId = Id
  type Status = Loading | Sent
  type Row = { status: Status }
  type Msg = DoPack(NoInput)
  type Ask = NoAsks
  type SendIn = { line: line_record::LineId }

  pure val record: RecordDecl = { name: "Shipment", status: "status" }
  pure val moves: List[MoveDecl[Status]] = [
    { name: "load_up", from: FirstMove },
    { name: "send_off", from: Statuses([Loading]) },
  ]

  pure def load_up_guard(i: NoInput, c: Ctx): bool = true
  pure def load_up_apply(i: NoInput, c: Ctx): Move[Row, Do, Msg, Ask] = { next: { status: Loading }, follow: [] }
  pure def send_off_guard(t: Row, i: SendIn, c: Ctx): bool = true
  pure def send_off_apply(t: Row, i: SendIn, c: Ctx): Move[Row, Do, Msg, Ask] = {
    next: { ...t, status: Sent },
    follow: [SendToRecord({ to: i.line, msg: DoPack(Nothing), paths: no_paths })],
  }
  // temper:generated begin
  // temper:generated end
}

module groups {
  import temper.* from "./temper"
  import line_record as line_record
  import order_record as order_record
  import shipment_record as shipment_record

  pure val agent_kinds: List[str] = ["reviewer"]
  pure val statements: List[Statement] = [
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Order", moves: ["open_order", "add_line"] }), when: Always },
    { decide: Permit, who: CallerAgent, what: MovesOf({ record: "Order", moves: ["open_order", "add_line"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Line", moves: ["pack"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: MovesOf({ record: "Shipment", moves: ["load_up", "send_off"] }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Order", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Line", fields: AllFields }), when: Always },
    { decide: Permit, who: CallerAgentOfKind("reviewer"), what: ReadsOf({ record: "Line", fields: OnlyFields(["status"]) }), when: Always },
    { decide: Permit, who: CallerPerson, what: ReadsOf({ record: "Shipment", fields: AllFields }), when: Always },
  ]
  // temper:generated begin
  // temper:generated end
}
"#;

pub fn groups_bundle() -> &'static str {
    static HELD: OnceLock<String> = OnceLock::new();
    HELD.get_or_init(|| written(GROUPS_SPEC))
}

pub fn groups_app() -> &'static App {
    static HELD: OnceLock<App> = OnceLock::new();
    HELD.get_or_init(|| loaded(groups_bundle()))
}

#[derive(Debug)]
pub struct Groups;
impl MoveTable for Groups {
    fn table() -> TransitionTable {
        TransitionTable::new(groups_app().clone())
    }
    fn serving() -> Serving {
        Serving {
            bundle: bundle_hash(groups_bundle().as_bytes()),
            control_position: 0,
        }
    }
    fn policy() -> Option<(Box<dyn PolicyDoor>, Authority)> {
        let door = CedarDoor::new(groups_app(), POLICY_WORK.value());
        Some((Box::new(door), Authority::default()))
    }
}
pub type GroupsNode = MachineFrom<Groups>;
pub type GroupsWorld = World<GroupsNode>;

/// A run of one script on this app, as an ending.
pub fn ran(seed: u64, script: impl FnOnce(&mut GroupsWorld) -> Result<(), Stop>) -> Ending {
    ran_on(seed, Some(groups_app()), None, script)
}

/// The caller the scenarios act as, with this app installed and served: its credential and the app's id.
pub fn served(world: &mut GroupsWorld, seed: u64, subject: &str) -> Result<(String, String, Issuer), Stop> {
    let tenant = world.tenant()?;
    let site = Issuer::drawn(seed, "https://t.example/site", 1);
    // Its binding lists the one kind of program the app names, which may read a line's status and never its sku.
    world.shell.kinds_listed = vec![REVIEWER.to_owned()];
    world.bind(
        &tenant,
        &site,
        "records",
        &[SIGNS_PEOPLE, (AGENT_KINDS, &format!(r#"["{REVIEWER}"]"#))],
    )?;
    let person = site.signed(&Claims::of("records", subject, world.now_ms()));
    let app = world.installed(&person, groups_bundle())?;
    world.holds_ir(groups_bundle(), groups_app().clone());
    Ok((person, app, site))
}

/// A path's one segment for this id.
pub fn in_a_path(id: &str) -> String {
    id.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => char::from(byte).to_string(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

pub fn get(path: &str, credential: &str) -> ApiRequest {
    ApiRequest {
        method: "GET".to_owned(),
        path: path.to_owned(),
        headers: vec![("Authorization".to_owned(), format!("Bearer {credential}"))],
        body: Vec::new(),
    }
}

pub fn record_path(app: &str, set: &str, id: &str) -> String {
    format!("/apps/{app}/tdata/{set}('{}')", in_a_path(id))
}

/// A move on this record, by its id alone.
pub fn moved(
    world: &mut GroupsWorld,
    app: &str,
    on: (&str, &str, &str),
    who: &str,
    body: &str,
) -> Result<ApiAnswer, Stop> {
    let (set, id, action) = on;
    let path = move_path(app, set, &in_a_path(id), action);
    let request = world.post(&path, Some(who), body);
    world.http_until_told(&request)
}

/// An order, with one line under this part and sku, each by its own move.
pub fn order_with_a_line(
    world: &mut GroupsWorld,
    app: &str,
    who: &str,
    order: &str,
    (part, sku): (&str, &str),
) -> Result<ApiAnswer, Stop> {
    let opened = moved(world, app, ("Order", order, "open_order"), who, "{}")?;
    goes(&opened, &format!("the first move of the order {order}"))?;
    let body = format!(r#"{{"part":"{part}","sku":"{sku}"}}"#);
    let added = moved(world, app, ("Order", order, "add_line"), who, &body)?;
    goes(&added, &format!("a line under {order}"))?;
    Ok(added)
}

/// What the actor named in this answer is called under the app.
pub fn its_actor(answer: &ApiAnswer) -> Result<String, Stop> {
    said(answer, "actor").ok_or_else(|| Stop::Said(format!("no actor in {}", String::from_utf8_lossy(&answer.body))))
}

/// The status a read's answer says.
pub fn status_said(answer: &ApiAnswer) -> Option<String> {
    said(answer, "status")
}

/// The moves a seed's faults get, each a request that goes through: orders, their lines, and each line packed by its id.
pub fn under_the_seeds_faults(world: &mut GroupsWorld, app: &str, who: &str, how_many: u64) -> Result<(), Stop> {
    let mut work = Vec::new();
    for at in 0..how_many {
        let order = format!("w{at}");
        let line = format!("{order}.l");
        let open = world.post(&move_path(app, "Order", &order, "open_order"), Some(who), "{}");
        let add = world.post(
            &move_path(app, "Order", &order, "add_line"),
            Some(who),
            &format!(r#"{{"part":"l","sku":"sku-{at}"}}"#),
        );
        let pack = world.post(&move_path(app, "Line", &line, "pack"), Some(who), "{}");
        for request in [&open, &add, &pack, &open, &add, &pack] {
            work.push(Work::good(request));
        }
        work.push(Work::good(&get(&record_path(app, "Line", &line), who)));
    }
    world.under_faults(work)?;
    Ok(())
}

/// The moves of the app this actor's one log holds, in order. A claim's bookkeeping is the kernel's own, and it comes when it comes.
pub fn moves_in_the_log(world: &mut GroupsWorld, actor: &str) -> Result<Vec<String>, Stop> {
    let log = world.log_of(actor)?;
    let of_the_app = log
        .iter()
        .filter(|commit| commit.action.as_str() != KERNEL_COMMIT_ACTION);
    Ok(of_the_app.map(|commit| commit.action.as_str().to_owned()).collect())
}

/// What a line's commits left of it in its order's log, read from the log, which is the truth.
pub fn line_in_the_log(world: &mut GroupsWorld, actor: &str, line: &str) -> Result<Option<Value>, Stop> {
    let log = world.log_of(actor)?;
    let wrote = log.iter().flat_map(|commit| commit.written.iter());
    let mut this = wrote.filter(|written| written.id.as_str() == line);
    let last = this
        .next_back()
        .map(|written| written.fields.get(&super::world::name("status")).cloned());
    Ok(last.flatten())
}
