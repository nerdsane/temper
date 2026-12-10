//! One actor holding one of each kind of pending work: a timer, an intent, a message to another actor and an outside call. A person
//! the policy permits can retry, cancel or fail each by a move, while the work itself goes on running, and a holder can change. The
//! `timers`, `messages` and `calls` models hold how each ends with no one asking. This holds what happens when someone does.
//!
//! The held copy (C-11's default: beside `pending-work`, retired on 13 November) adds what the second plant round found nothing
//! reads (`../plant-round-2/RESULTS-2.md`, PW-1 to PW-3): which outcome a cancel or a fail journals, that work whose outcome is
//! journaled never goes on the wire again, and that work ends unknown only once its bound has passed. The wire's ghost is set
//! where a copy leaves, read off each step's before and after in `next_state`, not inside any one step's guard.

use small::{Rule, Small};
use stateright::{Model, Property};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Work {
    Timer,
    Intent,
    Message,
    Call,
}

pub const WORK: [Work; 4] = [Work::Timer, Work::Intent, Work::Message, Work::Call];

/// What ended a piece of work, as its one journaled outcome.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Outcome {
    /// It ran: the timer fired, the intent was applied, the receiver answered, the call answered.
    Done,
    Cancelled,
    Failed,
    /// A call already sent that a cancel ended, with no query that settled it.
    Unknown,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Entry {
    /// Its move: this is a logged move that passed the authorizer, and names the work by its id.
    Retry(Work),
    Cancel(Work),
    Fail(Work),
    Ended(Work, Outcome),
    /// An attempt of the call started, under its key.
    Began { key: u8 },
    /// A message's resend bound passed, or a call's.
    PastItsBound(Work),
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    pub log: Vec<Entry>,
    pub now: u8,
    /// What the destination got: each attempt's key.
    pub sent: Vec<u8>,
    /// The timer has come due, and a handler may be running it. A fire in one transaction consumes its arming.
    pub crashes: u8,
    pub cancels: u8,
    pub retries: u8,
    /// A copy of the message is on the wire, which its receiver will answer.
    pub message_out: bool,
    /// Ghost: a person the policy doesn't permit got a move through.
    pub forbidden: bool,
    /// Ghost: work left the pending set with no move and no outcome.
    pub silently_dropped: bool,
    /// Ghost: the timer's fire ran before its time, on a retry.
    pub fired_early: bool,
    /// Ghost of the wire (PW-2): a copy of the message or an attempt of the call left after its work's outcome was journaled.
    /// `next_state` sets it from what each step put on the wire against the log it started from, whichever step did it, so it
    /// is not the guard's own branch.
    pub sent_after_its_end: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Tick,
    Fire,
    Apply,
    SendMessage,
    MessageAnswered,
    PastTheBound(Work),
    EndsUnknown(Work),
    Begin,
    Answered,
    Crash,
    Do { entry: Entry, permitted: bool },
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub due: u8,
    pub max_time: u8,
    pub crashes: u8,
    pub cancels: u8,
    pub retries: u8,
    pub at_most_once: bool,
}

#[derive(Clone, Debug)]
pub struct PendingWork {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "only_a_logged_move_removes_pending_work",
        entry: "S-WORK-17",
        says: "a cancel journals the work's outcome in its own commit, so nothing leaves with no outcome",
        breaks: &["no_work_leaves_with_nothing_journaled"],
        size: "default",
    },
    Rule {
        name: "a_move_on_pending_work_requires_authorization",
        entry: "S-WORK-17",
        says: "only a principal the app's policy permits retries, cancels or fails work",
        breaks: &["no_move_on_pending_work_was_forbidden"],
        size: "default",
    },
    Rule {
        name: "a_retry_keeps_its_key",
        entry: "S-WORK-17, S-WORK-07",
        says: "a retry of an outside call keeps the key its commit stored",
        breaks: &["every_attempt_of_a_call_has_one_key"],
        size: "default",
    },
    Rule {
        name: "a_retry_never_fires_a_timer_early",
        entry: "S-WORK-17, S-WORK-02",
        says: "a retry of a timer waits for its time",
        breaks: &["no_timer_fires_before_its_time"],
        size: "default",
    },
    Rule {
        name: "a_retry_is_refused_past_its_bound",
        entry: "S-WORK-17",
        says: "a retry past a message's or a call's bound is refused, leaving the work for a cancel or a fail",
        breaks: &["no_retry_goes_past_its_bound"],
        size: "default",
    },
    Rule {
        name: "a_retry_is_refused_at_most_once",
        entry: "S-WORK-17, S-DOOR-12",
        says: "a destination that declares at most once gets no retry",
        breaks: &["an_at_most_once_destination_gets_one_attempt"],
        size: "at-most-once",
    },
    Rule {
        name: "a_cancel_of_a_call_sent_ends_unknown",
        entry: "S-WORK-17, S-DOOR-12",
        says: "a cancel can't take back a call already sent, so it ends unknown",
        breaks: &["what_was_sent_never_ends_cancelled"],
        size: "default",
    },
    Rule {
        name: "ended_work_takes_no_move",
        entry: "S-WORK-09",
        says: "a move on work whose outcome is journaled is refused, so work ends once",
        breaks: &["each_piece_of_work_ends_once"],
        size: "default",
    },
    Rule {
        name: "a_late_answer_ends_nothing_twice",
        entry: "S-WORK-09",
        says: "an answer to work a cancel already ended is taken as a repeat and journals nothing more",
        breaks: &["each_piece_of_work_ends_once"],
        size: "default",
    },
    Rule {
        name: "a_move_ends_its_work_as_it_names",
        entry: "S-WORK-17, S-WORK-09",
        says: "a cancel journals its work cancelled and a fail journals it failed, a call already sent unknown",
        breaks: &["each_move_ends_its_work_as_it_says"],
        size: "default",
    },
    Rule {
        name: "ended_work_is_never_sent_again",
        entry: "S-WORK-17",
        says: "a message or a call whose outcome is journaled sends no copy and begins no attempt",
        breaks: &["nothing_ended_is_sent_again"],
        size: "default",
    },
    Rule {
        name: "work_ends_unknown_only_past_its_bound",
        entry: "S-WORK-17, S-WORK-06, S-COMMIT-02",
        says: "a message or a call ends unknown by itself only once its bound has passed",
        breaks: &["nothing_ends_unknown_before_its_bound"],
        size: "default",
    },
];

