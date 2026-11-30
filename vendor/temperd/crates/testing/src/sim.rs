//! `Dispatch` on the simulator. The simulator's trait and `Dispatch` both live in other crates, so the orphan rule asks for a
//! wrapper, and this one also gives the harness what it needs of each message.
//!
//! The harness names a message across its attempts, on every node, from its body, and typed bodies hold no name. So a body
//! here starts with 8 bytes that say which message it is, and `Dispatch` sees only what follows. This is the one difference
//! between a simulated body and a real one: a message reaches a limit on its size 8 bytes sooner.
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};
use temperd::{Deps, Dispatch};
use temperd_dst::exec::{Op, ReplyBody, SimActor};
use temperd_execution::actor::{Actor, Ctx, Release, Shared, Timer};

/// What a simulated body holds that a real one does not.
pub(crate) const NAME_BYTES: usize = 8;

/// The names this cluster gives messages, and which message's handler sent which.
#[derive(Clone, Debug, Default)]
pub(crate) struct Names(Arc<Table>);

#[derive(Debug, Default)]
struct Table {
    next: AtomicU64,
    sent_by: Mutex<BTreeMap<u64, u64>>,
    /// Each request, as it left: the actor that made it and the label it gave. The audit reads this, so it does not take
    /// `Requests`' word for either.
    requests: Mutex<BTreeMap<u64, (String, String)>>,
}

impl Names {
    pub(crate) fn take(&self) -> u64 {
        self.0.next.fetch_add(1, Ordering::Relaxed) + 1
    }
    pub(crate) fn request(&self, id: u64) -> Option<(String, String)> {
        self.0
            .requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&id)
            .cloned()
    }
}

fn names_in(shared: &Shared) -> Option<Arc<Names>> {
    shared.downcast_ref::<Deps>()?.get::<Names>()
}

/// A body with its name in front.
pub(crate) fn named(id: u64, frame: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(NAME_BYTES + frame.len());
    body.extend_from_slice(&id.to_be_bytes());
    body.extend_from_slice(frame);
    body
}

fn split(body: &[u8]) -> Result<(u64, &[u8]), String> {
    let (id, frame) = body
        .split_first_chunk::<8>()
        .ok_or("a simulated body holds at least its name")?;
    Ok((u64::from_be_bytes(*id), frame))
}

/// The messages a run sent get names of their own, which hold across attempts. `Ctx` numbers them from 1 in each run, which
/// is all production needs.
fn name_sends(ctx: &mut Ctx, by: Option<u64>) -> Result<(), String> {
    let sends = ctx.take_sends();
    if sends.is_empty() {
        return Ok(());
    }
    let names = names_in(ctx.shared()).ok_or("this cluster has no names")?;
    for mut message in sends {
        let id = names.take();
        if let Some(by) = by {
            names
                .0
                .sent_by
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(id, by);
        }
        if let Some(kept) = &message.kept {
            let (_, label) = temperd::frame::decode(kept)?;
            let label = String::from_utf8_lossy(label).into_owned();
            names
                .0
                .requests
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(id, (ctx.actor().to_owned(), label));
        }
        message.id = id;
        message.body = named(id, &message.body);
        ctx.send_outgoing(message)?;
    }
    Ok(())
}

/// What `Dispatch` says a node can run, with a body's name taken off first.
#[derive(Debug)]
struct SimRelease(Arc<dyn Release>);

impl Release for SimRelease {
    fn runs(&self, actor: &str) -> bool {
        self.0.runs(actor)
    }
    fn knows(&self, actor: &str, body: &[u8]) -> bool {
        split(body).map_or(true, |(_, frame)| self.0.knows(actor, frame))
    }
    fn type_of<'a>(&self, actor: &'a str) -> &'a str {
        self.0.type_of(actor)
    }
    fn types(&self) -> Vec<String> {
        self.0.types()
    }
}

/// What every node of a [`crate::TestCluster`] runs.
#[derive(Debug)]
pub struct Sim(Dispatch);

impl Actor for Sim {
    type Given = ();
    async fn activate(given: &(), ctx: &mut Ctx) -> Result<Self, String> {
        Ok(Self(Dispatch::activate(given, ctx).await?))
    }
    async fn handle(
        &mut self,
        given: &(),
        message: Vec<u8>,
        ctx: &mut Ctx,
    ) -> Result<Vec<u8>, String> {
        let (id, frame) = split(&message)?;
        let reply = self.0.handle(given, frame.to_vec(), ctx).await?;
        name_sends(ctx, Some(id))?;
        Ok(reply)
    }
    async fn on_timer(&mut self, given: &(), ctx: &mut Ctx, timer: Timer) -> Result<(), String> {
        self.0.on_timer(given, ctx, timer).await?;
        name_sends(ctx, None)
    }
    fn release(shared: &Shared) -> Option<Arc<dyn Release>> {
        let release: Arc<dyn Release> = Arc::new(SimRelease(Dispatch::release(shared)?));
        Some(release)
    }
}

impl SimActor for Sim {
    const WRITES_PROGRAMS: bool = false;
    fn sent_by(out: u64, shared: &Shared) -> Option<u64> {
        names_in(shared)?
            .0
            .sent_by
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&out)
            .copied()
    }
    fn program_body(id: u64, ops: &[Op]) -> Vec<u8> {
        match ops {
            [Op::Raw(frame)] => named(id, frame),
            // A step that can only come from a schedule written by hand, which then fails to decode at its handler.
            _ => named(id, &[]),
        }
    }
    fn read_program(body: &[u8]) -> Result<(u64, Vec<Op>), String> {
        let (id, frame) = split(body)?;
        Ok((id, vec![Op::Raw(frame.to_vec())]))
    }
    fn read_reply(_: &[u8]) -> Result<ReplyBody, String> {
        Ok(ReplyBody {
            view: vec![],
            mismatch: false,
        })
    }
    fn memory(&self) -> Option<&[u64]> {
        None
    }
    fn hook_wrote(&self) -> bool {
        false
    }
}
