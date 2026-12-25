//! Each rule of the `Timers` core, driven with no database. Every request is answered by hand, so
//! a test can place a lost, late or failed answer exactly.
use temperd_ownership::store::{Condition, Operation, Response};
use temperd_ownership::{Activation, Now, Process, RequestId};
use temperd_timers::core::ScannerRecord;
use temperd_timers::names::{self, EntryName, MAX_DEADLINE_MS, SCANNER_KEY};
use temperd_timers::{Config, Effect, Event, TimerChange, Timers};

const MINUTE: u64 = 60_000;
/// 2026-11-28 09:00 UTC.
const NINE: u64 = 1_795_856_400_000;
const ME: Process = Process { node: 1, boot: 1 };
const THEM: Process = Process { node: 2, boot: 1 };

fn activation(epoch: u64) -> Activation {
    Activation {
        actor: "account-42".into(),
        holder: ME,
        epoch,
    }
}

fn key(minute_ms: u64, epoch: u64, sequence: u64) -> String {
    names::entry_key(&EntryName {
        minute_ms,
        actor: "account-42".into(),
        epoch,
        sequence,
    })
}

fn other_key(actor: &str, minute_ms: u64) -> String {
    names::entry_key(&EntryName {
        minute_ms,
        actor: actor.into(),
        epoch: 1,
        sequence: 1,
    })
}

fn change(earliest_ms: Option<u64>, current: Option<&str>) -> TimerChange {
    TimerChange {
        earliest_ms,
        current: current.map(String::from),
    }
}

/// A core with its clocks, so a test reads as a schedule. Both clocks start at 09:00, and the wall
/// clock's value is used for the monotonic one to keep the arithmetic readable.
struct Rig {
    core: Timers,
    now: u64,
}

impl Rig {
    fn new() -> Self {
        Self::with(Config::default())
    }
    fn with(config: Config) -> Self {
        Self {
            core: Timers::new(config, ME),
            now: NINE - 60 * MINUTE,
        }
    }
    fn clock(&self) -> Now {
        Now {
            wall_ms: self.now,
            mono_ms: self.now,
        }
    }
    fn step(&mut self, event: Event) -> Vec<Effect> {
        self.core.step(self.clock(), event)
    }
    fn at(&mut self, ms: u64) -> Vec<Effect> {
        self.now = ms;
        self.step(Event::Timer)
    }
    /// A live node that lost the election, so a test sees only the actor's effects.
    fn live() -> Self {
        let mut r = Self::new();
        let read = sends(&r.step(Event::LeaseReady))[0].0;
        let record = ScannerRecord {
            holder: THEM,
            expires_ms: u64::MAX,
        };
        let found = Response::Found {
            etag: "\"t\"".into(),
            bytes: serde_json::to_vec(&record).unwrap(),
        };
        assert!(r.answer(read, found).is_empty());
        r
    }
    /// A node that has won the election, with its first listing answered as empty.
    fn scanner() -> Self {
        let mut r = Self::new();
        r.win();
        r
    }
    fn win(&mut self) {
        let read = sends(&self.step(Event::LeaseReady))[0].0;
        let write = sends(&self.answer(read, Response::Missing))[0].0;
        let list = sends(&self.answer(
            write,
            Response::Stored {
                etag: "\"t\"".into(),
            },
        ))[0]
            .0;
        let none = self.answer(
            list,
            Response::Listed {
                keys: vec![],
                next: None,
            },
        );
        assert!(none.is_empty());
    }
    fn answer(&mut self, id: RequestId, response: Response) -> Vec<Effect> {
        self.step(Event::Completed { id, response })
    }
    fn load(&mut self, epoch: u64, earliest: Option<u64>, current: Option<&str>) -> Vec<Effect> {
        self.step(Event::Loaded {
            activation: activation(epoch),
            change: change(earliest, current),
        })
    }
    fn plan(
        &mut self,
        work: u64,
        epoch: u64,
        earliest: Option<u64>,
        current: Option<&str>,
    ) -> Vec<Effect> {
        self.step(Event::Plan {
            work,
            activation: activation(epoch),
            change: change(earliest, current),
            moving: false,
        })
    }
    fn commit(&mut self, epoch: u64, earliest: Option<u64>, current: Option<&str>) -> Vec<Effect> {
        self.step(Event::Committed {
            activation: activation(epoch),
            change: change(earliest, current),
        })
    }
}

fn sends(effects: &[Effect]) -> Vec<(RequestId, Operation)> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Send(id, op) => Some((*id, op.clone())),
            _ => None,
        })
        .collect()
}

fn stored() -> Response {
    Response::Stored {
        etag: "\"e\"".into(),
    }
}

fn failed() -> Response {
    Response::Failed("unknown".into())
}

fn wakes(effects: &[Effect]) -> Vec<String> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Wake { entry, .. } => Some(entry.clone()),
            _ => None,
        })
        .collect()
}

fn listing(keys: &[String]) -> Response {
    Response::Listed {
        keys: keys.to_vec(),
        next: None,
    }
}

fn planned(effects: &[Effect]) -> &Effect {
    effects
        .iter()
        .find(|e| matches!(e, Effect::Planned { .. }))
        .expect("a finished run gets a plan")
}

// ---- What a finished run does about its entry ----

#[test]
fn a_first_timer_stores_a_new_entry_before_the_commit() {
    let mut r = Rig::live();
    r.load(7, None, None);
    let effects = r.plan(1, 7, Some(NINE), None);
    let name = key(NINE, 7, 1);
    assert_eq!(
        planned(&effects),
        &Effect::Planned {
            work: 1,
            current: Some(Some(name.clone())),
            retire: vec![],
            wait: true,
        }
    );
    let requests = sends(&effects);
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].1,
        Operation::put(name, Condition::Absent, vec![]),
        "an entry is an empty object, written only if absent"
    );
}

#[test]
fn an_entry_rounds_its_minute_down() {
    let mut r = Rig::live();
    r.load(7, None, None);
    let effects = r.plan(1, 7, Some(NINE + 59_999), None);
    assert_eq!(sends(&effects)[0].1.key(), key(NINE, 7, 1));
}

#[test]
fn an_earlier_minute_gets_a_new_entry_and_retires_the_old_one() {
    let mut r = Rig::live();
    let old = key(NINE, 7, 1);
    r.load(7, Some(NINE), Some(&old));
    let effects = r.plan(2, 7, Some(NINE - MINUTE), Some(&old));
    let Effect::Planned {
        current,
        retire,
        wait,
        ..
    } = planned(&effects)
    else {
        unreachable!();
    };
    assert_eq!(current, &Some(Some(key(NINE - MINUTE, 7, 1))));
    assert_eq!(retire, &vec![old]);
    assert!(wait);
}

#[test]
fn an_earlier_deadline_in_the_same_minute_writes_nothing() {
    let mut r = Rig::live();
    let old = key(NINE, 7, 1);
    r.load(7, Some(NINE + 30_000), Some(&old));
    let effects = r.plan(2, 7, Some(NINE + 1), Some(&old));
    assert_eq!(
        effects,
        vec![Effect::Planned {
            work: 2,
            current: None,
            retire: vec![],
            wait: false,
        }]
    );
}

