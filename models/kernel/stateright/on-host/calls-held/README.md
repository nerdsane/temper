# The calls model, held to what its plants found

`../calls` with what the second independent plant round (`../../plant-round-2/RESULTS-2.md`, section on-host/calls, its findings K-1 to K-4) found that model doesn't read. It stands beside `../calls`, as C-11's default puts anything new: `../calls` is as it was, and its rows in `checks/models-on-host-beside/results.txt` and `checks/models-on-host-every-rule/results.txt` are unchanged. It is checked to a stated size and proves nothing for any size.

What it models is `../calls`'s: outside calls through the egress door (protocol 4.6) and calling modules' runs as durable functions (decisions 28 to 30, S-MODULE-11), with the fence at the reply as the main case and the fence at the store as a comparison. That README says what is in it, its 17 reductions and why each is safe, its steps, properties and named choices; all of it holds here. This one says what is new. `RESULTS.md` has what each run found. `../calls`'s `RESULTS.in.md` and `results` binary are not copied: this RESULTS.md is written by hand.

## What is new

Two properties read more of what they say, one property S-DOOR-12 opens with, and one fault.

| Finding | SPEC | New here | What the round's plant does now |
|---|---|---|---|
| K-1. E-5 does not read a page with more | S-MODULE-11: "the kernel hands back each journaled reply by place"; E-5, "a call is answered only from the destination" | `E-5 CallOutcomeTrue` takes `End(_, _, AnswerMore)` as it takes `Answer`: answered only with that answer on the wire (`answers_ever_on_wire`, which `Perform` already filled for both) | `end-more-pages-with-no-answer` fails E-5 |
| K-2. D29-5 replays the function through the step's own mapping, so the step and the property change together | S-MODULE-11: "the door's function returns the reply, failed, refused or unknown, and a status query's done with no body reaches the module as unknown"; decision 29's fifth rule | `D29-5 DeterministicGivenItsJournal` replays the paging module through its own copy of what the kernel hands back (`reply_the_function_is_handed`), as S-1a keeps its own copy of `valid` and D29-4 its own copy of the spec's table | `hand-back-unknown-as-more-pages` fails D29-5 |
| K-3. Nothing reads S-DOOR-12's first words, and an unload loses a started attempt with no fault | S-DOOR-12: "Every outside effect a committed move asks for reaches the door at least once" | `X-4 ReachesTheDoorAtLeastOnce`, at an at-most-once destination, where an unknown end is final: when a call ends unknown there, its key was sent (the ghost `keys_sent_to_at_most_once`, which `SendCall`'s own event fills, so it adds no state), or a takeover came between its start and its send, which is `../calls`'s finding F4 and is excused in F4's proposed words | `unload-mid-call` fails X-4, at `reply-d1` with its steal and crash and with neither |
| K-4. Nothing makes QueryTimeout necessary | S-DOOR-12: "a query that fails, leaves the outcome unknown and the resend goes ahead with the same key"; L-5 | fault `StatusQueryHangs`: the destinations' status query stops answering for good, at most MAX_HANGS times (0 unless a size names it); size `reply-d-hang`, the round's `reply-d` with a drop and a steal and no crash or lapse, with MAX_HANGS 1 | `query-timeout-taken-out` fails L-5 at `reply-d-hang` |

### X-4 and F4

`../calls`'s F4: a new holder that finds a start with no end journals it unknown and never sends it (R-7), so at an at-most-once destination one takeover between a start and its send ends the effect unknown with nothing sent. That is SPEC's open wording, not a step this model can leave out: S-DOOR-12 says "at least once", and the author's F4 proposes "unless every attempt it may make was journaled by a holder lost before its send, when it ends unknown". X-4 says exactly that. The start's epoch is in the record that journaled it, and the unknown end's in its own, so "a takeover came between" is read from the log, the truth of who wrote what, not from any node's memory: the end's epoch is later than the start's. So X-4 holds at every size, with F4's run reached (`Z-MID`), and fails on the route F4 does not excuse, where the holder that journaled the start ends it unknown without ever sending it. The round's plant `unload-mid-call` is that route: an unload that loses the go-ahead, with no takeover. Pinning X-4 failing at takeover sizes, as `../calls` pinned X-1, would have caught nothing there. If Sesh words S-DOOR-12 otherwise, X-4's excuse moves with it.

X-4 reads only at-most-once destinations, where one attempt is all there is and the send is in a ghost the model already keeps. At a destination that resends, "reaches the door" would need every send in the state, which `../calls`'s F4 found splits states; it is not here.

### The hanging status query

A status query that is asked and never answers is what QueryTimeout is for ("the clock decides only when"). In `../calls` every query is answered in the end (a lost one is asked again, and an answer can come while it is on the wire), so QueryTimeout could go and nothing failed. `StatusQueryHangs` is a counted fault, enabled once a query is on the wire; after it, `AnswerStatus` answers nothing. It is a fault for A-1 in the fair search. With MAX_HANGS 0 it changes no state, so every size `../calls` ran has its count here.

## Rules and their races

`races/` has `../calls`'s 19 race models and two more:

| Race | Rule | Fails with the rule removed |
|---|---|---|
| `an_unload_waits_for_every_call_to_end` | OPEN-2 for calls (4.2): Unload then Load waits until every call in the view has ended, so the go-ahead in memory is not lost | `an_unknown_end_with_no_takeover_follows_a_send` |
| `a_hung_status_query_times_out` | QueryTimeout (4.6) | `at_rest_the_call_has_gone_on` |

K-1 and K-2 make two properties read more; the rules they read have races already (`a_function_reads_only_its_journal` for D29-5).

## Sizes and runs

`../calls`'s sizes, unchanged, and `reply-d-hang` (`d-hang` at the fence at the store). `--set MAX_HANGS=N` sets the new bound at any size. On a workspace, never on the laptop:

```sh
cargo run --release --offline --locked -- check --size=reply-d1 --check=all --mode=dfs --sym       # as check 75 runs ../calls
cargo run --release --offline --locked -- check --size=reply-module-d1 --check=all --mode=dfs --sym  # K-1, K-2
cargo run --release --offline --locked -- check --size=reply-d-hang --check=all --mode=dfs --sym     # K-4
cargo run --release --offline --locked -- check --size=reply-d1 --check=all --mode=shortest --stop=X-4
(cd races && cargo run --release --offline --locked -- check)                                       # 21 races
python3 -I plants.py                                                                                # the round's plants
```

No check runs this model yet: its rows for `checks/models-on-host-beside/results.txt` wait for Sesh's words, on branch `work/models-held-c-ct-pins` (`run/LANDING.md`, rule 7).
