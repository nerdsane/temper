# What ties the board model's node to the code's pointers turn

`src/main.rs` compiles the board model's own `model.rs` and `props.rs`, from `kernel/stateright/board-held` (the copy that keeps a restore's window per life, so it holds at two restarts; the first `board`, retired on 13 November under decision 204 (b), failed two properties there with no plant), with `temper-kernel` and `temper-host`, takes seeded walks of the whole model, and asks each step of the code too: a node's steps of `Pointers::turn` in `temper_host::pointers`, a handler's start of `ServedMachine::can_serve`, and the control actor's steps of the kernel's control actor, as `models/board-tie` does. No node is in memory. The node's board is rows in memory, keyed by `board_key` as the host keys them, and what `NodeFacts` says is the model's own state: what is open is the model's open handlers, by id, and how an actor stands is what the model's claims and snapshots say. Whatever drives the node is the walk, and it keeps a driver's one contract, that a turn's work is done before the next turn.

At each step the two must agree on:

- **What the row names.** The board's pointer row against the model's `row`, after every step, and what each turn moves it to against what the model's node adopts.
- **What is drained.** What the code's turn keeps as older against the model's `older`, both cut to what is still open. Nothing the code writes shows that before the barrier moves, so it's read off `Pointers`' `Debug`.
- **What a handler serves under.** A handler the model starts is under the row; the code's start hook serves only on a row, and the row it serves under is the model's. A start before this life's first read waits on both sides, and tells the node so.
- **When a deploy is answered.** The board's barrier row against the model's `passed` after every turn, both ways: the code's barrier passes only where the model's node gives the answer, and the model's gives it only where the code's passes. An ask for the answer is asked of the code's control actor, which says `Answered` exactly when the model's `Answer` can be taken.
- **What the node asks, and for whom it loads.** A turn asks for the pointer exactly when the model's node is behind with room for an ask, and what that ask reads is what the model's reads. It loads for an older life exactly the actors the model's node claims.

A turn of the code's is the model's steps in the code's order: the reply heard, what was on the board (`TakeSignals`, `OlderLifeSettles`), the ask, and the answer. The turn after one that moved the row comes at once. Between a turn that moved the row and the row's move on the board, a handler may start, and it reads the old row: in the model it started before the reply was heard. That is F-1's window, and the walk puts up to two handlers in it. Without `open_work_is_read_after_the_row_moves` the model holds the move as `moving`, and the walk holds the code's row until the model's `MoveTheRow`.

## What it holds

It holds eight of the model's rules, the row in `checks/models-of-the-rest/walks.txt`: each, taken out of the model, has the walks find the model and the code apart, and the walk exits 1 if one doesn't.

| Rule | The code that keeps it | Without it in the model, the first walk apart |
|---|---|---|
| `a_start_waits_for_the_nodes_first_read` | `ServedMachine::can_serve` | `default` seed 1, `Start`: the model's handler starts under no row and the code's start hook waits |
| `a_later_reply_never_moves_the_row_back` | `OnNode::adopt`'s `adopted >= position` | `two-asks` seed 1, `HearPointer(0)`: the model's node drains again for a reply it already had, and the code's doesn't |
| `open_work_is_read_after_the_row_moves` | `drain_unread`, and `read_what_is_open` at a turn's start | `default` seed 4, `HearPointer(0)`: the code's barrier passes with the row it moves, and the model's waits for its `MoveTheRow` |
| `the_answer_waits_for_the_drain` | `give_the_answer`'s `older.is_empty()` | `default` seed 7: the model's node answers with handlers 0 and 1 open from before the swap, and the code's barrier doesn't pass |
| `the_answer_waits_for_the_older_life` | `give_the_answer`'s `older_life_settled` | `restart` seed 7: the model's node answers with its older life unsettled, and the code's barrier doesn't pass |
| `an_answer_reads_the_barrier_row` | `answer_of` in `control.rs` | `default` seed 4, `Answer(3)`: the model answers with no barrier passed, and the code says the deploy waits |
| `a_position_heard_while_asking_stays_wanted` | `heard`'s `on.wants <= wanted` | `two-asks` seed 11: the code asks again for what it heard while asking, and the model's node wouldn't |
| `each_ask_remembers_what_it_is_from_before` | the same, with `Asked::Pointer`'s `wanted` | `two-asks` seed 81: the same |

