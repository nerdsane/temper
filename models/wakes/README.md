# The wakes model

A wake sends a person's readable changes to the address they gave (S-DOOR-14), each as an outside effect of the app's wake actor (S-WORK-07). This is a Stateright model of that, written from SPEC alone and not from the code. It is checked to stated sizes and proves nothing for any size. `checks/79-models-of-the-rest` runs it.

## What it is

Two nodes, one app, one or two people with a wake each, one to three changes, and person 0's read grant, which can be taken.

- **The index.** A record commits a change (`Commit`) and the index's holder confirms its feed (`Feed`). Change `n` lands at index position `n`. The index keeps each record's newest row. Its holder then owes the wake actor word of it, which it only remembers.
- **The wake actor's log** holds each wake: on or off, its cursor, its delivery in flight (its change, its webhook-id, the attempts started, a start with no end) and what each change's delivery came to.
- **A round.** Its holder has a reason (`Tell` and the others below), begins a round under its epoch (`StartRound`), reads the index once for every wake, each person decided under what the index's node has adopted (`ReadIndex`), and in one commit queues each free wake's first change after its cursor (`FinishRound`).
- **An attempt.** `Begin` journals its start and is the go-ahead. `Decide` mints the read, `Send` puts it out, `Hear` is a 2xx, a 503, a timeout or a 410, and `End` journals it. A 503 and a timeout are tried again, up to 2 attempts, and the last of them ends the delivery unknown. A change that may not be read is journaled dropped (`Drop`). `Settle` is a new holder's unknown for a start it finds with no end.
- **The grants.** The taking is a commit of the control log. Each node adopts it, and then it is answered (the barrier, S-CLUSTER-01).
- **Faults.** A crash loses all a node only remembers. A lease runs out in two steps, since clocks differ: at `Lapse` the others may take the node's actors while its own clock still says it is within its lease, and at `LapseHere` its own clock says so too. It then starts again (`Rejoin`) with nothing it remembered. The word the index owes can be lost.

Assumed, and checked by the models under `../kernel/stateright/on-host`: an actor's write and the reply that rests on it take effect together, and only for its holder in its current epoch. A step here is one such gated ask. A replaced holder's ask changes nothing but what that node believes.

## What it promises

| Asked for | Property | Broken variant that fails it, shortest run |
|---|---|---|
| One delivery in flight per wake | `at_most_one_delivery_is_in_flight_per_wake` | without `a_wake_has_one_delivery_at_a_time`, 11 steps. The same variant then sends one change under two ids, 17 steps |
| The same, read off what the nodes may still send | `no_two_deliveries_of_a_wake_are_under_way` | the model itself at `stalled`, 21 steps (F-3) |
| The cursor moves only on a journaled outcome | `the_cursor_is_at_the_last_journaled_outcome` | without `the_cursor_moves_with_the_outcome`, 6 |
| One webhook-id per change, across retries and holder changes | `each_change_goes_out_under_one_webhook_id` | without `a_delivery_keeps_its_webhook_id`, 14; without `a_change_is_queued_after_the_logs_cursor`, across a holder change, 19 |
| Nothing is sent that may not be read, decided at the send | `nothing_is_sent_that_its_node_knows_may_not_be_read` | without `an_attempt_is_decided_when_it_is_sent`, 11; without `each_attempt_is_decided_again`, on a retry, 16 |
| | `nothing_is_sent_after_an_answered_taking` | without `the_sender_decides_under_what_it_adopted`, 13; `a_decided_send_goes_before_its_node_adopts`, 13; `a_taking_is_answered_once_no_node_decides_without_it`, 11; `a_node_past_its_lease_sends_nothing`, 14 |
| | `no_attempt_is_let_through_for_a_hidden_record` | without `the_read_is_of_the_row_the_index_holds`, 10 (F-5) |
| A 410 turns the wake off and nothing more is sent | `no_attempt_begins_after_a_journaled_410` | without `a_410_turns_the_wake_off`, 17 |
| | `nothing_is_sent_after_a_journaled_410` | the same variant, 19; the model itself at `stalled`, 17 (F-4) |
| Only the wake actor's holder runs rounds | `no_two_nodes_run_rounds_at_once` | without `only_the_wake_actors_holder_runs_rounds`, 5; the model itself at `stalled`, 6 (F-3) |
| | `no_two_rounds_run_in_the_current_epoch`, which holds at every size, `stalled` too | the same variant, 5 |
| The index actor writes nothing for wakes | `the_index_actor_writes_nothing_but_its_feeds` | without `an_attempt_is_journaled_in_the_wake_actor`, 7 |
| Liveness | `every_readable_change_is_delivered_or_finally_failed` | the ten rules under "Liveness" |
| | `every_change_of_the_grants_is_answered`: no node waits for good to adopt | none. No rule taken out breaks it, so it guards the model's own text |

