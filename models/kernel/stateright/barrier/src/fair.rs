//! L-7 under fairness, which Stateright does not support: its `eventually` has no fairness and
//! ignores runs that loop. This is the fair-cycle search of the one-log trial (fair.rs there),
//! over this model's explicit state graph.
//!
//! A-1: after some point no fault happens: the tail of a run has no Crash, Restart, Drop, Skew,
//! lost reply or steal, and some node is up.
//! A-2: weak fairness on Acquire of an actor by some up node while its owner is down, a Follower
//! or none (TAKEOVER = WhenOwnerLost; under WhenNextNeeded it is fair only while a request, a
//! message, a claim request or a check for the actor waits, none of which this model has),
//! AcquireAll, Recover, Flush, Adopt, Ack, Renew, StoreRenew with the reply delivered,
//! BarrierScan, LapseScan, Barrier, ReadAnswer, StoreReceive with the reply delivered, Sync of
//! (n, a) while an append's fate is unknown or its view is behind, Poll, and Tick.
//! L-7 assumes no A-3: client steps (Move, Refuse, Change, ReadDecide) are unfair.
//!
//! <>[]goal fails exactly when some reachable set of states, strongly connected by tail steps,
//! has a fair run that stays in it forever and passes a state where the goal is false. A run that
//! loops through all of it is fair when every weakly fair class is disabled somewhere in it or
//! taken inside it. A single state with no step inside is a run that stutters there forever.

use crate::model::*;
use crate::props::l7_goal;
use stateright::Model;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Class {
    Acquire(usize),
    AcquireAll,
    Recover(usize, usize),
    Flush(usize),
    Adopt(usize),
    Ack(usize),
    Renew(usize),
    StoreRenew(Msg),
    Recv(Msg),
    Sync(usize, usize),
    Scan(usize, u8, usize),
    Lapse(usize, u8, usize),
    Barrier(usize, u8),
    ReadAnswer(usize, (u8, u8)),
    Poll(usize),
    Tick,
}

/// A step in a run's fault-free tail: None for a fault (not in the tail), Some(None) for a step
/// no fairness covers, Some(Some(c)) for weakly fair class c.
fn tail(m: &BarrierModel, s: &St, a: &Action) -> Option<Option<Class>> {
    use Action::*;
    let lost_owner = m.c.takeover == Takeover::WhenOwnerLost;
    Some(match *a {
        Crash(_) | Restart(..) | Drop(_) | Skew(..) | StoreReceive(_, false) | StoreRenew(_, false) => return None,
        Acquire(_, b) => {
            if s.store[b].owner.is_some_and(|o| m.active(s, o as usize, b)) {
                return None; // a steal
            }
            lost_owner.then_some(Class::Acquire(b))
        }
        AcquireAll(_) => {
            if (0..m.c.actors).any(|b| s.store[b].owner.is_some_and(|o| m.active(s, o as usize, b))) {
                return None;
            }
            lost_owner.then_some(Class::AcquireAll)
        }
        Move(..) | Refuse(..) | Change(..) | ReadDecide(_) => None,
        Recover(n, b, _) => Some(Class::Recover(n, b)),
        Flush(n, _) => Some(Class::Flush(n)),
        Load(..) => None,
        StoreReceive(x, true) => Some(Class::Recv(x)),
        Sync(n, b) => {
            let y = s.nodes[n].acts[b];
            (y.inflight.is_some() || m.view(s, n, b).len() < m.hist(s, b).len()).then_some(Class::Sync(n, b))
        }
        Adopt(n, _) => Some(Class::Adopt(n)),
        Ack(n) => Some(Class::Ack(n)),
        BarrierScan(n, v, b) => Some(Class::Scan(n, v, b)),
        LapseScan(n, v, k) => Some(Class::Lapse(n, v, k)),
        Barrier(n, v) => Some(Class::Barrier(n, v)),
        ReadAnswer(n, r) => Some(Class::ReadAnswer(n, r)),
        Renew(n) => Some(Class::Renew(n)),
        StoreRenew(x, true) => Some(Class::StoreRenew(x)),
        Poll(n) => Some(Class::Poll(n)),
        Tick => Some(Class::Tick),
    })
}

const GOAL: u8 = 1;
const UP: u8 = 2;
const WIT: u8 = 4; // L-7's witness: a crash or a steal happened, and a change is answered
const NONE: u32 = u32::MAX;

