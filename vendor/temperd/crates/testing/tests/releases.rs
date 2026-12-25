//! The failures that need two releases, on `TestCluster`, each over several seeds. Release 0 is old. Release 1 adds a message, a
//! timer payload and an actor type, and a field in saved state, which the two-release rule in `docs/rolling-deploys.md` forbids
//! and one test here breaks on purpose.
use prost::Message as _;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use temperd::{Actor, Builder, CallError, Ctx, Handler, NeverRan, Result, Timer, actor};
use temperd_dst::exec::ExecTuning;
use temperd_dst::messaging::MessagingTuning;
use temperd_dst::{Cluster, Step};
use temperd_execution::RefuseReason;
use temperd_ownership::{Owner, owner_key};
use temperd_testing::{Pending, Sim, TestCluster, TestClusterBuilder, Waits};
use temperd_timers::core::ScannerRecord;

const NEW: u64 = 1;
const OLD: u64 = 0;
const SEEDS: u64 = 8;
/// What `Dispatch` waits before a timer whose payload it cannot name comes due again.
const POSTPONED: Duration = Duration::from_secs(60);

use deploy::*;

/// What both releases are made of.
mod deploy {
    use super::*;

    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Deposit {
        #[prost(int64, tag = "1")]
        pub amount: i64,
    }
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Balance {
        #[prost(int64, tag = "1")]
        pub amount: i64,
    }
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Read {}
    /// A message only the new release has.
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Close {}
    /// A message for the actor type only the new release has.
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Note {
        /// Sets a timer for this long from now, if not zero.
        #[prost(uint64, tag = "1")]
        pub sweep_after_ms: u64,
    }
    /// Sets a timer on an account: one both releases know, or one only the new release knows.
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct SetTimer {
        #[prost(uint64, tag = "1")]
        pub after_ms: u64,
        #[prost(bool, tag = "2")]
        pub new_payload: bool,
    }
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Tick {}
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct NewTick {}
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Sweep {}
    /// Holds its node's only room until the schedule stops holding its wakes.
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Stay {}
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Empty {}
    macro_rules! named {
    ($($t:ident)*) => {$(impl prost::Name for $t {
        const NAME: &'static str = stringify!($t);
        const PACKAGE: &'static str = "deploy";
    })*};
}
    named!(Deposit Read Close Note SetTimer Tick NewTick Sweep Stay);
    impl temperd::Message for Deposit {
        type Reply = Balance;
    }
    impl temperd::Message for Read {
        type Reply = Balance;
    }
    impl temperd::Message for Close {
        type Reply = Empty;
    }
    impl temperd::Message for Note {
        type Reply = Empty;
    }
    impl temperd::Message for SetTimer {
        type Reply = Empty;
    }
    impl temperd::Message for Stay {
        type Reply = Empty;
    }
    impl temperd::Payload for Tick {}
    impl temperd::Payload for NewTick {}
    impl temperd::Payload for Sweep {}