`wakes-model races` takes each of the 24 rules out in turn and prints each run above whose variant is the property's own rule. The second run of a row that names two properties or two lengths is `check --size=one --without=<rule> --stop=<property>`.

Three of the 24 show only that their switch exists, in `docs/MODELS.md`'s sense, since their property restates the guard or reads what only the taken-out branch does: `a_wake_has_one_delivery_at_a_time` (its run to two ids does not), `the_read_is_of_the_row_the_index_holds` and `an_attempt_is_journaled_in_the_wake_actor`. The ghosts the send, the decision and the begin set are set at every such step, whatever let it through.

## Liveness

Each change an enabled wake's person may read, that no newer change of its record has replaced in the index, is delivered or ends in a final failure (a 410, or unknown at the bound), and no delivery stays in flight. A 410 turns its wake off, and nothing is asked of a wake that is off.

**The fairness it assumes.** Every step but a choice is taken in the end if it stays open. The choices are a commit, the loss of a word, a taking or giving of the grant, a crash, a lease running out for the others, and a person turning a wake off or on. So a node that stopped starts again (but at `lost`), a receiver answers or its 5 s pass, a retry's backoff ends, a feed arrives, and a word lost is told again. Faults are bounded, so they end.

**Why a check at rest is enough.** `wakes-model cycles` finds no state that reaches itself, from every start, at every size pinned. So every run ends where only choices are left, and the property is judged there. With a cycle that would say nothing of a run that goes round it, so each `check` row in `checks/models-of-the-rest/results.txt` has its `cycles` row, over the same number of states. This is liveness to those sizes, and no temporal logic.

Each of these rules, taken out, leaves a readable change unsent for good:

| Rule | Where SPEC says it | Shortest run |
|---|---|---|
| `a_commit_of_the_index_gives_word` | S-DOOR-14 | 2 |
| `changes_go_in_the_indexs_order` | S-DOOR-14, by what a cursor is | 16 |
| `a_start_with_no_end_ends_unknown` | S-WORK-07 | 13 |
| `word_is_given_again_until_the_holder_answers` | not in S-DOOR-14 | 3 |
| `an_index_taken_up_gives_word` | not in S-DOOR-14 | 5 |
| `a_wake_actor_taken_up_starts_a_round` | not in S-DOOR-14 | 6 |
| `an_outcome_starts_a_round` | not in S-DOOR-14 | 13 |
| `word_during_a_round_starts_another` | not in S-DOOR-14 | 9 |
| `a_started_node_takes_up_the_index_and_the_wakes` | not in S-DOOR-14 or S-CLUSTER-01 | 6, at `restart` |
| `a_lost_nodes_index_and_wakes_are_taken_up` | S-CLUSTER-05. S-CLUSTER-01 says only actors with pending work | 3, at `lost` |

`restart` stops both nodes, so it reaches `all_is_delivered_after_every_node_restarts`: both changes in the index, none in the wake actor's log, `Crash(0)`, `Crash(1)`, `Restart(0)`, and node 0 takes up both actors and delivers both, with no request (25 steps).

## What SPEC gets wrong or leaves open

For the lead. Nothing here changes SPEC. Node and wake numbers are the steps' own, and `--stop=<property>` prints each run.

**F-1. S-DOOR-14 names one reason to read, and that one is not enough.** It says the holder "reads when the index's holder confirms a commit, never on a timer". With that alone, in each of these a readable change is never sent, until some other commit happens to come:
- *A delivery was in flight.* `Commit`, `Commit`, `Feed`, `Feed`, `Tell(0)`, one round that queues change 1, `Begin`, `Decide`, `Send`, `Hear(Took)`, `End`. Both commits were confirmed and told before the round, change 1's slot held the wake, and nothing reads again for change 2.
- *The wake actor's holder was lost after it heard.* `Commit`, `Feed`, `Tell(1)`, `Crash(1)`, `TakeUpWakes(0)`, `Restart(1)`.
- *The index's holder was lost before it told.* `Commit`, `Feed`, `Crash(0)`, `Restart(0)`, `TakeUpIndex(0)`. The index journals nothing for wakes, so only a take-up can tell again.
- *The word was lost.* `Commit`, `Feed`, `LoseWord`. A node that was replaced answers nothing for the wake actor, so a word it took is lost in the same way.
- *The word came during a round.* Node 0 takes the wake actor up: `StartRound(0)`, `ReadIndex(0)`, `Feed`, `Tell(0)`, `FinishRound(0)`. A round that takes its reason away as it ends takes this one too.

