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
//! or the view is behind the store; and the kernel steps of 4.3 and 4.4 not in A-3 (ClaimResend,
//! AskCheck).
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

use crate::model::*;
use crate::props::{faults, needed, LIVE};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Class {
    Acquire(Actor),
    AcquireAll,
    Recover(Node, Actor),
    Renew(Node),
    Recv(W),
    Sync(Node, Actor),
    Tick,
    ClaimResend(Node, Actor),
    AskCheck(Node, Slot),
    Request(Node, u8),
    GrantClaim(Node, W),
    GotClaim(Node, W),
    AnswerCheck(Node, W),
    SettleClaim(Node, Slot, W),
    Deliver(Node, Actor),
    Receive(Node, W),
    ReceiveReply(Node, W),
}
impl Class {
    fn strong(&self) -> bool {
        use Class::*;
        matches!(self, Request(..) | GrantClaim(..) | GotClaim(..) | AnswerCheck(..) | SettleClaim(..) | Deliver(..) | Receive(..) | ReceiveReply(..))
    }
}

/// A step in a run's fault-free tail: None for a fault (not in the tail), Some(None) for a step
/// no fairness covers, Some(Some(c)) for class c.
pub fn tail(m: &CM, s: &St, a: &Action) -> Option<Option<Class>> {
    use Action::*;
    let need = |x: Actor| m.c.takeover == Takeover::WhenOwnerLost || needed(m, s, x);
    Some(match *a {
        Crash(_) | Restart(..) | Drop(_) | StoreReceive(_, false) | Lapse(_) | Adopt(..) | Skew(..) => return None,
        Acquire(_, x) if m.is_steal(s, x) => return None,
        AcquireAll(_) if m.c.actors.iter().any(|&x| m.is_steal(s, x)) => return None,
        Acquire(_, x) => need(x).then_some(Class::Acquire(x)),
        AcquireAll(_) => m.c.actors.iter().any(|&x| need(x)).then_some(Class::AcquireAll),
        Recover(n, x, _) => Some(Class::Recover(n, x)),
        Renew(n) => Some(Class::Renew(n)),
        StoreReceive(w, true) => Some(Class::Recv(w)),
        Sync(n, x) => {
            let y = m.na(s, n, x);
            (y.inflight.is_some() || (y.len as usize) < s.st[x.i()].log.len()).then_some(Class::Sync(n, x))
        }
        Tick => Some(Class::Tick),
        Reload(..) | Retry(_) => None,
        ClaimResend(n, x) => Some(Class::ClaimResend(n, x)),
        AskCheck(n, sl) => Some(Class::AskCheck(n, sl)),
        Request(n, i) => Some(Class::Request(n, i)),
        GrantClaim(n, w) => Some(Class::GrantClaim(n, w)),
        GotClaim(n, w) => Some(Class::GotClaim(n, w)),
        AnswerCheck(n, w) => Some(Class::AnswerCheck(n, w)),
        SettleClaim(n, sl, w) => Some(Class::SettleClaim(n, sl, w)),
        Deliver(n, x) => Some(Class::Deliver(n, x)),
        Receive(n, w) => Some(Class::Receive(n, w)),
        ReceiveReply(n, w) => Some(Class::ReceiveReply(n, w)),
    })
}

const UP: u32 = 1 << 31;
const NONE: u32 = u32::MAX;

pub struct Graph {
    init: Vec<St>,
    parent: Vec<(u32, u32)>,
    start: Vec<u32>,
    steps: Vec<(u32, u32, u32)>,
    classes: Vec<Class>,
    flags: Vec<u32>, // bit g: LIVE[g]'s goal holds; bit 8 + g: its witness; UP: some node is up
    index: HashMap<u64, u32>,
    pub transitions: usize,
    pub complete: bool, // false: the time limit stopped the build, so no result is given
}

fn fp(s: &St) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

fn flags(m: &CM, s: &St) -> u32 {
    let mut f = 0;
    for (g, l) in LIVE.iter().enumerate() {
        if (l.goal)(m, s) {
            f |= 1 << g;
            if faults(s) && (l.ending)(m, s) { f |= 1 << (8 + g) }
        }
    }
    if s.nodes.iter().any(|x| x.up) { f |= UP }
    f
}

pub fn build(m: &CM, deadline: std::time::Instant) -> Graph {
    let init = m.init();
    let mut g = Graph { init: init.clone(), parent: vec![], start: vec![], steps: vec![], classes: vec![], flags: vec![], index: HashMap::new(), transitions: 0, complete: true };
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
        if id % 65536 == 0 && std::time::Instant::now() > deadline { g.complete = false; break }
        m.actions(&s, &mut acts);
        for (ai, a) in acts.drain(..).enumerate() {
            let Some(t) = m.next(&s, a) else { continue };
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
                    if to % 2_000_000 == 0 { eprintln!("  .. {to} states") }
                    to
                }
            };
            if let Some(class) = class {
                let c = class.map_or(NONE, |c| {
                    let next = g.classes.len() as u32;
                    *class_id.entry(c).or_insert_with(|| { g.classes.push(c); next })
                });
                g.steps.push((id, to, c));
            }
        }
        if g.flags.len() <= id as usize { g.flags.resize(id as usize + 1, 0) }
        g.flags[id as usize] = flags(m, &s);
    }
    g.flags.resize(g.parent.len(), 0);
    g.steps.sort_unstable_by_key(|e| e.0);
    let mut k = 0;
    for v in 0..g.parent.len() as u32 {
        g.start.push(k as u32);
        while k < g.steps.len() && g.steps[k].0 == v { k += 1 }
    }
    g.start.push(g.steps.len() as u32);
    g
}

