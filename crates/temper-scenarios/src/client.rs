//! How a scenario's world asks a node, as a client does (Sesh, decision 164 (h)).
//!
//! [`Tries`] are one caller's tries of one request under its key at a node's front, taken a turn at a time by whoever
//! drives the run, so several callers' tries go on at once and none of them owns the run while it waits. A first try
//! goes to the node [`To`] names if it takes work, each next one to the next node round that does, after the waits a
//! node's messaging waits between goes, for as long as a node promises its caller of an ask: temperd's `Node::ask`, as
//! temper-sim states it (`ASK_WITHIN_MS`, which checks/46-ask-limits-are-the-nodes holds to the runtime's). Whether
//! what a try heard may be asked again is for its driver to say, as its caller hears it. [`send_now`] makes one try at one
//! node by the request's [`Way`] in: through the node's request handler, which `Sim::call` runs as production's `intercept` runs
//! before a node's messaging, or by the node's own send, `Sim::send`. What a request asks is the kernel's to say
//! ([`Asks::of`]), not this module's.
//!
//! The scenarios that asked through this module's blocking `ask`, its waits and its own rule for asking again were
//! retired by decision 204 (a), and those went with them.
use temper_kernel::MakesMachine;
pub use temper_kernel::asks::Asks;
use temper_sim::{ASK_WITHIN_MS, Event, Failure, NodeView, Scenario, Sim, World};

/// How long a node's messaging waits before it sends again what could not go, a client waiting so long after its first
/// try: temperd's messaging `Config::default`'s `first_delay_ms` (`vendor/temperd/crates/messaging/src/lib.rs`), which
/// v2 does not change (decision 169), so it is stated again here and checks/46-client-waits-are-the-messagings holds
/// the two the same.
const FIRST_DELAY_MS: u64 = 100;
/// The longest that wait grows to, doubling each time: the same `Config`'s `most_delay_ms`, held the same by that check.
const MOST_DELAY_MS: u64 = 2_000;

/// How a request goes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Through a node's request handler, as a request from outside goes: it lists an unloaded actor's files before anything
    /// claims it.
    Intercept,
    /// Straight to its actor, as a node's shell sends once its request handler has let a request through.
    Shell,
}

/// Which node a client sends to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    /// The first node the world lists that takes work.
    Any,
    /// This node if it takes work, or else the first that does.
    Prefer(u64),
}

/// One ask, as its client sends it.
#[derive(Clone, Copy, Debug)]
pub struct Ask<'a> {
    pub way: Way,
    pub actor: &'a str,
    pub body: &'a [u8],
}

/// What came of an ask.
#[derive(Clone, Debug)]
pub struct Asked {
    /// How its last try ended, if anything was heard of it.
    pub ended: Option<Event>,
    /// For an ask at a node's front, the status its caller was told, if it was told anything but that the node could
    /// not answer (a 503): a refusal before its shell asked its record (a 401 for a caller with no credential, say) has
    /// this and no `ended`.
    pub told: Option<u16>,
}

/// A caller's tries of one request under its key at a node's front, by this module's rule for a write under a key: its
/// first try to the node `to` names if that node takes work, each next one to the next node round that does, after the
/// waits a node's messaging waits between goes (`FIRST_DELAY_MS`, doubling up to `MOST_DELAY_MS`), with the same key,
/// for as long as a node promises its caller of an ask (`ASK_WITHIN_MS` from the first try). It tries again only while what the last try heard may be asked again, as an
/// HTTP caller hears a `503` from a front whose ask may have run. What it gives is the last try's answer, or none if no
/// node took work in all that time.
///
/// It is a caller's turns, one at a time, for whoever drives the run to take: several callers' tries go on at once at
/// the nodes' fronts, each try a request in flight there, so none of them owns the run while it waits. Each turn says
/// whether the caller waits on the run's next transition, makes a try at a node, is awaiting a try's answer, or is over;
/// the driver tells it each transition the run took (`stepped`) and each try's answer (`heard`).
#[derive(Debug)]
pub struct Tries<A> {
    to: To,
    asking_until: u64,
    delay_ms: u64,
    tried: Option<u64>,
    last: Option<A>,
    now: Phase,
}

/// Where a caller's tries are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Waiting for a node that takes work, for as long as a node promises its caller: `stuck` once a transition the run
    /// was asked for took no step, as a schedule with nothing more to do takes none.
    Seeking { stuck: bool },
    /// A try is out, at the node it names.
    Trying,
    /// Waiting out the delay before the next try, until the run's clock reaches `until_ms`, from `from_ms`.
    Waiting { until_ms: u64, from_ms: u64, stuck: bool },
    /// Over, its last try's answer given.
    Over,
}

