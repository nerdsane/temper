# The node-core model, held to what its plants found

> The first `node-core`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `node-core` or `../node-core`, it means that copy as it stood at main `12d937200`.

`../node-core` with what the second independent plant round (`../plant-round-2/RESULTS-2.md`, its finding NC-1) found that model doesn't read. It stands beside `../node-core`, as C-11's default puts anything new: `../node-core` is as it was, and its rows in `checks/models-of-the-rest/results.txt` are unchanged. It is checked to a stated size and proves nothing for any size.

What it models is `../node-core`'s: decision 125's stepping of one actor on two nodes' cores, under leases, takeover, timers and delivery, with the bucket's history of what each passing check made durable (S-LOG-06, S-COMMIT-01, S-WORK-02). That README says what each core holds, its twelve rules, what it leaves out and how the code will be tied; all of it holds here. This one says what is new.

## What is new

One property, read off the bucket. No step and no rule changes, so every state, and every plant's text, is `../node-core`'s.

| Finding | SPEC | New here | What the round's plants do now |
|---|---|---|---|
| NC-1. Nothing says an arming survives until its firing | S-LOG-06: "a timer is delivered at least once while set, even on an unloaded actor"; S-WORK-02: an arming is live until "fired, cancelled or replaced, so a move that leaves the timer alone never changes when it fires", and "the fire's check and its commit run in one transaction that consumes the arming" | `an_arming_leaves_the_bucket_only_with_its_firing`: with the size's timer on, the bucket's durable database is still armed, or its history holds a firing that a passing check made durable | `arming-consumed-at-the-run-start` and `any-commit-consumes-the-arming` both fail it |

`../node-core`'s timer properties, `each_arming_takes_effect_at_most_once` and `no_timer_fires_before_its_time`, are upper bounds, and the one lower side was the witness `the_timer_fires_and_is_durable`. The new property is the lower side as a safety property. It reads the bucket, the truth a takeover restores from, not a core's memory or its node's disk: a node that cleared its arming on its own disk and never uploaded it loses nothing a takeover can see, and one that uploaded a database with no arming and no firing has lost the timer for every later holder.

The round's two explained plants stay explained, for the round's reasons: `renew-without-reading-the-record` reaches no new state, since with no clock skew a lease the core still holds on its own clock is one nobody else could have taken; `an-old-epochs-failed-answer-fences-the-new-one` costs availability, not a promise, since a needless fence refuses only what never ran and ends unknown what may have.

## Runs

`RESULTS.md` has what each run found. No check runs this model yet: its rows for `checks/models-of-the-rest/results.txt` wait for Sesh's words on branch `work/models-held-c-nr-pins`. On a workspace, never on the laptop:

```sh
cargo run --release --offline --locked -- check --threads=4
cargo run --release --offline --locked -- check --size=two-messages --threads=4
cargo run --release --offline --locked -- check --size=three-epochs --threads=4
cargo run --release --offline --locked -- races
python3 -I plants.py                                       # the round's plants, aimed at this model
```
