//! L-3 DueArmingFires under the fairness of protocol 5.3, which Stateright's `eventually` does
//! not support: the standard fair-cycle search over the model's explicit state graph, the same
//! search the other small models use, cut to this model's steps.
//!
//! A-1: from some point on no fault happens: no Crash, steal or failed delivery.
//! A-2, weak fairness: Acquire by some up node while the owner is lost (TAKEOVER = WhenOwnerLost;
//! under WhenNextNeeded nothing here asks for it, since this model has no retried request);
//! Recover, Recheck and StoreReceive; Load once the node's clock has reached its timer row;
//! Tick to its bound.
//! A-3, strong fairness: Deliver, which a busy holder enables and disables.
//!
//! `<>[] no arming is live` fails exactly when some reachable set of states, strongly connected
//! by tail steps, has a fair run that stays there forever and passes a state with a live arming.

use crate::model::*;
use stateright::Model;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Class {
    Acquire,
    Recover(Node),
    Recheck(Node),
    StoreReceive(Epoch, Spot),
    Load(Node),
    Tick,
    Deliver(Node, ArmingId),
}

fn strong(class: &Class) -> bool {
    matches!(class, Class::Deliver(..))
}

/// A step's place in a run's fault-free tail: None for a fault, Some(None) for a step no fairness
/// covers, and Some(Some(class)) for a step of that class.
fn tail(m: &TimersModel, s: &State, step: &Step) -> Option<Option<Class>> {
    Some(match *step {
        Step::Crash(_) | Step::DeliveryFails(_) => return None,
        Step::Acquire(_) if is_steal(s) => return None,
        Step::Acquire(_) => (!m.size.when_next_needed).then_some(Class::Acquire),
        Step::Recover(n) => Some(Class::Recover(n)),
        Step::Recheck(n) => Some(Class::Recheck(n)),
        Step::StoreReceive(e, p) => Some(Class::StoreReceive(e, p)),
        Step::Tick => Some(Class::Tick),
        Step::Load(n) => {
            let x = &s.nodes[n as usize];
            x.timer.is_some_and(|row| clock(s, x) >= row).then_some(Class::Load(n))
        }
        Step::Deliver(n, j) => Some(Class::Deliver(n, j)),
        Step::Request(..) | Step::GiveUp(..) | Step::Unload(_) => None,
    })
}

const GOAL: u8 = 1;
const WITNESS: u8 = 2;
const NO_CLASS: u32 = u32::MAX;
const NO_PARENT: u32 = u32::MAX;

pub struct Graph {
    starts: Vec<State>,
    parent: Vec<(u32, u32)>,
    first_step: Vec<u32>,
    steps: Vec<(u32, u32, u32)>,
    classes: Vec<Class>,
    flags: Vec<u8>,
    index: HashMap<u64, u32>,
    pub transitions: usize,
}

fn fingerprint(s: &State) -> u64 {
    let mut hasher = DefaultHasher::new();
    s.hash(&mut hasher);
    hasher.finish()
}

/// Explores every reachable state and records each one's tail steps. Err(n) past `limit` states.
pub fn build(m: &TimersModel, limit: usize) -> Result<Graph, usize> {
    let starts = m.init_states();
    let mut g = Graph { starts: starts.clone(), parent: vec![], first_step: vec![], steps: vec![], classes: vec![], flags: vec![], index: HashMap::new(), transitions: 0 };
    let mut class_id: HashMap<Class, u32> = HashMap::new();
    let mut stack = vec![];
    for (i, s) in starts.into_iter().enumerate() {
        g.index.insert(fingerprint(&s), g.parent.len() as u32);
        stack.push((g.parent.len() as u32, s));
        g.parent.push((NO_PARENT, i as u32));
    }
    let mut actions = vec![];
    while let Some((id, s)) = stack.pop() {
        m.actions(&s, &mut actions);
        for (at, step) in actions.drain(..).enumerate() {
            let Some(t) = m.next_state(&s, step) else { continue };
            g.transitions += 1;
            let key = fingerprint(&t);
            let to = match g.index.get(&key) {
                Some(&to) => to,
                None => {
                    let to = g.parent.len() as u32;
                    if to as usize >= limit {
                        return Err(to as usize);
                    }
                    g.index.insert(key, to);
                    g.parent.push((id, at as u32));
                    stack.push((to, t));
                    to
                }
            };
            if let Some(class) = tail(m, &s, &step) {
                let c = class.map_or(NO_CLASS, |c| {
                    let next = g.classes.len() as u32;
                    *class_id.entry(c).or_insert_with(|| {
                        g.classes.push(c);
                        next
                    })
                });
                g.steps.push((id, to, c));
            }
        }
        if g.flags.len() <= id as usize {
            g.flags.resize(id as usize + 1, 0);
        }
        let list = s.store.restore();
        let goal = fold(&list).is_empty();
        let faulted_and_fired = s.spent.crashes + s.spent.steals > 0 && list.iter().any(|r| matches!(r.action, Move::Fire { .. }));
        g.flags[id as usize] = (goal as u8 * GOAL) | ((goal && faulted_and_fired) as u8 * WITNESS);
    }
    g.flags.resize(g.parent.len(), 0);
    g.steps.sort_unstable_by_key(|step| step.0);
    let mut k = 0;
    for v in 0..g.parent.len() as u32 {
        g.first_step.push(k as u32);
        while k < g.steps.len() && g.steps[k].0 == v {
            k += 1;
        }
    }
    g.first_step.push(g.steps.len() as u32);
    Ok(g)
}

