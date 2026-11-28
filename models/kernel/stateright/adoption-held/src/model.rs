//! One app on one node: how `temper-serve` adopts its deploys and answers them, step by step as the code takes them.
//!
//! What it states is the code at adopt-fix's head, with the fixes it made to main 2a48059b22 (the `held` part of this
//! model's name), each removable. `--set AT_MAIN=1` takes them all out, and then each step is main's:
//!
//! - Handlers write the node's board as they run (`HandlerTxn::tell_node`, crates/temper-host/src/lib.rs:525). The control
//!   actor writes a Wants row naming its head on every request while the board's pointer row is behind it
//!   (`run_control`, crates/temper-kernel/src/control.rs:2487), and an ask for a deploy's answer writes a Counts row while the
//!   barrier row is behind the deploy (`answer_of`, control.rs:2238-2260).
//! - A turn (`keep_the_pointers`, crates/temper-serve/src/bin/temper-serve.rs:806-848, over `PointerTurns`,
//!   crates/temper-host/src/pointers.rs:559-590) reads the board once, decides in `Pointers::turn` (pointers.rs:319-363), and
//!   then does its work one item at a time: puts, takes rows off by key (`NodeBoard::remove`,
//!   vendor/temperd/crates/execution/src/actor.rs:144), loads, and the ask for the pointer, which `Node::ask` holds the turn's
//!   thread for until it ends (vendor/temperd/crates/runtime/src/node.rs:590-621). Handlers go on writing the board between
//!   the read and the work: that is `Turn` and then `Work` here, with every other step free to come between.
//! - An ask that comes back with no reply, a reply of another kind, or after `Node::ask`'s 65 s, is heard as nothing, and only
//!   sets a retry `POINTER_ASK_AGAIN` (1 s) later (pointers.rs:377-381). `Tick` is that second passing.
//! - The older life is looked at on a turn that takes a Counts row, and only then (pointers.rs:340, :400-417). The answer
//!   waits for it, for the drain and for the row's move (pointers.rs:489-506).
//! - A restart is a new life: an empty board and new `Pointers`, and each actor an owner record names is an older life's.
//! - An actor an older life names starts on this life only on a load the node handed out (`Starts` needs one pending), and
//!   the runtime may turn a load away (`Work(NeverRan)` on a `Load`), so the next look must load it again.
//!
//! What it leaves out: status waits (`waited:` rows), the background pass, more than one app or node, a store read that says
//! nothing of an actor's standing (it reads as `Older`, which only loads it again), an actor whose start never ends, a member
//! started by a request of its own (which only settles sooner), and how many reads a look makes: the code reads at most
//! `OLDER_LIFE_READS_PER_TURN` a turn, more than any size here names, and `models/adoption-tie`'s `long-look` holds it to
//! that. Time is only the retry's wait. Actor 0 is the app's control actor.

use small::{Rule, Small};
use stateright::{Model, Property};

/// The most actors any size has, the control actor among them.
pub const MAX_ACTORS: usize = 3;

/// How an actor stands in the bucket as this life reads it (`temperd_execution::facts::standing`, facts.rs:169-195).
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Standing {
    /// No owner record names a holder.
    Clean,
    /// A holder other than this life is named: an older life's, or this life's let go of.
    Older,
    /// This life holds it, and its first snapshot is on its way: it is starting.
    Claimed,
    /// This life holds it, and its first snapshot is stored.
    Stored,
}

/// One item of a turn's work, in the order the turn gave it.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Work {
    PutPointer(u8),
    PutBarrier(u8),
    Load(u8),
    RemoveCounts,
    /// The Wants row's key is taken off; the turn read this position in it.
    RemoveWants { read: u8 },
    /// The ask for the pointer, with what the node wanted when it began (`Asked::Pointer`'s `wanted`).
    Ask { wanted: Option<u8> },
}

/// How a work item ended. Only an ask can end other than `Done`.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Ended {
    /// It was done; an ask came back with the control actor's pointer.
    Done,
    /// The ask never reached a handler (`Asked::NeverRan`): nothing ran, nothing was told.
    NeverRan,
    /// The control actor ran it and told the board, but the reply was lost, of another kind, or later than `Node::ask`'s
    /// 65 s (`Asked::MayHaveRun`, `HandlerFailed`, or a reply other than `ControlReply::Pointer`).
    NoReply,
}

