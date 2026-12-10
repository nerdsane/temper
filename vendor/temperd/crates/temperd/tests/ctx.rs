//! What a typed context reads from Execution's: the time and the values provided at start.
#[path = "bank/mod.rs"]
mod bank;
use bank::*;
use std::sync::Arc;
use temperd::*;
use temperd_execution::actor::{Ctx as Inner, Shared};
use temperd_ownership::{Activation, Process};
use temperd_storage::Config;
use temperd_storage::db::LocalDisk;
use temperd_storage::local::{LocalActors, Slot};

#[actor(name = "account", handles(Deposit))]
struct Account;
impl Actor for Account {
    async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self)
    }
}
impl Handler<Deposit> for Account {
    async fn handle(&mut self, m: Deposit, _: &mut Ctx<Self>) -> Result<Balance> {
        Ok(Balance { amount: m.amount })
    }
}

#[derive(Clone, PartialEq, prost::Message)]
struct Limited {}
impl prost::Name for Limited {
    const NAME: &'static str = "Limited";
    const PACKAGE: &'static str = "bank";
}
impl Message for Limited {
    type Reply = Empty;
    const LIMIT: Option<std::time::Duration> = Some(std::time::Duration::from_millis(250));
}

#[actor(name = "limited", handles(Limited, Response<Limited>))]
struct LimitedActor;
impl Actor for LimitedActor {
    async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self)
    }
}
impl Handler<Limited> for LimitedActor {
    async fn handle(&mut self, _: Limited, _: &mut Ctx<Self>) -> Result<Empty> {
        Ok(Empty {})
    }
}
impl Handler<Response<Limited>> for LimitedActor {
    async fn handle(&mut self, _: Response<Limited>, _: &mut Ctx<Self>) -> Result<()> {
        Ok(())
    }
}