#[test]
fn a_later_deadline_writes_nothing() {
    let mut r = Rig::live();
    let old = key(NINE, 7, 1);
    r.load(7, Some(NINE), Some(&old));
    let effects = r.plan(2, 7, Some(NINE + 10 * MINUTE), Some(&old));
    assert_eq!(
        effects,
        vec![Effect::Planned {
            work: 2,
            current: None,
            retire: vec![],
            wait: false,
        }]
    );
}

#[test]
fn cancelling_the_last_timer_clears_the_entry_with_no_wait() {
    let mut r = Rig::live();
    let old = key(NINE, 7, 1);
    r.load(7, Some(NINE), Some(&old));
    let effects = r.plan(2, 7, None, Some(&old));
    assert_eq!(
        effects,
        vec![Effect::Planned {
            work: 2,
            current: Some(None),
            retire: vec![old],
            wait: false,
        }],
        "the delete waits for the ticket, so nothing goes out now"
    );
}

#[test]
fn a_run_with_no_timers_and_no_entry_changes_nothing() {
    let mut r = Rig::live();
    r.load(7, None, None);
    assert_eq!(
        r.plan(2, 7, None, None),
        vec![Effect::Planned {
            work: 2,
            current: None,
            retire: vec![],
            wait: false,
        }]
    );
}

#[test]
fn a_reconcile_always_moves_the_entry() {
    let mut r = Rig::live();
    let old = key(NINE, 7, 1);
    r.load(7, Some(NINE + 5 * MINUTE), Some(&old));
    let effects = r.step(Event::Plan {
        work: 2,
        activation: activation(7),
        change: change(Some(NINE + 5 * MINUTE), Some(&old)),
        moving: true,
    });
    let new = key(NINE + 5 * MINUTE, 7, 1);
    assert_eq!(
        planned(&effects),
        &Effect::Planned {
            work: 2,
            current: Some(Some(new.clone())),
            retire: vec![old],
            wait: true,
        }
    );
    assert_eq!(sends(&effects)[0].1.key(), new);
}

#[test]
fn a_run_of_an_actor_that_left_this_node_fails() {
    let mut r = Rig::live();
    assert_eq!(
        r.plan(2, 7, Some(NINE), None),
        vec![Effect::EntryFailed { work: 2 }]
    );
    r.load(8, None, None);
    assert_eq!(
        r.plan(3, 7, Some(NINE), None),
        vec![Effect::EntryFailed { work: 3 }],
        "an older activation's run must not write entries"
    );
}

#[test]
fn a_current_name_that_does_not_parse_covers_nothing() {
    let mut r = Rig::live();
    r.load(7, Some(NINE), Some("not a key"));
    let effects = r.plan(2, 7, Some(NINE), Some("not a key"));
    let Effect::Planned {
        current,
        retire,
        wait,
        ..
    } = planned(&effects)
    else {
        unreachable!();
    };
    assert_eq!(current, &Some(Some(key(NINE, 7, 1))));
    assert_eq!(retire, &vec!["not a key".to_string()]);
    assert!(wait);
}

#[test]
fn a_deadline_past_the_year_9999_keeps_key_order() {
    let mut r = Rig::live();
    r.load(7, None, None);
    let effects = r.plan(2, 7, Some(u64::MAX), None);
    let requests = sends(&effects);
    let name = names::parse_entry_key(requests[0].1.key()).expect("the key must parse");
    assert_eq!(name.minute_ms, names::minute_of(MAX_DEADLINE_MS));
}

// ---- Entry responses ----

#[test]
fn stored_and_conflict_both_mean_the_entry_is_in_the_bucket() {
    let mut r = Rig::live();
    r.load(7, None, None);
    let id = sends(&r.plan(1, 7, Some(NINE), None))[0].0;
    assert_eq!(
        r.answer(id, stored()),
        vec![Effect::EntryStored { work: 1 }]
    );
    let id = sends(&r.plan(2, 7, Some(NINE - MINUTE), None))[0].0;
    assert_eq!(
        r.answer(id, Response::Conflict),
        vec![Effect::EntryStored { work: 2 }],
        "names do not repeat, so a conflict means an earlier send landed"
    );
}

#[test]
fn an_unknown_outcome_sends_the_same_entry_again_until_the_limit() {
    let mut r = Rig::live();
    r.load(7, None, None);
    let start = r.now;
    let first = sends(&r.plan(1, 7, Some(NINE), None));
    assert!(r.answer(first[0].0, failed()).is_empty());
    let again = sends(&r.at(start + 250));
    assert_eq!(again.len(), 1);
    assert_ne!(again[0].0, first[0].0, "each send is its own request");
    assert_eq!(again[0].1, first[0].1, "the name stays the same");
    // A request with no answer has an unknown outcome once its time is up.
    let silent = r.at(start + 250 + 2_000);
    assert!(sends(&silent).is_empty(), "the resend waits for its turn");
    let third = sends(&r.at(start + 250 + 2_000 + 250));
    assert_eq!(third[0].1, first[0].1);
    assert_eq!(
        r.answer(third[0].0, stored()),
        vec![Effect::EntryStored { work: 1 }]
    );
}

#[test]
fn an_entry_that_keeps_failing_fails_its_run_at_the_limit() {
    let mut r = Rig::with(Config {
        entry_limit_ms: 1_000,
        ..Config::default()
    });
    let read = sends(&r.step(Event::LeaseReady))[0].0;
    assert!(!sends(&r.answer(read, Response::Missing)).is_empty());
    r.load(7, None, None);
    let start = r.now;
    let mut id = sends(&r.plan(1, 7, Some(NINE), None))[0].0;
    let mut waited = 0;
    loop {
        let effects = r.answer(id, failed());
        if effects.contains(&Effect::EntryFailed { work: 1 }) {
            break;
        }
        assert!(effects.is_empty());
        waited += 250;
        assert!(waited <= 1_000, "the run must fail at its limit");
        let next = r.at(start + waited);
        id = sends(&next)
            .iter()
            .find(|(_, op)| op.key() != SCANNER_KEY && op.key().starts_with("wake/2026"))
            .expect("the same entry goes out again")
            .0;
    }
    assert_eq!(r.now, start + 1_000);
}

#[test]
fn a_409_that_does_not_end_fails_the_run_at_the_limit_and_never_counts_as_stored() {
    let mut r = Rig::with(Config {
        entry_limit_ms: 1_000,
        ..Config::default()
    });
    let read = sends(&r.step(Event::LeaseReady))[0].0;
    assert!(!sends(&r.answer(read, Response::Missing)).is_empty());
    r.load(7, None, None);
    let start = r.now;
    let (mut id, entry) = sends(&r.plan(1, 7, Some(NINE), None))[0].clone();
    let mut waited = 0;
    loop {
        let effects = r.answer(id, Response::Contended);
        assert!(
            !effects.contains(&Effect::EntryStored { work: 1 }),
            "the caller would hear Ok with no entry"
        );
        if effects.contains(&Effect::EntryFailed { work: 1 }) {
            break;
        }
        assert!(effects.is_empty());
        waited += 250;
        assert!(waited <= 1_000, "the run must fail at its limit");
        let next = r.at(start + waited);
        let again = sends(&next)
            .into_iter()
            .find(|(_, op)| op.key() == entry.key())
            .expect("the same entry goes out again");
        assert_eq!(again.1, entry, "the name stays the same");
        id = again.0;
    }
    assert_eq!(r.now, start + 1_000);
}

