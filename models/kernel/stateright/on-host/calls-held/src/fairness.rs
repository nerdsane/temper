//! Liveness under the fairness of protocol 5.3, which Stateright does not support: its
//! `eventually` has no fairness and ignores runs that loop. This is the standard
//! fair-cycle search over the model's explicit state graph, carried from the one-log
//! trial model.
//!
//! A-1: after some point no fault happens: the tail of a run uses no Crash, Restart,
//! Drop, lost store reply, lease lapse, steal (an Acquire while the owner is up and
//! Recovering or Holder) or Fence, and some node is up. Perform's "reply nothing" and transient
//! choices are the destination's, not faults, so they stay in the tail.
//! A-2: weak fairness on Acquire of b by some up node while its owner is down or a
//! Follower (TAKEOVER = WhenOwnerLost; under WhenNextNeeded only while a client request
//! is retried, since this slice has no Msg, ClaimReq or Check); Recover, Recheck, Renew and
//! StoreReceive with the reply delivered; Sync of n while an append's fate is unknown or
//! its view is behind; the kernel steps of 4.6 that A-3 does not name (SendCall, Query,
//! QueryTimeout, LateAnswer); Perform with an answer, and AnswerStatus.
//! A-3: strong fairness on Request for a request its client keeps retrying (one with no
//! receipt yet), and on Begin, EndCall, GotStatus, and a run's StartEgressCall and FinishRun.
//!
//! <>[]goal fails exactly when some reachable set of states C, strongly connected by
//! tail steps, has a fair run that stays in C forever and passes a state where the goal
//! is false. A run that loops through all of C is fair when every weakly fair class is
//! disabled somewhere in C or taken inside C, and every strongly fair class is enabled
//! nowhere in C or taken inside C. A class that breaks the strong rule forces the run
//! out of the states where it is enabled, so those are removed and the rest is searched
//! again. A single state with no step inside is a run that stutters there forever, and
//! the same two rules decide whether that is fair.

use crate::model::*;
use crate::properties;
use stateright::Model;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

/// The steps one fairness rule of A-2 or A-3 covers together.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FairnessClass {
    Acquire,
    Recover(Node),
    Recheck(Node),
    Renew(Node),
    Sync(Node),
    StoreReceive(Message),
    SendCall(Node, CallId, Attempt),
    Query(Node, CallId),
    QueryTimeout(Node, CallId),
    LateAnswer(Node, CallId),
    Perform(Message),
    AnswerStatus(Message),
    Request(Node, RequestIndex),
    Begin(Node, CallId),
    EndCall(Node, CallId, Attempt),
    GotStatus(Node, CallId, Message),
    StartEgressCall(Node, RunId),
    FinishRun(Node, RunId),
}

/// A-3's classes; every other class is weakly fair (A-2).
fn is_strongly_fair(class: &FairnessClass) -> bool {
    use FairnessClass as Class;
    matches!(class, Class::Request(..) | Class::Begin(..) | Class::EndCall(..) | Class::GotStatus(..) | Class::StartEgressCall(..) | Class::FinishRun(..))
}

/// A request its client keeps retrying: one with no receipt yet.
pub fn client_keeps_retrying(model: &CallsModel, state: &KernelState, request: RequestIndex) -> bool {
    let client_key = model.client_requests[request as usize].0;
    !state.ghost.receipts.iter().any(|receipt| receipt.0 == RecordKey::Client(client_key))
}

/// What a step is in a run's fault-free tail (A-1).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TailStep {
    /// A fault: not in the tail.
    Fault,
    /// In the tail, covered by no fairness rule.
    NotFair,
    /// In the tail, covered by this class.
    Fair(FairnessClass),
}

fn fair_only_if(holds: bool, class: FairnessClass) -> TailStep {
    if holds { TailStep::Fair(class) } else { TailStep::NotFair }
}

