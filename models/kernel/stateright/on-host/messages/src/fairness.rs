//! L-4 under fairness, which Stateright does not support: its `eventually` has no
//! fairness and ignores runs that loop. This is the standard fair-cycle search over the
//! same model's explicit state graph, carried over from the one-log trial's fair.rs.
//!
//! A-1 (5.3): the tail of a run has no Crash, Restart, Drop, lost reply, Skew, DeployOther
//! or steal, and some node is up. A-2: weak fairness on Acquire of an actor (while its
//! owner is down, a Follower or none; under TAKEOVER = WhenNextNeeded only while a Msg to
//! it is in the wire), AcquireAll likewise, Recover, Adopt, Poll, StoreReceive with the
//! reply delivered (the late commit of a requested Change included), Recheck (FENCE's second
//! value), Sync (while its append's fate is unknown or its view is behind) and Tick. A-3: strong fairness on Deliver, Receive, ReceiveReply, EndUnknown and StartFire.
//!
//! <>[]goal fails exactly when some reachable set of states C, strongly connected by tail
//! steps, has a fair run that stays in C forever and passes a state where the goal is
//! false. A run looping through all of C is fair when every weakly fair class is disabled
//! somewhere in C or taken inside C, and every strongly fair class is enabled nowhere in C
//! or taken inside C. A strong class that breaks the rule forces the run out of the states
//! where it is enabled, so those are removed and the rest searched again. A single state
//! with no step inside is a run that stutters there forever, judged by the same rules.

use crate::config::*;
use crate::properties;
use crate::records::*;
use crate::state::*;
use crate::steps::Step;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FairnessClass {
    Acquire(Actor),
    AcquireAll,
    Recover(Node, Actor),
    Sync(Node, Actor),
    Recheck(Node, Actor),
    StoreReceive(WireEntry),
    Adopt(Node),
    Poll(Node),
    CommitChange,
    Tick,
    Deliver(Node, MessageId),
    Receive(Node, Message),
    ReceiveReply(Node, Message, MessageOutcome),
    EndUnknown(Node, MessageId),
    StartFire(Node, Position),
}

impl FairnessClass {
    /// A-3's classes; the others are A-2's, weakly fair.
    fn is_strongly_fair(self) -> bool {
        matches!(
            self,
            FairnessClass::Deliver(..)
                | FairnessClass::Receive(..)
                | FairnessClass::ReceiveReply(..)
                | FairnessClass::EndUnknown(..)
                | FairnessClass::StartFire(..)
        )
    }
}

/// How a step counts in a run's fault-free tail.
pub enum TailStep {
    Fault,               // a fault (A-1): not in the tail
    NoFairness,          // in the tail, and no fairness covers it
    Fair(FairnessClass), // in the tail, and fair by this class
}

/// A-1 to A-3: how each step counts in the tail of a run.
pub fn classify_tail_step(model: &MessagesModel, state: &KernelState, step: &Step) -> TailStep {
    use Step::*;
    let needed = |actor: Actor| {
        model.config.choices.takeover.is_v2()
            || state.wire.iter().any(|entry| matches!(entry, WireEntry::Message(message) if model.config.receiver_of(message.id) == actor))
    };
    let fair_if = |condition: bool, class: FairnessClass| if condition { TailStep::Fair(class) } else { TailStep::NoFairness };
    match *step {
        Crash(_) | Restart(..) | Drop(_) | StoreReceive { reply_delivered: false, .. } | Skew(..) | DeployOther => TailStep::Fault,
        Acquire(_, actor) if model.acquire_would_steal(state, actor) => TailStep::Fault,
        AcquireAll(_) if model.actors.iter().any(|&actor| model.acquire_would_steal(state, actor)) => TailStep::Fault,
        Acquire(_, actor) => fair_if(needed(actor), FairnessClass::Acquire(actor)),
        AcquireAll(_) => fair_if(model.actors.iter().any(|&actor| needed(actor)), FairnessClass::AcquireAll),
        Recover(node, actor, _) => TailStep::Fair(FairnessClass::Recover(node, actor)),
        Sync(node, actor) => {
            let local = state.actor_on(node, actor);
            let fate_unknown_or_behind = local.in_flight.is_some() || local.view != state.store(actor).load();
            fair_if(fate_unknown_or_behind, FairnessClass::Sync(node, actor))
        }
        Recheck(node, actor) => TailStep::Fair(FairnessClass::Recheck(node, actor)),
        StoreReceive { part, reply_delivered: true } => TailStep::Fair(FairnessClass::StoreReceive(part)),
        Adopt(node) => TailStep::Fair(FairnessClass::Adopt(node)),
        Poll(node) => TailStep::Fair(FairnessClass::Poll(node)),
        Tick => TailStep::Fair(FairnessClass::Tick),
        Deliver(node, id) => TailStep::Fair(FairnessClass::Deliver(node, id)),
        Receive(node, _, message) => TailStep::Fair(FairnessClass::Receive(node, message)),
        ReceiveReply(node, message, outcome) => TailStep::Fair(FairnessClass::ReceiveReply(node, message, outcome)),
        EndUnknown(node, id) => TailStep::Fair(FairnessClass::EndUnknown(node, id)),
        StartFire(node, arming) => TailStep::Fair(FairnessClass::StartFire(node, arming)),
        CommitChange if state.change_requested => TailStep::Fair(FairnessClass::CommitChange),
        Request(..) | RequestChange | CommitChange | Reload(..) | Snapshot(..) | Compact(_) => TailStep::NoFairness,
    }
}

