//! The sample machine for a give-up's outcome: what the machine does with a give-up, written small, so the
//! scenario judges the host's record and not the machine's journaling. The machine journals a give-up where
//! the host hands it one, in `ActorMachine::on_give_up`, and says it did, and the host takes the record away.
use crate::sample::Sample;
use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};
use temper_sim::conformance::give_ups;

pub const TIMER: &str = "t";
/// More runs fail than the timer has retries.
pub const RETRIES: u32 = 1;
const ALWAYS_FAILS: u64 = 99;
const DUE_MS: u64 = 500;
const OUTCOME_ROWS: &[u8] = b"outcome/";
/// While this row is there, a run on a give-up journals its outcome and then fails.
const HELD: &[u8] = b"give-ups-held";

/// The simulator's sample, and:
/// - `arm 7`, which sets a timer whose every run fails, with few retries, and holds its give-up back;
/// - `look 7`, which answers with what it reads of give-ups and outcomes, and writes nothing;
/// - `release 7`, which lets the give-up go.
///
/// The host's run on a give-up reads its record and commits its outcome. While the give-up is held back it
/// then fails; once it is let go it says it journaled the give-up, so the host takes the record away.
#[derive(Debug, Default)]
pub struct Journals(Sample);
impl ActorMachine for Journals {
    fn handle(&mut self, body: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        match body.split(|byte| *byte == b' ').next() {
            Some(b"arm") => {
                let deadline = txn.now() + DUE_MS;
                txn.set_timer(TIMER, deadline, &ALWAYS_FAILS.to_be_bytes(), RETRIES)?;
                txn.put(HELD, b"1")?;
                Ok(b"armed".to_vec())
            }
            Some(b"look") => {
                let records: Vec<String> = give_ups(txn)?
                    .into_iter()
                    .map(|up| format!("{}:{}", up.timer, up.attempts))
                    .collect();
                let outcomes: Vec<String> = txn
                    .list(OUTCOME_ROWS, b"", usize::MAX)?
                    .into_iter()
                    .map(|(key, value)| {
                        let name = key.strip_prefix(OUTCOME_ROWS).unwrap_or_default();
                        format!("{}:{}", String::from_utf8_lossy(name), String::from_utf8_lossy(&value))
                    })
                    .collect();
                Ok(format!("{} | {}", records.join(" "), outcomes.join(" ")).into_bytes())
            }
            Some(b"release") => {
                txn.delete(HELD)?;
                Ok(b"released".to_vec())
            }
            _ => self.0.handle(body, txn),
        }
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.0.on_timer(timer, txn)
    }
    fn on_give_up(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<bool, MachineError> {
        if timer.name != TIMER {
            return self.0.on_give_up(timer, txn);
        }
        let mut journaled = false;
        for up in give_ups(txn)?.into_iter().filter(|up| up.timer == timer.name) {
            let key = [OUTCOME_ROWS, up.timer.as_bytes()].concat();
            // A give-up journaled a second time shows as a second count.
            let outcome = match txn.get(&key)? {
                Some(before) => format!("{} {}", String::from_utf8_lossy(&before), up.attempts),
                None => up.attempts.to_string(),
            };
            txn.put(&key, outcome.as_bytes())?;
            journaled = true;
        }
        if txn.get(HELD)?.is_some() {
            return Err(MachineError("this journal fails".to_owned()));
        }
        Ok(journaled)
    }
}