/// What a turn hears of the ask its last turn made.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Reply {
    pub wanted: Option<u8>,
    pub heard: Option<u8>,
}

/// The node's board, one life's: the rows this model's steps read and write.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct Board {
    pub wants: Option<u8>,
    pub counts: bool,
    pub pointer: Option<u8>,
    pub barrier: Option<u8>,
}

/// One life of the node's `Pointers` for the app (`OnNode`, pointers.rs:291-309) and its `PointerTurns`.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Node {
    pub adopted: Option<u8>,
    pub wants: Option<u8>,
    /// A failed ask's retry is not due yet (`now < ask_again_ms`).
    pub retry_armed: bool,
    /// A handler open from before a swap (`older` not empty).
    pub older: bool,
    pub drain_unread: bool,
    pub settled: bool,
    /// A Counts row was taken in this life, so the older life is looked at until it settles (`answer_asked`).
    pub answer_asked: bool,
    /// A look at the older life is not due yet (`now < look_again_ms`).
    pub look_armed: bool,
    /// A listing was taken whole (`older_life` is `Some`), and of the actors it named these are left (bits), not yet
    /// seen `Clean` or `Stored`.
    pub listed: bool,
    pub left: u8,
    /// The actors this life has loaded (bits), which only the code before 2f70f8ad1e read: it loaded each once.
    pub loaded: u8,
    pub passed: Option<u8>,
    pub reply: Option<Reply>,
    pub work: Vec<Work>,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    /// The control log's latest deploy: what a pointer read names.
    pub head: u8,
    pub life: u8,
    pub board: Board,
    pub node: Node,
    pub actors: Vec<Standing>,
    /// Named by an older life when this life began.
    pub older_named: Vec<bool>,
    /// This life has stored a first snapshot of it.
    pub stored_once: Vec<bool>,
    /// A load of it was handed to the runtime and has not started it yet.
    pub pending: Vec<bool>,
    /// A handler is open on actor 1, with this id.
    pub handler: Option<u8>,
    /// The row the open handler began under.
    pub handler_row: Option<u8>,
    /// The latest deploy whose answer was asked in this life.
    pub asked: Option<u8>,
    /// The latest position a Wants row named in this life: what this life has heard it must adopt.
    pub told: Option<u8>,
    // What each bounded step has used.
    pub deploys: u8,
    pub asks: u8,
    pub requests: u8,
    pub faults: u8,
    pub listing_faults: u8,
    pub restarts: u8,
    pub stops: u8,
    pub handlers: u8,
    // Ghosts, which no step reads.
    pub row_went_back: bool,
    pub answered_unsettled: bool,
    pub answered_over_drain: bool,
    /// A turn read the store for the older life and then asked for or moved the row.
    pub looked_before_a_swap: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Step {
    /// A turn reads the board and decides; with `listing_fails`, the bucket's listing of the app's actors fails in it.
    Turn { listing_fails: bool },
    /// The turn's next work item.
    Work(Ended),
    /// A second passes, so a failed ask's retry and a look at the older life are due.
    Tick,
    /// A deploy commits on the control actor.
    Deploy,
    /// Someone asks the control actor for the latest deploy's answer.
    AskAnswer,
    /// Any other request of the control actor.
    Request,
    /// An actor an older life names starts on this life, on a load pending.
    Starts(u8),
    /// A starting actor's first snapshot is stored.
    Stores(u8),
    /// An actor this life holds is let go of, its owner record still naming this life's holder.
    Stops(u8),
    HandlerBegins,
    HandlerEnds,
    Restart,
}

impl Step {
    /// What fair scheduling must take while it is enabled: the node's turns and work, time, and each actor's start. The rest
    /// is what may never happen again: a request, a fault, a restart, a handler or a stop.
    #[must_use]
    pub const fn is_progress(self) -> bool {
        matches!(
            self,
            Self::Turn { listing_fails: false }
                | Self::Work(Ended::Done)
                | Self::Tick
                | Self::Starts(_)
                | Self::Stores(_)
                | Self::HandlerEnds
        )
    }
}

