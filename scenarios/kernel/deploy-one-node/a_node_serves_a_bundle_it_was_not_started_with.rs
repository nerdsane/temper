//! covers = ["S-VERIFY-02", "S-EVOLVE-03"]
//! route = "dst"
//!
//! A node learns an app it was started knowing nothing of: its program says only where admission's store is. A deploy of
//! a bundle that store holds commits, and its answer comes once this node has it, with no restart. Its actors run under
//! that bundle's table, and the door says what that bundle says of an actor with no files, so a move only it declares
//! gets past the door and claims. A bundle the store does not hold, or holds as bytes that read as no bundle, is refused
//! as not compiled here and moves nothing. After a restart the node reads the pointer again and serves the same, and the
//! same goes on under the seed's faults and workload.
use super::deploying::{
    Ended, FROM_THE_STORE, NODE, PAST_ANY_LEASE_MS, Rule, Run, STORED_APP, actor_of, app, move_body, name, on_one_node,
    order_named, scripted_with,
};
use crate::Ending;
use temper_ir::encoding::value_to_ir_bytes;
use temper_ir::kinds::App;
use temper_ir::kinds::action::Action;
use temper_ir::kinds::policy::{ActionRef, Decision, RecordRef, Statement, What, Who};
use temper_ir::kinds::principal::CallerKind;
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_kernel::commit::MoveReply;
use temper_kernel::control::{ControlRefusal, ControlReply};
use temper_kernel::scope::{AppScope, ScopeHandle};
use temper_sim::{BundleStore, Failure, Options, Request, Schedule, Step};

/// A hash whose stored bytes read as no bundle.
const MALFORMED: &str = "7a6f5e4d3c2b1a09f8e7d6c5b4a392817a6f5e4d3c2b1a09f8e7d6c5b4a39281";
/// A hash the store holds nothing of.
const NOT_THERE: &str = "8b7a6f5e4d3c2b1a09f8e7d6c5b4a3928b7a6f5e4d3c2b1a09f8e7d6c5b4a392";
const STEPS_UNDER_FAULTS: usize = 800;

/// What the store holds of `FROM_THE_STORE`: an order's moves, and one only it declares.
fn stored_app() -> App {
    let mut stored = app(FROM_THE_STORE, vec![]);
    let open = stored
        .actions
        .iter()
        .find(|one| one.name == name("Open"))
        .cloned()
        .expect("this app opens an order");
    stored.actions.push(Action {
        name: name("Begin"),
        ..open
    });
    stored.policy.statements.push(Statement {
        decision: Decision::Permit,
        who: Who::Caller(CallerKind::Person),
        what: What::Moves {
            record: RecordRef(name("Order")),
            actions: [ActionRef(name("Begin"))].into_iter().collect(),
        },
        condition: None,
    });
    stored
}

/// How a node's program reads admission's store, which this run keeps in its text alone.
fn read_the_store(_at: &str, _app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Vec<u8>> {
    let depth = || DepthLeft::of(RECURSION);
    match bundle {
        FROM_THE_STORE => value_to_ir_bytes(&stored_app(), depth(), depth())
            .ok()
            .map(|bytes| bytes.as_slice().to_vec()),
        MALFORMED => Some(b"no bundle".to_vec()),
        _ => None,
    }
}

fn the_options() -> Options {
    Options {
        store: Some(BundleStore {
            at: "where admission writes".to_owned(),
            read: read_the_store,
        }),
        ..on_one_node(STEPS_UNDER_FAULTS)
    }
}

/// The seed's moves on this app's orders.
#[derive(Debug, Default)]
struct Moves {
    working: bool,
    keys: u64,
}

impl Rule for Moves {
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        if !self.working {
            return None;
        }
        self.keys += 1;
        let actor = actor_of(STORED_APP, &order_named(["o0", "o1"][rng.choose(2)]));
        let action = ["Open", "Touch", "Begin"][rng.choose(3)];
        let key = format!("work-{}", self.keys);
        Some(Request {
            body: move_body(action, &actor, &key),
            actor,
        })
    }
}

