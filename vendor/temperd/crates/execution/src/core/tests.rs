//! One test for each rule of the core, with no database and no futures.
use super::*;
use temperd_ownership::Process;

const NOW: Now = at(1_000);

const fn at(mono_ms: u64) -> Now {
    Now {
        wall_ms: mono_ms,
        mono_ms,
    }
}
/// A claim with no read of the owner record to start from.
fn claim(actor: &str) -> Effect {
    Effect::Claim {
        actor: actor.into(),
        known: None,
    }
}
fn activation(actor: &str) -> Activation {
    Activation {
        actor: actor.into(),
        holder: Process { node: 1, boot: 1 },
        epoch: 1,
    }
}
fn message(id: u64, actor: &str) -> Message {
    Message {
        id,
        actor: actor.into(),
        body: vec![],
        limit_ms: None,
        may_wait_for_room: true,
        known_owner: None,
    }
}
fn config() -> Config {
    Config {
        mailbox_limit: 2,
        loaded_limit: 2,
        loading_limit: 1,
        room_waiters: 2,
        ..Config::default()
    }
}

struct Bed {
    e: Execution,
    out: Vec<Effect>,
}

impl Bed {
    fn new(config: Config) -> Self {
        let mut e = Execution::new(config);
        e.step(NOW, Event::LeaseReady);
        Self { e, out: vec![] }
    }
    fn step(&mut self, event: Event) -> &[Effect] {
        self.step_at(NOW, event)
    }
    fn step_at(&mut self, now: Now, event: Event) -> &[Effect] {
        self.out = self.e.step(now, event);
        // What the Timers core hears has rules of its own, tested at the end of this file, and a wake's times are for
        // observers alone.
        self.out.retain(|effect| {
            !matches!(
                effect,
                Effect::Loaded { .. }
                    | Effect::Unloaded(_)
                    | Effect::Abandoned { .. }
                    | Effect::Woke { .. }
            )
        });
        &self.out
    }
    fn receive(&mut self, id: u64, actor: &str) -> &[Effect] {
        self.step(Event::Receive(message(id, actor)))
    }
    /// Take `actor` through a load to `Ready`, with the first effect a `Claim`.
    fn load(&mut self, id: u64, actor: &str) {
        assert_eq!(self.receive(id, actor), [claim(actor)]);
        self.finish_load(actor);
    }
    fn finish_load(&mut self, actor: &str) {
        let a = activation(actor);
        let woken = self.e.view(actor).is_some_and(|v| v.woken);
        let said = self.step(Event::ClaimWon(a.clone())).to_vec();
        // The claim ends a wake, and it says nothing else.
        if woken {
            assert_eq!(said, [Effect::WakeClaimed(actor.into())]);
        } else {
            assert!(said.is_empty(), "{said:?}");
        }
        let work = self.build_work(Event::Installed(a.clone()));
        self.step(Event::Built {
            work,
            activation: a,
            change: Default::default(),
        });
    }
    fn build_work(&mut self, event: Event) -> u64 {
        self.step(event);
        for e in &self.out {
            if let Effect::Build { work, .. } = e {
                return *work;
            }
        }
        panic!("no Build in {:?}", self.out);
    }
    /// The work of the `Start` in the last step's effects.
    fn started(&self, id: u64) -> u64 {
        for e in &self.out {
            if let Effect::Start { work, message, .. } = e
                && message.id == id
            {
                return *work;
            }
        }
        panic!("message {id} did not start: {:?}", self.out);
    }
    fn return_ok(&mut self, work: u64) -> &[Effect] {
        self.step(Event::Returned {
            work,
            result: RunResult::Ok(b"ok".to_vec()),
            sends: vec![],
            notes: vec![],
            timers: Default::default(),
        })
    }
    fn commit(&mut self, work: u64, seq: u64) -> u64 {
        self.step(Event::Committed {
            work,
            seq,
            log_frames: seq,
        });
        self.ticket()
    }
    fn ticket(&self) -> u64 {
        for e in &self.out {
            if let Effect::Hold { ticket, .. } = e {
                return *ticket;
            }
        }
        panic!("no Hold in {:?}", self.out);
    }
    fn view(&self, actor: &str) -> View {
        self.e.view(actor).expect("this actor has a slot")
    }
}

fn reply_ok(id: u64) -> Effect {
    Effect::Reply {
        message: id,
        outcome: Outcome::Ok(b"ok".to_vec()),
    }
}
fn unknown(id: u64) -> Effect {
    Effect::Reply {
        message: id,
        outcome: Outcome::Unknown("this node lost the actor".into()),
    }
}
fn refused(id: u64, reason: RefuseReason) -> Effect {
    Effect::Refuse {
        message: id,
        reason,
    }
}

// ---- Receive ----

#[test]
fn before_the_lease_a_message_is_refused() {
    let mut e = Execution::new(config());
    assert_eq!(
        e.step(NOW, Event::Receive(message(1, "a"))),
        [refused(1, RefuseReason::Fenced)]
    );
    assert!(e.view("a").is_none());
}

#[test]
fn a_full_mailbox_refuses() {
    let mut b = Bed::new(config());
    b.receive(1, "a");
    b.receive(2, "a");
    assert_eq!(b.receive(3, "a"), [refused(3, RefuseReason::MailboxFull)]);
    assert_eq!(b.view("a").mailbox, [1, 2]);
}

#[test]
fn a_message_during_closing_waits_and_starts_the_next_load() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    b.return_ok(w);
    let t = b.commit(w, 1);
    b.step(Event::Ended { work: w });
    b.step(Event::Release {
        activation: activation("a"),
        tickets: vec![t],
    });
    b.step_at(at(1_000 + 300_000), Event::Timer);
    assert_eq!(b.out, [Effect::Close(activation("a"))]);
    assert!(b.receive(2, "a").is_empty(), "it waits");
    assert_eq!(b.view("a").stage, Stage::Closing);
    assert_eq!(
        b.step(Event::FinalStored(activation("a"))),
        [Effect::Evict(activation("a"))]
    );
    assert_eq!(
        b.step(Event::Gone(activation("a"))),
        [Effect::DropInstance("a".into()), claim("a")]
    );
    assert_eq!(b.view("a").mailbox, [2]);
}

// ---- Load ----

#[test]
fn loads_wait_for_a_load_place_and_an_activation_hook_holds_none() {
    let mut b = Bed::new(config());
    assert_eq!(b.receive(1, "a"), [claim("a")]);
    assert!(b.receive(2, "b").is_empty(), "one load place");
    assert_eq!(b.e.loading_count(), 1);
    b.step(Event::ClaimWon(activation("a")));
    assert!(
        !b.out.contains(&claim("b")),
        "a restore holds its load place"
    );
    b.build_work(Event::Installed(activation("a")));
    assert!(
        b.out.contains(&claim("b")),
        "an activation hook holds no load place: {:?}",
        b.out
    );
    assert_eq!(b.e.loading_count(), 1);
}

#[test]
fn a_message_s_load_goes_before_wakes_queued_ahead_of_it() {
    let mut b = Bed::new(Config {
        loaded_limit: 4,
        ..config()
    });
    assert_eq!(b.step(Event::WakeLoad("w1".into())), [claim("w1")]);
    assert!(
        b.step(Event::WakeLoad("w2".into())).is_empty(),
        "one load place"
    );
    assert!(b.receive(1, "m").is_empty(), "one load place");
    b.step(Event::ClaimWon(activation("w1")));
    b.build_work(Event::Installed(activation("w1")));
    assert!(
        b.out.contains(&claim("m")) && !b.out.contains(&claim("w2")),
        "the message's load goes first: {:?}",
        b.out
    );
}

#[test]
fn a_message_for_a_queued_wake_moves_its_load_ahead_of_the_other_wakes() {
    let mut b = Bed::new(Config {
        loaded_limit: 4,
        ..config()
    });
    assert_eq!(b.step(Event::WakeLoad("w1".into())), [claim("w1")]);
    for actor in ["w2", "w3"] {
        assert!(
            b.step(Event::WakeLoad(actor.into())).is_empty(),
            "one load place"
        );
    }
    assert!(b.receive(1, "w3").is_empty(), "one load place");
    b.e.validate().unwrap();
    b.step(Event::ClaimWon(activation("w1")));
    b.build_work(Event::Installed(activation("w1")));
    assert!(
        b.out.contains(&claim("w3")) && !b.out.contains(&claim("w2")),
        "w3's message takes its load ahead of w2's wake: {:?}",
        b.out
    );
    b.e.validate().unwrap();
}

#[test]
fn wakes_leave_the_last_load_places_to_messages() {
    // Three places and one load place: loads with no message may take two.
    let mut b = Bed::new(Config {
        loaded_limit: 3,
        ..config()
    });
    for actor in ["w1", "w2"] {
        assert_eq!(b.step(Event::WakeLoad(actor.into())), [claim(actor)]);
        b.finish_load(actor);
    }
    assert!(
        !b.step(Event::WakeLoad("w3".into())).contains(&claim("w3")),
        "a third wake waits: {:?}",
        b.out
    );
    assert!(
        b.receive(1, "m").contains(&claim("m")),
        "a message's load takes the last place: {:?}",
        b.out
    );
    assert_eq!(b.e.loaded_count(), 3);
}

#[test]
fn queued_wakes_leave_room_for_a_message() {
    // Four places and one load place: one wake loads and three wait.
    let mut b = Bed::new(Config {
        loaded_limit: 4,
        ..config()
    });
    assert_eq!(b.step(Event::WakeLoad("w1".into())), [claim("w1")]);
    for actor in ["w2", "w3", "w4"] {
        assert!(b.step(Event::WakeLoad(actor.into())).is_empty());
    }
    assert!(b.e.has_room(), "a message's load goes before the wakes");
}

#[test]
fn a_wake_held_out_of_the_last_places_has_no_wait_for_room() {
    // Three places and one load place: loads with no message may take two, and two busy actors hold them.
    let mut b = Bed::new(Config {
        loaded_limit: 3,
        ..config()
    });
    b.load(1, "x");
    b.load(2, "y");
    assert!(b.step(Event::WakeLoad("w".into())).is_empty());
    assert!(!b.view("w").waiting_for_room, "the node is not full");
    assert_eq!(b.e.room_waiting, 0);
    let limit = config().room_wait_ms;
    let said = b.step_at(at(1_000 + limit), Event::Timer);
    assert!(
        !said.contains(&Effect::WakeRefused("w".into())),
        "a node that is not full refuses no wake: {said:?}"
    );
    assert!(b.receive(3, "m").contains(&claim("m")));
    b.e.validate().unwrap();
}

