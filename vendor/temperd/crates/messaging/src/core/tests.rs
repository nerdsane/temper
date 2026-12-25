//! One test per rule of the core. Each drives [`Messaging::step`] by hand and reads its effects.
use super::*;
use crate::wire::{Reason, Refusal};
use prost::Message as _;

const HERE: Process = Process { node: 1, boot: 7 };
const NONE: Local = Local {
    holds: false,
    room: false,
};
const ROOM: Local = Local {
    holds: false,
    room: true,
};
const HOLDS: Local = Local {
    holds: true,
    room: false,
};
const LEASE_END_MS: u64 = 1_000_000;

struct Rig {
    m: Messaging,
    now: Now,
}

impl Rig {
    fn new() -> Self {
        Self::with(Config::default())
    }
    fn with(config: Config) -> Self {
        Self {
            m: Messaging::new(HERE, config),
            now: Now {
                wall_ms: 1_000,
                mono_ms: 1_000,
            },
        }
    }
    fn step(&mut self, event: Event) -> Vec<Effect> {
        self.m.step(self.now, event)
    }
    fn after(&mut self, ms: u64) -> Vec<Effect> {
        self.now.wall_ms += ms;
        self.now.mono_ms += ms;
        self.step(Event::Timer)
    }
    fn send_with(
        &mut self,
        call: u64,
        actor: &str,
        has_caller: bool,
        wait_ms: Option<u64>,
        retry_ms: Option<u64>,
        local: Local,
    ) -> Vec<Effect> {
        self.step(Event::Send {
            call,
            actor: actor.into(),
            body: b"body".to_vec(),
            limit_ms: None,
            wait_ms,
            has_caller,
            retry_ms,
            local,
            live: false,
        })
    }
    fn caller(&mut self, call: u64, actor: &str) -> Vec<Effect> {
        self.send_with(call, actor, true, None, None, NONE)
    }
    fn no_waiter(&mut self, call: u64, actor: &str) -> Vec<Effect> {
        self.send_with(call, actor, false, None, None, NONE)
    }
    fn with_helper(&mut self, call: u64, actor: &str, budget_ms: u64) -> Vec<Effect> {
        self.send_with(call, actor, true, None, Some(budget_ms), NONE)
    }
    /// The bucket answers the only read in `out`.
    fn answer_read(&mut self, out: &[Effect], response: Response) -> Vec<Effect> {
        let id = the_read(out).id;
        self.step(Event::Completed(id, response))
    }
    /// The lookup in `out` finds this node's lease live, and the actor on it.
    fn lookup_finds(&mut self, out: &[Effect], node: u64) -> Vec<Effect> {
        let out = self.answer_read(out, owner(Some(node)));
        assert_eq!(the_read(&out).operation, Operation::get(lease_key(node)));
        self.answer_read(&out, lease(node, 0))
    }
    /// A caller's send to `node` gets as far as one attempt on the wire. Returns its sequence.
    fn on_wire(&mut self, call: u64, actor: &str, node: u64) -> u64 {
        let out = self.caller(call, actor);
        self.open_and_transmit(&out, node)
    }
    fn open_and_transmit(&mut self, out: &[Effect], node: u64) -> u64 {
        let mut out = self.lookup_finds(out, node);
        // A connection that is already open needs no opening.
        if transmits(&out).is_empty() {
            assert_eq!(opens_to(&out), vec![node]);
            out = self.step(Event::Opened { peer: node });
        }
        let envelopes = transmits(&out);
        assert_eq!(envelopes.len(), 1);
        envelopes[0].sequence
    }
    fn refuse(&mut self, sequence: u64, reason: &RefuseReason) -> Vec<Effect> {
        self.step(Event::Answered {
            id: WireId {
                sender: HERE,
                sequence,
            },
            answer: reason.into(),
        })
    }
    /// A frame of its own, its stream standing for its sequence.
    fn arrive(&mut self, stream: u64, actor: &str, local: Local) -> Vec<Effect> {
        self.step(Event::Arrived {
            stream,
            envelope: Envelope {
                sequence: stream,
                ..envelope(actor, false)
            },
            local,
        })
    }
}

fn envelope(actor: &str, may_wait_for_room: bool) -> Envelope {
    Envelope {
        sender_node: 2,
        sender_boot: 1,
        sequence: 1,
        actor: actor.into(),
        wants_reply: true,
        limit_ms: None,
        may_wait_for_room,
        kind: Some(envelope::Kind::Body(b"body".to_vec())),
        attempt: 0,
        live: false,
    }
}
fn owner(node: Option<u64>) -> Response {
    let holder = node.map(|node| Process { node, boot: 1 });
    Response::Found {
        etag: "etag-1".into(),
        bytes: serde_json::to_vec(&Owner { holder, epoch: 1 }).unwrap(),
    }
}
fn lease_until(node: u64, loaded_actors: usize, expires_ms: u64) -> Response {
    Response::Found {
        etag: "lease".into(),
        bytes: serde_json::to_vec(&Lease {
            address: format!("addr-{node}"),
            loaded_actors,
            holder: Process { node, boot: 1 },
            revision: 1,
            expires_ms,
            revoked: false,
            actor_types: vec![],
        })
        .unwrap(),
    }
}
fn lease(node: u64, loaded_actors: usize) -> Response {
    lease_until(node, loaded_actors, LEASE_END_MS)
}
fn moved(node: u64) -> RefuseReason {
    RefuseReason::Moved {
        node,
        address: format!("addr-{node}"),
    }
}
fn the_read(out: &[Effect]) -> Request {
    let reads: Vec<&Request> = out
        .iter()
        .filter_map(|e| match e {
            Effect::Read(r) => Some(r),
            _ => None,
        })
        .collect();
    assert_eq!(reads.len(), 1, "expected one read in {out:?}");
    reads[0].clone()
}
fn opens_to(out: &[Effect]) -> Vec<u64> {
    out.iter()
        .filter_map(|e| match e {
            Effect::Open { peer, .. } => Some(*peer),
            _ => None,
        })
        .collect()
}
fn transmits(out: &[Effect]) -> Vec<Envelope> {
    out.iter()
        .filter_map(|e| match e {
            Effect::Transmit { envelope, .. } => Some(envelope.clone()),
            _ => None,
        })
        .collect()
}
fn finished(out: &[Effect]) -> Option<(u64, Result<Vec<u8>, SendError>)> {
    out.iter().find_map(|e| match e {
        Effect::Finish { call, result } => Some((*call, result.clone())),
        _ => None,
    })
}
fn ended(out: &[Effect]) -> Result<Vec<u8>, SendError> {
    finished(out).expect("the send ended").1
}
fn received(out: &[Effect]) -> Option<Message> {
    out.iter().find_map(|e| match e {
        Effect::Receive(m) => Some(m.clone()),
        _ => None,
    })
}
fn responded(out: &[Effect]) -> Option<(u64, Refusal)> {
    out.iter().find_map(|e| match e {
        Effect::Respond {
            stream,
            answer: Answer {
                kind: Some(answer::Kind::Refused(r)),
            },
        } => Some((*stream, r.clone())),
        _ => None,
    })
}
fn never_ran(result: Result<Vec<u8>, SendError>) -> NeverRan {
    match result {
        Err(SendError::NeverRan(why)) => why,
        other => panic!("expected the never-ran error, got {other:?}"),
    }
}
fn is_unknown(result: &Result<Vec<u8>, SendError>) -> bool {
    matches!(result, Err(SendError::Unknown(_)))
}
fn asks_about(out: &[Effect], actor: &str) -> bool {
    out.contains(&Effect::AskLocal {
        actor: actor.into(),
    })
}
fn listed(keys: &[u64]) -> Response {
    Response::Listed {
        keys: keys.iter().map(|n| lease_key(*n)).collect(),
        next: None,
    }
}

// ---- Finding the owner ----

#[test]
fn a_lookup_reads_the_record_and_then_the_lease() {
    let mut r = Rig::new();
    let out = r.caller(1, "a");
    assert_eq!(the_read(&out).operation, Operation::get(owner_key("a")));
    let out = r.answer_read(&out, owner(Some(2)));
    assert_eq!(the_read(&out).operation, Operation::get(lease_key(2)));
    let out = r.answer_read(&out, lease(2, 0));
    assert_eq!(opens_to(&out), vec![2]);
    assert_eq!(
        r.m.route("a"),
        Some(&Target::Peer {
            node: 2,
            address: "addr-2".into()
        })
    );
}

#[test]
fn every_send_for_one_actor_shares_one_lookup() {
    let mut r = Rig::new();
    let out = r.caller(1, "a");
    let id = the_read(&out).id;
    assert!(r.caller(2, "a").is_empty());
    assert_eq!(r.m.counts().lookup_reads, 1);
    let out = r.step(Event::Completed(id, owner(Some(2))));
    let out = r.answer_read(&out, lease(2, 0));
    assert_eq!(opens_to(&out), vec![2]);
    let out = r.step(Event::Opened { peer: 2 });
    assert_eq!(transmits(&out).len(), 2);
}

#[test]
fn an_expired_lease_lets_this_node_claim_the_actor() {
    let mut r = Rig::new();
    let out = r.caller(1, "a");
    let out = r.answer_read(&out, owner(Some(2)));
    let out = r.answer_read(&out, lease_until(2, 0, 10));
    assert!(asks_about(&out, "a"));
    let out = r.step(Event::LocalIs {
        actor: "a".into(),
        local: ROOM,
    });
    assert!(received(&out).is_some());
}

#[test]
fn a_lease_held_by_another_node_makes_the_lookup_fail() {
    let mut r = Rig::new();
    let out = r.caller(1, "a");
    let out = r.answer_read(&out, owner(Some(2)));
    let out = r.answer_read(&out, lease(3, 0));
    assert_eq!(never_ran(ended(&out)), NeverRan::NoConnection);
}

#[test]
fn a_read_that_takes_too_long_fails_the_lookup() {
    let mut r = Rig::new();
    r.caller(1, "a");
    let out = r.after(Config::default().read_ms);
    assert_eq!(never_ran(ended(&out)), NeverRan::NoConnection);
}

#[test]
fn a_record_with_no_holder_is_free() {
    let mut r = Rig::new();
    let out = r.caller(1, "a");
    let out = r.answer_read(&out, owner(None));
    assert!(asks_about(&out, "a"));
}

// ---- The route ----

#[test]
fn a_route_stays_until_a_refusal_or_a_failed_connection_and_has_no_expiry() {
    let mut r = Rig::new();
    let seq = r.on_wire(1, "a", 2);
    r.step(Event::Answered {
        id: WireId {
            sender: HERE,
            sequence: seq,
        },
        answer: (&Outcome::Ok(vec![])).into(),
    });
    r.after(10_000_000);
    // No lookup, and the connection is still open.
    let out = r.caller(2, "a");
    assert_eq!(transmits(&out).len(), 1);
    assert_eq!(r.m.counts().lookup_reads, 2);
}

#[test]
fn a_moved_refusal_replaces_the_route() {
    let mut r = Rig::new();
    let seq = r.on_wire(1, "a", 2);
    let out = r.refuse(seq, &moved(3));
    assert_eq!(opens_to(&out), vec![3]);
    assert_eq!(r.m.route("a").and_then(Target::node), Some(3));
}

#[test]
fn a_full_nodes_refusal_forgets_the_route() {
    let mut r = Rig::new();
    let seq = r.on_wire(1, "a", 2);
    r.refuse(seq, &RefuseReason::AtCapacity);
    assert_eq!(r.m.route("a"), None);
}

#[test]
fn a_fence_forgets_the_route() {
    let mut r = Rig::new();
    let seq = r.on_wire(1, "a", 2);
    r.refuse(seq, &RefuseReason::Fenced);
    assert_eq!(r.m.route("a"), None);
}

// ---- The connection ----

#[test]
fn nothing_goes_out_until_the_connection_opens() {
    let mut r = Rig::new();
    let out = r.caller(1, "a");
    let out = r.lookup_finds(&out, 2);
    assert!(transmits(&out).is_empty());
    let view = r.m.send_view(1).unwrap();
    assert_eq!(view.stage, Stage::Opening { peer: 2 });
    assert_eq!(view.attempts, 0);
}

