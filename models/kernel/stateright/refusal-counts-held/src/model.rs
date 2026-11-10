//! Each node counts what it refused in each period, sends the counts once the period ends and keeps them until they are
//! committed. The control actor's holder commits what reached it, at most once a period. A node can crash and lose what it
//! holds, the holder can be replaced and lose what reached it, and a send can be lost or come twice.
//!
//! refusal-counts-held: ../refusal-counts with what the second plant round (../plant-round-2, its RC-1 and RC-2) found it doesn't
//! read. "Once per period and in one commit" is read off the log, against how long it was at the period's start, not off the
//! holder's own flag; and a period's send is due before the next period ends, so what a crash can lose unsent is only the period
//! in progress or the one just ended, which a ghost of every send made reads.

use small::{Rule, Small};
use stateright::{Model, Property};
use std::collections::BTreeMap;

pub type Key = (u8, u8);

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    /// The period now. Past `periods` time goes on, and `tick` only clears `committed_this_period`.
    pub now: u8,
    /// What each node holds, by period: a period's count, kept until it is committed.
    pub held: Vec<BTreeMap<u8, u8>>,
    /// Each send still on the wire.
    pub wire: Vec<(Key, u8)>,
    /// What reached the control actor's holder and is not committed. It is in that holder's memory.
    pub reached: BTreeMap<Key, u8>,
    /// The control actor's log: one commit, each holding what it took.
    pub log: Vec<BTreeMap<Key, u8>>,
    pub committed_this_period: bool,
    /// Ghost: two commits in one period.
    pub twice_in_a_period: bool,
    /// Ghost: what each node really refused in each period.
    pub truly_refused: BTreeMap<Key, u8>,
    /// Ghost: the keys a node's crash lost while it held them.
    pub lost_by_a_crash: Vec<Key>,
    /// Ghost: a node held a period past its end, and then let go of it with no commit holding it.
    pub let_go_uncommitted: bool,
    /// Ghost (RC-1): how long the log was when this period began, set at `Tick`, so the log itself says how many entries a period
    /// added, whoever added them.
    pub log_at_the_period_start: u8,
    /// Ghost (RC-2): every key a node has sent at least once, set at `Send`.
    pub sent_ever: Vec<Key>,
    /// Ghost (RC-2): a crash lost a key that was never sent, of a period before the one just ended.
    pub lost_unsent_old: bool,
    pub refusals: u8,
    pub node_crashes: u8,
    pub holder_crashes: u8,
    pub drops: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Refuse(u8),
    Tick,
    Send(u8, u8),
    Arrive(usize),
    Drop(usize),
    Commit,
    Hear(u8, u8),
    CrashNode(u8),
    ReplaceHolder,
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub nodes: u8,
    pub periods: u8,
    pub refusals: u8,
    pub node_crashes: u8,
    pub holder_crashes: u8,
    pub drops: u8,
}

#[derive(Clone, Debug)]
pub struct RefusalCounts {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "each_key_once",
        entry: "S-OBSERVE-07, S-COMMIT-03",
        says: "a key the log holds is taken no second time, however often it is sent",
        breaks: &["each_key_is_committed_once"],
        size: "default",
    },
    Rule {
        name: "one_commit_a_period",
        entry: "S-OBSERVE-07",
        says: "the holder commits at most once a period, in one commit",
        breaks: &["at_most_one_commit_a_period", "one_log_entry_a_period"],
        size: "default",
    },
    Rule {
        name: "a_period_is_sent_once_it_ends",
        entry: "S-OBSERVE-07",
        says: "a node sends a period's counts once that period has ended",
        breaks: &["a_count_committed_is_the_count_refused"],
        size: "default",
    },
    Rule {
        name: "kept_until_committed",
        entry: "S-OBSERVE-07",
        says: "a node keeps a period's counts until a commit holds them",
        breaks: &["a_node_lets_go_only_of_what_a_commit_holds", "only_a_nodes_crash_loses_a_count"],
        size: "default",
    },
    Rule {
        name: "a_send_is_due_by_the_next_period",
        entry: "S-OBSERVE-07",
        says: "a node sends a period's counts within the next period: the clock goes past a period only once each node has sent what it holds of the periods already ended",
        breaks: &["a_crash_loses_unsent_only_the_newest_periods"],
        size: "default",
    },
    Rule {
        name: "nothing_for_a_period_with_none",
        entry: "S-OBSERVE-07",
        says: "nothing is sent or written for a period with no refusals",
        breaks: &["nothing_is_committed_for_a_period_with_none"],
        size: "default",
    },
];

impl RefusalCounts {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    pub fn in_the_log(s: &State, key: Key) -> bool {
        s.log.iter().any(|commit| commit.contains_key(&key))
    }

    pub fn at_rest(&self, s: &State) -> bool {
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps.into_iter().all(|step| self.next_state(s, step).is_none_or(|t| t == *s))
    }
}

