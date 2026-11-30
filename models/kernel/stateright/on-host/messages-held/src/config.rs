//! Section 2 of the protocol and the app of 3.1: the constants a check runs under, the named
//! design choices, and the named sizes. README.md, "Sizes", says what each size is.

pub type Node = u8;
pub type Time = i16; // true time, clocks and record times
pub type Position = u8; // a position in an actor's log
pub type Epoch = u8;
pub type Version = u8; // a control position: how many changes of c are adopted
pub type ClientKey = u8; // client key k, as its index in the workload

/// A message's id (3.2, R-13): a digest of the sending actor, the commit's key, the commit's
/// position in that actor's log and the step. Every Send is on b and one commit stores one
/// message, so the key and the position stand for the digest. Every copy and resend of a commit
/// fills one position, so it keeps its id, and a key that commits again gets a new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MessageId {
    pub key: ClientKey,
    pub commit_position: Position,
}

// ------------------------------------------------------------ named choices (2.2)

macro_rules! choice {
    ($(#[$doc:meta])* $ty:ident, $name:literal, $v2:ident, $other:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
        pub enum $ty { #[default] $v2, $other }
        impl $ty {
            pub const NAME: &'static str = $name;
            pub fn parse(v: &str) -> Option<Self> {
                match v { stringify!($v2) => Some($ty::$v2), stringify!($other) => Some($ty::$other), _ => None }
            }
            pub fn is_v2(self) -> bool { self == $ty::$v2 }
        }
    };
}

choice!(
    /// FENCE: AtAppend | RecheckOwnerBeforeReply (DIFF-03). The host fences at the reply, so the
    /// second value is the main case of this model: the sizes named reply-* run it.
    Fence, "FENCE", AtAppend, RecheckOwnerBeforeReply
);
choice!(
    /// A reading of FENCE's second value, not a choice of 2.2: what G-RECHECK covers.
    /// EveryReplyAndSend is the row's "answers, replies or sends anything", which the host does.
    /// CommittedRecordsOnly is 4.9's Recheck step alone: `confirmed` is rechecked, while 4.3's Deliver
    /// and its repeat answer are as written, with no test of the epoch (F-M9, F-M10).
    ReplyCheck, "REPLY_CHECK", EveryReplyAndSend, CommittedRecordsOnly
);
choice!(
    /// MSG_SEND: KernelRedeliversFromCommit | AtMostOnce (DIFF-12)
    MsgSend, "MSG_SEND", KernelRedeliversFromCommit, AtMostOnce
);
choice!(
    /// MSG_ORDER: SenderLogOrder | Unordered (DIFF-13)
    MsgOrder, "MSG_ORDER", SenderLogOrder, Unordered
);
choice!(
    /// DEDUP_MEMORY: WindowWithResendBound | KeptForever (DIFF-14)
    DedupMemory, "DEDUP_MEMORY", WindowWithResendBound, KeptForever
);
choice!(
    /// REJECTION: AlwaysJournaled | DroppedIfUndeclared (DIFF-15)
    Rejection, "REJECTION", AlwaysJournaled, DroppedIfUndeclared
);
choice!(
    /// MSG_REFUSAL: RefusalCommitted | AppliedIdsOnly (needs a new row in the differences list)
    MsgRefusal, "MSG_REFUSAL", RefusalCommitted, AppliedIdsOnly
);
choice!(
    /// CHANGE_TAKES_EFFECT: BarrierBeforeAnswer | WithinPollPeriod (DIFF-25)
    ChangeTakesEffect, "CHANGE_TAKES_EFFECT", BarrierBeforeAnswer, WithinPollPeriod
);
choice!(
    /// TAKEOVER: WhenOwnerLost | WhenNextNeeded (DIFF-28)
    Takeover, "TAKEOVER", WhenOwnerLost, WhenNextNeeded
);

/// LOG_DESIGN: PerNodeLogSealed | ZoneFollowers | Raft
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum LogDesign { #[default] PerNodeLogSealed, ZoneFollowers, Raft }

/// Not a choice of 2.2: where a repeat's answer reads its decision. 3.2 keeps it in the index
/// entry (R-12). FromRecord is the text before R-12, kept as the run that shows why (F-M3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum RepeatAnswer { #[default] FromIndexEntry, FromRecord }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    pub fence: Fence,
    pub reply_check: ReplyCheck,
    pub msg_send: MsgSend,
    pub msg_order: MsgOrder,
    pub dedup_memory: DedupMemory,
    pub rejection: Rejection,
    pub msg_refusal: MsgRefusal,
    pub change_takes_effect: ChangeTakesEffect,
    pub takeover: Takeover,
    pub log_design: LogDesign,
    pub repeat_answer: RepeatAnswer,
}

// ------------------------------------------------------------ the app (3.1)

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Actor { B, G, O }

/// Every Send of the workload is on b.
pub const SENDER: Actor = Actor::B;

/// One client operation of the workload, one per client key k (its index).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Work {
    SendC,   // Send(C, Arm(C, 1)) on b: a message to g, rejection path Bounced
    SendO,   // Send(O, Ping) on b: a message to the other app's o, no rejection path
    SendB,   // Send(B, Arm(B, 1)) on b: an intent from b to b itself, no rejection path
    Spawn,   // Spawn(1) on P: creates C, at g
    CreateB, // Create(B), at b
}

impl Work {
    pub fn actor(self) -> Actor {
        if self == Work::Spawn { Actor::G } else { Actor::B }
    }
    /// The receiver of the message a Send stores.
    pub fn receiver(self) -> Option<Actor> {
        match self { Work::SendC => Some(Actor::G), Work::SendO => Some(Actor::O), Work::SendB => Some(Actor::B), _ => None }
    }
}

// ------------------------------------------------------------ constants (2.1)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckKind { Safety, Quiescence, Fair }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickTo {
    AsWritten,      // 2.1: the first bound, and further while a pending message needs EndUnknown's wait
    FirstBoundOnly, // MAX_TIME + max(LEASE, MSG_BOUND) + 4 * SKEW alone, LEASE taken as 1 (F-M2's text)
}

