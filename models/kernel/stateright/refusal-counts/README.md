# The refusal-counts model

S-OBSERVE-07: each node that refused requests sends its counts, keyed by node and period, and keeps them until they are committed, and the app's control actor commits what reached it at most once a period. No other model reads this. It is checked to a stated size and proves nothing for any size.

## What it is

Nodes refuse requests while a period runs, and send a period's count once it ends. A send can be lost or come again. The holder keeps what reached it in memory and commits it in one commit, once a period. A node hears a commit's answer and lets go of what the log holds. A node can crash and lose what it holds, and the holder can be replaced and lose what reached it. Time goes on past the last period while anything waits, so a straggler has a later period to be committed in.

## Promises and what fails without each rule

| Rule | Promise it keeps |
|---|---|
| `each_key_once` | `each_key_is_committed_once` |
| `one_commit_a_period` | `at_most_one_commit_a_period` |
| `a_period_is_sent_once_it_ends` | `a_count_committed_is_the_count_refused` |
| `kept_until_committed` | `a_node_lets_go_only_of_what_a_commit_holds`, and at rest `only_a_nodes_crash_loses_a_count` |
| `nothing_for_a_period_with_none` | `nothing_is_committed_for_a_period_with_none` |

`only_a_nodes_crash_loses_a_count` is at rest: with nothing left to do, every period anyone was refused in is in the log, or the node that held it crashed. The properties read the log and ghosts the steps only write (`truly_refused`, `lost_by_a_crash`). The rules are the author's own. No plant agent has tried this model.

## What it leaves out

Causes (one count per key stands for a count per cause); the collector, which S-OBSERVE-07 says nothing here rests on; refused requests from another tenant, which go where the caller's tenant can see them (S-TENANT-07's default); and what the control actor's own fence does, which `barrier-on-host` and the log model hold. "Once a period" is one clock here, where the real holder's clock can step (S-COMMIT-01).

## How the code is tied

Nothing on `main` commits a count yet, so nothing is tied. `docs/NOT-WIRED.md`'s "A refused read's count" is the unit that brings it, and its scenarios under S-OBSERVE-07 are what must hold the code to these rules.

## Runs

```sh
cargo run --release --offline --locked -- check            # about 10 s
cargo run --release --offline --locked -- races
```
