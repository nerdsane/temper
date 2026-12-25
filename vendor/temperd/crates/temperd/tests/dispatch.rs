//! `Dispatch` by itself, against a real database: what reaches a handler, what comes back, and that Execution's context is
//! back in its place on each way a run ends.
#[path = "bank/mod.rs"]
mod bank;
use bank::*;
use prost::Message as _;
use std::future::Future;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use temperd::*;
use temperd_execution::actor::{Actor as Executed, Ctx as Inner, Shared, Timer as FiredTimer};
use temperd_execution::run;
use temperd_ownership::{Activation, Process};
use temperd_storage::Config;
use temperd_storage::db::{LocalDisk, TimerRow};
use temperd_storage::local::{LocalActors, Slot};

#[actor(name = "account", handles(Deposit, Credit, Response<Credit>, Timer<RetryCredit>))]
struct Account {
    state: AccountState,
    sent_in_activate: Option<std::result::Result<(), String>>,
}
impl Actor for Account {
    async fn activate(ctx: &mut Ctx<Self>) -> Result<Self> {
        let target = ctx.actor::<Self>("elsewhere");
        let sent = ctx.send(target, Deposit { amount: 1 });
        Ok(Self {
            state: ctx.kv().get("state")?.unwrap_or_default(),
            sent_in_activate: Some(sent),
        })
    }
}
impl Handler<Deposit> for Account {
    async fn handle(&mut self, msg: Deposit, ctx: &mut Ctx<Self>) -> Result<Balance> {
        assert_eq!(
            self.sent_in_activate.as_ref().map(Result::is_err),
            Some(true)
        );
        self.state.balance += msg.amount;
        ctx.kv().put("state", &self.state)?;
        let to = ctx.actor::<Self>("2");
        ctx.send(to.clone(), Credit::default())?;
        ctx.request(to, "label", Credit::default())?;
        Ok(Balance {
            amount: self.state.balance,
        })
    }
}
impl Handler<Credit> for Account {
    async fn handle(&mut self, _: Credit, ctx: &mut Ctx<Self>) -> Result<Credited> {
        ctx.send(ctx.actor::<Self>("2"), Credit::default())?;
        Err("a handler that fails".into())
    }
}
impl Handler<Response<Credit>> for Account {
    async fn handle(&mut self, response: Response<Credit>, ctx: &mut Ctx<Self>) -> Result<()> {
        ctx.kv().put(
            "label",
            &Credited {
                transfer_id: response.label,
            },
        )
    }
}
impl Handler<Timer<RetryCredit>> for Account {
    async fn handle(&mut self, timer: Timer<RetryCredit>, ctx: &mut Ctx<Self>) -> Result<()> {
        ctx.kv().put(
            "fired",
            &Credited {
                transfer_id: format!("{}:{}", timer.name, timer.payload.to),
            },
        )
    }
}