#[derive(Clone, Debug)]
pub struct Config {
    pub size_name: String,
    pub nodes: u8,
    pub workload: Vec<Work>, // client key k is workload[k]
    pub has_change: bool,    // a Change on c (CHANGES 1)
    pub skew: Time,
    pub window: Option<Time>,
    pub message_bound: Option<Time>, // MSG_BOUND
    pub poll_period: Time,
    pub max_time: Time,
    pub tick_to: TickTo,
    pub max_crashes: u8,
    pub max_steals: u8,
    pub max_drops: u8,
    pub max_skews: u8,
    pub max_deploys: u8,
    pub snapshots: bool,
    pub start_held: bool,
    pub witness_ghost_in_identity: bool, // WITNESS=exact: witness ghost in state identity
    pub real_epochs_in_identity: bool, // WITNESS=epochs: the actual epoch counts in state identity (W-E4)
    /// G-RECHECK and G-POS by name (plant round 2's MF-2): each is one function in steps.rs that its
    /// step reads, and so do the search's merges that rest on it (R11, R13, R15, R18 in search.rs).
    /// `--set G_RECHECK=out` or `--set G_POS=out` takes the rule out, and those merges with it.
    pub g_recheck: bool,
    pub g_pos: bool,
    /// A search bound, none at every named size: no area takes a part past this many records. With
    /// G-POS in, an area holds each position once, so a bound above what a size can commit cuts
    /// nothing; with it out a part lands again and again, and only this bounds the area.
    pub max_area: Option<u8>,
    pub choices: Choices,
    pub check: CheckKind,
}

