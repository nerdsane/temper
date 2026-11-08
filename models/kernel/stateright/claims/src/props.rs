//! Section 5's properties that the claim steps can break, their witnesses (section 6), and the
//! liveness goals of 5.3. A property never calls a named check of the steps: S-1 has its own
//! reading of 3.2's valid and allowed below. Properties use only fold (3.2's definition of state).

use crate::model::*;
use stateright::Property;

pub struct P {
    pub id: &'static str,
    pub f: fn(&CM, &St) -> bool,
    pub wits: &'static [&'static str],
    pub on: fn(&CM) -> bool,
}
pub struct Wt {
    pub id: &'static str,
    pub text: &'static str,
    pub f: Option<fn(&CM, &St) -> bool>, // None: a step witness, set by the step (model::FLAGS)
    pub on: fn(&CM) -> bool,
}
pub struct L {
    pub id: &'static str,
    pub goal: fn(&CM, &St) -> bool,
    pub ending: fn(&CM, &St) -> bool,
    pub assumes: &'static str,
    pub strong: bool, // assumes A-3
    pub on: fn(&CM) -> bool,
}

fn logs(s: &St) -> impl Iterator<Item = (Actor, &Vec<Rec>)> {
    [Actor::G, Actor::B, Actor::Reg, Actor::C].into_iter().map(move |a| (a, &s.st[a.i()].log))
}
fn has(m: &CM, a: Actor) -> bool { m.c.actors.contains(&a) }
fn enforced(m: &CM) -> bool { m.c.unique == UniqueKey::KernelRegistryActor }
fn keyed(m: &CM) -> bool { m.c.retry == ClientRetry::KeyedRepeatGetsFirstReceipt }
fn closes(m: &CM) -> bool { has(m, Actor::Reg) && enforced(m) && m.c.work.iter().any(|w| w.2 == ReqOp::Close) }
fn claims(m: &CM) -> bool { (has(m, Actor::Reg) && enforced(m)) || has(m, Actor::C) }
fn values(m: &CM) -> bool { has(m, Actor::Reg) && enforced(m) }
fn always(_: &CM) -> bool { true }
fn unexp(m: &CM, at: i8, t: i8) -> bool { m.c.window.is_none_or(|w| at as i16 + w as i16 > t as i16) }
fn receipts(s: &St) -> impl Iterator<Item = (Actor, u8, ReqOp, u8)> + '_ {
    s.answers.iter().filter_map(|x| if let Ans::Receipt(a, k, o, p) = *x { Some((a, k, o, p)) } else { None })
}
fn every_prefix(m: &CM, a: Actor, log: &[Rec], ok: impl Fn(&Fold, usize, &Rec) -> bool) -> bool {
    (0..log.len()).all(|j| ok(&m.fold(a, &log[..j]), j, &log[j]))
}
fn active(x: &NodeSt, a: Actor) -> bool { x.up && x.a[a.i()].role != Role::Follower }

// 3.2's allowed and valid, read again from the protocol text for S-1 (the steps use model.rs's).
fn rule(m: &CM, f: &Fold, op: ReqOp, ck: Option<Ck>, ignore_claim: bool) -> bool {
    let slot = match op { ReqOp::Create(_) => Some(Slot::U), ReqOp::Spend(i) => Some(Slot::Use(i)), ReqOp::Close => None };
    let claim = ignore_claim || ck.is_some_and(|c| !f.abandoned.contains(&c) && (m.c.claim_id == ClaimId::NoSlot || Some(c.s) == slot));
    match op {
        ReqOp::Create(u) => f.rec == RecSt::Absent && (!u || !enforced(m) || claim),
        ReqOp::Close => matches!(f.rec, RecSt::Open(..)),
        ReqOp::Spend(_) => matches!(f.rec, RecSt::Open(..)) && claim,
    }
}
fn checks(m: &CM, f: &Fold, r: &Rec) -> bool {
    let deduped = !matches!(r.op, Op::Client(..)) || keyed(m);
    if deduped && f.seen.iter().any(|e| e.0 == r.key && unexp(m, e.3, r.at)) { return false }
    match r.op {
        Op::Client(op, ck) => rule(m, f, op, ck, false),
        Op::Apply(_) => true,
        Op::Outcome(mid) => f.out == Some((mid, true)),
        Op::Abandon(ck) => !f.abandoned.contains(&ck) && !f.carried.contains(&ck),
        Op::Claim(ck, sl) => !f.seen.iter().any(|e| e.0 == Key::Claim(ck)) && f.hold[sl.idx()] == Hold::Free,
        Op::Bind(ck) | Op::Release(ck) => f.hold.contains(&Hold::Claimed(ck)),
    }
}

