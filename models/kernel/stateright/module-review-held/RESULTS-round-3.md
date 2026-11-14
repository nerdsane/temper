# Plant round 3 on module-review-held

An independent plant round on this model, by an agent that wrote none of it: eight plants chosen from S-VERIFY-08, S-VERIFY-01 with S-WORK-07's start and end, S-EVOLVE-12 and S-COMMIT-05, and written and committed (`e3a32a4e9`) before this model's `plants.py` or plant-round-2's module-review plants were read. Two turned out to be the author's own edits in effect, and are dropped below, so six count. `plants-round-3.py` holds them, run by `../plant-round-3/plants.py`: each plant an exact edit to a scratch copy, so no file of this model changed. Nothing here changes this model's README, RESULTS.md, source or rows.

## What ran

On workspace-temper-v2-5, through `run/ws-run` (a run slot, its cores), 10 November 2026: every plant at commit `e3a32a4e9` and the probes at `dd715b7c6`, whose copy of this model's `src/` is this folder's. Each plant ran at each size the README lists: `default`, `one`, `two-reviewers`, `three`, `new-verifier-refuses`. Each search on one thread, three plants at once, each capped at 8 GB of address space. A number after a property is its shortest failing run, from the small crate's `--stop` search (BFS, one thread) at that size.

## Sanity: the model with no plant

| Size | States | Properties | Witnesses not reached |
|---|---:|---|---|
| `default` | 746,296 | 12 hold | `a_readmission_refuses_for_the_new_verifiers_steps` |
| `one` | 7,228 | 12 hold | `a_fixed_bundle_is_admitted_after_a_rejection`, `a_bundle_rejected_once_is_admitted_unchanged_by_a_later_proposal`, `a_readmission_refuses_for_the_new_verifiers_steps` |
| `two-reviewers` | 677,272 | 12 hold | `a_proposal_ends_unknown_after_its_holder_changed`, `a_replaced_holders_run_outlives_its_proposals_unknown_end`, `a_readmission_refuses_for_the_new_verifiers_steps` |
| `three` | 48,022 | 12 hold | seven, as this model's RESULTS.md says |
| `new-verifier-refuses` | 746,296 | 12 hold | `a_readmission_under_another_reviewer_keeps_the_stored_review` |

The counts are this model's own RESULTS.md's. Every property holds at every size, and every witness is reached at some size (`a_readmission_refuses_for_the_new_verifiers_steps` at `new-verifier-refuses`, every other at `default`), so no property holds for want of a run that reaches it.

## The plants

