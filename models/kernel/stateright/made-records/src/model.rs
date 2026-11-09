//! Records made by messages (decision 146): a sender's commit holds makes, each naming a type, an id the sender gives and
//! its inputs, and each goes to the actor its type and id name. A make on an absent record runs that type's first move and
//! the record exists; a make on a record that is there is refused as a create onto an existing id is; a make if missing on
//! a record that is there answers that it is there already and writes nothing. Copies are sent until the sender's log
//! journals how the make ended, and they can be lost, repeated and late, and so can the answers. A holder that dies loses
//! nothing its commit holds: its next holder sends the same makes again.

use small::{Rule, Small};
use stateright::{Model, Property};

/// A record type that a make can name.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Ticket,
    Pass,
    Venue,
}

/// How a receiver decided a make, which its log keeps beside the make's key.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Decision {
    /// The record was absent, and this make's first move made it.
    Made,
    /// A make if missing found the record there, and wrote nothing.
    There,
    /// A plain make found the record there, and was refused.
    Refused,
}

/// What a sender's log journals of one make.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Heard {
    Decided(Decision),
    Unknown,
}

/// The path a sender goes on by, from what it journaled.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Path {
    Applied,
    Refused,
    Lost,
}

/// One make, as the sender's commit holds it: its key is its place among all makes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Make {
    pub kind: Kind,
    /// The id the sender gives, which several types may share.
    pub id: u8,
    pub if_missing: bool,
}

/// One receiving actor: the record it holds, if any, as made by which make, and its log of decisions by key.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Receiver {
    /// The kind and the key of the make whose first move made the record this actor holds.
    pub made_by: Option<(Kind, u8)>,
    pub log: Vec<(u8, Decision)>,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    /// One receiver per actor, by the actor's name: a type and an id, or an id alone without the rule that names it so.
    pub receivers: Vec<((Option<Kind>, u8), Receiver)>,
    /// Copies of each make on their way, by key, and how many each has had sent.
    pub copies: Vec<u8>,
    pub sent: Vec<u8>,
    /// Answers on their way back, as (key, decision).
    pub answers: Vec<(u8, Decision)>,
    /// What each sender's log journaled of each make, and the path it went on by.
    pub heard: Vec<Option<(Heard, Path)>>,
    pub losses: u8,
    pub crashes: u8,
    /// A copy reached a receiver that had decided its make already.
    pub answered_again: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// A holder of the sender sends a copy of a make its log holds and has not journaled.
    Send(u8),
    /// A copy reaches its receiver, which decides it in its own commit, or answers from that commit if it has one.
    Deliver(u8),
    /// The sender's holder hears an answer and journals it.
    Hear(u8, Decision),
    /// A copy or an answer is lost.
    LoseCopy(u8),
    LoseAnswer(u8, Decision),
    /// The resend bound passed with nothing heard, so the sender's log journals unknown.
    EndUnknown(u8),
    /// The sender's holder dies: what is on the wire stays, and the next holder sends from the log.
    Crash,
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub makes: Vec<Make>,
    /// How many copies of one make may be sent.
    pub copies: u8,
    pub losses: u8,
    pub crashes: u8,
}

#[derive(Clone, Debug)]
pub struct MadeRecords {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "a_receiver_answers_a_key_it_holds_from_its_log",
        entry: "S-WORK-05, S-COMMIT-03",
        says: "a copy of a make the receiver has decided is answered from that decision, and commits nothing more",
        breaks: &["each_key_is_decided_once", "a_sender_hears_what_its_receiver_decided"],
        size: "default",
    },
    Rule {
        name: "an_actor_is_named_by_type_and_id",
        entry: "S-COMMIT-04, decision 146",
        says: "a make reaches the actor its type and its id name, so one id names a record of each type",
        breaks: &["a_make_is_turned_back_only_by_its_own_types_record"],
        size: "default",
    },
    Rule {
        name: "a_make_if_missing_writes_nothing_on_a_record_there",
        entry: "decision 146",
        says: "a make if missing that finds its record answers that it is there and writes nothing",
        breaks: &["a_record_is_as_its_first_make_made_it", "each_record_is_made_once"],
        size: "default",
    },
    Rule {
        name: "a_record_there_takes_the_applied_path_if_missing",
        entry: "decision 146's default",
        says: "a make if missing whose record is there goes on by its applied path, since what it asked for stands",
        breaks: &["a_sender_goes_on_by_what_its_record_came_to"],
        size: "default",
    },
    Rule {
        name: "the_next_holder_sends_what_the_log_holds",
        entry: "S-WORK-05",
        says: "a holder that restores a commit sends its makes again until each is journaled",
        breaks: &["at_rest_every_make_has_ended"],
        size: "crash",
    },
];

impl MadeRecords {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    pub fn make(&self, key: u8) -> Make {
        self.size.makes[key as usize]
    }

    /// The actor a make reaches, by its name.
    pub fn actor_of(&self, key: u8) -> (Option<Kind>, u8) {
        let make = self.make(key);
        let kind = self.has("an_actor_is_named_by_type_and_id").then_some(make.kind);
        (kind, make.id)
    }

    /// The path a sender goes on by, from what it heard of this make.
    pub fn path_of(&self, key: u8, heard: Heard) -> Path {
        match heard {
            Heard::Decided(Decision::Made) => Path::Applied,
            Heard::Decided(Decision::There)
                if self.make(key).if_missing && self.has("a_record_there_takes_the_applied_path_if_missing") =>
            {
                Path::Applied
            }
            Heard::Decided(_) => Path::Refused,
            Heard::Unknown => Path::Lost,
        }
    }

