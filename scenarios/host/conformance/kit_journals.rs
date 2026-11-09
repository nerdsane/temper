//! The sample machine for a give-up's outcome: what the machine does with a give-up, written small, so the
//! scenario judges the host's record and not the machine's journaling.
use crate::sample::Sample;
use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};
use temper_sim::conformance::{give_up_key, give_ups};

pub const TIMER: &str = "t";
/// More runs fail than the timer has retries.
pub const RETRIES: u32 = 1;
const ALWAYS_FAILS: u64 = 99;
const DUE_MS: u64 = 500;
const OUTCOME_ROWS: &[u8] = b"outcome/";

/// The simulator's sample, and:
/// - `arm 7`, which sets a timer whose every run fails, with few retries;
/// - `look 7`, which answers with what it reads of give-ups and outcomes, and writes nothing;
/// - `journal 7`, which commits each give-up's outcome and takes its record away, and answers `journaled`;
/// - `journal-then-fail 7`, which does the same and returns an error.
#[derive(Debug, Default)]
pub struct Journals(Sample);
fn journal(txn: &mut impl Txn) -> Result<(), MachineError> {
    for up in give_ups(txn)? {
        txn.put(
            &[OUTCOME_ROWS, up.timer.as_bytes()].concat(),
            up.attempts.to_string().as_bytes(),
        )?;
        txn.delete(&give_up_key(&up.timer))?;
    }
    Ok(())
}
impl ActorMachine for Journals {
    fn handle(&mut self, body: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        match body.split(|byte| *byte == b' ').next() {
            Some(b"arm") => {
                let deadline = txn.now() + DUE_MS;
                txn.set_timer(TIMER, deadline, &ALWAYS_FAILS.to_be_bytes(), RETRIES)?;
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
            Some(b"journal") => {
                journal(txn)?;
                Ok(b"journaled".to_vec())
            }
            Some(b"journal-then-fail") => {
                journal(txn)?;
                Err(MachineError("this journal fails".to_owned()))
            }
            _ => self.0.handle(body, txn),
        }
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        self.0.on_timer(timer, txn)
    }
}
