//! `checks/49-moves-by-type-and-name`, second part (S-IR-05, decision 191 (o)): each URL's move is the move of the type
//! its set names, and no other type's move of that name.
//!
//! The fixture's app runs on the kernel machine under the Cedar authorizer, one machine per actor, the way a node runs
//! one actor per entity group. Each request's path goes through temper-api's own `route_of`, which says its set, its
//! record and its action, and reaches its actor as the claim task sends a move there: the set its path names around
//! the move. What each move did is read from the commit it left: which type's action it ran and which records it wrote.
//! A `close` on a Line in an Order's group closes that Line and leaves its Order open; the Order's own `close` then
//! closes the Order and leaves the Line as it was; an Order and a Shelf under one id each take their own `open` and
//! `close`; and a set that declares no move of a name runs none of another type's. The script builds this against the
//! workspace's crates once the first part has passed.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use temper_api::{Route, route_of};
use temper_check::loader::{BundleFile, load};
use temper_check::loader_checks::Ceilings;
use temper_ir::kinds::App;
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{Milliseconds, POLICY_WORK};
use temper_ir::values::{Name, OpaqueId, Value};
use temper_kernel::caller::CauseStanding;
use temper_kernel::claims::actor_name_of;
use temper_kernel::commit::{AskedOfASet, CommitRecord, MoveMachine, MoveReply, MoveRequest, RefusedFor, Serving};
use temper_kernel::log::{LOG_PREFIX, log_key};
use temper_kernel::policy::Authority;
use temper_kernel::{ActorMachine, MachineError, Row, Txn};
use temper_policy::CedarAuthorizer;
use temper_step::TransitionTable;

const CEILINGS: Ceilings = Ceilings {
    destination_deadline: Milliseconds(30_000),
};
const APP: &str = "1";

fn name(text: &str) -> Name {
    Name::parse(text).expect("a fixed name is a name")
}

/// One actor's rows, and the clock's one reading: all of the seam a machine needs for this, and no behaviour.
#[derive(Default)]
struct Rows(BTreeMap<Vec<u8>, Vec<u8>>);

impl Txn for Rows {
    fn in_files(&self) -> Result<temper_kernel::InFiles, temper_kernel::MachineError> {
        Ok(temper_kernel::InFiles::AT_ONCE)
    }

    fn now(&self) -> u64 {
        1_000
    }
    fn epoch(&self) -> u64 {
        1
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        Ok(self.0.get(key).cloned())
    }
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.0.insert(key.to_vec(), value.to_vec());
        Ok(())
    }
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.0.remove(key);
        Ok(())
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        let under = self.0.iter().filter(|(key, _)| key.starts_with(prefix) && key.as_slice() >= start);
        Ok(under.take(most).map(|(key, value)| (key.clone(), value.clone())).collect())
    }
    fn send(&mut self, _to: &str, _id: u64, _body: Vec<u8>) -> Result<(), MachineError> {
        Ok(())
    }
    fn set_timer(&mut self, _: &str, _: u64, _: &[u8], _: u32) -> Result<(), MachineError> {
        Ok(())
    }
    fn cancel_timer(&mut self, _: &str) -> Result<(), MachineError> {
        Ok(())
    }
}

/// An actor: its one kernel machine under the one authorizer, and its rows.
struct Actor {
    machine: MoveMachine,
    rows: Rows,
}

/// Every actor this check's requests reach, by its actor name, each made the first time a request reaches it.
struct Cluster {
    app: App,
    actors: BTreeMap<String, Actor>,
    keys: u64,
}

/// What one move did, read from the commit it left.
#[derive(Debug)]
struct Did {
    reply: MoveReply,
    action: Option<Name>,
    /// Each record its commit wrote: its type, its id and its status.
    wrote: Vec<(String, String, String)>,
}

impl Cluster {
    fn new(app: App) -> Self {
        Self {
            app,
            actors: BTreeMap::new(),
            keys: 0,
        }
    }

