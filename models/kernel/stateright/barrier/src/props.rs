//! The properties of protocol section 5 that the barrier's steps can break, each with its
//! witness from section 6 (or an added one, marked so), and the quiescence form of L-7.
//! Properties read the state and the ghost state only, and every ghost is computed from state,
//! never by a guard's function, so a plant on a guard's line cannot also change a ghost.
//! Witnesses may ask whether a step's guard holds.

use crate::model::*;
use stateright::Property;

pub type F = fn(&BarrierModel, &St) -> bool;

/// A property, its witness, whether it assumes every clock within SKEW (section 6), and the
/// configurations it applies to.
pub struct PropDef { pub id: &'static str, pub f: F, pub witness: &'static str, pub clocks: bool, pub applies: fn(&Cfg) -> bool }
pub struct WitDef { pub id: &'static str, pub text: &'static str, pub f: F, pub applies: fn(&Cfg) -> bool }

fn v2_barrier(c: &Cfg) -> bool { c.cte == ChangeTakesEffect::BarrierBeforeAnswer }
fn always(_: &Cfg) -> bool { true }
fn clocked(c: &Cfg) -> bool { c.clocks }
fn clocked_barrier(c: &Cfg) -> bool { c.clocks && v2_barrier(c) }

fn every_hist(m: &BarrierModel, s: &St, mut ok: impl FnMut(&[Slot]) -> bool) -> bool {
    (0..m.c.actors).all(|a| ok(&m.hist(s, a)))
}

/// BR-0: every Receipt naming change v's record is answered at or after answeredSeq[v]
/// (checked at the step that answers it). It holds by construction here: the only Receipt of a
/// Change is Barrier's own, which sets answeredSeq[v] first; it is kept to catch a plant there.
fn br0(_: &BarrierModel, s: &St) -> bool {
    s.broken & BR0 == 0
}
/// BR-1: for every change v answered, every actor a and every position put after
/// answeredSeq[v], its cp >= v; and every Refused answered after answeredSeq[v] has w >= v.
fn br1(m: &BarrierModel, s: &St) -> bool {
    let moves = every_hist(m, s, |l| {
        l.iter().all(|x| (1..=m.c.changes).all(|v| x.late & (1 << (v - 1)) == 0 || x.r.cp >= v))
    });
    moves && s.broken & BR1R == 0
}
/// BR-2, as the protocol words it: every Read(a, n, w, L) answered after answeredSeq[v] has w >= v.
fn br2(_: &BarrierModel, s: &St) -> bool {
    s.broken & BR2 == 0
}
/// BR-2s, SPEC's form (S-POLICY-04: a change applies to every move and read decided after it is
/// answered): every read decided after answeredSeq[v], when answered, has w >= v.
fn br2s(_: &BarrierModel, s: &St) -> bool {
    s.broken & BR2S == 0
}
/// LS-1: every record in every log was staged while clock(by) < lease[by].L.
fn ls1(m: &BarrierModel, s: &St) -> bool {
    every_hist(m, s, |l| l.iter().all(|x| x.r.leased))
}
/// SC-5(b), for the receipts the barrier answers: each names an accepted Change record. Under
/// v2's values it is checked at the answer (the log only grows: SC-5(a)), and it holds by
/// construction (the receipt is read from a view, a log prefix: S-3). Under FENCE's second value
/// it is also checked in every later state over restore(c), which can drop a record: this is
/// also the FENCE row's "every answered record is in every later restore", for these answers.
fn sc5b(m: &BarrierModel, s: &St) -> bool {
    let h = m.hist(s, C);
    s.broken & SC5B == 0 && s.receipts.iter().all(|&(k, p)| h.get(p as usize).is_some_and(|x| x.r.kind == Kind::Change(k)))
}
/// M-5, its first sentence: along each actor's log, cp never decreases.
fn m5(m: &BarrierModel, s: &St) -> bool {
    every_hist(m, s, |l| l.windows(2).all(|w| w[0].r.cp <= w[1].r.cp))
}
/// S-4: an up, loaded Holder under the current epoch has every earlier-epoch record in its view;
/// adopted >= fold(view).cp; and adopted is at least the number of changes confirmed when it became
/// Holder (the ghost bit S4, set at that step from state; adopted only grows while a node is up).
fn s4(m: &BarrierModel, s: &St) -> bool {
    if s.broken & S4 != 0 {
        return false;
    }
    (0..m.c.nodes).all(|n| {
        (0..m.c.actors).all(|a| {
            let x = s.nodes[n].acts[a];
            if !m.holder(s, n, a) || x.epoch != s.store[a].epoch {
                return true;
            }
            let view = m.view(s, n, a);
            let h = m.hist(s, a);
            let cp = view.last().map_or(0, |y| y.r.cp);
            h.iter().enumerate().all(|(j, y)| y.r.epoch >= x.epoch || j < view.len()) && s.nodes[n].adopted >= cp
        })
    })
}
/// NEW_OWNER_SNAPSHOT's second value: every epoch's first record is its Snap.
fn nos1(m: &BarrierModel, s: &St) -> bool {
    (0..m.c.actors).all(|a| {
        if m.recheck() {
            return s.store[a].areas.iter().all(|x| x.recs.first().is_none_or(|y| matches!(y.r.kind, Kind::Snap(..))));
        }
        let l = m.hist(s, a);
        l.iter().enumerate().all(|(j, x)| l[..j].iter().any(|y| y.r.epoch == x.r.epoch) || matches!(x.r.kind, Kind::Snap(..)))
    })
}
/// CLIENT_RETRY's second value, the other design's promise: each send is applied at most once.
fn cr1(m: &BarrierModel, s: &St) -> bool {
    let l = m.hist(s, C);
    (1..=m.c.keys).all(|k| l.iter().filter(|x| x.r.kind == Kind::Change(k)).count() <= 1)
}
/// CHANGE_TAKES_EFFECT's second value, the other design's promise: no move whose position is
/// filled later than POLL + 2 * SKEW after change v's confirm runs under the replaced rules.
fn pp1(m: &BarrierModel, s: &St) -> bool {
    let c = m.hist(s, C);
    let confirms: Vec<u8> = c.iter().filter(|x| matches!(x.r.kind, Kind::Change(_))).map(|x| x.put_at).collect();
    every_hist(m, s, |l| {
        l.iter().all(|x| {
            confirms.iter().enumerate().all(|(i, &at)| (x.put_at as i8) <= at as i8 + m.c.poll + 2 * m.c.skew || x.r.cp > i as u8)
        })
    })
}

