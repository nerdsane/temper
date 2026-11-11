//! One app's control actor taking proposals of a bundle with two modules, one proposal at a time. Its holder runs admission as an
//! outside attempt (S-VERIFY-01) that asks the configured reviewer about each module, and the reviewer passes, rejects or says
//! nothing. An operator can configure a reviewer and change its version, the holder can be replaced while an admission runs, an
//! owner or an agent can approve a refused proposal, anyone can replay a verdict, and after a verifier change each admitted
//! bundle is re-admitted in the background. `docs/MODELS.md` said S-VERIFY-08 had no model: this is it.
//!
//! `module-review-held` is `../module-review` with what the second plant round found it doesn't read (R-1 to R-3): a reviewer
//! that goes for good, after which only the deadline answers; a size where the new verifier's steps refuse what the old passed,
//! and a re-admission held to them; and a start journaled unknown only once its holder changed. Its other logic is that model's.

use small::{Rule, Small};
use stateright::{Model, Property};

pub const MODULES: usize = 2;

/// What the reviewer says to one ask.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Said {
    Pass,
    /// A rejection, with its reasons.
    Reject,
    /// No answer by the deadline: the reviewer is not reachable.
    Nothing,
}

pub const SAID: [Said; 3] = [Said::Pass, Said::Reject, Said::Nothing];

/// What admission heard of one module, as its verdict record stores it: under the reviewer's version, and the input hash, which is
/// the bundle's and the module's.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Heard {
    Said(Said, u8),
    /// No reviewer was configured when admission asked.
    NoReviewer,
}

impl Heard {
    pub fn version(self) -> Option<u8> {
        match self {
            Heard::Said(_, version) => Some(version),
            Heard::NoReviewer => None,
        }
    }
}

/// Why a proposal was refused, each reason typed and each told to the proposer.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Reasons {
    /// A deterministic step refused it: a parse, a rule's verdict, a module's proof or build.
    pub step: bool,
    /// Each module the reviewer rejected, whose reasons go back with the refusal.
    pub rejected: [bool; MODULES],
    pub no_reviewer: bool,
    pub unreachable: bool,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub enum Verdict {
    Admitted,
    Refused(Reasons),
}

/// Admission's end, journaled: its verdict record, with what it heard of each module and the verifier it ran under.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Record {
    pub verdict: Verdict,
    pub heard: [Option<Heard>; MODULES],
    pub verifier: u8,
    /// An owner's or an agent's approval, bound to the bundle's hash, took a refusal for an admission.
    pub approved: bool,
    /// The background re-admission after a verifier change: its verdict, and the reviewer configured when it ran.
    pub readmitted: Option<(Verdict, Option<u8>)>,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub enum Standing {
    /// The control actor committed it, and admission hasn't begun.
    Proposed,
    /// Admission's start is journaled, under this life of the holder, and its end isn't.
    Started(u8),
    Judged(Record),
    /// A later holder found a start with no end and journaled it unknown, which refuses the proposal.
    Unknown,
}

