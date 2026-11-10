//! A value is sealed under one key. Two nodes may hold that key in memory, each answering reads with it. An erasure is one journaled move, with
//! a wake-up behind it: the holder deletes the key's object and journals that, and only then answers, once every node that may hold the key
//! has dropped it or can no longer reply. A read a node decided before it dropped the key can still be on its way out, and copies in a second
//! place outlast the key. S-LOG-08's default line and S-TENANT-09's delete take this one path.
//!
//! erasure-held is `../erasure` with what the second plant round (`../plant-round-2/RESULTS-2.md`, ER-1 and ER-2) found: a
//! restore between the erasure's commit and the key's listing kept the key while the erasure was answered, and nothing held the
//! answer to the journal. Here a restored app that holds the key is one more holder the answer waits for, as S-LOG-08's default
//! line says of "every node that may hold the key", and it drops the key once the erasure has committed, as every node does.

use small::{Rule, Small};
use stateright::{Model, Property};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Default)]
pub struct Node {
    pub holds_the_key: bool,
    /// A read it decided with the key, whose reply has not left.
    pub read_on_its_way: bool,
    /// It can no longer reply: its lease is gone.
    pub lost: bool,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    pub nodes: Vec<Node>,
    pub committed: bool,
    pub object_deleted: bool,
    pub journaled: bool,
    pub answered: bool,
    /// The destroyed-key list holds this key.
    pub listed: bool,
    pub copy_taken_before: bool,
    pub restored: bool,
    /// What a restore's key table holds of this key, once it has served.
    pub restored_with_the_key: bool,
    pub losses: u8,
    /// Ghost: a reply with the value left after the answer.
    pub value_after_the_answer: bool,
    /// Ghost: a restored app read the value back.
    pub value_after_a_restore: bool,
    /// Ghost, for a witness only: a restore ran while the erasure was committed and its key not yet listed (ER-1's window).
    pub restored_before_the_listing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    LoadTheKey(u8),
    DecideARead(u8),
    ReplyLeaves(u8),
    TakeACopy,
    Commit,
    Drop(u8),
    Lose(u8),
    DeleteTheObject,
    Journal,
    Answer,
    Restore,
    /// A restored app that holds the key drops it, once the erasure has committed, as a node does.
    RestoredAppDrops,
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub nodes: u8,
    pub losses: u8,
    pub restores: bool,
}

#[derive(Clone, Debug)]
pub struct Erasure {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "the_answer_waits_for_every_node",
        entry: "S-LOG-08's default, S-TENANT-09",
        says: "an erasure is answered once every node that may hold the key has dropped it or can no longer reply",
        breaks: &["no_reply_holds_the_value_after_the_answer"],
        size: "default",
    },
    Rule {
        name: "a_read_on_its_way_holds_up_the_drop",
        entry: "S-LOG-08",
        says: "a node acknowledges a drop once what it decided with the key has left, or can no longer leave",
        breaks: &["no_reply_holds_the_value_after_the_answer"],
        size: "default",
    },
    Rule {
        name: "a_lost_node_replies_nothing",
        entry: "S-CLUSTER-01",
        says: "a node that lost its lease can't reply, so it needs no drop",
        breaks: &["no_reply_holds_the_value_after_the_answer"],
        size: "loss",
    },
    Rule {
        name: "a_node_with_no_key_loads_it_only_while_it_stands",
        entry: "S-LOG-08",
        says: "a key whose object is gone can't be loaded again",
        breaks: &["no_reply_holds_the_value_after_the_answer"],
        size: "default",
    },
    Rule {
        name: "the_object_goes_before_the_answer",
        entry: "S-LOG-08's default",
        says: "the holder deletes the key's object and journals that before it answers",
        breaks: &["the_answer_comes_after_the_key_is_gone"],
        size: "default",
    },
    Rule {
        name: "a_deleted_key_goes_on_the_list",
        entry: "S-LOG-04",
        says: "deleting a key's object adds its id to the destroyed-key list",
        breaks: &["no_restore_brings_a_value_back"],
        size: "restore",
    },
    Rule {
        name: "a_restore_destroys_each_listed_key_first",
        entry: "S-LOG-08, S-LOG-12",
        says: "a restore destroys every key on the list before it serves",
        breaks: &["no_restore_brings_a_value_back"],
        size: "restore",
    },
    // ER-1: a restore in the window between the commit and the listing.
    Rule {
        name: "the_answer_waits_for_a_restored_app",
        entry: "S-LOG-08's default, S-LOG-12",
        says: "a restored app that holds the key is a holder the answer waits for, like every node that may hold it",
        breaks: &["no_restored_app_holds_the_value_once_the_erasure_is_answered"],
        size: "restore",
    },
    Rule {
        name: "a_restored_app_drops_the_key_of_a_committed_erasure",
        entry: "S-LOG-08, S-LOG-12",
        says: "a restored app drops a key once its erasure has committed, as a node does, so its answer can come",
        breaks: &["at_rest_a_committed_erasure_is_answered"],
        size: "restore",
    },
];

