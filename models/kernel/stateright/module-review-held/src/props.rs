//! What S-VERIFY-08 promises of the install checks' review step, with S-VERIFY-01's start and end, read off each proposal's
//! verdict record and what replays and re-admissions came to.

use crate::model::*;
use stateright::Property;

fn records(s: &State) -> impl Iterator<Item = (&Proposal, &Record)> {
    s.proposals.iter().filter_map(|one| match &one.standing {
        Standing::Judged(record) => Some((one, record)),
        _ => None,
    })
}

fn admitted(s: &State) -> impl Iterator<Item = (&Proposal, &Record)> {
    records(s).filter(|(_, record)| ModuleReview::admitted(record))
}

fn is(heard: &Option<Heard>, said: Said) -> bool {
    matches!(heard, Some(Heard::Said(one, _)) if *one == said)
}

/// Whatever admitted a bundle, its record holds a pass from the configured reviewer on each module.
fn an_admitted_bundle_has_a_pass_on_each_module(_: &ModuleReview, s: &State) -> bool {
    admitted(s).all(|(_, record)| record.heard.iter().all(|one| is(one, Said::Pass)))
}

/// No proposal whose admission heard a rejection stands admitted, by a later ask, an approval, an owner or an agent.
fn no_proposal_the_reviewer_rejected_is_admitted(_: &ModuleReview, s: &State) -> bool {
    admitted(s).all(|(proposal, _)| !proposal.rejection_heard)
}

fn no_bundle_a_deterministic_step_refused_is_admitted(m: &ModuleReview, s: &State) -> bool {
    admitted(s).all(|(proposal, record)| m.steps_pass(proposal.bundle, record.verifier))
}

/// A refusal names each module whose stored answer is a rejection, so its reasons reach the proposer to fix and propose again.
fn a_rejection_goes_back_with_its_reasons(_: &ModuleReview, s: &State) -> bool {
    records(s).all(|(_, record)| match &record.verdict {
        Verdict::Refused(why) => (0..MODULES).all(|module| !is(&record.heard[module], Said::Reject) || why.rejected[module]),
        Verdict::Admitted => true,
    })
}

/// A module no reviewer answered refuses the bundle, saying which: none configured, or none reachable.
fn a_bundle_no_reviewer_answered_is_refused_with_a_typed_reason(_: &ModuleReview, s: &State) -> bool {
    records(s).all(|(_, record)| {
        let silent = record.heard.iter().any(|one| is(one, Said::Nothing));
        let none = record.heard.contains(&Some(Heard::NoReviewer));
        match &record.verdict {
            Verdict::Refused(why) => (!silent || why.unreachable) && (!none || why.no_reviewer),
            Verdict::Admitted => !silent && !none,
        }
    })
}

/// S-VERIFY-01, S-WORK-07: an admission's end is the starting holder's. The ghost is set from the run's own word for its holder
/// and, since MR-R3-3, from the journaled start too, so a run that takes the new holder's epoch at a crash is seen.
fn an_admission_ends_under_the_holder_that_began_it(_: &ModuleReview, s: &State) -> bool {
    !s.ended_under_another_holder
}

/// With nothing left to do, each proposal has ended: judged, or unknown and refused.
fn at_rest_every_proposal_has_ended(m: &ModuleReview, s: &State) -> bool {
    !m.at_rest(s) || s.proposals.iter().all(|one| matches!(one.standing, Standing::Judged(_) | Standing::Unknown))
}

fn replay_and_readmission_ask_the_reviewer_nothing(_: &ModuleReview, s: &State) -> bool {
    !s.asked_again
}

fn a_replay_comes_to_the_verdict_first_reached(_: &ModuleReview, s: &State) -> bool {
    !s.replay_differed
}

/// A re-admission refuses an admitted bundle only for what the new verifier's steps refuse, never for a review.
fn a_readmission_refuses_only_for_the_new_verifier(_: &ModuleReview, s: &State) -> bool {
    !s.readmission_refused_for_a_review
}

/// R-2, S-EVOLVE-12: a background re-admission under a new verifier refuses what that verifier's steps refuse.
fn a_readmission_refuses_what_the_new_verifiers_steps_refuse(_: &ModuleReview, s: &State) -> bool {
    !s.readmission_admitted_a_step_refusal
}

/// R-3, S-VERIFY-01: a start is journaled unknown, which refuses its proposal, only once the holder that began it is gone, so a
/// running admission is never refused for having no end yet.
fn a_proposal_ends_unknown_only_once_its_holder_changed(_: &ModuleReview, s: &State) -> bool {
    !s.unknown_under_its_own_holder
}

