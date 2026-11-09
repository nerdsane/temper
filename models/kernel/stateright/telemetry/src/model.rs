//! One actor's log, one holder that exports each commit's event once it is confirmed, and one collector that can go away. The position last
//! delivered lives in the node's memory and in the actor's database, written with its next commit, so exporting adds no commit of its own.
//! Events that haven't gone don't keep an actor loaded: they go the next time it loads, with the same ids.

use small::{Rule, Small};
use stateright::{Model, Property};

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    pub committed: u8,
    pub confirmed: u8,
    /// What the collector holds, each by event id and how many copies came.
    pub received: Vec<u8>,
    /// How far this life has delivered, in memory.
    pub delivered: u8,
    /// How far the actor's database says, written with a commit.
    pub stored: u8,
    pub loaded: bool,
    pub collector_up: bool,
    /// How many commits exporting itself made.
    pub commits_by_export: u8,
    pub outages: u8,
    pub restarts: u8,
    pub unloads: u8,
    /// Ghost: a move's answer waited on the collector.
    pub answer_waited_on_export: bool,
    pub event_of_an_unconfirmed_commit: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Commit,
    Confirm,
    Export,
    Outage,
    CollectorBack,
    Restart,
    Unload,
    Load,
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub commits: u8,
    pub outages: u8,
    pub restarts: u8,
    pub unloads: u8,
}

#[derive(Clone, Debug)]
pub struct Telemetry {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "an_event_goes_only_once_confirmed",
        entry: "S-OBSERVE-03",
        says: "the holder exports a commit's event after it is confirmed, never when the move is evaluated",
        breaks: &["no_event_is_of_a_commit_not_confirmed"],
        size: "default",
    },
    Rule {
        name: "an_events_id_comes_from_its_record",
        entry: "S-OBSERVE-03",
        says: "a re-sent copy is the same event",
        breaks: &["each_event_has_one_id"],
        size: "default",
    },
    Rule {
        name: "exporting_adds_no_commit",
        entry: "S-OBSERVE-03",
        says: "the position delivered is written with the actor's next commit, so exporting adds none",
        breaks: &["exporting_made_no_commit"],
        size: "default",
    },
    Rule {
        name: "telemetry_never_delays_a_move",
        entry: "S-OBSERVE-03",
        says: "a move's answer waits on nothing of telemetry",
        breaks: &["no_answer_waited_on_the_collector"],
        size: "default",
    },
    Rule {
        name: "a_later_life_goes_on_from_what_is_stored",
        entry: "S-OBSERVE-03",
        says: "after a restart events are read from the log from the position stored, so a collector outage loses none",
        breaks: &["at_rest_every_confirmed_commit_has_its_event"],
        size: "default",
    },
    Rule {
        name: "undelivered_events_keep_no_actor_loaded",
        entry: "S-OBSERVE-03",
        says: "an actor may unload with events undelivered, and they go when it next loads",
        breaks: &["an_outage_leaves_an_actor_free_to_unload"],
        size: "default",
    },
];

impl Telemetry {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    pub fn at_rest(&self, s: &State) -> bool {
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps.into_iter().filter(|step| matches!(step, Step::Confirm | Step::Export | Step::CollectorBack | Step::Load)).all(|step| self.next_state(s, step).is_none_or(|t| t == *s))
    }
}

impl Model for Telemetry {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State {
            committed: 0,
            confirmed: 0,
            received: vec![],
            delivered: 0,
            stored: 0,
            loaded: true,
            collector_up: true,
            commits_by_export: 0,
            outages: 0,
            restarts: 0,
            unloads: 0,
            answer_waited_on_export: false,
            event_of_an_unconfirmed_commit: false,
        }]
    }

    fn actions(&self, _: &State, steps: &mut Vec<Step>) {
        steps.extend([Step::Commit, Step::Confirm, Step::Export, Step::Outage, Step::CollectorBack, Step::Restart, Step::Unload, Step::Load]);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            Step::Commit => {
                if !s.loaded || s.committed >= self.size.commits {
                    return None;
                }
                if !s.collector_up && !self.has("telemetry_never_delays_a_move") {
                    next.answer_waited_on_export = true;
                }
                next.committed += 1;
                // What this life has delivered goes down with this commit.
                next.stored = s.delivered;
            }
            Step::Confirm => {
                if s.confirmed >= s.committed {
                    return None;
                }
                next.confirmed += 1;
            }
            Step::Export => {
                if !s.loaded || !s.collector_up {
                    return None;
                }
                let up_to = if self.has("an_event_goes_only_once_confirmed") { s.confirmed } else { s.committed };
                if s.delivered >= up_to {
                    return None;
                }
                let event = s.delivered;
                next.event_of_an_unconfirmed_commit |= event >= s.confirmed;
                let id = if self.has("an_events_id_comes_from_its_record") { event } else { event + 10 * s.restarts };
                next.received.push(id);
                next.received.sort();
                next.delivered += 1;
                if !self.has("exporting_adds_no_commit") {
                    next.commits_by_export += 1;
                    next.stored = next.delivered;
                }
            }
            Step::Outage => {
                if !s.collector_up || s.outages >= self.size.outages {
                    return None;
                }
                next.collector_up = false;
                next.outages += 1;
            }
            Step::CollectorBack => {
                if s.collector_up {
                    return None;
                }
                next.collector_up = true;
            }
            // Memory goes, the log and what's stored stay. A later life goes on from there, re-sending what wasn't known to be delivered.
            Step::Restart => {
                if s.restarts >= self.size.restarts {
                    return None;
                }
                next.restarts += 1;
                next.delivered = if self.has("a_later_life_goes_on_from_what_is_stored") { s.stored } else { s.confirmed };
            }
            Step::Unload => {
                if !s.loaded || s.unloads >= self.size.unloads {
                    return None;
                }
                if s.delivered < s.confirmed && !self.has("undelivered_events_keep_no_actor_loaded") {
                    return None;
                }
                next.loaded = false;
                next.unloads += 1;
            }
            Step::Load => {
                if s.loaded {
                    return None;
                }
                next.loaded = true;
            }
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for Telemetry {
    fn title() -> &'static str {
        "telemetry-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size { name: size.into(), commits: 3, outages: 1, restarts: 1, unloads: 1 };
        let mut chosen = match size {
            "default" => base,
            "two-restarts" => Size { restarts: 2, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "COMMITS" => chosen.commits = number,
                "OUTAGES" => chosen.outages = number,
                "RESTARTS" => chosen.restarts = number,
                "UNLOADS" => chosen.unloads = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "one actor and one collector, size {} (COMMITS {}, OUTAGES {}, RESTARTS {}, UNLOADS {}){}",
            c.name,
            c.commits,
            c.outages,
            c.restarts,
            c.unloads,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
