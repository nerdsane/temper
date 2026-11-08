//! The properties of protocol section 5 that the steps of 4.3 can break, and their
//! witnesses (section 6). No property calls a step or a named check, so a plant changes
//! the protocol and never the property that catches it.

use crate::model::*;

/// Every decision (Apply or Reject) of message id in its receiver's log: (position, applied).
fn decisions<'a>(m: &'a MM, s: &'a St, id: u8) -> impl Iterator<Item = (usize, bool, &'a Rec)> + 'a {
    s.log(m.c.to(id)).iter().enumerate().filter_map(move |(j, r)| match r.op {
        Op::Apply(x) if x.id == id => Some((j, true, r)),
        Op::Reject(x) if x.id == id => Some((j, false, r)),
        _ => None,
    })
}

fn outcomes<'a>(s: &'a St) -> impl Iterator<Item = (u8, Res)> + 'a {
    s.log(Actor::B).iter().filter_map(|r| match r.op {
        Op::Outcome(id, res) => Some((id, res)),
        _ => None,
    })
}

fn sent<'a>(s: &'a St) -> impl Iterator<Item = (usize, Msg)> + 'a {
    s.log(Actor::B).iter().enumerate().filter_map(|(j, r)| match r.op {
        Op::Client(k) => Some((j, Msg { id: k, cp: r.cp, at: r.at })),
        _ => None,
    })
}

/// M-1 MessageOnce: at most one decision of each message in its receiver's log
/// (under MSG_SEND = AtMostOnce, Apply records only).
pub fn m1(m: &MM, s: &St) -> bool {
    let amo = !m.c.ch.msg_send.v2();
    m.c.msgs().into_iter().all(|id| decisions(m, s, id).filter(|d| d.1 || !amo).count() <= 1)
}

/// M-2 MessageOrder: two messages of b to one receiver, both decided, are decided there
/// in b's log order.
pub fn m2(m: &MM, s: &St) -> bool {
    let first = |id: u8| decisions(m, s, id).next().map(|d| d.0);
    let ms: Vec<(usize, Msg)> = sent(s).filter(|(_, x)| m.c.work[x.id as usize].to().is_some()).collect();
    ms.iter().all(|&(i, a)| {
        ms.iter().all(|&(j, b)| {
            !(i < j && m.c.to(a.id) == m.c.to(b.id))
                || match (first(a.id), first(b.id)) {
                    (Some(x), Some(y)) => x < y,
                    _ => true,
                }
        })
    })
}

/// M-3 OutcomeTrue: applied means an Apply in the receiver's log, refused (and ended)
/// a Reject (under MSG_REFUSAL = AppliedIdsOnly, no Apply); a refusal applies the declared
/// rejection path in that same record; at most one outcome per message.
pub fn m3(m: &MM, s: &St) -> bool {
    let ids = m.c.ch.msg_refusal.v2();
    let ok = outcomes(s).all(|(id, res)| {
        let (app, rej) = (decisions(m, s, id).any(|d| d.1), decisions(m, s, id).any(|d| !d.1));
        let refused = if ids { rej } else { !app };
        match res {
            Res::Applied => app,
            Res::Refused => refused,
            Res::Ended => refused && !m.c.bounced(id),
            Res::Unknown => true,
        }
    });
    let once = m.c.msgs().into_iter().all(|id| outcomes(s).filter(|o| o.0 == id).count() <= 1);
    let path = m.fold(s.log(Actor::B)).bounced == outcomes(s).any(|(id, r)| r == Res::Refused && m.c.bounced(id));
    ok && once && path
}

fn from_commit(s: &St, x: &Msg) -> bool {
    sent(s).any(|(_, y)| y == *x)
}

/// M-4 MessageAfterConfirm: every Msg(m) ever in the wire (BAD_MSG: one a step added, even
/// if R11 dropped it at once), and every decision of m, comes from a commit in b's log.
pub fn m4(m: &MM, s: &St) -> bool {
    s.bad & BAD_MSG == 0
        && s.wire.iter().all(|w| !matches!(w, W::Msg(x) if !from_commit(s, x)))
        && m.actors.iter().all(|&a| {
            s.log(a).iter().all(|r| match r.op {
                Op::Apply(x) | Op::Reject(x) => from_commit(s, &x),
                _ => true,
            })
        })
}

/// M-5 ControlPositionsForward: cp never decreases along each log, and every decision of
/// a message from the same app has cp >= m.cp.
pub fn m5(m: &MM, s: &St) -> bool {
    m.actors.iter().all(|&a| s.log(a).windows(2).all(|w| w[0].cp <= w[1].cp))
        && [Actor::B, Actor::G].iter().all(|&a| {
            s.log(a).iter().all(|r| match r.op {
                Op::Apply(x) | Op::Reject(x) => r.cp >= x.cp,
                _ => true,
            })
        })
}

