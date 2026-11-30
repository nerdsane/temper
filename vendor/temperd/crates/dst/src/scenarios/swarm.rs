//! Each storm seed draws its own configuration: how many nodes, the ownership timeouts, the
//! clock skew and the mix of steps. Each storm has its own list of step kinds, so its
//! dispatch is exhaustive and a kind in the wrong list cannot compile into a silent no-op.
use super::Schedule;
use temperd_ownership::Timing;

/// A choice among items, each as likely as its weight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Weighted<T>(Vec<(u32, T)>);

impl<T> Default for Weighted<T> {
    fn default() -> Self {
        Self(vec![])
    }
}

impl<T> Weighted<T> {
    /// Offer `item`. A weight of zero never comes up.
    pub(super) fn add(&mut self, weight: u32, item: T) {
        if weight > 0 {
            self.0.push((weight, item));
        }
    }
    /// Stop offering what fails `keep`.
    fn retain(&mut self, keep: impl Fn(&T) -> bool) {
        self.0.retain(|(_, item)| keep(item));
    }
    /// One draw, or none when nothing is on offer.
    pub(super) fn pick(&self, rng: &mut Schedule) -> Option<&T> {
        let total: u32 = self.0.iter().map(|(weight, _)| weight).sum();
        if total == 0 {
            return None;
        }
        let mut at = u32::try_from(rng.choose(total as usize)).expect("below a u32");
        for (weight, item) in &self.0 {
            if at < *weight {
                return Some(item);
            }
            at -= weight;
        }
        unreachable!("the draw is below the total weight")
    }
}

/// How a swarm treats one kind of step.
pub trait Kind: Copy {
    /// A swarm turns it off in about a quarter of its seeds.
    fn optional(self) -> bool;
    /// A swarm multiplies its rate by 1, 2 or 4.
    fn scaled(self) -> bool;
}

/// The kinds of step `storm` draws from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StormKind {
    Io,
    Loss,
    Damage,
    Hiding,
    Client,
    Capturer,
    Timer,
    Advance,
    LeaseJump,
    Node,
    Skew,
    Handoff,
}

/// The kinds of step `exec_storm` draws from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExecKind {
    Executor,
    Io,
    Loss,
    Damage,
    Hiding,
    Receive,
    Delivered,
    Timer,
    Advance,
    LeaseJump,
    Node,
    Revive,
    Skew,
    Block,
    DiskError,
    Shutdown,
}

/// The kinds of step `messaging_storm` draws from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessagingKind {
    Executor,
    Io,
    Net,
    NetFault,
    Loss,
    Damage,
    Hiding,
    Send,
    RetryBurst,
    Timer,
    Advance,
    LeaseJump,
    Node,
    Revive,
    Skew,
    Block,
    DiskError,
    Shutdown,
}

/// The kinds of step the timer storm draws from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerKind {
    Executor,
    Io,
    Loss,
    Damage,
    Hiding,
    Receive,
    Timer,
    Wake,
    Scan,
    Advance,
    LeaseJump,
    MinuteJump,
    Node,
    Revive,
    Skew,
    Block,
    DiskError,
    Shutdown,
}

/// The kinds of step a timer storm over `Router` draws from. Wakes cross the simulated network on
/// their own, so no step carries one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WakeKind {
    Executor,
    Io,
    Net,
    NetFault,
    Loss,
    Damage,
    Hiding,
    Send,
    Timer,
    Scan,
    Advance,
    LeaseJump,
    MinuteJump,
    Node,
    Revive,
    Skew,
    Block,
    DiskError,
    Shutdown,
}

/// How often `storm` draws each kind, out of 10,000, before its swarm changes the mix. A
/// kind left out of this list is never built, and the compiler says so.
const STORM_KINDS: [(StormKind, u32); 12] = [
    (StormKind::Io, 4_400),
    (StormKind::Loss, 300),
    (StormKind::Damage, 100),
    (StormKind::Hiding, 100),
    (StormKind::Client, 2_000),
    (StormKind::Capturer, 800),
    (StormKind::Timer, 1_400),
    (StormKind::Advance, 300),
    (StormKind::LeaseJump, 12),
    (StormKind::Node, 388),
    (StormKind::Skew, 100),
    (StormKind::Handoff, 100),
];

