//! Section 5's properties that the steps of 4.6 and the reduced rest can break, each with
//! its witness from section 6, and the size witnesses that show what a run reached.
//!
//! A property over the log, the receipts or the sends is checked at the step that can
//! falsify it, by `observe`, and a failure sets its bit in the ghost `bad`. That is the
//! state invariant itself: the log only grows at its end (SC-5(a), proven), a receipt and a
//! send are events, and every prefix of the log was once the whole log, checked when its
//! last record landed. The other properties are read off the state.
//!
//! No property calls a step's check: S-1(a) uses its own copy of valid (`spec_valid`), and
//! W-SC1 reads G-EPOCH only to say which part the store would refuse. Three properties
//! cannot fail unless a step is changed, and are kept to catch such a change: S-1(a) (stage
//! checks valid), LS-1 (stage checks the lease) and H-1a (Request stores the key it sends).

use crate::model::*;
use stateright::Property;

pub enum How {
    Bit(usize),                     // bit of `bad`, set by observe
    Pred(fn(&Calls, &St) -> bool),  // read off the state
    Quiet(fn(&Calls, &St) -> bool), // read off a state with no step enabled (5.3's quiescence)
}

pub struct Prop { pub id: &'static str, pub how: How, pub wits: &'static [&'static str], pub applies: fn(&Calls) -> bool }

/// A witness; a size witness shows what the run reached, and no property rests on it.
pub struct Wit { pub id: &'static str, pub text: &'static str, pub f: fn(&Calls, &St) -> bool, pub size: bool }

const SC1B: usize = 1; const SC2: usize = 2; const SC3: usize = 3; const SC5B: usize = 4; const S1A: usize = 5;
const S2A: usize = 6; const S2C: usize = 7; const LS1: usize = 9; const E1: usize = 10; const E2: usize = 11;
const E3: usize = 12; const E4: usize = 13; const E5: usize = 14; const E6: usize = 15; const X1: usize = 16;
const H1A: usize = 17; const X2: usize = 18;

fn fail(t: &mut St, bit: usize, bad: bool) { if bad { t.bad |= 1 << bit; } }

/// Checks this step's landed record, receipts and sends, then drops the events.
pub fn observe(m: &Calls, s: &St, t: &mut St) {
    if t.log.len() > s.log.len() {
        let (p, r) = (s.log.len(), t.log[s.log.len()]);
        let f = &s.lf.0;
        fail(t, SC1B, t.grantee.get(r.epoch as usize) != Some(&Some(r.by)));
        let ga = &t.granted_at;
        let sc2 = ga.get(r.epoch as usize).is_some_and(|&g| g as usize <= p) && (1..ga.len()).all(|e| ga[e] as usize > p || r.epoch as usize >= e);
        fail(t, SC2, !sc2);
        fail(t, SC3, f.seen(r.key).is_some());
        fail(t, S1A, !spec_valid(m, f, &r));
        fail(t, LS1, !r.leased);
        let g = fold(m, &t.log);
        fail(t, E3, g.calls.iter().filter(|(_, c)| c.in_flight()).count() > 1);
        if let Op::End(q, _, Res::Unknown) = r.op {
            let ends = g.call(q).is_some_and(|c| c.ph == Phase::Unknown && m.decl(c.dest).query);
            fail(t, X2, ends); // an unknown outcome ends the call before its status query is asked
        }
        if let Op::Begin(q, _) | Op::End(q, _, _) | Op::Settle(q) = r.op {
            if let Some(c) = f.call(q) {
                let evidence = match r.op {
                    Op::End(_, j, Res::Answer) => has(&t.ans_ever, &(c.key, j)),
                    Op::Settle(_) => has(&t.done_ever, &(c.key, c.tries)),
                    _ => true,
                };
                fail(t, E5, c.ended() || !evidence); // a final outcome stays final; answered only from the destination
                if let Op::Begin(_, j) = r.op {
                    let asked = has(&t.status_sent, &(c.key, j.wrapping_sub(1)));
                    fail(t, E6, j > 1 && c.last == Some(Res::Unknown) && m.decl(c.dest).query && !asked);
                }
            }
        }
    }
    for ev in std::mem::take(&mut t.ev) {
        match ev {
            Ev::Receipt(k, op, p) => {
                let rec = t.log.get(p as usize).copied();
                fail(t, SC5B, rec.is_none_or(|r| r.key != k));
                fail(t, S2A, rec.is_none_or(|r| !r.client() || r.op != op));
                match t.receipts.iter().find(|x| x.0 == k).copied() {
                    Some(x) => fail(t, S2C, x.1 != p),
                    None => ins(&mut t.receipts, (k, p)),
                }
            }
            Ev::Send { q, d, key, j, by } => {
                let stored = t.call_rec(q).or_else(|| match t.nodes[by as usize].inflight {
                    Some((_, r)) if r.key == Key::C(q) => match r.op { Op::Call(_, k) => Some(k), _ => None },
                    _ => None, // the Call move a handler sends for is staged in the same step
                });
                fail(t, E2, stored.is_some_and(|k| k != key));
                if j >= 1 {
                    let (begun, settled) = (t.log.iter().any(|r| r.op == Op::Begin(q, j) && r.by == by) && t.call_rec(q).is_some(), t.log.iter().any(|r| r.op == Op::Settle(q)));
                    fail(t, E1, !begun);
                    fail(t, X1, settled);
                } else {
                    fail(t, H1A, key != (q, 0));
                    let twice = t.sent_twice.0.contains(&q);
                    t.sent_twice.1 |= twice;
                    ins(&mut t.sent_twice.0, q);
                }
                if m.amo(d) {
                    let again = has(&t.amo_keys, &key);
                    fail(t, E4, again);
                    ins(&mut t.amo_keys, key);
                }
            }
            Ev::Status(key, j) => ins(&mut t.status_sent, (key, j)),
            Ev::Ans(key, j) => ins(&mut t.ans_ever, (key, j)),
            Ev::Done(key, j) => ins(&mut t.done_ever, (key, j)),
        }
    }
}

/// valid(S, r) of 3.2, written again for S-1(a), so that a change to the step's check is
/// not also a change to the property.
fn spec_valid(m: &Calls, s: &Folded, r: &Rec) -> bool {
    let idle = |q: Q| s.call(q).filter(|c| c.ph == Phase::Idle);
    s.seen(r.key).is_none() && match r.op {
        Op::Create => !s.open,
        Op::Call(..) => s.open,
        Op::Begin(q, j) => idle(q).is_some_and(|c| j == c.tries + 1 && j <= m.c.call_tries)
            && s.calls.iter().all(|(q2, c2)| *q2 == q || !(matches!(c2.ph, Phase::Started(_)) || (c2.ph == Phase::Idle && c2.tries >= 1))),
        Op::End(q, j, _) => s.call(q).is_some_and(|c| c.ph == Phase::Started(j)),
        Op::Settle(q) => idle(q).is_some_and(|c| c.last == Some(Res::Unknown)),
        Op::Late(q) => s.call(q).is_some_and(|c| c.ph == Phase::Failed),
    }
}

fn ended(m: &Calls, c: &CallSt) -> bool {
    matches!(c.ph, Phase::Answered | Phase::Failed) || (c.ph == Phase::Unknown && m.query_on())
}
pub fn all_ended(m: &Calls, s: &St) -> bool { s.lf.0.calls.iter().all(|(_, c)| ended(m, c)) }
fn calls_in_log(s: &St) -> usize { s.log.iter().filter(|r| matches!(r.op, Op::Call(..))).count() }
pub fn reached(s: &St) -> bool {
    s.log.iter().all(|r| match r.op { Op::Call(d, key) => has(&s.done, &(d, key)), _ => true })
}
fn faulted(s: &St) -> bool { s.crashes + s.steals > 0 }
pub fn answered_after_retry(_: &Calls, s: &St) -> bool {
    s.lf.0.calls.iter().any(|(_, c)| c.ph == Phase::Answered && c.tries >= 2)
}

fn sc1a(_: &Calls, s: &St) -> bool {
    s.nodes.iter().enumerate().all(|(i, x)| !x.active() || s.nodes[..i].iter().all(|y| !y.active() || y.epoch != x.epoch))
}
fn s4(_: &Calls, s: &St) -> bool {
    s.nodes.iter().filter(|x| x.role == Role::Holder && x.epoch == s.epoch)
        .all(|x| s.log.iter().enumerate().all(|(j, r)| r.epoch >= x.epoch || j < x.view as usize))
}

pub const PROPS: &[Prop] = &[
    Prop { id: "SC-1a OneHolderPerEpoch", how: How::Pred(sc1a), wits: &["W-SC1"], applies: |_| true },
    Prop { id: "SC-1b OneHolderPerEpoch", how: How::Bit(SC1B), wits: &["W-SC1"], applies: |_| true },
    Prop { id: "SC-2 CommitOnlyUnderCurrentEpoch", how: How::Bit(SC2), wits: &["W-SC1"], applies: |_| true },
    Prop { id: "SC-3 OneCommitPerMove", how: How::Bit(SC3), wits: &["W-SC3"], applies: |_| true },
    Prop { id: "SC-5b NoLostConfirmedMove", how: How::Bit(SC5B), wits: &["W-SC5"], applies: |_| true },
    Prop { id: "S-1a CheckedAtItsPosition", how: How::Bit(S1A), wits: &[], applies: |_| true },
    Prop { id: "S-2a FirstReceipt", how: How::Bit(S2A), wits: &["W-SC3"], applies: |_| true },
    Prop { id: "S-2c FirstReceipt", how: How::Bit(S2C), wits: &["W-SC3"], applies: |_| true },
    Prop { id: "S-4 RecoveredBeforeServe", how: How::Pred(s4), wits: &["W-SC1"], applies: |_| true },
    Prop { id: "LS-1 DecidedUnderLease", how: How::Bit(LS1), wits: &["W-LS1"], applies: |_| true },
    Prop { id: "E-1 CallAfterConfirm", how: How::Bit(E1), wits: &["W-E1"], applies: |m| m.door() },
    Prop { id: "E-2 StoredKey", how: How::Bit(E2), wits: &["W-E1"], applies: |_| true },
    Prop { id: "E-3 OneInFlightPerRecord", how: How::Bit(E3), wits: &["W-E3"], applies: |m| m.door() },
    Prop { id: "E-4 AtMostOnceDestination", how: How::Bit(E4), wits: &["W-E4"], applies: |m| m.door() && m.uses(|m, d| m.amo(d)) },
    Prop { id: "E-5 CallOutcomeTrue", how: How::Bit(E5), wits: &["W-E5"], applies: |m| m.door() },
    Prop { id: "E-6 QueryBeforeResend", how: How::Bit(E6), wits: &["W-E6"], applies: |m| m.door() && m.query_on() && m.uses(|m, d| m.decl(d).query) },
    Prop { id: "X-1 DoneNeverSentAgain", how: How::Bit(X1), wits: &["W-X1"], applies: |m| m.door() && m.query_on() && m.uses(|m, d| m.decl(d).query) },
    Prop { id: "X-2 UnknownPutToQuery", how: How::Bit(X2), wits: &["W-X2"], applies: |m| m.door() && m.query_on() && m.uses(|m, d| m.decl(d).query) },
    Prop { id: "H-1a OneDerivedKey", how: How::Bit(H1A), wits: &["W-H1a"], applies: |m| !m.door() },
];

pub const LIVE: &[Prop] = &[
    Prop { id: "L-5 CallEnds", how: How::Quiet(quiet_l5), wits: &["W-L5", "W-L5b"], applies: |m| m.door() },
    Prop { id: "H-1b CallReachesDest", how: How::Quiet(quiet_h1), wits: &["W-H1b"], applies: |m| !m.door() },
];

pub const WITS: &[Wit] = &[
    Wit { id: "W-SC1", text: "two nodes Recovering or Holder at once, the older one with a part in flight at the log's end that G-EPOCH refuses", f: |_, s| {
        s.nodes.iter().filter(|x| x.active()).count() >= 2
            && s.nodes.iter().any(|x| x.active() && !g_epoch(x.epoch, s.epoch) && x.inflight.is_some_and(|(p, _)| p as usize == s.log.len()))
    }, size: false },
    Wit { id: "W-SC3", text: "a repeat of a committed key can reach a holder that took over (its Request is enabled)", f: |m, s| {
        s.nodes.iter().any(|x| x.role == Role::Holder && x.leased && x.inflight.is_none() && m.reqs.iter().any(|&(k, _)| {
            s.log[..x.view as usize].iter().any(|r| r.key == Key::C(k) && r.epoch < x.epoch)
        }))
    }, size: false },
    Wit { id: "W-SC5", text: "a receipt answered, then a takeover", f: |_, s| {
        s.receipts.iter().any(|&(_, p)| s.log.get(p as usize).is_some_and(|r| r.epoch < s.epoch))
    }, size: false },
    Wit { id: "W-LS1", text: "a node whose lease ran out while it is still Holder, after it committed under that epoch", f: |_, s| {
        s.nodes.iter().enumerate().any(|(n, x)| x.role == Role::Holder && !x.leased
            && s.log.iter().any(|r| r.epoch == x.epoch && r.by as usize == n))
    }, size: false },
    Wit { id: "W-E1", text: "an attempt sent by a node that then loses the actor", f: |_, s| {
        s.nodes.iter().any(|x| x.active() && x.epoch < s.epoch && !x.called.is_empty()) || s.sent_twice.2
    }, size: false },
    Wit { id: "W-E3", text: "two Call records of one record in one log", f: |_, s| calls_in_log(s) >= 2, size: false },
    Wit { id: "W-E4", text: "an unknown End at the at-most-once destination", f: |m, s| {
        let f = &s.lf.0;
        s.log.iter().any(|r| matches!(r.op, Op::End(q, _, Res::Unknown) if f.call(q).is_some_and(|c| m.amo(c.dest))))
    }, size: false },
    Wit { id: "W-E5", text: "a call that ends answered after a retry", f: answered_after_retry, size: false },
    Wit { id: "W-E6", text: "a Begin(q, 2) after End(q, 1, unknown) at a destination with a status query", f: |m, s| {
        let f = &s.lf.0;
        s.log.iter().any(|r| matches!(r.op, Op::Begin(q, 2) if f.call(q).is_some_and(|c| m.decl(c.dest).query)
            && s.log.iter().any(|e| e.op == Op::End(q, 1, Res::Unknown))))
    }, size: false },
    Wit { id: "W-X1", text: "a call settled done by its status query", f: |_, s| s.log.iter().any(|r| matches!(r.op, Op::Settle(_))), size: false },
    Wit { id: "W-X2", text: "a call at the destination with a status query reaches its last attempt", f: |m, s| {
        s.log.iter().any(|r| matches!(r.op, Op::Begin(q, j) if j == m.c.call_tries && s.lf.0.call(q).is_some_and(|c| m.decl(c.dest).query)))
    }, size: false },
    Wit { id: "W-H1a", text: "one call sent twice, by a repeat of its request", f: |_, s| s.sent_twice.1, size: false },
    Wit { id: "W-L5", text: "a run with a crash or a steal that ends with every call ended", f: |m, s| {
        faulted(s) && calls_in_log(s) > 0 && all_ended(m, s) && m.is_terminal(s)
    }, size: false },
    Wit { id: "W-L5b", text: "a run that ends with a call answered after a retry", f: |m, s| answered_after_retry(m, s) && m.is_terminal(s), size: false },
    Wit { id: "W-H1b", text: "a run with a crash or a steal that ends with every committed call reached", f: |m, s| {
        faulted(s) && calls_in_log(s) > 0 && reached(s) && m.is_terminal(s)
    }, size: false },
    Wit { id: "Z-EPOCH4", text: "the epoch reaches 4", f: |_, s| s.epoch >= 4, size: true },
    Wit { id: "Z-FENCE", text: "another actor's takeover fenced b while a Holder had an attempt it began and had not sent", f: |_, s| {
        s.owner.is_none() && s.epoch > 0 && s.nodes.iter().any(|x| x.role == Role::Holder && !x.began.is_empty())
    }, size: true },
    Wit { id: "Z-MID", text: "a takeover in the middle of a call: End(q, j, unknown) under a later epoch than its Begin(q, j)", f: |_, s| {
        s.log.iter().any(|e| matches!(e.op, Op::End(q, j, Res::Unknown) if s.log.iter().any(|b| b.op == Op::Begin(q, j) && b.epoch < e.epoch)))
    }, size: true },
    Wit { id: "Z-DROP-REQ", text: "a dropped CallReq: the drop is the next step", f: |m, s| {
        s.drops < m.c.max_drops && s.wire.iter().any(|w| matches!(w, Msg::CallReq(..)))
    }, size: true },
    Wit { id: "Z-LOST-REPLY", text: "a lost reply, from the destination or the store: the loss is the next step", f: |m, s| {
        s.drops < m.c.max_drops && s.wire.iter().any(|w| match *w {
            Msg::CallAns(..) | Msg::StatusAns(..) => true,
            Msg::Append(_, e, p, _) => e == s.epoch && p as usize == s.log.len(),
            _ => false,
        })
    }, size: true },
];

pub fn wit(id: &str) -> &'static Wit { WITS.iter().find(|w| w.id == id).expect("witness") }

pub fn checked(m: &Calls) -> Vec<&'static Prop> {
    let set = if m.c.check == Check::Safety { PROPS } else { LIVE };
    set.iter().filter(|p| (p.applies)(m)).collect()
}

/// The witnesses a check reports: those its properties name, and in safety checks the size ones.
pub fn wits_for(m: &Calls, props: &[&Prop]) -> Vec<&'static Wit> {
    let safety = m.c.check == Check::Safety;
    WITS.iter().filter(|w| (w.size && safety) || props.iter().any(|p| p.wits.contains(&w.id))).collect()
}

