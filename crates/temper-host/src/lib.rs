//! Runs an [`ActorMachine`] as an actor of the pinned runtime, mapping [`Txn`] onto its handler
//! context. The runtime gives one handler at a time, the transaction, the fence and the timers.
#![forbid(unsafe_code)]

pub mod scope;

use temper_kernel::{ActorMachine, DueTimer, MachineError, Row, Txn};
use temperd_execution::actor::{Actor, Ctx, Timer};
use temperd_ownership::Now;

use temper_kernel::platform::CLUSTER_LOG;
use temper_kernel::scope::{InputError, RunningScope};

use crate::scope::{name_under, running_scope};

/// A machine as the runtime sees it, made by what `M` says.
pub struct Hosted<M: temper_kernel::MakesMachine>(M::Machine);

/// One handler's transaction, for one move. It holds the scope handle minted for that move, from the name
/// the runtime holds the actor under and from nothing the move carries (S-TENANT-01, the model's
/// `mint_scope_handle`), and every read and write goes through it, so a name no handle wrote reaches nothing.
struct HandlerTxn<'a> {
    ctx: &'a mut Ctx,
    scope: Result<RunningScope, InputError>,
    now_ms: u64,
}

impl<'a> HandlerTxn<'a> {
    fn new(ctx: &'a mut Ctx) -> Self {
        let now_ms = Now::sample().wall_ms;
        let scope = running_scope(ctx);
        Self { ctx, scope, now_ms }
    }

    /// What every read and write of the actor's state passes first: this move's handle, since the runtime's
    /// context is that actor's one database and there is nothing more for a handle to choose. The cluster's own
    /// log is the one actor in no scope, since no tenant or app owns it (S-LOG-11), and any other name the door
    /// refused reaches nothing.
    fn handle(&self) -> Result<(), MachineError> {
        match &self.scope {
            Err(why) if self.ctx.actor() != CLUSTER_LOG => Err(MachineError::from(*why)),
            _ => Ok(()),
        }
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
        self.handle()?;
        self.ctx.get(key).map_err(MachineError)
    }
    fn put(&mut self, key: &[u8], value: &[u8]) -> Result<(), MachineError> {
        self.handle()?;
        self.ctx.put(key, value).map_err(MachineError)
    }
    fn delete(&mut self, key: &[u8]) -> Result<(), MachineError> {
        self.handle()?;
        self.ctx.delete(key).map_err(MachineError)
    }
    fn list(&mut self, prefix: &[u8], start: &[u8], most: usize) -> Result<Vec<Row>, MachineError> {
        self.handle()?;
        self.ctx.list_page(prefix, start, most).map_err(MachineError)
    }
    /// A name a machine writes is bare, and the handle says what it sits under.
    fn send(&mut self, to: &str, id: u64, body: Vec<u8>) {
        if let Ok(scope) = &self.scope {
            self.ctx.send(name_under(scope, to), id, body);
        }
    }
    fn set_timer(&mut self, name: &str, deadline_ms: u64, payload: &[u8], retries: u32) -> Result<(), MachineError> {
        self.handle()?;
        self.ctx
            .set_timer(name, deadline_ms, payload, retries)
            .map_err(MachineError)
    }
    fn cancel_timer(&mut self, name: &str) -> Result<(), MachineError> {
        self.handle()?;
        self.ctx.cancel_timer(name).map_err(MachineError)
    }
}

impl<M: temper_kernel::MakesMachine> Actor for Hosted<M> {
    async fn activate(ctx: &mut Ctx) -> Result<Self, String> {
        let mut machine = M::machine();
        let mut txn = HandlerTxn::new(ctx);
        machine.runs_in(txn.scope.clone());
        txn.handle().map_err(|e| e.0)?;
        machine.start(&mut txn).map_err(|e| e.0)?;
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