/// MR-R3-1, S-VERIFY-08 and S-VERIFY-01: once this holder's run has an answer of each module, a deadline's silence included, and
/// no ask in flight, it can end with a verdict. Read through `next_state`, as `board-held`'s "no gap" is, so a run that takes a
/// silence for no answer and asks again for ever, which is never at rest and so passes `at_rest_every_proposal_has_ended`, fails
/// here.
fn a_fully_heard_admission_can_end(m: &ModuleReview, s: &State) -> bool {
    s.proposals.iter().enumerate().all(|(p, one)| {
        let Some(attempt) = &one.attempt else { return true };
        let ready = one.standing == Standing::Started(attempt.life)
            && attempt.life == s.life
            && attempt.heard.iter().all(Option::is_some)
            && attempt.asking.iter().all(Option::is_none);
        !ready
            || <ModuleReview as stateright::Model>::next_state(m, s, Step::End(p as u8))
                .is_some_and(|t| matches!(t.proposals[p].standing, Standing::Judged(_)))
    })
}

/// MR-R3-2, S-VERIFY-01: only a start with no end is journaled unknown. A proposal whose admission never began has had no
/// admission run, and a bundle is refused only for a false or unproven claim or a failed step of the install checks.
fn a_proposal_ends_unknown_only_from_a_start(_: &ModuleReview, s: &State) -> bool {
    !s.unknown_with_no_start
}

/// MR-R3-4, S-VERIFY-08 ("each answer is stored ... under the reviewer's version") with decision 157's reading (an answer counts
/// under the reviewer version it was asked of).
fn each_answer_is_stored_under_the_version_it_was_asked_of(_: &ModuleReview, s: &State) -> bool {
    !s.answer_stored_off_its_ask
}

/// Plant round 4, S-VERIFY-08 ("a pass from the configured reviewer on each module"; each answer stored "under the reviewer's
/// version ... and the input hash", which is this bundle's and this module's): what an admission run holds of a module, it
/// asked in that run. A fresh proposal asks again here, as this model reads SPEC (README, "What it found"), so an answer taken
/// from another proposal's record, another bundle's under the same module name included, fails this.
fn an_admission_hears_each_module_itself(_: &ModuleReview, s: &State) -> bool {
    s.proposals.iter().enumerate().all(|(p, one)| {
        one.attempt.as_ref().is_none_or(|attempt| {
            (0..MODULES).all(|m| attempt.heard[m].is_none() || s.asked.contains(&(p as u8, attempt.life, m as u8)))
        })
    })
}

/// Plant round 4, S-VERIFY-08 ("no reviewer configured or reachable refuses it with a typed reason") and S-VERIFY-01 (an
/// unreachable reviewer counts as a failed step), read through `next_state`: an ask in flight can always end at its deadline,
/// and whatever ends it, a pass, a rejection or the deadline's silence, is what the run then holds of that module, under the
/// version asked. A run that drops a silence and asks again for ever is never fully heard, so `a_fully_heard_admission_can_end`
/// and `at_rest_every_proposal_has_ended` can't see it; this can.
fn an_ask_in_flight_ends_with_what_it_heard(m: &ModuleReview, s: &State) -> bool {
    s.proposals.iter().enumerate().all(|(p, one)| {
        let Some(attempt) = &one.attempt else { return true };
        (0..MODULES).all(|module| {
            let Some(version) = attempt.asking[module] else { return true };
            let ends = |said: Said| {
                <ModuleReview as stateright::Model>::next_state(m, s, Step::Answer(p as u8, module as u8, said))
            };
            let deadline_ends_it = !m.has(DEADLINE) || ends(Said::Nothing).is_some();
            deadline_ends_it
                && SAID.iter().all(|said| {
                    ends(*said).is_none_or(|t| {
                        t.proposals[p].attempt.as_ref().is_some_and(|after| after.heard[module] == Some(Heard::Said(*said, version)))
                    })
                })
        })
    })
}

