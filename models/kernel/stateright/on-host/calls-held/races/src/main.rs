//! calls-held-races check [--race=NAME] [--time=S] [--threads=N]
//!
//! One tiny model per finding of the calls model and per rule of decision 29 (protocol 4.6, 4.9,
//! S-MODULE-11). Each has a switch that removes its rule. It must pass with the rule in place,
//! with its witnesses reached, and must fail with the rule removed. Appends one line per race to
//! the file named by SM_LOG.

mod harness;

mod a_differing_request_ends_the_run_with_nothing_sent;
mod a_function_reads_only_its_journal;
mod a_hung_status_query_times_out;
mod a_late_door_call_keeps_its_key;
mod a_module_runs_after_its_commit;
mod a_new_holder_never_sends_an_attempt_it_did_not_begin;
mod a_replay_hands_back_the_journal;
mod a_run_counts_as_one_effect;
mod a_start_with_no_end_is_journaled_unknown;
mod an_unload_waits_for_every_call_to_end;
mod at_most_once_wins_over_the_status_query;
mod every_call_goes_through_the_door;
mod key_names_the_actor_and_the_position;
mod last_unknown_goes_to_the_status_query;
mod lost_ownership_stops_the_runner;
mod no_attempt_begins_after_the_done_answer;
mod second_effect_waits_in_log_order;
mod the_go_ahead_rechecks_after_the_store;
mod the_spec_picks_the_move;
mod unknown_call_goes_to_the_status_query;
mod unload_waits_for_a_runs_final_outcome;

use harness::{Outcome, check};
use std::io::Write;

type Run = fn(bool, usize, u64) -> Outcome;

macro_rules! race {
    ($name:ident, $check:literal) => {
        (stringify!($name), $check, |rule, threads, time| check(|| $name::Race { rule }, threads, time))
    };
}

/// Each race, the finding or rule it is about, and how to run it.
const RACES: &[(&str, &str, Run)] = &[
    race!(no_attempt_begins_after_the_done_answer, "F1, R-22, valid's Begin, X-1"),
    race!(last_unknown_goes_to_the_status_query, "F2, R-23, E-6, D29-2c"),
    race!(second_effect_waits_in_log_order, "F3, S-WORK-07, X-3"),
    race!(a_start_with_no_end_is_journaled_unknown, "F4, R-7, S-DOOR-12's at least once"),
    race!(a_late_door_call_keeps_its_key, "F5, G-KEY, E-2, D29-2a"),
    race!(key_names_the_actor_and_the_position, "R-13, E-4 with a finite WINDOW, D29-2a"),
    race!(the_go_ahead_rechecks_after_the_store, "G-RECHECK on Begin, E-1, D29-1"),
    race!(a_new_holder_never_sends_an_attempt_it_did_not_begin, "R-7, G-BEGIN, E-4, D29-2b"),
    race!(at_most_once_wins_over_the_status_query, "R-23's reading, Query's guard, E-4"),
    race!(a_module_runs_after_its_commit, "decision 29's first rule, D29-1"),
    race!(a_replay_hands_back_the_journal, "decision 29's second rule, D29-2b"),
    race!(unknown_call_goes_to_the_status_query, "decision 29's second rule, D29-2c, E-6"),
    race!(every_call_goes_through_the_door, "decision 29's third rule, D29-3"),
    race!(the_spec_picks_the_move, "decision 29's fourth rule, D29-4"),
    race!(a_function_reads_only_its_journal, "decision 29's fifth rule, D29-5"),
    race!(a_differing_request_ends_the_run_with_nothing_sent, "S-MODULE-11's digest, D29-5"),
    race!(lost_ownership_stops_the_runner, "S-MODULE-11's signal, D29-5"),
    race!(a_run_counts_as_one_effect, "G-ONE with a run, E-3"),
    race!(unload_waits_for_a_runs_final_outcome, "OPEN-2 with a run, L-5"),
    race!(an_unload_waits_for_every_call_to_end, "K-3, OPEN-2 for calls, S-DOOR-12's at least once, X-4"),
    race!(a_hung_status_query_times_out, "K-4, QueryTimeout, S-DOOR-12, L-5"),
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
    let usage = "usage: calls-held-races check [--race=NAME] [--time=S] [--threads=N]";
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("check") {
        eprintln!("{usage}");
        std::process::exit(2);
    }
    let (mut only, mut time, mut threads) = (None, 300, 4);
    for arg in &args[1..] {
        if let Some(value) = arg.strip_prefix("--race=") {
            only = Some(value.to_string());
        } else if let Some(value) = arg.strip_prefix("--time=") {
            time = value.parse().unwrap_or(time);
        } else if let Some(value) = arg.strip_prefix("--threads=") {
            threads = value.parse().unwrap_or(threads);
        } else {
            eprintln!("unknown argument {arg}\n{usage}");
            std::process::exit(2);
        }
    }
    let mut not_as_required = 0;
    for (name, protocol_check, run) in RACES.iter().filter(|race| only.as_deref().is_none_or(|wanted| wanted == race.0)) {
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
            for (index, step) in failure.run.iter().enumerate() {
                println!("    {:>3}. {step}", index + 1);
            }
            println!("    ending in {}", failure.last_state);
        }
        let required = passes && fails;
        not_as_required += !required as usize;
        println!("  {}", if required { "as required" } else { "NOT AS REQUIRED" });
        let shortest = without_rule.failures.iter().map(|failure| failure.run.len()).min().map_or("none".to_string(), |steps| steps.to_string());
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
