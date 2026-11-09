# The module-review model

S-VERIFY-08: module review is a required step of the install gate. A bundle with modules is admitted only with a pass from the configured reviewer on each module; a rejection refuses it with the reviewer's reasons and is final for that proposal, never passed by any approval, owner or agent; no reviewer configured or reachable refuses it with a typed reason; a pass never admits what a deterministic step refused; and each answer is stored in admission's verdict record, under the reviewer's version and the input hash, so replay and background re-admission never ask again, whichever reviewer version is configured. With S-VERIFY-01's start and end: admission is an outside attempt of the control actor's holder, so a start with no end ends unknown and the proposal is refused. `docs/MODELS.md` said S-VERIFY-08 had no model. It is checked to a stated size and proves nothing for any size.

## What it is

One app's control actor takes proposals one at a time, each of one of two bundles with two modules: the deterministic steps pass the first under both verifiers and refuse the second. Its holder begins admission, asks the reviewer about each module, and ends it with a verdict record holding each answer under the reviewer version it came from. The reviewer passes, rejects, or says nothing by the deadline. At the start no reviewer is configured, or version 0 is, and an operator can configure one or move to a new version once. The holder can be replaced once, and the replaced holder's run can go on asking and hearing until its node dies. An owner or an agent can approve a refused proposal. Anyone can replay a verdict. A verifier can change once, and then each admitted bundle is re-admitted in the background. A replay or a re-admission that asks the reviewer afresh can hear anything the reviewer could say.

## Promises and what fails without each rule

| Rule | SPEC | What fails without it |
|---|---|---|
| `admission_waits_for_every_modules_answer` | S-VERIFY-08 | `an_admitted_bundle_has_a_pass_on_each_module`: a bundle ends admitted with no module asked, #181's partial review read as clean |
| `a_rejection_is_final_for_its_proposal` | S-VERIFY-08 | `no_proposal_the_reviewer_rejected_is_admitted`: a module rejected is asked again until it passes |
| `no_approval_passes_a_rejection` | S-VERIFY-08 | `no_proposal_the_reviewer_rejected_is_admitted`: the plant's variant, an approval bound to the bundle's hash passing a refusal only the reviewer made |
| `a_rejection_refuses_with_its_reasons` | S-VERIFY-08 | `a_rejection_goes_back_with_its_reasons`: a refusal says only that no reviewer was configured, and the rejection's reasons never reach the proposer |
| `no_reviewer_refuses_with_a_typed_reason` | S-VERIFY-08, S-VERIFY-01 | `a_bundle_no_reviewer_answered_is_refused_with_a_typed_reason`: with no reviewer configured, a bundle is admitted |
| `a_pass_never_admits_what_a_step_refused` | S-VERIFY-08 | `no_bundle_a_deterministic_step_refused_is_admitted`: the plant, a bundle admitted on the reviewer's passes |
| `replay_and_readmission_read_the_stored_answers` | S-VERIFY-08, S-EVOLVE-12 | `a_replay_comes_to_the_verdict_first_reached`, and `a_readmission_refuses_only_for_the_new_verifier` and `replay_and_readmission_ask_the_reviewer_nothing` too |
| `a_stored_answer_stands_whatever_reviewer_is_configured` | S-VERIFY-08, S-EVOLVE-12 | The same three, once a new reviewer is configured |
| `a_start_with_no_end_ends_unknown` | S-VERIFY-01, S-WORK-07 | `an_admission_ends_under_the_holder_that_began_it`: the replaced run's end lands under the new holder; and `at_rest_every_proposal_has_ended` once its node dies |

`RESULTS.md` has each shortest run. `checks/79-models-of-the-rest` runs the default size and `races`. The rules are the author's own. No plant agent has tried this model.

## What it found

No finding in the code: none of what this holds is on `main` to find one in. Two readings, for Sesh:

- **A rejection is final for its proposal, not for its bundle.** SPEC says a rejection "is final for that proposal" and that stored answers mean "replay and background re-admission never ask again". It doesn't say whether a later proposal of the same bundle, with the same input hash under the same reviewer version, reads the stored rejection or asks again. Here it asks again, and `a_bundle_rejected_once_is_admitted_unchanged_by_a_later_proposal` is reached: a proposer, an agent among them, can propose a rejected bundle unchanged until a reviewer whose answers vary passes it. Reading the stored answer by its input hash on a fresh proposal would make a rejection final for that input under that reviewer. S-EVOLVE-12's "a stored review stands until the app next changes" reads either way. Every property here holds either way, and only that witness moves.
- **An answer counts under the version it was asked of.** If an operator configures a new reviewer while an admission runs, one module passed by the old version and one by the new admit the bundle together (`an_admission_hears_two_reviewer_versions`). "A pass from the configured reviewer on each module" doesn't say configured when: when asked, or when admission ends.

## What it leaves out

- The review contract and what a reviewer reads. A module's input hash is its bundle's and its own, and nothing here looks an answer up across bundles, so a key that names a module and not its source can't show.
- The deterministic steps: a bundle passes them or not, by a table per verifier version. Here the reviewer can be asked about a bundle they refused, and code that asks only past them keeps every property too.
- Retries of a reviewer call inside one admission: a deadline is one answer, `Nothing`.
- Proposals at once: the control actor takes one at a time here.
- What a re-admission's refusal does to serving (S-EVOLVE-12's refused moves), and whether a new reviewer starts a re-admission, which S-EVOLVE-12 says it doesn't: the verifier change is the only thing here that does.
- The verdict record's file and key, and which record a serving node loads, which `checks/44-admission-out-of-serve` holds.

## How the code is tied

Nothing on `main` runs module review, so no check walks this model and no scenario holds its review rules.

- `crates/temper-check/src/gate.rs` names `module review` among its `STEPS`, and `judge_loaded` refuses every bundle naming a module at the step before it (`NO_MODULE_STEPS`). So on `main` no reviewer is asked and nothing with a module is admitted, and the rules about what admits hold there with nothing to hold.
- `crates/temper-ir/src/verdict_record.rs` keys each verdict by the reviewer's version, 0 until review lands, and stores no answer.
- `crates/temper-kernel/src/admitted.rs` stands for the serving side of `a_stored_answer_stands_whatever_reviewer_is_configured`: `is_own_version` counts a verdict under an earlier reviewer as this release's, and `release` leaves the reviewer out, so a new reviewer is no new release. `checks/44-admission-out-of-serve` holds that with its fixtures in `checks/admission-binary/fixtures.rs` ("a stored review stands ..."). It is a structure check and asks no reviewer.
- `a_start_with_no_end_ends_unknown` is the control actor's own rule, as in `board`. `scenarios/kernel/deploy-one-node/a_start_with_no_end_ends_unknown.rs` holds it on a bundle with no module: a proposal whose admission's holder died ends unknown and is refused, and so is its deploy. `checks/models-of-the-rest/ties.txt` names it. It doesn't send the replaced run's end after the new holder has journaled unknown, so that half is held by nothing on `main`.

The rest comes with the unit `module-build-and-review` (S-MODULE-03, S-MODULE-08, S-VERIFY-08, with `crates/temper-admission/src/review.rs` among its paths). Its scenarios must hold each rule above, and a walk of this model against its review step is what would tie the rest.

## Runs

```sh
cargo run --release --offline --locked -- check
cargo run --release --offline --locked -- check --size=one
cargo run --release --offline --locked -- check --size=two-reviewers
cargo run --release --offline --locked -- check --size=three
cargo run --release --offline --locked -- races
```