impl Model for RefusalCounts {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State {
            now: 0,
            held: vec![BTreeMap::new(); self.size.nodes as usize],
            wire: vec![],
            reached: BTreeMap::new(),
            log: vec![],
            committed_this_period: false,
            twice_in_a_period: false,
            truly_refused: BTreeMap::new(),
            lost_by_a_crash: vec![],
            let_go_uncommitted: false,
            log_at_the_period_start: 0,
            sent_ever: vec![],
            lost_unsent_old: false,
            refusals: 0,
            node_crashes: 0,
            holder_crashes: 0,
            drops: 0,
        }]
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        for node in 0..self.size.nodes {
            if s.refusals < self.size.refusals && s.now < self.size.periods {
                steps.push(Step::Refuse(node));
            }
            if s.node_crashes < self.size.node_crashes {
                steps.push(Step::CrashNode(node));
            }
            for &period in s.held[node as usize].keys() {
                steps.push(Step::Send(node, period));
                steps.push(Step::Hear(node, period));
            }
            if !self.has("nothing_for_a_period_with_none") && s.now > 0 && !s.held[node as usize].contains_key(&0) {
                steps.push(Step::Send(node, 0));
            }
        }
        // Time goes on while anything waits, so a straggler has a later period to be committed in.
        if s.now < self.size.periods || !s.reached.is_empty() || s.held.iter().any(|held| !held.is_empty()) {
            steps.push(Step::Tick);
        }
        for i in 0..s.wire.len() {
            steps.push(Step::Arrive(i));
            if s.drops < self.size.drops {
                steps.push(Step::Drop(i));
            }
        }
        if !s.reached.is_empty() {
            steps.push(Step::Commit);
        }
        if s.holder_crashes < self.size.holder_crashes && !s.reached.is_empty() {
            steps.push(Step::ReplaceHolder);
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            Step::Refuse(node) => {
                *next.held[node as usize].entry(s.now).or_insert(0) += 1;
                *next.truly_refused.entry((node, s.now)).or_insert(0) += 1;
                next.refusals += 1;
            }
            Step::Tick => {
                if self.has("a_send_is_due_by_the_next_period")
                    && (0..self.size.nodes).any(|node| {
                        s.held[node as usize].keys().any(|&period| period < s.now && !s.sent_ever.contains(&(node, period)))
                    })
                {
                    return None;
                }
                if s.now < self.size.periods {
                    next.now += 1;
                } else if !s.committed_this_period {
                    return None;
                }
                next.committed_this_period = false;
                next.log_at_the_period_start = s.log.len() as u8;
            }
            Step::Send(node, period) => {
                if self.has("a_period_is_sent_once_it_ends") && period >= s.now {
                    return None;
                }
                let count = s.held[node as usize].get(&period).copied().unwrap_or(0);
                let sent = ((node, period), count);
                if s.wire.contains(&sent) {
                    return None;
                }
                next.wire.push(sent);
                next.wire.sort();
                if !next.sent_ever.contains(&(node, period)) {
                    next.sent_ever.push((node, period));
                    next.sent_ever.sort();
                }
                if !self.has("kept_until_committed") {
                    next.held[node as usize].remove(&period);
                    if !Self::in_the_log(s, (node, period)) {
                        next.let_go_uncommitted = true;
                    }
                }
            }
            Step::Arrive(i) => {
                let (key, count) = next.wire.remove(i);
                let taken = next.reached.get(&key).copied().unwrap_or(0);
                next.reached.insert(key, taken.max(count));
            }
            Step::Drop(i) => {
                next.wire.remove(i);
                next.drops += 1;
            }
            Step::Commit => {
                if self.has("one_commit_a_period") && s.committed_this_period {
                    return None;
                }
                let mut commit = s.reached.clone();
                if self.has("each_key_once") {
                    commit.retain(|key, _| !Self::in_the_log(s, *key));
                }
                next.reached.clear();
                next.twice_in_a_period |= s.committed_this_period && !commit.is_empty();
                if !commit.is_empty() {
                    next.log.push(commit);
                    next.committed_this_period = true;
                }
            }
            // A commit's answer: the node lets go of what the log holds, and of nothing else.
            Step::Hear(node, period) => {
                if !Self::in_the_log(s, (node, period)) {
                    return None;
                }
                next.held[node as usize].remove(&period);
            }
            Step::CrashNode(node) => {
                let was = std::mem::take(&mut next.held[node as usize]);
                for &period in was.keys() {
                    if !Self::in_the_log(s, (node, period)) {
                        next.lost_by_a_crash.push((node, period));
                        next.lost_unsent_old |= !s.sent_ever.contains(&(node, period)) && period + 1 < s.now;
                    }
                }
                next.lost_by_a_crash.sort();
                next.lost_by_a_crash.dedup();
                next.node_crashes += 1;
            }
            Step::ReplaceHolder => {
                next.reached.clear();
                next.holder_crashes += 1;
            }
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for RefusalCounts {
    fn title() -> &'static str {
        "refusal-counts-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size { name: size.into(), nodes: 2, periods: 2, refusals: 3, node_crashes: 1, holder_crashes: 1, drops: 1 };
        let mut chosen = match size {
            "default" => base,
            "small" => Size { refusals: 2, holder_crashes: 0, ..base },
            "three-periods" => Size { periods: 3, refusals: 4, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "NODES" => chosen.nodes = number,
                "PERIODS" => chosen.periods = number,
                "REFUSALS" => chosen.refusals = number,
                "NODE_CRASHES" => chosen.node_crashes = number,
                "HOLDER_CRASHES" => chosen.holder_crashes = number,
                "DROPS" => chosen.drops = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "one app, size {} (NODES {}, PERIODS {}, REFUSALS {}, NODE_CRASHES {}, HOLDER_CRASHES {}, DROPS {}){}",
            c.name,
            c.nodes,
            c.periods,
            c.refusals,
            c.node_crashes,
            c.holder_crashes,
            c.drops,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
