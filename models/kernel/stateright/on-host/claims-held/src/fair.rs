//! Liveness under the fairness of protocol 5.3, which Stateright does not support: its
//! `eventually` has no fairness and ignores runs that loop. This is the standard fair-cycle
//! search over the model's explicit state graph (carried from the one-log trial model).
//!
//! A-1: after some point no fault happens: the tail of a run uses no Crash, Restart, Drop, lost
//! reply, Lapse (a lease running out), Adopt clear, Skew or steal (an Acquire while the owner is up
//! and Recovering or Holder), and some node is up. Clients send their requests at the start.
//! Reload (Unload then Load) is a step no fairness covers; it is bounded, so no cycle takes it.
//! So is Retry (ROUNDS 2: a client's new round after its answer): a run may stop before it.
//! A-2: weak fairness on Acquire of an actor by some up node (AcquireAll under Raft) while its
//! owner is down, a Follower or none (TAKEOVER = WhenOwnerLost; under WhenNextNeeded only while a
//! request for it is retried or a Msg, ClaimReq or Check to it is in the wire); Recover, Renew,
//! StoreReceive with the reply delivered, Tick; Sync of (n, a) while an append's fate is unknown
//! or the view is behind the store; the kernel steps of 4.3 and 4.4 not in A-3 (ClaimResend,
//! AskCheck); and, under FENCE's second value, Recheck.
//! A-3: strong fairness on Request for a request its client keeps retrying, and on Deliver,
//! Receive, ReceiveReply, GrantClaim, GotClaim, SettleClaim and AnswerCheck.
//!
//! <>[]goal fails exactly when some reachable set of states C, strongly connected by tail steps,
//! has a fair run that stays in C forever and passes a state where goal is false. A run that
//! loops through all of C is fair when every weakly fair class is disabled somewhere in C or taken
//! inside C, and every strongly fair class is enabled nowhere in C or taken inside C. A class that
//! breaks the strong rule forces the run out of the states where it is enabled, so those are
//! removed and the rest is searched again. A single state with no step inside is a run that
//! stutters there forever, and the same two rules decide whether that is fair.

use crate::model::{ClaimsModel, Step};
use crate::props::{GOALS, actor_is_needed, run_had_a_crash_or_steal};
use crate::state::*;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

/// A class of steps fairness speaks of: A-2's are weak, A-3's strong.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FairnessClass {
    Acquire(Actor),
    AcquireAll,
    Recover(Node, Actor),
    Renew(Node),
    StoreReceive(Message),
    Sync(Node, Actor),
    Tick,
    ClaimResend(Node, Actor),
    AskCheck(Node, Slot),
    Request(Node, WorkItem),
    GrantClaim(Node, Message),
    GotClaim(Node, Message),
    AnswerCheck(Node, Message),
    SettleClaim(Node, Slot, Message),
    Deliver(Node, Actor),
    Receive(Node, Message),
    ReceiveReply(Node, Message),
    Recheck(Node, Actor),
}
impl FairnessClass {
    fn is_strongly_fair(&self) -> bool {
        use FairnessClass::*;
        matches!(self, Request(..) | GrantClaim(..) | GotClaim(..) | AnswerCheck(..) | SettleClaim(..) | Deliver(..) | Receive(..) | ReceiveReply(..))
    }
}

