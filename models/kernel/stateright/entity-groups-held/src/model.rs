//! A parent set and a child set in its group. Roots are named by callers, a dot in one included, and a parent's move makes a
//! child in its own log under an id the step writes. A request reaches a record by what the actor name encoder reads from the id alone, and
//! another group's message by what a send reads from it. Each commit lands in the log it reached, so a wrong reading shows as a
//! record in two logs, a record no request can reach, or a message refused beside a record that exists. A child gives a value
//! of a unique key, and a second child's move under that value hears who holds it.
//!
//! `entity-groups` is this model before the second plant round. What is new here: what records hold a value is read over every
//! log (E-1), a move that meets a held value is read for leaving every record untouched (E-2), and a caller may name an id nobody
//! made, which is refused as not found (E-3). From the third round (EG3-1 to EG3-5): a child made only by a parent that exists, a
//! move changing only the record it names, a create or spawn onto a held id offered and refused with nothing written, a part `y`
//! so a parent can make two children, and a send to an id nobody made, its landing refused as not found.

use small::{Rule, Small};
use stateright::{Model, Property};
use std::collections::BTreeMap;

/// The two record types: `Set::Child` is declared a child of `Set::Parent`.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Set {
    Parent,
    Child,
}

/// One record, as its set and its id's text.
pub type Record = (Set, String);

/// What one log holds of one record: its id, how many moves it has had, and for a child the value of its key.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Held {
    pub record: Record,
    pub moves: u8,
    pub value: Option<u8>,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    /// Each actor's one log, by what the actor is called, as what it holds so far.
    pub logs: BTreeMap<String, Vec<Held>>,
    /// Which part of whose parent each making used, in the order made, as what the step was given.
    pub made: Vec<(String, String, String)>,
    /// Who holds each value, as a registry actor does: the name of the actor that claimed it.
    pub registry: BTreeMap<u8, String>,
    /// A message on its way: the record it names.
    pub messages: Vec<Record>,
    /// How many things have happened, which the size bounds.
    pub turns: u8,
    /// A request or message named a record that exists, and the actor it reached found nothing.
    pub missed: bool,
    /// A conflict's holder could be read by its caller, and the conflict named no one, or someone else.
    pub misnamed: bool,
    /// A conflict named its holder.
    pub named: bool,
    /// Ghost: each root a caller's first move opened, which only the properties read.
    pub opened: Vec<String>,
    /// Ghost: a move that would give a value another record already holds left a log changed.
    pub gave_a_held_value: bool,
    /// Ghost: a request on an id nobody made was refused as not found.
    pub refused_not_found: bool,
    /// Ghost (EG3-2): a request or a landing changed a record other than the one it named.
    pub moved_another: bool,
    /// Ghost (EG3-3): a create or spawn onto an id some record holds changed a log.
    pub touched_an_existing_id: bool,
    /// Ghost (EG3-3), for a witness: a create or spawn onto an id some record holds was refused.
    pub refused_a_held_id: bool,
    /// Ghost (EG3-5), for a witness: a message to an id nobody made was refused as not found where it landed.
    pub message_refused_not_found: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// A caller's first move on a root of this id.
    Open(String),
    /// That root's move, which makes a child under this part, giving it this value.
    Spawn { parent: String, part: String, value: u8 },
    /// That root's move, which makes a child under an id its input names, as the IR's spawn takes any id expression: its own
    /// child's, another root's child's, or one under a root nobody made (models-round4, from EG3-1 and the code).
    SpawnAs { parent: String, id: String, value: u8 },
    /// A caller's move on this record, by its id alone: one that exists, or one nobody made.
    Request(Record),
    /// A record's move sends a message to this record.
    Send(Record),
    /// The message at this place lands.
    Land(usize),
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub turns: u8,
    pub roots: &'static [&'static str],
    pub parts: &'static [&'static str],
    pub values: u8,
}