pub const PROPS: &[PropDef] = &[
    PropDef { id: "BR-0 ChangeAnsweredByBarrier", f: br0, witness: "W-BR0", clocks: false, applies: always },
    PropDef { id: "BR-1 BarrierMoves", f: br1, witness: "W-BR1", clocks: false, applies: v2_barrier },
    PropDef { id: "BR-2 BarrierReads", f: br2, witness: "W-BR2", clocks: true, applies: clocked_barrier },
    PropDef { id: "BR-2s BarrierReadsDecidedAfter", f: br2s, witness: "W-BR2s", clocks: true, applies: clocked_barrier },
    PropDef { id: "LS-1 DecidedUnderLease", f: ls1, witness: "W-LS1", clocks: false, applies: clocked },
    PropDef { id: "SC-5b NoLostConfirmedMove (barrier receipts)", f: sc5b, witness: "W-SC5", clocks: false, applies: always },
    PropDef { id: "M-5 ControlPositionsForward (along a log)", f: m5, witness: "W-M5", clocks: false, applies: v2_barrier },
    PropDef { id: "S-4 RecoveredBeforeServe", f: s4, witness: "W-S4", clocks: false, applies: always },
    PropDef { id: "NOS-1 SnapFirst (second value)", f: nos1, witness: "W-NOS", clocks: false, applies: |c| c.nos == NewOwnerSnapshot::BeforeFirstReply },
    PropDef { id: "CR-1 SendAppliedOnce (second value)", f: cr1, witness: "W-CR", clocks: false, applies: |c| c.retry == ClientRetry::UnkeyedErrorMayHaveApplied },
    PropDef { id: "PP-1 OldRulesEndWithinPoll (second value)", f: pp1, witness: "W-PP", clocks: true, applies: |c| c.clocks && !v2_barrier(c) },
];

// ------------------------------------------------------------------------------ witnesses

