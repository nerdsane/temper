//! The simulator with an actor type that is not the test actor. The rest of the simulator's tests run `TestActor` through
//! the same generic code, so what this holds is that nothing there still assumes that type: its bytes, its memory, its hook.
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use temperd_dst::exec::{ExecTuning, Op, ReplyBody, SimActor, TimerPayload};
use temperd_dst::messaging::MessagingTuning;
use temperd_dst::{Cluster, Ended, Step, replay};
use temperd_execution::Outgoing;
use temperd_execution::actor::{Actor, Ctx, Timer};

/// What the actor saw, which it leaves in the value every context on the node shares.
#[derive(Debug, Default)]
struct Seen {
    hooks: Mutex<Vec<u64>>,
    handlers: Mutex<Vec<u64>>,
    /// The time a firing saw, and its deadline.
    firings: Mutex<Vec<(u64, u64)>>,
    send_in_hook: Mutex<Vec<Result<(), String>>>,
}

fn seen(ctx: &Ctx) -> Result<&Seen, String> {
    ctx.shared()
        .downcast_ref::<Seen>()
        .ok_or_else(|| "no shared value".to_owned())
}

/// Holds no log in memory, and its messages and replies are not the test actor's.
#[derive(Debug)]
struct Stamper;

#[derive(Serialize, Deserialize)]
struct Ask(u64, Vec<Op>);

impl Actor for Stamper {
    type Given = ();
    async fn activate(_given: &(), ctx: &mut Ctx) -> Result<Self, String> {
        let send = ctx.send("elsewhere", 1, vec![]);
        let seen = seen(ctx)?;
        seen.send_in_hook.lock().unwrap().push(send);
        seen.hooks.lock().unwrap().push(ctx.now_ms());
        Ok(Self)
    }
    async fn handle(&mut self, _: &(), message: Vec<u8>, ctx: &mut Ctx) -> Result<Vec<u8>, String> {
        let (_, ops) = Self::read_program(&message)?;
        seen(ctx)?.handlers.lock().unwrap().push(ctx.now_ms());
        for op in ops {
            match op {
                Op::Send { to, id } => ctx.send_outgoing(Outgoing {
                    to,
                    id,
                    body: Self::program_body(id, &[]),
                    limit_ms: Some(250),
                    kept: Some(b"label".to_vec()),
                })?,
                Op::SetTimer {
                    name,
                    deadline_ms,
                    retries,
                    setting,
                    fail,
                    then,
                } => {
                    let payload = TimerPayload {
                        setting,
                        retries,
                        fail,
                        then,
                    };
                    let payload = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
                    ctx.set_timer(&name, deadline_ms, &payload, retries)?;
                }
                other => return Err(format!("this actor does not run {other:?}")),
            }
        }
        Ok(vec![])
    }
    async fn on_timer(&mut self, _: &(), ctx: &mut Ctx, timer: Timer) -> Result<(), String> {
        let payload: TimerPayload =
            serde_json::from_slice(&timer.payload).map_err(|e| e.to_string())?;
        seen(ctx)?
            .firings
            .lock()
            .unwrap()
            .push((ctx.now_ms(), timer.deadline_ms));
        ctx.put(
            &replay::fired_key(payload.setting),
            &timer.attempt.to_be_bytes(),
        )
    }
}

impl SimActor for Stamper {
    fn program_body(id: u64, ops: &[Op]) -> Vec<u8> {
        serde_json::to_vec(&Ask(id, ops.to_vec())).unwrap()
    }
    fn read_program(body: &[u8]) -> Result<(u64, Vec<Op>), String> {
        let Ask(id, ops) = serde_json::from_slice(body).map_err(|e| e.to_string())?;
        Ok((id, ops))
    }
    fn read_reply(reply: &[u8]) -> Result<ReplyBody, String> {
        if reply.is_empty() {
            Ok(ReplyBody {
                view: vec![],
                mismatch: false,
            })
        } else {
            Err("this actor replies with nothing".into())
        }
    }
    fn memory(&self) -> Option<&[u64]> {
        None
    }
    fn hook_wrote(&self) -> bool {
        false
    }
}

const ACTOR: &str = "stamper/1";

fn cluster(nodes: &[u64], router: bool) -> (Cluster<Stamper>, Arc<Seen>) {
    let seen = Arc::new(Seen::default());
    let mut c = Cluster::<Stamper>::with_shared(seen.clone());
    c.step(Step::UseEngine(ExecTuning::default())).unwrap();
    if router {
        c.step(Step::UseRouter(Some(MessagingTuning::default())))
            .unwrap();
    }
    for n in nodes {
        c.step(Step::Boot(*n)).unwrap();
    }
    settle(&mut c, nodes);
    (c, seen)
}

/// Run every step that can run, including the bucket's and the network's, until none is left.
fn settle(c: &mut Cluster<Stamper>, nodes: &[u64]) {
    for _ in 0..20_000 {
        let mut steps = c.io_steps();
        steps.extend(nodes.iter().flat_map(|n| c.executor_steps(*n)));
        steps.extend(c.net_steps());
        steps.extend(
            nodes
                .iter()
                .filter(|n| c.next_wakeup_ms(**n) == Some(0))
                .map(|n| Step::Timer(*n)),
        );
        let Some(step) = steps.into_iter().next() else {
            return;
        };
        c.step(step).unwrap();
    }
    panic!("the cluster did not settle");
}

