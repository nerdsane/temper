// A type on the list that is not a message.
#[path = "../bank/mod.rs"]
mod bank;
use bank::*;
use temperd::*;

#[derive(Clone, PartialEq, prost::Message)]
struct Plain {}
#[actor(name = "account", handles(Plain))]
struct Account;
impl Actor for Account {
    async fn activate(_: &mut Ctx<Self>) -> Result<Self> {
        Ok(Self)
    }
}

fn main() {}
