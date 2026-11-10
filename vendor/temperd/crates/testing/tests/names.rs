//! What an actor's declared name means across runs (F2, F3, F4), what `activate` cannot do, what a handler reaches, and what an
//! author can keep in its rows.
mod common;
use common::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use temperd::*;
use temperd_testing::{TestCluster, TestError};

mod renamed {
    use super::*;
    /// The same declared name on another Rust type, in another module.
    #[actor(name = "account", state_version = 1, handles(Read, Deposit))]
    #[derive(Debug)]
    pub struct LedgerAccount {
        state: AccountState,
    }
    impl Actor for LedgerAccount {
        async fn activate(ctx: &mut Ctx<Self>) -> Result<Self> {
            Ok(Self {
                state: ctx.kv().get("state")?.unwrap_or_default(),
            })
        }
    }
    impl Handler<Read> for LedgerAccount {
        async fn handle(&mut self, _: Read, _: &mut Ctx<Self>) -> Result<AccountState> {
            Ok(self.state.clone())
        }
    }
    impl Handler<Deposit> for LedgerAccount {
        async fn handle(&mut self, msg: Deposit, ctx: &mut Ctx<Self>) -> Result<Balance> {
            self.state.balance += msg.amount;
            ctx.kv().put("state", &self.state)?;
            Ok(Balance {
                amount: self.state.balance,
            })
        }
    }
    /// The same code under another declared name.
    #[actor(name = "wallet", state_version = 1, handles(Read))]
    #[derive(Debug)]
    pub struct Wallet {
        state: AccountState,
    }
    impl Actor for Wallet {
        async fn activate(ctx: &mut Ctx<Self>) -> Result<Self> {
            Ok(Self {
                state: ctx.kv().get("state")?.unwrap_or_default(),
            })
        }
    }
    impl Handler<Read> for Wallet {
        async fn handle(&mut self, _: Read, _: &mut Ctx<Self>) -> Result<AccountState> {
            Ok(self.state.clone())
        }
    }
}
use renamed::{LedgerAccount, Wallet};

fn opened(seed: u64) -> TestCluster {
    let mut c = TestCluster::builder()
        .seed(seed)
        .register::<Account>()
        .provide(Arc::new(Seen::default()))
        .start()
        .unwrap();
    let one = c.actor::<Account>("1");
    c.call(1, &one, Deposit { amount: 100 }).unwrap();
    c.pass(std::time::Duration::from_secs(1));
    c
}

/// F2: renaming the Rust struct between two runs against one bucket leaves the actors and their state where they are.
#[test]
fn renaming_the_rust_struct_keeps_the_actors_and_their_state() {
    for seed in 0..6 {
        let mut c = opened(seed);
        c.new_release(TestCluster::builder().register::<LedgerAccount>())
            .unwrap();
        c.boot(1);
        c.boot(2);
        c.pass(std::time::Duration::from_secs(15));
        let one = c.actor::<LedgerAccount>("1");
        assert_eq!(one.address(), "account/1");
        let state = c.call(2, &one, Read {}).unwrap();
        assert_eq!(state.balance, 100, "seed {seed}");
    }
}

/// F3: two types with one name, and the start says so.
#[test]
fn two_types_with_one_name_stop_the_start() {
    let error = TestCluster::builder()
        .register::<Account>()
        .register::<LedgerAccount>()
        .start()
        .unwrap_err();
    assert!(
        matches!(&error, TestError::Start(StartError::TwoTypesOneName { name, .. }) if name == "account"),
        "{error}"
    );
}

