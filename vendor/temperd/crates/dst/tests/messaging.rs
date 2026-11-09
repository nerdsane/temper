//! Messaging over the simulated network, one written schedule per failure in the design. The audit
//! watches each one, and it fails a step the moment something it can see goes wrong. Each step also
//! has to keep what Model 2 of `models/messaging_placement.qnt` says, as `model_two_holds` lists it.
use std::collections::BTreeSet;
use temperd_dst::exec::{ExecTuning, HookMode, Op};
use temperd_dst::messaging::{KEEPALIVE_MS, MessagingTuning};
use temperd_dst::scenarios::tuning_for;
use temperd_dst::{Cluster, Ended, IoId, Schedule, Step, Tuning};
use temperd_execution::RefuseReason;
use temperd_messaging::wire::answer;
use temperd_messaging::{NeverRan, SendError, WireId};
use temperd_ownership::store::Operation;
use temperd_ownership::{LEASE_MS, RENEW_MS, owner_key};

const ACTOR: &str = "account/42";
const OTHER: &str = "account/43";

struct Run {
    c: Cluster,
    rng: Schedule,
    nodes: Vec<u64>,
    /// Handlers on this node get no more turns, so what they hold stays held.
    held: Option<u64>,
    /// These handlers stay at their `Op::Await` until `free` lets them go on.
    awaiting: BTreeSet<u64>,
    /// These requests to the bucket stay where they are until a schedule moves them.
    held_io: BTreeSet<IoId>,
    /// A schedule says when no node has room. Until then, no frame may ask to wait for it.
    all_full: bool,
    loaded_limit: usize,
}

impl Run {
    fn new(nodes: &[u64]) -> Self {
        Self::tuned(nodes, ExecTuning::default(), MessagingTuning::default())
    }
    fn tuned(nodes: &[u64], execution: ExecTuning, messaging: MessagingTuning) -> Self {
        let mut run = Self {
            c: Cluster::new(),
            rng: Schedule::seeded(1),
            nodes: nodes.to_vec(),
            held: None,
            awaiting: BTreeSet::new(),
            held_io: BTreeSet::new(),
            all_full: false,
            loaded_limit: execution.loaded_limit,
        };
        run.step(Step::UseEngine(execution));
        run.step(Step::UseRouter(Some(messaging)));
        for node in nodes {
            run.step(Step::Boot(*node));
        }
        run.settle();
        run
    }
    fn step(&mut self, step: Step) {
        let drained = self.drained_send(&step);
        self.c.step(step).unwrap();
        if let Some(id) = drained {
            assert!(
                self.c.sends.sent[&id].result.is_some(),
                "message {id} has a caller, heard a drain, and has not ended"
            );
        }
        self.model_two_holds();
    }
    /// The caller this answer tells of a drain.
    fn drained_send(&self, step: &Step) -> Option<u64> {
        let Step::NetAnswer(id) = step else {
            return None;
        };
        let waiting = self.c.net.answers.get(id)?;
        let Some(answer::Kind::Refused(refusal)) = &waiting.answer.kind else {
            return None;
        };
        if refusal.refuse_reason() != RefuseReason::ShuttingDown {
            return None;
        }
        let wire = WireId {
            sender: waiting.to,
            sequence: waiting.sequence,
        };
        self.c
            .sends
            .sent
            .iter()
            .find(|(_, s)| s.wire == Some(wire) && s.has_caller && s.budget_ms.is_none())
            .map(|(id, _)| *id)
    }
    /// Model 2's safety properties, which hold after every step of every schedule here. Two of them
    /// are checked elsewhere: `drainEnds` by `drained_send`, and `atMostOnce` by the audit.
    fn model_two_holds(&self) {
        for node in &self.nodes {
            // loadedBounded
            if let Some(engine) = self.c.engine(*node) {
                let loaded = engine.execution().loaded_count();
                assert!(
                    loaded <= self.loaded_limit,
                    "node {node} has {loaded} loaded"
                );
            }
            // stopEndsSends
            if let Some(core) = self.c.messaging_core(*node) {
                assert!(
                    !self.c.stopped(*node) || core.sends_in_progress() == 0,
                    "node {node} stopped with sends left"
                );
            }
        }
        for (id, sent) in &self.c.sends.sent {
            // noPassWithoutProof
            assert!(
                sent.nodes.len() as u32 <= sent.proofs + 1,
                "message {id} reached {:?} on {} refusals",
                sent.nodes,
                sent.proofs
            );
            // neverRanMeansNotRun
            if matches!(sent.result, Some(Err(SendError::NeverRan(_)))) {
                assert!(
                    !self.started(*id),
                    "message {id} ran, and heard it never did"
                );
            }
        }
        // waitOnlyWhenAllFull, for what the wire shows. waitOnlyWithFlag is Execution's own check on
        // the flag, and the schedules below watch what a message without it hears.
        for frame in self.c.net.frames.values() {
            assert!(
                self.all_full || !frame.envelope.may_wait_for_room,
                "a frame asks to wait while a node has room: {:?}",
                frame.envelope.actor
            );
        }
    }
    fn progress(&self) -> Vec<Step> {
        let mut options = self.c.io_steps();
        options.extend(self.c.net_steps());
        for node in &self.nodes {
            if self.held != Some(*node) {
                options.extend(self.c.executor_steps(*node));
            }
        }
        options.retain(|step| match step {
            Step::Wake(node, work) => self
                .c
                .task_message(*node, *work)
                .is_none_or(|m| !self.awaiting.contains(&m)),
            Step::Apply(id) | Step::Deliver(id) => !self.held_io.contains(id),
            _ => true,
        });
        options
    }
    /// Every step that makes progress, in a seeded order, until none is left.
    fn settle(&mut self) {
        self.settle_until(|_| false);
    }
    fn settle_until(&mut self, done: impl Fn(&Cluster) -> bool) {
        for _ in 0..20_000 {
            if done(&self.c) {
                return;
            }
            let options = self.progress();
            if options.is_empty() {
                return;
            }
            let step = options[self.rng.choose(options.len())].clone();
            self.step(step);
        }
        panic!("the cluster did not settle");
    }
    /// Time passes in small steps, and every node that is up keeps its lease.
    fn time_passes(&mut self, ms: u64) {
        let mut left = ms;
        while left > 0 {
            let slice = left.min(250);
            left -= slice;
            self.step(Step::Advance(slice));
            for node in self.nodes.clone() {
                if self.c.booted(node) && !self.c.paused(node) {
                    self.step(Step::Timer(node));
                }
            }
            self.settle();
        }
    }
    /// A send with a caller and no budget.
    fn send(&mut self, node: u64, actor: &str, id: u64, program: Vec<Op>) {
        self.step(Step::Send {
            node,
            actor: actor.into(),
            id,
            program,
            limit_ms: None,
            wait_ms: None,
            has_caller: true,
            retry_ms: None,
        });
    }
    fn send_with_budget(
        &mut self,
        node: u64,
        actor: &str,
        id: u64,
        program: Vec<Op>,
        budget_ms: u64,
    ) {
        self.step(Step::Send {
            node,
            actor: actor.into(),
            id,
            program,
            limit_ms: None,
            wait_ms: None,
            has_caller: true,
            retry_ms: Some(budget_ms),
        });
    }
    /// The actor loads on this node, because a message for it starts there.
    fn load_on(&mut self, node: u64, actor: &str, id: u64) {
        self.send(node, actor, id, vec![Op::Write]);
        self.settle();
        assert!(self.reply_of(id).is_some(), "{:?}", self.c.sends.sent[&id]);
        assert_eq!(self.c.audit.call(id).unwrap().node, node);
    }
    fn result_of(&self, id: u64) -> &Result<Vec<u8>, SendError> {
        self.c.sends.sent[&id]
            .result
            .as_ref()
            .unwrap_or_else(|| panic!("message {id} has not ended"))
    }
    fn never_ran(&self, id: u64) -> NeverRan {
        match self.result_of(id) {
            Err(SendError::NeverRan(why)) => why.clone(),
            other => panic!("message {id}: expected the never-ran error, got {other:?}"),
        }
    }
    fn unknown(&self, id: u64) -> String {
        match self.result_of(id) {
            Err(SendError::Unknown(why)) => why.clone(),
            other => panic!("message {id}: expected the unknown error, got {other:?}"),
        }
    }
    fn reply_of(&self, id: u64) -> Option<Vec<u64>> {
        self.c
            .audit
            .call(id)
            .and_then(|m| m.reply())
            .map(<[u64]>::to_vec)
    }
    fn started(&self, id: u64) -> bool {
        self.c.audit.call(id).is_some_and(|m| m.started())
    }
    /// The only frame on its way from this node.
    fn frame_from(&self, node: u64) -> u64 {
        let frames: Vec<u64> = self
            .c
            .net
            .frames
            .iter()
            .filter(|(_, f)| f.link.0 == node)
            .map(|(id, _)| *id)
            .collect();
        assert_eq!(frames.len(), 1, "{frames:?}");
        frames[0]
    }
    /// The bucket answers and connections open until a frame leaves this node, with no frame or
    /// answer moving.
    fn settle_to_wire(&mut self, node: u64) {
        for _ in 0..1_000 {
            if self.c.net.frames.values().any(|f| f.link.0 == node) {
                return;
            }
            let mut options = self.c.io_steps();
            options.extend(
                self.c
                    .net_steps()
                    .into_iter()
                    .filter(|s| matches!(s, Step::NetOpen(..))),
            );
            let step = options
                .first()
                .expect("nothing left to do, and no frame went out")
                .clone();
            self.step(step);
        }
        panic!("no frame went out");
    }
    /// Everything that makes progress, except that every connection fails to open.
    fn settle_partitioned(&mut self) {
        for _ in 0..1_000 {
            let Some(step) = self.progress().into_iter().next() else {
                return;
            };
            self.step(match step {
                Step::NetOpen(from, to) => Step::NetRefuseOpen(from, to),
                other => other,
            });
        }
        panic!("the cluster did not settle");
    }
}

