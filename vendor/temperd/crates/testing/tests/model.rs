//! The rig `scripts/actor_conformance.py` runs, held by plain tests: each written run finishes, a run reproduces, and what a step
//! reports is what the bucket and the handlers say. The script holds it against Model 1.
use std::collections::BTreeMap;
use temperd_testing::model::{Rig, journal};

fn fresh_rig() -> Rig {
    Rig::start(3, BTreeMap::new()).unwrap()
}

#[test]
fn every_written_run_finishes_on_several_seeds() {
    for (name, _) in journal::curated() {
        for seed in 0..3 {
            journal::curated_run(name, seed).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        }
    }
}

#[test]
fn a_walk_reproduces_from_its_seed() {
    for seed in 0..6 {
        let one = format!("{:?}", journal::tour(seed, 40, None).unwrap());
        let two = format!("{:?}", journal::tour(seed, 40, None).unwrap());
        assert_eq!(one, two, "seed {seed}");
    }
}

#[test]
fn a_debit_is_in_the_handlers_database_first_and_in_the_bucket_after_its_save() {
    let mut rig = fresh_rig();
    rig.send(1).unwrap();
    rig.handle_transfer(1).unwrap();
    let held = rig.real().unwrap();
    assert_eq!(held.local1.balance, 10);
    assert_eq!(held.saved1.balance, 20, "not saved yet");
    assert_eq!(held.client[&1], "waiting");
    assert!(held.wire.is_empty(), "the request waits for the save");
    rig.save1().unwrap();
    let saved = rig.real().unwrap();
    assert_eq!(saved.saved1.balance, 10);
    assert_eq!(saved.client[&1], "ok");
    assert!(
        saved.wire.contains(&(1, 1)),
        "the request left with the save"
    );
    assert!(saved.saved1.timers.contains(&1));
}

#[test]
fn a_crash_loses_what_was_not_saved_and_keeps_what_was() {
    let mut rig = fresh_rig();
    rig.send(1).unwrap();
    rig.handle_transfer(1).unwrap();
    rig.save1().unwrap();
    rig.send(2).unwrap();
    rig.handle_transfer(2).unwrap();
    rig.crash1().unwrap();
    let real = rig.real().unwrap();
    assert_eq!(real.local1.balance, 10);
    assert_eq!(real.client[&1], "ok");
    assert_eq!(real.client[&2], "unknown");
    assert_eq!(rig.run, 2);
    assert!(rig.dead.contains(&1));
}

#[test]
fn a_response_waits_until_it_is_let_go_and_reaches_its_handler_under_its_label() {
    let mut rig = fresh_rig();
    rig.send(1).unwrap();
    rig.handle_transfer(1).unwrap();
    rig.save1().unwrap();
    rig.break_lost(1, 1).unwrap();
    let real = rig.real().unwrap();
    assert!(real.answers.contains(&(1, 1, "unknown".to_owned())));
    assert_eq!(rig.c.parked_responses().len(), 1);
    let said = rig.response(1, 1, "unknown").unwrap();
    assert!(said.iter().any(|r| r.kind == "heard"), "{said:?}");
    assert!(rig.c.parked_responses().is_empty());
    assert_eq!(
        rig.real().unwrap().saved1.pending.len(),
        1,
        "an error clears nothing"
    );
}

#[test]
fn a_fence_with_the_owner_up_keeps_its_requests_in_flight() {
    let mut rig = fresh_rig();
    rig.send(1).unwrap();
    rig.handle_transfer(1).unwrap();
    rig.save1().unwrap();
    rig.fence1().unwrap();
    let real = rig.real().unwrap();
    assert!(
        real.wire.contains(&(1, 1)),
        "a lease that has not run out stops nothing: {real:?}"
    );
    assert_eq!(rig.run, 2);
    assert!(real.answers.is_empty(), "{:?}", real.answers);
}

#[test]
fn a_planted_bug_shows_in_the_walks_journal_as_a_cleared_error() {
    let mut cleared = false;
    for seed in 0..24 {
        let journal = format!(
            "{:?}",
            journal::tour(seed, 40, Some("error-clears")).unwrap()
        );
        cleared |= journal.contains("cleared: true") && journal.contains("word: \"unknown\"");
    }
    assert!(
        cleared,
        "a walk reached an error's Response with a pending transfer"
    );
}
