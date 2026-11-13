# The module-review model, held to what the second plant round found

> The first `module-review`, which this copy began beside, was retired on 13 November (decision 204 (b)): this copy holds all it held. Where this file names `module-review` or `../module-review`, it means that copy as it stood at main `12d937200`.

> On 13 November (decision 204 (b)), a reading found that `each_answer_is_stored_under_the_version_it_was_asked_of` holds with every rule in or out: it compares a value with the one the same step has just written. It stays: it is the only catch of a plant of the fourth round (`RESULTS-round-4.md`). It is caught by planted bugs (round 4), not by a race. `a_start_with_no_end_ends_unknown`'s race is judged now by `at_rest_every_proposal_has_ended` alone, in place of `an_admission_ends_under_the_holder_that_began_it`, whose ghost is the guard's own test.

`module-review-held` is `../module-review` with what the second independent plant round (`../plant-round-2/RESULTS.md`, R-1 to R-3) found that model doesn't read, added as C-11's default puts anything new: in a new model beside it, whose other logic is that model's. `../module-review` is unchanged.

- **R-1, the deadline made necessary.** The reviewer can go for good (`ReviewerGone`, once a run), and after that only the deadline answers an ask, with nothing heard. So `at_rest_every_proposal_has_ended` needs the deadline: without it, an ask to a reviewer that has gone waits for ever. `an_ask_ends_at_its_deadline` is that rule.
- **R-2, a new verifier that refuses.** The size `new-verifier-refuses` has the new verifier's steps refuse the bundle the old one passed (every other size has them agree), and `a_readmission_refuses_what_the_new_verifiers_steps_refuse` reads a re-admission there. `a_readmission_runs_the_new_verifiers_steps` is its rule.
- **R-3, unknown only once the holder changed.** `a_proposal_ends_unknown_only_once_its_holder_changed`, a ghost set when a start is journaled unknown while the holder that began it still runs. The guard was in `../module-review` and no property needed it; here it is the rule `only_a_later_holder_ends_a_start_unknown`.

The round found no false alarm in this model, so nothing of its own is loosened. `plants.py` reruns every plant of the round's against this model; `RESULTS.md` has what each found.

## From the third plant round

The third independent round (`RESULTS-round-3.md`, `plants-round-3.py`) caught two of its six plants here. The four it missed are each read now by a property, three of them off a ghost a step sets, none by a rule, so no step changed and every count is as before (`RESULTS.md`):

- **MR-R3-1.** `a_fully_heard_admission_can_end`, read through `next_state` as `board-held`'s "no gap" is: once this holder's run has an answer of each module, a deadline's silence included, and nothing in flight, `End` gives it a verdict. A run that takes a silence for no answer and asks again for ever is never at rest, so `at_rest_every_proposal_has_ended` can't see it.
- **MR-R3-2.** `a_proposal_ends_unknown_only_from_a_start` (ghost `unknown_with_no_start`): only a start with no end is journaled unknown, never a proposal no admission began (S-VERIFY-01).
- **MR-R3-3.** `an_admission_ends_under_the_holder_that_began_it` now also reads the journaled start (`Standing::Started(life)`) against the holder ending it, not only the run's own word for its holder, so a run that takes the new holder's epoch at a crash fails it.
- **MR-R3-4.** `each_answer_is_stored_under_the_version_it_was_asked_of` (ghost `answer_stored_off_its_ask`): S-VERIFY-08's "under the reviewer's version", read as decision 157 reads it.

Where a round-3 plant still holds, it can't act at that size: no crash at `two-reviewers` and `three`, no reviewer change at `three`, and the two verifiers' steps agree everywhere but `new-verifier-refuses`. The code holds none of the four misses (read at f793732b2): the control log has no separate start row, a proposal row is its start (`crates/temper-kernel/src/control.rs`, `HOLDER_EPOCH`), unknown is read, never written, `end_admission` writes only while a proposal still reads running, and the one reviewer on `main`, the stand-in, answers at once and stores the version it was asked under (`crates/temper-check/src/gate.rs`).


## Plant round 4

A fourth independent round wrote seven plants from this model's property list and SPEC rows alone (`RESULTS-round-4.md`). Six could be written here; four were caught as the model stood, and two weren't, each now read by a property:

- **`an_ask_in_flight_ends_with_what_it_heard`**, through `next_state`: an ask in flight can always end at its deadline, and whatever ends it is what the run then holds, under the version asked (S-VERIFY-08, S-VERIFY-01). A run that drops a silence after a first answer and asks again for ever is never fully heard and never at rest, so neither `a_fully_heard_admission_can_end` nor `at_rest_every_proposal_has_ended` saw it.
- **`an_admission_hears_each_module_itself`**, off a ghost of each live run's asks (`asked`, kept only for runs still going, so it adds no state): what a run holds of a module, it asked in that run. A pass taken from another proposal's record, another bundle's under one module name, can't admit anything at these sizes, where bundle 1 always fails its steps, but S-VERIFY-08's "under ... the input hash" rules it out.

The seventh, a replaced holder's verdict landing after its unknown end, can't be written: `End` already refuses every end of a replaced run.

What follows is `../module-review`'s README, with these in.