// ---------------------------------------------------------------- 5.1 safety core

fn sc1a(m: &CM, s: &St) -> bool {
    m.c.actors.iter().all(|&a| {
        let mut e: Vec<u8> = s.nodes.iter().filter(|x| active(x, a)).map(|x| x.a[a.i()].epoch).collect();
        let n = e.len();
        e.sort();
        e.dedup();
        e.len() == n
    })
}
fn sc3(m: &CM, s: &St) -> bool {
    logs(s).all(|(_, l)| (0..l.len()).all(|j| (0..j).all(|i| {
        let client = matches!(l[j].op, Op::Client(..));
        l[i].key != l[j].key || (client && !keyed(m)) || m.c.window.is_some_and(|w| l[j].at as i16 >= l[i].at as i16 + w as i16)
    })))
}
// Every receipt names an accepted record; replies are read when they are sent (model::send).
fn sc5b(_: &CM, s: &St) -> bool {
    s.bad & BAD_SC5 == 0 && receipts(s).all(|(a, k, _, p)| s.st[a.i()].log.get(p as usize).is_some_and(|r| r.key == Key::K(k)))
}

// ---------------------------------------------------------------- 5.2 other safety

fn s1a(m: &CM, s: &St) -> bool { logs(s).all(|(a, l)| every_prefix(m, a, l, |f, _, r| checks(m, f, r))) }
fn s1c(m: &CM, s: &St) -> bool {
    s.answers.iter().all(|x| match *x {
        Ans::Refused(a, k, op, len, t) => {
            let l = &s.st[a.i()].log;
            len as usize <= l.len() && {
                let f = m.fold(a, &l[..len as usize]);
                !f.seen.iter().any(|e| e.0 == Key::K(k) && unexp(m, e.3, t)) && !rule(m, &f, op, None, true)
            }
        }
        _ => true,
    })
}
fn s2a(_: &CM, s: &St) -> bool { receipts(s).all(|(a, _, o, p)| s.st[a.i()].log.get(p as usize).is_some_and(|r| r.fp() == Some(o))) }
fn s2b(_: &CM, s: &St) -> bool {
    s.answers.iter().all(|x| match *x {
        Ans::Conflict(a, k, o, Why::Different) => s.st[a.i()].log.iter().any(|r| r.key == Key::K(k) && r.fp() != Some(o)),
        _ => true,
    })
}
fn s2c(m: &CM, s: &St) -> bool {
    receipts(s).all(|(a, k, _, p1)| receipts(s).all(|(b, k2, _, p2)| {
        let l = &s.st[a.i()].log;
        a != b || k != k2 || p1 >= p2 || m.c.window.is_some_and(|w| l[p2 as usize].at as i16 >= l[p1 as usize].at as i16 + w as i16)
    }))
}
fn s2d(_: &CM, s: &St) -> bool { s.bad & BAD_S2D == 0 }
fn s2e(m: &CM, s: &St) -> bool {
    s.answers.iter().all(|x| match *x {
        Ans::Conflict(a, _, _, Why::Exists) => m.fold(a, &s.st[a.i()].log).rec != RecSt::Absent,
        _ => true,
    })
}
fn s4(m: &CM, s: &St) -> bool {
    m.c.actors.iter().all(|&a| s.nodes.iter().all(|x| {
        let y = x.a[a.i()];
        !(x.up && y.role == Role::Holder && y.epoch == s.st[a.i()].epoch)
            || s.st[a.i()].log.iter().enumerate().all(|(j, r)| r.epoch >= y.epoch || j < y.len as usize)
    }))
}
fn ls1(_: &CM, s: &St) -> bool { logs(s).all(|(_, l)| l.iter().all(|r| r.leased)) }
fn decisions(s: &St, mid: Mid) -> usize { s.st[Actor::Reg.i()].log.iter().filter(|r| r.op == Op::Apply(mid)).count() }
fn m1(_: &CM, s: &St) -> bool {
    s.st[Actor::Reg.i()].log.iter().all(|r| if let Op::Apply(mid) = r.op { decisions(s, mid) <= 1 } else { true })
}
fn m3(_: &CM, s: &St) -> bool {
    [Actor::G, Actor::B].iter().all(|&a| s.st[a.i()].log.iter().all(|r| match r.op {
        Op::Outcome(mid) => decisions(s, mid) == 1 && s.st[a.i()].log.iter().filter(|x| x.op == Op::Outcome(mid)).count() == 1,
        _ => true,
    }))
}
fn gave_up(m: &CM, s: &St, mid: Mid) -> bool {
    let l = &s.st[mid.from.i()].log;
    l.iter().enumerate().any(|(j, r)| r.key == Key::K(mid.k) && r.op == Op::Client(ReqOp::Close, None)
        && matches!(m.fold(mid.from, &l[..j]).rec, RecSt::Open(true, _)))
}
fn m4(m: &CM, s: &St) -> bool {
    s.wire.iter().all(|w| if let W::Msg(mid) = *w { gave_up(m, s, mid) } else { true })
        && s.st[Actor::Reg.i()].log.iter().all(|r| if let Op::Apply(mid) = r.op { gave_up(m, s, mid) } else { true })
}
fn u1(m: &CM, s: &St) -> bool {
    let hold = m.fold(Actor::Reg, &s.st[Actor::Reg.i()].log).hold[0];
    let open: Vec<(Actor, Option<Ck>)> = [Actor::G, Actor::B].iter()
        .filter_map(|&a| if let RecSt::Open(true, ck) = m.fold(a, &s.st[a.i()].log).rec { Some((a, ck)) } else { None })
        .collect();
    open.len() <= 1 && open.iter().all(|&(a, ck)| ck.is_some() && hold.ck() == ck && ck.unwrap().a == a)
}
fn u2(_: &CM, s: &St) -> bool {
    (0..2u8).all(|i| logs(s).map(|(_, l)| l.iter().filter(|r| matches!(r.op, Op::Client(ReqOp::Spend(j), _) if j == i)).count()).sum::<usize>() <= 1)
}
fn u3(_: &CM, s: &St) -> bool {
    s.bad & BAD_U3 == 0
        && logs(s).all(|(_, l)| l.iter().enumerate().all(|(j, r)| match r.carries() {
            Some((ck, _)) => !l[..j].iter().any(|x| x.op == Op::Abandon(ck)),
            None => true,
        }))
}
fn u4(_: &CM, s: &St) -> bool {
    logs(s).all(|(_, l)| l.iter().all(|r| match r.op {
        Op::Release(ck) => {
            let c = &s.st[ck.a.i()].log;
            c.iter().any(|x| x.op == Op::Abandon(ck)) && !c.iter().any(|x| x.carries().is_some_and(|y| y.0 == ck))
        }
        _ => true,
    }))
}
fn send_once(_: &CM, s: &St) -> bool {
    logs(s).all(|(_, l)| (0..l.len()).all(|j| (0..j).all(|i| !(matches!(l[i].op, Op::Client(..)) && l[i].key == l[j].key))))
}