/// A real database, in a folder of its own under the build's scratch space.
struct Bed {
    root: std::path::PathBuf,
    local: LocalActors,
    shared: Shared,
}
impl Bed {
    fn new(name: &str) -> Self {
        let root = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("dispatch-{name}-{}", std::process::id()));
        let local = LocalActors::new(LocalDisk::real(), root.to_str().unwrap(), Config::default());
        for actor in ["account/1", "stranger/1"] {
            let activation = Activation {
                actor: actor.into(),
                holder: Process { node: 1, boot: 1 },
                epoch: 1,
            };
            local.install(&activation, None, &[], 0).unwrap();
        }
        let shared = Builder::default()
            .register::<Account>()
            .into_shared()
            .unwrap();
        Self {
            root,
            local,
            shared,
        }
    }
    fn slot(&self) -> Arc<Slot> {
        self.local.slot("account/1").unwrap()
    }
    fn begun(&self) -> Inner {
        self.slot().begin().unwrap();
        Inner::handler(
            "account/1".into(),
            1,
            self.slot(),
            5_000,
            self.shared.clone(),
            Arc::default(),
        )
    }
    fn instance(&self) -> Dispatch {
        let mut hook = Inner::hook(
            "account/1".into(),
            1,
            self.slot(),
            1,
            self.shared.clone(),
            Arc::default(),
        );
        now(Dispatch::activate(&(), &mut hook)).unwrap()
    }
}
impl Drop for Bed {
    fn drop(&mut self) {
        self.local.close_all();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A handler here never waits, so its future is ready on the first poll.
fn now<F: Future>(future: F) -> F::Output {
    let mut future = Box::pin(future);
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("this future waited"),
    }
}

fn framed(tag: &str, value: &impl prost::Message) -> Vec<u8> {
    frame::encode(tag, &value.encode_to_vec()).unwrap()
}

fn deposit(amount: i64) -> Vec<u8> {
    framed("m:bank.Deposit", &Deposit { amount })
}

#[test]
fn a_frame_reaches_its_handler_and_its_sends_land_in_executions_context() {
    let bed = Bed::new("routes");
    let mut instance = bed.instance();
    let mut ctx = bed.begun();
    let reply = now(instance.handle(&(), deposit(3), &mut ctx)).unwrap();
    assert_eq!(Balance::decode(reply.as_slice()).unwrap().amount, 3);

    // The real context is back, with what the typed one did to it.
    let sends = ctx.take_sends();
    assert_eq!(sends.len(), 2);
    assert_eq!(sends[0].to, "account/2");
    assert_eq!(sends[0].kept, None, "a plain send");
    let kept = sends[1].kept.as_deref().expect("a request keeps its label");
    assert_eq!(
        frame::decode(kept).unwrap(),
        ("r:bank.Credit", &b"label"[..])
    );
    assert_ne!(sends[0].id, sends[1].id);
    bed.slot().rollback().unwrap();
}

#[test]
fn the_context_is_back_after_a_handler_fails() {
    let bed = Bed::new("failure");
    let mut instance = bed.instance();
    let mut ctx = bed.begun();
    let error = now(instance.handle(&(), framed("m:bank.Credit", &Credit::default()), &mut ctx));
    assert_eq!(error.unwrap_err(), "a handler that fails");
    assert_eq!(
        ctx.take_sends().len(),
        1,
        "what the handler did before it failed"
    );
    bed.slot().rollback().unwrap();
}

#[test]
fn a_context_that_was_left_as_the_stand_in_would_have_no_sends_and_this_one_has() {
    // `run::start` reads the context after the handler, as the runtime does, so this is the whole path of one run.
    let bed = Bed::new("start");
    let instance = bed.instance();
    let ctx = bed.begun();
    let Ok((_, mut ctx, _)) = now(run::start(instance, Arc::default(), deposit(1), ctx)).unwrap()
    else {
        panic!("the handler succeeded");
    };
    assert_eq!(ctx.take_sends().len(), 2);
    assert!(ctx.take_change().is_some(), "the executor reads this");
    bed.slot().rollback().unwrap();
}

#[test]
fn a_message_name_on_no_list_is_a_handlers_error_and_runs_no_code() {
    let bed = Bed::new("unknown");
    let mut instance = bed.instance();
    let mut ctx = bed.begun();
    let error = now(instance.handle(&(), framed("m:bank.Newer", &Empty {}), &mut ctx)).unwrap_err();
    assert_eq!(error, "account/1 has no handler for m:bank.Newer");
    assert!(ctx.take_sends().is_empty());
    bed.slot().rollback().unwrap();
}

#[test]
fn a_damaged_frame_or_a_value_that_does_not_decode_is_a_handlers_error() {
    let bed = Bed::new("damaged");
    let mut instance = bed.instance();
    let mut ctx = bed.begun();
    assert!(now(instance.handle(&(), vec![0], &mut ctx)).is_err());
    let bad = frame::encode("m:bank.Deposit", &[0xff]).unwrap();
    assert!(now(instance.handle(&(), bad, &mut ctx)).is_err());
    // A timer's name in a message cannot decode as one.
    let timer = framed("t:bank.RetryCredit", &RetryCredit::default());
    assert!(now(instance.handle(&(), timer, &mut ctx)).is_err());
    bed.slot().rollback().unwrap();
}

#[test]
fn a_response_reaches_its_handler_with_its_label() {
    let bed = Bed::new("response");
    let mut instance = bed.instance();
    let mut ctx = bed.begun();
    let body = frame::ResponseBody {
        label: "t7".into(),
        kind: frame::ResponseKind::Reply as i32,
        reply: Credited::default().encode_to_vec(),
        error: String::new(),
    };
    now(instance.handle(&(), framed("r:bank.Credit", &body), &mut ctx)).unwrap();
    let saved = ctx.get(b"label").unwrap().unwrap();
    assert_eq!(
        Credited::decode(saved.as_slice()).unwrap().transfer_id,
        "t7"
    );
    bed.slot().rollback().unwrap();
}

#[test]
fn an_address_of_a_type_this_node_did_not_register_fails_to_load() {
    let bed = Bed::new("stranger");
    let slot = bed.local.slot("stranger/1").unwrap();
    let mut hook = Inner::hook(
        "stranger/1".into(),
        1,
        slot,
        1,
        bed.shared.clone(),
        Arc::default(),
    );
    let error = now(Dispatch::activate(&(), &mut hook)).unwrap_err();
    assert!(
        error.contains("did not register the actor type \"stranger\""),
        "{error}"
    );
}

#[test]
fn a_node_with_no_table_fails_to_load() {
    let bed = Bed::new("no-table");
    let mut hook = Inner::hook(
        "account/1".into(),
        1,
        bed.slot(),
        1,
        Arc::new(()),
        Arc::default(),
    );
    assert!(now(Dispatch::activate(&(), &mut hook)).is_err());
}

#[test]
fn activate_reads_saved_state_and_cannot_send() {
    let bed = Bed::new("activate");
    let mut hook = Inner::hook(
        "account/1".into(),
        1,
        bed.slot(),
        1,
        bed.shared.clone(),
        Arc::default(),
    );
    now(Dispatch::activate(&(), &mut hook)).unwrap();
    assert!(
        hook.take_sends().is_empty(),
        "the refused send left nothing"
    );
}

fn timer_row(bed: &Bed, ctx: &mut Inner, tag: &str) -> TimerRow {
    let payload = framed(
        tag,
        &RetryCredit {
            transfer_id: "t7".into(),
            to: "2".into(),
        },
    );
    ctx.set_timer("t7", 1_000, &payload, 3).unwrap();
    bed.slot()
        .call(false, |txn| txn.timer("t7"))
        .unwrap()
        .unwrap()
}

#[test]
fn a_timer_reaches_its_handler_and_its_row_goes() {
    let bed = Bed::new("timer");
    let instance = bed.instance();
    let mut ctx = bed.begun();
    let row = timer_row(&bed, &mut ctx, "t:bank.RetryCredit");
    let Ok((_, mut ctx, _)) = now(run::fire(instance, Arc::default(), row, ctx)).unwrap() else {
        panic!("the firing succeeded");
    };
    let saved = ctx.get(b"fired").unwrap().unwrap();
    assert_eq!(
        Credited::decode(saved.as_slice()).unwrap().transfer_id,
        "t7:2"
    );
    assert_eq!(bed.slot().call(false, |txn| txn.timer("t7")).unwrap(), None);
    bed.slot().rollback().unwrap();
}

/// The plan's A7. Spending retries on a payload this build cannot name would lose a timer from a newer release.
#[test]
fn a_timer_this_build_cannot_name_is_set_again_with_its_retries() {
    let bed = Bed::new("timer-unknown");
    let instance = bed.instance();
    let mut ctx = bed.begun();
    let row = timer_row(&bed, &mut ctx, "t:bank.Newer");
    let payload = row.payload.clone();
    let Ok((..)) = now(run::fire(instance, Arc::default(), row, ctx)).unwrap() else {
        panic!("a postponed timer is not a failure");
    };
    let row = bed
        .slot()
        .call(false, |txn| txn.timer("t7"))
        .unwrap()
        .expect("the row stays");
    assert_eq!(row.payload, payload);
    assert_eq!(row.retries_left, 3);
    assert!(row.deadline_ms > 5_000, "{}", row.deadline_ms);
    bed.slot().rollback().unwrap();
}

#[test]
fn a_timer_with_a_damaged_payload_fails_as_a_handlers_error() {
    let bed = Bed::new("timer-damaged");
    let mut instance = bed.instance();
    let mut ctx = bed.begun();
    let timer = FiredTimer {
        name: "t7".into(),
        deadline_ms: 1,
        attempt: 0,
        payload: vec![9],
    };
    assert!(now(instance.on_timer(&(), &mut ctx, timer)).is_err());
    bed.slot().rollback().unwrap();
}

#[test]
fn two_items_with_one_name_stop_a_harness_too() {
    let shared = Builder::default()
        .register::<Account>()
        .register::<Account>()
        .into_shared();
    assert!(matches!(shared, Err(StartError::TwoTypesOneName { .. })));
}
