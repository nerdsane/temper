//! timers-held-races check [--race=NAME] [--time=S] [--threads=N]
//!
//! One tiny model per tricky rule of the timers (protocol 3.2, 4.2, 5.2, 5.3). Each has a switch
//! that removes its rule. It must pass with the rule in place, with its witnesses reached, and
//! must fail with the rule removed. Appends one line per race to the file named by SM_LOG.

mod harness;

mod a_failed_delivery_leaves_the_timer_set;
mod a_takeover_restores_from_the_bucket;
mod a_write_lands_only_at_its_areas_next_spot;
mod a_given_up_arming_never_fires;
mod a_repeat_leaves_the_timer_set;
mod a_refused_fire_still_commits;
mod cancel_beats_a_late_delivery;
mod every_commit_stores_the_next_due_time;
mod fire_checks_due_on_its_own_clock;
mod fire_consumes_its_arming_in_its_own_commit;
mod fire_needs_a_live_arming;
mod give_up_is_recorded_with_its_row;
mod lost_actor_is_taken_over_with_nothing_asking;
mod replace_is_one_move;
mod snap_cuts_off_a_late_fire;
mod takeover_reads_next_due_from_the_newest_commit;
mod unload_keeps_the_timer_row;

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
    race!(fire_needs_a_live_arming, "G-LIVE, SC-4, a repeated delivery"),
    race!(cancel_beats_a_late_delivery, "G-LIVE, SC-4, Cancel"),
    race!(replace_is_one_move, "3.1's replace, no arming lost"),
    race!(fire_checks_due_on_its_own_clock, "G-DUE, S-5(a)"),
    race!(fire_consumes_its_arming_in_its_own_commit, "TIMER_FIRE's row, SC-4"),
    race!(snap_cuts_off_a_late_fire, "NEW_OWNER_SNAPSHOT, SC-4 over restore(a)"),
    race!(a_failed_delivery_leaves_the_timer_set, "the seam's at-least-once, L-3"),
    race!(a_repeat_leaves_the_timer_set, "the seam's at-least-once, L-3"),
    race!(unload_keeps_the_timer_row, "G-WAKE, OPEN-2, L-3"),
    race!(takeover_reads_next_due_from_the_newest_commit, "OPEN-5, L-3"),
    race!(every_commit_stores_the_next_due_time, "3.2's next, OPEN-5, L-3"),
    race!(lost_actor_is_taken_over_with_nothing_asking, "TAKEOVER, A-2, L-3"),
    race!(give_up_is_recorded_with_its_row, "the seam's give-up, L-3's ending"),
    race!(a_given_up_arming_never_fires, "the seam's give-up, SC-4"),
    race!(a_refused_fire_still_commits, "FIRE_FAILS, L-3"),
    race!(a_takeover_restores_from_the_bucket, "TM-1, S-LOG-06's restore, S-CLUSTER-05, SC-5t"),
    race!(a_write_lands_only_at_its_areas_next_spot, "TM-2, G-POS, S-LOG-06's one handler"),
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
    let usage = "usage: timers-held-races check [--race=NAME] [--time=S] [--threads=N]";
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
