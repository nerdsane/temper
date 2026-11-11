# The grants model, held to what its plants found

`../grants` with what the second independent plant round (`../plant-round-2/RESULTS.md`, its findings G-1 to G-6) found that model doesn't read. It stands beside `../grants`, as C-11's default puts anything new: `../grants` is as it was, and its rows in `checks/models-of-the-rest/results.txt` and its tie are unchanged. It is checked to a stated size and proves nothing for any size.

What it models is `../grants`'s: an app's grants and owners as entries of its control actor's log, nine callers, two nodes, a lost tail and a lapsed lease (S-POLICY-03, 04, 05, 09, 10 and 11). That README says what each caller is, how the door and the nodes are searched apart, and what it leaves out; all of it holds here. This one says what is new.

## What is new

One rule, one ghost of the approver's calls read by a property, and properties for what the round found unguarded.

| Finding | SPEC | New here | What the round's plant does now |
|---|---|---|---|
| G-1. An approver's answer commits with no call to the approver | S-POLICY-10: a request "first goes to the app's approver", and "the answer is journaled" | rule `the_approver_answers_only_what_it_was_asked`: the kernel commits an approver's answer only to a decision in `approver_asked`, the decisions it has sent the approver; property `each_approver_answer_follows_its_call` | `../grants` fails it with no plant in, in 4 steps. Here it holds, and with the rule out it fails |
| G-2. The last live owner can be taken once any owner was erased | S-POLICY-09: a change "never removes the last owner" | `no_move_takes_the_last_live_owner`: a move that takes a live owner leaves another; `a_live_app_loses_its_last_live_owner_only_to_an_erasure`: the step to no live owner is an erasure, not any move after some erasure | `last-owner-counted-with-the-erased` fails |
| G-3. Nothing reads who moved the served version | S-POLICY-05; S-POLICY-10: the standing policy changes "only by an owner's move" | `each_deploy_was_an_owners` | `a-member-deploys` fails |
| G-4. Nothing reads who made a link grant | S-POLICY-11: "a move that policy allows makes such a grant"; S-POLICY-03 | `each_link_change_was_an_owners`, giving and taking it back | `a-member-makes-a-link` fails |
| G-5. Nothing reads who revoked a role | S-POLICY-03, S-POLICY-04 | `each_role_taken_was_an_owners` | `a-member-takes-a-role` fails |
| G-6. Nothing says a change is ever answered | S-POLICY-04, S-CLUSTER-01: a change "is answered only once every node ... has adopted it or lost its lease" | `a_change_every_node_has_adopted_can_be_answered`, read through `next_state` as a step would be taken: once every node that may still decide has adopted a change, its answer can go; witness `a_change_is_answered` | `the-barrier-never-answers` fails, at `lease` and at `adoption` |

Two plants the round explained are caught too, since each breaks words SPEC says:

- `fold-forgets-a-revocation`. The door and the properties share `fold`, so a mistake in the projection was on both sides. `read_back` says what the log says in other words, for each fact the last entry that speaks of it, and `the_projection_is_what_the_log_says` holds the two together at every point of the log (S-POLICY-04: the authority is "the projection of those committed entries"). `fold` is still what the door and the other properties read.
- `renew-caught-up-to-what-is-answered`. S-POLICY-04: a node whose lease has run out decides nothing "until it has adopted every change committed meanwhile". `a_renewed_node_has_adopted_every_change_committed_meanwhile` reads a ghost set at `Renew`, from how long the log was at the lapse (`NodeView::lapsed_at`). The round showed the outcome it guards, that nothing is decided under an answered change's predecessor, holds without it here, since a change a node hasn't adopted can't be answered while it holds a lease; this property is SPEC's own words, and stronger. Witness `a_lease_comes_back` keeps it from holding for want of a renewal.

