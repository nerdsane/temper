// The design's example with the plan's fixes. It compiles, and its handlers are the ones an author would copy.
#[path = "../bank/mod.rs"]
mod bank;
use bank::*;
use std::time::Duration;
use temperd::*;

#[actor(name = "account", state_version = 1, handles(Deposit, Transfer, Credit, Response<Credit>, Timer<RetryCredit>))]
struct Account {
    state: AccountState,
}

impl Actor for Account {
    async fn activate(ctx: &mut Ctx<Self>) -> Result<Self> {
        Ok(Account { state: ctx.kv().get("state")?.unwrap_or_default() })
    }
}

impl Handler<Deposit> for Account {
    async fn handle(&mut self, msg: Deposit, ctx: &mut Ctx<Self>) -> Result<Balance> {
        self.state.balance += msg.amount;
        ctx.kv().put("state", &self.state)?;
        Ok(Balance { amount: self.state.balance })
    }
}

impl Handler<Transfer> for Account {
    // A client retries this only after never-ran, or this handler recognises msg.id as Credit does.
    async fn handle(&mut self, msg: Transfer, ctx: &mut Ctx<Self>) -> Result<Empty> {
        self.state.balance -= msg.amount;
        self.state.pending.insert(msg.id.clone(), msg.amount);
        ctx.kv().put("state", &self.state)?;
        let to = ctx.actor::<Account>(&msg.to);
        ctx.request(to, &msg.id, Credit { transfer_id: msg.id.clone(), amount: msg.amount })?;
        let retry = RetryCredit { transfer_id: msg.id.clone(), to: msg.to };
        ctx.set_timer(&msg.id, ctx.now() + Duration::from_secs(30), retry, 3)?;
        Ok(Empty {})
    }
}

impl Handler<Credit> for Account {
    async fn handle(&mut self, msg: Credit, ctx: &mut Ctx<Self>) -> Result<Credited> {
        if self.state.applied.insert(msg.transfer_id.clone(), true).is_none() {
            self.state.balance += msg.amount;
            ctx.kv().put("state", &self.state)?;
        }
        Ok(Credited { transfer_id: msg.transfer_id })
    }
}

impl Handler<Response<Credit>> for Account {
    async fn handle(&mut self, response: Response<Credit>, ctx: &mut Ctx<Self>) -> Result<()> {
        if let Ok(done) = response.result {
            self.state.pending.remove(&done.transfer_id);
            ctx.kv().put("state", &self.state)?;
            ctx.cancel_timer(&done.transfer_id)?;
        }
        Ok(())
    }
}

impl Handler<Timer<RetryCredit>> for Account {
    async fn handle(&mut self, timer: Timer<RetryCredit>, ctx: &mut Ctx<Self>) -> Result<()> {
        let id = timer.payload.transfer_id.clone();
        if let Some(amount) = self.state.pending.get(&id).copied() {
            let to = ctx.actor::<Account>(&timer.payload.to);
            ctx.request(to, &id, Credit { transfer_id: id.clone(), amount })?;
            let retry = RetryCredit { transfer_id: id.clone(), to: timer.payload.to };
            ctx.set_timer(&id, ctx.now() + Duration::from_secs(30), retry, 3)?;
        }
        Ok(())
    }
}

// Application code on any node, with what the code needs before it can start.
async fn application(system: System) -> std::result::Result<Empty, CallError> {
    let reply: Empty = system.actor::<Account>("1").send(Transfer { id: "t7".into(), to: "2".into(), amount: 10 }).await?;
    let _: Balance = system.actor::<Account>("1").send(Deposit { amount: 1 }).retrying().timeout(Duration::from_secs(1)).await?;
    Ok(reply)
}

// The runtime's threads move a handler's future between polls.
fn must_be_send<T: Send>(_: &T) {}
fn futures_are_send(account: &mut Account, ctx: &mut Ctx<Account>, system: System) {
    must_be_send(&account.dispatch("m:bank.Credit", Incoming::Body(&[]), ctx));
    must_be_send(&application(system));
}

fn main() {
    let _ = (futures_are_send, application);
    let builder = System::builder().provide(7_u32).register::<Account>();
    builder.check().unwrap();
    assert_eq!(builder.state_versions().get("account"), Some(&1));
}
