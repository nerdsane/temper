// A request with no handler for its Response.
#[path = "../bank/mod.rs"]
mod bank;
use bank::*;
use temperd::*;

#[actor(name = "account", handles(Credit, Transfer))]
struct Account;
impl Actor for Account {
    async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self)
    }
}
impl Handler<Credit> for Account {
    async fn handle(&mut self, m: Credit, _: &mut Ctx<Self>) -> Result<Credited> {
        Ok(Credited { transfer_id: m.transfer_id })
    }
}

impl Handler<Transfer> for Account {
    async fn handle(&mut self, m: Transfer, ctx: &mut Ctx<Self>) -> Result<Empty> {
        let to = ctx.actor::<Account>(&m.to);
        ctx.request(to, "t7", Credit::default())?;
        Ok(Empty {})
    }
}
fn main() {}