#[test]
fn a_wake_closes_no_idle_actor_when_that_frees_no_place_for_it() {
    // Four places and two load places: loads with no message may take two.
    let mut b = Bed::new(Config {
        loaded_limit: 4,
        loading_limit: 2,
        ..config()
    });
    for actor in ["w1", "w2"] {
        assert_eq!(b.step(Event::WakeLoad(actor.into())), [claim(actor)]);
        b.finish_load(actor);
    }
    b.load(1, "x");
    assert!(
        b.step(Event::WakeLoad("w3".into())).is_empty(),
        "closing one idle wake would still leave three loaded: {:?}",
        b.out
    );
}

#[test]
fn a_full_node_unloads_the_least_recently_used_idle_actor() {
    let mut b = Bed::new(config());
    for (id, actor, when) in [(1, "x", 10), (2, "y", 20)] {
        b.step_at(at(when), Event::Receive(message(id, actor)));
        b.finish_load(actor);
        // `finish_load` runs at a later time, so restart the handler's clock by hand.
        let w = b.started(id);
        b.e.actors.get_mut(actor).unwrap().last_started_ms = when;
        b.return_ok(w);
        let t = b.commit(w, 1);
        b.step(Event::Ended { work: w });
        b.step(Event::Release {
            activation: activation(actor),
            tickets: vec![t],
        });
    }
    assert_eq!(b.receive(3, "z"), [Effect::Close(activation("x"))]);
    b.step(Event::FinalStored(activation("x")));
    assert_eq!(
        b.step(Event::Gone(activation("x"))),
        [Effect::DropInstance("x".into()), claim("z")],
        "a wait for room can end in a load"
    );
}

#[test]
fn with_no_idle_actor_a_wait_for_room_ends_at_capacity() {
    let mut b = Bed::new(config());
    b.load(1, "x");
    b.load(2, "y");
    assert!(b.receive(3, "z").is_empty(), "nothing is idle");
    b.step_at(at(1_000 + 4_999), Event::Timer);
    assert!(b.out.iter().all(|e| !matches!(e, Effect::Refuse { .. })));
    assert_eq!(
        b.step_at(at(1_000 + 5_000), Event::Timer),
        [refused(3, RefuseReason::AtCapacity)]
    );
    assert!(b.e.view("z").is_none());
}

#[test]
fn a_full_node_refuses_a_message_with_no_flag_at_once_and_it_does_not_wait() {
    let mut b = Bed::new(config());
    b.load(1, "x");
    b.load(2, "y");
    let m = Message {
        may_wait_for_room: false,
        known_owner: None,
        ..message(3, "z")
    };
    assert_eq!(
        b.step(Event::Receive(m)),
        [refused(3, RefuseReason::AtCapacity)]
    );
    assert!(b.e.view("z").is_none());
    assert_eq!(b.e.room_waiting, 0);
}

#[test]
fn past_the_limit_on_waiters_a_new_actor_is_refused_at_once() {
    let mut b = Bed::new(config());
    b.load(1, "x");
    b.load(2, "y");
    assert!(b.receive(3, "p").is_empty());
    assert!(b.receive(4, "q").is_empty());
    assert_eq!(b.e.room_waiting, 2);
    assert_eq!(b.receive(5, "r"), [refused(5, RefuseReason::AtCapacity)]);
    assert!(b.e.view("r").is_none());
}

#[test]
fn every_actor_behind_a_full_node_stops_waiting_at_the_same_limit() {
    let limit = config().room_wait_ms;
    let mut b = Bed::new(config());
    b.load(1, "x");
    b.load(2, "y");
    assert!(b.receive(3, "p").is_empty());
    assert!(b.receive(4, "q").is_empty());
    let answers = b.step_at(at(1_000 + limit), Event::Timer);
    assert_eq!(
        answers,
        [
            refused(3, RefuseReason::AtCapacity),
            refused(4, RefuseReason::AtCapacity)
        ]
    );
    assert_eq!(b.e.room_waiting, 0);
}

#[test]
fn the_default_limit_on_waiters_refuses_the_next_actor() {
    let waiters = Config::default().room_waiters;
    assert_eq!(waiters, 1_024);
    let mut b = Bed::new(Config {
        loaded_limit: 1,
        ..Config::default()
    });
    b.load(1, "loaded");
    let mut message = 1;
    let mut accepted = 0;
    loop {
        message += 1;
        let answer = b.receive(message, &format!("waiter-{message}"));
        if !answer.is_empty() {
            assert_eq!(answer, [refused(message, RefuseReason::AtCapacity)]);
            break;
        }
        accepted += 1;
        assert!(
            accepted <= waiters,
            "more than {waiters} actors wait for room"
        );
    }
    assert_eq!(accepted, waiters);
}

#[test]
fn a_lost_claim_refuses_the_mailbox_as_moved() {
    let mut b = Bed::new(config());
    b.receive(1, "a");
    b.receive(2, "a");
    let moved = RefuseReason::Moved {
        node: 2,
        address: "n2".into(),
    };
    assert_eq!(
        b.step(Event::Route {
            actor: "a".into(),
            node: 2,
            address: "n2".into()
        }),
        [refused(1, moved.clone()), refused(2, moved)]
    );
    assert!(b.e.view("a").is_none());
}

// ---- Start ----

#[test]
fn one_handler_at_a_time_including_across_a_return() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    assert!(b.receive(2, "a").is_empty(), "a handler is running");
    assert_eq!(b.view("a").running, Some(1));
    assert_eq!(
        b.return_ok(w),
        [Effect::Commit {
            work: w,
            actor: "a".into(),
            current: None
        }]
    );
    assert_eq!(b.view("a").running, Some(1), "its commit is still out");
    b.commit(w, 1);
    assert_eq!(
        b.view("a").running,
        Some(2),
        "the next starts after the commit"
    );
    b.started(2);
}

// ---- Deadline ----

#[test]
fn a_deadline_cancels_a_running_handler_and_only_once() {
    let mut b = Bed::new(config());
    b.step(Event::Receive(Message {
        limit_ms: Some(50),
        may_wait_for_room: true,
        known_owner: None,
        ..message(1, "a")
    }));
    b.finish_load("a");
    let w = b.started(1);
    assert!(b.step_at(at(1_049), Event::Timer).is_empty());
    assert_eq!(
        b.step_at(at(1_050), Event::Timer),
        [Effect::Cancel { work: w }]
    );
    assert!(b.step_at(at(1_051), Event::Timer).is_empty());
    assert!(b.view("a").cancelled);
}

#[test]
fn a_deadline_after_the_return_does_nothing() {
    let mut b = Bed::new(config());
    b.step(Event::Receive(Message {
        limit_ms: Some(50),
        may_wait_for_room: true,
        known_owner: None,
        ..message(1, "a")
    }));
    b.finish_load("a");
    let w = b.started(1);
    b.return_ok(w);
    assert!(b.step_at(at(2_000), Event::Timer).is_empty());
    assert!(!b.view("a").cancelled);
}

// ---- Return ----

#[test]
fn ok_past_the_limit_rolls_back() {
    let mut b = Bed::new(config());
    b.step(Event::Receive(Message {
        limit_ms: Some(50),
        may_wait_for_room: true,
        known_owner: None,
        ..message(1, "a")
    }));
    b.finish_load("a");
    let w = b.started(1);
    b.step_at(at(1_050), Event::Timer);
    assert_eq!(
        b.return_ok(w),
        [Effect::Rollback {
            work: w,
            actor: "a".into()
        }]
    );
}

#[test]
fn a_failed_handler_never_commits() {
    for result in [
        RunResult::Err("e".into()),
        RunResult::Panicked("p".into()),
        RunResult::Cancelled,
    ] {
        let mut b = Bed::new(config());
        b.load(1, "a");
        let w = b.started(1);
        assert_eq!(
            b.step(Event::Returned {
                work: w,
                result,
                sends: vec![],
                notes: vec![],
                timers: Default::default(),
            }),
            [Effect::Rollback {
                work: w,
                actor: "a".into()
            }]
        );
    }
}

// ---- Commit ----

#[test]
fn a_commit_makes_a_ticket_with_its_sends_and_holds_it() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    // A limit and a kept value reach the ticket unchanged.
    let send = Outgoing {
        to: "b".into(),
        id: 9,
        body: vec![],
        limit_ms: Some(500),
        kept: Some(b"label".to_vec()),
    };
    b.step(Event::Returned {
        work: w,
        result: RunResult::Ok(b"ok".to_vec()),
        sends: vec![send.clone()],
        notes: vec![],
        timers: Default::default(),
    });
    let t = b.commit(w, 7);
    assert_eq!(
        b.out,
        [Effect::Hold {
            activation: activation("a"),
            ticket: t,
            message: Some(1),
            seq: 7,
            retire: vec![]
        }]
    );
    assert_eq!(
        b.step(Event::Release {
            activation: activation("a"),
            tickets: vec![t]
        }),
        [
            Effect::Deliver {
                from: "a".into(),
                message: send
            },
            reply_ok(1)
        ],
        "the sends leave first, then the reply"
    );
}

#[test]
fn a_failed_commit_is_a_failed_handler() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    b.return_ok(w);
    assert_eq!(
        b.step(Event::CommitFailed {
            work: w,
            error: "full".into()
        }),
        [Effect::Rollback {
            work: w,
            actor: "a".into()
        }]
    );
    b.step(Event::RolledBack {
        work: w,
        seq: 3,
        at_its_cap: false,
    });
    assert_eq!(b.view("a").stage, Stage::Rebuilding);
    let t = b.ticket();
    assert_eq!(
        b.step(Event::Release {
            activation: activation("a"),
            tickets: vec![t]
        }),
        [Effect::Reply {
            message: 1,
            outcome: Outcome::HandlerError("full".into())
        }]
    );
}

// ---- Failure ----