fn receive(c: &mut Cluster<Stamper>, id: u64, program: Vec<Op>) {
    c.step(Step::Receive {
        node: 1,
        actor: ACTOR.into(),
        id,
        program,
        limit_ms: None,
    })
    .unwrap();
    settle(c, &[1]);
    assert_eq!(
        c.audit.call(id).and_then(|call| call.ended()),
        Some(Ended::Reply)
    );
}

#[test]
fn another_actor_type_gets_the_time_and_the_shared_value_in_each_of_its_contexts() {
    let (mut c, seen) = cluster(&[1], false);
    c.step(Step::Advance(5_000)).unwrap();
    settle(&mut c, &[1]);
    let first = c.elapsed_ms();
    receive(&mut c, 1, vec![]);
    assert_eq!(*seen.hooks.lock().unwrap(), [first], "the hook's time");
    assert_eq!(
        *seen.handlers.lock().unwrap(),
        [first],
        "the handler's time"
    );
    c.step(Step::Advance(1_000)).unwrap();
    settle(&mut c, &[1]);
    let second = c.elapsed_ms();
    assert!(second > first);
    receive(&mut c, 2, vec![]);
    assert_eq!(
        *seen.handlers.lock().unwrap(),
        [first, second],
        "each run reads the clock"
    );
}

#[test]
fn a_hook_cannot_send_and_says_so() {
    let (mut c, seen) = cluster(&[1], false);
    receive(&mut c, 1, vec![]);
    assert_eq!(
        *seen.send_in_hook.lock().unwrap(),
        [Err("this context is read-only".to_owned())]
    );
    assert!(c.outbox.is_empty());
}

#[test]
fn a_limit_and_a_kept_value_leave_with_the_message() {
    let (mut c, _) = cluster(&[1], false);
    receive(
        &mut c,
        1,
        vec![Op::Send {
            to: "stamper/2".into(),
            id: 2,
        }],
    );
    let [(from, sent)] = c.outbox.as_slice() else {
        panic!("one message left: {:?}", c.outbox);
    };
    assert_eq!(from, ACTOR);
    assert_eq!(sent.limit_ms, Some(250));
    assert_eq!(sent.kept.as_deref(), Some(&b"label"[..]));
}

/// The router keeps the value for as long as the message is out, and hands it back when the message ends.
#[test]
fn a_kept_value_comes_back_when_the_message_ends() {
    let (mut c, _) = cluster(&[1, 2], true);
    c.step(Step::Send {
        node: 1,
        actor: ACTOR.into(),
        id: 1,
        program: vec![Op::Send {
            to: "stamper/2".into(),
            id: 2,
        }],
        limit_ms: None,
        wait_ms: None,
        has_caller: true,
        retry_ms: None,
        live: false,
    })
    .unwrap();
    settle(&mut c, &[1, 2]);
    assert_eq!(c.kept_back, [(2, b"label".to_vec())]);
    assert!(
        c.sends.sent[&2].result.as_ref().is_some_and(Result::is_ok),
        "{:?}",
        c.sends.sent[&2]
    );
}

#[test]
fn a_firing_never_sees_a_time_before_its_deadline() {
    let (mut c, seen) = cluster(&[1], false);
    let deadline_ms = c.elapsed_ms() + 2_000;
    let set = Op::SetTimer {
        name: "t".into(),
        deadline_ms,
        retries: 0,
        setting: 1,
        fail: 0,
        then: vec![],
    };
    receive(&mut c, 1, vec![set]);
    assert!(seen.firings.lock().unwrap().is_empty());
    for _ in 0..3 {
        c.step(Step::Advance(1_000)).unwrap();
        c.step(Step::Timer(1)).unwrap();
        settle(&mut c, &[1]);
    }
    let firings = seen.firings.lock().unwrap();
    let [(now_ms, deadline)] = firings.as_slice() else {
        panic!("one firing: {firings:?}");
    };
    assert_eq!(*deadline, deadline_ms);
    assert!(*now_ms >= deadline_ms, "{now_ms} is before {deadline_ms}");
}

#[test]
fn another_actor_types_message_crosses_the_network_and_its_reply_comes_back() {
    let (mut c, seen) = cluster(&[1, 2], true);
    let send = |c: &mut Cluster<Stamper>, node, id| {
        c.step(Step::Send {
            node,
            actor: ACTOR.into(),
            id,
            program: vec![],
            limit_ms: None,
            wait_ms: None,
            has_caller: true,
            retry_ms: None,
            live: false,
        })
        .unwrap();
        settle(c, &[1, 2]);
    };
    // The first load decides where the actor lives, so the other node's send has to cross.
    send(&mut c, 1, 1);
    send(&mut c, 2, 2);
    assert!(
        c.sends.sent[&1].result.as_ref().is_some_and(Result::is_ok),
        "{:?}",
        c.sends.sent[&1]
    );
    assert!(
        c.sends.sent[&2].result.as_ref().is_some_and(Result::is_ok),
        "{:?}",
        c.sends.sent[&2]
    );
    assert_eq!(seen.handlers.lock().unwrap().len(), 2);
    assert!(c.coverage.contains("a sender got a reply"));
    assert!(
        c.sends.sent.values().any(|s| s.wire.is_some()),
        "a message crossed the network"
    );
}

/// The default type parameter: nothing that names `Cluster` alone had to change.
#[test]
fn a_cluster_with_no_type_named_runs_the_test_actor() {
    let c: Cluster = Cluster::new();
    let same: &Cluster<temperd_dst::exec::TestActor> = &c;
    assert!(same.trace.is_empty());
}
