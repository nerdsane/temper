# Plant round 3 on board-held

An independent plant round on this model, by an agent that wrote none of it: twelve plants chosen from S-VERIFY-02, S-EVOLVE-03, S-EVOLVE-10, S-CLUSTER-01, S-CLUSTER-02 and section 0's restore window, and written and committed (`e3a32a4e9`) before this model's `plants.py` or plant-round-2's board plants were read. `plants-round-3.py` holds them, run by `../plant-round-3/plants.py`: each plant an exact edit to a scratch copy, so no file of this model changed. Nothing here changes this model's README, RESULTS.md, source or rows.

## What ran

On workspace-temper-v2-5, through `run/ws-run` (a run slot, its cores), 10 November 2026: every plant at commit `e3a32a4e9` and the probes at `dd715b7c6`, whose copy of this model's `src/` is this folder's. Each plant ran at each size the README lists: `default`, `restart`, `restart --set RESTARTS=2`, `two-from-one-base`, `two-asks`. Each search on one thread, three plants at once, each capped at 8 GB of address space. A number after a property is its shortest failing run, from the small crate's `--stop` search (BFS, one thread) at that size.

## Sanity: the model with no plant

| Size | States | Properties | Witnesses not reached |
|---|---:|---|---|
| `default` | 7,699 | 12 hold | `a_late_write_waits_behind_a_later_lifes_snapshot`, `a_late_control_entry_outlives_the_next_restart` |
| `restart` | 22,899 | 12 hold | the same two |
| `restart --set RESTARTS=2` | 125,532 | 12 hold | none |
| `two-from-one-base` | 24,274 | 12 hold | those two, and the five that need a move (this size has none) |
| `two-asks` | 977,774 | 12 hold | the two B-1 witnesses |

The counts are this model's own RESULTS.md's. Every property holds at every size, and every witness is reached at some size (each of the two B-1 witnesses at RESTARTS=2), so no property holds for want of a run that reaches it.

## The plants

| Plant | What it does (SPEC) | Caught | By (shortest steps), at which sizes |
|---|---|---|---|
| `the-window-lets-in-the-life-before` | An actor's late write of life L lands while the newest stored snapshot is L+1's: the window off by one life (section 0, S-CLUSTER-02) | yes | `a_position_never_goes_back_along_an_actors_log` (29), `no_move_lands_under_old_rules_after_the_answer` (31), at `restart` and RESTARTS=2. The sizes with no restart can't show it |
| `an-actors-snapshot-keeps-the-first-lifes-mark` | An actor's snapshot marks only the first life that stored one, so a later life's doesn't close the window (section 0) | yes | the same two, 29 and 31, at `restart` and RESTARTS=2 |
| `the-control-snapshot-keeps-the-first-lifes-mark` | The same for the control actor, so a dead life's deploy lands behind a later life's snapshot (section 0, S-EVOLVE-03) | yes | `the_pointer_moves_only_from_its_parent` (13), `the_row_catches_up_with_no_one_asking` (21), at `restart` and RESTARTS=2 |
| `a-move-records-the-checked-head-not-its-row` | A move records the control log's checked length as its position, beside its row's bundle (S-VERIFY-02, S-EVOLVE-10) | yes | `each_move_runs_under_what_the_pointer_named` (19), at every size with moves |
| `the-barrier-passes-what-is-wanted` | The barrier row takes the position the node was told of, ahead of what it adopted (S-CLUSTER-01: a node acknowledges the position it adopted) | yes | `no_move_lands_under_old_rules_after_the_answer` (22), `a_read_after_the_answer_is_under_the_new_rules` (22 at `default`, 23 elsewhere), at every size with moves |
| `a-read-of-the-pointer-sees-only-checked-entries` | The node's read of the pointer reads only what passed a reply check, so a landed deploy is ahead of the read, which clears what the node wanted (S-EVOLVE-03, S-CLUSTER-02) | yes | `the_row_catches_up_with_no_one_asking` (15), at every size |
| `new-starts-wait-for-the-drain` | New starts wait until what was open at the swap has ended (S-EVOLVE-03: "stops no new move", "no gap") | yes | `no_gap_while_a_deploy_waits_for_its_answer` (21; 20 at `two-asks`), at every size with moves |
| `starts-wait-while-the-node-is-behind` | A node told of a deploy starts nothing until it has adopted it (S-VERIFY-02: "no gap ... across the flip") | yes | `no_gap_while_a_deploy_waits_for_its_answer` (15), at every size with moves |
| `the-signal-waits-for-the-deploy-to-land` | The node is told of a deploy when its write lands in this life, not in its handler, so a deploy landing late from a dead life tells no one (S-EVOLVE-03) | **no**, at every size (7,327; 21,837; 119,826; 23,374; 966,461 states) | explained below: safe here |
| `a-deploy-checks-its-parent-against-checked-entries` | A deploy's conditional read compares its parent with the head of what passed a reply check (S-EVOLVE-03) | yes | `the_pointer_moves_only_from_its_parent` (14), at `two-from-one-base`, the one size with two proposals from one base |
| `the-reply-check-is-off-by-one` | A read's reply passes its check one entry early (S-CLUSTER-01, S-VERIFY-02) | yes | `no_handler_decides_under_what_could_drop_out` (16), at every size with moves |
| `an-admission-ends-twice-and-the-deploy-reads-the-last` | A retried end journals a second verdict for one proposal (bounded at two), and the deploy reads the latest (S-VERIFY-02, S-VERIFY-08, S-WORK-07) | **no**, at `default` (53,127 states), `restart` (141,323), RESTARTS=2 (759,151), `two-from-one-base` (1,397,884). `two-asks`: no result, the memory cap stopped it at about 27 million states | **finding BH-R3-1** below |

