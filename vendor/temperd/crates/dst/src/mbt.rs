//! Drive the simulated cluster from `models/mbt.qnt` ITF traces.
//!
//! Each ITF state names an input and holds the model's expected state. The
//! driver executes the input, then compares the store, the nodes and the clients.
use super::{BTreeMap, Call, Cluster, Effect, IoId, Operation, Schedule, Step, owns};
use serde::Deserialize;
use std::fmt::Debug;
use temperd_ownership::{LEASE_MS, Owner, actor_prefix, owner_key};

const ACTOR: &str = "account-42";
type Result<T> = std::result::Result<T, String>;

#[derive(Deserialize, Debug)]
struct Driver {
    name: String,
    node: u64,
    op: u64,
    write: bool,
}
#[derive(Deserialize, Debug)]
struct Frame {
    pc: BTreeMap<u64, u64>,
    scenario: String,
    driver: Driver,
    s: State,
}
#[derive(Deserialize, Debug)]
struct State {
    owner: u64,
    epoch: u64,
    nodes: BTreeMap<u64, Node>,
    epochs: BTreeMap<u64, Epoch>,
    ops: BTreeMap<u64, Op>,
}
#[derive(Deserialize, Debug)]
struct Node {
    mode: u64,
    phase: u64,
    epoch: u64,
    local: Vec<u64>,
    #[serde(rename = "checkOK")]
    check_ok: bool,
}
#[derive(Deserialize, Debug)]
struct Epoch {
    snapshot: bool,
    history: Vec<u64>,
}
#[derive(Deserialize, Debug, PartialEq, Eq)]
struct Op {
    node: u64,
    epoch: u64,
    write: bool,
    status: u64,
    view: Vec<u64>,
}

pub(super) fn equal<T: Debug + PartialEq>(what: &str, actual: T, expected: T) -> Result<()> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "{what}: expected {expected:?}, observed {actual:?}"
        ))
    }
}

