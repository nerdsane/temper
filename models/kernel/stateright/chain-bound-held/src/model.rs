//! Two actors whose reactions trigger each other, by messages, and by a timer that may be armed for now or for later. A
//! reaction may instead ask an outside call, whose egress sends it or refuses it before sending. Every commit carries its
//! chain's count, read from the commit that caused it, since a receiver reads only its own log. A copy of a message can come
//! twice, and a holder can restart, so the count must come from what is stored.
//!
//! The held copy (C-11's default: beside `chain-bound`, retired on 13 November) adds what the second plant round found nothing
//! reads (`../plant-round-2/RESULTS-2.md`, CB-1 to CB-3): a refusal only past the bound, every follow-on a commit made either on
//! its way or committed, read off the state and not off the ghost the rule's own branch sets, and a refused commit causing
//! nothing.

use small::{Rule, Small};
use stateright::{Model, Property};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    /// The caller's move that starts a chain.
    Root,
    /// A message from the commit at this index of the one history.
    Message(u8),
    /// A timer armed by that commit, due at the same time as its move's now.
    TimerNow(u8),
    /// A timer armed by that commit, due later than its move's now by at least the stated minimum.
    TimerLater(u8),
    /// The outcome of an outside call that commit asked, and the egress adapter sent, and the app's budget paid for.
    Sent(u8),
    /// The outcome of an outside call that commit asked, which the egress adapter refused before sending.
    RefusedByEgress(u8),
}

impl Why {
    pub fn parent(self) -> Option<u8> {
        match self {
            Self::Root => None,
            Self::Message(i) | Self::TimerNow(i) | Self::TimerLater(i) | Self::Sent(i) | Self::RefusedByEgress(i) => Some(i),
        }
    }

    /// Whether this follow-on starts a new count by what S-WORK-16 and its default line say.
    pub fn starts_again(self) -> bool {
        matches!(self, Self::Root | Self::Sent(_) | Self::TimerLater(_))
    }
}

/// One commit of a follow-on's receiver: every actor's commits are in one list here, each with the actor it is on.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Commit {
    pub actor: u8,
    pub why: Why,
    /// The count this commit stores for what follows it.
    pub count: u8,
    /// Past the bound: this commit journals the refusal, with its cause, and takes its declared path.
    pub refused: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Next {
    Message,
    TimerNow,
    TimerLater,
    Call,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    pub history: Vec<Commit>,
    /// What each commit has made so far, each one commit's follow-on at most once per kind.
    pub made: Vec<(u8, Next)>,
    /// Each follow-on that has left its commit and not been decided.
    pub on_their_way: Vec<Why>,
    /// A key decided: the receiver answers a second copy from its dedup index.
    pub decided: Vec<Why>,
    pub restarts: u8,
    pub copies: u8,
    /// Ghost: a follow-on past the bound was dropped with nothing journaled.
    pub dropped: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Make { parent: u8, next: Next },
    Egress { parent: u8, sends: bool },
    Decide(usize),
    Copy(usize),
    Restart,
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub bound: u8,
    pub fan_out: u8,
    pub commits: u8,
    pub restarts: u8,
    pub copies: u8,
}

#[derive(Clone, Debug)]
pub struct ChainBound {
    pub size: Size,
    pub without: Option<&'static str>,
}

pub const RULES: &[Rule] = &[
    Rule {
        name: "the_count_comes_from_the_commit",
        entry: "S-WORK-16",
        says: "a follow-on's count is its cause's stored count plus one, and nothing a receiver or a restart holds",
        breaks: &["no_chain_passes_the_bound_between_outside_calls"],
        size: "small",
    },
    Rule {
        name: "only_a_sent_egress_call_restarts",
        entry: "S-WORK-16",
        says: "a refusal or failure the kernel gave before sending leaves the count as it was",
        breaks: &["no_chain_passes_the_bound_between_outside_calls"],
        size: "default",
    },
    Rule {
        name: "past_the_bound_is_refused_and_journaled",
        entry: "S-WORK-16, S-WORK-09",
        says: "the follow-on past the bound commits its refusal, with its cause, and goes down its declared path",
        breaks: &["no_chain_passes_the_bound_between_outside_calls"],
        size: "default",
    },
    Rule {
        name: "nothing_past_the_bound_is_dropped",
        entry: "S-WORK-09",
        says: "the follow-on past the bound is never dropped with nothing journaled",
        breaks: &["each_follow_on_made_is_on_its_way_or_committed", "no_follow_on_ends_with_nothing_journaled"],
        size: "default",
    },
    Rule {
        name: "only_past_the_bound_is_refused",
        entry: "S-WORK-16",
        says: "a follow-on within the bound commits as a move; only the one past it is refused",
        breaks: &["nothing_within_the_bound_is_refused"],
        size: "default",
    },
    Rule {
        name: "a_refused_commit_makes_nothing",
        entry: "S-WORK-16",
        says: "the follow-on past the bound is refused, so it makes no follow-on and asks no call as a move would",
        breaks: &["a_refused_commit_causes_nothing"],
        size: "default",
    },
    Rule {
        name: "a_timer_for_now_counts_on",
        entry: "S-WORK-16, its default line",
        says: "only a fire later than its arming move's now by the stated minimum starts a new count",
        breaks: &["no_chain_passes_the_bound_between_outside_calls"],
        size: "default",
    },
    Rule {
        name: "each_move_keeps_to_the_fan_out",
        entry: "S-WORK-16",
        says: "one move's follow-ons stay within the stated fan-out",
        breaks: &["no_move_passes_the_fan_out"],
        size: "default",
    },
    Rule {
        name: "a_second_copy_is_answered_from_the_dedup_index",
        entry: "S-WORK-05, S-COMMIT-03",
        says: "a copy of a follow-on is decided once, so a repeat neither commits nor counts",
        breaks: &["each_follow_on_is_decided_once"],
        size: "small",
    },
];

