# The pending-work model, held to what the second plant round found

> The first `pending-work`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `pending-work` or `../pending-work`, it means that copy as it stood at main `12d937200`.

S-WORK-17: a logged move can retry, cancel or fail a pending timer, intent, message or outside call, while that work goes on running. `../pending-work` is this model as it stood when the second independent plant round (`../plant-round-2/RESULTS-2.md`, 10 November, on main) found three things it doesn't read. C-11's default keeps that model as it is and puts anything new beside it, so this is a copy with those findings in. It is checked to a stated size and proves nothing for any size.

## What it is

As in `../pending-work`: one actor with one of each kind of pending work, each running on its own, and a person the policy permits, or one it doesn't, retrying, cancelling or failing each at any point. `props.rs` reads the log and what the destination received.

## What is new here

| Finding | What the round showed on `../pending-work` | Here |
|---|---|---|
| PW-1 | A cancel that journals its work done, or a fail that journals it cancelled, passed every property: they counted outcomes and never read which | `each_move_ends_its_work_as_it_says`: each `Cancel(w)` is followed in its own commit by `w` ended `Cancelled`, each `Fail(w)` by `Failed`, either `Unknown` only for a call already sent. S-WORK-17: "a cancel or fail ends the work in a typed outcome journaled with its cause" |
| PW-2 | A message a cancel ended, sent again, passed: its receiver's late answer journals nothing, so no outcome moved | `nothing_ended_is_sent_again`, over a ghost of the wire: `next_state` compares what each step put on the wire (a message copy now out that wasn't, one more attempt at the destination) with the log the step started from, so whichever step sends ended work sets it, not the guard's own branch. It also reads the log: no retry and no attempt of the call follows that work's outcome. S-WORK-17: a cancel or fail "ends the work", and "nothing but a logged move ever removes pending work" read the other way |
| PW-3 (the round's minor one) | A message or call ending unknown before its bound passed: nothing joined the two steps | `nothing_ends_unknown_before_its_bound`: an `Unknown` outcome follows its work's `PastItsBound` in the log, or is what a cancel or fail of a call already sent journals in its commit. S-WORK-17: a retry "is refused past S-WORK-06's resend bound for a message, which has by then ended unknown, or past S-WORK-07's bound for an outside call"; S-COMMIT-02: "unknown only when the kernel cannot yet tell". The witness `work_past_its_bound_ends_unknown_by_itself` shows that branch is reached |

PW-3's plant was not caught in the round, and every plant of the round's file must be caught here, so it is in.

Each of the three guards these properties read was a bare condition in `../pending-work`, with no race. Here each is a named rule, so `races` takes it out and shows its property fail.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `only_a_logged_move_removes_pending_work` | S-WORK-17 | `no_work_leaves_with_nothing_journaled` |
| `a_move_on_pending_work_requires_authorization` | S-WORK-17 | `no_move_on_pending_work_was_forbidden` |
| `a_retry_keeps_its_key` | S-WORK-17, S-WORK-07 | `every_attempt_of_a_call_has_one_key` |
| `a_retry_never_fires_a_timer_early` | S-WORK-17, S-WORK-02 | `no_timer_fires_before_its_time` |
| `a_retry_is_refused_past_its_bound` | S-WORK-17 | `no_retry_goes_past_its_bound` |
| `a_retry_is_refused_at_most_once` | S-WORK-17, S-DOOR-12 | `an_at_most_once_destination_gets_one_attempt` |
| `a_cancel_of_a_call_sent_ends_unknown` | S-WORK-17, S-DOOR-12 | `what_was_sent_never_ends_cancelled` |
| `ended_work_takes_no_move` | S-WORK-09 | `each_piece_of_work_ends_once` |
| `a_late_answer_ends_nothing_twice` | S-WORK-09 | the same |
| `a_move_ends_its_work_as_it_names` (new name, old guard) | S-WORK-17, S-WORK-09 | `each_move_ends_its_work_as_it_says`: without it a fail journals cancelled |
| `ended_work_is_never_sent_again` (new name, old guards) | S-WORK-17 | `nothing_ended_is_sent_again`: SendMessage's and Begin's "not ended" |
| `work_ends_unknown_only_past_its_bound` (new name, old guard) | S-WORK-17, S-WORK-06, S-COMMIT-02 | `nothing_ends_unknown_before_its_bound`: EndsUnknown's "past its bound" |

`at_rest_each_piece_of_work_has_ended` holds that nothing is left pending with nothing left to do. `plants.py` holds the round's plants for `../pending-work`, each moved onto this model's text where it changed, and one of this model's own on PW-2's other road (a call begun after a cancel ended it). RESULTS.md says what each came to. This model's author wrote none of `../pending-work` and none of the round's plants, but chose its own additions, so no independent round has tried them.

## What it leaves out

As in `../pending-work`: a status query's settling of a cancelled call (`calls`), a calling module's run (`module-run`), Quarantine's hold on work (S-EVOLVE-15, `conversion`), faults beyond a crash that changes nothing here, a policy beyond one word, and S-WORK-14's read of pending work. The wire's ghost reads one copy of the message at a time, as the model has one; a retry while a copy is out shows in the log, which the property also reads.

## How the code is tied

Nothing on `main` makes these moves: no scenario covers S-WORK-17 (`docs/MODELS.md`). When its unit lands, its scenarios must hold each rule above. No finding here fails with no plant, so none is a question for the code.

## Runs

On a workspace, never on the laptop:

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=at-most-once
cargo run --release --offline --locked -- check --size=two-cancels
cargo run --release --offline --locked -- races
python3 -I plants.py          # the round's plants, by its harness in ../plant-round-2
```