Who counts as an owner's move in G-3 to G-5 is a current owner, or one acting for a current owner who holds that person's grants at the door: an agent acting for them (decision 134, S-POLICY-03's status) or a follow-on they armed, which acts as them (S-AUTH-07). That is SPEC's widest reading, so these properties fail only on a move no reading allows. Sesh settled the agent's part (decision 164 (d), "Everything an owner can"): an agent acting for a current owner may make every move that owner may, the owners and the role included. So `each_change_of_owners_was_a_current_owners` and `no_one_gave_what_they_may_not_give` count its move as the owner's too (`by_an_owner`), and the door, as `../grants`'s, lets it through (`Who::holds_the_grants_of`). The door still refuses a timer every owner's move. Approvals stay a person's own (S-POLICY-05), and these properties don't judge one.

## From the third plant round

The third independent round (`RESULTS-round-3.md`) caught nine of its eleven plants that change a step, and two of its readings failed with no plant. The two plants it missed are each read now:

| Finding | SPEC | Here |
|---|---|---|
| F1. The approver's call was bound to a position only, so after a lost tail one decision id named two asks, and with the call sent before its ask landed the approver's answer about one ask committed to the other | S-POLICY-10 ("the decision's id and content hash"), S-POLICY-05 | Ghost `approver_was_sent`, each call's position and the ask that stood there, and `each_approver_answer_answers_the_ask_it_was_sent` |
| F2. Nothing said a node that holds its lease catches up: one reading only its own copy never adopted, so no change was answered, and every property held | S-POLICY-04, S-CLUSTER-01 | `a_node_holding_its_lease_can_catch_up`, in G-6's shape, through `next_state`: such a node can read and hear its way to the log's end |

Each adds a property, and F1 a ghost, which adds no state, so every count is as before (`RESULTS.md`).

**F3 and F4 are held for Sesh.** With no plant, the kernel here calls the approver about an ask for ownership (F3; S-POLICY-10: such a request "goes only to an owner"), and an erased person answers an ask by a role they held (F4, 8 steps at `long`; S-POLICY-09, S-LOG-08: "a pseudonym no one can act as"). Each is fixed by narrowing a step, with a property that reads it: `an_ask_about_the_owners_goes_only_to_an_owner` widened to the approver's call with `no_ask_about_the_owners_goes_to_the_approver`, and a rule `an_erased_person_answers_nothing` with `an_erased_person_makes_no_move`. The independent review of that change (`run/reviews/work-models-round4-5096a6bba.md`) found each narrows what the model reads: they remove reachable states (`default` 31,637 to 23,795), and F3 leaves the older half of its rule, an approver's answer to an ownership ask, unreachable, so a plant dropping only that half would pass. Under rule 11 they wait on branch `work/models-round4-grants-held` (`run/held-for-sesh.md`), and this model still allows both.

In the code: approvals aren't on `main`; on `work/approvals-build` an answer is matched by a key made from the decision's id and the content its attempt journaled, and the approver is called only once that attempt's commit is confirmed (`crates/temper-kernel/src/approvals.rs` there), so F1 isn't there; F3 and F4 were read against it by plant round 3 and aren't either. F2's shape is on `main` across nodes, as `docs/NOT-WIRED.md`'s row "What a node hears of a grant's change" says (a node hears only of commits of what it holds, until the barrier carries a grant's change), so it is no new finding.

## Plant round 4

A fourth independent round wrote seven plants from this model's property list and SPEC rows alone (`RESULTS-round-4.md`). Four could be written here, and three are caught. The fourth, `an-owner-is-refused-while-the-approver-holds-the-ask` (S-POLICY-10: "an owner may always approve or revoke directly"), is not: no property says an owner can still answer while the approver holds an ask. The property that reads it, `an_owner_may_always_answer_a_pending_ask`, waits with F3 and F4 on `work/models-round4-grants-held`, since the review found its exclusion of a widening to the content already live is argued, not proved: that case is reachable at `default` in four steps, and in it this model's door lets no owner answer. Whether a widening whose content is already live still needs an owner's answer is for Sesh. The other three plants need what this model leaves out: the approver's envelope, which neither grants model holds, work a node decides that lands later, and a decision store.

## Promises and what fails without each rule

`grants-held-model rules` lists the 20 rules, `../grants`'s 19 and `the_approver_answers_only_what_it_was_asked`, and `races` takes each out and prints the shortest run. `../grants`'s README has the table of the 19; the new one is:

| Rule | SPEC | What fails without it |
|---|---|---|
| `the_approver_answers_only_what_it_was_asked` | S-POLICY-10 | `each_approver_answer_follows_its_call` |

## For the lead: G-1 and the code

G-1 is a hole in `../grants` (it proposes `ByApprover` for any decision at any time), and it may be in the code too. On `main` nothing commits an approver's answer yet (`../grants`'s README: "nothing answers a pending decision yet and `approvals` is its own unit"). On that unit's branch, `exp/approvals-try3` (never pushed), `commit_answer` in `crates/temper-kernel/src/approvals.rs` takes the open attempt, the call, as an argument, so an answer there seems bound to a call; that was read in passing, not walked or tested. Whichever code lands, it is held to this model's `the_approver_answers_only_what_it_was_asked` only once a tie walks it, and none does yet.

## How the code is tied

Not yet. `models/grants-tie` walks `../grants`'s own source, not this one's. The six rules it walks are unchanged here.

## Runs

`RESULTS.md` has what each run found. No check runs this model yet: its rows for `checks/models-of-the-rest/results.txt` wait for Sesh's words on branch `work/models-held-a-pins`. On a workspace, never on the laptop:

```sh
cargo run --release --offline --locked -- check                     # the door, every caller
cargo run --release --offline --locked -- check --size=two-versions # a version moving under an approval
cargo run --release --offline --locked -- check --size=adoption     # what two nodes do with a change
cargo run --release --offline --locked -- check --size=lease        # and with a lapse
cargo run --release --offline --locked -- check --size=lost-tail    # a commit that never lands
cargo run --release --offline --locked -- races
python3 -I plants.py                                                # the round's plants, aimed at this model
```