mod clash {
    use super::*;
    /// Another Rust type under a name `Deposit` already has.
    #[derive(Clone, PartialEq, prost::Message)]
    pub struct Lookalike {}
    impl prost::Name for Lookalike {
        const NAME: &'static str = "Deposit";
        const PACKAGE: &'static str = "bank";
    }
    impl Message for Lookalike {
        type Reply = Empty;
    }
    #[actor(name = "clash", handles(Deposit, Lookalike))]
    #[derive(Debug)]
    pub struct Clashing;
    impl Actor for Clashing {
        async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
            Ok(Self)
        }
    }
    impl Handler<Deposit> for Clashing {
        async fn handle(&mut self, _: Deposit, _: &mut Ctx<Self>) -> Result<Balance> {
            Ok(Balance { amount: 0 })
        }
    }
    impl Handler<Lookalike> for Clashing {
        async fn handle(&mut self, _: Lookalike, _: &mut Ctx<Self>) -> Result<Empty> {
            Ok(Empty {})
        }
    }
}

/// F3's second case: two items with one name on one list.
#[test]
fn two_items_with_one_name_on_a_list_stop_the_start() {
    let error = TestCluster::builder()
        .register::<clash::Clashing>()
        .start()
        .unwrap_err();
    assert!(
        matches!(&error, TestError::Start(StartError::TwoItemsOneName { tag, .. }) if tag == "m:bank.Deposit"),
        "{error}"
    );
}

/// F4: changing a declared name puts the old actors out of reach, and their objects stay in the bucket.
#[test]
fn changing_a_declared_name_leaves_the_old_actors_out_of_reach_and_their_objects_there() {
    for seed in 0..6 {
        let mut c = opened(seed);
        c.new_release(TestCluster::builder().register::<Wallet>())
            .unwrap();
        c.boot(1);
        c.boot(2);
        c.pass(std::time::Duration::from_secs(15));
        let one = c.actor::<Wallet>("1");
        assert_eq!(one.address(), "wallet/1");
        assert_eq!(c.call(2, &one, Read {}).unwrap().balance, 0, "seed {seed}");
        let kept = c
            .sim()
            .stored_objects("actors/")
            .filter(|(key, _)| key.contains("account"))
            .count();
        assert!(kept > 0, "seed {seed}");
        let old = c.saved::<AccountState>("account/1", "state").unwrap();
        assert_eq!(old.balance, 100, "seed {seed}: still there");
    }
}

/// A type the new release dropped is a local error at the call, and nothing retries.
#[test]
fn a_call_to_a_type_this_cluster_did_not_register_is_refused_at_once() {
    let mut c = TestCluster::builder().register::<Wallet>().start().unwrap();
    let one = c.actor::<Account>("1");
    assert_eq!(
        c.call(1, &one, Read {}).unwrap_err(),
        CallError::NotRegistered("account".to_owned())
    );
}

/// What `activate` tried and what it heard.
#[derive(Debug, Default)]
struct Tried(std::sync::Mutex<Vec<String>>);

#[actor(name = "eager", handles(Deposit, Credit, Response<Credit>))]
#[derive(Debug)]
struct Eager;
impl Actor for Eager {
    async fn activate(ctx: &mut Ctx<Self>) -> Result<Self> {
        let tried = ctx.dep::<Tried>()?;
        let to = ctx.actor::<Self>("2");
        let credit = Credit {
            transfer_id: "t".into(),
            amount: 1,
        };
        let mut heard = vec![
            ctx.send(to.clone(), credit.clone()).unwrap_err(),
            ctx.request(to, "label", credit).unwrap_err(),
        ];
        heard.push(ctx.kv().put("state", &Empty {}).unwrap_err());
        tried.0.lock().unwrap().extend(heard);
        Ok(Self)
    }
}
impl Handler<Deposit> for Eager {
    async fn handle(&mut self, _: Deposit, _: &mut Ctx<Self>) -> Result<Balance> {
        Ok(Balance { amount: 0 })
    }
}
impl Handler<Credit> for Eager {
    async fn handle(&mut self, msg: Credit, _: &mut Ctx<Self>) -> Result<Credited> {
        Ok(Credited {
            transfer_id: msg.transfer_id,
        })
    }
}
impl Handler<Response<Credit>> for Eager {
    async fn handle(&mut self, _: Response<Credit>, _: &mut Ctx<Self>) -> Result<()> {
        Ok(())
    }
}