None of the five rules that close these is a timer. SPEC could say that a round also follows an outcome and a take-up of either actor, and that the word is asked until the wake actor's holder answers it.

**F-2. An unread change is pending work in no log, so S-CLUSTER-01 has no one take it up.** It "takes over a lost or drained node's actors that have pending work with nothing else asking", and loads an actor "on any request or when its next timer is due". A change past a cursor has neither. S-CLUSTER-05 says a running node eventually serves the actor of a lost holder, and neither says what a node does as it starts.
- *Every node stopped:* `Commit`, `Feed`, `Crash(0)`, `Crash(1)`, `Restart(0)`, `Restart(1)`, and nothing more happens. A node's start has to take up the index and the wake actor.
- *One node lost for good:* `Commit`, `Feed`, `Crash(0)`, with node 1 running and node 0 never back. No node starts, so a take-up at a node's start alone doesn't cover it. A running node has to take both actors up from a lost one, or S-CLUSTER-01 has to count an app's wakes as pending work. Each covers its own case: at `one`, `restart` and `stalled`, where every node comes back, the liveness property holds without `a_lost_nodes_index_and_wakes_are_taken_up`, and at `lost` it holds without `a_started_node_takes_up_the_index_and_the_wakes`.

**F-3. "Only the holder runs rounds" and "one delivery in flight" hold of the log, not of the nodes.** A node whose lease has run out for the others can't know that yet. At `stalled`:
- `no_two_nodes_run_rounds_at_once` fails: `Lapse(0)`, `TakeUpIndex(1)`, `Tell(0)`, `StartRound(0)`, `TakeUpWakes(1)`, `StartRound(1)`. Node 0's round read the log before it was replaced, and can write nothing. `no_two_rounds_run_in_the_current_epoch` holds, and with no lease lost the first holds too, crashes included. A check on the running program should read the epoch, or leave a lost lease out.
- `no_two_deliveries_of_a_wake_are_under_way` fails in 21 steps, and in 21 with `GRANTS=0`, where no grant changes. There node 0 sends change 1 once (a 503) and journals its second start (`Begin(0, 0)`). Then `TakeUpWakes(1)`, `StartRound(1)`, `ReadIndex(1)`, `Settle(1, 0)`, which ends change 1 unknown at its bound, `FinishRound(1)`, and `Begin(1, 0)` starts change 2. Node 0 still has its go-ahead for change 1, and S-WORK-07 lets it send, so change 1 may come after change 2. The log holds one delivery throughout.

**F-4. "A 410 turns the wake off" does not stop every send after it.**
- *Journaled, then a replaced holder sends* (`nothing_is_sent_after_a_journaled_410`, at `stalled`, 17 steps): `Begin(0)`, `Decide(0)`, `TakeUpWakes(1)`, `Settle(1)`, `Begin(1)`, `Decide(1)`, `Send(1)`, `Hear(1, Gone)`, `End(1)`, `Send(0)`.
- *Heard, and lost with its node* (a witness, at `one`, 16 steps): `Send(1)`, `Hear(1, Gone)`, `Crash(1)`, `TakeUpWakes(0)`, `Settle(0)`, `Begin(0)`, `Decide(0)`, `Send(0)`. Nothing had journaled the 410, so S-WORK-07 asks for this send.

What holds at every size is `no_attempt_begins_after_a_journaled_410`. With no lease lost, nothing is sent after a journaled 410 either.

**F-5. "That record at that position" names a row the index may no longer hold.** The index keeps only each record's newest row (S-READ-04). At `hidden`, change 2 leaves change 1's record one that person 0 may not read. Without `the_read_is_of_the_row_the_index_holds`: `Commit`, `Commit`, `Feed`, `Tell(0)`, `StartRound(0)`, `ReadIndex(0)`, `Feed`, `FinishRound(0)`, `Begin(0, 0)`, `Decide(0, 0)` lets change 1 through by its own row, after the index holds the row that hides the record. The model decides on the newest row and drops change 1. S-DOOR-14's words say the other, and S-READ-06 says only "for that record when it is delivered". SPEC has to say which row decides, and what a delivery sends once a newer row has taken its place. Here it sends its own change, under its own id.