pub const PROPS: &[P] = &[
    P { id: "SC-1a OneHolderPerEpoch", f: sc1a, wits: &["W-SC1"], on: always },
    P { id: "SC-3 OneCommitPerMove", f: sc3, wits: &["W-SC3"], on: always },
    P { id: "SC-5b NoLostConfirmedMove", f: sc5b, wits: &["W-SC5"], on: always },
    P { id: "S-1a CheckedAtItsPosition", f: s1a, wits: &[], on: always },
    P { id: "S-1c CheckedAtItsPosition", f: s1c, wits: &["W-S1c"], on: always },
    P { id: "S-2a FirstReceipt", f: s2a, wits: &["W-SC3"], on: keyed },
    P { id: "S-2b FirstReceipt", f: s2b, wits: &["W-SC3"], on: keyed },
    P { id: "S-2c FirstReceipt", f: s2c, wits: &["W-SC3"], on: keyed },
    P { id: "S-2d FirstReceipt", f: s2d, wits: &["W-S2d"], on: claims },
    P { id: "S-2e FirstReceipt", f: s2e, wits: &["W-S2e"], on: always },
    P { id: "S-4 RecoveredBeforeServe", f: s4, wits: &["W-SC1"], on: always },
    P { id: "LS-1 DecidedUnderLease", f: ls1, wits: &["W-LS1"], on: always },
    P { id: "M-1 MessageOnce", f: m1, wits: &["W-M1"], on: closes },
    P { id: "M-3 OutcomeTrue", f: m3, wits: &["W-M3"], on: closes },
    P { id: "M-4 MessageAfterConfirm", f: m4, wits: &[], on: closes },
    P { id: "U-1 OneRecordPerValue", f: u1, wits: &["W-U1"], on: values },
    P { id: "U-2 OneSpendPerUse", f: u2, wits: &["W-U2"], on: |m| has(m, Actor::C) },
    P { id: "U-3 ClaimBeforeCommit", f: u3, wits: &["W-U1"], on: claims },
    P { id: "U-4 ReleaseOnlyRuledOut", f: u4, wits: &["W-U1"], on: claims },
    P { id: "SEND each send applied at most once (CLIENT_RETRY's second value)", f: send_once, wits: &[], on: |m| !keyed(m) },
];