/// M-6 SchemaAtDelivery: every Apply(m) at o has accepts(its cp, Ping), that is cp = 0.
pub fn m6(_: &MM, s: &St) -> bool {
    s.log(Actor::O).iter().all(|r| !matches!(r.op, Op::Apply(_)) || r.cp == 0)
}

fn reply_true(m: &MM, s: &St, x: &Msg, res: Res) -> bool {
    let applied = res == Res::Applied;
    if !applied && !m.c.ch.msg_refusal.v2() && s.log(m.c.to(x.id)).iter().all(|r| r.op != Op::Reject(*x)) {
        return true; // AppliedIdsOnly: a refusal by the rule names no record
    }
    if m.c.ch.msg_send.v2() {
        decisions(m, s, x.id).next().is_some_and(|d| d.1 == applied)
    } else {
        decisions(m, s, x.id).any(|d| d.1 == applied)
    }
}

/// S-2 for a repeated message, and SC-5(b) for message replies: every MsgReply(m, res) ever
/// in the wire (BAD_REPLY: one a step added, even if R11 dropped it at once) names a decision
/// of m of that kind, and under v2's MSG_SEND it is m's first decision (a repeat gets the
/// first decision again; F5). Under MSG_REFUSAL = AppliedIdsOnly a refusal by the rule names
/// no record by design, so only the other replies are checked.
pub fn mr(m: &MM, s: &St) -> bool {
    s.bad & BAD_REPLY == 0 && s.wire.iter().all(|w| !matches!(*w, W::Reply(x, res) if !reply_true(m, s, &x, res)))
}

/// MM::ghost: the wire parts of S-2m and M-4 on a step's result, before R11 drops anything.
pub fn wire_bad(m: &MM, s: &St) -> u8 {
    s.wire.iter().fold(0, |b, w| match *w {
        W::Reply(x, res) if !reply_true(m, s, &x, res) => b | BAD_REPLY,
        W::Msg(x) if !from_commit(s, &x) => b | BAD_MSG,
        _ => b,
    })
}

/// MSG_SEND = AtMostOnce, the other design's promise: the kernel sends each message at
/// most once.
pub fn amo(_: &MM, s: &St) -> bool {
    s.sends.iter().all(|&k| k <= 1)
}

/// CHANGE_TAKES_EFFECT = WithinPollPeriod, the other design's promise: no move whose
/// position is filled later than POLL + 2 * SKEW after the change's confirm runs under the
/// replaced rules.
pub fn poll(m: &MM, s: &St) -> bool {
    s.ver == 0
        || [Actor::B, Actor::G].iter().all(|&a| {
            let sa = &s.st[a as usize];
            sa.log.iter().zip(&sa.put).all(|(r, &put)| put <= s.change_at + m.c.poll + 2 * m.c.skew || r.cp >= 1)
        })
}

pub struct Prop {
    pub id: &'static str,
    pub f: fn(&MM, &St) -> bool,
    /// The witnesses the result needs, each with the sizes it is needed at: section 6's row
    /// (its S2 part only with a finite WINDOW), or this model's own witness. One that cannot
    /// occur at a size it is needed at leaves the property vacuous there.
    pub wits: &'static [(&'static str, fn(&MM) -> bool)],
    pub applies: fn(&MM) -> bool,
    pub clocks: fn(&MM) -> bool, // the result assumes every clock within SKEW
}

fn always(_: &MM) -> bool {
    true
}
fn never(_: &MM) -> bool {
    false
}
fn s2(m: &MM) -> bool {
    m.c.window.is_some()
}

