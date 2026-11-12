# The messages model, held to what its plants found

`../messages` with what the second independent plant round (`../../plant-round-2/RESULTS-3.md`, its findings MF-1 and MF-2) found that model doesn't read. It stands beside `../messages`, as C-11's default puts anything new: `../messages` is as it was, and its rows in `checks/models-on-host-beside/results.txt` are unchanged. It is checked to a stated size and proves nothing for any size.

What it models is `../messages`'s: S-WORK-05's messages between actors under the fence at the reply (protocol 4.3 and 4.9), M-1 to M-6, S-2m and L-4, every step, size, named choice and reduction (R1 to R19) as `../messages/README.md` and `../messages/RESULTS.md` say them. All of that holds here, and `checks.txt` is that model's list of runs. This README says what is new. The binary is `messages-held-model`, with `../messages`'s arguments and three more `--set` names.

## What is new

| Finding | SPEC | New here | What the round's plant does now |
|---|---|---|---|
| MF-1. "Unknown only after the bound plus twice the skew" is not read: M-3 takes an unknown as true whatever happened, and nothing orders a receiver's decision against the sender's unknown, which live in two logs | S-WORK-05: "the receiver drops, unanswered, a copy whose commit time is more than the bound ago on its clock, the sender journaling unknown only after the bound plus twice the stated clock skew, the one place a message's at-most-once rests on the skew" | `MU-1 NoDecisionAfterUnknown`: no receiver decides a message after its sender journaled it unknown. It reads two ghosts of the truth, per message id: `unknown_journaled`, set where the sender's `Outcome(m, unknown)` is confirmed (`confirmed`), and `decided_after_unknown`, set where any receiver decides m: in `stage`, for an Apply or a Reject on any road to it, and where MSG_REFUSAL's second value refuses with no record. Both are in the state's identity at every WITNESS setting, so no merge of states can hide the second; where MSG_BOUND is none no unknown is journaled, and they add no state. Witness `W-MU`: a message its sender journaled unknown | `unknown-without-twice-the-skew` fails MU-1, with the witness ghost in the identity and without it |
| MF-2. Three of the search's merges assume the guards they sit beside, so plants of those guards change nothing: R13 empties a stale holder's part, R18 makes a cut-off holder a Follower, R11 drops a part whose position is filled | 4.9's G-RECHECK and G-POS; S-CLUSTER-05: "a move or timer fire is answered only under the current holder's epoch" | Each merge that is sound only because of a rule asks the step that keeps the rule, on a copy of the state, whether the step would let through what the merge throws away (`src/search.rs`, section 3b). R13, R18, R15 (a cut-off node's stage refused) and R11's drop of a cut-off area's part ask Recheck (`recheck_would_let_through`: the node's part made a Snap its area holds, and Recheck taken on that copy); R11's drop of a part whose position is filled asks StoreReceive (`parts_the_store_would_take`). So a merge rests on what the step does, not on what it is meant to do, and a plant of the rule, where it is defined or where the step calls it, takes the merge out with it. Each rule is one function now (`recheck_finds_its_own_epoch`, `part_lands_at_its_position`), and `--set G_RECHECK=out` or `--set G_POS=out` takes it out by name. With both rules in, each step refuses exactly what its merge throws away, so each merge fires where it fired before | `recheck-without-the-epoch` and `area-position-unchecked` act, and are caught, as is each rule taken out at its definition, at its call and by name |

With G-POS out a part lands again each time it is taken, and nothing bounds an area: the round's run of that plant with R11's rule out reached its memory cap. `--set MAX_AREA=N` is a search bound, none at every named size: no area takes a part past N records. With G-POS in an area holds each position once, and the controls at `MAX_AREA=8` have the state counts of the runs without it, so the bound cuts nothing there; every run with G-POS out takes it.

The round's MF-3 is two plants it could not say. One can be said now: a new owner serving before its Snap is stored made the original panic because R18 forgot an area its holder still viewed, and here R18 keeps an area while a node views it, so `serves-before-its-snap-is-stored` runs and fails M-1 to M-4 and S-2m. The other, a confirm before the store, still can't, since a view here is a prefix of what is stored (R3): it panics, as in the round, and stays explained, the defect caught by the log model and, at Deliver, by `delivers-from-the-part-on-its-way`. Each plant the round explained stays explained, and `RESULTS.md` says so.

With G-POS out no full search ends, even at `reply-c3` with an area bounded at eight records (hundreds of millions of states): each G-POS plant is caught by a failure found before the search stopped, and the shortest is 7 steps. A check row can pin G-RECHECK's removal, whose search at `reply-o0` ends (1,759,994 states), and not G-POS's.

## Races

`races/` is `../messages/races` with its package renamed: the same 12 race models. MF-2's rules are not new rules, since G-RECHECK and G-POS are in `../messages` already; what is new is that taking either out now acts, and `RESULTS.md` has those runs (`rule-g-recheck-out`, `rule-g-pos-out`, each at two sizes).

## Runs

`RESULTS.md` has what each run found. No check runs this model yet: its rows for `checks/models-on-host-beside/results.txt` wait for Sesh's words, on branch `work/models-held-c-mc-pins`. On a workspace, never on the laptop, from this folder:

```sh
cargo run --release --offline --locked -- check --mode=dfs --sym                       # reply-slice, check 75's row
cargo run --release --offline --locked -- check --size=reply-o0 --set WORK=SendO --check=quiescence --mode=dfs --sym
cargo run --release --offline --locked -- check --size=reply-w0m1 --set WITNESS=exact --mode=dfs --sym   # MU-1 with a finite window
(cd races && cargo run --release --offline --locked -- check)
python3 -I plants.py                                                                    # the round's plants, aimed at this model
```
