//! covers = ["S-COMMIT-03"]
//! route = "dst"
//!
//! A write with no key is refused with a typed reason, so every unknown outcome stays settleable by a repeat. A
//! key past the byte bound is refused like a missing one, counted in bytes. Below that bound a key is the
//! caller's: no minimum and no alphabet, since the site sends short punctuated keys such as `run:<run>`. Refused,
//! it writes nothing, and under the seed's faults no commit of a request ever holds a key it should not.
use super::accounts::{LogView, Rule, Script, Writes, body_of, int, money, plain, request_of, script_then_faults};
use crate::Ending;
use temper_ir::limits::IDEMPOTENCY_KEY;
use temper_kernel::commit::{CommitKey, MoveReply, RefusedFor};
use temper_sim::{Failure, Request, Schedule};

const ACCOUNT: &str = "unkeyed";
/// A letter that takes two bytes, so that a key's length in letters can pass where its bytes do not.
const TWO_BYTES: char = 'é';

fn key_limit() -> usize {
    usize::try_from(IDEMPOTENCY_KEY.value().0).expect("a key's length is small")
}

fn too_long() -> String {
    "x".repeat(key_limit() + 1)
}

#[derive(Debug, Default)]
struct KeyedOnly {
    writes: Writes,
}
impl Rule for KeyedOnly {
    fn view(&mut self, view: &LogView) -> Result<(), String> {
        for commit in &view.commits {
            if let CommitKey::Caller(key) = &commit.key
                && (key.is_empty() || key.len() > key_limit())
            {
                return Err(format!(
                    "{}: it commits under a key of {} bytes",
                    view.at(commit),
                    key.len()
                ));
            }
        }
        Ok(())
    }
    fn next(&mut self, rng: &mut Schedule) -> Option<Request> {
        Some(self.writes.next(rng, |rng, made| {
            let key = match rng.choose(3) {
                0 => String::new(),
                1 => too_long(),
                _ => format!("run:{made}"),
            };
            request_of(&money("Deposit", ACCOUNT, &key, 1))
        }))
    }
}

fn script(run: &mut Script<'_, KeyedOnly>) -> Result<(), Failure> {
    let open = body_of(&plain("Open", ACCOUNT, "open"));
    run.expect("a first move", (1, ACCOUNT), &open, &MoveReply::Applied { position: 0 })?;
    let no_key = MoveReply::Refused {
        reason: RefusedFor::NoKey,
    };
    let refused = [
        ("no key", String::new()),
        ("a key past the bound", too_long()),
        (
            "a key past the bound in bytes alone",
            TWO_BYTES.to_string().repeat(key_limit() / 2 + 1),
        ),
    ];
    for (what, key) in &refused {
        run.expect(
            what,
            (1, ACCOUNT),
            &body_of(&money("Deposit", ACCOUNT, key, 5)),
            &no_key,
        )?;
        let log = run.log(ACCOUNT)?;
        run.require(log.commits.len() == 1, || {
            format!("{what} left {} commits", log.commits.len())
        })?;
    }
    let taken = ["x", "run:42", "run:42/step 3?é=1 #", &"y".repeat(key_limit())];
    let mut position = 1;
    for key in taken {
        let applied = MoveReply::Applied { position };
        run.expect(
            &format!("the key {key:?}"),
            (1, ACCOUNT),
            &body_of(&money("Deposit", ACCOUNT, key, 5)),
            &applied,
        )?;
        position += 1;
    }
    let log = run.log(ACCOUNT)?;
    run.require(log.field("balance") == Some(&int(20)), || {
        format!("four keyed deposits of 5 left a balance of {:?}", log.field("balance"))
    })
}

pub fn run(seed: u64) -> Ending {
    script_then_faults(seed, KeyedOnly::default(), script)
}
