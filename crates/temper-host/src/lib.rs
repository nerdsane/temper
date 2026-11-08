//! Runs an [`ActorMachine`] as an actor of the pinned runtime, mapping [`Txn`] onto its handler
//! context. The runtime gives one handler at a time, the transaction, the fence and the timers.
#![forbid(unsafe_code)]

pub mod scope;

use temper_kernel::outcome::CallEnded;
use temper_kernel::{ActorMachine, DueTimer, MachineError, Row, Txn};
use temperd_execution::actor::{Actor, Ctx, Timer};
use temperd_messaging::SendError;
use temperd_ownership::Now;

/// How a call to an actor ended, in the terms the kernel reads: what the runtime says of it, without its words
/// (S-COMMIT-02).
pub fn call_ended<'a>(ended: Result<&'a [u8], &SendError>) -> CallEnded<'a> {
    match ended {
        Ok(reply) => CallEnded::Replied(reply),
        Err(SendError::Handler(_)) => CallEnded::HandlerFailed,
        Err(SendError::NeverRan(_)) => CallEnded::NeverRan,
        Err(SendError::Unknown(_)) => CallEnded::MayHaveRun,
    }
}

/// A machine as the runtime sees it, made by what `M` says.
pub struct Hosted<M: temper_kernel::MakesMachine>(M::Machine);

/// One handler's transaction.
struct HandlerTxn<'a> {
    ctx: &'a mut Ctx,
    now_ms: u64,
}

impl<'a> HandlerTxn<'a> {
    fn new(ctx: &'a mut Ctx) -> Self {
        let now_ms = Now::sample().wall_ms;
        Self { ctx, now_ms }
    }
}

impl Txn for HandlerTxn<'_> {
    fn now(&self) -> u64 {
        self.now_ms
    }
    fn epoch(&self) -> u64 {
        self.ctx.epoch()
    }
    fn get(&mut self, key: &[u8]) -> Result<Option<Vec<u8>>, MachineError> {
        self.ctx.get(key).map_err(MachineError)
    }
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.ctx.put(key, value).map_err(MachineError)
    }
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.ctx.delete(key).map_err(MachineError)
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        self.ctx.list_page(prefix, start, most).map_err(MachineError)
    }
    fn send(&mut self, to: &str, id: u64, body: Vec<u8>) {
        self.ctx.send(to, id, body);
    }
    fn set_timer(&mut self, name: &str, deadline_ms: u64, payload: &[u8], retries: u32) -> Result<(), MachineError> {
        self.ctx
            .set_timer(name, deadline_ms, payload, retries)
            .map_err(MachineError)
    }
    fn cancel_timer(&mut self, name: &str) -> Result<(), MachineError> {
        self.ctx.cancel_timer(name).map_err(MachineError)
    }
}

impl<M: temper_kernel::MakesMachine> Actor for Hosted<M> {
    async fn activate(ctx: &mut Ctx) -> Result<Self, String> {
        let mut machine = M::machine();
        machine.start(&mut HandlerTxn::new(ctx)).map_err(|e| e.0)?;
        Ok(Self(machine))
    }
    async fn handle(&mut self, message: Vec<u8>, ctx: &mut Ctx) -> Result<Vec<u8>, String> {
        self.0.handle(&message, &mut HandlerTxn::new(ctx)).map_err(|e| e.0)
    }
    async fn on_timer(&mut self, ctx: &mut Ctx, timer: Timer) -> Result<(), String> {
        let timer = DueTimer {
            name: timer.name,
            deadline_ms: timer.deadline_ms,
            attempt: timer.attempt,
            payload: timer.payload,
        };
        self.0.on_timer(&timer, &mut HandlerTxn::new(ctx)).map_err(|e| e.0)
    }
    async fn on_give_up(&mut self, ctx: &mut Ctx, timer: Timer) -> Result<(), String> {
        let timer = DueTimer {
            name: timer.name,
            deadline_ms: timer.deadline_ms,
            attempt: timer.attempt,
            payload: timer.payload,
        };
        let journaled = self.0.on_give_up(&timer, &mut HandlerTxn::new(ctx)).map_err(|e| e.0)?;
        if journaled {
            ctx.forget_give_up(&timer.name)?;
        }
        Ok(())
    }
}
