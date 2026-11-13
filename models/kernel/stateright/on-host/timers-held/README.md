# The timers model, held to what its plants found

> The first `on-host/timers`, which this copy began beside, was retired on 13 November (decision 204 (b)): it missed plant round 2's TM-1, which SC-5t here catches. Where this file names `timers` or `../timers`, it means that copy as it stood at main `12d937200`.

`../timers` with what the second independent plant round (`../../plant-round-2/RESULTS-2.md`, section on-host/timers, its findings TM-1 to TM-3) found that model doesn't read. It stands beside `../timers`, as C-11's default puts anything new: `../timers` is as it was, and its rows in `checks/models-on-host-beside/results.txt` and `checks/models-on-host-every-rule/results.txt` are unchanged. It is checked to a stated size and proves nothing for any size.

What it models is `../timers`'s: one actor's timers on the host as it is, with the fence at the reply (protocol 3.1, 3.2, 4.1, 4.2 and 5; S-WORK-01, S-WORK-03, S-LOG-06's host facts, S-CLUSTER-05). That README says how the host is modelled, what the give-up record is, and what is left out; all of it holds here. This one says what is new. `RESULTS.md` has what each run found.

## What is new

One ghost of the truth and the property that reads it, one guard the doc comment already named, one property read in S-WORK-03's own words, and three sizes.

| Finding | SPEC | New here | What the round's plant does now |
|---|---|---|---|
| TM-1. No property reads an answered record, so a takeover that stages its own memory, not a restore from the bucket, loses a committed and answered arming and every property holds | S-CLUSTER-05: "every answered move is in every later restore", "a change of holder never loses a confirmed move"; S-LOG-06: "every answered write is in every later restore"; S-WORK-03: a live arming fires "through restarts ... failovers" | ghost `confirmed` (`State::confirmed`): every write whose reply the gate released, set in `recheck`, the one step where the confirmation happens, never read by a step; property `SC-5t every_confirmed_write_is_in_every_later_restore`: each is in `store.restore()` in every state, so in every later restore; witness `W-kept a_confirmed_write_is_restored_after_a_takeover` | `reclaim-stages-its-own-memory` fails SC-5t |
| TM-2. `StoreReceive` doesn't check the spot its doc comment names | protocol 4.9's G-POS; S-LOG-06: "one handler at a time per actor on a node" | `store_receive` refuses a part that is not at its own area's next spot, the log model's check (`area.len() != spot`). With one write in flight per holder it refuses nothing, so no count moves; a plant of the host's one handler now has a bounded space | `a-request-while-a-write-is-in-flight` gives a complete search, and fails |
| TM-3. L-3q doesn't say "while at least one node runs" | S-WORK-03: "while at least one node runs" | `L-3q` excuses a state where no node is up, since this model has no Restart. At every size the README lists the crash budget is below the node count, so L-3q reads the same there | `control-bounds-lifted` (two crashes on two nodes) holds |

SC-5t is not the log model's SC-5r copied in. `../timers`'s README left SC-5 to `../log`, "whose steps these are", but these steps are this model's own copy (`../README.md`: "the steps stay copied in each model"), so a plant of this copy's restore is caught only here. Every other property here (SC-4, S-5a, NX-1, NX-2, L-3q) reads the restore as it is now, so a record lost from it is simply not there to read; SC-5t reads what was confirmed, set where the confirmation happens, against every later state. With SC-5t, L-3q needs no ghost of its own: an arming that was answered is in the restore L-3q reads.

The round's three added sizes are this model's own: `small-two` (Arm(1), Arm(2)), `small-replace` (Arm(1), Replace(0, 2)) and `small-cancel` (Arm(1), Arm(2), Cancel(0)), each with `small`'s faults, no failed delivery and no unload.

## Rules and their races

`races/` has `../timers`'s 15 race models and two more, one for each rule TM-1 and TM-2 read:

| Race | Rule | Fails with the rule removed |
|---|---|---|
| `a_takeover_restores_from_the_bucket` | S-LOG-06's restore, S-CLUSTER-05: a node that takes the actor back stages `restore(a)` read from the bucket | `every_confirmed_write_is_in_every_later_restore` |
| `a_write_lands_only_at_its_areas_next_spot` | G-POS, with two handlers' parts for one spot, as a plant of S-LOG-06's one handler makes | `each_write_is_stored_at_the_spot_it_named` |

TM-3 changes a property, not a rule, so it has no race.

## Sizes and runs

`../timers`'s sizes, unchanged, and the three above. On a workspace, never on the laptop:

```sh
cargo run --release --offline --locked -- check --size=two-armings      # as checks 75 and 76 run ../timers
cargo run --release --offline --locked -- check                         # default
cargo run --release --offline --locked -- check --size=two-armings --check=fair
(cd races && cargo run --release --offline --locked -- check)           # 17 races, each with its rule and without
python3 -I plants.py                                                    # the round's plants, aimed at this model
```

No check runs this model yet: its rows for `checks/models-on-host-beside/results.txt` wait for Sesh's words, on branch `work/models-held-c-ct-pins` (`run/LANDING.md`, rule 7).