#[test]
fn one_409_then_stored_stores_the_entry() {
    let mut r = Rig::live();
    r.load(7, None, None);
    let start = r.now;
    let first = sends(&r.plan(1, 7, Some(NINE), None))[0].0;
    assert!(r.answer(first, Response::Contended).is_empty());
    let again = sends(&r.at(start + 250))[0].0;
    assert_eq!(
        r.answer(again, stored()),
        vec![Effect::EntryStored { work: 1 }]
    );
}

#[test]
fn a_resend_after_a_409_that_hears_a_conflict_counts_as_stored() {
    let mut r = Rig::live();
    r.load(7, None, None);
    let start = r.now;
    let first = sends(&r.plan(1, 7, Some(NINE), None))[0].0;
    assert!(r.answer(first, Response::Contended).is_empty());
    let again = sends(&r.at(start + 250))[0].0;
    assert_eq!(
        r.answer(again, Response::Conflict),
        vec![Effect::EntryStored { work: 1 }]
    );
}

#[test]
fn a_late_answer_to_an_earlier_send_changes_nothing() {
    let mut r = Rig::live();
    r.load(7, None, None);
    let start = r.now;
    let first = sends(&r.plan(1, 7, Some(NINE), None))[0].0;
    r.at(start + 2_000);
    let second = sends(&r.at(start + 2_250))[0].0;
    assert!(r.answer(first, stored()).is_empty());
    assert_eq!(
        r.answer(second, Response::Conflict),
        vec![Effect::EntryStored { work: 1 }]
    );
}

#[test]
fn a_rollback_deletes_the_name_it_took_at_once_and_stops_sending() {
    let mut r = Rig::live();
    r.load(7, None, None);
    let start = r.now;
    let put = sends(&r.plan(1, 7, Some(NINE), None))[0].0;
    let effects = r.step(Event::Abandoned {
        activation: activation(7),
        work: 1,
    });
    let requests = sends(&effects);
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].1, Operation::delete(key(NINE, 7, 1)));
    assert!(
        r.answer(put, stored()).is_empty(),
        "an answer after the rollback no longer matters"
    );
    assert!(sends(&r.at(start + 10_000)).is_empty(), "no more sends");
}

#[test]
fn a_rollback_with_no_name_deletes_nothing() {
    let mut r = Rig::live();
    let old = key(NINE, 7, 1);
    r.load(7, Some(NINE), Some(&old));
    r.plan(1, 7, Some(NINE), Some(&old));
    let effects = r.step(Event::Abandoned {
        activation: activation(7),
        work: 1,
    });
    assert!(effects.is_empty(), "the saved state names the old entry");
}

#[test]
fn a_rollback_of_another_run_keeps_the_name() {
    let mut r = Rig::live();
    r.load(7, None, None);
    r.plan(1, 7, Some(NINE), None);
    assert!(
        r.step(Event::Abandoned {
            activation: activation(7),
            work: 2,
        })
        .is_empty()
    );
}

#[test]
fn an_unload_stops_resending_and_leaves_the_entry_as_an_orphan() {
    let mut r = Rig::live();
    r.load(7, None, None);
    let start = r.now;
    let put = sends(&r.plan(1, 7, Some(NINE), None))[0].0;
    assert!(r.answer(put, failed()).is_empty());
    assert!(r.step(Event::Unloaded(activation(7))).is_empty());
    assert!(sends(&r.at(start + 10_000)).is_empty());
}

// ---- The sequence number ----

#[test]
fn a_sequence_starts_at_one_and_only_rises() {
    let mut r = Rig::live();
    r.load(7, None, None);
    let mut seen = vec![];
    for work in 1..=3 {
        let id = sends(&r.plan(work, 7, Some(NINE), None));
        seen.push(id[0].1.key().to_string());
        r.step(Event::Abandoned {
            activation: activation(7),
            work,
        });
    }
    assert_eq!(seen, [key(NINE, 7, 1), key(NINE, 7, 2), key(NINE, 7, 3)]);
}

#[test]
fn a_rebuild_keeps_the_sequence() {
    let mut r = Rig::live();
    r.load(7, None, None);
    r.plan(1, 7, Some(NINE), None);
    r.step(Event::Abandoned {
        activation: activation(7),
        work: 1,
    });
    r.load(7, None, None);
    assert_eq!(
        sends(&r.plan(2, 7, Some(NINE), None))[0].1.key(),
        key(NINE, 7, 2),
        "a name taken before the rebuild must not repeat"
    );
}

#[test]
fn a_new_activation_starts_over_under_its_own_epoch() {
    let mut r = Rig::live();
    r.load(7, None, None);
    r.plan(1, 7, Some(NINE), None);
    r.step(Event::Unloaded(activation(7)));
    r.load(8, None, None);
    assert_eq!(
        sends(&r.plan(2, 8, Some(NINE), None))[0].1.key(),
        key(NINE, 8, 1)
    );
}

// ---- Retiring ----

#[test]
fn a_retire_sends_one_delete_per_name_and_a_lost_one_is_not_repeated() {
    let mut r = Rig::live();
    let start = r.now;
    let effects = r.step(Event::Retire(vec![key(NINE, 7, 1), key(NINE, 7, 2)]));
    let requests = sends(&effects);
    assert_eq!(requests[0].1, Operation::delete(key(NINE, 7, 1)));
    assert_eq!(requests[1].1, Operation::delete(key(NINE, 7, 2)));
    assert!(r.answer(requests[0].0, failed()).is_empty());
    assert!(r.answer(requests[1].0, Response::Deleted).is_empty());
    assert!(sends(&r.at(start + 10_000)).is_empty());
}

#[test]
fn a_commit_alone_deletes_nothing() {
    let mut r = Rig::live();
    let old = key(NINE, 7, 1);
    r.load(7, Some(NINE), Some(&old));
    r.plan(1, 7, Some(NINE - MINUTE), Some(&old));
    let new = key(NINE - MINUTE, 7, 1);
    let effects = r.commit(7, Some(NINE - MINUTE), Some(&new));
    assert!(sends(&effects).is_empty(), "{effects:?}");
}

// ---- Noticing a due timer ----

#[test]
fn due_comes_at_the_deadline_and_not_before() {
    let mut r = Rig::live();
    r.load(7, Some(NINE), None);
    assert!(!r.at(NINE - 1).contains(&Effect::Due(activation(7))));
    assert!(r.at(NINE).contains(&Effect::Due(activation(7))));
    assert!(r.at(NINE + 1).contains(&Effect::Due(activation(7))));
}

#[test]
fn a_load_with_an_overdue_timer_is_due_at_once() {
    let mut r = Rig::live();
    r.now = NINE + MINUTE;
    let effects = r.load(8, Some(NINE), Some(&key(NINE, 7, 1)));
    assert_eq!(
        effects,
        vec![Effect::Due(activation(8))],
        "the entry still covers the deadline, so no reconcile"
    );
}

