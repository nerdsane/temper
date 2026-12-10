# The adoption model, held

One app on one node: how `temper-serve` adopts its app's deploys and answers them, step by step in the order the code takes
them. `--set AT_MAIN=1` is the code at main `2a48059b22`. Without that, the five fixes are in, which the code holds since
adopt-fix (the `held` of its name): the older life is looked at again from one whole listing, a `POINTER_ASK_AGAIN` after the
last look ended, each actor still `Older` loaded at every look (a load can be turned away, and an actor starts only on a
load), and no look waits on an ask or a swap. How many reads a look makes is not modelled:
the code reads at most `OLDER_LIFE_READS_PER_TURN` a turn, and `models/adoption-tie`'s `long-look` holds it to that. It is
checked to a stated size and proves nothing past it.
`RESULTS.md` says what ran. `models/adoption-tie` walks it against production's `PointerTurns` on a real `NodeBoard`.

## The state machine

| Part | The code | In the model |
|---|---|---|
| Board rows a handler writes | `HandlerTxn::tell_node` puts at once (crates/temper-host/src/lib.rs:525-529) | `Deploy`, `AskAnswer`, `Request` and an ask's own run write rows between any two other steps |
| Wants | `run_control` names the head while the board's pointer row is behind it, on every control request (crates/temper-kernel/src/control.rs:2487, read by `adopted_position`, :2419) | `tell_wants` |
| Counts | `answer_of` writes it while the barrier row is behind the deploy asked about (control.rs:2238-2260); the API asks once per deploy request (crates/temper-api/src/lib.rs:3196-3227) | `AskAnswer` |
| A turn's read | `keep_the_pointers` reads `board_rows()` once and calls `PointerTurns::begin` (crates/temper-serve/src/bin/temper-serve.rs:806-811; pointers.rs:562-569); nothing on an empty board with nothing heard | `Turn` |
| What a turn decides | `Pointers::turn` (pointers.rs:319-363): what is open after a swap, the reply heard, the board's rows in key order, then the ask and the answer | `Adoption::turn`, the same order |
| A turn's work | done one item at a time, each `Remove` by key whatever the row holds now (temper-serve.rs:812-839; `NodeBoard::remove`, vendor/temperd/crates/execution/src/actor.rs:144-151) | `Work`, one item a step, anything between |
| The ask | `Node::ask` holds the turn's thread up to 60 s + 5 s (vendor/temperd/crates/runtime/src/node.rs:590-621; messaging/src/retry.rs:12-14); the reply goes back with `heard` | `Work` on an `Ask`: `Done`, `NoReply`, `NeverRan` |
| A failed ask | no reply, another kind, a handler failure or the timeout: only `ask_again_ms` = now + 1 s (pointers.rs:377-381, `POINTER_ASK_AGAIN`), and pointers.rs logs nothing; `Node::ask` logs a handler failure, a send that never ran and an unknown end (node.rs:603-614), but not its timeout (node.rs:616-619), and a reply of another kind is logged nowhere | `NoReply` / `NeverRan` set `retry_armed`; `Tick` is the second passing |
| Adoption | `adopt` moves the row only forward, and marks the drain on a swap (pointers.rs:423-438); a reply clears what it says was never committed (:383-386) | `adopt` |
| The older life | at main, looked at on a turn that takes a Counts row, and only then; since adopt-fix, at each look until settled (`OnNode::look_at_the_older_life`); settled once every listed actor is `Clean` or `Stored`; `Older` ones are loaded | `settle` at main, `look` held |
| A load | `NodeWork::LoadToRead` hands the actor to the runtime, which may turn it away, and puts it out once it is idle if only reads reached it; an actor an older life names starts on this life on a load; the node's loads to read are at most `READ_LOADS_AT_ONCE` (64) at once, which no size here reaches, and one still out is loaded again at each look, holding the room it held until a look at the execution asked after its load no longer names it | `Work` on a `Load`: `Done` leaves it pending, `NeverRan` turns it away; `Starts` needs it pending |
| Standing | `Older` until this life holds it at its owner's epoch, `Claimed` until its first snapshot is listed, then `Stored` (vendor/temperd/crates/execution/src/facts.rs:169-195); a failed listing names no actor (:104-108, :199-215); the node reads the store alone, so it reads `Claimed` as `Older` and loads it, which a held actor takes as nothing | `Starts`, `Stores`, `Stops`; `Turn { listing_fails }` |
| The answer | the barrier row moves once the drain is read and ended and the older life is settled (pointers.rs:489-506) | `give_the_answer` |
| A restart | a new process: empty board, new `Pointers`, every actor an owner record names is an older life's | `Restart` |