impl Cluster {
    fn wire(&self, n: u64, key: &str, put: bool) -> Result<IoId> {
        let mut ids = self
            .operations()
            .filter(|(id, op, _)| {
                id.process().node == n
                    && match op {
                        Operation::Get { key: k } => !put && k == key,
                        Operation::Put { key: k, .. } => put && k == key,
                        Operation::List { .. } | Operation::Delete { .. } => false,
                    }
            })
            .map(|(id, _, _)| id);
        match (ids.next(), ids.next()) {
            (Some(id), None) => Ok(id),
            _ => Err(format!(
                "expected one outstanding {} {key} on node {n}",
                if put { "PUT" } else { "GET" }
            )),
        }
    }
    /// The one file on its way to the bucket from node `n`.
    fn file_put(&self, n: u64) -> Result<IoId> {
        let epoch = self.epoch_on(n)?;
        let folder = format!("{}/e{epoch}/", actor_prefix(ACTOR));
        let mut ids = self
            .operations()
            .filter(|(id, op, _)| {
                id.process().node == n
                    && matches!(op, Operation::Put { key, .. } if key.starts_with(&folder))
            })
            .map(|(id, _, _)| id);
        match (ids.next(), ids.next()) {
            (Some(id), None) => Ok(id),
            _ => Err(format!(
                "expected one outstanding file in epoch {epoch} on node {n}"
            )),
        }
    }
    fn epoch_on(&self, n: u64) -> Result<u64> {
        self.activation(n, ACTOR)
            .map(|a| a.epoch)
            .ok_or_else(|| format!("node {n} has no activation"))
    }
    pub(super) fn exchange(&mut self, id: IoId) -> Result<()> {
        self.step(Step::Apply(id))?;
        self.step(Step::Deliver(id))
    }
    fn node_idle(&self, n: u64) -> bool {
        self.operations().all(|(id, _, _)| id.process().node != n)
    }
    fn advance_node_until(&mut self, n: u64, done: impl Fn(&Self) -> bool) -> Result<()> {
        for _ in 0..64 {
            if done(self) {
                return Ok(());
            }
            let next = self
                .io_steps()
                .into_iter()
                .find(|s| matches!(s, Step::Apply(i) | Step::Deliver(i) if i.process().node == n))
                .ok_or_else(|| format!("node {n} stalled"))?;
            self.step(next)?;
        }
        Err(format!("node {n} did not reach requested boundary"))
    }
    fn drive_model_step(&mut self, frame: &Frame) -> Result<()> {
        let n = frame.driver.node;
        let name = frame.driver.name.as_str();
        let op = frame.driver.op;
        let owner = owner_key(ACTOR);
        match name {
            "ready" => {
                self.step(Step::Boot(1))?;
                self.step(Step::Boot(2))?;
                self.drain(&mut Schedule::seeded(0))?;
                super::scenarios::activate(self, 1, ACTOR, &mut Schedule::seeded(0))
            }
            "tick" => self.step(Step::Advance(LEASE_MS / 2)),
            "crash" => self.step(Step::Crash(n)),
            "start" => {
                self.step(Step::Boot(n))?;
                self.advance_node_until(n, |c| c.live(n))
            }
            "readClaim" => {
                self.step(Step::Claim(n, ACTOR.into()))?;
                self.advance_node_until(n, |c| c.wire(n, &owner, true).is_ok() || c.node_idle(n))
            }
            "claimCAS" => self.step(Step::Apply(self.wire(n, &owner, true)?)),
            "resolveClaim" => {
                self.step(Step::Lose(self.wire(n, &owner, true)?))?;
                self.exchange(self.wire(n, &owner, false)?)
            }
            "claimResponse" => self.step(Step::Deliver(self.wire(n, &owner, true)?)),
            "retryClaim" => {
                // A rejected write re-reads and finds the winner, so Rust
                // reaches the forwarding decision in this one model step.
                if let Ok(id) = self.wire(n, &owner, true) {
                    self.exchange(id)?;
                }
                self.advance_node_until(n, |c| c.node_idle(n))?;
                let routed = self.notices.iter().any(|(at, e)| {
                    *at == n && matches!(e, Effect::Route { node, .. } if *node == frame.s.owner)
                });
                equal("forwarded to the winner", routed, true)
            }
            "restore" => self.advance_node_until(n, |c| c.view(n, ACTOR).is_some()),
            "invoke" => self.step(Step::Invoke {
                node: n,
                actor: ACTOR.into(),
                id: op,
                write: frame.driver.write,
            }),
            "handle" => self.step(Step::Handle(op)),
            "pause" => self.step(Step::Pause(n)),
            "resume" => self.step(Step::Resume(n)),
            "uploadStart" => {
                self.step(Step::Capture(n, ACTOR.into(), false))?;
                self.file_put(n).map(|_| ())
            }
            "uploadComplete" | "firstSnapshot" => self.exchange(self.file_put(n)?),
            "checkStart" => self.wire(n, &owner, false).map(|_| ()),
            "checkRead" => {
                let id = self.wire(n, &owner, false)?;
                self.step(Step::Apply(id))?;
                let a = self.activation(n, ACTOR).ok_or("no activation")?;
                let result = self.io[&id].result.as_ref().ok_or("unapplied GET")?;
                let model = frame.s.nodes.get(&n).ok_or("missing model node")?;
                equal("ownership GET", owns(a, result), model.check_ok)
            }
            // Rust releases the batch in the callback, so a passing response is
            // delivered at the model's release step. A failing one fences now.
            "checkResponse" => {
                let id = self.wire(n, &owner, false)?;
                let r = self.io[&id]
                    .result
                    .as_ref()
                    .ok_or("unapplied ownership GET")?;
                if owns(self.activation(n, ACTOR).ok_or("no activation")?, r) {
                    Ok(())
                } else {
                    self.step(Step::Deliver(id))
                }
            }
            "release" => self.step(Step::Deliver(self.wire(n, &owner, false)?)),
            "finish" => Ok(()), // the Rust callback already retired this GET
            "fenced" => equal("fenced replica", self.view(n, ACTOR), None),
            "handoff" => {
                // The model's handoff requires a stored history. Real storage also
                // stores a final snapshot, which adds nothing to it, before letting go,
                // unless its newest file already is one.
                self.step(Step::Close(n, ACTOR.into()))?;
                let host = self.nodes.get(&n).ok_or("node not booted")?;
                if !host.node.status(ACTOR).final_stored {
                    self.exchange(self.file_put(n)?)?;
                }
                self.step(Step::Handoff(n, ACTOR.into()))?;
                self.exchange(self.wire(n, &owner, true)?)
            }
            "done" => self.check_terminal(frame),
            _ => Err(format!("unsupported model command {name}")),
        }
    }
    fn check_terminal(&self, frame: &Frame) -> Result<()> {
        let pc = |thread| frame.pc.get(&thread).copied();
        let replied = |op| self.audit.call(op).and_then(Call::reply).is_some();
        let terminal = match frame.scenario.as_str() {
            "takeover" => pc(1) == Some(8) && pc(2) == Some(17) && replied(2),
            "late" => {
                pc(1) == Some(8)
                    && pc(2) == Some(17)
                    && pc(3) == Some(8)
                    && replied(2)
                    && self
                        .audit
                        .call(3)
                        .is_some_and(|c| c.handled_view().is_some() && c.reply().is_none())
            }
            "race" => {
                pc(1) == Some(8)
                    && pc(3) == Some(1)
                    && matches!(
                        (pc(11), pc(12)),
                        (Some(13), Some(99)) | (Some(99), Some(13))
                    )
                    && replied(2)
            }
            other => return Err(format!("unknown scenario {other}")),
        };
        equal("completed scenario", terminal, true)
    }
    fn compare_model_state(&self, model: &State) -> Result<()> {
        let owner = self
            .bucket
            .peek::<Owner>(&owner_key(ACTOR))
            .map_or((0, 0), |o| (o.holder.map_or(0, |p| p.node), o.epoch));
        equal("S3 owner and epoch", owner, (model.owner, model.epoch))?;
        for e in 1..=3 {
            let expected = model.epochs.get(&e).ok_or("missing model epoch")?;
            equal(
                &format!("S3 epoch {e}"),
                self.epoch_history(ACTOR, e)?,
                expected.snapshot.then(|| expected.history.clone()),
            )?;
        }
        for n in [1, 2] {
            let expected = model.nodes.get(&n).ok_or("missing model node")?;
            let host = self.nodes.get(&n);
            equal(
                "node mode",
                host.map_or(0, |h| if h.paused { 2 } else { 1 }),
                expected.mode,
            )?;
            let actual = self.view(n, ACTOR).and_then(|v| {
                let activation = self.activation(n, ACTOR)?;
                Some((activation.epoch, v.to_vec()))
            });
            equal(
                &format!("node {n} restored actor"),
                actual,
                (expected.phase == 4).then(|| (expected.epoch, expected.local.clone())),
            )?;
        }
        for n in 1..=3 {
            let actual = self.audit.call(n).map(|c| {
                let handled = c.handled_view();
                Op {
                    node: c.node,
                    write: c.write,
                    epoch: handled.map_or(0, |(a, _)| a.epoch),
                    view: handled.map_or(vec![], |(_, v)| v.clone()),
                    status: if c.reply().is_some() {
                        3
                    } else if handled.is_some() {
                        2
                    } else {
                        1
                    },
                }
            });
            let op = model.ops.get(&n).ok_or("missing model operation")?;
            equal(
                &format!("client operation {n}"),
                actual.as_ref(),
                (op.status != 0).then_some(op),
            )?;
        }
        Ok(())
    }
}

/// Replay one complete model schedule against a fresh cluster. On failure its
/// trace contains the exact concrete prefix that reached the mismatch.
pub fn drive_itf(cluster: &mut Cluster, data: &str) -> Result<usize> {
    let trace: itf::Trace<Frame> =
        itf::trace_from_str(data).map_err(|e| format!("invalid ITF: {e}"))?;
    if trace
        .states
        .first()
        .is_none_or(|s| s.value.driver.name != "ready")
        || trace
            .states
            .last()
            .is_none_or(|s| s.value.driver.name != "done")
    {
        return Err("expected a complete trace, from ready through done".into());
    }
    for (i, state) in trace.states.iter().enumerate() {
        let frame = &state.value;
        cluster
            .drive_model_step(frame)
            .and_then(|()| cluster.compare_model_state(&frame.s))
            .map_err(|reason| format!("ITF state {i}, {:?}: {reason}", frame.driver))?;
    }
    Ok(trace.states.len())
}