impl Config {
    pub fn actors_in_workload(&self) -> Vec<Actor> {
        let mut actors = vec![Actor::B];
        if self.workload.iter().any(|work| work.actor() == Actor::G || work.receiver() == Some(Actor::G)) {
            actors.push(Actor::G);
        }
        if self.workload.contains(&Work::SendO) {
            actors.push(Actor::O);
        }
        actors
    }
    /// The client keys whose operation is a Send.
    pub fn send_keys(&self) -> Vec<ClientKey> {
        (0..self.workload.len() as u8).filter(|&key| self.workload[key as usize].receiver().is_some()).collect()
    }
    pub fn receiver_of(&self, id: MessageId) -> Actor {
        self.workload[id.key as usize].receiver().expect("a message id names a Send")
    }
    /// The message declares the rejection path Bounced.
    pub fn declares_bounced(&self, id: MessageId) -> bool {
        self.workload[id.key as usize] == Work::SendC
    }
    /// FENCE's second value: the store takes any epoch's write, and a holder rechecks before replying.
    pub fn holder_rechecks_before_reply(&self) -> bool {
        !self.choices.fence.is_v2()
    }
    /// G-RECHECK also covers Deliver and the repeat answer (REPLY_CHECK's first value).
    pub fn every_reply_and_send_rechecks(&self) -> bool {
        self.holder_rechecks_before_reply() && self.choices.reply_check.is_v2()
    }
    /// Under FENCE's first value the log designs differ in the fence's scope (4.9). Under its
    /// second value the store fences nothing, so LOG_DESIGN does not apply.
    pub fn log_design_applies(&self, design: LogDesign) -> bool {
        !self.holder_rechecks_before_reply() && self.choices.log_design == design
    }
    pub fn kernel_redelivers(&self) -> bool {
        self.choices.msg_send == MsgSend::KernelRedeliversFromCommit
    }
    pub fn at_most_once(&self) -> bool {
        self.choices.msg_send == MsgSend::AtMostOnce
    }
    pub fn barrier_before_answer(&self) -> bool {
        self.choices.change_takes_effect == ChangeTakesEffect::BarrierBeforeAnswer
    }
    pub fn within_poll_period(&self) -> bool {
        self.choices.change_takes_effect == ChangeTakesEffect::WithinPollPeriod
    }
    /// Clocks and record times are read only by WINDOW, MSG_BOUND, AtMostOnce's resend
    /// armings and WithinPollPeriod's polls (R14).
    pub fn reads_clocks(&self) -> bool {
        self.window.is_some() || self.message_bound.is_some() || self.at_most_once() || self.within_poll_period()
    }
    /// Some key can commit a second time after its window (R14). Requests come only while
    /// now <= MAX_TIME (2.1), so on a clock at most MAX_TIME + SKEW, and a record's at is at
    /// least -SKEW (3.7, 4.8): a client key expires before requests stop only if WINDOW <=
    /// MAX_TIME + 2 * SKEW. recoverTail stages a found client part only under Request's rule
    /// (4.9), and an outcome only for a pending message (3.2 valid), which a second commit of
    /// its Send needs.
    pub fn key_can_commit_again(&self) -> bool {
        self.window.is_some_and(|window| window <= self.max_time + 2 * self.skew)
    }
}

/// The model: its constants, and the actors they bring in.
pub struct MessagesModel {
    pub config: Config,
    pub actors: Vec<Actor>,
    pub receivers: Vec<Actor>, // the actors snapshots and compaction run on (R9)
}

impl MessagesModel {
    pub fn new(config: Config) -> Self {
        let actors = config.actors_in_workload();
        let mut receivers = vec![];
        for actor in config.send_keys().into_iter().filter_map(|key| config.workload[key as usize].receiver()) {
            if !receivers.contains(&actor) {
                receivers.push(actor);
            }
        }
        MessagesModel { config, actors, receivers }
    }
}

// ------------------------------------------------------------ the named sizes (README, "Sizes")