#[test]
fn a_broken_connection_ends_every_waiter_with_the_unknown_error_and_no_resend() {
    let mut r = Rig::new();
    r.on_wire(1, "a", 2);
    let out = r.caller(2, "b");
    let out = r.lookup_finds(&out, 2);
    assert_eq!(transmits(&out).len(), 1);
    let out = r.step(Event::Broke { peer: 2 });
    let results: Vec<_> = out
        .iter()
        .filter_map(|e| match e {
            Effect::Finish { result, .. } => Some(result.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(results.len(), 2);
    assert!(results.iter().all(is_unknown));
    assert!(transmits(&out).is_empty());
    assert_eq!(r.m.sends_in_progress(), 0);
    assert_eq!(r.m.route("a"), None);
}

#[test]
fn a_break_with_nothing_waiting_still_forgets_the_route() {
    let mut r = Rig::new();
    let seq = r.on_wire(1, "a", 2);
    r.step(Event::Answered {
        id: WireId {
            sender: HERE,
            sequence: seq,
        },
        answer: (&Outcome::Ok(vec![])).into(),
    });
    assert!(r.m.route("a").is_some());
    r.step(Event::Broke { peer: 2 });
    assert_eq!(r.m.route("a"), None);
}

#[test]
fn an_answer_with_no_attempt_out_changes_nothing() {
    let mut r = Rig::new();
    let out = r.with_helper(1, "a", 20_000);
    let seq = r.open_and_transmit(&out, 2);
    // The helper waits out a fence, so this send has no attempt out now.
    let out = r.refuse(seq, &RefuseReason::Fenced);
    assert!(transmits(&out).is_empty());
    let out = r.step(Event::Answered {
        id: WireId {
            sender: HERE,
            sequence: seq,
        },
        answer: (&Outcome::Ok(vec![])).into(),
    });
    assert!(out.is_empty(), "{out:?}");
    assert_eq!(r.m.sends_in_progress(), 1);
}

#[test]
fn a_broken_connection_with_a_no_waiter_send_also_ends_unknown() {
    let mut r = Rig::new();
    let out = r.no_waiter(1, "a");
    r.open_and_transmit(&out, 2);
    let out = r.step(Event::Broke { peer: 2 });
    assert!(is_unknown(&ended(&out)));
    assert_eq!(r.m.counts().handler_send_errors, 1);
}

#[test]
fn a_connection_that_breaks_while_opening_counts_as_a_failed_open() {
    let mut r = Rig::new();
    let out = r.caller(1, "a");
    r.lookup_finds(&out, 2);
    let out = r.step(Event::Broke { peer: 2 });
    assert!(finished(&out).is_none());
    assert_eq!(the_read(&out).operation, Operation::get(owner_key("a")));
}

#[test]
fn a_failed_open_gets_one_fresh_lookup_before_any_error() {
    let mut r = Rig::new();
    let out = r.caller(1, "a");
    r.lookup_finds(&out, 2);
    let out = r.step(Event::OpenFailed { peer: 2 });
    assert!(finished(&out).is_none());
    assert_eq!(r.m.route("a"), None);
    // The same node again, so a caller's send ends.
    let out = r.lookup_finds(&out, 2);
    assert_eq!(never_ran(ended(&out)), NeverRan::NoConnection);
}

#[test]
fn a_failed_open_that_finds_a_new_owner_goes_there() {
    let mut r = Rig::new();
    let out = r.caller(1, "a");
    r.lookup_finds(&out, 2);
    let out = r.step(Event::OpenFailed { peer: 2 });
    let out = r.lookup_finds(&out, 3);
    assert_eq!(opens_to(&out), vec![3]);
}

#[test]
fn a_run_of_failed_opens_stops_at_the_open_limit() {
    let mut r = Rig::new();
    let out = r.caller(1, "a");
    r.lookup_finds(&out, 2);
    let out = r.step(Event::OpenFailed { peer: 2 });
    r.lookup_finds(&out, 3);
    let out = r.step(Event::OpenFailed { peer: 3 });
    let out = r.lookup_finds(&out, 4);
    assert_eq!(never_ran(ended(&out)), NeverRan::NoConnection);
}

#[test]
fn a_no_waiter_send_waits_out_a_failed_connection() {
    let mut r = Rig::new();
    let out = r.no_waiter(1, "a");
    r.lookup_finds(&out, 2);
    let out = r.step(Event::OpenFailed { peer: 2 });
    let out = r.lookup_finds(&out, 2);
    assert!(finished(&out).is_none());
    assert!(matches!(
        r.m.send_view(1).unwrap().stage,
        Stage::Backoff { .. }
    ));
    // The delay ends, and the target it knows gets a new connection.
    let out = r.after(100);
    assert_eq!(opens_to(&out), vec![2]);
}

#[test]
fn opening_a_connection_has_a_time_limit() {
    let mut r = Rig::new();
    let out = r.caller(1, "a");
    r.lookup_finds(&out, 2);
    assert!(r.after(Config::default().open_ms - 1).is_empty());
    let out = r.after(1);
    assert_eq!(the_read(&out).operation, Operation::get(owner_key("a")));
    assert_eq!(r.m.send_view(1).unwrap().opens, 1);
}

// ---- The caller's limit ----

#[test]
fn a_callers_limit_with_an_attempt_out_ends_with_the_unknown_error() {
    let mut r = Rig::new();
    let out = r.send_with(1, "a", true, Some(50), None, NONE);
    r.open_and_transmit(&out, 2);
    let out = r.after(50);
    assert!(is_unknown(&ended(&out)));
    assert!(transmits(&out).is_empty());
}

#[test]
fn a_callers_limit_before_any_attempt_ends_with_the_never_ran_error() {
    let mut r = Rig::new();
    r.send_with(1, "a", true, Some(50), None, NONE);
    let out = r.after(50);
    assert_eq!(never_ran(ended(&out)), NeverRan::NoConnection);
}

// ---- What comes back ----

#[test]
fn a_reply_ends_the_send_with_its_bytes() {
    let mut r = Rig::new();
    let seq = r.on_wire(1, "a", 2);
    let out = r.step(Event::Answered {
        id: WireId {
            sender: HERE,
            sequence: seq,
        },
        answer: (&Outcome::Ok(b"done".to_vec())).into(),
    });
    assert_eq!(finished(&out), Some((1, Ok(b"done".to_vec()))));
}

#[test]
fn a_handlers_error_comes_back_as_itself() {
    let mut r = Rig::new();
    let seq = r.on_wire(1, "a", 2);
    let out = r.step(Event::Answered {
        id: WireId {
            sender: HERE,
            sequence: seq,
        },
        answer: (&Outcome::HandlerError("no".into())).into(),
    });
    assert_eq!(ended(&out), Err(SendError::Handler("no".into())));
}

#[test]
fn executions_unknown_ends_the_send_and_nothing_is_sent_again() {
    let mut r = Rig::new();
    let out = r.no_waiter(1, "a");
    let seq = r.open_and_transmit(&out, 2);
    let out = r.step(Event::Answered {
        id: WireId {
            sender: HERE,
            sequence: seq,
        },
        answer: (&Outcome::Unknown("lost".into())).into(),
    });
    assert!(is_unknown(&ended(&out)));
    assert!(transmits(&out).is_empty());
}

#[test]
fn an_empty_answer_proves_nothing() {
    let mut r = Rig::new();
    let seq = r.on_wire(1, "a", 2);
    let out = r.step(Event::Answered {
        id: WireId {
            sender: HERE,
            sequence: seq,
        },
        answer: Answer { kind: None },
    });
    assert!(is_unknown(&ended(&out)));
}

#[test]
fn an_answer_for_an_ended_send_or_another_process_is_ignored() {
    let mut r = Rig::new();
    let seq = r.on_wire(1, "a", 2);
    let other = WireId {
        sender: Process { node: 1, boot: 6 },
        sequence: seq,
    };
    let out = r.step(Event::Answered {
        id: other,
        answer: (&Outcome::Ok(vec![])).into(),
    });
    assert!(out.is_empty());
    assert_eq!(r.m.sends_in_progress(), 1);
    r.step(Event::Broke { peer: 2 });
    let out = r.refuse(seq, &RefuseReason::Fenced);
    assert!(out.is_empty());
}

// ---- Refusals ----

#[test]
fn every_attempt_at_a_message_carries_the_same_id() {
    let mut r = Rig::new();
    let seq = r.on_wire(1, "a", 2);
    r.refuse(seq, &moved(3));
    let out = r.step(Event::Opened { peer: 3 });
    let again = &transmits(&out)[0];
    assert_eq!(again.sequence, seq);
    assert_eq!(
        (again.sender_node, again.sender_boot),
        (HERE.node, HERE.boot)
    );
    let view = r.m.send_view(seq).unwrap();
    assert_eq!((view.attempts, view.refusals), (2, 1));
}

#[test]
fn two_sends_have_different_ids() {
    let mut r = Rig::new();
    let first = r.on_wire(1, "a", 2);
    let out = r.caller(2, "a");
    assert_ne!(transmits(&out)[0].sequence, first);
}

#[test]
fn the_third_refusal_ends_the_send() {
    let mut r = Rig::new();
    let seq = r.on_wire(1, "a", 2);
    r.refuse(seq, &moved(3));
    r.step(Event::Opened { peer: 3 });
    r.refuse(seq, &moved(4));
    r.step(Event::Opened { peer: 4 });
    let out = r.refuse(seq, &moved(5));
    assert_eq!(
        never_ran(ended(&out)),
        NeverRan::Refused(moved(5)),
        "three moves"
    );
    assert!(opens_to(&out).is_empty());
}

#[test]
fn a_full_nodes_refusals_count_toward_the_three() {
    let mut r = Rig::new();
    let seq = r.on_wire(1, "a", 2);
    let out = r.refuse(seq, &RefuseReason::AtCapacity);
    let out = r.answer_read(&out, listed(&[3]));
    let out = r.answer_read(&out, lease(3, 0));
    assert_eq!(opens_to(&out), vec![3]);
    r.step(Event::Opened { peer: 3 });
    r.refuse(seq, &moved(4));
    r.step(Event::Opened { peer: 4 });
    let out = r.refuse(seq, &RefuseReason::AtCapacity);
    assert_eq!(
        never_ran(ended(&out)),
        NeverRan::Refused(RefuseReason::AtCapacity)
    );
}

#[test]
fn a_fence_does_not_count_toward_the_three() {
    let mut r = Rig::new();
    let out = r.no_waiter(1, "a");
    let seq = r.open_and_transmit(&out, 2);
    r.refuse(seq, &RefuseReason::Fenced);
    assert_eq!(r.m.send_view(seq).unwrap().refusals, 0);
}

#[test]
fn a_refusal_that_says_nothing_can_clear_up_ends_a_caller_at_once() {
    for reason in [
        RefuseReason::Fenced,
        RefuseReason::ShuttingDown,
        RefuseReason::Overloaded,
    ] {
        let mut r = Rig::new();
        let seq = r.on_wire(1, "a", 2);
        let out = r.refuse(seq, &reason);
        assert_eq!(never_ran(ended(&out)), NeverRan::Refused(reason));
        assert!(transmits(&out).is_empty());
    }
}

#[test]
fn a_refusal_that_can_clear_up_keeps_a_no_waiter_send_going() {
    for reason in [
        RefuseReason::Fenced,
        RefuseReason::ShuttingDown,
        RefuseReason::Overloaded,
    ] {
        let mut r = Rig::new();
        let out = r.no_waiter(1, "a");
        let seq = r.open_and_transmit(&out, 2);
        let out = r.refuse(seq, &reason);
        assert!(finished(&out).is_none());
        assert_eq!(
            r.m.send_view(seq).unwrap().stage,
            Stage::Backoff {
                until_ms: r.now.mono_ms + 100
            }
        );
        // The delay ends in a new lookup, which finds the new owner.
        let out = r.after(100);
        let out = r.lookup_finds(&out, 3);
        assert_eq!(opens_to(&out), vec![3]);
        let out = r.step(Event::Opened { peer: 3 });
        assert_eq!(transmits(&out)[0].sequence, seq);
        let out = r.step(Event::Answered {
            id: WireId {
                sender: HERE,
                sequence: seq,
            },
            answer: (&Outcome::Ok(b"ok".to_vec())).into(),
        });
        assert_eq!(ended(&out), Ok(b"ok".to_vec()));
    }
}

/// `OutOfFiles` comes from an injected refusal, because no code produces it yet.
#[test]
fn a_refusal_waiting_cannot_help_ends_every_send_at_once() {
    for reason in [RefuseReason::LoadFailed, RefuseReason::OutOfFiles] {
        let mut r = Rig::new();
        let seq = r.on_wire(1, "a", 2);
        let out = r.refuse(seq, &reason);
        assert_eq!(never_ran(ended(&out)), NeverRan::Refused(reason.clone()));

        let mut r = Rig::new();
        let out = r.no_waiter(1, "a");
        let seq = r.open_and_transmit(&out, 2);
        let out = r.refuse(seq, &reason);
        assert_eq!(never_ran(ended(&out)), NeverRan::Refused(reason.clone()));
        assert_eq!(r.m.counts().handler_send_errors, 1);

        let mut r = Rig::new();
        let out = r.with_helper(1, "a", 5_000);
        let seq = r.open_and_transmit(&out, 2);
        let out = r.refuse(seq, &reason);
        assert_eq!(never_ran(ended(&out)), NeverRan::Refused(reason));
        assert_eq!(r.m.sends_in_progress(), 0);
    }
}

#[test]
fn a_full_mailbox_ends_a_send_with_no_budget_from_the_helper() {
    let mut r = Rig::new();
    let seq = r.on_wire(1, "a", 2);
    let out = r.refuse(seq, &RefuseReason::MailboxFull);
    assert_eq!(
        never_ran(ended(&out)),
        NeverRan::Refused(RefuseReason::MailboxFull)
    );

    // A handler's message has a budget of its own, and that budget is not for this.
    let mut r = Rig::new();
    let out = r.no_waiter(1, "a");
    let seq = r.open_and_transmit(&out, 2);
    let out = r.refuse(seq, &RefuseReason::MailboxFull);
    assert_eq!(
        never_ran(ended(&out)),
        NeverRan::Refused(RefuseReason::MailboxFull)
    );
}

#[test]
fn a_budget_from_the_helper_waits_out_a_full_mailbox_on_the_same_node() {
    let mut r = Rig::new();
    let out = r.with_helper(1, "a", 5_000);
    let seq = r.open_and_transmit(&out, 2);
    let out = r.refuse(seq, &RefuseReason::MailboxFull);
    assert!(finished(&out).is_none(), "{out:?}");
    let Stage::Backoff { until_ms } = r.m.send_view(seq).unwrap().stage else {
        panic!("expected a delay")
    };
    assert!(
        matches!(r.m.route("a"), Some(Target::Peer { node: 2, .. })),
        "the actor did not move"
    );
    let out = r.after(until_ms - r.now.mono_ms);
    // The same message goes to the same node under the same wire ID, with no lookup.
    assert!(!out.iter().any(|e| matches!(e, Effect::Read(_))), "{out:?}");
    let again = transmits(&out);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].sequence, seq);
    let out = r.step(Event::Answered {
        id: WireId {
            sender: HERE,
            sequence: seq,
        },
        answer: Answer::from(&Outcome::Ok(b"done".to_vec())),
    });
    assert_eq!(ended(&out), Ok(b"done".to_vec()));
}

#[test]
fn a_mailbox_that_stays_full_spends_the_helpers_budget() {
    let mut r = Rig::new();
    let began = r.now.mono_ms;
    let out = r.with_helper(1, "a", 1_000);
    let seq = r.open_and_transmit(&out, 2);
    let mut delays = vec![];
    let mut out = r.refuse(seq, &RefuseReason::MailboxFull);
    while finished(&out).is_none() {
        let Stage::Backoff { until_ms } = r.m.send_view(seq).unwrap().stage else {
            panic!("expected a delay")
        };
        let delay = until_ms - r.now.mono_ms;
        delays.push(delay);
        r.after(delay);
        out = r.refuse(seq, &RefuseReason::MailboxFull);
    }
    // 100, 200 and 400 ms fit in the budget, and the next delay would pass it.
    assert_eq!(delays, [100, 200, 400]);
    assert!(r.now.mono_ms - began <= 1_000);
    assert_eq!(never_ran(ended(&out)), NeverRan::BudgetUsed);
}

// ---- The budget ----

#[test]
fn a_no_waiter_send_doubles_its_delay_and_stops_at_its_budget() {
    let mut r = Rig::new();
    let began = r.now.mono_ms;
    let out = r.no_waiter(1, "a");
    let seq = r.open_and_transmit(&out, 2);
    let mut delays = vec![];
    let mut out = r.refuse(seq, &RefuseReason::Fenced);
    while finished(&out).is_none() {
        let Stage::Backoff { until_ms } = r.m.send_view(seq).unwrap().stage else {
            panic!("expected a delay")
        };
        let delay = until_ms - r.now.mono_ms;
        delays.push(delay);
        let looking = r.after(delay);
        let open = r.lookup_finds(&looking, 2);
        assert!(!transmits(&open).is_empty());
        out = r.refuse(seq, &RefuseReason::Fenced);
    }
    assert_eq!(&delays[..6], &[100, 200, 400, 800, 1_600, 2_000]);
    assert!(delays[6..].iter().all(|d| *d == 2_000));
    assert_eq!(never_ran(ended(&out)), NeverRan::BudgetUsed);
    assert!(r.now.mono_ms - began <= Config::default().handler_budget_ms);
}

#[test]
fn a_client_can_ask_for_a_budget_through_retry_ms() {
    let mut r = Rig::new();
    let out = r.send_with(1, "a", true, None, Some(150), NONE);
    let seq = r.open_and_transmit(&out, 2);
    let out = r.refuse(seq, &RefuseReason::Fenced);
    assert!(finished(&out).is_none());
    let out = r.after(100);
    let out = r.lookup_finds(&out, 2);
    assert!(!transmits(&out).is_empty());
    // The next delay of 200 ms would pass the budget.
    let out = r.refuse(seq, &RefuseReason::Fenced);
    assert_eq!(never_ran(ended(&out)), NeverRan::BudgetUsed);
}

#[test]
fn a_caller_gets_no_budget_by_default() {
    let mut r = Rig::new();
    let out = r.caller(1, "a");
    let out = r.lookup_finds(&out, 2);
    assert_eq!(opens_to(&out), vec![2]);
    let out = r.step(Event::OpenFailed { peer: 2 });
    let out = r.lookup_finds(&out, 2);
    assert!(finished(&out).is_some());
    assert_eq!(r.m.sends_in_progress(), 0);
}

// ---- Picking a node ----

#[test]
fn a_full_node_sends_the_sender_to_the_node_showing_the_most_room() {
    let mut r = Rig::new();
    let seq = r.on_wire(1, "a", 2);
    let out = r.refuse(seq, &RefuseReason::AtCapacity);
    assert_eq!(
        the_read(&out).operation,
        Operation::list(LEASE_PREFIX, None)
    );
    let out = r.answer_read(&out, listed(&[2, 3, 4]));
    let ids: Vec<RequestId> = out
        .iter()
        .filter_map(|e| match e {
            Effect::Read(q) => Some(q.id),
            _ => None,
        })
        .collect();
    assert_eq!(ids.len(), 3);
    r.step(Event::Completed(ids[0], lease(2, 0)));
    r.step(Event::Completed(ids[1], lease(3, 9_000)));
    let out = r.step(Event::Completed(ids[2], lease(4, 5)));
    // Node 2 refused, so its lease does not count, however empty it looks.
    assert_eq!(opens_to(&out), vec![4]);
    assert!(!r.m.send_view(seq).unwrap().may_wait);
    assert_eq!(r.m.route("a"), None);
}

#[test]
fn a_node_with_an_expired_lease_is_not_picked() {
    let mut r = Rig::new();
    let seq = r.on_wire(1, "a", 2);
    let out = r.refuse(seq, &RefuseReason::AtCapacity);
    let out = r.answer_read(&out, listed(&[3]));
    let out = r.answer_read(&out, lease_until(3, 0, 10));
    assert!(opens_to(&out).is_empty());
    assert!(transmits(&out)[0].may_wait_for_room);
}

#[test]
fn when_no_node_shows_room_the_sender_sends_once_more_with_the_flag() {
    let mut r = Rig::new();
    let seq = r.on_wire(1, "a", 2);
    let out = r.refuse(seq, &RefuseReason::AtCapacity);
    let limit = Config::default().loaded_limit;
    let out = r.answer_read(&out, listed(&[3]));
    let out = r.answer_read(&out, lease(3, limit));
    let flagged = transmits(&out);
    assert_eq!(flagged.len(), 1);
    assert!(flagged[0].may_wait_for_room);
    // A second refusal for lack of room ends it, because it has waited already.
    let out = r.refuse(seq, &RefuseReason::AtCapacity);
    assert_eq!(
        never_ran(ended(&out)),
        NeverRan::Refused(RefuseReason::AtCapacity)
    );
}

#[test]
fn a_first_attempt_carries_no_flag() {
    let mut r = Rig::new();
    let out = r.caller(1, "a");
    let out = r.lookup_finds(&out, 2);
    assert_eq!(opens_to(&out), vec![2]);
    let out = r.step(Event::Opened { peer: 2 });
    assert!(!transmits(&out)[0].may_wait_for_room);
}

#[test]
fn one_copy_of_the_leases_serves_refusals_for_a_second() {
    let mut r = Rig::new();
    let first = r.on_wire(1, "a", 2);
    let out = r.refuse(first, &RefuseReason::AtCapacity);
    let out = r.answer_read(&out, listed(&[3]));
    r.answer_read(&out, lease(3, 0));
    r.step(Event::Opened { peer: 3 });
    let reads = r.m.counts().lease_reads;
    assert_eq!(reads, 2);

    let second = r.on_wire(2, "b", 2);
    let out = r.refuse(second, &RefuseReason::AtCapacity);
    assert_eq!(r.m.counts().lease_reads, reads);
    assert_eq!(transmits(&out).len(), 1);

    r.after(Config::default().lease_copy_ms);
    let third = r.on_wire(3, "c", 2);
    r.refuse(third, &RefuseReason::AtCapacity);
    assert_eq!(r.m.counts().lease_reads, reads + 1);
}

#[test]
fn a_copy_of_the_leases_with_a_gap_is_not_kept() {
    let mut r = Rig::new();
    let first = r.on_wire(1, "a", 2);
    let out = r.refuse(first, &RefuseReason::AtCapacity);
    r.answer_read(&out, Response::Failed("no".into()));
    let reads = r.m.counts().lease_reads;
    let second = r.on_wire(2, "b", 2);
    r.refuse(second, &RefuseReason::AtCapacity);
    assert_eq!(r.m.counts().lease_reads, reads + 1);
}

// ---- A message that stays here ----

#[test]
fn an_actor_held_here_needs_no_route_and_no_lookup() {
    let mut r = Rig::new();
    let out = r.send_with(1, "a", true, None, None, HOLDS);
    let message = received(&out).unwrap();
    assert_eq!(
        (message.actor.as_str(), message.may_wait_for_room),
        ("a", false)
    );
    assert_eq!(r.m.counts().lookup_reads, 0);
    let out = r.step(Event::Reply {
        message: message.id,
        outcome: Outcome::Ok(b"ok".to_vec()),
    });
    assert_eq!(ended(&out), Ok(b"ok".to_vec()));
}

#[test]
fn a_local_attempts_refusal_goes_through_the_same_table() {
    let mut r = Rig::new();
    let out = r.send_with(1, "a", true, None, None, HOLDS);
    let message = received(&out).unwrap();
    let out = r.step(Event::Refuse {
        message: message.id,
        reason: RefuseReason::Fenced,
    });
    assert_eq!(
        never_ran(ended(&out)),
        NeverRan::Refused(RefuseReason::Fenced)
    );
}

#[test]
fn a_free_actor_with_room_loads_here() {
    let mut r = Rig::new();
    let out = r.caller(1, "a");
    let out = r.answer_read(&out, Response::Missing);
    assert!(asks_about(&out, "a"));
    let out = r.step(Event::LocalIs {
        actor: "a".into(),
        local: ROOM,
    });
    assert!(received(&out).is_some());
}

#[test]
fn a_free_actor_on_a_full_node_looks_for_another_node() {
    let mut r = Rig::new();
    let out = r.caller(1, "a");
    let out = r.answer_read(&out, Response::Missing);
    assert!(asks_about(&out, "a"));
    let out = r.step(Event::LocalIs {
        actor: "a".into(),
        local: NONE,
    });
    let out = r.answer_read(&out, listed(&[1, 2]));
    let ids: Vec<RequestId> = out
        .iter()
        .filter_map(|e| match e {
            Effect::Read(q) => Some(q.id),
            _ => None,
        })
        .collect();
    r.step(Event::Completed(ids[0], lease(1, 0)));
    let out = r.step(Event::Completed(ids[1], lease(2, 0)));
    // This node refused, so its own lease does not count.
    assert_eq!(opens_to(&out), vec![2]);
}

#[test]
fn a_move_that_names_this_node_reads_the_record_again() {
    let mut r = Rig::new();
    let seq = r.on_wire(1, "a", 2);
    let out = r.refuse(seq, &moved(HERE.node));
    assert_eq!(the_read(&out).operation, Operation::get(owner_key("a")));
    let out = r.answer_read(&out, owner(Some(HERE.node)));
    assert!(asks_about(&out, "a"));
    // A full node gives up the record, so nothing sends the message back here again.
    let out = r.step(Event::LocalIs {
        actor: "a".into(),
        local: NONE,
    });
    assert!(out.contains(&Effect::GiveUp {
        actor: "a".into(),
        etag: "etag-1".into(),
        epoch: 1
    }));
}

// ---- The receiving node ----

#[test]
fn a_message_for_an_actor_held_here_goes_straight_to_execution() {
    let mut r = Rig::new();
    let out = r.arrive(9, "a", HOLDS);
    assert!(received(&out).is_some());
    assert_eq!(r.m.counts().lookup_reads, 0);
}

#[test]
fn a_message_for_another_nodes_actor_is_refused_as_moved() {
    let mut r = Rig::new();
    let out = r.arrive(9, "a", ROOM);
    let out = r.lookup_finds(&out, 3);
    let (stream, refusal) = responded(&out).unwrap();
    assert_eq!(stream, 9);
    assert_eq!(refusal.refuse_reason(), moved(3));
}

#[test]
fn a_failed_lookup_refuses_as_fenced() {
    let mut r = Rig::new();
    let out = r.arrive(9, "a", ROOM);
    let out = r.answer_read(&out, Response::Failed("no".into()));
    assert_eq!(
        responded(&out).unwrap().1.refuse_reason(),
        RefuseReason::Fenced
    );
}

#[test]
fn a_free_actor_with_room_goes_to_execution() {
    let mut r = Rig::new();
    let out = r.arrive(9, "a", NONE);
    let out = r.answer_read(&out, Response::Missing);
    assert!(asks_about(&out, "a"));
    let out = r.step(Event::LocalIs {
        actor: "a".into(),
        local: ROOM,
    });
    assert!(received(&out).is_some());
}

#[test]
fn a_full_node_with_no_record_refuses_at_once() {
    let mut r = Rig::new();
    let out = r.arrive(9, "a", NONE);
    r.answer_read(&out, Response::Missing);
    let out = r.step(Event::LocalIs {
        actor: "a".into(),
        local: NONE,
    });
    assert_eq!(
        responded(&out).unwrap().1.refuse_reason(),
        RefuseReason::AtCapacity
    );
}

#[test]
fn a_flagged_message_on_a_full_node_goes_to_executions_wait() {
    let mut r = Rig::new();
    let out = r.step(Event::Arrived {
        stream: 9,
        envelope: envelope("a", true),
        local: NONE,
    });
    r.answer_read(&out, owner(Some(HERE.node)));
    let out = r.step(Event::LocalIs {
        actor: "a".into(),
        local: NONE,
    });
    // It waits, and it does not give up the record that names this node.
    assert!(received(&out).unwrap().may_wait_for_room);
    assert!(!out.iter().any(|e| matches!(e, Effect::GiveUp { .. })));
}

#[test]
fn only_a_fresh_look_at_execution_decides_a_full_node() {
    let mut r = Rig::new();
    // It had room when the message came in, and no room when the read came back.
    let out = r.arrive(9, "a", ROOM);
    assert!(received(&out).is_none());
    let out = r.answer_read(&out, Response::Missing);
    assert!(asks_about(&out, "a"));
    let out = r.step(Event::LocalIs {
        actor: "a".into(),
        local: NONE,
    });
    assert!(responded(&out).is_some());
}

/// Finding 7: a full node named by an evicted actor's record.
fn giving_up(r: &mut Rig) {
    let out = r.arrive(9, "a", NONE);
    r.answer_read(&out, owner(Some(HERE.node)));
    let out = r.step(Event::LocalIs {
        actor: "a".into(),
        local: NONE,
    });
    assert!(out.contains(&Effect::GiveUp {
        actor: "a".into(),
        etag: "etag-1".into(),
        epoch: 1
    }));
}

#[test]
fn a_full_node_gives_up_a_record_that_names_it_and_then_refuses() {
    let mut r = Rig::new();
    giving_up(&mut r);
    let out = r.step(Event::GaveUp {
        actor: "a".into(),
        result: GiveUpResult::Stored,
    });
    assert_eq!(
        responded(&out).unwrap().1.refuse_reason(),
        RefuseReason::AtCapacity
    );
}

#[test]
fn messages_during_the_write_wait_and_look_up_afresh_when_it_lands() {
    let mut r = Rig::new();
    giving_up(&mut r);
    assert!(r.arrive(10, "a", NONE).is_empty());
    assert!(r.arrive(11, "a", HOLDS).is_empty());
    let out = r.step(Event::GaveUp {
        actor: "a".into(),
        result: GiveUpResult::Stored,
    });
    assert_eq!(responded(&out).unwrap().0, 9);
    assert_eq!(the_read(&out).operation, Operation::get(owner_key("a")));
}

#[test]
fn a_record_that_changed_during_the_write_gets_the_table_again() {
    let mut r = Rig::new();
    giving_up(&mut r);
    let out = r.step(Event::GaveUp {
        actor: "a".into(),
        result: GiveUpResult::Changed,
    });
    assert!(responded(&out).is_none());
    let out = r.lookup_finds(&out, 3);
    assert_eq!(responded(&out).unwrap().1.refuse_reason(), moved(3));
}

#[test]
fn an_unknown_write_refuses_everything_as_fenced() {
    let mut r = Rig::new();
    giving_up(&mut r);
    r.arrive(10, "a", NONE);
    let out = r.step(Event::GaveUp {
        actor: "a".into(),
        result: GiveUpResult::Unknown,
    });
    let streams: Vec<u64> = out
        .iter()
        .filter_map(|e| match e {
            Effect::Respond { stream, answer } => {
                let Some(answer::Kind::Refused(r)) = &answer.kind else {
                    panic!("expected a refusal")
                };
                assert_eq!(r.refuse_reason(), RefuseReason::Fenced);
                Some(*stream)
            }
            _ => None,
        })
        .collect();
    assert_eq!(streams, vec![9, 10]);
}

#[test]
fn a_local_send_also_waits_behind_the_write() {
    let mut r = Rig::new();
    giving_up(&mut r);
    let out = r.send_with(1, "a", true, None, None, ROOM);
    let out = r.answer_read(&out, owner(Some(HERE.node)));
    assert!(out.is_empty());
    let out = r.step(Event::GaveUp {
        actor: "a".into(),
        result: GiveUpResult::Stored,
    });
    assert_eq!(responded(&out).unwrap().0, 9);
    // The later message looks up afresh, and now the record names nobody.
    let out = r.answer_read(&out, owner(None));
    assert!(asks_about(&out, "a"));
    let out = r.step(Event::LocalIs {
        actor: "a".into(),
        local: ROOM,
    });
    assert!(received(&out).is_some());
}

#[test]
fn executions_answer_goes_back_on_the_stream_it_came_from() {
    let mut r = Rig::new();
    let out = r.arrive(9, "a", HOLDS);
    let id = received(&out).unwrap().id;
    let out = r.step(Event::Reply {
        message: id,
        outcome: Outcome::Ok(b"x".to_vec()),
    });
    assert_eq!(
        out,
        vec![Effect::Respond {
            stream: 9,
            answer: (&Outcome::Ok(b"x".to_vec())).into()
        }]
    );
    assert_eq!(r.m.arrivals_in_progress(), 0);
}

#[test]
fn executions_refusal_goes_back_on_the_stream_it_came_from() {
    let mut r = Rig::new();
    let out = r.arrive(9, "a", HOLDS);
    let id = received(&out).unwrap().id;
    let out = r.step(Event::Refuse {
        message: id,
        reason: RefuseReason::MailboxFull,
    });
    assert_eq!(
        responded(&out).unwrap().1.refuse_reason(),
        RefuseReason::MailboxFull
    );
}

#[test]
fn a_frame_with_no_body_is_refused() {
    let mut r = Rig::new();
    let mut frame = envelope("a", false);
    frame.kind = None;
    let out = r.step(Event::Arrived {
        stream: 9,
        envelope: frame,
        local: HOLDS,
    });
    assert_eq!(
        responded(&out).unwrap().1.refuse_reason(),
        RefuseReason::LoadFailed
    );
}

// ---- A frame that arrives twice ----

fn read_frame(r: &mut Rig, stream: u64, sequence: u64, attempt: u32) -> Vec<Effect> {
    r.step(Event::Arrived {
        stream,
        envelope: Envelope {
            sequence,
            attempt,
            ..envelope("a", false)
        },
        local: HOLDS,
    })
}

#[test]
fn a_copy_of_a_frame_runs_nothing_and_says_nothing_of_the_first() {
    let mut r = Rig::new();
    assert!(received(&read_frame(&mut r, 1, 7, 0)).is_some());
    let out = read_frame(&mut r, 2, 7, 0);
    assert!(received(&out).is_none());
    let answered = out.iter().find_map(|e| match e {
        Effect::Respond { stream: 2, answer } => answer.kind.clone(),
        _ => None,
    });
    assert!(matches!(answered, Some(answer::Kind::Copy(_))));
}

#[test]
fn a_copy_of_a_frame_refused_for_a_lack_of_room_runs_nothing_either() {
    let mut r = Rig::with(Config {
        arrival_limit: 0,
        ..Config::default()
    });
    let refused = r.step(Event::Arrived {
        stream: 1,
        envelope: envelope("a", false),
        local: NONE,
    });
    assert_eq!(
        responded(&refused).unwrap().1.refuse_reason(),
        RefuseReason::Overloaded
    );
    assert!(received(&read_frame(&mut r, 2, 1, 0)).is_none());
}

#[test]
fn a_new_try_at_a_send_and_another_process_are_new_frames() {
    let mut r = Rig::new();
    assert!(received(&read_frame(&mut r, 1, 7, 0)).is_some());
    assert!(received(&read_frame(&mut r, 2, 7, 1)).is_some());
    let reborn = r.step(Event::Arrived {
        stream: 3,
        envelope: Envelope {
            sequence: 7,
            sender_boot: 2,
            ..envelope("a", false)
        },
        local: HOLDS,
    });
    assert!(received(&reborn).is_some());
}

#[test]
fn a_frame_too_old_to_tell_from_a_copy_runs_nothing_and_is_unknown() {
    let mut r = Rig::with(Config {
        frames_remembered: 2,
        ..Config::default()
    });
    for sequence in 5..8 {
        assert!(received(&read_frame(&mut r, sequence, sequence, 0)).is_some());
    }
    let out = read_frame(&mut r, 9, 4, 0);
    assert!(received(&out).is_none());
    let answered = out.iter().find_map(|e| match e {
        Effect::Respond { stream: 9, answer } => answer.kind.clone(),
        _ => None,
    });
    assert!(matches!(answered, Some(answer::Kind::Unknown(_))));
}

fn read_from_boot(r: &mut Rig, stream: u64, sender_boot: u64) -> Vec<Effect> {
    r.step(Event::Arrived {
        stream,
        envelope: Envelope {
            sender_boot,
            ..envelope("a", false)
        },
        local: HOLDS,
    })
}

fn frames_kept(r: &Rig) -> usize {
    let kept = r.m.frames_read.values();
    kept.filter(|read| !read.frames.is_empty()).count()
}

#[test]
fn a_node_keeps_the_frames_of_a_few_boots_of_another_and_runs_nothing_older() {
    let mut r = Rig::new();
    for boot in 1..=u64::try_from(BOOTS_REMEMBERED + 1).unwrap() {
        assert!(received(&read_from_boot(&mut r, boot, boot)).is_some());
    }
    assert_eq!(frames_kept(&r), BOOTS_REMEMBERED);
    let out = read_from_boot(&mut r, 99, 1);
    assert!(received(&out).is_none());
    let answered = out.iter().find_map(|e| match e {
        Effect::Respond { stream: 99, answer } => answer.kind.clone(),
        _ => None,
    });
    assert!(matches!(answered, Some(answer::Kind::Unknown(_))));
    assert_eq!(frames_kept(&r), BOOTS_REMEMBERED);
}

#[test]
fn a_boots_number_says_nothing_of_its_age() {
    let mut r = Rig::new();
    let newest = 10 - u64::try_from(BOOTS_REMEMBERED).unwrap();
    for boot in (newest..=10).rev() {
        assert!(received(&read_from_boot(&mut r, boot, boot)).is_some());
    }
    assert!(received(&read_from_boot(&mut r, 99, newest)).is_none());
    let new_frame = Envelope {
        sequence: 2,
        sender_boot: newest,
        ..envelope("a", false)
    };
    let out = r.step(Event::Arrived {
        stream: 100,
        envelope: new_frame,
        local: HOLDS,
    });
    assert!(received(&out).is_some());
}

// ---- The limits ----

#[test]
fn a_message_over_the_size_limit_ends_at_once() {
    let mut r = Rig::with(Config {
        max_message_bytes: 3,
        ..Config::default()
    });
    let out = r.caller(1, "a");
    assert_eq!(never_ran(ended(&out)), NeverRan::TooLarge);
}

#[test]
fn a_send_past_the_peers_waiting_limit_ends_at_once() {
    let mut r = Rig::with(Config {
        peer_waiting_limit: 2,
        ..Config::default()
    });
    r.on_wire(1, "a", 2);
    let out = r.caller(2, "a");
    assert_eq!(transmits(&out).len(), 1);
    let out = r.caller(3, "a");
    assert_eq!(never_ran(ended(&out)), NeverRan::TooManyWaiting);
    assert_eq!(r.m.counts().over_peer_limit, 1);
    assert_eq!(r.m.counts().highest_peer_waiting, 2);
}

#[test]
fn a_finished_send_makes_room_on_its_peer() {
    let mut r = Rig::with(Config {
        peer_waiting_limit: 1,
        ..Config::default()
    });
    r.on_wire(1, "a", 2);
    r.step(Event::Answered {
        id: WireId {
            sender: HERE,
            sequence: 1,
        },
        answer: (&Outcome::Ok(vec![])).into(),
    });
    let out = r.caller(2, "a");
    assert_eq!(transmits(&out).len(), 1);
}

#[test]
fn arrivals_past_the_lookup_limit_are_refused_as_overloaded() {
    let mut r = Rig::with(Config {
        arrival_limit: 2,
        ..Config::default()
    });
    r.arrive(1, "a", NONE);
    r.arrive(2, "b", NONE);
    let out = r.arrive(3, "c", NONE);
    assert_eq!(
        responded(&out).unwrap().1.refuse_reason(),
        RefuseReason::Overloaded
    );
    assert_eq!(r.m.counts().over_arrival_limit, 1);
    assert_eq!(r.m.counts().highest_arrivals_held, 2);
    // A message for an actor held here needs no lookup, so the limit does not apply.
    assert!(received(&r.arrive(4, "d", HOLDS)).is_some());
}

// ---- Stopping ----

#[test]
fn stopping_ends_every_send_with_what_is_known_of_it() {
    let mut r = Rig::new();
    r.on_wire(1, "a", 2);
    r.caller(2, "b");
    let out = r.step(Event::Stop);
    let results: BTreeMap<u64, _> = out
        .iter()
        .filter_map(|e| match e {
            Effect::Finish { call, result } => Some((*call, result.clone())),
            _ => None,
        })
        .collect();
    assert!(is_unknown(&results[&1]));
    assert_eq!(never_ran(results[&2].clone()), NeverRan::NoConnection);
    assert_eq!(r.m.sends_in_progress(), 0);
    // A stopped node starts nothing new.
    let out = r.caller(3, "c");
    assert_eq!(
        never_ran(ended(&out)),
        NeverRan::Refused(RefuseReason::ShuttingDown)
    );
}

// ---- The wire ----

#[test]
fn the_wire_format_round_trips() {
    let sent = envelope("a", true);
    let got = Envelope::decode(&*sent.encode_to_vec()).unwrap();
    assert_eq!(got, sent);
    for answer in [
        Answer::from(&Outcome::Ok(b"x".to_vec())),
        Answer::from(&Outcome::HandlerError("h".into())),
        Answer::from(&Outcome::Unknown("u".into())),
        Answer::from(&moved(3)),
        Answer::from(&RefuseReason::Overloaded),
        Answer::from(&RefuseReason::OutOfFiles),
    ] {
        assert_eq!(Answer::decode(&*answer.encode_to_vec()).unwrap(), answer);
    }
}

#[test]
fn every_reason_survives_the_wire() {
    for reason in [
        moved(3),
        RefuseReason::Fenced,
        RefuseReason::MailboxFull,
        RefuseReason::AtCapacity,
        RefuseReason::ShuttingDown,
        RefuseReason::LoadFailed,
        RefuseReason::Overloaded,
        RefuseReason::OutOfFiles,
    ] {
        assert_eq!(Refusal::from(&reason).refuse_reason(), reason);
    }
}

#[test]
fn a_reason_this_build_cannot_name_ends_at_once() {
    let unknown = Refusal {
        reason: 999,
        owner_node: None,
        owner_address: None,
    };
    assert_eq!(unknown.refuse_reason(), RefuseReason::MailboxFull);
    let unset = Refusal {
        reason: Reason::Unspecified as i32,
        owner_node: None,
        owner_address: None,
    };
    assert_eq!(unset.refuse_reason(), RefuseReason::MailboxFull);
}

#[test]
fn a_move_that_names_nobody_reads_as_a_fence() {
    let refusal = Refusal {
        reason: Reason::Moved as i32,
        owner_node: None,
        owner_address: None,
    };
    assert_eq!(refusal.refuse_reason(), RefuseReason::Fenced);
}

// ---- Time ----

#[test]
fn the_core_asks_to_wake_for_the_soonest_thing_due() {
    let mut r = Rig::new();
    assert_eq!(r.m.next_wakeup_ms(r.now), None);
    let out = r.send_with(1, "a", true, Some(50), None, NONE);
    assert_eq!(r.m.next_wakeup_ms(r.now), Some(50));
    r.open_and_transmit(&out, 2);
    r.now.mono_ms += 20;
    assert_eq!(r.m.next_wakeup_ms(r.now), Some(30));
}

/// The model-based test found this. After a delay nothing says what the record holds now, so an
/// attempt on this node reads it, and a full node named by it gives it up before it refuses.
#[test]
fn after_a_delay_a_full_node_here_reads_the_record_and_gives_it_up() {
    let mut r = Rig::new();
    let out = r.send_with(1, "a", true, None, Some(5_000), HOLDS);
    let message = out
        .iter()
        .find_map(|e| match e {
            Effect::Receive(m) => Some(m.id),
            _ => None,
        })
        .expect("an actor held here goes straight to Execution");
    r.step(Event::Refuse {
        message,
        reason: RefuseReason::MailboxFull,
    });
    let Stage::Backoff { until_ms } = r.m.send_view(1).unwrap().stage else {
        panic!("expected a delay")
    };
    // The actor was evicted during the delay, and the node filled up.
    let out = r.after(until_ms - r.now.mono_ms);
    assert!(out.iter().any(|e| matches!(e, Effect::Read(_))), "{out:?}");
    r.answer_read(&out, owner(Some(HERE.node)));
    let out = r.step(Event::LocalIs {
        actor: "a".into(),
        local: NONE,
    });
    assert!(
        out.contains(&Effect::GiveUp {
            actor: "a".into(),
            etag: "etag-1".into(),
            epoch: 1
        }),
        "{out:?}"
    );
}

/// The model-based test leaves this step out, because the model gives each send its own open. In
/// Rust two sends share one, so one failure moves both, and each still gets its own ending.
#[test]
fn a_failed_open_moves_every_send_that_shares_it() {
    let mut r = Rig::new();
    let out = r.caller(1, "a");
    let out = r.lookup_finds(&out, 2);
    assert_eq!(opens_to(&out), vec![2]);
    // The route is known now, and the second send waits on the same open.
    let out = r.caller(2, "a");
    assert!(opens_to(&out).is_empty(), "{out:?}");
    assert!(transmits(&out).is_empty(), "{out:?}");
    let out = r.step(Event::OpenFailed { peer: 2 });
    assert!(finished(&out).is_none(), "{out:?}");
    assert_eq!(r.m.route("a"), None);
    for call in [1, 2] {
        assert_eq!(r.m.send_view(call).unwrap().stage, Stage::Resolving);
        assert_eq!(r.m.send_view(call).unwrap().opens, 1);
    }
    // One read serves both, and the same node again ends both.
    let out = r.lookup_finds(&out, 2);
    let mut ended: Vec<(u64, NeverRan)> = out
        .iter()
        .filter_map(|e| match e {
            Effect::Finish { call, result } => Some((*call, never_ran(result.clone()))),
            _ => None,
        })
        .collect();
    ended.sort_by_key(|(call, _)| *call);
    assert_eq!(
        ended,
        vec![(1, NeverRan::NoConnection), (2, NeverRan::NoConnection)]
    );
    assert!(r.m.send_view(1).is_none() && r.m.send_view(2).is_none());
}

// ---- Wakes ----

const ENTRY: &str = "wake/2026-11-08/10/00/a/1-1";

fn wake_envelope() -> Envelope {
    Envelope {
        kind: Some(envelope::Kind::Wake(ENTRY.as_bytes().to_vec())),
        ..envelope("a", false)
    }
}
fn wake_ended(out: &[Effect]) -> Option<Result<Vec<u8>, SendError>> {
    out.iter().find_map(|e| match e {
        Effect::WakeEnded { result, .. } => Some(result.clone()),
        _ => None,
    })
}
/// An entry that names this actor, which is all a node takes a wake for.
fn entry_of(actor: &str) -> String {
    let segment = temperd_ownership::actor_segment(actor);
    format!("wake/2026-11-08/10/00/{segment}/1-1")
}
fn handed_over(out: &[Effect]) -> bool {
    out.contains(&Effect::Wake {
        actor: "a".into(),
        entry: ENTRY.into(),
    })
}
impl Rig {
    fn wake(&mut self, local: Local) -> Vec<Effect> {
        self.step(Event::Wake {
            actor: "a".into(),
            entry: ENTRY.into(),
            local,
        })
    }
    /// A wake gets as far as one attempt on the wire, to `node`.
    fn wake_on_wire(&mut self, node: u64) -> Envelope {
        let out = self.wake(NONE);
        let mut out = self.lookup_finds(&out, node);
        if transmits(&out).is_empty() {
            out = self.step(Event::Opened { peer: node });
        }
        let frames = transmits(&out);
        assert_eq!(frames.len(), 1);
        frames[0].clone()
    }
}

#[test]
fn a_wake_for_an_actor_on_another_node_goes_out_as_a_frame_of_kind_wake() {
    let mut r = Rig::new();
    let frame = r.wake_on_wire(2);
    assert_eq!(
        frame.kind,
        Some(envelope::Kind::Wake(ENTRY.as_bytes().to_vec()))
    );
    assert!(!frame.may_wait_for_room);
    let out = r.step(Event::Answered {
        id: WireId {
            sender: HERE,
            sequence: frame.sequence,
        },
        answer: Answer::wake_taken(),
    });
    assert_eq!(wake_ended(&out), Some(Ok(vec![])));
    assert_eq!(r.m.sends_in_progress(), 0);
    assert_eq!(finished(&out), None, "nobody waits for a wake");
}

#[test]
fn a_wake_that_a_lookup_frees_loads_here() {
    let mut r = Rig::new();
    let out = r.wake(NONE);
    let out = r.answer_read(&out, owner(Some(2)));
    let out = r.answer_read(&out, lease_until(2, 0, 10));
    assert!(asks_about(&out, "a"));
    let out = r.step(Event::LocalIs {
        actor: "a".into(),
        local: ROOM,
    });
    assert!(handed_over(&out));
    assert_eq!(received(&out), None, "a wake is no message");
    let out = r.step(Event::WakeTaken { actor: "a".into() });
    assert_eq!(wake_ended(&out), Some(Ok(vec![])));
    assert_eq!(r.m.arrivals_in_progress(), 0);
}

#[test]
fn a_wake_follows_a_refusal_that_names_the_owner() {
    let mut r = Rig::new();
    let frame = r.wake_on_wire(2);
    assert_eq!(opens_to(&r.refuse(frame.sequence, &moved(3))), vec![3]);
    let out = r.step(Event::Opened { peer: 3 });
    let again = transmits(&out);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].sequence, frame.sequence);
    assert_eq!(wake_ended(&out), None);
}