pub const PROPS: &[Prop] = &[
    Prop { id: "M-1 MessageOnce", f: m1, wits: &[("W-M1", always), ("W-M1w", s2)], applies: always, clocks: s2 },
    Prop { id: "M-2 MessageOrder", f: m2, wits: &[("W-M2", always)], applies: always, clocks: never },
    Prop { id: "M-3 OutcomeTrue", f: m3, wits: &[("W-M3", always), ("W-M3l", s2)], applies: always, clocks: never },
    Prop { id: "M-4 MessageAfterConfirm", f: m4, wits: &[("W-M4", always)], applies: always, clocks: never },
    Prop { id: "M-5 ControlPositionsForward", f: m5, wits: &[("W-M5", always)], applies: |m| m.c.change, clocks: never },
    Prop { id: "M-6 SchemaAtDelivery", f: m6, wits: &[("W-M6", always)], applies: |m| m.actors.contains(&Actor::O), clocks: never },
    Prop {
        id: "S-2m RepeatGetsFirstDecision",
        f: mr,
        wits: &[("W-M1", always), ("W-MR", |m| m.c.snapshots), ("W-MRt", always)],
        applies: always,
        clocks: never,
    },
    Prop { id: "AMO-1 KernelSendsOnce", f: amo, wits: &[("W-M4", always)], applies: |m| !m.c.ch.msg_send.v2(), clocks: never },
    Prop {
        id: "POLL-1 ReplacedWithinPoll",
        f: poll,
        wits: &[("W-M5", always)],
        applies: |m| m.c.ch.cte == ChangeTakesEffect::WithinPollPeriod,
        clocks: |_| true,
    },
];

pub struct Wd {
    pub id: &'static str,
    pub text: &'static str,
    pub f: fn(&MM, &St) -> bool,
    pub applies: fn(&MM) -> bool, // the witness can occur at the size
    pub info: bool,               // no property needs it: it shows that a case was reached
}

/// Some message of the workload can be applied: its receiver's rule can hold.
fn can_apply(m: &MM) -> bool {
    let w = &m.c.work;
    w.contains(&Work::SendO) || (w.contains(&Work::SendC) && w.contains(&Work::Spawn)) || (w.contains(&Work::SendB) && w.contains(&Work::CreateB))
}

/// A message ended unknown, never sent and never decided, after an earlier message of b to
/// its receiver (that one sent, if `first_sent`): F-M5.
fn unsent_unknown(m: &MM, s: &St, first_sent: bool) -> bool {
    let quiet = |id: u8| s.w.delivered & (1 << id) == 0 && decisions(m, s, id).next().is_none();
    outcomes(s).any(|(id, r)| {
        r == Res::Unknown
            && quiet(id)
            && sent(s).any(|(j, x)| {
                x.id != id
                    && m.c.to(x.id) == m.c.to(id)
                    && (!first_sent || s.w.delivered & (1 << x.id) != 0)
                    && sent(s).any(|(i, y)| y.id == id && j < i)
            })
    })
}

fn two_to_one(m: &MM) -> bool {
    let ms = m.c.msgs();
    ms.iter().any(|&a| ms.iter().any(|&b| a < b && m.c.to(a) == m.c.to(b)))
}

