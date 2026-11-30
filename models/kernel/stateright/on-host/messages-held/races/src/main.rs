//! messages-races check [--race=NAME] [--time=S] [--threads=N]
//!
//! One tiny model per finding of the messages model (RESULTS.md, F-M1 to F-M10). Each has a switch
//! that removes its rule. It must pass with the rule in place, with its witnesses reached, and
//! must fail with the rule removed. Appends one line per race to the file named by SM_LOG.

mod harness;

mod a_message_held_behind_its_bound_still_ends;
mod a_refusal_is_committed;
mod a_repeat_answer_rechecks_the_owner;
mod a_repeat_is_answered_from_the_index_entry;
mod a_replaced_holders_copy_meets_the_dedup_index;
mod a_send_rechecks_the_owner;
mod a_send_to_another_actor_may_carry_the_new_position;
mod each_commit_gets_its_own_message_id;
mod receive_waits_for_the_senders_position;
mod sync_reads_a_compacted_position_from_the_copy;
mod the_next_message_waits_for_the_earlier_outcome;
mod time_runs_on_while_a_message_waits;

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
    race!(a_send_to_another_actor_may_carry_the_new_position, "F-M1, 3.2's allowed"),
    race!(receive_waits_for_the_senders_position, "F-M1, G-CP, M-5"),
    race!(time_runs_on_while_a_message_waits, "F-M2, 2.1, L-4"),
    race!(a_repeat_is_answered_from_the_index_entry, "F-M3, R-12, G-MDEDUP, L-4"),
    race!(each_commit_gets_its_own_message_id, "F-M4, R-13, M-3"),
    race!(a_message_held_behind_its_bound_still_ends, "F-M5, R-8, L-4"),
    race!(sync_reads_a_compacted_position_from_the_copy, "F-M6, 3.3, G-ACK"),
    race!(a_refusal_is_committed, "F-M7, R-1, MSG_REFUSAL, M-3"),
    race!(the_next_message_waits_for_the_earlier_outcome, "F-M7, MSG_SEND, G-ORDER, M-2"),
    race!(a_replaced_holders_copy_meets_the_dedup_index, "F-M8, R-14, G-MDEDUP, M-1"),
    race!(a_send_rechecks_the_owner, "F-M9, G-RECHECK on Deliver, M-4"),
    race!(a_repeat_answer_rechecks_the_owner, "F-M10, G-RECHECK on G-MDEDUP, S-2m, M-3"),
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
    let usage = "usage: messages-races check [--race=NAME] [--time=S] [--threads=N]";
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