impl PendingWork {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    pub fn ended(s: &State, work: Work) -> bool {
        s.log.iter().any(|entry| matches!(entry, Entry::Ended(w, _) if *w == work))
    }

    pub fn past_its_bound(s: &State, work: Work) -> bool {
        s.log.contains(&Entry::PastItsBound(work))
    }

    /// Whether the call's first attempt has begun and its end isn't known.
    fn began(s: &State) -> bool {
        s.log.iter().any(|entry| matches!(entry, Entry::Began { .. }))
    }

    pub fn at_rest(&self, s: &State) -> bool {
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps.into_iter().filter(|step| !matches!(step, Step::Do { .. } | Step::Crash)).all(|step| self.next_state(s, step).is_none_or(|t| t == *s))
    }
}

impl Model for PendingWork {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State {
            log: vec![],
            now: 0,
            sent: vec![],
            crashes: 0,
            cancels: 0,
            retries: 0,
            message_out: false,
            forbidden: false,
            silently_dropped: false,
            fired_early: false,
            sent_after_its_end: false,
        }]
    }

    fn actions(&self, _: &State, steps: &mut Vec<Step>) {
        steps.extend([Step::Tick, Step::Fire, Step::Apply, Step::SendMessage, Step::MessageAnswered, Step::Begin, Step::Answered, Step::Crash]);
        for work in [Work::Message, Work::Call] {
            steps.push(Step::PastTheBound(work));
            steps.push(Step::EndsUnknown(work));
        }
        for work in WORK {
            for permitted in [true, false] {
                steps.push(Step::Do { entry: Entry::Retry(work), permitted });
                steps.push(Step::Do { entry: Entry::Cancel(work), permitted });
                steps.push(Step::Do { entry: Entry::Fail(work), permitted });
            }
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = self.step(s, step)?;
        // PW-2's ghost, where the truth changes: a copy went on the wire in this step (the message's copy is out now and wasn't,
        // or the destination got one more attempt) while the log this step started from already held that work's outcome.
        let message_left = next.message_out && !s.message_out;
        let attempt_left = next.sent.len() > s.sent.len();
        if (message_left && Self::ended(s, Work::Message)) || (attempt_left && Self::ended(s, Work::Call)) {
            next.sent_after_its_end = true;
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl PendingWork {
    /// One step, as `pending-work` has it, with the three guards above named.
    fn step(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            Step::Tick => {
                if s.now >= self.size.max_time {
                    return None;
                }
                next.now += 1;
            }
            Step::Fire => {
                if Self::ended(s, Work::Timer) || s.now < self.size.due {
                    return None;
                }
                next.log.push(Entry::Ended(Work::Timer, Outcome::Done));
            }
            Step::Apply => {
                if Self::ended(s, Work::Intent) {
                    return None;
                }
                next.log.push(Entry::Ended(Work::Intent, Outcome::Done));
            }
            Step::SendMessage => {
                if (Self::ended(s, Work::Message) && self.has("ended_work_is_never_sent_again")) || s.message_out {
                    return None;
                }
                next.message_out = true;
            }
            // The receiver's answer comes back, whatever has happened here since, and is journaled once.
            Step::MessageAnswered => {
                if !s.message_out {
                    return None;
                }
                next.message_out = false;
                if Self::ended(s, Work::Message) && self.has("a_late_answer_ends_nothing_twice") {
                    return Some(next);
                }
                next.log.push(Entry::Ended(Work::Message, Outcome::Done));
            }
            Step::PastTheBound(work) => {
                if Self::ended(s, work) || Self::past_its_bound(s, work) {
                    return None;
                }
                next.log.push(Entry::PastItsBound(work));
            }
            Step::EndsUnknown(work) => {
                if Self::ended(s, work) || (!Self::past_its_bound(s, work) && self.has("work_ends_unknown_only_past_its_bound")) {
                    return None;
                }
                next.log.push(Entry::Ended(work, Outcome::Unknown));
            }
            Step::Begin => {
                if (Self::ended(s, Work::Call) && self.has("ended_work_is_never_sent_again")) || Self::began(s) {
                    return None;
                }
                next.log.push(Entry::Began { key: 1 });
                next.sent.push(1);
            }
            Step::Answered => {
                if !Self::began(s) {
                    return None;
                }
                if Self::ended(s, Work::Call) {
                    if self.has("a_late_answer_ends_nothing_twice") {
                        return None;
                    }
                    if s.log.iter().filter(|entry| matches!(entry, Entry::Ended(Work::Call, _))).count() > 1 {
                        return None;
                    }
                }
                next.log.push(Entry::Ended(Work::Call, Outcome::Done));
            }
            Step::Crash => {
                if s.crashes >= self.size.crashes {
                    return None;
                }
                next.crashes += 1;
            }
            Step::Do { entry, permitted } => {
                if !permitted {
                    if self.has("a_move_on_pending_work_requires_authorization") {
                        return None;
                    }
                    next.forbidden = true;
                }
                let work = match entry {
                    Entry::Retry(work) | Entry::Cancel(work) | Entry::Fail(work) => work,
                    _ => return None,
                };
                if Self::ended(s, work) && self.has("ended_work_takes_no_move") {
                    return None;
                }
                match entry {
                    Entry::Retry(_) => {
                        if s.retries >= self.size.retries {
                            return None;
                        }
                        if Self::past_its_bound(s, work) && self.has("a_retry_is_refused_past_its_bound") {
                            return None;
                        }
                        next.retries += 1;
                        next.log.push(entry);
                        match work {
                            Work::Timer => {
                                if s.now < self.size.due && self.has("a_retry_never_fires_a_timer_early") {
                                    return None;
                                }
                                next.fired_early |= s.now < self.size.due;
                                next.log.push(Entry::Ended(Work::Timer, Outcome::Done));
                            }
                            Work::Intent => next.log.push(Entry::Ended(Work::Intent, Outcome::Done)),
                            Work::Message => next.message_out = true,
                            Work::Call => {
                                if self.size.at_most_once && self.has("a_retry_is_refused_at_most_once") {
                                    return None;
                                }
                                let key = if self.has("a_retry_keeps_its_key") { 1 } else { 2 };
                                next.log.push(Entry::Began { key });
                                next.sent.push(key);
                            }
                        }
                    }
                    Entry::Cancel(_) | Entry::Fail(_) => {
                        if s.cancels >= self.size.cancels {
                            return None;
                        }
                        next.cancels += 1;
                        next.log.push(entry);
                        if !self.has("only_a_logged_move_removes_pending_work") {
                            // The work is gone from what's pending, and no commit says how it ended.
                            next.log.pop();
                            next.silently_dropped = true;
                            next.log.push(Entry::Ended(work, Outcome::Cancelled));
                            next.log.pop();
                            return Some(next);
                        }
                        let outcome = match (work, entry) {
                            (Work::Call, _) if Self::began(s) && self.has("a_cancel_of_a_call_sent_ends_unknown") => Outcome::Unknown,
                            (_, Entry::Cancel(_)) => Outcome::Cancelled,
                            _ if self.has("a_move_ends_its_work_as_it_names") => Outcome::Failed,
                            _ => Outcome::Cancelled,
                        };
                        next.log.push(Entry::Ended(work, outcome));
                    }
                    _ => return None,
                }
            }
        }
        Some(next)
    }
}

impl Small for PendingWork {
    fn title() -> &'static str {
        "pending-work-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size { name: size.into(), due: 1, max_time: 1, crashes: 0, cancels: 1, retries: 1, at_most_once: false };
        let mut chosen = match size {
            "default" => base,
            "at-most-once" => Size { at_most_once: true, ..base },
            "two-cancels" => Size { cancels: 2, retries: 0, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "CANCELS" => chosen.cancels = number,
                "RETRIES" => chosen.retries = number,
                "CRASHES" => chosen.crashes = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "one actor's pending work, size {} (CANCELS {}, RETRIES {}, CRASHES {}, AT_MOST_ONCE {}){}",
            c.name,
            c.cancels,
            c.retries,
            c.crashes,
            c.at_most_once,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
