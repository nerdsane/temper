# The stream model

A read that outlasts one decision: the app's one event stream, a wait, a page of history and a streamed call's previews. That is S-READ-06, S-READ-05, S-WORK-04 and S-DOOR-13. It is checked to a stated size and proves nothing for any size.

`barrier-on-host` holds that a read decided after an answer uses the new rules, one read at a time. `index-chain` holds what its rows and feeds are. Neither has anything delivered over time.

## What it is

Actors commit, and each commit that is confirmed is fed to the index actor's holder, which sends the one client its next item if the egress adapter allows it now. A control actor can take the client's grant, and the node then adopts that and the change is answered. The stream can break, and the client comes back with a position or with none. Beside it, one wait and one history walk are each decided when they go, and one streamed call relays previews until its holder can't reply. Each step sets a ghost at what it hands over, and `props.rs` reads those.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `an_item_is_decided_at_delivery` | S-READ-06 | `no_item_leaves_after_an_answered_revocation` |
| `a_change_waits_for_what_delivers` | S-READ-06, S-POLICY-04 | the same |
| `items_go_in_each_actors_log_order` | S-READ-06 | `each_actors_items_come_in_its_log_order` |
| `only_what_is_confirmed_is_fed` | S-LOG-02 | `no_item_is_delivered_before_it_is_confirmed` |
| `a_reconnect_with_no_position_is_told` | S-READ-06 | `no_client_misses_an_item_untold` |
| `a_reconnect_with_a_position_resumes_from_it` | S-READ-06 | the same |
| `a_wait_is_decided_at_the_position_it_returns` | S-READ-06 | `a_wait_answers_only_what_may_be_read_at_its_position` |
| `a_page_stops_at_its_decision` | S-READ-05 | `no_page_runs_past_its_decision` |
| `each_page_is_decided_again` | S-READ-05 | `no_page_goes_out_after_an_answered_revocation` |
| `a_preview_is_decided_at_delivery` | S-DOOR-13 | `no_preview_leaves_after_an_answered_revocation` |
| `a_node_stops_relaying_once_it_cannot_reply` | S-DOOR-13 | `no_preview_leaves_from_a_node_that_cannot_reply` |
| `nothing_is_journaled_per_chunk` | S-DOOR-13 | `a_preview_commits_nothing` |

Three of these lean on a ghost set in the step's own branch, `told_nothing_of_a_gap` among them, so what the property says there is that no other step gets there. The rules are the author's own. No plant agent has tried this model.

## What it leaves out

More than one client, more than one node delivering, a credential's expiry, a read statement that withholds fields, and the cost: S-WORK-04's "a wait on something that does not change costs no commits, no record reads and no wake-ups" is a budget a model can't count. A move's fence, which the log model holds, so "confirmed" is a step.

## How the code is tied

`models/stream-tie` walks this model's history steps against the code on `main`, in `checks/79-models-of-the-rest`: a record's actor and its app's control actor, each on `ServedMachine` over rows in memory, and what the node adopts of the app's grants by the kernel's `AdoptedGrants::ask` and `AdoptedGrants::heard`, handed to each machine before each run as a host hands it. At each step the two must agree on what was written and what landed, on whether the reader's grant is still in the control actor's log and on the node, and on each page: refused or not, the position it reflects and the move it holds. It holds `a_page_stops_at_its_decision` and `each_page_is_decided_again`, and the walk takes each out of the model in turn and finds the two apart. Its README says which guards of the code were taken out to show it fails, and what it doesn't reach.

`crates/temper-kernel/src/history.rs` holds the pages, and `a_page_stops_where_its_decision_was_made` holds them on the production machine under the simulator's faults. No stream, feed or wait is on `main` (`docs/NOT-WIRED.md`, "Streams and waits"), and no streamed call, so the other ten rules are walked against nothing.

## Runs

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=reconnect
cargo run --release --offline --locked -- check --size=pages
cargo run --release --offline --locked -- check --size=preview
cargo run --release --offline --locked -- races
```
