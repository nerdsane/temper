# The status-left model

A follow-on that depends on the status its move leaves (decision 146): the step works it out from the status the move leaves, the commit keeps what it worked out, and a follow-on goes after any move that comes first. This is S-WORK-01's and S-COMMIT-05's words in `work/build/SPEC-DRAFT-lang-146.md`, checked to a stated size, and it proves nothing for any size.

## What it is

One pager, the one of `checks/quint-skin/apps/pagers.qnt`. Requests ring it, touch it and press it, up to a bound. A touch leaves it where it was, and from ringing it arms the nag and nudges the pager. A press that leaves it ringing nudges it, and the third leaves it silenced and cancels the nag. A timer's arming and cancelling ride in the commit itself. A nudge is a move of its own, delivered after its commit and after anything else that comes first, and the runtime may deliver it again. A fire spends the nag's arming and moves a ringing pager. A holder that dies loses what it held in memory, and the next works out what is pending from the log.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `follow_ons_read_the_status_the_move_leaves` | S-WORK-01, decision 146 | `a_silenced_pager_has_no_nag_set`: the third press, read from the ringing it found, nudges instead of ending the nag |
| `the_commit_keeps_what_the_step_worked_out` | S-COMMIT-05, S-WORK-05 | `a_nudge_comes_only_of_a_move_that_left_it_ringing`: a touch while quiet, read again once a ring came, nudges |
| `a_restore_works_out_what_is_pending_from_the_log` | S-WORK-05 | `at_rest_each_move_that_left_it_ringing_was_nudged`, at the `crash` size |
| `a_nudge_is_deduped_by_its_key` | S-WORK-05, S-COMMIT-03 | `each_move_is_nudged_at_most_once` |

The rules are the author's own. No plant agent has tried this model.

## What it answers

- The two ways to get a conditional follow-on wrong that the decision's words rule out each break a promise here: reading the status the move found, and reading the condition when the follow-on goes. The second is what "which the step computes" excludes: once a later move changes the status, the condition read again says something else.
- A timer the move's own commit arms or cancels needs no delivery, so only the first reading can get it wrong; a nudge, a later move, can go wrong both ways.

## What it leaves out

More than one record, messages to other actors, whose order `messages` holds, and a nag's due time, which `timers` holds. A condition on anything but the status, which decision 146 doesn't allow.

## How the code is tied

A follow-on on the status its move leaves runs on main (decision 146; `docs/NOT-WIRED.md`'s row), and the skin still refuses a message if any inside an `if` on that status (`FollowOnNotLiteral`). The scenario that held the program to the same promises on the same pager in the simulator, `a_quint_follow_on_goes_by_the_status_its_move_left` in `scenarios/kernel/quint-apps/`, was retired by decision 204 (a), so nothing on `main` holds it now.

## Runs

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=crash
cargo run --release --offline --locked -- check --size=longer
cargo run --release --offline --locked -- races
```
