# The board model, held

> The first `board`, which this copy began beside, was retired on 13 November (decision 204 (b)): it failed two properties at RESTARTS=2 with no plant, and the ties now walk this copy. Where this file names `board` or `../board`, it means that copy as it stood at main `12d937200`.

`../board` with what the second plant round (`../plant-round-2/RESULTS.md`, board's section) found it needs, beside it as C-11's default puts anything new: `../board`'s logic is unchanged. One node's pointer, the row its handlers read on `ctx.board()`, the drain, what older lives of the process may still land, and what a deploy's answer waits for. That is S-VERIFY-02, S-EVOLVE-03 and S-EVOLVE-10 on one node, with S-CLUSTER-02's start and S-CLUSTER-01's one-node form. It is checked to a stated size and proves nothing for any size.

`../board/README.md` says what the model is, step by step, its findings F-1 to F-4, what it leaves out and how the code is tied to it. All of that holds here, but for the three changes below. No tie walks this model yet: `models/board-tie` and `models/board-row-tie` compile `../board`'s source.

## What changed, and why

**B-1. The restore's window holds across lives.** In `../board`, `Actor::snapshot` and `Control::snapshot` say whether this life has stored its first snapshot, and a restart clears them. A late write lands in a restore while the flag is clear, so with two restarts a write left on the wire by life 0 lands in life 2 although life 1 stored a snapshot of that actor, which section 0's host never does: a restore starts from the newest area that holds a snapshot, life 1's, and life 0's file is in no later restore. Two properties failed there with no plant (30 and 32 steps). Here each late write carries the life that wrote it, each actor and the control actor keep `stored_by`, the newest life whose first snapshot of it is stored, and a late write of life L lands only while `stored_by` is none or no later than L. The flag stays for what it is also for: a handler starts, and the control actor serves, only once this life's own snapshot is stored.

In the same code `Restart` set `control.late` to the dying life's tail, so a restart with nothing on its way dropped an older life's late control entry, which could still land. Here `control.late` is a list, as each actor's already was, and a restart only adds to it.

**B-2. No gap.** S-EVOLVE-03: the barrier "stops no new move", and "reads and moves continue across the deploy with no gap"; S-VERIFY-02: the app "serves its old hash with no gap while admission runs and across the flip". Nothing in `../board` read that: a freeze, with no handler started from a deploy's landing to its answer, passed every property and kept every witness. `no_gap_while_a_deploy_waits_for_its_answer` says that while a deploy that landed is unanswered, a handler starts on any actor this life has its first snapshot of, once the node has a row and work is left to start. It reads that through `next_state`, as `at_rest` does: what can happen next, not what has. A life with no row yet waits for its first read, which is S-CLUSTER-02's and no gap of the deploy's. The witness `a_handler_starts_while_a_deploy_waits_for_its_answer` is that start, reached.

**A reply waits for its write.** `../board`'s `Reply` refuses a move whose write hasn't landed, and no property read it, so the round's `a-move-replies-before-its-write-lands` passed and was explained as `node-core`'s S-LOG-02. Here that guard is the rule `a_reply_waits_for_its_write`, and `no_move_replies_before_its_write_has_landed` reads a ghost set when a reply leaves with its write still on its way. S-LOG-02's "a reply only once its write is durable" is the drain's premise here too: a handler that has replied has left `open`.

Two witnesses show B-1's cases are reached at two restarts: `a_late_write_waits_behind_a_later_lifes_snapshot` (an older life's write still on the wire, a later life's snapshot stored, this life's not yet: `../board` lands it there) and `a_late_control_entry_outlives_the_next_restart`. At one restart neither can be.

No check runs this model yet. Its rows for `checks/79-models-of-the-rest` are on branch `work/models-held-a-board-pins` and wait on Sesh's words, as any change to `checks/` does (`run/held-for-sesh.md`).

## From the third plant round

The third independent round (`RESULTS-round-3.md`) caught ten of its twelve plants. Of the two it missed:

- **BH-R3-1, an admission's end journaled twice.** No property needed `EndAdmission`'s guard against a second end of one proposal: with it gone and the deploy reading the last end, a proposal refused and then ended again as admitted deploys. Two properties read it now, off the control log alone: `a_deploy_follows_the_first_end_of_its_proposal` (each deploy follows its proposal's first end, and that end admitted it; S-VERIFY-02, S-VERIFY-08's "final for that proposal") and `a_proposal_ends_once` (no proposal has two ends; S-WORK-07). No step changed, and every count is as before. The code reads the first end and writes an end only while the proposal still reads running (`crates/temper-kernel/src/control.rs`, `end_admission`), so it has no such hole.
- **`the-signal-waits-for-the-deploy-to-land`, safe here and allowed by SPEC.** A deploy's signal is how a running life learns of a deploy it committed itself. A late deploy was written by a dead life, and it lands only while no later life has stored its control snapshot; each life's first read of the pointer needs that snapshot, so it comes after anything late can land and sees it (S-CLUSTER-02's start). Within one life the write lands only by `ControlLands`, which tells the node. So moving the signal to the landing changes no promise, only the count (7,327 states against 7,699 at `default`).


## Plant round 4

A fourth independent round wrote seven plants from this model's property list and SPEC rows alone (`RESULTS-round-4.md`). Three could be written here; one was caught at every size, one only at `two-asks`, and one at none. Two properties read them now:

- **`a_reply_check_passes_only_what_has_landed`** (S-LOG-02, section 0): no control entry passes a reply check before its write has landed. A check that counts an entry still on its way moves the very count `no_handler_decides_under_what_could_drop_out` reads, so that property was fooled with it; this one reads the count against the log.
- **`no_gap_while_an_admission_runs`** (S-VERIFY-02's "no gap while admission runs", beside the deploy's wait that `no_gap_while_a_deploy_waits_for_its_answer` reads), through `next_state`: while one of this life's proposals has an admission start with no end, a handler can start. A lock from an admission's start to its end removes only orders of steps, not states, so it showed only where a deploy waited too.

The other four need what this model leaves out: messages between the app's actors, a takeover with epochs and acknowledgements, a read that reads moves, and a handler whose read and commit are apart.

## Promises and what fails without each rule

`../board`'s 13 rules, as its README has them, and one more. `board-held-model rules` lists them, and `races` takes each out and prints the shortest run.

| Rule | SPEC | Promise it keeps |
|---|---|---|
| `a_restore_stops_at_the_first_snapshot` | section 0 | `no_move_lands_under_old_rules_after_the_answer`, now across lives: what an older life wrote is in no restore once a later life's first snapshot of that actor is stored |
| `a_reply_waits_for_its_write` | S-LOG-02, S-VERIFY-02 | `no_move_replies_before_its_write_has_landed` |

`no_gap_while_a_deploy_waits_for_its_answer` has no rule of its own: nothing in the model holds a start back across a deploy, and a plant that adds one fails it.

## What it leaves out

What `../board` leaves out, and:

- **Which life's area a late write lands in.** A write of life L lands "in a restore" while no later life has stored a snapshot, as section 0's restore reads every area from the newest snapshot on. The model doesn't keep areas apart.
- **A late write's own order across lives.** An actor's late writes land first written, first landed. Once a later life has stored a snapshot, every older life's write is in no restore, so their order can't matter to what lands.

## Runs

```sh
cargo run --release --offline --locked -- check                                  # default: moves and a read across one deploy
cargo run --release --offline --locked -- check --size=restart                   # the process dies in the middle
cargo run --release --offline --locked -- check --size=restart --set RESTARTS=2  # twice: B-1
cargo run --release --offline --locked -- check --size=two-from-one-base
cargo run --release --offline --locked -- check --size=two-asks                  # two deploys, and the simulator's two asks out
cargo run --release --offline --locked -- races
python3 -I plants.py                                                             # the round's plants, on a workspace
```

`RESULTS.md` has what each ran to.