/// Schedules for placement and draining, which fill and free nodes.
impl Run {
    fn seeded(seed: u64, nodes: &[u64], execution: ExecTuning) -> Self {
        let mut run = Self::tuned(nodes, execution, MessagingTuning::default());
        run.rng = Schedule::seeded(seed);
        run
    }
    /// A handler that stays running until `free` lets it go on.
    fn occupy(&mut self, node: u64, actor: &str, id: u64) {
        self.awaiting.insert(id);
        self.send(node, actor, id, vec![Op::Await, Op::Write]);
        self.settle();
        assert!(self.started(id), "{:?}", self.c.sends.sent[&id]);
        assert_eq!(self.c.audit.call(id).unwrap().node, node);
    }
    /// One running handler per slot on this node. The next message for a new actor finds no room.
    fn fill(&mut self, node: u64, first_id: u64) {
        for i in 0..self.loaded_limit as u64 {
            self.occupy(node, &format!("filler/{node}/{i}"), first_id + i);
        }
    }
    fn free(&mut self, id: u64) {
        self.awaiting.remove(&id);
        self.settle();
    }
    /// Every node renews its lease, which says how many actors it has loaded.
    fn leases_show_the_load(&mut self) {
        self.time_passes(RENEW_MS + 1);
    }
    /// A write to the actor's owner record, on its way from this node.
    fn record_writes(&self, node: u64, actor: &str) -> Vec<IoId> {
        let key = owner_key(actor);
        self.c
            .operations()
            .filter(|(id, op, done)| {
                !done
                    && id.process().node == node
                    && matches!(op, Operation::Put { key: k, .. } if *k == key)
            })
            .map(|(id, _, _)| id)
            .collect()
    }
    fn took_path(&self, path: &str) -> bool {
        self.c.coverage.contains(path)
    }
    /// The node whose engine read this message.
    fn node_of(&self, id: u64) -> u64 {
        self.c.audit.call(id).unwrap().node
    }
}

/// A route on node 1 to the actor on node 2, with the connection open.
fn with_route() -> Run {
    let mut run = Run::new(&[1, 2, 3]);
    run.load_on(2, ACTOR, 1);
    run.send(1, ACTOR, 2, vec![Op::Write]);
    run.settle();
    assert_eq!(run.reply_of(2), Some(vec![1, 2]));
    assert_eq!(run.c.audit.call(2).unwrap().node, 2);
    run
}

#[test]
fn a_message_crosses_two_engines_and_comes_back() {
    let mut run = with_route();
    assert_eq!(
        run.c.sends.sent[&1].transmits, 0,
        "that one stayed on its node"
    );
    assert_eq!(run.c.sends.sent[&2].transmits, 1);
    assert!(run.result_of(2).is_ok());
    assert!(run.c.sends.unfinished().is_empty());
    // The route stays, so the next message needs no lookup and the same connection serves it.
    let reads = run.c.messaging_counts(1).unwrap().lookup_reads;
    run.send(1, ACTOR, 3, vec![Op::Write]);
    run.settle();
    assert!(run.result_of(3).is_ok());
    assert_eq!(run.c.messaging_counts(1).unwrap().lookup_reads, reads);
    assert_eq!(run.reply_of(3), Some(vec![1, 2, 3]));
}