#[test]
fn a_wake_ends_on_a_refusal_that_a_message_with_a_budget_would_wait_out() {
    for reason in [
        RefuseReason::Fenced,
        RefuseReason::ShuttingDown,
        RefuseReason::Overloaded,
        RefuseReason::LoadFailed,
    ] {
        let mut r = Rig::new();
        let frame = r.wake_on_wire(2);
        let out = r.refuse(frame.sequence, &reason);
        assert!(
            matches!(wake_ended(&out), Some(Err(SendError::NeverRan(_)))),
            "{reason:?}: {out:?}"
        );
        assert_eq!(r.m.sends_in_progress(), 0);
        assert_eq!(r.m.counts().handler_send_errors, 0);
    }
}

#[test]
fn a_full_node_makes_a_wake_pick_the_node_with_the_most_room() {
    let mut r = Rig::with(Config {
        loaded_limit: 10,
        ..Config::default()
    });
    let frame = r.wake_on_wire(2);
    let out = r.refuse(frame.sequence, &RefuseReason::AtCapacity);
    let out = r.answer_read(&out, listed(&[2, 3]));
    let reads: Vec<RequestId> = out
        .iter()
        .filter_map(|e| match e {
            Effect::Read(request) => Some(request.id),
            _ => None,
        })
        .collect();
    r.step(Event::Completed(reads[0], lease(2, 10)));
    let out = r.step(Event::Completed(reads[1], lease(3, 1)));
    assert_eq!(opens_to(&out), vec![3]);
    let out = r.step(Event::Opened { peer: 3 });
    assert!(!transmits(&out)[0].may_wait_for_room);
}