impl ChainBound {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    /// A commit makes each kind once here, and no more than the fan-out.
    fn may_make(&self, s: &State, parent: u8, kind: Next) -> bool {
        let made = s.made.iter().filter(|(p, _)| *p == parent).count();
        !s.made.contains(&(parent, kind)) && (made < self.size.fan_out as usize || !self.has("each_move_keeps_to_the_fan_out"))
    }

    fn decide(&self, s: &State, why: Why) -> Option<Commit> {
        let parent = why.parent().map(|i| s.history[i as usize]);
        let starts_again = match why {
            Why::RefusedByEgress(_) => !self.has("only_a_sent_egress_call_restarts"),
            Why::TimerNow(_) => !self.has("a_timer_for_now_counts_on"),
            other => other.starts_again(),
        };
        let carried = if starts_again { 0 } else { parent.map_or(0, |p| p.count.saturating_add(1)) };
        // Without the rule, a receiver counts what it has seen in its own log since its last restart.
        let count = if self.has("the_count_comes_from_the_commit") { carried } else { carried.min(s.restarts) };
        // Without the rule, a follow-on at the bound is refused too: a kernel that refuses within the bound.
        let refused = count > self.size.bound || (count == self.size.bound && !self.has("only_past_the_bound_is_refused"));
        if refused && !self.has("nothing_past_the_bound_is_dropped") {
            return None;
        }
        let refused = refused && self.has("past_the_bound_is_refused_and_journaled");
        let actor = match why {
            Why::Message(_) => parent.map_or(0, |p| 1 - p.actor),
            _ => parent.map_or(0, |p| p.actor),
        };
        Some(Commit { actor, why, count, refused })
    }
}

impl Model for ChainBound {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        vec![State {
            history: vec![Commit { actor: 0, why: Why::Root, count: 0, refused: false }],
            made: vec![],
            on_their_way: vec![],
            decided: vec![],
            restarts: 0,
            copies: 0,
            dropped: false,
        }]
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        if s.history.len() < self.size.commits as usize {
            for parent in 0..s.history.len() as u8 {
                if !s.history[parent as usize].refused || !self.has("a_refused_commit_makes_nothing") {
                    for next in [Next::Message, Next::TimerNow, Next::TimerLater] {
                        steps.push(Step::Make { parent, next });
                    }
                    steps.push(Step::Egress { parent, sends: true });
                    steps.push(Step::Egress { parent, sends: false });
                }
            }
        }
        for i in 0..s.on_their_way.len() {
            steps.push(Step::Decide(i));
            steps.push(Step::Copy(i));
        }
        if s.restarts < self.size.restarts {
            steps.push(Step::Restart);
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        match step {
            Step::Make { parent, next: kind } => {
                if !self.may_make(s, parent, kind) {
                    return None;
                }
                next.made.push((parent, kind));
                next.made.sort();
                next.on_their_way.push(match kind {
                    Next::Message => Why::Message(parent),
                    Next::TimerNow => Why::TimerNow(parent),
                    Next::TimerLater | Next::Call => Why::TimerLater(parent),
                });
                next.on_their_way.sort();
            }
            // Whether the egress sends a call or refuses it first is the app's and the world's.
            Step::Egress { parent, sends } => {
                if !self.may_make(s, parent, Next::Call) {
                    return None;
                }
                next.made.push((parent, Next::Call));
                next.made.sort();
                next.on_their_way.push(if sends { Why::Sent(parent) } else { Why::RefusedByEgress(parent) });
                next.on_their_way.sort();
            }
            Step::Decide(i) => {
                let why = next.on_their_way.remove(i);
                if self.has("a_second_copy_is_answered_from_the_dedup_index") && s.decided.contains(&why) {
                    return Some(next);
                }
                next.decided.push(why);
                next.decided.sort();
                match self.decide(s, why) {
                    Some(commit) => next.history.push(commit),
                    None => next.dropped = true,
                }
            }
            // At least once: a copy goes while the first has not been heard of.
            Step::Copy(i) => {
                if s.copies >= self.size.copies {
                    return None;
                }
                next.copies += 1;
                next.on_their_way.push(s.on_their_way[i]);
                next.on_their_way.sort();
            }
            Step::Restart => next.restarts += 1,
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for ChainBound {
    fn title() -> &'static str {
        "chain-bound-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size { name: size.into(), bound: 1, fan_out: 2, commits: 4, restarts: 0, copies: 0 };
        let mut chosen = match size {
            "default" => base,
            "small" => Size { commits: 3, restarts: 1, copies: 1, ..base },
            "long" => Size { bound: 2, commits: 5, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "BOUND" => chosen.bound = number,
                "FAN_OUT" => chosen.fan_out = number,
                "COMMITS" => chosen.commits = number,
                "RESTARTS" => chosen.restarts = number,
                "COPIES" => chosen.copies = number,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "two actors, size {} (BOUND {}, FAN_OUT {}, COMMITS {}, RESTARTS {}, COPIES {}){}",
            c.name,
            c.bound,
            c.fan_out,
            c.commits,
            c.restarts,
            c.copies,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
