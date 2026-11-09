//! A follow-on that depends on the status its move leaves (decision 146): one pager's moves, each a commit whose
//! follow-ons the step works out from the status the move leaves, delivered after the commit and after any other move
//! that comes first. A touch leaves the pager where it was, and from ringing it arms the nag and nudges the pager. A press
//! that leaves it ringing nudges it, and the third leaves it silenced and cancels the nag. A nudge and a fire are moves
//! of their own, each deduped by its key. A holder that dies loses what it held in memory, and the next one works out
//! what is pending from the log.

use small::{Rule, Small};
use stateright::{Model, Property};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Quiet,
    Ringing,
    Silenced,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Action {
    Ring,
    Touch,
    Press,
    Nag,
    Nudge,
}

/// What a commit holds for after it: as the step worked it out, or, without the rule that keeps it, the move's text,
/// to be read again when it goes.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Kept {
    Worked { nudge: bool, arm: bool, cancel: bool },
    Text,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Commit {
    pub action: Action,
    pub before: Status,
    pub left: Status,
    pub kept: Kept,
    /// The commit whose follow-on this one delivers.
    pub caused_by: Option<u8>,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    pub status: Status,
    pub presses: u8,
    pub log: Vec<Commit>,
    /// The nudges the holder will deliver, by the commit that sent each, as it holds them in memory.
    pub pending: Vec<u8>,
    /// The nag's live arming, by the commit that made it.
    pub armed: Option<u8>,
    pub requests: u8,
    pub fires: u8,
    pub crashes: u8,
    /// A copy of a nudge already delivered, as the runtime may deliver one again.
    pub copies: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Request(Action),
    /// The holder delivers the nudge this commit sent.
    Deliver(u8),
    /// The runtime delivers again a nudge this commit sent.
    DeliverAgain(u8),
    Fire,
    Crash,
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub requests: u8,
    pub fires: u8,
    pub crashes: u8,
    pub copies: u8,
}

#[derive(Clone, Debug)]
pub struct StatusLeft {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "follow_ons_read_the_status_the_move_leaves",
        entry: "S-WORK-01, decision 146",
        says: "the step works out a move's follow-ons from the status it leaves, not the one it found",
        breaks: &["a_silenced_pager_has_no_nag_set", "a_nudge_comes_only_of_a_move_that_left_it_ringing"],
        size: "default",
    },
    Rule {
        name: "the_commit_keeps_what_the_step_worked_out",
        entry: "S-COMMIT-05, S-WORK-05",
        says: "what follows is what the commit holds, never read again from what the record has come to",
        breaks: &["a_nudge_comes_only_of_a_move_that_left_it_ringing", "at_rest_each_move_that_left_it_ringing_was_nudged"],
        size: "default",
    },
    Rule {
        name: "a_restore_works_out_what_is_pending_from_the_log",
        entry: "S-WORK-05, S-CLUSTER-03",
        says: "a new holder delivers each nudge its log holds and has not delivered",
        breaks: &["at_rest_each_move_that_left_it_ringing_was_nudged"],
        size: "crash",
    },
    Rule {
        name: "a_nudge_is_deduped_by_its_key",
        entry: "S-WORK-05, S-COMMIT-03",
        says: "a nudge whose key the log holds already is answered from it and applies nothing",
        breaks: &["each_move_is_nudged_at_most_once"],
        size: "default",
    },
];

/// What the text says follows a move of this action that left the pager in this status.
pub fn follows(action: Action, left: Status) -> (bool, bool, bool) {
    // (nudge, arm the nag, cancel the nag)
    match (action, left) {
        (Action::Ring | Action::Nag, _) => (false, true, false),
        (Action::Touch, Status::Ringing) => (true, true, false),
        (Action::Press, Status::Ringing) => (true, false, false),
        (Action::Press, Status::Silenced) => (false, false, true),
        _ => (false, false, false),
    }
}

impl StatusLeft {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    /// Whether this commit sends a nudge, read as its follow-ons are read when they go.
    pub fn sends_a_nudge(&self, s: &State, commit: &Commit) -> bool {
        match commit.kept {
            Kept::Worked { nudge, .. } => nudge,
            Kept::Text => follows(commit.action, s.status).0,
        }
    }

    /// What a new holder finds pending in the log.
    pub fn pending_in_the_log(&self, s: &State) -> Vec<u8> {
        let delivered = |at: u8| s.log.iter().any(|commit| commit.caused_by == Some(at) && commit.action == Action::Nudge);
        (0..s.log.len() as u8)
            .filter(|at| {
                let commit = &s.log[*at as usize];
                commit.action != Action::Nudge
                    && self.sends_a_nudge(s, commit)
                    && (!self.has("a_nudge_is_deduped_by_its_key") || !delivered(*at))
            })
            .collect()
    }

