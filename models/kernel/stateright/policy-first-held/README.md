# The policy-first model, held to what its plants found

> On 13 November (decision 204 (b)), `a_refusal_writes_nothing`'s race is judged by `the_record_is_what_its_log_says`, in place of `a_refused_request_writes_nothing`, which probes the one guarded branch of the step it tests. `docs/MODELS.md` lists this model's remaining races that only show a rule's switch exists.

`../policy-first` with what the second independent plant round (`../plant-round-2/RESULTS-2.md`, its finding PF-1) found that model doesn't read. It stands beside `../policy-first`, as C-11's default puts anything new: `../policy-first` is as it was, and its rows in `checks/models-of-the-rest/results.txt` and its tie are unchanged. It is checked to a stated size and proves nothing for any size.

What it models is `../policy-first`'s, step for step: decision 99 on S-POLICY-06 on one record's actor, with S-COMMIT-03's repeat, S-READ-03's If-Match, S-COMMIT-04's task that asks and then commits, S-AUTH-05's statements and S-AUTH-11's engine error. That README says what each caller and action is, how the properties read the policy apart from `door`, and what it leaves out; all of it holds here. This one says what is new.

## What is new

PF-1: every property of `../policy-first` but one reads what `door` would answer now, and that one, `each_commit_had_a_permit_at_its_position`, reads the ghost `permitted_then`, the policy's half of a commit. Nothing read what a commit wrote. So a task's commit that re-decided only its permit at its position, and not its step, committed a second first move on a record that was there, or a second commit under one key, and every property held. Here four properties read the log itself, replayed row by row from nothing by `props.rs`'s own reading of what a step does (`step_applies`, `after_row`), not by `door` and not by a ghost a commit sets.

| Property | SPEC | Reads |
|---|---|---|
| `each_key_commits_once` | S-COMMIT-03: a repeat "returns the first receipt" and the same key otherwise "is a typed conflict", never a second commit | no two rows share a key |
| `a_first_move_commits_only_on_nothing` | S-COMMIT-04: "a record exists only once a move of one of its type's declared initial actions commits ... as that action on an absent record" | an `Open` row only where the rows before it made no record |
| `each_commit_applied_its_step_at_its_position` | section 0 and S-LOG-01: every move "is checked against its actor's state at the exact log position it fills", a task's commit after its ask (S-COMMIT-04's task) included | each row's step applies on the record the rows before it made: a first move on nothing, a close on an open record, a reopen on a closed one. The step's half, as `each_commit_had_a_permit_at_its_position` is the policy's |
| `the_record_is_what_its_log_says` | S-LOG-01: one ordered log per actor | the record is what its log makes it, replayed from nothing |

The round proposed the first two, and a row ghost `stepped_then` set at each commit for the third. A replay of the log needs no ghost: whatever code path appends a row, the replay reads it. The pin is not read this way, since a row does not keep its `If-Match`; `who_may_move_hears_why` reads the pin at the door.

No step changed, so every state count is `../policy-first`'s.

## Promises and what fails without each rule

`policy-first-held-model rules` lists the 13 rules, `../policy-first`'s, and `races` takes each out and prints the shortest run. `../policy-first`'s README has the table; each rule breaks what it broke there.

## How the code is tied

Not yet. `models/policy-first-tie` walks `../policy-first`'s own source, not this one's; the steps it walks are the same here, so what it holds of the code holds of this model's steps too, and the four log properties are read on nothing of the code.

## Runs

`RESULTS.md` has what each run found. `checks/79-models-of-the-rest` runs this model, at the sizes its results file pins. On a workspace, never on the laptop:

```sh
cargo run --release --offline --locked -- check                   # about four seconds
cargo run --release --offline --locked -- check --size=two-moves
cargo run --release --offline --locked -- check --size=long       # about a minute
cargo run --release --offline --locked -- races
python3 -I plants.py                                              # the round's plants, aimed at this model
```