pub struct Violation {
    pub run: Vec<Step>,
    pub state: State,
    pub fair_set_size: usize,
}

impl Graph {
    pub fn len(&self) -> usize {
        self.parent.len()
    }

    pub fn reached_the_witness(&self) -> bool {
        self.flags.iter().any(|flag| flag & WITNESS != 0)
    }

    pub fn states_with_a_live_arming(&self) -> usize {
        self.flags.iter().filter(|flag| *flag & GOAL == 0).count()
    }

    fn out(&self, v: u32) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.steps[self.first_step[v as usize] as usize..self.first_step[v as usize + 1] as usize].iter().map(|step| (step.1, step.2))
    }

    /// Strongly connected components of the tail graph restricted to `set`, without recursion.
    fn components(&self, set: &[u32]) -> Vec<Vec<u32>> {
        let n = set.len();
        let local: HashMap<u32, usize> = set.iter().enumerate().map(|(i, &v)| (v, i)).collect();
        let (mut index, mut low, mut on_stack) = (vec![u32::MAX; n], vec![0u32; n], vec![false; n]);
        let (mut stack, mut found, mut next, mut call) = (vec![], vec![], 0u32, Vec::<(usize, usize)>::new());
        for root in 0..n {
            if index[root] != u32::MAX {
                continue;
            }
            index[root] = next;
            low[root] = next;
            next += 1;
            stack.push(root);
            on_stack[root] = true;
            call.push((root, 0));
            while let Some(&(v, edge)) = call.last() {
                let (from, to) = (self.first_step[set[v] as usize] as usize, self.first_step[set[v] as usize + 1] as usize);
                if from + edge < to {
                    call.last_mut().unwrap().1 += 1;
                    if let Some(&w) = local.get(&self.steps[from + edge].1) {
                        if index[w] == u32::MAX {
                            index[w] = next;
                            low[w] = next;
                            next += 1;
                            stack.push(w);
                            on_stack[w] = true;
                            call.push((w, 0));
                        } else if on_stack[w] {
                            low[v] = low[v].min(index[w]);
                        }
                    }
                } else {
                    call.pop();
                    if let Some(&(u, _)) = call.last() {
                        low[u] = low[u].min(low[v]);
                    }
                    if low[v] == index[v] {
                        let mut component = vec![];
                        loop {
                            let w = stack.pop().unwrap();
                            on_stack[w] = false;
                            component.push(set[w]);
                            if w == v {
                                break;
                            }
                        }
                        found.push(component);
                    }
                }
            }
        }
        found
    }

    /// A fair run that stays in `component` forever and passes a state with a live arming. A class
    /// that breaks the strong rule forces the run out of the states where it is enabled, so
    /// those are removed and the rest is searched again.
    fn fair(&self, component: Vec<u32>) -> Option<Vec<u32>> {
        let inside: HashSet<u32> = component.iter().copied().collect();
        let (mut enabled_in, mut taken): (HashMap<u32, usize>, HashSet<u32>) = (HashMap::new(), HashSet::new());
        for &v in &component {
            let mut here = HashSet::new();
            for (w, c) in self.out(v) {
                if c != NO_CLASS {
                    here.insert(c);
                    if inside.contains(&w) {
                        taken.insert(c);
                    }
                }
            }
            for c in here {
                *enabled_in.entry(c).or_default() += 1;
            }
        }
        let is_strong = |c: u32| strong(&self.classes[c as usize]);
        if enabled_in.iter().any(|(&c, &count)| !is_strong(c) && count == component.len() && !taken.contains(&c)) {
            return None; // weak fairness: enabled in every state here and never taken inside
        }
        if let Some(&c) = enabled_in.keys().find(|&&c| is_strong(c) && !taken.contains(&c)) {
            let rest: Vec<u32> = component.into_iter().filter(|&v| !self.out(v).any(|(_, k)| k == c)).collect();
            return self.components(&rest).into_iter().find_map(|part| self.fair(part));
        }
        component.iter().any(|&v| self.flags[v as usize] & GOAL == 0).then_some(component)
    }

    /// Checks `<>[] no arming is live` under A-1, A-2 and A-3.
    pub fn check(&self, m: &TimersModel) -> Option<Violation> {
        let all: Vec<u32> = (0..self.len() as u32).collect();
        let component = self.components(&all).into_iter().find_map(|c| self.fair(c))?;
        let bad = *component.iter().find(|&&v| self.flags[v as usize] & GOAL == 0).unwrap();
        let mut chain = vec![];
        let mut at = bad;
        loop {
            let (before, step) = self.parent[at as usize];
            chain.push((before, step));
            if before == NO_PARENT {
                break;
            }
            at = before;
        }
        chain.reverse();
        let mut state = self.starts[chain[0].1 as usize].clone();
        let (mut run, mut actions) = (vec![], vec![]);
        for &(_, position) in &chain[1..] {
            m.actions(&state, &mut actions);
            let step = actions[position as usize];
            actions.clear();
            state = m.next_state(&state, step).expect("replay");
            run.push(step);
        }
        Some(Violation { run, state, fair_set_size: component.len() })
    }
}
