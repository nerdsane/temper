// A generic type, which cannot have one fixed name.
#[path = "../bank/mod.rs"]
mod bank;
use bank::*;
use temperd::*;

#[actor(name = "cache", handles(Deposit))]
struct Cache<T> {
    value: T,
}
fn main() {}
