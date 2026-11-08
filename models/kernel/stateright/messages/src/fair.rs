//! L-4 under fairness, which Stateright does not support: its `eventually` has no
//! fairness and ignores runs that loop. This is the standard fair-cycle search over the
//! same model's explicit state graph, carried over from the one-log trial's fair.rs.
//!
//! A-1 (5.3): the tail of a run has no Crash, Restart, Drop, lost reply, Skew, DeployOther
//! or steal, and some node is up. A-2: weak fairness on Acquire of an actor (while its
//! owner is down, a Follower or none; under TAKEOVER = WhenNextNeeded only while a Msg to
//! it is in the wire), AcquireAll likewise, Recover, Adopt, Poll, StoreReceive with the
//! reply delivered (the late commit of a requested Change included), Sync (while its
//! append's fate is unknown or its view is behind) and Tick. A-3: strong fairness on Deliver, Receive, ReceiveReply, EndUnknown and StartFire.
//!
//! <>[]goal fails exactly when some reachable set of states C, strongly connected by tail
//! steps, has a fair run that stays in C forever and passes a state where the goal is
//! false. A run looping through all of C is fair when every weakly fair class is disabled
//! somewhere in C or taken inside C, and every strongly fair class is enabled nowhere in C
//! or taken inside C. A strong class that breaks the rule forces the run out of the states
//! where it is enabled, so those are removed and the rest searched again. A single state
//! with no step inside is a run that stutters there forever, judged by the same rules.

use crate::model::*;
use crate::props;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Class {
    Acquire(Actor),
    AcquireAll,
    Recover(Node, Actor),
    Sync(Node, Actor),
    Store(W),
    Adopt(Node),
    Poll(Node),
    Change,
    Tick,
    Deliver(Node, u8),
    Receive(Node, Msg),
    Reply(Node, Msg, Res),
    EndUnknown(Node, u8),
    Fire(Node, u8),
}

impl Class {
    fn strong(self) -> bool {
        matches!(self, Class::Deliver(..) | Class::Receive(..) | Class::Reply(..) | Class::EndUnknown(..) | Class::Fire(..))
    }
}

/// A step of a run's fault-free tail: None for a fault (not in the tail), Some(None) for
/// a step no fairness covers, Some(Some(c)) for class c.
pub fn tail(m: &MM, s: &St, a: &Action) -> Option<Option<Class>> {
    use Action::*;
    let wanted = |x: Actor| {
        m.c.ch.takeover.v2() || s.wire.iter().any(|w| matches!(w, W::Msg(y) if m.c.to(y.id) == x))
    };
    Some(match *a {
        Crash(_) | Restart(..) | Drop(_) | Store(_, false) | Skew(..) | DeployOther => return None,
        Acquire(_, x) if m.is_steal(s, x) => return None,
        AcquireAll(_) if m.actors.iter().any(|&x| m.is_steal(s, x)) => return None,
        Acquire(_, x) => wanted(x).then_some(Class::Acquire(x)),
        AcquireAll(_) => m.actors.iter().any(|&x| wanted(x)).then_some(Class::AcquireAll),
        Recover(n, x, _) => Some(Class::Recover(n, x)),
        Sync(n, x) => {
            let y = s.act(n, x);
            (y.inflight.is_some() || (y.len as usize) < s.log(x).len()).then_some(Class::Sync(n, x))
        }
        Store(w, true) => Some(Class::Store(w)),
        Adopt(n) => Some(Class::Adopt(n)),
        Poll(n) => Some(Class::Poll(n)),
        Tick => Some(Class::Tick),
        Deliver(n, id) => Some(Class::Deliver(n, id)),
        Receive(n, _, x) => Some(Class::Receive(n, x)),
        ReceiveReply(n, x, r) => Some(Class::Reply(n, x, r)),
        EndUnknown(n, id) => Some(Class::EndUnknown(n, id)),
        StartFire(n, j) => Some(Class::Fire(n, j)),
        Change if s.creq => Some(Class::Change),
        Request(..) | ChangeReq | Change | Reload(..) | Snapshot(..) | Compact(_) => None,
    })
}

const GOAL: u8 = 1;
const UP: u8 = 2;
const WIT: u8 = 4;
const TERM: u8 = 8;
const NONE: u32 = u32::MAX;

pub struct Graph {
    init: Vec<St>,
    parent: Vec<(u32, u32)>,     // (parent id, index of the step in actions()); (NONE, i) for init i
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

fn flags(m: &MM, s: &St) -> u8 {
    let mut f = 0;
    if props::l4_goal(m, s) {
        f |= GOAL;
    }
    if s.nodes.iter().any(|x| x.up) {
        f |= UP;
    }
    if m.is_terminal(s) {
        f |= TERM;
        if props::l4_wit(m, s) {
            f |= WIT;
        }
    }
    f
}

/// Explores every reachable state depth first and records each one's tail steps.
pub fn build(m: &MM) -> Graph {
    let init = m.init();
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

    pub fn witnessed(&self) -> bool {
        self.flags.iter().any(|&f| f & WIT != 0)
    }

    fn out(&self, v: u32) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.steps[self.start[v as usize] as usize..self.start[v as usize + 1] as usize].iter().map(|e| (e.1, e.2))
    }

    fn strong(&self, c: u32) -> bool {
        self.classes[c as usize].strong()
    }

    /// Strongly connected components of the tail graph restricted to `set`.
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
        if enabled_at.iter().any(|(&c, &k)| !self.strong(c) && k == comp.len() && !taken.contains(&c)) {
            return None; // a weakly fair class enabled throughout and never taken
        }
        if let Some(&c) = enabled_at.keys().find(|&&c| self.strong(c) && !taken.contains(&c)) {
            let rest: Vec<u32> = comp.into_iter().filter(|&v| !self.out(v).any(|(_, k)| k == c)).collect();
            return self.sccs(&rest).into_iter().find_map(|sub| self.fair(sub));
        }
        let up = self.flags[comp[0] as usize] & UP != 0; // A-1: some node is up
        (up && comp.iter().any(|&v| self.flags[v as usize] & GOAL == 0)).then_some(comp)
    }

    fn replay(&self, m: &MM, v: u32) -> (Vec<Action>, St) {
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

    /// Checks <>[]goal (L-4) under A-1, A-2 and A-3.
    pub fn check(&self, m: &MM) -> Option<Violation> {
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

    pub fn open(&self) -> usize {
        self.flags.iter().filter(|&&f| f & GOAL == 0).count()
    }
}