    /// What handlers started, on either release. A refusal has to leave nothing here.
    #[derive(Debug, Default)]
    pub struct Seen(Mutex<Vec<&'static str>>);
    impl Seen {
        pub fn note(&self, what: &'static str) {
            self.0.lock().unwrap().push(what);
        }
        pub fn count(&self, what: &str) -> usize {
            self.0
                .lock()
                .unwrap()
                .iter()
                .filter(|w| **w == what)
                .count()
        }
    }

    /// The old release's saved state.
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct OldState {
        #[prost(int64, tag = "1")]
        pub balance: i64,
    }
    /// The new release's, with a field the old one cannot keep.
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct NewState {
        #[prost(int64, tag = "1")]
        pub balance: i64,
        #[prost(int64, tag = "2")]
        pub overdraft: i64,
    }

    async fn wait_here() {
        let mut first = true;
        std::future::poll_fn(move |_| {
            if std::mem::take(&mut first) {
                std::task::Poll::Pending
            } else {
                std::task::Poll::Ready(())
            }
        })
        .await;
    }

    /// The old release.
    #[actor(name = "account", state_version = 1, handles(Deposit, Read, SetTimer, Stay, Timer<Tick>))]
    #[derive(Debug)]
    pub struct OldAccount {
        state: OldState,
    }
    impl Actor for OldAccount {
        async fn activate(ctx: &mut Ctx<Self>) -> Result<Self> {
            Ok(Self {
                state: ctx.kv().get("state")?.unwrap_or_default(),
            })
        }
    }
    impl Handler<Deposit> for OldAccount {
        async fn handle(&mut self, msg: Deposit, ctx: &mut Ctx<Self>) -> Result<Balance> {
            ctx.dep::<Arc<Seen>>()?.note("old deposit");
            self.state.balance += msg.amount;
            ctx.kv().put("state", &self.state)?;
            Ok(Balance {
                amount: self.state.balance,
            })
        }
    }
    impl Handler<Read> for OldAccount {
        async fn handle(&mut self, _: Read, _: &mut Ctx<Self>) -> Result<Balance> {
            Ok(Balance {
                amount: self.state.balance,
            })
        }
    }
    impl Handler<SetTimer> for OldAccount {
        async fn handle(&mut self, msg: SetTimer, ctx: &mut Ctx<Self>) -> Result<Empty> {
            ctx.set_timer(
                "tick",
                ctx.now() + Duration::from_millis(msg.after_ms),
                Tick {},
                3,
            )?;
            Ok(Empty {})
        }
    }
    impl Handler<Stay> for OldAccount {
        async fn handle(&mut self, _: Stay, _: &mut Ctx<Self>) -> Result<Empty> {
            wait_here().await;
            Ok(Empty {})
        }
    }
    impl Handler<Timer<Tick>> for OldAccount {
        async fn handle(&mut self, _: Timer<Tick>, ctx: &mut Ctx<Self>) -> Result<()> {
            ctx.dep::<Arc<Seen>>()?.note("old tick");
            Ok(())
        }
    }

    /// The new release, whose account knows more.
    #[actor(name = "account", state_version = 1, handles(Deposit, Read, Close, SetTimer, Stay, Timer<Tick>, Timer<NewTick>))]
    #[derive(Debug)]
    pub struct NewAccount {
        state: NewState,
    }
    impl Actor for NewAccount {
        async fn activate(ctx: &mut Ctx<Self>) -> Result<Self> {
            Ok(Self {
                state: ctx.kv().get("state")?.unwrap_or_default(),
            })
        }
    }
    impl Handler<Deposit> for NewAccount {
        async fn handle(&mut self, msg: Deposit, ctx: &mut Ctx<Self>) -> Result<Balance> {
            ctx.dep::<Arc<Seen>>()?.note("new deposit");
            self.state.balance += msg.amount;
            self.state.overdraft = 500;
            ctx.kv().put("state", &self.state)?;
            Ok(Balance {
                amount: self.state.balance,
            })
        }
    }
    impl Handler<Read> for NewAccount {
        async fn handle(&mut self, _: Read, _: &mut Ctx<Self>) -> Result<Balance> {
            Ok(Balance {
                amount: self.state.balance,
            })
        }
    }
    impl Handler<Close> for NewAccount {
        async fn handle(&mut self, _: Close, ctx: &mut Ctx<Self>) -> Result<Empty> {
            ctx.dep::<Arc<Seen>>()?.note("close");
            Ok(Empty {})
        }
    }
    impl Handler<SetTimer> for NewAccount {
        async fn handle(&mut self, msg: SetTimer, ctx: &mut Ctx<Self>) -> Result<Empty> {
            let at = ctx.now() + Duration::from_millis(msg.after_ms);
            if msg.new_payload {
                ctx.set_timer("tick", at, NewTick {}, 3)?;
            } else {
                ctx.set_timer("tick", at, Tick {}, 3)?;
            }
            Ok(Empty {})
        }
    }
    impl Handler<Stay> for NewAccount {
        async fn handle(&mut self, _: Stay, _: &mut Ctx<Self>) -> Result<Empty> {
            wait_here().await;
            Ok(Empty {})
        }
    }
    impl Handler<Timer<Tick>> for NewAccount {
        async fn handle(&mut self, _: Timer<Tick>, ctx: &mut Ctx<Self>) -> Result<()> {
            ctx.dep::<Arc<Seen>>()?.note("new tick");
            Ok(())
        }
    }
    impl Handler<Timer<NewTick>> for NewAccount {
        async fn handle(&mut self, _: Timer<NewTick>, ctx: &mut Ctx<Self>) -> Result<()> {
            ctx.dep::<Arc<Seen>>()?.note("new payload");
            Ok(())
        }
    }

    /// The actor type only the new release has.
    #[actor(name = "ledger", state_version = 1, handles(Note, Timer<Sweep>))]
    #[derive(Debug)]
    pub struct Ledger;
    impl Actor for Ledger {
        async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
            Ok(Self)
        }
    }
    impl Handler<Note> for Ledger {
        async fn handle(&mut self, msg: Note, ctx: &mut Ctx<Self>) -> Result<Empty> {
            ctx.dep::<Arc<Seen>>()?.note("note");
            if msg.sweep_after_ms > 0 {
                let at = ctx.now() + Duration::from_millis(msg.sweep_after_ms);
                ctx.set_timer("sweep", at, Sweep {}, 3)?;
            }
            Ok(Empty {})
        }
    }
    impl Handler<Timer<Sweep>> for Ledger {
        async fn handle(&mut self, _: Timer<Sweep>, ctx: &mut Ctx<Self>) -> Result<()> {
            ctx.dep::<Arc<Seen>>()?.note("sweep");
            Ok(())
        }
    }
}

fn build(seed: u64, old_nodes: u64) -> (TestClusterBuilder, Arc<Seen>) {
    let seen = Arc::new(Seen::default());
    let new = Builder::default()
        .register::<NewAccount>()
        .register::<Ledger>()
        .provide(seen.clone());
    let build = TestCluster::builder()
        .nodes(old_nodes)
        .seed(seed)
        .register::<OldAccount>()
        .provide(seen.clone())
        .release(NEW, new);
    (build, seen)
}
/// Nodes 1 to `old_nodes` on the old release, and the next `new_nodes` on the new one.
fn cluster(seed: u64, old_nodes: u64, new_nodes: u64) -> (TestCluster, Arc<Seen>) {
    let (build, seen) = build(seed, old_nodes);
    let mut c = build.start().unwrap();
    boot_new(&mut c, old_nodes + 1..=old_nodes + new_nodes);
    (c, seen)
}
fn boot_new(c: &mut TestCluster, nodes: impl IntoIterator<Item = u64>) {
    for node in nodes {
        c.use_release(node, NEW);
        c.boot(node);
    }
    c.settle();
}
fn holder(c: &TestCluster, address: &str) -> Option<u64> {
    c.sim()
        .peek::<Owner>(&owner_key(address))
        .and_then(|owner| owner.holder)
        .map(|process| process.node)
}
fn refusals<M: temperd::Message>(c: &TestCluster, call: &Pending<M>) -> Vec<RefuseReason> {
    c.sim()
        .sends
        .sent
        .get(&call.id())
        .map(|sent| sent.heard.clone())
        .unwrap_or_default()
}
fn reached(c: &TestCluster, path: &str) -> bool {
    c.sim().coverage.contains(path)
}
fn refused(reason: RefuseReason) -> CallError {
    CallError::NeverRan(NeverRan::Refused(reason))
}
/// A send from a node that may not have the type, which `System` stops at the call.
fn send_anyway<A, M>(
    c: &mut TestCluster,
    node: u64,
    to: &temperd::ActorRef<A>,
    message: &M,
    waits: Waits,
) -> Pending<M>
where
    A: temperd::Registered,
    M: temperd::Message + temperd::Delivery + temperd::AcceptedBy<A>,
{
    let (step, call) = c.unchecked_send_step(node, to, message, waits).unwrap();
    c.apply(step);
    call
}
const BUDGET: Waits = Waits {
    retrying: true,
    timeout: None,
};
const NO_WAIT: Waits = Waits {
    retrying: false,
    timeout: None,
};

