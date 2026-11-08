//! covers = ["C-11"]
//! route = "dst"
//!
//! Real runs, each with steps planted in its recording, on actors the load never touches, so no real
//! step is in play. Every step of a plant but its last is legal, and its last is one the design does
//! not allow: the check must let the first ones through, and refuse the last by the rule it breaks.
//! There is at least one plant for each guard the trace check holds, and `checks/71` turns each guard
//! off in turn to show that this scenario then fails.
//!
//! The plants are steps the program never took, so this shows the rules work. That real facts reach
//! them is shown by `every_protocol_step_is_judged` and `rare_steps_are_judged`, and by the canaries.
use crate::Ending;
use crate::trace_check::{Plant, every_plant_caught};
use temper_sim::protocol::ProtocolStep as S;
use temper_sim::protocol::{Down, EpochRecord, Heard, Hold, Holder, LetGo, Load, ReadId, Says, Sent};

/// The actors a plant is about. No load names them.
const ZZ: &str = "zz";
const YY: &str = "yy";
/// A number no real message, ticket, read or stream reaches in a run.
const NEVER: u64 = 1 << 40;
const WORDS: Says = Says {
    error: false,
    digest: NEVER,
};
const OTHER_WORDS: Says = Says {
    error: false,
    digest: NEVER + 1,
};

/// A plant starts at a run's first real claim, for that claim's real holder.
fn on_a_claim(step: &S, plant: fn(Holder) -> Vec<S>) -> Vec<S> {
    match step {
        S::Acquire { hold } => plant(hold.holder),
        _ => vec![],
    }
}

const fn other(me: Holder) -> Holder {
    Holder {
        node: me.node % 3 + 1,
        boot: me.boot,
    }
}
fn of(actor: &str, holder: Holder, epoch: u64) -> Hold {
    Hold {
        holder,
        actor: actor.to_owned(),
        epoch,
    }
}
fn z(holder: Holder, epoch: u64) -> Hold {
    of(ZZ, holder, epoch)
}
const fn record_of(hold: &Hold) -> EpochRecord {
    EpochRecord {
        owner: Some(hold.holder),
        epoch: hold.epoch,
    }
}
fn written(hold: &Hold) -> S {
    S::EpochWritten {
        actor: hold.actor.clone(),
        record: record_of(hold),
    }
}
fn written_no_owner(epoch: u64) -> S {
    S::EpochWritten {
        actor: ZZ.to_owned(),
        record: EpochRecord { owner: None, epoch },
    }
}
fn heard_won(hold: &Hold) -> S {
    S::Acquire { hold: hold.clone() }
}
fn loads(hold: &Hold, load: Load) -> S {
    S::Recover {
        hold: hold.clone(),
        load,
    }
}
/// A claim won, by the store's word and then the node's.
fn claim(hold: &Hold) -> Vec<S> {
    vec![written(hold), heard_won(hold)]
}
/// Holding a new actor, loaded.
fn serving(hold: &Hold) -> Vec<S> {
    [claim(hold), vec![loads(hold, Load::New)]].concat()
}
fn built(hold: &Hold, file: u64, commit: u64) -> S {
    S::StageFile {
        hold: hold.clone(),
        file,
        snapshot: file == 1,
        commit,
    }
}
/// In the plants a file's commit number is its own, wherever the store takes one.
fn stored(hold: &Hold, file: u64) -> S {
    S::StoreReceive {
        hold: hold.clone(),
        file,
        snapshot: file == 1,
        commit: Some(file),
    }
}
/// Holding a new actor, with its first file built and in the store, holding commit 1.
fn ready(hold: &Hold) -> Vec<S> {
    [serving(hold), vec![built(hold, 1, 1), stored(hold, 1)]].concat()
}
fn starts(hold: &Hold, message: u64) -> S {
    S::Request {
        hold: hold.clone(),
        message,
        rows: None,
    }
}
fn waits(hold: &Hold, ticket: u64, commit: u64, sends: &[Sent]) -> S {
    S::Stage {
        hold: hold.clone(),
        ticket,
        message: Some(ticket),
        commit,
        database: None,
        sends: sends.to_vec(),
    }
}
/// A run ended, resting on this commit.
fn ran(hold: &Hold, ticket: u64, commit: u64, sends: &[Sent]) -> Vec<S> {
    vec![starts(hold, ticket), waits(hold, ticket, commit, sends)]
}
fn in_file(hold: &Hold, ticket: u64, file: u64) -> S {
    S::Bind {
        hold: hold.clone(),
        ticket,
        file,
    }
}
const fn read_by(reader: Holder) -> ReadId {
    ReadId {
        reader,
        sequence: NEVER,
    }
}
fn reads(hold: &Hold, found: EpochRecord) -> S {
    S::ReadEpochRecord {
        read: read_by(hold.holder),
        actor: hold.actor.clone(),
        found: Some(found),
    }
}
fn reads_own(hold: &Hold) -> S {
    reads(hold, record_of(hold))
}
fn lets_go(hold: &Hold, tickets: &[u64]) -> S {
    S::Recheck {
        hold: hold.clone(),
        read: read_by(hold.holder),
        tickets: tickets.to_vec(),
    }
}
/// `ready`, and an outcome waiting on a stored file.
fn waiting(hold: &Hold, sends: &[Sent]) -> Vec<S> {
    [ready(hold), ran(hold, NEVER, 1, sends), vec![in_file(hold, NEVER, 1)]].concat()
}
/// `waiting`, and the check passed.
fn passed(hold: &Hold, sends: &[Sent]) -> Vec<S> {
    [waiting(hold, sends), vec![reads_own(hold), lets_go(hold, &[NEVER])]].concat()
}
fn message() -> Sent {
    Sent {
        to: "elsewhere".to_owned(),
        id: NEVER,
    }
}
fn answers(hold: &Hold, says: Says) -> S {
    S::Answer {
        node: hold.holder.node,
        message: NEVER,
        says,
    }
}
fn leaves(hold: &Hold, sent: Sent) -> S {
    S::SendLeaves {
        node: hold.holder.node,
        actor: hold.actor.clone(),
        sent,
    }
}
fn on_the_wire(hold: &Hold, stream: u64, says: Says) -> S {
    S::WireAnswer {
        node: hold.holder.node,
        stream,
        says,
    }
}
fn caller_hears(hold: &Hold, says: Says, from: Heard) -> S {
    S::CallerHears {
        node: hold.holder.node,
        says,
        from,
    }
}
fn dies(hold: &Hold) -> S {
    S::Crash {
        node: hold.holder.node,
        how: Down::Died,
    }
}
fn lets_actor_go(hold: &Hold, how: LetGo) -> S {
    S::Unload {
        node: hold.holder.node,
        actor: hold.actor.clone(),
        how,
    }
}
/// `first` holds epoch 1 with two files stored, then `second` claims the next epoch.
fn replaced_with_two_files(first: &Hold, second: &Hold) -> Vec<S> {
    [ready(first), vec![built(first, 2, 2), stored(first, 2)], claim(second)].concat()
}

