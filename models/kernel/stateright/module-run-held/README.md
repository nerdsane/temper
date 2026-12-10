# The module-run-held model

> The first `module-run`, which this copy began beside, was retired on 13 November (decision 204 (b)): its Send never checked for an ended run or a removed destination, so a call could leave after the end. Where this file names `module-run` or `../module-run`, it means that copy as it stood at main `12d937200`.

`../module-run` with what the second independent plant round (`../plant-round-2/RESULTS-2.md`, `## module-run`, MR-1 to MR-5) found it doesn't read, beside it as C-11's default puts anything new. `../module-run` is unchanged. What it holds: what `calls` leaves out of a calling module's run and its journal, S-MODULE-11 with S-MODULE-06, S-MODULE-09, S-POLICY-04, S-WORK-17 and S-EVOLVE-10. It is checked to a stated size and proves nothing for any size.

## What it is

As `../module-run`: one actor, one record and one run. The module asks one egress call at a time and is a function of its journal (`next_of`). A crash loses the instance and any answer on its way, and a later life runs the module again from its first line. A drifting module, at `--size=drift`, asks something else once it's run again. A deadline can move the record on. `props.rs` reads the journal, what the destination received and three ghosts, and never `next_of`.

What changed, each for a finding of the round:

- **MR-5, a step.** The destination answers each request it received once (`State::answered`). In `../module-run` it answered as often as asked, so a second answer always made good a reply the runner dropped, and no property could see the drop. A request whose answer a crash loses is settled by the later life's unknown end, as before. This model still has no S-WORK-07 resend or status query, and needs none, since only a crash loses an answer here.
- **MR-1.** `UnknownEnd` for a start of the life still running is refused by a rule now, `unknown_only_when_the_kernel_cannot_yet_tell`, and `an_unknown_end_is_for_an_earlier_lifes_start` reads it.
- **MR-2.** The spec's take waiting for the run's final outcome is a rule now, `a_result_is_taken_after_its_final_outcome`, and `a_result_is_taken_only_after_the_final_outcome` reads the journal's order: each `Taken` follows an `Ended`.
- **MR-3.** `Send` is refused once the run's final outcome is journaled (`nothing_is_sent_once_the_run_ended`). `nothing_is_sent_once_its_run_ended` reads every request the destination received.
- **MR-4.** The egress adapter decides at the send (`egress_checks_each_send_under_the_adopted_bundle`): a call journaled before a deploy removed its destination is journaled refused when it would be sent, and nothing is sent. `nothing_is_sent_to_a_removed_destination` reads every request received. `../module-run`'s decision at the start, `nothing_goes_to_a_removed_destination`, is kept.

The three ghosts (`sent_after_its_run_ended`, `sent_to_a_removed_destination`, `unknown_while_its_life_may_hear`) are set in one place, `ModuleRun::observe`. `next_state` calls it after every step, and it reads what that step changed: a request the destination received that it hadn't, an unknown end the journal gained. None is set in a rule's branch. So a plant that sends by another path, or journals a refusal and sends anyway, reads the same as the rule taken out. That avoids the round's pattern, a property that reads a ghost only the removed rule's own branch sets.

## Readings

- **MR-3: a call journaled before a cancel or an erasure, not yet sent.** `../module-run` lets it leave once ("which the egress adapter's key makes safe"). This model takes the reading S-WORK-17's words support. A cancel "ends it failed and drops its instance", and only "an outside call already sent ends unknown", so a call not yet sent when the run's final outcome commits is never sent. For an erasure, S-MODULE-11 ends the run failed, and its requests are sealed under the owner's key (S-LOG-08). The round left this for Sesh; the question is in `RESULTS.md`.
- **MR-4.** S-EVOLVE-10's words settle it: "the egress adapter deciding each of its calls under the policy its node has adopted (S-DOOR-10), a removed destination answering refused". The egress adapter is what sends.

## Promises and what fails without each rule

The author's twelve rules, as in `../module-run`, and four new ones:

| Rule | SPEC | What fails without it |
|---|---|---|
| `a_journaled_reply_is_handed_back` | S-MODULE-11 | `each_start_is_sent_at_most_once` |
| `only_the_life_that_journaled_a_start_sends_it` | S-MODULE-11, S-WORK-07 | the same |
| `a_request_that_differs_sends_nothing` | S-MODULE-11 | `a_run_asks_what_its_journal_says` |
| `journaled_before_it_is_sent` | S-MODULE-11 | `no_request_went_without_its_start` |
| `most_calls_at_run_time` | S-MODULE-09 | `a_run_keeps_to_its_most_calls` |
| `a_claim_per_call`, `a_refused_claim_starts_nothing` | S-POLICY-04 | `each_call_holds_a_claim_of_its_own` |
| `nothing_starts_after_a_run_ended` | S-WORK-17, S-LOG-08 | `no_call_starts_after_its_run_ended` |
| `a_run_ends_once` | S-MODULE-11 | `a_run_has_one_final_outcome` |
| `egress_checks_each_call_under_the_adopted_bundle` | S-EVOLVE-10, S-DOOR-10 | `nothing_goes_to_a_removed_destination` |
| `the_spec_takes_a_result_by_its_guard` | S-MODULE-06 | `a_late_outcome_moved_nothing` |
| `a_late_outcome_is_journaled` | S-MODULE-06, S-WORK-09 | `every_run_ends_in_what_the_journal_says` |
| `unknown_only_when_the_kernel_cannot_yet_tell` (new, MR-1) | S-MODULE-11, S-COMMIT-02 | `an_unknown_end_is_for_an_earlier_lifes_start` |
| `a_result_is_taken_after_its_final_outcome` (new, MR-2) | S-MODULE-11, S-MODULE-06 | `a_result_is_taken_only_after_the_final_outcome` |
| `nothing_is_sent_once_the_run_ended` (new, MR-3) | S-WORK-17, S-MODULE-11, S-LOG-08 | `nothing_is_sent_once_its_run_ended` |
| `egress_checks_each_send_under_the_adopted_bundle` (new, MR-4) | S-EVOLVE-10, S-DOOR-10 | `nothing_is_sent_to_a_removed_destination` |

Two witnesses are new, one for each branch the new send rules take: `a_call_journaled_before_a_removal_is_refused_at_its_send` and `a_call_journaled_before_the_run_ended_stays_unsent`.

## What it leaves out

As `../module-run`: the fence and a replaced holder's late write, which `calls` holds; S-WORK-07's resend and status query; sealing, an erasure being one step; limits past most calls; a quarantined record's pause; two modules; a reply's byte bound. It also leaves out what a cancel does to a call already sent. S-WORK-17 says it "ends unknown unless the destination's status query settles it"; here its answer, if one comes, is still journaled.

## How the code is tied

Nothing is tied, since none of these paths exists on `main`. No code runs a calling module: `crates/temper-admission/src/modules.rs`'s `Interface::of` refuses `ModuleForm::Calling` (`docs/NOT-WIRED.md`). No move cancels pending work (S-WORK-17). A second version can't be deployed (`new_version_not_checked_yet`). `docs/NOT-WIRED.md` notes MR-4's latent form: each node builds its egress once, from the destinations it booted with.

## Runs

```sh
cargo run --release --offline --locked -- check --size=crash
cargo run --release --offline --locked -- check --size=everything  # crash, cancel, removal, deadline and budget at once
cargo run --release --offline --locked -- races
python3 -I plants.py   # the round's plants; on a workspace
```