/// The admission run, a node-local task. A replaced holder's task can run on, asking and hearing, until it dies with its node.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Attempt {
    pub life: u8,
    /// Each module's ask in flight, to the reviewer at this version.
    pub asking: [Option<u8>; MODULES],
    pub heard: [Option<Heard>; MODULES],
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Proposal {
    pub bundle: u8,
    pub standing: Standing,
    pub attempt: Option<Attempt>,
    /// Ghost: a rejection reached this proposal's admission, whatever came after.
    pub rejection_heard: bool,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    pub proposals: Vec<Proposal>,
    /// The configured reviewer's version, if one is configured.
    pub reviewer: Option<u8>,
    pub reviewer_changes: u8,
    pub verifier: u8,
    pub life: u8,
    pub crashes: u8,
    /// Ghost: an admission's end was journaled under a holder other than the one that began it.
    pub ended_under_another_holder: bool,
    /// Ghost: a replay or a re-admission asked the reviewer.
    pub asked_again: bool,
    /// Ghost: a replay came to another verdict than the record's.
    pub replay_differed: bool,
    /// Ghost: a re-admission refused a bundle the new verifier's steps passed.
    pub readmission_refused_for_a_review: bool,
    /// Ghost, for a witness: a replay read an answer stored under another reviewer than the one configured.
    pub replayed_under_another_reviewer: bool,
    /// The configured reviewer can no longer be reached, for good: only the deadline answers an ask (R-1).
    pub reviewer_gone: bool,
    /// Ghost: a start was journaled unknown while the holder that began it still ran (R-3).
    pub unknown_under_its_own_holder: bool,
    /// Ghost: a re-admission admitted a bundle the new verifier's steps refuse (R-2).
    pub readmission_admitted_a_step_refusal: bool,
    /// Ghost: a proposal whose admission never began was journaled unknown (MR-R3-2).
    pub unknown_with_no_start: bool,
    /// Ghost: an answer was stored under another reviewer version than the one its ask went to (MR-R3-4).
    pub answer_stored_off_its_ask: bool,
    /// Ghost (plant round 4): each ask an admission run made, as its proposal, the holder's life the run began under, and the
    /// module, so what a run holds can be read against what it asked.
    pub asked: Vec<(u8, u8, u8)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// A proposer proposes this bundle: a move of the control actor.
    Propose(u8),
    Begin(u8),
    Ask(u8, u8),
    Answer(u8, u8, Said),
    End(u8),
    EndsUnknown(u8),
    /// A replaced holder's node dies, with the task that ran this admission.
    TaskDies(u8),
    /// The holder is replaced: a crash, or a lease lost.
    Crash,
    /// An operator configures a reviewer, or a new version of it.
    NewReviewer,
    /// A verifier changes, so each admitted bundle is re-admitted in the background (S-EVOLVE-12).
    NewVerifier,
    /// The configured reviewer stops answering for good, whatever version is configured after (R-1).
    ReviewerGone,
    /// An owner's or an agent's approval of a refused proposal, bound to its bundle's hash.
    Approve(u8),
    /// Anyone replays a verdict. What the reviewer would say if asked afresh, for each module.
    Replay(u8, [Said; MODULES]),
    Readmit(u8, [Said; MODULES]),
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    /// Whether each bundle passes the deterministic steps, under verifier 0 and under verifier 1.
    pub steps_pass: Vec<[bool; 2]>,
    pub proposals: u8,
    pub crashes: u8,
    /// The reviewer at the start: none configured, or version 0.
    pub starts: Vec<Option<u8>>,
    pub reviewer_changes: u8,
    pub verifier_changes: u8,
    /// How many times the reviewer can go for good: 0 or 1.
    pub reviewer_goes: u8,
}

