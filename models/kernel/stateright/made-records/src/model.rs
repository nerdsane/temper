//! Records made by messages (decision 146): a sender's commit holds makes, each naming a type, an id and its inputs, and
//! each goes to the actor its type and id name. The id is one the sender gives, its own, or one the kernel mints at the
//! sender's commit (decisions 174 and 191 (p)), a digest of the sending actor's full name, the commit's key, its position
//! in that actor's log and the make's step among its follow-ons, which the commit stores with the made type. A make on an
//! absent record runs that type's first move and the record exists; a make on a record that is there is refused as a
//! create onto an existing id is; a make if missing on a record that is there answers that it is there already and writes
//! nothing. Copies are sent until the sender's log journals how the make ended, and they can be lost, repeated and late,
//! and so can the answers. A holder that dies loses nothing its commit holds: its next holder sends the same makes again.
//! Between the commit and a delivery a new bundle may be deployed, and a caller may ask for a first move under an id in
//! the minted form.

use small::{Rule, Small};
use stateright::{Model, Property};

/// A record type that a make can name.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Ticket,
    Pass,
    Venue,
}

/// The type of a record that sends makes. Two types may hold records under one id, so the sending actor is named by both.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum SenderKind {
    Shift,
    Desk,
}

/// One sending actor's commit: its record's full name, the key the commit holds and its position in that actor's log.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sender {
    pub kind: SenderKind,
    pub id: u8,
    pub key: u8,
    pub position: u8,
}

/// The id a make names its record by, as an actor's name holds it.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Id {
    /// An id the sender gives, its own, which several types may share.
    Given(u8),
    /// An id the kernel minted: a digest of what it names, held here as the parts the digest is taken over, since a
    /// digest only stands for them. `by` is the sending record's type, which the digest takes with its id.
    Minted { by: Option<SenderKind>, sender: u8, key: u8, position: u8, step: u8 },
}

/// The key a caller's own first move is journaled under in a receiver's log, which is no make's.
pub const CALLERS_KEY: u8 = u8::MAX;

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

/// How a make names its record's id.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MadeId {
    /// The sender gives it: its own id, which several types may share.
    Given(u8),
    /// The kernel mints it at the sender's commit, from that commit and this make's step among its follow-ons.
    Minted { step: u8 },
}

/// One make, as the sender's commit holds it: its key is its place among all makes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Make {
    pub kind: Kind,
    pub id: MadeId,
    pub if_missing: bool,
    /// The commit that holds it, by its place in the size's senders.
    pub sender: u8,
    /// The type a bundle deployed after its commit would read for it, if that type changed.
    pub deployed_kind: Kind,
}

/// One receiving actor: the record it holds, if any, as made by which make, and its log of decisions by key.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Receiver {
    /// The kind and the key of the make whose first move made the record this actor holds, or the caller's key.
    pub made_by: Option<(Kind, u8)>,
    pub log: Vec<(u8, Decision)>,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    /// One receiver per actor, by the actor's name: a type and an id, or an id alone without the rule that names it so.
    pub receivers: Vec<((Option<Kind>, Id), Receiver)>,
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
    /// A new bundle is served, deployed after the senders' commits.
    pub deployed: bool,
    /// A caller asked for a first move under the minted form of an id, and how it ended: refused, or made.
    pub caller_asked: Option<bool>,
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
    /// A new bundle is deployed, which would read another type for a make than its commit holds.
    Deploy,
    /// A caller asks for a ticket's first move under the id the kernel mints for make 0, given as text in the request.
    CallerAsks,
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub senders: Vec<Sender>,
    pub makes: Vec<Make>,
    /// How many copies of one make may be sent.
    pub copies: u8,
    pub losses: u8,
    pub crashes: u8,
    /// Whether a bundle is deployed between the commits and a delivery, and whether a caller asks under a minted id.
    pub deploys: bool,
    pub callers: bool,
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
    Rule {
        name: "a_minted_id_takes_the_senders_full_name",
        entry: "S-WORK-05, decision 174, DST-FINDINGS 173",
        says: "the digest a minted id is takes the sending record's type with its id, so two types' records under one id mint apart",
        breaks: &["a_minted_make_is_never_turned_back", "each_make_makes_at_most_one_record"],
        size: "minted",
    },
    Rule {
        name: "the_commit_stores_the_made_type",
        entry: "S-WORK-05, S-COMMIT-05",
        says: "a make goes to the type its commit stored, not the one the bundle served at its delivery reads",
        breaks: &["a_record_is_of_the_type_its_commit_names", "each_make_makes_at_most_one_record"],
        size: "minted",
    },
    Rule {
        name: "a_given_id_in_the_minted_form_is_refused",
        entry: "S-COMMIT-04, S-IR-05, decision 191 (p)",
        says: "a caller's id in the form the kernel mints is refused, so a minted id names no record but its make's (a sender gives only its own id)",
        breaks: &["a_minted_make_is_never_turned_back"],
        size: "minted",
    },
];

impl MadeRecords {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    pub fn make(&self, key: u8) -> Make {
        self.size.makes[key as usize]
    }

    /// The id the kernel mints for a make at its sender's commit: a digest of the sending actor, by its type and id, the
    /// commit's key, its position and the make's step.
    pub fn minted(&self, key: u8, step: u8) -> Id {
        let sender = self.size.senders[self.make(key).sender as usize];
        let by = self.has("a_minted_id_takes_the_senders_full_name").then_some(sender.kind);
        Id::Minted { by, sender: sender.id, key: sender.key, position: sender.position, step }
    }