#[test]
fn a_failure_holds_its_error_and_rebuilds_before_the_next_message() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    b.receive(2, "a");
    b.step(Event::Returned {
        work: w,
        result: RunResult::Err("no".into()),
        sends: vec![Outgoing {
            to: "b".into(),
            id: 9,
            body: vec![],
            limit_ms: None,
            kept: None,
        }],
        notes: vec![],
        timers: Default::default(),
    });
    b.step(Event::RolledBack {
        work: w,
        seq: 4,
        at_its_cap: false,
    });
    let t = b.ticket();
    assert!(b.out.contains(&Effect::Hold {
        activation: activation("a"),
        ticket: t,
        message: Some(1),
        seq: 4,
        retire: vec![]
    }));
    let build = b
        .out
        .iter()
        .find_map(|e| match e {
            Effect::Build { work, .. } => Some(*work),
            _ => None,
        })
        .expect("a rebuild");
    assert_eq!(b.view("a").running, None, "no handler before the rebuild");
    b.step(Event::Built {
        work: build,
        activation: activation("a"),
        change: Default::default(),
    });
    assert_eq!(b.view("a").running, Some(2));
    assert_eq!(
        b.step(Event::Release {
            activation: activation("a"),
            tickets: vec![t]
        }),
        [Effect::Reply {
            message: 1,
            outcome: Outcome::HandlerError("no".into())
        }],
        "its sends were dropped"
    );
}

// ---- Failed hook ----

#[test]
fn a_failed_first_hook_refuses_the_mailbox_and_closes() {
    let mut b = Bed::new(config());
    b.receive(1, "a");
    b.receive(2, "a");
    b.step(Event::ClaimWon(activation("a")));
    let work = b.build_work(Event::Installed(activation("a")));
    assert_eq!(
        b.step(Event::BuildFailed {
            work,
            activation: activation("a"),
            error: "no".into()
        }),
        [
            refused(1, RefuseReason::LoadFailed),
            refused(2, RefuseReason::LoadFailed),
            Effect::Close(activation("a"))
        ]
    );
    assert!(
        b.receive(3, "a").is_empty(),
        "a later message waits for the next load"
    );
}

#[test]
fn a_failed_rebuild_waits_for_tickets_before_closing() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    b.step(Event::Returned {
        work: w,
        result: RunResult::Err("no".into()),
        sends: vec![],
        notes: vec![],
        timers: Default::default(),
    });
    let build = b.build_work(Event::RolledBack {
        work: w,
        seq: 1,
        at_its_cap: false,
    });
    let t = b.ticket();
    assert_eq!(
        b.step(Event::BuildFailed {
            work: build,
            activation: activation("a"),
            error: "no".into()
        }),
        [],
        "the error is still held"
    );
    assert_eq!(
        b.step(Event::Release {
            activation: activation("a"),
            tickets: vec![t]
        }),
        [
            Effect::Reply {
                message: 1,
                outcome: Outcome::HandlerError("no".into())
            },
            Effect::Close(activation("a"))
        ]
    );
}

#[test]
fn a_hook_past_its_limit_stays_as_leftover_work() {
    let mut b = Bed::new(config());
    b.receive(1, "a");
    b.receive(2, "b");
    b.step(Event::ClaimWon(activation("a")));
    let work = b.build_work(Event::Installed(activation("a")));
    assert!(b.out.contains(&claim("b")), "a hook holds no load place");
    assert_eq!(
        b.step_at(at(1_000 + 30_000), Event::Timer),
        [
            Effect::Cancel { work },
            refused(1, RefuseReason::LoadFailed),
            Effect::Close(activation("a")),
        ]
    );
    assert_eq!(b.view("a").in_flight, 1);
    // A hook that finishes after all has no place to put its instance.
    assert_eq!(
        b.step(Event::Built {
            work,
            activation: activation("a"),
            change: Default::default(),
        }),
        [Effect::DropInstance("a".into())]
    );
    assert_eq!(b.view("a").in_flight, 0);
}

#[test]
fn a_refused_close_of_a_failed_hook_retries_without_going_back_to_ready() {
    let mut b = Bed::new(config());
    b.receive(1, "a");
    b.step(Event::ClaimWon(activation("a")));
    let work = b.build_work(Event::Installed(activation("a")));
    b.step(Event::BuildFailed {
        work,
        activation: activation("a"),
        error: "no".into(),
    });
    assert!(b.step(Event::CloseRefused(activation("a"))).is_empty());
    assert_eq!(b.view("a").stage, Stage::Closing);
    assert_eq!(
        b.step_at(at(2_000), Event::Timer),
        [Effect::Close(activation("a"))]
    );
}

// ---- Release ----

#[test]
fn a_release_lets_tickets_out_in_the_order_given() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    b.receive(2, "a");
    b.return_ok(w);
    let t1 = b.commit(w, 1);
    let w2 = b.started(2);
    b.return_ok(w2);
    let t2 = b.commit(w2, 2);
    assert_eq!(
        b.step(Event::Release {
            activation: activation("a"),
            tickets: vec![t1, t2]
        }),
        [reply_ok(1), reply_ok(2)]
    );
    assert!(b.view("a").tickets.is_empty());
}

#[test]
fn a_release_for_an_old_activation_does_nothing() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    b.return_ok(w);
    let t = b.commit(w, 1);
    let old = Activation {
        epoch: 0,
        ..activation("a")
    };
    assert!(
        b.step(Event::Release {
            activation: old,
            tickets: vec![t]
        })
        .is_empty()
    );
    assert_eq!(b.view("a").tickets, [1]);
}

// ---- Fence ----

#[test]
fn a_fence_fails_held_and_running_and_refuses_waiting() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w1 = b.started(1);
    b.receive(2, "a");
    b.return_ok(w1);
    b.commit(w1, 1);
    let w2 = b.started(2);
    b.receive(3, "a");
    assert_eq!(
        b.step(Event::Unload {
            actor: "a".into(),
            reason: "check".into()
        }),
        [
            unknown(1),
            unknown(2),
            Effect::Cancel { work: w2 },
            refused(3, RefuseReason::Fenced),
            Effect::DropInstance("a".into()),
        ]
    );
    let v = b.view("a");
    assert_eq!(v.stage, Stage::Waiting);
    assert_eq!(v.activation, None);
    assert!(v.in_flight > 0, "the leftover work stays");
}

#[test]
fn a_reload_waits_for_leftover_work() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    b.step(Event::Unload {
        actor: "a".into(),
        reason: "check".into(),
    });
    assert!(b.receive(2, "a").is_empty(), "the old handler still runs");
    assert_eq!(b.step(Event::Ended { work: w }), [claim("a")]);
}

#[test]
fn leftover_work_makes_a_reload_wait_for_room_and_then_refuse() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    b.step(Event::Unload {
        actor: "a".into(),
        reason: "check".into(),
    });
    b.step_at(at(2_000), Event::Receive(message(2, "a")));
    assert_eq!(
        b.step_at(at(7_000), Event::Timer),
        [refused(2, RefuseReason::AtCapacity)]
    );
    assert_eq!(b.view("a").in_flight, 1);
}

#[test]
fn stopped_fences_every_actor_and_refuses_new_messages() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    b.step(Event::Stopped("lease expired".into()));
    assert!(b.out.contains(&unknown(1)));
    assert_eq!(b.receive(2, "b"), [refused(2, RefuseReason::Fenced)]);
}

// ---- Stale result ----

#[test]
fn a_commit_that_lands_after_a_fence_makes_no_second_reply() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    b.return_ok(w);
    b.step(Event::Unload {
        actor: "a".into(),
        reason: "check".into(),
    });
    assert!(b.out.contains(&unknown(1)));
    assert!(
        !b.out.iter().any(|e| matches!(e, Effect::Cancel { .. })),
        "it had returned"
    );
    b.step(Event::Ended { work: w });
    assert_eq!(b.view("a").in_flight, 1, "the commit is still out");
    assert_eq!(
        b.step(Event::Committed {
            work: w,
            seq: 1,
            log_frames: 1
        }),
        [Effect::DropInstance("a".into())]
    );
    assert!(b.e.view("a").is_none(), "nothing left, so no slot");
}

#[test]
fn a_commit_that_fails_after_a_fence_ends_its_work() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    b.return_ok(w);
    b.step(Event::Unload {
        actor: "a".into(),
        reason: "check".into(),
    });
    b.step(Event::Ended { work: w });
    assert!(
        b.step(Event::CommitFailed {
            work: w,
            error: "gone".into()
        })
        .is_empty()
    );
    assert!(b.e.view("a").is_none());
}

#[test]
fn a_late_return_after_a_fence_commits_nothing() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    b.step(Event::Unload {
        actor: "a".into(),
        reason: "check".into(),
    });
    assert_eq!(b.return_ok(w), [Effect::DropInstance("a".into())]);
}

// ---- Idle ----

#[test]
fn an_idle_actor_closes_after_five_minutes_and_not_before() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    b.return_ok(w);
    let t = b.commit(w, 1);
    b.step(Event::Ended { work: w });
    assert!(
        b.step_at(at(1_000 + 400_000), Event::Timer).is_empty(),
        "a held ticket keeps it loaded"
    );
    b.step_at(
        at(2_000),
        Event::Release {
            activation: activation("a"),
            tickets: vec![t],
        },
    );
    assert!(b.step_at(at(2_000 + 299_999), Event::Timer).is_empty());
    assert_eq!(
        b.step_at(at(2_000 + 300_000), Event::Timer),
        [Effect::Close(activation("a"))]
    );
}

fn idle_bed() -> Bed {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    b.return_ok(w);
    let t = b.commit(w, 1);
    b.step(Event::Ended { work: w });
    b.step(Event::Release {
        activation: activation("a"),
        tickets: vec![t],
    });
    b
}

#[test]
fn a_refused_close_keeps_the_actor_ready_and_retries_after_a_second() {
    let mut b = idle_bed();
    let t = at(1_000 + 300_000);
    b.step_at(t, Event::Timer);
    b.step_at(t, Event::CloseRefused(activation("a")));
    assert_eq!(b.view("a").stage, Stage::Ready);
    assert!(b.step_at(at(t.mono_ms + 999), Event::Timer).is_empty());
    assert_eq!(
        b.step_at(at(t.mono_ms + 1_000), Event::Timer),
        [Effect::Close(activation("a"))]
    );
}