pub const FIX_LOOKS_AGAIN: &str = "the_older_life_is_looked_at_again_each_turn";
pub const FIX_TAKES_OFF_WHAT_IT_READ: &str = "a_turn_takes_off_only_the_rows_it_read";
pub const FIX_FAILED_LISTING: &str = "a_failed_listing_settles_nothing";
pub const FIX_TURNS_WHILE_BEHIND: &str = "a_node_behind_takes_its_turn_on_an_empty_board";
pub const FIX_SWAP_FIRST: &str = "the_swap_waits_on_no_look_at_the_older_life";
pub const FIX_LOADS_AGAIN: &str = "a_look_loads_what_is_still_named";
pub const WAITS_FOR_OLDER_LIFE: &str = "the_answer_waits_for_the_older_life";
pub const WAITS_FOR_DRAIN: &str = "the_answer_waits_for_the_drain";
/// The rules the code at main does not have.
pub const FIXES: [&str; 6] =
    [FIX_LOOKS_AGAIN, FIX_TAKES_OFF_WHAT_IT_READ, FIX_FAILED_LISTING, FIX_TURNS_WHILE_BEHIND, FIX_SWAP_FIRST, FIX_LOADS_AGAIN];

pub const RULES: &[Rule] = &[
    Rule {
        name: FIX_LOOKS_AGAIN,
        entry: "S-EVOLVE-03, S-CLUSTER-01",
        says: "a fix, in the code since adopt-fix: once a Counts row is taken, a turn looks at the older life again while it is unsettled, a POINTER_ASK_AGAIN after the last look ended, from one whole listing, loading each actor still Older (OnNode::look_at_the_older_life)",
        breaks: &["every_asked_deploy_is_answered"],
        size: "default",
    },
    Rule {
        name: FIX_TAKES_OFF_WHAT_IT_READ,
        entry: "S-EVOLVE-03",
        says: "a fix, in the code since adopt-fix: a Wants row is keyed by its position (told_key), so a turn that takes off the keys it read never takes off a newer one",
        breaks: &["every_deploy_this_life_heard_of_is_adopted"],
        size: "default",
    },
    Rule {
        name: FIX_FAILED_LISTING,
        entry: "S-CLUSTER-01, section 0",
        says: "a fix, in the code since adopt-fix: a listing not taken whole is None (NodeFacts::stored_under over facts::newest_under) and settles nothing",
        breaks: &["no_answer_while_an_older_life_can_write"],
        size: "default",
    },
    Rule {
        name: FIX_TURNS_WHILE_BEHIND,
        entry: "S-EVOLVE-03",
        says: "a fix, in the code since adopt-fix: a turn runs while the node is behind what it was told, even with nothing on its board and nothing heard, so a failed ask's retry is taken (PointerTurns::begin)",
        breaks: &["every_deploy_this_life_heard_of_is_adopted"],
        size: "default",
    },
    Rule {
        name: FIX_SWAP_FIRST,
        entry: "S-EVOLVE-03",
        says: "a fix, in the code since adopt-fix: no look at the older life while its pointer ask is out or due or on a turn that asks for or moves the row, since a look reads the store for each actor left and the swap waits on none of it; how many reads a look makes is not modelled, so models/adoption-tie's long-look holds the code to at most OLDER_LIFE_READS_PER_TURN a turn",
        breaks: &["no_look_holds_a_swap"],
        size: "default",
    },
    Rule {
        name: FIX_LOADS_AGAIN,
        entry: "S-CLUSTER-01, section 0",
        says: "a fix, in the code since 2f70f8ad1e: each look loads every actor still Older, not only the first time, since a load turned away or a let-go before its snapshot leaves it named, and it starts only on a load",
        breaks: &["every_asked_deploy_is_answered"],
        size: "default",
    },
    Rule {
        name: WAITS_FOR_OLDER_LIFE,
        entry: "S-CLUSTER-01, section 0",
        says: "the code's: the answer waits for older_life_settled (pointers.rs:497)",
        breaks: &["no_answer_while_an_older_life_can_write"],
        size: "default",
    },
    Rule {
        name: WAITS_FOR_DRAIN,
        entry: "S-EVOLVE-03",
        says: "the code's: the answer waits for the drain to be read and to end (pointers.rs:495-496)",
        breaks: &["no_answer_while_an_old_handler_is_open"],
        size: "default",
    },
];

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    pub members: u8,
    pub deploys: u8,
    pub asks: u8,
    pub requests: u8,
    pub faults: u8,
    pub listing_faults: u8,
    pub restarts: u8,
    pub stops: u8,
    pub handlers: u8,
    /// The first life begins with each actor named by an older life, as every life after a node's first does.
    pub older_life: bool,
    /// The fixes out: the code at main.
    pub at_main: bool,
}