/// Diagnostics, not section 5 properties (RESULTS.md, findings 1 and 2).
fn d_held_self(_: &CM, s: &St) -> bool { s.bad & BAD_HELD_SELF == 0 }
fn d_s2d_r(_: &CM, s: &St) -> bool { s.bad & BAD_S2D_R == 0 }
/// U-1 is not claimed under UNIQUE_KEY = NotEnforced (2.2); this shows its first half failing.
fn u1_first(m: &CM, s: &St) -> bool {
    [Actor::G, Actor::B].iter().filter(|&&a| matches!(m.fold(a, &s.st[a.i()].log).rec, RecSt::Open(true, _))).count() <= 1
}
pub const DIAGS: &[P] = &[
    P { id: "D-HELD-SELF no Conflict(a, k, f, held by a) to a key whose move is committed in a's log", f: d_held_self, wits: &[], on: claims },
    P { id: "D-S2d' S-2(d) as finding 2 restates it", f: d_s2d_r, wits: &[], on: claims },
    P { id: "D-U1 U-1's first half (not claimed under NotEnforced)", f: u1_first, wits: &[], on: |m| has(m, Actor::Reg) && !enforced(m) },
];

// ---------------------------------------------------------------- witnesses (section 6)

fn w_sc1(_: &CM, s: &St) -> bool {
    // the older one's part is staged at a passed epoch, so its append is refused (or dead)
    [Actor::G, Actor::B, Actor::Reg, Actor::C].iter().any(|&a| {
        s.nodes.iter().filter(|x| active(x, a)).count() >= 2
            && s.nodes.iter().any(|x| active(x, a) && x.a[a.i()].epoch < s.st[a.i()].epoch && x.a[a.i()].inflight.is_some())
    })
}
fn w_sc5(_: &CM, s: &St) -> bool { receipts(s).any(|(a, _, _, p)| s.st[a.i()].log.get(p as usize).is_some_and(|r| s.st[a.i()].epoch > r.epoch)) }
fn w_s1c(_: &CM, s: &St) -> bool { s.answers.iter().any(|x| matches!(x, Ans::Refused(..))) }
fn w_s2e(_: &CM, s: &St) -> bool { s.answers.iter().any(|x| matches!(x, Ans::Conflict(_, _, _, Why::Exists))) }
fn w_m3(_: &CM, s: &St) -> bool { s.lost_reply && logs(s).any(|(_, l)| l.iter().any(|r| matches!(r.op, Op::Outcome(_)))) }
fn w_u1(_: &CM, s: &St) -> bool {
    logs(s).any(|(_, l)| l.iter().enumerate().any(|(i, r)| match r.op {
        Op::Release(c1) => l[i..].iter().any(|x| matches!(x.op, Op::Claim(c2, _) if c2.a != c1.a)),
        _ => false,
    }))
}
fn w_u2(_: &CM, s: &St) -> bool {
    s.wire.iter().any(|w| matches!(*w, W::ClaimReq(c1, Slot::Use(i), _) if s.wire.iter().any(|v| matches!(*v, W::ClaimReq(c2, Slot::Use(j), _) if j == i && c2.a != c1.a))))
}
fn w_epoch4(_: &CM, s: &St) -> bool { s.st.iter().any(|x| x.epoch >= 4) }
fn w_maxlog(m: &CM, s: &St) -> bool { s.st.iter().any(|x| x.log.len() >= m.c.max_log as usize) }

