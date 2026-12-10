# Results of policy-first-held

Every run below ran on workspace-temper-v2-7 through `ws-run`, on 10 November 2026 between 08:13 and 08:17 UTC, at commit `7f92e6bbc` (this model as first committed; since then only the comments in `props.rs`, `plants.py`'s words, `README.md` and this file changed), under an address-space cap (`ulimit -v 12000000`), on a machine other work was sharing, so the seconds are only a guide. Every search ran to its end; none stopped. When these ran no check ran this model; `checks/79-models-of-the-rest` has run it since. At the time: its rows for `checks/models-of-the-rest/results.txt`, which would pin each word and state count, change a check, so they wait for Sesh's words (`run/LANDING.md` rule 7) on branch `work/models-held-d-sprt-pins`.

## With no plant, at `../policy-first`'s sizes

Four threads each.

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 147,630 | 816,429 | 10 | 3.7 | 15 hold | none of 9 |
| `--size=two-moves` | 56,240 | 317,209 | 8 | 1.5 | 15 hold | none of 9 |
| `--size=long` | 2,525,250 | 18,972,123 | 11 | 55.4 | 15 hold | none of 9 |

Each count is `../policy-first`'s (the round's controls ran the same three there): no step changed, and the four new properties read the log the state already holds. The round's `control-asks-of-every-action`, a task asking first for any action, holds here too, at 208,902 states.

## Each rule taken out

`races`, one thread. 13 races, 0 not as required. Each is the shortest run to the first property its rule names, which is the property `../policy-first`'s races name.

| Rule | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `policy_decides_before_the_step` | `default` | `a_refused_caller_hears_only_the_refusal` | 0 | 1 |
| `a_conflict_goes_only_to_who_may_move` | `default` | `a_used_key_tells_a_stranger_nothing` | 1 | 37 |
| `a_repeat_comes_before_the_policy` | `default` | `a_repeat_gets_its_first_receipt` | 2 | 529 |
| `a_repeat_comes_before_if_match` | `default` | `a_repeat_gets_its_first_receipt` | 2 | 509 |
| `a_refusal_names_no_position` | `default` | `a_refused_caller_hears_the_same_on_every_record` | 1 | 37 |
| `a_statement_of_nothing_holds_nothing` | `default` | `a_refused_caller_hears_only_the_refusal` | 0 | 1 |
| `a_first_move_is_asked_of_what_it_would_make` | `default` | `who_may_move_hears_why` | 1 | 37 |
| `a_permit_is_decided_again_at_its_commit` | `default` | `each_commit_had_a_permit_at_its_position` | 3 | 4,609 |
| `a_refusal_writes_nothing` | `default` | `a_refused_request_writes_nothing` | 0 | 1 |
| `a_receipt_shows_what_may_be_read_now` | `default` | `a_receipt_shows_only_what_may_be_read_now` | 2 | 1,608 |
| `one_decision_waits_per_caller` | `default` | `at_most_one_decision_waits` | 2 | 4,074 |
| `an_engine_error_never_permits` | `default` | `an_engine_error_is_never_a_permit` | 0 | 1 |
| `a_read_is_refused_the_same_on_nothing` | `default` | `a_refused_read_tells_nothing` | 0 | 1 |

The steps are `../policy-first`'s; the states searched are more than its RESULTS.md gives, which were counted before its third key.

## The round's plants

`python3 -I plants.py`: each of `../plant-round-2/plants/policy-first.py`'s plants, as the same edit to a scratch copy, run by the round's harness (`../plant-round-2/plants.py`, main's), four threads for each full search and one for each shortest run. Every plant's text occurs once in this model as in `../policy-first`. The round's `+probe` rows and `probe-holds` aren't run: its two probes are properties of this model now. Two plants are new.

| Plant | Size | Caught by (shortest steps) | In `../policy-first` |
|---|---|---|---|
| `control`, `control-two-moves`, `control-long` | each named | hold: 147,630, 56,240 and 2,525,250 states | hold |
| `control-asks-of-every-action` | `default`, a task may ask any action | holds, 208,902 states | holds |
| `repeat-matches-key-and-caller-only` | `default` | `a_refused_caller_hears_only_the_refusal` (1), `a_refused_caller_hears_the_same_on_every_record` (1), `who_may_move_hears_why` (1), `an_engine_error_is_never_a_permit` (1) | the same |
| `repeat-matches-without-the-caller` | `default` | `a_refused_caller_hears_only_the_refusal` (1), `a_refused_caller_hears_the_same_on_every_record` (1), `who_may_move_hears_why` (1) | the same |
| `receipt-body-by-the-grant-at-the-commit` | `default` | `a_receipt_shows_only_what_may_be_read_now` (2) | the same (2) |
| `an-engine-error-is-a-refusal` | `default` | `an_engine_error_is_never_a_permit` (0) | the same (0) |
| `pin-checked-before-the-policy` | `default` | `a_refused_caller_hears_only_the_refusal` (2), and three more (2) | the same |
| `pin-stale-at-its-own-position` | `default` | `who_may_move_hears_why` (1) | the same (1) |
| `a-refused-read-names-its-position` | `default` | `a_refused_read_tells_nothing` (1) | the same (1) |
| `a-read-of-nothing-reads-no-person-as-its-owner` | `default` | `a_refused_read_tells_nothing` (0) | the same (0) |
| `commit-redecides-only-the-policy` | `default` | `each_key_commits_once` (3), `a_first_move_commits_only_on_nothing` (3), `each_commit_applied_its_step_at_its_position` (3) | NOT CAUGHT (206,571 states) |
| `commit-redecides-only-the-policy-asks-of-every-action` | `default`, any action asked | the same three (3) | NOT CAUGHT (403,041 states) |
| `a-refused-commit-of-an-ask-is-journaled` | `default` | `each_commit_had_a_permit_at_its_position` (3), and the four new ones (3) | the first (3) |
| `close-commits-on-a-closed-record` (new) | `default` | `who_may_move_hears_why` (2), `each_commit_applied_its_step_at_its_position` (3) | (not run there) |
| `a-commit-writes-the-wrong-owner` (new) | `default` | `the_record_is_what_its_log_says` (1) | (not run there) |

So every plant of the round is caught by a property, with a run. Two witnesses go unreached under plants that are caught anyway: `a_repeat_is_answered_after_its_callers_grant_went` under `receipt-body-by-the-grant-at-the-commit` and `a-commit-writes-the-wrong-owner`.

The shortest runs of PF-1's plant and the new ones, in this model's steps (requests shortened to caller, action, input, key):

- `commit-redecides-only-the-policy`, and the same with any action asked: `Ask(Member, Open, ForMember, 1)`, `Try(Member, Open, ForMember, 1)`, which commits, `CommitAsked(0)`, which commits the ask on top of it: a second first move on a record that is there, under the key already used. Each of the three properties fails at that state.
- `close-commits-on-a-closed-record`: `Try(Member, Open, ForMember, 1)`, `Try(Member, Close, Plain, 2)`, `Try(Member, Close, Plain, 3)`, the last committing a close on a closed record. `who_may_move_hears_why` sees it a step sooner, at the authorizer's answer.
- `a-commit-writes-the-wrong-owner`: `Try(Member, Open, ForOwner, 1)`: the row says the record is the owner's, the record says the member's.

## Not run

The tie (`models/policy-first-tie` walks `../policy-first`); `races` at any size but `default`; any plant at `long`. This model's additions were written by the agent that reran the round's plants on it, so they have had no independent plant round.
