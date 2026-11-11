//! One actor, one record and one run. A journal entry commits in one step here, since `calls` holds what a fence and a late write do
//! to a start and an end. What this holds is what the run's journal has to say: a module is run again from its first line after any
//! crash, and each door call it asks for is compared with what the journal holds at its place.
//!
//! module-run-held is `../module-run` with what the second plant round (`../plant-round-2/RESULTS-2.md`, MR-1 to MR-5) found it
//! doesn't read: which life journals a start unknown, a take before the final outcome, a send after the run ended or to a
//! removed destination, and a destination that answers as often as it is asked. The ghosts that read these are set in one place,
//! `observe`, from what each step changed, and never in a rule's branch.

use small::{Rule, Small};
use stateright::{Model, Property};

/// What a door call comes back with. `More` asks for a next call.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Reply {
    More,
    Last,
    Failed,
    Unknown,
    Refused,
}

/// How a run ended.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Ended {
    Result,
    /// With no result: past its most calls, its request not as journaled, its owner erased or its run cancelled.
    Failed,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Entry {
    Claimed(u8),
    Start { place: u8, digest: u8, life: u8 },
    End { place: u8, reply: Reply },
    Ended(Ended),
    /// A person asked that the run end. It ends failed, and any call already sent ends unknown.
    Cancelled,
    OwnerErased,
    /// The spec's handler took the run's end as this candidate, or journaled it refused.
    Taken { as_a_move: bool },
    MovedOn,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Status {
    /// The record still holds the status that asked.
    Waiting,
    /// A deadline moved it on, so the state that asked is gone.
    Over,
    Done,
}

/// What a run does next, from its journal alone. The one thing a module's run is allowed to depend on.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Next {
    Call(u8),
    Finish(Ended),
    Nothing,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    pub journal: Vec<Entry>,
    pub status: Status,
    pub life: u8,
    pub crashes: u8,
    /// What the destination has received, each with the digest it was sent under and the life that sent it.
    pub sent: Vec<(u8, u8, u8)>,
    /// An answer on its way back, which a crash loses.
    pub answer: Option<(u8, Reply)>,
    pub uses_left: u8,
    pub destination_removed: bool,
    pub removals: u8,
    pub cancels: u8,
    pub erasures: u8,
    pub moved_on: u8,
    /// Whether this life's instance has drifted from what the journal's requests were: a read outside its journal.
    pub drifted: bool,
    /// The places the destination has answered, one entry per request it received and answered: a real destination answers a
    /// request once (MR-5), so a reply the runner drops is not made good by a second answer.
    pub answered: Vec<u8>,
    /// Ghost, set by `observe` whenever a request reaches the destination once the run's final outcome is journaled (MR-3).
    pub sent_after_its_run_ended: bool,
    /// Ghost, set by `observe` whenever a request reaches the destination once its node has adopted the removal (MR-4).
    pub sent_to_a_removed_destination: bool,
    /// Ghost, set by `observe` whenever an unknown end is journaled for a start of the life still running, which may yet hear
    /// its answer (MR-1).
    pub unknown_while_its_life_may_hear: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// The runner gets to its next door call, and asks to claim its budget's use.
    Claim(u8),
    /// The runner journals a call's start, its request's digest in it.
    Start(u8),
    /// The node that journaled a start sends that attempt.
    Send(u8),
    Answer(u8, Reply),
    /// The call's end is journaled, the reply handed to the module.
    End(u8),
    /// A later holder finds a start with no end.
    UnknownEnd(u8),
    /// The run finishes.
    Finish(Ended),
    Take,
    MoveOn,
    Crash,
    Cancel,
    EraseOwner,
    RemoveDestination,
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub most_calls: u8,
    pub uses: Option<u8>,
    pub crashes: u8,
    pub removals: u8,
    pub cancels: u8,
    pub erasures: u8,
    pub moved_on: u8,
    /// A module that reads what it must not, so its second run asks something else.
    pub drifting_module: bool,
}