/// The same for `exec_storm`.
const EXEC_KINDS: [(ExecKind, u32); 16] = [
    (ExecKind::Executor, 3_760),
    (ExecKind::Io, 2_900),
    (ExecKind::Loss, 100),
    (ExecKind::Damage, 100),
    (ExecKind::Hiding, 100),
    (ExecKind::Receive, 1_300),
    (ExecKind::Delivered, 400),
    (ExecKind::Timer, 700),
    (ExecKind::Advance, 100),
    (ExecKind::LeaseJump, 12),
    (ExecKind::Node, 88),
    (ExecKind::Revive, 200),
    (ExecKind::Skew, 25),
    (ExecKind::Block, 200),
    (ExecKind::DiskError, 12),
    (ExecKind::Shutdown, 3),
];

/// The same for `messaging_storm`.
const MESSAGING_KINDS: [(MessagingKind, u32); 18] = [
    (MessagingKind::Executor, 4_357),
    (MessagingKind::Io, 1_600),
    (MessagingKind::Net, 1_900),
    (MessagingKind::NetFault, 200),
    (MessagingKind::Loss, 100),
    (MessagingKind::Damage, 100),
    (MessagingKind::Hiding, 100),
    (MessagingKind::Send, 500),
    (MessagingKind::RetryBurst, 100),
    (MessagingKind::Timer, 300),
    (MessagingKind::Advance, 100),
    (MessagingKind::LeaseJump, 6),
    (MessagingKind::Node, 94),
    (MessagingKind::Revive, 300),
    (MessagingKind::Skew, 25),
    (MessagingKind::Block, 200),
    (MessagingKind::DiskError, 12),
    (MessagingKind::Shutdown, 6),
];

/// The same for the timer storm.
const TIMER_KINDS: [(TimerKind, u32); 18] = [
    (TimerKind::Executor, 3_700),
    (TimerKind::Io, 2_700),
    (TimerKind::Loss, 100),
    (TimerKind::Damage, 50),
    (TimerKind::Hiding, 50),
    (TimerKind::Receive, 1_200),
    (TimerKind::Timer, 800),
    (TimerKind::Wake, 400),
    (TimerKind::Scan, 100),
    (TimerKind::Advance, 100),
    (TimerKind::LeaseJump, 12),
    (TimerKind::MinuteJump, 6),
    (TimerKind::Node, 40),
    (TimerKind::Revive, 200),
    (TimerKind::Skew, 25),
    (TimerKind::Block, 50),
    (TimerKind::DiskError, 12),
    (TimerKind::Shutdown, 6),
];

/// The same for the timer storm over `Router`.
const WAKE_KINDS: [(WakeKind, u32); 19] = [
    (WakeKind::Executor, 3_500),
    (WakeKind::Io, 2_200),
    (WakeKind::Net, 900),
    (WakeKind::NetFault, 100),
    (WakeKind::Loss, 100),
    (WakeKind::Damage, 50),
    (WakeKind::Hiding, 50),
    (WakeKind::Send, 1_200),
    (WakeKind::Timer, 800),
    (WakeKind::Scan, 100),
    (WakeKind::Advance, 100),
    (WakeKind::LeaseJump, 12),
    (WakeKind::MinuteJump, 6),
    (WakeKind::Node, 40),
    (WakeKind::Revive, 200),
    (WakeKind::Skew, 25),
    (WakeKind::Block, 50),
    (WakeKind::DiskError, 12),
    (WakeKind::Shutdown, 6),
];

