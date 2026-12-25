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
        live: false,
    }
}
/// A message a request at the node's edge waits on.
fn live(id: u64, actor: &str) -> Message {
    Message {
        live: true,
        ..message(id, actor)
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
fn a_live_load_goes_before_background_loads_queued_ahead_of_it() {
    let mut b = Bed::new(Config {
        loaded_limit: 4,
        ..config()
    });
    assert!(b.receive(1, "b1").contains(&claim("b1")));
    for (id, actor) in [(2, "b2"), (3, "b3")] {
        assert!(b.receive(id, actor).is_empty(), "one load place");
    }
    assert!(
        b.step(Event::Receive(live(4, "l"))).is_empty(),
        "one load place"
    );
    b.e.validate().unwrap();
    b.step(Event::ClaimWon(activation("b1")));
    b.build_work(Event::Installed(activation("b1")));
    assert!(
        b.out.contains(&claim("l")) && !b.out.contains(&claim("b2")),
        "the live load goes before the node's own work: {:?}",
        b.out
    );
    b.e.validate().unwrap();
}

#[test]
fn a_live_message_for_a_queued_background_load_moves_it_ahead() {
    let mut b = Bed::new(Config {
        loaded_limit: 4,
        ..config()
    });
    assert!(b.receive(1, "b1").contains(&claim("b1")));
    for (id, actor) in [(2, "b2"), (3, "b3")] {
        assert!(b.receive(id, actor).is_empty(), "one load place");
    }
    assert!(
        b.step(Event::Receive(live(4, "b3"))).is_empty(),
        "one load place"
    );
    b.e.validate().unwrap();
    b.step(Event::ClaimWon(activation("b1")));
    b.build_work(Event::Installed(activation("b1")));
    assert!(
        b.out.contains(&claim("b3")) && !b.out.contains(&claim("b2")),
        "b3's live message takes its load ahead of b2's: {:?}",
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
    b.step(Event::RolledBack { work: w, seq: 3 });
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
    b.step(Event::RolledBack { work: w, seq: 4 });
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
    let build = b.build_work(Event::RolledBack { work: w, seq: 1 });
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
    let build = b.build_work(Event::RolledBack { work: w, seq: 0 });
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
    b.step(Event::RolledBack { work: w, seq: 0 });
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
        live: false,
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
