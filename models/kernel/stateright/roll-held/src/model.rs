//! Three nodes on one release, and one actor. A new release rolls one node at a time, each stopped only once its actors have moved. A new
//! entry kind can be written only once every node can read it, and the node protocol must let the previous release and the new one talk. A
//! fourth node can join, only by a journaled move. Going back to the previous release has to work until a new kind has been written.
//!
//! The held copy (C-11's default: `../roll` stays as it is) adds what the second plant round found nothing reads
//! (`../plant-round-2/RESULTS-2.md`, RO-1 and RO-2): that the actor is held all through the roll, a move taking it only from the
//! node that holds it and runs; that each node that runs is a member of the platform log, read off the state and not the join
//! rule's own ghost; and the node protocol each node speaks, so that two running nodes can talk is read off what each speaks,
//! not off a ghost only the rule's own branch sets.

use small::{Rule, Small};
use stateright::{Model, Property};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Node {
    Absent,
    Running { release: u8 },
    Stopped { release: u8 },
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    pub nodes: Vec<Node>,
    /// Which node holds the actor, if any does.
    pub holder: Option<u8>,
    /// Whether the app's log holds an entry of the new kind.
    pub new_kind_written: bool,
    /// The platform log's members.
    pub joined: Vec<u8>,
    /// The oldest node-protocol version each node speaks: it speaks every version from this one to its release's. Read only while
    /// it runs.
    pub speaks_from: Vec<u8>,
    pub rollbacks: u8,
    /// Ghost: two running nodes' releases can't talk.
    pub could_not_talk: bool,
    pub unjournaled_join: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    MoveActorTo(u8),
    Stop(u8),
    StartNew(u8),
    WriteNewKind,
    RollBack(u8),
    Join(u8),
    JournalJoin(u8),
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub nodes: u8,
    pub joiners: u8,
    pub rollbacks: u8,
}

#[derive(Clone, Debug)]
pub struct Roll {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "a_node_stops_only_with_its_actors_moved",
        entry: "S-CLUSTER-01",
        says: "a roll moves each actor off a node before that node stops",
        breaks: &["no_node_stops_holding_an_actor"],
        size: "default",
    },
    Rule {
        name: "one_node_at_a_time",
        entry: "S-CLUSTER-01",
        says: "a release rolls one node at a time",
        breaks: &["at_most_one_node_is_down"],
        size: "default",
    },
    Rule {
        name: "a_new_kind_waits_for_every_node",
        entry: "S-EVOLVE-04",
        says: "a release writes a new entry kind only once every node can read it",
        breaks: &["no_node_holds_what_it_cannot_read"],
        size: "default",
    },
    Rule {
        name: "a_node_speaks_the_previous_release",
        entry: "S-CLUSTER-01, S-EVOLVE-04",
        says: "a node of the new release speaks the previous release's protocol",
        breaks: &["every_two_running_nodes_can_talk", "every_two_running_nodes_share_a_protocol"],
        size: "default",
    },
    Rule {
        name: "going_back_ends_with_a_new_kind",
        entry: "S-EVOLVE-04",
        says: "once a new kind is written, the previous release is no way back",
        breaks: &["no_older_release_starts_on_what_it_cannot_read"],
        size: "rollback",
    },
    Rule {
        name: "a_node_joins_by_a_journaled_move",
        entry: "S-CLUSTER-01, S-LOG-11",
        says: "a node joins only by a move the cluster's platform log holds",
        breaks: &["each_member_has_a_journaled_join", "each_running_node_is_a_member"],
        size: "join",
    },
];

impl Roll {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    fn running(s: &State) -> impl Iterator<Item = (u8, u8)> + '_ {
        s.nodes.iter().enumerate().filter_map(|(i, node)| match node {
            Node::Running { release } => Some((i as u8, *release)),
            _ => None,
        })
    }

    pub fn at_rest(&self, s: &State) -> bool {
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps.into_iter().all(|step| self.next_state(s, step).is_none_or(|t| t == *s))
    }
}

