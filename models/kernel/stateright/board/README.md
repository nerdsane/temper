# The board model

One node's pointer: what it adopts from the control actor, the row its handlers read on `ctx.board()`, the drain, what an older life of the process may still land, and what a deploy's answer waits for. That is S-VERIFY-02, S-EVOLVE-03 and S-EVOLVE-10 on one node, with S-CLUSTER-02's start and S-CLUSTER-01's one-node form ("a pointer swap with a drain"). It is checked to a stated size and proves nothing for any size.

`barrier-on-host` is the same promise across nodes, with acks and takeovers. It has one flat `adopted` per node and no board: a handler there decides under what its node adopted in one step, and its one-node form is a guard planted in that step. What this adds is what's between a handler and the row: a turn off any handler, on its own thread, moving a row handlers read at their start.

## What it is

It follows `Pointers` in `temper_host::pointers`, with `ControlRequest` and `HandlerTxn`'s `OnNode`. Each step is one thing that can happen between two others:

- **The control actor.** A proposal, an admission's end and a deploy each write one entry, which lands and then passes a reply check. A deploy commits only from its parent, and only if admitted. A start with no end, whose holder has gone, has ended unknown.
- **The node's turn.** It takes what a control handler left on the board, asks the control actor for the pointer by an ordinary request, and hears the reply. A reply leaves only once what it read is durable and its check passes.
- **The swap.** The row moves, and what was open then is what the answer waits for. Without `open_work_is_read_after_the_row_moves` these are two steps, as they are in a real node's code (finding F-1).
- **Handlers.** A handler reads the row at its start, decides, and writes one commit, which lands in its handlers' order and then replies. A start before this life's first read waits.
- **A life.** A process that dies leaves what it wrote on the wire. That lands in a restore until the next life's first snapshot of that actor is stored, and never after. The next life's board is empty.
- **The answer.** Anyone may ask. The answer comes once the barrier row has passed the deploy, and that row moves only with the older work drained and the older life settled.

`props.rs` reads the logs: `pointer_at` walks the control log by itself, and nothing there rests on the row, the adoption or the steps.

## Promises and what fails without each rule

| Rule | SPEC | Promise it keeps |
|---|---|---|
| `only_an_admitted_bundle_deploys` | S-VERIFY-02, S-EVOLVE-03 | `the_pointer_moves_only_to_an_admitted_bundle` |
| `a_deploy_commits_only_from_its_parent` | S-EVOLVE-03 | `the_pointer_moves_only_from_its_parent` |
| `a_start_with_no_end_ends_unknown` | S-VERIFY-01, S-WORK-07 | `an_admission_ends_under_the_holder_that_began_it` |
| `the_row_moves_only_after_the_reply_check` | S-CLUSTER-01 | `no_handler_decides_under_what_could_drop_out` |
| `a_start_waits_for_the_nodes_first_read` | S-CLUSTER-02, S-EVOLVE-03 | `a_position_never_goes_back_along_an_actors_log` |
| `a_later_reply_never_moves_the_row_back` | S-VERIFY-02 | `a_position_never_goes_back_along_an_actors_log` |
| `open_work_is_read_after_the_row_moves` | S-CLUSTER-01's default | `no_move_lands_under_old_rules_after_the_answer` |
| `the_answer_waits_for_the_drain` | S-CLUSTER-01, S-EVOLVE-03 | the same |
| `the_answer_waits_for_the_older_life` | S-CLUSTER-01's default | the same |
| `an_answer_reads_the_barrier_row` | S-CLUSTER-01 | the same |
| `a_restore_stops_at_the_first_snapshot` | section 0 | the same |
| `a_position_heard_while_asking_stays_wanted` | S-EVOLVE-03 | `the_row_catches_up_with_no_one_asking` |
| `each_ask_remembers_what_it_is_from_before` | S-EVOLVE-03 | the same (finding F-2) |

`each_move_runs_under_what_the_pointer_named`, `a_read_after_the_answer_is_under_the_new_rules` and `at_rest_every_deploy_is_answered` hold under every run and have no rule of their own here. The rules are the author's own. No plant agent has tried this model.

## Findings

**F-1. A handler can read the old row after the drain has read what is open.** `OnNode::adopt` in `temper_host::pointers` reads `facts.open_work(actor)` for what the answer waits for, and returns `NodeWork::Put` for the row. Whoever drives the node writes the row after the turn ends. On a real node that driver is `node.keep_running` in `crates/temper-serve/src/main.rs`, a thread of its own, and `node.board_put` is a call to the runtime, so a handler can start in between: it reads the old row, it is in no drain, and the barrier row can pass while it runs. Its commit then lands under the old bundle after the answer, which S-CLUSTER-01 forbids. Shortest run, `--without=open_work_is_read_after_the_row_moves --stop=no_move_lands_under_old_rules_after_the_answer` at `default`: 26 steps. The simulator can't show it: its driver applies a turn's work with no handler between (`node_work` in `temper_sim`). The fix is small: move the row, and read what is open on a later turn, before the answer can pass. As read at `33a9ffb9`, and at `4363c36a` for `temper-serve`.

