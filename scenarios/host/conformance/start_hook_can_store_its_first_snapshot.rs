//! Known failing on the pinned runtime, so it declares no covers line until the lead rules on it.
//! fact = "a start hook that can store the first snapshot"
//!
//! The machine's start hook runs before its holder serves. It must be able to store a record of its
//! epoch, which a first snapshot needs, before the first request sees the actor.
use crate::Ending;
use crate::workload::ending;
use temper_kernel::{ActorMachine, DueTimer, MachineError, Txn};
use temper_sim::{Event, Failure, Options, Scenario, Sim, World};

const ACTOR: &str = "a";
const RECORD: &[u8] = b"first-record";

/// Replies with what its start hook managed.
#[derive(Debug, Default)]
struct StoresAtStart {
    hook: Option<Result<(), MachineError>>,
}
impl ActorMachine for StoresAtStart {
    fn start(&mut self, txn: &mut impl Txn) -> Result<(), MachineError> {
        let epoch = txn.epoch().to_be_bytes();
        self.hook = Some(txn.put(RECORD, &epoch));
        Ok(())
    }
    fn handle(&mut self, _: &[u8], txn: &mut impl Txn) -> Result<Vec<u8>, MachineError> {
        let stored = txn.get(RECORD)?.is_some();
        Ok(match &self.hook {
            None => b"the hook never ran".to_vec(),
            Some(Err(error)) => format!("the hook could not store: {}", error.0).into_bytes(),
            Some(Ok(())) if !stored => b"the hook stored and it is gone".to_vec(),
            Some(Ok(())) => b"ok".to_vec(),
        })
    }
    fn on_timer(&mut self, _: &DueTimer, _: &mut impl Txn) -> Result<(), MachineError> {
        Ok(())
    }
}

#[derive(Default)]
struct Watch {
    reply: Option<String>,
}
impl Scenario for Watch {
    fn heard(&mut self, event: &Event, _: &World<'_>) -> Result<(), String> {
        if let Event::Answered { reply, .. } = event {
            self.reply = Some(String::from_utf8_lossy(reply).into_owned());
        }
        Ok(())
    }
}

fn scripted(seed: u64, checks: &mut Watch) -> Result<Sim<StoresAtStart>, Failure> {
    let options = Options {
        faults: vec![],
        ..Options::default()
    };
    let mut sim = Sim::<StoresAtStart>::start(seed, options, checks)?;
    sim.send(1, ACTOR, b"go", checks)?;
    sim.drive(checks, |_| true, |_| false)?;
    Ok(sim)
}

pub fn run(seed: u64) -> Ending {
    let mut checks = Watch::default();
    let sim = match scripted(seed, &mut checks) {
        Ok(sim) => sim,
        Err(failure) => return Ending::failed(failure.trace, failure.message),
    };
    let last = match checks.reply.as_deref() {
        Some("ok") => Ok(()),
        Some(said) => Err(said.to_owned()),
        None => Err("the request was never answered: nothing tested".to_owned()),
    };
    ending(&sim, None, last)
}