// flags kept per state of the graph
const GOAL_HOLDS: u8 = 1;
const SOME_NODE_UP: u8 = 2;
const WITNESS_REACHED: u8 = 4;
const NO_STEP_ENABLED: u8 = 8;

const NO_CLASS: u32 = u32::MAX; // a tail edge no fairness covers
const NO_PARENT: u32 = u32::MAX; // an initial state

/// How the search first reached a state: its parent and the index of the step in
/// candidate_steps; for an initial state, NO_PARENT and its index among the initial states.
struct Discovery { parent: u32, step_index: u32 }

/// One tail step: from state, to state, and its fairness class's id or NO_CLASS.
struct TailEdge { from: u32, to: u32, class: u32 }

pub struct StateGraph {
    initial_states: Vec<KernelState>,
    discoveries: Vec<Discovery>,
    first_edge: Vec<u32>, // tail edges of state i: edges[first_edge[i] .. first_edge[i + 1]]
    edges: Vec<TailEdge>, // sorted by from
    classes: Vec<FairnessClass>,
    flags: Vec<u8>,
    id_by_fingerprint: HashMap<u64, u32>,
    pub transitions: usize,
}

fn fingerprint(state: &KernelState) -> u64 {
    let mut hasher = DefaultHasher::new();
    state.hash(&mut hasher);
    hasher.finish()
}

fn state_flags(model: &MessagesModel, state: &KernelState) -> u8 {
    let mut flags = 0;
    if properties::every_committed_message_has_an_outcome(model, state) {
        flags |= GOAL_HOLDS;
    }
    if state.nodes.iter().any(|node| node.up) {
        flags |= SOME_NODE_UP;
    }
    if model.no_step_enabled(state) {
        flags |= NO_STEP_ENABLED;
        if properties::every_message_ended_after_a_crash_or_steal(model, state) {
            flags |= WITNESS_REACHED;
        }
    }
    flags
}

