// A handler returning a different type from the one its message declares.
#[path = "../bank/mod.rs"]
mod bank;
use bank::*;
use temperd::*;

#[actor(name = "account", handles(Deposit))]
struct Account;
impl Actor for Account {
    async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self)
    }
}

impl Handler<Deposit> for Account {
    async fn handle(&mut self, _: Deposit, _: &mut Ctx<Self>) -> Result<Credited> {
        Ok(Credited::default())
    }
}
fn main() {}
