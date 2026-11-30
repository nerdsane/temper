// The design's plain context would let this through: a helper for any actor that makes a request.
#[path = "../bank/mod.rs"]
mod bank;
use bank::*;
use temperd::*;

#[actor(name = "account", handles(Credit))]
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

fn helper<A: Actor>(ctx: &mut Ctx<A>, to: ActorRef<Account>) -> Result {
    ctx.request(to, "t7", Credit::default())
}
fn main() {}
