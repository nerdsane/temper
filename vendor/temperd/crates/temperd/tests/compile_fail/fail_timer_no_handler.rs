// A timer with no handler.
#[path = "../bank/mod.rs"]
mod bank;
use bank::*;
use temperd::*;

#[actor(name = "account", handles(Transfer))]
struct Account;
impl Actor for Account {
    async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self)
    }
}

impl Handler<Transfer> for Account {
    async fn handle(&mut self, m: Transfer, ctx: &mut Ctx<Self>) -> Result<Empty> {
        ctx.set_timer(&m.id, ctx.now(), RetryCredit::default(), 3)?;
        Ok(Empty {})
    }
}
fn main() {}