// ---- F5 and A5: a type or a message a node lacks ----

/// Step 4 found that this read as `Handler` though none ran. It now says what happened, and that a retry is safe.
#[test]
fn a_new_message_at_a_live_old_owner_says_wrong_release_and_no_handler_starts() {
    for seed in 0..SEEDS {
        let (mut c, seen) = cluster(seed, 1, 1);
        let old = c.actor::<OldAccount>("a");
        let new = c.actor::<NewAccount>("a");
        c.call(1, &old, Deposit { amount: 7 }).unwrap();
        assert_eq!(holder(&c, "account/a"), Some(1));

        let error = c.call(2, &new, Close {}).unwrap_err();
        assert_eq!(error, refused(RefuseReason::WrongRelease), "seed {seed}");
        assert_eq!(seen.count("close"), 0);
        assert_eq!(
            c.unknown_names().messages,
            0,
            "nothing reached a dispatcher"
        );
        assert_eq!(holder(&c, "account/a"), Some(1), "the owner stays");
        assert_eq!(c.call(2, &new, Read {}).unwrap().amount, 7);
    }
}

#[test]
fn a_type_this_node_did_not_register_stops_at_the_call() {
    let (mut c, _) = cluster(0, 1, 1);
    let ledger = c.actor::<Ledger>("a");
    assert_eq!(
        c.call(1, &ledger, Note::default()).unwrap_err(),
        CallError::NotRegistered("ledger".into())
    );
    c.call(2, &ledger, Note::default()).unwrap();
}

/// A5: the type is on one release, and a node on the other refuses before a claim, so nothing about it is on that node.
#[test]
fn a_type_an_old_node_lacks_runs_on_a_new_node_and_the_old_node_claims_nothing() {
    for seed in 0..SEEDS {
        let (mut c, seen) = cluster(seed, 2, 1);
        let ledger = c.actor::<Ledger>("a");
        let call = send_anyway(&mut c, 1, &ledger, &Note::default(), NO_WAIT);
        c.wait_for(&call).unwrap();
        assert_eq!(seen.count("note"), 1, "seed {seed}");
        assert_eq!(holder(&c, "ledger/a"), Some(3));
        assert!(refusals(&c, &call).is_empty(), "the sender skips itself");
        assert!(reached(
            &c,
            "messaging: a sender without the actor type went straight to the picker"
        ));
    }
}

// ---- Refusal behaviour ----

#[test]
fn a_live_old_owner_makes_a_sender_with_a_budget_wait_it_out_and_the_budget_ends_it() {
    for seed in 0..SEEDS {
        let (mut c, seen) = cluster(seed, 1, 1);
        let old = c.actor::<OldAccount>("a");
        let new = c.actor::<NewAccount>("a");
        c.call(1, &old, Deposit { amount: 7 }).unwrap();
        let begun = c.now().0;
        let call = c.send(2, &new, &Close {}, BUDGET).unwrap();
        let error = c.wait_for(&call).unwrap_err();
        let took = c.now().0 - begun;
        assert_eq!(
            error,
            CallError::NeverRan(NeverRan::BudgetUsed),
            "seed {seed}"
        );
        assert!(took >= 10_000, "seed {seed}: it waited {took} ms");
        let heard = refusals(&c, &call);
        assert!(heard.len() > 3, "seed {seed}: {heard:?}");
        assert!(heard.iter().all(|r| *r == RefuseReason::WrongRelease));
        assert_eq!(seen.count("close"), 0);
        assert_eq!(holder(&c, "account/a"), Some(1));
    }
}

#[test]
fn an_owner_that_upgrades_during_the_wait_runs_the_message() {
    for seed in 0..SEEDS {
        let (mut c, seen) = cluster(seed, 1, 1);
        let old = c.actor::<OldAccount>("a");
        let new = c.actor::<NewAccount>("a");
        c.call(1, &old, Deposit { amount: 7 }).unwrap();
        let call = c.send(2, &new, &Close {}, BUDGET).unwrap();
        c.settle();
        c.pass(Duration::from_secs(1));
        assert!(c.ended(&call).is_none(), "seed {seed}");
        c.restart_onto(1, NEW);
        c.wait_for(&call).unwrap();
        assert_eq!(seen.count("close"), 1, "seed {seed}");
        assert!(refusals(&c, &call).contains(&RefuseReason::WrongRelease));
    }
}

/// Stated limit one begins here: a lease lists no message names, so a full sender's picker can choose an old node that knows the
/// type and lacks the message.
#[test]
fn a_new_message_at_an_old_node_with_the_actor_free_goes_to_the_picker() {
    for seed in 0..SEEDS {
        let (build, seen) = build(seed, 1);
        let mut c = build.execution(one_room()).start().unwrap();
        boot_new(&mut c, [2, 3]);
        fill(&mut c, 3, "full3", true);
        let new = c.actor::<NewAccount>("a");
        let call = c.send(3, &new, &Close {}, NO_WAIT).unwrap();
        c.settle_holding(staying);
        let ended = c.ended(&call).expect("it has ended");
        assert!(ended.is_ok(), "seed {seed}: {ended:?}");
        assert_eq!(
            refusals(&c, &call),
            vec![RefuseReason::CannotRun],
            "seed {seed}"
        );
        assert_eq!(seen.count("close"), 1);
        assert_eq!(holder(&c, "account/a"), Some(2), "seed {seed}");
    }
}

// ---- Picking a node ----