/// Explores every reachable state depth first and records each one's tail steps.
pub fn build_state_graph(model: &MessagesModel) -> StateGraph {
    let initial_states = model.initial_states();
    let mut graph = StateGraph {
        initial_states: initial_states.clone(),
        discoveries: vec![],
        first_edge: vec![],
        edges: vec![],
        classes: vec![],
        flags: vec![],
        id_by_fingerprint: HashMap::new(),
        transitions: 0,
    };
    let mut class_id: HashMap<FairnessClass, u32> = HashMap::new();
    let mut to_explore = vec![];
    for (i, state) in initial_states.into_iter().enumerate() {
        if graph.id_by_fingerprint.insert(fingerprint(&state), graph.discoveries.len() as u32).is_none() {
            to_explore.push((graph.discoveries.len() as u32, state));
            graph.discoveries.push(Discovery { parent: NO_PARENT, step_index: i as u32 });
        }
    }
    let mut steps = Vec::new();
    while let Some((id, state)) = to_explore.pop() {
        model.candidate_steps(&state, &mut steps);
        for (step_index, step) in steps.drain(..).enumerate() {
            let Some(next) = model.next_state(&state, step) else { continue };
            graph.transitions += 1;
            let next_fingerprint = fingerprint(&next);
            let tail_step = classify_tail_step(model, &state, &step);
            let to = match graph.id_by_fingerprint.get(&next_fingerprint) {
                Some(&to) => to,
                None => {
                    let to = graph.discoveries.len() as u32;
                    graph.id_by_fingerprint.insert(next_fingerprint, to);
                    graph.discoveries.push(Discovery { parent: id, step_index: step_index as u32 });
                    to_explore.push((to, next));
                    if to % 2_000_000 == 0 {
                        eprintln!("  .. {to} states");
                    }
                    to
                }
            };
            match tail_step {
                TailStep::Fault => {}
                TailStep::NoFairness => graph.edges.push(TailEdge { from: id, to, class: NO_CLASS }),
                TailStep::Fair(class) => {
                    let new_id = graph.classes.len() as u32;
                    let class = *class_id.entry(class).or_insert_with(|| {
                        graph.classes.push(class);
                        new_id
                    });
                    graph.edges.push(TailEdge { from: id, to, class });
                }
            }
        }
        if graph.flags.len() <= id as usize {
            graph.flags.resize(id as usize + 1, 0);
        }
        graph.flags[id as usize] = state_flags(model, &state);
    }
    graph.flags.resize(graph.discoveries.len(), 0);
    graph.edges.sort_unstable_by_key(|edge| edge.from);
    let mut edge = 0;
    for id in 0..graph.discoveries.len() as u32 {
        graph.first_edge.push(edge as u32);
        while edge < graph.edges.len() && graph.edges[edge].from == id {
            edge += 1;
        }
    }
    graph.first_edge.push(graph.edges.len() as u32);
    graph
}

pub struct FairRunFailure {
    pub path: Vec<Step>,
    pub goal_false_state: KernelState,
    pub steps_inside: Vec<Step>,
    pub fair_set_size: usize,
}

impl StateGraph {
    pub fn state_count(&self) -> usize {
        self.discoveries.len()
    }

    pub fn witness_reached(&self) -> bool {
        self.flags.iter().any(|&flags| flags & WITNESS_REACHED != 0)
    }

    pub fn states_where_goal_is_false(&self) -> usize {
        self.flags.iter().filter(|&&flags| flags & GOAL_HOLDS == 0).count()
    }

    fn edges_from(&self, state: u32) -> &[TailEdge] {
        &self.edges[self.first_edge[state as usize] as usize..self.first_edge[state as usize + 1] as usize]
    }

    fn goal_is_false_at(&self, state: u32) -> bool {
        self.flags[state as usize] & GOAL_HOLDS == 0
    }

    /// Strongly connected components of the tail graph restricted to `subset` (Tarjan's
    /// algorithm, without recursion).
    fn strongly_connected_components(&self, subset: &[u32]) -> Vec<Vec<u32>> {
        const UNVISITED: u32 = u32::MAX;
        let count = subset.len();
        let is_whole_graph = count == self.state_count();
        let local_ids: HashMap<u32, usize> =
            if is_whole_graph { HashMap::new() } else { subset.iter().enumerate().map(|(i, &state)| (state, i)).collect() };
        let local_id = |state: u32| if is_whole_graph { Some(state as usize) } else { local_ids.get(&state).copied() };
        let (mut visit_order, mut low_link, mut on_stack) = (vec![UNVISITED; count], vec![0u32; count], vec![false; count]);
        let (mut stack, mut components, mut next_visit) = (vec![], vec![], 0u32);
        let mut call_stack: Vec<(usize, usize)> = vec![]; // (local id, how many of its edges are done)
        for root in 0..count {
            if visit_order[root] != UNVISITED {
                continue;
            }
            visit_order[root] = next_visit;
            low_link[root] = next_visit;
            next_visit += 1;
            stack.push(root);
            on_stack[root] = true;
            call_stack.push((root, 0));
            while let Some(&(current, edges_done)) = call_stack.last() {
                let edges = self.edges_from(subset[current]);
                if edges_done < edges.len() {
                    call_stack.last_mut().unwrap().1 += 1;
                    if let Some(target) = local_id(edges[edges_done].to) {
                        if visit_order[target] == UNVISITED {
                            visit_order[target] = next_visit;
                            low_link[target] = next_visit;
                            next_visit += 1;
                            stack.push(target);
                            on_stack[target] = true;
                            call_stack.push((target, 0));
                        } else if on_stack[target] {
                            low_link[current] = low_link[current].min(visit_order[target]);
                        }
                    }
                } else {
                    call_stack.pop();
                    if let Some(&(caller, _)) = call_stack.last() {
                        low_link[caller] = low_link[caller].min(low_link[current]);
                    }
                    if low_link[current] == visit_order[current] {
                        let mut component = vec![];
                        loop {
                            let member = stack.pop().unwrap();
                            on_stack[member] = false;
                            component.push(subset[member]);
                            if member == current {
                                break;
                            }
                        }
                        components.push(component);
                    }
                }
            }
        }
        components
    }

