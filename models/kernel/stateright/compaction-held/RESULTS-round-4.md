# Plant round 4 on compaction-held

10 November 2026 (models-round4). An independent round after plant round 3's misses were closed: a fresh agent, given only this model's property list and the SPEC rows it covers, never its code, wrote seven defects (`kind` from its own list: dropped-guard, wrong-rule, off-by-one, reorder, stale-read, wrong-identity, missing-step, liveness). A second fresh agent turned each into an exact edit of this model, keeping to the description, or marked it not expressible with what this model lacks (`plants-round-4.py`, `NOT_EXPRESSIBLE`). `../plant-round-4/plants.py` ran them on workspace-temper-v2-10 through `run/ws-run`, one search thread each, each failing property searched again for its shortest run. A number after a property is that run's length.

One of the seven could be written here, and it is caught. Control: 23,678 and 598,322 states at `default` and `three-moves`, every property holding, every witness reached.

| Plant | SPEC | Kind | Result |
|---|---|---|---|
| `compaction-and-dedup-disagree-on-the-windows-last-tick` | S-LOG-10 (decision 157's reading), S-COMMIT-03 | off-by-one | caught at both sizes: `a_repeat_past_the_window_is_treated_as_new` (4). The dedup lookup counts the window's last tick as inside it, compaction as past it, so a repeat there gets its first receipt |
| `a-snapshots-dedup-index-keeps-no-fingerprint` | S-COMMIT-03 | missing-step | not expressible: a write here is its key alone, with no action, params or principal, so a same-key write is always a true repeat. The fingerprint's conflict is `log`'s and `claims`' (S-COMMIT-03's rows) |
| `a-history-page-is-cut-at-the-logs-start-not-the-windows-edge` | S-READ-05 | wrong-rule | not expressible: no history pages, no end-of-window mark. S-READ-05 is `stream`'s, whose gap is the window's edge (`docs/MODELS.md`) |
| `a-second-compaction-in-a-period-rewrites-its-sealed-object` | S-LOG-10 | wrong-rule | not expressible: the columnar copy is one prefix of the log, with no period |
| `a-dedup-entry-carried-in-a-snapshot-takes-the-snapshots-time` | S-COMMIT-03, S-LOG-10 | wrong-identity | not expressible: an index entry takes its time from its commit, and neither an entry nor a snapshot has a time of its own |
| `the-compaction-wake-up-is-set-in-a-later-transaction` | S-LOG-10, S-WORK-01 | reorder | not expressible: a commit and its wake-up are one step here, and the wake-up survives a crash |
| `compaction-trusts-a-snapshot-another-life-stored` | S-LOG-10, section 4 | wrong-identity | not expressible: one holder at a time, and a crash ends the snapshot in flight |

Catch rate: 1 of 1 written. The six not written are left out of this model, as its README says (one actor, one holder, no pages, no fingerprints).