#[derive(Clone, Debug)]
pub struct ModuleReview {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "admission_waits_for_every_modules_answer",
        entry: "S-VERIFY-08",
        says: "admission ends only once the reviewer has answered, or failed to answer, on every module, so a partial review never reads as clean",
        breaks: &["an_admitted_bundle_has_a_pass_on_each_module"],
        size: "default",
    },
    Rule {
        name: "a_rejection_is_final_for_its_proposal",
        entry: "S-VERIFY-08",
        says: "a module the reviewer rejected is not asked again in that proposal",
        breaks: &["no_proposal_the_reviewer_rejected_is_admitted"],
        size: "default",
    },
    Rule {
        name: "no_approval_passes_a_rejection",
        entry: "S-VERIFY-08",
        says: "an owner's or an agent's approval of a refused proposal admits nothing",
        breaks: &["no_proposal_the_reviewer_rejected_is_admitted", "an_admitted_bundle_has_a_pass_on_each_module"],
        size: "default",
    },
    Rule {
        name: "a_rejection_refuses_with_its_reasons",
        entry: "S-VERIFY-08",
        says: "a refusal names each module the reviewer rejected, with its reasons, whatever else refused it",
        breaks: &["a_rejection_goes_back_with_its_reasons"],
        size: "default",
    },
    Rule {
        name: "no_reviewer_refuses_with_a_typed_reason",
        entry: "S-VERIFY-08, S-VERIFY-01",
        says: "a module no configured reviewer answered refuses the bundle, saying none was configured or none answered",
        breaks: &["a_bundle_no_reviewer_answered_is_refused_with_a_typed_reason", "an_admitted_bundle_has_a_pass_on_each_module"],
        size: "default",
    },
    Rule {
        name: "a_pass_never_admits_what_a_step_refused",
        entry: "S-VERIFY-08",
        says: "the verdict refuses what a deterministic step refused, whatever the reviewer said",
        breaks: &["no_bundle_a_deterministic_step_refused_is_admitted"],
        size: "default",
    },
    Rule {
        name: "replay_and_readmission_read_the_stored_answers",
        entry: "S-VERIFY-08, S-EVOLVE-12",
        says: "a replay and a background re-admission take each module's answer from the verdict record, and ask nothing",
        breaks: &[
            "a_replay_comes_to_the_verdict_first_reached",
            "a_readmission_refuses_only_for_the_new_verifier",
            "replay_and_readmission_ask_the_reviewer_nothing",
        ],
        size: "default",
    },
    Rule {
        name: "a_stored_answer_stands_whatever_reviewer_is_configured",
        entry: "S-VERIFY-08, S-EVOLVE-12",
        says: "a stored answer is read whichever reviewer version is configured now, so a new reviewer asks nothing again",
        breaks: &[
            "a_replay_comes_to_the_verdict_first_reached",
            "a_readmission_refuses_only_for_the_new_verifier",
            "replay_and_readmission_ask_the_reviewer_nothing",
        ],
        size: "default",
    },
    Rule {
        name: "a_start_with_no_end_ends_unknown",
        entry: "S-VERIFY-01, S-WORK-07",
        says: "a later holder journals a start with no end unknown, which refuses the proposal, and refuses the end of the run it replaced",
        breaks: &["an_admission_ends_under_the_holder_that_began_it", "at_rest_every_proposal_has_ended"],
        size: "default",
    },
    Rule {
        name: "an_ask_ends_at_its_deadline",
        entry: "S-VERIFY-08",
        says: "an ask the reviewer doesn't answer ends at its deadline with nothing heard, so a reviewer gone for good still lets admission end",
        breaks: &["at_rest_every_proposal_has_ended"],
        size: "default",
    },
    Rule {
        name: "a_readmission_runs_the_new_verifiers_steps",
        entry: "S-EVOLVE-12, S-VERIFY-08",
        says: "a background re-admission after a verifier change judges the bundle by the new verifier's steps, not the verdict first reached",
        breaks: &["a_readmission_refuses_what_the_new_verifiers_steps_refuse"],
        size: "new-verifier-refuses",
    },
    Rule {
        name: "only_a_later_holder_ends_a_start_unknown",
        entry: "S-VERIFY-01",
        says: "a start with no end is journaled unknown only by a holder after the one that began it, never while that one still runs",
        breaks: &["a_proposal_ends_unknown_only_once_its_holder_changed"],
        size: "default",
    },
];

pub const WAITS: &str = "admission_waits_for_every_modules_answer";
pub const FINAL: &str = "a_rejection_is_final_for_its_proposal";
pub const APPROVAL: &str = "no_approval_passes_a_rejection";
pub const REASONS: &str = "a_rejection_refuses_with_its_reasons";
pub const NO_REVIEWER: &str = "no_reviewer_refuses_with_a_typed_reason";
pub const STEPS: &str = "a_pass_never_admits_what_a_step_refused";
pub const STORED: &str = "replay_and_readmission_read_the_stored_answers";
pub const ANY_VERSION: &str = "a_stored_answer_stands_whatever_reviewer_is_configured";
pub const UNKNOWN: &str = "a_start_with_no_end_ends_unknown";
pub const DEADLINE: &str = "an_ask_ends_at_its_deadline";
pub const NEW_STEPS: &str = "a_readmission_runs_the_new_verifiers_steps";
pub const LATER: &str = "only_a_later_holder_ends_a_start_unknown";

impl ModuleReview {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    pub fn steps_pass(&self, bundle: u8, verifier: u8) -> bool {
        self.size.steps_pass[bundle as usize][verifier as usize]
    }

    /// The verdict on a bundle, from the deterministic steps under this verifier and what was heard of each module.
    pub fn verdict(&self, bundle: u8, verifier: u8, heard: &[Option<Heard>; MODULES]) -> Verdict {
        let mut why = Reasons { step: self.has(STEPS) && !self.steps_pass(bundle, verifier), ..Reasons::default() };
        for (module, one) in heard.iter().enumerate() {
            match one {
                Some(Heard::Said(Said::Pass, _)) | None => {}
                Some(Heard::Said(Said::Reject, _)) => why.rejected[module] = true,
                Some(Heard::Said(Said::Nothing, _)) => why.unreachable |= self.has(NO_REVIEWER),
                Some(Heard::NoReviewer) => why.no_reviewer |= self.has(NO_REVIEWER),
            }
        }
        // Without the rule, the first other reason heard is all a refusal says.
        if !self.has(REASONS) && (why.step || why.unreachable || why.no_reviewer) {
            why.rejected = [false; MODULES];
        }
        if why == Reasons::default() { Verdict::Admitted } else { Verdict::Refused(why) }
    }