    pub fn at_rest(&self, s: &State) -> bool {
        s.pending.is_empty()
    }

    fn commit(&self, s: &mut State, action: Action, caused_by: Option<u8>) {
        let before = s.status;
        let left = match action {
            Action::Ring => Status::Ringing,
            Action::Press if s.presses + 1 >= 3 => Status::Silenced,
            _ => before,
        };
        if action == Action::Press {
            s.presses += 1;
        }
        s.status = left;
        let read = if self.has("follow_ons_read_the_status_the_move_leaves") { left } else { before };
        let (nudge, arm, cancel) = follows(action, read);
        let kept = if self.has("the_commit_keeps_what_the_step_worked_out") {
            Kept::Worked { nudge, arm, cancel }
        } else {
            Kept::Text
        };
        let at = s.log.len() as u8;
        s.log.push(Commit { action, before, left, kept, caused_by });
        // Timers ride in the commit itself, so they change with it.
        if arm {
            s.armed = Some(at);
        }
        if cancel {
            s.armed = None;
        }
        if nudge && matches!(kept, Kept::Worked { .. }) {
            s.pending.push(at);
        }
        if matches!(kept, Kept::Text) && action != Action::Nudge {
            s.pending.push(at);
        }
    }
}

impl Model for StatusLeft {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State {
            status: Status::Quiet,
            presses: 0,
            log: vec![],
            pending: vec![],
            armed: None,
            requests: 0,
            fires: 0,
            crashes: 0,
            copies: 0,
        }]
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        steps.extend([Action::Ring, Action::Touch, Action::Press].map(Step::Request));
        for at in 0..s.log.len() as u8 {
            steps.extend([Step::Deliver(at), Step::DeliverAgain(at)]);
        }
        steps.extend([Step::Fire, Step::Crash]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            Step::Request(action) => {
                let may = match action {
                    Action::Ring => s.status == Status::Quiet,
                    Action::Touch => matches!(s.status, Status::Quiet | Status::Ringing),
                    Action::Press => s.status == Status::Ringing,
                    Action::Nag | Action::Nudge => false,
                };
                if !may || s.requests >= self.size.requests {
                    return None;
                }
                next.requests += 1;
                self.commit(&mut next, action, None);
            }
            Step::Deliver(at) => {
                let place = s.pending.iter().position(|one| *one == at)?;
                next.pending.remove(place);
                let commit = s.log[at as usize];
                // Read when it goes, without the rule that keeps what the step worked out.
                if !self.sends_a_nudge(s, &commit) {
                    return Some(next);
                }
                self.commit(&mut next, Action::Nudge, Some(at));
            }
            Step::DeliverAgain(at) => {
                let delivered = s.log.iter().any(|commit| commit.caused_by == Some(at) && commit.action == Action::Nudge);
                if !delivered || s.copies >= self.size.copies {
                    return None;
                }
                next.copies += 1;
                if !self.has("a_nudge_is_deduped_by_its_key") {
                    self.commit(&mut next, Action::Nudge, Some(at));
                }
            }
            // A fire applies only while its arming is live, and spends it; the nag moves only a ringing pager.
            Step::Fire => {
                let arming = s.armed?;
                if s.fires >= self.size.fires {
                    return None;
                }
                next.fires += 1;
                next.armed = None;
                if s.status == Status::Ringing {
                    self.commit(&mut next, Action::Nag, Some(arming));
                }
            }
            Step::Crash => {
                if s.crashes >= self.size.crashes {
                    return None;
                }
                next.crashes += 1;
                next.pending = if self.has("a_restore_works_out_what_is_pending_from_the_log") {
                    self.pending_in_the_log(s)
                } else {
                    vec![]
                };
            }
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for StatusLeft {
    fn title() -> &'static str {
        "status-left-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size { name: size.into(), requests: 5, fires: 1, crashes: 0, copies: 1 };
        let mut chosen = match size {
            "default" => base,
            "crash" => Size { crashes: 1, ..base },
            "longer" => Size { requests: 6, fires: 2, crashes: 1, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "REQUESTS" => chosen.requests = number,
                "FIRES" => chosen.fires = number,
                "CRASHES" => chosen.crashes = number,
                "COPIES" => chosen.copies = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        format!(
            "one pager, size {} (REQUESTS {}, FIRES {}, CRASHES {}, COPIES {}){}",
            self.size.name,
            self.size.requests,
            self.size.fires,
            self.size.crashes,
            self.size.copies,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