/// What a caller does now.
#[derive(Debug, PartialEq, Eq)]
pub enum Turn<A> {
    /// It waits on the run's next transition.
    Step,
    /// It makes a try at this node, now.
    Try(u64),
    /// Its try is out, and its answer not yet heard.
    Trying,
    /// It is over: its last try's answer, or none if no node took work in all that time.
    Over(Option<A>),
}

impl<A> Tries<A> {
    /// A caller's tries, begun at this moment of the run's clock.
    #[must_use]
    pub const fn new(to: To, now_ms: u64) -> Self {
        Self {
            to,
            asking_until: now_ms.saturating_add(ASK_WITHIN_MS),
            delay_ms: FIRST_DELAY_MS,
            tried: None,
            last: None,
            now: Phase::Seeking { stuck: false },
        }
    }

    /// What the caller does now, the world as it stands.
    pub fn turn(&mut self, world: &World<'_>) -> Turn<A> {
        loop {
            let now_ms = world.elapsed_ms();
            match self.now {
                Phase::Seeking { stuck } => {
                    let node = next_node(world, self.to, self.tried);
                    if node.is_none() && now_ms < self.asking_until && !stuck {
                        return Turn::Step;
                    }
                    // Past a node's ask time a caller sends nothing more.
                    let Some(node) = node.filter(|_| now_ms < self.asking_until) else {
                        self.now = Phase::Over;
                        return Turn::Over(self.last.take());
                    };
                    self.tried = Some(node);
                    self.now = Phase::Trying;
                    return Turn::Try(node);
                }
                Phase::Trying => return Turn::Trying,
                Phase::Waiting {
                    until_ms,
                    from_ms,
                    stuck,
                } => {
                    if now_ms < until_ms && !stuck {
                        return Turn::Step;
                    }
                    // A schedule with nothing more to do lets no time pass, and a try then only asks into the same
                    // moment.
                    if now_ms == from_ms {
                        self.now = Phase::Over;
                        return Turn::Over(self.last.take());
                    }
                    self.now = Phase::Seeking { stuck: false };
                }
                Phase::Over => return Turn::Over(self.last.take()),
            }
        }
    }

    /// The run took the transition this caller waited on, or took none (`moved` false), having nothing more to do.
    pub const fn stepped(&mut self, moved: bool) {
        match &mut self.now {
            Phase::Seeking { stuck } | Phase::Waiting { stuck, .. } => *stuck = *stuck || !moved,
            Phase::Trying | Phase::Over => {}
        }
    }

    /// What its try heard, at this moment of the run's clock, and whether that may be asked again.
    pub fn heard(&mut self, heard: A, again: bool, now_ms: u64) {
        self.last = Some(heard);
        self.tried_again(again, now_ms);
    }

    /// Its try heard nothing, at this moment of the run's clock: the node's process ended while it was out, as a dropped
    /// connection tells its caller nothing. It may be asked again.
    pub fn heard_nothing(&mut self, now_ms: u64) {
        self.tried_again(true, now_ms);
    }

    /// The next try, after the delay, if this may be asked again and a node still promises its caller.
    fn tried_again(&mut self, again: bool, now_ms: u64) {
        if !again || now_ms >= self.asking_until {
            self.now = Phase::Over;
            return;
        }
        let again_ms = now_ms.saturating_add(self.delay_ms).min(self.asking_until);
        self.delay_ms = self.delay_ms.saturating_mul(2).min(MOST_DELAY_MS);
        self.now = Phase::Waiting {
            until_ms: again_ms,
            from_ms: now_ms,
            stuck: false,
        };
    }
}

/// One try of exactly this node, sent now, and nothing waited for: what comes of it comes under what runs next, as a
/// script that means to see it says. Says the try's call id, which its end carries (`Event::Answered`'s `call`): two
/// shells asking one actor the same bytes are told apart by it, not by what they asked.
pub fn send_now<M: MakesMachine>(
    sim: &mut Sim<M>,
    checks: &mut impl Scenario,
    node: u64,
    ask: Ask<'_>,
) -> Result<u64, Failure> {
    match ask.way {
        Way::Intercept => sim.call(node, ask.actor, ask.body, checks),
        Way::Shell => sim.send(node, ask.actor, ask.body, checks),
    }
}

/// The node a try goes to: for a first try, the one `to` names if it takes work, or else the first node the world lists
/// that does; after one, the next node round that does.
fn next_node(world: &World<'_>, to: To, tried: Option<u64>) -> Option<u64> {
    let nodes = world.nodes();
    let taking = || {
        nodes
            .iter()
            .filter(|node| node.admitting() && !node.stalled())
            .map(NodeView::id)
    };
    match (tried, to) {
        (None, To::Prefer(node)) => taking().find(|one| *one == node).or_else(|| taking().next()),
        (None, To::Any) => taking().next(),
        (Some(tried), _) => taking().filter(|node| *node > tried).min().or_else(|| taking().min()),
    }
}
