# The chain-bound model, held to what the second plant round found

> The first `chain-bound`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `chain-bound` or `../chain-bound`, it means that copy as it stood at main `12d937200`.

S-WORK-16, with S-WORK-09's journaled outcome: the length of a chain of follow-ons and the fan-out of each move stay within a bound between one outside call's outcome and the next, counted from the logs. `../chain-bound` is this model as it stood when the second independent plant round (`../plant-round-2/RESULTS-2.md`, 10 November, on main) found three things it doesn't read. C-11's default keeps that model as it is and puts anything new beside it, so this is a copy with those findings in. It is checked to a stated size and proves nothing for any size.

## What it is

As in `../chain-bound`: two actors whose reactions trigger each other, by messages and by a timer armed for now or for later, and each may ask an outside call, which the door sends or refuses before sending. One list holds every commit, each naming the commit that caused it and the count it stored for what follows. A copy of a follow-on can come again, and a holder can restart. `props.rs` walks each commit's causes back and never reads a stored count.

## What is new here

| Finding | What the round showed on `../chain-bound` | Here |
|---|---|---|
| CB-1 | A kernel that refuses a follow-on at the bound, not past it, passed: the bound's property excuses every refused commit | `nothing_within_the_bound_is_refused`: a refused commit is more than the bound from where its chain last started again, by the same walk of causes. With the bound's own property, a commit is refused exactly when it is past the bound. S-WORK-16: the chain and fan-out "stay within a stated kernel bound", and "the follow-on past the bound is refused" |
| CB-2 | `no_follow_on_ends_with_nothing_journaled` read a ghost only the removed rule's branch sets, so a refusal dropped by another road, or a follow-on lost on its way, passed | `each_follow_on_made_is_on_its_way_or_committed`, read from the state and no ghost: each follow-on a receiver decided has its commit in the history, a move or its refusal, and each follow-on a commit made is on its way or has its commit in the history (the receiver's dedup index is read only as a claim the history must bear out). The old property stays. S-WORK-16: the follow-on past the bound "is refused, journaled with its cause and fed to its declared path"; S-WORK-09: every follow-on "ends in a typed outcome journaled with its cause ... and is never dropped" |
| CB-3 (the round's minor one) | A refused commit that still made follow-ons and asked calls passed: only `actions()` held it | `a_refused_commit_causes_nothing`: nothing on its way came from a refused commit, and no commit names one as its cause. S-WORK-16: "the follow-on past the bound is refused" |

CB-3's plant was not caught in the round, and every plant of the round's file must be caught here, so it is in. If Sesh reads "fed to its declared path" as the refusal making a follow-on of its own, that path's commit should carry the refused one's count, and CB-3's property should say so instead.

The two guards CB-1 and CB-3 read were bare conditions in `../chain-bound`, with no race (the `>` of the refusal, and `actions()`'s "not refused"). Here each is a named rule, so `races` takes it out. `nothing_past_the_bound_is_dropped`'s race now names CB-2's property first, so it is shown failing by what the state says, not by the ghost.

## Promises and what fails without each rule

| Rule | Promise it keeps |
|---|---|
| `the_count_comes_from_the_commit` | `no_chain_passes_the_bound_between_outside_calls` |
| `only_a_call_the_door_sent_starts_again` | the same |
| `past_the_bound_is_refused_and_journaled` | the same |
| `a_timer_for_now_counts_on` | the same (S-WORK-16's default line) |
| `nothing_past_the_bound_is_dropped` | `each_follow_on_made_is_on_its_way_or_committed`, and `no_follow_on_ends_with_nothing_journaled` |
| `only_past_the_bound_is_refused` (new name, old guard) | `nothing_within_the_bound_is_refused` |
| `a_refused_commit_makes_nothing` (new name, old guard) | `a_refused_commit_causes_nothing` |
| `each_move_keeps_to_the_fan_out` | `no_move_passes_the_fan_out` |
| `a_second_copy_is_answered_from_the_dedup_index` | `each_follow_on_is_decided_once` |

The witness `a_chain_of_sent_calls_runs_past_the_bound` is what stops the bound being read as "every follow-on since the root". `plants.py` holds the round's plants for `../chain-bound`, each moved onto this model's text where it changed. RESULTS.md says what each came to. This model's author wrote none of `../chain-bound` and none of the round's plants, but chose its own additions, so no independent round has tried them.

## What it leaves out

As in `../chain-bound`: the budgets themselves (S-TENANT-03, S-WORK-09's charge), a tighter bound an app declares, what a refused follow-on's declared path does next (a refused commit makes nothing here), crash faults beyond a restart, and calling modules, whose run counts as one outside call. A copy lost on the wire is `messages`' to keep; CB-2's property is what tells a lost follow-on from a refused one here.

## How the code is tied

No bound on `main`: `docs/NOT-WIRED.md`, "No bound on a chain or a fan-out of follow-ons (S-WORK-16)", unit `follow-on-chains`. Nothing is tied until that lands, and its scenarios must hold each rule above. No finding here fails with no plant, so none is a question for the code.

## Runs

On a workspace, never on the laptop:

```sh
cargo run --release --offline --locked -- check                 # 4 commits, no fault
cargo run --release --offline --locked -- check --size=small    # 3 commits, a copy and a restart
cargo run --release --offline --locked -- races
python3 -I plants.py          # the round's plants, by its harness in ../plant-round-2
```