Ten of twelve caught. The two `starts-wait` plants are narrower kin of the author's `starts-wait-while-a-deploy-is-unanswered` (a freeze for the whole wait): each holds starts back for part of it, a drain or a catch-up, and B-2's property catches both.

### Not caught, and why

**`the-signal-waits-for-the-deploy-to-land`: safe here, and SPEC allows it.** A deploy's signal is how a running life learns of a deploy it committed itself. A deploy that lands late was written by a dead life, and it lands only while no later life has stored its control snapshot (`ControlLateLands` reads `stored_by`, and `ControlSnapshot` sets it to the life storing). Each life's first read of the pointer needs that snapshot (`AskPointer` needs `control_serves`), so the read comes after anything late can land, and sees it. That is S-CLUSTER-02's start: the pointer is read from the control actor's log holder once the node holds the actor. Within one life the write lands only by `ControlLands`, where the plant tells the node. Fewer states (7,327 against 7,699 at `default`) because the signal and the landing are one step.

**BH-R3-1. An admission's end can be journaled twice, and nothing reads it.** `EndAdmission` refuses a second end of one proposal (`Self::end_of(s, proposal).is_some()`), and no property needs that guard: with it gone and `end_of` reading the last end, a proposal refused and then ended again as admitted deploys, and every property holds at four sizes. `the_pointer_moves_only_to_an_admitted_bundle` asks only whether some end before the deploy admitted it. SPEC says otherwise: S-VERIFY-02, "a refused, failed or crashed admission ends in a typed outcome"; S-VERIFY-08, a rejection "is final for that proposal"; S-VERIFY-01, admission is an outside attempt by S-WORK-07's start and end rules. A retried end write that lands twice, or a second verdict for a proposal already ended, is what a control actor could do in production. The probe below shows a reading that sees it, in 10 steps:

```
1. ClaimControl  2. ControlSnapshot  3. Propose(0)  4. ControlLands  5. EndAdmission(0, false)  6. ControlLands
7. EndAdmission(0, true)  8. ControlLands  9. Deploy(0)  10. ControlLands
control log: Propose 0, End 0 refused, End 0 admitted, Deploy 1 from 0
```

## Probe: the reading BH-R3-1 proposes

`probe-control` adds `a_deploy_follows_the_first_end_of_its_proposal` to a scratch copy (the edit is in `plants-round-3.py`): each deploy in the control log follows its proposal's first end, and that end admitted. It holds on the model as it stands at all five sizes (7,699; 22,899; 125,532; 24,274; 977,774 states, the same counts, every other property holding). `probe-an-admission-ends-twice-and-the-deploy-reads-the-last` adds it to the plant: it fails in 10 steps at `default`, `restart`, RESTARTS=2 and `two-from-one-base` (the run above). `two-asks` was left out of the probe, since the plant alone ran out of memory there.

## The author's plants, read after these were committed

None of the twelve is the same edit as one of `plants.py`'s. Kin, each a different edit: the two `starts-wait` plants and `starts-wait-while-a-deploy-is-unanswered`; `the-signal-waits-for-the-deploy-to-land` and `a-deploys-signal-to-its-node-is-lost` (that one drops the signal, this one moves it); `the-window-lets-in-the-life-before` and `b-1-the-window-from-this-lifes-flag` (that one reads this life's flag, this one is off by one life).

## For RESULTS.md (held for Sesh)

A modification of this model's RESULTS.md is a protected change (`run/LANDING.md` rule 7), so this text waits on a branch for Sesh's words. Proposed as a new section:

> ## Plant round 3 (an independent round)
>
> Twelve plants by an agent that wrote none of this model (`plants-round-3.py`, `RESULTS-round-3.md`), at every size above, on workspace-temper-v2-5. Ten caught. `the-signal-waits-for-the-deploy-to-land` is safe here: a late deploy lands only before a life's control snapshot, and that life's first read of the pointer follows it (S-CLUSTER-02's start). One finding:
>
> **BH-R3-1. An admission's end can be journaled twice.** No property needs `EndAdmission`'s guard against a second end: with it gone and the deploy reading the latest end, a proposal refused and then ended as admitted deploys (10 steps), and every property holds at four sizes (`two-asks` ran out of memory). S-VERIFY-02 (a refused admission ends in a typed outcome), S-VERIFY-08 (final for that proposal), S-WORK-07 (one end). Proposed property: `a_deploy_follows_the_first_end_of_its_proposal`, which holds on this model at every size above and fails on the plant in 10 steps.