#[test]
fn a_refused_close_asks_for_no_timer_until_its_retry() {
    let mut b = idle_bed();
    let t = at(1_000 + 300_000);
    b.step_at(t, Event::Timer);
    b.step_at(t, Event::CloseRefused(activation("a")));
    assert_eq!(b.e.next_wakeup_ms(t), Some(1_000));
}

#[test]
fn a_deadline_after_the_return_asks_for_no_timer() {
    let mut b = Bed::new(config());
    assert_eq!(
        b.step(Event::Receive(Message {
            limit_ms: Some(100),
            may_wait_for_room: true,
            known_owner: None,
            ..message(1, "a")
        })),
        [claim("a")]
    );
    b.finish_load("a");
    let w = b.started(1);
    assert_eq!(b.e.next_wakeup_ms(at(NOW.mono_ms + 40)), Some(60));
    b.return_ok(w);
    assert_eq!(b.e.next_wakeup_ms(at(NOW.mono_ms + 400)), None);
}

#[test]
fn a_report_for_finished_work_leaves_the_next_handler_alone() {
    // A reload waits for leftover work, so no schedule delivers this. The check on the work's
    // number is what stands behind that wait.
    let mut b = Bed::new(config());
    b.load(1, "a");
    let first = b.started(1);
    b.receive(2, "a");
    b.return_ok(first);
    b.commit(first, 1);
    let second = b.started(2);
    b.step(Event::Committed {
        work: first,
        seq: 1,
        log_frames: 1,
    });
    assert!(!b.out.iter().any(|e| matches!(e, Effect::Hold { .. })));
    assert_eq!(b.view("a").running, Some(2), "{second}");
}

#[test]
fn a_refused_close_with_mail_starts_the_next_handler() {
    let mut b = idle_bed();
    let t = at(1_000 + 300_000);
    b.step_at(t, Event::Timer);
    b.step_at(t, Event::Receive(message(2, "a")));
    b.step_at(t, Event::CloseRefused(activation("a")));
    b.started(2);
}

#[test]
fn after_the_final_snapshot_an_actor_is_evicted_and_gone() {
    let mut b = idle_bed();
    b.step_at(at(1_000 + 300_000), Event::Timer);
    assert_eq!(
        b.step(Event::FinalStored(activation("a"))),
        [Effect::Evict(activation("a"))]
    );
    b.step(Event::Gone(activation("a")));
    assert!(b.e.view("a").is_none());
    assert_eq!(b.e.loaded_count(), 0);
}

// ---- Shutdown ----

#[test]
fn shutdown_refuses_waiting_lets_running_finish_and_hands_off() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    b.receive(2, "a");
    assert_eq!(
        b.step(Event::Shutdown),
        [refused(2, RefuseReason::ShuttingDown)]
    );
    assert_eq!(b.receive(3, "b"), [refused(3, RefuseReason::ShuttingDown)]);
    b.return_ok(w);
    let t = b.commit(w, 1);
    b.step(Event::Ended { work: w });
    assert_eq!(
        b.step(Event::Release {
            activation: activation("a"),
            tickets: vec![t]
        }),
        [reply_ok(1), Effect::Close(activation("a"))]
    );
    assert_eq!(
        b.step(Event::FinalStored(activation("a"))),
        [Effect::Handoff(activation("a"))]
    );
}

// ---- The log limit ----

#[test]
fn past_the_log_limit_handlers_wait_until_the_log_can_reset() {
    let mut b = Bed::new(Config {
        log_limit_frames: 10,
        ..config()
    });
    b.load(1, "a");
    let w = b.started(1);
    b.receive(2, "a");
    b.return_ok(w);
    b.step(Event::Committed {
        work: w,
        seq: 1,
        log_frames: 10,
    });
    assert_eq!(b.view("a").running, None, "the log is full");
    assert_eq!(b.e.wants_log_reset("a"), Some(&activation("a")));
    b.step(Event::LogResettable(activation("a")));
    let w2 = b.started(2);
    assert_eq!(b.e.wants_log_reset("a"), None);
    b.return_ok(w2);
    b.step(Event::Committed {
        work: w2,
        seq: 2,
        log_frames: 2,
    });
    let v = b.view("a");
    assert_eq!((v.log_frames, v.log_resettable), (2, false));
}

#[test]
fn a_waiting_message_keeps_the_actor_loaded_past_the_idle_time() {
    let mut b = Bed::new(Config {
        log_limit_frames: 10,
        ..config()
    });
    b.load(1, "a");
    let w = b.started(1);
    b.receive(2, "a");
    b.return_ok(w);
    b.step(Event::Committed {
        work: w,
        seq: 1,
        log_frames: 10,
    });
    let t = b.ticket();
    b.step(Event::Ended { work: w });
    b.step(Event::Release {
        activation: activation("a"),
        tickets: vec![t],
    });
    assert_eq!(b.view("a").running, None, "the log is full");
    let late = at(1_000 + 400_000);
    assert!(
        !b.step_at(late, Event::Timer)
            .contains(&Effect::Close(activation("a"))),
        "message 2 still waits"
    );
    b.step_at(late, Event::LogResettable(activation("a")));
    b.started(2);
}

#[test]
fn a_commit_that_writes_nothing_leaves_a_reset_pending() {
    let mut b = Bed::new(Config {
        log_limit_frames: 10,
        ..config()
    });
    b.load(1, "a");
    let w = b.started(1);
    b.receive(2, "a");
    b.return_ok(w);
    b.step(Event::Committed {
        work: w,
        seq: 1,
        log_frames: 10,
    });
    b.receive(3, "a");
    b.step(Event::LogResettable(activation("a")));
    let w2 = b.started(2);
    b.return_ok(w2);
    b.step(Event::Committed {
        work: w2,
        seq: 1,
        log_frames: 10,
    });
    b.started(3);
}

// ---- Effects the engine needs ----

#[test]
fn work_the_engine_tracks_holds_a_reload_back() {
    let mut b = idle_bed();
    let work = b.e.track("a");
    b.step(Event::Unload {
        actor: "a".into(),
        reason: "failed".into(),
    });
    assert!(b.receive(2, "a").is_empty());
    assert_eq!(b.step(Event::Ended { work }), [claim("a")]);
}

#[test]
fn next_wakeup_names_the_soonest_timer() {
    let mut b = Bed::new(config());
    b.step(Event::Receive(Message {
        limit_ms: Some(50),
        may_wait_for_room: true,
        known_owner: None,
        ..message(1, "a")
    }));
    b.finish_load("a");
    assert_eq!(b.e.next_wakeup_ms(at(1_010)), Some(40));
    let w = b.started(1);
    b.return_ok(w);
    let t = b.commit(w, 1);
    b.step(Event::Ended { work: w });
    b.step(Event::Release {
        activation: activation("a"),
        tickets: vec![t],
    });
    assert_eq!(b.e.next_wakeup_ms(at(1_000)), Some(300_000));
}

// ---- Timers ----

fn change(earliest_ms: Option<u64>, current: Option<&str>) -> TimerChange {
    TimerChange {
        earliest_ms,
        current: current.map(String::from),
    }
}
fn report(earliest_ms: Option<u64>, current: Option<&str>) -> TimerReport {
    TimerReport {
        change: Some(change(earliest_ms, current)),
        firing: None,
    }
}
fn firing(name: &str) -> Firing {
    Firing {
        name: name.into(),
        generation: 1,
    }
}
impl Bed {
    fn due(&mut self, actor: &str) -> &[Effect] {
        self.step(Event::TimerDue(activation(actor)))
    }
    fn started_timer(&self) -> u64 {
        self.out
            .iter()
            .find_map(|e| match e {
                Effect::StartTimer { work, .. } => Some(*work),
                _ => None,
            })
            .expect("a timer run started")
    }
    fn started_library(&self) -> (u64, LibraryRun) {
        self.out
            .iter()
            .find_map(|e| match e {
                Effect::StartLibrary { work, run, .. } => Some((*work, run.clone())),
                _ => None,
            })
            .expect("a library run started")
    }
    /// A run returns with no write, and its plan leaves the entry as it is.
    fn finish_plain(&mut self, work: u64) {
        self.step(Event::Returned {
            work,
            result: RunResult::Ok(vec![]),
            sends: vec![],
            notes: vec![],
            timers: report(None, None),
        });
        self.step(Event::Planned {
            work,
            current: None,
            retire: vec![],
            wait: false,
        });
        self.step(Event::Committed {
            work,
            seq: 1,
            log_frames: 0,
        });
    }
}

#[test]
fn a_due_timer_starts_a_timer_run_and_takes_no_mailbox_place() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    b.finish_plain(w);
    b.due("a");
    b.started_timer();
    assert!(b.view("a").mailbox.is_empty());
    assert!(b.view("a").running_timer);
}

#[test]
fn a_due_timer_on_a_running_actor_waits_for_the_slot() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    assert!(b.due("a").is_empty(), "a handler is running");
    assert!(b.view("a").timer_due);
    b.finish_plain(w);
    b.started_timer();
}

#[test]
fn a_message_and_a_due_timer_take_turns() {
    let mut b = Bed::new(Config {
        mailbox_limit: 10,
        ..config()
    });
    b.load(1, "a");
    let w = b.started(1);
    // The message just ran, so with both waiting the timer goes next.
    b.receive(2, "a");
    b.receive(3, "a");
    b.due("a");
    b.finish_plain(w);
    let w = b.started_timer();
    // The timer just ran, so the message goes next.
    b.due("a");
    b.finish_plain(w);
    let w = b.started(2);
    b.due("a");
    b.finish_plain(w);
    let w = b.started_timer();
    b.finish_plain(w);
    b.started(3);
}

#[test]
fn a_reconcile_goes_ahead_of_both_and_takes_no_turn() {
    let mut b = Bed::new(Config {
        mailbox_limit: 10,
        ..config()
    });
    b.load(1, "a");
    let w = b.started(1);
    b.receive(2, "a");
    b.due("a");
    b.step(Event::ReconcileWanted(activation("a")));
    b.finish_plain(w);
    let (w, run) = b.started_library();
    assert_eq!(run, LibraryRun::Reconcile);
    // A message ran last, and the reconcile changed nothing about that, so the timer is next.
    b.finish_plain(w);
    b.started_timer();
}