#[derive(Clone, Debug)]
pub struct Adoption {
    pub size: Size,
    pub without: Vec<&'static str>,
}

fn opt_max(a: Option<u8>, b: Option<u8>) -> Option<u8> {
    a.max(b)
}

impl Adoption {
    #[must_use]
    pub fn has(&self, rule: &str) -> bool {
        !self.without.contains(&rule) && !(self.size.at_main && FIXES.contains(&rule))
    }

    fn actors(&self) -> u8 {
        1 + self.size.members
    }

    /// What every request of the control actor does first: it starts, if it is not started. A served machine's start hook
    /// runs only once its first snapshot is in the bucket (`STARTS_ON_ITS_FIRST_SNAPSHOT`, crates/temper-kernel/src/served.rs:464;
    /// `start_after_snapshot`, vendor/temperd/crates/execution/src/lib.rs:180-182), so a control actor that answers is stored.
    fn start_control(t: &mut State) {
        t.actors[0] = Standing::Stored;
        t.stored_once[0] = true;
    }

    /// `run_control`'s tell: the board's pointer row is behind the head.
    fn tell_wants(t: &mut State) {
        if t.board.pointer < Some(t.head) {
            t.board.wants = Some(t.head);
            t.told = opt_max(t.told, Some(t.head));
        }
    }

    /// `settle_older_life`. Says whether a failed listing was used.
    fn settle(&self, t: &mut State, listing_fails: bool) -> bool {
        if t.node.settled {
            return false;
        }
        if listing_fails {
            // A failed listing names no actor, and a loop over none settles (facts.rs:104-108, pointers.rs:405-416).
            t.node.settled = !self.has(FIX_FAILED_LISTING);
            return true;
        }
        let mut settled = true;
        for at in 0..self.actors() {
            match t.actors[usize::from(at)] {
                Standing::Clean | Standing::Stored => {}
                Standing::Claimed => settled = false,
                Standing::Older => {
                    settled = false;
                    t.node.work.push(Work::Load(at));
                }
            }
        }
        t.node.settled = settled;
        false
    }

    /// `OnNode::look_at_the_older_life`, once due: one whole listing, then only the actors left from it, each `Older` one
    /// loaded once. Says whether a failed listing was used.
    fn look(&self, t: &mut State, listing_fails: bool) -> bool {
        t.node.look_armed = true;
        let used = !t.node.listed && listing_fails;
        if !t.node.listed {
            // Without the fix a failed listing names none, and a look over none settles.
            if listing_fails && self.has(FIX_FAILED_LISTING) {
                return true;
            }
            t.node.listed = true;
            let named = (0..self.actors()).filter(|at| !listing_fails && t.actors[usize::from(*at)] != Standing::Clean);
            t.node.left = named.fold(0, |left, at| left | (1 << at));
        }
        let left: Vec<u8> = (0..self.actors()).filter(|at| t.node.left & (1 << at) != 0).collect();
        for at in left {
            match t.actors[usize::from(at)] {
                Standing::Clean | Standing::Stored => t.node.left &= !(1 << at),
                Standing::Claimed => {}
                Standing::Older if self.has(FIX_LOADS_AGAIN) || t.node.loaded & (1 << at) == 0 => {
                    t.node.loaded |= 1 << at;
                    t.node.work.push(Work::Load(at));
                }
                Standing::Older => {}
            }
        }
        t.node.settled = t.node.left == 0;
        t.node.look_armed = !t.node.settled;
        used
    }

    /// `OnNode::adopt`.
    fn adopt(t: &mut State, position: u8) {
        if t.node.adopted >= Some(position) {
            return;
        }
        let swapped = t.node.adopted.is_some();
        t.node.adopted = Some(position);
        t.node.work.push(Work::PutPointer(position));
        t.node.drain_unread |= swapped;
    }

