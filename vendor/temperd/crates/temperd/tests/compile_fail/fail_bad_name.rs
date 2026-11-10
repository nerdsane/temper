// A name that would make addresses ambiguous.
#[path = "../bank/mod.rs"]
mod bank;
use bank::*;
use temperd::*;

#[actor(name = "bank/account", handles(Deposit))]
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

fn main() {}
