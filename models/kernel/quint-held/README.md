# quint-held: the Quint log and timers models, with what the second plant round found

`../quint`'s log and timers models, copied here and strengthened by what the second independent plant round found they don't read (`../stateright/plant-round-2/RESULTS-2.md`, section `quint`, findings Q-1, Q-2 and Q-3). `../quint` stays as it is: C-11's default line puts anything new in a new model beside the old one. Its README holds the protocol, the sizes, the choices and what is left out; each holds here too, but for the changes below. The two ports (`log_port.qnt`, `timers_port.qnt`) are not copied: they are for `../COMPARISON.md` only, walking the Stateright models' graphs, and nothing here changes them.

| File | What it is |
|---|---|
| `kernel.qnt`, `log.qnt`, `timers.qnt` | `../quint`'s three, with the changes below |
| `tla/` | each model compiled by `quint compile --target tlaplus` (Quint 0.33.0, Apalache 0.62.1), the two modules they extend, and `compiled.txt`, the sha256 of each Quint file and module, as in `../quint/tla` |
| `check.py` | this folder's runner: a copy of `checks/85-quint-models-on-tlc` with this folder's paths, which runs `results.txt` (or `larger.txt`, `--larger`; any file of rows, `--rows FILE`) and writes `tla/` (`--compile`) |
| `results.txt`, `larger.txt` | what TLC must find, in check 85's form |
| `plants.py` | the round's plants (`../stateright/plant-round-2/plants/quint.py`), aimed at this folder's modules, run by that file's own runner |
| `RESULTS.md` | what each run found |

Run on a workspace, never the laptop: `python3 -I models/kernel/quint-held/check.py` (TLC on PATH; where the pinned Quint and Apalache are, as on workspace 4, it also compiles each model again offline and compares), and `python3 -I models/kernel/quint-held/plants.py`.

## What changed, and why

**Q-1: every delivery is held to its due time, not only a fire.** S-WORK-02: a fire "never before T on the log holder's clock"; S-WORK-03: an arming "fires once T has passed or ends in a journaled give-up". In `../quint` only `Fire` carries a time, so `no_fire_before_its_due_time` reads only fires, and a failing handler delivered, retried and given up before its due time leaves nothing it can read (the round's `a-failing-delivery-before-its-due-time`). Here `FireRetry` and `GiveUp` carry the holder's clock as `Fire` does (`kernel.qnt`'s `Effect`), and **`no_delivery_before_its_due_time`** holds every fire, failed delivery and give-up to its timer's due time. It reads the wire, which keeps every part a node ever sent (protocol 3.5), so a delivery counts from the step that made it, whether or not it lands, passes the fence or is restored: a ghost of the truth, set where it happens, not the restore's view of it. `no_fire_before_its_due_time` stays as it was. A witness, `witness_a_failed_delivery_is_journaled_on_time`, shows a failed delivery's time is read.

**Q-2: two timers live at once, so the wake an unload keeps must be the earliest.** S-WORK-02's own note: "the timer row is the earliest due time, so with one arming live it hides a missing due check, and a check of that needs two", and its planted defect's variant asks for "two armings live at once". In `../quint` a replace takes out the old timer, so never two are live, and a host that keeps the latest due time at an unload (the round's `unload-keeps-the-latest-due-time`) is the control's own state space. Here, at a size with `ARM_THIRD=TRUE`, a client may also arm `third`, due at 2 after `first`'s 1, whose handler works. **`no_unloaded_actor_sleeps_past_a_due_timer`** (G-WAKE; S-WORK-03: "every commit records its actor's next due time", so an unloaded actor's due timers fire): the current holder of an unloaded actor never sleeps past a live timer of its log that has come due, so the due time it kept is at or before now and its wake can be taken. `a_replace_leaves_one_timer_live` now names each pair a replace names, since other timers may be live together. A witness, `witness_an_unloaded_actor_waits_on_two_timers`, shows an unloaded holder waiting on two live timers with different due times. `ARM_THIRD` is off at the default size: on, at the default's faults, the timers model passed 2.7 million states at depth 30 in 13 minutes under its temporal property, against 143,141 states in all for `../quint`, so the two-timer size is `ARM_THIRD=TRUE STEALS=0` (one crash, no steal), 62,606 states, with its own rows in `results.txt`.

**Q-3: C-11's fencing bug past epoch 3, as a rule.** C-11's planted variant: "a fencing bug that shows only past a small bound, such as one in the reply fence that shows only past epoch 3, which a check bounded below that misses". `G-RECHECK-PAST-3` in `kernel.qnt`'s `recheck` is the fence at the reply for a holder at epoch 3 or later; taken out (`REMOVED=G-RECHECK-PAST-3`), a holder from epoch 3 on is answered without it. The default size's epoch stops at 3 (one takeover, one crash, one steal), so there it must find nothing, and at `STEALS=2`, which reaches epoch 4, it must break `an_answered_commit_survives_every_later_restore`. Both are rows of `results.txt`, so the bound check runs with the model's other rows, not only in `--larger`.

Each change is on the text, compiled on workspace 4 into `tla/`; `check.py` compares the two there every run of `results.txt`.

## The properties

`../quint`'s table, with three rows more:

| Asked for | Named here | Where |
|---|---|---|
| no delivery before its due time | `no_delivery_before_its_due_time` | S-WORK-02, S-WORK-03 (Q-1) |
| an unloaded actor's due timers fire | `no_unloaded_actor_sleeps_past_a_due_timer`, and the quiet check and `every_timer_ends_under_a_fair_schedule` as before | S-WORK-03, G-WAKE (Q-2) |
| the reply's fence at every epoch | `G-RECHECK-PAST-3`, read by `an_answered_commit_survives_every_later_restore` | C-11, S-CLUSTER-05 (Q-3) |

## Sizes

As `../quint`'s. The timers workload is `../quint`'s: a client arms `first` (due 1), cancels it, or replaces it with `second` (due 2, a handler that always fails). `ARM_THIRD=TRUE` adds a client move that arms `third` (due 2, a handler that works), so two timers with different due times can be live at once; `results.txt` runs it with `STEALS=0`, and `larger.txt` with a steal and no crash (`CRASHES=0`). At the default's faults it gave no result in 20 minutes (RESULTS.md). `larger.txt` also holds `../quint`'s larger sizes for these models.

## Rules removed

`../quint`'s 21, and `G-RECHECK-PAST-3` (the fence at the reply for a holder at epoch 3 or later). RESULTS.md says what catches each.

## In the checks

No check runs this folder yet. `checks/85-quint-models-on-tlc` reads `../quint` only; a change to it, and its rows, change a check, so they wait for Sesh's words (`run/LANDING.md`, rule 7) on branch `work/models-held-d-q-pins`: check 85 runs this folder's `check.py` on `checks/quint-models/held-results.txt`, which holds the rows of `results.txt` here, C-11's two among them.
