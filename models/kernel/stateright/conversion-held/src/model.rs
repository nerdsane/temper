//! One record, one timer armed by it and one intent to it, across up to two deploys. A version names its statuses, its timer's action and
//! its converter from the last, and declares the states it holds, which its own moves are drawn from: a move writes only a state its
//! version declares, since a version's actions are typed against its own status sum (S-IR-01, S-EVOLVE-02's "every move is checked"). Converting a record is its own journaled move, made just before its next move or by a background pass, and
//! a read sees it as the converters map it and writes nothing. S-EVOLVE-02 is admission's proof of each bundle, so a model can't stand for
//! it, and this holds what that proof has to keep: what no admitted version may do to what the old one allows.

use small::{Rule, Small};
use stateright::{Model, Property};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Status {
    Open,
    Paid,
    Shipped,
    Quarantined,
}

/// What a version's converter does with a status of the last version.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Conversion {
    To(Status),
    Quarantine,
    /// Nothing is said of this status: a version with this anywhere strands what stands in it.
    Unmapped,
}

/// One version of the app: what it declares.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Version {
    /// The statuses it declares (S-IR-01: one status field of a payload-free sum). Quarantine is the kernel's, outside every version.
    pub states: &'static [Status],
    pub open: Conversion,
    pub paid: Conversion,
    pub shipped: Conversion,
    /// Whether it still has the timer's action, or else its converter maps a pending fire onto one it has.
    pub timer_action: Conversion,
}

/// The versions a size can deploy, in order. Version 0 is what serves first and converts nothing.
pub const VERSIONS: [Version; 3] = [
    Version { states: &[Status::Open, Status::Paid, Status::Shipped], open: Conversion::To(Status::Open), paid: Conversion::To(Status::Paid), shipped: Conversion::To(Status::Shipped), timer_action: Conversion::To(Status::Paid) },
    // Version 1 merges Shipped into Paid, and quarantines nothing. It holds no Shipped, so nothing under it ships.
    Version { states: &[Status::Open, Status::Paid], open: Conversion::To(Status::Open), paid: Conversion::To(Status::Paid), shipped: Conversion::To(Status::Paid), timer_action: Conversion::To(Status::Paid) },
    // Version 2 can't hold Paid: it sends such a record to Quarantine, until a later version or an owner lets it out. It ships from Open.
    Version { states: &[Status::Open, Status::Shipped], open: Conversion::To(Status::Open), paid: Conversion::Quarantine, shipped: Conversion::To(Status::Shipped), timer_action: Conversion::To(Status::Open) },
];

/// A version the admission check must refuse: it drops Paid and says nothing of what stands there.
pub const STRANDING: Version =
    Version { states: &[Status::Open, Status::Shipped], open: Conversion::To(Status::Open), paid: Conversion::Unmapped, shipped: Conversion::To(Status::Shipped), timer_action: Conversion::Unmapped };

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Row {
    Move { from: Status, to: Status, version: u8 },
    Converted { from_version: u8, to_version: u8, to: Status },
    Fired { version: u8, on: Status },
    IntentApplied { version: u8 },
    IntentRefused,
    OutcomeHeld,
    Released { to: Status, version: u8 },
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    /// The versions deployed so far, by what they are.
    pub deployed: Vec<Version>,
    pub status: Status,
    /// What the record is as last written, and under which version.
    pub written_under: u8,
    pub log: Vec<Row>,
    pub timer_pending: bool,
    pub intent_pending: bool,
    pub outcome_pending: bool,
    /// The record's one field, which nothing here but a move changes, and which Quarantine keeps.
    pub data_kept: bool,
    /// Ghost: a deploy's own commit wrote a record.
    pub deploy_wrote: bool,
    /// Ghost: a read wrote.
    pub read_wrote: bool,
    /// Ghost: the outcome arrived while the record stood in Quarantine, set where it arrives (S-EVOLVE-15: "journaled and held").
    pub outcome_came_while_quarantined: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Deploy(u8),
    DeployStranding,
    Pay,
    Ship,
    Convert,
    Fire,
    DeliverIntent,
    OutcomeArrives,
    Release,
    Read,
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub versions: u8,
    pub moves: u8,
    pub stranding_proposed: bool,
}