Actor 0 is the control actor. Any control request starts it, and a served machine starts only once its first snapshot is
stored (`STARTS_ON_ITS_FIRST_SNAPSHOT`, crates/temper-kernel/src/served.rs:464), so the control actor that answers is
`Stored` and a handler runs only on a stored actor. The members are what an answer waits for: one no request has touched
since the restart is `Older` when the Counts turn looks, is loaded by that turn, starts (`Claimed`) and is stored.

## Properties

Safety: `nothing_is_adopted_past_the_journal` (the row, what the node adopted and the barrier are at most the journal's head,
and the barrier at most the row), `the_row_never_moves_back` (adoption follows the journal's order), `no_answer_while_an_older_life_can_write`
(no answer in a life while an actor an older life named has had no first snapshot of this life stored),
and `no_answer_while_an_old_handler_is_open`. A look waits on no ask or swap: its reads come before the turn's work, so an
ask or a swap waits on at most `OLDER_LIFE_READS_PER_TURN` of them, which the model does not count and `models/adoption-tie`
holds the code to on every turn.

Liveness, read where the node is at rest (`Adoption::at_rest`: every step fair scheduling must take, the node's turns and
work, time, every actor's start and store and a handler's end, changes nothing once a second has passed, other than arming the
next retry or look; so a node that looks each second and loads nothing is at rest): `every_deploy_this_life_heard_of_is_adopted`
(every position a Wants row named in this life is on the row) and `every_asked_deploy_is_answered` (every deploy whose answer
was asked in this life is answered). Requests, faults, restarts, stops and handlers are what may never come again, so a
state at rest owing either is a run where the node turns forever and never gives it. A life that no request reached owes
nothing: it heard of no deploy and was asked for no answer. Any other cycle of progress steps that never rests is not caught:
in this model, time moves only to make a retry or a look due, and every fault is bounded.

## Rules

| Rule | In the code? | Without it |
|---|---|---|
| `the_older_life_is_looked_at_again_each_turn` | yes, since adopt-fix | `every_asked_deploy_is_answered` |
| `a_turn_takes_off_only_the_rows_it_read` | yes, since adopt-fix | `every_deploy_this_life_heard_of_is_adopted` |
| `a_failed_listing_settles_nothing` | yes, since adopt-fix | `no_answer_while_an_older_life_can_write` |
| `a_node_behind_takes_its_turn_on_an_empty_board` | yes, since adopt-fix | `every_deploy_this_life_heard_of_is_adopted` |
| `the_answer_waits_for_the_older_life` | yes, pointers.rs:497 | `no_answer_while_an_older_life_can_write` |
| `the_answer_waits_for_the_drain` | yes, pointers.rs:495-496 | `no_answer_while_an_old_handler_is_open` |

## What it leaves out

Status waits (`waited:` rows), the background pass, more than one app or node, a store read that says nothing of one actor's
standing (it reads `Older`, which only loads it again), a listing cut short after some pages (it names some actors and not
others: the same as a failed one for those it leaves out), and an actor whose start never ends, which fair scheduling here
excludes. Bounds are per size (`adoption-held-model check --size=NAME`).
