// The list has a Response for one message, and the request is for another.
#[path = "../bank/mod.rs"]
mod bank;
use bank::*;
use temperd::*;

#[actor(name = "account", handles(Deposit, Credit, Response<Credit>, Transfer))]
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
impl Handler<Credit> for Account {
    async fn handle(&mut self, m: Credit, _: &mut Ctx<Self>) -> Result<Credited> {
        Ok(Credited { transfer_id: m.transfer_id })
    }
}

impl Handler<Response<Credit>> for Account {
    async fn handle(&mut self, _: Response<Credit>, _: &mut Ctx<Self>) -> Result<()> {
        Ok(())
    }
}
impl Handler<Transfer> for Account {
    async fn handle(&mut self, m: Transfer, ctx: &mut Ctx<Self>) -> Result<Empty> {
        let to = ctx.actor::<Account>(&m.to);
        ctx.request(to, "t7", Deposit::default())?;
        Ok(Empty {})
    }
}
fn main() {}