pub struct Violation {
    pub init: St,
    pub path: Vec<Action>,
    pub loop_steps: Vec<Action>,
    pub size: usize,
}

impl Graph {
    pub fn len(&self) -> usize { self.parent.len() }
    fn out(&self, v: u32) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.steps[self.start[v as usize] as usize..self.start[v as usize + 1] as usize].iter().map(|e| (e.1, e.2))
    }
    fn strong(&self, c: u32) -> bool { self.classes[c as usize].strong() }

    fn sccs(&self, set: &[u32]) -> Vec<Vec<u32>> {
        let n = set.len();
        let whole = n == self.len();
        let local: HashMap<u32, usize> = if whole { HashMap::new() } else { set.iter().enumerate().map(|(i, &v)| (v, i)).collect() };
        let at = |v: u32| if whole { Some(v as usize) } else { local.get(&v).copied() };
        let (mut index, mut low, mut on) = (vec![u32::MAX; n], vec![0u32; n], vec![false; n]);
        let (mut stack, mut out, mut next) = (vec![], vec![], 0u32);
        let mut call: Vec<(usize, usize)> = vec![];
        for root in 0..n {
            if index[root] != u32::MAX { continue }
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
                    if let Some(&(u, _)) = call.last() { low[u] = low[u].min(low[v]) }
                    if low[v] == index[v] {
                        let mut comp = vec![];
                        loop {
                            let w = stack.pop().unwrap();
                            on[w] = false;
                            comp.push(set[w]);
                            if w == v { break }
                        }
                        out.push(comp);
                    }
                }
            }
        }
        out
    }

    fn fair(&self, comp: Vec<u32>, g: usize) -> Option<Vec<u32>> {
        let a3 = LIVE[g].strong;
        let counts = |c: u32| c != NONE && (a3 || !self.strong(c));
        let inside: HashSet<u32> = comp.iter().copied().collect();
        let mut enabled_at: HashMap<u32, usize> = HashMap::new();
        let mut taken: HashSet<u32> = HashSet::new();
        for &v in &comp {
            let mut here = HashSet::new();
            for (w, c) in self.out(v) {
                if counts(c) {
                    here.insert(c);
                    if inside.contains(&w) { taken.insert(c); }
                }
            }
            for c in here { *enabled_at.entry(c).or_default() += 1 }
        }
        if enabled_at.iter().any(|(&c, &k)| !self.strong(c) && k == comp.len() && !taken.contains(&c)) { return None }
        if let Some(&c) = enabled_at.keys().find(|&&c| self.strong(c) && !taken.contains(&c)) {
            let rest: Vec<u32> = comp.into_iter().filter(|&v| !self.out(v).any(|(_, k)| k == c)).collect();
            return self.sccs(&rest).into_iter().find_map(|sub| self.fair(sub, g));
        }
        let up = self.flags[comp[0] as usize] & UP != 0;
        (up && comp.iter().any(|&v| self.flags[v as usize] & (1 << g) == 0)).then_some(comp)
    }

    fn replay(&self, m: &CM, v: u32) -> (St, Vec<Action>, St) {
        let mut ids = vec![];
        let mut u = v;
        loop {
            let (p, ai) = self.parent[u as usize];
            ids.push((p, ai));
            if p == NONE { break }
            u = p;
        }
        ids.reverse();
        let mut s = self.init[ids[0].1 as usize].clone();
        let s0 = s.clone();
        let mut path = vec![];
        let mut acts = Vec::new();
        for &(_, ai) in &ids[1..] {
            m.actions(&s, &mut acts);
            let a = acts[ai as usize];
            acts.clear();
            s = m.next(&s, a).expect("replay");
            path.push(a);
        }
        (s0, path, s)
    }

    pub fn check(&self, m: &CM, g: usize) -> Option<Violation> {
        let all: Vec<u32> = (0..self.len() as u32).collect();
        let comp = self.sccs(&all).into_iter().find_map(|c| self.fair(c, g))?;
        let bad = *comp.iter().find(|&&v| self.flags[v as usize] & (1 << g) == 0).unwrap();
        let (init, path, s) = self.replay(m, bad);
        let inside: HashSet<u32> = comp.iter().copied().collect();
        let mut acts = Vec::new();
        m.actions(&s, &mut acts);
        let loop_steps = acts.into_iter()
            .filter(|a| tail(m, &s, a).is_some() && m.next(&s, *a).is_some_and(|t| self.index.get(&fp(&t)).is_some_and(|w| inside.contains(w))))
            .collect();
        Some(Violation { init, path, loop_steps, size: comp.len() })
    }
    pub fn witnessed(&self, g: usize) -> bool { self.flags.iter().any(|&f| f & (1 << (8 + g)) != 0) }
    pub fn open(&self, g: usize) -> usize { self.flags.iter().filter(|&&f| f & (1 << g) == 0).count() }
}