#[test]
fn a_commit_updates_the_earliest_deadline() {
    let mut r = Rig::live();
    r.load(7, Some(NINE), None);
    r.commit(7, Some(NINE + MINUTE), None);
    assert_eq!(r.core.earliest_ms("account-42"), Some(NINE + MINUTE));
    assert!(!r.at(NINE).contains(&Effect::Due(activation(7))));
    assert!(
        r.commit(7, Some(NINE), None)
            .contains(&Effect::Due(activation(7)))
    );
    r.commit(7, None, None);
    assert_eq!(r.core.earliest_ms("account-42"), None);
    assert!(!r.at(NINE + MINUTE).contains(&Effect::Due(activation(7))));
}

#[test]
fn a_run_that_finds_nothing_due_updates_the_earliest_deadline() {
    let mut r = Rig::live();
    r.load(7, Some(NINE), None);
    r.now = NINE;
    let effects = r.step(Event::Observed {
        activation: activation(7),
        change: change(Some(NINE + 30_000), None),
        moving: false,
    });
    assert!(effects.is_empty());
    assert_eq!(r.core.earliest_ms("account-42"), Some(NINE + 30_000));
}

#[test]
fn a_rollback_leaves_the_earliest_deadline_at_the_saved_value() {
    let mut r = Rig::live();
    r.load(7, Some(NINE), None);
    r.plan(1, 7, Some(NINE - MINUTE), None);
    r.step(Event::Abandoned {
        activation: activation(7),
        work: 1,
    });
    assert_eq!(r.core.earliest_ms("account-42"), Some(NINE));
    assert!(!r.at(NINE - MINUTE).contains(&Effect::Due(activation(7))));
}

#[test]
fn an_unloaded_actor_is_never_due_on_this_node() {
    let mut r = Rig::live();
    r.load(7, Some(NINE), None);
    r.step(Event::Unloaded(activation(7)));
    assert!(!r.at(NINE).contains(&Effect::Due(activation(7))));
}

#[test]
fn an_unload_of_an_older_activation_keeps_the_newer_one() {
    let mut r = Rig::live();
    r.load(8, Some(NINE), None);
    r.step(Event::Unloaded(activation(7)));
    assert!(r.at(NINE).contains(&Effect::Due(activation(8))));
}

#[test]
fn an_event_for_an_older_activation_changes_nothing() {
    let mut r = Rig::live();
    r.load(8, Some(NINE), None);
    r.commit(7, Some(NINE - MINUTE), None);
    assert_eq!(r.core.earliest_ms("account-42"), Some(NINE));
}

// ---- Reconcile ----

#[test]
fn reconcile_follows_a_load_a_commit_and_an_empty_run() {
    let current = key(NINE, 7, 1);
    let later = Some(NINE + 5 * MINUTE);
    // After a load.
    let mut r = Rig::live();
    r.now = NINE;
    assert_eq!(
        r.load(8, later, Some(&current)),
        vec![Effect::Reconcile(activation(8))]
    );
    // After a commit.
    let mut r = Rig::live();
    r.now = NINE - MINUTE;
    r.load(7, Some(NINE), Some(&current));
    r.now = NINE;
    assert_eq!(
        r.commit(7, later, Some(&current)),
        vec![Effect::Reconcile(activation(7))]
    );
    // After a run that found nothing due.
    let mut r = Rig::live();
    r.now = NINE - MINUTE;
    r.load(7, Some(NINE), Some(&current));
    r.now = NINE;
    assert_eq!(
        r.step(Event::Observed {
            activation: activation(7),
            change: change(later, Some(&current)),
            moving: false,
        }),
        vec![Effect::Reconcile(activation(7))]
    );
}

#[test]
fn a_covering_entry_whose_minute_has_not_come_stays() {
    let current = key(NINE, 7, 1);
    let mut r = Rig::live();
    r.now = NINE - 1;
    assert!(
        r.load(8, Some(NINE + 5 * MINUTE), Some(&current))
            .is_empty()
    );
}

#[test]
fn an_entry_in_the_deadlines_minute_stays() {
    let current = key(NINE, 7, 1);
    let mut r = Rig::live();
    r.now = NINE;
    assert!(r.load(8, Some(NINE + 30_000), Some(&current)).is_empty());
}

#[test]
fn a_move_to_another_node_writes_nothing() {
    let current = key(NINE, 7, 1);
    let mut r = Rig::live();
    r.now = NINE - 30 * MINUTE;
    let effects = r.load(9, Some(NINE), Some(&current));
    assert!(effects.is_empty(), "the key names no node: {effects:?}");
}

#[test]
fn one_reconcile_is_queued_at_a_time() {
    let current = key(NINE, 7, 1);
    let later = Some(NINE + 5 * MINUTE);
    let mut r = Rig::live();
    r.now = NINE;
    assert_eq!(
        r.load(8, later, Some(&current)),
        vec![Effect::Reconcile(activation(8))]
    );
    assert!(r.commit(8, later, Some(&current)).is_empty());
    assert_eq!(
        r.step(Event::WakeArrived {
            actor: "account-42".into(),
            entry: current.clone(),
        }),
        vec![Effect::WakeTaken("account-42".into())]
    );
    // Its run reaches the end and moves the entry. The next one can queue.
    r.step(Event::Plan {
        work: 5,
        activation: activation(8),
        change: change(later, Some(&current)),
        moving: true,
    });
    assert_eq!(
        r.commit(8, later, Some(&current)),
        vec![Effect::Reconcile(activation(8))]
    );
    // A run that tested again and found nothing to do also ends the wait.
    let effects = r.step(Event::Observed {
        activation: activation(8),
        change: change(later, Some(&current)),
        moving: true,
    });
    assert_eq!(effects, vec![Effect::Reconcile(activation(8))]);
}

#[test]
fn a_rebuild_queues_a_reconcile_again() {
    let current = key(NINE, 7, 1);
    let later = Some(NINE + 5 * MINUTE);
    let mut r = Rig::live();
    r.now = NINE;
    assert_eq!(
        r.load(8, later, Some(&current)),
        vec![Effect::Reconcile(activation(8))]
    );
    assert_eq!(
        r.load(8, later, Some(&current)),
        vec![Effect::Reconcile(activation(8))],
        "a rollback and rebuild lost the queued run, so it must be queued again"
    );
}

#[test]
fn the_run_start_test_matches_the_rule() {
    let current = key(NINE, 7, 1);
    let at = |wall_ms| Now {
        wall_ms,
        mono_ms: wall_ms,
    };
    let later = change(Some(NINE + MINUTE), Some(&current));
    assert!(Timers::needs_reconcile(&later, at(NINE)));
    assert!(!Timers::needs_reconcile(&later, at(NINE - 1)));
    let same = change(Some(NINE + 1), Some(&current));
    assert!(!Timers::needs_reconcile(&same, at(NINE)));
    let empty = change(None, Some(&current));
    assert!(!Timers::needs_reconcile(&empty, at(NINE)));
    assert!(!Timers::needs_reconcile(
        &change(Some(NINE), None),
        at(NINE)
    ));
}

// ---- A wake arrives ----

#[test]
fn a_wake_from_the_current_entry_applies_the_rules_and_repeats_change_nothing() {
    let current = key(NINE, 7, 1);
    let later = Some(NINE + 5 * MINUTE);
    let mut r = Rig::live();
    r.now = NINE - MINUTE;
    r.load(7, later, Some(&current));
    r.now = NINE;
    let wake = Event::WakeArrived {
        actor: "account-42".into(),
        entry: current,
    };
    assert_eq!(
        r.step(wake.clone()),
        vec![
            Effect::Reconcile(activation(7)),
            Effect::WakeTaken("account-42".into())
        ]
    );
    assert_eq!(r.step(wake), vec![Effect::WakeTaken("account-42".into())]);
}