fn w_br0(m: &BarrierModel, s: &St) -> bool {
    // a repeat of a Change before its barrier answer: one would reach a serving control holder now
    s.now <= m.c.max_time
        && (0..m.c.nodes).any(|n| {
            m.serving(s, n, C)
                && m.view(s, n, C).iter().filter(|x| matches!(x.r.kind, Kind::Change(_))).enumerate().any(|(i, _)| s.answered & (1 << i) == 0)
        })
}
fn w_br1(m: &BarrierModel, s: &St) -> bool {
    // a record put after answeredSeq[1] for an actor whose owner at the answer had not acked its
    // epoch then (it was counted through an earlier owner's ack or a seal)
    (0..m.c.actors).any(|a| s.unacked1 & (1 << a) != 0 && m.hist(s, a).iter().any(|x| x.late & 1 != 0))
}
fn w_br1t(m: &BarrierModel, s: &St) -> bool {
    // (added) a record put after answeredSeq[1] under a later epoch than the actor had then
    (0..m.c.actors).any(|a| m.hist(s, a).iter().any(|x| x.late & 1 != 0 && x.r.epoch != s.epoch_at1[a]))
}
fn w_br1r(m: &BarrierModel, s: &St) -> bool {
    // (added) a Refused can be answered after a change was answered (BR-1's refusal half)
    s.answered != 0 && (0..m.c.nodes).any(|n| (0..m.c.actors).any(|a| m.refuse_ok(s, n, a)))
}
fn w_br2(m: &BarrierModel, s: &St) -> bool {
    // a read decided by a node in lapsed[_][1]: ReadDecide is enabled for it (G-LEASE included)
    let read = |n: usize| (0..m.c.actors).any(|a| m.decide_ok(s, n, a));
    (0..m.c.nodes).any(|k| s.nodes[k].up && (0..m.c.nodes).any(|n| s.nodes[k].lapsed[0] & (1 << n) != 0 && read(n)))
}
fn w_br2s(m: &BarrierModel, s: &St) -> bool {
    // (added) a read can be decided after a change was answered and answered at once
    s.answered != 0 && (0..m.c.nodes).any(|n| (0..m.c.actors).any(|a| m.read_ok(s, n, a)) && m.clock(s, n) < s.nodes[n].lease.0)
}
fn w_ls1(m: &BarrierModel, s: &St) -> bool {
    // a node whose lease ran out while it is still Holder
    (0..m.c.nodes).any(|n| {
        let x = &s.nodes[n];
        (x.lease.0 == GONE || (x.lease.0 >= 1 && m.clock(s, n) >= x.lease.0)) && (0..m.c.actors).any(|a| m.holder(s, n, a))
    })
}
fn w_sc5(_: &BarrierModel, s: &St) -> bool {
    // a change's receipt answered, then the control actor taken over
    s.answered & 1 != 0 && s.store[C].epoch != s.epoch_at1[C]
}
fn w_m5(m: &BarrierModel, s: &St) -> bool {
    // (added) one log holds a record with cp 0 and a later one with cp >= 1
    (0..m.c.actors).any(|a| {
        let l = m.hist(s, a);
        l.iter().position(|x| x.r.cp == 0).is_some_and(|i| l[i..].iter().any(|x| x.r.cp >= 1))
    })
}
fn w_s4(m: &BarrierModel, s: &St) -> bool {
    // two nodes Recovering or Holder for one actor at once, and the older one's append is refused:
    // its part in flight is under an epoch that is no longer current
    (0..m.c.actors).any(|a| {
        let act: Vec<usize> = (0..m.c.nodes).filter(|&n| m.active(s, n, a)).collect();
        act.len() >= 2 && act.iter().any(|&n| s.nodes[n].acts[a].inflight.is_some_and(|(_, r)| r.epoch < s.store[a].epoch))
    })
}
fn w_lapse(m: &BarrierModel, s: &St) -> bool {
    // (added) the barrier counts a node lost and revokes its lease
    (0..m.c.nodes).any(|k| s.nodes[k].up && s.nodes[k].lapsed[0] != 0)
}
fn w_seal(m: &BarrierModel, s: &St) -> bool {
    // (added) change 1 answered while an actor is sealed (counted through the seal)
    s.answered & 1 != 0 && (0..m.c.actors).any(|a| s.store[a].owner.is_none() && s.store[a].epoch >= 2)
}
fn w_tail(m: &BarrierModel, s: &St) -> bool {
    // (added) a new holder can stage a part found on some copies but never confirmed (recoverTail)
    let parts = s.wire.iter().filter_map(|w| if let Msg::Append(_, ps) = w { Some(ps) } else { None }).flatten().flatten();
    parts.clone().any(|q| (0..m.c.nodes).any(|n| m.enabled(s, Action::Recover(n, q.a as usize, Some(*q)))))
}
fn w_drop(m: &BarrierModel, s: &St) -> bool {
    // (added) Adopt is enabled and would drop an unsent part
    let ver = m.ver(s);
    (0..m.c.nodes).any(|n| {
        let x = &s.nodes[n];
        x.up && x.adopted < ver && x.outbox.iter().any(|q| q.r.cp < ver)
    })
}
fn w_epoch4(m: &BarrierModel, s: &St) -> bool {
    // (added) an actor reaches epoch 4
    (0..m.c.actors).any(|a| s.store[a].epoch >= 4)
}
fn w_two(_: &BarrierModel, s: &St) -> bool {
    // (added) the second change is answered
    s.answered & 2 != 0
}
fn w_nos(m: &BarrierModel, s: &St) -> bool {
    // (added) a Snap of an epoch after the first is stored
    (0..m.c.actors).any(|a| s.store[a].areas.iter().any(|x| x.recs.iter().any(|y| matches!(y.r.kind, Kind::Snap(..)) && y.r.epoch >= 2)))
}
fn w_cr(m: &BarrierModel, s: &St) -> bool {
    // (added) a change commits
    m.ver(s) >= 1
}
fn w_pp(m: &BarrierModel, s: &St) -> bool {
    // (added) a record under the replaced rules is put after the change's confirm
    let c = m.hist(s, C);
    let first = c.iter().find(|x| matches!(x.r.kind, Kind::Change(_))).map(|x| x.put_at);
    first.is_some_and(|at| (0..m.c.actors).any(|a| m.hist(s, a).iter().any(|x| x.put_at > at && x.r.cp == 0)))
}

