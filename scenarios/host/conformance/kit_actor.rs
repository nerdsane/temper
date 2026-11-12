//! The kit's actor. S-LOG-06's scenarios are about the host, so they run a sample machine that asks the
//! seam for one thing at a time, which the real machine, by design, never does. It sits with the host's
//! other samples because only the sample folders hold a machine that is not the real one.
use crate::sample::{Sample, ids, pair_key, request, row_key};
use std::collections::BTreeMap;
use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};

/// The timer that sends what a commit kept to send, until its receiver says it has it.
const OUTBOX_TIMER: &str = "outbox";
const OUTBOX_PREFIX: &[u8] = b"outbox/";
const OUTBOX_RESEND_MS: u64 = 2_000;
/// Enough that no scenario here sees a kept message's timer give up.
const OUTBOX_RETRIES: u32 = 8;
/// A receiver's word that it has a message is a message, and needs a number of its own.
const ACK_OF: u64 = 1 << 60;

/// The kit's actor: what the simulator's sample does, and:
/// - `pointer 7`, which sets the row the start hook reads of the app's pointer;
/// - `fill 0 5000`, which writes that many rows in one transaction, and `fill_both 0 5000`, which writes each
///   with its pair, for a run whose other actors write pairs too;
/// - `spread 7 3000`, which writes that many empty spots, and `mark 7 10`, which fills one. A spot keeps its
///   size, so a mark changes only its own page and a file of one mark does not carry another along;
/// - `numbered 7 x`, which sends `x` a message naming the position this commit fills and the write;
/// - `kept 7 x me`, which sends `x` the message `arrive 7 me` the way the seam asks: the message is also
///   a row of the commit, and a timer in the commit keeps sending it from there, on whichever holder has
///   that row, until `x` answers with `ack for 7`.
#[derive(Debug, Default)]
pub struct KitActor(Sample);
impl ActorMachine for KitActor {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let text = String::from_utf8_lossy(request);
        let words: Vec<&str> = text.split_ascii_whitespace().collect();
        let number = |word: &str| word.parse().map_err(|_| MachineError(format!("bad request: {text}")));
        match words[..] {
            ["spread", _, spots] => {
                for spot in 0..number(spots)? {
                    txn.put(&spot_key(spot), &spot_value(EMPTY_SPOT))?;
                }
                Ok(b"spread".to_vec())
            }
            ["mark", id, spot] => {
                txn.put(&spot_key(number(spot)?), &spot_value(number(id)?))?;
                Ok(b"marked".to_vec())
            }
            ["numbered", id, to] => {
                let id: u64 = number(id)?;
                let position = txn.list(b"row/", b"", usize::MAX)?.len();
                write_both(txn, id)?;
                txn.send(to, id, format!("position {id} {position}").into_bytes())?;
                self.0.handle(&self::request("read", id), txn)
            }
            ["position", id, position] => {
                txn.put(format!("named/{position}").as_bytes(), id.as_bytes())?;
                Ok(b"named".to_vec())
            }
            ["kept", id, to, me] => {
                let id: u64 = number(id)?;
                write_both(txn, id)?;
                keep_message(txn, id, to, me)?;
                txn.send(to, id, arrive(id, me))?;
                self.0.handle(&self::request("read", id), txn)
            }
            ["arrive", id, from] => {
                let id: u64 = number(id)?;
                write_both(txn, id)?;
                txn.send(from, ACK_OF + id, format!("ack for {id}").into_bytes())?;
                Ok(b"arrived".to_vec())
            }
            ["ack", "for", id] => {
                txn.delete(format!("outbox/{:016}", number(id)?).as_bytes())?;
                if txn.list(OUTBOX_PREFIX, b"", usize::MAX)?.is_empty() {
                    txn.cancel_timer(OUTBOX_TIMER)?;
                }
                Ok(b"acked".to_vec())
            }
            ["pointer", value] => {
                txn.put(b"pointer", value.as_bytes())?;
                Ok(b"set".to_vec())
            }
            ["fill", from, to] => {
                for id in number(from)?..number(to)? {
                    txn.put(&row_key(id), b"1")?;
                }
                Ok(b"filled".to_vec())
            }
            ["fill_both", from, to] => {
                for id in number(from)?..number(to)? {
                    write_both(txn, id)?;
                }
                Ok(b"filled".to_vec())
            }
            _ => self.0.handle(request, txn),
        }
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        if timer.name == OUTBOX_TIMER {
            let kept_messages = txn.list(OUTBOX_PREFIX, b"", usize::MAX)?;
            let any = !kept_messages.is_empty();
            for (key, kept) in kept_messages {
                let id = ids(&[(key.clone(), vec![])]).first().copied();
                let kept = String::from_utf8_lossy(&kept).into_owned();
                let (Some(id), Some((to, me))) = (id, kept.split_once(' ')) else {
                    return Err(MachineError(format!("a message kept under {key:?} as {kept:?}")));
                };
                txn.send(to, id, arrive(id, me))?;
            }
            if any {
                let resend_at = txn.now() + OUTBOX_RESEND_MS;
                txn.set_timer(OUTBOX_TIMER, resend_at, &0_u64.to_be_bytes(), OUTBOX_RETRIES)?;
            }
        }
        self.0.on_timer(timer, txn)
    }
}
const EMPTY_SPOT: u64 = 0;
pub const SPOTS_PREFIX: &[u8] = b"spot/";
fn spot_key(spot: u64) -> Vec<u8> {
    format!("spot/{spot:08}").into_bytes()
}
fn spot_value(id: u64) -> Vec<u8> {
    format!("{id:016}").into_bytes()
}
/// The writes these rows of spots hold, by spot.
pub fn marks(rows: &[(Vec<u8>, Vec<u8>)]) -> BTreeMap<u64, u64> {
    let number = |bytes: &[u8]| String::from_utf8_lossy(bytes).parse::<u64>().ok();
    rows.iter()
        .filter_map(|(key, value)| {
            let spot = number(key.strip_prefix(SPOTS_PREFIX)?)?;
            Some((spot, number(value).filter(|id| *id != EMPTY_SPOT)?))
        })
        .collect()
}
fn write_both(txn: &mut impl Txn, id: u64) -> Result<(), MachineError> {
    txn.put(&row_key(id), b"1")?;
    txn.put(&pair_key(id), b"1")
}
/// The message goes in the commit, so a holder that restores the commit can still send it.
fn keep_message(txn: &mut impl Txn, id: u64, to: &str, me: &str) -> Result<(), MachineError> {
    txn.put(format!("outbox/{id:016}").as_bytes(), format!("{to} {me}").as_bytes())?;
    txn.set_timer(OUTBOX_TIMER, txn.now(), &0_u64.to_be_bytes(), OUTBOX_RETRIES)
}
/// The message a kept write sends.
pub fn arrive(id: u64, from: &str) -> Vec<u8> {
    format!("arrive {id} {from}").into_bytes()
}
