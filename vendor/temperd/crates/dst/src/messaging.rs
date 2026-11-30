//! What the simulator does for Messaging: the steps a schedule takes, and an audit of what each
//! sender saw, which reads no state of the Messaging core.
use super::exec::{self, Op, SimActor};
use super::{Cluster, Harm, Runner};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use temperd_execution::RefuseReason;
use temperd_execution::engine::{Input as EngineInput, Output as EngineOutput, Work};
use temperd_messaging::router::{Input, Output};
use temperd_messaging::wire::answer;
use temperd_messaging::{Config, NeverRan, SendError, WireId};
use temperd_ownership::Process;

/// The limits a schedule runs under. A step's argument, so a replay uses them too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessagingTuning {
    pub refusal_limit: u32,
    pub open_limit: u32,
    pub max_message_bytes: usize,
    pub peer_waiting_limit: usize,
    pub arrival_limit: usize,
    pub handler_budget_ms: u64,
    pub first_delay_ms: u64,
    pub most_delay_ms: u64,
    pub open_ms: u64,
    pub read_ms: u64,
    pub lease_copy_ms: u64,
}
impl Default for MessagingTuning {
    fn default() -> Self {
        let c = Config::default();
        Self {
            refusal_limit: c.refusal_limit,
            open_limit: c.open_limit,
            max_message_bytes: c.max_message_bytes,
            peer_waiting_limit: c.peer_waiting_limit,
            arrival_limit: c.arrival_limit,
            handler_budget_ms: c.handler_budget_ms,
            first_delay_ms: c.first_delay_ms,
            most_delay_ms: c.most_delay_ms,
            open_ms: c.open_ms,
            read_ms: c.read_ms,
            lease_copy_ms: c.lease_copy_ms,
        }
    }
}
impl MessagingTuning {
    pub(super) fn config(self) -> Config {
        Config {
            refusal_limit: self.refusal_limit,
            open_limit: self.open_limit,
            max_message_bytes: self.max_message_bytes,
            peer_waiting_limit: self.peer_waiting_limit,
            arrival_limit: self.arrival_limit,
            handler_budget_ms: self.handler_budget_ms,
            first_delay_ms: self.first_delay_ms,
            most_delay_ms: self.most_delay_ms,
            open_ms: self.open_ms,
            read_ms: self.read_ms,
            lease_copy_ms: self.lease_copy_ms,
            ..Config::default()
        }
    }
}

/// How long keepalive waits for a peer that has stopped answering.
pub const KEEPALIVE_MS: u64 = 20_000;

/// What a run cost, for a storm to report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Measures {
    pub lookup_reads: u64,
    pub lease_reads: u64,
    pub over_peer_limit: u64,
    pub over_arrival_limit: u64,
    pub handler_send_errors: u64,
    pub highest_peer_waiting: usize,
    pub highest_arrivals_held: usize,
    pub refusal_limit_ended: u64,
    pub client_retries: u64,
}
impl Measures {
    pub(super) fn add_counts(&mut self, counts: &temperd_messaging::core::Counts) {
        self.lookup_reads += counts.lookup_reads;
        self.lease_reads += counts.lease_reads;
        self.over_peer_limit += counts.over_peer_limit;
        self.over_arrival_limit += counts.over_arrival_limit;
        self.handler_send_errors += counts.handler_send_errors;
        self.refusal_limit_ended += counts.refusal_limit_ended;
        self.highest_peer_waiting = self.highest_peer_waiting.max(counts.highest_peer_waiting);
        self.highest_arrivals_held = self.highest_arrivals_held.max(counts.highest_arrivals_held);
    }
}

/// How a message ended at its sender, for a type that writes no programs, whose node's owner has to
/// do something about it. Execution and the core know nothing of what comes next.
#[derive(Clone, Debug)]
pub struct End {
    /// The process that heard, which is on its node still when this is read after its step.
    pub process: Process,
    pub what: Ending,
}
/// See [`End`].
#[derive(Clone, Debug)]
pub enum Ending {
    /// A message code on the node sent, under the ID `Step::Send` gave it.
    Call {
        id: u64,
        result: Result<Vec<u8>, SendError>,
    },
    /// A message a handler sent, under the ID its `Outgoing` gave it.
    Delivery {
        from: String,
        id: u64,
        kept: Option<Vec<u8>>,
        result: Result<Vec<u8>, SendError>,
    },
}