    /// Whether a replay or a re-admission takes this stored answer, with this reviewer configured.
    pub fn reads(&self, stored: Option<Heard>, configured: Option<u8>) -> bool {
        stored.is_some_and(|one| self.has(STORED) && (self.has(ANY_VERSION) || one.version() == configured))
    }

    /// What a replay or a re-admission comes to of each module: the stored answer, or one asked afresh.
    fn answers(&self, s: &State, stored: &[Option<Heard>; MODULES], fresh: [Said; MODULES]) -> ([Option<Heard>; MODULES], bool) {
        let mut asked = false;
        let mut out = *stored;
        for module in 0..MODULES {
            if !self.reads(stored[module], s.reviewer) {
                asked = true;
                out[module] = Some(s.reviewer.map_or(Heard::NoReviewer, |version| Heard::Said(fresh[module], version)));
            }
        }
        (out, asked)
    }

    fn asks_afresh(&self, s: &State, stored: &[Option<Heard>; MODULES]) -> bool {
        stored.iter().any(|one| !self.reads(*one, s.reviewer))
    }

    /// Whether a proposal stands admitted: by its own verdict or, without its rule, by an approval.
    pub fn admitted(record: &Record) -> bool {
        record.verdict == Verdict::Admitted || record.approved
    }

    /// With nothing left for the kernel or the reviewer to do on any proposal, whatever the operator, a proposer or a crash does next.
    pub fn at_rest(&self, s: &State) -> bool {
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps
            .into_iter()
            .filter(|step| matches!(step, Step::Begin(_) | Step::Ask(..) | Step::Answer(..) | Step::End(_) | Step::EndsUnknown(_)))
            .all(|step| self.next_state(s, step).is_none_or(|t| t == *s))
    }
}

impl ModuleReview {
    /// The ask ghost keeps only the asks of runs still going, so it adds no state once a run has ended or died.
    fn forget_ended_asks(next: &mut State) {
        let proposals = &next.proposals;
        next.asked.retain(|(q, life, _)| proposals[*q as usize].attempt.as_ref().is_some_and(|a| a.life == *life));
    }
}