/// F1. A route goes stale. The sender hears one refusal, sends once more, and the handler runs once.
#[test]
fn f1_a_stale_route_costs_one_refusal_and_one_resend() {
    let mut run = with_route();
    // Node 3 takes the actor from under node 2, whose lease reads as absent for a moment.
    run.step(Step::Configure(Tuning {
        peers_look_dead: true,
        ..tuning_for(0)
    }));
    run.send(3, ACTOR, 3, vec![Op::Write]);
    run.settle();
    run.step(Step::Configure(tuning_for(0)));
    assert_eq!(run.c.audit.call(3).unwrap().node, 3);
    assert!(run.result_of(3).is_ok(), "{:?}", run.c.sends.sent[&3]);
    // Node 2 finds out by trying to use the actor.
    run.send(2, ACTOR, 4, vec![Op::Write]);
    run.settle();

    run.send(1, ACTOR, 5, vec![Op::Write]);
    run.settle();
    let sent = &run.c.sends.sent[&5];
    assert_eq!((sent.transmits, sent.proofs), (2, 1), "{sent:?}");
    assert_eq!(run.c.audit.call(5).unwrap().node, 3);
    assert!(run.started(5));
    assert!(run.result_of(5).is_ok());
    assert!(run.c.coverage.contains("a sender heard moved"));
}

/// F2. The owner has died, and the connection has noticed. A caller hears at once that nothing ran.
#[test]
fn f2_a_dead_owner_ends_a_caller_at_once_and_a_clients_retry_claims_it_later() {
    let mut run = with_route();
    run.step(Step::Crash(2));
    run.settle();
    run.send(1, ACTOR, 3, vec![Op::Write]);
    run.settle();
    assert_eq!(run.never_ran(3), NeverRan::NoConnection);
    assert!(!run.started(3));
    // The client tries again after the lease runs out, and the actor loads on the sender's node.
    run.time_passes(LEASE_MS + 1_000);
    run.send(1, ACTOR, 4, vec![Op::Write]);
    run.settle();
    assert!(run.result_of(4).is_ok(), "{:?}", run.c.sends.sent[&4]);
    assert_eq!(run.c.audit.call(4).unwrap().node, 1);
}

/// F2 again. A handler's message on the same schedule gets through by itself.
#[test]
fn f2_a_handlers_message_waits_out_a_dead_owner() {
    let mut run = Run::new(&[1, 2, 3]);
    run.load_on(2, ACTOR, 1);
    run.load_on(1, OTHER, 2);
    run.send(1, ACTOR, 3, vec![Op::Read]);
    run.settle();
    run.step(Step::Crash(2));
    run.settle();
    // This handler runs on node 1 and sends to the actor on the dead node.
    run.send(
        1,
        OTHER,
        4,
        vec![Op::Send {
            to: ACTOR.into(),
            id: 5,
        }],
    );
    run.settle();
    assert!(run.result_of(4).is_ok());
    assert!(
        run.c.sends.sent[&5].result.is_none(),
        "it is waiting for the lease"
    );
    run.time_passes(LEASE_MS + 5_000);
    assert!(run.result_of(5).is_ok(), "{:?}", run.c.sends.sent[&5]);
    assert!(run.started(5));
    assert_ne!(run.c.audit.call(5).unwrap().node, 2);
}

/// F2 again. A partition with a live lease. A caller ends at once, and a handler's message spends
/// its budget of 20 s.
#[test]
fn f2_a_partition_ends_a_caller_at_once_and_counts_a_handlers_message_at_its_budget() {
    let mut run = Run::new(&[1, 2]);
    run.load_on(2, ACTOR, 1);
    run.load_on(1, OTHER, 2);
    run.send(1, ACTOR, 3, vec![Op::Write]);
    run.settle_partitioned();
    assert_eq!(run.never_ran(3), NeverRan::NoConnection);

    let began = run.c.mono_ms(1);
    run.send(
        1,
        OTHER,
        4,
        vec![Op::Send {
            to: ACTOR.into(),
            id: 5,
        }],
    );
    run.settle_partitioned();
    assert_eq!(run.c.messaging_counts(1).unwrap().handler_send_errors, 0);
    for _ in 0..400 {
        run.step(Step::Advance(100));
        run.step(Step::Timer(1));
        run.step(Step::Timer(2));
        run.settle_partitioned();
        if run.c.sends.sent[&5].result.is_some() {
            break;
        }
    }
    let spent = run.c.mono_ms(1) - began;
    assert_eq!(run.never_ran(5), NeverRan::BudgetUsed);
    assert!((15_000..=20_000).contains(&spent), "{spent} ms");
    assert_eq!(run.c.messaging_counts(1).unwrap().handler_send_errors, 1);
    assert!(!run.started(5));
}

/// F3. A connection breaks during a call. The sender hears the same thing whether the frame got
/// there or not, because it cannot tell.
#[test]
fn f3_a_break_gives_the_same_error_whether_or_not_the_frame_arrived() {
    let mut run = with_route();
    run.send(1, ACTOR, 3, vec![Op::Write]);
    let frame = run.frame_from(1);
    run.step(Step::NetCarry(frame));
    run.step(Step::NetBreak(1, 2));
    let delivered = run.unknown(3);
    run.settle();
    assert!(run.started(3), "the handler ran");
    assert_eq!(run.c.audit.call(3).unwrap().ended(), Some(Ended::Reply));
    assert!(
        run.c
            .coverage
            .contains("an answer was lost with its connection")
    );
    drop(run);

    let mut run = with_route();
    run.send(1, ACTOR, 3, vec![Op::Write]);
    let frame = run.frame_from(1);
    run.step(Step::NetBreak(1, 2));
    run.step(Step::NetLose(frame));
    let lost = run.unknown(3);
    run.settle();
    assert!(!run.started(3), "the handler did not run");
    assert_eq!(delivered, lost);
    drop(run);

    // A frame already sent can still arrive after the break.
    let mut run = with_route();
    run.send(1, ACTOR, 3, vec![Op::Write]);
    let frame = run.frame_from(1);
    run.step(Step::NetBreak(1, 2));
    run.step(Step::NetCarry(frame));
    run.settle();
    assert!(run.started(3));
    assert!(
        run.c
            .coverage
            .contains("a frame arrived after its connection broke")
    );
    assert_eq!(run.c.sends.sent[&3].transmits, 1, "nothing went again");
}

/// F4. The owner dies during a wait. The wait ends, and the next message gets through.
#[test]
fn f4_a_crash_during_a_wait_ends_the_wait() {
    let mut run = with_route();
    run.send(1, ACTOR, 3, vec![Op::Write]);
    run.step(Step::Crash(2));
    run.settle();
    assert_eq!(run.unknown(3), "the connection broke");
    run.time_passes(LEASE_MS + 1_000);
    run.send(3, ACTOR, 4, vec![Op::Write]);
    run.settle();
    assert!(run.result_of(4).is_ok(), "{:?}", run.c.sends.sent[&4]);
    assert_eq!(run.c.audit.call(4).unwrap().node, 3);
}

