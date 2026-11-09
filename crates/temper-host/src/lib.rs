//! Runs an [`ActorMachine`] as an actor of the pinned runtime, mapping [`Txn`] onto its handler
//! context. The runtime gives one handler at a time, the transaction, the fence and the timers.
#![forbid(unsafe_code)]

pub mod door;
pub mod node;
pub mod pointers;
pub mod scope;

use core::future::poll_fn;
use core::task::Poll;

use temper_kernel::{ActorMachine, DueTimer, MachineError, OnNode, Row, Txn};
use temperd_execution::actor::NodeBoard;
use temperd_execution::actor::{Actor, Ctx, Timer};
use temperd_ownership::Now;

use temper_kernel::scope::{InputError, RunningScope};

use crate::scope::{name_under, running_scope};

/// A machine as the runtime sees it, made by what `M` says.
pub struct Hosted<M: temper_kernel::MakesMachine>(M::Machine);

/// One handler's transaction, for one move. It holds the scope handle minted for that move, from the name
/// the runtime holds the actor under and from nothing the move carries (S-TENANT-01, the model's
/// `mint_scope_handle`). The runtime's context is that actor's one database, so nothing reads or writes but
/// inside what the handle names, and an activation stops at a name the door refused unless its machine says it
/// runs in no scope, so a name no handle wrote reaches nothing.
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
        self.ctx
            .list_page(prefix, start, most)
            .map(|page| page.rows)
            .map_err(MachineError)
    }
    /// A name a machine writes is bare, and the handle says what it sits under.
    fn send(&mut self, to: &str, id: u64, body: Vec<u8>) {
        if let Ok(scope) = &self.scope {
            self.ctx.send(name_under(scope, to), id, body);
        }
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

/// What this life of the node keeps, reached through a move's transaction.
fn board_of<'a>(txn: &'a HandlerTxn<'_>) -> &'a NodeBoard {
    txn.ctx.board()
}

impl OnNode for HandlerTxn<'_> {
    fn running(&self) -> Option<&RunningScope> {
        self.scope.as_ref().ok()
    }
    fn on_node(&self, key: &[u8]) -> Option<Vec<u8>> {
        board_of(self).get(key)
    }
    fn tell_node(&mut self, key: &[u8], value: &[u8]) {
        board_of(self).put(key, value);
    }
}

impl<M: temper_kernel::MakesMachine> Actor for Hosted<M> {
    async fn activate(ctx: &mut Ctx) -> Result<Self, String> {
        let mut machine = M::machine();
        let mut txn = HandlerTxn::new(ctx);
        machine.runs_in(txn.scope.clone()).map_err(|e| e.0)?;
        // The node wakes this once what it waits for is there. Past the runtime's limit on a hook, it gives up.
        poll_fn(|waiting| {
            if machine.can_serve(&mut txn) {
                return Poll::Ready(());
            }
            board_of(&txn).wake_me(waiting.waker());
            Poll::Pending
        })
        .await;
        machine.start(&mut txn).map_err(|e| e.0)?;
        let running = txn.scope.clone().ok();
        machine
            .recovered(running.as_ref(), &mut txn)
            .map_err(|why| why.word().to_owned())?;
        Ok(Self(machine))
    }
    /// What this start's read through the read door came to, which is what its node reports it by.
    fn said_at_start(&self) -> Vec<u8> {
        match self.0.read_at_start() {
            Ok(read) => vec![read.said()],
            Err(why) => why.word().as_bytes().to_vec(),
        }
    }
    async fn handle(&mut self, message: Vec<u8>, ctx: &mut Ctx) -> Result<Vec<u8>, String> {
        self.0
            .handle_on_node(&message, &mut HandlerTxn::new(ctx))
            .map_err(|e| e.0)
    }
    async fn on_timer(&mut self, ctx: &mut Ctx, timer: Timer) -> Result<(), String> {
        let timer = DueTimer {
            name: timer.name,
            deadline_ms: timer.deadline_ms,
            attempt: timer.attempt,
            payload: timer.payload,
        };
        self.0
            .on_timer_on_node(&timer, &mut HandlerTxn::new(ctx))
            .map_err(|e| e.0)
    }
    async fn on_give_up(&mut self, ctx: &mut Ctx, timer: Timer) -> Result<(), String> {
        let timer = DueTimer {
            name: timer.name,
            deadline_ms: timer.deadline_ms,
            attempt: timer.attempt,
            payload: timer.payload,
        };
        let mut txn = HandlerTxn::new(ctx);
        let journaled = self.0.on_give_up_on_node(&timer, &mut txn).map_err(|e| e.0)?;
        if journaled {
            txn.ctx.forget_give_up(&timer.name)?;
        }
        Ok(())
    }
}