#[derive(Clone, Debug)]
pub struct ModuleRun {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "a_journaled_reply_is_handed_back",
        entry: "S-MODULE-11",
        says: "after a crash each journaled reply is handed back by its place, and that call is never sent again",
        breaks: &["each_start_is_sent_at_most_once", "a_destination_gets_one_request_per_place"],
        size: "crash",
    },
    Rule {
        name: "a_request_that_differs_sends_nothing",
        entry: "S-MODULE-11",
        says: "a request whose digest differs from the journaled one ends the run failed, with nothing sent",
        breaks: &["a_run_asks_what_its_journal_says"],
        size: "drift",
    },
    Rule {
        name: "only_the_life_that_journaled_a_start_sends_it",
        entry: "S-MODULE-11, S-WORK-07",
        says: "a start with no end is journaled unknown by a later holder, and put to the status query, not sent again blind",
        breaks: &["each_start_is_sent_at_most_once"],
        size: "crash",
    },
    Rule {
        name: "journaled_before_it_is_sent",
        entry: "S-MODULE-11",
        says: "each call is journaled before it is sent",
        breaks: &["no_request_went_without_its_start"],
        size: "default",
    },
    Rule {
        name: "most_calls_at_run_time",
        entry: "S-MODULE-09",
        says: "past its contract's most calls the run ends failed with no result, its earlier calls' effects standing",
        breaks: &["a_run_keeps_to_its_most_calls"],
        size: "default",
    },
    Rule {
        name: "a_claim_per_call",
        entry: "S-POLICY-04",
        says: "each call of a run that spends a budget claims one use before its start, with its place in the claim's id",
        breaks: &["each_call_holds_a_claim_of_its_own"],
        size: "budget",
    },
    Rule {
        name: "a_refused_claim_starts_nothing",
        entry: "S-POLICY-04",
        says: "a refused claim reaches the module as refused, and nothing is sent",
        breaks: &["each_call_holds_a_claim_of_its_own"],
        size: "budget",
    },
    Rule {
        name: "nothing_starts_after_a_run_ended",
        entry: "S-WORK-17, S-LOG-08",
        says: "a cancel or an owner's erasure ends the run, and no new call starts",
        breaks: &["no_call_starts_after_its_run_ended"],
        size: "cancel",
    },
    Rule {
        name: "a_run_ends_once",
        entry: "S-MODULE-11",
        says: "a run has one final outcome",
        breaks: &["a_run_has_one_final_outcome"],
        size: "cancel",
    },
    Rule {
        name: "the_door_decides_each_call_under_what_its_node_adopted",
        entry: "S-EVOLVE-10, S-DOOR-10",
        says: "a destination a deploy removed answers refused, with nothing sent",
        breaks: &["nothing_goes_to_a_removed_destination"],
        size: "removal",
    },
    Rule {
        name: "the_spec_takes_a_result_by_its_guard",
        entry: "S-MODULE-06",
        says: "a late outcome moves nothing unless a candidate's guard holds on the record as it stands, and is journaled either way",
        breaks: &["a_late_outcome_moved_nothing"],
        size: "late",
    },
    Rule {
        name: "a_late_outcome_is_journaled",
        entry: "S-MODULE-06, S-WORK-09",
        says: "an outcome that finds its state gone is journaled, not dropped",
        breaks: &["every_run_ends_in_what_the_journal_says"],
        size: "late",
    },
    // What the second plant round found unread (MR-1 to MR-4). Each guard was the author's or had none.
    Rule {
        name: "unknown_only_when_the_kernel_cannot_yet_tell",
        entry: "S-MODULE-11, S-COMMIT-02",
        says: "a start with no end is journaled unknown only by a later holder, never by the life that may still hear its answer",
        breaks: &["an_unknown_end_is_for_an_earlier_lifes_start"],
        size: "crash",
    },
    Rule {
        name: "a_result_is_taken_after_its_final_outcome",
        entry: "S-MODULE-11, S-MODULE-06",
        says: "the spec takes the run's result only once the run's final outcome is journaled",
        breaks: &["a_result_is_taken_only_after_the_final_outcome"],
        size: "cancel",
    },
    Rule {
        name: "nothing_is_sent_once_the_run_ended",
        entry: "S-WORK-17, S-MODULE-11, S-LOG-08",
        says: "a cancel or an owner's erasure ends the run and drops its instance, so a call journaled and not yet sent never leaves",
        breaks: &["nothing_is_sent_once_its_run_ended"],
        size: "cancel",
    },
    Rule {
        name: "the_door_decides_each_send_under_what_its_node_adopted",
        entry: "S-EVOLVE-10, S-DOOR-10",
        says: "the door decides each call when it sends it, so a call journaled before a deploy removed its destination is refused, with nothing sent",
        breaks: &["nothing_is_sent_to_a_removed_destination"],
        size: "removal",
    },
];