#[derive(Clone, Debug)]
pub struct ConversionModel {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "a_version_is_checked_against_the_old",
        entry: "S-EVOLVE-02",
        says: "admission proves over every state the old version allows, so a version that strands one is refused",
        breaks: &["no_record_stands_where_its_version_says_nothing"],
        size: "stranding",
    },
    Rule {
        name: "a_move_converts_first",
        entry: "S-EVOLVE-03, S-EVOLVE-10",
        says: "a record reaches a move's bundle only through its conversion, made just before the move",
        breaks: &["each_move_runs_on_a_record_of_its_own_version"],
        size: "default",
    },
    Rule {
        name: "each_converter_in_turn",
        entry: "S-EVOLVE-10",
        says: "a record last written under an earlier version reaches the served one through each later version's converter in turn",
        breaks: &["each_conversion_goes_one_version_at_a_time"],
        size: "default",
    },
    Rule {
        name: "a_deploy_writes_no_record",
        entry: "S-EVOLVE-03",
        says: "a deploy copies no app data and writes no record",
        breaks: &["no_deploy_wrote_a_record"],
        size: "default",
    },
    Rule {
        name: "a_read_writes_nothing",
        entry: "S-EVOLVE-03, S-READ-02",
        says: "every read before a conversion sees the record as the converters map it, and writes nothing",
        breaks: &["no_read_wrote"],
        size: "default",
    },
    Rule {
        name: "quarantine_holds_moves",
        entry: "S-EVOLVE-15",
        says: "a quarantined record takes no move but its release",
        breaks: &["a_quarantined_record_takes_nothing_but_its_release"],
        size: "default",
    },
    Rule {
        name: "quarantine_holds_timers",
        entry: "S-EVOLVE-15, S-WORK-03",
        says: "a quarantined record fires no timer",
        breaks: &["a_quarantined_record_takes_nothing_but_its_release"],
        size: "default",
    },
    Rule {
        name: "quarantine_refuses_intents",
        entry: "S-EVOLVE-15",
        says: "an intent or message to a quarantined record is refused, with a typed reason naming Quarantine",
        breaks: &["a_quarantined_record_takes_nothing_but_its_release"],
        size: "default",
    },
    Rule {
        name: "a_release_lands_in_a_valid_state",
        entry: "S-EVOLVE-15",
        says: "a record leaves Quarantine only into a state its version holds",
        breaks: &["a_release_lands_in_a_state_of_the_served_version"],
        size: "default",
    },
    Rule {
        name: "a_late_fire_is_handled_by_the_served_version",
        entry: "S-EVOLVE-10",
        says: "a timer created under an earlier version fires as the served version's converter maps it, never by the version that created it",
        breaks: &["each_fire_runs_under_what_is_served"],
        size: "default",
    },
];

impl ConversionModel {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    pub fn served(s: &State) -> u8 {
        s.deployed.len() as u8 - 1
    }

    /// Whether a version declares this status.
    pub fn holds(version: &Version, status: Status) -> bool {
        version.states.contains(&status)
    }

    /// Admission of `new` over every state `old` allows (S-EVOLVE-02): each status `old` declares is taken to one `new` declares, or sent to
    /// Quarantine, and a pending timer, which every state may hold, names an action `new` has or maps. A converter that says nothing of a
    /// status, or of the timer's action, strands what stands there, and the version is refused.
    pub fn admits(old: &Version, new: &Version) -> bool {
        let lands = |conversion: Conversion| match conversion {
            Conversion::To(status) => Self::holds(new, status),
            Conversion::Quarantine => true,
            Conversion::Unmapped => false,
        };
        old.states.iter().all(|status| lands(Self::one_step(new, *status))) && lands(new.timer_action)
    }