impl Kind for WakeKind {
    fn optional(self) -> bool {
        matches!(
            self,
            Self::NetFault
                | Self::Loss
                | Self::Damage
                | Self::Hiding
                | Self::LeaseJump
                | Self::MinuteJump
                | Self::Skew
                | Self::Block
                | Self::DiskError
                | Self::Shutdown
        )
    }
    fn scaled(self) -> bool {
        matches!(self, Self::Loss | Self::Node | Self::Skew | Self::NetFault)
    }
}

impl Kind for StormKind {
    fn optional(self) -> bool {
        match self {
            Self::Loss
            | Self::Damage
            | Self::Hiding
            | Self::LeaseJump
            | Self::Skew
            | Self::Handoff => true,
            Self::Io | Self::Client | Self::Capturer | Self::Timer | Self::Advance | Self::Node => {
                false
            }
        }
    }
    fn scaled(self) -> bool {
        matches!(self, Self::Loss | Self::Node | Self::Skew)
    }
}

impl Kind for ExecKind {
    fn optional(self) -> bool {
        match self {
            Self::Loss
            | Self::Damage
            | Self::Hiding
            | Self::LeaseJump
            | Self::Skew
            | Self::Block
            | Self::DiskError
            | Self::Shutdown => true,
            Self::Executor
            | Self::Io
            | Self::Receive
            | Self::Delivered
            | Self::Timer
            | Self::Advance
            | Self::Node
            | Self::Revive => false,
        }
    }
    fn scaled(self) -> bool {
        matches!(self, Self::Loss | Self::Node | Self::Skew)
    }
}

impl Kind for MessagingKind {
    fn optional(self) -> bool {
        match self {
            Self::Loss
            | Self::Damage
            | Self::Hiding
            | Self::RetryBurst
            | Self::LeaseJump
            | Self::Skew
            | Self::Block
            | Self::DiskError
            | Self::Shutdown => true,
            Self::Executor
            | Self::Io
            | Self::Net
            | Self::NetFault
            | Self::Send
            | Self::Timer
            | Self::Advance
            | Self::Node
            | Self::Revive => false,
        }
    }
    fn scaled(self) -> bool {
        matches!(self, Self::Loss | Self::Node | Self::Skew | Self::NetFault)
    }
}

impl Kind for TimerKind {
    fn optional(self) -> bool {
        match self {
            Self::Loss
            | Self::Damage
            | Self::Hiding
            | Self::LeaseJump
            | Self::MinuteJump
            | Self::Skew
            | Self::Block
            | Self::DiskError
            | Self::Shutdown => true,
            Self::Executor
            | Self::Io
            | Self::Receive
            | Self::Timer
            | Self::Wake
            | Self::Scan
            | Self::Advance
            | Self::Node
            | Self::Revive => false,
        }
    }
    fn scaled(self) -> bool {
        matches!(self, Self::Loss | Self::Node | Self::Skew)
    }
}

/// What one storm seed turns on: how many nodes, the ownership timeouts, the clock skew
/// and the mix of steps. It comes from a stream of its own, so the same seed always gets
/// the same configuration. Each seed tries a different mix, so a sweep reaches
/// combinations that one fixed mix would rarely produce: a run with only pauses can find
/// what a run full of crashes hides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Swarm<K> {
    /// The nodes that may boot. Nodes 1 and 2 always may.
    pub nodes: Vec<u64>,
    pub timing: Timing,
    /// The widest step a skew fault moves one wall clock, either way.
    pub max_skew_ms: u64,
    pub pauses: bool,
    pub crashes: bool,
    pub power_loss: bool,
    kinds: Weighted<K>,
}

impl Swarm<StormKind> {
    /// The configuration of `storm` for this seed.
    #[must_use]
    pub fn storm(seed: u64) -> Self {
        Self::draw(seed, &STORM_KINDS)
    }
}

impl Swarm<ExecKind> {
    /// The configuration of `exec_storm` for this seed.
    #[must_use]
    pub fn execution(seed: u64) -> Self {
        Self::draw(seed, &EXEC_KINDS)
    }
}