#[derive(Clone, Debug)]
pub struct EntityGroups {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "a_childs_id_matches_its_actor_name",
        entry: "S-COMMIT-04's default",
        says: "the step writes `<parent>.<own>`, the one form the actor name encoder and a send read from the right",
        breaks: &["what_the_step_made_is_reached_by_its_id"],
        size: "default",
    },
    Rule {
        name: "actor_name_parsing_starts_from_the_right",
        entry: "S-COMMIT-04's default",
        says: "the actor name encoder takes as many parts from the right as the type's parents say, so a root's id may hold a dot",
        breaks: &["what_the_step_made_is_reached_by_its_id"],
        size: "default",
    },
    Rule {
        name: "an_own_part_holds_no_dot",
        entry: "S-COMMIT-04's default",
        says: "a part with a dot makes no child, so no two pairs of a parent and a part give one id",
        breaks: &["no_two_makings_give_one_id"],
        size: "default",
    },
    Rule {
        name: "a_send_goes_to_the_groups_actor",
        entry: "S-WORK-05, S-COMMIT-04",
        says: "a send to a child reaches its group's actor by the same reading of its id",
        breaks: &["a_message_lands_where_its_record_is"],
        size: "default",
    },
    Rule {
        name: "a_name_is_one_to_one",
        entry: "S-LOG-01, S-IR-05",
        says: "an id that can't stand in an actor's name goes there as its digest, so two ids never share one actor",
        breaks: &["an_actor_holds_one_group"],
        size: "default",
    },
    Rule {
        name: "a_spawn_makes_only_its_own_child",
        entry: "S-COMMIT-04",
        says: "a record is committed in the actor its id names, so a spawn whose id is not a child of the moving record is refused",
        breaks: &["what_the_step_made_is_reached_by_its_id"],
        size: "default",
    },
    Rule {
        name: "a_conflict_asks_the_actor_who_holds_it",
        entry: "S-COMMIT-04",
        says: "a conflict asks the actor that claimed the value which of its records holds it, and doesn't read that from the actor's name",
        breaks: &["a_conflict_names_who_holds_the_value"],
        size: "default",
    },
];

/// A digest, for what this model reads of one: it holds no dot, and two ids never share it.
fn digest(id: &str) -> String {
    format!("#{}", id.replace('.', "_dot_"))
}

impl EntityGroups {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    /// What the step makes of a parent's id and a part.
    pub fn child_id(&self, parent: &str, part: &str) -> Option<String> {
        if part.contains('.') && self.has("an_own_part_holds_no_dot") {
            return None;
        }
        Some(if self.has("a_childs_id_matches_its_actor_name") {
            format!("{parent}.{part}")
        } else {
            format!("{}:{parent}{part}", parent.len())
        })
    }

    /// The root's id a child's id names, by what the actor name encoder reads.
    fn root_of(&self, id: &str) -> String {
        let from_the_right = self.has("actor_name_parsing_starts_from_the_right");
        let parts = if from_the_right { id.rsplit_once('.') } else { id.split_once('.') };
        parts.map_or_else(|| id.to_owned(), |(root, _)| root.to_owned())
    }

    /// The name of a root record's actor.
    fn name_of(&self, root: &str) -> String {
        if !root.contains('.') {
            return format!("Parent-{root}");
        }
        if self.has("a_name_is_one_to_one") {
            format!("Parent-{}", digest(root))
        } else {
            format!("Parent-{}", root.replace('.', ""))
        }
    }

    /// The actor the actor names for this record, by its id alone.
    pub fn actor name encoder(&self, (set, id): &Record) -> String {
        match set {
            Set::Parent => self.name_of(id),
            Set::Child => self.name_of(&self.root_of(id)),
        }
    }

    /// The actor a send names for this record.
    fn sent_to(&self, record: &Record) -> String {
        if self.has("a_send_goes_to_the_groups_actor") {
            self.actor name encoder(record)
        } else {
            format!("{:?}-{}", record.0, record.1)
        }
    }

    /// One move on this record in this actor, if that actor holds it.
    fn moved(next: &mut State, actor: &str, record: &Record) -> bool {
        let Some(log) = next.logs.get_mut(actor) else {
            return false;
        };
        let held = log.iter_mut().find(|held| held.record == *record);
        held.map(|held| held.moves = held.moves.saturating_add(1)).is_some()
    }

    fn exists(s: &State, record: &Record) -> bool {
        s.logs.values().flatten().any(|held| held.record == *record)
    }

    /// Every record a caller could name at this size, as its id goes on the wire: each root, and each root's child by each part.
    fn every_id(&self) -> Vec<Record> {
        let mut all = vec![];
        for root in self.size.roots {
            all.push((Set::Parent, (*root).to_owned()));
            for part in self.size.parts {
                all.push((Set::Child, format!("{root}.{part}")));
            }
        }
        all
    }