#[test]
fn a_wake_that_finds_no_node_with_room_ends_and_does_not_wait() {
    let mut r = Rig::with(Config {
        loaded_limit: 1,
        ..Config::default()
    });
    let frame = r.wake_on_wire(2);
    let out = r.refuse(frame.sequence, &RefuseReason::AtCapacity);
    let out = r.answer_read(&out, listed(&[2]));
    let out = r.answer_read(&out, lease(2, 1));
    assert_eq!(
        wake_ended(&out),
        Some(Err(SendError::NeverRan(NeverRan::Refused(
            RefuseReason::AtCapacity
        ))))
    );
    assert!(transmits(&out).is_empty());
    assert_eq!(r.m.sends_in_progress(), 0);
}

#[test]
fn a_wake_whose_connection_breaks_ends_and_is_not_sent_again() {
    let mut r = Rig::new();
    r.wake_on_wire(2);
    let out = r.step(Event::Broke { peer: 2 });
    assert!(matches!(wake_ended(&out), Some(Err(SendError::Unknown(_)))));
    assert!(transmits(&out).is_empty());
    assert_eq!(r.m.sends_in_progress(), 0);
}

#[test]
fn a_wake_with_a_failed_lookup_ends_with_no_delay() {
    let mut r = Rig::new();
    let out = r.wake(NONE);
    let out = r.answer_read(&out, Response::Failed("bucket".into()));
    assert_eq!(
        wake_ended(&out),
        Some(Err(SendError::NeverRan(NeverRan::NoConnection)))
    );
    assert_eq!(r.m.next_wakeup_ms(r.now), None);
}

