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
//! is retried, since this slice has no Msg, ClaimReq or Check); Recover, Renew and
//! StoreReceive with the reply delivered; Sync of n while an append's fate is unknown or
//! its view is behind; the kernel steps of 4.6 that A-3 does not name (SendCall, Query,
//! QueryTimeout, LateAnswer); Perform with an answer, and AnswerStatus.
//! A-3: strong fairness on Request for a request its client keeps retrying (one with no
//! receipt yet), and on Begin, EndCall and GotStatus.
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
use stateright::Model;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Class {
    Acquire,
    Recover(Node),
    Renew(Node),
    Sync(Node),
    Recv(Msg),
    Send(Node, Q, u8),
    Query(Node, Q),
    Timeout(Node, Q),
    Late(Node, Q),
    Perform(Msg),
    Status(Msg),
    Req(Node, u8),
    Begin(Node, Q),
    End(Node, Q, u8),
    Got(Node, Q, Msg),
}

fn strong(c: &Class) -> bool { matches!(c, Class::Req(..) | Class::Begin(..) | Class::End(..) | Class::Got(..)) }

/// A request its client keeps retrying: one with no receipt yet.
pub fn retried(m: &Calls, s: &St, i: u8) -> bool {
    let k = m.reqs[i as usize].0;
    !s.receipts.iter().any(|a| a.0 == Key::C(k))
}

/// A step in a run's fault-free tail: None for a fault (not in the tail), Some(None)
/// for a step no fairness covers, Some(Some(c)) for class c.
pub fn tail(m: &Calls, s: &St, a: &Action) -> Option<Option<Class>> {
    use Action::*;
    Some(match *a {
        Crash(_) | Drop(_) | Lapse(_) | Fence | StoreReceive(_, false) => return None,
        Reload(_) => None,
        Acquire(_) if s.is_steal() => return None,
        Acquire(_) => match m.c.takeover {
            Takeover::WhenOwnerLost => Some(Class::Acquire),
            Takeover::WhenNextNeeded => (0..m.reqs.len() as u8).any(|i| retried(m, s, i)).then_some(Class::Acquire),
        },
        Recover(n, _) => Some(Class::Recover(n)),
        Renew(n) => Some(Class::Renew(n)),
        Sync(n) => {
            let x = &s.nodes[n as usize];
            (x.inflight.is_some() || (x.view as usize) < s.log.len()).then_some(Class::Sync(n))
        }
        StoreReceive(w, true) => Some(Class::Recv(w)),
        SendCall(n, q, j) => Some(Class::Send(n, q, j)),
        Query(n, q) => Some(Class::Query(n, q)),
        QueryTimeout(n, q) => Some(Class::Timeout(n, q)),
        LateAnswer(n, q, _) => Some(Class::Late(n, q)),
        Perform(w, Res::Answer) => Some(Class::Perform(w)),
        Perform(..) => None,
        AnswerStatus(w, _) => Some(Class::Status(w)),
        Request(n, i) => retried(m, s, i).then_some(Class::Req(n, i)),
        Begin(n, q) => Some(Class::Begin(n, q)),
        EndCall(n, q, j, _) => Some(Class::End(n, q, j)),
        GotStatus(n, q, w) => Some(Class::Got(n, q, w)),
    })
}

const GOAL: u8 = 1;
const WIT: u8 = 2;
const UP: u8 = 4;
const WIT2: u8 = 8;
const NONE: u32 = u32::MAX;

pub struct Graph {
    init: Vec<St>,
    parent: Vec<(u32, u32)>, // (parent id, index of the step in its actions()); (NONE, i) for init i
    start: Vec<u32>,             // tail steps of state i: steps[start[i] .. start[i + 1]]
    steps: Vec<(u32, u32, u32)>, // (from, to, class id or NONE), sorted by from
    classes: Vec<Class>,
    flags: Vec<u8>,
    index: HashMap<u64, u32>,
    pub transitions: usize,
}

fn fp(s: &St) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

fn flags(m: &Calls, s: &St, goal: fn(&Calls, &St) -> bool) -> u8 {
    let g = goal(m, s);
    let faulted = s.crashes + s.steals > 0 && s.log.iter().any(|r| matches!(r.op, Op::Call(..)));
    let retried = crate::props::answered_after_retry(m, s);
    (g as u8 * GOAL) | ((g && faulted) as u8 * WIT) | ((g && retried) as u8 * WIT2) | UP
}