pub const WITS: &[Wt] = &[
    Wt { id: "W-SC1", text: "two nodes Recovering or Holder for one actor at once, the older one's append on the wire to be refused", f: Some(w_sc1), on: always },
    Wt { id: "W-SC3", text: "a repeat of a committed key reaches a holder that took over", f: None, on: keyed },
    Wt { id: "W-SC5", text: "a receipt answered, then a takeover", f: Some(w_sc5), on: always },
    Wt { id: "W-S1c", text: "a Refused answer", f: Some(w_s1c), on: always },
    Wt { id: "W-S2d", text: "a ClaimAns(_, taken(_)) sent", f: None, on: claims },
    Wt { id: "W-S2e", text: "a Conflict(_, _, _, exists _)", f: Some(w_s2e), on: always },
    Wt { id: "W-LS1", text: "a node whose lease ran out while it is still Holder", f: None, on: always },
    Wt { id: "W-M1", text: "a second copy of m received after m was decided", f: None, on: closes },
    Wt { id: "W-M3", text: "an Outcome journaled after a lost reply of its message (the half with Bounced cannot arise: GiveUp is never refused)", f: Some(w_m3), on: closes },
    Wt { id: "W-U1", text: "a claim released after an Abandon and then granted to another actor", f: Some(w_u1), on: claims },
    Wt { id: "W-U2", text: "two Spend requests on two actors for one use", f: Some(w_u2), on: |m| has(m, Actor::C) },
    Wt { id: "W-EPOCH4", text: "size: an actor's epoch reaches 4", f: Some(w_epoch4), on: always },
    Wt { id: "W-REGTAKE", text: "size: a takeover of reg while a claim is pending there", f: None, on: values },
    Wt { id: "W-RELOAD", text: "size: a holder whose epoch has passed loads a view holding a later epoch's record", f: None, on: |m| m.c.max[RELOADS] > 0 },
    Wt { id: "W-F4", text: "size: Adopt clears the slot of a part already sent (F4)", f: None, on: |m| m.c.max[ADOPTS] > 0 && m.c.adopt == AdoptRule::AsWritten },
    Wt { id: "W-MAXLOG", text: "bound: some actor's log reaches MAX_LOG (the bound binds)", f: Some(w_maxlog), on: always },
    Wt { id: "W-FB", text: "diagnostic: GotClaim's fallback is taken", f: None, on: claims },
    Wt { id: "W-FB-RECEIPT", text: "diagnostic: GotClaim's fallback gives a repeat receipt", f: None, on: claims },
    Wt { id: "W-FB-NONE", text: "diagnostic: GotClaim's fallback where Request would claim again (no answer)", f: None, on: claims },
    Wt { id: "W-HELD-SELF", text: "diagnostic: GotClaim answers Conflict(held by a) to a key whose own move is committed in a's log", f: None, on: claims },
];

// ---------------------------------------------------------------- 5.3 liveness goals