#[test]
fn a_stopped_node_ends_a_wake_at_once() {
    let mut r = Rig::new();
    r.step(Event::Stop);
    let out = r.wake(NONE);
    assert!(matches!(
        wake_ended(&out),
        Some(Err(SendError::NeverRan(NeverRan::Refused(
            RefuseReason::ShuttingDown
        ))))
    ));
}

#[test]
fn an_arriving_wake_for_a_held_actor_is_handed_over_and_answered_when_taken() {
    let mut r = Rig::new();
    let out = r.step(Event::Arrived {
        stream: 9,
        envelope: wake_envelope(),
        local: HOLDS,
    });
    assert!(handed_over(&out));
    assert_eq!(r.m.arrivals_in_progress(), 1);
    let out = r.step(Event::WakeTaken { actor: "a".into() });
    assert_eq!(
        out,
        vec![Effect::Respond {
            stream: 9,
            answer: Answer::wake_taken()
        }]
    );
    assert_eq!(r.m.arrivals_in_progress(), 0);
}

#[test]
fn an_arriving_wake_for_an_actor_named_elsewhere_is_told_where() {
    let mut r = Rig::new();
    let out = r.step(Event::Arrived {
        stream: 9,
        envelope: wake_envelope(),
        local: NONE,
    });
    let out = r.lookup_finds(&out, 3);
    let (stream, refusal) = responded(&out).expect("a refusal");
    assert_eq!(stream, 9);
    assert_eq!(refusal.refuse_reason(), moved(3));
    assert!(!handed_over(&out));
}

#[test]
fn an_arriving_wake_at_a_full_node_is_refused_as_at_capacity() {
    let mut r = Rig::new();
    let out = r.step(Event::Arrived {
        stream: 9,
        envelope: wake_envelope(),
        local: NONE,
    });
    r.answer_read(&out, Response::Missing);
    let out = r.step(Event::LocalIs {
        actor: "a".into(),
        local: NONE,
    });
    let (_, refusal) = responded(&out).expect("a refusal");
    assert_eq!(refusal.refuse_reason(), RefuseReason::AtCapacity);
    assert!(!handed_over(&out));
}

#[test]
fn what_the_engine_says_of_an_actor_answers_every_wake_for_it() {
    let refused = |event: Event, expected: RefuseReason| {
        let mut r = Rig::new();
        for stream in [8, 9] {
            r.step(Event::Arrived {
                stream,
                envelope: Envelope {
                    sequence: stream,
                    ..wake_envelope()
                },
                local: HOLDS,
            });
        }
        let out = r.step(event);
        assert_eq!(out.len(), 2, "{out:?}");
        for effect in &out {
            let Effect::Respond {
                answer:
                    Answer {
                        kind: Some(answer::Kind::Refused(refusal)),
                    },
                ..
            } = effect
            else {
                panic!("{effect:?}");
            };
            assert_eq!(refusal.refuse_reason(), expected);
        }
        assert_eq!(r.m.arrivals_in_progress(), 0);
    };
    refused(
        Event::WakeRefused { actor: "a".into() },
        RefuseReason::Fenced,
    );
    refused(
        Event::WakeMoved {
            actor: "a".into(),
            node: 3,
            address: "addr-3".into(),
        },
        moved(3),
    );
}

#[test]
fn a_stopping_node_answers_the_wakes_it_was_holding() {
    let mut r = Rig::new();
    r.step(Event::Arrived {
        stream: 9,
        envelope: wake_envelope(),
        local: HOLDS,
    });
    let out = r.step(Event::Stop);
    let (stream, refusal) = responded(&out).expect("a refusal");
    assert_eq!(stream, 9);
    assert_eq!(refusal.refuse_reason(), RefuseReason::ShuttingDown);
    assert_eq!(r.m.arrivals_in_progress(), 0);
}

#[test]
fn a_wake_that_names_no_entry_is_refused() {
    let mut r = Rig::new();
    let out = r.step(Event::Arrived {
        stream: 9,
        envelope: Envelope {
            kind: Some(envelope::Kind::Wake(vec![0xff, 0xfe])),
            ..envelope("a", false)
        },
        local: HOLDS,
    });
    let (_, refusal) = responded(&out).expect("a refusal");
    assert_eq!(refusal.refuse_reason(), RefuseReason::LoadFailed);
    assert_eq!(r.m.arrivals_in_progress(), 0);
}