/// A send from `activate`: `send` and `request` return an error there, and nothing leaves.
#[test]
fn a_send_or_a_request_from_activate_is_an_error_and_nothing_leaves() {
    let mut c = TestCluster::builder()
        .register::<Eager>()
        .provide(Tried::default())
        .start()
        .unwrap();
    let one = c.actor::<Eager>("1");
    c.call(1, &one, Deposit { amount: 1 }).unwrap();
    c.pass(std::time::Duration::from_secs(1));
    assert_eq!(c.sim().sends.sent.len(), 1, "the call and nothing else");
    assert_eq!(c.request_counts().responses_sent, 0);
    assert_eq!(c.sim().activation(2, "eager/2"), None);
    assert!(c.sim().activation(1, "eager/1").is_some());
}

/// A fake client, which a test provides as an application provides the real one. It counts, and it gives way as a wait does.
#[derive(Debug, Default)]
struct Payments {
    charges: AtomicU64,
}
#[derive(Clone, PartialEq, prost::Message)]
struct Charge {}
impl prost::Name for Charge {
    const NAME: &'static str = "Charge";
    const PACKAGE: &'static str = "bank";
}
impl Message for Charge {
    type Reply = Balance;
}

#[actor(name = "shop", handles(Charge))]
#[derive(Debug)]
struct Shop {
    seen_at_start: u64,
}
impl Actor for Shop {
    async fn activate(ctx: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self {
            seen_at_start: ctx.dep::<Payments>()?.charges.load(Ordering::Relaxed),
        })
    }
}
impl Handler<Charge> for Shop {
    async fn handle(&mut self, _: Charge, ctx: &mut Ctx<Self>) -> Result<Balance> {
        let payments = ctx.dep::<Payments>()?;
        temperd_testing::bank::Outside.call().await;
        let done = payments.charges.fetch_add(1, Ordering::Relaxed) + 1;
        Ok(Balance {
            amount: i64::try_from(done + self.seen_at_start).unwrap(),
        })
    }
}

/// Provided values: `activate` and a handler both reach the fake, and it survives a wait inside a handler.
#[test]
fn a_provided_fake_reaches_activate_and_every_handler() {
    let mut c = TestCluster::builder()
        .register::<Shop>()
        .provide(Payments::default())
        .start()
        .unwrap();
    let shop = c.actor::<Shop>("1");
    assert_eq!(c.call(1, &shop, Charge {}).unwrap().amount, 1);
    assert_eq!(c.call(2, &shop, Charge {}).unwrap().amount, 2);
}

/// A value nobody provided surfaces at the first handler that asks, as a handler error, which is why a test should exercise each.
#[test]
fn a_value_nobody_provided_is_a_failure_at_the_first_handler_that_asks() {
    let mut c = TestCluster::builder().register::<Shop>().start().unwrap();
    let shop = c.actor::<Shop>("1");
    let error = c.call(1, &shop, Charge {}).unwrap_err();
    assert!(
        matches!(&error, CallError::NeverRan(NeverRan::Refused(_))),
        "activate asks first, so the load fails and no handler ran: {error:?}"
    );
}

/// Each cluster has its own fakes, which statics could not give it (decision 9).
#[test]
fn each_cluster_has_its_own_fake() {
    for _ in 0..2 {
        let mut c = TestCluster::builder()
            .register::<Shop>()
            .provide(Payments::default())
            .start()
            .unwrap();
        let shop = c.actor::<Shop>("1");
        assert_eq!(c.call(1, &shop, Charge {}).unwrap().amount, 1);
    }
}