/// F5. The owner stalls. Keepalive ends the wait, and the handler finishes when the node comes back.
#[test]
fn f5_a_stall_ends_the_wait_at_keepalive_and_the_handler_still_finishes() {
    let mut run = with_route();
    run.send(1, ACTOR, 3, vec![Op::Await, Op::Write]);
    run.settle_until(|c| c.audit.call(3).is_some_and(|m| m.started()));
    assert!(run.c.sends.sent[&3].result.is_none());
    run.step(Step::Pause(2));
    run.step(Step::NetStall(1, 2));
    run.time_passes(KEEPALIVE_MS - 1);
    assert!(
        run.c.sends.sent[&3].result.is_none(),
        "keepalive gave up early"
    );
    run.time_passes(1);
    assert_eq!(run.unknown(3), "the connection broke");
    run.step(Step::Resume(2));
    run.time_passes(1_000);
    assert!(
        run.c.audit.call(3).unwrap().ended().is_some(),
        "the handler finished"
    );
    assert_eq!(run.c.sends.sent[&3].transmits, 1);
}

/// F7. Two senders on two nodes. Handlers run in the order the frames reached the node.
#[test]
fn f7_handlers_run_in_the_order_frames_reached_the_node() {
    for first_from in [1, 2] {
        let mut run = Run::new(&[1, 2, 3]);
        run.load_on(3, ACTOR, 1);
        run.send(1, ACTOR, 2, vec![Op::Write]);
        run.settle_to_wire(1);
        run.send(2, ACTOR, 3, vec![Op::Write]);
        run.settle_to_wire(2);
        let second_from = 3 - first_from;
        let first = run.frame_from(first_from);
        let second = run.frame_from(second_from);
        run.step(Step::NetCarry(first));
        run.step(Step::NetCarry(second));
        run.settle();
        let (first_id, second_id) = (first_from + 1, second_from + 1);
        assert_eq!(run.reply_of(first_id), Some(vec![1, first_id]));
        assert_eq!(run.reply_of(second_id), Some(vec![1, first_id, second_id]));
        assert!(run.result_of(2).is_ok() && run.result_of(3).is_ok());
    }
}

/// F8. The sending node dies. The handler still runs, and its reply goes nowhere.
#[test]
fn f8_a_dead_sender_loses_only_its_reply() {
    let mut run = with_route();
    run.send(1, ACTOR, 3, vec![Op::Write]);
    let frame = run.frame_from(1);
    run.step(Step::NetCarry(frame));
    run.step(Step::Crash(1));
    run.settle();
    assert!(run.started(3));
    assert_eq!(run.reply_of(3), Some(vec![1, 2, 3]));
    let sent = &run.c.sends.sent[&3];
    assert!(sent.sender_died && sent.result.is_none(), "{sent:?}");
    assert!(run.c.sends.unfinished().is_empty());
}

/// The retry helper during a takeover: a refusal that has to wait draws on the budget, and the
/// message reaches the new owner.
#[test]
fn the_helper_reaches_the_new_owner_during_a_takeover() {
    let mut run = with_route();
    run.step(Step::Crash(2));
    run.settle();
    run.send_with_budget(1, ACTOR, 3, vec![Op::Write], LEASE_MS + 10_000);
    run.settle();
    assert!(
        run.c.sends.sent[&3].result.is_none(),
        "it is waiting for the lease"
    );
    run.time_passes(LEASE_MS + 5_000);
    assert!(run.result_of(3).is_ok(), "{:?}", run.c.sends.sent[&3]);
    assert_eq!(run.c.audit.call(3).unwrap().node, 1);
}

/// A full mailbox can clear up, so a budget from the helper waits it out. A send with no budget
/// from the helper hears at once.
#[test]
fn a_full_mailbox_waits_only_with_the_helpers_budget() {
    let mut run = Run::tuned(
        &[1, 2],
        ExecTuning {
            mailbox_limit: 1,
            ..ExecTuning::default()
        },
        MessagingTuning::default(),
    );
    run.load_on(2, ACTOR, 1);
    // One handler runs and stays running, and one message waits behind it.
    run.send(2, ACTOR, 2, vec![Op::Hang]);
    run.settle_until(|c| c.audit.call(2).is_some_and(|m| m.started()));
    run.held = Some(2);
    run.send(2, ACTOR, 3, vec![Op::Read]);
    run.settle();
    assert!(run.started(2) && !run.started(3));

    run.send(1, ACTOR, 4, vec![Op::Write]);
    run.settle();
    assert_eq!(
        run.never_ran(4),
        NeverRan::Refused(RefuseReason::MailboxFull)
    );

    run.send_with_budget(1, ACTOR, 5, vec![Op::Read], 1_000);
    run.settle();
    assert!(run.c.sends.sent[&5].result.is_none(), "it waits");
    assert_eq!(run.c.sends.sent[&5].waits, 1);
    let reads = run.c.messaging_counts(1).unwrap().lookup_reads;
    run.time_passes(2_000);
    // The route stood, so it tried the same node again, and then its budget ran out.
    assert_eq!(run.never_ran(5), NeverRan::BudgetUsed);
    assert!(run.c.sends.sent[&5].waits > 1);
    assert_eq!(run.c.sends.sent[&5].nodes.len(), 1);
    assert_eq!(run.c.messaging_counts(1).unwrap().lookup_reads, reads);
    assert!(!run.started(5));
}

/// The rest of the table: a failed load and the unknown error get no retry, even with a budget.
#[test]
fn a_failed_load_and_the_unknown_error_get_no_retry_from_the_helper() {
    let idle_ms = 300;
    let mut run = Run::tuned(
        &[1, 2],
        ExecTuning {
            idle_ms,
            ..ExecTuning::default()
        },
        MessagingTuning::default(),
    );
    run.send(2, ACTOR, 1, vec![Op::Write, Op::SetHook(HookMode::Fail)]);
    run.settle();
    assert!(run.result_of(1).is_ok(), "{:?}", run.c.sends.sent[&1]);
    run.time_passes(2_000);
    run.send(1, ACTOR, 2, vec![Op::Read]);
    run.settle();
    let first = run.c.sends.sent[&2].clone();
    // The next load fails, and the helper's budget buys nothing.
    run.send_with_budget(2, ACTOR, 3, vec![Op::Read], 30_000);
    run.settle();
    let helped = &run.c.sends.sent[&3];
    assert_eq!(
        helped.result,
        Some(Err(SendError::NeverRan(NeverRan::Refused(
            RefuseReason::LoadFailed
        )))),
        "{first:?} {helped:?}"
    );
    assert_eq!(helped.waits, 0);
    drop(run);

    let mut run = with_route();
    run.send_with_budget(1, ACTOR, 3, vec![Op::Write], 30_000);
    let frame = run.frame_from(1);
    run.step(Step::NetCarry(frame));
    run.step(Step::NetBreak(1, 2));
    assert_eq!(run.unknown(3), "the connection broke");
    run.settle();
    assert_eq!(run.c.sends.sent[&3].transmits, 1, "nothing went again");
}

// ---- Draining ----

