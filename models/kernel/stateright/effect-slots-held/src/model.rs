//! One actor holding an entity group: a parent record and a child, which share the log and have a slot each. A parent's two effects and a child's
//! one go to destinations that can hang. A hung attempt ends only at its deadline, and a holder can be replaced, leaving a start with no end.
//! `docs/NOT-WIRED.md` names what this answers: `EffectsSoFar` keeps one in flight per log, where S-WORK-07's default gives a child its own slot
//! "so a record's stuck call delays only its own", and it says "the calls model has not grown to it". `calls` has one record. This has two.
//!
//! The held copy (C-11's default: `effect-slots` retired on 13 November) adds what the second plant round found nothing reads
//! (`../plant-round-2/RESULTS-2.md`, ES-1 to ES-4): that an effect ended had begun, began only once asked, began at most once, and
//! that an unknown is journaled only by a later holder and an end heard only by the life that began it. The journal keeps an
//! unknown apart from an end heard, and each ending carries, as a ghost of what happened, the life that began the attempt and the
//! life that journaled its ending, so a property reads who did it, not only that the slot came free.

use small::{Rule, Small};
use stateright::{Model, Property};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Record {
    Parent,
    Child,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Standing {
    /// Its commit hasn't happened.
    NotAsked,
    Waiting,
    /// Its start is journaled, under this life of the holder, and its end isn't.
    InFlight(u8),
    /// Its outcome is journaled, heard by the life that sent it. Ghost: `began` is the life that journaled its start and `by` the
    /// life that heard its end; the journal holds only the outcome.
    Ended { began: u8, by: u8 },
    /// Journaled unknown, by a holder that found a start with no end. Ghost: `began` is the life that journaled the start and `by`
    /// the life that journaled the unknown.
    Unknown { began: u8, by: u8 },
}

impl Standing {
    /// Whether its outcome is journaled, whichever way: its slot is free for good.
    pub fn over(self) -> bool {
        matches!(self, Standing::Ended { .. } | Standing::Unknown { .. })
    }
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    pub effects: Vec<Standing>,
    /// The order the commit log asked them in.
    pub asked: Vec<u8>,
    /// The order they started in.
    pub started: Vec<u8>,
    pub life: u8,
    pub crashes: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Ask(u8),
    Begin(u8),
    End(u8),
    /// A later holder finds a start with no end, and journals it unknown.
    Unknown(u8),
    Crash,
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    /// Each effect's record, by its number.
    pub effects: Vec<Record>,
    pub crashes: u8,
}

#[derive(Clone, Debug)]
pub struct EffectSlots {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "one_in_flight_per_record",
        entry: "S-WORK-07",
        says: "at most one effect per record is in flight",
        breaks: &["at_most_one_effect_is_in_flight_per_record"],
        size: "default",
    },
    Rule {
        name: "each_record_has_its_own_slot",
        entry: "S-WORK-07's default",
        says: "a child record's slot is its own, so a stuck call on its parent delays nothing of the child's, which `EffectsSoFar` doesn't do yet",
        breaks: &["a_stuck_call_delays_only_its_own_record"],
        size: "default",
    },
    Rule {
        name: "a_records_effects_go_in_log_order",
        entry: "S-WORK-07",
        says: "a second effect waits as a durable intent in log order",
        breaks: &["a_records_effects_start_in_log_order"],
        size: "default",
    },
    Rule {
        name: "a_start_with_no_end_ends_unknown",
        entry: "S-WORK-07",
        says: "a new holder that finds a start with no end journals it unknown, so its slot comes free",
        breaks: &["at_rest_every_effect_has_ended"],
        size: "crash",
    },
    // The three below are guards effect-slots has and names no rule for, so its races never took them out (ES-2 to ES-4).
    Rule {
        name: "an_effect_begins_only_from_its_waiting_intent",
        entry: "S-WORK-07",
        says: "an effect is performed only after its move's commit is confirmed, and its outcome, once journaled, is folded on replay and never performed again",
        breaks: &["nothing_begins_before_it_is_asked", "each_effect_begins_at_most_once"],
        size: "default",
    },
    Rule {
        name: "only_a_later_holder_journals_unknown",
        entry: "S-WORK-07",
        says: "a new holder that finds a start with no end journals it unknown: never the life that began it, which may still hear its end",
        breaks: &["only_a_later_holder_journals_unknown"],
        size: "crash",
    },
    Rule {
        name: "only_the_life_that_began_it_hears_its_end",
        entry: "S-WORK-07",
        says: "only the node that journaled a start sends that attempt, once, so only it can hear how it ended",
        breaks: &["each_end_is_heard_by_the_life_that_began_it"],
        size: "crash",
    },
];

