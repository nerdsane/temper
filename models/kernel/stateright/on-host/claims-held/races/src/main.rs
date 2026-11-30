//! claims-held-races check [--race=NAME] [--time=S] [--threads=N]
//!
//! One tiny model per finding of the claims model (RESULTS.md). Each has a switch that removes its rule.
//! It must pass with the rule in place, with its witnesses reached, and must fail with the rule removed.
//! Appends one line per race to the file named by SM_LOG.

mod harness;

mod taken_answer_needs_a_fresh_view;
mod taken_answer_gives_a_repeat_its_first_receipt;
mod second_claim_waits_for_its_own_first;
mod sync_confirms_only_through_the_gate;
mod grant_waits_while_a_slot_is_claimed;
mod load_rechecks_the_epoch;
mod lost_holder_is_taken_over_with_nothing_asking;
mod adopt_clears_only_a_part_it_drops;
mod area_place_is_counted_past_the_snap;
mod got_claim_reads_the_key_as_unexpired;
mod repeat_after_a_load_passes_the_gate;
mod give_up_is_resent_until_it_ends;
mod taken_answer_serves_only_its_own_attempt;
mod claim_id_names_its_use;
mod claim_id_names_its_value;
mod granted_answer_rechecks_the_registrys_owner;
mod abandoned_answer_rechecks_the_claimers_owner;
mod bound_answer_rechecks_the_claimers_owner;
mod give_up_rechecks_the_senders_owner;
mod grant_answers_taken_only_from_a_fresh_view;
mod claim_id_names_its_position;

use harness::{Outcome, check};
use std::io::Write;

type Run = fn(bool, usize, u64) -> Outcome;

macro_rules! race {
    ($name:ident, $check:literal) => {
        (stringify!($name), $check, |rule, threads, time| check(|| $name::Race { rule }, threads, time))
    };
}

/// Each race, the finding and protocol check it is about, and how to run it.
const RACES: &[(&str, &str, Run)] = &[
    race!(taken_answer_needs_a_fresh_view, "finding 1, G-FRESH in GotClaim, S-2(f)"),
    race!(taken_answer_gives_a_repeat_its_first_receipt, "finding 1's second route, G-FP in GotClaim, S-2(f)"),
    race!(second_claim_waits_for_its_own_first, "finding 2, GrantClaim, S-2(d)"),
    race!(grant_waits_while_a_slot_is_claimed, "finding 3, R-15's other way, a candidate"),
    race!(lost_holder_is_taken_over_with_nothing_asking, "finding 4, TAKEOVER, L-6"),
    race!(adopt_clears_only_a_part_it_drops, "finding 5, G-DRAIN, GotClaim's fallback"),
    race!(got_claim_reads_the_key_as_unexpired, "finding 6, GotClaim's key test"),
    race!(repeat_after_a_load_passes_the_gate, "finding 7 on the main case, G-RECHECK on a repeat, SC-5r"),
    race!(give_up_is_resent_until_it_ends, "finding 8, MSG_SEND, L-9"),
    race!(taken_answer_serves_only_its_own_attempt, "R-21, the proposed S-2(g)"),
    race!(claim_id_names_its_use, "F10, U-2"),
    race!(claim_id_names_its_value, "F10 for a unique key, U-1"),
    race!(granted_answer_rechecks_the_registrys_owner, "finding 9, G-RECHECK on granted, U-1"),
    race!(abandoned_answer_rechecks_the_claimers_owner, "finding 9, G-RECHECK on abandoned, U-4"),
    race!(bound_answer_rechecks_the_claimers_owner, "finding 9, G-RECHECK on bound, L-6"),
    race!(give_up_rechecks_the_senders_owner, "finding 9, G-RECHECK on Deliver, M-4"),
    race!(sync_confirms_only_through_the_gate, "finding 9, G-RECHECK in Sync, SC-5r"),
    race!(load_rechecks_the_epoch, "finding 10, S-3 over restore(a), a candidate"),
    race!(area_place_is_counted_past_the_snap, "finding 11, G-POS under FENCE's second value"),
    race!(grant_answers_taken_only_from_a_fresh_view, "claims-held, plant round 2's CL-2, G-FRESH in GrantClaim, S-2(d)"),
    race!(claim_id_names_its_position, "claims-held, plant round 2's CL-3, the claim id's position, S-COMMIT-04"),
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
    let usage = "usage: claims-held-races check [--race=NAME] [--time=S] [--threads=N]";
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