pub fn served(m: &CM, s: &St, a: Actor) -> bool {
    s.nodes.iter().any(|x| x.up && x.a[a.i()].role == Role::Holder && x.a[a.i()].epoch == s.st[a.i()].epoch)
        || (m.c.takeover == Takeover::WhenNextNeeded && !needed(m, s, a))
}
/// TAKEOVER = WhenNextNeeded: a request for a is retried, or a Msg, ClaimReq or Check to a is in the wire.
pub fn needed(m: &CM, s: &St, a: Actor) -> bool {
    m.c.work.iter().enumerate().any(|(i, w)| w.0 == a && s.pending & (1 << i) != 0)
        || s.wire.iter().any(|w| match *w {
            W::Msg(_) => a == Actor::Reg,
            W::ClaimReq(_, sl, _) => sl.holder() == a,
            W::Check(ck) => ck.a == a,
            _ => false,
        })
}
fn l1(m: &CM, s: &St) -> bool { m.c.actors.iter().all(|&a| served(m, s, a)) }
fn l2(_: &CM, s: &St) -> bool { s.pending == 0 }
fn l4(m: &CM, s: &St) -> bool { [Actor::G, Actor::B].iter().all(|&a| !m.fold(a, &s.st[a.i()].log).out.is_some_and(|o| o.1)) }
fn l6(m: &CM, s: &St) -> bool {
    m.slots().iter().all(|sl| !matches!(m.fold(sl.holder(), &s.st[sl.holder().i()].log).hold[sl.idx()], Hold::Claimed(_)))
}
// A create that gives u ends in a Receipt, unless its premise broke: it was answered Conflict(exists),
// or Conflict(held by a2) for another actor a2 whose claim on u was in reg's log during that round of
// retries (model::answer). Under ROUNDS 2 each round is judged on its own: the excuse is cleared when
// the client sends again, and a state where only that send is enabled ends a run (model::terminal).
fn l8(m: &CM, s: &St) -> bool {
    m.c.work.iter().enumerate().all(|(i, &(a, k, op))| {
        op != ReqOp::Create(true) || s.excused & (1 << i) != 0 || receipts(s).any(|(b, k2, o, _)| b == a && k2 == k && o == op)
    })
}
// Not in section 5 (RESULTS.md): a value a closed record gave up is eventually free of that record's claim.
fn gu(m: &CM, s: &St) -> bool {
    let hold = m.fold(Actor::Reg, &s.st[Actor::Reg.i()].log).hold[0];
    [Actor::G, Actor::B].iter().all(|&a| m.fold(a, &s.st[a.i()].log).out.is_none() || hold.ck().is_none_or(|c| c.a != a))
}
fn e2(_: &CM, s: &St) -> bool { !s.answers.0.is_empty() }
fn e4(_: &CM, s: &St) -> bool { logs(s).any(|(_, l)| l.iter().any(|r| matches!(r.op, Op::Outcome(_)))) }
fn e6(_: &CM, s: &St) -> bool { logs(s).any(|(_, l)| l.iter().any(|r| matches!(r.op, Op::Bind(_) | Op::Release(_)))) }
fn e8(m: &CM, s: &St) -> bool { receipts(s).any(|(_, _, o, _)| o == ReqOp::Create(true)) && m.c.work.iter().any(|w| w.2 == ReqOp::Create(true)) }
fn egu(_: &CM, s: &St) -> bool { s.st[Actor::Reg.i()].log.iter().any(|r| matches!(r.op, Op::Apply(_))) }
fn quiet(_: &CM, s: &St) -> bool { s.nodes.iter().all(|x| x.a.iter().all(|y| y.inflight.is_none() && y.pend.is_none())) }

pub const LIVE: &[L] = &[
    L { id: "L-1 FailoverServes", goal: l1, ending: l1, assumes: "A-1, A-2", strong: false, on: always },
    L { id: "L-2 RetryAnswered", goal: l2, ending: e2, assumes: "A-1, A-2, A-3", strong: true, on: always },
    L { id: "L-4 MessageEnds", goal: l4, ending: e4, assumes: "A-1, A-2, A-3", strong: true, on: closes },
    L { id: "L-6 ClaimSettles", goal: l6, ending: e6, assumes: "A-1, A-2, A-3", strong: true, on: claims },
    L { id: "L-8 FreeValueCommits", goal: l8, ending: e8, assumes: "A-1, A-2, A-3", strong: true, on: values },
    L { id: "X-GU GivenUpValueFreed (not in section 5)", goal: gu, ending: egu, assumes: "A-1, A-2, A-3", strong: true, on: closes },
    L { id: "Q quiescent: nothing in flight, no pend", goal: quiet, ending: quiet, assumes: "quiescence only", strong: false, on: |m| m.c.check == Check::Quiescence },
];
pub const WIT_L: [&str; 7] = ["W-L1", "W-L2", "W-L4", "W-L6", "W-L8", "W-XGU", "W-Q"];
pub const QUIET: usize = 6;
pub fn faults(s: &St) -> bool { s.counts[CRASHES] + s.counts[STEALS] > 0 }

