// A handler written and left off the list, and something sends to it.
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
    async fn handle(&mut self, m: Deposit, _: &mut Ctx<Self>) -> Result<Balance> {
        Ok(Balance { amount: m.amount })
    }
}
impl Handler<Credit> for Account {
    async fn handle(&mut self, m: Credit, _: &mut Ctx<Self>) -> Result<Credited> {
        Ok(Credited { transfer_id: m.transfer_id })
    }
}

async fn call(account: ActorRef<Account>) {
    let _ = account.send(Credit::default()).await;
}
fn main() {}