    /// A fair run that stays in `component` forever and passes a state where the goal fails.
    fn fair_run_inside(&self, component: Vec<u32>) -> Option<Vec<u32>> {
        let inside: HashSet<u32> = component.iter().copied().collect();
        let mut states_enabled_at: HashMap<u32, usize> = HashMap::new();
        let mut taken_inside: HashSet<u32> = HashSet::new();
        for &state in &component {
            let mut enabled_here = HashSet::new();
            for edge in self.edges_from(state) {
                if edge.class != NO_CLASS {
                    enabled_here.insert(edge.class);
                    if inside.contains(&edge.to) {
                        taken_inside.insert(edge.class);
                    }
                }
            }
            for class in enabled_here {
                *states_enabled_at.entry(class).or_default() += 1;
            }
        }
        let is_strong = |class: u32| self.classes[class as usize].is_strongly_fair();
        let weak_class_starved =
            states_enabled_at.iter().any(|(&class, &states)| !is_strong(class) && states == component.len() && !taken_inside.contains(&class));
        if weak_class_starved {
            return None; // a weakly fair class enabled throughout and never taken
        }
        if let Some(&starved) = states_enabled_at.keys().find(|&&class| is_strong(class) && !taken_inside.contains(&class)) {
            let rest: Vec<u32> = component.into_iter().filter(|&state| !self.edges_from(state).iter().any(|edge| edge.class == starved)).collect();
            return self.strongly_connected_components(&rest).into_iter().find_map(|part| self.fair_run_inside(part));
        }
        let some_node_up = self.flags[component[0] as usize] & SOME_NODE_UP != 0; // A-1
        (some_node_up && component.iter().any(|&state| self.goal_is_false_at(state))).then_some(component)
    }

    /// The steps from an initial state to `state`, and the state they reach.
    fn replay_to(&self, model: &MessagesModel, state: u32) -> (Vec<Step>, KernelState) {
        let mut discoveries_back = vec![];
        let mut current = state;
        loop {
            let discovery = &self.discoveries[current as usize];
            discoveries_back.push(discovery);
            if discovery.parent == NO_PARENT {
                break;
            }
            current = discovery.parent;
        }
        discoveries_back.reverse();
        let mut replayed = self.initial_states[discoveries_back[0].step_index as usize].clone();
        let mut path = vec![];
        let mut steps = Vec::new();
        for discovery in &discoveries_back[1..] {
            model.candidate_steps(&replayed, &mut steps);
            let step = steps[discovery.step_index as usize];
            steps.clear();
            replayed = model.next_state(&replayed, step).expect("replay");
            path.push(step);
        }
        (path, replayed)
    }

    /// Checks <>[]goal (L-4) under A-1, A-2 and A-3.
    pub fn find_fair_run_that_never_ends(&self, model: &MessagesModel) -> Option<FairRunFailure> {
        let all_states: Vec<u32> = (0..self.state_count() as u32).collect();
        let fair_set = self.strongly_connected_components(&all_states).into_iter().find_map(|component| self.fair_run_inside(component))?;
        let goal_false = *fair_set.iter().find(|&&state| self.goal_is_false_at(state)).unwrap();
        let (path, goal_false_state) = self.replay_to(model, goal_false);
        let inside: HashSet<u32> = fair_set.iter().copied().collect();
        let mut candidates = Vec::new();
        model.candidate_steps(&goal_false_state, &mut candidates);
        let steps_inside = candidates
            .into_iter()
            .filter(|step| {
                !matches!(classify_tail_step(model, &goal_false_state, step), TailStep::Fault)
                    && model.next_state(&goal_false_state, *step).is_some_and(|next| {
                        self.id_by_fingerprint.get(&fingerprint(&next)).is_some_and(|id| inside.contains(id))
                    })
            })
            .collect();
        Some(FairRunFailure { path, goal_false_state, steps_inside, fair_set_size: fair_set.len() })
    }
}