#[test]
fn old_nodes_with_more_room_do_not_get_a_type_they_lack() {
    for seed in 0..SEEDS {
        let (mut c, seen) = cluster(seed, 4, 1);
        // Node 5 is the fullest.
        let new = c.actor::<NewAccount>("b");
        c.call(5, &new, Deposit { amount: 1 }).unwrap();
        c.pass(Duration::from_secs(5));
        let ledger = c.actor::<Ledger>("a");
        let call = send_anyway(&mut c, 1, &ledger, &Note::default(), NO_WAIT);
        c.wait_for(&call).unwrap();
        assert_eq!(holder(&c, "ledger/a"), Some(5), "seed {seed}");
        assert!(refusals(&c, &call).is_empty(), "seed {seed}");
        assert_eq!(seen.count("note"), 1);
        assert!(reached(
            &c,
            "messaging: pick left out a node whose lease lacks the actor type"
        ));
    }
}

#[test]
fn with_no_capable_node_a_client_ends_at_once() {
    for seed in 0..SEEDS {
        let (mut c, seen) = cluster(seed, 2, 0);
        let ledger = c.actor::<Ledger>("a");
        let begun = c.now().0;
        let call = send_anyway(&mut c, 1, &ledger, &Note::default(), NO_WAIT);
        c.settle();
        let error = c.wait_for(&call).unwrap_err();
        assert_eq!(error, refused(RefuseReason::CannotRun), "seed {seed}");
        assert_eq!(c.now().0, begun, "seed {seed}: no time passed");
        assert!(refusals(&c, &call).is_empty(), "nothing refused it");
        assert_eq!(seen.count("note"), 0);
        assert_eq!(holder(&c, "ledger/a"), None);
    }
}

#[test]
fn with_no_capable_node_a_send_with_a_budget_waits_and_runs_when_a_new_node_appears() {
    for seed in 0..SEEDS {
        let (mut c, seen) = cluster(seed, 2, 0);
        let ledger = c.actor::<Ledger>("a");
        let call = send_anyway(&mut c, 1, &ledger, &Note::default(), BUDGET);
        c.settle();
        c.pass(Duration::from_secs(3));
        assert!(c.ended(&call).is_none(), "seed {seed}");
        assert_eq!(seen.count("note"), 0);
        boot_new(&mut c, [3]);
        c.wait_for(&call).unwrap();
        assert_eq!(holder(&c, "ledger/a"), Some(3), "seed {seed}");
    }
}

#[test]
fn with_no_capable_node_a_budget_ends_the_wait() {
    let (mut c, _) = cluster(0, 2, 0);
    let ledger = c.actor::<Ledger>("a");
    let call = send_anyway(&mut c, 1, &ledger, &Note::default(), BUDGET);
    assert_eq!(
        c.wait_for(&call).unwrap_err(),
        CallError::NeverRan(NeverRan::BudgetUsed)
    );
}

/// A copy of the leases that lasts, so a node that went back a release still looks as if it can run the type.
fn stale_copies(seed: u64, old: u64, new: u64) -> (TestCluster, Arc<Seen>) {
    let (build, seen) = build(seed, old);
    let mut c = build
        .messaging(MessagingTuning {
            lease_copy_ms: 10 * 60 * 1000,
            ..MessagingTuning::default()
        })
        .start()
        .unwrap();
    boot_new(&mut c, old + 1..=old + new);
    (c, seen)
}

#[test]
fn a_stale_copy_of_the_leases_costs_one_refusal_and_the_message_still_runs() {
    for seed in 0..SEEDS {
        let (mut c, seen) = stale_copies(seed, 1, 2);
        // Node 1 reads the leases for this, and sees nodes 2 and 3 run the type with the same room, so it takes node 2.
        let ledger = c.actor::<Ledger>("first");
        let call = send_anyway(&mut c, 1, &ledger, &Note::default(), NO_WAIT);
        c.wait_for(&call).unwrap();
        assert_eq!(holder(&c, "ledger/first"), Some(2), "seed {seed}");
        // Node 2 goes back a release, and node 1's copy still says it can run the type.
        c.crash_onto(2, OLD);
        let ledger = c.actor::<Ledger>("second");
        let call = send_anyway(&mut c, 1, &ledger, &Note::default(), NO_WAIT);
        c.wait_for(&call).unwrap();
        assert_eq!(
            refusals(&c, &call),
            vec![RefuseReason::CannotRun],
            "seed {seed}"
        );
        assert_eq!(holder(&c, "ledger/second"), Some(3), "seed {seed}");
        assert_eq!(seen.count("note"), 2);
    }
}

/// Node `node`'s only room holds this actor, until `free` stops holding its wakes.
fn fill(c: &mut TestCluster, node: u64, key: &str, new: bool) {
    if new {
        let to = c.actor::<NewAccount>(key);
        c.send(node, &to, &Stay {}, NO_WAIT).unwrap();
    } else {
        let to = c.actor::<OldAccount>(key);
        c.send(node, &to, &Stay {}, NO_WAIT).unwrap();
    }
    c.settle_holding(staying);
}
/// A handler for `Stay` stays where it is. Only an account's handler can be one here, and `full/` names those.
fn staying(c: &Cluster<Sim>, step: &Step) -> bool {
    matches!(step, Step::Wake(node, work)
        if c.task_actor_name(*node, *work).is_some_and(|name| name.starts_with("account/full")))
}
fn one_room() -> ExecTuning {
    ExecTuning {
        scanner: true,
        loaded_limit: 1,
        ..ExecTuning::default()
    }
}

#[test]
fn capable_nodes_showing_no_room_may_hold_the_message() {
    for seed in 0..SEEDS {
        let (build, seen) = build(seed, 2);
        let mut c = build.execution(one_room()).start().unwrap();
        boot_new(&mut c, [3, 4]);
        fill(&mut c, 3, "full3", true);
        fill(&mut c, 4, "full4", true);
        // Leases renew, so the copy shows both as full. Nodes 1 and 2 have room and lack the type.
        c.pass_holding(Duration::from_secs(6), staying);
        let ledger = c.actor::<Ledger>("a");
        let call = c.send(3, &ledger, &Note::default(), NO_WAIT).unwrap();
        c.settle_holding(staying);
        assert!(
            reached(&c, "messaging: no node showed room, the send may wait"),
            "seed {seed}"
        );
        assert_eq!(seen.count("note"), 0);
        assert_eq!(
            holder(&c, "ledger/a"),
            None,
            "seed {seed}: an old node took it"
        );
        // The room comes free, and the message runs on a node that can run it.
        c.settle();
        c.wait_for(&call).unwrap();
        assert_eq!(seen.count("note"), 1, "seed {seed}");
        assert!(matches!(holder(&c, "ledger/a"), Some(3 | 4)), "seed {seed}");
    }
}