    /// Who the conflict over this value names: the record of the claiming actor that holds it, or what the actor's name says.
    fn named_holder(&self, s: &State, by: &str, value: u8) -> Option<Record> {
        if self.has("a_conflict_asks_the_actor_who_holds_it") {
            let log = s.logs.get(by)?;
            return log.iter().find(|held| held.value == Some(value)).map(|held| held.record.clone());
        }
        let id = by.strip_prefix("Child-")?;
        Some((Set::Child, id.to_owned()))
    }
}

impl Model for EntityGroups {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State {
            logs: BTreeMap::new(),
            made: vec![],
            registry: BTreeMap::new(),
            messages: vec![],
            turns: 0,
            missed: false,
            misnamed: false,
            named: false,
            opened: vec![],
            gave_a_held_value: false,
            refused_not_found: false,
            moved_another: false,
            touched_an_existing_id: false,
            refused_a_held_id: false,
            message_refused_not_found: false,
        }]
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        for at in 0..s.messages.len() {
            steps.push(Step::Land(at));
        }
        if s.turns >= self.size.turns {
            return;
        }
        for root in self.size.roots {
            steps.push(Step::Open((*root).to_owned()));
            for part in self.size.parts {
                for value in 0..self.size.values {
                    let (parent, part) = ((*root).to_owned(), (*part).to_owned());
                    steps.push(Step::Spawn { parent, part, value });
                }
            }
        }
        for root in self.size.roots {
            for (_, id) in self.every_id().into_iter().filter(|(set, _)| *set == Set::Child) {
                for value in 0..self.size.values {
                    steps.push(Step::SpawnAs { parent: (*root).to_owned(), id: id.clone(), value });
                }
            }
        }
        for held in s.logs.values().flatten() {
            steps.push(Step::Request(held.record.clone()));
            steps.push(Step::Send(held.record.clone()));
        }
        for record in self.every_id() {
            if !Self::exists(s, &record) {
                // EG3-5: a record's move may send to an id nobody made, as a caller may request one.
                steps.push(Step::Send(record.clone()));
                steps.push(Step::Request(record));
            }
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = self.step(s, step.clone())?;
        // EG3-2, S-COMMIT-02 and S-COMMIT-04: a request or a landing changes only the record it names, so one refused writes
        // nothing at all. Every other record is compared across the step.
        let named = match &step {
            Step::Request(record) => Some(record.clone()),
            Step::Land(at) => s.messages.get(*at).cloned(),
            _ => None,
        };
        if let Some(named) = named {
            let others = |st: &State| -> Vec<Held> {
                st.logs.values().flatten().filter(|held| held.record != named).cloned().collect()
            };
            next.moved_another |= others(s) != others(&next);
        }
        // EG3-3, S-COMMIT-04: a create or spawn onto an id another record holds "is refused as a typed conflict ... and leaves
        // every record untouched".
        let onto_existing = match &step {
            Step::Open(root) => Self::exists(s, &(Set::Parent, root.clone())),
            Step::Spawn { parent, part, .. } => {
                Self::exists(s, &(Set::Parent, parent.clone()))
                    && self.child_id(parent, part).is_some_and(|id| Self::exists(s, &(Set::Child, id)))
            }
            _ => false,
        };
        next.touched_an_existing_id |= onto_existing && next.logs != s.logs;
        // S-COMMIT-04: a move that would give a record a value another record already holds is refused, and leaves every record
        // untouched. What holds a value is read from every log, not from the registry.
        if let Step::Spawn { value, .. } | Step::SpawnAs { value, .. } = step {
            let held = s.logs.values().flatten().any(|held| held.value == Some(value));
            next.gave_a_held_value |= held && next.logs != s.logs;
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl EntityGroups {
    /// One step, as the step, the actor name encoder and a send take it. `next_state` adds what only the properties read.
    fn step(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        next.turns = s.turns.saturating_add(1);
        match step {
            Step::Open(root) => {
                let record = (Set::Parent, root);
                if Self::exists(s, &record) {
                    // EG3-3: a create onto an existing id is a step, refused as a typed conflict, and writes nothing.
                    next.refused_a_held_id = true;
                    return Some(next);
                }
                let actor = self.actor name encoder(&record);
                next.opened.push(record.1.clone());
                next.opened.sort();
                next.logs.entry(actor).or_default().push(Held { record, moves: 0, value: None });
            }
            Step::Spawn { parent, part, value } => {
                let parent_record = (Set::Parent, parent.clone());
                if !Self::exists(s, &parent_record) {
                    return None;
                }
                let actor = self.actor name encoder(&parent_record);
                let id = self.child_id(&parent, &part)?;
                let record = (Set::Child, id.clone());
                if s.logs.get(&actor).is_some_and(|log| log.iter().any(|held| held.record == record)) {
                    // EG3-3: a spawn onto an existing id is a step, refused as a typed conflict, and writes nothing.
                    next.refused_a_held_id = true;
                    return Some(next);
                }
                // The value goes through its registry first, and a conflict names who holds it to one who may read it.
                if let Some(by) = s.registry.get(&value) {
                    let holder = s.logs.values().flatten().find(|held| held.value == Some(value));
                    let holder = holder.map(|held| held.record.clone());
                    let told = self.named_holder(s, by, value);
                    if holder.is_some() && told == holder {
                        next.named = true;
                    } else {
                        next.misnamed = true;
                    }
                    return Some(next);
                }
                next.registry.insert(value, actor.clone());
                next.made.push((parent, part, id));
                next.logs.entry(actor).or_default().push(Held { record, moves: 0, value: Some(value) });
            }
            Step::SpawnAs { parent, id, value } => {
                // A spawn names its own record's child, the one the step writes for one of its parts, and that is `Spawn`. Any
                // other id is another actor's to hold (S-COMMIT-04: committed in the actor its id names), so it is refused.
                let own = self.size.parts.iter().any(|part| self.child_id(&parent, part).as_deref() == Some(id.as_str()));
                if own || self.has("a_spawn_makes_only_its_own_child") {
                    return None;
                }
                // Without the rule, as the code does: the child goes into the spawner's own actor under the id it was given.
                let spawner = self.actor name encoder(&(Set::Parent, parent.clone()));
                let child = (Set::Child, id.clone());
                let held_here = s.logs.get(&spawner).is_some_and(|log| log.iter().any(|held| held.record == child));
                if !Self::exists(s, &(Set::Parent, parent.clone())) || held_here || s.registry.contains_key(&value) {
                    return None;
                }
                next.registry.insert(value, spawner.clone());
                next.made.push((parent, format!("as {id}"), id));
                next.logs.entry(spawner).or_default().push(Held { record: child, moves: 0, value: Some(value) });
            }
            Step::Request(record) => {
                let actor = self.actor name encoder(&record);
                if !Self::moved(&mut next, &actor, &record) {
                    // One that exists and wasn't where its id led was missed. Any other action on an absent id is refused as not found.
                    if Self::exists(s, &record) {
                        next.missed = true;
                    } else {
                        next.refused_not_found = true;
                    }
                }
            }
            Step::Send(record) => next.messages.push(record),
            Step::Land(at) => {
                let record = next.messages.remove(at);
                let actor = self.sent_to(&record);
                if !Self::moved(&mut next, &actor, &record) {
                    // EG3-5: a message to an id nobody made is refused as not found where it lands, as a request is.
                    if Self::exists(s, &record) {
                        next.missed = true;
                    } else {
                        next.message_refused_not_found = true;
                    }
                }
                next.turns = s.turns;
            }
        }
        Some(next)
    }
}

impl Small for EntityGroups {
    fn title() -> &'static str {
        "entity-groups-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size {
            name: size.into(),
            turns: 4,
            roots: &["a", "a.b", "ab"],
            // `y` beside `x`, so a parent can make two children and one value given twice inside a group can show (EG3-4).
            parts: &["x", "y", "b.x"],
            values: 2,
        };
        let mut chosen = match size {
            "default" => base,
            "small" => Size { turns: 3, roots: &["a", "a.b"], values: 1, ..base },
            "long" => Size { turns: 5, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "TURNS" => chosen.turns = number,
                "VALUES" => chosen.values = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "size {} (TURNS {}, ROOTS {:?}, PARTS {:?}, VALUES {}){}",
            c.name,
            c.turns,
            c.roots,
            c.parts,
            c.values,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