fn parse_workload(value: &str) -> Result<Vec<Work>, String> {
    value
        .split(',')
        .map(|name| match name.trim() {
            "SendC" => Ok(Work::SendC),
            "SendO" => Ok(Work::SendO),
            "SendB" => Ok(Work::SendB),
            "Spawn" => Ok(Work::Spawn),
            "CreateB" => Ok(Work::CreateB),
            other => Err(format!("unknown workload op {other}")),
        })
        .collect()
}

/// A size by its name. `reply-<size>` is <size> with the fence at the reply (FENCE's second
/// value, which needs NEW_OWNER_SNAPSHOT = BeforeFirstReply), the host's way and the main case.
pub fn named_size(name: &str) -> Result<Config, String> {
    let (base_name, fence) = match name.strip_prefix("reply-") {
        Some(base_name) => (base_name, Fence::RecheckOwnerBeforeReply),
        None => (name, Fence::AtAppend),
    };
    let mut config = Config {
        size_name: name.into(),
        nodes: 2,
        workload: vec![Work::SendC, Work::SendC],
        has_change: true,
        skew: 0,
        window: None,
        message_bound: None,
        poll_period: 1,
        max_time: 2,
        tick_to: TickTo::AsWritten,
        max_crashes: 1,
        max_steals: 1,
        max_drops: 1,
        max_skews: 0,
        max_deploys: 0,
        snapshots: false,
        start_held: false,
        witness_ghost_in_identity: false,
        real_epochs_in_identity: false,
        g_recheck: true,
        g_pos: true,
        max_area: None,
        choices: Choices { fence, ..Choices::default() },
        check: CheckKind::Safety,
    };
    let window_constants = |config: &mut Config| {
        config.skew = 1;
        config.window = Some(6);
        config.message_bound = Some(3);
        config.max_skews = 1;
    };
    // Every size past the slice starts with n1 Holder of every actor (4.10's cut).
    match base_name {
        "slice" => {} // 4.10's MSG slice at its own size
        "w0" => window_constants(&mut config), // the slice for MSG's window check (4.10)
        "snap" => config.snapshots = true,
        "s1" => {
            config.workload.push(Work::Spawn);
            config.start_held = true;
        }
        "w1" => {
            config.workload.push(Work::Spawn);
            config.start_held = true;
            window_constants(&mut config);
        }
        "o1" => {
            config.workload = vec![Work::SendC, Work::SendO, Work::Spawn];
            config.max_deploys = 1;
            config.start_held = true;
            window_constants(&mut config);
        }
        "o0" => {
            config.workload = vec![Work::SendC, Work::SendO, Work::Spawn];
            config.max_deploys = 1;
            config.start_held = true;
        }
        "m3" => {
            config.workload = vec![Work::SendC, Work::SendC, Work::SendO, Work::Spawn];
            config.max_deploys = 1;
            config.start_held = true;
        }
        "self" => {
            config.workload = vec![Work::CreateB, Work::SendB, Work::SendC];
            config.start_held = true;
        }
        "c3" => {
            config.workload = vec![Work::SendC, Work::SendC, Work::SendC];
            config.start_held = true;
            (config.max_crashes, config.max_steals, config.max_drops) = (0, 0, 0);
        }
        "w0m1" => {
            window_constants(&mut config);
            config.workload = vec![Work::SendC];
            (config.max_crashes, config.max_steals) = (0, 0);
        }
        "n3" => {
            config.nodes = 3;
            config.workload.push(Work::Spawn);
            config.start_held = true;
        }
        "e4" => {
            config.workload.push(Work::Spawn);
            config.max_steals = 2;
            config.start_held = true;
            config.real_epochs_in_identity = true; // W-E4 needs the actual epoch counts in state identity
        }
        "full" => {
            config.nodes = 3;
            config.workload = vec![Work::SendC, Work::SendC, Work::SendO, Work::Spawn];
            config.max_steals = 2;
            config.max_drops = 2;
            config.max_deploys = 1;
            config.snapshots = true;
            window_constants(&mut config);
        }
        _ => return Err(format!("unknown size {name}")),
    }
    Ok(config)
}

