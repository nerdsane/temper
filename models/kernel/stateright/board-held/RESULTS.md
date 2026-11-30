# Results of the board model, held

> The first `board`, which this copy began beside, was retired on 13 November (decision 204 (b)): it failed two properties at RESTARTS=2 with no plant, and the ties now walk this copy. Where this file names `board` or `../board`, it means that copy as it stood at main `12d937200`.

Run on workspace-temper-v2-4, 10 November 2026, 03:30 to 03:36 UTC, by plain ssh with a 10 GB address-space cap and `nice` (the workspace's run slots were taken), at commit `df5a919a7`, whose model source is this folder's. The machine was shared, so the seconds are only a guide. Every search below ran to its end. When these ran no check ran this model; `checks/79-models-of-the-rest` has run it since. At the time: its rows for `checks/79-models-of-the-rest` (`default`, `restart`, `restart` at RESTARTS=2, `two-from-one-base`, `two-asks` and `races`, with these words and counts) are on branch `work/models-held-a-board-pins` and wait on Sesh's words, as a change to `checks/` does.

## Searches

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 7,699 | 27,905 | 32 | 0.1 | 12 hold | the two B-1 witnesses |
| `--size=restart` | 22,899 | 75,669 | 40 | 0.4 | 12 hold | the two B-1 witnesses |
| `--size=restart --set RESTARTS=2` | 125,532 | 464,254 | 47 | 1.8 | 12 hold | none |
| `--size=two-from-one-base` | 24,274 | 68,169 | 31 | 0.3 | 12 hold | the two B-1 witnesses, `a_handler_starts_while_a_deploy_waits_for_its_answer`, and `../board`'s four there (it has no moves) |
| `--size=two-actors` | 10,369 | 37,636 | 33 | 0.2 | 12 hold | the two B-1 witnesses |
| `--size=two-deploys` | 180,992 | 647,449 | 46 | 3.5 | 12 hold | the two B-1 witnesses |
| `--size=two-asks` | 977,774 | 4,212,482 | 48 | 24.4 | 12 hold | the two B-1 witnesses |
| `--size=default --set ACTORS=2 --set READS=2` | 382,301 | | | | 12 hold | the two B-1 witnesses |

The two B-1 witnesses are `a_late_write_waits_behind_a_later_lifes_snapshot` and `a_late_control_entry_outlives_the_next_restart`, which need two restarts. Two threads, but four at `two-deploys` and `two-asks`, and one in the plants run for the last row. `restart` has 22,899 states where `../board` has 22,471: each late write's life and each actor's newest stored life are state now. `default`, `two-from-one-base`, `two-actors` and `two-asks` have `../board`'s counts, since nothing restarts there. With RESTARTS=2, `../board` fails two properties with no plant; this model holds there, and every witness is reached.

## Each rule taken out

Each is the shortest run, one thread, at the size named. `../board/README.md` says what each of the first 13 is.

| Rule | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `only_an_admitted_bundle_deploys` | `default` | `the_pointer_moves_only_to_an_admitted_bundle` | 6 | 47 |
| `a_deploy_commits_only_from_its_parent` | `two-from-one-base` | `the_pointer_moves_only_from_its_parent` | 14 | 3,536 |
| `a_start_with_no_end_ends_unknown` | `restart` | `an_admission_ends_under_the_holder_that_began_it` | 9 | 564 |
| `the_row_moves_only_after_the_reply_check` | `default` | `no_handler_decides_under_what_could_drop_out` | 14 | 569 |
| `a_start_waits_for_the_nodes_first_read` | `restart` | `a_position_never_goes_back_along_an_actors_log` | 23 | 10,880 |
| `a_later_reply_never_moves_the_row_back` | `two-asks` | `a_position_never_goes_back_along_an_actors_log` | 23 | 94,590 |
| `open_work_is_read_after_the_row_moves` | `default` | `no_move_lands_under_old_rules_after_the_answer` | 26 | 7,206 |
| `the_answer_waits_for_the_drain` | `default` | `no_move_lands_under_old_rules_after_the_answer` | 24 | 5,874 |
| `the_answer_waits_for_the_older_life` | `restart` | `no_move_lands_under_old_rules_after_the_answer` | 27 | 21,199 |
| `an_answer_reads_the_barrier_row` | `default` | `no_move_lands_under_old_rules_after_the_answer` | 20 | 3,459 |
| `a_position_heard_while_asking_stays_wanted` | `two-asks` | `the_row_catches_up_with_no_one_asking` | 19 | 22,970 |
| `each_ask_remembers_what_it_is_from_before` | `two-asks` | `the_row_catches_up_with_no_one_asking` | 21 | 43,857 |
| `a_restore_stops_at_the_first_snapshot` | `restart` | `no_move_lands_under_old_rules_after_the_answer` | 31 | 41,218 |
| `a_reply_waits_for_its_write` | `default` | `no_move_replies_before_its_write_has_landed` | 10 | 174 |

14 rules taken out, 0 not as required. With two restarts and `a_restore_stops_at_the_first_snapshot` out, four properties fail (13 to 31 steps, in the plants below), so the rule is still needed across lives.

## The round's plants

`plants.py` holds every plant of `../plant-round-2/plants/board.py`, each the same exact edit to a scratch copy, run by the round's harness (`../plant-round-2/plants.py`, from branch `work/plant-round-2` at `d566795cf`, as `PLANT_HARNESS`), one thread unless the row says four. A number after a property is its shortest failing run. Every property named fails on the plant and holds on the model as committed. Each row's witnesses are as the controls' but where it says.

| Plant | Size | Caught by (shortest steps) | On `../board`, in the round |
|---|---|---|---|
| `control` | `default` | holds, 7,699 states | holds, 7,699 |
| `control-restart` | `restart` | holds, 22,899 states | holds, 22,471 |
| `control-two-from-one-base` | `two-from-one-base` | holds, 24,274 states | holds, 24,274 |
| `control-two-actors` | `two-actors` | holds, 10,369 states | holds, 10,369 |
| `control-two-deploys` | `two-deploys`, four threads | holds, 180,992 states | not run |
| `control-two-asks` | `two-asks`, four threads | holds, 977,774 states | holds, 977,774 |
| `control-bounds-lifted-restarts` | `restart` RESTARTS=2 | **holds**, 125,532 states, every witness reached | fails with no plant (B-1): 30, 32 |
| `control-bounds-lifted-restarts-without-the-window` | the same, `a_restore_stops_at_the_first_snapshot` out | `the_pointer_moves_only_from_its_parent` (13), `the_row_catches_up_with_no_one_asking` (21), `a_position_never_goes_back_along_an_actors_log` (29), `no_move_lands_under_old_rules_after_the_answer` (31) | the round's variant, 13 to 31 |
| `control-bounds-lifted-work` | `default` ACTORS=2 READS=2 | holds, 382,301 states | holds, 382,301 |
| `a-move-takes-its-bundle-at-landing` | `default` | `each_move_runs_under_what_the_pointer_named` (22) | 22 |
| `drain-counts-only-moves` | `default` | `a_read_after_the_answer_is_under_the_new_rules` (24) | 24 |
| `drain-ends-once-a-write-has-landed` | `default` | `a_read_after_the_answer_is_under_the_new_rules` (24) | 24 |
| `drain-ends-at-the-reply-before-the-write-lands` | `default` | `no_move_replies_before_its_write_has_landed` (10), `no_move_lands_under_old_rules_after_the_answer` (25), `a_read_after_the_answer_is_under_the_new_rules` (26) | 25, 26 |
| `answer-once-adopted-not-once-drained` | `default` | `no_move_lands_under_old_rules_after_the_answer` (23), `a_read_after_the_answer_is_under_the_new_rules` (23) | 23, 23 |
| `a-deploys-signal-to-its-node-is-lost` | `default` | `the_row_catches_up_with_no_one_asking` (18) | 18 |
| `restart-loses-the-older-lifes-owner-records` | `restart` | `no_move_lands_under_old_rules_after_the_answer` (27) | 27 |
| `the-older-life-settles-at-a-claim-before-its-snapshot` | `restart` | `no_move_lands_under_old_rules_after_the_answer` (30) | 30 |
| `a-handler-starts-before-its-actors-first-snapshot` | `restart` | `a_position_never_goes_back_along_an_actors_log` (27) | 27 |
| `a-restart-keeps-the-older-lifes-row` | `restart` | `the_row_catches_up_with_no_one_asking` (20) | 20 |
| `writes-land-out-of-their-handlers-order` | `default` | `a_position_never_goes_back_along_an_actors_log` (24) | 24 |
| `the-control-actor-serves-before-its-snapshot` | `restart` | `the_pointer_moves_only_from_its_parent` (11), `the_row_catches_up_with_no_one_asking` (20) | 11, 20 |
| `a-move-replies-before-its-write-lands` | `restart` | **`no_move_replies_before_its_write_has_landed` (10)** | not caught, explained |
| `starts-wait-while-a-deploy-is-unanswered` | `default` | **`no_gap_while_a_deploy_waits_for_its_answer` (14)**, and `a_handler_starts_while_a_deploy_waits_for_its_answer` not reached | not caught (B-2) |
| `the-node-takes-a-signal-while-an-ask-is-out` | `default` | not caught, 7,836 states | not caught, explained |
| `the-node-takes-a-signal-while-an-ask-is-out-two-deploys` | `two-deploys`, four threads | not caught, 202,245 states | not caught, explained |
| `b-1-the-window-from-this-lifes-flag` | `restart` RESTARTS=2 | `the_pointer_moves_only_from_its_parent` (14), `a_position_never_goes_back_along_an_actors_log` (30), `no_move_lands_under_old_rules_after_the_answer` (32) | is `../board` |
| `b-1-a-restart-drops-an-older-lifes-late-control-entry` | `restart` RESTARTS=2 | no property fails (74,913 states); `a_late_control_entry_outlives_the_next_restart` not reached | is `../board` |

Two plants retarget the round's text: this model's `Reply` guard also reads its rule `a_reply_waits_for_its_write`, so `a-move-replies-before-its-write-lands` puts `false &&` before both, and `drain-ends-at-the-reply-before-the-write-lands` edits the same block in its new words. The round's three `variant-window-across-lives` runs were its fix for B-1, which this model now is: they are the two-restart controls above, and the two `b-1-` plants put each half of B-1 back.

What the new rows show, in words:

- **B-1.** Put back the per-life flag alone and three properties fail at two restarts. Two are the round's (30 and 32 steps). The third, in 14 steps, is new: life 0 deploys and dies with the deploy on the wire; life 1 stores its control snapshot and deploys the same bundle from its parent; life 1 dies; life 2 has stored nothing, so the flag lets life 0's deploy land, and the pointer moves from a bundle that isn't its parent. `../board` can't show it because its `Restart` dropped life 0's late entry at the second restart: there the two halves of B-1 hid each other. Put back the drop alone and no property fails, as none can when a write that may land later never does; the witness that the entry outlives the next restart goes unreached, which the held rows for `checks/79-models-of-the-rest` would catch, since they pin it reached at RESTARTS=2.
- **B-2.** With the freeze, a deploy lands while the node's row names bundle 0 and a move's budget is left, and no handler can start: 14 steps.
- **`a-move-replies-before-its-write-lands`**, which the round explained as `node-core`'s S-LOG-02, is caught here in 10 steps: a move starts, replies with its write still on its way, and leaves `open`. That is S-LOG-02 for a handler's own reply, and the drain's premise.
- **`the-node-takes-a-signal-while-an-ask-is-out`**, at both sizes, is still not caught, and should not be: each ask keeps its own `from_before_a_hearing` (`../board`'s F-2 fix), so what was heard wanted is kept, and taking a turn while an ask is out is safe. SPEC asks for no such wait. It is the guard F-2 made unnecessary, as the round said.

## Not run

Three restarts; two restarts at `two-actors`, `two-asks` or `two-deploys`; the ties, which compile `../board`'s source, so nothing walks this model against the code; any plant at `two-asks` but the control.

## Plant round 3 (an independent round)

Twelve plants by an agent that wrote none of this model (`plants-round-3.py`, `RESULTS-round-3.md`), at every size above, on workspace-temper-v2-5. Ten caught. `the-signal-waits-for-the-deploy-to-land` is safe here: a late deploy lands only before a life's control snapshot, and that life's first read of the pointer follows it (S-CLUSTER-02's start). One finding:

**BH-R3-1. An admission's end can be journaled twice.** No property needs `EndAdmission`'s guard against a second end: with it gone and the deploy reading the latest end, a proposal refused and then ended as admitted deploys (10 steps), and every property holds at four sizes (`two-asks` ran out of memory). S-VERIFY-02 (a refused admission ends in a typed outcome), S-VERIFY-08 (final for that proposal), S-WORK-07 (one end). Proposed property: `a_deploy_follows_the_first_end_of_its_proposal`, which holds on this model at every size above and fails on the plant in 10 steps.

## Plant round 3's miss, closed (models-round4, 10 November)

BH-R3-1's two properties, `a_deploy_follows_the_first_end_of_its_proposal` and `a_proposal_ends_once`, are in the model now (README, "From the third plant round"). Runs on workspace-temper-v2-10 through `run/ws-run` (a run slot), at the sources of `work/models-round4` da94b5b1e:

| Size | States | Properties | Witnesses not reached |
|---|---:|---|---|
| `default` | 7,699 | 14 hold | the two B-1 witnesses, as before |
| `restart` | 22,899 | 14 hold | the same two |
| `restart --set RESTARTS=2` | 125,532 | 14 hold | none |
| `two-from-one-base` | 24,274 | 14 hold | the same seven as before |
| `two-asks` | 977,774 | 14 hold | the two B-1 witnesses |

The counts are those before: the properties read the control log and change no step. `races`: 14 races, each as required.

Plant round 3's twelve plants, rerun by its own harness: each caught where it was, and `an-admission-ends-twice-and-the-deploy-reads-the-last` now caught at `default`, `restart`, RESTARTS=2 and `two-from-one-base` by `a_proposal_ends_once` (8) and `a_deploy_follows_the_first_end_of_its_proposal` (10); at `two-asks` the plant ran out of its 8 GB again, as in the round, so no result there. `the-signal-waits-for-the-deploy-to-land` still holds, safe (README). This model's own 27 plants (`plants.py`): each as the table above records, `the-node-takes-a-signal-while-an-ask-is-out` (both sizes) and `b-1-a-restart-drops-an-older-lifes-late-control-entry` still holding, as explained.

Plant round 4 then added two more properties, `no_gap_while_an_admission_runs` and `a_reply_check_passes_only_what_has_landed` (`RESULTS-round-4.md`). With them in, at `work/models-round4` 8abca00d7, 16 properties hold at all five sizes with the counts above, the same witnesses are unreached, and 14 races are as required. This model's own plants and plant round 3's, rerun there, come to the same results, `the-signal-waits-for-the-deploy-to-land` still holding as explained.