    /// `PointerTurns::begin` and `Pointers::turn`, for the one app.
    fn turn(&self, s: &State, listing_fails: bool) -> Option<State> {
        if !s.node.work.is_empty() {
            return None;
        }
        let behind = self.has(FIX_TURNS_WHILE_BEHIND) && s.node.wants > s.node.adopted;
        if s.board == Board::default() && s.node.reply.is_none() && !behind {
            return (!listing_fails).then(|| s.clone());
        }
        let mut t = s.clone();
        let mut used = false;
        // The turn read the store for the older life.
        let mut read = false;
        // read_what_is_open, on what is open now.
        if std::mem::take(&mut t.node.drain_unread) && t.handler.is_some() {
            t.node.older = true;
        }
        // heard
        if let Some(reply) = t.node.reply.take() {
            match reply.heard {
                None => t.node.retry_armed = true,
                Some(position) => {
                    Self::adopt(&mut t, position);
                    if t.node.wants > t.node.adopted && t.node.wants <= reply.wanted {
                        t.node.wants = None;
                    }
                }
            }
        }
        // The board as the turn read it, in key order: barrier, counts, pointer, wants.
        if s.board.counts {
            if self.has(FIX_LOOKS_AGAIN) {
                t.node.answer_asked = true;
            } else {
                read = !t.node.settled;
                used |= self.settle(&mut t, listing_fails);
            }
            t.node.work.push(Work::RemoveCounts);
        }
        if let Some(read) = s.board.wants {
            t.node.wants = opt_max(t.node.wants, Some(read));
            t.node.work.push(Work::RemoveWants { read });
        }
        // ask_for_the_pointer
        if t.node.wants > t.node.adopted && !t.node.retry_armed {
            t.node.work.push(Work::Ask { wanted: t.node.wants });
        }
        let moves = t.node.work.iter().any(|one| matches!(one, Work::PutPointer(_)));
        // Behind counts while its ask is out or due, not while it backs off after a failed one (`retry_armed`).
        let swaps = (t.node.wants > t.node.adopted && !t.node.retry_armed) || moves;
        if t.node.answer_asked && !t.node.settled && !t.node.look_armed && !(self.has(FIX_SWAP_FIRST) && swaps) {
            read = true;
            used |= self.look(&mut t, listing_fails);
        }
        t.looked_before_a_swap |= read && swaps;
        // give_the_answer
        if t.node.older && t.handler.is_none() {
            t.node.older = false;
        }
        if let Some(adopted) = t.node.adopted {
            let drained = !self.has(WAITS_FOR_DRAIN) || (!t.node.drain_unread && !t.node.older);
            let settled = !self.has(WAITS_FOR_OLDER_LIFE) || t.node.settled;
            if drained && settled && t.node.passed < Some(adopted) {
                t.node.passed = Some(adopted);
                t.node.work.push(Work::PutBarrier(adopted));
                let actors = 0..usize::from(self.actors());
                t.answered_unsettled |= actors.into_iter().any(|at| t.older_named[at] && !t.stored_once[at]);
                t.answered_over_drain |= t.handler.is_some() && t.handler_row < Some(adopted);
            }
        }
        if listing_fails {
            if !used {
                return None;
            }
            t.listing_faults += 1;
        }
        Some(t)
    }

    fn work(&self, s: &State, ended: Ended) -> Option<State> {
        let mut t = s.clone();
        if t.node.work.is_empty() {
            return None;
        }
        let item = t.node.work.remove(0);
        match (item, ended) {
            (Work::Ask { wanted }, Ended::Done) => {
                Self::start_control(&mut t);
                Self::tell_wants(&mut t);
                t.node.reply = Some(Reply { wanted, heard: Some(t.head) });
            }
            (Work::Ask { wanted }, Ended::NoReply) if s.faults < self.size.faults => {
                t.faults += 1;
                Self::start_control(&mut t);
                Self::tell_wants(&mut t);
                t.node.reply = Some(Reply { wanted, heard: None });
            }
            (Work::Ask { wanted }, Ended::NeverRan) if s.faults < self.size.faults => {
                t.faults += 1;
                t.node.reply = Some(Reply { wanted, heard: None });
            }
            // The runtime turned the load away: nothing is pending.
            (Work::Load(_), Ended::NeverRan) if s.faults < self.size.faults => t.faults += 1,
            (_, Ended::NoReply | Ended::NeverRan) => return None,
            (Work::PutPointer(position), Ended::Done) => {
                t.row_went_back |= t.board.pointer > Some(position);
                t.board.pointer = Some(position);
            }
            (Work::PutBarrier(position), Ended::Done) => t.board.barrier = Some(position),
            (Work::Load(at), Ended::Done) => {
                let at = usize::from(at);
                t.pending[at] |= t.actors[at] == Standing::Older;
            }
            (Work::RemoveCounts, Ended::Done) => t.board.counts = false,
            (Work::RemoveWants { read }, Ended::Done) => {
                if !self.has(FIX_TAKES_OFF_WHAT_IT_READ) || t.board.wants == Some(read) {
                    t.board.wants = None;
                }
            }
        }
        Some(t)
    }