#[test]
fn a_wake_from_a_due_current_entry_says_the_timer_is_due() {
    let current = key(NINE, 7, 1);
    let mut r = Rig::live();
    r.now = NINE - MINUTE;
    r.load(7, Some(NINE), Some(&current));
    r.now = NINE;
    let effects = r.step(Event::WakeArrived {
        actor: "account-42".into(),
        entry: current,
    });
    assert_eq!(
        effects,
        vec![
            Effect::Due(activation(7)),
            Effect::WakeTaken("account-42".into())
        ]
    );
}

#[test]
fn a_wake_from_any_other_entry_queues_a_cleanup() {
    let current = key(NINE, 7, 2);
    let orphan = key(NINE, 7, 1);
    let mut r = Rig::live();
    r.load(7, Some(NINE + MINUTE), Some(&current));
    assert_eq!(
        r.step(Event::WakeArrived {
            actor: "account-42".into(),
            entry: orphan.clone(),
        }),
        vec![
            Effect::Cleanup {
                activation: activation(7),
                entry: orphan,
            },
            Effect::WakeTaken("account-42".into()),
        ],
        "the run decides, because a commit naming this entry may be open"
    );
}

#[test]
fn a_wake_for_an_unloaded_actor_loads_it_and_then_applies_the_rules() {
    let current = key(NINE, 7, 1);
    let orphan = key(NINE, 6, 1);
    let mut r = Rig::live();
    r.now = NINE;
    let actor = || "account-42".to_string();
    let wake = |entry: &str| Event::WakeArrived {
        actor: actor(),
        entry: entry.into(),
    };
    assert_eq!(r.step(wake(&current)), vec![Effect::Load(actor())]);
    assert_eq!(r.step(wake(&orphan)), vec![Effect::Load(actor())]);
    assert_eq!(
        r.load(8, Some(NINE), Some(&current)),
        vec![
            Effect::Due(activation(8)),
            Effect::Due(activation(8)),
            Effect::WakeTaken("account-42".into()),
            Effect::Cleanup {
                activation: activation(8),
                entry: orphan,
            },
            Effect::WakeTaken("account-42".into()),
        ]
    );
}

#[test]
fn a_wake_before_the_lease_is_ready_says_it_was_dropped() {
    let mut r = Rig::new();
    let effects = r.step(Event::WakeArrived {
        actor: "account-42".into(),
        entry: key(NINE, 7, 1),
    });
    assert_eq!(effects, vec![Effect::WakeDropped("account-42".into())]);
}

#[test]
fn a_wake_that_reaches_a_loaded_actor_says_so() {
    let current = key(NINE, 7, 1);
    let mut r = Rig::live();
    r.load(7, Some(NINE + 600_000), Some(&current));
    let effects = r.step(Event::WakeArrived {
        actor: "account-42".into(),
        entry: current,
    });
    assert!(effects.contains(&Effect::WakeTaken("account-42".into())));
}

#[test]
fn a_refused_load_drops_the_wake() {
    let current = key(NINE, 7, 1);
    let mut r = Rig::live();
    r.now = NINE;
    r.step(Event::WakeArrived {
        actor: "account-42".into(),
        entry: current.clone(),
    });
    assert!(r.step(Event::LoadRefused("account-42".into())).is_empty());
    assert_eq!(
        r.load(8, Some(NINE), Some(&current)),
        vec![Effect::Due(activation(8))],
        "no wake is left over for the later load"
    );
}

// ---- The scan ----

#[test]
fn a_scan_lists_in_key_order_wakes_what_is_due_and_stops_at_the_first_key_not_due() {
    let mut r = Rig::scanner();
    r.now = NINE;
    let list = sends(&r.step(Event::ScanNow));
    assert_eq!(list[0].1, Operation::list("wake/", None));
    let keys = [
        other_key("a", NINE - MINUTE),
        other_key("b", NINE),
        other_key("c", NINE + MINUTE),
        other_key("d", NINE + 2 * MINUTE),
    ];
    let effects = r.answer(list[0].0, listing(&keys));
    assert_eq!(
        effects,
        vec![
            Effect::Wake {
                actor: "a".into(),
                entry: keys[0].clone()
            },
            Effect::Wake {
                actor: "b".into(),
                entry: keys[1].clone()
            },
        ]
    );
}

#[test]
fn a_scan_stops_at_a_later_page_only_when_it_needs_to() {
    let mut r = Rig::scanner();
    r.now = NINE;
    let first = sends(&r.step(Event::ScanNow))[0].0;
    let a = other_key("a", NINE - 2 * MINUTE);
    let b = other_key("b", NINE - MINUTE);
    let effects = r.answer(
        first,
        Response::Listed {
            keys: vec![a.clone()],
            next: Some(a.clone()),
        },
    );
    assert_eq!(wakes(&effects), vec![a.clone()]);
    let page = sends(&effects);
    assert_eq!(page[0].1, Operation::list("wake/", Some(a)));
    let c = other_key("c", NINE + MINUTE);
    let effects = r.answer(
        page[0].0,
        Response::Listed {
            keys: vec![b.clone(), c],
            next: Some("more".into()),
        },
    );
    assert_eq!(wakes(&effects), vec![b]);
    assert!(sends(&effects).is_empty(), "the rest are not due");
}

#[test]
fn a_scan_skips_what_does_not_parse() {
    let mut r = Rig::scanner();
    r.now = NINE;
    let list = sends(&r.step(Event::ScanNow))[0].0;
    let good = other_key("b", NINE);
    let effects = r.answer(
        list,
        listing(&["wake/garbage".into(), good.clone(), SCANNER_KEY.to_string()]),
    );
    assert_eq!(wakes(&effects), vec![good]);
}

#[test]
fn an_overdue_entry_is_found_however_old() {
    let mut r = Rig::scanner();
    r.now = NINE;
    let list = sends(&r.step(Event::ScanNow))[0].0;
    let old = other_key("old", 0);
    assert_eq!(
        wakes(&r.answer(list, listing(std::slice::from_ref(&old)))),
        vec![old]
    );
}

#[test]
fn the_scanner_lists_every_interval_and_a_failed_listing_waits_for_the_next() {
    let mut r = Rig::scanner();
    let start = r.now;
    // Renew on the way, so the record holds.
    let renew = |r: &mut Rig, at: u64| -> Vec<(RequestId, Operation)> {
        let effects = r.at(at);
        let mut listed = vec![];
        for (id, op) in sends(&effects) {
            if op.key() == SCANNER_KEY {
                let record = ScannerRecord {
                    holder: ME,
                    expires_ms: at + 1,
                };
                let bytes = serde_json::to_vec(&record).unwrap();
                let write = r.answer(
                    id,
                    Response::Found {
                        etag: "\"t\"".into(),
                        bytes,
                    },
                );
                let write = sends(&write)[0].0;
                assert!(r.answer(write, stored()).is_empty());
            } else {
                listed.push((id, op));
            }
        }
        listed
    };
    assert!(renew(&mut r, start + 20_000).is_empty());
    assert!(renew(&mut r, start + 40_000).is_empty());
    assert!(renew(&mut r, start + 59_999).is_empty());
    let listed = renew(&mut r, start + 60_000);
    assert_eq!(listed[0].1, Operation::list("wake/", None));
    assert!(r.answer(listed[0].0, failed()).is_empty());
    assert!(renew(&mut r, start + 80_000).is_empty());
    assert!(renew(&mut r, start + 100_000).is_empty());
    let listed = renew(&mut r, start + 120_000);
    assert_eq!(
        listed[0].1,
        Operation::list("wake/", None),
        "from the start"
    );
}