impl Model for Roll {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        let mut nodes = vec![Node::Running { release: 0 }; self.size.nodes as usize];
        nodes.extend(vec![Node::Absent; self.size.joiners as usize]);
        vec![State {
            nodes,
            holder: Some(0),
            new_kind_written: false,
            joined: (0..self.size.nodes).collect(),
            speaks_from: vec![0; self.size.nodes as usize + self.size.joiners as usize],
            rollbacks: 0,
            could_not_talk: false,
            unjournaled_join: false,
        }]
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        for node in 0..s.nodes.len() as u8 {
            steps.extend([Step::MoveActorTo(node), Step::Stop(node), Step::StartNew(node), Step::RollBack(node), Step::Join(node), Step::JournalJoin(node)]);
        }
        steps.push(Step::WriteNewKind);
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            Step::MoveActorTo(node) => {
                if !matches!(s.nodes[node as usize], Node::Running { .. }) || s.holder == Some(node) {
                    return None;
                }
                // A move hands the actor off the node that holds it and runs (S-CLUSTER-01's "moving each actor off a node"):
                // one from no holder would be a takeover, which this model leaves out.
                if !s.holder.is_some_and(|from| matches!(s.nodes[from as usize], Node::Running { .. })) {
                    return None;
                }
                next.holder = Some(node);
            }
            Step::Stop(node) => {
                let Node::Running { release: 0 } = s.nodes[node as usize] else { return None };
                let down = s.nodes.iter().any(|one| matches!(one, Node::Stopped { .. }));
                if down && self.has("one_node_at_a_time") {
                    return None;
                }
                if s.holder == Some(node) {
                    if self.has("a_node_stops_only_with_its_actors_moved") {
                        return None;
                    }
                }
                next.nodes[node as usize] = Node::Stopped { release: 0 };
            }
            Step::StartNew(node) => {
                let Node::Stopped { .. } = s.nodes[node as usize] else { return None };
                next.nodes[node as usize] = Node::Running { release: 1 };
                next.speaks_from[node as usize] = if self.has("a_node_speaks_the_previous_release") { 0 } else { 1 };
                // Whatever it held comes back with it.
                let old_up = Self::running(s).any(|(_, release)| release == 0);
                if old_up && !self.has("a_node_speaks_the_previous_release") {
                    next.could_not_talk = true;
                }
            }
            Step::WriteNewKind => {
                if s.new_kind_written {
                    return None;
                }
                let all_can_read = s.nodes.iter().all(|one| matches!(one, Node::Absent | Node::Running { release: 1 }));
                if !all_can_read && self.has("a_new_kind_waits_for_every_node") {
                    return None;
                }
                next.new_kind_written = true;
            }
            Step::RollBack(node) => {
                let Node::Running { release: 1 } = s.nodes[node as usize] else { return None };
                if s.rollbacks >= self.size.rollbacks {
                    return None;
                }
                if s.new_kind_written && self.has("going_back_ends_with_a_new_kind") {
                    return None;
                }
                if s.nodes.iter().any(|one| matches!(one, Node::Stopped { .. })) && self.has("one_node_at_a_time") {
                    return None;
                }
                if s.holder == Some(node) && self.has("a_node_stops_only_with_its_actors_moved") {
                    return None;
                }
                next.rollbacks += 1;
                next.nodes[node as usize] = Node::Stopped { release: 0 };
            }
            Step::Join(node) => {
                let Node::Absent = s.nodes[node as usize] else { return None };
                if !s.joined.contains(&node) {
                    if self.has("a_node_joins_by_a_journaled_move") {
                        return None;
                    }
                    next.unjournaled_join = true;
                }
                next.nodes[node as usize] = Node::Running { release: 1 };
                next.speaks_from[node as usize] = if self.has("a_node_speaks_the_previous_release") { 0 } else { 1 };
            }
            Step::JournalJoin(node) => {
                if s.joined.contains(&node) || !matches!(s.nodes[node as usize], Node::Absent) {
                    return None;
                }
                next.joined.push(node);
                next.joined.sort();
            }
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for Roll {
    fn title() -> &'static str {
        "roll-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size { name: size.into(), nodes: 3, joiners: 0, rollbacks: 0 };
        let mut chosen = match size {
            "default" => base,
            "rollback" => Size { rollbacks: 1, ..base },
            "join" => Size { nodes: 2, joiners: 1, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "NODES" => chosen.nodes = number,
                "JOINERS" => chosen.joiners = number,
                "ROLLBACKS" => chosen.rollbacks = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "one actor, size {} (NODES {}, JOINERS {}, ROLLBACKS {}){}",
            c.name,
            c.nodes,
            c.joiners,
            c.rollbacks,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