pub fn all() -> Vec<Property<ModuleReview>> {
    vec![
        Property::always("an_admitted_bundle_has_a_pass_on_each_module", an_admitted_bundle_has_a_pass_on_each_module),
        Property::always("no_proposal_the_reviewer_rejected_is_admitted", no_proposal_the_reviewer_rejected_is_admitted),
        Property::always("no_bundle_a_deterministic_step_refused_is_admitted", no_bundle_a_deterministic_step_refused_is_admitted),
        Property::always("a_rejection_goes_back_with_its_reasons", a_rejection_goes_back_with_its_reasons),
        Property::always(
            "a_bundle_no_reviewer_answered_is_refused_with_a_typed_reason",
            a_bundle_no_reviewer_answered_is_refused_with_a_typed_reason,
        ),
        Property::always("an_admission_ends_under_the_holder_that_began_it", an_admission_ends_under_the_holder_that_began_it),
        Property::always("at_rest_every_proposal_has_ended", at_rest_every_proposal_has_ended),
        Property::always("replay_and_readmission_ask_the_reviewer_nothing", replay_and_readmission_ask_the_reviewer_nothing),
        Property::always("a_replay_comes_to_the_verdict_first_reached", a_replay_comes_to_the_verdict_first_reached),
        Property::always("a_readmission_refuses_only_for_the_new_verifier", a_readmission_refuses_only_for_the_new_verifier),
        Property::always(
            "a_readmission_refuses_what_the_new_verifiers_steps_refuse",
            a_readmission_refuses_what_the_new_verifiers_steps_refuse,
        ),
        Property::always("a_proposal_ends_unknown_only_once_its_holder_changed", a_proposal_ends_unknown_only_once_its_holder_changed),
        Property::always("a_fully_heard_admission_can_end", a_fully_heard_admission_can_end),
        Property::always("a_proposal_ends_unknown_only_from_a_start", a_proposal_ends_unknown_only_from_a_start),
        Property::always(
            "each_answer_is_stored_under_the_version_it_was_asked_of",
            each_answer_is_stored_under_the_version_it_was_asked_of,
        ),
        Property::always("an_admission_hears_each_module_itself", an_admission_hears_each_module_itself),
        Property::always("an_ask_in_flight_ends_with_what_it_heard", an_ask_in_flight_ends_with_what_it_heard),
        Property::sometimes("a_bundle_with_modules_is_admitted", |_: &ModuleReview, s: &State| {
            records(s).any(|(_, record)| record.verdict == Verdict::Admitted)
        }),
        Property::sometimes("a_rejection_refuses_a_bundle_its_steps_passed", |_: &ModuleReview, s: &State| {
            records(s).any(|(_, record)| matches!(&record.verdict, Verdict::Refused(why) if !why.step && why.rejected.contains(&true)))
        }),
        Property::sometimes("a_rejection_and_a_silence_go_back_together", |_: &ModuleReview, s: &State| {
            records(s).any(|(_, record)| matches!(&record.verdict, Verdict::Refused(why) if why.unreachable && why.rejected.contains(&true)))
        }),
        Property::sometimes("a_bundle_is_refused_with_no_reviewer_configured", |_: &ModuleReview, s: &State| {
            records(s).any(|(_, record)| matches!(&record.verdict, Verdict::Refused(why) if why.no_reviewer))
        }),
        Property::sometimes("a_pass_on_every_module_of_a_bundle_a_step_refused", |_: &ModuleReview, s: &State| {
            records(s).any(|(_, record)| {
                matches!(&record.verdict, Verdict::Refused(why) if why.step) && record.heard.iter().all(|one| is(one, Said::Pass))
            })
        }),
        Property::sometimes("a_fixed_bundle_is_admitted_after_a_rejection", |_: &ModuleReview, s: &State| {
            let first = s.proposals.iter().position(|one| one.rejection_heard);
            first.is_some_and(|at| {
                s.proposals[at + 1..].iter().any(|one| matches!(&one.standing, Standing::Judged(r) if r.verdict == Verdict::Admitted))
            })
        }),
        // SPEC makes a rejection final for its proposal, so a later proposal of the same bundle is asked afresh here. README.
        Property::sometimes("a_bundle_rejected_once_is_admitted_unchanged_by_a_later_proposal", |_: &ModuleReview, s: &State| {
            s.proposals.iter().enumerate().any(|(at, one)| {
                one.rejection_heard
                    && s.proposals[at + 1..].iter().any(|later| {
                        later.bundle == one.bundle && matches!(&later.standing, Standing::Judged(r) if r.verdict == Verdict::Admitted)
                    })
            })
        }),
        Property::sometimes("an_admission_hears_two_reviewer_versions", |_: &ModuleReview, s: &State| {
            records(s).any(|(_, record)| {
                let versions = record.heard.map(|one| one.and_then(Heard::version));
                versions[0].is_some() && versions[1].is_some() && versions[0] != versions[1]
            })
        }),
        Property::sometimes("a_proposal_ends_unknown_after_its_holder_changed", |_: &ModuleReview, s: &State| {
            s.proposals.iter().any(|one| one.standing == Standing::Unknown)
        }),
        Property::sometimes("a_replaced_holders_run_outlives_its_proposals_unknown_end", |_: &ModuleReview, s: &State| {
            s.proposals.iter().any(|one| one.standing == Standing::Unknown && one.attempt.is_some())
        }),
        Property::sometimes("a_replay_reads_an_answer_stored_under_another_reviewer", |_: &ModuleReview, s: &State| {
            s.replayed_under_another_reviewer
        }),
        Property::sometimes("a_bundle_is_refused_unreachable_with_the_reviewer_gone", |_: &ModuleReview, s: &State| {
            s.reviewer_gone && records(s).any(|(_, record)| matches!(&record.verdict, Verdict::Refused(why) if why.unreachable))
        }),
        Property::sometimes("a_readmission_refuses_for_the_new_verifiers_steps", |_: &ModuleReview, s: &State| {
            records(s).any(|(_, record)| matches!(&record.readmitted, Some((Verdict::Refused(why), _)) if why.step))
        }),
        Property::sometimes("a_readmission_under_another_reviewer_keeps_the_stored_review", |_: &ModuleReview, s: &State| {
            records(s).any(|(_, record)| {
                matches!(&record.readmitted, Some((Verdict::Admitted, configured)) if record.heard.iter().any(|one| one.and_then(Heard::version) != *configured))
            })
        }),
    ]
}