#[test]
fn a_cleanup_goes_ahead_of_both_and_repeats_collapse() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    let wanted = Event::CleanupWanted {
        activation: activation("a"),
        entry: "k".into(),
    };
    b.step(wanted.clone());
    b.step(wanted);
    b.finish_plain(w);
    let (w, run) = b.started_library();
    assert_eq!(run, LibraryRun::Cleanup { entry: "k".into() });
    b.step(Event::Returned {
        work: w,
        result: RunResult::Ok(vec![]),
        sends: vec![],
        notes: vec![],
        timers: report(None, None),
    });
    assert_eq!(
        b.out,
        [Effect::Commit {
            work: w,
            actor: "a".into(),
            current: None
        }],
        "a cleanup writes nothing and asks no plan"
    );
    b.step(Event::Committed {
        work: w,
        seq: 1,
        log_frames: 0,
    });
    // A read-only ticket retires the name, and no second cleanup follows.
    let hold = b
        .out
        .iter()
        .find(|e| matches!(e, Effect::Hold { .. }))
        .cloned()
        .expect("a read-only ticket");
    let Effect::Hold {
        message,
        retire,
        ticket,
        ..
    } = hold
    else {
        unreachable!()
    };
    assert_eq!(message, None);
    assert_eq!(retire, ["k".to_string()]);
    assert_eq!(
        b.step(Event::Release {
            activation: activation("a"),
            tickets: vec![ticket]
        }),
        [Effect::Retire(vec!["k".into()])],
        "the delete follows the passed check"
    );
}

#[test]
fn a_failed_firing_rebuilds_and_its_retry_goes_ahead_of_everything() {
    let mut b = Bed::new(Config {
        mailbox_limit: 10,
        ..config()
    });
    b.load(1, "a");
    let w = b.started(1);
    b.finish_plain(w);
    b.due("a");
    let w = b.started_timer();
    b.receive(2, "a");
    b.step(Event::Returned {
        work: w,
        result: RunResult::Err("no".into()),
        sends: vec![],
        notes: vec![],
        timers: TimerReport {
            change: None,
            firing: Some(firing("t")),
        },
    });
    assert_eq!(
        b.out,
        [Effect::Rollback {
            work: w,
            actor: "a".into()
        }]
    );
    let build = b.build_work(Event::RolledBack {
        work: w,
        seq: 0,
        at_its_cap: false,
    });
    assert_eq!(b.view("a").stage, Stage::Rebuilding);
    assert!(b.view("a").retry_pending);
    b.step(Event::Built {
        work: build,
        activation: activation("a"),
        change: Default::default(),
    });
    let (w, run) = b.started_library();
    assert_eq!(run, LibraryRun::Retry(firing("t")), "ahead of the message");
    b.finish_plain(w);
    let hold = b
        .out
        .iter()
        .any(|e| matches!(e, Effect::Hold { message: None, .. }));
    assert!(hold, "a retry's commit has a ticket and no caller");
    b.started(2);
}

#[test]
fn a_timer_run_with_nothing_due_leaves_no_ticket() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    b.finish_plain(w);
    b.due("a");
    let w = b.started_timer();
    b.step(Event::Returned {
        work: w,
        result: RunResult::NothingDue,
        sends: vec![],
        notes: vec![],
        timers: report(Some(5), None),
    });
    b.step(Event::Committed {
        work: w,
        seq: 1,
        log_frames: 0,
    });
    assert!(!b.out.iter().any(|e| matches!(e, Effect::Hold { .. })));
    assert!(b.out.contains(&Effect::Observed {
        activation: activation("a"),
        change: change(Some(5), None),
        moving: false,
    }));
}

#[test]
fn a_run_that_needs_an_entry_holds_its_commit_until_the_bucket_answers() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    b.step(Event::Returned {
        work: w,
        result: RunResult::Ok(vec![]),
        sends: vec![],
        notes: vec![],
        timers: report(Some(5), None),
    });
    assert_eq!(
        b.out,
        [Effect::PlanEntry {
            work: w,
            activation: activation("a"),
            change: change(Some(5), None),
            moving: false,
        }],
        "no commit before the plan"
    );
    let planned = Event::Planned {
        work: w,
        current: Some(Some("k".into())),
        retire: vec!["old".into()],
        wait: true,
    };
    assert!(b.step(planned).is_empty(), "no commit before the entry");
    assert!(b.view("a").holding_entry);
    assert_eq!(
        b.step(Event::EntryStored { work: w }),
        [Effect::Commit {
            work: w,
            actor: "a".into(),
            current: Some(Some("k".into())),
        }]
    );
    b.step(Event::Committed {
        work: w,
        seq: 2,
        log_frames: 0,
    });
    assert!(b.out.contains(&Effect::TimersCommitted {
        activation: activation("a"),
        change: change(Some(5), Some("k")),
    }));
    assert!(b.out.contains(&Effect::Hold {
        activation: activation("a"),
        ticket: 1,
        message: Some(1),
        seq: 2,
        retire: vec!["old".into()],
    }));
}

#[test]
fn an_entry_that_fails_takes_the_handler_error_path() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    b.step(Event::Returned {
        work: w,
        result: RunResult::Ok(vec![]),
        sends: vec![],
        notes: vec![],
        timers: report(Some(5), None),
    });
    b.step(Event::Planned {
        work: w,
        current: Some(Some("k".into())),
        retire: vec![],
        wait: true,
    });
    assert_eq!(
        b.step(Event::EntryFailed { work: w }),
        [Effect::Rollback {
            work: w,
            actor: "a".into()
        }]
    );
    b.step(Event::RolledBack {
        work: w,
        seq: 0,
        at_its_cap: false,
    });
    assert!(b.out.iter().any(|e| matches!(
        e,
        Effect::Hold {
            message: Some(1),
            ..
        }
    )));
}

#[test]
fn a_limit_ends_the_wait_for_an_entry() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    b.step(Event::Receive(Message {
        id: 2,
        actor: "a".into(),
        body: vec![],
        limit_ms: Some(10),
        may_wait_for_room: true,
        known_owner: None,
    }));
    b.step(Event::Returned {
        work: w,
        result: RunResult::Ok(vec![]),
        sends: vec![],
        notes: vec![],
        timers: TimerReport::default(),
    });
    let w = {
        b.step(Event::Committed {
            work: w,
            seq: 1,
            log_frames: 0,
        });
        b.started(2)
    };
    b.step(Event::Returned {
        work: w,
        result: RunResult::Ok(vec![]),
        sends: vec![],
        notes: vec![],
        timers: report(Some(5), None),
    });
    b.step(Event::Planned {
        work: w,
        current: Some(Some("k".into())),
        retire: vec![],
        wait: true,
    });
    assert!(b.e.next_wakeup_ms(NOW).is_some());
    assert_eq!(
        b.step_at(at(NOW.mono_ms + 10), Event::Timer),
        [Effect::Rollback {
            work: w,
            actor: "a".into()
        }]
    );
}

#[test]
fn a_fence_rolls_back_a_run_holding_its_entry_and_a_reload_waits_for_that() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let w = b.started(1);
    b.step(Event::Returned {
        work: w,
        result: RunResult::Ok(vec![]),
        sends: vec![],
        notes: vec![],
        timers: report(Some(5), None),
    });
    b.step(Event::Planned {
        work: w,
        current: Some(Some("k".into())),
        retire: vec![],
        wait: true,
    });
    let fence = Event::Unload {
        actor: "a".into(),
        reason: "lost".into(),
    };
    let effects = b.e.step(NOW, fence);
    assert!(effects.contains(&Effect::Rollback {
        work: w,
        actor: "a".into()
    }));
    assert!(effects.contains(&Effect::Abandoned {
        activation: activation("a"),
        work: w
    }));
    assert!(effects.contains(&Effect::Unloaded(activation("a"))));
    assert!(
        b.receive(2, "a").is_empty(),
        "the transaction is still open"
    );
}

#[test]
fn an_actor_with_timer_work_waiting_is_not_idle() {
    let mut b = Bed::new(Config {
        idle_ms: 10,
        ..config()
    });
    b.load(1, "a");
    let w = b.started(1);
    b.due("a");
    b.finish_plain(w);
    let w = b.started_timer();
    assert!(
        b.step_at(at(NOW.mono_ms + 1_000), Event::Timer).is_empty(),
        "a run is out"
    );
    b.finish_plain(w);
    b.step(Event::Release {
        activation: activation("a"),
        tickets: vec![1, 2],
    });
    assert!(matches!(
        b.step_at(at(NOW.mono_ms + 2_000), Event::Timer),
        [Effect::Close(_)]
    ));
}

#[test]
fn a_wake_loads_an_actor_with_no_message_and_takes_no_mailbox_place() {
    let mut b = Bed::new(config());
    assert_eq!(b.step(Event::WakeLoad("a".into())), [claim("a")]);
    assert!(b.view("a").mailbox.is_empty());
    assert!(b.view("a").woken);
    b.finish_load("a");
    assert_eq!(b.view("a").stage, Stage::Ready);
    assert!(!b.view("a").woken);
}

#[test]
fn a_refused_wake_is_dropped() {
    let mut b = Bed::new(Config {
        loaded_limit: 0,
        room_waiters: 0,
        ..config()
    });
    assert_eq!(
        b.step(Event::WakeLoad("a".into())),
        [Effect::WakeRefused("a".into())]
    );
    assert!(b.e.view("a").is_none());
}

#[test]
fn a_wake_routed_elsewhere_is_refused_and_the_actor_is_forgotten() {
    let mut b = Bed::new(config());
    b.step(Event::WakeLoad("a".into()));
    assert_eq!(
        b.step(Event::Route {
            actor: "a".into(),
            node: 2,
            address: "b".into()
        }),
        [
            Effect::WakeMoved {
                actor: "a".into(),
                node: 2,
                address: "b".into()
            },
            Effect::WakeRefused("a".into())
        ]
    );
    assert!(b.e.view("a").is_none());
}

// ---- The size cap ----

