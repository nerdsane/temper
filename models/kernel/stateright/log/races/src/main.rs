//! log-races check [--race=NAME] [--time=S] [--threads=N]
//!
//! One tiny model per tricky rule of the log (protocol 3, 4.1, 4.2, 4.7, 4.9). Each has a switch
//! that removes its rule. It must pass with the rule in place, with its witnesses reached, and
//! must fail with the rule removed. Appends one line per race to the file named by SM_LOG.

mod harness;

mod compact_behind_a_durable_snapshot;
mod load_after_winning_the_epoch;
mod old_area_deleted_behind_a_stored_snap;
mod one_handler_at_a_time;
mod read_reply_rechecks_owner;
mod reclaim_raises_the_epoch;
mod repeat_finds_its_key_after_takeover;
mod repeat_reply_rechecks_owner;
mod reply_rechecks_owner_after_the_store;
mod reply_waits_for_every_earlier_write;
mod reply_waits_for_the_store;
mod resend_fills_the_same_spot;
mod restart_loads_from_the_store;
mod restored_commit_sends_its_messages;
mod restore_orders_snaps_by_epoch;
mod restore_skips_a_successor_with_no_snap;
mod snap_before_first_reply;
mod snapshot_belongs_to_its_area;
mod snapshot_keeps_the_dedup_index;
mod takeover_is_one_conditional_write;

use harness::{Outcome, check};
use std::io::Write;

type Run = fn(bool, usize, u64) -> Outcome;

macro_rules! race {
    ($name:ident, $check:literal) => {
        (stringify!($name), $check, |rule, threads, time| check(|| $name::Race { rule }, threads, time))
    };
}

/// Each race, the protocol check it is about, and how to run it.
const RACES: &[(&str, &str, Run)] = &[
    race!(takeover_is_one_conditional_write, "G-BUMP, Acquire, SC-1"),
    race!(reclaim_raises_the_epoch, "OPEN-1, G-BUMP, the replaced SC-2"),
    race!(reply_waits_for_the_store, "G-ACK, the replaced SC-5"),
    race!(reply_waits_for_every_earlier_write, "G-ACK, section 7's pipelining, the replaced SC-5"),
    race!(reply_rechecks_owner_after_the_store, "G-RECHECK, the replaced SC-5"),
    race!(read_reply_rechecks_owner, "G-RECHECK on reads"),
    race!(repeat_reply_rechecks_owner, "G-RECHECK on repeats, the replaced SC-5"),
    race!(restored_commit_sends_its_messages, "the seam's atomic sends, 4.3, L-4"),
    race!(load_after_winning_the_epoch, "Acquire then Recover, G-LOAD, the replaced SC-5"),
    race!(restart_loads_from_the_store, "G-LOAD, S-4"),
    race!(snap_before_first_reply, "NEW_OWNER_SNAPSHOT, the replaced SC-2"),
    race!(restore_skips_a_successor_with_no_snap, "restore(a), the replaced SC-5"),
    race!(restore_orders_snaps_by_epoch, "restore(a), the replaced SC-5"),
    race!(resend_fills_the_same_spot, "G-POS, G-SETTLE, SC-3"),
    race!(one_handler_at_a_time, "the host's one handler, SC-3"),
    race!(repeat_finds_its_key_after_takeover, "G-DEDUP, SC-3"),
    race!(compact_behind_a_durable_snapshot, "G-SNAPCOVER, SC-6"),
    race!(old_area_deleted_behind_a_stored_snap, "G-SNAPCOVER across areas, the replaced SC-5"),
    race!(snapshot_keeps_the_dedup_index, "4.7, SC-3"),
    race!(snapshot_belongs_to_its_area, "4.7 under FENCE's second value, the replaced SC-5"),
];