const SEEDS: std::ops::Range<u64> = 0..8;

/// Messages from nodes 1 and 3, from callers and from handlers, on their way to node 2. Node 2 holds
/// the actor, and some seeded part of the burst has moved when this returns.
fn burst(seed: u64, callers: &[u64], handlers: &[u64]) -> Run {
    let mut run = Run::seeded(seed, &[1, 2, 3], ExecTuning::default());
    run.load_on(2, ACTOR, 1);
    run.load_on(1, "sender/1", 2);
    run.load_on(3, "sender/3", 3);
    run.send(1, ACTOR, 4, vec![Op::Read]);
    run.send(3, ACTOR, 5, vec![Op::Read]);
    run.settle();
    for (i, id) in callers.iter().enumerate() {
        let node = if i % 2 == 0 { 1 } else { 3 };
        run.send(node, ACTOR, *id, vec![Op::Write]);
    }
    for (i, id) in handlers.iter().enumerate() {
        let (node, sender) = if i % 2 == 0 {
            (1, "sender/1")
        } else {
            (3, "sender/3")
        };
        run.send(
            node,
            sender,
            id + 1_000,
            vec![Op::Send {
                to: ACTOR.into(),
                id: *id,
            }],
        );
    }
    for _ in 0..run.rng.choose(80) {
        let options = run.progress();
        if options.is_empty() {
            break;
        }
        let step = options[run.rng.choose(options.len())].clone();
        run.step(step);
    }
    run
}

/// Shut down an owner during a burst. No time passes, so a caller that has ended has ended at once.
/// Each message from a handler gets through or is counted, in the time its budget allows.
#[test]
fn a_drain_during_a_burst_ends_each_caller_at_once_and_each_handlers_message_within_20_s() {
    let callers: Vec<u64> = (100..112).collect();
    let handlers: Vec<u64> = (200..208).collect();
    let mut drains = 0;
    for seed in SEEDS {
        let mut run = burst(seed, &callers, &handlers);
        run.step(Step::Shutdown(2));
        run.settle();
        for id in &callers {
            match run.result_of(*id) {
                Ok(_) => assert!(run.started(*id)),
                Err(SendError::NeverRan(why)) => {
                    assert!(!run.started(*id), "{why:?}");
                    drains += u32::from(*why == NeverRan::Refused(RefuseReason::ShuttingDown));
                }
                Err(other) => panic!("message {id} heard {other:?}"),
            }
        }
        run.time_passes(20_000);
        assert!(run.c.sends.unfinished().is_empty());
        let mut failed = 0;
        for id in &handlers {
            match run.result_of(*id) {
                Ok(_) => assert!(run.started(*id)),
                Err(SendError::NeverRan(_)) => failed += 1,
                Err(other) => panic!("message {id} heard {other:?}"),
            }
        }
        let counted: u64 = [1, 3]
            .iter()
            .map(|n| run.c.messaging_counts(*n).unwrap().handler_send_errors)
            .sum();
        assert_eq!(counted, failed, "seed {seed}");
    }
    assert!(drains > 0, "no caller heard a drain");
}

/// The other way a handler's message ends: nothing can take it, so its budget runs out, and it is
/// counted by the sending node.
#[test]
fn a_handlers_message_that_finds_no_node_up_is_counted_within_20_s() {
    let mut run = Run::seeded(1, &[1, 2], ExecTuning::default());
    run.load_on(2, ACTOR, 1);
    run.load_on(1, "sender/1", 2);
    run.step(Step::Shutdown(2));
    run.settle();
    run.send(
        1,
        "sender/1",
        4,
        vec![Op::Send {
            to: ACTOR.into(),
            id: 5,
        }],
    );
    run.settle_until(|c| c.sends.sent.contains_key(&5));
    let began = run.c.mono_ms(1);
    run.step(Step::Shutdown(1));
    run.settle();
    while run.c.sends.sent[&5].result.is_none() {
        assert!(run.c.mono_ms(1) - began <= 20_000, "it outlived its budget");
        run.time_passes(250);
    }
    assert_eq!(run.never_ran(5), NeverRan::BudgetUsed);
    assert!(!run.started(5));
    assert_eq!(run.c.messaging_counts(1).unwrap().handler_send_errors, 1);
    assert!(run.took_path("messaging: refusal drew on a budget"));
}

/// A handler running at the drain finishes and answers. Messages behind it hear at once, and the next
/// node takes the actor with what that handler wrote.
#[test]
fn a_drain_lets_the_running_handler_finish_and_refuses_what_waits_behind_it() {
    let mut run = Run::seeded(1, &[1, 2, 3], ExecTuning::default());
    run.load_on(2, ACTOR, 1);
    run.send(1, ACTOR, 2, vec![Op::Read]);
    run.settle();
    run.awaiting.insert(3);
    run.send(1, ACTOR, 3, vec![Op::Await, Op::Write]);
    run.settle();
    assert!(run.started(3));
    run.send(1, ACTOR, 4, vec![Op::Write]);
    run.settle();
    assert!(!run.started(4));

    run.step(Step::Shutdown(2));
    run.settle();
    assert_eq!(
        run.never_ran(4),
        NeverRan::Refused(RefuseReason::ShuttingDown)
    );
    assert!(run.c.sends.sent[&3].result.is_none(), "it is still running");

    run.free(3);
    assert!(run.result_of(3).is_ok(), "{:?}", run.c.sends.sent[&3]);
    assert!(run.took_path("execution: handed off at shutdown"));

    run.send(3, ACTOR, 5, vec![Op::Write]);
    run.settle();
    assert!(run.result_of(5).is_ok(), "{:?}", run.c.sends.sent[&5]);
    assert_eq!(run.node_of(5), 3);
    assert_eq!(run.reply_of(5), Some(vec![1, 3, 5]));
}

/// A stopping node ends every send it has. One with an attempt out cannot say whether it ran, and one
/// without has not run. A send after that hears at once.
#[test]
fn a_node_that_stops_ends_its_own_sends() {
    let mut run = with_route();
    run.send(1, ACTOR, 3, vec![Op::Write]);
    run.send(1, OTHER, 4, vec![Op::Write]);
    assert!(run.c.sends.sent[&4].transmits == 0 && run.c.net.frames.len() == 1);
    run.step(Step::Pause(1));
    run.step(Step::Advance(LEASE_MS + 1));
    run.step(Step::Resume(1));
    run.step(Step::Timer(1));
    run.settle();
    assert!(run.c.stopped(1));
    assert_eq!(run.unknown(3), "this node stopped");
    assert_eq!(run.never_ran(4), NeverRan::NoConnection);
    assert_eq!(run.c.messaging_core(1).unwrap().sends_in_progress(), 0);

    run.send(1, ACTOR, 5, vec![Op::Write]);
    assert_eq!(
        run.never_ran(5),
        NeverRan::Refused(RefuseReason::ShuttingDown)
    );
}