impl Bed {
    /// A step at `ms` that leaves the core consistent.
    fn then(&mut self, ms: u64, event: Event) -> Vec<Effect> {
        self.step_at(at(ms), event);
        self.e.validate().unwrap();
        self.out.clone()
    }
    fn goes_through(&mut self, ms: u64, id: u64) -> u64 {
        self.then(ms, Event::Receive(message(id, "a")));
        self.started(id)
    }
    fn refused_at_its_cap(&mut self, ms: u64, id: u64) {
        assert_eq!(
            self.then(ms, Event::Receive(message(id, "a"))),
            [refused(id, RefuseReason::AtItsCap)],
            "message {id} at {ms} ms"
        );
    }
    fn returns(&mut self, ms: u64, work: u64, result: RunResult, firing: Option<Firing>) {
        self.then(
            ms,
            Event::Returned {
                work,
                result,
                sends: vec![],
                notes: vec![],
                timers: TimerReport {
                    change: None,
                    firing,
                },
            },
        );
    }
    fn release(&mut self, ms: u64, said: &[Effect]) {
        for e in said {
            if let Effect::Hold {
                activation, ticket, ..
            } = e
            {
                let event = Event::Release {
                    activation: activation.clone(),
                    tickets: vec![*ticket],
                };
                self.then(ms, event);
            }
        }
    }
    /// Its rollback ends, its error leaves and its one rebuild ends. Returns the wait an observer was told of.
    fn rolls_back(&mut self, ms: u64, work: u64, seq: u64, at_its_cap: bool) -> Option<u64> {
        let event = Event::RolledBack {
            work,
            seq,
            at_its_cap,
        };
        let said = self.then(ms, event);
        self.then(ms, Event::Ended { work });
        self.release(ms, &said);
        let mut wait = None;
        for e in said {
            match e {
                Effect::AtItsCap { wait_ms, .. } => wait = Some(wait_ms),
                Effect::Build { work, activation } => {
                    let change = Default::default();
                    self.then(
                        ms,
                        Event::Built {
                            work,
                            activation,
                            change,
                        },
                    );
                }
                _ => {}
            }
        }
        wait
    }
    fn fails_at_its_cap(&mut self, ms: u64, work: u64, seq: u64) -> u64 {
        self.returns(ms, work, RunResult::Err("full".into()), None);
        self.rolls_back(ms, work, seq, true)
            .expect("an observer is told of the wait")
    }
    /// A timer run or its retry takes the turn at `ms` and fails at the cap, and a timer is due again. Returns the wait.
    fn own_run_fails_at_its_cap(&mut self, ms: u64) -> u64 {
        self.then(ms, Event::Timer);
        let (work, fired) = self
            .out
            .iter()
            .find_map(|e| match e {
                Effect::StartTimer { work, .. } => Some((*work, Some(firing("t")))),
                Effect::StartLibrary { work, .. } => Some((*work, None)),
                _ => None,
            })
            .expect("a run of its own started");
        self.returns(ms, work, RunResult::Err("full".into()), fired);
        let wait = self.rolls_back(ms, work, 5, true);
        self.then(ms, Event::TimerDue(activation("a")));
        wait.expect("an observer is told of the wait")
    }
    fn commits(&mut self, ms: u64, work: u64, seq: u64) {
        self.returns(ms, work, RunResult::Ok(vec![]), None);
        let event = Event::Committed {
            work,
            seq,
            log_frames: 0,
        };
        let said = self.then(ms, event);
        self.then(ms, Event::Ended { work });
        self.release(ms, &said);
    }
    /// An actor whose run failed at its cap at 1,000 ms, after its fifth commit. Its wait ends at 3,000 ms.
    fn at_its_cap() -> Self {
        let mut b = Self::new(config());
        b.load(1, "a");
        let work = b.started(1);
        assert_eq!(b.fails_at_its_cap(1_000, work, 5), 2_000);
        b
    }
    fn unloaded_at_its_cap() -> Self {
        let mut b = Self::at_its_cap();
        assert_eq!(
            b.then(1_001, Event::LetGo("a".into())),
            [Effect::Close(activation("a"))],
            "its wait doesn't keep it loaded"
        );
        b.closes(1_002, &activation("a"));
        b
    }
    fn closes(&mut self, ms: u64, a: &Activation) {
        self.then(ms, Event::FinalStored(a.clone()));
        self.then(ms, Event::Gone(a.clone()));
        assert!(self.e.view("a").is_none());
    }
    /// The claim and the restore that a load began with end, and its hook starts.
    fn restores(&mut self, ms: u64, a: &Activation) -> u64 {
        self.then(ms, Event::ClaimWon(a.clone()));
        self.then(ms, Event::Installed(a.clone()));
        self.out
            .iter()
            .find_map(|e| match e {
                Effect::Build { work, .. } => Some(*work),
                _ => None,
            })
            .expect("a hook started")
    }
    fn built(&mut self, ms: u64, a: &Activation, work: u64, earliest_ms: Option<u64>) {
        self.then(
            ms,
            Event::Built {
                work,
                activation: a.clone(),
                change: change(earliest_ms, None),
            },
        );
    }
}

/// Ends this run at this time.
type End = fn(&mut Bed, u64, u64);
/// Fails a load, and returns when it failed and the epoch of the next claim.
type FailedLoad = fn(&mut Bed) -> (u64, u64);

fn under_epoch(epoch: u64) -> Activation {
    Activation {
        epoch,
        ..activation("a")
    }
}
fn unload() -> Event {
    Event::Unload {
        actor: "a".into(),
        reason: "why".into(),
    }
}

#[test]
fn each_failure_at_the_cap_refuses_every_message_for_twice_as_long() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let mut work = b.started(1);
    let (mut ms, mut waits) = (1_000, vec![]);
    for id in (10..110).step_by(10) {
        let wait = b.fails_at_its_cap(ms, work, 5);
        b.refused_at_its_cap(ms, id);
        b.refused_at_its_cap(ms + wait - 1, id + 1);
        waits.push(wait);
        ms += wait;
        work = b.goes_through(ms, id + 2);
        b.refused_at_its_cap(ms, id + 3);
    }
    assert_eq!(
        waits,
        [
            2_000, 4_000, 8_000, 16_000, 32_000, 64_000, 128_000, 256_000, 300_000, 300_000
        ]
    );
}

#[test]
fn the_wait_starts_over_after_its_longest_with_writes_and_no_failure_at_the_cap() {
    for (writes_for_ms, wait) in [(299_999, 4_000), (300_000, 2_000)] {
        let mut b = Bed::at_its_cap();
        let work = b.goes_through(3_000, 2);
        b.commits(3_000, work, 6);
        let ms = 3_000 + writes_for_ms;
        let work = b.goes_through(ms, 3);
        assert_eq!(b.fails_at_its_cap(ms, work, 6), wait, "{writes_for_ms} ms");
    }
}

#[test]
fn what_goes_through_and_commits_no_write_starts_a_wait_twice_as_long() {
    let ends: [(&str, End); 4] = [
        ("a read", |b, ms, work| b.commits(ms, work, 5)),
        ("a handler's error", |b, ms, work| {
            b.returns(ms, work, RunResult::Err("no".into()), None);
            assert_eq!(b.rolls_back(ms, work, 5, false), None);
        }),
        ("a cancelled handler", |b, ms, work| {
            b.returns(ms, work, RunResult::Cancelled, None);
            assert_eq!(b.rolls_back(ms, work, 5, false), None);
        }),
        ("a commit the disk refused", |b, ms, work| {
            b.returns(ms, work, RunResult::Ok(vec![]), None);
            let error = "the disk is full".into();
            b.then(ms, Event::CommitFailed { work, error });
            assert_eq!(b.rolls_back(ms, work, 5, false), None);
        }),
    ];
    for (what, end) in ends {
        let mut b = Bed::at_its_cap();
        let mut ms = 3_000;
        for (id, wait) in [(10, 4_000), (20, 8_000), (30, 16_000)] {
            let work = b.goes_through(ms, id);
            b.refused_at_its_cap(ms + 1, id + 1);
            end(&mut b, ms + 2, work);
            b.refused_at_its_cap(ms + 2, id + 2);
            b.refused_at_its_cap(ms + 1 + wait, id + 3);
            ms += 2 + wait;
        }
        let work = b.goes_through(ms, 40);
        assert_eq!(b.fails_at_its_cap(ms, work, 5), 32_000, "after {what}");
    }
}

#[test]
fn steady_reads_take_one_slot_a_window_and_the_wait_rises_to_its_longest() {
    let mut b = Bed::at_its_cap();
    let mut starts = vec![];
    for (id, ms) in (10..).step_by(2).zip((1_000..1_200_000).step_by(500)) {
        let said = b.then(ms, Event::Receive(message(id, "a")));
        if said == [refused(id, RefuseReason::AtItsCap)] {
            continue;
        }
        let work = b.started(id);
        b.refused_at_its_cap(ms, id + 1);
        b.commits(ms, work, 5);
        starts.push(ms);
    }
    assert_eq!(starts.first(), Some(&3_000));
    let windows: Vec<u64> = starts.windows(2).map(|two| two[1] - two[0]).collect();
    assert_eq!(
        windows,
        [
            4_000, 8_000, 16_000, 32_000, 64_000, 128_000, 256_000, 300_000, 300_000
        ]
    );
}

#[test]
fn a_wait_that_starts_again_holds_a_due_timer_and_refuses_a_wake() {
    let mut b = Bed::at_its_cap();
    let work = b.goes_through(3_000, 2);
    b.then(3_001, Event::TimerDue(activation("a")));
    assert!(b.then(3_001, Event::WakeLoad("a".into())).is_empty());
    b.returns(3_002, work, RunResult::Ok(vec![]), None);
    let event = Event::Committed {
        work,
        seq: 5,
        log_frames: 0,
    };
    let said = b.then(3_002, event);
    assert!(said.contains(&Effect::WakeRefused("a".into())));
    assert!(!said.iter().any(|e| matches!(e, Effect::StartTimer { .. })));
    b.release(3_002, &said);
    assert!(b.then(7_001, Event::Timer).is_empty());
    assert_eq!(b.e.next_wakeup_ms(at(7_001)), Some(1));
    b.then(7_002, Event::Timer);
    b.started_timer();
}