    fn actor(&mut self, name: &str) -> &mut Actor {
        let app = &self.app;
        self.actors.entry(name.to_string()).or_insert_with(|| {
            let serving = Serving {
                bundle: "three-types".to_string(),
                control_position: 1,
            };
            let authorizer = CedarAuthorizer::new(app, POLICY_WORK.value());
            Actor {
                machine: MoveMachine::new(TransitionTable::new(app.clone()), serving)
                    .under_policy(Box::new(authorizer), Authority::default()),
                rows: Rows::default(),
            }
        })
    }

    /// POST this path with these keys, as ann, through the route the API reads it by, to the actor its record is in.
    fn post(&mut self, path: &str, keys: &[(&str, &str)]) -> Result<Did, String> {
        let whole = format!("/apps/{APP}/tdata/{path}");
        let Some(Route::Move {
            set, record, action, ..
        }) = route_of("POST", &whole)
        else {
            return Err(format!("{whole} is no move's route"));
        };
        self.keys += 1;
        let input = keys
            .iter()
            .map(|(key, text)| ((*key).to_string(), Value::Text((*text).into())))
            .collect();
        let id = OpaqueId::new(record);
        let move_request = MoveRequest {
            set: set.clone(),
            action,
            record: id.clone(),
            input,
            principal: Principal::verified(CallerKind::Person, OpaqueId::new("ann".to_string()), None),
            key: format!("moves-by-type-{}", self.keys),
            trace_context: Vec::new(),
            platform_positions: Vec::new(),
            stored_bytes: None,
            only_roles: None,
            standing: CauseStanding::MayChangeApps,
            asked: None,
        };
        let asked = move_request.to_bytes().map_err(|why| format!("{whole}: {why:?}"))?;
        let body = AskedOfASet { set: set.clone(), asked }
            .to_bytes()
            .map_err(|why| format!("{whole}: {why:?}"))?;
        let actor = actor_name_of(&self.app, &set, &id);
        let at = self.actor(&actor);
        let before = at.rows.0.keys().filter(|key| key.starts_with(LOG_PREFIX)).count();
        let reply = at
            .machine
            .handle(&body, &mut at.rows)
            .map_err(|why| format!("{whole}: the machine failed: {why:?}"))?;
        let reply = MoveReply::from_bytes(&reply).map_err(|why| format!("{whole}: {why:?}"))?;
        let mut did = Did {
            reply,
            action: None,
            wrote: Vec::new(),
        };
        if let MoveReply::Applied { position } = did.reply {
            let row = at
                .rows
                .get(&log_key(position))
                .map_err(|why| format!("{whole}: {why:?}"))?
                .ok_or_else(|| format!("{whole} applied at {position}, and no row is there"))?;
            let commit = CommitRecord::from_row(&row).map_err(|why| format!("{whole}: {why:?}"))?;
            did.action = Some(commit.action.clone());
            for written in &commit.written {
                let status = match written.fields.get(&name("status")) {
                    Some(Value::Sum { variant, .. }) => variant.as_str().to_string(),
                    other => format!("{other:?}"),
                };
                did.wrote.push((written.record.as_str().to_string(), written.id.as_str().to_string(), status));
            }
        } else if at.rows.0.keys().filter(|key| key.starts_with(LOG_PREFIX)).count() != before {
            return Err(format!("{whole} was refused and its actor's log grew"));
        }
        Ok(did)
    }
}

fn loaded(text: &str) -> Result<App, String> {
    let written = text.to_string();
    let files = [BundleFile {
        path: "three_types.qnt".to_string(),
        text: written,
    }];
    load(&files, &CEILINGS)
        .map(|admitted| admitted.ir)
        .map_err(|refusal| format!("{refusal:?}"))
}