#[test]
fn a_node_that_is_not_the_scanner_does_not_list() {
    let mut r = Rig::live();
    for at in [0, 60_000, 120_000] {
        let effects = r.at(NINE + at);
        assert!(
            sends(&effects)
                .iter()
                .all(|(_, op)| op.key() == SCANNER_KEY),
            "{effects:?}"
        );
    }
}

#[test]
fn one_scan_sends_wakes_up_to_the_limit_and_later_scans_send_the_rest() {
    let mut r = Rig::with(Config {
        wake_limit: 2,
        ..Config::default()
    });
    r.win();
    r.now = NINE;
    let keys: Vec<String> = (0..5).map(|i| other_key(&format!("a{i}"), NINE)).collect();
    let list = sends(&r.step(Event::ScanNow))[0].0;
    let effects = r.answer(list, listing(&keys));
    assert_eq!(wakes(&effects), keys[..2]);
    // The first two wait for their backoff and do not count against the limit.
    let list = sends(&r.step(Event::ScanNow))[0].0;
    let effects = r.answer(list, listing(&keys));
    assert_eq!(wakes(&effects), keys[2..4]);
    let list = sends(&r.step(Event::ScanNow))[0].0;
    let effects = r.answer(list, listing(&keys));
    assert_eq!(wakes(&effects), keys[4..]);
}

#[test]
fn a_wake_that_never_left_goes_again_on_the_next_scan_and_one_that_left_waits() {
    let mut r = Rig::with(Config::default());
    r.win();
    let keys = [other_key("a", NINE), other_key("b", NINE)];
    r.now = NINE;
    let list = sends(&r.step(Event::ScanNow))[0].0;
    assert_eq!(wakes(&r.answer(list, listing(&keys))), keys);
    r.step(Event::WakeNotSent {
        entry: keys[1].clone(),
    });
    // The next scan, sooner than any backoff: the one that left waits, and the other goes.
    r.now = NINE + 1_000;
    let list = sends(&r.step(Event::ScanNow))[0].0;
    assert_eq!(
        wakes(&r.answer(list, listing(&keys))),
        vec![keys[1].clone()]
    );
    // From there it backs off as any wake that left does.
    r.now = NINE + 2_000;
    let list = sends(&r.step(Event::ScanNow))[0].0;
    assert!(wakes(&r.answer(list, listing(&keys))).is_empty());
}

#[test]
fn an_entry_found_again_backs_off_doubling_to_its_cap_and_does_not_count_against_the_limit() {
    let mut r = Rig::with(Config {
        wake_limit: 1,
        ..Config::default()
    });
    r.win();
    let start = NINE;
    let stuck = other_key("stuck", NINE);
    let scan = |r: &mut Rig, at: u64, keys: &[String]| -> Vec<String> {
        r.now = at;
        let list = sends(&r.step(Event::ScanNow))[0].0;
        wakes(&r.answer(list, listing(keys)))
    };
    let keys = [stuck.clone()];
    assert_eq!(scan(&mut r, start, &keys), keys);
    assert!(scan(&mut r, start + 59_999, &keys).is_empty());
    assert_eq!(scan(&mut r, start + 60_000, &keys), keys);
    // Now it waits 2 min, then 4, 8, and then stays at the 10 min cap.
    let mut at = start + 60_000;
    for wait in [120_000, 240_000, 480_000, 600_000, 600_000] {
        assert!(scan(&mut r, at + wait - 1, &keys).is_empty(), "{wait}");
        at += wait;
        assert_eq!(scan(&mut r, at, &keys), keys, "{wait}");
    }
    // It keeps its place in the listing, and a new entry after it still gets a wake at the limit.
    let fresh = other_key("zfresh", NINE);
    assert_eq!(
        scan(&mut r, at + 1, &[stuck.clone(), fresh.clone()]),
        vec![fresh.clone()]
    );
    at += 600_000;
    let extra = other_key("zzz", NINE);
    assert_eq!(
        scan(&mut r, at, &[stuck.clone(), fresh.clone(), extra.clone()]),
        vec![stuck, fresh, extra],
        "the two repeats are due and do not use up the one new wake"
    );
}

#[test]
fn a_failed_first_wake_retries_on_the_next_scan_even_when_that_listing_answers_faster() {
    let mut r = Rig::scanner();
    let start = r.now;
    let stuck = other_key("stuck", start);
    let renew_at = |r: &mut Rig, at: u64| -> Vec<(RequestId, Operation)> {
        let effects = r.at(at);
        let mut listed = vec![];
        for (id, op) in sends(&effects) {
            if op.key() == SCANNER_KEY {
                let record = ScannerRecord {
                    holder: ME,
                    expires_ms: at + 1,
                };
                let bytes = serde_json::to_vec(&record).unwrap();
                let write = r.answer(
                    id,
                    Response::Found {
                        etag: "\"t\"".into(),
                        bytes,
                    },
                );
                let write = sends(&write)[0].0;
                assert!(r.answer(write, stored()).is_empty());
            } else {
                listed.push((id, op));
            }
        }
        listed
    };
    let step_to_scan = |r: &mut Rig, from: u64, scan_at: u64| -> RequestId {
        let mut t = from + 20_000;
        while t < scan_at {
            assert!(renew_at(r, t).is_empty(), "no scan at {t}");
            t += 20_000;
        }
        let listed = renew_at(r, scan_at);
        assert_eq!(listed.len(), 1, "expected one scan at {scan_at}");
        listed[0].0
    };

    // Scan 1 starts at start + 60s and its listing answers 350 ms later (simulating bucket latency).
    let s1 = start + 60_000;
    let list1 = step_to_scan(&mut r, start, s1);
    r.now = s1 + 350;
    assert_eq!(
        wakes(&r.answer(list1, listing(std::slice::from_ref(&stuck)))),
        vec![stuck.clone()],
        "first scan sends the first wake"
    );

    // Scan 2 starts one scan period later (s1 + 60s) and its listing answers 300 ms sooner (50 ms).
    // The failed first wake must be retried on this scan, not skipped for a whole extra scan.
    let s2 = s1 + 60_000;
    let list2 = step_to_scan(&mut r, s1, s2);
    r.now = s2 + 50;
    assert_eq!(
        wakes(&r.answer(list2, listing(std::slice::from_ref(&stuck)))),
        vec![stuck.clone()],
        "failed first wake must retry on the next scan even when its listing answers faster"
    );

    // Repeated failures still back off exponentially (120s, 240s, 480s, capped at 600s) with no busy loop.
    let s3 = s2 + 60_000;
    let list3 = step_to_scan(&mut r, s2, s3);
    r.now = s3 + 50;
    assert!(
        wakes(&r.answer(list3, listing(std::slice::from_ref(&stuck)))).is_empty(),
        "second failure must back off to 120 s (skip scan 3)"
    );

    let s4 = s2 + 120_000;
    let list4 = step_to_scan(&mut r, s3, s4);
    r.now = s4 + 10;
    assert_eq!(
        wakes(&r.answer(list4, listing(std::slice::from_ref(&stuck)))),
        vec![stuck.clone()],
        "retry lands after 120 s even when listing answers faster"
    );

    for skip in 1..4 {
        let sk = s4 + skip * 60_000;
        let list = step_to_scan(&mut r, s4 + (skip - 1) * 60_000, sk);
        r.now = sk + 10;
        assert!(
            wakes(&r.answer(list, listing(std::slice::from_ref(&stuck)))).is_empty(),
            "must stay backed off during 240 s wait (skip {skip})"
        );
    }
    let s8 = s4 + 240_000;
    let list8 = step_to_scan(&mut r, s4 + 180_000, s8);
    r.now = s8 + 5;
    assert_eq!(
        wakes(&r.answer(list8, listing(std::slice::from_ref(&stuck)))),
        vec![stuck],
        "retry lands after 240 s"
    );
    assert!(r.core.validate().is_ok());
}