pub struct Graph {
    init: Vec<St>,
    parent: Vec<(u32, u32)>,
    start: Vec<u32>,
    steps: Vec<(u32, u32, u32)>,
    flags: Vec<u8>,
    index: HashMap<u64, u32>,
    pub transitions: usize,
}

fn fp(s: &St) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

fn flags(m: &BarrierModel, s: &St) -> u8 {
    let goal = l7_goal(m, s);
    let mut f = if goal { GOAL } else { 0 };
    if s.nodes.iter().any(|x| x.up) {
        f |= UP;
    }
    if goal && s.answered != 0 && s.crashes + s.steals >= 1 {
        f |= WIT;
    }
    f
}

/// Explores every reachable state depth first and records each one's tail steps.
pub fn build(m: &BarrierModel) -> Graph {
    let init = m.init_states();
    let mut g =
        Graph { init: init.clone(), parent: vec![], start: vec![], steps: vec![], flags: vec![], index: HashMap::new(), transitions: 0 };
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
                    g.index.insert(k, to);
                    g.parent.push((id, ai as u32));
                    stack.push((to, t));
                    if to % 2_000_000 == 0 {
                        eprintln!("  .. {to} states");
                    }
                    to
                }
            };
            if let Some(class) = class {
                let next = class_id.len() as u32;
                let c = class.map_or(NONE, |c| *class_id.entry(c).or_insert(next));
                g.steps.push((id, to, c));
            }
        }
        if g.flags.len() <= id as usize {
            g.flags.resize(id as usize + 1, 0);
        }
        g.flags[id as usize] = flags(m, &s);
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
    g
}

pub struct Violation {
    pub path: Vec<Action>,
    pub bad: St,
    pub loop_steps: Vec<Action>,
    pub size: usize,
}

impl Graph {
    pub fn len(&self) -> usize {
        self.parent.len()
    }
    pub fn witness(&self) -> bool {
        self.flags.iter().any(|&f| f & WIT != 0)
    }
    pub fn open(&self) -> usize {
        self.flags.iter().filter(|&&f| f & GOAL == 0).count()
    }

    fn out(&self, v: u32) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.steps[self.start[v as usize] as usize..self.start[v as usize + 1] as usize].iter().map(|e| (e.1, e.2))
    }

    /// Strongly connected components of the tail graph (one iterative depth-first pass with low links).
    fn sccs(&self) -> Vec<Vec<u32>> {
        let n = self.len();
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
                let (lo, hi) = (self.start[v] as usize, self.start[v + 1] as usize);
                if lo + ei < hi {
                    call.last_mut().unwrap().1 += 1;
                    let w = self.steps[lo + ei].1 as usize;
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
                            comp.push(w as u32);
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
    fn fair(&self, comp: &[u32]) -> bool {
        let inside: HashSet<u32> = comp.iter().copied().collect();
        let mut enabled_at: HashMap<u32, usize> = HashMap::new();
        let mut taken: HashSet<u32> = HashSet::new();
        for &v in comp {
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
        // Weak fairness: a class enabled in every state here and never taken inside forbids it.
        if enabled_at.iter().any(|(c, &k)| k == comp.len() && !taken.contains(c)) {
            return false;
        }
        let up = self.flags[comp[0] as usize] & UP != 0; // A-1: some node is up
        up && comp.iter().any(|&v| self.flags[v as usize] & GOAL == 0)
    }

    fn replay(&self, m: &BarrierModel, v: u32) -> (Vec<Action>, St) {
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

    /// Checks <>[]L-7 under A-1 and A-2.
    pub fn check(&self, m: &BarrierModel) -> Option<Violation> {
        let comp = self.sccs().into_iter().find(|c| self.fair(c))?;
        let bad = *comp.iter().find(|&&v| self.flags[v as usize] & GOAL == 0).unwrap();
        let (path, s) = self.replay(m, bad);
        let inside: HashSet<u32> = comp.iter().copied().collect();
        let mut acts = Vec::new();
        m.actions(&s, &mut acts);
        let loop_steps = acts
            .into_iter()
            .filter(|a| {
                tail(m, &s, a).is_some() && m.next_state(&s, *a).is_some_and(|t| self.index.get(&fp(&t)).is_some_and(|w| inside.contains(w)))
            })
            .collect();
        Some(Violation { path, bad: s, loop_steps, size: comp.len() })
    }
}