/// What one sender saw of one message.
#[derive(Clone, Debug)]
pub struct Sent {
    pub actor: String,
    pub sender: Option<Process>,
    pub has_caller: bool,
    pub budget_ms: Option<u64>,
    pub sent_at_ms: u64,
    pub wire: Option<WireId>,
    pub transmits: u32,
    pub proofs: u32,
    /// Refusals only time can help with, which a budget pays for.
    pub waits: u32,
    /// Each refusal Execution gave it, in order.
    pub refusals: Vec<RefuseReason>,
    /// Each refusal that came back to its sender over the network, in order.
    pub heard: Vec<RefuseReason>,
    /// Where its attempts went, by the node that read them.
    pub nodes: BTreeSet<u64>,
    /// It ended, in the way the sender heard.
    pub result: Option<Result<Vec<u8>, SendError>>,
    /// The process that sent it died first, so nobody is left to hear.
    pub sender_died: bool,
}

/// An audit of what the senders saw, against what ran. It sees frames and results, never the core.
#[derive(Debug, Default)]
pub struct SendAudit {
    pub sent: BTreeMap<u64, Sent>,
    wires: BTreeMap<WireId, u64>,
    /// Each client's send by its name on the network, kept as it is sent, opaque or not, and read by nothing the audit
    /// judges: `wires` is the audit's own, from the frames it reads (v2's own patch, decision 188).
    calls: BTreeMap<WireId, u64>,
    /// How many runs ended each way, for the coverage a storm has to reach.
    pub never_ran: u64,
    pub unknown: u64,
    pub ok: u64,
    pub handler_errors: u64,
    pub measures: Measures,
    /// Frames as nodes read them, for a schedule to compare with what ran.
    pub read_order: Vec<(u64, u64)>,
    /// Wakes that went through a router and ended, each way.
    pub wakes_ended: u64,
}
impl SendAudit {
    fn add(&mut self, id: u64, sent: Sent) {
        self.sent.insert(id, sent);
    }
    pub(super) fn delivered(&mut self, id: u64, to: &str, sender: Process, now_ms: u64) {
        self.add(
            id,
            Sent {
                actor: to.to_owned(),
                sender: Some(sender),
                has_caller: false,
                budget_ms: None,
                sent_at_ms: now_ms,
                wire: None,
                transmits: 0,
                proofs: 0,
                waits: 0,
                refusals: vec![],
                heard: vec![],
                nodes: BTreeSet::new(),
                result: None,
                sender_died: false,
            },
        );
    }
    pub(super) fn process_died(&mut self, process: Process) {
        for sent in self.sent.values_mut() {
            if sent.sender == Some(process) && sent.result.is_none() {
                sent.sender_died = true;
            }
        }
    }
    /// Sends still waiting to hear, with a process left to tell them.
    #[must_use]
    pub fn unfinished(&self) -> Vec<u64> {
        self.sent
            .iter()
            .filter(|(_, s)| s.result.is_none() && !s.sender_died)
            .map(|(id, _)| *id)
            .collect()
    }
}