/// A step in a run's fault-free tail: None for a fault (not in the tail), Some(None) for a step
/// no fairness covers, Some(Some(class)) for a step of that class.
pub fn fairness_of_step(model: &ClaimsModel, state: &KernelState, step: &Step) -> Option<Option<FairnessClass>> {
    use Step::*;
    let takeover_is_fair = |actor: Actor| model.config.takeover == Takeover::WhenOwnerLost || actor_is_needed(model, state, actor);
    Some(match *step {
        Crash(_) | Restart(..) | Drop(_) | StoreReceive(_, false) | Lapse(_) | Adopt(..) | Skew(..) => return None,
        Acquire(_, actor) if model.acquiring_is_a_steal(state, actor) => return None,
        AcquireAll(_) if model.config.actors.iter().any(|&actor| model.acquiring_is_a_steal(state, actor)) => return None,
        Acquire(_, actor) => takeover_is_fair(actor).then_some(FairnessClass::Acquire(actor)),
        AcquireAll(_) => model.config.actors.iter().any(|&actor| takeover_is_fair(actor)).then_some(FairnessClass::AcquireAll),
        Recover(node, actor, _) => Some(FairnessClass::Recover(node, actor)),
        Renew(node) => Some(FairnessClass::Renew(node)),
        StoreReceive(part, true) => Some(FairnessClass::StoreReceive(part)),
        Sync(node, actor) => {
            let node_actor = state.node_actor(node, actor);
            let in_store = state.store_of(actor);
            let view_is_behind = node_actor.view_len as usize != in_store.log.len() || node_actor.view_area != in_store.restored_area();
            let fate_unknown_or_view_behind = node_actor.inflight.is_some() || view_is_behind;
            fate_unknown_or_view_behind.then_some(FairnessClass::Sync(node, actor))
        }
        Tick => Some(FairnessClass::Tick),
        Reload(..) | Retry(_) => None,
        ClaimResend(node, actor) => Some(FairnessClass::ClaimResend(node, actor)),
        AskCheck(node, slot) => Some(FairnessClass::AskCheck(node, slot)),
        Request(node, item) => Some(FairnessClass::Request(node, item)),
        GrantClaim(node, message) => Some(FairnessClass::GrantClaim(node, message)),
        GotClaim(node, message) => Some(FairnessClass::GotClaim(node, message)),
        AnswerCheck(node, message) => Some(FairnessClass::AnswerCheck(node, message)),
        SettleClaim(node, slot, message) => Some(FairnessClass::SettleClaim(node, slot, message)),
        Deliver(node, actor) => Some(FairnessClass::Deliver(node, actor)),
        Receive(node, message) => Some(FairnessClass::Receive(node, message)),
        ReceiveReply(node, message) => Some(FairnessClass::ReceiveReply(node, message)),
        Recheck(node, actor) => Some(FairnessClass::Recheck(node, actor)),
    })
}

// States and classes are named by ids. These are the bits of a state's flags, and the absent id.
const SOME_NODE_IS_UP: u32 = 1 << 31;
const NO_ID: u32 = u32::MAX;
fn goal_holds_bit(goal: usize) -> u32 { 1 << goal }
fn goal_witness_bit(goal: usize) -> u32 { 1 << (8 + goal) }

/// One tail step of the graph. `class` is NO_ID for a step no fairness covers.
struct GraphStep { from: u32, to: u32, class: u32 }

pub struct Graph {
    start_states: Vec<KernelState>,
    reached_by: Vec<(u32, u32)>, // per state: the state it was first reached from, and the step's place among possible_steps
    first_step_of: Vec<u32>,     // per state: where its steps begin in `steps`
    steps: Vec<GraphStep>,
    classes: Vec<FairnessClass>,
    flags: Vec<u32>, // per state: goal_holds_bit, goal_witness_bit, SOME_NODE_IS_UP
    id_of_fingerprint: HashMap<u64, u32>,
    pub transitions: usize,
    pub complete: bool, // false: the time limit stopped the build, so no result is given
}

fn fingerprint(state: &KernelState) -> u64 {
    let mut hasher = DefaultHasher::new();
    state.hash(&mut hasher);
    hasher.finish()
}

fn flags_of(model: &ClaimsModel, state: &KernelState) -> u32 {
    let mut flags = 0;
    for (index, goal) in GOALS.iter().enumerate() {
        if (goal.goal)(model, state) {
            flags |= goal_holds_bit(index);
            if run_had_a_crash_or_steal(state) && (goal.ending)(model, state) { flags |= goal_witness_bit(index) }
        }
    }
    if state.nodes.iter().any(|node| node.up) { flags |= SOME_NODE_IS_UP }
    flags
}