impl EffectSlots {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    pub fn record_of(&self, effect: u8) -> Record {
        self.size.effects[effect as usize]
    }

    /// Whether this effect's turn has come: its slot is free, and nothing asked before it, of its record, waits.
    pub fn may_begin(&self, s: &State, effect: u8) -> bool {
        let from_its_intent = s.effects[effect as usize] == Standing::Waiting;
        // Without the rule, an effect not yet asked or already over may begin too; one in flight never begins twice at once.
        if !from_its_intent && (self.has("an_effect_begins_only_from_its_waiting_intent") || matches!(s.effects[effect as usize], Standing::InFlight(_))) {
            return false;
        }
        let shares = |other: u8| self.record_of(other) == self.record_of(effect) || !self.has("each_record_has_its_own_slot");
        let flying = |other: u8| matches!(s.effects[other as usize], Standing::InFlight(_));
        let slot_free = !self.has("one_in_flight_per_record") || !(0..s.effects.len() as u8).any(|other| other != effect && shares(other) && flying(other));
        let turn = !self.has("a_records_effects_go_in_log_order")
            || s.asked.iter().take_while(|one| **one != effect).all(|earlier| {
                !shares(*earlier) || !matches!(s.effects[*earlier as usize], Standing::Waiting)
            });
        slot_free && turn
    }

    pub fn at_rest(&self, s: &State) -> bool {
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps.into_iter().filter(|step| !matches!(step, Step::Crash)).all(|step| self.next_state(s, step).is_none_or(|t| t == *s))
    }
}

impl Model for EffectSlots {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State { effects: vec![Standing::NotAsked; self.size.effects.len()], asked: vec![], started: vec![], life: 0, crashes: 0 }]
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        for effect in 0..s.effects.len() as u8 {
            steps.extend([Step::Ask(effect), Step::Begin(effect), Step::End(effect), Step::Unknown(effect)]);
        }
        steps.push(Step::Crash);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            Step::Ask(effect) => {
                // One commit asks each effect: read off the log of what was asked, not only the journal's standing.
                if s.effects[effect as usize] != Standing::NotAsked || s.asked.contains(&effect) {
                    return None;
                }
                next.effects[effect as usize] = Standing::Waiting;
                next.asked.push(effect);
            }
            Step::Begin(effect) => {
                if !self.may_begin(s, effect) {
                    return None;
                }
                next.effects[effect as usize] = Standing::InFlight(s.life);
                next.started.push(effect);
            }
            // An attempt that ends, by an answer or at its deadline. Only the life that began it hears that.
            Step::End(effect) => {
                let Standing::InFlight(began) = s.effects[effect as usize] else { return None };
                if began != s.life && self.has("only_the_life_that_began_it_hears_its_end") {
                    return None;
                }
                next.effects[effect as usize] = Standing::Ended { began, by: s.life };
            }
            Step::Unknown(effect) => {
                let Standing::InFlight(life) = s.effects[effect as usize] else { return None };
                if (life == s.life && self.has("only_a_later_holder_journals_unknown")) || !self.has("a_start_with_no_end_ends_unknown") {
                    return None;
                }
                next.effects[effect as usize] = Standing::Unknown { began: life, by: s.life };
            }
            Step::Crash => {
                if s.crashes >= self.size.crashes {
                    return None;
                }
                next.crashes += 1;
                next.life += 1;
            }
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for EffectSlots {
    fn title() -> &'static str {
        "effect-slots-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size { name: size.into(), effects: vec![Record::Parent, Record::Parent, Record::Child], crashes: 0 };
        let mut chosen = match size {
            "default" => base,
            "crash" => Size { crashes: 1, ..base },
            "four" => Size { effects: vec![Record::Parent, Record::Child, Record::Parent, Record::Child], crashes: 1, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "CRASHES" => chosen.crashes = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        format!(
            "one actor of two records, size {} (EFFECTS {:?}, CRASHES {}){}",
            self.size.name,
            self.size.effects,
            self.size.crashes,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
