# What ties the board model's node to the code's pointers turn

`src/main.rs` compiles the board model's own `model.rs` and `props.rs`, from `kernel/stateright/board-fence-held` (board-held with Option B's settle: one time fence per node life in place of a claim of each actor an older life names, t-v2-evolve-never-scans-actors; until then it compiled `board-held`, whose README the fence model's builds on), with `temper-kernel` and `temper-host`, takes seeded walks of the whole model, and asks each step of the code too: a node's steps of `Pointers::turn` in `temper_host::pointers`, a handler's start of `ServedMachine::can_serve`, and the control actor's steps of the kernel's control actor, as `models/board-tie` does. No node is in memory. The node's board is rows in memory, keyed by `board_key` as the host keys them, and what `NodeFacts` says is the model's own state: what is open is the model's open handlers, by id, and what is held and stored is what the model's claims and snapshots say. Whatever drives the node is the walk, and it keeps a driver's one contract, that a turn's work is done before the next turn, and takes a life's first turn as the node starts, on an empty board, as `PointerTurns::begin` is taken.

The code's clock is the model's: a tick is a third of `older_life_uploads_land_within_ms()` (240 s, so 80 s), since the model's fence is `WINDOW + FLIGHT` plus one tick, 3 at the sizes walked. Each life of the code begins its wait at its first turn, at the tick the model's life began. The walk's first life began a whole wait before its first step, since the model's first life has no older life. A size with two asks out jumps the clock an hour before a turn with room for a second ask, past the code's wait for an ask out; no such size restarts, and the walk refuses one that does.

At each step the two must agree on:

- **What the row names.** The board's pointer row against the model's `row`, after every step, and what each turn moves it to against what the model's node adopts.
- **What is drained.** What the code's turn keeps as older against the model's `older`, both cut to what is still open. Nothing the code writes shows that before the barrier moves, so it's read off `Pointers`' `Debug`.
- **What a handler serves under.** A handler the model starts is under the row; the code's start hook serves only on a row, and the row it serves under is the model's. A start before this life's first read waits on both sides, and tells the node so.
- **When a deploy is answered.** The board's barrier row against the model's `passed` after every turn, both ways: the code's barrier passes only where the model's node gives the answer, and the model's gives it only where the code's passes, but for F-3 below. An ask for the answer is asked of the code's control actor, which says `Answered` exactly when the model's `Answer` can be taken.
- **When the older life ends.** The code's wait (`now >= older_life_ends_ms`) never ends before the model's fence has passed (`OlderLifeSettles`, taken on each turn the model's clock allows it).
- **What the node asks, and that it loads nothing.** A turn asks for the pointer exactly when the model's node is behind with room for an ask, and what that ask reads is what the model's reads. A turn that loads an actor (`NodeWork::LoadToRead`) fails the walk: the model's node claims and loads nothing for an older life.

A turn of the code's is the model's steps in the code's order: the reply heard, what was on the board (`TakeSignals`), the older life's fence (`OlderLifeSettles`), the ask, and the answer. A restart and a clean end (`CleanStop`) each begin a new life of the code; a tick moves its clock, and drops a control write an older life left that can no longer land. The turn after one that moved the row comes at once. Between a turn that moved the row and the row's move on the board, a handler may start, and it reads the old row: in the model it started before the reply was heard. That is F-1's window, and the walk puts up to two handlers in it. Without `open_work_is_read_after_the_row_moves` the model holds the move as `moving`, and the walk holds the code's row until the model's `MoveTheRow`.

## What it holds

It holds eight of the model's rules, the row in `checks/models-of-the-rest/walks.txt`: each, taken out of the model, has the walks find the model and the code apart, and the walk exits 1 if one doesn't.

| Rule | The code that keeps it | Without it in the model, the first walk apart |
|---|---|---|
| `a_start_waits_for_the_nodes_first_read` | `ServedMachine::can_serve` | `default` seed 1, `Start`: the model's handler starts under no row and the code's start hook waits |
| `a_later_reply_never_moves_the_row_back` | `OnNode::adopt`'s `adopted >= position` | `two-asks` seed 5, `HearPointer(0)`: the model's node adopts position 5 again and the code's keeps its row |
| `open_work_is_read_after_the_row_moves` | `drain_unread`, and `read_what_is_open` at a turn's start | `default` seed 1, `HearPointer(0)`: the code's barrier passes with the row it moves, and the model's waits for its `MoveTheRow` |
| `the_answer_waits_for_the_drain` | `give_the_answer`'s `older.is_empty()` | `default` seed 2, `HearPointer(0)`: the model's node answers with handler 2 open from before the swap, and the code's barrier doesn't pass |
| `the_answer_waits_for_the_older_life` (now the fence's wait) | `give_the_answer`'s `older_life_ended`, from `older_life_ends_ms` | `restart` seed 16, `HearPointer(0)`: the model's node answers with its fence ahead, and the code's barrier doesn't pass |
| `an_answer_reads_the_barrier_row` | `answer_of` in `control.rs` | `default` seed 1, `AskAnswer(3)`: the model answers with no barrier passed for it, and the code says the deploy waits |
| `a_position_heard_while_asking_stays_wanted` | `heard`'s `on.wants <= wanted` | `two-asks` seed 12: the code asks again for what it heard while asking, and the model's node wouldn't |
| `each_ask_remembers_what_it_is_from_before` | the same, with `Asked::Pointer`'s `wanted` | `two-asks` seed 101: the same |

The walks take 300 seeds at each of `default`, `restart`, `two-asks`, `restart` with two actors and `two-restarts`, 100 steps each, at the model's WINDOW 1, FLIGHT 1 and TIME 2. Half hold a restart and a clean end until a deploy has landed, so a later life has one to answer while an older life's fence is ahead. They fail as saying too little under 100 swaps, 30 drains, 15 handlers between a turn and its row, 100 barrier passes, 30 answers, 100 waiting starts, 10 turns where the answer waited on the fence alone, or 10 barrier passes in a later life. What one run reached is in `RESULTS` below.

The fence's own rules, `the_fence_covers_the_whole_window`, `an_unclean_end_sets_the_fence` and `a_clean_end_keeps_an_older_fence`, are not named: each, taken out, makes the model's fence shorter, and the code counts its wait from its own life's start, never from a dead life's last signing, so it waits at least as long whatever the model's fence says (F-3). The walk holds the code to never ending its wait before the model's fence; it can't tell a shorter model fence from a longer code wait. `the_provider_refuses_an_expired_signature` is the store's, not the node's.

## What it doesn't reach

- What the code's wait rests on: that the store refuses a write past its signing's expiry, and that an older process signs nothing once a new life has begun (board-fence-held's `zombie` size). The walk's code is handed the clock; the bucket client and serve's lock are not run here.

- `the_row_moves_only_after_the_reply_check`: a reply leaves only once its check passes, which the runtime does and nothing here does. The walk hands a reply over only when the model's node can hear it.
- `a_restore_stops_at_the_first_snapshot`: what an older life's write does to a restore is the runtime's, and the actors' logs here are the model's alone.
- `only_an_admitted_bundle_deploys`, `a_deploy_commits_only_from_its_parent` and `a_start_with_no_end_ends_unknown` are `models/board-tie`'s. This walk asks the control steps of the code's control actor too, and holds them the same way, but its row in `walks.txt` doesn't name them.
- A background pass: the walk's app has no converters.
- More than one node, faults, time and the simulator's driver. It's no scenario, and proves nothing about a node under faults.

## Where the two differ, and what the walk does with it

- **F-3.** The code counts its wait for an older life from its own life's first turn, a whole `older_life_uploads_land_within_ms()`, after a clean end too. The model counts its fence from the dead life's last signing, and a clean end with no older fence left costs it nothing. So the code's wait ends at the model's fence or later, never sooner, and its barrier can pass later than the model's. Where the model's node would give the answer with its fence passed and the code's wait not ended, the walk counts it and doesn't take the model's step. (Before Option B, F-3 was the code's look at an older life waiting for an ask the model's didn't.)
- **F-4.** The code's control actor tells its node the head on every request it answers, while the node hasn't adopted it. The model's node hears only a deploy, an ask for an answer and a waiting start. So the code's node can read its pointer sooner than the model's. The walk puts on the board only what the model's step tells, and counts the code's tells ahead of what the model's node knows.

Neither breaks what the model holds: each is the code waiting longer or reading sooner. `docs/MODELS.md` has them.

## Tried from the code

On a workspace, at `f9f94f3c`, against `board-held`, each guard below was taken out of the code in turn on a scratch tree, never committed, and the walk run with no rule named. Each exits 1, and this is the line it printed, after its seed. The older life's row is from the fence code, against `board-fence-held` (RESULTS below):

| Guard taken out | What the walk printed |
|---|---|
| `&& self.older.is_empty()` in `give_the_answer` | `default seed 7: HearPointer(0): the code's barrier passes Some(2) and the model's node gives no answer, its drain [0, 1] of open [0, 1] and its older life settled true` |
| `&& older_life_ended` in `give_the_answer`, made true | `restart seed 16: HearPointer(0): the code's barrier passes Some(2) and the model's node gives no answer, its drain [] of open [] and its older life settled false` |
| F-1's fix: `read_what_is_open` moved after the replies, so a turn reads what is open before its row has moved | `default seed 21: HearPointer(0): the code drains {1} and the model's node {1, 2}`: handler 2 began between the turn and the row's move |
| `answer_of`'s barrier check, made always true | `default seed 4: AskAnswer(3): the code answers the deploy at 3 and the model's barrier has passed None` |
| `can_serve`'s pointer row check, made always true | `default seed 1: Start { actor: 0, is_move: true }: the code's start hook serves with no row, and the model's start waits` |
| `adopted >= position` in `adopt`, made `==` | `two-asks seed 47: HearPointer(0): the code moves the row to (5, 1) and the model's node keeps Some((6, 2))` |
| `&& on.wants <= wanted` in `heard`, the one guard for `a_position_heard_while_asking_stays_wanted` and `each_ask_remembers_what_it_is_from_before` | `two-asks seed 11: HearPointer(0): the code doesn't ask for the pointer and the model's node would` |

The positions the walk prints from the code are the machine's, numbered from 0. The model's are one more, but for 0, before any deploy, in both.

## RESULTS

On warm-2, job `v2-evolve-B-ties-1796096640-18246` (submit log `v2-evolve-B-ties-20261201T033117Z-18232`, exit 0), at
scratch commit 923ddc94d3: the code at v2-evolve-B-code 6c7142745f with this tie on `board-fence-held`, built and run as
checks/79-models-of-the-rest runs it (`cargo build --offline --locked`, then `walk` with its row's rules; each named rule
checked against the model's own `rules` first). Exit 0, in 16 s:

```
board-row-tie: 300 walks at each of 5 sizes, 150000 steps, 39710 turns, 372 swaps, 124 drains, 29 handlers between a turn and its row, 1317 barrier passes (122 in a later life), 486 answers, 2112 waiting starts, 26 turns an answer waited on the older life's fence alone, the model and the code at one on each; 1239 positions told ahead of what the model's node hears (F-4), and 27344 turns where the model's fence had passed and the code's wait, counted from its life's start, had not (F-3)
```

Each of the 8 named rules taken out, the first walk apart is the table above's. In the same job, `&& older_life_ended`
made `&& true` in `give_the_answer` on the box's tree (never committed): the walk with no rule named exits 1 at
`restart seed 16`, the line in the table above.

F-3's count is large because the model's clock stops at TIME 2 once no fence is ahead, and a later life's code wait, counted
from its start, often ends past that: those lives never answer in the code, and the walk takes none of the model's answers
there. 122 passes in later lives are where both ended.