/// Explores every reachable state depth first and records each one's tail steps.
/// Err(n) when the graph passes `limit` states.
pub fn build(m: &Calls, goal: fn(&Calls, &St) -> bool, limit: usize) -> Result<Graph, usize> {
    let init = m.init_states();
    let mut g = Graph {
        init: init.clone(),
        parent: vec![],
        start: vec![],
        steps: vec![],
        classes: vec![],
        flags: vec![],
        index: HashMap::new(),
        transitions: 0,
    };
    let mut class_id: HashMap<Class, u32> = HashMap::new();
    let mut stack = vec![];
    for (i, s) in init.into_iter().enumerate() {
        if g.index.insert(fp(&s), g.parent.len() as u32).is_none() {
            stack.push((g.parent.len() as u32, s));
            g.parent.push((NONE, i as u32));
        }
    }
    let mut acts = Vec::new();
    while let Some((id, s)) = stack.pop() {
        m.actions(&s, &mut acts);
        for (ai, a) in acts.drain(..).enumerate() {
            let Some(t) = m.next_state(&s, a) else { continue };
            g.transitions += 1;
            let k = fp(&t);
            let class = tail(m, &s, &a);
            let to = match g.index.get(&k) {
                Some(&to) => to,
                None => {
                    let to = g.parent.len() as u32;
                    if to as usize >= limit {
                        return Err(to as usize);
                    }
                    g.index.insert(k, to);
                    g.parent.push((id, ai as u32));
                    stack.push((to, t));
                    to
                }
            };
            if let Some(class) = class {
                let c = class.map_or(NONE, |c| {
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
        g.flags[id as usize] = flags(m, &s, goal);
    }
    g.flags.resize(g.parent.len(), 0);
    g.steps.sort_unstable_by_key(|e| e.0);
    let mut k = 0;
    for v in 0..g.parent.len() as u32 {
        g.start.push(k as u32);
        while k < g.steps.len() && g.steps[k].0 == v {
            k += 1;
        }
    }
    g.start.push(g.steps.len() as u32);
    Ok(g)
}

pub struct Violation {
    pub path: Vec<Action>,       // from an initial state to a state where the goal fails
    pub bad: St,                 // that state
    pub loop_steps: Vec<Action>, // its tail steps that stay in the fair set (none: it stutters)
    pub size: usize,             // states in the fair set
}

impl Graph {
    pub fn len(&self) -> usize { self.parent.len() }

    fn out(&self, v: u32) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.steps[self.start[v as usize] as usize..self.start[v as usize + 1] as usize].iter().map(|e| (e.1, e.2))
    }

    /// Strongly connected components of the tail graph restricted to `set` (iterative).
    fn sccs(&self, set: &[u32]) -> Vec<Vec<u32>> {
        let n = set.len();
        let whole = n == self.len();
        let local: HashMap<u32, usize> =
            if whole { HashMap::new() } else { set.iter().enumerate().map(|(i, &v)| (v, i)).collect() };
        let at = |v: u32| if whole { Some(v as usize) } else { local.get(&v).copied() };
        let (mut index, mut low, mut on) = (vec![u32::MAX; n], vec![0u32; n], vec![false; n]);
        let (mut stack, mut out, mut next) = (vec![], vec![], 0u32);
        let mut call: Vec<(usize, usize)> = vec![];
        for root in 0..n {
            if index[root] != u32::MAX {
                continue;
            }
            index[root] = next;
            low[root] = next;
            next += 1;
            stack.push(root);
            on[root] = true;
            call.push((root, 0));
            while let Some(&(v, ei)) = call.last() {
                let (lo, hi) = (self.start[set[v] as usize] as usize, self.start[set[v] as usize + 1] as usize);
                if lo + ei < hi {
                    call.last_mut().unwrap().1 += 1;
                    if let Some(w) = at(self.steps[lo + ei].1) {
                        if index[w] == u32::MAX {
                            index[w] = next;
                            low[w] = next;
                            next += 1;
                            stack.push(w);
                            on[w] = true;
                            call.push((w, 0));
                        } else if on[w] {
                            low[v] = low[v].min(index[w]);
                        }
                    }
                } else {
                    call.pop();
                    if let Some(&(u, _)) = call.last() {
                        low[u] = low[u].min(low[v]);
                    }
                    if low[v] == index[v] {
                        let mut comp = vec![];
                        loop {
                            let w = stack.pop().unwrap();
                            on[w] = false;
                            comp.push(set[w]);
                            if w == v {
                                break;
                            }
                        }
                        out.push(comp);
                    }
                }
            }
        }
        out
    }

    /// A fair run that stays in `comp` forever and passes a state where the goal fails.
    fn fair(&self, comp: Vec<u32>) -> Option<Vec<u32>> {
        let inside: HashSet<u32> = comp.iter().copied().collect();
        let mut enabled_at: HashMap<u32, usize> = HashMap::new();
        let mut taken: HashSet<u32> = HashSet::new();
        for &v in &comp {
            let mut here = HashSet::new();
            for (w, c) in self.out(v) {
                if c != NONE {
                    here.insert(c);
                    if inside.contains(&w) {
                        taken.insert(c);
                    }
                }
            }
            for c in here {
                *enabled_at.entry(c).or_default() += 1;
            }
        }
        let is_strong = |c: u32| strong(&self.classes[c as usize]);
        // Weak fairness: enabled in every state here and never taken inside.
        if enabled_at.iter().any(|(&c, &k)| !is_strong(c) && k == comp.len() && !taken.contains(&c)) {
            return None;
        }
        // Strong fairness: enabled somewhere here and never taken inside.
        if let Some(&c) = enabled_at.keys().find(|&&c| is_strong(c) && !taken.contains(&c)) {
            let rest: Vec<u32> = comp.into_iter().filter(|&v| !self.out(v).any(|(_, k)| k == c)).collect();
            return self.sccs(&rest).into_iter().find_map(|sub| self.fair(sub));
        }
        let up = self.flags[comp[0] as usize] & UP != 0; // A-1: some node is up
        (up && comp.iter().any(|&v| self.flags[v as usize] & GOAL == 0)).then_some(comp)
    }

    /// Replays the steps from an initial state to v.
    fn replay(&self, m: &Calls, v: u32) -> (Vec<Action>, St) {
        let mut ids = vec![];
        let mut u = v;
        loop {
            let (p, ai) = self.parent[u as usize];
            ids.push((p, ai));
            if p == NONE {
                break;
            }
            u = p;
        }
        ids.reverse();
        let mut s = self.init[ids[0].1 as usize].clone();
        let mut path = vec![];
        let mut acts = Vec::new();
        for &(_, ai) in &ids[1..] {
            m.actions(&s, &mut acts);
            let a = acts[ai as usize];
            acts.clear();
            s = m.next_state(&s, a).expect("replay");
            path.push(a);
        }
        (path, s)
    }

    /// Checks <>[]goal under A-1, A-2 and A-3.
    pub fn check(&self, m: &Calls) -> Option<Violation> {
        let all: Vec<u32> = (0..self.len() as u32).collect();
        let comp = self.sccs(&all).into_iter().find_map(|c| self.fair(c))?;
        let bad = *comp.iter().find(|&&v| self.flags[v as usize] & GOAL == 0).unwrap();
        let (path, s) = self.replay(m, bad);
        let inside: HashSet<u32> = comp.iter().copied().collect();
        let mut acts = Vec::new();
        m.actions(&s, &mut acts);
        let loop_steps = acts
            .into_iter()
            .filter(|a| {
                tail(m, &s, a).is_some()
                    && m.next_state(&s, *a).is_some_and(|t| self.index.get(&fp(&t)).is_some_and(|w| inside.contains(w)))
            })
            .collect();
        Some(Violation { path, bad: s, loop_steps, size: comp.len() })
    }

    /// The number of states where the goal is false.
    pub fn open(&self) -> usize { self.flags.iter().filter(|&&f| f & GOAL == 0).count() }
    /// W-L5: a state with a crash or a steal, a committed call and the goal is reached.
    pub fn witnessed(&self) -> bool { self.flags.iter().any(|&f| f & WIT != 0) }
    /// W-L5b: a state with a call answered after a retry and the goal is reached.
    pub fn witnessed_retry(&self) -> bool { self.flags.iter().any(|&f| f & WIT2 != 0) }
}