impl<A: SimActor> Cluster<A> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn send(
        &mut self,
        node: u64,
        actor: String,
        id: u64,
        program: &[Op],
        limit_ms: Option<u64>,
        wait_ms: Option<u64>,
        has_caller: bool,
        retry_ms: Option<u64>,
    ) -> Result<(), String> {
        let h = self.nodes.get(&node).ok_or("node not booted")?;
        if h.paused {
            return Err("node paused".into());
        }
        let (now, sender) = (h.now(), h.node.process());
        if self.sends.sent.contains_key(&id) {
            return Err(format!("reused client ID {id}"));
        }
        self.sends.add(
            id,
            Sent {
                actor: actor.clone(),
                sender: Some(sender),
                has_caller,
                budget_ms: retry_ms,
                sent_at_ms: now.mono_ms,
                wire: None,
                transmits: 0,
                proofs: 0,
                waits: 0,
                refusals: vec![],
                heard: vec![],
                nodes: BTreeSet::new(),
                result: None,
                sender_died: false,
            },
        );
        let input = Input::Send {
            call: id,
            actor,
            body: A::program_body(id, program),
            limit_ms,
            wait_ms,
            has_caller,
            retry_ms,
        };
        // The message's name on the network, kept by its call before anything it led to is read, so a run can say
        // which call it serves (`call_of_arrival`), the opaque body naming none (v2's own patch, decision 188).
        let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
        let Runner::Router(router) = &mut h.node else {
            return Err("this node runs no router".into());
        };
        // A send the core refused before it took a sequence leaves none of its own, so an older send under the same
        // number (a handler's, whose numbers are its own) is not taken for it.
        let before = router.messaging().sequence_of_call(id);
        let out = router.step(now, input);
        if let Some(sequence) = router.messaging().sequence_of_call(id)
            && Some(sequence) != before
        {
            self.sends.calls.insert(WireId { sender, sequence }, id);
        }
        if router.messaging().counts().refusal_limit_ended > 0 {
            self.coverage.insert("three refusals ended a send");
        }
        self.process_router(node, out)
    }
    /// The call a message that arrived on this node was sent for, by its message ID there, if a client's send made it:
    /// none for a handler's send or a wake (v2's own patch, decision 188).
    #[must_use]
    pub fn call_of_arrival(&self, node: u64, message: u64) -> Option<u64> {
        let Runner::Router(router) = &self.nodes.get(&node)?.node else {
            return None;
        };
        self.sends
            .calls
            .get(&router.messaging().arrival_wire(message)?)
            .copied()
    }
    fn router_step(&mut self, node: u64, input: Input) -> Result<(), String> {
        let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
        if h.paused {
            return Err("node paused".into());
        }
        let now = h.now();
        let Runner::Router(router) = &mut h.node else {
            return Err("this node runs no router".into());
        };
        let out = router.step(now, input);
        if router.messaging().counts().refusal_limit_ended > 0 {
            self.coverage.insert("three refusals ended a send");
        }
        self.process_router(node, out)
    }
    pub(super) fn process_router(&mut self, node: u64, outputs: Vec<Output>) -> Result<(), String> {
        let mut gone = vec![];
        for output in outputs {
            if let Some(log) = &mut self.router_log
                && !matches!(output, Output::Engine(_))
            {
                log.push((node, output.clone()));
            }
            match output {
                Output::Engine(output) => {
                    let output = self.renamed(node, output)?;
                    if let Some(log) = &mut self.router_log {
                        log.push((node, Output::Engine(output.clone())));
                    }
                    self.engine_outputs(node, vec![output], &mut gone)?;
                }
                // Its body names no client, so Execution's name stands for itself.
                Output::Received(message) if self.audit.opaque => {
                    let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
                    h.exec.names.insert(message.id, message.id);
                }
                Output::Received(message) => {
                    let (id, program) = A::read_program(&message.body)?;
                    let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
                    h.exec.names.insert(message.id, id);
                    let at = self.trace.len();
                    self.audit
                        .attempt(node, message.actor, id, exec::writes(&program), at)?;
                    for op in &program {
                        if let Op::Send { id: out, .. } = op {
                            self.audit.sends(*out, id);
                        }
                    }
                }
                Output::Open { peer, .. } => {
                    let from = self.process_of(node)?;
                    self.net.open(from, peer);
                }
                Output::Transmit { peer, envelope } => {
                    let from = self.process_of(node)?;
                    self.transmitted(from, &envelope)?;
                    self.net.transmit(from, peer, envelope)?;
                }
                Output::Respond { stream, answer } => {
                    if !self.net.respond(stream, answer)? {
                        self.coverage
                            .insert("an answer was lost with its connection");
                    }
                }
                Output::Finish { call, result } => {
                    if !A::WRITES_PROGRAMS {
                        let process = self.process_of(node)?;
                        self.ends.push(End {
                            process,
                            what: Ending::Call {
                                id: call,
                                result: result.clone(),
                            },
                        });
                    }
                    self.finished(call, result)?;
                }
                Output::DeliveryEnded {
                    from,
                    message,
                    kept,
                    result,
                } => {
                    if !A::WRITES_PROGRAMS {
                        let process = self.process_of(node)?;
                        self.ends.push(End {
                            process,
                            what: Ending::Delivery {
                                from,
                                id: message,
                                kept: kept.clone(),
                                result: result.clone(),
                            },
                        });
                    }
                    if let Some(kept) = kept {
                        self.kept_back.push((message, kept));
                    }
                    self.finished(message, result)?;
                }
                Output::WakeEnded { result, .. } => self.wake_ended(&result),
            }
        }
        self.check_limits(node, &gone)
    }
    /// Execution's name for this message stays clear of the names the core gives what arrives.
    pub(super) fn load_directly(
        &mut self,
        node: u64,
        actor: String,
        id: u64,
        program: &[exec::Op],
    ) -> Result<(), String> {
        const DIRECT: u64 = 1 << 62;
        let at = self.trace.len();
        self.audit
            .attempt(node, actor.clone(), id, exec::writes(program), at)?;
        let h = self.nodes.get_mut(&node).ok_or("node not booted")?;
        h.exec.names.insert(DIRECT | id, id);
        let now = h.now();
        let message = temperd_execution::Message {
            id: DIRECT | id,
            actor,
            body: A::program_body(id, program),
            limit_ms: None,
            may_wait_for_room: true,
            known_owner: None,
        };
        let Runner::Router(router) = &mut h.node else {
            return Err("this node runs no router".into());
        };
        let out = router.step(now, Input::Engine(EngineInput::Receive(message)));
        self.process_router(node, out)
    }
    fn process_of(&self, node: u64) -> Result<Process, String> {
        Ok(self
            .nodes
            .get(&node)
            .ok_or("node not booted")?
            .node
            .process())
    }
    /// Execution knows a message by a name of its own here, and the rest of the harness by the ID
    /// its client gave it. Both name the message, and only the second names it across attempts.
    fn renamed(&self, node: u64, output: EngineOutput) -> Result<EngineOutput, String> {
        let h = self.nodes.get(&node).ok_or("node not booted")?;
        let name = |m: u64| {
            h.exec
                .names
                .get(&m)
                .copied()
                .ok_or_else(|| format!("Execution spoke of message {m}, which never came in"))
        };
        Ok(match output {
            EngineOutput::Reply { message, outcome } => EngineOutput::Reply {
                message: name(message)?,
                outcome,
            },
            EngineOutput::Refuse { message, reason } => EngineOutput::Refuse {
                message: name(message)?,
                reason,
            },
            EngineOutput::Held {
                activation,
                ticket,
                message,
                retire,
            } => EngineOutput::Held {
                activation,
                ticket,
                message: message.map(name).transpose()?,
                retire,
            },
            EngineOutput::Work(Work::Start {
                work,
                activation,
                mut message,
            }) => {
                message.id = name(message.id)?;
                if !self.audit.opaque {
                    self.started_after_never_ran(message.id)?;
                }
                EngineOutput::Work(Work::Start {
                    work,
                    activation,
                    message,
                })
            }
            other => other,
        })
    }
    /// The sender was told nothing ran. A handler starting later would make that false.
    fn started_after_never_ran(&self, id: u64) -> Result<(), String> {
        match self.sends.sent.get(&id).and_then(|s| s.result.as_ref()) {
            Some(Err(SendError::NeverRan(why))) => Err(format!(
                "message {id} started after its sender heard that it never ran: {why:?}"
            )),
            _ => Ok(()),
        }
    }
    /// A wake promises nothing, so it reaches no sender's audit. The timer audit checks what it
    /// is for, which is that every timer fires.
    fn wake_ended(&mut self, result: &Result<Vec<u8>, SendError>) {
        self.sends.wakes_ended += 1;
        self.coverage.insert(match result {
            Ok(_) => "a wake sent through the router reached its actor",
            Err(SendError::NeverRan(_)) => "a wake sent through the router was refused",
            Err(_) => "a wake sent through the router was lost",
        });
    }
    /// One wire ID for each message, and a new attempt only after a proof that the last one failed.
    fn transmitted(
        &mut self,
        from: Process,
        envelope: &temperd_messaging::wire::Envelope,
    ) -> Result<(), String> {
        if self.audit.opaque {
            return Ok(());
        }
        let wire = WireId {
            sender: from,
            sequence: envelope.sequence,
        };
        let body = match &envelope.kind {
            Some(temperd_messaging::wire::envelope::Kind::Body(body)) => body,
            // A wake is no client's message. Nobody hears how it ends, so this audit has nothing to read.
            Some(temperd_messaging::wire::envelope::Kind::Wake(_)) => {
                self.coverage.insert("a wake crossed the network");
                return Ok(());
            }
            None => return Err("a frame with no body".into()),
        };
        let (id, _) = A::read_program(body)?;
        if let Some(other) = self.sends.wires.insert(wire, id)
            && other != id
        {
            self.audit.violation(format!(
                "wire ID {wire:?} carried messages {other} and {id}"
            ))?;
        }
        let Some(sent) = self.sends.sent.get_mut(&id) else {
            return Err(format!("message {id} went out with no send"));
        };
        if sent.wire.is_some_and(|w| w != wire) {
            let text = format!("message {id} went out under two wire IDs");
            return self.audit.violation(text);
        }
        sent.wire = Some(wire);
        sent.sender = Some(from);
        sent.transmits += 1;
        let (transmits, proofs) = (sent.transmits, sent.proofs);
        if transmits > proofs + 1 {
            return self.audit.violation(format!(
                "message {id} went out {transmits} times on {proofs} refusals"
            ));
        }
        if transmits > 1 {
            self.coverage
                .insert("a message went out again after a refusal");
        }
        Ok(())
    }
    /// A sender heard how a message ended.
    fn finished(&mut self, id: u64, result: Result<Vec<u8>, SendError>) -> Result<(), String> {
        let Some(sent) = self.sends.sent.get_mut(&id) else {
            return Err(format!("message {id} ended with no send"));
        };
        if self.audit.opaque {
            sent.result = Some(result);
            return Ok(());
        }
        if sent.result.is_some() {
            return self
                .audit
                .violation(format!("message {id} ended twice at its sender"));
        }
        sent.result = Some(result.clone());
        let (has_caller, helper) = (sent.has_caller, sent.budget_ms.is_some());
        let (transmits, waits, places) = (sent.transmits, sent.waits, sent.nodes.len());
        let budget = sent.budget_ms;
        let call = self.audit.call(id);
        let (started, ended) = (
            call.is_some_and(exec_started),
            call.and_then(super::audit::Call::ended),
        );
        match &result {
            Ok(body) => {
                self.sends.ok += 1;
                self.coverage.insert("a sender got a reply");
                let view = A::read_reply(body)?.view;
                let released = call
                    .and_then(super::audit::Call::reply)
                    .map(<[u64]>::to_vec);
                if ended != Some(super::Ended::Reply) || released.as_deref() != Some(&view) {
                    return self.audit.violation(format!(
                        "message {id}'s sender got {view:?}, and what ran released {released:?}"
                    ));
                }
                if transmits > 1 {
                    self.coverage.insert("a resend got a reply");
                }
                if places > 1 {
                    self.coverage
                        .insert("a message got through on another node");
                }
                if !has_caller && waits >= 1 {
                    self.coverage
                        .insert("a handler's message waited and got through");
                }
                if helper && waits >= 1 {
                    self.coverage
                        .insert("a send with the helper's budget waited and got through");
                }
            }
            Err(SendError::Handler(_)) => {
                self.sends.handler_errors += 1;
                self.coverage.insert("a sender got a handler's error");
                if ended != Some(super::Ended::HandlerError) {
                    return self.audit.violation(format!(
                        "message {id}'s sender got a handler's error, and it ended {ended:?}"
                    ));
                }
            }
            Err(SendError::Unknown(_)) => {
                self.sends.unknown += 1;
                self.coverage.insert("a sender got the unknown error");
                if started {
                    self.coverage
                        .insert("the unknown error covered a message that ran");
                } else {
                    self.coverage
                        .insert("the unknown error covered a message that had not run");
                }
            }
            Err(SendError::NeverRan(why)) => {
                self.sends.never_ran += 1;
                self.coverage.insert(match why {
                    NeverRan::Refused(_) => "a sender got a refusal as the never-ran error",
                    NeverRan::NoConnection => "a sender found no connection",
                    NeverRan::BudgetUsed => "a send used its budget",
                    NeverRan::TooLarge => "a message was over the size limit",
                    NeverRan::TooManyWaiting => "a send was past the peer's waiting limit",
                });
                if started {
                    return self.audit.violation(format!(
                        "message {id}'s sender heard it never ran, and its handler started"
                    ));
                }
                if let NeverRan::Refused(
                    RefuseReason::Fenced
                    | RefuseReason::ShuttingDown
                    | RefuseReason::Overloaded
                    | RefuseReason::WrongRelease,
                ) = why
                    && has_caller
                    && !helper
                {
                    self.coverage
                        .insert("a caller ended at once on a refusal that has to wait");
                }
                if *why == NeverRan::BudgetUsed {
                    if !has_caller {
                        self.coverage
                            .insert("a handler's message used up its budget");
                    }
                    if helper {
                        self.coverage.insert("a send used up the helper's budget");
                    }
                }
                // Doubling delays from the first one, each inside the budget, bound the refusals
                // that can wait. A clock can't check this, because a schedule can hold back a timer
                // for as long as it likes.
                let tuning = self.messaging_tuning.unwrap_or_default();
                let allowed = budget.unwrap_or(tuning.handler_budget_ms);
                let most = most_waits(allowed, tuning.first_delay_ms, tuning.most_delay_ms);
                if (!has_caller || helper) && waits > most + 1 {
                    return self.audit.violation(format!(
                        "message {id} waited {waits} times on a budget of {allowed} ms"
                    ));
                }
            }
        }
        Ok(())
    }

    // ---- Network steps ----

    pub(super) fn net_split(&mut self, side: Vec<u64>) -> Result<(), String> {
        let waited: BTreeSet<u64> = self
            .net
            .frames
            .values()
            .filter(|f| self.net.is_split(f.from.node, f.to.node))
            .map(|f| f.to.node)
            .collect();
        for node in waited {
            self.harmed(node, Harm::SplitApart);
        }
        let nodes = &self.nodes;
        self.net.set_split(side, |node| {
            nodes
                .get(&node)
                .map_or(0, |h| h.now().mono_ms + KEEPALIVE_MS)
        });
        Ok(())
    }
    pub(super) fn net_open(&mut self, from: u64, to: u64) -> Result<(), String> {
        if self.net.is_split(from, to) {
            return Err("a connection opened across a split".into());
        }
        let peer = self
            .nodes
            .get(&to)
            .filter(|h| !h.paused)
            .map(|h| h.node.process());
        let Some(peer) = peer else {
            return self.net_refuse_open(from, to);
        };
        let opener = self.net.opened((from, to), peer)?;
        self.coverage.insert("a connection opened");
        self.tell(opener, Input::Opened { peer: to })
    }
    pub(super) fn net_refuse_open(&mut self, from: u64, to: u64) -> Result<(), String> {
        let opener = self.net.open_failed((from, to))?;
        self.coverage.insert("a connection failed to open");
        if self.net.is_split(from, to) {
            self.harmed(from, Harm::SplitApart);
        }
        self.tell(opener, Input::OpenFailed { peer: to })
    }
    pub(super) fn net_break(&mut self, from: u64, to: u64) -> Result<(), String> {
        let split = self.net.is_split(from, to);
        let stall_ended = self
            .nodes
            .get(&from)
            .is_some_and(|h| self.net.stall_ended((from, to), h.now().mono_ms));
        let (opener, lost) = self.net.broke((from, to))?;
        self.coverage.insert("a connection broke");
        if split && stall_ended {
            self.harmed(from, Harm::SplitApart);
        }
        if lost {
            self.coverage
                .insert("an answer was lost with its connection");
        }
        self.tell(opener, Input::Broke { peer: to })
    }
    pub(super) fn net_stall(&mut self, from: u64, to: u64) -> Result<(), String> {
        let now = self.nodes.get(&from).ok_or("node not booted")?.now();
        self.coverage.insert("a peer stopped answering pings");
        self.net.stall((from, to), now.mono_ms + KEEPALIVE_MS)
    }
    /// Input for a process that is still the one on its node.
    fn tell(&mut self, process: Process, input: Input) -> Result<(), String> {
        let current = self
            .nodes
            .get(&process.node)
            .is_some_and(|h| h.node.process() == process);
        if current {
            self.router_step(process.node, input)
        } else {
            Ok(())
        }
    }
    pub(super) fn net_carry(&mut self, frame: u64, may_pass: bool) -> Result<(), String> {
        if self
            .net
            .frames
            .get(&frame)
            .is_some_and(|f| self.net.is_split(f.from.node, f.to.node))
        {
            return Err("a frame crossed a split".into());
        }
        let late = self.net.held_until(frame).is_some();
        let passed = may_pass && self.net.frames_behind().any(|f| f == frame);
        let (f, stream) = self.net.take_frame(frame, may_pass)?;
        let node = f.to.node;
        self.sends.read_order.push((node, f.envelope.sequence));
        if let Some(sent) = self
            .sends
            .wires
            .get(&WireId {
                sender: f.from,
                sequence: f.envelope.sequence,
            })
            .and_then(|id| self.sends.sent.get_mut(id))
        {
            sent.nodes.insert(node);
        }
        match self.nodes.get(&node) {
            Some(h) if h.node.process() == f.to && h.paused => {
                Err("a paused node reads nothing".into())
            }
            Some(h) if h.node.process() == f.to => {
                if self.net.peer_of(f.link) != Some(f.to) {
                    self.coverage
                        .insert("a frame arrived after its connection broke");
                }
                for (happened, harm) in [
                    (late, Harm::FrameLate),
                    (passed, Harm::FramePassed),
                    (f.copy, Harm::FrameTwice),
                ] {
                    if happened {
                        self.harmed(node, harm);
                    }
                }
                self.router_step(
                    node,
                    Input::Arrived {
                        stream,
                        envelope: f.envelope,
                    },
                )
            }
            // The process it was going to has died.
            _ => Ok(()),
        }
    }
    pub(super) fn net_answer(&mut self, stream: u64) -> Result<(), String> {
        let a = self.net.take_answer(stream)?;
        let wire = WireId {
            sender: a.to,
            sequence: a.sequence,
        };
        let id = self.sends.wires.get(&wire).copied();
        let refused = match &a.answer.kind {
            Some(answer::Kind::Refused(r)) => Some(r.refuse_reason()),
            _ => None,
        };
        if let (Some(id), Some(reason)) = (id, &refused) {
            if let Some(sent) = self.sends.sent.get_mut(&id) {
                sent.proofs += 1;
                sent.heard.push(reason.clone());
                if matches!(
                    reason,
                    RefuseReason::Fenced
                        | RefuseReason::ShuttingDown
                        | RefuseReason::Overloaded
                        | RefuseReason::MailboxFull
                        | RefuseReason::WrongRelease
                ) {
                    sent.waits += 1;
                }
            }
            self.coverage.insert(match reason {
                RefuseReason::Moved { .. } => "a sender heard moved",
                RefuseReason::Fenced => "a sender heard fenced",
                RefuseReason::MailboxFull => "a sender heard mailbox full",
                RefuseReason::AtCapacity => "a sender heard at capacity",
                RefuseReason::ShuttingDown => "a sender heard shutting down",
                RefuseReason::LoadFailed => "a sender heard load failed",
                RefuseReason::Overloaded => "a sender heard overloaded",
                RefuseReason::OutOfFiles => "a sender heard out of files",
                RefuseReason::WrongRelease => "a sender heard wrong release",
                RefuseReason::CannotRun => "a sender heard cannot run",
                RefuseReason::AtItsCap => "a sender heard at its cap",
            });
        }
        self.tell(
            a.to,
            Input::Answered {
                id: wire,
                answer: a.answer,
            },
        )?;
        // With a caller and no budget, a refusal that has to wait ends the send there and then.
        if let (Some(id), Some(reason)) = (id, refused)
            && matches!(
                reason,
                RefuseReason::Fenced
                    | RefuseReason::ShuttingDown
                    | RefuseReason::Overloaded
                    | RefuseReason::WrongRelease
            )
            && let Some(sent) = self.sends.sent.get(&id)
            && sent.has_caller
            && sent.budget_ms.is_none()
            && sent.result.is_none()
            && !sent.sender_died
        {
            let text = format!("message {id} has a caller and is still going after {reason:?}");
            return self.audit.violation(text);
        }
        Ok(())
    }

    /// The network's steps that make progress: an open finishes, a frame or an answer arrives, and
    /// a sender hears of a peer that is gone.
    #[must_use]
    pub fn net_steps(&self) -> Vec<super::Step> {
        use super::Step;
        let up = |n: u64| self.nodes.get(&n).is_some_and(|h| !h.paused);
        let current = |p: Process| {
            self.nodes
                .get(&p.node)
                .is_some_and(|h| h.node.process() == p)
        };
        let waits = |id: u64| {
            self.net
                .held_until(id)
                .is_some_and(|until| until > self.wall)
        };
        let mut steps = vec![];
        steps.extend(
            self.net
                .opening()
                .filter(|(from, _)| up(*from))
                .map(|(from, to)| {
                    if self.net.is_split(from, to) {
                        Step::NetRefuseOpen(from, to)
                    } else {
                        Step::NetOpen(from, to)
                    }
                }),
        );
        steps.extend(
            self.net
                .next_frames()
                .filter(|id| {
                    let f = &self.net.frames[id];
                    !self.net.is_split(f.from.node, f.to.node)
                        && !waits(*id)
                        && (!current(f.to) || up(f.to.node))
                })
                .map(Step::NetCarry),
        );
        steps.extend(
            self.net
                .answers
                .iter()
                .filter(|(_, a)| !self.net.is_split(a.by, a.to.node))
                .filter(|(_, a)| !current(a.to) || up(a.to.node))
                .map(|(stream, _)| Step::NetAnswer(*stream)),
        );
        for ((from, to), opener) in self.net.links() {
            let gone = self.net.peer_of((from, to)).is_some_and(|p| !current(p));
            let stall_ended = self
                .nodes
                .get(&from)
                .is_some_and(|h| self.net.stall_ended((from, to), h.now().mono_ms));
            if (gone || stall_ended) && current(opener) && up(from) {
                steps.push(Step::NetBreak(from, to));
            }
        }
        steps
    }
    /// The network's faults: an open fails, a connection breaks, a frame on a broken one is lost.
    #[must_use]
    pub fn net_fault_steps(&self) -> Vec<super::Step> {
        use super::Step;
        let up = |n: u64| self.nodes.get(&n).is_some_and(|h| !h.paused);
        let mut steps = vec![];
        steps.extend(
            self.net
                .opening()
                .filter(|(from, _)| up(*from))
                .map(|(from, to)| Step::NetRefuseOpen(from, to)),
        );
        steps.extend(
            self.net
                .links()
                .filter(|((from, _), _)| up(*from))
                .map(|((from, to), _)| Step::NetBreak(from, to)),
        );
        steps.extend(
            self.net
                .links()
                .filter(|((from, _), _)| up(*from))
                .map(|((from, to), _)| Step::NetStall(from, to)),
        );
        steps.extend(self.net.frames_on_broken().map(Step::NetLose));
        steps
    }
    /// What the transport promises never to do: a frame arrives twice, or passes another on its
    /// connection. Only a cluster of an actor that has to cope anyway takes these, since the test
    /// actor's audit holds Messaging to that promise.
    #[must_use]
    pub fn net_disorder_steps(&self) -> Vec<super::Step> {
        use super::Step;
        let mut steps: Vec<Step> = self.net.frames.keys().copied().map(Step::NetCopy).collect();
        steps.extend(self.net.frames_behind().map(Step::NetPass));
        steps.retain(|step| match step {
            Step::NetPass(frame) => {
                let f = &self.net.frames[frame];
                let to = f.to;
                !self.net.is_split(f.from.node, to.node)
                    && self.net.held_until(*frame).is_none()
                    && self
                        .nodes
                        .get(&to.node)
                        .is_none_or(|h| h.node.process() != to || !h.paused)
            }
            _ => true,
        });
        steps
    }
    /// The counts a storm reads, for every node booted now.
    #[must_use]
    pub fn messaging_counts(&self, node: u64) -> Option<temperd_messaging::core::Counts> {
        Some(self.nodes.get(&node)?.node.router()?.messaging().counts())
    }
    /// A node's monotonic clock.
    #[must_use]
    pub fn mono_ms(&self, node: u64) -> u64 {
        self.nodes.get(&node).map_or(0, |h| h.now().mono_ms)
    }
    /// What the whole run cost, on live nodes and dead ones.
    #[must_use]
    pub fn messaging_measures(&self) -> Measures {
        let mut measures = self.sends.measures;
        for host in self.nodes.values() {
            if let Some(router) = host.node.router() {
                measures.add_counts(&router.messaging().counts());
            }
        }
        measures
    }
}

fn exec_started(call: &super::audit::Call) -> bool {
    call.started()
}

/// How many doubling delays fit in a budget.
fn most_waits(budget_ms: u64, first_ms: u64, most_ms: u64) -> u32 {
    let (mut spent, mut delay, mut waits) = (0u64, first_ms.max(1), 0);
    while spent.saturating_add(delay) <= budget_ms {
        spent += delay;
        delay = delay.saturating_mul(2).min(most_ms.max(1));
        waits += 1;
    }
    waits
}