/// One `--set NAME=Value`.
pub fn apply_set(config: &mut Config, name_and_value: &str) -> Result<(), String> {
    let (name, value) = name_and_value.split_once('=').ok_or(format!("--set {name_and_value}: want NAME=Value"))?;
    let number = || value.parse::<Time>().map_err(|e| format!("{name}: {e}"));
    let number_or_none = || if value == "none" { Ok(None) } else { number().map(Some) };
    let unknown_value = || format!("{name}: unknown value {value}");
    let choices = &mut config.choices;
    match name {
        "NODES" => config.nodes = number()? as u8,
        "WORK" => config.workload = parse_workload(value)?,
        "CHANGE" => config.has_change = value == "1",
        "SKEW" => config.skew = number()?,
        "WINDOW" => config.window = number_or_none()?,
        "MSG_BOUND" => config.message_bound = number_or_none()?,
        "POLL" => config.poll_period = number()?,
        "MAX_TIME" => config.max_time = number()?,
        "TICK_TO" => {
            config.tick_to = match value {
                "as-written" => TickTo::AsWritten,
                "first-bound" => TickTo::FirstBoundOnly,
                _ => return Err(unknown_value()),
            }
        }
        "MAX_CRASHES" => config.max_crashes = number()? as u8,
        "MAX_STEALS" => config.max_steals = number()? as u8,
        "MAX_DROPS" => config.max_drops = number()? as u8,
        "MAX_SKEWS" => config.max_skews = number()? as u8,
        "MAX_DEPLOYS" => config.max_deploys = number()? as u8,
        "SNAPSHOTS" => config.snapshots = value == "1",
        "START" => config.start_held = value == "held",
        "WITNESS" => {
            (config.witness_ghost_in_identity, config.real_epochs_in_identity) =
                (value == "exact", value == "epochs" || (value != "merged" && config.real_epochs_in_identity))
        }
        "G_RECHECK" | "G_POS" => {
            let kept = match value {
                "in" => true,
                "out" => false,
                _ => return Err(unknown_value()),
            };
            if name == "G_RECHECK" { config.g_recheck = kept } else { config.g_pos = kept }
        }
        "MAX_AREA" => config.max_area = number_or_none()?.map(|records| records as u8),
        "FENCE" => choices.fence = Fence::parse(value).ok_or_else(unknown_value)?,
        "REPLY_CHECK" => choices.reply_check = ReplyCheck::parse(value).ok_or_else(unknown_value)?,
        "MSG_SEND" => choices.msg_send = MsgSend::parse(value).ok_or_else(unknown_value)?,
        "MSG_ORDER" => choices.msg_order = MsgOrder::parse(value).ok_or_else(unknown_value)?,
        "DEDUP_MEMORY" => choices.dedup_memory = DedupMemory::parse(value).ok_or_else(unknown_value)?,
        "REJECTION" => choices.rejection = Rejection::parse(value).ok_or_else(unknown_value)?,
        "MSG_REFUSAL" => choices.msg_refusal = MsgRefusal::parse(value).ok_or_else(unknown_value)?,
        "CHANGE_TAKES_EFFECT" => choices.change_takes_effect = ChangeTakesEffect::parse(value).ok_or_else(unknown_value)?,
        "TAKEOVER" => choices.takeover = Takeover::parse(value).ok_or_else(unknown_value)?,
        "LOG_DESIGN" => {
            choices.log_design = match value {
                "PerNodeLogSealed" => LogDesign::PerNodeLogSealed,
                "ZoneFollowers" => LogDesign::ZoneFollowers,
                "Raft" => LogDesign::Raft,
                _ => return Err(unknown_value()),
            }
        }
        "REPEAT_ANSWER" => {
            choices.repeat_answer = match value {
                "FromIndexEntry" => RepeatAnswer::FromIndexEntry,
                "FromRecord" => RepeatAnswer::FromRecord,
                _ => return Err(unknown_value()),
            }
        }
        _ => return Err(format!("unknown --set name {name}")),
    }
    Ok(())
}