#[test]
fn every_capable_node_having_refused_for_room_gets_a_last_send_that_may_wait() {
    for seed in 0..SEEDS {
        let (build, _seen) = build(seed, 1);
        let mut c = build.execution(one_room()).start().unwrap();
        boot_new(&mut c, [2, 3]);
        // The copy from this first read shows room on both, because no lease has renewed since they filled.
        fill(&mut c, 2, "full2", true);
        fill(&mut c, 3, "full3", true);
        let ledger = c.actor::<Ledger>("a");
        let call = c.send(2, &ledger, &Note::default(), NO_WAIT).unwrap();
        c.settle_holding(staying);
        assert!(
            reached(
                &c,
                "messaging: pick left out a node that refused for room and shows room"
            ),
            "seed {seed}"
        );
        assert!(
            reached(&c, "messaging: no node showed room, the send may wait"),
            "seed {seed}"
        );
        assert_eq!(holder(&c, "ledger/a"), None, "seed {seed}");
        assert!(
            !refusals(&c, &call).contains(&RefuseReason::CannotRun),
            "seed {seed}: {:?}",
            refusals(&c, &call)
        );
        c.settle();
        c.wait_for(&call).unwrap();
        assert!(matches!(holder(&c, "ledger/a"), Some(2 | 3)), "seed {seed}");
    }
}

/// The picker skips every node that refused for room, not only the last. The copy shows room on all three, and the lowest number
/// wins a tie, so a picker that forgot node 1's refusal goes back to it and spends the send's last refusal there.
#[test]
fn a_send_refused_for_room_twice_does_not_go_back_to_the_first_node_that_refused() {
    for seed in 0..SEEDS {
        let (build, seen) = build(seed, 3);
        let mut c = build.execution(one_room()).start().unwrap();
        fill(&mut c, 1, "full1", false);
        fill(&mut c, 2, "full2", false);
        let to = c.actor::<OldAccount>("a");
        let call = c.send(1, &to, &Deposit { amount: 1 }, NO_WAIT).unwrap();
        c.settle_holding(staying);
        let ended = c.ended(&call).expect("it has ended");
        assert!(ended.is_ok(), "seed {seed}: {ended:?}");
        assert_eq!(holder(&c, "account/a"), Some(3), "seed {seed}");
        assert_eq!(seen.count("old deposit"), 1, "seed {seed}");
        // Node 1's own refusal stays on the node. This is node 2's.
        assert_eq!(
            refusals(&c, &call),
            vec![RefuseReason::AtCapacity],
            "seed {seed}"
        );
    }
}

/// The same for a node that cannot run the message. Two nodes went back a release after the sender read the leases, and it tries
/// each once, so a picker that forgot the first would spend the send's last refusal going back to it.
#[test]
fn a_send_skips_every_node_that_refused_it_as_cannot_run() {
    for seed in 0..SEEDS {
        let (mut c, seen) = stale_copies(seed, 1, 3);
        let ledger = c.actor::<Ledger>("first");
        let call = send_anyway(&mut c, 1, &ledger, &Note::default(), NO_WAIT);
        c.wait_for(&call).unwrap();
        assert_eq!(holder(&c, "ledger/first"), Some(2), "seed {seed}");
        c.crash_onto(2, OLD);
        c.crash_onto(3, OLD);
        let ledger = c.actor::<Ledger>("second");
        let call = send_anyway(&mut c, 1, &ledger, &Note::default(), NO_WAIT);
        let ended = c.wait_for(&call);
        assert!(ended.is_ok(), "seed {seed}: {ended:?}");
        assert_eq!(
            refusals(&c, &call),
            vec![RefuseReason::CannotRun, RefuseReason::CannotRun],
            "seed {seed}"
        );
        assert_eq!(holder(&c, "ledger/second"), Some(4), "seed {seed}");
        assert_eq!(seen.count("note"), 2);
    }
}

// ---- A lease that ran out before the node's timer said so ----

/// Everything but this node's own timer, which would otherwise be the first to notice.
fn not_its_timer(node: u64) -> impl Fn(&Cluster<Sim>, &Step) -> bool + Copy {
    move |_, step| matches!(step, Step::Timer(n) if *n == node)
}

/// A real node can't hold this order for long: its core looks at its timers first. So this runs on the simulator, which can. What
/// a stop tells the application is shown on real threads, in `crates/temperd/tests/real_threads.rs`.
#[test]
fn a_claim_notices_an_expired_lease_and_the_node_stops_with_no_handler_run() {
    for seed in 0..SEEDS {
        let (mut c, seen) = cluster(seed, 2, 0);
        c.apply(Step::Advance(temperd_ownership::LEASE_MS + 1));
        let to = c.actor::<OldAccount>("a");
        let call = c.send(1, &to, &Deposit { amount: 1 }, NO_WAIT).unwrap();
        c.settle_holding(not_its_timer(1));
        assert!(
            reached(&c, "ownership: lease expired at a claim"),
            "seed {seed}"
        );
        assert!(reached(&c, "lease expiry stopped a node"), "seed {seed}");
        assert!(!c.sim().live(1), "seed {seed}");
        // The attempt was out on the node that stopped, which is all it can say. No handler ran, and the count below shows it.
        assert!(
            matches!(c.ended(&call), Some(Err(CallError::Unknown(_)))),
            "seed {seed}: {:?}",
            c.ended(&call)
        );
        assert_eq!(seen.count("old deposit"), 0, "seed {seed}");
        assert_eq!(holder(&c, "account/a"), None, "seed {seed}");
    }
}

