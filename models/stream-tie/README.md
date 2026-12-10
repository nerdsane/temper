# What ties the stream model to the code's history pages

`src/main.rs` compiles the stream model's own `model.rs` and `props.rs` with `temper-kernel`, `temper-policy` and `temper-step` (for the type of a table, which the walk's `FindsTables` names), takes seeded walks of the model's history steps at three sizes (below), and asks each step of the code: a record's actor and its app's control actor, each on the one machine a host makes (`ServedMachine`, started as `temper_host` starts one and handed the production Cedar authorizers), over rows in memory at the seam (`Txn`), and what the node adopts of that app's grants, by the kernel's rule (`AdoptedGrants::heard`), which the walk keeps as `temper-serve` keeps its own (`temper_host::grants`) and hands each machine before each run as a host does. At each step the two must agree on how many moves were written and how many landed, whether the control actor's log still gives the reader its grant and whether the node still holds it, and on each page: refused or not, the position it reflects and the move it holds. So a change to the model's guards that the code doesn't make fails `checks/79-models-of-the-rest`, and so does a change to the code. If the model's types or the machine's change, it stops compiling, and that fails too.

The steps go to the code like this:

| Model | Code |
|---|---|
| `Commit(0)` | A person's `Open`, then `Rename`, asked of the record's machine as `temper_host` asks a handler (`handle_on_node`, then `handle`), on what the actor's holder has, writes on their way included (section 0: a handler sees its holder's earlier writes before they are durable). Its write goes on its way |
| `Confirm(0)` | The oldest write on its way lands |
| `TakeGrant` | The owner's `ControlRequest::Take` of the reader's grant, on the code's control actor. A take of a grant already taken must be refused and write nothing |
| `Adopt` | The node's ask of the control actor (`AdoptedGrants::ask`, which `temper_host::grants::FollowedGrants::ask` sends too), and the kernel's rule for its answer (`AdoptedGrants::heard`, which temper-host's `GrantsHere::heard` runs too), so what the node holds is what the log says. The record's machine is handed it before each handler, as a host hands it, and decides under it |
| `Answer` | Nothing: the barrier that answers a revocation isn't on `main` (`docs/NOT-WIRED.md`, "What a node hears of a grant's change") |
| `NextPage` | A `HistoryRequest` of the reader's, one move at most, after the last move a page gave it, read through `history_outcome`, on what has landed |

A page is read on what has landed because a page that leaves at that step can hold nothing else: a reply leaves only once everything its handler read is durable (section 0), so a page read on the holder with a write on its way waits for that write, which the model has as `Confirm` and then `NextPage`. The model counts its positions from 1 and the machine from 0. Whether the model's egress refuses a page is asked of the model's own `NextPage`, on the same state with a page's room and a landed move to read, so nothing but its egress can stop it there. Every page the machine gives must also hold no move, and leave no cursor, past the position it reflects.

It holds `a_page_stops_at_its_decision` and `each_page_is_decided_again`, the two rules of S-READ-05, and with them what the model says an answered revocation stops of a page. After the walks agree, each of those is taken out of the model in turn, and the walks must find the two apart; `checks/models-of-the-rest/walks.txt` names them, `79` hands them to `stream-tie walk`, and given none it reads that row itself. It's not a scenario, draws no faults of the simulator's and proves nothing about a node: `a_page_stops_where_its_decision_was_made` is what holds the production machine under faults.

## Reached

Three sizes, 300 walks of 40 steps at each: the model's `pages` size, the same with `COMMITS=4` and `PAGES=4`, and its `reconnect` size, which takes no grant, with `COMMITS=4` and `PAGES=6`, since in most walks of the others the grant goes early and every page after is refused. `Reached` fails the walk if they come to less than about half of what they came to on the commit they were written on:

```
stream-tie: 300 walks at each of 3 sizes, 36000 steps, 3000 moves written and 3000 landed, 1482 pages that held a move (991 after a cursor), 2727 pages refused (681 with a cursor, 2682 after the answer), 2736 empty pages, 192 of a record not there, 647 read with a write on its way, 600 grants taken and 3167 takes refused, the model and the machine at one on each
stream-tie: without a_page_stops_at_its_decision: pages seed 4: the model's page holds the move at Some((0, 0)), and the machine said Absent { .. }
stream-tie: without each_page_is_decided_again: pages seed 2: the model's page holds the move at Some((0, 2)), and the machine said Refused { .. }
```

The walks are the same on every run, so these numbers move only when the model or the code does.

## Shown to fail

From the model, each rule `walks.txt` names, taken out, parts the walks: the two lines above. `an_item_is_decided_at_delivery` does too, through the page's egress, and `a_change_waits_for_what_delivers` doesn't, which is why neither is named (below).

From the code, on scratch commits off `28f1cb083`, never pushed, on `workspace-temper-v2-4`, 9 November 2026, but for the last two rows. Those four rows were not run again since: `MoveMachine::run_history`, which rows 1, 3 and 4 change, changed after `28f1cb083` (`4ead8576e`). The fifth row's rule moved out of the kernel's `FollowedGrants::heard`, where it was taken out at `28f1cb083`, into `AdoptedGrants::heard` (grants-out, decision 157 (13)), so it was taken out again there, and the sixth row's ask is new there too: each as a patch applied to `ece18b29d`'s tree on `workspace-temper-v2-4`, 12 November 2026, never committed, with the walk built outside the tree. Each was taken out alone, but for the third row, and the walk run with the two rules named:

| Taken out | Where | What the walk printed | Exit |
|---|---|---|---|
| A page with a cursor is asked of the egress adapter: minted with no egress when `asked.after` is set | `MoveMachine::run_history`, `crates/temper-kernel/src/commit.rs` | `pages seed 4: the model gives no page, its egress refuses it, with the cursor at 1, and the machine said Page(HistoryPage { moves: [HistoryMove { position: 1, ..` | 1 |
| The page's cut at its decision: `if commit.position > self.position { return None; }` | `AuthorizedRead::as_left_by`, `crates/temper-kernel/src/read.rs` | the walk's own line, `the model and the machine at one on each`, and both rules parted from the model | 0 |
| The same cut, with the decision made one position before the page's last row | `as_left_by`, and `run_history` minting with `position - 1` | `pages seed 1: a page reflecting Some(0) holds the move at 1` | 1 |
| The decision one position early, with the cut in place | `run_history` | `pages seed 1: the model's page holds the move at 1, decided at Some(1), and the machine's holds [], decided at Some(0)` | 1 |
| The node adopts a later answer of the control actor's: it keeps what it first heard (`if held.is_some() { return false; }` for the position test) | `AdoptedGrants::heard`, `crates/temper-kernel/src/grants.rs`, at `ece18b29d` (at `28f1cb083` the same change in `FollowedGrants::heard` printed the same line) | `pages seed 1: the model's node has adopted the taking, and the real node still holds the grant` | 1 |
| The node asks the control actor for its pointer, not its grants (`ControlRequest::Pointer` for `ControlRequest::Grants`) | `AdoptedGrants::ask`, `crates/temper-kernel/src/grants.rs`, at `ece18b29d` | `pages seed 1: the model's node has not adopted the taking, and the real node doesn't hold the grant` | 1 |

The second row is no hole in the walk: `run_history` reads a page's decision and its rows from one transaction, so no commit the page lists is past the position its decision was made at, and the cut in `as_left_by` never fires on any transaction. What holds `a_page_stops_at_its_decision` in the code is that one read, and the third row shows the walk catches a page that runs past a decision made on less than it read. The cut stays: it is what keeps a page at its decision if the two reads ever part.

## What it doesn't reach

The rest of the stream model has no code on `main` (`docs/NOT-WIRED.md`, "Streams and waits"): the app's stream and its feeds (`Feed`, `Deliver`, `BreakTheStream` and the two reconnects), a wait (`AnswerTheWait`) and a streamed call's previews (`StartCall`, `Relay`, `LoseTheHolder`, `EndCall`). So `an_item_is_decided_at_delivery`, `a_change_waits_for_what_delivers`, `items_go_in_each_actors_log_order`, `only_what_is_confirmed_is_fed`, the two reconnect rules, `a_wait_is_decided_at_the_position_it_returns` and the three preview rules aren't walked. When the stream lands this should go on to it, with the index actor's holder in place of the record's.

`a_change_waits_for_what_delivers` waits on the barrier too: on `main` a change is answered at its commit, before a node has adopted it, so the model's `Answer` has nothing to ask. `an_item_is_decided_at_delivery` shares its egress with the page, so taking it out does part the walks, but what it stands for is the stream's own delivery, and no stream is on `main`, so `walks.txt` doesn't name it.