    pub fn at_rest(&self, s: &State) -> bool {
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps
            .into_iter()
            .filter(|step| !matches!(step, Step::Crash | Step::LoseCopy(_) | Step::LoseAnswer(..)))
            .all(|step| self.next_state(s, step).is_none_or(|t| t == *s))
    }

    fn receiver<'a>(&self, s: &'a mut State, key: u8) -> &'a mut Receiver {
        let name = self.actor_of(key);
        let at = s.receivers.iter().position(|(one, _)| *one == name).unwrap_or_else(|| {
            s.receivers.push((name, Receiver::default()));
            s.receivers.sort_by_key(|(one, _)| *one);
            s.receivers.iter().position(|(one, _)| *one == name).unwrap_or(0)
        });
        &mut s.receivers[at].1
    }
}

impl Model for MadeRecords {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        let makes = self.size.makes.len();
        vec![State {
            receivers: vec![],
            copies: vec![0; makes],
            sent: vec![0; makes],
            answers: vec![],
            heard: vec![None; makes],
            losses: 0,
            crashes: 0,
            answered_again: false,
        }]
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        for key in 0..self.size.makes.len() as u8 {
            steps.extend([Step::Send(key), Step::Deliver(key), Step::LoseCopy(key), Step::EndUnknown(key)]);
        }
        for (key, decision) in &s.answers {
            steps.extend([Step::Hear(*key, *decision), Step::LoseAnswer(*key, *decision)]);
        }
        steps.push(Step::Crash);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            Step::Send(key) => {
                let k = key as usize;
                // With no restore that sends again, only the first holder's one send goes.
                let may = if self.has("the_next_holder_sends_what_the_log_holds") {
                    s.sent[k] < self.size.copies
                } else {
                    s.sent[k] == 0 && s.crashes == 0
                };
                if s.heard[k].is_some() || !may {
                    return None;
                }
                next.sent[k] += 1;
                next.copies[k] += 1;
            }
            Step::Deliver(key) => {
                let k = key as usize;
                if s.copies[k] == 0 {
                    return None;
                }
                next.copies[k] -= 1;
                let make = self.make(key);
                let answers_from_log = self.has("a_receiver_answers_a_key_it_holds_from_its_log");
                let writes_nothing = self.has("a_make_if_missing_writes_nothing_on_a_record_there");
                let receiver = self.receiver(&mut next, key);
                let kept = receiver.log.iter().find(|(held, _)| *held == key).map(|(_, decision)| *decision);
                let again = kept.is_some() && answers_from_log;
                let decision = match kept {
                    Some(decision) if answers_from_log => decision,
                    _ => {
                        let decision = match (receiver.made_by, make.if_missing) {
                            (None, _) => Decision::Made,
                            (Some(_), true) if writes_nothing => Decision::There,
                            (Some(_), true) => Decision::Made,
                            (Some(_), false) => Decision::Refused,
                        };
                        if decision == Decision::Made {
                            receiver.made_by = Some((make.kind, key));
                        }
                        receiver.log.push((key, decision));
                        decision
                    }
                };
                next.answered_again |= again;
                if !next.answers.contains(&(key, decision)) {
                    next.answers.push((key, decision));
                    next.answers.sort_by_key(|(one, decision)| (*one, *decision as u8));
                }
            }
            Step::Hear(key, decision) => {
                let at = s.answers.iter().position(|one| *one == (key, decision))?;
                next.answers.remove(at);
                if s.heard[key as usize].is_none() {
                    let heard = Heard::Decided(decision);
                    next.heard[key as usize] = Some((heard, self.path_of(key, heard)));
                }
            }
            Step::LoseCopy(key) => {
                if s.copies[key as usize] == 0 || s.losses >= self.size.losses {
                    return None;
                }
                next.copies[key as usize] -= 1;
                next.losses += 1;
            }
            Step::LoseAnswer(key, decision) => {
                let at = s.answers.iter().position(|one| *one == (key, decision))?;
                if s.losses >= self.size.losses {
                    return None;
                }
                next.answers.remove(at);
                next.losses += 1;
            }
            // Only once every copy it may send has gone, and none of them or their answers is still on its way.
            Step::EndUnknown(key) => {
                let k = key as usize;
                let on_the_way = s.copies[k] > 0 || s.answers.iter().any(|(one, _)| *one == key);
                if s.heard[k].is_some() || s.sent[k] < self.size.copies || on_the_way {
                    return None;
                }
                next.heard[k] = Some((Heard::Unknown, Path::Lost));
            }
            Step::Crash => {
                if s.crashes >= self.size.crashes {
                    return None;
                }
                next.crashes += 1;
            }
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for MadeRecords {
    fn title() -> &'static str {
        "made-records-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let make = |kind, id, if_missing| Make { kind, id, if_missing };
        // Two senders' makes: the first makes a ticket under id 0 and its venue if missing; the second makes a ticket onto
        // the same id, a pass under it, and the same venue if missing.
        let base = Size {
            name: size.into(),
            makes: vec![
                make(Kind::Ticket, 0, false),
                make(Kind::Venue, 0, true),
                make(Kind::Ticket, 0, false),
                make(Kind::Pass, 0, false),
                make(Kind::Venue, 0, true),
            ],
            copies: 2,
            losses: 1,
            crashes: 0,
        };
        let mut chosen = match size {
            "default" => base,
            "crash" => Size { crashes: 1, ..base },
            "losses" => Size { losses: 2, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "COPIES" => chosen.copies = number,
                "LOSSES" => chosen.losses = number,
                "CRASHES" => chosen.crashes = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        format!(
            "makes from two senders, size {} (MAKES {:?}, COPIES {}, LOSSES {}, CRASHES {}){}",
            self.size.name,
            self.size.makes,
            self.size.copies,
            self.size.losses,
            self.size.crashes,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