// ---- Placement ----

fn two_slots() -> ExecTuning {
    ExecTuning {
        loaded_limit: 2,
        ..ExecTuning::default()
    }
}

/// A node with no room sends the message to the node showing the most, and a node that has room
/// sees no wait and no flag.
#[test]
fn a_full_node_sends_the_message_to_the_node_with_the_most_room() {
    for seed in SEEDS {
        let mut run = Run::seeded(seed, &[1, 2, 3, 4], two_slots());
        run.fill(2, 10);
        run.occupy(3, "busy/3", 20);
        run.leases_show_the_load();

        run.send(2, ACTOR, 30, vec![Op::Write]);
        run.settle();
        assert_eq!(run.reply_of(30), Some(vec![30]), "seed {seed}");
        assert_eq!(
            run.node_of(30),
            1,
            "the lowest of the two with the most room"
        );
        assert_eq!(
            run.c.sends.sent[&30].proofs, 0,
            "the refusal came from this node"
        );
        assert!(run.result_of(30).is_ok());

        // Node 1 now shows one slot, as node 3 does, and node 4 shows two.
        run.occupy(1, "busy/1", 21);
        run.leases_show_the_load();
        run.send(2, OTHER, 31, vec![Op::Write]);
        run.settle();
        assert_eq!(run.node_of(31), 4, "seed {seed}");
        assert!(run.result_of(31).is_ok());
    }
}

/// With no room anywhere, the node that refused takes the message and it waits. A slot that frees
/// within 5 s lets it run.
#[test]
fn when_all_are_full_the_message_waits_and_runs_if_a_slot_frees() {
    for seed in SEEDS {
        let mut run = Run::seeded(seed, &[1, 2, 3], two_slots());
        run.fill(1, 10);
        run.fill(2, 20);
        run.fill(3, 30);
        run.leases_show_the_load();
        run.all_full = true;

        run.send(2, ACTOR, 40, vec![Op::Write]);
        run.settle();
        assert!(!run.started(40));
        assert!(run.c.sends.sent[&40].result.is_none(), "it is waiting");
        assert!(run.took_path("messaging: no node showed room, the send may wait"));
        run.time_passes(1_000);
        assert!(run.c.sends.sent[&40].result.is_none(), "it is waiting");

        run.free(20);
        run.time_passes(1_000);
        assert!(run.result_of(40).is_ok(), "{:?}", run.c.sends.sent[&40]);
        assert_eq!(run.node_of(40), 2);
    }
}

/// With no slot freeing, the wait ends at Execution's limit with the never-ran error, for a caller
/// and for a handler's message, which is counted.
#[test]
fn when_all_stay_full_the_wait_ends_after_5_s_with_the_never_ran_error() {
    let mut run = Run::seeded(1, &[1, 2], two_slots());
    run.occupy(2, "sender/2", 10);
    run.occupy(2, "busy/2", 11);
    run.fill(1, 20);
    run.leases_show_the_load();
    run.all_full = true;
    run.send(2, ACTOR, 30, vec![Op::Write]);
    run.settle();
    assert!(run.c.sends.sent[&30].result.is_none());
    run.time_passes(4_500);
    assert!(
        run.c.sends.sent[&30].result.is_none(),
        "5 s have not passed"
    );
    run.time_passes(1_000);
    assert_eq!(
        run.never_ran(30),
        NeverRan::Refused(RefuseReason::AtCapacity)
    );
    assert!(!run.started(30));
    assert!(run.took_path("messaging: at capacity with the wait flag set"));
}

/// A lease can be old. The node it named refuses too, and that costs one more refusal.
#[test]
fn a_lease_that_has_not_caught_up_costs_one_more_refusal() {
    let mut run = Run::seeded(1, &[1, 2, 3], two_slots());
    run.fill(1, 10);
    run.fill(2, 20);
    run.leases_show_the_load();
    run.fill(3, 30); // No lease says so.
    run.all_full = true;
    run.send(2, ACTOR, 40, vec![Op::Write]);
    run.settle();
    let sent = &run.c.sends.sent[&40];
    assert_eq!(sent.transmits, 2, "{sent:?}");
    assert_eq!(sent.proofs, 1, "{sent:?}");
    assert!(sent.result.is_none(), "it waits on node 3: {sent:?}");
    assert!(sent.nodes.contains(&3));
    run.free(30);
    run.time_passes(1_000);
    assert!(run.result_of(40).is_ok(), "{:?}", run.c.sends.sent[&40]);
    assert_eq!(run.node_of(40), 3);
}

/// Node 2 holds the record for an actor it has unloaded, and it has no room. It is the state each of
/// the next schedules starts from, with node 1 and node 3 up and empty.
fn full_and_named(seed: u64) -> (Run, u64) {
    let mut run = Run::seeded(
        seed,
        &[1, 2, 3],
        ExecTuning {
            idle_ms: 300,
            ..two_slots()
        },
    );
    run.load_on(2, ACTOR, 1);
    run.time_passes(2_000);
    assert!(
        !run.c.engine(2).unwrap().execution().holds(ACTOR),
        "the actor has unloaded"
    );
    let (holder, epoch) = run.c.record_now(ACTOR);
    assert_eq!(holder, 2);
    run.fill(2, 10);
    run.leases_show_the_load();
    (run, epoch)
}

/// The record names a full node that has unloaded the actor. It gives the record up and refuses, and
/// the message loads elsewhere with what the actor had.
#[test]
fn a_full_node_gives_up_the_record_of_an_evicted_actor_and_the_message_loads_elsewhere() {
    for seed in SEEDS {
        let (mut run, epoch) = full_and_named(seed);
        run.send(3, ACTOR, 30, vec![Op::Write]);
        run.settle();
        assert!(run.result_of(30).is_ok(), "{:?}", run.c.sends.sent[&30]);
        assert_eq!(
            run.reply_of(30),
            Some(vec![1, 30]),
            "the actor kept its data"
        );
        assert_ne!(run.node_of(30), 2);
        assert_eq!(run.c.record_now(ACTOR), (run.node_of(30), epoch + 1));
        assert!(run.took_path("messaging: give-up stored"));
        let sent = &run.c.sends.sent[&30];
        assert!(sent.nodes.contains(&2));
        assert_eq!(sent.proofs, 1, "{sent:?}");
    }
}

/// With no room anywhere, the flagged resend waits on the node that gave the record up. The first
/// attempt had no flag, and the frame that has it goes out only now.
#[test]
fn a_full_node_that_gave_up_takes_the_flagged_resend_when_no_node_has_room() {
    let (mut run, _) = full_and_named(1);
    run.fill(1, 20);
    run.fill(3, 30);
    run.leases_show_the_load();
    run.all_full = true;
    run.send(1, ACTOR, 40, vec![Op::Write]);
    run.settle();
    assert!(run.took_path("messaging: give-up stored"));
    assert!(run.took_path("messaging: no node showed room, the send may wait"));
    let sent = &run.c.sends.sent[&40];
    assert!(sent.result.is_none(), "{sent:?}");
    assert_eq!(sent.transmits, 2, "{sent:?}");
    run.free(10);
    run.time_passes(1_000);
    assert!(run.result_of(40).is_ok(), "{:?}", run.c.sends.sent[&40]);
    assert_eq!(run.node_of(40), 2);
    assert_eq!(run.reply_of(40), Some(vec![1, 40]));
}

