//! covers = ["S-POLICY-04"]
//! route = "dst"
//!
//! A node started knowing nothing of an app learns its bundle by a deploy, from admission's store, and that bundle's
//! policy reads a role. A node decides every move of that app under what the app's control actor's log holds of its
//! grants, whichever way it came to hold the bundle. So once the app's owner gives a person the role, that person's first
//! move commits, at the node's door of an actor with no files, and so does their next move on it, while a person the
//! grant names nothing of is refused by the policy. Real use found a node that took its table from the store deciding
//! with no grants at all. It holds again after a restart, and under the seed's faults and workload.
use super::deploying::{
    Ended, FROM_THE_STORE, NODE, NoMore, PAST_ANY_LEASE_MS, Run, STORED_APP, actor_of, app, name, on_one_node,
    scripted_with,
};
use crate::Ending;
use temper_ir::encoding::value_to_ir_bytes;
use temper_ir::kinds::App;
use temper_ir::kinds::policy::{ActionRef, Decision, Grantable, ReadFields, RecordRef, RoleRef, Statement, What, Who};
use temper_ir::kinds::principal::{CallerKind, Principal};
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::values::OpaqueId;
use temper_kernel::commit::{MoveReply, MoveRequest, RefusedFor};
use temper_kernel::control::{ControlReply, ControlRequest, GrantAsked};
use temper_kernel::scope::{AppScope, ScopeHandle};
use temper_sim::{BundleStore, Failure, Options, Step};

const OPENER: &str = "opener";
const OWNER: &str = "owner-1";
const ZOE: &str = "zoe";
const CARL: &str = "carl";
const STEPS_UNDER_FAULTS: usize = 800;
/// How many times a move is asked again while the node has not yet heard what the app's log holds of its grants.
const TRIES: usize = 10;

fn id(text: &str) -> OpaqueId {
    OpaqueId::new(text.to_owned())
}

fn person(called: &str) -> Principal {
    Principal::verified(CallerKind::Person, id(called), Some(id(called)))
}

/// What the store holds of `FROM_THE_STORE`: an order's moves, which only an opener makes, and a read any person makes.
fn stored_app() -> App {
    let mut stored = app(FROM_THE_STORE, vec![]);
    let actions = stored.actions.iter().map(|one| ActionRef(one.name.clone())).collect();
    stored.policy.roles = vec![name(OPENER)];
    stored.policy.statements = vec![
        Statement {
            decision: Decision::Permit,
            who: Who::Role(RoleRef(name(OPENER))),
            what: What::Moves {
                record: RecordRef(name("Order")),
                actions,
            },
            condition: None,
        },
        Statement {
            decision: Decision::Permit,
            who: Who::Caller(CallerKind::Person),
            what: What::Reads {
                record: RecordRef(name("Order")),
                fields: ReadFields::All,
            },
            condition: None,
        },
    ];
    stored
}