**F-2. Under the simulator's driver, a stale reply can clear what the node wants.** A node asks for the pointer again after `ASK_LASTS_MS`, so under the simulator two asks can be out, and `node_calls` lets a late reply count. `heard_while_asking` is one flag, which the first reply clears, so the second reply, also from before the deploy, sets `wants` to none and nothing asks again. The row then stays behind until something else asks. Shortest run at size `two-asks`: 21 steps. A real node can't reach it, since `temper-serve` waits for each ask, and `node.ask` drops a late reply. So the simulator's driver can do what a node's can't, which is the first of the AGENTS.md pathologies, and it's what to fix there: one ask out at a time, or a memory per ask, as this model holds with `each_ask_remembers_what_it_is_from_before`.

**F-3 and F-4, from the walk against the code.** The code settles an older life only when someone asks for an answer, in every life, and its control actor tells its node the head on every request. The model's first life is settled from its start, and its node hears only a deploy, an ask for an answer and a start that waits. Each is the code waiting longer or reading sooner, and nothing this model holds breaks. `RESULTS.md` has both.

## What it leaves out

- **More than one node.** That is `barrier-on-host`, and `temper_host::pointers` says "for one node". What stops a takeover to a node whose row is older than the actor's last commit, which S-CLUSTER-02 forbids ("never one older than its actor's last commit records"), is for it and not here.
- **A message's position.** On one node a receiver's row is never behind its sender's. `messages` holds M-5.
- **Converters and the background pass.** The `conversion` model has those.
- **A failed read's ask-again, and time.** An ask may simply never be heard.
- **A control holder replaced while its node lives.** On one node the control actor's holder goes with its node.

## How the code is tied

The steps are named for `temper_host::pointers`, `ControlRequest` and `HandlerTxn`'s `OnNode`, and `crates/temper-host/src/pointers.rs` names `open_work_is_read_after_the_row_moves` and `each_ask_remembers_what_it_is_from_before` where it keeps them. `checks/models-of-the-rest/ties.txt` names the scenario that holds the program to each rule that has one. Two walks hold the code to this model's own source, in `checks/79-models-of-the-rest`:

- `models/board-tie` walks the control steps against the real control actor, so `only_an_admitted_bundle_deploys`, `a_deploy_commits_only_from_its_parent` and `a_start_with_no_end_ends_unknown` can't drift from `control.rs`.
- `models/board-row-tie` walks the node's steps against the real `Pointers::turn`, a handler's start against `ServedMachine::can_serve` and an ask for the answer against the control actor's `AnswerOf`, with the node's board between them as rows in memory. The two must agree on what the row names, what is drained, what each handler serves under, when the barrier passes and when a deploy is answered. It holds `a_start_waits_for_the_nodes_first_read`, `a_later_reply_never_moves_the_row_back`, `open_work_is_read_after_the_row_moves`, `the_answer_waits_for_the_drain`, `the_answer_waits_for_the_older_life`, `an_answer_reads_the_barrier_row`, `a_position_heard_while_asking_stays_wanted` and `each_ask_remembers_what_it_is_from_before`.

Nothing walks `the_row_moves_only_after_the_reply_check` or `a_restore_stops_at_the_first_snapshot`: the reply check and the restore are the runtime's, and no code of ours keeps them. `models/board-row-tie/README.md` says where the code and this model differ (F-3 and F-4 in `RESULTS.md`), and what the walk does with each.

F-1 and F-2 are fixed in the code: the row moves on one turn and what is open is read on the next, and an ask's reply says what it is from before. `models/board-row-tie` puts handlers between a turn that moves the row and the row's move, and finds them in the code's drain. The simulator's driver now runs a node's handlers between a turn and its work, so `a_handler_between_a_turn_and_its_row_is_in_the_drain` goes red on F-1. No scenario holds F-2, since a second ask out takes a first ask's reply held for 30 s.

## Runs

```sh
cargo run --release --offline --locked -- check                         # default: moves and a read across one deploy
cargo run --release --offline --locked -- check --size=restart          # the process dies in the middle
cargo run --release --offline --locked -- check --size=two-from-one-base
cargo run --release --offline --locked -- check --size=two-asks         # two deploys, and the simulator's two asks out
cargo run --release --offline --locked -- races
```