/// Builds the whole state graph, depth first, on one thread.
pub fn build_graph(model: &ClaimsModel, deadline: std::time::Instant) -> Graph {
    let starts = model.start_states();
    let mut graph = Graph {
        start_states: starts.clone(),
        reached_by: vec![],
        first_step_of: vec![],
        steps: vec![],
        classes: vec![],
        flags: vec![],
        id_of_fingerprint: HashMap::new(),
        transitions: 0,
        complete: true,
    };
    let mut class_ids: HashMap<FairnessClass, u32> = HashMap::new();
    let mut to_visit = vec![];
    for (index, start) in starts.into_iter().enumerate() {
        if graph.id_of_fingerprint.insert(fingerprint(&start), graph.reached_by.len() as u32).is_none() {
            to_visit.push((graph.reached_by.len() as u32, start));
            graph.reached_by.push((NO_ID, index as u32));
        }
    }
    let mut possible = Vec::new();
    while let Some((id, state)) = to_visit.pop() {
        if id % 65536 == 0 && std::time::Instant::now() > deadline { graph.complete = false; break }
        model.possible_steps(&state, &mut possible);
        for (place, step) in possible.drain(..).enumerate() {
            let Some(after) = model.state_after(&state, step) else { continue };
            graph.transitions += 1;
            let after_fingerprint = fingerprint(&after);
            let fairness = fairness_of_step(model, &state, &step);
            let to = match graph.id_of_fingerprint.get(&after_fingerprint) {
                Some(&known) => known,
                None => {
                    let new_id = graph.reached_by.len() as u32;
                    graph.id_of_fingerprint.insert(after_fingerprint, new_id);
                    graph.reached_by.push((id, place as u32));
                    to_visit.push((new_id, after));
                    if new_id % 2_000_000 == 0 { eprintln!("  .. {new_id} states") }
                    new_id
                }
            };
            if let Some(class) = fairness {
                let class = class.map_or(NO_ID, |class| {
                    let new_class_id = graph.classes.len() as u32;
                    *class_ids.entry(class).or_insert_with(|| { graph.classes.push(class); new_class_id })
                });
                graph.steps.push(GraphStep { from: id, to, class });
            }
        }
        if graph.flags.len() <= id as usize { graph.flags.resize(id as usize + 1, 0) }
        graph.flags[id as usize] = flags_of(model, &state);
    }
    graph.flags.resize(graph.reached_by.len(), 0);
    graph.steps.sort_unstable_by_key(|step| step.from);
    let mut place = 0;
    for id in 0..graph.reached_by.len() as u32 {
        graph.first_step_of.push(place as u32);
        while place < graph.steps.len() && graph.steps[place].from == id { place += 1 }
    }
    graph.first_step_of.push(graph.steps.len() as u32);
    graph
}

/// A fair cycle where a goal is false: how to reach it, and its size.
pub struct Violation {
    pub start: KernelState,
    pub path: Vec<Step>,
    pub loop_steps: Vec<Step>,
    pub size: usize,
}

impl Graph {
    pub fn state_count(&self) -> usize { self.reached_by.len() }
    fn steps_from(&self, state: u32) -> &[GraphStep] {
        &self.steps[self.first_step_of[state as usize] as usize..self.first_step_of[state as usize + 1] as usize]
    }
    fn class_is_strongly_fair(&self, class: u32) -> bool { self.classes[class as usize].is_strongly_fair() }

    /// The strongly connected components of this set of states, by tail steps inside it: a depth-first
    /// search kept on an explicit stack, so a long run cannot overflow the thread's own.
    fn strongly_connected_components(&self, set: &[u32]) -> Vec<Vec<u32>> {
        let size = set.len();
        let covers_all_states = size == self.state_count();
        let place_of: HashMap<u32, usize> = if covers_all_states { HashMap::new() } else { set.iter().enumerate().map(|(place, &state)| (state, place)).collect() };
        let place_in_set = |state: u32| if covers_all_states { Some(state as usize) } else { place_of.get(&state).copied() };
        let (mut order, mut lowest, mut on_stack) = (vec![u32::MAX; size], vec![0u32; size], vec![false; size]);
        let (mut stack, mut components, mut next_order) = (vec![], vec![], 0u32);
        let mut calls: Vec<(usize, usize)> = vec![];
        for root in 0..size {
            if order[root] != u32::MAX { continue }
            order[root] = next_order;
            lowest[root] = next_order;
            next_order += 1;
            stack.push(root);
            on_stack[root] = true;
            calls.push((root, 0));
            while let Some(&(visiting, step_index)) = calls.last() {
                let steps = self.steps_from(set[visiting]);
                if step_index < steps.len() {
                    calls.last_mut().unwrap().1 += 1;
                    if let Some(target) = place_in_set(steps[step_index].to) {
                        if order[target] == u32::MAX {
                            order[target] = next_order;
                            lowest[target] = next_order;
                            next_order += 1;
                            stack.push(target);
                            on_stack[target] = true;
                            calls.push((target, 0));
                        } else if on_stack[target] {
                            lowest[visiting] = lowest[visiting].min(order[target]);
                        }
                    }
                } else {
                    calls.pop();
                    if let Some(&(caller, _)) = calls.last() { lowest[caller] = lowest[caller].min(lowest[visiting]) }
                    if lowest[visiting] == order[visiting] {
                        let mut component = vec![];
                        loop {
                            let member = stack.pop().unwrap();
                            on_stack[member] = false;
                            component.push(set[member]);
                            if member == visiting { break }
                        }
                        components.push(component);
                    }
                }
            }
        }
        components
    }

