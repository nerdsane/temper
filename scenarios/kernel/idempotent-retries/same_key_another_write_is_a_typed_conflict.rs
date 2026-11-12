//! covers = ["S-COMMIT-03"]
//! route = "dst"
//!
//! One key with another action, other params or another principal is a typed conflict, never the first receipt,
//! and it writes nothing: keys compared without action, params or principal let one write take another's answer
//! (L2-059, audit finding 21), and a keyed reply must not answer another principal (upstream lead 9). The same
//! params in another order are the same write, since what is compared is the params as resolved. Under the
//! seed's faults, of the writes sent under one key, one at most gets a receipt, and a write told it conflicts
//! never gets one later.
use super::accounts::{
    LogView, Rule, Script, alice, asked_write, bob, body_of, int, money, plain, request_of, script_then_faults,
};
use crate::Ending;
use std::collections::{BTreeMap, BTreeSet};
use temper_ir::kinds::principal::Principal;
use temper_ir::values::Value;
use temper_kernel::commit::{MoveReply, MoveRequest, RefusedFor};
use temper_sim::{Event, Failure, Request, Schedule};

const ACCOUNT: &str = "contested";
const ACCOUNTS: [&str; 2] = ["contested", "contested-too"];
/// How many keys the seed's writes fight over.
const KEYS: usize = 6;

/// What one write is, beside its key, as it is compared.
fn write_of(request: &MoveRequest) -> String {
    let mut input = request.input.clone();
    input.sort_by(|one, two| one.0.cmp(&two.0));
    format!("{} {input:?} {:?}", request.action.as_str(), request.principal)
}

#[derive(Debug, Default)]
struct OneWritePerKey {
    /// The write each key on each actor gave a receipt to.
    winner: BTreeMap<(String, String), String>,
    told: BTreeSet<(String, String, String)>,
}
impl Rule for OneWritePerKey {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        view.one_commit_per_key()
    }
    fn heard(&mut self, event: &Event) -> Result<(), String> {
        let Event::Answered { actor, body, reply, .. } = event else {
            return Ok(());
        };
        let Some(asked) = asked_write(body) else {
            return Ok(());
        };
        let write = write_of(&asked);
        let at = (actor.clone(), asked.key.clone());
        let told = (actor.clone(), asked.key.clone(), write.clone());
        let reply = MoveReply::from_bytes(reply).map_err(|why| format!("{actor}'s reply does not read: {why:?}"))?;
        match reply {
            MoveReply::Applied { .. } | MoveReply::Replayed { .. } => {
                if self.told.contains(&told) {
                    return Err(format!("{at:?}: {write} was told it conflicts, and then got a receipt"));
                }
                let winner = self.winner.entry(at.clone()).or_insert_with(|| write.clone());
                if *winner != write {
                    return Err(format!("{at:?}: {write} got a receipt, and so did {winner}"));
                }
            }
            MoveReply::Refused {
                reason: RefusedFor::KeyConflict,
            } => {
                if self.winner.get(&at) == Some(&write) {
                    return Err(format!("{at:?}: a repeat of {write} was told it conflicts"));
                }
                self.told.insert(told);
            }
            // A move that stopped before its key was looked up says nothing of who won its key.
            MoveReply::Refused { .. } | MoveReply::BeforeItsKey { .. } => {}
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        let account = ACCOUNTS[rng.choose(ACCOUNTS.len())];
        let key = format!("fought-over-{}", rng.choose(KEYS));
        let write = match rng.choose(4) {
            0 => money("Deposit", account, &key, 5),
            1 => money("Withdraw", account, &key, 5),
            2 => money("Deposit", account, &key, 6),
            _ => with_principal(money("Deposit", account, &key, 5), bob()),
        };
        Some(request_of(&write))
    }
}

fn with_principal(request: MoveRequest, principal: Principal) -> MoveRequest {
    MoveRequest { principal, ..request }
}

fn script(run: &mut Script<'_, OneWritePerKey>) -> Result<(), Failure> {
    for account in ACCOUNTS {
        let open = body_of(&plain("Open", account, "open"));
        run.expect("a first move", (1, account), &open, &MoveReply::Applied { position: 0 })?;
    }
    let first = money("Deposit", ACCOUNT, "pay", 5);
    let at_one = MoveReply::Applied { position: 1 };
    run.expect("a first attempt", (1, ACCOUNT), &body_of(&first), &at_one)?;

    let conflict = MoveReply::Refused {
        reason: RefusedFor::KeyConflict,
    };
    let others = [
        ("another action", money("Withdraw", ACCOUNT, "pay", 5)),
        ("other params", money("Deposit", ACCOUNT, "pay", 6)),
        ("another principal", with_principal(first.clone(), bob())),
        (
            "another action, as another principal",
            with_principal(money("Withdraw", ACCOUNT, "pay", 5), bob()),
        ),
    ];
    for (differs, other) in &others {
        run.expect(
            &format!("one key with {differs}"),
            (2, ACCOUNT),
            &body_of(other),
            &conflict,
        )?;
        let log = run.log(ACCOUNT)?;
        run.require(log.commits.len() == 2, || {
            format!("one key with {differs} left {} commits", log.commits.len())
        })?;
    }

    let mut reordered = first.clone();
    reordered.input.reverse();
    let replayed = MoveReply::Replayed { position: 1 };
    run.expect(
        "the same params in another order",
        (3, ACCOUNT),
        &body_of(&reordered),
        &replayed,
    )?;
    run.expect("the first write again", (1, ACCOUNT), &body_of(&first), &replayed)?;
    let log = run.log(ACCOUNT)?;
    let balance: Option<&Value> = log.field("balance");
    run.require(log.commits.len() == 2 && balance == Some(&int(5)), || {
        format!(
            "after every conflict, {} commits and a balance of {balance:?}",
            log.commits.len()
        )
    })?;
    let holder_of_first = log.commit_at(1).map(|commit| commit.principal.clone());
    run.require(holder_of_first == Some(alice()), || {
        format!("the commit under the key ran as {holder_of_first:?}")
    })
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, OneWritePerKey::default(), script)
}
