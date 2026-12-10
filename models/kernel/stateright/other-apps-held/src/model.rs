//! A sender app and a receiver app of one tenant, one message, and what the tenant's platform log and the receiver's bundle can do around it. The
//! sender's holder reads the platform log at a position and refuses a send to an app deleted or with no bundle. The receiver checks it against what
//! it serves when it lands, refuses an action it doesn't publish whatever its policy says, decides it through its own authorizer, and dedupes it in its own
//! commit. Copies can repeat and land late. A message's outcome goes back to the sender, unless the sender is gone.

use small::{Rule, Small};
use stateright::{Model, Property};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Outcome {
    Applied,
    Refused,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Why {
    NotPublished,
    NotItsShape,
    ItsPolicy,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    /// What the tenant's log says of the receiver.
    pub receiver_has_a_bundle: bool,
    pub receiver_deleted: bool,
    pub sender_deleted: bool,
    /// A later version of the receiver stopped publishing the action, or changed its shape.
    pub receiver_publishes: bool,
    pub receiver_shape_fits: bool,
    pub receiver_policy_permits: bool,
    /// A commit of the sender holds the message.
    pub committed: bool,
    pub sent_copies: u8,
    pub on_the_wire: u8,
    /// What the receiver's log says of the message, by its key.
    pub decided: Option<Outcome>,
    pub applications: u8,
    pub why_refused: Option<Why>,
    /// What the sender's log says: refused at its authorizer, or the answer it heard.
    pub refused_at_the_sender: bool,
    pub sender_position_read: Option<u8>,
    pub outcome_in_the_sender: Option<Outcome>,
    /// Counted, since it has nowhere to go: the sender is gone.
    pub outcome_dropped_and_counted: bool,
    pub answer_on_the_wire: bool,
    pub tenant_log: u8,
    pub changes: u8,
    /// Ghost: what the tenant's log showed of the receiver at each of its positions, gone (deleted or with no bundle) or not, appended
    /// where an entry is appended to that log (S-WORK-06, S-LOG-11: the sender's refusal names "the position it read").
    pub receiver_gone_at: Vec<bool>,
    /// Ghost: a copy left while its sender was deleted, set where a copy leaves (S-WORK-06's default: only what a deleted app
    /// "already sent still lands").
    pub sent_after_the_sender_was_deleted: bool,
    /// Ghost: whether the receiver published the action when it last decided the message, set where it decides (S-WORK-06: it
    /// "refuses an action it does not publish whatever its policy says").
    pub unpublished_when_decided: bool,
    /// Ghost: a copy left while the tenant's log showed its receiver gone or with no bundle.
    pub sent_to_a_gone_app: bool,
    /// Ghost: the receiver applied a thing it doesn't publish or can't read, whatever its authorizer said.
    pub applied_past_its_schema: bool,
    /// Ghost: a person's authority reached the receiver past its own authorizer.
    pub applied_without_authorization: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Commit,
    SenderReadsAndSends,
    RefuseAtTheSender,
    Land,
    Answer,
    ReceiverChanges(u8),
    DeleteReceiver,
    DeleteSender,
    GiveReceiverItsBundle,
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub changes: u8,
    pub copies: u8,
    pub starts_with_a_bundle: bool,
    pub deletes: bool,
    /// The receiver's policy refuses at first, and a later version lets it through.
    pub starts_refusing: bool,
}

#[derive(Clone, Debug)]
pub struct OtherApps {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "the_sender_refuses_what_its_platform_log_says_cant_land",
        entry: "S-WORK-06",
        says: "the sender's holder refuses a message to an app the tenant's log shows deleted or with no bundle, naming the position it read",
        breaks: &["a_send_to_a_gone_app_is_refused_at_the_sender"],
        size: "gone",
    },
    Rule {
        name: "only_what_it_publishes",
        entry: "S-WORK-06",
        says: "the receiver refuses an action it doesn't publish, whatever its policy says",
        breaks: &["what_is_applied_was_published_and_fits"],
        size: "default",
    },
    Rule {
        name: "checked_against_what_it_serves_now",
        entry: "S-WORK-06, S-EVOLVE-06",
        says: "the receiver checks a message against its served input schema at delivery, since a deploy can race the pin",
        breaks: &["what_is_applied_was_published_and_fits"],
        size: "default",
    },
    Rule {
        name: "authorized_by_the_receiver",
        entry: "S-WORK-06, S-TENANT-07",
        says: "a message commits in the receiver only through the receiver's own authorizer",
        breaks: &["applied_messages_are_authorized_by_the_receiver"],
        size: "changed-mind",
    },
    Rule {
        name: "deduped_in_its_own_commit",
        entry: "S-WORK-06, S-WORK-05",
        says: "a key is decided once in the receiver, a refusal included, so a late copy answers from its entry",
        breaks: &["a_message_applies_at_most_once"],
        size: "default",
    },
    Rule {
        name: "a_refusal_commits_too",
        entry: "S-WORK-05, S-WORK-06",
        says: "a refusal is committed, so a late copy of a refused message can't apply",
        breaks: &["a_refused_message_never_applies_after"],
        size: "changed-mind",
    },
    Rule {
        name: "an_outcome_with_no_sender_is_counted",
        entry: "S-WORK-06's default",
        says: "a message a deleted app already sent still lands, and its outcome is dropped and counted",
        breaks: &["no_outcome_is_lost_uncounted"],
        size: "gone",
    },
    Rule {
        name: "only_a_commit_sends",
        entry: "S-WORK-05, S-WORK-06",
        says: "a message leaves only from a commit that holds it",
        breaks: &["no_message_lands_with_no_commit_behind_it"],
        size: "default",
    },
];

