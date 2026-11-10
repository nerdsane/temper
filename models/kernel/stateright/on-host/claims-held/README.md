# The claims model, held to what its plants found

`../claims` with what the second independent plant round (`../../plant-round-2/RESULTS-3.md`, its findings CL-1 to CL-4) found that model doesn't read. It stands beside `../claims`, as C-11's default puts anything new: `../claims` is as it was, and its rows in `checks/models-on-host-beside/results.txt` and `checks/models-on-host-every-rule/results.txt` are unchanged. It is checked to a stated size and proves nothing for any size.

What it models is `../claims`'s: unique keys and grant uses (protocol 4.4) under the fence at the reply, S-COMMIT-04, S-COMMIT-03's first receipt and S-POLICY-04's one spend per use, every step, size, switch and reduction as `../claims/README.md` and `../claims/RESULTS.md` say them. All of that holds here. `../claims`'s run list and batch scripts (`runs.txt`, `batch.sh`) are that model's and are not copied; this one's runs are `RESULTS.md`'s and `plants.py`'s. This README says what is new. The binary is `claims-held-model`, with `../claims`'s arguments.

## What is new

| Finding | SPEC | New here | What the round's plant does now |
|---|---|---|---|
| CL-1. No safety property reads a Bind's truth, so a slot bound to an abandoned claim passes every one (only L-8 sees it) | S-COMMIT-04: "a claim is released once its move can no longer commit, which the claiming actor decides in its own log, answering bound if a record carries the claim or else committing an abandon record" | `U-5 BindOnlyCarried`, the converse of U-4: each Bind of a claim has a record of its claiming actor that carries it, read off the logs as they are (restore(a)), not a ghost. Witness `W-U5`: a claim bound | `settle-binds-an-abandoned-claim` fails U-5 |
| CL-2. GrantClaim's G-FRESH before `taken` is caught only at two steals, which no pinned size has, and where the full search does not end | S-COMMIT-04: "refused as a typed conflict, which names the record holding that id or key"; S-2(d) | race `grant_answers_taken_only_from_a_fresh_view`, beside `taken_answer_needs_a_fresh_view` (GotClaim's G-FRESH): the registry replaced twice while g's claim waits, g's attempt ended and its claim released by the second holder, and the first holder, stale, asked by b. With G-FRESH in, the stale holder answers no `taken`; without it, it names g, which the log no longer does | the plant needs two steals in the main model; `RESULTS.md` says what that size gives |
| CL-3. Nothing shows the claim id needs its position | S-COMMIT-04: the id "is a digest of the claiming actor, key, holder actor, slot, epoch and position, so a resend is the same claim, a new attempt is a new one", and "a repeat whose claim's attempt has ended is a new claim" | race `claim_id_names_its_position`: the run S-COMMIT-04's node-local task makes with no fault ("if the position moved, the step runs again as a new attempt"). b's first attempt is granted, another move of b commits so the attempt ends at its own epoch, b abandons the claim and the registry releases it, and the step runs again. With the position in the id the registry decides the new attempt as new; without it, the new attempt is answered by the old one's decision and can never commit. The main model cannot make this run with no fault: a pending claim blocks Serving there (its reduction 1, after protocol 4.4), so no move of b commits while b's claim waits | the plant passes every main-model size that ends, as in the round; the race is where the rule is needed |
| CL-4. W-SC3 is noted only where Request answers a repeat, so a repeat answered another way leaves SC-3 and S-2(a) to (c) vacuous | S-COMMIT-03: "a repeat that matches all three returns the first receipt ... before any check"; S-COMMIT-04: "(a repeat of the same create is answered by S-COMMIT-03)" | W-SC3 noted wherever a repeat gets its first receipt, GotClaim's two branches too. And `S-2h FirstReceipt (proposed)`: a Conflict(exists) is never the answer to a repeat of a move the claiming actor's log holds, unexpired at the answering node's clock, read when it is answered, against the log as it is (`note_exists_answer`). The round's plant goes further than it read: a repeat of a committed create skips the repeat test and Request answers it `exists`, which S-2(e) allows since the record does exist | `claim-asked-before-the-repeat-test` fails S-2h |

`../claims`'s table of first failures had one place for each property, diagnostic and goal, 34 in all; it has 36 here, with a check at build time that it is long enough.

## Races

`races/` is `../claims/races` with its package renamed and two race models added, CL-2's and CL-3's, 21 in all. With its rule in each holds with every witness reached; with it out a property fails (`RESULTS.md`).

## Runs

`RESULTS.md` has what each run found. No check runs this model yet: its rows for `checks/models-on-host-beside/results.txt` wait for Sesh's words, on branch `work/models-held-c-mc-pins`. On a workspace, never on the laptop, from this folder:

```sh
cargo run --release --offline --locked -- check --mode=dfs --sym                                # reply-gonly, check 75's row
cargo run --release --offline --locked -- check --check=quiescence --mode=dfs --sym
cargo run --release --offline --locked -- check --size=reply-slice --set CRASHES=0 --set DROPS=0 --mode=dfs --sym   # check 76's sizes
(cd races && cargo run --release --offline --locked -- check)
python3 -I plants.py                                                                             # the round's plants, aimed at this model
```
