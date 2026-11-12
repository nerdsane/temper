# Red

History pages (S-READ-05), on the real machine under its real door, through the simulator. Each scenario ran at the commit below, where `temper_kernel::history::history_page` refuses every request and `history_outcome` reads only that. Each failed on its own assertion against that unfinished production path. These are the seed 0 lines, pasted as `temper-v2 dst` printed them.

scenario=a_page_stops_where_its_decision_was_made seed=0 commit=908aece6db17ee025f493627dc08229e08bb7093 assertion=transition 148: ann reads the history of the Order order-1 after None, and was told Refused { reflects: Reflects { actor: "order-1", position: None } }
scenario=history_is_the_log_and_not_memory seed=0 commit=908aece6db17ee025f493627dc08229e08bb7093 assertion=transition 936: ann reads the history of the Order order-1 after None, and was told Refused { reflects: Reflects { actor: "order-1", position: None } }
scenario=a_page_shows_what_the_door_lets_through seed=0 commit=908aece6db17ee025f493627dc08229e08bb7093 assertion=transition 132: ann reads the history of the Order order-1 after None, and was told Refused { reflects: Reflects { actor: "order-1", position: None } }
scenario=a_page_the_store_cannot_serve_is_retryable seed=0 commit=908aece6db17ee025f493627dc08229e08bb7093 assertion=an I/O error: transition 106: ann reads the history of the Order big after None, and was told Refused { reflects: Reflects { actor: "big", position: None } }
scenario=a_page_at_the_windows_edge_says_so seed=0 commit=908aece6db17ee025f493627dc08229e08bb7093 assertion=transition 210: clerk's page of the Order drawn-order after None was refused, and a statement lets clerk read it

A scenario stops at the first thing it holds that fails, so each ran only as far as the line above. What its script asks after that has not run, and the builder is the first to meet it. If a scenario is wrong, say so.

These ran on a build workspace, through `ws-run`, so the simulator's record of them is in that workspace's clone, and not in any other checkout's results.

What the builder fills in, all of it already in the production crates with its body not doing the work: `history_page` and `history_outcome` in `crates/temper-kernel/src/history.rs`. `MoveMachine::handle` already sends a request that starts with `h` to `history_page`, and `Event::history_outcome` in `temper-sim` already reads an answer through `history_outcome`. A page's byte form is the builder's. The kernel's own cap on `HistoryRequest::most` is the builder's too, as a limit in `temper_ir::limits`, and it must be at least 5, since these scenarios ask for up to 100 moves and expect a page to hold 5 of them.

What these scenarios read SPEC to mean, where its words leave a choice. Each is what the types above say, and each can be challenged:

- A page goes oldest move first. The entry's planted defect is a continuation cursor that runs past the position its decision was made at and shows the moves after it, which only a cursor going forward can do.
- One decision per page, on the record at the log's last position in that handler. So one who may read now reads every move in the window, those before they could included, and one who lost access is refused the next page whatever cursor they hold, naming no position, as a refused read does.
- A move on a page holds the record as that move left it (`WrittenRecord::fields`), as far as that page's decision lets this caller read. This is what these scenarios take L2-107's "no record attributes" to ask. A record's history is the moves whose commit wrote that record.
- `HistoryPage::end_of_window` is there when moves of this record lie past the edge between where the page began and its first move: on a first page with older moves gone, on a page asked with a cursor from before the edge, and on a page with no moves when all of them are gone. It is not on a page of a log wholly inside the window, or on a page after the edge's. When all of a record's moves are gone it is still a page, not absent.
- `HistoryReach::oldest` is the record's oldest move inside the window, and `since` is any time after the last move past the edge and no later than that oldest move.
- `HistoryPage::next` is there only if moves up to the decided position wait, and never past that position.

These scenarios' own files changed for one reason: the IR's text and maps became what S-IR-03's proof can read, so `.to_owned()` became `.into()` and the like, with nothing asserted changed. A changed file needs a new red, so each ran again at the commit below with the kernel put back to unfinished: no move commits, no read finds anything, and no platform log answers.

scenario=a_page_shows_what_the_door_lets_through seed=0 commit=401efc9e46664ede165883dd05f60e279a2e23fb assertion=transition 76: a move a script needs on order-1 was told Some(Refused { reason: NoKey, reflects: Reflects { actor: "order-1", position: None } })

Sesh, decision 99, and the lead's word for this edit, decision 106. Ann's read statement reads who owns an order, so of a record no log holds it fails closed and she is refused like a stranger; a clerk's reads nothing of the order, so a clerk hears absent. `API-COMPAT` notes the site reads 403 as not found, so this breaks nothing there. At the commit below Ann still hears absent.

scenario=a_page_shows_what_the_door_lets_through seed=0 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 188: ann may read nothing of the Order no-such-order (a statement that reads who owns an order holds nothing of what no log holds), and after None was told Absent { reflects: Reflects { actor: "order-1", position: Some(3) } }
scenario=a_page_shows_what_the_door_lets_through seed=1 commit=52a72530d8cfa0d489d9ecfe9489993ae6d11052 assertion=transition 188: ann may read nothing of the Order no-such-order (a statement that reads who owns an order holds nothing of what no log holds), and after None was told Absent { reflects: Reflects { actor: "order-1", position: Some(3) } }

## Red with faults drawn in drive and in every tick of a pass (decision 187, stream C, 11 November)

Since a5a8b009a, a scenario's own `Sim::drive` draws the seed's faults between its steps, and every tick of a pass draws
with its Advance and its Timer, both only while the run's faults are on. Before that, a drive drew none, and a pass drew
one only after a work step. At the checks' seeds these scenarios fail at a5a8b009a, and they did not fail on main just
before it (ba3c1e147). They stay in the checks, red where they fail; no scenario, assertion or bound here changed for it.
Each line says what it said and why, as far as that is known:

- `a_page_at_the_windows_edge_says_so` seeds 0: "4 rounds of the nodes up settled nothing asked of drawn-orde". Cause: under faults in waits (F: reproduce and triage).
- `a_page_shows_what_the_door_lets_through` seeds 0: "4 rounds of the nodes up settled nothing asked of order-1". Cause: under faults in waits (F: reproduce and triage).
- `a_page_stops_where_its_decision_was_made` seeds 0: "4 rounds of the nodes up settled nothing asked of order-1". Cause: under faults in waits (F: reproduce and triage).
- `a_page_the_store_cannot_serve_is_retryable` seeds 0: "an I/O error: transition 165: 4 rounds of the nodes up settl". Cause: under faults in waits (F: reproduce and triage).
- `history_is_the_log_and_not_memory` seeds 0,1,2: "4 rounds of the nodes up settled nothing asked of order-1". Cause: under faults in waits (F: reproduce and triage).
