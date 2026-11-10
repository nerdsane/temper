//! What the scenarios about a due timer's own run share: a machine whose timer does what a handler does. It
//! sits with the host's other samples because only the sample folders hold a machine that is not the real one.
use super::kit::KitActor;
use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};

const RUN_TIMER: &str = "run";
/// A row a run that went on to fail wrote, and one that succeeded wrote.
pub const FAILED_RUN_ROWS: &[u8] = b"failed-run/";
pub const RUN_ROWS: &[u8] = b"run/";
/// Set by a run that goes on to fail, and due at once, so it runs if that run's timers took effect.
const FAILED_RUN_TIMER: &str = "set-by-a-failed-run";
pub const FAILED_RUN_TIMER_ROWS: &[u8] = b"fired/set-by-a-failed-run";

/// The request that sets the timer: due in `due_ms`, its first `failing` runs failing.
pub fn arm(id: u64, due_ms: u64, failing: u32, to: &str) -> Vec<u8> {
    format!("arm {id} {due_ms} {failing} {to}").into_bytes()
}
/// Retries beyond the runs that fail on purpose, since a fault may spend some.
const SPARE_RETRIES: u32 = 32;
/// What a run that went on to fail sends. It must never arrive.
pub fn failed_run_target(to: &str) -> String {
    format!("{to}-from-a-failed-run")
}
/// What a run sends: the write it made, and the epoch it ran under.
pub fn run_message(id: u64, epoch: u64) -> Vec<u8> {
    format!("add {id} {epoch}").into_bytes()
}

/// The kit's actor, and `arm 7 1000 2 x`, which sets a timer due in 1000 ms. Each of its first 2 runs writes
/// a row, sends `x-from-a-failed-run` a message, sets a timer and then fails. The run after that writes a
/// row and sends `x` a message naming the epoch it ran under.
#[derive(Debug, Default)]
pub struct TimerRuns(KitActor);
impl ActorMachine for TimerRuns {
    fn handle(&mut self, request: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let text = String::from_utf8_lossy(request);
        let words: Vec<&str> = text.split_ascii_whitespace().collect();
        let ["arm", id, due_ms, failing, to] = words[..] else {
            return self.0.handle(request, txn);
        };
        let bad = |_| MachineError(format!("bad request: {text}"));
        let (due_ms, fail): (u64, u32) = (due_ms.parse().map_err(bad)?, failing.parse().map_err(bad)?);
        let payload = format!("{id} {failing} {to}");
        txn.set_timer(RUN_TIMER, txn.now() + due_ms, payload.as_bytes(), fail + SPARE_RETRIES)?;
        Ok(b"armed".to_vec())
    }
    fn on_timer(&mut self, timer: &DueTimer, txn: &mut impl Txn) -> Result<(), MachineError> {
        if timer.name != RUN_TIMER {
            return self.0.on_timer(timer, txn);
        }
        let payload = String::from_utf8_lossy(&timer.payload);
        let words: Vec<&str> = payload.split_ascii_whitespace().collect();
        let bad = || MachineError(format!("a timer's payload: {payload}"));
        let [id, failing, to] = words[..] else {
            return Err(bad());
        };
        let id: u64 = id.parse().map_err(|_| bad())?;
        let failing: u32 = failing.parse().map_err(|_| bad())?;
        let epoch = txn.epoch();
        let attempt = timer.attempt;
        if attempt < failing {
            txn.put(&[FAILED_RUN_ROWS, attempt.to_string().as_bytes()].concat(), b"1")?;
            txn.set_timer(FAILED_RUN_TIMER, txn.now(), &[], 0)?;
            txn.send(&failed_run_target(to), id + u64::from(attempt), run_message(id, epoch))?;
            return Err(MachineError("this run of the timer fails".to_owned()));
        }
        txn.put(
            &[RUN_ROWS, attempt.to_string().as_bytes()].concat(),
            epoch.to_string().as_bytes(),
        )?;
        txn.send(to, id, run_message(id, epoch))?;
        Ok(())
    }
}