/// The record names a node that has lost its lease without noticing, and it is about to give the record up. It writes nothing.
#[test]
fn a_give_up_notices_an_expired_lease_and_leaves_the_record_alone() {
    for seed in 0..SEEDS {
        let (mut c, seen) = cluster(seed, 1, 2);
        let ledger = c.actor::<Ledger>("a");
        c.call(3, &ledger, Note::default()).unwrap();
        c.crash_onto(3, OLD);
        assert_eq!(holder(&c, "ledger/a"), Some(3));
        c.apply(Step::Advance(temperd_ownership::LEASE_MS + 1));
        let call = send_anyway(&mut c, 3, &ledger, &Note::default(), NO_WAIT);
        c.settle_holding(not_its_timer(3));
        assert!(
            reached(&c, "ownership: give-up asked of a node not live"),
            "seed {seed}"
        );
        assert!(reached(&c, "lease expiry stopped a node"), "seed {seed}");
        assert!(!c.sim().live(3), "seed {seed}");
        assert!(
            matches!(c.ended(&call), Some(Err(CallError::Unknown(_)))),
            "seed {seed}: {:?}",
            c.ended(&call)
        );
        assert_eq!(holder(&c, "ledger/a"), Some(3), "seed {seed}");
        assert_eq!(seen.count("note"), 1, "seed {seed}");
    }
}

// ---- A rollback ----

#[test]
fn a_node_back_on_the_old_release_gives_up_a_type_it_lacks_and_the_message_runs_elsewhere() {
    for seed in 0..SEEDS {
        let (mut c, seen) = cluster(seed, 1, 2);
        let ledger = c.actor::<Ledger>("a");
        c.call(3, &ledger, Note::default()).unwrap();
        assert_eq!(holder(&c, "ledger/a"), Some(3));
        // Its lease is live at once, and the record still names it.
        c.crash_onto(3, OLD);
        assert_eq!(holder(&c, "ledger/a"), Some(3));

        let call = c.send(2, &ledger, &Note::default(), NO_WAIT).unwrap();
        c.wait_for(&call).unwrap();
        assert_eq!(seen.count("note"), 2, "seed {seed}");
        assert_eq!(holder(&c, "ledger/a"), Some(2), "seed {seed}");
        assert_eq!(refusals(&c, &call), vec![RefuseReason::CannotRun]);
        assert!(reached(
            &c,
            "messaging: a named node without the actor type gave up the record"
        ));
        assert_eq!(c.unknown_names().messages, 0);
    }
}

#[test]
fn a_sender_the_record_names_gives_the_record_up_itself() {
    for seed in 0..SEEDS {
        let (mut c, seen) = cluster(seed, 1, 2);
        let ledger = c.actor::<Ledger>("a");
        c.call(3, &ledger, Note::default()).unwrap();
        c.crash_onto(3, OLD);
        let call = send_anyway(&mut c, 3, &ledger, &Note::default(), NO_WAIT);
        c.wait_for(&call).unwrap();
        assert_eq!(holder(&c, "ledger/a"), Some(2), "seed {seed}");
        assert_eq!(seen.count("note"), 2);
    }
}

#[test]
fn with_every_node_old_each_message_ends_as_never_ran_and_the_timers_wait() {
    for seed in 0..SEEDS {
        let (mut c, seen) = cluster(seed, 1, 1);
        let ledger = c.actor::<Ledger>("a");
        c.call(
            2,
            &ledger,
            Note {
                sweep_after_ms: 10_000,
            },
        )
        .unwrap();
        // The new node goes back. It hands off, so nothing names it.
        c.restart_onto(2, OLD);
        c.pass(Duration::from_secs(2 * 60 + 30));
        assert_eq!(
            seen.count("sweep"),
            0,
            "seed {seed}: the timer has nowhere to run"
        );
        assert_eq!(
            c.sim().wake_entries().len(),
            1,
            "seed {seed}: its entry stays"
        );
        let rows = &c.sim().restorable_timers("ledger/a").unwrap().rows;
        assert_eq!(rows.len(), 1, "seed {seed}");

        let call = send_anyway(&mut c, 1, &ledger, &Note::default(), NO_WAIT);
        assert_eq!(
            c.wait_for(&call).unwrap_err(),
            refused(RefuseReason::CannotRun),
            "seed {seed}"
        );
        assert_eq!(seen.count("note"), 1);

        // The deploy goes forward again, and it all runs.
        c.restart_onto(2, NEW);
        c.pass(Duration::from_secs(2 * 60 + 30));
        assert_eq!(seen.count("sweep"), 1, "seed {seed}");
        assert!(c.sim().wake_entries().is_empty(), "seed {seed}");
    }
}

// ---- A7 ----

#[test]
fn a_timer_this_release_cannot_name_stays_alive_with_its_retries_and_runs_on_a_node_that_can() {
    for seed in 0..SEEDS {
        let (mut c, seen) = cluster(seed, 1, 1);
        let new = c.actor::<NewAccount>("a");
        let old = c.actor::<OldAccount>("a");
        c.call(
            2,
            &new,
            SetTimer {
                after_ms: 30_000,
                new_payload: true,
            },
        )
        .unwrap();
        c.restart_onto(2, NEW);
        // The old node takes the actor, and the timer comes due there.
        c.call(1, &old, Read {}).unwrap();
        assert_eq!(holder(&c, "account/a"), Some(1), "seed {seed}");
        let mut firings = 0;
        for _ in 0..3 {
            c.pass(POSTPONED + Duration::from_secs(5));
            let now = c.unknown_names().timers;
            assert!(
                now > firings,
                "seed {seed}: the metric rises with each firing"
            );
            firings = now;
            let rows = &c.sim().restorable_timers("account/a").unwrap().rows;
            assert_eq!(rows.len(), 1, "seed {seed}: the timer stays");
            assert_eq!(
                rows[0].retries_left, 3,
                "seed {seed}: its retries are unspent"
            );
        }
        assert_eq!(seen.count("new payload"), 0);

        c.restart_onto(1, NEW);
        c.pass(Duration::from_secs(4 * 60));
        assert_eq!(seen.count("new payload"), 1, "seed {seed}");
        assert!(
            c.sim()
                .restorable_timers("account/a")
                .unwrap()
                .rows
                .is_empty()
        );
    }
}

