//! Lean's checker, as Verus specifications. What is here says what `proofs/lean/checker/Checker/Proof.lean`
//! and `Checker/Rules/` say, under the same names as far as Rust's case allows, and it holds no code: rustc reads
//! this file as comments. `mod.rs`, `apply.rs`, `arith.rs` and `schema.rs` prove that they do what is here.
//!
//! So the theorem `accepted_proof_means_the_claim_holds` reaches the Rust as far as what is here says what the
//! Lean says. That is compared by reading, side by side. Nothing mechanical ties the two yet:
//! `proofs/lean/checker/README.md` says what holds them together, and which rows are proved.
//!
//! Lean's `List` is a `Seq` here, `Option` is `Option`, and `Term` is `Tm` from `temper_step::terms`.

/*@ verus! { @*/

/*@
use temper_step::terms::*;

// ---- Checker/Proof.lean: where a proof has got to ----

/// Lean's `Frame`: a scope, what it supposes, and the steps visible only until it closes, each with its number.
pub ghost struct Frame {
    pub assumption: Tm,
    pub lines: Seq<(nat, Tm)>,
}

/// Lean's `State`.
pub ghost struct State {
    /// The steps outside any scope.
    pub top: Seq<(nat, Tm)>,
    /// The open scopes, the innermost first.
    pub frames: Seq<Frame>,
    /// The last conclusion reached outside any scope.
    pub last_at_top: Option<Tm>,
    /// The next command's number.
    pub next: nat,
}

/// Lean's `{}`, where a proof starts.
pub open spec fn state_start() -> State {
    State { top: seq![], frames: seq![], last_at_top: None, next: 0 }
}

/// Lean's `List.lookup`.
pub open spec fn lookup(lines: Seq<(nat, Tm)>, i: nat) -> Option<Tm>
    decreases lines.len(),
{
    if lines.len() == 0 {
        None
    } else if lines[0].0 == i {
        Some(lines[0].1)
    } else {
        lookup(lines.drop_first(), i)
    }
}

/// Lean's `s.frames.findSome? fun f => f.lines.lookup i`.
pub open spec fn frames_lookup(frames: Seq<Frame>, i: nat) -> Option<Tm>
    decreases frames.len(),
{
    if frames.len() == 0 {
        None
    } else {
        match lookup(frames[0].lines, i) {
            Some(t) => Some(t),
            None => frames_lookup(frames.drop_first(), i),
        }
    }
}

/// Lean's `State.visible`.
pub open spec fn visible(s: State, i: nat) -> Option<Tm> {
    match frames_lookup(s.frames, i) {
        Some(t) => Some(t),
        None => lookup(s.top, i),
    }
}

/// Lean's `State.opens`.
pub open spec fn opens(s: State) -> Seq<Tm> {
    s.frames.map_values(|f: Frame| f.assumption)
}

/// Lean's `State.conclude`.
pub open spec fn conclude(s: State, c: Tm) -> State {
    if s.frames.len() == 0 {
        State { top: seq![(s.next, c)] + s.top, last_at_top: Some(c), next: s.next + 1, ..s }
    } else {
        let f = s.frames[0];
        State {
            frames: seq![Frame { lines: seq![(s.next, c)] + f.lines, ..f }] + s.frames.drop_first(),
            next: s.next + 1,
            ..s
        }
    }
}

/// Lean's `checkedConclusion`.
pub open spec fn checked_conclusion(sig: Sig, stated: Option<Tm>, c: Tm) -> Option<Tm> {
    if sort_of(sig, c) == Some(BOOL) && (stated is None || stated == Some(c)) { Some(c) } else { None }
}

/// Lean's `Command`, but for `.read`. A proof's `let` is that: it changes nothing but the next number, and a
/// number here is the proof's own, so a run with no `.read` is the same run.
pub ghost enum Command {
    Assume(Tm),
    Suppose(Tm),
    Discharge(nat),
}

/// Lean's `checkCommand`, for what is above.
pub open spec fn check_command(sig: Sig, facts: Set<Tm>, s: State, command: Command) -> Option<State> {
    match command {
        Command::Assume(f) => if facts.contains(f) { Some(conclude(s, f)) } else { None },
        Command::Suppose(f) => {
            if sort_of(sig, f) == Some(BOOL) {
                Some(State {
                    frames: seq![Frame { assumption: f, lines: seq![(s.next, f)] }] + s.frames,
                    next: s.next + 1,
                    ..s
                })
            } else {
                None
            }
        }
        Command::Discharge(premise) => {
            if visible(s, premise) is Some && s.frames.len() > 0 {
                let c = visible(s, premise)->0;
                let f = s.frames[0];
                let implication = tm_implies(f.assumption, c);
                if sort_of(sig, implication) == Some(BOOL) {
                    Some(conclude(State { frames: s.frames.drop_first(), ..s }, implication))
                } else {
                    None
                }
            } else {
                None
            }
        }
    }
}

/// What Lean's `accepts` asks of how a run ends: no scope open, and it ended on `false`.
pub open spec fn ends_as_a_proof_must(s: State) -> bool {
    s.frames.len() == 0 && s.last_at_top == Some(Tm::Bool(false))
}
@*/

/*@ } @*/
