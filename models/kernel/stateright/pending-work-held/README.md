# The pending-work model

S-WORK-17: a logged move can retry, cancel or fail a pending timer, intent, message or outside call, while that work goes on running. No other model reads this: `calls` says so in its "What is not covered", and `timers` and `messages` hold how their work ends with no one asking. It is checked to a stated size and proves nothing for any size.

## What it is

One actor with one of each kind of pending work. Each runs on its own: a timer fires once due, an intent applies, a message goes and its receiver answers, a call begins and answers. A message or a call can pass its bound and then end unknown. A person the policy permits, or one it doesn't, can retry, cancel or fail each, at any point. `props.rs` reads the log and what the destination received.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `only_a_logged_move_removes_pending_work` | S-WORK-17 | `no_work_leaves_with_nothing_journaled` |
| `a_move_on_pending_work_passes_the_door` | S-WORK-17 | `no_move_on_pending_work_was_forbidden` |
| `a_retry_keeps_its_key` | S-WORK-17, S-WORK-07 | `every_attempt_of_a_call_has_one_key` |
| `a_retry_never_fires_a_timer_early` | S-WORK-17, S-WORK-02 | `no_timer_fires_before_its_time` |
| `a_retry_is_refused_past_its_bound` | S-WORK-17 | `no_retry_goes_past_its_bound` |
| `a_retry_is_refused_at_most_once` | S-WORK-17, S-DOOR-12 | `an_at_most_once_destination_gets_one_attempt` |
| `a_cancel_of_a_call_sent_ends_unknown` | S-WORK-17, S-DOOR-12 | `what_was_sent_never_ends_cancelled` |
| `ended_work_takes_no_move` | S-WORK-09 | `each_piece_of_work_ends_once` |
| `a_late_answer_ends_nothing_twice` | S-WORK-09 | the same |

`at_rest_each_piece_of_work_has_ended` holds that nothing is left pending with nothing left to do. The rules are the author's own. No plant agent has tried this model.

## What it leaves out

A status query's settling of a cancelled call, which `calls` holds. A calling module's run, which `module-run` holds. Quarantine's hold on work (S-EVOLVE-15), which `conversion` holds. Faults: a crash is a size's `--set CRASHES=1` and changes nothing here, since each move commits in one step. Who is permitted is one word and not a policy. S-WORK-14's read of pending work.

## How the code is tied

Nothing on `main` makes these moves: no scenario covers S-WORK-17 (`docs/MODELS.md`). When its unit lands, its scenarios must hold each rule above.

## Runs

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=at-most-once
cargo run --release --offline --locked -- races
```