/// A claim on the node races the give-up, with both writes out and each naming the same etag. The
/// claim comes from a load that did not go through Messaging, as a timer's will. Whichever lands
/// first, the other hears, the record ends naming node 2, and each handler runs once.
#[test]
fn a_give_up_races_a_claim_in_progress_on_the_same_node() {
    for claim_lands_first in [true, false] {
        for seed in SEEDS {
            let (mut run, epoch) = full_and_named(seed);
            run.send(3, ACTOR, 30, vec![Op::Write]);
            run.settle_until(|c| {
                c.operations().any(|(id, op, done)| {
                    !done
                        && id.process().node == 2
                        && matches!(op, Operation::Put { key, .. } if *key == owner_key(ACTOR))
                })
            });
            let give_up = run.record_writes(2, ACTOR)[0];
            run.held_io.insert(give_up);

            // The load waits for a slot, so the claim starts only when one frees.
            run.step(Step::LoadDirectly {
                node: 2,
                actor: ACTOR.into(),
                id: 40,
                program: vec![Op::Write],
            });
            run.awaiting.remove(&10);
            run.settle_until(|c| {
                c.operations()
                    .filter(|(id, op, done)| {
                        !done
                            && id.process().node == 2
                            && matches!(op, Operation::Put { key, .. } if *key == owner_key(ACTOR))
                    })
                    .count()
                    == 2
            });
            let writes = run.record_writes(2, ACTOR);
            assert_eq!(writes.len(), 2, "the claim's write is out");
            let claim = *writes.iter().find(|id| **id != give_up).unwrap();
            run.held_io.insert(claim);
            let (first, second) = if claim_lands_first {
                (claim, give_up)
            } else {
                (give_up, claim)
            };
            run.step(Step::Apply(first));
            run.step(Step::Apply(second));
            run.held_io.clear();
            run.settle();

            assert!(run.started(40), "seed {seed}");
            assert_eq!(run.node_of(40), 2);
            let (holder, now) = run.c.record_now(ACTOR);
            assert_eq!((holder, now), (2, epoch + 1), "seed {seed}");
            assert!(
                run.took_path("messaging: give-up found the record changed") || !claim_lands_first,
                "seed {seed}"
            );
            // The message that asked may have run on the node that holds the actor, or heard.
            match run.result_of(30) {
                Ok(_) => assert_eq!(run.node_of(30), 2, "seed {seed}"),
                Err(SendError::NeverRan(_)) => assert!(!run.started(30), "seed {seed}"),
                Err(other) => panic!("seed {seed}: {other:?}"),
            }
        }
    }
}

/// Two messages share a lookup on a full node named by the record. One has the flag, so it goes to
/// Execution and starts a claim. Which comes first decides who hears what, and neither is lost.
/// A sender sets this flag only after a capacity refusal from some other node, with the record
/// changing before its resend gets here, so this schedule sets it on the frame.
#[test]
fn a_flagged_message_and_a_plain_one_share_a_lookup_on_a_full_named_node() {
    for flagged_first in [true, false] {
        for seed in SEEDS {
            let (mut run, _) = full_and_named(seed);
            run.all_full = true;
            run.send(1, ACTOR, 30, vec![Op::Write]);
            run.settle_to_wire(1);
            run.send(3, ACTOR, 31, vec![Op::Write]);
            run.settle_to_wire(3);
            let plain = run.frame_from(3);
            let flagged = run.frame_from(1);
            run.c
                .net
                .frames
                .get_mut(&flagged)
                .unwrap()
                .envelope
                .may_wait_for_room = true;
            let (first, second) = if flagged_first {
                (flagged, plain)
            } else {
                (plain, flagged)
            };
            run.step(Step::NetCarry(first));
            run.step(Step::NetCarry(second));
            run.settle();
            if flagged_first {
                assert!(run.took_path("messaging: give-up found the record changed"));
            } else {
                assert!(run.took_path("messaging: message held behind a give-up"));
                assert!(run.took_path("messaging: give-up stored"));
            }
            // A slot frees. The flagged message has been waiting for one.
            run.free(10);
            run.time_passes(1_000);
            assert!(run.result_of(30).is_ok(), "{:?}", run.c.sends.sent[&30]);
            // With the record given up, the plain message may have claimed the actor elsewhere, and
            // the flagged one follows. Both end where the record says.
            let (holder, _) = run.c.record_now(ACTOR);
            assert_eq!(run.node_of(30), holder, "seed {seed}");
            match run.result_of(31) {
                Ok(_) => assert_eq!(run.node_of(31), holder, "seed {seed}"),
                Err(SendError::NeverRan(why)) => {
                    assert!(!run.started(31), "seed {seed}: {why:?}");
                }
                Err(other) => panic!("seed {seed}: {other:?}"),
            }
        }
    }
}

/// The node crashes with the write landed and the refusal not sent. The sender hears only a broken
/// connection, so it cannot be told that nothing ran. The record names nobody, and a client's next
/// send loads the actor with no wait for a lease.
#[test]
fn a_crash_between_the_write_and_the_refusal_leaves_a_free_record() {
    for seed in SEEDS {
        let (mut run, epoch) = full_and_named(seed);
        run.send(1, ACTOR, 30, vec![Op::Write]);
        run.settle_until(|c| {
            c.operations().any(|(id, op, done)| {
                !done
                    && id.process().node == 2
                    && matches!(op, Operation::Put { key, .. } if *key == owner_key(ACTOR))
            })
        });
        let give_up = run.record_writes(2, ACTOR)[0];
        run.step(Step::Apply(give_up));
        assert_eq!(run.c.record_now(ACTOR), (0, epoch));
        run.step(Step::Crash(2));
        run.settle();
        assert_eq!(run.unknown(30), "the connection broke");
        assert!(!run.started(30), "seed {seed}");

        run.send(1, ACTOR, 31, vec![Op::Write]);
        run.settle();
        assert!(run.result_of(31).is_ok(), "{:?}", run.c.sends.sent[&31]);
        assert_eq!(run.node_of(31), 1);
        assert_eq!(run.c.record_now(ACTOR), (1, epoch + 1));
        assert_eq!(
            run.reply_of(31),
            Some(vec![1, 31]),
            "the actor kept its data"
        );
    }
}

// ---- Timers ----