**F-6. A send isn't covered by what makes a taken grant's answer safe.** S-READ-06 says nothing is delivered after a revocation is answered, and S-DOOR-14 decides a delivery "as a stream item is decided". S-CLUSTER-01 also leaves "one attempt already journaled" free to leave after the answer, and each wake attempt is journaled before it is decided. The model keeps S-READ-06, and needs three things S-DOOR-14 doesn't say, each of which lets a send leave after the answer when it is taken out:
- The node that sends decides under what **it** has adopted. With a decision made at the index's node: `Adopt(1)`, `Begin(1)`, `Decide(1)` under node 0's older grants, `Adopt(0)`, `AnswerGrant`, `Send(1)`.
- A node adopts only once what it decided has been sent: else `Decide(0)`, `Adopt(0)`, `Adopt(1)`, `AnswerGrant`, `Send(0)`.
- A node past its lease on its own clock neither decides nor sends, S-CLUSTER-01's rule for reads, with its wait of twice the skew before the answer: else `Lapse(0)`, `LapseHere(0)`, `Begin(0)`, `Decide(0)`, `Adopt(1)`, `AnswerGrant`, `Send(0)`. The check and the send are one step here. A node that stalls between them is in no model.

If SPEC means the exemption to cover wakes, then `nothing_is_sent_after_an_answered_taking` is not a promise and those rules go. All of it is the barrier's. Until the barrier lands, S-POLICY-04 answers a grant's change at its commit and lets a node decide a caller's request for up to 10 s under what it last heard, and it doesn't say whether a wake's read is one.

**F-7. Two things besides a commit make a waiting change sendable, and neither starts a round.** `every_readable_change_is_delivered_or_finally_failed` is pinned failing at both sizes. Whether this liveness is meant to cover them is SPEC's to say.
- *A grant given again* (`given`, 14 steps): `Commit`, `Feed`, `TakeGrant`, `Tell(0)`, a round whose read finds nothing that may be read, the taking answered, `GiveGrant`, adopted and answered. The change is still past the cursor, and nothing reads again. With `WORD_OF_A_GRANT=1`, where the index's holder also gives word once it has adopted the giving, it holds. At both of these rows a drop counts as an end, since a change dropped while its grant was taken is not sent once it is given again. So they don't show that a change waiting at the giving is never dropped by a sender that has yet to adopt it.
- *A wake turned on again* (`turned-on`, 8 steps): `Commit`, `Feed`, `TurnOff`, `Tell(0)`, a round that skips it, `TurnOn`. With `ROUND_WHEN_TURNED_ON=1` it holds. SPEC could instead start such a wake from now, as a new one.

**Readings taken where SPEC is silent.**
- A drop is journaled as an outcome, so it moves the cursor. S-DOOR-14 says only that the change is "dropped and not counted as sent".
- A delivery in flight when its person turns the wake off waits, and no attempt of it begins until the wake is on again.

## Sizes

| Size | Changes' records | Wakes | Crashes | Other | States | Pinned failing |
|---|---|---:|---:|---|---:|---|
| `default` | 0 | 2 | 1 | grant taken | 1,229,649 | |
| `default`, `CHANGES=2`, `CRASHES=0` | 0, 1 | 2 | 0 | grant taken | 531,262 | |
| `one` | 0, 1 | 1 | 1 | | 32,475 | |
| `one`, `WAKES=2` | 0, 1 | 2 | 1 | | 2,478,685 | |
| `rows` | 0, 1, 0 | 1 | 1 | a row replaced | 147,218 | |
| `taken` | 0, 1 | 1 | 1 | grant taken | 274,755 | |
| `hidden` | 0, 0 | 1 | 1 | change 2 hides the record | 17,905 | |
| `restart` | 0, 1 | 1 | 2 | every node can stop | 135,819 | |
| `lost` | 0, 1 | 1 | 1 | no node comes back | 11,370 | |
| `stalled` | 0, 1 | 1 | 0 | one lease runs out, grant taken | 3,744,495 | F-3's two, F-4's first |
| `given` | 0 | 1 | 0 | grant taken and given | 1,196 | F-7 |
| `given`, `WORD_OF_A_GRANT=1` | 0 | 1 | 0 | the same | 2,004 | |
| `turned-on` | 0 | 1 | 0 | turned off and on | 276 | F-7 |
| `turned-on`, `ROUND_WHEN_TURNED_ON=1` | 0 | 1 | 0 | the same | 540 | |

