# The permitted-follow-ons-held model

> The first `permitted-follow-ons`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `permitted-follow-ons` or `../permitted-follow-ons`, it means that copy as it stood at main `12d937200`.

`../permitted-follow-ons` with what the second plant round found it doesn't read (`../plant-round-2/RESULTS.md`, P-1 to P-4), made into parts of a new model beside it, as C-11's default puts anything new: `../permitted-follow-ons`'s logic is unchanged. What S-AUTH-06's proof has to keep, over a family of small bundles of one shape: every one admission admits runs its follow-on for each identity that can arm it, passes the authorizer at fire only with what its armer holds then, and never leaves a record stuck. It is small, checked to a stated size, and proves nothing for any size. S-AUTH-06's route is admission's proof of each proposed bundle, and no check covers that row, so **this doesn't meet it**. It says what such a proof must say.

## What it is

The same 18 bundles as `../permitted-follow-ons`: an action, who may arm it, a follow-on that needs a role, and a refused path or none, of which `admits` lets some through, and the search runs each one admitted. L2-045 is `arm: Both, pass: Owners`. What it adds:

- **The authorizer at fire, read by what the fire met (P-1).** The fire sets the ghost `passed_without_the_role` from the grants it meets, apart from the authorizer: the follow-on's statement and what its armer holds at that moment. `a_follow_on_passes_only_with_the_role_it_needs_at_fire` reads it. In `../permitted-follow-ons`, `no_follow_on_goes_through_with_no_permit` reads a ghost that only the branch for the removed rule sets, so an authorizer that ignored a revocation, or applied at fire what it decided at arming, passed.
- **A stuck record, read by its shape (P-2).** `an_armed_record_is_moved_by_its_fire` says no record is labelled stuck and an armed record's fire, through the model's own `next_state`, gives it another status. A refused fire that leaves the record armed, or a refusal whose path is lost, is a record "unable to move again although its state has an outgoing action", and no label says so.
- **An owner's grant taken back (P-3).** `RevokeOwner`: another holder of the role takes this one's, as a version's statements may let a holder do (S-POLICY-09; the owners and their last-owner rule left the kernel with decision 191 (l)). Decision 157 reads that a path is needed "since a grant can be taken back between arming and firing", and an owner's can be too. The authorizer at fire reads it, and that is the rule `a_fire_reads_what_an_owner_holds_now`.
- **A grant given back (P-4).** `GiveBack`: a grant taken back is given again. `REVOCATIONS` now counts grant changes, a taking back or a giving back, so a bound above 1 is a different space, and `comes-back` (3 changes) reaches a fire that meets a grant given back while its timer waited.

`props.rs` reads the running record, never `admits`, and never the authorizer.

## From the third plant round

The third independent round (`RESULTS-round-3.md`) caught three of its six plants. The three it missed were one hole: every property judged a fire that passed or one that didn't move, and none a fire the authorizer refused, so an authorizer that refused wrongly took the declared path and passed. `a_fire_its_armer_may_make_passes` reads it, through the model's own `next_state`: an armed record whose armer, at that moment, holds a grant the follow-on's statement lets, is moved by its fire to `Passed` (S-AUTH-06: permitted "for the identity it will act as"; S-AUTH-07: a fire meets the decision it would meet without a restart). No rule or step changed, and every count is as before. An authorizer plant stays uncaught only where it can't act: with no grant change (`default`), reading the member's grant for every armer changes nothing, and a denial kept past a grant given back needs a grant given back (`comes-back`, `REVOCATIONS=4`). `a-statement-for-everyone-needs-no-path` can't act at `default` either, where nothing refuses a fire.

The code at f793732b2 asks the authorizer at fire for the stored armer: the arming move's principal is kept in the timer's payload and the fire decides under the grants it has adopted then (`crates/temper-kernel/src/commit.rs`, `fire_of`; `served.rs`, `on_timer`), with no cached decision.


## Plant round 4

A fourth independent round wrote seven plants from this model's property list and SPEC rows alone (`RESULTS-round-4.md`). None can be written here: each needs what this model leaves out, a restart or failover between arming and fire, a platform identity, a move on an armed record besides its fire, two follow-ons on one status, a deploy between arming and fire, a grant change apart from its commit, or an admission that searches states. `RESULTS-round-4.md` names, for each, where SPEC's sentence is held instead, or that no model holds it.

## Promises and what fails without each rule

`permitted-follow-ons-held-model rules` lists them, and `races` takes each out and prints the shortest run. All 5 are as required.

| Rule | SPEC | What fails without it |
|---|---|---|
| `the_obligation_covers_every_armer` | S-AUTH-06 | `what_is_admitted_runs_its_follow_on_for_each_armer` |
| `undecided_is_refused` | S-AUTH-06 | `a_refused_follow_on_leaves_no_record_stuck` |
| `a_timer_fire_requires_authorization` | S-AUTH-06, S-AUTH-04 | `no_follow_on_goes_through_with_no_permit` |
| `a_refusal_at_fire_is_journaled` | S-AUTH-06, S-WORK-09 | `a_refused_path_is_journaled` |
| `a_fire_reads_what_an_owner_holds_now` (new) | S-AUTH-06, S-AUTH-04 | `a_follow_on_passes_only_with_the_role_it_needs_at_fire` |

`undecided_is_refused` is the reading `../permitted-follow-ons` has, which Sesh gave in decision 157: an admitted bundle declares a path for each follow-on that can be refused when it fires. Here an owner's grant can go first as well as a member's, so an owner-only bundle needs a path too.

The first four rules are `../permitted-follow-ons`' author's. The fifth, the two properties and the two steps are this model's, from the round's proposals: the round ran each as a scratch edit and showed it caught its plants and held with none.

## What it leaves out

What `../permitted-follow-ons` leaves out: the policy doesn't change between arming and fire, so a redeploy in between is S-POLICY-04's barrier, not this model's; one owner and one member stand for everyone; a follow-on acts as who armed it (S-AUTH-07), with no app or platform follow-on.

## How the code is tied

No admission step checks this yet. `checks/49-no-raising` is the nearest, for S-POLICY-03. Nothing is tied.

## Runs

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=revocation
cargo run --release --offline --locked -- check --size=comes-back
cargo run --release --offline --locked -- races
python3 -I plants.py        # the round's plants, on a workspace; see its docstring
```