/// An actor with a timer, and an entry that comes due only after a schedule has set it up.
fn timer_on(run: &mut Run, node: u64) {
    let deadline_ms = 3 * 60_000;
    let set = Op::SetTimer {
        name: "t".into(),
        deadline_ms,
        retries: 0,
        setting: 1,
        fail: 0,
        then: vec![],
    };
    run.send(node, ACTOR, 1, vec![set]);
    run.settle();
    assert!(run.reply_of(1).is_some(), "{:?}", run.c.sends.sent[&1]);
}
fn scanning() -> ExecTuning {
    ExecTuning {
        scanner: true,
        idle_ms: 1_000,
        ..ExecTuning::default()
    }
}

/// Time passes until one node has won the scanner's election. Returns that node and the other two, so
/// that a timer can be put on an actor whose wake has to cross. A scan on the actor's own node needs no
/// crossing, which is how the looped-back wake passed.
fn the_scanner_and_the_rest(run: &mut Run) -> (u64, u64, u64) {
    for _ in 0..8 {
        run.time_passes(10_000);
        if let Some(scanner) = run.nodes.iter().copied().find(|n| run.c.scanner_view(*n).0) {
            let mut rest = run.nodes.iter().copied().filter(|n| *n != scanner);
            return (scanner, rest.next().unwrap(), rest.next().unwrap());
        }
    }
    panic!("no node won the election");
}
fn until_a_timer_runs(run: &mut Run) {
    for _ in 0..24 {
        run.time_passes(30_000);
        if run.c.timers_fired() > 0 {
            break;
        }
    }
}

#[test]
fn a_scan_on_one_node_runs_a_timer_on_the_node_that_owns_its_actor() {
    let mut run = Run::tuned(&[1, 2, 3], scanning(), MessagingTuning::default());
    let (scanner, owner, other) = the_scanner_and_the_rest(&mut run);
    timer_on(&mut run, owner);
    let epoch = |run: &Run| run.c.owner_of(ACTOR).map(|owner| owner.epoch);
    run.time_passes(5_000);
    assert!(
        run.c.activation(owner, ACTOR).is_none(),
        "it has not unloaded"
    );
    let unloaded = epoch(&run);
    until_a_timer_runs(&mut run);
    assert_eq!(run.c.timers_fired(), 1, "the timer never ran");
    assert!(run.c.activation(scanner, ACTOR).is_none());
    assert!(run.c.activation(other, ACTOR).is_none());
    assert_eq!(run.c.owner_of(ACTOR).unwrap().holder.unwrap().node, owner);
    assert!(epoch(&run) > unloaded, "it never loaded again");
    assert!(
        run.c.coverage.contains("a wake crossed to another node"),
        "the scanner, node {scanner}, sent no wake to the owner, node {owner}"
    );
    assert_eq!(run.c.messaging_measures().wakes_delivered, 1);
}

#[test]
fn a_stopped_owner_still_up_refuses_a_wake_and_another_node_runs_its_timer() {
    let mut run = Run::tuned(&[1, 2, 3], scanning(), MessagingTuning::default());
    let (scanner, owner, other) = the_scanner_and_the_rest(&mut run);
    timer_on(&mut run, owner);
    // Both the others know the way, so whichever scans has a route to the owner.
    run.send(scanner, ACTOR, 2, vec![]);
    run.settle();
    run.send(other, ACTOR, 3, vec![]);
    run.settle();
    run.time_passes(5_000);
    assert!(
        run.c.activation(owner, ACTOR).is_none(),
        "it has not unloaded"
    );
    // It stalls past its lease and stops. Its process stays up, and no connection breaks.
    run.step(Step::Pause(owner));
    run.nodes.retain(|n| *n != owner);
    run.time_passes(2 * LEASE_MS);
    run.step(Step::Resume(owner));
    run.nodes.push(owner);
    run.step(Step::Timer(owner));
    run.settle();
    assert!(run.c.stopped(owner), "the owner has not stopped");
    until_a_timer_runs(&mut run);
    assert!(
        run.c.coverage.contains("a stopped node refused a wake"),
        "no wake reached the stopped owner"
    );
    assert_eq!(run.c.timers_fired(), 1, "the timer never ran");
    assert!(run.c.stopped(owner), "the owner came back");
    assert_ne!(run.c.owner_of(ACTOR).unwrap().holder.unwrap().node, owner);
}

/// A soak found this: with one slot on a peer, a poison actor's entry ahead in key order, and both backing
/// off together, the poison actor took the slot on every scan and the other's timer never ran.
#[test]
fn a_poison_actors_wake_does_not_keep_anothers_from_a_full_peer_for_good() {
    const POISON: &str = "aaa/poison";
    let messaging = MessagingTuning {
        peer_waiting_limit: 1,
        ..MessagingTuning::default()
    };
    let mut run = Run::tuned(&[1, 2, 3], scanning(), messaging);
    let (scanner, owner, _) = the_scanner_and_the_rest(&mut run);
    let set = Op::SetTimer {
        name: "p".into(),
        deadline_ms: 3 * 60_000,
        retries: 0,
        setting: 2,
        fail: 0,
        then: vec![],
    };
    run.send(owner, POISON, 2, vec![set, Op::SetHook(HookMode::Fail)]);
    run.settle();
    assert!(run.reply_of(2).is_some(), "{:?}", run.c.sends.sent[&2]);
    timer_on(&mut run, owner);
    // Unloaded, so that a wake has to load it, and from now on the poison actor cannot load.
    run.send(scanner, POISON, 3, vec![]);
    run.settle();
    run.send(scanner, ACTOR, 4, vec![]);
    run.settle();
    run.time_passes(5_000);
    until_a_timer_runs(&mut run);
    assert_eq!(run.c.timers_fired(), 1, "the other actor's timer never ran");
    let left = run
        .c
        .restorable_timers(ACTOR)
        .map(|timers| timers.rows.len());
    assert_eq!(left, Some(0));
}

#[test]
fn a_scan_finds_the_new_owner_after_a_takeover() {
    let mut run = Run::tuned(&[1, 2, 3], scanning(), MessagingTuning::default());
    timer_on(&mut run, 2);
    run.time_passes(5_000);
    assert!(run.c.activation(2, ACTOR).is_none());
    // Node 2 dies, node 3 takes the actor over, and node 2 comes back owning nothing.
    run.step(Step::Crash(2));
    run.nodes.retain(|n| *n != 2);
    run.time_passes(LEASE_MS + RENEW_MS);
    run.send(3, ACTOR, 2, vec![]);
    run.settle();
    assert_eq!(run.c.owner_of(ACTOR).unwrap().holder.unwrap().node, 3);
    run.step(Step::Boot(2));
    run.nodes.push(2);
    run.settle();
    until_a_timer_runs(&mut run);
    assert_eq!(run.c.timers_fired(), 1, "the timer never ran");
    assert_eq!(run.c.owner_of(ACTOR).unwrap().holder.unwrap().node, 3);
}