// ---------------------------------------------------------------- the Stateright properties

/// One state's terminal test, kept for the properties that ask for it in turn.
fn terminal(m: &CM, s: &St) -> bool {
    use std::hash::{DefaultHasher, Hash, Hasher};
    thread_local! { static LAST: std::cell::Cell<(u64, bool)> = const { std::cell::Cell::new((0, false)) }; }
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    let fp = h.finish();
    LAST.with(|c| {
        let (f, t) = c.get();
        if f == fp { return t }
        let t = m.terminal(s);
        c.set((fp, t));
        t
    })
}

// Quiescence: every state with no enabled step meets each goal.
const Q: [fn(&CM, &St) -> bool; 7] = [
    |m, s| (LIVE[0].goal)(m, s) || !terminal(m, s),
    |m, s| (LIVE[1].goal)(m, s) || !terminal(m, s),
    |m, s| (LIVE[2].goal)(m, s) || !terminal(m, s),
    |m, s| (LIVE[3].goal)(m, s) || !terminal(m, s),
    |m, s| (LIVE[4].goal)(m, s) || !terminal(m, s),
    |m, s| (LIVE[5].goal)(m, s) || !terminal(m, s),
    |m, s| (LIVE[6].goal)(m, s) || !terminal(m, s),
];
const WQ: [fn(&CM, &St) -> bool; 7] = [
    |m, s| faults(s) && (LIVE[0].goal)(m, s) && (LIVE[0].ending)(m, s) && terminal(m, s),
    |m, s| faults(s) && (LIVE[1].goal)(m, s) && (LIVE[1].ending)(m, s) && terminal(m, s),
    |m, s| faults(s) && (LIVE[2].goal)(m, s) && (LIVE[2].ending)(m, s) && terminal(m, s),
    |m, s| faults(s) && (LIVE[3].goal)(m, s) && (LIVE[3].ending)(m, s) && terminal(m, s),
    |m, s| faults(s) && (LIVE[4].goal)(m, s) && (LIVE[4].ending)(m, s) && terminal(m, s),
    |m, s| faults(s) && (LIVE[5].goal)(m, s) && (LIVE[5].ending)(m, s) && terminal(m, s),
    |m, s| faults(s) && (LIVE[6].goal)(m, s) && (LIVE[6].ending)(m, s) && terminal(m, s),
];

/// Stateright keeps the last failing path it meets; each property reports only its first failure,
/// so the printed run is the first found (with BFS on one thread, a shortest one).
static FIRST: [std::sync::atomic::AtomicBool; 32] = [const { std::sync::atomic::AtomicBool::new(false) }; 32];
fn base(i: usize) -> fn(&CM, &St) -> bool {
    let (n, d) = (PROPS.len(), DIAGS.len());
    if i < n { PROPS[i].f } else if i < n + d { DIAGS[i - n].f } else { Q[i - n - d] }
}
fn once<const I: usize>(m: &CM, s: &St) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    if FIRST[I].load(Relaxed) || (base(I))(m, s) { return true }
    FIRST[I].store(true, Relaxed);
    false
}
macro_rules! onces { ($($i:literal)*) => { [$(once::<$i>),*] } }
const ONCE: [fn(&CM, &St) -> bool; 32] = onces!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31);

pub fn stateright_props(m: &CM) -> Vec<Property<CM>> {
    let mut v = vec![];
    let (n, d) = (PROPS.len(), DIAGS.len());
    if m.c.check == Check::Safety {
        for (i, p) in PROPS.iter().chain(DIAGS).enumerate().filter(|(_, p)| (p.on)(m)) { v.push(Property::always(p.id, ONCE[i])) }
        for w in WITS.iter().filter(|w| (w.on)(m)) {
            if let Some(f) = w.f { v.push(Property::sometimes(w.id, f)) }
        }
    } else {
        for (i, l) in LIVE.iter().enumerate() {
            if (l.on)(m) {
                v.push(Property::always(l.id, ONCE[n + d + i]));
                v.push(Property::sometimes(WIT_L[i], WQ[i]));
            }
        }
    }
    v
}
