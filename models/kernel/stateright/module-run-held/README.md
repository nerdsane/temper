# The module-run model

What `calls` leaves out of a calling module's run and its journal: a request that differs from what's journaled, most calls, a claim per call, a cancel, an owner's erasure, a removed destination and a late outcome. That is S-MODULE-11, with S-MODULE-06, S-MODULE-09, S-POLICY-04, S-WORK-17 and S-EVOLVE-10. It is checked to a stated size and proves nothing for any size.

`calls` holds the fence around a call's start and end, one send per journaled start, replay from the journal and a run's one final outcome, on two nodes, with `refused`, limits, sealing and S-WORK-17 named as not modelled (`on-host/calls/RESULTS.md`, "What is not covered"). Here a journal entry commits in one step, on one node at a time, and what's under test is what the run's journal has to say.

## What it is

One actor, one record and one run. The module asks one door call at a time and is a function of its journal (`next_of`): a reply of more pages leads to the next place, past `MOST_CALLS` the run ends failed, and anything else finishes it. A crash loses the instance and any answer on its way, and a later life runs the module again from its first line. A drifting module, at `--size=drift`, asks something else once it's run again, which is what a read outside its journal does. A deadline can move the record on, so the state that asked is gone when the outcome comes. `props.rs` reads the journal and what the destination received, and never `next_of`.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `a_journaled_reply_is_handed_back` | S-MODULE-11 | `each_start_is_sent_at_most_once` |
| `only_the_life_that_journaled_a_start_sends_it` | S-MODULE-11, S-WORK-07 | the same |
| `a_request_that_differs_sends_nothing` | S-MODULE-11 | `a_run_asks_what_its_journal_says` |
| `journaled_before_it_is_sent` | S-MODULE-11 | `no_request_went_without_its_start` |
| `most_calls_at_run_time` | S-MODULE-09 | `a_run_keeps_to_its_most_calls` |
| `a_claim_per_call`, `a_refused_claim_starts_nothing` | S-POLICY-04 | `each_call_holds_a_claim_of_its_own` |
| `nothing_starts_after_a_run_ended` | S-WORK-17, S-LOG-08 | `no_call_starts_after_its_run_ended` |
| `a_run_ends_once` | S-MODULE-11 | `a_run_has_one_final_outcome` |
| `the_door_decides_each_call_under_what_its_node_adopted` | S-EVOLVE-10, S-DOOR-10 | `nothing_goes_to_a_removed_destination` |
| `the_spec_takes_a_result_by_its_guard` | S-MODULE-06 | `a_late_outcome_moved_nothing` |
| `a_late_outcome_is_journaled` | S-MODULE-06, S-WORK-09 | `every_run_ends_in_what_the_journal_says` |

The rules are the author's own. No plant agent has tried this model.

## What it leaves out

The fence and a replaced holder's late write, which `calls` holds. A call that outlives its budget (S-WORK-07's resend, status query), which `calls` holds too. Sealing and how an erasure reaches a run: here an erasure is one step that ends the run. A run's limits past its most calls, and a quarantined record's pause (S-EVOLVE-15), which `conversion` holds for a record's other work. Two modules. A reply's byte bound.

## How the code is tied

No code on `main` runs a calling module: `docs/NOT-WIRED.md` lists `temper_wasm::ModuleHost` and says a calling module's most calls are enforced by no runner, and the `module-node` unit brings one. So nothing is tied, and when it lands its scenarios under S-MODULE-11 and S-MODULE-06 must hold each rule above.

## Runs

```sh
cargo run --release --offline --locked -- check --size=crash
cargo run --release --offline --locked -- check --size=everything  # crash, cancel, removal, deadline and budget at once
cargo run --release --offline --locked -- races
```