    /// Nothing fair scheduling must take changes anything: the node turns forever as it is. Read once a second has passed
    /// (no retry or look waits), and a step that only sets one of those waits again changes nothing: a node that looks each
    /// second and loads nothing is at rest.
    #[must_use]
    pub fn at_rest(&self, s: &State) -> bool {
        let unarmed = |t: &State| {
            let mut t = t.clone();
            (t.node.retry_armed, t.node.look_armed) = (false, false);
            t
        };
        let ticked = unarmed(s);
        let mut steps = vec![];
        self.actions(&ticked, &mut steps);
        steps
            .into_iter()
            .filter(|step| step.is_progress())
            .all(|step| self.next_state(&ticked, step).is_none_or(|t| unarmed(&t) == ticked))
    }
}

impl Model for Adoption {
    type State = State;
    type Action = Step;

    fn init_states(&self) -> Vec<State> {
        let actors = usize::from(self.actors());
        let first = if self.size.older_life { Standing::Older } else { Standing::Clean };
        vec![State {
            head: 1,
            life: 0,
            board: Board::default(),
            node: Node::default(),
            actors: vec![first; actors],
            older_named: vec![self.size.older_life; actors],
            stored_once: vec![false; actors],
            pending: vec![false; actors],
            handler: None,
            handler_row: None,
            asked: None,
            told: None,
            deploys: 0,
            asks: 0,
            requests: 0,
            faults: 0,
            listing_faults: 0,
            restarts: 0,
            stops: 0,
            handlers: 0,
            row_went_back: false,
            answered_unsettled: false,
            answered_over_drain: false,
            looked_before_a_swap: false,
        }]
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        if s.node.work.is_empty() {
            steps.push(Step::Turn { listing_fails: false });
            if s.listing_faults < self.size.listing_faults {
                steps.push(Step::Turn { listing_fails: true });
            }
        } else {
            steps.push(Step::Work(Ended::Done));
            if matches!(s.node.work[0], Work::Ask { .. }) && s.faults < self.size.faults {
                steps.extend([Step::Work(Ended::NeverRan), Step::Work(Ended::NoReply)]);
            }
            if matches!(s.node.work[0], Work::Load(_)) && s.faults < self.size.faults {
                steps.push(Step::Work(Ended::NeverRan));
            }
        }
        if s.node.retry_armed || s.node.look_armed {
            steps.push(Step::Tick);
        }
        if s.deploys < self.size.deploys {
            steps.push(Step::Deploy);
        }
        if s.asks < self.size.asks {
            steps.push(Step::AskAnswer);
        }
        if s.requests < self.size.requests {
            steps.push(Step::Request);
        }
        for at in 0..self.actors() {
            match s.actors[usize::from(at)] {
                Standing::Older if s.pending[usize::from(at)] => steps.push(Step::Starts(at)),
                Standing::Older => {}
                Standing::Claimed => steps.push(Step::Stores(at)),
                Standing::Clean | Standing::Stored => {}
            }
            let held = matches!(s.actors[usize::from(at)], Standing::Claimed | Standing::Stored);
            if held && s.stops < self.size.stops && !(at == 1 && s.handler.is_some()) {
                steps.push(Step::Stops(at));
            }
        }
        if self.size.members > 0
            && s.handler.is_none()
            && s.handlers < self.size.handlers
            && s.board.pointer.is_some()
            && s.actors[1] == Standing::Stored
        {
            steps.push(Step::HandlerBegins);
        }
        if s.handler.is_some() {
            steps.push(Step::HandlerEnds);
        }
        if s.restarts < self.size.restarts {
            steps.push(Step::Restart);
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut t = s.clone();
        match step {
            Step::Turn { listing_fails } => return self.turn(s, listing_fails),
            Step::Work(ended) => return self.work(s, ended),
            Step::Tick => {
                t.node.retry_armed = false;
                t.node.look_armed = false;
            }
            Step::Deploy => {
                t.deploys += 1;
                Self::start_control(&mut t);
                t.head += 1;
                Self::tell_wants(&mut t);
            }
            Step::AskAnswer => {
                t.asks += 1;
                Self::start_control(&mut t);
                if t.board.barrier < Some(t.head) {
                    t.board.counts = true;
                }
                Self::tell_wants(&mut t);
                t.asked = opt_max(t.asked, Some(t.head));
            }
            Step::Request => {
                t.requests += 1;
                Self::start_control(&mut t);
                Self::tell_wants(&mut t);
            }
            Step::Starts(at) => {
                if !s.pending[usize::from(at)] || s.actors[usize::from(at)] != Standing::Older {
                    return None;
                }
                t.actors[usize::from(at)] = Standing::Claimed;
                t.pending[usize::from(at)] = false;
            }
            Step::Stores(at) => {
                if s.actors[usize::from(at)] != Standing::Claimed {
                    return None;
                }
                t.actors[usize::from(at)] = Standing::Stored;
                t.stored_once[usize::from(at)] = true;
            }
            Step::Stops(at) => {
                t.stops += 1;
                t.actors[usize::from(at)] = Standing::Older;
            }
            Step::HandlerBegins => {
                t.handlers += 1;
                t.handler = Some(t.handlers);
                t.handler_row = t.board.pointer;
            }
            Step::HandlerEnds => {
                t.handler = None;
                t.handler_row = None;
            }
            Step::Restart => {
                t.restarts += 1;
                t.life += 1;
                t.board = Board::default();
                t.node = Node::default();
                for at in 0..usize::from(self.actors()) {
                    let named = t.actors[at] != Standing::Clean;
                    t.older_named[at] = named;
                    t.stored_once[at] = false;
                    t.pending[at] = false;
                    if named {
                        t.actors[at] = Standing::Older;
                    }
                }
                t.handler = None;
                t.handler_row = None;
                t.asked = None;
                t.told = None;
            }
        }
        Some(t)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for Adoption {
    fn title() -> &'static str {
        "adoption-held-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size {
            name: size.into(),
            members: 1,
            deploys: 1,
            asks: 1,
            requests: 1,
            faults: 1,
            listing_faults: 1,
            restarts: 0,
            stops: 1,
            handlers: 1,
            older_life: true,
            at_main: false,
        };
        let mut chosen = match size {
            "default" => base,
            "restart" => Size { restarts: 1, asks: 2, faults: 0, listing_faults: 0, stops: 0, handlers: 0, ..base },
            "polls" => Size { asks: 3, requests: 0, faults: 0, listing_faults: 0, handlers: 0, ..base },
            "two-deploys" => Size { deploys: 2, asks: 2, listing_faults: 0, stops: 0, ..base },
            "fresh" => Size { older_life: false, ..base },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "MEMBERS" if usize::from(number) < MAX_ACTORS => chosen.members = number,
                "DEPLOYS" => chosen.deploys = number,
                "ASKS" => chosen.asks = number,
                "REQUESTS" => chosen.requests = number,
                "FAULTS" => chosen.faults = number,
                "LISTING_FAULTS" => chosen.listing_faults = number,
                "RESTARTS" => chosen.restarts = number,
                "STOPS" => chosen.stops = number,
                "HANDLERS" => chosen.handlers = number,
                "OLDER_LIFE" => chosen.older_life = number != 0,
                "AT_MAIN" => chosen.at_main = number != 0,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without: without.into_iter().collect() })
    }

    fn describe(&self) -> String {
        let s = &self.size;
        format!(
            "one app on one node, size {} (MEMBERS {}, DEPLOYS {}, ASKS {}, REQUESTS {}, FAULTS {}, LISTING_FAULTS {}, RESTARTS {}, STOPS {}, HANDLERS {}, OLDER_LIFE {}){}{}",
            s.name,
            s.members,
            s.deploys,
            s.asks,
            s.requests,
            s.faults,
            s.listing_faults,
            s.restarts,
            s.stops,
            s.handlers,
            s.older_life,
            if s.at_main { ", at main: without the fixes" } else { "" },
            if self.without.is_empty() { String::new() } else { format!(", without {}", self.without.join(" ")) },
        )
    }
}