#[derive(Debug)]
struct Payments(&'static str);
#[derive(Debug)]
struct NeverProvided;

/// A real database, in a folder of its own under the build's scratch space.
struct Bed {
    root: std::path::PathBuf,
    local: LocalActors,
}
impl Bed {
    fn new(name: &str) -> Self {
        let root = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("ctx-{name}-{}", std::process::id()));
        let local = LocalActors::new(LocalDisk::real(), root.to_str().unwrap(), Config::default());
        let activation = Activation {
            actor: "account/1".into(),
            holder: Process { node: 1, boot: 1 },
            epoch: 1,
        };
        local.install(&activation, None, &[], 0).unwrap();
        Self { root, local }
    }
    fn slot(&self) -> Arc<Slot> {
        self.local.slot("account/1").unwrap()
    }
}
impl Drop for Bed {
    fn drop(&mut self) {
        self.local.close_all();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn provided() -> Shared {
    let mut deps = Deps::default();
    deps.provide(Payments("fake"));
    Arc::new(deps)
}

#[test]
fn now_and_dep_read_executions_context() {
    let bed = Bed::new("fields");
    let inner = Inner::handler(
        "account/1".into(),
        1,
        bed.slot(),
        1_234,
        provided(),
        Arc::default(),
    );
    let ctx = Ctx::<Account>::for_handler(inner);
    assert_eq!(ctx.now(), Timestamp(1_234));
    assert_eq!(ctx.dep::<Payments>().unwrap().0, "fake");
    assert!(
        ctx.dep::<NeverProvided>()
            .unwrap_err()
            .contains("NeverProvided")
    );
}

#[test]
fn a_node_that_provided_nothing_fails_only_the_handler_that_asks() {
    let bed = Bed::new("nothing");
    let inner = Inner::handler(
        "account/1".into(),
        1,
        bed.slot(),
        0,
        Arc::new(()),
        Arc::default(),
    );
    let ctx = Ctx::<Account>::for_handler(inner);
    assert!(ctx.dep::<Payments>().unwrap_err().contains("Payments"));
}

#[test]
fn activate_reads_the_same_fields_and_its_send_fails() {
    let bed = Bed::new("activate");
    let inner = Inner::hook(
        "account/1".into(),
        1,
        bed.slot(),
        7,
        provided(),
        Arc::default(),
    );
    let mut ctx = Ctx::<Account>::for_activate(inner);
    assert_eq!(ctx.now(), Timestamp(7));
    assert_eq!(ctx.dep::<Payments>().unwrap().0, "fake");
    let target = ctx.actor::<Account>("2");
    assert!(ctx.send(target, Deposit { amount: 1 }).is_err());
    assert!(ctx.into_inner().take_sends().is_empty());
}

#[test]
fn a_handlers_send_reaches_executions_context() {
    let bed = Bed::new("send");
    let inner = Inner::handler(
        "account/1".into(),
        1,
        bed.slot(),
        0,
        Arc::new(()),
        Arc::default(),
    );
    let mut ctx = Ctx::<Account>::for_handler(inner);
    let target = ctx.actor::<Account>("2");
    ctx.send(target, Deposit { amount: 1 }).unwrap();
    let sends = ctx.into_inner().take_sends();
    assert_eq!(sends.len(), 1);
    assert_eq!(sends[0].to, "account/2");
    assert_eq!((sends[0].limit_ms, sends[0].kept.as_ref()), (None, None));
}

#[test]
fn a_messages_limit_leaves_with_a_send_and_with_a_request() {
    let bed = Bed::new("limit");
    let inner = Inner::handler(
        "account/1".into(),
        1,
        bed.slot(),
        0,
        Arc::new(()),
        Arc::default(),
    );
    let mut ctx = Ctx::<LimitedActor>::for_handler(inner);
    let target = ctx.actor::<LimitedActor>("2");
    ctx.send(target.clone(), Limited {}).unwrap();
    ctx.request(target, "label", Limited {}).unwrap();
    let sends = ctx.into_inner().take_sends();
    assert_eq!(sends.len(), 2);
    assert_eq!(
        (sends[0].limit_ms, sends[1].limit_ms),
        (Some(250), Some(250))
    );
    assert_eq!(sends[0].kept, None);
    assert!(sends[1].kept.is_some());
}

#[test]
fn a_request_in_activate_fails_and_nothing_leaves() {
    let bed = Bed::new("request-activate");
    let inner = Inner::hook(
        "account/1".into(),
        1,
        bed.slot(),
        0,
        Arc::new(()),
        Arc::default(),
    );
    let mut ctx = Ctx::<LimitedActor>::for_activate(inner);
    let target = ctx.actor::<LimitedActor>("2");
    assert!(ctx.request(target, "label", Limited {}).is_err());
    assert!(ctx.into_inner().take_sends().is_empty());
}

#[test]
fn a_send_to_a_type_this_node_did_not_register_fails_at_the_send() {
    let bed = Bed::new("unregistered");
    let shared = Builder::default()
        .register::<Account>()
        .into_shared()
        .unwrap();
    let inner = Inner::handler("account/1".into(), 1, bed.slot(), 0, shared, Arc::default());
    let mut ctx = Ctx::<LimitedActor>::for_handler(inner);
    let target = ctx.actor::<LimitedActor>("2");
    let error = ctx.send(target, Limited {}).unwrap_err();
    assert_eq!(error, "this node did not register limited");
    assert!(ctx.into_inner().take_sends().is_empty());
}

#[test]
fn an_address_over_the_limit_fails_at_the_send() {
    let bed = Bed::new("long");
    let inner = Inner::handler(
        "account/1".into(),
        1,
        bed.slot(),
        0,
        Arc::new(()),
        Arc::default(),
    );
    let mut ctx = Ctx::<Account>::for_handler(inner);
    let target = ctx.actor::<Account>(&"k".repeat(MAX_ADDRESS_BYTES));
    assert!(ctx.send(target, Deposit { amount: 1 }).is_err());
}
