# Results of the board model

Run on a workspace at commit `e8618871a`, 9 November 2026, with 6 threads, on a machine other work was sharing, so the seconds are only a guide. Every search below ran to its end. `checks/79-models-of-the-rest` pins each word and each state count.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 7,699 | 27,905 | 34 | 0.1 | 10 hold | none |
| `--size=restart` | 22,471 | 74,431 | 40 | 0.7 | 10 hold | none |
| `--size=two-from-one-base` | 24,274 | 68,169 | 30 | 0.6 | 10 hold | `a_move_commits_while_a_deploy_waits_for_its_answer`, `a_handler_outlives_the_swap`, `a_move_under_the_old_rules_lands_before_the_answer`, `a_move_runs_under_the_new_bundle` |
| `--size=two-asks` | 977,774 | 4,212,482 | 47 | 32.5 | 10 hold | none |

## Each rule taken out

Each is the shortest run, one thread, at the size named. The README says what each rule is.

| Size | What fails | Steps | States searched |
|---|---|---:|---:|
| `default` | `the_pointer_moves_only_to_an_admitted_bundle` | 6 | 47 |
| `two-from-one-base` | `the_pointer_moves_only_from_its_parent` | 14 | 3,536 |
| `restart` | `an_admission_ends_under_the_holder_that_began_it` | 9 | 478 |
| `default` | `no_handler_decides_under_what_could_drop_out` | 14 | 569 |
| `restart` | `a_position_never_goes_back_along_an_actors_log` | 23 | 10,378 |
| `two-asks` | `a_position_never_goes_back_along_an_actors_log` | 23 | 94,590 |
| `default` | `no_move_lands_under_old_rules_after_the_answer` | 26 | 7,206 |
| `default` | `no_move_lands_under_old_rules_after_the_answer` | 24 | 5,874 |
| `restart` | `no_move_lands_under_old_rules_after_the_answer` | 27 | 20,723 |
| `default` | `no_move_lands_under_old_rules_after_the_answer` | 20 | 3,459 |
| `two-asks` | `the_row_catches_up_with_no_one_asking` | 19 | 22,970 |
| `two-asks` | `the_row_catches_up_with_no_one_asking` | 21 | 43,857 |
| `restart` | `no_move_lands_under_old_rules_after_the_answer` | 31 | 40,270 |

13 rules taken out, 0 not as required.

## The walk against the code

`models/board-row-tie` walks this model's node against the real `Pointers::turn`, `ServedMachine::can_serve` and the control actor's `AnswerOf`, with the board as rows in memory. Its README says how. Run on a workspace at `f9f94f3c`, 9 November 2026, 5 min 12 s of wall clock (1 min 40 s of CPU) on a machine other work was sharing:

```
board-row-tie: 300 walks at each of 4 sizes, 120000 steps, 39068 turns, 326 swaps, 104 drains, 23 handlers between a turn and its row, 682 barrier passes, 665 answers, 1823 waiting starts, 15 loads for an older life, the model and the code at one on each; 992 positions told ahead of what the model's node hears (F-4), and 30501 turns where the code's older life waited for an ask the model's didn't (F-3)
```

Then each of the eight rules it holds was taken out of the model, and each run found the two apart. The tie's README has the line each printed, and the line each printed with the guard taken out of the code instead.

- **F-1 is fixed in the code, and the walk holds it.** With 23 handlers started between a turn that moved the row and the row's move on the board, the code's drain held each one that read the old row. With F-1's order put back in the code on a scratch tree, the walk fails: `the code drains {1} and the model's node {1, 2}`. It rests on whatever drives the node doing a turn's work before the next turn, which `temper-serve`'s `keep_the_pointers` does.
- **F-2 is fixed in the code, and the walk holds it** at `two-asks`, two asks out by moving the clock: each ask's reply clears only what was wanted when it began.

### F-3. The code settles an older life only when asked, and the model's first life is settled from its start

`Pointers` settles an app's older life only on a turn that reads a `Counts` row, which only an ask for an answer writes, in every life, the first included. It looks again only when asked again, and an actor this life has claimed whose first snapshot is on its way counts as unsettled. The model's first life starts settled, a later one settles with no second ask, and it waits only for the actors an older life names. So the code's barrier passes later than the model's, never sooner: a deploy's first ask in each life is told it waits, and a later life's answer can take a second ask once each older actor's snapshot is stored. Nothing the model holds breaks, since an answer only ever goes to someone asking. In 30,501 turns the model's node would have given the answer and the code's older life wasn't settled: the walk counts those and doesn't take the model's step there. The model is what should change, so that it holds what the code does: `older_life_settled` false at every life's start, and a settle that takes its ask. The `deploy-board` unit's, small.

### F-4. The code's control actor tells its node the head on every request

`run_control` tells the node the head on every request it answers while the node hasn't adopted it: a proposal, an admission's end, a read of the pointer, an ask for an answer. The model's node hears only a deploy, an ask for an answer and a start that waits, as `AskAnswer`'s own comment says it should hear any. So the code's node reads its pointer sooner, which nothing the model holds forbids. The walk puts on the board only what the model's step tells, and counted 992 tells ahead of what the model's node knew. The `deploy-board` unit's, small: the model's `Propose` and `EndAdmission` could tell the head too.
