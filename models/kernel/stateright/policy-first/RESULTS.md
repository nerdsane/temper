# Results of the policy-first model

The first runs were on a workspace at commit `e8618871a`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default`, at `e8618871a` | 13,209 | 71,911 | 8 | 2.4 | 11 hold | none |
| `--size=default`, three keys and the pin as S-READ-03 reads it, at `238b56bc9` | 147,630 | | | 19.2, 4 threads on a machine at load 100 | 11 hold | none of 9 |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `default` | `a_refused_caller_hears_only_the_refusal` | 0 | 1 |
| `default` | `a_used_key_tells_a_stranger_nothing` | 1 | 22 |
| `default` | `a_repeat_gets_its_first_receipt` | 2 | 222 |
| `default` | `a_repeat_gets_its_first_receipt` | 2 | 213 |
| `default` | `a_refused_caller_hears_the_same_on_every_record` | 1 | 22 |
| `default` | `a_refused_caller_hears_only_the_refusal` | 0 | 1 |
| `default` | `who_may_move_hears_why` | 1 | 22 |
| `default` | `each_commit_had_a_permit_at_its_position` | 3 | 1,556 |
| `default` | `a_refused_request_writes_nothing` | 0 | 1 |
| `default` | `a_receipt_shows_only_what_may_be_read_now` | 2 | 525 |
| `default` | `at_most_one_decision_waits` | 2 | 1,279 |
| `default` | `an_engine_error_is_never_a_permit` | 0 | 1 |
| `default` | `a_refused_read_tells_nothing` | 0 | 1 |

13 rules taken out, 0 not as required.

## The walk against the code

`models/policy-first-tie` walks this model against the machine a node makes for an app's actor under its own Cedar authorizer (its README says how). Run on workspace-temper-v2-7, at load about 100 on 16 cores, on 9 November 2026.

**Finding, in the model: a pin on a log with no commit.** The first walk that ran, at `5e07478e3`, stopped on seed 2 at the first step:

```
policy-first-tie: default seed 2: Request { caller: Member, act: Open, input: ForMember, key: Some(1), if_match: Some(0) }: the model says IfMatch { at: 0 } and the machine (Applied { position: 0 }, Some(0))
```

The model called a pin stale whenever it wasn't the log's last position, so a pin of 0 on an empty log was stale. S-READ-03 says a write is a conflict when "its record has moved past that position", and a record no commit wrote has moved past nothing, which is what `run_write` does. So the model was wrong, and `moved_past` now says a pin is stale only once its record's last commit is past it, in `authorizer` and in `props.rs`'s reading. With that, a fresh write could no longer meet a stale pin at these sizes: two keys, each committing once, are both used by the time the record has moved twice, and the walk reached 0 stale pins in 12,000 steps. So the model has a third key, and a witness, `a_member_is_told_its_pin_is_stale`, that it's reached. The default size went from 13,209 states to 147,630, and every property still holds and every rule is still needed (13 races, 0 not as required). `checks/models-of-the-rest/results.txt` says the same.

**The walk at `238b56bc9`:**

```
policy-first-tie: 40 walks at each of 2 sizes, 2400 steps, 240 commits (17 asked first), and on the states reached 695 receipts, 2962 key conflicts, 66 stale pins, 8695 policy refusals, 6541 engine errors, 163 records not there and 9600 reads, the model and the machine at one on each
```

and with each rule out of the model, the first disagreement:

| Rule out | Where the walks found the two apart |
|---|---|
| `policy_decides_before_the_step` | a member's `Close` with the deep input on nothing: the model says `NotFound { at: 0 }`, the machine an engine error |
| `a_conflict_goes_only_to_who_may_move` | a member's undeclared action under a used key: the model says `KeyConflict`, the machine `UndeclaredAction` |
| `a_repeat_comes_before_the_policy` | seed 12, a member's repeat of its `Open` after its grant went: the model says `PolicyRefused`, the machine `Replayed { position: 0 }` |
| `a_repeat_comes_before_if_match` | a pinned request on a record that moved twice: the model says `IfMatch { at: 2 }`, the machine an engine error, decided first |
| `a_refusal_names_no_position` | the owner's `Reopen`: the model says `PolicyRefused { at: Some(1) }`, and the caller hears no position |
| `a_statement_of_nothing_holds_nothing` | seed 2, an anonymous caller's `Close` on nothing: the model says `NotFound { at: 0 }`, the machine `PolicyRefused` |
| `a_first_move_is_asked_of_what_it_would_make` | the owner's `Open` for the member on a record it owns: the model goes on to `KeyConflict`, the machine says `PolicyRefused` |
| `a_permit_is_decided_again_at_its_commit` | seed 7, a member's asked `Open` committed after its grant went: the model commits it, the machine refuses it |
| `a_refusal_writes_nothing` | the owner's `Open` for the member, refused: the model writes a row, the machine none |
| `an_engine_error_never_permits` | a member's `Close` with the deep input: the model says `NotFound`, the machine an engine error |
| `a_read_is_refused_the_same_on_nothing` | the owner's read of nothing: the model says `Absent { at: 0 }`, the machine refuses it |

Taken out, `a_receipt_shows_what_may_be_read_now` and `one_decision_waits_per_caller` left the two at one, as the tie's README says: a receipt on `main` has no body, and a pending decision is the control actor's. So they aren't in `walks.txt`.

The whole run, the walks and the eleven without, took 62 s of CPU (5 min of wall clock at that load).

**Guards taken out of the code.** On a scratch commit, `77772770b`, never pushed, `tmp-mut/mutate.py` took out one guard of the production code at a time, built the tie and ran its walk, on workspace-temper-v2-10. With none out the walk agreed (the line above). Each guard out, the first line the walk printed:

| Guard taken out | Rule it stands for | What the walk printed |
|---|---|---|
| `run_write` asks no `refused_first` of a used key | `a_conflict_goes_only_to_who_may_move` | a member's undeclared action under a used key: the model says `Undeclared`, the machine `KeyConflict` with position 0 |
| `run_write` asks the policy before a repeat's receipt | `a_repeat_comes_before_the_policy` | seed 12, a member's repeat after its grant went: the model says `FirstReceipt { position: 0 }`, the machine `PolicyRefused` |
| `asked_first` reads a first move against what is there | `a_first_move_is_asked_of_what_it_would_make` | the owner's `Open` for the member: the model says `PolicyRefused`, the machine `KeyConflict` with position 0 |
| `asked_first` asks a move on nothing of the authorizer itself, not `of_nothing` | `a_statement_of_nothing_holds_nothing` | a stranger's pinned `Close`: the model says `PolicyRefused`, the machine an engine error, "could not be evaluated" |
| `commit_journaling` journals a refused request's refusal | `a_refusal_writes_nothing` | the owner's refused `Open`: "was answered PolicyRefused and the machine wrote rows" |
| `as_its_caller_hears` keeps the position for a caller the policy stopped | `a_refusal_names_no_position` | the owner's `Reopen`: the model says `PolicyRefused { at: None }`, the caller hears position 0 |
| `read_of_nothing` answers a read of nothing to anyone | `a_read_is_refused_the_same_on_nothing` | the owner's read of nothing: the model says `Refused`, the machine `Absent` |
| `CedarAuthorizer::reach_move` spends past its budget and decides | `an_engine_error_never_permits` | a member's `Close` with the deep input: the model says `EngineError`, the machine `NoSuchRecord` |

All 8 fail the walk. `policy_decides_before_the_step`, `a_repeat_comes_before_if_match` and `a_permit_is_decided_again_at_its_commit` have no one guard in the code to take out: the order is `run_write`'s whole shape, and a commit runs the one `decide` whether a task asked first or not. They are walked from the model's side only.