#[test]
fn a_listing_past_its_scan_period_does_not_immediately_rewake() {
    let mut r = Rig::scanner();
    let start = r.now;
    let stuck = other_key("stuck", start);
    let list1 = sends(&r.step(Event::ScanNow))[0].0;
    // The listing takes 65 s, past its 60 s scan period, so the next scan is due at once.
    r.now = start + 65_000;
    assert_eq!(
        wakes(&r.answer(list1, listing(std::slice::from_ref(&stuck)))),
        vec![stuck.clone()]
    );
    // An immediate next scan 10 ms later must not re-wake an entry that was just woken.
    let list2 = sends(&r.step(Event::ScanNow))[0].0;
    r.now = start + 65_010;
    assert!(
        wakes(&r.answer(list2, listing(std::slice::from_ref(&stuck)))).is_empty(),
        "an entry just woken by a slow listing must not immediately re-wake"
    );
    // One full scan period later (125 s), it retries.
    r.now = start + 125_000;
    let list3 = sends(&r.step(Event::ScanNow))[0].0;
    r.now = start + 125_005;
    assert_eq!(
        wakes(&r.answer(list3, listing(std::slice::from_ref(&stuck)))),
        vec![stuck]
    );
    assert!(r.core.validate().is_ok());
}

#[test]
fn an_entry_gone_from_the_bucket_is_forgotten() {
    let mut r = Rig::scanner();
    r.now = NINE;
    let a = other_key("a", NINE);
    let b = other_key("b", NINE);
    let list = sends(&r.step(Event::ScanNow))[0].0;
    r.answer(list, listing(&[a.clone(), b.clone()]));
    let list = sends(&r.step(Event::ScanNow))[0].0;
    assert!(wakes(&r.answer(list, listing(&[b]))).is_empty());
    // a was missing from that listing, so if it appears again it is new.
    let list = sends(&r.step(Event::ScanNow))[0].0;
    assert_eq!(
        wakes(&r.answer(list, listing(std::slice::from_ref(&a)))),
        vec![a]
    );
}

// ---- The election ----

#[test]
fn a_missing_record_is_created_and_the_winner_scans_at_once() {
    let mut r = Rig::new();
    let read = sends(&r.step(Event::LeaseReady));
    assert_eq!(read[0].1, Operation::get(SCANNER_KEY));
    assert!(!r.core.is_scanner(r.clock()));
    let write = sends(&r.answer(read[0].0, Response::Missing));
    let Operation::Put {
        key,
        condition,
        bytes,
        ..
    } = &write[0].1
    else {
        panic!("not a write: {write:?}");
    };
    assert_eq!(key, SCANNER_KEY);
    assert_eq!(condition, &Condition::Absent);
    let record: ScannerRecord = serde_json::from_slice(bytes).unwrap();
    assert_eq!(record.holder, ME);
    assert_eq!(record.expires_ms, r.now + 60_000);
    let list = sends(&r.answer(write[0].0, stored()));
    assert_eq!(list[0].1, Operation::list("wake/", None));
    assert!(r.core.is_scanner(r.clock()));
}

fn found(holder: Process, expires_ms: u64) -> Response {
    Response::Found {
        etag: "\"t\"".into(),
        bytes: serde_json::to_vec(&ScannerRecord { holder, expires_ms }).unwrap(),
    }
}

#[test]
fn another_holders_live_record_keeps_this_node_out() {
    let mut r = Rig::new();
    let read = sends(&r.step(Event::LeaseReady))[0].0;
    let now = r.now;
    assert!(r.answer(read, found(THEM, now + 1)).is_empty());
    assert!(!r.core.is_scanner(r.clock()));
}

#[test]
fn an_expired_record_is_taken_with_a_tag_check() {
    let mut r = Rig::new();
    let read = sends(&r.step(Event::LeaseReady))[0].0;
    let now = r.now;
    let write = sends(&r.answer(read, found(THEM, now)));
    let Operation::Put { condition, .. } = &write[0].1 else {
        panic!("not a write");
    };
    assert_eq!(condition, &Condition::Matches("\"t\"".into()));
}

#[test]
fn a_record_that_is_not_json_is_taken() {
    let mut r = Rig::new();
    let read = sends(&r.step(Event::LeaseReady))[0].0;
    let write = sends(&r.answer(
        read,
        Response::Found {
            etag: "\"t\"".into(),
            bytes: b"not json".to_vec(),
        },
    ));
    assert!(matches!(write[0].1, Operation::Put { .. }));
}

#[test]
fn losing_the_write_race_leaves_this_node_out() {
    let mut r = Rig::new();
    let read = sends(&r.step(Event::LeaseReady))[0].0;
    let write = sends(&r.answer(read, Response::Missing))[0].0;
    assert!(r.answer(write, Response::Conflict).is_empty());
    assert!(!r.core.is_scanner(r.clock()));
}

#[test]
fn a_node_reads_the_record_every_renew_interval() {
    let mut r = Rig::live();
    let start = r.now;
    assert!(r.at(start + 19_999).is_empty());
    let read = sends(&r.at(start + 20_000));
    assert_eq!(read[0].1, Operation::get(SCANNER_KEY));
    r.answer(read[0].0, found(THEM, u64::MAX));
    assert!(r.at(start + 39_999).is_empty());
    assert_eq!(
        sends(&r.at(start + 40_000))[0].1,
        Operation::get(SCANNER_KEY)
    );
}

#[test]
fn a_scanner_renews_its_own_record_and_keeps_scanning() {
    let mut r = Rig::scanner();
    let start = r.now;
    let read = sends(&r.at(start + 20_000))[0].0;
    let write = sends(&r.answer(read, found(ME, start + 60_000)));
    let Operation::Put { condition, .. } = &write[0].1 else {
        panic!("not a write");
    };
    assert_eq!(condition, &Condition::Matches("\"t\"".into()));
    assert!(
        r.answer(write[0].0, stored()).is_empty(),
        "a renewal does not restart the scan"
    );
    assert!(r.core.is_scanner(r.clock()));
}