impl ModuleRun {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    /// What the module does next, by its journal.
    pub fn next_of(&self, s: &State) -> Next {
        let ended = s.journal.iter().any(|entry| matches!(entry, Entry::Ended(_)));
        if ended {
            return Next::Nothing;
        }
        let mut place = 0;
        for entry in &s.journal {
            if let Entry::End { place: at, reply } = entry {
                match reply {
                    Reply::More => place = at + 1,
                    Reply::Last => return Next::Finish(Ended::Result),
                    Reply::Failed | Reply::Unknown | Reply::Refused => return Next::Finish(Ended::Result),
                }
            }
        }
        if place >= self.size.most_calls && self.has("most_calls_at_run_time") {
            return Next::Finish(Ended::Failed);
        }
        Next::Call(place)
    }

    /// What this life's instance would send at this place: the journal's digest, or something else if it drifted.
    fn digest_now(&self, s: &State, place: u8) -> u8 {
        place * 2 + u8::from(s.drifted)
    }

    /// Whether this instance would ask anything other than what the journal holds, at any place the journal has.
    fn differs(&self, s: &State) -> bool {
        s.journal.iter().any(|entry| matches!(entry, Entry::Start { place, digest, .. } if *digest != self.digest_now(s, *place)))
    }

    pub fn start_of(s: &State, place: u8) -> Option<(u8, u8)> {
        s.journal.iter().find_map(|entry| match entry {
            Entry::Start { place: p, digest, life } if *p == place => Some((*digest, *life)),
            _ => None,
        })
    }

    pub fn end_of(s: &State, place: u8) -> Option<Reply> {
        s.journal.iter().find_map(|entry| match entry {
            Entry::End { place: p, reply } if *p == place => Some(*reply),
            _ => None,
        })
    }

    pub fn final_of(s: &State) -> Option<Ended> {
        s.journal.iter().find_map(|entry| match entry {
            Entry::Ended(ended) => Some(*ended),
            _ => None,
        })
    }

    pub fn at_rest(&self, s: &State) -> bool {
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps
            .into_iter()
            .filter(|step| !matches!(step, Step::Crash | Step::Cancel | Step::EraseOwner | Step::RemoveDestination | Step::MoveOn))
            .all(|step| self.next_state(s, step).is_none_or(|t| t == *s))
    }
}