| Plant | What it does (SPEC) | Caught | By (shortest steps), at which sizes |
|---|---|---|---|
| `no-reviewer-on-one-module-is-forgiven-once-another-was-reviewed` | A module asked before any reviewer was configured counts as clean once another module was reviewed (S-VERIFY-08: a pass on each module; no reviewer configured refuses) | yes | `an_admitted_bundle_has_a_pass_on_each_module` (7), `a_bundle_no_reviewer_answered_is_refused_with_a_typed_reason` (7), at every size but `three`, where a reviewer is configured from the start |
| `a-silence-is-asked-again-until-answered` | The deadline's silence is asked again, and admission ends only on a pass or a rejection, so a reviewer gone for good holds the proposal for ever (S-VERIFY-08: no reviewer reachable refuses it; S-VERIFY-01: an unreachable reviewer counts as a failed step) | **no**, at every size (415,064; 6,052; 269,496; 8,762; 415,064 states) | **finding MR-R3-1** below |
| `a-replay-runs-the-current-verifier` | A replay judges the stored answers under the verifier configured now (S-COMMIT-05: replay never re-runs a newer bundle; S-VERIFY-08) | yes | `a_replay_comes_to_the_verdict_first_reached` (7), at `new-verifier-refuses`. At the other four sizes the two verifiers' steps agree, so a replay under either comes to the same verdict and there is nothing to catch |
| `a-later-holder-ends-an-unbegun-proposal-unknown` | At a takeover each proposal with no verdict is journaled unknown, one never begun included (S-VERIFY-01, S-WORK-07) | **no**, at every size (748,744 states at `default`, more than the model's 746,296, so the new runs are reached) | **finding MR-R3-2** below |
| `a-crash-hands-the-running-admission-to-the-new-holder` | The admission task takes the current holder's epoch for its end, so the replaced run's end is journaled under the new holder (S-VERIFY-01, S-WORK-07) | **no**, at every size (741,568 states at `default`) | **finding MR-R3-3** below |
| `an-answer-is-stored-under-the-version-configured-when-heard` | The verdict record names the reviewer version configured when the answer came, not the one asked (S-VERIFY-08: each answer stored under the reviewer's version; decision 157's reading: an answer counts under the version it was asked of) | **no**, at every size (the model's own counts) | **finding MR-R3-4** below |

Dropped as the author's (see below): `an-approval-passes-a-refusal-for-no-reviewer` (caught, `an_admitted_bundle_has_a_pass_on_each_module`, 6; 8 at `three`) and `a-replay-asks-again-where-it-heard-nothing` (caught, `replay_and_readmission_ask_the_reviewer_nothing` and `a_replay_comes_to_the_verdict_first_reached`, 8).

Two of six caught. The four not caught are findings: each is a step an implementation of admission could take that SPEC rules out, and each a property sees (the probes below).

### Not caught, and why

**MR-R3-1. A silence asked again for ever is never at rest.** R-1 made the deadline necessary: without its answer an ask to a reviewer gone for good waits, nothing more can happen, and `at_rest_every_proposal_has_ended` fails. With the plant the deadline answers, but admission takes its silence as no answer and asks again, so with the reviewer gone the proposal is `Started` for good, and the model is never at rest: `Ask` and `Answer(_, _, Nothing)` stay enabled, a cycle. `at_rest_every_proposal_has_ended` reads only states where nothing is left to do, so it holds. What does show it: `a_bundle_is_refused_unreachable_with_the_reviewer_gone` goes unreached at every size, and the default size has 415,064 states, not 746,296. The held rows for `checks/79-models-of-the-rest` on `work/models-held-a-review-pins` pin the default size's words and state count (this model's RESULTS.md), so the checks running them would see the change, though no property of the model does. Proposed reading, by `next_state` as `board-held`'s "no gap" is: `a_fully_heard_admission_can_end`, once this holder's run has an answer of each module, a silence included, and nothing in flight, it can end with a verdict. Probe: 6 steps, Propose, Begin, Ask module 0 (no reviewer yet), NewReviewer, Ask module 1, Answer Nothing: heard `[NoReviewer, Nothing]`, and `End` is refused.

**MR-R3-2. A proposal never begun can be journaled unknown.** `a_proposal_ends_unknown_only_once_its_holder_changed` (R-3) reads a ghost set only when a `Started` proposal is journaled unknown under its own holder. The plant journals unknown a proposal that has no start at all, after a crash, so it is refused with no admission run; every property holds, since `Unknown` counts as ended. S-VERIFY-01: a proposal is a move whose holder runs admission, "a start with no end ends unknown", and a bundle is refused "only for a false or unproven claim or a failed gate step"; a proposal with no start is neither. Proposed reading: `a_proposal_ends_unknown_only_from_a_start`. Probe: 3 steps, Propose, Crash, EndsUnknown.

**MR-R3-3. The holder that ends an admission is read from the run, not from the journal.** `an_admission_ends_under_the_holder_that_began_it` reads `ended_under_another_holder`, which `End` sets from `attempt.life != s.life`: the run's own word for which holder it belongs to. A run that takes the current holder's epoch at a crash (the plant), which is the fencing bug of an end fenced by the epoch read at the end rather than at the start, says it belongs to the new holder, its end is journaled under the new holder, the proposal's journaled start is the old holder's, and nothing fails. S-VERIFY-01 and S-WORK-07: a start with no end ends unknown, and the end is the starting holder's. Proposed reading: the same property, its ghost set also when the journaled start (`Standing::Started(life)`) names another holder than the one ending it. Probe: 6 steps, Propose, Begin, Ask, Ask, Crash, End: a verdict journaled under life 1 for a start of life 0.

**MR-R3-4. Nothing reads which version an answer is stored under.** The plant stores each answer under the reviewer version configured when it was heard. With `a_stored_answer_stands_whatever_reviewer_is_configured`, no step reads the stored version, so no verdict, replay or re-admission moves and every property holds; only the stored key is wrong. S-VERIFY-08: "each answer is stored in admission's verdict record, under the reviewer's version"; Sesh's reading (decision 157): "an answer counts under the reviewer version it was asked of". Proposed reading: `each_answer_is_stored_under_the_version_it_was_asked_of`, with a ghost at `Answer`. Probe: 5 steps, Propose, Begin, Ask (version 0), NewReviewer, Answer Pass: stored under version 1.

## Probes: the readings MR-R3-1 to MR-R3-4 propose

`probe-control` adds the three properties and MR-R3-3's stronger ghost to a scratch copy (the edits are in `plants-round-3.py`). On the model as it stands they hold at all five sizes, with the model's own counts (746,296; 7,228; 677,272; 48,022; 746,296) and every other property holding. Each on the plant it answers:

| Probe | Fails | Steps | Sizes where it holds, and why |
|---|---|---:|---|
| `probe-a-silence-is-asked-again-until-answered` | `a_fully_heard_admission_can_end` | 6 | fails at all five |
| `probe-a-later-holder-ends-an-unbegun-proposal-unknown` | `a_proposal_ends_unknown_only_from_a_start` | 3 | holds at `two-reviewers` and `three`, which have no crash |
| `probe-a-crash-hands-the-running-admission-to-the-new-holder` | `an_admission_ends_under_the_holder_that_began_it`, read from the journal | 6 | holds at `two-reviewers` and `three`, which have no crash |
| `probe-an-answer-is-stored-under-the-version-configured-when-heard` | `each_answer_is_stored_under_the_version_it_was_asked_of` | 5 | holds at `three`, where the reviewer never changes |

## The author's plants, read after these were committed

`a-replay-asks-again-where-it-heard-nothing` is the same edit as `plants.py`'s `replay-asks-again-after-a-silence`, and `an-approval-passes-a-refusal-for-no-reviewer` is `approval-passes-a-refusal-for-no-reviewer` in effect (both let an approval pass a refusal with no rejection and no step's): both dropped. Kin, each a different edit: `a-silence-is-asked-again-until-answered` and `the-deadline-never-fires` (that one leaves the ask hanging, which `at_rest` sees; this one loops, which it can't); `a-crash-hands-the-running-admission-to-the-new-holder` and `a-crash-forgets-the-start`; `a-later-holder-ends-an-unbegun-proposal-unknown` and `ends-unknown-while-its-holder-runs`; `no-reviewer-on-one-module-is-forgiven-once-another-was-reviewed` and `a-silence-goes-unsaid-beside-a-rejection`.

## For RESULTS.md (held for Sesh)

A modification of this model's RESULTS.md is a protected change (`run/LANDING.md` rule 7), so this text waits on a branch for Sesh's words. Proposed as a new section:

> ## Plant round 3 (an independent round)
>
> Six plants by an agent that wrote none of this model (`plants-round-3.py`, `RESULTS-round-3.md`; two more were the author's in effect), at every size above, on workspace-temper-v2-5. Two caught. Four findings, each with a proposed property that holds on this model at every size and fails on its plant:
>
> - **MR-R3-1.** A silence asked again until the reviewer answers holds a proposal for good once the reviewer has gone, and the model is never at rest, so `at_rest_every_proposal_has_ended` can't see it (S-VERIFY-08, S-VERIFY-01). Proposed: `a_fully_heard_admission_can_end`, read through `next_state` (6 steps on the plant).
> - **MR-R3-2.** A later holder can journal unknown a proposal it never began, refusing it with no admission run; R-3's property reads only a start (S-VERIFY-01). Proposed: `a_proposal_ends_unknown_only_from_a_start` (3 steps).
> - **MR-R3-3.** `an_admission_ends_under_the_holder_that_began_it` reads the run's own word for its holder, so a run that takes the new holder's epoch at a crash ends under it unseen (S-VERIFY-01, S-WORK-07). Proposed: the same property, also read from the journaled start (6 steps).
> - **MR-R3-4.** Nothing reads which reviewer version an answer is stored under; one stored under the version configured when it was heard passes (S-VERIFY-08, decision 157's reading). Proposed: `each_answer_is_stored_under_the_version_it_was_asked_of` (5 steps).