/// How A-1, A-2 and A-3 read this step at this state.
pub fn tail_step(model: &CallsModel, state: &KernelState, action: &Action) -> TailStep {
    use Action as A;
    use FairnessClass as Class;
    match *action {
        A::Crash(_) | A::Drop(_) | A::Lapse(_) | A::Fence | A::StoreReceive(_, false) | A::StatusQueryHangs => TailStep::Fault,
        A::Reload(_) => TailStep::NotFair,
        A::Acquire(_) if state.acquire_would_steal() => TailStep::Fault,
        A::Acquire(_) => match model.config.takeover {
            Takeover::WhenOwnerLost => TailStep::Fair(Class::Acquire),
            Takeover::WhenNextNeeded => {
                let a_request_is_retried = (0..model.client_requests.len() as u8).any(|request| client_keeps_retrying(model, state, request));
                fair_only_if(a_request_is_retried, Class::Acquire)
            }
        },
        A::Recover(node, _) => TailStep::Fair(Class::Recover(node)),
        A::Recheck(node) => TailStep::Fair(Class::Recheck(node)),
        A::Renew(node) => TailStep::Fair(Class::Renew(node)),
        A::Sync(node) => {
            let this_node = &state.nodes[node as usize];
            let fate_unknown_or_view_behind = this_node.inflight.is_some() || (this_node.view_length as usize) < state.log.len();
            fair_only_if(fate_unknown_or_view_behind, Class::Sync(node))
        }
        A::StoreReceive(part, true) => TailStep::Fair(Class::StoreReceive(part)),
        A::SendCall(node, call_id, attempt) => TailStep::Fair(Class::SendCall(node, call_id, attempt)),
        A::Query(node, call_id) => TailStep::Fair(Class::Query(node, call_id)),
        A::QueryTimeout(node, call_id) => TailStep::Fair(Class::QueryTimeout(node, call_id)),
        A::LateAnswer(node, call_id, _) => TailStep::Fair(Class::LateAnswer(node, call_id)),
        A::Perform(request, CallResult::Answer | CallResult::AnswerMore) => TailStep::Fair(Class::Perform(request)),
        A::Perform(..) => TailStep::NotFair,
        A::AnswerStatus(query, _) => TailStep::Fair(Class::AnswerStatus(query)),
        A::Request(node, request) => fair_only_if(client_keeps_retrying(model, state, request), Class::Request(node, request)),
        A::Begin(node, call_id) => TailStep::Fair(Class::Begin(node, call_id)),
        A::EndCall(node, call_id, attempt, _) => TailStep::Fair(Class::EndCall(node, call_id, attempt)),
        A::GotStatus(node, call_id, answer) => TailStep::Fair(Class::GotStatus(node, call_id, answer)),
        A::StartEgressCall(node, run) => TailStep::Fair(Class::StartEgressCall(node, run)),
        A::FinishRun(node, run) => TailStep::Fair(Class::FinishRun(node, run)),
    }
}

// What the graph remembers about each state.
const GOAL_HOLDS: u8 = 1;
const GOAL_AFTER_A_FAULT: u8 = 2;
const A_NODE_IS_UP: u8 = 4;
const GOAL_AFTER_A_RETRY: u8 = 8;

/// No such state, no such class.
const NONE: u32 = u32::MAX;

/// The whole reachable state graph, with its tail steps.
pub struct StateGraph {
    initial_states: Vec<KernelState>,
    /// (parent state, index of the step in its actions()); (NONE, i) for initial state i.
    reached_from: Vec<(u32, u32)>,
    /// The tail steps of state i are tail_steps[first_step_of[i] .. first_step_of[i + 1]].
    first_step_of: Vec<u32>,
    /// (from, to, class number or NONE), sorted by from.
    tail_steps: Vec<(u32, u32, u32)>,
    classes: Vec<FairnessClass>,
    state_flags: Vec<u8>,
    state_number_of_fingerprint: HashMap<u64, u32>,
    pub transitions: usize,
}