impl Model for ModuleReview {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        let at = |reviewer| State {
            proposals: vec![],
            reviewer,
            reviewer_changes: 0,
            verifier: 0,
            life: 0,
            crashes: 0,
            ended_under_another_holder: false,
            asked_again: false,
            replay_differed: false,
            readmission_refused_for_a_review: false,
            replayed_under_another_reviewer: false,
            reviewer_gone: false,
            unknown_under_its_own_holder: false,
            readmission_admitted_a_step_refusal: false,
            unknown_with_no_start: false,
            answer_stored_off_its_ask: false,
            asked: vec![],
        };
        self.size.starts.iter().map(|reviewer| at(*reviewer)).collect()
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        for bundle in 0..self.size.steps_pass.len() as u8 {
            steps.push(Step::Propose(bundle));
        }
        for (index, proposal) in s.proposals.iter().enumerate() {
            let p = index as u8;
            steps.extend([Step::Begin(p), Step::End(p), Step::EndsUnknown(p), Step::TaskDies(p), Step::Approve(p)]);
            for module in 0..MODULES as u8 {
                steps.push(Step::Ask(p, module));
                steps.extend(SAID.map(|said| Step::Answer(p, module, said)));
            }
            if let Standing::Judged(record) = &proposal.standing {
                let choices = || -> Vec<[Said; MODULES]> {
                    if self.asks_afresh(s, &record.heard) {
                        SAID.iter().flat_map(|one| SAID.map(|other| [*one, other])).collect()
                    } else {
                        vec![[Said::Pass; MODULES]]
                    }
                };
                steps.extend(choices().into_iter().map(|fresh| Step::Replay(p, fresh)));
                if record.verdict == Verdict::Admitted && record.verifier < s.verifier && record.readmitted.is_none() {
                    steps.extend(choices().into_iter().map(|fresh| Step::Readmit(p, fresh)));
                }
            }
        }
        steps.extend([Step::Crash, Step::NewReviewer, Step::NewVerifier, Step::ReviewerGone]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            Step::Propose(bundle) => {
                let all_ended = s.proposals.iter().all(|one| matches!(one.standing, Standing::Judged(_) | Standing::Unknown));
                if s.proposals.len() as u8 >= self.size.proposals || !all_ended {
                    return None;
                }
                next.proposals.push(Proposal { bundle, standing: Standing::Proposed, attempt: None, rejection_heard: false });
            }
            Step::Begin(p) => {
                let proposal = &mut next.proposals[p as usize];
                if proposal.standing != Standing::Proposed {
                    return None;
                }
                proposal.standing = Standing::Started(s.life);
                proposal.attempt = Some(Attempt { life: s.life, asking: [None; MODULES], heard: [None; MODULES] });
            }
            Step::Ask(p, module) => {
                let attempt = next.proposals[p as usize].attempt.as_mut()?;
                let m = module as usize;
                let again = matches!(attempt.heard[m], Some(Heard::Said(Said::Reject, _))) && !self.has(FINAL);
                if attempt.asking[m].is_some() || (attempt.heard[m].is_some() && !again) {
                    return None;
                }
                let this_ask = (p, attempt.life, module);
                match s.reviewer {
                    None => attempt.heard[m] = Some(Heard::NoReviewer),
                    Some(version) => {
                        attempt.heard[m] = None;
                        attempt.asking[m] = Some(version);
                    }
                }
                if !next.asked.contains(&this_ask) {
                    next.asked.push(this_ask);
                    next.asked.sort();
                }
            }
            Step::Answer(p, module, said) => {
                // Once the reviewer has gone, only the deadline answers; without its rule, the deadline never does.
                if (s.reviewer_gone && said != Said::Nothing) || (said == Said::Nothing && !self.has(DEADLINE)) {
                    return None;
                }
                let proposal = &mut next.proposals[p as usize];
                let attempt = proposal.attempt.as_mut()?;
                let version = attempt.asking[module as usize].take()?;
                attempt.heard[module as usize] = Some(Heard::Said(said, version));
                // The ghost reads what was stored against the version the ask went to, so a step that stores an answer under
                // any other version (the one configured when it was heard, say) is seen here (MR-R3-4).
                next.answer_stored_off_its_ask |= attempt.heard[module as usize] != Some(Heard::Said(said, version));
                proposal.rejection_heard |= said == Said::Reject;
            }
            Step::End(p) => {
                let proposal = &mut next.proposals[p as usize];
                let attempt = proposal.attempt.clone()?;
                let waiting = attempt.heard.iter().any(Option::is_none);
                if waiting && self.has(WAITS) {
                    return None;
                }
                let replaced = attempt.life != s.life;
                if !matches!(proposal.standing, Standing::Started(_)) || (replaced && self.has(UNKNOWN)) {
                    // The end of a run whose holder is gone, or whose proposal already ended, is refused, and the task ends.
                    proposal.attempt = None;
                    Self::forget_ended_asks(&mut next);
                    return Some(next);
                }
                // The journal's word for the holder that began it, beside the run's own (MR-R3-3): a run that takes the new
                // holder's epoch at a crash says it is the new holder's, but its journaled start still names the old one.
                let started_under_another = matches!(proposal.standing, Standing::Started(life) if life != s.life);
                proposal.attempt = None;
                proposal.standing = Standing::Judged(Record {
                    verdict: self.verdict(proposal.bundle, s.verifier, &attempt.heard),
                    heard: attempt.heard,
                    verifier: s.verifier,
                    approved: false,
                    readmitted: None,
                });
                next.ended_under_another_holder |= replaced || started_under_another;
            }
            Step::EndsUnknown(p) => {
                let proposal = &mut next.proposals[p as usize];
                let Standing::Started(life) = proposal.standing else { return None };
                if (life == s.life && self.has(LATER)) || !self.has(UNKNOWN) {
                    return None;
                }
                proposal.standing = Standing::Unknown;
                next.unknown_under_its_own_holder |= life == s.life;
                next.unknown_with_no_start |= s.proposals[p as usize].standing == Standing::Proposed;
            }
            Step::TaskDies(p) => {
                let proposal = &mut next.proposals[p as usize];
                if proposal.attempt.as_ref()?.life == s.life {
                    return None;
                }
                proposal.attempt = None;
            }
            Step::Crash => {
                if s.crashes >= self.size.crashes {
                    return None;
                }
                next.crashes += 1;
                next.life += 1;
            }
            Step::NewReviewer => {
                if s.reviewer_changes >= self.size.reviewer_changes {
                    return None;
                }
                next.reviewer_changes += 1;
                next.reviewer = Some(s.reviewer.map_or(0, |version| version + 1));
            }
            Step::ReviewerGone => {
                if s.reviewer_gone || self.size.reviewer_goes == 0 {
                    return None;
                }
                next.reviewer_gone = true;
            }
            Step::NewVerifier => {
                if s.verifier >= self.size.verifier_changes {
                    return None;
                }
                next.verifier += 1;
            }
            Step::Approve(p) => {
                let Standing::Judged(record) = &mut next.proposals[p as usize].standing else { return None };
                let Verdict::Refused(why) = &record.verdict else { return None };
                if why.step || record.approved || self.has(APPROVAL) {
                    return None;
                }
                record.approved = true;
            }
            Step::Replay(p, fresh) => {
                let proposal = &s.proposals[p as usize];
                let Standing::Judged(record) = &proposal.standing else { return None };
                let (heard, asked) = self.answers(s, &record.heard, fresh);
                next.asked_again |= asked;
                next.replay_differed |= self.verdict(proposal.bundle, record.verifier, &heard) != record.verdict;
                next.replayed_under_another_reviewer |=
                    record.heard.iter().any(|one| self.reads(*one, s.reviewer) && one.and_then(Heard::version) != s.reviewer);
            }
            Step::Readmit(p, fresh) => {
                let proposal = &mut next.proposals[p as usize];
                let Standing::Judged(record) = &mut proposal.standing else { return None };
                if record.verdict != Verdict::Admitted || record.verifier >= s.verifier || record.readmitted.is_some() {
                    return None;
                }
                let (heard, asked) = self.answers(s, &record.heard, fresh);
                let under = if self.has(NEW_STEPS) { s.verifier } else { record.verifier };
                let verdict = self.verdict(proposal.bundle, under, &heard);
                let for_a_review = verdict != Verdict::Admitted && self.steps_pass(proposal.bundle, s.verifier);
                let admitted_a_step_refusal = verdict == Verdict::Admitted && !self.steps_pass(proposal.bundle, s.verifier);
                record.readmitted = Some((verdict, s.reviewer));
                next.asked_again |= asked;
                next.readmission_refused_for_a_review |= for_a_review;
                next.readmission_admitted_a_step_refusal |= admitted_a_step_refusal;
            }
        }
        Self::forget_ended_asks(&mut next);
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for ModuleReview {
    fn title() -> &'static str {
        "module-review-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size {
            name: size.into(),
            steps_pass: vec![[true, true], [false, false]],
            proposals: 2,
            crashes: 1,
            starts: vec![None, Some(0)],
            reviewer_changes: 1,
            verifier_changes: 1,
            reviewer_goes: 1,
        };
        let mut chosen = match size {
            "default" => base,
            // One proposal, so what a crash, a new reviewer and a new verifier do to one admission.
            "one" => Size { proposals: 1, ..base },
            // Two new reviewers and no crash: answers stored under three versions.
            "two-reviewers" => Size { crashes: 0, reviewer_changes: 2, ..base },
            // Three proposals with a reviewer configured from the start and nothing changing: a fix after a fix.
            "three" => Size { proposals: 3, crashes: 0, starts: vec![Some(0)], reviewer_changes: 0, verifier_changes: 0, ..base },
            // The new verifier's steps refuse the bundle the old one passed, so a re-admission has something to refuse (R-2).
            "new-verifier-refuses" => Size { steps_pass: vec![[true, false], [false, false]], ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "PROPOSALS" => chosen.proposals = number,
                "CRASHES" => chosen.crashes = number,
                "REVIEWER_CHANGES" => chosen.reviewer_changes = number,
                "REVIEWER_GOES" => chosen.reviewer_goes = number.min(1),
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        format!(
            "one control actor, {MODULES} modules a bundle, size {} (STEPS_PASS {:?}, PROPOSALS {}, CRASHES {}, REVIEWER_STARTS {:?}, REVIEWER_CHANGES {}, VERIFIER_CHANGES {}, REVIEWER_GOES {}){}",
            self.size.name,
            self.size.steps_pass,
            self.size.proposals,
            self.size.crashes,
            self.size.starts,
            self.size.reviewer_changes,
            self.size.verifier_changes,
            self.size.reviewer_goes,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