impl Swarm<MessagingKind> {
    /// The configuration of `messaging_storm` for this seed. With every fault on, few messages live
    /// long enough to cross the network, get refused and cross it again. So one storm in two turns
    /// off what kills a node, and half of those have a quiet network too, and the longer paths get
    /// reached and checked as well.
    #[must_use]
    pub fn messaging(seed: u64) -> Self {
        let mut swarm = Self::draw(seed, &MESSAGING_KINDS);
        if seed % 4 == 1 || seed % 4 == 3 {
            swarm.pauses = false;
            swarm.crashes = false;
            swarm.power_loss = false;
            swarm
                .kinds
                .retain(|k| !matches!(k, MessagingKind::LeaseJump | MessagingKind::Shutdown));
        }
        if seed % 4 == 3 {
            swarm.kinds.retain(|k| *k != MessagingKind::NetFault);
        }
        swarm
    }
}

impl Swarm<WakeKind> {
    /// The configuration of the timer storm over `Router` for this seed. As in `Swarm::messaging`,
    /// one storm in two turns off what kills a node, because with every fault on few messages live
    /// long enough to set a timer. Half of those have a quiet network too.
    #[must_use]
    pub fn wakes(seed: u64) -> Self {
        let mut swarm = Self::draw(seed, &WAKE_KINDS);
        if seed % 4 == 1 || seed % 4 == 3 {
            swarm.pauses = false;
            swarm.crashes = false;
            swarm.power_loss = false;
            swarm.kinds.retain(|k| {
                !matches!(
                    k,
                    WakeKind::LeaseJump | WakeKind::MinuteJump | WakeKind::Shutdown
                )
            });
        }
        if seed % 4 == 3 {
            swarm.kinds.retain(|k| *k != WakeKind::NetFault);
        }
        swarm
    }
}

impl Swarm<TimerKind> {
    /// The configuration of the timer storm for this seed.
    #[must_use]
    pub fn timers(seed: u64) -> Self {
        Self::draw(seed, &TIMER_KINDS)
    }
}

impl<K: Kind> Swarm<K> {
    /// One seed's configuration, over these kinds of step and how often each is drawn.
    #[must_use]
    pub fn draw(seed: u64, base: &[(K, u32)]) -> Self {
        let mut r = Schedule::stream(seed, "swarm");
        let pick = |r: &mut Schedule, options: &[u64]| options[r.choose(options.len())];
        let on = |r: &mut Schedule| r.choose(4) != 0;
        // Production's lease is 10 s. Short leases put skew and pauses near a whole lease.
        let lease_ms = pick(&mut r, &[3_000, 10_000, 10_000, 20_000]);
        let timing = Timing {
            lease_ms,
            renew_ms: lease_ms * 33 / 100,
            request_ms: (lease_ms / pick(&mut r, &[20, 5, 3])).max(100),
            retry_ms: pick(&mut r, &[50, 250, 1_000]),
        };
        let count = pick(&mut r, &[2, 3, 3, 4]);
        let max_skew_ms = pick(&mut r, &[1_000, 8_000, 2 * lease_ms]);
        let pauses = on(&mut r);
        let crashes = on(&mut r);
        let power_loss = on(&mut r);
        let mut kinds = Weighted::default();
        for &(kind, weight) in base {
            let weight = if kind.optional() && !on(&mut r) {
                0
            } else if kind.scaled() {
                weight * u32::try_from(pick(&mut r, &[1, 2, 4])).expect("small")
            } else {
                weight
            };
            kinds.add(weight, kind);
        }
        Self {
            nodes: (1..=count).collect(),
            timing,
            max_skew_ms,
            pauses,
            crashes,
            power_loss,
            kinds,
        }
    }
    /// Stop offering the kinds `keep` refuses.
    pub fn retain_kinds(&mut self, keep: impl Fn(&K) -> bool) {
        self.kinds.retain(keep);
    }
    /// The kind of the next step.
    pub fn kind(&self, r: &mut Schedule) -> K {
        *self
            .kinds
            .pick(r)
            .expect("every swarm keeps the kinds it cannot turn off")
    }
}