/// How a node's program reads admission's store, which this run keeps in its text alone.
fn read_the_store(_at: &str, _app: &ScopeHandle<AppScope>, bundle: &str) -> Option<Vec<u8>> {
    let depth = || DepthLeft::of(RECURSION);
    (bundle == FROM_THE_STORE)
        .then(|| value_to_ir_bytes(&stored_app(), depth(), depth()).ok())
        .flatten()
        .map(|bytes| bytes.as_slice().to_vec())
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

/// This person's move on this order, by a node's door, which lists an unloaded actor's files before anything claims it.
fn a_move(run: &mut Run<NoMore>, who: &Principal, action: &str, order: &str) -> Result<Option<MoveReply>, Failure> {
    let actor = actor_of(STORED_APP, order);
    let request = MoveRequest {
        action: name(action),
        record: id(order),
        input: vec![],
        principal: who.clone(),
        key: run.key(),
        trace_context: vec![],
        platform_positions: vec![],
    };
    let body = request
        .to_bytes()
        .or_else(|why| run.fail(format!("a move has no form: {why:?}")))?;
    let since = run.checks.tally.ended.len();
    run.sim.call(NODE, &actor, &body, &mut run.checks)?;
    run.settle()?;
    for _ in 0..30 {
        let mut ended = run.checks.tally.ended.iter().skip(since);
        match ended.find(|one: &&Ended| one.actor == actor && one.body == body) {
            Some(Ended { reply: Ok(reply), .. }) => return Ok(MoveReply::from_bytes(reply).ok()),
            Some(Ended { reply: Err(_), .. }) => return Ok(None),
            None => run.pass(1_000)?,
        }
    }
    Ok(None)
}

/// What this move ends as, asked again while the node can't yet decide it, which is no refusal: a caller asks again.
fn decided(run: &mut Run<NoMore>, who: &Principal, action: &str, order: &str) -> Result<MoveReply, Failure> {
    for _ in 0..TRIES {
        if let Some(reply) = a_move(run, who, action, order)? {
            return Ok(reply);
        }
        run.pass(PAST_ANY_LEASE_MS)?;
    }
    run.fail(format!(
        "{} moving {action} on {order} was never decided in {TRIES} tries",
        who.id().as_str()
    ))
}

fn applies(run: &mut Run<NoMore>, action: &str, order: &str) -> Result<(), Failure> {
    match decided(run, &person(ZOE), action, order)? {
        MoveReply::Applied { .. } => Ok(()),
        other => run.fail(format!(
            "Zoe holds the opener role, and her {action} on {order} was told {other:?}"
        )),
    }
}

fn refused_by_policy(run: &mut Run<NoMore>, who: &str, order: &str) -> Result<(), Failure> {
    match decided(run, &person(who), "Open", order)? {
        MoveReply::Refused {
            reason: RefusedFor::PolicyRefused,
        } => Ok(()),
        other => run.fail(format!("{who} holds no role, and opening {order} was told {other:?}")),
    }
}

fn the_owner_gives_the_role(run: &mut Run<NoMore>) -> Result<(), Failure> {
    let first = ControlRequest::first_owner(0, id(OWNER)).or_else(|why| run.fail(format!("{why:?}")))?;
    if !matches!(run.control(STORED_APP, &first)?, ControlReply::Committed { .. }) {
        return run.fail("the app's first owner was not recorded");
    }
    let give = ControlRequest::Give {
        grant: GrantAsked::of(id(ZOE), Grantable::Role(RoleRef(name(OPENER)))),
        principal: person(OWNER),
        key: "give-zoe-the-opener-role".to_owned(),
    };
    match run.control(STORED_APP, &give)? {
        ControlReply::Committed { .. } => Ok(()),
        other => run.fail(format!(
            "the owner gave Zoe the role, and the control actor said {other:?}"
        )),
    }
}

fn script(run: &mut Run<NoMore>) -> Result<(), Failure> {
    run.deployed(STORED_APP, FROM_THE_STORE, "")?;
    run.pointer_names(STORED_APP, FROM_THE_STORE)?;
    refused_by_policy(run, ZOE, "before-the-grant")?;
    the_owner_gives_the_role(run)?;
    applies(run, "Open", "opened")?;
    applies(run, "Touch", "opened")?;
    refused_by_policy(run, CARL, "not-carls")?;

    run.sim.apply(Step::Crash(NODE), &mut run.checks)?;
    run.pass(PAST_ANY_LEASE_MS)?;
    run.sim.apply(Step::Boot(NODE), &mut run.checks)?;
    run.settle()?;
    applies(run, "Touch", "opened")?;
    applies(run, "Open", "after-a-restart")?;

    run.sim.run(&mut run.checks)?;
    applies(run, "Open", "after-the-faults")?;
    refused_by_policy(run, CARL, "still-not-carls")
}

pub fn run(seed: u64) -> Ending {
    scripted_with(seed, the_options(), NoMore, script)
}
