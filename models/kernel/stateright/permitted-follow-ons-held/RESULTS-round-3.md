# Plant round 3 on permitted-follow-ons-held

An independent plant round, by an agent that wrote neither this model nor `../permitted-follow-ons`. The plants are in `plants-round-3.py` beside this file, each an exact edit to a scratch copy, run by `../plant-round-3/plants.py`: one search thread, each failing property searched again for its shortest run (`--stop`). They were written and committed (`5c4a7f8e8`) before this model's `plants.py` or `../plant-round-2/plants/permitted-follow-ons.py` was read; this model's `RESULTS.md`, which names the second round's plants and what they do, was read first. No file of the model changed.

**What ran:** every plant below at `5c4a7f8e8`, on workspace-temper-v2-4, through `run/ws-run` (a run slot, `ulimit -v 40000000`, 8 GB per search), 10 November 2026. Every search ran to its end. The sizes are the README's three (`default`, `revocation`, `comes-back`) and, where a plant names it, `revocation --set REVOCATIONS=4`, the bound this model's own control lifts. Log on the workspace: `~/plant-round-3-permitted-follow-ons-held.log`; each plant's output under `~/.local/state/plant-round-3/out/permitted-follow-ons-held/`.

## Sanity: no plant

| Size | States | Properties | Witnesses not reached |
|---|---:|---|---|
| `default` | 16 | 6 hold | `a_revoked_member_takes_the_declared_path`, `a_revoked_owner_takes_the_declared_path`, `a_follow_on_passes_with_a_grant_given_back` (no grant changes at this size) |
| `revocation` | 54 | 6 hold | `a_follow_on_passes_with_a_grant_given_back` (one change can't take back and give back) |
| `comes-back` | 177 | 6 hold | none |
| `revocation`, REVOCATIONS=4 | 251 | 6 hold | none |

The same counts as `RESULTS.md`. Every witness is reached at `comes-back`, so no property holds for want of a run.

## The plants

| Plant | What it does, and the SPEC row | Size | Caught by (shortest steps) |
|---|---|---|---|
| `fire-acts-as-the-owner` | at fire the authorizer is asked for the owner, not the stored armer (S-AUTH-07, whose planted defect re-arms with another identity; S-AUTH-06) | `default` | **NOT CAUGHT** (16 states) |
| | | `revocation`, `comes-back` | `a_follow_on_passes_only_with_the_role_it_needs_at_fire` (3): `Arm(Member)`, `Revoke`, `Fire` |
| `authorizer-reads-the-members-grant-for-every-armer` | the authorizer at fire reads the member's grant whoever armed it (S-AUTH-06, S-AUTH-04: the move's principal) | all four | **NOT CAUGHT** (16, 56, 181, 255 states; every witness as with no plant) |
| `authorizer-keeps-a-refusal-after-a-grant-is-given-back` | the authorizer at fire refuses a grant taken back and given back while the timer waited, as a cached denial would (S-AUTH-06, S-POLICY-04) | all four | **NOT CAUGHT** (16, 54, 171, 235 states); at `comes-back` and REVOCATIONS=4 the witness `a_follow_on_passes_with_a_grant_given_back` is no longer reached |
| `arm-passes-no-authorizer` | the arming move isn't checked against the arming statement (S-AUTH-04, S-AUTH-06) | all three | `what_is_admitted_runs_its_follow_on_for_each_armer` (1): `Arm(Owner)` on a bundle only members arm |
| `obligation-asks-any-armer` | the obligation asks that some armer, not each, be permitted, so L2-045's bundle is admitted (S-AUTH-06) | all three | `what_is_admitted_runs_its_follow_on_for_each_armer` (1) |
| `a-statement-for-everyone-needs-no-path` | admission excuses a follow-on whose statement lets everyone from a declared path (S-AUTH-06) | `default` | not caught, and can't be: no grant changes at `default`, so no fire is refused (26 states) |
| | | `revocation`, `comes-back` | `a_refused_follow_on_leaves_no_record_stuck` (3), `an_armed_record_is_moved_by_its_fire` (3): `Arm(Owner)`, `RevokeOwner`, `Fire` |

Six plants. Three not caught, and all three are the same hole: **nothing reads that a fire its armer may make passes.**

## The finding: a fire refused although its armer holds what the follow-on needs

Every property here judges a fire that passed (did it meet the role? `a_follow_on_passes_only_with_the_role_it_needs_at_fire`) or one that didn't move (`an_armed_record_is_moved_by_its_fire`, `a_refused_follow_on_leaves_no_record_stuck`). None judges a fire the authorizer refused: once every admitted bundle has a declared path, a refusal takes it, is journaled, and every property holds, whether or not the refusal was right. `what_is_admitted_runs_its_follow_on_for_each_armer` reads the bundle's statement while the record is armed, the admission side, not what the fire then met.