impl OtherApps {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    pub fn at_rest(&self, s: &State) -> bool {
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps
            .into_iter()
            .filter(|step| matches!(step, Step::SenderReadsAndSends | Step::RefuseAtTheSender | Step::Land | Step::Answer))
            .all(|step| self.next_state(s, step).is_none_or(|t| t == *s))
    }
}

impl Model for OtherApps {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State {
            receiver_has_a_bundle: self.size.starts_with_a_bundle,
            receiver_deleted: false,
            sender_deleted: false,
            receiver_publishes: true,
            receiver_shape_fits: true,
            receiver_policy_permits: !self.size.starts_refusing,
            committed: false,
            sent_copies: 0,
            on_the_wire: 0,
            decided: None,
            applications: 0,
            why_refused: None,
            refused_at_the_sender: false,
            sender_position_read: None,
            outcome_in_the_sender: None,
            outcome_dropped_and_counted: false,
            answer_on_the_wire: false,
            tenant_log: 0,
            changes: 0,
            receiver_gone_at: vec![!self.size.starts_with_a_bundle],
            sent_after_the_sender_was_deleted: false,
            unpublished_when_decided: false,
            sent_to_a_gone_app: false,
            applied_past_its_schema: false,
            applied_without_authorization: false,
        }]
    }

    fn actions(&self, _: &State, steps: &mut Vec<Step>) {
        steps.extend([Step::Commit, Step::SenderReadsAndSends, Step::RefuseAtTheSender, Step::Land, Step::Answer]);
        for change in 0..3 {
            steps.push(Step::ReceiverChanges(change));
        }
        steps.extend([Step::DeleteReceiver, Step::DeleteSender, Step::GiveReceiverItsBundle]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            Step::Commit => {
                if s.committed || s.sender_deleted {
                    return None;
                }
                next.committed = true;
            }
            Step::SenderReadsAndSends => {
                let may_send = s.committed || !self.has("only_a_commit_sends");
                let can_land = (s.receiver_has_a_bundle && !s.receiver_deleted) || !self.has("the_sender_refuses_what_its_platform_log_says_cant_land");
                if !may_send || !can_land || s.sender_deleted || s.refused_at_the_sender || s.outcome_in_the_sender.is_some() || s.sent_copies >= self.size.copies {
                    return None;
                }
                next.sent_to_a_gone_app |= !s.receiver_has_a_bundle || s.receiver_deleted;
                next.sent_after_the_sender_was_deleted |= s.sender_deleted;
                next.sent_copies += 1;
                next.on_the_wire += 1;
                next.sender_position_read = Some(s.tenant_log);
            }
            Step::RefuseAtTheSender => {
                if !s.committed || s.sender_deleted || s.refused_at_the_sender || s.outcome_in_the_sender.is_some() || (s.receiver_has_a_bundle && !s.receiver_deleted) {
                    return None;
                }
                next.refused_at_the_sender = true;
                next.sender_position_read = Some(s.tenant_log);
            }
            // A copy lands. A deleted receiver has no holder that can read it, so it decides nothing.
            Step::Land => {
                if s.on_the_wire == 0 {
                    return None;
                }
                next.on_the_wire -= 1;
                if s.receiver_deleted || !s.receiver_has_a_bundle {
                    return Some(next);
                }
                if s.decided.is_some() && self.has("deduped_in_its_own_commit") {
                    next.answer_on_the_wire = true;
                    return Some(next);
                }
                next.unpublished_when_decided = !s.receiver_publishes;
                let why = if !s.receiver_publishes && self.has("only_what_it_publishes") {
                    Some(Why::NotPublished)
                } else if !s.receiver_shape_fits && self.has("checked_against_what_it_serves_now") {
                    Some(Why::NotItsShape)
                } else if !s.receiver_policy_permits && self.has("authorized_by_the_receiver") {
                    Some(Why::ItsPolicy)
                } else {
                    None
                };
                match why {
                    Some(why) => {
                        if self.has("a_refusal_commits_too") {
                            next.decided = Some(Outcome::Refused);
                            next.why_refused = Some(why);
                        } else {
                            next.why_refused = Some(why);
                        }
                    }
                    None => {
                        next.decided = Some(Outcome::Applied);
                        next.applications += 1;
                        next.applied_past_its_schema |= !s.receiver_publishes || !s.receiver_shape_fits;
                        next.applied_without_authorization |= !s.receiver_policy_permits;
                    }
                }
                next.answer_on_the_wire = true;
            }
            // Its typed outcome goes back, and is journaled by the sender, or counted if the sender has gone.
            Step::Answer => {
                if !s.answer_on_the_wire {
                    return None;
                }
                next.answer_on_the_wire = false;
                let heard = s.decided.unwrap_or(Outcome::Refused);
                if s.sender_deleted {
                    next.outcome_dropped_and_counted = self.has("an_outcome_with_no_sender_is_counted");
                } else if s.outcome_in_the_sender.is_none() {
                    next.outcome_in_the_sender = Some(heard);
                }
            }
            Step::ReceiverChanges(change) => {
                if s.changes >= self.size.changes || s.receiver_deleted {
                    return None;
                }
                next.changes += 1;
                match change {
                    0 => next.receiver_publishes = false,
                    1 => next.receiver_shape_fits = false,
                    _ => next.receiver_policy_permits = self.size.starts_refusing,
                }
                if next == *s {
                    return None;
                }
                next.changes = s.changes + 1;
            }
            Step::DeleteReceiver => {
                if s.receiver_deleted || !self.size.deletes {
                    return None;
                }
                next.receiver_deleted = true;
                next.tenant_log += 1;
            }
            Step::DeleteSender => {
                if s.sender_deleted || !self.size.deletes {
                    return None;
                }
                next.sender_deleted = true;
                next.tenant_log += 1;
            }
            Step::GiveReceiverItsBundle => {
                if s.receiver_has_a_bundle || s.receiver_deleted {
                    return None;
                }
                next.receiver_has_a_bundle = true;
                next.tenant_log += 1;
            }
        }
        if next.tenant_log > s.tenant_log {
            next.receiver_gone_at.push(!next.receiver_has_a_bundle || next.receiver_deleted);
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for OtherApps {
    fn title() -> &'static str {
        "other-apps-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size { name: size.into(), changes: 1, copies: 2, starts_with_a_bundle: true, deletes: false, starts_refusing: false };
        let mut chosen = match size {
            "default" => base,
            "gone" => Size { changes: 0, starts_with_a_bundle: false, deletes: true, ..base },
            "all" => Size { changes: 1, starts_with_a_bundle: false, deletes: true, ..base },
            "changed-mind" => Size { starts_refusing: true, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "CHANGES" => chosen.changes = number,
                "COPIES" => chosen.copies = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "one message between two apps, size {} (CHANGES {}, COPIES {}, A_FIRST_BUNDLE {}, DELETES {}){}",
            c.name,
            c.changes,
            c.copies,
            c.starts_with_a_bundle,
            c.deletes,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