#[test]
fn a_scanner_that_reads_another_holder_stops() {
    let mut r = Rig::scanner();
    let start = r.now;
    let read = sends(&r.at(start + 20_000))[0].0;
    assert!(r.answer(read, found(THEM, u64::MAX)).is_empty());
    assert!(!r.core.is_scanner(r.clock()));
    let effects = r.at(start + 60_000);
    assert!(
        sends(&effects)
            .iter()
            .all(|(_, op)| op.key() == SCANNER_KEY),
        "{effects:?}"
    );
}

#[test]
fn a_scanner_whose_record_expires_stops_listing() {
    let mut r = Rig::scanner();
    let start = r.now;
    // The store stays unreachable, so no renewal lands.
    for at in [20_000, 40_000] {
        let read = sends(&r.at(start + at))[0].0;
        assert!(r.answer(read, failed()).is_empty());
    }
    assert!(r.core.is_scanner(r.clock()));
    r.now = start + 60_000;
    assert!(!r.core.is_scanner(r.clock()));
    let effects = r.step(Event::Timer);
    assert!(
        sends(&effects)
            .iter()
            .all(|(_, op)| op.key() == SCANNER_KEY),
        "{effects:?}"
    );
}

#[test]
fn a_write_with_an_unknown_outcome_is_settled_by_the_next_read() {
    let mut r = Rig::new();
    let start = r.now;
    let read = sends(&r.step(Event::LeaseReady))[0].0;
    let write = sends(&r.answer(read, Response::Missing))[0].0;
    assert!(r.answer(write, failed()).is_empty());
    assert!(!r.core.is_scanner(r.clock()));
    let read = sends(&r.at(start + 20_000))[0].0;
    // The write did land, so the record names this process.
    let write = sends(&r.answer(read, found(ME, start + 60_000)))[0].0;
    let list = sends(&r.answer(write, stored()));
    assert_eq!(list[0].1, Operation::list("wake/", None));
}

#[test]
fn a_new_scanner_starts_with_no_memory_of_the_last_one() {
    let mut r = Rig::scanner();
    r.now = NINE;
    let a = other_key("a", NINE);
    let list = sends(&r.step(Event::ScanNow))[0].0;
    assert_eq!(
        wakes(&r.answer(list, listing(std::slice::from_ref(&a)))),
        vec![a.clone()]
    );
    let start = r.now;
    let read = sends(&r.at(start + 20_000));
    let read = read
        .iter()
        .find(|(_, op)| op.key() == SCANNER_KEY)
        .unwrap()
        .0;
    r.answer(read, found(THEM, u64::MAX));
    // It wins again later, and its first scan sends that wake once more.
    let read = sends(&r.at(start + 40_000));
    let read = read
        .iter()
        .find(|(_, op)| op.key() == SCANNER_KEY)
        .unwrap()
        .0;
    let write = sends(&r.answer(read, found(THEM, start)))[0].0;
    let list = sends(&r.answer(write, stored()))[0].0;
    assert_eq!(
        wakes(&r.answer(list, listing(std::slice::from_ref(&a)))),
        vec![a]
    );
}

#[test]
fn two_nodes_can_each_believe_they_scan_and_only_send_duplicate_wakes() {
    let a = other_key("a", NINE);
    let mut one = Rig::scanner();
    let mut two = Rig::scanner();
    for r in [&mut one, &mut two] {
        r.now = NINE;
        let list = sends(&r.step(Event::ScanNow))[0].0;
        assert_eq!(
            wakes(&r.answer(list, listing(std::slice::from_ref(&a)))),
            vec![a.clone()]
        );
    }
}

// ---- The rest ----

#[test]
fn a_stopped_core_forgets_everything_and_does_nothing() {
    let mut r = Rig::scanner();
    r.load(7, Some(NINE), None);
    let put = sends(&r.plan(1, 7, Some(NINE), None))[0].0;
    assert!(r.step(Event::Stopped).is_empty());
    assert!(!r.core.is_scanner(r.clock()));
    assert!(r.answer(put, stored()).is_empty());
    assert!(r.at(NINE + 10 * MINUTE).is_empty());
    assert!(r.plan(2, 7, Some(NINE), None).is_empty());
    assert!(r.step(Event::Retire(vec!["k".into()])).is_empty());
}

#[test]
fn nothing_happens_before_the_lease_is_ready() {
    let mut r = Rig::new();
    assert!(r.step(Event::Timer).is_empty());
    assert!(r.load(7, Some(NINE), None).is_empty());
    assert!(r.step(Event::ScanNow).is_empty());
}

#[test]
fn the_next_wakeup_covers_each_kind_of_wait() {
    let mut r = Rig::live();
    let start = r.now;
    assert_eq!(r.core.next_wakeup_ms(r.clock()), Some(20_000));
    r.load(7, Some(start + 5_000), None);
    assert_eq!(r.core.next_wakeup_ms(r.clock()), Some(5_000));
    let put = sends(&r.plan(1, 7, Some(start + 5_000), None))[0].0;
    assert_eq!(r.core.next_wakeup_ms(r.clock()), Some(2_000));
    r.answer(put, failed());
    assert_eq!(r.core.next_wakeup_ms(r.clock()), Some(250));
    // An overdue timer has been told, so it does not keep the executor spinning.
    r.now = start + 5_000;
    r.step(Event::Timer);
    let wakeup = r.core.next_wakeup_ms(r.clock()).unwrap();
    assert!(wakeup > 0, "{wakeup}");
}

#[test]
fn the_scanners_next_wakeup_includes_its_next_scan() {
    let mut r = Rig::scanner();
    assert_eq!(r.core.next_wakeup_ms(r.clock()), Some(20_000));
    r.now += 20_000;
    let read = sends(&r.step(Event::Timer))[0].0;
    let now = r.now;
    let write = sends(&r.answer(read, found(ME, now)))[0].0;
    // The record is at its limit in this run, so a read lands first. It renews.
    r.answer(write, stored());
    assert_eq!(r.core.next_wakeup_ms(r.clock()), Some(20_000));
}

/// Replaying the same events gives the same effects, the property a simulator relies on.
#[test]
fn the_same_events_give_the_same_effects() {
    let events = |r: &mut Rig| -> Vec<Effect> {
        let mut out = vec![];
        out.extend(r.load(7, None, None));
        out.extend(r.plan(1, 7, Some(NINE), None));
        out.extend(r.at(NINE));
        out.extend(r.step(Event::Retire(vec!["k".into()])));
        out.extend(r.step(Event::ScanNow));
        out
    };
    let mut a = Rig::scanner();
    let mut b = Rig::scanner();
    assert_eq!(events(&mut a), events(&mut b));
}

#[test]
fn busy_inputs_cross_a_deadline_without_losing_the_first_notice() {
    let mut r = Rig::live();
    let at = r.now + 2;
    r.load(1, Some(at), None);
    for delta in 1..=3 {
        r.now = at - 2 + delta;
        assert_eq!(
            r.core.next_wakeup_ms(r.clock()),
            Some(at.saturating_sub(r.now))
        );
    }
    assert!(r.step(Event::Timer).contains(&Effect::Due(activation(1))));
    assert_ne!(r.core.next_wakeup_ms(r.clock()), Some(0));
    r.load(1, Some(at + 2), None);
    r.now = at + 3;
    assert_eq!(r.core.next_wakeup_ms(r.clock()), Some(0));
}
