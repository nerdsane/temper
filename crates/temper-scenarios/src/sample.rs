//! A small actor for the simulator's own scenarios. It lives only here.
//!
//! A request is one line of text. `add 7` writes two rows, which only ever exist together.
//! `read` lists what it finds, and `epoch` says its holder's epoch. `relay 7 x` does what `add` does
//! and sends `x` an `add 7`. `fail 7` does what `add` does, then sets a timer, sends a message and
//! returns an error, so none of it may ever show. `timed 7` does what `add` does and sets a timer
//! named for the write, due soon, in one successful run, and its row says so. `bulk 7 40` writes 40
//! such pairs from 7 on, large enough to span many pages. `timer t 5000 2 1` sets timer `t` due in
//! 5 s, with 2 retries, whose first run fails. `cancel t` cancels it. A run of a timer writes
//! `fired/<name>`.
use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};

pub const DOOMED_TIMER: &str = "doomed";
pub const DOOMED_ACTOR: &str = "doomed";
/// How long after its run a `timed` write's timer comes due.
const TIMED_DUE_IN_MS: u64 = 2_000;
/// What a row says if a timer was set with it.
pub const TIMED: &[u8] = b"timed";
/// How long a `bulk` write's values are.
const BULK_VALUE_BYTES: usize = 1_024;

/// The row a write leaves.
pub fn row_key(id: u64) -> Vec<u8> {
    format!("row/{id:016}").into_bytes()
}
/// The row that goes with it.
pub fn pair_key(id: u64) -> Vec<u8> {
    format!("pair/{id:016}").into_bytes()
}
/// The timer a `timed` write sets.
pub fn timed_timer(id: u64) -> String {
    format!("w{id}")
}
/// The IDs under a prefix of rows as this actor's keys write them.
pub fn ids(rows: &[(Vec<u8>, Vec<u8>)]) -> Vec<u64> {
    rows.iter()
        .filter_map(|(key, _)| std::str::from_utf8(key).ok()?.rsplit('/').next()?.parse().ok())
        .collect()
}
/// The number in `add 7`.
pub fn request_id(body: &[u8]) -> Option<u64> {
    std::str::from_utf8(body)
        .ok()?
        .split_ascii_whitespace()
        .nth(1)?
        .parse()
        .ok()
}
/// A request of the given kind.
pub fn request(kind: &str, id: u64) -> Vec<u8> {
    format!("{kind} {id}").into_bytes()
}

fn err(text: impl Into<String>) -> MachineError {
    MachineError(text.into())
}
fn put_both(txn: &mut impl Txn, id: u64) -> Result<(), MachineError> {
    put_pair(txn, id, b"1")
}
fn put_pair(txn: &mut impl Txn, id: u64, value: &[u8]) -> Result<(), MachineError> {
    txn.put(&row_key(id), value)?;
    txn.put(&pair_key(id), value)
}
fn seen(txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
    let text: Vec<String> = ids(&txn.list(b"row/")?).iter().map(u64::to_string).collect();
    Ok(text.join(" ").into_bytes())
}

/// The actor every conformance scenario runs.
#[derive(Debug, Default)]
pub struct Sample;

impl ActorMachine for Sample {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let text = std::str::from_utf8(request).map_err(|_| err("a request is text"))?;
        let words: Vec<&str> = text.split_ascii_whitespace().collect();
        let number = |at: usize| -> Result<u64, MachineError> {
            words
                .get(at)
                .and_then(|w| w.parse().ok())
                .ok_or_else(|| err(format!("bad request: {text}")))
        };
        match words.first().copied() {
            Some("add") => {
                put_both(txn, number(1)?)?;
                seen(txn)
            }
            Some("read") => seen(txn),
            Some("epoch") => Ok(txn.epoch().to_string().into_bytes()),
            Some("relay") => {
                let id = number(1)?;
                put_both(txn, id)?;
                let to = words.get(2).ok_or_else(|| err("a relay has a target"))?;
                txn.send(to, id, self::request("add", id));
                seen(txn)
            }
            Some("fail") => {
                let id = number(1)?;
                put_both(txn, id)?;
                txn.set_timer(DOOMED_TIMER, txn.now(), b"0", 0)?;
                txn.send(DOOMED_ACTOR, id, self::request("add", id));
                Err(err("this request always fails"))
            }
            Some("timed") => {
                let id = number(1)?;
                put_pair(txn, id, TIMED)?;
                txn.set_timer(&timed_timer(id), txn.now() + TIMED_DUE_IN_MS, &0_u64.to_be_bytes(), 8)?;
                seen(txn)
            }
            Some("bulk") => {
                let (first, count) = (number(1)?, number(2)?);
                for id in first..first.saturating_add(count) {
                    put_pair(txn, id, &[b'b'; BULK_VALUE_BYTES])?;
                }
                seen(txn)
            }
            Some("cancel") => {
                let name = words.get(1).ok_or_else(|| err("a timer has a name"))?;
                txn.cancel_timer(name)?;
                Ok(b"cancelled".to_vec())
            }
            Some("timer") => {
                let name = words.get(1).ok_or_else(|| err("a timer has a name"))?;
                let deadline = txn.now() + number(2)?;
                let retries = u32::try_from(number(3)?).map_err(|_| err("too many retries"))?;
                txn.set_timer(name, deadline, &number(4)?.to_be_bytes(), retries)?;
                Ok(b"set".to_vec())
            }
            _ => Err(err(format!("no such request: {text}"))),
        }
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        let fails = timer.payload.as_slice().try_into().map(u64::from_be_bytes).unwrap_or(0);
        if u64::from(timer.attempt) < fails {
            return Err(err("this run of the timer fails"));
        }
        txn.put(format!("fired/{}", timer.name).as_bytes(), &timer.attempt.to_be_bytes())
    }
}
