# The chain-bound model

S-WORK-16, with S-WORK-09's journaled outcome: the length of a chain of follow-ons and the fan-out of each move stay within a bound between one outside call's outcome and the next, counted from the logs. No other model reads this. It is checked to a stated size and proves nothing for any size.

## What it is

Two actors whose reactions trigger each other, by messages and by a timer armed for now or for later, and each may ask an outside call, which the door sends or refuses before sending. One list holds every commit, each naming the commit that caused it and the count it stored for what follows. A copy of a follow-on can come again, and a holder can restart. `props.rs` walks each commit's causes back and never reads a stored count.

## Promises and what fails without each rule

| Rule | Promise it keeps |
|---|---|
| `the_count_comes_from_the_commit` | `no_chain_passes_the_bound_between_outside_calls` |
| `only_a_call_the_door_sent_starts_again` | the same |
| `past_the_bound_is_refused_and_journaled` | the same |
| `a_timer_for_now_counts_on` | the same (S-WORK-16's default line) |
| `nothing_past_the_bound_is_dropped` | `no_follow_on_ends_with_nothing_journaled` |
| `each_move_keeps_to_the_fan_out` | `no_move_passes_the_fan_out` |
| `a_second_copy_is_answered_from_the_dedup_index` | `each_follow_on_is_decided_once` |

The witness `a_chain_of_sent_calls_runs_past_the_bound` is what stops the bound being read as "every follow-on since the root": an agent loop whose every step waits on a call has no limit but its budgets. The rules are the author's own. No plant agent has tried this model.

## What it leaves out

The budgets themselves (S-TENANT-03, S-WORK-09's charge), a tighter bound an app declares, what a refused follow-on's declared path does next (a refused commit makes nothing here), crash faults beyond a restart, and calling modules, whose run counts as one outside call.

## How the code is tied

No bound on `main`: `docs/NOT-WIRED.md`, "No bound on a chain or a fan-out of follow-ons (S-WORK-16)", unit `follow-on-chains`. Nothing is tied until that lands, and its scenarios must hold each rule above.

## Runs

```sh
cargo run --release --offline --locked -- check            # 4 commits, no fault
cargo run --release --offline --locked -- check --size=small   # 3 commits, a copy and a restart
cargo run --release --offline --locked -- races
```