/// A deploy of this hash is refused as not compiled here, and the pointer stays.
fn not_compiled(run: &mut Run<Moves>, bundle: &str) -> Result<(), Failure> {
    let proposal = run.admitted(STORED_APP, bundle, "")?;
    let request = run.deploy_request(proposal);
    match run.control(STORED_APP, &request)? {
        ControlReply::Refused {
            reason: ControlRefusal::NotCompiled,
        } => {}
        other => {
            return run.fail(format!(
                "a deploy of {bundle} must be refused as not compiled, and answered {other:?}"
            ));
        }
    }
    let pointer = run.pointer(STORED_APP)?;
    if pointer != (String::new(), 0) {
        return run.fail(format!("a refused deploy of {bundle} left the pointer at {pointer:?}"));
    }
    Ok(())
}

/// How many times a caller asks again when a door's listing found no connection.
const DOOR_ASKS: usize = 16;
/// What a caller is told when a door's listing found no connection, which says nothing of what is there, so it may ask
/// again (R-7).
const NO_CONNECTION: &str = "NeverRan(NoConnection)";

/// Through the door, as a caller with no idea what is held: a move only the deployed bundle declares, of an actor with
/// no files, gets past the door and commits under that bundle. The door's first listing is lost on its way to the bucket,
/// as a fault of the network can lose one, and the caller asks again.
fn at_the_door(run: &mut Run<Moves>) -> Result<(), Failure> {
    let begun = actor_of(STORED_APP, &order_named("begun-at-the-door"));
    let body = move_body("Begin", &begun, "begun-once");
    run.sim.fail_listings(true);
    for _ in 0..DOOR_ASKS {
        let since = run.checks.tally.ended.len();
        run.sim.call(NODE, &begun, &body, &mut run.checks)?;
        run.sim.fail_listings(false);
        run.settle()?;
        let mut waited = 0;
        let said = loop {
            let ended: Vec<&Ended> = run.checks.tally.ended.iter().skip(since).collect();
            let heard = ended.iter().find(|one| one.actor == begun).map(|one| one.reply.clone());
            match heard {
                Some(Ok(reply)) => {
                    return match MoveReply::from_bytes(&reply) {
                        Ok(MoveReply::Applied { .. }) => Ok(()),
                        other => run.fail(format!(
                            "a move only {FROM_THE_STORE} declares was answered {other:?} at the door of an actor with no files"
                        )),
                    };
                }
                Some(Err(said)) => break said,
                None if waited < 30 => {
                    waited += 1;
                    run.pass(1_000)?;
                }
                None => return run.fail("a move at the door was never answered"),
            }
        };
        if said != NO_CONNECTION {
            return run.fail(format!("a move at the door was told {said}"));
        }
    }
    run.fail(format!(
        "a move at the door was asked {DOOR_ASKS} times and no listing ended"
    ))
}

fn script(run: &mut Run<Moves>) -> Result<(), Failure> {
    let order = actor_of(STORED_APP, &order_named("o0"));
    let pointer = run.pointer(STORED_APP)?;
    if pointer != (String::new(), 0) {
        return run.fail(format!(
            "a node started with nothing of this app has a pointer at {pointer:?}"
        ));
    }
    not_compiled(run, NOT_THERE)?;
    not_compiled(run, MALFORMED)?;

    // No restart comes between this and its first move.
    run.deployed(STORED_APP, FROM_THE_STORE, "")?;
    run.pointer_names(STORED_APP, FROM_THE_STORE)?;
    let opened = run.commits("Open", &order)?;
    if opened.bundle != FROM_THE_STORE {
        return run.fail(format!("a first move after a deploy ran under {}", opened.bundle));
    }
    run.runs_under(&order, FROM_THE_STORE)?;
    at_the_door(run)?;

    run.sim.apply(Step::Crash(NODE), &mut run.checks)?;
    run.pass(PAST_ANY_LEASE_MS)?;
    run.sim.apply(Step::Boot(NODE), &mut run.checks)?;
    run.settle()?;
    run.pointer_names(STORED_APP, FROM_THE_STORE)?;
    run.runs_under(&order, FROM_THE_STORE)?;

    run.checks.rule.working = true;
    run.sim.run(&mut run.checks)?;
    Ok(())
}

pub fn run(seed: u64) -> Ending {
    scripted_with(seed, the_options(), Moves::default(), script)
}