Every search ran to its end, and at each size `cycles` searched as many states and found that every run ends. Every other property holds. Each witness is reached at some size.

## What ran

All on the warm pool, 1 December 2026 (UTC), each on a snapshot of this folder off `c0f7aff0a0`. The seconds are a guide: the boxes are shared.

| Job | What it ran | Result |
|---|---|---|
| `v2-outbound-feed-20261201T014314Z-41465` | ten sizes, the races, cycles at three | exit 0; `24 races, 0 races not as required` |
| `...T014541Z-94127` | the pinned failures' runs; ten larger sizes | exit 0, each search to its end. `default` with `CHANGES=2` (two wakes, two changes, a crash, the taking): `states: 22807067 unique, 105291006 generated, max depth 70; 48.1 s; threads 14; BFS, exhaustive`, every property holds. `restart` with `CRASHES=3` and `CHANGES=3`: 1,651,130, every property holds. `stalled` with `LAPSES=2` and `GRANTS=0`: 6,820,908, the same three fail and no others |
| `...T014812Z-49576` | each pinned row and its `cycles`, at 4 threads | exit 0; the rows in `results.txt` are its `SM_LOG` lines. `stalled` takes 17.3 s and its cycles 27.5 s. `cycles` at `default` with `CHANGES=2`: `every_run_ends holds: 22807067 states searched, 272.2 s, one thread` |
| `...T015743Z-67602` | the README's variants that hold (F-2) | exit 0 |
| `...T015918Z-13170` | `checks/79-models-of-the-rest` whole, after four edits of the model, each with only this model's rows | exit 0. 79 exits 0 as it stands, every older row and walk with it, and 1 on each edit below. `86-reads-name-what-builds` exits 0 |

The four edits, by the first result 79 says moved, each at exit 1:
- every attempt let through (`let mut may = true`): `nothing_is_sent_that_its_node_knows_may_not_be_read is FAILS`, at `default`;
- the cursor moved at an attempt's start: `the_cursor_is_at_the_last_journaled_outcome is FAILS`, at `default`;
- no round at a take-up: `every_readable_change_is_delivered_or_finally_failed is FAILS`, at `default`;
- `a_410_turns_the_wake_off` in force with the rule taken out: `a rule no longer matters or no longer holds`, at `races`.

Job `...T015611Z-27880` was stopped, exit 143, and gave no result but the first edit's. Its second edit, a drop that leaves the cursor where it was, queues the same change again for as long as the index's node has not adopted the taking, so its search has no end. The cursor edit above replaced it. It is also a reason for the reading that a drop moves the cursor.

## What it leaves out

- The steps inside a gated ask, a restore's window and a write lost before it is durable (`on-host/log` and `on-host/calls`), so each write here is confirmed at once.
- The address, its parsing, public addresses, redirects and the cluster's names; signatures, keys and missing keys; what a missing key does to the cursor; the body; expiry; filters; the test delivery; and the making and removing of a wake.
- The backoff's length, the dedup window, the budget and any other time. A retry can come at any time.
- A 2xx after which the receiver did nothing, and any final failure but a 410. Once sent, an attempt may have reached the receiver whatever it answered.
- A read's cost. A round makes one read for all wakes by construction, so S-DOOR-14's bound on reads is not checked.
- The index's own rows, feeds and restarts (`index-chain`), a handoff by a roll, more than two nodes, and more than one wake a person.

## How the code is tied

It isn't. No walk or trace check holds the wake code to this model. A tie would walk the queue, the start and the end against the production wake actor, as `stream-tie` does for pages. No independent plant round has run on it: the agent that wrote the model chose its rules and edits.

## Running it

On the warm pool or a workspace, never on the laptop:

```sh
cargo build --release --offline --locked --manifest-path models/wakes/Cargo.toml
wakes-model check --size=default
wakes-model check --size=stalled --stop=no_two_nodes_run_rounds_at_once
wakes-model cycles --size=restart
wakes-model races
```