    /// One version's converter, on a status of the one before.
    pub fn one_step(version: &Version, status: Status) -> Conversion {
        match status {
            Status::Open => version.open,
            Status::Paid => version.paid,
            Status::Shipped => version.shipped,
            Status::Quarantined => Conversion::Quarantine,
        }
    }

    /// What a read sees: the record as each later version's converter maps it, in turn, and writes nothing.
    pub fn as_mapped(s: &State) -> Conversion {
        let mut at = s.status;
        for version in &s.deployed[s.written_under as usize + 1..] {
            match Self::one_step(version, at) {
                Conversion::To(status) => at = status,
                Conversion::Quarantine => return Conversion::Quarantine,
                Conversion::Unmapped => return Conversion::Unmapped,
            }
        }
        Conversion::To(at)
    }

    fn converted(s: &State, up_to: u8) -> Option<(u8, Status)> {
        let mut at = s.status;
        for (i, version) in s.deployed.iter().enumerate().take(up_to as usize + 1).skip(s.written_under as usize + 1) {
            match Self::one_step(version, at) {
                Conversion::To(status) => at = status,
                Conversion::Quarantine => return Some((i as u8, Status::Quarantined)),
                Conversion::Unmapped => return None,
            }
        }
        Some((up_to, at))
    }

    pub fn at_rest(&self, s: &State) -> bool {
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps
            .into_iter()
            .filter(|step| matches!(step, Step::Convert | Step::Fire | Step::DeliverIntent | Step::OutcomeArrives))
            .all(|step| self.next_state(s, step).is_none_or(|t| t == *s))
    }
}