#[test]
fn wakes_are_past_the_arrival_limit_like_any_frame() {
    let mut r = Rig::with(Config {
        arrival_limit: 1,
        ..Config::default()
    });
    r.step(Event::Arrived {
        stream: 8,
        envelope: Envelope {
            sequence: 8,
            ..wake_envelope()
        },
        local: NONE,
    });
    let out = r.step(Event::Arrived {
        stream: 9,
        envelope: Envelope {
            sequence: 9,
            ..wake_envelope()
        },
        local: NONE,
    });
    let (stream, refusal) = responded(&out).expect("a refusal");
    assert_eq!(stream, 9);
    assert_eq!(refusal.refuse_reason(), RefuseReason::Overloaded);
}

#[test]
fn a_wake_past_the_peers_limit_ends_at_once() {
    let mut r = Rig::with(Config {
        peer_waiting_limit: 1,
        ..Config::default()
    });
    r.wake_on_wire(2);
    let out = r.wake(NONE);
    assert_eq!(
        wake_ended(&out),
        Some(Err(SendError::NeverRan(NeverRan::TooManyWaiting)))
    );
    assert_eq!(r.m.sends_in_progress(), 1);
}

#[test]
fn wakes_stop_at_half_of_a_peers_waiting_limit_and_callers_keep_the_rest() {
    let mut r = Rig::with(Config {
        peer_waiting_limit: 4,
        ..Config::default()
    });
    r.wake_on_wire(2);
    let second = r.wake(NONE);
    assert_eq!(transmits(&second).len(), 1, "{second:?}");
    assert_eq!(r.m.sends_in_progress(), 2);
    // Its entry stays, and the scan hears it never left, so the next scan need not wait to send it.
    let third = r.wake(NONE);
    assert!(
        third.contains(&Effect::WakeNotSent {
            entry: ENTRY.into()
        }),
        "{third:?}"
    );
    assert_eq!(
        wake_ended(&third),
        Some(Err(SendError::NeverRan(NeverRan::TooManyWaiting)))
    );
    assert_eq!(r.m.sends_in_progress(), 2);
    // Callers still have the limit they were promised, with the wakes counted in it.
    assert_eq!(transmits(&r.caller(1, "a")).len(), 1);
    assert_eq!(transmits(&r.caller(2, "a")).len(), 1);
    let out = r.caller(3, "a");
    assert_eq!(never_ran(ended(&out)), NeverRan::TooManyWaiting);
    r.m.validate().unwrap();
}

#[test]
fn a_wake_still_goes_where_a_peers_waiting_limit_is_one() {
    let mut r = Rig::with(Config {
        peer_waiting_limit: 1,
        ..Config::default()
    });
    r.wake_on_wire(2);
    assert_eq!(r.m.sends_in_progress(), 1);
}

#[test]
fn a_wake_with_an_entry_that_is_no_entry_or_names_another_actor_ends_at_the_sender() {
    for entry in [
        "not a key",
        "actors/a/owner.json",
        "wake/1970-01-01/00/01/other/1-1",
        "wake/scanner.json",
    ] {
        let mut r = Rig::new();
        let frame = Envelope {
            kind: Some(envelope::Kind::Wake(entry.as_bytes().to_vec())),
            ..envelope("a", false)
        };
        let out = r.step(Event::Arrived {
            stream: 5,
            envelope: frame,
            local: HOLDS,
        });
        assert!(
            !out.iter().any(|e| matches!(e, Effect::Wake { .. })),
            "{entry}: {out:?}"
        );
        let (stream, refusal) = responded(&out).expect("a refusal");
        assert_eq!(stream, 5, "{entry}");
        assert_eq!(refusal.refuse_reason(), RefuseReason::LoadFailed, "{entry}");
    }
    let mut r = Rig::new();
    let frame = Envelope {
        kind: Some(envelope::Kind::Wake(vec![0xff, 0xfe])),
        ..envelope("a", false)
    };
    let out = r.step(Event::Arrived {
        stream: 5,
        envelope: frame,
        local: HOLDS,
    });
    assert!(!out.iter().any(|e| matches!(e, Effect::Wake { .. })));
    assert!(responded(&out).is_some());
}

/// A frame runs once, whatever it carries. The same wake sent again is a new frame, as above.
#[test]
fn a_copy_of_a_wake_frame_goes_to_execution_once() {
    let mut r = Rig::new();
    let arrives = |stream| Event::Arrived {
        stream,
        envelope: Envelope {
            sequence: 5,
            ..wake_envelope()
        },
        local: HOLDS,
    };
    assert!(handed_over(&r.step(arrives(5))));
    let copy = r.step(arrives(6));
    assert!(!handed_over(&copy), "{copy:?}");
    let told = copy.iter().any(|e| {
        matches!(
            e,
            Effect::Respond {
                stream: 6,
                answer: Answer {
                    kind: Some(answer::Kind::Copy(_))
                },
            }
        )
    });
    assert!(told, "{copy:?}");
    let first = r.step(Event::WakeTaken { actor: "a".into() });
    assert_eq!(
        first,
        vec![Effect::Respond {
            stream: 5,
            answer: Answer::wake_taken()
        }]
    );
    assert_eq!(r.m.arrivals_in_progress(), 0);
}

#[test]
fn a_wake_frame_keeps_its_kind_on_the_wire() {
    let bytes = wake_envelope().encode_to_vec();
    let decoded = Envelope::decode(bytes.as_slice()).unwrap();
    assert_eq!(decoded, wake_envelope());
}

// ---- A second release: decision 6 ----

/// This node's release runs actor types `a` and `b`, and has a handler for every body but `new`.
#[derive(Debug)]
struct OldRelease;

impl Release for OldRelease {
    fn runs(&self, actor: &str) -> bool {
        matches!(self.type_of(actor), "a" | "b")
    }
    fn knows(&self, _: &str, body: &[u8]) -> bool {
        body != b"new"
    }
    fn type_of<'a>(&self, actor: &'a str) -> &'a str {
        actor.split('/').next().unwrap_or_default()
    }
    fn types(&self) -> Vec<String> {
        vec!["a".into(), "b".into()]
    }
}

impl Rig {
    fn old() -> Self {
        let mut r = Self::new();
        r.m.set_release(Arc::new(OldRelease));
        r
    }
    fn arrive_body(&mut self, stream: u64, actor: &str, body: &[u8], local: Local) -> Vec<Effect> {
        self.step(Event::Arrived {
            stream,
            envelope: Envelope {
                sequence: stream,
                kind: Some(envelope::Kind::Body(body.to_vec())),
                ..envelope(actor, false)
            },
            local,
        })
    }
    fn arrive_wake(&mut self, stream: u64, actor: &str, local: Local) -> Vec<Effect> {
        self.step(Event::Arrived {
            stream,
            envelope: Envelope {
                sequence: stream,
                kind: Some(envelope::Kind::Wake(entry_of(actor).into_bytes())),
                ..envelope(actor, false)
            },
            local,
        })
    }
    /// The picker reads a copy of the leases: this node, its load and the types it lists.
    fn leases(&mut self, out: &[Effect], shown: &[(u64, usize, &[&str])]) -> Vec<Effect> {
        let nodes: Vec<u64> = shown.iter().map(|(node, ..)| *node).collect();
        let out = self.answer_read(out, listed(&nodes));
        let reads: Vec<RequestId> = out
            .iter()
            .filter_map(|e| match e {
                Effect::Read(request) => Some(request.id),
                _ => None,
            })
            .collect();
        let mut last = vec![];
        for (read, (node, loaded, types)) in reads.into_iter().zip(shown) {
            last = self.step(Event::Completed(read, typed_lease(*node, *loaded, types)));
        }
        last
    }
    /// A send with its target on the wire and the connection open.
    fn opened(&mut self, out: Vec<Effect>, node: u64) -> Envelope {
        assert_eq!(opens_to(&out), vec![node], "{out:?}");
        let out = self.step(Event::Opened { peer: node });
        transmits(&out)[0].clone()
    }
}

fn typed_lease(node: u64, loaded_actors: usize, types: &[&str]) -> Response {
    Response::Found {
        etag: "lease".into(),
        bytes: serde_json::to_vec(&Lease {
            address: format!("addr-{node}"),
            loaded_actors,
            holder: Process { node, boot: 1 },
            revision: 1,
            expires_ms: LEASE_END_MS,
            revoked: false,
            actor_types: types.iter().map(|t| (*t).to_owned()).collect(),
        })
        .unwrap(),
    }
}
fn refused_for(out: &[Effect]) -> RefuseReason {
    responded(out).expect("a refusal").1.refuse_reason()
}
fn named_here(r: &mut Rig, out: &[Effect]) {
    r.answer_read(out, owner(Some(HERE.node)));
}

#[test]
fn a_held_actor_refuses_a_message_it_has_no_handler_for_and_stays_the_owner() {
    let mut r = Rig::old();
    let out = r.arrive_body(9, "a/1", b"new", HOLDS);
    assert_eq!(refused_for(&out), RefuseReason::WrongRelease);
    assert!(received(&out).is_none());
    // The same actor takes a message it knows.
    let out = r.arrive_body(10, "a/1", b"known", HOLDS);
    assert!(received(&out).is_some());
}

#[test]
fn a_free_actor_refuses_a_message_it_has_no_handler_for_before_any_claim() {
    let mut r = Rig::old();
    let out = r.arrive_body(9, "a/1", b"new", ROOM);
    let out = r.answer_read(&out, Response::Missing);
    assert!(asks_about(&out, "a/1"));
    let out = r.step(Event::LocalIs {
        actor: "a/1".into(),
        local: ROOM,
    });
    assert_eq!(refused_for(&out), RefuseReason::CannotRun);
    assert!(received(&out).is_none());
    assert!(!out.iter().any(|e| matches!(e, Effect::GiveUp { .. })));
}

#[test]
fn a_named_node_lacking_a_message_stays_the_owner_and_gives_up_nothing() {
    let mut r = Rig::old();
    let out = r.arrive_body(9, "a/1", b"new", ROOM);
    named_here(&mut r, &out);
    let out = r.step(Event::LocalIs {
        actor: "a/1".into(),
        local: ROOM,
    });
    assert_eq!(refused_for(&out), RefuseReason::WrongRelease);
    assert!(!out.iter().any(|e| matches!(e, Effect::GiveUp { .. })));
}

#[test]
fn a_named_node_without_the_type_gives_up_the_record_and_then_refuses() {
    let mut r = Rig::old();
    let out = r.arrive_body(9, "z/1", b"known", ROOM);
    named_here(&mut r, &out);
    let out = r.step(Event::LocalIs {
        actor: "z/1".into(),
        local: ROOM,
    });
    assert!(out.contains(&Effect::GiveUp {
        actor: "z/1".into(),
        etag: "etag-1".into(),
        epoch: 1,
    }));
    assert!(
        responded(&out).is_none(),
        "it refuses only once it has given up"
    );
    assert!(received(&out).is_none());
    let out = r.step(Event::GaveUp {
        actor: "z/1".into(),
        result: GiveUpResult::Stored,
    });
    assert_eq!(refused_for(&out), RefuseReason::CannotRun);
}

#[test]
fn a_give_up_that_lost_looks_again_and_one_it_cannot_tell_about_says_fenced() {
    let mut r = Rig::old();
    let out = r.arrive_body(9, "z/1", b"known", ROOM);
    named_here(&mut r, &out);
    r.step(Event::LocalIs {
        actor: "z/1".into(),
        local: ROOM,
    });
    let out = r.step(Event::GaveUp {
        actor: "z/1".into(),
        result: GiveUpResult::Changed,
    });
    assert_eq!(the_read(&out).operation, Operation::get(owner_key("z/1")));
    assert!(responded(&out).is_none());

    let out = r.answer_read(&out, owner(Some(HERE.node)));
    assert!(asks_about(&out, "z/1"));
    r.step(Event::LocalIs {
        actor: "z/1".into(),
        local: ROOM,
    });
    let out = r.step(Event::GaveUp {
        actor: "z/1".into(),
        result: GiveUpResult::Unknown,
    });
    assert_eq!(refused_for(&out), RefuseReason::Fenced);
}

#[test]
fn a_free_node_without_the_type_refuses_with_no_claim() {
    let mut r = Rig::old();
    let out = r.arrive_body(9, "z/1", b"known", ROOM);
    let out = r.answer_read(&out, Response::Missing);
    assert!(asks_about(&out, "z/1"));
    let out = r.step(Event::LocalIs {
        actor: "z/1".into(),
        local: ROOM,
    });
    assert_eq!(refused_for(&out), RefuseReason::CannotRun);
    assert!(received(&out).is_none());
}

#[test]
fn a_message_allowed_to_wait_is_still_checked() {
    let mut r = Rig::old();
    let out = r.step(Event::Arrived {
        stream: 9,
        envelope: Envelope {
            kind: Some(envelope::Kind::Body(b"new".to_vec())),
            ..envelope("a/1", true)
        },
        local: NONE,
    });
    let out = r.answer_read(&out, Response::Missing);
    assert!(asks_about(&out, "a/1"));
    let out = r.step(Event::LocalIs {
        actor: "a/1".into(),
        local: NONE,
    });
    assert_eq!(refused_for(&out), RefuseReason::CannotRun);
}

#[test]
fn a_wake_for_a_type_this_node_lacks_refuses_and_a_named_node_gives_up_first() {
    let mut r = Rig::old();
    let out = r.arrive_wake(9, "z/1", ROOM);
    let out = r.answer_read(&out, Response::Missing);
    assert!(asks_about(&out, "z/1"));
    let out = r.step(Event::LocalIs {
        actor: "z/1".into(),
        local: ROOM,
    });
    assert_eq!(refused_for(&out), RefuseReason::CannotRun);
    assert!(!out.iter().any(|e| matches!(e, Effect::Wake { .. })));

    let out = r.arrive_wake(10, "z/2", ROOM);
    named_here(&mut r, &out);
    let out = r.step(Event::LocalIs {
        actor: "z/2".into(),
        local: ROOM,
    });
    assert!(out.iter().any(|e| matches!(e, Effect::GiveUp { .. })));
    assert!(!out.iter().any(|e| matches!(e, Effect::Wake { .. })));
}