#[test]
fn a_wait_that_starts_again_refuses_a_message_still_queued() {
    let mut b = Bed::new(config());
    b.load(1, "a");
    let work = b.started(1);
    b.returns(1_000, work, RunResult::Err("full".into()), None);
    let event = Event::RolledBack {
        work,
        seq: 5,
        at_its_cap: true,
    };
    let said = b.then(1_000, event);
    let rebuild = said
        .iter()
        .find_map(|e| match e {
            Effect::Build { work, .. } => Some(*work),
            _ => None,
        })
        .expect("a rebuild started");
    // Its wait ends before its rebuild, so a message queues, and then the due timer takes the turn.
    b.then(3_000, Event::TimerDue(activation("a")));
    assert!(
        b.then(3_000, Event::Receive(message(2, "a"))).is_empty(),
        "it waits"
    );
    b.built(3_100, &activation("a"), rebuild, None);
    let work = b.started_timer();
    b.returns(3_200, work, RunResult::NothingDue, None);
    let event = Event::Committed {
        work,
        seq: 5,
        log_frames: 0,
    };
    let said = b.then(3_200, event);
    assert!(said.contains(&refused(2, RefuseReason::AtItsCap)));
    assert!(!said.iter().any(|e| matches!(e, Effect::Start { .. })));
    // The timer took this turn, so the next is kept for that message, for 4 s after a wait of 4 s.
    assert_eq!(b.e.next_wakeup_ms(at(3_200)), Some(8_000));
    b.refused_at_its_cap(7_199, 3);
    b.goes_through(7_200, 4);
}

#[test]
fn a_small_write_lets_messages_through_again_and_keeps_the_waits_length() {
    let mut b = Bed::at_its_cap();
    let work = b.goes_through(3_000, 2);
    b.commits(3_001, work, 6);
    // A read after it starts no wait, and messages wait for each other again.
    let work = b.goes_through(3_002, 3);
    b.commits(3_002, work, 6);
    let work = b.goes_through(3_002, 4);
    assert!(
        b.then(3_003, Event::Receive(message(5, "a"))).is_empty(),
        "it waits"
    );
    b.returns(3_004, work, RunResult::Err("full".into()), None);
    let said = b.then(
        3_004,
        Event::RolledBack {
            work,
            seq: 6,
            at_its_cap: true,
        },
    );
    assert!(said.contains(&refused(5, RefuseReason::AtItsCap)));
    assert!(said.contains(&Effect::AtItsCap {
        activation: activation("a"),
        wait_ms: 4_000
    }));
}

#[test]
fn a_failed_load_of_an_actor_at_its_cap_starts_a_wait_twice_as_long() {
    let fails: [(&str, FailedLoad); 4] = [
        ("a failed hook", |b| {
            let a = under_epoch(2);
            let work = b.restores(3_000, &a);
            let event = Event::BuildFailed {
                work,
                activation: a.clone(),
                error: "no".into(),
            };
            let said = b.then(3_000, event);
            assert!(said.contains(&refused(2, RefuseReason::LoadFailed)));
            b.closes(3_000, &a);
            (3_000, 3)
        }),
        ("a hook past its limit", |b| {
            let a = under_epoch(2);
            let work = b.restores(3_000, &a);
            let said = b.then(33_000, Event::Timer);
            assert!(said.contains(&refused(2, RefuseReason::LoadFailed)));
            b.then(33_000, Event::Ended { work });
            b.closes(33_000, &a);
            (33_000, 3)
        }),
        ("a failed restore", |b| {
            let a = under_epoch(2);
            b.then(3_000, Event::ClaimWon(a.clone()));
            b.then(3_000, Event::StorageFailed(a));
            let said = b.then(3_000, unload());
            assert!(said.contains(&refused(2, RefuseReason::Fenced)));
            (3_000, 3)
        }),
        ("a failed claim", |b| {
            let said = b.then(3_000, unload());
            assert!(said.contains(&refused(2, RefuseReason::Fenced)));
            (3_000, 2)
        }),
    ];
    for (what, fail) in fails {
        let mut b = Bed::unloaded_at_its_cap();
        let first = b.then(3_000, Event::Receive(message(2, "a")));
        assert_eq!(first, [claim("a")]);
        let (failed_ms, epoch) = fail(&mut b);
        b.refused_at_its_cap(failed_ms, 3);
        b.refused_at_its_cap(failed_ms + 3_999, 4);
        let ms = failed_ms + 4_000;
        let next = b.then(ms, Event::Receive(message(5, "a")));
        assert_eq!(next, [claim("a")], "after {what}");
        let a = under_epoch(epoch);
        let work = b.restores(ms, &a);
        b.built(ms, &a, work, None);
        let work = b.started(5);
        assert_eq!(b.fails_at_its_cap(ms, work, 5), 8_000, "after {what}");
    }
}

#[test]
fn a_wakes_load_of_an_actor_at_its_cap_waits_and_is_what_goes_through() {
    let a = under_epoch(2);
    let load = |earliest_ms| {
        let mut b = Bed::unloaded_at_its_cap();
        let early = b.then(2_999, Event::WakeLoad("a".into()));
        assert_eq!(early, [Effect::WakeRefused("a".into())]);
        let wake = b.then(3_000, Event::WakeLoad("a".into()));
        assert_eq!(wake, [claim("a")]);
        let work = b.restores(3_000, &a);
        b.built(3_500, &a, work, earliest_ms);
        b
    };
    let mut nothing_due = load(None);
    nothing_due.refused_at_its_cap(3_500, 2);
    nothing_due.refused_at_its_cap(7_499, 3);
    nothing_due.goes_through(7_500, 4);

    // A due timer runs first. Waiting before it would let the actor unload, and each wake's load find it again.
    let mut due = load(Some(1));
    let work = due.started_timer();
    due.returns(3_600, work, RunResult::NothingDue, None);
    let event = Event::Committed {
        work,
        seq: 5,
        log_frames: 0,
    };
    due.then(3_600, event);
    due.refused_at_its_cap(3_600, 2);
    due.refused_at_its_cap(7_599, 3);
    due.goes_through(7_600, 4);
}

#[test]
fn timers_and_library_runs_wait_for_the_cap_with_no_asker() {
    let mut b = Bed::at_its_cap();
    for ms in [1_000, 1_500, 2_999] {
        assert!(
            b.then(ms, Event::TimerDue(activation("a"))).is_empty(),
            "{ms} ms"
        );
        assert!(b.then(ms, Event::Timer).is_empty(), "{ms} ms");
        assert_eq!(b.e.next_wakeup_ms(at(ms)), Some(3_000 - ms));
    }
    b.then(3_000, Event::Timer);
    let work = b.started_timer();
    let full = || RunResult::Err("full".into());
    b.returns(3_000, work, full(), Some(firing("t")));
    assert_eq!(b.rolls_back(3_000, work, 5, true), Some(4_000));
    for event in [
        Event::TimerDue(activation("a")),
        Event::ReconcileWanted(activation("a")),
        Event::Timer,
    ] {
        assert!(b.then(6_999, event).is_empty());
    }
    b.then(7_000, Event::Timer);
    let (work, run) = b.started_library();
    assert_eq!(run, LibraryRun::Retry(firing("t")));
    // Its own failure at the cap makes the wait longer, and it has no instance to rebuild.
    b.returns(7_000, work, full(), None);
    let event = Event::RolledBack {
        work,
        seq: 5,
        at_its_cap: true,
    };
    let said = b.then(7_000, event);
    assert!(said.contains(&Effect::AtItsCap {
        activation: activation("a"),
        wait_ms: 8_000
    }));
    assert!(!said.iter().any(|e| matches!(
        e,
        Effect::Build { .. } | Effect::StartLibrary { .. } | Effect::StartTimer { .. }
    )));
    assert!(b.then(14_999, Event::Timer).is_empty());
    b.then(15_000, Event::Timer);
    assert_eq!(b.started_library().1, LibraryRun::Reconcile);
}

#[test]
fn a_cleanup_that_writes_nothing_starts_a_wait_too() {
    let mut b = Bed::at_its_cap();
    let cleanup = Event::CleanupWanted {
        activation: activation("a"),
        entry: "k".into(),
    };
    assert!(b.then(2_000, cleanup).is_empty());
    assert!(
        b.then(2_000, Event::TimerDue(activation("a"))).is_empty(),
        "it waits"
    );
    b.then(3_000, Event::Timer);
    let (work, _) = b.started_library();
    b.returns(3_000, work, RunResult::Ok(vec![]), None);
    let event = Event::Committed {
        work,
        seq: 5,
        log_frames: 0,
    };
    let said = b.then(3_000, event);
    assert!(!said.iter().any(|e| matches!(e, Effect::StartTimer { .. })));
    assert!(b.then(6_999, Event::Timer).is_empty());
    b.then(7_000, Event::Timer);
    b.started_timer();
}

#[test]
fn a_refused_delete_takes_a_turn_within_two_windows_of_a_timer_that_fails_in_each() {
    // The actor's own runs fail in this many windows before the delete is refused, and in this many after.
    for (before, after) in [(0, 1), (1, 0), (2, 0)] {
        let mut b = Bed::at_its_cap();
        b.then(1_000, Event::TimerDue(activation("a")));
        let mut ms = 3_000;
        for _ in 0..before {
            ms += b.own_run_fails_at_its_cap(ms);
        }
        b.refused_at_its_cap(ms - 1, 2);
        for _ in 0..after {
            ms += b.own_run_fails_at_its_cap(ms);
        }
        assert!(
            b.then(ms, Event::Timer).is_empty(),
            "kept for it, {before} before"
        );
        let work = b.goes_through(ms, 3);
        b.commits(ms, work, 6);
        // Its write ended the waits, so the actor's own run goes on and a message waits behind it.
        assert!(b.then(ms, Event::Receive(message(4, "a"))).is_empty());
        assert_eq!(b.view("a").mailbox, [4]);
    }
}

#[test]
fn steady_reads_and_a_due_timer_take_turns_at_the_cap() {
    let mut b = Bed::at_its_cap();
    b.then(1_000, Event::TimerDue(activation("a")));
    let mut turns = vec![];
    for (id, ms) in (10..).zip((1_000..600_000).step_by(500)) {
        let mut said = b.then(ms, Event::Timer);
        said.extend(b.then(ms, Event::Receive(message(id, "a"))));
        for e in said {
            match e {
                Effect::StartTimer { work, .. } => {
                    turns.push((ms, "timer"));
                    b.returns(ms, work, RunResult::Err("no".into()), None);
                    b.rolls_back(ms, work, 5, false);
                    b.then(ms, Event::TimerDue(activation("a")));
                }
                Effect::Start { work, .. } => {
                    turns.push((ms, "read"));
                    b.commits(ms, work, 5);
                }
                _ => {}
            }
        }
    }
    assert_eq!(
        turns,
        [
            (3_000, "timer"),
            (7_000, "read"),
            (15_000, "timer"),
            (31_000, "read"),
            (63_000, "timer"),
            (127_000, "read"),
            (255_000, "timer"),
            (511_000, "read"),
        ]
    );
}