/// The move applied, ran this action and wrote exactly these records, each as its type, its id and its status.
fn wrote(did: &Result<Did, String>, what: &str, action: &str, records: &[(&str, &str, &str)], broken: &mut Vec<String>) {
    let did = match did {
        Ok(did) => did,
        Err(why) => return broken.push(format!("{what}: {why}")),
    };
    if !matches!(did.reply, MoveReply::Applied { .. }) {
        return broken.push(format!("{what} did not apply: {:?}", did.reply));
    }
    if did.action.as_ref().map(Name::as_str) != Some(action) {
        broken.push(format!("{what} committed {:?}, not {action}", did.action));
    }
    let mut want: Vec<(String, String, String)> = records
        .iter()
        .map(|(record, id, status)| ((*record).to_string(), (*id).to_string(), (*status).to_string()))
        .collect();
    let mut got = did.wrote.clone();
    want.sort();
    got.sort();
    if got != want {
        broken.push(format!("{what} wrote {got:?}, not {want:?}"));
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let Some(dir) = args.get(1) else {
        eprintln!("moves-by-type: needs the fixture's directory");
        return ExitCode::from(2);
    };
    let Ok(spec) = fs::read_to_string(Path::new(dir).join("three_types.qnt")) else {
        eprintln!("moves-by-type: the fixture is not there");
        return ExitCode::from(2);
    };
    let app = match loaded(&spec) {
        Ok(app) => app,
        Err(why) => {
            println!("moves-by-type: the fixture does not load: {why}");
            return ExitCode::FAILURE;
        }
    };
    let mut cluster = Cluster::new(app);
    let mut broken = Vec::new();

    let opened = cluster.post("Order('o1')/App.open", &[("note", "an order")]);
    wrote(&opened, "Order o1's open", "open", &[("Order", "o1", "Open")], &mut broken);
    let shelved = cluster.post("Shelf('o1')/App.open", &[("note", "a shelf")]);
    wrote(&shelved, "Shelf o1's open, under the Order's id", "open", &[("Shelf", "o1", "Up")], &mut broken);
    let added = cluster.post("Order('o1')/App.add_line", &[("part", "a")]);
    let line = match &added {
        Ok(did) => did
            .wrote
            .iter()
            .find(|(record, ..)| record == "Line")
            .map(|(_, id, _)| id.clone()),
        Err(_) => None,
    };
    let Some(line) = line else {
        println!("moves-by-type: Order o1's add_line made no Line: {added:?}");
        return ExitCode::FAILURE;
    };
    wrote(
        &added,
        "Order o1's add_line",
        "add_line",
        &[("Order", "o1", "Open"), ("Line", &line, "Live")],
        &mut broken,
    );

    // In one entity group: the Line's close is the Line's, and the Order's is the Order's.
    let line_closed = cluster.post(&format!("Line('{line}')/App.close"), &[]);
    wrote(&line_closed, "the Line's close", "close", &[("Line", &line, "Done")], &mut broken);
    let order_closed = cluster.post("Order('o1')/App.close", &[]);
    wrote(&order_closed, "the Order's close", "close", &[("Order", "o1", "Closed")], &mut broken);
    // In another group, under the same id: the Shelf's close is the Shelf's.
    let shelf_closed = cluster.post("Shelf('o1')/App.close", &[]);
    wrote(&shelf_closed, "the Shelf's close", "close", &[("Shelf", "o1", "Down")], &mut broken);

    // A Line declares no open and no add_line, so its set runs none, whichever type declares one: it is no move of the
    // Line's, refused as undeclared before the policy is asked.
    for (path, keys) in [
        (format!("Line('{line}')/App.open"), vec![("note", "not a line's")]),
        (format!("Line('{line}')/App.add_line"), vec![("part", "b")]),
    ] {
        match cluster.post(&path, &keys) {
            Ok(Did {
                reply:
                    MoveReply::Refused {
                        reason: RefusedFor::UndeclaredAction,
                    },
                ..
            }) => {}
            other => broken.push(format!("{path}, which the Line's set does not declare, came to {other:?}")),
        }
    }

    if broken.is_empty() {
        println!("moves-by-type: routes ok");
        return ExitCode::SUCCESS;
    }
    for line in &broken {
        println!("moves-by-type: {line}");
    }
    ExitCode::FAILURE
}