fn fingerprint(state: &KernelState) -> u64 {
    let mut hasher = DefaultHasher::new();
    state.hash(&mut hasher);
    hasher.finish()
}

fn flags_of(model: &CallsModel, state: &KernelState, goal: fn(&CallsModel, &KernelState) -> bool) -> u8 {
    let goal_holds = goal(model, state);
    let fault_with_a_call = state.faults.crashes + state.faults.steals > 0
        && state.log.iter().any(|record| matches!(record.op, RecordOp::Call(..) | RecordOp::Run(..)));
    let answered_after_retry = properties::a_call_was_answered_after_a_retry(model, state);
    (goal_holds as u8 * GOAL_HOLDS)
        | ((goal_holds && fault_with_a_call) as u8 * GOAL_AFTER_A_FAULT)
        | ((goal_holds && answered_after_retry) as u8 * GOAL_AFTER_A_RETRY)
        | A_NODE_IS_UP
}

/// Explores every reachable state depth first and records each one's tail steps.
/// Err(n) when the graph passes `limit` states.
pub fn build_state_graph(
    model: &CallsModel,
    goal: fn(&CallsModel, &KernelState) -> bool,
    limit: usize,
) -> Result<StateGraph, usize> {
    let initial_states = model.init_states();
    let mut graph = StateGraph {
        initial_states: initial_states.clone(),
        reached_from: vec![],
        first_step_of: vec![],
        tail_steps: vec![],
        classes: vec![],
        state_flags: vec![],
        state_number_of_fingerprint: HashMap::new(),
        transitions: 0,
    };
    let mut class_number: HashMap<FairnessClass, u32> = HashMap::new();
    let mut to_explore = vec![];
    for (index, state) in initial_states.into_iter().enumerate() {
        if graph.state_number_of_fingerprint.insert(fingerprint(&state), graph.reached_from.len() as u32).is_none() {
            to_explore.push((graph.reached_from.len() as u32, state));
            graph.reached_from.push((NONE, index as u32));
        }
    }
    let mut actions = Vec::new();
    while let Some((number, state)) = to_explore.pop() {
        model.actions(&state, &mut actions);
        for (action_index, action) in actions.drain(..).enumerate() {
            let Some(next) = model.next_state(&state, action) else { continue };
            graph.transitions += 1;
            let next_fingerprint = fingerprint(&next);
            let kind = tail_step(model, &state, &action);
            let next_number = match graph.state_number_of_fingerprint.get(&next_fingerprint) {
                Some(&known) => known,
                None => {
                    let new_number = graph.reached_from.len() as u32;
                    if new_number as usize >= limit {
                        return Err(new_number as usize);
                    }
                    graph.state_number_of_fingerprint.insert(next_fingerprint, new_number);
                    graph.reached_from.push((number, action_index as u32));
                    to_explore.push((new_number, next));
                    new_number
                }
            };
            match kind {
                TailStep::Fault => {}
                TailStep::NotFair => graph.tail_steps.push((number, next_number, NONE)),
                TailStep::Fair(class) => {
                    let next_class_number = graph.classes.len() as u32;
                    let this_class_number = *class_number.entry(class).or_insert_with(|| {
                        graph.classes.push(class);
                        next_class_number
                    });
                    graph.tail_steps.push((number, next_number, this_class_number));
                }
            }
        }
        if graph.state_flags.len() <= number as usize {
            graph.state_flags.resize(number as usize + 1, 0);
        }
        graph.state_flags[number as usize] = flags_of(model, &state, goal);
    }
    graph.state_flags.resize(graph.reached_from.len(), 0);
    graph.tail_steps.sort_unstable_by_key(|step| step.0);
    let mut step_index = 0;
    for number in 0..graph.reached_from.len() as u32 {
        graph.first_step_of.push(step_index as u32);
        while step_index < graph.tail_steps.len() && graph.tail_steps[step_index].0 == number {
            step_index += 1;
        }
    }
    graph.first_step_of.push(graph.tail_steps.len() as u32);
    Ok(graph)
}

