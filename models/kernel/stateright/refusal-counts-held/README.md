# The refusal-counts model, held to what its plants found

> The first `refusal-counts`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `refusal-counts` or `../refusal-counts`, it means that copy as it stood at main `12d937200`.

> On 13 November (decision 204 (b)), `one_commit_a_period`'s race is judged by `one_log_entry_a_period` alone, read off the log, in place of `at_most_one_commit_a_period`, whose ghost is the guard's own flag; and `kept_until_committed`'s by `only_a_nodes_crash_loses_a_count` alone, in place of `a_node_lets_go_only_of_what_a_commit_holds`, whose flag only the rule-out branch set. Both properties stay. `docs/MODELS.md` lists this model's remaining races that only show a rule's switch exists.

`../refusal-counts` with what the second independent plant round (`../plant-round-2/RESULTS-2.md`, its findings RC-1 and RC-2) found that model doesn't read. It stands beside `../refusal-counts`, as C-11's default puts anything new: `../refusal-counts` is as it was, and its rows in `checks/models-of-the-rest/results.txt` are unchanged. It is checked to a stated size and proves nothing for any size.

What it models is `../refusal-counts`'s: S-OBSERVE-07, nodes that count what they refused each period, send it once the period ends and keep it until it is committed, and the app's control actor's holder, which commits what reached it once a period, in one commit, each key once; a crash, a replaced holder, a lost and a repeated send. That README says what it leaves out; all of it holds here. This one says what is new.

## What is new

| Finding | SPEC | New here | What the round's plant does now |
|---|---|---|---|
| RC-1. "Once per period and in one commit" reads the holder's own flag | S-OBSERVE-07: the holder commits "once per period and in one commit" | ghost `log_at_the_period_start`, how long the log was when the period began, set at `Tick`, and `one_log_entry_a_period`: since the period began the log has grown by at most one entry. It reads the log, so it sees entries however they got there and whatever the holder remembers | `each-refusal-its-own-commit` (SPEC's own planted variant) and `a-new-holder-forgets-it-committed-this-period` fail it |
| RC-2. Nothing bounds what a crash can lose | S-OBSERVE-07: "only a node's crash or restart ... can lose counts, at most those it holds that are not yet committed: its period in progress, and earlier periods only while the control actor's log could not take them" | rule `a_send_is_due_by_the_next_period`: the clock goes past a period only once each node has sent what it holds of the periods already ended ("Once per stated period, each node that refused requests ... sends their counts"); ghost `sent_ever`, set at `Send`; and `a_crash_loses_unsent_only_the_newest_periods`: a key a crash loses that was never sent is of the period in progress or the one just ended, whose send was not yet due. An earlier period a node still holds was sent and waits on the log, which is SPEC's "while the control actor's log could not take them" | `send-waits-for-the-last-period` fails `only_a_nodes_crash_loses_a_count`, its clock stopped; with the new rule out as well, it fails `a_crash_loses_unsent_only_the_newest_periods` |

The round proposed a ghost `entries_this_period` incremented at the commit's own `log.push`. That counts only the pushes the commit step makes; the log's length against its length at the period's start counts every entry, whatever step made it. Under every rule the log grows by one entry for a commit and `committed_this_period` says whether one came, so `log_at_the_period_start` is a function of the state; the new rule and `sent_ever` change the state counts.

`at_most_one_commit_a_period` and its ghost `twice_in_a_period` are `../refusal-counts`'s, kept: they read the holder's flag, and `one_log_entry_a_period` is what reads the promise.

## Promises and what fails without each rule

`refusal-counts-held-model rules` lists the 6 rules, `../refusal-counts`'s 5 and `a_send_is_due_by_the_next_period`, and `races` takes each out and prints the shortest run.

| Rule | Promise it keeps |
|---|---|
| `each_key_once` | `each_key_is_committed_once` |
| `one_commit_a_period` | `at_most_one_commit_a_period`, `one_log_entry_a_period` |
| `a_period_is_sent_once_it_ends` | `a_count_committed_is_the_count_refused` |
| `kept_until_committed` | `a_node_lets_go_only_of_what_a_commit_holds`, and at rest `only_a_nodes_crash_loses_a_count` |
| `a_send_is_due_by_the_next_period` (new) | `a_crash_loses_unsent_only_the_newest_periods` |
| `nothing_for_a_period_with_none` | `nothing_is_committed_for_a_period_with_none` |

All are S-OBSERVE-07's.

## How the code is tied

Not yet: nothing on `main` commits a count (`docs/NOT-WIRED.md`, "A refused read's count"), as for `../refusal-counts`.

## Runs

`RESULTS.md` has what each run found. `checks/79-models-of-the-rest` runs this model, at the sizes its results file pins. On a workspace, never on the laptop:

```sh
cargo run --release --offline --locked -- check --threads=4      # about a minute
cargo run --release --offline --locked -- check --size=small
cargo run --release --offline --locked -- races
python3 -I plants.py                                             # the round's plants, aimed at this model
```
