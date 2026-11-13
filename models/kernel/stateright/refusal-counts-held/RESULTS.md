# Results of refusal-counts-held

> The first `refusal-counts`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `refusal-counts` or `../refusal-counts`, it means that copy as it stood at main `12d937200`.

Every run below ran on workspace-temper-v2-7 through `ws-run`, on 10 November 2026 between 08:17 and 08:37 UTC, at commit `51f771289` (this model as first committed; since then only `README.md` and this file changed), under an address-space cap (`ulimit -v 12000000`; the plants harness's own cap is 10 GB), on a machine other work was sharing, so the seconds are only a guide. A search marked no result stopped at the memory cap and says nothing. When these ran no check ran this model; `checks/79-models-of-the-rest` has run it since. At the time: its rows for `checks/models-of-the-rest/results.txt`, which would pin each word and state count, change a check, so they wait for Sesh's words (`run/LANDING.md` rule 7) on branch `work/models-held-d-sprt-pins`.

## With no plant

Four threads each.

| Arguments | States | Generated | Depth | Seconds | Properties | Witnesses not reached |
|---|---:|---:|---:|---:|---|---|
| `--size=default` | 1,084,924 | 6,199,253 | 36 | 5.2 | 8 hold | none |
| `--size=small` | 20,770 | 83,293 | 25 | 0.1 | 8 hold | `a_replaced_holder_loses_what_reached_it` (`small` has no holder crash) |
| `--size=small --set DROPS=2 --set NODE_CRASHES=2` | 54,362 | | | | 8 hold | the same |
| `--size=three-periods` | no result: past 34,230,879 states at 180 s, then the memory cap (twice, once by the harness) | | | | | |

`default` is the size `../refusal-counts`'s README and RESULTS name; `small` and `three-periods` are in its code. `three-periods` had no result in the round either (past 31M states at its 10 GB cap). Against `../refusal-counts`, `default` has 1,084,924 states, not 1,058,510, and `small` 20,770, not 20,558: the new rule holds the clock back until what ended is sent, and `sent_ever` remembers each send. `log_at_the_period_start` adds none (README).

## Each rule taken out

`races`, one thread. 6 races, 0 not as required. Each is the shortest run to the first property its rule names.

| Rule | Size | What fails | Steps | States searched |
|---|---|---|---:|---:|
| `each_key_once` | `default` | `each_key_is_committed_once` | 9 | 9,101 |
| `one_commit_a_period` | `default` | `at_most_one_commit_a_period` | 9 | 7,871 |
| `a_period_is_sent_once_it_ends` | `default` | `a_count_committed_is_the_count_refused` | 5 | 997 |
| `kept_until_committed` | `default` | `a_node_lets_go_only_of_what_a_commit_holds` | 3 | 92 |
| `a_send_is_due_by_the_next_period` (new) | `default` | `a_crash_loses_unsent_only_the_newest_periods` | 4 | 288 |
| `nothing_for_a_period_with_none` | `default` | `nothing_is_committed_for_a_period_with_none` | 4 | 663 |

The steps of `../refusal-counts`'s five are its own. The new rule's run: `Refuse(0)`, `Tick`, `Tick`, `CrashNode(0)`: the clock passed period 0 and the one after it with period 0's count never sent, and the crash loses it.

## The round's plants

`python3 -I plants.py`: each of `../plant-round-2/plants/refusal-counts.py`'s plants, as the same edit to a scratch copy, run by the round's harness (`../plant-round-2/plants.py`, main's), four threads at `default` and `three-periods`, one at `small` and for each shortest run. Every plant's text occurs once in this model as in `../refusal-counts`. The round's `+probe` rows and `probe-holds` aren't run: its probes and its send-due step are this model's own. One run is new: `send-waits-for-the-last-period-unguarded`, the round's plant with this model's new rule out as well.

| Plant | Size | Caught by (shortest steps) | In `../refusal-counts` |
|---|---|---|---|
| `control`, `control-small` | each named | hold: 1,084,924 and 20,770 states | hold |
| `control-three-periods` | `three-periods` | no result: the memory cap, past 29M states | the same |
| `control-bounds-lifted` | `small` DROPS=2 NODE_CRASHES=2 | holds, 54,362 states | holds |
| `arrive-adds-a-resend` | `small` | full search: no result (an added count has no bound); `arrive-adds-a-resend-shortest`: `a_count_committed_is_the_count_refused` (7) | the same (7) |
| `arrive-overwrites` | `default` | NOT CAUGHT, explained (1,084,924 states, the control's) | the same |
| `each-key-once-against-the-last-commit` | `three-periods`, and at `default` | full search: no result at either (the log grows with no bound); `-shortest`: `each_key_is_committed_once` (14) | the same (14) |
| `node-lets-go-once-its-count-reached-the-holder` | `default` | `only_a_nodes_crash_loses_a_count` (8) | the same (8) |
| `a-commit-is-heard-before-it-is-durable` | `default` | `only_a_nodes_crash_loses_a_count` (10) | the same (10) |
| `a-new-holder-forgets-it-committed-this-period` | `default` | `one_log_entry_a_period` (12) | NOT CAUGHT |
| `key-without-its-node` | `small` | `a_count_committed_is_the_count_refused` (5), `nothing_is_committed_for_a_period_with_none` (5) | the same (5, 5) |
| `each-refusal-its-own-commit` | `default` | `one_log_entry_a_period` (8); `one_commit_holds_two_nodes` not reached | NOT CAUGHT, the witness unreached |
| `send-waits-for-the-last-period` | `default` | `only_a_nodes_crash_loses_a_count` (5) | NOT CAUGHT |
| `send-waits-for-the-last-period-unguarded` (new) | `default`, without `a_send_is_due_by_the_next_period` | `a_crash_loses_unsent_only_the_newest_periods` (4) | (no such rule there) |

So every plant of the round that breaks a promise SPEC makes is caught by a property, with a run. `arrive-overwrites` is the round's explained one: a period's count is fixed once the period ends except after a crash, so a lower copy can only overwrite after the node crashed, which the properties excuse.

The shortest runs of the three the round found unguarded, in this model's steps:

- `a-new-holder-forgets-it-committed-this-period`: `Refuse(0)`, `Refuse(1)`, `Tick`, `Send(0, 0)`, `Send(1, 0)`, `Arrive(0)`, `Send(0, 0)`, `Commit`, `Arrive(0)`, `ReplaceHolder`, `Arrive(0)`, `Commit`: the new holder commits node 1's count in the period node 0's was committed in.
- `each-refusal-its-own-commit` (SPEC's planted variant): `Refuse(0)`, `Refuse(1)`, `Tick`, `Send(0, 0)`, `Send(1, 0)`, `Arrive(0)`, `Arrive(0)`, `Commit`: one step writes two entries.
- `send-waits-for-the-last-period`: `Refuse(0)` three times, `CrashNode(1)`, `Tick`. Node 0 may not send period 0 before the last period, the clock may not pass period 1 with period 0 unsent, and with the one crash spent there is nothing left to do: period 0's count is in no commit and no crash lost it. With the send-due rule out as well, the clock goes on and the crash's loss itself is read: `Refuse(0)`, `Tick`, `Tick`, `CrashNode(0)`.

## Not run

`three-periods`, at the memory cap (no result); `races` at any size but `default`; causes, which one count per key stands for. This model's additions were written by the agent that reran the round's plants on it, so they have had no independent plant round.
