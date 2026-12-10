# board-fence-held: results

Commit b5fced8e7d (the model), on a warm workspace (job `v2-evolve-B-model-20261201T020221Z-78719`, which printed that
HEAD; exit 0). Stateright BFS, exhaustive, 8 threads. Every size: WINDOW 1, FLIGHT 1, TIME 2.

## The rule under the fence

Every property holds at each of these sizes, `no_move_lands_under_old_rules_after_the_answer` included.

| Size | Unique states | Witnesses not reached |
|---|---|---|
| `default` | 114,174 | the five that need a restart |
| `restart` | 1,791,086 | B-1's two, which need two restarts (as in board-held) |
| `two-restarts` (MOVES 1) | 5,925,436 | none |
| `restart --set RESTARTS=2` | 22,170,760 | none |
| `two-actors` | 145,788 | the five that need a restart |
| `two-from-one-base` | 128,166 | as board-held (no moves), and the five that need a restart |
| `two-asks` | 13,719,585 | the five that need a restart |
| `restart-claims` (board-held's settle) | 747,122 | B-1's two, and `the_fence_holds_an_answer_back` (no fence there) |

B's witnesses, reached at `restart` and above: `an_older_lifes_write_lands_in_a_later_life`,
`the_fence_holds_an_answer_back` and `a_life_after_a_clean_end_answers_at_once`.

## Each of the fence's rules taken out

Each breaks `no_move_lands_under_old_rules_after_the_answer`.

| Taken out | Size | Whole check | Shortest run (`races`) |
|---|---|---|---|
| `the_fence_covers_the_whole_window` (fence a tick short) | `restart` | FAILS, 1,633,797 states | 29 steps, 977,428 states |
| `an_unclean_end_sets_the_fence` (a crash taken as clean) | `restart` | FAILS, 743,478 states | 27 steps, 398,213 states |
| `a_clean_end_keeps_an_older_fence` | `two-restarts` | FAILS, 4,781,342 states | 28 steps, 2,403,054 states |
| `the_answer_waits_for_the_older_life` (no settle) | `restart` | FAILS, 2,542,402 states | 27 steps, 931,657 states |
| `the_provider_refuses_an_expired_signature` | `restart` | FAILS, 3,394,277 states | 31 steps, 2,081,617 states |

`races`: 18 races, 0 not as required. `a_restore_stops_at_the_first_snapshot` is raced at `restart-claims` (31 steps), where
it is what keeps the rule.

The fence a tick short, the shortest run: life 0 signs a move at tick 0 and dies at tick 2, leaving a fence of 2 where
3 is owed. Life 1 deploys and its answer passes at tick 2, and the tick-0 put lands at tick 2, still inside its window.

## The assumption

| Size | Settle | Result |
|---|---|---|
| `zombie` | fence | `no_move_lands_under_old_rules_after_the_answer` FAILS, 5,504,157 states, 38 steps |
| `zombie-claims` | claims | holds, 1,872,863 states |

In the failing run, the dead life's process signs a put at tick 3, after the fence has passed. The deploy is answered, and
the put lands before the new life's first snapshot of that actor. The fence bounds only a process that has stopped
signing. Claims fence one that still signs. The model states this; it doesn't prove that the code's process is gone.

## Not checked

`cargo fmt --check` on this folder reports diffs: in lines kept unchanged from board-held, and in some new ones. No check
runs rustfmt on these model crates.