fn bit<const I: usize>(_: &Calls, s: &St) -> bool { s.bad & (1 << I) == 0 }
const BITS: [fn(&Calls, &St) -> bool; 19] = [
    bit::<0>, bit::<1>, bit::<2>, bit::<3>, bit::<4>, bit::<5>, bit::<6>, bit::<7>, bit::<8>, bit::<9>,
    bit::<10>, bit::<11>, bit::<12>, bit::<13>, bit::<14>, bit::<15>, bit::<16>, bit::<17>, bit::<18>,
];
fn quiet_l5(m: &Calls, s: &St) -> bool { !m.is_terminal(s) || all_ended(m, s) }
fn quiet_h1(m: &Calls, s: &St) -> bool { !m.is_terminal(s) || reached(s) }

/// The predicate a check evaluates at every state for property p.
pub fn holds_fn(p: &Prop) -> fn(&Calls, &St) -> bool {
    match p.how {
        How::Bit(i) => BITS[i],
        How::Pred(f) | How::Quiet(f) => f,
    }
}

pub fn properties(m: &Calls) -> Vec<Property<Calls>> {
    let ps = checked(m);
    let mut v: Vec<Property<Calls>> = ps.iter().map(|p| Property::always(p.id, holds_fn(p))).collect();
    v.extend(wits_for(m, &ps).into_iter().map(|w| Property::sometimes(w.id, w.f)));
    v
}