/// A stated limit. A wake does not read a payload's name, so an old node can hold an actor whose timer only a new node can run. It
/// sets the timer again each time and keeps the actor, while the new node runs beside it. Nothing is lost, and it ends when that
/// node restarts.
#[test]
fn a_timer_only_a_new_node_can_run_waits_as_long_as_an_old_node_holds_its_actor() {
    for seed in 0..SEEDS {
        let (mut c, seen) = cluster(seed, 1, 1);
        let new = c.actor::<NewAccount>("a");
        let old = c.actor::<OldAccount>("a");
        c.call(
            2,
            &new,
            SetTimer {
                after_ms: 1_000,
                new_payload: true,
            },
        )
        .unwrap();
        c.restart_onto(2, NEW);
        c.call(1, &old, Read {}).unwrap();
        // Far longer than a scan, a lease or a node's idle time, with the new node up throughout.
        c.pass(Duration::from_secs(30 * 60));
        assert_eq!(seen.count("new payload"), 0, "seed {seed}");
        assert_eq!(holder(&c, "account/a"), Some(1), "seed {seed}");
        assert!(c.unknown_names().timers >= 25, "seed {seed}");
        // A message from the new node goes to the owner too, and that is all it can do.
        c.call(2, &new, Read {}).unwrap();
        assert_eq!(holder(&c, "account/a"), Some(1), "seed {seed}");

        c.restart_onto(1, NEW);
        c.pass(Duration::from_secs(4 * 60));
        assert_eq!(seen.count("new payload"), 1, "seed {seed}");
    }
}

// ---- A8 ----

/// One message name with two replies that do not share a wire type.
mod bad_reply {
    use super::*;
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Ask {}
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct OldAnswer {
        #[prost(string, tag = "1")]
        pub text: String,
    }
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct NewAnswer {
        #[prost(int64, tag = "1")]
        pub count: i64,
    }
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct AskNew {}
    impl prost::Name for Ask {
        const NAME: &'static str = "Ask";
        const PACKAGE: &'static str = "deploy";
    }
    impl prost::Name for AskNew {
        const NAME: &'static str = "Ask";
        const PACKAGE: &'static str = "deploy";
    }
    impl temperd::Message for Ask {
        type Reply = OldAnswer;
    }
    impl temperd::Message for AskNew {
        type Reply = NewAnswer;
    }
    #[actor(name = "asked", state_version = 1, handles(Ask))]
    #[derive(Debug)]
    pub struct OldAsked;
    impl Actor for OldAsked {
        async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
            Ok(Self)
        }
    }
    impl Handler<Ask> for OldAsked {
        async fn handle(&mut self, _: Ask, ctx: &mut Ctx<Self>) -> Result<OldAnswer> {
            ctx.kv().put("asked", &Balance { amount: 1 })?;
            Ok(OldAnswer {
                text: "words".into(),
            })
        }
    }
    #[actor(name = "asked", state_version = 1, handles(AskNew))]
    #[derive(Debug)]
    pub struct NewAsked;
    impl Actor for NewAsked {
        async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
            Ok(Self)
        }
    }
    impl Handler<AskNew> for NewAsked {
        async fn handle(&mut self, _: AskNew, _: &mut Ctx<Self>) -> Result<NewAnswer> {
            Ok(NewAnswer { count: 1 })
        }
    }
}

#[test]
fn a_reply_that_does_not_decode_says_so_and_the_receivers_changes_stand() {
    use bad_reply::*;
    for seed in 0..SEEDS {
        let new = Builder::default().register::<NewAsked>();
        let mut c = TestCluster::builder()
            .nodes(1)
            .seed(seed)
            .register::<OldAsked>()
            .release(NEW, new)
            .start()
            .unwrap();
        boot_new(&mut c, [2]);
        let old = c.actor::<OldAsked>("a");
        c.call(1, &old, Ask {}).unwrap();
        let there = c.actor::<NewAsked>("a");
        let error = c.call(2, &there, AskNew {}).unwrap_err();
        assert!(
            matches!(error, CallError::BadReply(_)),
            "seed {seed}: {error:?}"
        );
        assert_eq!(
            c.saved::<Balance>("asked/a", "asked"),
            Some(Balance { amount: 1 }),
            "seed {seed}"
        );
    }
}

// ---- A15 ----

/// The node holding the scanner record, which only this node's own failure moves.
fn scanner(c: &TestCluster) -> Option<u64> {
    c.sim()
        .peek::<ScannerRecord>("wake/scanner.json")
        .map(|record| record.holder.node)
}

/// How long a new type's timer waits, from when it is due or a node can run it, with the scanner on an old node all along.
fn lag(seed: u64, new_node_late: bool) -> u64 {
    let (mut c, seen) = cluster(seed, 2, 1);
    let ledger = c.actor::<Ledger>("a");
    // Each seed meets the scan at another point in its minute.
    c.pass(Duration::from_secs(30 + seed * 7 % 60));
    let elected = scanner(&c).expect("a scanner");
    if elected == 3 {
        // Scanning stays with an old node, as the case needs. It takes a new scanner a lease to win.
        c.crash(3);
        c.pass(Duration::from_secs(40));
        c.use_release(3, NEW);
        c.boot(3);
        c.settle();
    }
    let elected = scanner(&c).expect("a scanner");
    assert_ne!(elected, 3, "seed {seed}");
    c.call(
        3,
        &ledger,
        Note {
            sweep_after_ms: 1_000,
        },
    )
    .unwrap();
    let from = if new_node_late {
        // It hands off, and stays away past when the timer is due.
        c.shutdown(3);
        c.settle();
        c.pass(Duration::from_secs(5));
        c.crash(3);
        c.pass(Duration::from_secs(2 * 60));
        assert_eq!(
            seen.count("sweep"),
            0,
            "seed {seed}: nothing can run it yet"
        );
        assert_eq!(
            c.sim().wake_entries().len(),
            1,
            "seed {seed}: its entry stays"
        );
        c.boot(3);
        c.settle();
        c.now().0
    } else {
        // It hands off and returns at once, so no node holds the actor when the timer comes due.
        c.restart_onto(3, NEW);
        c.now().0
    };
    let mut waited = 0;
    while seen.count("sweep") == 0 && waited < 600 {
        c.pass(Duration::from_secs(1));
        waited += 1;
    }
    assert_eq!(seen.count("sweep"), 1, "seed {seed}: it never ran");
    assert_eq!(
        scanner(&c),
        Some(elected),
        "seed {seed}: the scanner stayed old"
    );
    assert!(c.sim().wake_entries().is_empty(), "seed {seed}");
    assert!(reached(
        &c,
        "messaging: a sender without the actor type went straight to the picker"
    ));
    assert_eq!(holder(&c, "ledger/a"), Some(3));
    c.now().0 - from
}