impl Model for ModuleRun {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State {
            journal: vec![],
            status: Status::Waiting,
            life: 0,
            crashes: 0,
            sent: vec![],
            answer: None,
            uses_left: self.size.uses.unwrap_or(0),
            destination_removed: false,
            removals: 0,
            cancels: 0,
            erasures: 0,
            moved_on: 0,
            drifted: false,
            answered: vec![],
            sent_after_its_run_ended: false,
            sent_to_a_removed_destination: false,
            unknown_while_its_life_may_hear: false,
        }]
    }

    fn actions(&self, _: &State, steps: &mut Vec<Step>) {
        for place in 0..=self.size.most_calls {
            steps.extend([Step::Claim(place), Step::Start(place), Step::Send(place), Step::End(place), Step::UnknownEnd(place)]);
            for reply in [Reply::More, Reply::Last, Reply::Failed] {
                steps.push(Step::Answer(place, reply));
            }
        }
        steps.extend([Step::Finish(Ended::Result), Step::Finish(Ended::Failed), Step::Take, Step::MoveOn, Step::Crash, Step::Cancel, Step::EraseOwner, Step::RemoveDestination]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = self.step(s, step)?;
        Self::observe(s, &mut next);
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl ModuleRun {
    /// The ghosts, from what a step changed, whichever branch it took: a request the destination received that it hadn't, and
    /// an unknown end the journal gained. Nothing here reads a rule.
    fn observe(s: &State, next: &mut State) {
        if next.sent.len() > s.sent.len() {
            if Self::final_of(s).is_some() || Self::final_of(next).is_some() {
                next.sent_after_its_run_ended = true;
            }
            if s.destination_removed || next.destination_removed {
                next.sent_to_a_removed_destination = true;
            }
        }
        for entry in next.journal.iter().skip(s.journal.len()) {
            if let Entry::End { place, reply: Reply::Unknown } = entry {
                if Self::start_of(s, *place).is_some_and(|(_, life)| life == s.life) {
                    next.unknown_while_its_life_may_hear = true;
                }
            }
        }
    }

    fn step(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        let live = self.next_of(s) != Next::Nothing && !s.journal.iter().any(|entry| matches!(entry, Entry::Cancelled | Entry::OwnerErased));
        match step {
            Step::Claim(place) => {
                self.size.uses?;
                if !self.has("a_claim_per_call") {
                    return None;
                }
                if !live || self.next_of(s) != Next::Call(place) || s.journal.contains(&Entry::Claimed(place)) {
                    return None;
                }
                if Self::end_of(s, place).is_some() {
                    return None;
                }
                if s.uses_left == 0 {
                    if self.has("a_refused_claim_starts_nothing") {
                        next.journal.push(Entry::End { place, reply: Reply::Refused });
                        return Some(next);
                    }
                    return None;
                }
                next.uses_left -= 1;
                next.journal.push(Entry::Claimed(place));
            }
            Step::Start(place) => {
                if !(live || !self.has("nothing_starts_after_a_run_ended")) || (live && self.next_of(s) != Next::Call(place)) {
                    return None;
                }
                if !live && Self::start_of(s, place).is_some() {
                    return None;
                }
                // Run again from its first line, the module asks again at every place it has journaled. A request that differs from
                // what a place holds ends the run, with nothing sent. One that matches is handed its reply, or waits for its end.
                if live && self.has("a_request_that_differs_sends_nothing") && self.differs(s) {
                    next.journal.push(Entry::Ended(Ended::Failed));
                    return Some(next);
                }
                if Self::start_of(s, place).is_some() {
                    return None;
                }
                if self.size.uses.is_some()
                    && self.has("a_claim_per_call")
                    && self.has("a_refused_claim_starts_nothing")
                    && !s.journal.contains(&Entry::Claimed(place))
                {
                    return None;
                }
                if s.destination_removed && self.has("the_door_decides_each_call_under_what_its_node_adopted") {
                    if Self::end_of(s, place).is_some() {
                        return None;
                    }
                    next.journal.push(Entry::End { place, reply: Reply::Refused });
                    return Some(next);
                }
                next.journal.push(Entry::Start { place, digest: self.digest_now(s, place), life: s.life });
            }
            Step::Send(place) => {
                if Self::final_of(s).is_some() && self.has("nothing_is_sent_once_the_run_ended") {
                    return None;
                }
                let start = Self::start_of(s, place);
                if start.is_none() && self.has("journaled_before_it_is_sent") {
                    return None;
                }
                if !self.has("journaled_before_it_is_sent") && !live {
                    return None;
                }
                let life_of_start = start.map_or(s.life, |(_, life)| life);
                let ended = Self::end_of(s, place).is_some();
                if ended && self.has("a_journaled_reply_is_handed_back") {
                    return None;
                }
                if !ended && life_of_start != s.life && self.has("only_the_life_that_journaled_a_start_sends_it") {
                    return None;
                }
                let digest = if self.has("a_request_that_differs_sends_nothing") { start.map_or(place * 2, |(digest, _)| digest) } else { self.digest_now(s, place) };
                let this = (place, digest, s.life);
                if s.sent.contains(&this) {
                    return None;
                }
                if s.destination_removed && self.has("the_door_decides_each_send_under_what_its_node_adopted") {
                    if ended {
                        return None;
                    }
                    next.journal.push(Entry::End { place, reply: Reply::Refused });
                    return Some(next);
                }
                next.sent.push(this);
                next.sent.sort();
            }
            Step::Answer(place, reply) => {
                if s.answer.is_some() || !s.sent.iter().any(|(p, _, _)| *p == place) || Self::end_of(s, place).is_some() {
                    return None;
                }
                let received = s.sent.iter().filter(|(p, _, _)| *p == place).count();
                if s.answered.iter().filter(|p| **p == place).count() >= received {
                    return None;
                }
                next.answered.push(place);
                next.answered.sort();
                next.answer = Some((place, reply));
            }
            Step::End(place) => {
                let (at, reply) = s.answer?;
                if at != place {
                    return None;
                }
                next.answer = None;
                if Self::end_of(s, place).is_some() {
                    return Some(next);
                }
                next.journal.push(Entry::End { place, reply });
            }
            Step::UnknownEnd(place) => {
                let (_, life) = Self::start_of(s, place)?;
                if (life == s.life && self.has("unknown_only_when_the_kernel_cannot_yet_tell")) || Self::end_of(s, place).is_some() {
                    return None;
                }
                next.journal.push(Entry::End { place, reply: Reply::Unknown });
            }
            Step::Finish(ended) => {
                if self.next_of(s) != Next::Finish(ended) {
                    return None;
                }
                next.journal.push(Entry::Ended(ended));
            }
            // The handler the spec writes for the run: its first candidate whose guard holds, or a journaled refusal.
            Step::Take => {
                if Self::final_of(s).is_none() && (self.has("a_result_is_taken_after_its_final_outcome") || !matches!(self.next_of(s), Next::Finish(_))) {
                    return None;
                }
                if s.journal.iter().any(|entry| matches!(entry, Entry::Taken { .. })) {
                    return None;
                }
                let guard_holds = s.status == Status::Waiting;
                if guard_holds || !self.has("the_spec_takes_a_result_by_its_guard") {
                    next.status = Status::Done;
                    next.journal.push(Entry::Taken { as_a_move: true });
                } else if self.has("a_late_outcome_is_journaled") {
                    next.journal.push(Entry::Taken { as_a_move: false });
                } else {
                    return None;
                }
            }
            Step::MoveOn => {
                if s.status != Status::Waiting || s.moved_on >= self.size.moved_on {
                    return None;
                }
                next.status = Status::Over;
                next.moved_on += 1;
                next.journal.push(Entry::MovedOn);
            }
            Step::Crash => {
                if s.crashes >= self.size.crashes {
                    return None;
                }
                next.crashes += 1;
                next.life += 1;
                next.answer = None;
                next.drifted = self.size.drifting_module;
            }
            Step::Cancel => {
                if (!live && self.has("a_run_ends_once")) || s.cancels >= self.size.cancels {
                    return None;
                }
                next.cancels += 1;
                next.journal.push(Entry::Cancelled);
                next.journal.push(Entry::Ended(Ended::Failed));
            }
            Step::EraseOwner => {
                if (!live && self.has("a_run_ends_once")) || s.erasures >= self.size.erasures {
                    return None;
                }
                next.erasures += 1;
                next.journal.push(Entry::OwnerErased);
                next.journal.push(Entry::Ended(Ended::Failed));
            }
            Step::RemoveDestination => {
                if s.destination_removed || s.removals >= self.size.removals {
                    return None;
                }
                next.destination_removed = true;
                next.removals += 1;
            }
        }
        Some(next)
    }
}

impl Small for ModuleRun {
    fn title() -> &'static str {
        "module-run-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size {
            name: size.into(),
            most_calls: 2,
            uses: None,
            crashes: 0,
            removals: 0,
            cancels: 0,
            erasures: 0,
            moved_on: 0,
            drifting_module: false,
        };
        let mut chosen = match size {
            "default" => base,
            "crash" => Size { crashes: 2, ..base },
            "drift" => Size { crashes: 1, drifting_module: true, ..base },
            "budget" => Size { uses: Some(1), crashes: 1, ..base },
            "cancel" => Size { cancels: 1, erasures: 1, crashes: 1, ..base },
            "removal" => Size { removals: 1, crashes: 1, ..base },
            "late" => Size { moved_on: 1, crashes: 1, ..base },
            "everything" => Size { crashes: 1, cancels: 1, removals: 1, moved_on: 1, uses: Some(1), ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let small = u8::try_from(*number).ok()?;
            match name.as_str() {
                "MOST_CALLS" => chosen.most_calls = small,
                "CRASHES" => chosen.crashes = small,
                "CANCELS" => chosen.cancels = small,
                "ERASURES" => chosen.erasures = small,
                "REMOVALS" => chosen.removals = small,
                "MOVED_ON" => chosen.moved_on = small,
                "USES" => chosen.uses = Some(small),
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "one run, size {} (MOST_CALLS {}, USES {:?}, CRASHES {}, CANCELS {}, ERASURES {}, REMOVALS {}, MOVED_ON {}, DRIFTING {}){}",
            c.name,
            c.most_calls,
            c.uses,
            c.crashes,
            c.cancels,
            c.erasures,
            c.removals,
            c.moved_on,
            c.drifting_module,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