pub const WITS: &[WitDef] = &[
    WitDef { id: "W-BR0", text: "a repeat of a Change before its barrier answer", f: w_br0, applies: |c| c.retry == ClientRetry::KeyedRepeatGetsFirstReceipt },
    WitDef { id: "W-BR1", text: "a record put after answeredSeq[1] for an actor whose owner at the answer had not acked its epoch", f: w_br1, applies: always },
    WitDef { id: "W-BR1t", text: "(added) a record put after answeredSeq[1] under a later epoch than at the answer", f: w_br1t, applies: always },
    WitDef { id: "W-BR1r", text: "(added) a Refused answerable after a change was answered", f: w_br1r, applies: always },
    WitDef { id: "W-BR2", text: "a read decided by a node in lapsed[_][1]", f: w_br2, applies: clocked_barrier },
    WitDef { id: "W-BR2s", text: "(added) a read decided after a change was answered can be answered", f: w_br2s, applies: clocked_barrier },
    WitDef { id: "W-BR2d", text: "(added) ReadDecide's lease check refuses a read: after change 1 is answered, a node in lapsed[_][1] that has not adopted it passes ReadDecide's other guards with its clock at or past its lease", f: w_br2d, applies: |c| clocked_barrier(c) && c.fix_decide },
    WitDef { id: "W-BR2r", text: "the protocol's BR-2 witness of 1 November: a read decided after answeredSeq[1] by a node in lapsed[_][1], once it has caught up and renewed", f: w_br2r, applies: |c| clocked_barrier(c) && c.fix_decide },
    WitDef { id: "W-LS1", text: "a node whose lease ran out while it is still Holder", f: w_ls1, applies: clocked },
    WitDef { id: "W-SC5", text: "a change's receipt answered, then the control actor taken over", f: w_sc5, applies: always },
    WitDef { id: "W-M5", text: "(added) a log whose cp moves on from 0", f: w_m5, applies: v2_barrier },
    WitDef { id: "W-S4", text: "two nodes Recovering or Holder for one actor, the older one's append refused", f: w_s4, applies: |c| c.fence == Fence::AtAppend },
    WitDef { id: "W-LAPSE", text: "(added) the barrier counts a node lost and revokes its lease", f: w_lapse, applies: clocked_barrier },
    WitDef { id: "W-SEAL", text: "(added) change 1 answered while an actor is sealed", f: w_seal, applies: |c| c.design == LogDesign::PerNodeLogSealed && c.fence == Fence::AtAppend && v2_barrier(c) },
    WitDef { id: "W-TAIL", text: "(added) a new holder can stage a found, unconfirmed part (recoverTail)", f: w_tail, applies: |c| c.design != LogDesign::PerNodeLogSealed && c.fence == Fence::AtAppend },
    WitDef { id: "W-DROP", text: "(added) Adopt would drop an unsent part", f: w_drop, applies: |c| c.flush && c.cte == ChangeTakesEffect::BarrierBeforeAnswer },
    WitDef { id: "W-EPOCH4", text: "(added) an actor reaches epoch 4", f: w_epoch4, applies: always },
    WitDef { id: "W-TWO", text: "(added) the second change is answered", f: w_two, applies: |c| c.changes >= 2 },
    WitDef { id: "W-NOS", text: "(added) a Snap of a later epoch is stored", f: w_nos, applies: |c| c.nos == NewOwnerSnapshot::BeforeFirstReply },
    WitDef { id: "W-CR", text: "(added) a change commits", f: w_cr, applies: |c| c.retry == ClientRetry::UnkeyedErrorMayHaveApplied },
    WitDef { id: "W-PP", text: "(added) a record under the replaced rules put after the change's confirm", f: w_pp, applies: |c| c.clocks && c.cte == ChangeTakesEffect::WithinPollPeriod },
];

