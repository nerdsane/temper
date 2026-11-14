# The barrier with its asks, held to what the second plant round found

> The first `barrier-on-host-asks`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `barrier-on-host-asks` or `../barrier-on-host-asks`, it means that copy as it stood at main `12d937200`.

S-CLUSTER-01, S-POLICY-04, S-EVOLVE-03 and S-CLUSTER-05's barrier clause, on a host that fences at the reply. `../barrier-on-host-asks` is `../barrier-on-host`'s pick with three of the barrier review's must-changes made steps with rules of their own; DESIGN.md (copied unchanged) says what each rule is for. The second independent plant round (`../plant-round-2/RESULTS-2.md`, 10 November, on main) caught every one of its plants, and found one rule of DESIGN with no step to take it out (BA-1). C-11's default keeps that model as it is and puts anything new beside it, so this is a copy with BA-1 in. It is checked to a stated size and proves nothing for any size.

## What is new here

| Finding | What the round showed on `../barrier-on-host-asks` | Here |
|---|---|---|
| BA-1 | Runtime ask 2's "A handler still running after a fence counts as not ended" had no step: a fenced or crashed activation's running handler put its write on the wire in the same step as the fence, so "still running after a fence" was always "on the wire", `the_ack_waits_for_writes_on_the_wire` covered it, and a runtime that drops a fenced handler from its drain until it sends passed | A fenced activation's running handler stays with its node, in `Node::orphaned`, still running, until the step `OrphanSends` (its return) puts its write on its way. The ack waits for it: rule `the_ack_waits_for_fenced_handlers` (G-DRAIN, a fenced handler), whose race fails `no_move_written_after_the_answer_under_old_rules_can_commit`. The witness `a_fenced_handler_runs_across_its_nodes_adoption` shows the state the rule holds the ack in is reached |

A crashed life acks nothing, so its running handlers' writes go on the wire at once, as `../barrier-on-host-asks` has them: a crashed life's upload may land at any later moment or never, which is the same to every other life. A fenced handler of a life that crashes later goes on the wire at the crash for the same reason.

The round's BA-2 to BA-4 are notes on its own plants and sizes, not holes: BA-2 (a change's id counts every record), BA-3 (four witnesses unreached at `one`, which `one`'s row here says again) and BA-4 (the adopt's resend is a cost, not a safety rule). Nothing here changes for them.

## Rules

`../barrier-on-host-asks`'s 17, each as DESIGN.md says, and one more:

| Rule | SPEC | What fails without it |
|---|---|---|
| `the_ack_waits_for_fenced_handlers` | S-CLUSTER-01, DESIGN.md runtime ask 2 | `no_move_written_after_the_answer_under_old_rules_can_commit` |

`plants.py` holds the round's plants for `../barrier-on-host-asks`, each on this model's text, which is the round's everywhere but BA-1's: the round's probe is this model's own step now, so its `control-orphan-split` is this model's `control-race`, and its `a-fenced-handler-stops-being-tracked-before-it-sends` is the ack's new read taken out. RESULTS.md says what each came to. This model's author wrote none of `../barrier-on-host-asks` and none of the round's plants, but chose its own addition, so no independent round has tried it.

## What it leaves out

As in `../barrier-on-host-asks` (DESIGN.md): clocks, so a takeover can come at any moment; an object store's bucket; anything in the simulator. A fenced handler that never returns is not modelled: `OrphanSends` is always enabled while it runs, so every run ends (`cycles`), and a handler stuck for good would hold its node's ack until a takeover of every actor it serves, which is DESIGN step 7's cost of a node that doesn't ack.

## How the code is tied

Not walked against the code. DESIGN.md's runtime asks are asks of the runtime. On `main` the drain is one node's (`crates/temper-host/src/pointers.rs`, which `../board` and `../board-held` hold), and beyond one node the barrier waits on Sesh's answer (S-CLUSTER-01), so the many-node drain this rule is part of is not built. No finding here fails with no plant, so none is a question for the code.

## Runs

On a workspace, never on the laptop. `results.sh` builds this folder into its own target and runs a family of checks, each under a 10G address-space cap and a 20-minute limit:

```sh
./results.sh gate     # default (BFS, 4 threads), cycles at default, races
./results.sh held     # race, base, race-join-nomove-notask, race-steal2-notask-noread, race-slow-nomove, one
python3 -I plants.py  # the round's plants, by its harness in ../plant-round-2
```