impl Model for ConversionModel {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State {
            deployed: vec![VERSIONS[0]],
            status: Status::Open,
            written_under: 0,
            log: vec![],
            timer_pending: true,
            intent_pending: true,
            outcome_pending: true,
            data_kept: true,
            deploy_wrote: false,
            read_wrote: false,
            outcome_came_while_quarantined: false,
        }]
    }

    fn actions(&self, _: &State, steps: &mut Vec<Step>) {
        for version in 1..self.size.versions {
            steps.push(Step::Deploy(version));
        }
        if self.size.stranding_proposed {
            steps.push(Step::DeployStranding);
        }
        steps.extend([Step::Pay, Step::Ship, Step::Convert, Step::Fire, Step::DeliverIntent, Step::OutcomeArrives, Step::Release, Step::Read]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        let served = Self::served(s);
        let behind = s.written_under < served;
        let quarantined = s.status == Status::Quarantined;
        match step {
            Step::Deploy(version) => {
                if version as usize != s.deployed.len() {
                    return None;
                }
                if self.has("a_version_is_checked_against_the_old") && !Self::admits(&s.deployed[served as usize], &VERSIONS[version as usize]) {
                    return None;
                }
                next.deployed.push(VERSIONS[version as usize]);
                if !self.has("a_deploy_writes_no_record") {
                    // Every record converted inside the deploy's own move.
                    next.deploy_wrote = true;
                    let (reached, status) = Self::converted(&next, version)?;
                    next.status = status;
                    next.written_under = reached;
                }
            }
            Step::DeployStranding => {
                if s.deployed.contains(&STRANDING) {
                    return None;
                }
                // Admission looks at every state the old version allows, not at this one record's. Paid is one, so it's refused.
                if self.has("a_version_is_checked_against_the_old") && !Self::admits(&s.deployed[served as usize], &STRANDING) {
                    return None;
                }
                next.deployed.push(STRANDING);
            }
            Step::Pay | Step::Ship => {
                if quarantined && self.has("quarantine_holds_moves") {
                    return None;
                }
                if behind && self.has("a_move_converts_first") {
                    return None;
                }
                let from = s.status;
                let version = &s.deployed[served as usize];
                // The served version's own table: ship from Paid, or from Open where it holds no Paid. Each version's actions start
                // and end only in statuses it declares, so a version with no Shipped has no Ship (the loader and the skin's
                // typechecker hold this, S-IR-01). A move out of Quarantine, which only the rule's removal lets in, is the kernel's.
                let to = match (step, from) {
                    (Step::Pay, Status::Open) => Status::Paid,
                    (Step::Ship, Status::Paid) => Status::Shipped,
                    (Step::Ship, Status::Open) if !Self::holds(version, Status::Paid) => Status::Shipped,
                    (_, Status::Quarantined) => Status::Paid,
                    _ => return None,
                };
                if from != Status::Quarantined && !(Self::holds(version, from) && Self::holds(version, to)) {
                    return None;
                }
                if s.log.iter().filter(|row| matches!(row, Row::Move { .. })).count() >= self.size.moves as usize {
                    return None;
                }
                next.status = to;
                next.written_under = served;
                next.log.push(Row::Move { from, to, version: served });
            }
            // Its own journaled move: one version further, or all the way if the rule's gone.
            Step::Convert => {
                if !behind || quarantined {
                    return None;
                }
                let target = if self.has("each_converter_in_turn") { s.written_under + 1 } else { served };
                let (reached, status) = if self.has("each_converter_in_turn") {
                    Self::converted(s, target)?
                } else {
                    // Straight to the served version's own reading of this status, passing over the versions between.
                    match Self::one_step(&s.deployed[target as usize], s.status) {
                        Conversion::To(status) => (target, status),
                        Conversion::Quarantine => (target, Status::Quarantined),
                        Conversion::Unmapped => return None,
                    }
                };
                next.log.push(Row::Converted { from_version: s.written_under, to_version: reached, to: status });
                next.status = status;
                next.written_under = reached;
            }
            Step::Fire => {
                if !s.timer_pending {
                    return None;
                }
                if quarantined && self.has("quarantine_holds_timers") {
                    return None;
                }
                if behind && !quarantined {
                    return None;
                }
                let version = if self.has("a_late_fire_is_handled_by_the_served_version") { served } else { s.written_under.min(0) };
                next.timer_pending = false;
                next.log.push(Row::Fired { version, on: s.status });
            }
            Step::DeliverIntent => {
                if !s.intent_pending {
                    return None;
                }
                if quarantined && self.has("quarantine_refuses_intents") {
                    next.intent_pending = false;
                    next.log.push(Row::IntentRefused);
                    return Some(next);
                }
                if behind && !quarantined {
                    return None;
                }
                next.intent_pending = false;
                next.log.push(Row::IntentApplied { version: served });
            }
            // An outcome that comes for a quarantined record is journaled and held, and one for any other goes to its handler.
            Step::OutcomeArrives => {
                if !s.outcome_pending {
                    return None;
                }
                next.outcome_pending = false;
                next.outcome_came_while_quarantined = quarantined;
                if quarantined {
                    next.log.push(Row::OutcomeHeld);
                }
            }
            // A journaled owner move that passes the record's rules.
            Step::Release => {
                if !quarantined {
                    return None;
                }
                let to = if self.has("a_release_lands_in_a_valid_state") {
                    Status::Open
                } else {
                    // Back where it was, whatever the served version holds.
                    Status::Paid
                };
                next.status = to;
                next.written_under = served;
                next.log.push(Row::Released { to, version: served });
            }
            Step::Read => {
                if !self.has("a_read_writes_nothing") && behind {
                    next.read_wrote = true;
                    return Some(next);
                }
                return None;
            }
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for ConversionModel {
    fn title() -> &'static str {
        "conversion-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size { name: size.into(), versions: 3, moves: 2, stranding_proposed: false };
        let mut chosen = match size {
            "default" => base,
            "stranding" => Size { versions: 1, stranding_proposed: true, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "VERSIONS" => chosen.versions = number,
                "MOVES" => chosen.moves = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "one record, a timer, an intent and an outcome, size {} (VERSIONS {}, MOVES {}, STRANDING_PROPOSED {}){}",
            c.name,
            c.versions,
            c.moves,
            c.stranding_proposed,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}