const PLANTS: &[Plant] = &[
    // ---- The epoch record: G-BUMP ----
    Plant {
        what: "a takeover that does not move the epoch on",
        breaks: "G-BUMP",
        steps: |step| on_a_claim(step, |me| vec![written(&z(me, 1)), written(&z(other(me), 1))]),
    },
    Plant {
        what: "a claim that skips an epoch",
        breaks: "G-BUMP",
        steps: |step| on_a_claim(step, |me| vec![written(&z(me, 2))]),
    },
    Plant {
        what: "a claim behind the store",
        breaks: "G-BUMP",
        steps: |step| {
            on_a_claim(step, |me| {
                vec![written(&z(me, 1)), written(&z(me, 2)), written(&z(other(me), 1))]
            })
        },
    },
    Plant {
        what: "a write that names no owner and moves the epoch",
        breaks: "G-BUMP",
        steps: |step| on_a_claim(step, |me| vec![written(&z(me, 1)), written_no_owner(2)]),
    },
    // ---- Who was granted what: SC-1 ----
    Plant {
        what: "a second node hears it won an epoch already granted",
        breaks: "SC-1",
        steps: |step| {
            on_a_claim(step, |me| {
                [claim(&z(me, 1)), vec![heard_won(&z(other(me), 1))]].concat()
            })
        },
    },
    Plant {
        what: "a node hears it won a claim that never reached the store",
        breaks: "SC-1",
        steps: |step| on_a_claim(step, |me| vec![heard_won(&z(me, 1))]),
    },
    Plant {
        what: "a node recovers an epoch granted to another",
        breaks: "SC-1",
        steps: |step| {
            on_a_claim(step, |me| {
                [claim(&z(me, 1)), vec![loads(&z(other(me), 1), Load::New)]].concat()
            })
        },
    },
    Plant {
        what: "a node loads an actor without having heard its claim won",
        breaks: "SC-1",
        steps: |step| on_a_claim(step, |me| vec![written(&z(me, 1)), loads(&z(me, 1), Load::New)]),
    },
    Plant {
        what: "a node nobody granted the epoch builds a file",
        breaks: "SC-1",
        steps: |step| on_a_claim(step, |me| vec![built(&z(me, 1), 1, 1)]),
    },
    Plant {
        what: "the store takes a file from a node no one granted the epoch",
        breaks: "SC-1",
        steps: |step| {
            on_a_claim(step, |me| {
                [claim(&z(me, 1)), vec![stored(&z(other(me), 1), 1)]].concat()
            })
        },
    },
    Plant {
        what: "a file lands in the next epoch's area",
        breaks: "SC-1",
        steps: |step| {
            on_a_claim(step, |me| {
                [claim(&z(me, 1)), vec![built(&z(me, 1), 1, 1), stored(&z(me, 2), 1)]].concat()
            })
        },
    },
    // ---- What a load read: G-LOAD ----
    Plant {
        what: "a new actor, with a first file in the store",
        breaks: "G-LOAD",
        steps: |step| {
            on_a_claim(step, |me| {
                let second = z(other(me), 2);
                [ready(&z(me, 1)), claim(&second), vec![loads(&second, Load::New)]].concat()
            })
        },
    },
    Plant {
        what: "a restore from an epoch nobody ever wrote",
        breaks: "G-LOAD",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let load = Load::Restored {
                    from: NEVER,
                    through: 1,
                };
                [claim(&hold), vec![loads(&hold, load)]].concat()
            })
        },
    },
    Plant {
        what: "a restore from an area with no first file",
        breaks: "G-LOAD",
        steps: |step| {
            on_a_claim(step, |me| {
                let second = z(other(me), 2);
                let load = Load::Restored { from: 1, through: 0 };
                [claim(&z(me, 1)), claim(&second), vec![loads(&second, load)]].concat()
            })
        },
    },
    Plant {
        what: "a restore from behind a stored first file",
        breaks: "G-LOAD",
        steps: |step| {
            on_a_claim(step, |me| {
                let (second, third) = (z(other(me), 2), z(me, 3));
                let first_area = Load::Restored { from: 1, through: 1 };
                [
                    ready(&z(me, 1)),
                    claim(&second),
                    vec![loads(&second, first_area), built(&second, 1, 1), stored(&second, 1)],
                    claim(&third),
                    vec![loads(&third, first_area)],
                ]
                .concat()
            })
        },
    },
    Plant {
        what: "a restore that stops short of what the store held at the claim",
        breaks: "G-LOAD",
        steps: |step| {
            on_a_claim(step, |me| {
                let second = z(other(me), 2);
                let load = Load::Restored { from: 1, through: 1 };
                [replaced_with_two_files(&z(me, 1), &second), vec![loads(&second, load)]].concat()
            })
        },
    },
    Plant {
        what: "a restore of files the store does not hold",
        breaks: "G-LOAD",
        steps: |step| {
            on_a_claim(step, |me| {
                let second = z(other(me), 2);
                let load = Load::Restored { from: 1, through: 3 };
                [replaced_with_two_files(&z(me, 1), &second), vec![loads(&second, load)]].concat()
            })
        },
    },
    Plant {
        what: "a node reopens its own copy past another's claim",
        breaks: "G-LOAD",
        steps: |step| {
            on_a_claim(step, |me| {
                let (first, second, back) = (z(me, 1), z(other(me), 2), z(me, 3));
                let restored = Load::Restored { from: 1, through: 1 };
                [
                    ready(&first),
                    vec![lets_actor_go(&first, LetGo::Evicted)],
                    claim(&second),
                    vec![loads(&second, restored), built(&second, 1, 1), stored(&second, 1)],
                    claim(&back),
                    vec![loads(&back, Load::Reused)],
                ]
                .concat()
            })
        },
    },
    Plant {
        what: "a node reopens a copy it never closed",
        breaks: "G-LOAD",
        steps: |step| {
            on_a_claim(step, |me| {
                let (first, back) = (z(me, 1), z(me, 2));
                [
                    ready(&first),
                    vec![lets_actor_go(&first, LetGo::Lost)],
                    claim(&back),
                    vec![loads(&back, Load::Reused)],
                ]
                .concat()
            })
        },
    },
    // ---- Who may run: Serving ----
    Plant {
        what: "a request runs before the actor is loaded",
        breaks: "Serving",
        steps: |step| on_a_claim(step, |me| [claim(&z(me, 1)), vec![starts(&z(me, 1), NEVER)]].concat()),
    },
    Plant {
        what: "a timer runs before the actor is loaded",
        breaks: "Serving",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [claim(&hold), vec![S::StartFire { hold, rows: None }]].concat()
            })
        },
    },
    Plant {
        what: "a request runs on a node that holds nothing",
        breaks: "Serving",
        steps: |step| {
            on_a_claim(step, |me| {
                [serving(&z(me, 1)), vec![starts(&z(other(me), 1), NEVER)]].concat()
            })
        },
    },
    Plant {
        what: "a request runs on what a crash wiped",
        breaks: "Serving",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [serving(&hold), vec![dies(&hold), starts(&hold, NEVER)]].concat()
            })
        },
    },
    Plant {
        what: "a request runs on an actor the node has let go",
        breaks: "Serving",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [
                    serving(&hold),
                    vec![lets_actor_go(&hold, LetGo::Lost), starts(&hold, NEVER)],
                ]
                .concat()
            })
        },
    },
    Plant {
        what: "a request runs under a hold the same node has since replaced",
        breaks: "Serving",
        steps: |step| {
            on_a_claim(step, |me| {
                let (first, second) = (z(me, 1), z(me, 2));
                [serving(&first), serving(&second), vec![starts(&first, NEVER)]].concat()
            })
        },
    },
    Plant {
        what: "two handlers run at once",
        breaks: "Serving",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [serving(&hold), vec![starts(&hold, NEVER), starts(&hold, NEVER + 1)]].concat()
            })
        },
    },
    Plant {
        what: "an outcome waits with no run behind it",
        breaks: "Serving",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [serving(&hold), vec![waits(&hold, NEVER, 1, &[])]].concat()
            })
        },
    },
    Plant {
        what: "one run leaves two records",
        breaks: "Serving",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [
                    serving(&hold),
                    ran(&hold, NEVER, 1, &[]),
                    vec![waits(&hold, NEVER + 1, 1, &[])],
                ]
                .concat()
            })
        },
    },
    Plant {
        what: "an outcome waits on a node that let the actor go",
        breaks: "Serving",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let steps = vec![
                    starts(&hold, NEVER),
                    lets_actor_go(&hold, LetGo::Lost),
                    waits(&hold, NEVER, 1, &[]),
                ];
                [serving(&hold), steps].concat()
            })
        },
    },
    Plant {
        what: "an outcome waits on a node that died",
        breaks: "Serving",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let steps = vec![starts(&hold, NEVER), dies(&hold), waits(&hold, NEVER, 1, &[])];
                [serving(&hold), steps].concat()
            })
        },
    },
    Plant {
        what: "an outcome rests on another commit than the database stands at",
        breaks: "stage",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let leaves_it = S::Stage {
                    hold: hold.clone(),
                    ticket: NEVER,
                    message: None,
                    commit: 1,
                    database: Some(2),
                    sends: vec![],
                };
                [serving(&hold), vec![starts(&hold, NEVER), leaves_it]].concat()
            })
        },
    },
    Plant {
        what: "a ticket used twice, so the first outcome vanishes",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [serving(&hold), ran(&hold, NEVER, 1, &[]), ran(&hold, NEVER, 1, &[])].concat()
            })
        },
    },
    // ---- One move, one commit: S-COMMIT-01 ----
    Plant {
        what: "a row written after the commit",
        breaks: "S-COMMIT-01",
        steps: |step| {
            on_a_claim(step, |me| {
                vec![S::Commit {
                    hold: z(me, 1),
                    in_run: 1,
                    after: 2,
                }]
            })
        },
    },
    Plant {
        what: "a row changed between one run's commit and the next run",
        breaks: "S-COMMIT-01",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let begins = |rows| S::Request {
                    hold: hold.clone(),
                    message: NEVER,
                    rows: Some(rows),
                };
                let committed = S::Commit {
                    hold: hold.clone(),
                    in_run: 1,
                    after: 1,
                };
                let steps = vec![begins(1), committed, waits(&hold, NEVER, 1, &[]), begins(2)];
                [serving(&hold), steps].concat()
            })
        },
    },
    // ---- What a timer's run fires: G-LIVE, G-DUE ----
    Plant {
        what: "a timer fires that no row held",
        breaks: "G-LIVE",
        steps: |step| {
            on_a_claim(step, |me| {
                vec![S::Fires {
                    hold: z(me, 1),
                    timer: "t".to_owned(),
                    deadline: None,
                    now: 1,
                }]
            })
        },
    },
    Plant {
        what: "a timer fires before it is due",
        breaks: "G-DUE",
        steps: |step| {
            on_a_claim(step, |me| {
                vec![S::Fires {
                    hold: z(me, 1),
                    timer: "t".to_owned(),
                    deadline: Some(2),
                    now: 1,
                }]
            })
        },
    },
    // ---- Files: G-POS, SNAP-FIRST, stage ----
    Plant {
        what: "a holder skips a position in its area",
        breaks: "G-POS",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [claim(&hold), vec![built(&hold, 1, 1), built(&hold, 3, 2)]].concat()
            })
        },
    },
    Plant {
        what: "a holder fills a position again",
        breaks: "G-POS",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [claim(&hold), vec![built(&hold, 1, 1), built(&hold, 1, 2)]].concat()
            })
        },
    },
    Plant {
        what: "a new owner's first file is no snapshot",
        breaks: "SNAP-FIRST",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let first = S::StageFile {
                    hold: hold.clone(),
                    file: 1,
                    snapshot: false,
                    commit: 1,
                };
                [claim(&hold), vec![first]].concat()
            })
        },
    },
    Plant {
        what: "the store holds a file no one built",
        breaks: "G-ACK",
        steps: |step| on_a_claim(step, |me| [claim(&z(me, 1)), vec![stored(&z(me, 1), 1)]].concat()),
    },
    Plant {
        what: "the store holds a file as another kind than it was built",
        breaks: "stage",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let landed = S::StoreReceive {
                    hold: hold.clone(),
                    file: 1,
                    snapshot: false,
                    commit: Some(1),
                };
                [claim(&hold), vec![built(&hold, 1, 1), landed]].concat()
            })
        },
    },
    Plant {
        what: "a file's pages hold another commit than the program said",
        breaks: "stage",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let landed = S::StoreReceive {
                    hold: hold.clone(),
                    file: 1,
                    snapshot: true,
                    commit: Some(2),
                };
                [claim(&hold), vec![built(&hold, 1, 1), landed]].concat()
            })
        },
    },
    Plant {
        what: "a file's pages cannot be read",
        breaks: "stage",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let landed = S::StoreReceive {
                    hold: hold.clone(),
                    file: 1,
                    snapshot: true,
                    commit: None,
                };
                [claim(&hold), vec![built(&hold, 1, 1), landed]].concat()
            })
        },
    },
    Plant {
        what: "the store holds file 3 and neither file 1 nor file 2",
        breaks: "G-POS",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let steps = vec![
                    built(&hold, 1, 1),
                    built(&hold, 2, 2),
                    built(&hold, 3, 3),
                    stored(&hold, 3),
                ];
                [claim(&hold), steps].concat()
            })
        },
    },
    Plant {
        what: "the store fills a position twice",
        breaks: "G-POS",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [
                    claim(&hold),
                    vec![built(&hold, 1, 1), stored(&hold, 1), stored(&hold, 1)],
                ]
                .concat()
            })
        },
    },
    // ---- What the program says of the store ----
    Plant {
        what: "the program says a file is stored that is only built",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let says = S::Durable {
                    hold: hold.clone(),
                    file: 1,
                };
                [claim(&hold), vec![built(&hold, 1, 1), says]].concat()
            })
        },
    },
    Plant {
        what: "the program says more files are stored than are",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let says = S::Durable {
                    hold: hold.clone(),
                    file: 2,
                };
                [ready(&hold), vec![built(&hold, 2, 2), says]].concat()
            })
        },
    },
    // ---- Tying an outcome to a file: G-ACK ----
    Plant {
        what: "a file is named for a ticket that never was",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [ready(&hold), vec![in_file(&hold, NEVER, 1)]].concat()
            })
        },
    },
    Plant {
        what: "a second file is named for one ticket",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [waiting(&hold, &[]), vec![built(&hold, 2, 2), in_file(&hold, NEVER, 2)]].concat()
            })
        },
    },
    Plant {
        what: "an outcome names file 0, with nothing built",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [
                    serving(&hold),
                    ran(&hold, NEVER, 0, &[]),
                    vec![in_file(&hold, NEVER, 0)],
                ]
                .concat()
            })
        },
    },
    Plant {
        what: "an outcome names a file older than its own commit",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [
                    ready(&hold),
                    vec![built(&hold, 2, 2)],
                    ran(&hold, NEVER, 2, &[]),
                    vec![in_file(&hold, NEVER, 1)],
                ]
                .concat()
            })
        },
    },
    Plant {
        what: "an outcome names a file not built yet",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [ready(&hold), ran(&hold, NEVER, 1, &[]), vec![in_file(&hold, NEVER, 2)]].concat()
            })
        },
    },
    // ---- The read: what it can find ----
    Plant {
        what: "a read finds another record than the store holds",
        breaks: "G-RECHECK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [claim(&hold), vec![reads(&hold, record_of(&z(me, 2)))]].concat()
            })
        },
    },
    Plant {
        what: "a read finds nothing where the store holds a record",
        breaks: "G-RECHECK",
        steps: |step| {
            on_a_claim(step, |me| {
                let finds_nothing = S::ReadEpochRecord {
                    read: read_by(me),
                    actor: ZZ.to_owned(),
                    found: None,
                };
                [claim(&z(me, 1)), vec![finds_nothing]].concat()
            })
        },
    },
    // ---- The check: G-RECHECK ----
    Plant {
        what: "an outcome is let go with no read of the epoch record",
        breaks: "G-RECHECK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [waiting(&hold, &[]), vec![lets_go(&hold, &[NEVER])]].concat()
            })
        },
    },
    Plant {
        what: "the check rests on a read another node made",
        breaks: "G-RECHECK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let elsewhere = read_by(other(me));
                let read = S::ReadEpochRecord {
                    read: elsewhere,
                    actor: ZZ.to_owned(),
                    found: Some(record_of(&hold)),
                };
                let check = S::Recheck {
                    hold: hold.clone(),
                    read: elsewhere,
                    tickets: vec![NEVER],
                };
                [waiting(&hold, &[]), vec![read, check]].concat()
            })
        },
    },
    Plant {
        what: "a replaced holder is let go on another actor's record",
        breaks: "G-RECHECK",
        steps: |step| {
            on_a_claim(step, |me| {
                let (hold, sibling) = (z(me, 1), of(YY, me, 1));
                [
                    waiting(&hold, &[]),
                    claim(&sibling),
                    claim(&z(other(me), 2)),
                    vec![reads_own(&sibling), lets_go(&hold, &[NEVER])],
                ]
                .concat()
            })
        },
    },
    // C-11's own plant, in the program: the ownership check is dropped from the reply step.
    Plant {
        what: "a replaced holder's outcome is let go",
        breaks: "G-RECHECK",
        steps: |step| {
            on_a_claim(step, |me| {
                let (hold, later) = (z(me, 1), z(other(me), 2));
                [
                    waiting(&hold, &[]),
                    claim(&later),
                    vec![reads(&hold, record_of(&later)), lets_go(&hold, &[NEVER])],
                ]
                .concat()
            })
        },
    },
    Plant {
        what: "a check finds this node, under another epoch",
        breaks: "G-RECHECK",
        steps: |step| {
            on_a_claim(step, |me| {
                let (hold, later) = (z(me, 1), z(me, 2));
                let steps = vec![
                    written(&later),
                    reads(&hold, record_of(&later)),
                    lets_go(&hold, &[NEVER]),
                ];
                [waiting(&hold, &[]), steps].concat()
            })
        },
    },
    Plant {
        what: "a check finds this epoch, naming no owner",
        breaks: "G-RECHECK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let handed_off = EpochRecord { owner: None, epoch: 1 };
                let steps = vec![written_no_owner(1), reads(&hold, handed_off), lets_go(&hold, &[NEVER])];
                [waiting(&hold, &[]), steps].concat()
            })
        },
    },
    Plant {
        what: "a dead hold lets an outcome go",
        breaks: "G-RECHECK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [
                    waiting(&hold, &[]),
                    vec![reads_own(&hold), dies(&hold), lets_go(&hold, &[NEVER])],
                ]
                .concat()
            })
        },
    },
    Plant {
        what: "a node that let the actor go lets an outcome go",
        breaks: "G-RECHECK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let steps = vec![
                    reads_own(&hold),
                    lets_actor_go(&hold, LetGo::Lost),
                    lets_go(&hold, &[NEVER]),
                ];
                [waiting(&hold, &[]), steps].concat()
            })
        },
    },
    Plant {
        what: "a check lets nothing go",
        breaks: "G-RECHECK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [serving(&hold), vec![reads_own(&hold), lets_go(&hold, &[])]].concat()
            })
        },
    },
    Plant {
        what: "an outcome is let go that never waited",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [serving(&hold), vec![reads_own(&hold), lets_go(&hold, &[NEVER])]].concat()
            })
        },
    },
    Plant {
        what: "an outcome is let go with no file named",
        breaks: "G-RECHECK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [
                    ready(&hold),
                    ran(&hold, NEVER, 1, &[]),
                    vec![reads_own(&hold), lets_go(&hold, &[NEVER])],
                ]
                .concat()
            })
        },
    },
    Plant {
        what: "an outcome is let go before its file is stored",
        breaks: "G-RECHECK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [
                    ready(&hold),
                    vec![built(&hold, 2, 2)],
                    ran(&hold, NEVER, 2, &[]),
                    vec![in_file(&hold, NEVER, 2), reads_own(&hold), lets_go(&hold, &[NEVER])],
                ]
                .concat()
            })
        },
    },
    Plant {
        what: "an outcome is let go on a read that came before its file was stored",
        breaks: "G-RECHECK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [
                    ready(&hold),
                    vec![built(&hold, 2, 2)],
                    ran(&hold, NEVER, 2, &[]),
                    vec![
                        in_file(&hold, NEVER, 2),
                        reads_own(&hold),
                        stored(&hold, 2),
                        lets_go(&hold, &[NEVER]),
                    ],
                ]
                .concat()
            })
        },
    },
    Plant {
        what: "one read carries two checks",
        breaks: "G-RECHECK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [
                    waiting(&hold, &[]),
                    ran(&hold, NEVER + 1, 1, &[]),
                    vec![
                        in_file(&hold, NEVER + 1, 1),
                        reads_own(&hold),
                        lets_go(&hold, &[NEVER]),
                        lets_go(&hold, &[NEVER + 1]),
                    ],
                ]
                .concat()
            })
        },
    },
    // ---- An answer: G-ACK ----
    Plant {
        what: "an answer leaves with no record behind it",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [serving(&hold), vec![answers(&hold, WORDS)]].concat()
            })
        },
    },
    Plant {
        what: "an answer leaves before its record passes the check",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [waiting(&hold, &[]), vec![answers(&hold, WORDS)]].concat()
            })
        },
    },
    Plant {
        what: "an answer leaves twice",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [passed(&hold, &[]), vec![answers(&hold, WORDS), answers(&hold, WORDS)]].concat()
            })
        },
    },
    Plant {
        what: "an answer leaves a transition after its check",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [passed(&hold, &[]), vec![S::Transition, answers(&hold, WORDS)]].concat()
            })
        },
    },
    Plant {
        what: "an answer leaves from a dead node",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [passed(&hold, &[]), vec![dies(&hold), answers(&hold, WORDS)]].concat()
            })
        },
    },
    Plant {
        what: "an answer leaves after the node let the actor go and another took it",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [
                    passed(&hold, &[]),
                    claim(&z(other(me), 2)),
                    vec![lets_actor_go(&hold, LetGo::Lost), answers(&hold, WORDS)],
                ]
                .concat()
            })
        },
    },
    // ---- A message: G-CONFIRMED ----
    Plant {
        what: "a message leaves with no record behind it",
        breaks: "G-CONFIRMED",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [serving(&hold), vec![leaves(&hold, message())]].concat()
            })
        },
    },
    Plant {
        what: "a message leaves before its record passes the check",
        breaks: "G-CONFIRMED",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [waiting(&hold, &[message()]), vec![leaves(&hold, message())]].concat()
            })
        },
    },
    Plant {
        what: "a message leaves on another record's check",
        breaks: "G-CONFIRMED",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [
                    waiting(&hold, &[]),
                    ran(&hold, NEVER + 1, 1, &[message()]),
                    vec![reads_own(&hold), lets_go(&hold, &[NEVER]), leaves(&hold, message())],
                ]
                .concat()
            })
        },
    },
    Plant {
        what: "a message leaves twice",
        breaks: "G-CONFIRMED",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [
                    passed(&hold, &[message()]),
                    vec![leaves(&hold, message()), leaves(&hold, message())],
                ]
                .concat()
            })
        },
    },
    Plant {
        what: "a message leaves a transition after its check",
        breaks: "G-CONFIRMED",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [
                    passed(&hold, &[message()]),
                    vec![S::Transition, leaves(&hold, message())],
                ]
                .concat()
            })
        },
    },
    Plant {
        what: "a message leaves from a dead node",
        breaks: "G-CONFIRMED",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [passed(&hold, &[message()]), vec![dies(&hold), leaves(&hold, message())]].concat()
            })
        },
    },
    Plant {
        what: "a message leaves from a node that let the actor go",
        breaks: "G-CONFIRMED",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [
                    passed(&hold, &[message()]),
                    vec![lets_actor_go(&hold, LetGo::Lost), leaves(&hold, message())],
                ]
                .concat()
            })
        },
    },
    Plant {
        what: "another message than the record's leaves",
        breaks: "G-CONFIRMED",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let another = Sent {
                    to: "elsewhere".to_owned(),
                    id: NEVER + 1,
                };
                [passed(&hold, &[message()]), vec![leaves(&hold, another)]].concat()
            })
        },
    },
    Plant {
        what: "a message leaves for an actor whose record did not send it",
        breaks: "G-CONFIRMED",
        steps: |step| {
            on_a_claim(step, |me| {
                [passed(&z(me, 1), &[message()]), vec![leaves(&of(YY, me, 1), message())]].concat()
            })
        },
    },
    // ---- What a caller hears: G-ACK ----
    Plant {
        what: "an answer goes on the wire when no answer passed a check",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [serving(&hold), vec![on_the_wire(&hold, NEVER, WORDS)]].concat()
            })
        },
    },
    Plant {
        what: "a caller hears a reply when no answer passed a check",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                [serving(&hold), vec![caller_hears(&hold, WORDS, Heard::Here)]].concat()
            })
        },
    },
    Plant {
        what: "a caller hears other words than the answer that passed",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let steps = vec![answers(&hold, WORDS), caller_hears(&hold, OTHER_WORDS, Heard::Here)];
                [passed(&hold, &[]), steps].concat()
            })
        },
    },
    Plant {
        what: "the wire carries other words than the answer that passed",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let steps = vec![answers(&hold, WORDS), on_the_wire(&hold, NEVER, OTHER_WORDS)];
                [passed(&hold, &[]), steps].concat()
            })
        },
    },
    Plant {
        what: "one answer is told twice",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let steps = vec![
                    answers(&hold, WORDS),
                    on_the_wire(&hold, NEVER, WORDS),
                    on_the_wire(&hold, NEVER + 1, WORDS),
                ];
                [passed(&hold, &[]), steps].concat()
            })
        },
    },
    Plant {
        what: "a caller is told a transition after the answer passed",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let steps = vec![
                    answers(&hold, WORDS),
                    S::Transition,
                    caller_hears(&hold, WORDS, Heard::Here),
                ];
                [passed(&hold, &[]), steps].concat()
            })
        },
    },
    Plant {
        what: "a dead node tells a caller",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let steps = vec![
                    answers(&hold, WORDS),
                    dies(&hold),
                    caller_hears(&hold, WORDS, Heard::Here),
                ];
                [passed(&hold, &[]), steps].concat()
            })
        },
    },
    Plant {
        what: "a node that let the actor go tells a caller",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let steps = vec![
                    answers(&hold, WORDS),
                    lets_actor_go(&hold, LetGo::Lost),
                    caller_hears(&hold, WORDS, Heard::Here),
                ];
                [passed(&hold, &[]), steps].concat()
            })
        },
    },
    Plant {
        what: "a caller hears from a stream that carried nothing",
        breaks: "G-ACK",
        steps: |step| on_a_claim(step, |me| vec![caller_hears(&z(me, 1), WORDS, Heard::Wire(NEVER))]),
    },
    Plant {
        what: "a caller hears other words than the stream carried",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let steps = vec![
                    answers(&hold, WORDS),
                    on_the_wire(&hold, NEVER, WORDS),
                    caller_hears(&hold, OTHER_WORDS, Heard::Wire(NEVER)),
                ];
                [passed(&hold, &[]), steps].concat()
            })
        },
    },
    Plant {
        what: "a stream's one answer is heard twice",
        breaks: "G-ACK",
        steps: |step| {
            on_a_claim(step, |me| {
                let hold = z(me, 1);
                let steps = vec![
                    answers(&hold, WORDS),
                    on_the_wire(&hold, NEVER, WORDS),
                    caller_hears(&hold, WORDS, Heard::Wire(NEVER)),
                    caller_hears(&hold, WORDS, Heard::Wire(NEVER)),
                ];
                [passed(&hold, &[]), steps].concat()
            })
        },
    },
];

pub fn run(seed: u64) -> Ending {
    every_plant_caught(PLANTS, seed)
}
