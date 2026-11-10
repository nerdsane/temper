// A request to another actor type, and a helper generic over actors with one bound for each Response and timer it uses.
#[path = "../bank/mod.rs"]
mod bank;
use bank::*;
use temperd::*;

#[actor(name = "ledger", handles(Credit))]
struct Ledger;
impl Actor for Ledger {
    async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self)
    }
}
impl Handler<Credit> for Ledger {
    async fn handle(&mut self, m: Credit, _: &mut Ctx<Self>) -> Result<Credited> {
        Ok(Credited { transfer_id: m.transfer_id })
    }
}

#[actor(name = "account", handles(Transfer, Response<Credit>, Timer<RetryCredit>))]
struct Account;
impl Actor for Account {
    async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self)
    }
}
impl Handler<Transfer> for Account {
    async fn handle(&mut self, m: Transfer, ctx: &mut Ctx<Self>) -> Result<Empty> {
        ask(ctx, &m.id, &m.to)?;
        Ok(Empty {})
    }
}
impl Handler<Response<Credit>> for Account {
    async fn handle(&mut self, _: Response<Credit>, _: &mut Ctx<Self>) -> Result<()> {
        Ok(())
    }
}
impl Handler<Timer<RetryCredit>> for Account {
    async fn handle(&mut self, _: Timer<RetryCredit>, _: &mut Ctx<Self>) -> Result<()> {
        Ok(())
    }
}

fn ask<A>(ctx: &mut Ctx<A>, id: &str, to: &str) -> Result
where
    A: Accepts<Response<Credit>> + Accepts<Timer<RetryCredit>>,
{
    let ledger = ctx.actor::<Ledger>(to);
    ctx.request(ledger, id, Credit::default())?;
    ctx.set_timer(id, ctx.now(), RetryCredit::default(), 3)
}

fn main() {}