#[actor(name = "writer", handles(Deposit))]
#[derive(Debug)]
struct Writer;
impl Actor for Writer {
    async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self)
    }
}
impl Handler<Deposit> for Writer {
    async fn handle(&mut self, msg: Deposit, ctx: &mut Ctx<Self>) -> Result<Balance> {
        for key in [
            "log/mine",
            "log/0",
            "blob/mine",
            "timer/mine",
            "timer/fired/mine",
        ] {
            ctx.kv().put(key, &msg)?;
        }
        Ok(Balance { amount: msg.amount })
    }
}

/// The audit keeps its test actor's rows under `log/`, `blob/` and `timer/`. An author's rows there are no concern of its.
#[test]
fn an_authors_rows_under_the_audits_prefixes_do_not_trouble_the_audit() {
    let mut c = TestCluster::builder().register::<Writer>().start().unwrap();
    let w = c.actor::<Writer>("1");
    c.call(1, &w, Deposit { amount: 7 }).unwrap();
    c.crash(1);
    c.boot(1);
    c.pass(std::time::Duration::from_secs(15));
    c.call(2, &w, Deposit { amount: 8 }).unwrap();
    let row = c.saved::<Deposit>("writer/1", "log/mine").unwrap();
    assert_eq!(row.amount, 8);
}

/// An actor address too long for a bucket key fails at a handler's send, and at a call, before anything leaves.
#[actor(name = "far", handles(Credit, Deposit, Response<Credit>))]
#[derive(Debug)]
struct Far;
impl Actor for Far {
    async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self)
    }
}
impl Handler<Credit> for Far {
    async fn handle(&mut self, msg: Credit, _: &mut Ctx<Self>) -> Result<Credited> {
        Ok(Credited {
            transfer_id: msg.transfer_id,
        })
    }
}
impl Handler<Response<Credit>> for Far {
    async fn handle(&mut self, _: Response<Credit>, _: &mut Ctx<Self>) -> Result<()> {
        Ok(())
    }
}
impl Handler<Deposit> for Far {
    async fn handle(&mut self, _: Deposit, ctx: &mut Ctx<Self>) -> Result<Balance> {
        let far = ctx.actor::<Self>(&"k".repeat(300));
        let credit = Credit {
            transfer_id: "t".into(),
            amount: 1,
        };
        let refused = ctx.send(far.clone(), credit.clone()).is_err();
        let refused_too = ctx.request(far, "label", credit).is_err();
        Ok(Balance {
            amount: i64::from(refused) + i64::from(refused_too),
        })
    }
}

/// A11, from a handler.
#[test]
fn an_address_over_the_limit_fails_at_a_handlers_send() {
    let mut c = TestCluster::builder().register::<Far>().start().unwrap();
    let far = c.actor::<Far>("1");
    assert_eq!(c.call(1, &far, Deposit { amount: 0 }).unwrap().amount, 2);
    c.settle();
    assert_eq!(c.request_counts().responses_sent, 0);
    assert_eq!(c.sim().sends.sent.len(), 1, "the call and nothing else");
}

mod no_payments_yet {
    use super::*;
    /// An actor that reads its fake only in one handler.
    #[actor(name = "till", handles(Charge))]
    #[derive(Debug)]
    pub struct Till;
    impl Actor for Till {
        async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
            Ok(Self)
        }
    }
    impl Handler<Charge> for Till {
        async fn handle(&mut self, _: Charge, ctx: &mut Ctx<Self>) -> Result<Balance> {
            ctx.dep::<Payments>()?;
            Ok(Balance { amount: 0 })
        }
    }
}

/// With no `activate` in the way, it is a handler's failure, which names the type.
#[test]
fn a_value_nobody_provided_fails_the_handler_and_says_which() {
    let mut c = TestCluster::builder()
        .register::<no_payments_yet::Till>()
        .start()
        .unwrap();
    let till = c.actor::<no_payments_yet::Till>("1");
    let error = c.call(1, &till, Charge {}).unwrap_err();
    assert!(
        matches!(&error, CallError::Handler(text) if text.contains("Payments")),
        "{error:?}"
    );
}