    /// The type a make's record is, as its commit holds it.
    pub fn committed_kind(&self, key: u8) -> Kind {
        self.make(key).kind
    }

    /// The type a make is delivered as: its commit's, or, without the rule that stores it, the one the bundle served
    /// when the copy is delivered reads.
    pub fn delivered_kind(&self, s: &State, key: u8) -> Kind {
        let make = self.make(key);
        if s.deployed && !self.has("the_commit_stores_the_made_type") { make.deployed_kind } else { make.kind }
    }

    /// The actor a make reaches, by its name, when it is delivered in this state.
    pub fn actor_of(&self, s: &State, key: u8) -> (Option<Kind>, Id) {
        let make = self.make(key);
        let kind = self.has("an_actor_is_named_by_type_and_id").then_some(self.delivered_kind(s, key));
        let id = match make.id {
            MadeId::Given(id) => Id::Given(id),
            MadeId::Minted { step } => self.minted(key, step),
        };
        (kind, id)
    }

    /// Whether this make's id is one the kernel mints.
    pub fn is_minted(&self, key: u8) -> bool {
        (key as usize) < self.size.makes.len() && matches!(self.make(key).id, MadeId::Minted { .. })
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

    fn receiver<'a>(&self, s: &'a mut State, name: (Option<Kind>, Id)) -> &'a mut Receiver {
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
            deployed: false,
            caller_asked: None,
        }]
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        for key in 0..self.size.makes.len() as u8 {
            steps.extend([Step::Send(key), Step::Deliver(key), Step::LoseCopy(key), Step::EndUnknown(key)]);
        }
        for (key, decision) in &s.answers {
            steps.extend([Step::Hear(*key, *decision), Step::LoseAnswer(*key, *decision)]);
        }
        steps.extend([Step::Crash, Step::Deploy, Step::CallerAsks]);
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
                let kind = self.delivered_kind(s, key);
                let name = self.actor_of(s, key);
                let receiver = self.receiver(&mut next, name);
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
                            receiver.made_by = Some((kind, key));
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
            Step::Deploy => {
                if !self.size.deploys || s.deployed {
                    return None;
                }
                next.deployed = true;
            }
            // The caller's request names a ticket by the id make 0 is minted under, so its first move would hold that
            // id before the make arrives, unless the door refuses an id in the minted form.
            Step::CallerAsks => {
                let MadeId::Minted { step } = self.make(0).id else {
                    return None;
                };
                if !self.size.callers || s.caller_asked.is_some() {
                    return None;
                }
                if self.has("a_given_id_in_the_minted_form_is_refused") {
                    next.caller_asked = Some(false);
                } else {
                    next.caller_asked = Some(true);
                    let kind = self.has("an_actor_is_named_by_type_and_id").then_some(Kind::Ticket);
                    let receiver = self.receiver(&mut next, (kind, self.minted(0, step)));
                    if receiver.made_by.is_none() {
                        receiver.made_by = Some((Kind::Ticket, CALLERS_KEY));
                        receiver.log.push((CALLERS_KEY, Decision::Made));
                    }
                }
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
        let given = |kind, id, if_missing, sender| Make { kind, id: MadeId::Given(id), if_missing, sender, deployed_kind: kind };
        let senders = vec![
            Sender { kind: SenderKind::Shift, id: 1, key: 0, position: 0 },
            Sender { kind: SenderKind::Desk, id: 1, key: 0, position: 0 },
        ];
        // Two senders' makes: the first makes a ticket under id 0 and its venue if missing; the second makes a ticket onto
        // the same id, a pass under it, and the same venue if missing.
        let base = Size {
            name: size.into(),
            senders: senders.clone(),
            makes: vec![
                given(Kind::Ticket, 0, false, 0),
                given(Kind::Venue, 0, true, 0),
                given(Kind::Ticket, 0, false, 1),
                given(Kind::Pass, 0, false, 1),
                given(Kind::Venue, 0, true, 1),
            ],
            copies: 2,
            losses: 1,
            crashes: 0,
            deploys: false,
            callers: false,
        };
        // Makes under ids the kernel mints (decision 174): a shift's commit makes two tickets, its makes at steps 0 and 1,
        // and a desk under the shift's id, whose commit holds the same key at the same position, makes one at step 0, as
        // one caller's key asked of both would. A bundle deployed after the commits would read make 0 as a pass, and a
        // caller asks for a ticket under the id make 0 is minted under.
        let minted = |kind, step, sender, deployed_kind| Make {
            kind,
            id: MadeId::Minted { step },
            if_missing: false,
            sender,
            deployed_kind,
        };
        let mints = Size {
            name: size.into(),
            senders,
            makes: vec![
                minted(Kind::Ticket, 0, 0, Kind::Pass),
                minted(Kind::Ticket, 1, 0, Kind::Ticket),
                minted(Kind::Ticket, 0, 1, Kind::Ticket),
            ],
            copies: 2,
            losses: 1,
            crashes: 0,
            deploys: true,
            callers: true,
        };
        let mut chosen = match size {
            "default" => base,
            "crash" => Size { crashes: 1, ..base },
            "losses" => Size { losses: 2, ..base },
            "minted" => mints,
            "minted-crash" => Size { crashes: 1, ..mints },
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
            "makes from two senders, size {} (SENDERS {:?}, MAKES {:?}, COPIES {}, LOSSES {}, CRASHES {}, DEPLOYS {}, CALLERS {}){}",
            self.size.name,
            self.size.senders,
            self.size.makes,
            self.size.copies,
            self.size.losses,
            self.size.crashes,
            self.size.deploys,
            self.size.callers,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