impl Erasure {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    pub fn at_rest(&self, s: &State) -> bool {
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps
            .into_iter()
            .filter(|step| matches!(step, Step::ReplyLeaves(_) | Step::Drop(_) | Step::DeleteTheObject | Step::Journal | Step::Answer | Step::RestoredAppDrops))
            .all(|step| self.next_state(s, step).is_none_or(|t| t == *s))
    }
}

impl Model for Erasure {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State {
            nodes: vec![Node::default(); self.size.nodes as usize],
            committed: false,
            object_deleted: false,
            journaled: false,
            answered: false,
            listed: false,
            copy_taken_before: false,
            restored: false,
            restored_with_the_key: false,
            losses: 0,
            value_after_the_answer: false,
            value_after_a_restore: false,
            restored_before_the_listing: false,
        }]
    }

    fn actions(&self, _: &State, steps: &mut Vec<Step>) {
        for node in 0..self.size.nodes {
            steps.extend([Step::LoadTheKey(node), Step::DecideARead(node), Step::ReplyLeaves(node), Step::Drop(node), Step::Lose(node)]);
        }
        steps.extend([Step::Commit, Step::DeleteTheObject, Step::Journal, Step::Answer]);
        if self.size.restores {
            steps.extend([Step::TakeACopy, Step::Restore, Step::RestoredAppDrops]);
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            Step::LoadTheKey(node) => {
                let held = &s.nodes[node as usize];
                if held.holds_the_key || held.lost {
                    return None;
                }
                if s.object_deleted && self.has("a_node_with_no_key_loads_it_only_while_it_stands") {
                    return None;
                }
                // Once an erasure committed, a node's reads of it refuse: it has adopted that, or lost its lease, which the barrier holds.
                if s.committed && self.has("a_node_with_no_key_loads_it_only_while_it_stands") {
                    return None;
                }
                next.nodes[node as usize].holds_the_key = true;
            }
            Step::DecideARead(node) => {
                let held = &s.nodes[node as usize];
                if !held.holds_the_key || held.read_on_its_way || held.lost {
                    return None;
                }
                next.nodes[node as usize].read_on_its_way = true;
            }
            Step::ReplyLeaves(node) => {
                let held = &s.nodes[node as usize];
                if !held.read_on_its_way {
                    return None;
                }
                if held.lost && self.has("a_lost_node_replies_nothing") {
                    return None;
                }
                next.nodes[node as usize].read_on_its_way = false;
                next.value_after_the_answer |= s.answered;
            }
            Step::TakeACopy => {
                if s.copy_taken_before || s.committed {
                    return None;
                }
                next.copy_taken_before = true;
            }
            Step::Commit => {
                if s.committed {
                    return None;
                }
                next.committed = true;
            }
            Step::Drop(node) => {
                let held = &s.nodes[node as usize];
                if !s.committed || !held.holds_the_key || (held.read_on_its_way && self.has("a_read_on_its_way_holds_up_the_drop")) {
                    return None;
                }
                next.nodes[node as usize].holds_the_key = false;
            }
            Step::Lose(node) => {
                if s.losses >= self.size.losses || s.nodes[node as usize].lost {
                    return None;
                }
                next.losses += 1;
                next.nodes[node as usize].lost = true;
            }
            Step::DeleteTheObject => {
                if !s.committed || s.object_deleted {
                    return None;
                }
                next.object_deleted = true;
                next.listed = self.has("a_deleted_key_goes_on_the_list");
            }
            Step::Journal => {
                if !s.object_deleted || s.journaled {
                    return None;
                }
                next.journaled = true;
            }
            Step::Answer => {
                if !s.committed || s.answered {
                    return None;
                }
                if !s.journaled && self.has("the_object_goes_before_the_answer") {
                    return None;
                }
                if self.has("the_answer_waits_for_every_node") && s.nodes.iter().any(|node| !node.lost && node.holds_the_key) {
                    return None;
                }
                if self.has("the_answer_waits_for_a_restored_app") && s.restored && s.restored_with_the_key {
                    return None;
                }
                next.answered = true;
            }
            // A new app from the copy, whose key table held this key when it was taken.
            Step::Restore => {
                if !s.copy_taken_before || !s.committed || s.restored {
                    return None;
                }
                next.restored = true;
                next.restored_with_the_key = !(s.listed && self.has("a_restore_destroys_each_listed_key_first"));
                next.value_after_a_restore = s.answered && next.restored_with_the_key;
                next.restored_before_the_listing = !s.listed;
            }
            Step::RestoredAppDrops => {
                if !self.has("a_restored_app_drops_the_key_of_a_committed_erasure") || !s.committed || !s.restored || !s.restored_with_the_key {
                    return None;
                }
                next.restored_with_the_key = false;
            }
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for Erasure {
    fn title() -> &'static str {
        "erasure-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size { name: size.into(), nodes: 2, losses: 0, restores: false };
        let mut chosen = match size {
            "default" => base,
            "loss" => Size { losses: 1, ..base },
            "restore" => Size { nodes: 1, restores: true, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "NODES" => chosen.nodes = number,
                "LOSSES" => chosen.losses = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "one key, size {} (NODES {}, LOSSES {}, RESTORES {}){}",
            c.name,
            c.nodes,
            c.losses,
            c.restores,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