#[test]
fn a_wake_for_a_type_this_node_runs_ignores_what_its_entry_says() {
    let mut r = Rig::old();
    let out = r.arrive_wake(9, "a/1", HOLDS);
    assert!(out.iter().any(|e| matches!(e, Effect::Wake { .. })));
}

#[test]
fn a_sender_with_a_budget_waits_on_wrong_release_and_a_client_ends() {
    let mut r = Rig::new();
    let seq = r.on_wire(1, "a", 2);
    let out = r.refuse(seq, &RefuseReason::WrongRelease);
    assert_eq!(
        never_ran(ended(&out)),
        NeverRan::Refused(RefuseReason::WrongRelease)
    );

    let out = r.with_helper(2, "a", 500);
    let seq = r.open_and_transmit(&out, 2);
    let out = r.refuse(seq, &RefuseReason::WrongRelease);
    assert!(finished(&out).is_none());
    assert_eq!(r.m.route("a"), None);
    let view = r.m.send_view(seq).unwrap();
    assert!(matches!(view.stage, Stage::Backoff { .. }));
    assert_eq!(view.refusals, 0, "a wait spends no refusal");
    // It reads the record again, and the budget ends the wait in the end.
    let out = r.after(100);
    let out = r.lookup_finds(&out, 2);
    let out = r.refuse(transmits(&out)[0].sequence, &RefuseReason::WrongRelease);
    assert!(finished(&out).is_none());
    let out = r.after(200);
    let out = r.lookup_finds(&out, 2);
    let out = r.refuse(transmits(&out)[0].sequence, &RefuseReason::WrongRelease);
    assert_eq!(never_ran(ended(&out)), NeverRan::BudgetUsed);
}

#[test]
fn cannot_run_goes_to_the_picker_which_keeps_only_nodes_listing_the_type() {
    let mut r = Rig::old();
    let seq = r.on_wire(1, "a", 2);
    let out = r.refuse(seq, &RefuseReason::CannotRun);
    assert_eq!(r.m.route("a"), None);
    // Node 3 shows the most room and lists another type. Node 4 is fuller and lists it.
    let out = r.leases(&out, &[(2, 0, &["a"]), (3, 0, &["z"]), (4, 5, &["z", "a"])]);
    let frame = r.opened(out, 4);
    assert!(!frame.may_wait_for_room);
    assert!(r.m.probes().any(|p| p == Probe::PickLeftOutType));
    assert!(r.m.probes().any(|p| p == Probe::PickLeftOutRefused));
}

#[test]
fn a_lease_that_lists_nothing_can_run_anything() {
    let mut r = Rig::old();
    let seq = r.on_wire(1, "a", 2);
    let out = r.refuse(seq, &RefuseReason::CannotRun);
    let out = r.leases(&out, &[(3, 0, &[])]);
    r.opened(out, 3);
}

#[test]
fn a_node_that_refused_is_skipped_for_the_rest_of_the_send_and_three_end_it() {
    let mut r = Rig::old();
    let seq = r.on_wire(1, "a", 2);
    let out = r.refuse(seq, &RefuseReason::CannotRun);
    let all: &[(u64, usize, &[&str])] = &[(2, 0, &["a"]), (3, 1, &["a"]), (4, 2, &["a"])];
    let out = r.leases(&out, all);
    r.opened(out, 3);
    let out = r.refuse(seq, &RefuseReason::CannotRun);
    // Today's rule would go back to node 2, which shows the most room.
    assert_eq!(opens_to(&out), vec![4]);
    let out = r.step(Event::Opened { peer: 4 });
    assert_eq!(transmits(&out).len(), 1);
    let out = r.refuse(seq, &RefuseReason::CannotRun);
    assert_eq!(
        never_ran(ended(&out)),
        NeverRan::Refused(RefuseReason::CannotRun)
    );
    assert_eq!(r.m.counts().refusal_limit_ended, 1);
}

// The picker's three endings.

#[test]
fn with_no_capable_node_a_client_ends_even_if_nothing_refused_for_room() {
    let mut r = Rig::old();
    let seq = r.on_wire(1, "a", 2);
    let out = r.refuse(seq, &RefuseReason::CannotRun);
    let out = r.leases(&out, &[(2, 0, &["a"]), (3, 0, &["z"])]);
    assert_eq!(
        never_ran(ended(&out)),
        NeverRan::Refused(RefuseReason::CannotRun)
    );
}

#[test]
fn with_no_capable_node_a_send_with_a_budget_waits_and_runs_when_one_appears() {
    let mut r = Rig::old();
    let out = r.with_helper(1, "a", 5_000);
    let seq = r.open_and_transmit(&out, 2);
    let out = r.refuse(seq, &RefuseReason::CannotRun);
    let out = r.leases(&out, &[(2, 0, &["a"]), (3, 0, &["z"])]);
    assert!(finished(&out).is_none());
    let view = r.m.send_view(seq).unwrap();
    assert!(matches!(view.stage, Stage::Backoff { .. }));
    assert_eq!(view.refusals, 1);
    // The record has no holder now. This node runs type `a`, so it tries itself.
    let out = r.after(100);
    let out = r.answer_read(&out, Response::Missing);
    assert!(asks_about(&out, "a"));
    assert!(r.m.probes().any(|p| p == Probe::NoCapableWaited));
}

#[test]
fn a_sender_without_the_type_skips_itself_spends_no_refusal_and_finds_a_new_node() {
    let mut r = Rig::old();
    let out = r.with_helper(1, "z/1", 5_000);
    let out = r.answer_read(&out, Response::Missing);
    assert!(!asks_about(&out, "z/1"), "it does not try itself");
    assert!(r.m.probes().any(|p| p == Probe::SkippedOwnNode));
    // No node runs it at first, so it waits and reads the leases again.
    let out = r.leases(&out, &[(HERE.node, 0, &["a", "b"]), (2, 0, &["a"])]);
    assert!(finished(&out).is_none());
    let view = r.m.send_view(1).unwrap();
    assert!(matches!(view.stage, Stage::Backoff { .. }));
    assert_eq!(view.refusals, 0);
    // A node that can appears, in a later copy.
    let out = r.after(1_500);
    let out = r.answer_read(&out, Response::Missing);
    let out = r.leases(&out, &[(HERE.node, 0, &["a", "b"]), (3, 9, &["z"])]);
    let frame = r.opened(out, 3);
    assert!(!frame.may_wait_for_room);
}

/// The lease of a dead node stays live, so a sender with no such type can pick it, fail to open it, look up and pick again. No
/// refusal is spent on any of that, so only the failed opens can stop it, and time need not pass.
#[test]
fn a_sender_without_the_type_stops_picking_a_node_it_cannot_open() {
    let mut r = Rig::old();
    let out = r.caller(1, "z/1");
    let out = r.answer_read(&out, Response::Missing);
    let out = r.leases(&out, &[(2, 0, &["z"]), (3, 5, &["z"])]);
    assert_eq!(opens_to(&out), vec![2]);
    let out = r.step(Event::OpenFailed { peer: 2 });
    let out = r.answer_read(&out, Response::Missing);
    // It leaves out the one it could not open, and tries the other.
    assert_eq!(opens_to(&out), vec![3]);
    let out = r.step(Event::OpenFailed { peer: 3 });
    let out = r.answer_read(&out, Response::Missing);
    assert_eq!(never_ran(ended(&out)), NeverRan::NoConnection);
    assert_eq!(r.m.sends_in_progress(), 0);

    // A wake ends the same way, and the next scan tries again.
    let out = r.step(Event::Wake {
        actor: "z/2".into(),
        entry: "entry".into(),
        local: NONE,
    });
    let out = r.answer_read(&out, Response::Missing);
    assert_eq!(opens_to(&out), vec![2]);
    let out = r.step(Event::OpenFailed { peer: 2 });
    let out = r.answer_read(&out, Response::Missing);
    assert_eq!(opens_to(&out), vec![3]);
    let out = r.step(Event::OpenFailed { peer: 3 });
    let out = r.answer_read(&out, Response::Missing);
    assert!(wake_ended(&out).is_some());
    assert_eq!(r.m.sends_in_progress(), 0);
}

#[test]
fn a_sender_with_a_budget_waits_out_a_node_it_cannot_open() {
    let mut r = Rig::old();
    let out = r.with_helper(1, "z/1", 5_000);
    let out = r.answer_read(&out, Response::Missing);
    let out = r.leases(&out, &[(2, 0, &["z"]), (3, 0, &["z"])]);
    assert_eq!(opens_to(&out), vec![2]);
    let out = r.step(Event::OpenFailed { peer: 2 });
    let out = r.answer_read(&out, Response::Missing);
    assert_eq!(opens_to(&out), vec![3]);
    let out = r.step(Event::OpenFailed { peer: 3 });
    let out = r.answer_read(&out, Response::Missing);
    assert!(finished(&out).is_none());
    assert!(matches!(
        r.m.send_view(1).unwrap().stage,
        Stage::Backoff { .. }
    ));
}

#[test]
fn a_client_without_the_type_ends_at_once_when_nothing_can_run_it() {
    let mut r = Rig::old();
    let out = r.caller(1, "z/1");
    let out = r.answer_read(&out, Response::Missing);
    let out = r.leases(&out, &[(HERE.node, 0, &["a", "b"])]);
    assert_eq!(
        never_ran(ended(&out)),
        NeverRan::Refused(RefuseReason::CannotRun)
    );
}

#[test]
fn a_sender_the_record_names_tries_itself_so_that_it_gives_the_record_up() {
    let mut r = Rig::old();
    let out = r.caller(1, "z/1");
    let out = r.answer_read(&out, owner(Some(HERE.node)));
    assert!(asks_about(&out, "z/1"));
    let out = r.step(Event::LocalIs {
        actor: "z/1".into(),
        local: ROOM,
    });
    assert!(out.iter().any(|e| matches!(e, Effect::GiveUp { .. })));
    let out = r.step(Event::GaveUp {
        actor: "z/1".into(),
        result: GiveUpResult::Stored,
    });
    // Its own refusal sent it to the picker.
    let out = r.leases(&out, &[(HERE.node, 0, &["a"]), (2, 0, &["z"])]);
    r.opened(out, 2);
}

#[test]
fn capable_nodes_showing_no_room_may_hold_the_message() {
    let limit = Config::default().loaded_limit;
    let mut r = Rig::old();
    let seq = r.on_wire(1, "a", 2);
    let out = r.refuse(seq, &RefuseReason::CannotRun);
    // Node 3 lacks the type and has room. Node 4 lists it and is full.
    let out = r.leases(&out, &[(2, 0, &["a"]), (3, 0, &["z"]), (4, limit, &["a"])]);
    let frame = r.opened(out, 4);
    assert!(frame.may_wait_for_room);
    assert!(r.m.probes().any(|p| p == Probe::NoNodeShowedRoom));
}

#[test]
fn every_capable_node_having_refused_for_room_gets_a_last_send_that_may_wait() {
    let mut r = Rig::old();
    let seq = r.on_wire(1, "a", 2);
    let out = r.refuse(seq, &RefuseReason::AtCapacity);
    // The copy is out of date, and both nodes show room.
    let out = r.leases(&out, &[(2, 0, &["a"]), (3, 0, &["a"])]);
    r.opened(out, 3);
    let out = r.refuse(seq, &RefuseReason::AtCapacity);
    let frames = transmits(&out);
    assert_eq!(frames.len(), 1, "{out:?}");
    assert!(frames[0].may_wait_for_room);
    assert!(r.m.probes().any(|p| p == Probe::PickLeftOutFull));
    assert_eq!(
        r.m.send_view(seq).unwrap().target,
        Some(Target::Peer {
            node: 3,
            address: "addr-3".into()
        })
    );
}

// A wake takes the same path, and the next scan does the retrying.

#[test]
fn a_wake_a_scan_finds_for_a_type_this_node_lacks_goes_to_a_node_that_has_it() {
    let mut r = Rig::old();
    let out = r.step(Event::Wake {
        actor: "z/1".into(),
        entry: "entry".into(),
        local: NONE,
    });
    let out = r.answer_read(&out, Response::Missing);
    let out = r.leases(
        &out,
        &[(HERE.node, 0, &["a"]), (2, 0, &["a"]), (3, 9, &["z"])],
    );
    let frame = r.opened(out, 3);
    assert!(matches!(frame.kind, Some(envelope::Kind::Wake(_))));
    assert!(!frame.may_wait_for_room);
}

#[test]
fn a_wake_refused_as_cannot_run_tries_another_node() {
    let mut r = Rig::old();
    let frame = r.wake_on_wire(2);
    let out = r.refuse(frame.sequence, &RefuseReason::CannotRun);
    let out = r.leases(&out, &[(2, 0, &["a", "b", "z"]), (3, 9, &["a", "b", "z"])]);
    r.opened(out, 3);
}

#[test]
fn a_wake_with_no_capable_node_ends_and_the_next_scan_tries_again() {
    let mut r = Rig::old();
    let out = r.step(Event::Wake {
        actor: "z/1".into(),
        entry: "entry".into(),
        local: NONE,
    });
    let out = r.answer_read(&out, Response::Missing);
    let out = r.leases(&out, &[(HERE.node, 0, &["a"]), (2, 0, &["a"])]);
    assert_eq!(
        wake_ended(&out),
        Some(Err(SendError::NeverRan(NeverRan::Refused(
            RefuseReason::CannotRun
        ))))
    );
    assert_eq!(r.m.sends_in_progress(), 0);
    assert!(r.m.probes().any(|p| p == Probe::WakeFoundNoCapable));
}

#[test]
fn the_new_reasons_cross_the_wire_and_a_sender_on_an_older_library_reads_a_wait() {
    for reason in [RefuseReason::WrongRelease, RefuseReason::CannotRun] {
        let refusal: Refusal = (&reason).into();
        let bytes = refusal.encode_to_vec();
        assert_eq!(
            Refusal::decode(bytes.as_slice()).unwrap().refuse_reason(),
            reason
        );
    }
    // What an older library does with a number it does not know, which this one does with a number from a later one, and
    // with 11, which an older node of this tree sent for an actor at its size cap.
    let later = Refusal {
        reason: 11,
        owner_node: None,
        owner_address: None,
    };
    assert_eq!(later.refuse_reason(), RefuseReason::MailboxFull);
}