#[test]
fn a_turn_kept_for_a_message_that_never_comes_goes_to_the_timer_a_wait_later() {
    let mut b = Bed::at_its_cap();
    b.then(1_000, Event::TimerDue(activation("a")));
    assert_eq!(b.own_run_fails_at_its_cap(3_000), 4_000);
    b.refused_at_its_cap(6_999, 2);
    for event in [Event::Timer, Event::TimerDue(activation("a"))] {
        assert!(b.then(7_000, event).is_empty());
    }
    assert_eq!(b.e.next_wakeup_ms(at(7_000)), Some(4_000));
    assert!(b.then(10_999, Event::Timer).is_empty());
    assert_eq!(b.own_run_fails_at_its_cap(11_000), 8_000);
    // No message was refused since, so no turn is kept.
    assert_eq!(b.own_run_fails_at_its_cap(19_000), 16_000);
}

#[test]
fn a_turn_nobody_took_for_a_whole_wait_keeps_none_after_it() {
    for (due_ms, kept) in [(4_999, true), (5_000, false)] {
        let mut b = Bed::at_its_cap();
        b.refused_at_its_cap(2_000, 2);
        b.then(3_000, Event::Timer);
        b.then(due_ms, Event::TimerDue(activation("a")));
        let work = b.started_timer();
        b.returns(due_ms, work, RunResult::Err("full".into()), None);
        assert_eq!(b.rolls_back(due_ms, work, 5, true), Some(4_000));
        b.then(due_ms, Event::TimerDue(activation("a")));
        let next = b.then(due_ms + 4_000, Event::Timer);
        assert_eq!(next.is_empty(), kept, "due at {due_ms} ms");
    }
}

#[test]
fn a_slow_load_for_a_wake_still_leaves_the_next_turn_to_a_message() {
    let mut b = Bed::unloaded_at_its_cap();
    b.refused_at_its_cap(2_999, 2);
    b.then(3_000, Event::WakeLoad("a".into()));
    let a = under_epoch(2);
    let work = b.restores(3_000, &a);
    b.built(6_000, &a, work, Some(1));
    let work = b.started_timer();
    b.returns(6_000, work, RunResult::Err("full".into()), None);
    assert_eq!(b.rolls_back(6_000, work, 5, true), Some(4_000));
    b.then(6_000, Event::TimerDue(a));
    assert!(b.then(10_000, Event::Timer).is_empty());
    b.goes_through(10_000, 3);
}

#[test]
fn a_message_refused_while_another_loads_the_actor_still_has_a_turn_kept() {
    let mut b = Bed::unloaded_at_its_cap();
    b.then(3_000, Event::Receive(message(2, "a")));
    b.refused_at_its_cap(3_000, 3);
    let a = under_epoch(2);
    let work = b.restores(3_000, &a);
    b.built(3_000, &a, work, None);
    let work = b.started(2);
    b.commits(3_000, work, 5);
    b.then(3_000, Event::TimerDue(a.clone()));
    b.then(7_000, Event::Timer);
    let work = b.started_timer();
    b.returns(7_000, work, RunResult::Err("full".into()), None);
    assert_eq!(b.rolls_back(7_000, work, 5, true), Some(8_000));
    b.then(7_000, Event::TimerDue(a));
    assert!(b.then(15_000, Event::Timer).is_empty());
    b.goes_through(15_000, 4);
}

#[test]
fn a_message_that_goes_through_uses_up_the_turn_kept_for_one() {
    let mut b = Bed::at_its_cap();
    b.refused_at_its_cap(2_000, 2);
    let work = b.goes_through(3_000, 3);
    b.commits(3_000, work, 5);
    b.then(3_000, Event::TimerDue(activation("a")));
    assert_eq!(b.own_run_fails_at_its_cap(7_000), 8_000);
    assert_eq!(b.own_run_fails_at_its_cap(15_000), 16_000);
}

#[test]
fn a_wake_waits_for_a_turn_kept_for_a_message_and_that_message_goes_before_a_due_timer() {
    let unloaded = || {
        let mut b = Bed::at_its_cap();
        b.then(1_000, Event::TimerDue(activation("a")));
        assert_eq!(b.own_run_fails_at_its_cap(3_000), 4_000);
        b.refused_at_its_cap(6_000, 2);
        b.then(6_001, Event::LetGo("a".into()));
        b.closes(6_002, &activation("a"));
        b
    };
    let mut wake = unloaded();
    for ms in [7_000, 10_999] {
        let said = wake.then(ms, Event::WakeLoad("a".into()));
        assert_eq!(said, [Effect::WakeRefused("a".into())], "{ms} ms");
    }
    let said = wake.then(11_000, Event::WakeLoad("a".into()));
    assert_eq!(said, [claim("a")]);

    let mut ask = unloaded();
    let said = ask.then(7_000, Event::Receive(message(3, "a")));
    assert_eq!(said, [claim("a")]);
    let a = under_epoch(2);
    let work = ask.restores(7_000, &a);
    ask.built(7_000, &a, work, Some(1));
    ask.started(3);
}

#[test]
fn a_commit_that_writes_forgets_the_messages_refused_before_it() {
    let mut b = Bed::at_its_cap();
    b.then(1_000, Event::TimerDue(activation("a")));
    b.refused_at_its_cap(2_000, 2);
    b.then(3_000, Event::Timer);
    let work = b.started_timer();
    b.commits(3_000, work, 6);
    b.then(3_001, Event::TimerDue(activation("a")));
    let work = b.started_timer();
    b.returns(3_001, work, RunResult::Err("full".into()), None);
    assert_eq!(b.rolls_back(3_001, work, 6, true), Some(4_000));
    b.then(3_001, Event::TimerDue(activation("a")));
    b.then(7_001, Event::Timer);
    b.started_timer();
}

#[test]
fn the_mark_outlives_an_unload_and_goes_when_another_node_may_have_held_the_actor() {
    for (epoch, kept) in [(2, true), (3, false)] {
        let mut b = Bed::unloaded_at_its_cap();
        b.refused_at_its_cap(1_003, 2);
        let next = b.then(3_000, Event::Receive(message(3, "a")));
        assert_eq!(next, [claim("a")]);
        b.refused_at_its_cap(3_000, 4);
        let a = under_epoch(epoch);
        let work = b.restores(3_000, &a);
        b.built(3_000, &a, work, None);
        let work = b.started(3);
        let wait = b.fails_at_its_cap(3_000, work, 5);
        let again = if kept { 4_000 } else { 2_000 };
        assert_eq!(wait, again, "under epoch {epoch}");
    }
    for lost in [unload(), Event::Stopped("lease".into())] {
        let mut b = Bed::at_its_cap();
        b.then(1_001, lost);
        b.then(1_001, Event::LeaseReady);
        let next = b.then(1_001, Event::Receive(message(2, "a")));
        assert_eq!(next, [claim("a")]);
    }
    let mut b = Bed::unloaded_at_its_cap();
    b.then(3_000, Event::Receive(message(2, "a")));
    let route = Event::Route {
        actor: "a".into(),
        node: 2,
        address: "b".into(),
    };
    b.then(3_000, route);
    let next = b.then(3_000, Event::Receive(message(3, "a")));
    assert_eq!(next, [claim("a")]);
    b.then(3_000, Event::Receive(message(4, "a")));
    assert_eq!(b.view("a").mailbox, [3, 4], "with no mark, both wait");
}

// ---- A load to read ----

impl Bed {
    /// An actor loaded only to read it, at 1,000 ms, with this message heard while it loads and its timers due then if
    /// `timer` holds. Returns the message's run, if one started.
    fn loaded_to_read(message_id: Option<u64>, timer: bool) -> (Self, Option<u64>) {
        let mut b = Self::new(config());
        assert_eq!(b.then(1_000, Event::LoadToRead("a".into())), [claim("a")]);
        if let Some(id) = message_id {
            b.then(1_000, Event::Receive(message(id, "a")));
        }
        let a = activation("a");
        let work = b.restores(1_000, &a);
        b.built(1_000, &a, work, timer.then_some(1_000));
        let run = message_id.map(|id| b.started(id));
        (b, run)
    }
    /// The actor is put out at this time, and not before it.
    fn closes_at(&mut self, ms: u64) {
        let before = ms.saturating_sub(1);
        assert!(
            !self
                .then(before, Event::Timer)
                .contains(&Effect::Close(activation("a"))),
            "still loaded at {before} ms"
        );
        assert!(
            self.then(ms, Event::Timer)
                .contains(&Effect::Close(activation("a"))),
            "put out at {ms} ms"
        );
    }
}

#[test]
fn an_actor_loaded_to_read_that_only_reads_goes_once_idle() {
    let (mut b, run) = Bed::loaded_to_read(Some(1), false);
    let work = run.expect("the read started");
    b.returns(1_000, work, RunResult::Ok(vec![]), None);
    let said = b.then(
        1_000,
        Event::Committed {
            work,
            seq: 1,
            log_frames: 0,
        },
    );
    b.then(1_000, Event::Ended { work });
    b.release(1_000, &said);
    assert!(
        b.then(1_000, Event::Timer)
            .contains(&Effect::Close(activation("a"))),
        "put out at its first look once idle"
    );
}

#[test]
fn an_actor_loaded_to_read_stays_once_a_message_writes_to_its_log() {
    let (mut b, run) = Bed::loaded_to_read(Some(1), false);
    let work = run.expect("the message started");
    b.returns(1_000, work, RunResult::Ok(vec![]), None);
    let said = b.then(
        1_000,
        Event::Committed {
            work,
            seq: 1,
            log_frames: 1,
        },
    );
    b.then(1_000, Event::Ended { work });
    b.release(1_000, &said);
    b.closes_at(301_000);
}

#[test]
fn an_actor_loaded_to_read_with_a_timer_due_stays() {
    let (mut b, _) = Bed::loaded_to_read(None, true);
    let work = b.started_timer();
    b.finish_plain(work);
    let said = b.out.clone();
    b.release(1_000, &said);
    b.closes_at(301_000);
}