pub const WITS: &[Wd] = &[
    Wd { id: "W-M1", text: "a copy of a decided message received again, and answered from the index", f: |_, s| s.w.ev & EV_MDEDUP != 0, applies: always, info: false },
    Wd {
        id: "W-M1w",
        text: "a copy of a decided message in the wire while a holder of its receiver has a clock past the decision's at + WINDOW",
        f: |m, s| {
            let w = m.c.window.unwrap_or(0);
            s.wire.iter().any(|x| match *x {
                W::Msg(x) => decisions(m, s, x.id).any(|(_, _, r)| {
                    (0..m.c.nodes).any(|n| m.holder(s, n, m.c.to(x.id)) && s.clock(n) >= r.at + w)
                }),
                _ => false,
            })
        },
        applies: |m| m.c.window.is_some(),
        info: false,
    },
    Wd {
        id: "W-M2",
        text: "two messages from b to one receiver, both decided",
        f: |m, s| {
            let ms = m.c.msgs();
            ms.iter().any(|&a| {
                ms.iter().any(|&b| {
                    a < b && m.c.to(a) == m.c.to(b) && decisions(m, s, a).next().is_some() && decisions(m, s, b).next().is_some()
                })
            })
        },
        applies: two_to_one,
        info: false,
    },
    Wd {
        id: "W-M3",
        text: "an Outcome(m, refused) that applies Bounced",
        f: |m, s| outcomes(s).any(|(id, r)| r == Res::Refused && m.c.bounced(id)),
        applies: |m| m.c.work.contains(&Work::SendC),
        info: false,
    },
    Wd {
        id: "W-M3l",
        text: "a message applied after one lost reply",
        f: |_, s| outcomes(s).any(|(id, r)| r == Res::Applied && s.w.lost & (1 << id) != 0),
        applies: |m| m.c.max_drops >= 1 && can_apply(m),
        info: false,
    },
    Wd { id: "W-M4", text: "a message sent a second time after a loss", f: |_, s| s.w.ev & EV_RESEND != 0, applies: |m| m.c.max_drops >= 1, info: false },
    Wd {
        id: "W-M5",
        text: "a message from a commit with cp 1 decided at its receiver",
        f: |m, s| [Actor::B, Actor::G].iter().any(|&a| s.log(a).iter().any(|r| matches!(r.op, Op::Apply(x) | Op::Reject(x) if x.cp >= 1 && m.c.to(x.id) == a))),
        applies: |m| m.c.change,
        info: false,
    },
    Wd {
        id: "W-M6",
        text: "a DeployOther between a Ping's commit and its decision",
        f: |_, s| s.w.ev & EV_DEPLOY != 0 && s.log(Actor::O).iter().any(|r| matches!(r.op, Op::Apply(_) | Op::Reject(_))),
        applies: |m| m.actors.contains(&Actor::O) && m.c.max_deploys >= 1,
        info: false,
    },
    Wd { id: "W-MR", text: "a repeat answered by a holder whose view's snapshot is past the decision", f: |_, s| s.w.ev & EV_SNAP != 0, applies: |m| m.c.snapshots, info: false },
    Wd { id: "W-MRt", text: "a repeat answered by a holder that took over after the decision", f: |_, s| s.w.ev & EV_TAKEN != 0, applies: always, info: false },
    Wd {
        id: "W-2H",
        text: "two nodes Recovering or Holder for one actor at once, under different epochs",
        f: |m, s| {
            m.actors.iter().any(|&a| {
                let xs: Vec<u8> = s.nodes.iter().filter(|n| n.up && n.acts[a as usize].role != Role::Follower).map(|n| n.acts[a as usize].epoch).collect();
                xs.len() >= 2 && xs.iter().any(|&e| e != xs[0])
            })
        },
        applies: always,
        info: true,
    },
    Wd { id: "W-E4", text: "an actor's epoch reached 4", f: |m, s| m.actors.iter().any(|&a| s.w.raw[a as usize] >= 4), applies: always, info: true },
    Wd {
        id: "W-U",
        text: "an Outcome(m, unknown) for a message its receiver decided (R-8)",
        f: |m, s| outcomes(s).any(|(id, r)| r == Res::Unknown && decisions(m, s, id).next().is_some()),
        applies: |m| m.c.bound.is_some(),
        info: true,
    },
    Wd {
        id: "W-U2",
        text: "a message that ends unknown, never sent, after an earlier message to its receiver (which G-ORDER may hold it behind)",
        f: |m, s| unsent_unknown(m, s, false),
        applies: |m| m.c.bound.is_some() && two_to_one(m) && m.c.ch.msg_send.v2(),
        info: true,
    },
    Wd {
        id: "W-U3",
        text: "W-U2 with the earlier message sent, so G-ORDER held this one back",
        f: |m, s| unsent_unknown(m, s, true),
        applies: |m| m.c.bound.is_some() && two_to_one(m) && m.c.ch.msg_send.v2(),
        info: true,
    },
    Wd { id: "W-RT", text: "recoverTail staged a part it found", f: |_, s| s.w.ev & EV_TAIL != 0, applies: |m| m.c.ch.design != LogDesign::PerNodeLogSealed, info: true },
    Wd {
        id: "W-SD",
        text: "a message sent by a holder of b whose epoch was replaced (4.3 Deliver has no epoch test; F-M8)",
        f: |_, s| s.w.ev & EV_STALE_SEND != 0,
        applies: |m| m.c.ch.msg_send.v2(),
        info: true,
    },
    Wd {
        id: "W-BB",
        text: "a holder whose landed part is below store.base, so its Sync reads a compacted position",
        f: |m, s| {
            s.nodes.iter().filter(|n| n.up).any(|n| {
                m.actors.iter().any(|&a| {
                    let sa = &s.st[a as usize];
                    n.acts[a as usize].inflight.is_some_and(|(p, r)| p < sa.base && sa.log.get(p as usize) == Some(&r))
                })
            })
        },
        applies: |m| m.c.snapshots,
        info: true,
    },
];

pub fn wit_applies(m: &MM, id: &str) -> bool {
    WITS.iter().any(|w| w.id == id && (w.applies)(m))
}

/// L-4 MessageEnds, its goal: every message in a confirmed commit has an outcome.
pub fn l4_goal(m: &MM, s: &St) -> bool {
    m.fold(s.log(Actor::B)).out.iter().all(|o| o.2.is_some())
}

/// L-4's witness: a run with a crash or a steal in which every message ended.
pub fn l4_wit(m: &MM, s: &St) -> bool {
    s.crashes + s.steals >= 1 && !m.c.msgs().is_empty() && m.fold(s.log(Actor::B)).out.len() == m.c.msgs().len() && l4_goal(m, s)
}