#[test]
fn with_no_release_nothing_changes_for_a_body_or_a_lease() {
    let mut r = Rig::new();
    let out = r.arrive_body(9, "z/1", b"new", HOLDS);
    assert!(received(&out).is_some());
}

/// A lease for node 2 at another address, as its next process holds it.
fn lease_at(address: &str) -> Response {
    Response::Found {
        etag: "lease-2".into(),
        bytes: serde_json::to_vec(&Lease {
            address: address.into(),
            loaded_actors: 0,
            holder: Process { node: 2, boot: 2 },
            revision: 1,
            expires_ms: LEASE_END_MS,
            revoked: false,
            actor_types: vec![],
        })
        .unwrap(),
    }
}

impl Rig {
    /// Node 2's first process answered a call, so a connection to `addr-2` is open and the route for `actor` stands.
    fn connected_to_two(&mut self, actor: &str) {
        let first = self.on_wire(1, actor, 2);
        let _ = self.step(Event::Answered {
            id: WireId {
                sender: HERE,
                sequence: first,
            },
            answer: Answer {
                kind: Some(answer::Kind::Ok(vec![])),
            },
        });
    }
    /// A lookup for `actor` finds node 2 at `addr-2-new`.
    fn lookup_finds_new_address(&mut self, out: &[Effect]) -> Vec<Effect> {
        let out = self.answer_read(out, owner(Some(2)));
        self.answer_read(&out, lease_at("addr-2-new"))
    }
}

/// Reproducer: a node's lease names a new address, and a connection to its old one is still open.
#[test]
fn a_new_address_for_a_node_with_an_open_connection_goes_to_the_new_address() {
    let mut r = Rig::new();
    r.connected_to_two("a");
    // It stops and refuses, with its port still open. A second process of node 2 holds the lease on addr-2-new.
    let out = r.caller(2, "a");
    let second = transmits(&out)[0].sequence;
    let out = r.refuse(second, &RefuseReason::ShuttingDown);
    assert_eq!(
        never_ran(ended(&out)),
        NeverRan::Refused(RefuseReason::ShuttingDown)
    );
    let out = r.caller(3, "a");
    let out = r.lookup_finds_new_address(&out);
    assert!(
        out.contains(&Effect::Open {
            peer: 2,
            address: "addr-2-new".into()
        }),
        "the send went out on the connection to the old address: {out:?}"
    );
    assert!(transmits(&out).is_empty(), "{out:?}");
    r.m.validate().unwrap();
    let out = r.step(Event::Opened { peer: 2 });
    assert_eq!(transmits(&out).len(), 1, "{out:?}");
    assert_eq!(
        r.m.route("a"),
        Some(&Target::Peer {
            node: 2,
            address: "addr-2-new".into()
        })
    );
    r.m.validate().unwrap();
    assert!(r.m.probes().any(|p| p == Probe::AddressChanged));
}

/// Nothing reports on the old connection once it is replaced, and something on it may have run, so its waiters end as a break's do.
#[test]
fn a_call_on_the_connection_a_new_address_replaces_ends_unknown() {
    let mut r = Rig::new();
    r.connected_to_two("a");
    // This route is older than the new address, and it goes when the connection does.
    let out = r.caller(2, "a");
    assert_eq!(transmits(&out).len(), 1);
    let out = r.caller(3, "b");
    let out = r.lookup_finds_new_address(&out);
    assert!(is_unknown(&ended(&out)), "{out:?}");
    assert_eq!(opens_to(&out), vec![2]);
    assert_eq!(r.m.route("a"), None);
    r.m.validate().unwrap();
}

/// A route or a send's target can be older than the connection. It has read nothing new, so it closes nothing.
#[test]
fn an_older_address_held_by_a_send_does_not_replace_a_newer_connection() {
    let mut r = Rig::new();
    r.connected_to_two("a");
    // The helper's send waits out a full mailbox, and it keeps its target at addr-2.
    let out = r.send_with(2, "a", true, None, Some(5_000), NONE);
    let waiting = transmits(&out)[0].sequence;
    let out = r.refuse(waiting, &RefuseReason::MailboxFull);
    assert!(finished(&out).is_none());
    // Meanwhile another actor's lookup finds the new address.
    let out = r.caller(3, "b");
    let out = r.lookup_finds_new_address(&out);
    assert_eq!(opens_to(&out), vec![2]);
    let out = r.step(Event::Opened { peer: 2 });
    assert_eq!(transmits(&out).len(), 1);
    let out = r.after(Config::default().first_delay_ms);
    assert_eq!(opens_to(&out), Vec::<u64>::new(), "{out:?}");
    assert_eq!(transmits(&out).len(), 1, "{out:?}");
    r.m.validate().unwrap();
    // The next lookup finds what the connection reaches, so it stays.
    let out = r.caller(4, "c");
    let out = r.lookup_finds_new_address(&out);
    assert_eq!(opens_to(&out), Vec::<u64>::new(), "{out:?}");
    assert_eq!(transmits(&out).len(), 1, "{out:?}");
}

/// A connection still opening to the old address is left alone, and the send goes on it. It hears the refusal, and the next lookup moves on.
#[test]
fn a_send_waiting_on_an_open_to_an_older_address_keeps_its_own_target() {
    let mut r = Rig::new();
    let out = r.caller(1, "a");
    let out = r.lookup_finds(&out, 2);
    assert_eq!(opens_to(&out), vec![2]);
    let out = r.caller(2, "b");
    let out = r.lookup_finds_new_address(&out);
    assert_eq!(opens_to(&out), Vec::<u64>::new(), "{out:?}");
    let out = r.step(Event::Opened { peer: 2 });
    assert_eq!(transmits(&out).len(), 2, "{out:?}");
    r.m.validate().unwrap();
    let late = r.caller(3, "c");
    let out = r.lookup_finds_new_address(&late);
    assert!(
        out.contains(&Effect::Open {
            peer: 2,
            address: "addr-2-new".into()
        }),
        "{out:?}"
    );
}

// ---- A send from a node that is shutting down ----

impl Rig {
    /// A send with no waiter for a free actor reaches this node's Execution, which refuses it as shutting down. It waits out the first delay.
    fn refused_here_while_stopping(&mut self, actor: &str) -> Vec<Effect> {
        let out = self.no_waiter(1, actor);
        let out = self.answer_read(&out, Response::Missing);
        assert!(asks_about(&out, actor), "{out:?}");
        let out = self.step(Event::LocalIs {
            actor: actor.into(),
            local: ROOM,
        });
        let message = received(&out).expect("this node's Execution has it");
        let out = self.step(Event::Refuse {
            message: message.id,
            reason: RefuseReason::ShuttingDown,
        });
        assert!(finished(&out).is_none(), "{out:?}");
        self.m.validate().unwrap();
        self.after(Config::default().first_delay_ms)
    }
    /// The bucket answers a lookup that found the actor free, and shows these nodes' leases.
    fn free_and_leases(&mut self, out: &[Effect], nodes: &[u64]) -> Vec<Effect> {
        let out = self.answer_read(out, Response::Missing);
        self.leases_show(&out, nodes)
    }
    fn leases_show(&mut self, out: &[Effect], nodes: &[u64]) -> Vec<Effect> {
        let mut out = self.answer_read(out, listed(nodes));
        for node in nodes {
            let id = the_read_of(&out, &lease_key(*node));
            let more = self.step(Event::Completed(id, lease(*node, 0)));
            out.extend(more);
        }
        out
    }
}

fn the_read_of(out: &[Effect], key: &str) -> RequestId {
    out.iter()
        .find_map(|e| match e {
            Effect::Read(r) if r.operation == Operation::get(key) => Some(r.id),
            _ => None,
        })
        .expect("a read of that key")
}

/// The finding: nothing but this node was tried, so the budget ran out. The refusal is the proof that lets the send go on, and it goes to
/// one other node, once.
#[test]
fn a_send_refused_by_its_own_stopping_node_goes_to_another_node_once() {
    let mut r = Rig::new();
    let out = r.refused_here_while_stopping("a");
    let out = r.free_and_leases(&out, &[1, 2]);
    assert_eq!(opens_to(&out), vec![2], "{out:?}");
    assert!(received(&out).is_none(), "{out:?}");
    r.m.validate().unwrap();
    let out = r.step(Event::Opened { peer: 2 });
    let envelopes = transmits(&out);
    assert_eq!(envelopes.len(), 1, "{out:?}");
    assert!(r.m.probes().any(|p| p == Probe::LeftStoppingNode));
    let out = r.step(Event::Answered {
        id: WireId {
            sender: HERE,
            sequence: envelopes[0].sequence,
        },
        answer: Answer {
            kind: Some(answer::Kind::Ok(b"done".to_vec())),
        },
    });
    assert_eq!(ended(&out), Ok(b"done".to_vec()));
    assert_eq!(r.m.sends_in_progress(), 0);
    assert_eq!(r.m.counts().handler_send_errors, 0);
    assert_eq!(r.after(60_000), vec![]);
}

/// The attempt on the other node may have run, so what it says ends the send, and this node does not try again.
#[test]
fn a_send_that_left_its_stopping_node_ends_on_an_unknown_answer() {
    let mut r = Rig::new();
    let out = r.refused_here_while_stopping("a");
    let _ = r.free_and_leases(&out, &[1, 2]);
    let out = r.step(Event::Opened { peer: 2 });
    let sequence = transmits(&out)[0].sequence;
    let out = r.step(Event::Answered {
        id: WireId {
            sender: HERE,
            sequence,
        },
        answer: Answer {
            kind: Some(answer::Kind::Unknown("no idea".into())),
        },
    });
    assert!(is_unknown(&ended(&out)), "{out:?}");
    assert_eq!(r.after(60_000), vec![]);
}

/// While the record names this node its handoff has not ended, and any other node would send the message back. It waits on the budget.
#[test]
fn a_send_refused_by_its_own_stopping_node_waits_while_the_record_names_it() {
    let mut r = Rig::new();
    let out = r.refused_here_while_stopping("a");
    let out = r.answer_read(&out, owner(Some(1)));
    assert!(asks_about(&out, "a"), "{out:?}");
    let out = r.step(Event::LocalIs {
        actor: "a".into(),
        local: ROOM,
    });
    let message = received(&out).expect("this node's Execution has it");
    let out = r.step(Event::Refuse {
        message: message.id,
        reason: RefuseReason::ShuttingDown,
    });
    assert!(finished(&out).is_none(), "{out:?}");
    assert_eq!(r.m.counts().lease_reads, 0, "it read no leases");
    let view = r.m.send_view(1).unwrap();
    assert_eq!((view.refusals, view.retries), (0, 2));
    // Then the handoff ends and the record names nobody, so it can leave.
    let out = r.after(2 * Config::default().first_delay_ms);
    let out = r.free_and_leases(&out, &[1, 2]);
    assert_eq!(opens_to(&out), vec![2], "{out:?}");
}

/// A caller gets the never-ran error at once and retries, by Arun's decision.
#[test]
fn a_caller_refused_by_its_own_stopping_node_ends_at_once() {
    let mut r = Rig::new();
    let out = r.caller(1, "a");
    let _ = r.answer_read(&out, Response::Missing);
    let out = r.step(Event::LocalIs {
        actor: "a".into(),
        local: ROOM,
    });
    let message = received(&out).expect("this node's Execution has it");
    let out = r.step(Event::Refuse {
        message: message.id,
        reason: RefuseReason::ShuttingDown,
    });
    assert_eq!(
        never_ran(ended(&out)),
        NeverRan::Refused(RefuseReason::ShuttingDown)
    );
    assert_eq!(r.m.counts().lease_reads, 0);
}

/// Two nodes stopping at once. The other one shows the most room, because it is unloading, and the picker has to skip it once it refuses.
#[test]
fn a_send_that_left_its_stopping_node_skips_another_stopping_node() {
    let mut r = Rig::new();
    let out = r.refused_here_while_stopping("a");
    let _ = r.free_and_leases(&out, &[1, 2, 3]);
    let out = r.step(Event::Opened { peer: 2 });
    let first = transmits(&out)[0].sequence;
    let out = r.refuse(first, &RefuseReason::ShuttingDown);
    assert!(finished(&out).is_none(), "{out:?}");
    let out = r.after(2 * Config::default().first_delay_ms);
    // The copy of the leases is still good, so this needs no second reading of them.
    let out = r.answer_read(&out, Response::Missing);
    assert_eq!(opens_to(&out), vec![3], "{out:?}");
    r.m.validate().unwrap();
}

/// With no other node to go to, the send keeps its growing delays and ends with its budget, as a send with no waiter does.
#[test]
fn a_send_with_no_other_node_to_go_to_ends_with_its_budget() {
    let mut r = Rig::new();
    let mut out = r.refused_here_while_stopping("a");
    let mut waits = 0;
    loop {
        out = r.answer_read(&out, Response::Missing);
        let mut reading = out.clone();
        if !reading.is_empty() {
            reading = r.leases_show(&reading, &[1]);
        }
        assert_eq!(opens_to(&reading), Vec::<u64>::new(), "{reading:?}");
        assert!(received(&reading).is_none(), "{reading:?}");
        if let Some((_, result)) = finished(&reading) {
            assert_eq!(never_ran(result), NeverRan::BudgetUsed);
            break;
        }
        waits += 1;
        assert!(waits < 40, "it never ended");
        r.m.validate().unwrap();
        out = vec![];
        while !out.iter().any(|e| matches!(e, Effect::Read(_))) {
            out = r.after(100);
            if finished(&out).is_some() {
                break;
            }
        }
    }
    assert_eq!(r.m.counts().handler_send_errors, 1);
}
