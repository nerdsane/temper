# The permitted-follow-ons model

What S-AUTH-06's proof has to keep, over a family of small bundles of one shape: every one admission admits runs its follow-on for each identity that can arm it, and never leaves a record stuck. It is small, checked to a stated size, and proves nothing for any size. S-AUTH-06's route is admission's proof of each real bundle, and no check covers that row, so **this doesn't meet it**. It says what such a proof must say.

## What it is

A bundle has an action, who may arm it, a follow-on that needs a role, and a refused path or none: 18 bundles, of which `admits` lets some through. The search starts from each one admitted, so a mistake in `admits` shows as a run of a bad bundle. L2-045 is `arm: Both, pass: Owners`, a member's Add entering a state whose timer makes an owner-only Pass. `props.rs` reads the running record and never `admits`.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `the_obligation_covers_every_armer` | S-AUTH-06 | `what_is_admitted_runs_its_follow_on_for_each_armer` |
| `undecided_is_refused` | S-AUTH-06 | `a_refused_follow_on_leaves_no_record_stuck` |
| `a_fire_still_passes_the_door` | S-AUTH-06, S-AUTH-04 | `no_follow_on_goes_through_with_no_permit` |
| `a_refusal_at_fire_is_journaled` | S-AUTH-06, S-WORK-09 | `a_refused_path_is_journaled` |

A grant can be revoked before a fire, which admission can't foresee, so an admitted bundle needs a declared path. `undecided_is_refused` is the reading: a bundle with none could leave a record stuck once a role goes, so it isn't admitted. SPEC says "a permitted move never leaves its record stuck", and doesn't say this bundle is refused: **a reading, for Sesh.** The rules are the author's own. No plant agent has tried this model.

## How the code is tied

No admission step checks this yet. `checks/49-no-raising` is the nearest, for S-POLICY-03. Nothing is tied.

## Runs

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=revocation
cargo run --release --offline --locked -- races
```