/// A fair run that never reaches the goal for good.
pub struct FairViolation {
    /// From an initial state to a state where the goal fails.
    pub path: Vec<Action>,
    /// That state.
    pub state_where_goal_fails: KernelState,
    /// Its tail steps that stay in the fair set (none: it stutters).
    pub steps_that_stay: Vec<Action>,
    /// States in the fair set.
    pub fair_set_size: usize,
}

impl StateGraph {
    pub fn state_count(&self) -> usize { self.reached_from.len() }

    /// The tail steps out of a state, as (to, class number).
    fn steps_out_of(&self, number: u32) -> impl Iterator<Item = (u32, u32)> + '_ {
        let first = self.first_step_of[number as usize] as usize;
        let end = self.first_step_of[number as usize + 1] as usize;
        self.tail_steps[first..end].iter().map(|step| (step.1, step.2))
    }

    /// Strongly connected components of the tail graph restricted to `states` (iterative).
    fn strongly_connected_components(&self, states: &[u32]) -> Vec<Vec<u32>> {
        const UNVISITED: u32 = u32::MAX;
        let count = states.len();
        let whole_graph = count == self.state_count();
        let local_index: HashMap<u32, usize> =
            if whole_graph { HashMap::new() } else { states.iter().enumerate().map(|(index, &state)| (state, index)).collect() };
        let index_of = |state: u32| if whole_graph { Some(state as usize) } else { local_index.get(&state).copied() };
        let (mut visit_order, mut lowest_reached, mut on_stack) = (vec![UNVISITED; count], vec![0u32; count], vec![false; count]);
        let (mut stack, mut components, mut next_visit) = (vec![], vec![], 0u32);
        let mut in_progress: Vec<(usize, usize)> = vec![]; // (state, how many of its steps were followed)
        for root in 0..count {
            if visit_order[root] != UNVISITED {
                continue;
            }
            visit_order[root] = next_visit;
            lowest_reached[root] = next_visit;
            next_visit += 1;
            stack.push(root);
            on_stack[root] = true;
            in_progress.push((root, 0));
            while let Some(&(current, followed)) = in_progress.last() {
                let first = self.first_step_of[states[current] as usize] as usize;
                let end = self.first_step_of[states[current] as usize + 1] as usize;
                if first + followed < end {
                    in_progress.last_mut().unwrap().1 += 1;
                    if let Some(target) = index_of(self.tail_steps[first + followed].1) {
                        if visit_order[target] == UNVISITED {
                            visit_order[target] = next_visit;
                            lowest_reached[target] = next_visit;
                            next_visit += 1;
                            stack.push(target);
                            on_stack[target] = true;
                            in_progress.push((target, 0));
                        } else if on_stack[target] {
                            lowest_reached[current] = lowest_reached[current].min(visit_order[target]);
                        }
                    }
                } else {
                    in_progress.pop();
                    if let Some(&(caller, _)) = in_progress.last() {
                        lowest_reached[caller] = lowest_reached[caller].min(lowest_reached[current]);
                    }
                    if lowest_reached[current] == visit_order[current] {
                        let mut component = vec![];
                        loop {
                            let member = stack.pop().unwrap();
                            on_stack[member] = false;
                            component.push(states[member]);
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
        let mut states_enabling: HashMap<u32, usize> = HashMap::new();
        let mut taken_inside: HashSet<u32> = HashSet::new();
        for &state in &component {
            let mut enabled_here = HashSet::new();
            for (target, class) in self.steps_out_of(state) {
                if class != NONE {
                    enabled_here.insert(class);
                    if inside.contains(&target) {
                        taken_inside.insert(class);
                    }
                }
            }
            for class in enabled_here {
                *states_enabling.entry(class).or_default() += 1;
            }
        }
        let is_strong = |class: u32| is_strongly_fair(&self.classes[class as usize]);
        // Weak fairness: enabled in every state here and never taken inside.
        let weak_rule_broken = states_enabling.iter().any(|(&class, &states)| {
            !is_strong(class) && states == component.len() && !taken_inside.contains(&class)
        });
        if weak_rule_broken {
            return None;
        }
        // Strong fairness: enabled somewhere here and never taken inside.
        if let Some(&class) = states_enabling.keys().find(|&&class| is_strong(class) && !taken_inside.contains(&class)) {
            let rest: Vec<u32> = component.into_iter().filter(|&state| !self.steps_out_of(state).any(|(_, other)| other == class)).collect();
            return self.strongly_connected_components(&rest).into_iter().find_map(|smaller| self.fair_run_inside(smaller));
        }
        let a_node_is_up = self.state_flags[component[0] as usize] & A_NODE_IS_UP != 0; // A-1: some node is up
        let goal_fails_somewhere = component.iter().any(|&state| self.state_flags[state as usize] & GOAL_HOLDS == 0);
        (a_node_is_up && goal_fails_somewhere).then_some(component)
    }

    /// Replays the steps from an initial state to this state.
    fn replay(&self, model: &CallsModel, number: u32) -> (Vec<Action>, KernelState) {
        let mut way_back = vec![];
        let mut current = number;
        loop {
            let (parent, action_index) = self.reached_from[current as usize];
            way_back.push((parent, action_index));
            if parent == NONE {
                break;
            }
            current = parent;
        }
        way_back.reverse();
        let mut state = self.initial_states[way_back[0].1 as usize].clone();
        let mut path = vec![];
        let mut actions = Vec::new();
        for &(_, action_index) in &way_back[1..] {
            model.actions(&state, &mut actions);
            let action = actions[action_index as usize];
            actions.clear();
            state = model.next_state(&state, action).expect("replay");
            path.push(action);
        }
        (path, state)
    }

    /// Checks <>[]goal under A-1, A-2 and A-3.
    pub fn find_violation(&self, model: &CallsModel) -> Option<FairViolation> {
        let all_states: Vec<u32> = (0..self.state_count() as u32).collect();
        let fair_set = self.strongly_connected_components(&all_states).into_iter().find_map(|component| self.fair_run_inside(component))?;
        let goal_fails_at = *fair_set.iter().find(|&&state| self.state_flags[state as usize] & GOAL_HOLDS == 0).unwrap();
        let (path, state) = self.replay(model, goal_fails_at);
        let inside: HashSet<u32> = fair_set.iter().copied().collect();
        let mut actions = Vec::new();
        model.actions(&state, &mut actions);
        let steps_that_stay = actions
            .into_iter()
            .filter(|action| {
                tail_step(model, &state, action) != TailStep::Fault
                    && model.next_state(&state, *action).is_some_and(|next| {
                        self.state_number_of_fingerprint.get(&fingerprint(&next)).is_some_and(|number| inside.contains(number))
                    })
            })
            .collect();
        Some(FairViolation { path, state_where_goal_fails: state, steps_that_stay, fair_set_size: fair_set.len() })
    }

    /// The number of states where the goal is false.
    pub fn states_where_goal_is_false(&self) -> usize {
        self.state_flags.iter().filter(|&&flags| flags & GOAL_HOLDS == 0).count()
    }
    /// W-L5: a state with a crash or a steal, a committed call and the goal is reached.
    pub fn goal_reached_after_a_fault(&self) -> bool {
        self.state_flags.iter().any(|&flags| flags & GOAL_AFTER_A_FAULT != 0)
    }
    /// W-L5b: a state with a call answered after a retry and the goal is reached.
    pub fn goal_reached_after_a_retry(&self) -> bool {
        self.state_flags.iter().any(|&flags| flags & GOAL_AFTER_A_RETRY != 0)
    }
}