#[test]
fn a_timer_of_a_new_type_runs_with_the_scanner_on_an_old_node_and_this_measures_the_lag() {
    let (mut soon, mut late) = (vec![], vec![]);
    for seed in 0..60 {
        soon.push(lag(seed, false));
        late.push(lag(seed, true));
    }
    println!("A15 lag in ms over 60 seeds, with the scanning node old throughout:");
    println!("  a new node up when the timer is due: {soon:?}");
    println!("  from a new node coming up after the timer was due: {late:?}");
    // A scan comes every minute. The lag is at most one, plus the scanner's backoff for an entry it failed to wake.
    assert!(
        soon.iter().chain(&late).all(|ms| *ms <= 3 * 60 * 1000),
        "{soon:?} {late:?}"
    );
}

// ---- 7(c) ----

/// The risk decision 7(c) accepts, with the rule broken on purpose: the new release writes a field and the old one still runs.
#[test]
fn an_old_node_erases_a_field_it_does_not_know_and_nothing_says_so() {
    for seed in 0..SEEDS {
        let (mut c, seen) = cluster(seed, 1, 1);
        let new = c.actor::<NewAccount>("a");
        let old = c.actor::<OldAccount>("a");
        c.call(2, &new, Deposit { amount: 100 }).unwrap();
        assert_eq!(
            c.saved::<NewState>("account/a", "state").unwrap().overdraft,
            500
        );
        c.restart_onto(2, NEW);
        c.pass(Duration::from_secs(10));

        c.call(1, &old, Deposit { amount: 1 }).unwrap();
        assert_eq!(seen.count("old deposit"), 1);
        c.pass(Duration::from_secs(10));
        let saved = c.saved::<NewState>("account/a", "state").unwrap();
        assert_eq!(saved.balance, 101, "seed {seed}");
        assert_eq!(saved.overdraft, 0, "seed {seed}: the field is gone");
        assert_eq!(c.unknown_names().messages, 0);
        // Nothing refused, nothing failed, and no handler heard about it.
        assert!(!reached(&c, "messaging: a sender heard cannot run"));
        assert!(!reached(&c, "messaging: a sender heard wrong release"));
    }
}

/// Timer payloads have the same risk, because a handler that sets a timer again rebuilds its payload. This shows the shape on a
/// payload's bytes: a field an old payload type lacks does not survive a decode and an encode.
#[test]
fn a_timer_payload_rebuilt_by_an_old_handler_loses_the_field_too() {
    #[derive(Clone, PartialEq, prost::Message)]
    struct OldPayload {
        #[prost(string, tag = "1")]
        to: String,
    }
    #[derive(Clone, PartialEq, prost::Message)]
    struct NewPayload {
        #[prost(string, tag = "1")]
        to: String,
        #[prost(int64, tag = "2")]
        fee: i64,
    }
    let saved = NewPayload {
        to: "2".into(),
        fee: 5,
    }
    .encode_to_vec();
    let rebuilt = OldPayload::decode(saved.as_slice())
        .unwrap()
        .encode_to_vec();
    assert_eq!(
        NewPayload::decode(rebuilt.as_slice()).unwrap(),
        NewPayload {
            to: "2".into(),
            fee: 0
        }
    );
}

// ---- The replay ----

/// A schedule with two releases replays on the simulator alone, with nothing but its saved trace. The lower layers do it all.
#[test]
fn a_saved_trace_with_two_releases_replays_exactly() {
    for seed in 0..SEEDS {
        let (mut c, seen) = cluster(seed, 1, 2);
        let ledger = c.actor::<Ledger>("a");
        let old = c.actor::<OldAccount>("a");
        let new = c.actor::<NewAccount>("a");
        c.call(1, &old, Deposit { amount: 1 }).unwrap();
        assert!(c.call(3, &new, Close {}).is_err());
        c.call(
            3,
            &ledger,
            Note {
                sweep_after_ms: 1_000,
            },
        )
        .unwrap();
        c.crash_onto(3, OLD);
        c.call(2, &ledger, Note::default()).unwrap();
        c.pass(Duration::from_secs(90));
        assert_eq!(seen.count("sweep"), 1, "seed {seed}");

        let steps = serde_json::to_string(&c.sim().trace).unwrap();
        let notices = format!("{:?}", c.sim().notices);
        let stored = format!("{:?}", c.sim().stored);
        let disks = c.sim().disk_hashes();
        drop(c);

        let (build, again) = build(seed, 0);
        let mut c = build.start().unwrap();
        let steps: Vec<Step> = serde_json::from_str(&steps).unwrap();
        c.replay(&steps).unwrap();
        assert_eq!(again.count("sweep"), 1, "seed {seed}");
        assert_eq!(format!("{:?}", c.sim().notices), notices, "seed {seed}");
        assert_eq!(format!("{:?}", c.sim().stored), stored, "seed {seed}");
        assert_eq!(c.sim().disk_hashes(), disks, "seed {seed}");
    }
}