So an authorizer at fire that refuses wrongly passes: one that asks for another identity than the stored armer (`fire-acts-as-the-owner` at `default`: a member arms a members-only bundle, and the fire is refused for the owner), one that reads another principal's grant (`authorizer-reads-the-members-grant-for-every-armer`: `Arm(Owner)`, `Revoke` of the member's role, and the owner's fire takes the refused path), or one that keeps a denial past a grant given back (`authorizer-keeps-a-refusal-after-a-grant-is-given-back`). S-AUTH-06 rules each out: admission proves the follow-on "permitted, for the identity it will act as, in every reachable state where it can fire", and S-AUTH-07's planted defect is exactly a fire that meets another decision than it would without a restart ("after a crash and recovery the fire must meet the same decision it meets without the restart"). A refused path taken by a fire that was permitted is a move the app's owner never sees as wrong, since its refusal is journaled as if it were.

`fire-acts-as-the-owner` is caught at `revocation`, but only by the other direction (a revoked member passes because the owner holds); its wrong refusals, which `default` shows alone, no property reads at any size. The kept denial moves one witness at `comes-back`, which a pinned row in `checks/79-models-of-the-rest` would see once this model's rows land; no property sees it.

**The property, run** (`reading-a-fire-its-armer-may-make-passes`): an armed record whose armer, at that moment, holds a grant the follow-on's statement lets, is moved by its fire to `Passed`, read through the model's own `next_state`:

```rust
Property::always("a_fire_its_armer_may_make_passes", |m: &M, s: &State| match s.status {
    Status::Armed(who) if PermittedFollowOns::met_at_fire(s, who) => {
        m.next_state(s, Step::Fire).is_some_and(|after| after.status == Status::Passed)
    }
    _ => true,
}),
```

| Run | Size | Result |
|---|---|---|
| the property, no plant | all four | holds (16, 54, 177, 251 states, the same as with no plant) |
| beside `authorizer-reads-the-members-grant-for-every-armer` | `revocation`, `comes-back`, REVOCATIONS=4 | `a_fire_its_armer_may_make_passes` (2): `Arm(Owner)`, `Revoke` |
| beside `authorizer-keeps-a-refusal-after-a-grant-is-given-back` | `comes-back`, REVOCATIONS=4 | `a_fire_its_armer_may_make_passes` (3): `Arm(Owner)`, `RevokeOwner`, `GiveBack(Owner)` |
| beside `fire-acts-as-the-owner` | all three | `a_fire_its_armer_may_make_passes` (1): `Arm(Member)`, at `default` too |

At `default` and `revocation` the kept denial can't act (no grant is given back at either), so it is caught only where a grant comes back, as it should be.

## Not caught and allowed by SPEC

`a-statement-for-everyone-needs-no-path` at `default` only: no grant changes there, so nothing can refuse a fire, and a bundle with no path never strands a record. It is caught at both sizes with a grant change.

## The author's plants, read after these were committed

None of the six is an exact duplicate of `plants.py`'s. Two are near neighbours: `obligation-asks-any-armer` admits what the round's `obligation-dropped` does (L2-045's bundle) by another wrong rule (`any` for `all`), and `a-statement-for-everyone-needs-no-path` weakens the same line as the round's `owner-armed-bundles-need-no-path`, excusing bundles by their follow-on's statement rather than by who arms them. Both are caught as theirs are. The three authorizer plants are not in the round: the round's authorizer plants all let a fire through that should be refused (`authorizer-ignores-a-revocation`, `authorizer-reads-the-grant-as-it-was-at-arming`, `authorizer-at-fire-asks-the-arming-statement`), and these refuse a fire that should pass.

## For RESULTS.md (held for Sesh)

To add to `RESULTS.md` (a change to an existing file under `models/`, so held, `run/LANDING.md` rule 7):

> **A reading from plant round 3 (`RESULTS-round-3.md`).** No property reads that a fire its armer may make passes: every admitted bundle has a declared path, so an authorizer at fire that refuses wrongly (asking for another identity than the stored armer, reading another principal's grant, or keeping a denial past a grant given back) takes the path, journals the refusal, and every property holds. S-AUTH-06 proves the follow-on "permitted, for the identity it will act as", and S-AUTH-07's planted defect is a fire meeting another decision than it would have. The property `a_fire_its_armer_may_make_passes` (an armed record whose armer holds, at that moment, a grant the follow-on's statement lets, is moved by its fire to `Passed`, read through `next_state`) holds with no plant at every size and catches all three in 1 to 3 steps. Proposed as this model's seventh property; it needs no new rule, since the authorizer as written keeps it.

## Not run

`races` (unchanged by this round); any size above four grant changes; two owners or two members; a policy that changes between arming and fire. Nothing here is tied to code.