The walks take 300 seeds at each of `default`, `restart`, `two-asks` and `restart` with two actors, 100 steps each. Half hold a restart until a deploy has landed, so a later life has one to answer while an older life names what it held. They fail as saying too little under 100 swaps, 30 drains, 15 handlers between a turn and its row, 100 barrier passes, 30 answers, 100 waiting starts or 10 loads for an older life. What one run reached, when the walk compiled the first `board`, was in that model's `RESULTS.md`, which went with it on 13 November (decision 204 (b)); it stands in git at main 12d937200. The walks restart at most once, so the queue of late writes this keeps never holds two.

## What it doesn't reach

- `the_row_moves_only_after_the_reply_check`: a reply leaves only once its check passes, which the runtime does and nothing here does. The walk hands a reply over only when the model's node can hear it.
- `a_restore_stops_at_the_first_snapshot`: what an older life's write does to a restore is the runtime's, and the actors' logs here are the model's alone.
- `only_an_admitted_bundle_deploys`, `a_deploy_commits_only_from_its_parent` and `a_start_with_no_end_ends_unknown` are `models/board-tie`'s. This walk asks the control steps of the code's control actor too, and holds them the same way, but its row in `walks.txt` doesn't name them.
- A background pass: the walk's app has no converters.
- More than one node, faults, time and the simulator's driver. It's no scenario, and proves nothing about a node under faults.

## Where the two differ, and what the walk does with it

- **F-3.** The code settles an older life only when someone asks for an answer, in every life, and looks again only when asked again. An actor this life has claimed whose first snapshot is on its way counts as unsettled. The model's first life is settled from its start, a later one settles with no second ask, and it waits only for actors an older life names. So the code's barrier can pass later than the model's, never sooner. Where the model's node would give the answer and the code's older life isn't settled, the walk counts it and doesn't take the model's step. A second ask the model folds into the first still goes to the code.
- **F-4.** The code's control actor tells its node the head on every request it answers, while the node hasn't adopted it. The model's node hears only a deploy, an ask for an answer and a waiting start. So the code's node can read its pointer sooner than the model's. The walk puts on the board only what the model's step tells, and counts the code's tells ahead of what the model's node knows.

Neither breaks what the model holds: each is the code waiting longer or reading sooner. `docs/MODELS.md` has them.

## Tried from the code

On a workspace, at `f9f94f3c`, each guard below was taken out of the code in turn on a scratch tree, never committed, and the walk run with no rule named. Each exits 1, and this is the line it printed, after its seed:

| Guard taken out | What the walk printed |
|---|---|
| `&& self.older.is_empty()` in `give_the_answer` | `default seed 7: HearPointer(0): the code's barrier passes Some(2) and the model's node gives no answer, its drain [0, 1] of open [0, 1] and its older life settled true` |
| `&& self.older_life_settled` in `give_the_answer` | `restart seed 6: HearPointer(0): the code's barrier passes Some(2) and the model's node gives no answer, its drain [] of open [] and its older life settled false` |
| F-1's fix: `read_what_is_open` moved after the replies, so a turn reads what is open before its row has moved | `default seed 21: HearPointer(0): the code drains {1} and the model's node {1, 2}`: handler 2 began between the turn and the row's move |
| `answer_of`'s barrier check, made always true | `default seed 4: AskAnswer(3): the code answers the deploy at 3 and the model's barrier has passed None` |
| `can_serve`'s pointer row check, made always true | `default seed 1: Start { actor: 0, is_move: true }: the code's start hook serves with no row, and the model's start waits` |
| `adopted >= position` in `adopt`, made `==` | `two-asks seed 47: HearPointer(0): the code moves the row to (5, 1) and the model's node keeps Some((6, 2))` |
| `&& on.wants <= wanted` in `heard`, the one guard for `a_position_heard_while_asking_stays_wanted` and `each_ask_remembers_what_it_is_from_before` | `two-asks seed 11: HearPointer(0): the code doesn't ask for the pointer and the model's node would` |

The positions the walk prints from the code are the machine's, numbered from 0. The model's are one more, but for 0, before any deploy, in both.