// ---------------------------------------------------------------------- liveness: L-7

/// L-7's ending: every confirmed change is answered.
pub fn l7_goal(m: &BarrierModel, s: &St) -> bool {
    (1..=m.ver(s)).all(|v| s.answered & (1 << (v - 1)) != 0)
}
/// Quiescence (5.3): nothing in flight, no part built and unsent.
pub fn nothing_in_flight(m: &BarrierModel, s: &St) -> bool {
    (0..m.c.nodes).all(|n| {
        let x = &s.nodes[n];
        !x.up || (x.outbox.is_empty() && x.acts.iter().all(|y| y.inflight.is_none()))
    })
}
fn q_l7(m: &BarrierModel, s: &St) -> bool {
    !m.is_terminal(s) || l7_goal(m, s)
}
fn q_flight(m: &BarrierModel, s: &St) -> bool {
    !m.is_terminal(s) || nothing_in_flight(m, s)
}
fn w_l7(m: &BarrierModel, s: &St) -> bool {
    // a run with a crash or a steal in which the property's ending is reached
    s.crashes + s.steals >= 1 && s.answered != 0 && m.is_terminal(s) && l7_goal(m, s)
}

pub const QUIET_PROPS: &[PropDef] = &[
    PropDef { id: "L-7 ChangeAnswered (quiescence)", f: q_l7, witness: "W-L7", clocks: false, applies: always },
    PropDef { id: "Q-1 NothingInFlight (quiescence)", f: q_flight, witness: "W-L7", clocks: false, applies: always },
];
pub const QUIET_WITS: &[WitDef] = &[WitDef { id: "W-L7", text: "a run with a crash or a steal that ends with a change answered", f: w_l7, applies: always }];

pub fn props(c: &Cfg) -> Vec<&'static PropDef> {
    let set = if c.check == Check::Quiescence { QUIET_PROPS } else { PROPS };
    set.iter().filter(|p| (p.applies)(c)).collect()
}
pub fn wits(c: &Cfg) -> Vec<&'static WitDef> {
    let set = if c.check == Check::Quiescence { QUIET_WITS } else { WITS };
    set.iter().filter(|w| (w.applies)(c)).collect()
}

pub fn properties(m: &BarrierModel) -> Vec<Property<BarrierModel>> {
    let mut v: Vec<Property<BarrierModel>> = props(&m.c).into_iter().map(|p| Property::always(p.id, p.f)).collect();
    v.extend(wits(&m.c).into_iter().map(|w| Property::sometimes(w.id, w.f)));
    v
}

// ------------------------------------------- witnesses of the 1 November protocol defaults

/// n is in lapsed[k][1] for some up node k.
fn lapsed1(m: &BarrierModel, s: &St, n: usize) -> bool {
    (0..m.c.nodes).any(|k| s.nodes[k].up && s.nodes[k].lapsed[0] & (1 << n) != 0)
}
fn w_br2d(m: &BarrierModel, s: &St) -> bool {
    // (added, FIX_DECIDE_LEASE) ReadDecide's lease check refuses a read that would break BR-2s:
    // change 1 answered, a node in lapsed[_][1] that has not adopted it is up and passes
    // ReadDecide's other guards for some actor, and its clock is at or past its lease
    s.answered & 1 != 0
        && (0..m.c.nodes).any(|n| {
            s.nodes[n].up
                && s.nodes[n].adopted < 1
                && lapsed1(m, s, n)
                && (0..m.c.actors).any(|a| m.read_ok(s, n, a))
                && !m.leased_now(s, n)
        })
}
fn w_br2r(m: &BarrierModel, s: &St) -> bool {
    // the protocol's BR-2 witness (section 6, 1 November): a read decided after answeredSeq[1] by
    // a node in lapsed[_][1], once it has caught up and renewed (its lease is at the lease record's
    // version, which the lapse raised, and it has adopted change 1): ReadDecide is enabled for it
    s.answered & 1 != 0
        && (0..m.c.nodes).any(|n| {
            s.nodes[n].adopted >= 1 && s.nodes[n].lease.1 && lapsed1(m, s, n) && (0..m.c.actors).any(|a| m.decide_ok(s, n, a))
        })
}
