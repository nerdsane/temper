# Results of the node-core model, held

> The first `node-core`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `node-core` or `../node-core`, it means that copy as it stood at main `12d937200`.

Run on workspace-temper-v2-3 through `run/ws-run`, under `ulimit -v 12000000`, 10 November 2026: the searches and races at 08:13 to 08:15 UTC at `19c8c2a8a` and again at 08:15 to 08:16 at `3248ba04d` (the same model source), and the plants at 08:18 to 08:24 UTC at `3248ba04d`. Later commits change only this folder's documents. Every search below ran to its end; none stopped and none hit the memory cap. When these ran no check ran this model; `checks/79-models-of-the-rest` has run it since. At the time: its rows for `checks/models-of-the-rest/results.txt` wait for Sesh's words on branch `work/models-held-c-nr-pins`.

## Searches

Four threads each, on a machine other work was sharing, so the seconds are only a guide.

| Arguments | States | Generated | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---|---|
| `--size=default` | 1,729,992 | 6,099,064 | 8.9 | 10 hold | none |
| `--size=two-messages` | 564,408 | 1,854,174 | 3.7 | 10 hold | `the_timer_fires_and_is_durable`: the size has no timer, so the new property is vacuous there |
| `--size=three-epochs` | 195,244 | 652,354 | 1.1 | 10 hold | `a_failed_run_is_rebuilt_and_the_next_commits`: the size has no failures |
| `--size=three-epochs --set CRASHES=2` | 564,556 | 1,963,542 | 3.3 | 10 hold | the same |
| `--size=default --set MAX_TIME=4` | 4,579,343 | 16,783,927 | 26.5 | 10 hold | none |

Every count is `../node-core`'s at the same size (its `RESULTS.md`, and the round's controls): the new property reads the state and changes no step.

## Each rule taken out

`races`, at `default`, gives `../node-core`'s twelve rows exactly, the same property failing at the same length over the same states (`at_most_one_live_run_on_a_node` 7, `a_run_starts_from_its_database` 6, 10 and 13, `every_ok_reply_is_durable` 7, `no_durable_commit_is_lost` 14 and 12, `at_most_one_node_serves` 4 and 2, `each_message_takes_effect_at_most_once` 19, `each_arming_takes_effect_at_most_once` 11, `no_timer_fires_before_its_time` 3): 12 rules taken out, 0 not as required. No rule is new.

## The round's plants

`plants.py`, run by the round's harness (`../plant-round-2/plants.py`, as on `main`): each plant an exact edit to a scratch copy, a full search on four threads, and each property that fails searched again for its shortest run (`--stop=`, one thread).

| Plant | Size | On `../node-core` (the round) | Here |
|---|---|---|---|
| `control`, `control-two-messages`, `control-three-epochs` | each named | holds | holds: 1,729,992, 564,408, 195,244 states |
| `control-bounds-lifted` | `three-epochs` CRASHES=2 | holds | holds, 564,556 states |
| `control-max-time-4` (not the round's: the author's longer clock) | `default` MAX_TIME=4 | not run by the round | holds, 4,579,343 states |
| `fence-releases-held-replies-as-ok` | `default` | `every_ok_reply_is_durable` (10) | the same (10) |
| `a-pass-releases-every-held-reply` | `two-messages` | `every_ok_reply_is_durable` (14) | the same (14) |
| `check-passes-on-the-holder-alone` | `default` | `no_durable_commit_is_lost` (15), `each_arming_takes_effect_at_most_once` (15) | the same (15, 15) |
| `acquire-one-tick-before-the-lease-ends` | `default` | `at_most_one_node_serves` (3) | the same (3) |
| `holder-believes-its-lease-one-tick-longer` | `default` | `at_most_one_node_serves` (4) | the same (4) |
| `renew-without-reading-the-record` | `default` | NOT CAUGHT, explained (1,729,992 states) | NOT CAUGHT, explained, as the round's: 1,729,992 states, the control's count, so the plant reaches no new state |
| `takeover-loads-from-its-own-disk` | `default` | `no_durable_commit_is_lost` (14), `each_arming_takes_effect_at_most_once` (14) | the same (14, 14), and `an_arming_leaves_the_bucket_only_with_its_firing` (17) |
| `a-failed-commit-leaves-its-change-on-disk` | `default` | `no_durable_commit_is_lost` (11) | the same (11) |
| `a-held-reply-dropped-at-the-fence` | `default` | `at_rest_every_send_is_answered` (15) | the same (15) |
| `a-checks-answer-is-lost` | `default` | `at_rest_every_send_is_answered` (17); two witnesses unreached | the same (17), with `a_message_is_answered_ok` and `a_message_refused_at_a_fence_is_sent_again_and_answered_ok` unreached |
| `an-old-epochs-failed-answer-fences-the-new-one` | `three-epochs` | NOT CAUGHT, explained (202,450 states) | NOT CAUGHT, explained, as the round's (202,450 states) |
| `arming-consumed-at-the-run-start` | `default` | NOT CAUGHT (511,972 states) | `an_arming_leaves_the_bucket_only_with_its_firing` (12) |
| `any-commit-consumes-the-arming` | `default` | NOT CAUGHT (1,030,400 states) | `an_arming_leaves_the_bucket_only_with_its_firing` (8) |

Both NC-1 plants are caught by the property the finding asked for, at the round's probe's lengths (12 and 8). Every other plant is caught as on `../node-core`, at the same lengths. The two the round explained stay explained, for its reasons (README): with no clock skew the record's check on a renewal never matters, and a needless fence costs availability, not a promise.

## What did not run

No tie: `Core<A>` doesn't exist yet, as `../node-core`'s README says. No size with clock skew, which `renew-without-reading-the-record` would need to act. No plant at `MAX_TIME=4`. No plant agent other than the one who wrote this model has tried what it adds.