S-VERIFY-08: module review is a required step of the install gate. A bundle with modules is admitted only with a pass from the configured reviewer on each module; a rejection refuses it with the reviewer's reasons and is final for that proposal, never passed by any approval, owner or agent; no reviewer configured or reachable refuses it with a typed reason; a pass never admits what a deterministic step refused; and each answer is stored in admission's verdict record, under the reviewer's version and the input hash, so replay and background re-admission never ask again, whichever reviewer version is configured. With S-VERIFY-01's start and end: admission is an outside attempt of the control actor's holder, so a start with no end ends unknown and the proposal is refused. `docs/MODELS.md` said S-VERIFY-08 had no model. It is checked to a stated size and proves nothing for any size.

## What it is

One app's control actor takes proposals one at a time, each of one of two bundles with two modules: the deterministic steps pass the first under both verifiers and refuse the second. Its holder begins admission, asks the reviewer about each module, and ends it with a verdict record holding each answer under the reviewer version it came from. The reviewer passes, rejects, or says nothing by the deadline. At the start no reviewer is configured, or version 0 is, and an operator can configure one or move to a new version once. The holder can be replaced once, and the replaced holder's run can go on asking and hearing until its node dies. An owner or an agent can approve a refused proposal. Anyone can replay a verdict. A verifier can change once, and then each admitted bundle is re-admitted in the background. A replay or a re-admission that asks the reviewer afresh can hear anything the reviewer could say. The reviewer can go for good once, after which every ask ends at its deadline, whatever version is configured after. At the size `new-verifier-refuses` the new verifier's steps refuse both bundles.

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
| `an_ask_ends_at_its_deadline` (R-1) | S-VERIFY-08 | `at_rest_every_proposal_has_ended`: the reviewer goes with an ask out, and the proposal never ends |
| `a_readmission_runs_the_new_verifiers_steps` (R-2) | S-EVOLVE-12, S-VERIFY-08 | `a_readmission_refuses_what_the_new_verifiers_steps_refuse`, at `new-verifier-refuses`: re-admitted under the old verifier's steps, a bundle the new one refuses stays admitted |
| `only_a_later_holder_ends_a_start_unknown` (R-3) | S-VERIFY-01 | `a_proposal_ends_unknown_only_once_its_holder_changed`: a running admission is journaled unknown, and a good bundle refused |

`RESULTS.md` has each shortest run. `checks/79-models-of-the-rest` runs the default size, `new-verifier-refuses` and `races`. The first nine rules are `../module-review`'s author's; the last three are this model's, from the round's findings. The round's plants ran on this model (`plants.py`), but they were written for `../module-review`, so no plant agent has aimed at what this one adds.

## What it found

No finding in the code: none of what this holds is on `main` to find one in. The two readings below are `../module-review`'s, for Sesh, and hold here the same way:

- **A rejection is final for its proposal, not for its bundle.** SPEC says a rejection "is final for that proposal" and that stored answers mean "replay and background re-admission never ask again". It doesn't say whether a later proposal of the same bundle, with the same input hash under the same reviewer version, reads the stored rejection or asks again. Here it asks again, and `a_bundle_rejected_once_is_admitted_unchanged_by_a_later_proposal` is reached: a proposer, an agent among them, can propose a rejected bundle unchanged until a reviewer whose answers vary passes it. Reading the stored answer by its input hash on a fresh proposal would make a rejection final for that input under that reviewer. S-EVOLVE-12's "a stored review stands until the app next changes" reads either way. Every property here holds either way, and only that witness moves.
- **An answer counts under the version it was asked of.** If an operator configures a new reviewer while an admission runs, one module passed by the old version and one by the new admit the bundle together (`an_admission_hears_two_reviewer_versions`). "A pass from the configured reviewer on each module" doesn't say configured when: when asked, or when admission ends.

## What it leaves out

- The review contract and what a reviewer reads. A module's input hash is its bundle's and its own, and nothing here looks an answer up across bundles, so a key that names a module and not its source can't show.
- The deterministic steps: a bundle passes them or not, by a table per verifier version. Here the reviewer can be asked about a bundle they refused, and code that asks only past them keeps every property too.
- Retries of a reviewer call inside one admission: a deadline is one answer, `Nothing`.
- A reviewer that comes back: once gone it stays gone here, and a new version configured after it is no more reachable. A reviewer that only answers late is `../module-review`'s, whose reviewer can always still answer.
- Proposals at once: the control actor takes one at a time here.
- What a re-admission's refusal does to serving (S-EVOLVE-12's refused moves), and whether a new reviewer starts a re-admission, which S-EVOLVE-12 says it doesn't: the verifier change is the only thing here that does.
- The verdict record's file and key, and which record a serving node loads, which `checks/44-admission-out-of-serve` holds.

## How the code is tied

Nothing on `main` runs module review, so no check walks this model and no scenario holds its review rules. What follows is `../module-review`'s, and it holds for this model the same: none of the three rules added here has code on `main`.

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
cargo run --release --offline --locked -- check --size=new-verifier-refuses
cargo run --release --offline --locked -- races
python3 -I plants.py   # the round's plants, with its harness; see the docstring
```

Each on a workspace, never on the laptop.