fn log_line(name: &str, check: &str, results: &str, states: &str, secs: f64, label: &str) {
    let cmd = std::env::var("SM_CMD").unwrap_or_else(|_| std::env::args().skip(1).collect::<Vec<_>>().join(" "));
    let date = std::process::Command::new("date").args(["-u", "+%Y-%m-%dT%H:%M:%SZ"]).output();
    let date = date.ok().and_then(|o| String::from_utf8(o.stdout).ok()).unwrap_or_default();
    let line = format!("{} | {cmd} | {name} ({check}): {results} | states {states} | {secs:.1} s | {label}\n", date.trim());
    if let Ok(path) = std::env::var("SM_LOG") {
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(line.as_bytes());
        }
    }
}

fn main() {
    let usage = "usage: log-races check [--race=NAME] [--time=S] [--threads=N]";
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("check") {
        eprintln!("{usage}");
        std::process::exit(2);
    }
    let (mut only, mut time, mut threads) = (None, 300, 4);
    for a in &args[1..] {
        if let Some(v) = a.strip_prefix("--race=") {
            only = Some(v.to_string());
        } else if let Some(v) = a.strip_prefix("--time=") {
            time = v.parse().unwrap_or(time);
        } else if let Some(v) = a.strip_prefix("--threads=") {
            threads = v.parse().unwrap_or(threads);
        } else {
            eprintln!("unknown argument {a}\n{usage}");
            std::process::exit(2);
        }
    }
    let mut not_as_required = 0;
    for (name, protocol_check, run) in RACES.iter().filter(|r| only.as_deref().is_none_or(|o| o == r.0)) {
        println!("{name} ({protocol_check})");
        let with_rule = run(true, threads, time);
        let without_rule = run(false, threads, time);
        let passes = !with_rule.stopped && with_rule.failures.is_empty() && with_rule.witnesses_missed.is_empty();
        let fails = !without_rule.failures.is_empty();
        let rule_on = if with_rule.stopped {
            "stopped: no result".to_string()
        } else if !with_rule.failures.is_empty() {
            format!("FAILS {} in {} steps", with_rule.failures[0].property, with_rule.failures[0].run.len())
        } else if !with_rule.witnesses_missed.is_empty() {
            format!("vacuous: witness {} not reached", with_rule.witnesses_missed.join(", "))
        } else {
            "holds".to_string()
        };
        println!("  rule in place: {rule_on}, {} states{}", with_rule.states, if with_rule.stopped { "" } else { ", exhaustive" });
        for failure in &with_rule.failures {
            println!("    {}\n    {}", failure.run.join(", "), failure.last_state);
        }
        if without_rule.failures.is_empty() {
            let word = if without_rule.stopped { "stopped: no result" } else { "NOTHING FAILED" };
            println!("  rule removed: {word}, {} states", without_rule.states);
        }
        for failure in &without_rule.failures {
            println!("  rule removed: FAILS {} in {} steps:", failure.property, failure.run.len());
            for (i, step) in failure.run.iter().enumerate() {
                println!("    {:>3}. {step}", i + 1);
            }
            println!("    ending in {}", failure.last_state);
        }
        let required = passes && fails;
        not_as_required += !required as usize;
        println!("  {}", if required { "as required" } else { "NOT AS REQUIRED" });
        let shortest = without_rule.failures.iter().map(|f| f.run.len()).min().map_or("none".to_string(), |n| n.to_string());
        let results = format!(
            "rule in place: {rule_on}; rule removed: {} failures, shortest {shortest} steps; {}",
            without_rule.failures.len(),
            if required { "as required" } else { "NOT AS REQUIRED" }
        );
        let label = format!("checked to the race model's own size (BFS, exhaustive{})", if with_rule.stopped || without_rule.stopped { ", a search STOPPED: no result" } else { "" });
        log_line(name, protocol_check, &results, &format!("{} and {}", with_rule.states, without_rule.states), with_rule.secs + without_rule.secs, &label);
    }
    println!("{not_as_required} races not as required");
}