    /// The fair part of this component where the goal is false somewhere, if there is one: the rules
    /// at the head of this file.
    fn fair_set_with_goal_false(&self, component: Vec<u32>, goal: usize) -> Option<Vec<u32>> {
        let strong_fairness_applies = GOALS[goal].needs_strong_fairness;
        let class_counts = |class: u32| class != NO_ID && (strong_fairness_applies || !self.class_is_strongly_fair(class));
        let inside: HashSet<u32> = component.iter().copied().collect();
        let mut states_enabling: HashMap<u32, usize> = HashMap::new();
        let mut taken_inside: HashSet<u32> = HashSet::new();
        for &state in &component {
            let mut enabled_here = HashSet::new();
            for step in self.steps_from(state) {
                if class_counts(step.class) {
                    enabled_here.insert(step.class);
                    if inside.contains(&step.to) { taken_inside.insert(step.class); }
                }
            }
            for class in enabled_here { *states_enabling.entry(class).or_default() += 1 }
        }
        let weak_rule_breaks = states_enabling.iter().any(|(&class, &states)| {
            !self.class_is_strongly_fair(class) && states == component.len() && !taken_inside.contains(&class)
        });
        if weak_rule_breaks { return None }
        if let Some(&class) = states_enabling.keys().find(|&&class| self.class_is_strongly_fair(class) && !taken_inside.contains(&class)) {
            let rest: Vec<u32> = component.into_iter().filter(|&state| !self.steps_from(state).iter().any(|step| step.class == class)).collect();
            return self.strongly_connected_components(&rest).into_iter().find_map(|part| self.fair_set_with_goal_false(part, goal));
        }
        let some_node_is_up = self.flags[component[0] as usize] & SOME_NODE_IS_UP != 0;
        let goal_is_false_somewhere = component.iter().any(|&state| self.flags[state as usize] & goal_holds_bit(goal) == 0);
        (some_node_is_up && goal_is_false_somewhere).then_some(component)
    }

    /// The run the search first reached this state by: its start, its steps, and the state.
    fn replay_to(&self, model: &ClaimsModel, target: u32) -> (KernelState, Vec<Step>, KernelState) {
        let mut ancestry = vec![];
        let mut at = target;
        loop {
            let (from, place) = self.reached_by[at as usize];
            ancestry.push((from, place));
            if from == NO_ID { break }
            at = from;
        }
        ancestry.reverse();
        let start = self.start_states[ancestry[0].1 as usize].clone();
        let mut state = start.clone();
        let mut path = vec![];
        let mut possible = Vec::new();
        for &(_, place) in &ancestry[1..] {
            model.possible_steps(&state, &mut possible);
            let step = possible[place as usize];
            possible.clear();
            state = model.state_after(&state, step).expect("replay");
            path.push(step);
        }
        (start, path, state)
    }

    /// A fair cycle on which this goal never comes to hold for good, if there is one.
    pub fn find_violation(&self, model: &ClaimsModel, goal: usize) -> Option<Violation> {
        let all_states: Vec<u32> = (0..self.state_count() as u32).collect();
        let fair_set = self.strongly_connected_components(&all_states).into_iter().find_map(|component| self.fair_set_with_goal_false(component, goal))?;
        let goal_false_state = *fair_set.iter().find(|&&state| self.flags[state as usize] & goal_holds_bit(goal) == 0).unwrap();
        let (start, path, state) = self.replay_to(model, goal_false_state);
        let inside: HashSet<u32> = fair_set.iter().copied().collect();
        let mut possible = Vec::new();
        model.possible_steps(&state, &mut possible);
        let stays_inside = |step: &Step| {
            model.state_after(&state, *step).is_some_and(|after| self.id_of_fingerprint.get(&fingerprint(&after)).is_some_and(|id| inside.contains(id)))
        };
        let loop_steps = possible.into_iter().filter(|step| fairness_of_step(model, &state, step).is_some() && stays_inside(step)).collect();
        Some(Violation { start, path, loop_steps, size: fair_set.len() })
    }
    pub fn goal_witness_reached(&self, goal: usize) -> bool { self.flags.iter().any(|&flags| flags & goal_witness_bit(goal) != 0) }
    pub fn states_with_goal_false(&self, goal: usize) -> usize { self.flags.iter().filter(|&&flags| flags & goal_holds_bit(goal) == 0).count() }
}
