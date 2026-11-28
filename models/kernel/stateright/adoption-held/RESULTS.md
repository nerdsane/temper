# adoption-held: what ran

At `40127bf9c0` (branch `v2-host/adoption-model`, from main `2a48059b22`), on warm-12, job `v2-models-proofs-1795856649-86072`
(submit log `v2-models-proofs-20261128T090113Z-85952`), `--threads=8`. Each size is a complete search (BFS, exhaustive).

| Size | At main (`--set AT_MAIN=1`) | Held (the four fixes in) |
|---|---|---|
| `default` (MEMBERS 1, DEPLOYS 1, ASKS 1, REQUESTS 1, FAULTS 1, LISTING_FAULTS 1, STOPS 1, HANDLERS 1) | 25,085 states; FAILS `no_answer_while_an_older_life_can_write`, `every_deploy_this_life_heard_of_is_adopted`, `every_asked_deploy_is_answered` | 51,797 states; all 6 hold, all 5 witnesses reached |
| `restart` (RESTARTS 1, ASKS 2, no faults) | 4,263; FAILS both liveness properties | 5,217; all 6 hold |
| `polls` (ASKS 3, no faults) | 7,608; FAILS both liveness properties | 10,359; all 6 hold |
| `two-deploys` (DEPLOYS 2, ASKS 2, FAULTS 1) | 35,792; FAILS both liveness properties | 44,528; all 6 hold, all witnesses reached |
| `fresh` (OLDER_LIFE 0) | 4,361; FAILS both liveness properties | 6,666; all 6 hold |

At every size `nothing_is_adopted_past_the_journal`, `the_row_never_moves_back` and `no_answer_while_an_old_handler_is_open`
hold at main too: what the code adopts is always in the journal and in its order; what goes wrong is that it stops.
Sizes with no faults or no handler leave `a_failed_ask_waits_to_ask_again` or `an_answer_waits_for_a_drain` unreached there.

`races`, the same job: 6 races, 0 not as required. Each rule out of the held model at `default`:

| Rule out | Fails | Steps | States |
|---|---|---|---|
| `the_older_life_is_looked_at_again_each_turn` | `every_asked_deploy_is_answered` | 10 | 7,355 |
| `a_turn_takes_off_only_the_rows_it_read` | `every_deploy_this_life_heard_of_is_adopted` | 11 | 15,682 |
| `a_failed_listing_settles_nothing` | `no_answer_while_an_older_life_can_write` | 5 | 540 |
| `a_node_behind_takes_its_turn_on_an_empty_board` | `every_deploy_this_life_heard_of_is_adopted` | 8 | 3,573 |
| `the_answer_waits_for_the_older_life` | `no_answer_while_an_older_life_can_write` | 5 | 535 |
| `the_answer_waits_for_the_drain` | `no_answer_while_an_old_handler_is_open` | 13 | 22,235 |

The first run, at `bdaae3fd41` (job `v2-models-proofs-20261128T085245Z-6924`), had three fixes: the held model still failed
both liveness properties at `default`, `two-deploys` and `fresh`, by a failed first ask on an empty board. That is the fourth
fix, and `models/adoption-tie/RESULTS.md` replays it through the code.
