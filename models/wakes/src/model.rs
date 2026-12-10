//! One app with its index actor and its wake actor on two nodes (S-DOOR-14, S-WORK-07). Records commit changes, each is fed
//! to the index, and the index keeps the newest row of each record at its position. The wake actor's log keeps each wake: on
//! or off, its cursor, the delivery in flight and what each delivery came to. Its holder runs a round when it has reason to:
//! it reads the index once for every wake and queues each free wake's first change after its cursor. A delivery's attempt is
//! journaled, decided, sent, answered (2xx, 503, a timeout or 410) and journaled again. Person 0's read grant can be taken.
//!
//! Assumed, and checked elsewhere (`../kernel/stateright/on-host`): a write to an actor's log and the reply that rests on it
//! take effect together, and only for the node the runtime says holds that actor, in its current epoch. So one step here is a
//! gated ask, and a replaced holder's ask changes nothing but what that node believes. What a node only remembers (that it
//! holds the wake actor, that it has reason for a round, a round, an attempt under way) goes with its crash.
//!
//! A node's lease ends in two parts, since clocks differ: first others may take its actors while its own clock still says it
//! is within its lease (`Cut`), then its own clock says so too (`Over`).
//!
//! Nothing here says how the code does it: it is written from SPEC alone.

use small::{Rule, Small};
use stateright::{Model, Property};

pub const NODES: usize = 2;
/// The record each change moves: the third takes the first one's place in the index.
const CHANGES: &[u8] = &[0, 1, 0];

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Lease {
    Held,
    Cut,
    Over,
}

/// What a receiver answers, or that the 5 s passed with no answer.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Answer {
    Took,
    Busy,
    TimedOut,
    Gone,
}

/// What a delivery came to, as the wake actor's log says.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Outcome {
    Delivered,
    Gone,
    Unknown,
    Dropped,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Stage {
    /// The start is journaled and the node has its go-ahead.
    Begun,
    Decided(bool),
    Sent,
    Heard(Answer),
}

/// An attempt a node has under way, in its memory.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Attempt {
    pub change: u8,
    pub id: u8,
    /// The wake actor's epoch its start was journaled in.
    pub epoch: u8,
    pub stage: Stage,
}

/// A delivery in the wake actor's log.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Delivery {
    pub change: u8,
    pub id: u8,
    /// Attempts whose start is journaled.
    pub starts: u8,
    /// The epoch of a start with no end, or 0.
    pub open: u8,
    /// Only with `each_attempt_is_decided_again` out: an earlier attempt was let through.
    pub let_through: bool,
}

/// What the index answered a round: how far it had come, and which people its node let read.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Read {
    pub to: u8,
    pub may: [bool; 2],
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Round {
    pub epoch: u8,
    pub read: Option<Read>,
    /// Only with `a_change_is_queued_after_the_logs_cursor` out: each wake's cursor as the round began.
    pub from: Vec<u8>,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Node {
    pub up: bool,
    pub lease: Lease,
    /// The position of the control actor's log this node has adopted.
    pub adopted: u8,
    /// The epoch in which it believes it holds the wake actor, or 0.
    pub holds: u8,
    pub wants_a_round: bool,
    pub round: Option<Round>,
    /// The attempt it has under way for each wake.
    pub attempts: Vec<Option<Attempt>>,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Wake {
    pub on: bool,
    /// The index position the wake has come to.
    pub cursor: u8,
    /// Deliveries made so far: the place in the log a delivery's id is made from.
    pub made: u8,
    pub deliveries: Vec<Delivery>,
    /// What the delivery of each change came to.
    pub ended: Vec<Option<Outcome>>,
    /// Ghost: the wake's log holds a 410 since its person last turned it on.
    pub gone: bool,
    /// Ghost: a node has heard a 410 since then, whether or not it journaled it.
    pub heard_gone: bool,
    /// Ghost: the id each change first went out under, or 0.
    pub sent_as: Vec<u8>,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct State {
    /// Changes the records have committed. Change `n` is the `n`th, and lands at the index's position `n`.
    pub committed: u8,
    /// How many of them the index has.
    pub fed: u8,
    /// Commits in the index actor's log.
    pub index_commits: u8,
    pub index_holder: Option<u8>,
    /// The index's holder has told the wake actor nothing yet of what it last confirmed. Its memory.
    pub owes_word: bool,
    /// The index actor is to be taken up by a running node, with nothing else asking for it.
    pub index_offered: bool,
    pub wake_holder: Option<u8>,
    pub wake_epoch: u8,
    pub wake_offered: bool,
    /// The control actor's log: at 1 person 0's grant is taken, at 2 it is given again.
    pub grants: u8,
    /// The position whose change of the grants was answered.
    pub answered: u8,
    pub wakes: Vec<Wake>,
    pub nodes: [Node; NODES],
    pub crashes: u8,
    pub lapses: u8,
    pub turns: u8,
    /// Ghosts, each set where an attempt is decided, begun or sent, from what is so at that step.
    pub sent_past_what_its_node_adopted: bool,
    pub sent_after_the_answer: bool,
    pub let_through_a_hidden_record: bool,
    pub two_ids: bool,
    pub begun_after_gone: bool,
    pub sent_after_gone: bool,
    pub sent_after_a_lost_gone: bool,
    pub sent_again: bool,
    pub sent_by_a_replaced_holder: bool,
    pub settled: bool,
    /// Ghost: no node ran while a change waited that no log but the index's held.
    pub dark: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// A record commits the next change.
    Commit,
    /// The index's holder confirms the next change, as its feed comes.
    Feed,
    /// The index's holder tells this node, which believes it holds the wake actor, that it confirmed a commit.
    Tell(u8),
    /// That word is lost on its way.
    LoseWord,
    TakeUpIndex(u8),
    TakeUpWakes(u8),
    StartRound(u8),
    ReadIndex(u8),
    FinishRound(u8),
    /// The wake actor's holder journals unknown a start of an earlier epoch with no end.
    Settle(u8, u8),
    Begin(u8, u8),
    Decide(u8, u8),
    /// The attempt goes out. From here it may reach the receiver.
    Send(u8, u8),
    /// A change that may not be read is journaled dropped.
    Drop(u8, u8),
    Hear(u8, u8, Answer),
    End(u8, u8),
    TakeGrant,
    GiveGrant,
    Adopt(u8),
    AnswerGrant,
    Crash(u8),
    Restart(u8),
    /// Others find this node's lease run out, while its own clock says it isn't.
    Lapse(u8),
    /// Its own clock says so too.
    LapseHere(u8),
    /// It starts again with a new lease, with nothing of what it remembered.
    Rejoin(u8),
    TurnOff,
    TurnOn,
}

#[derive(Clone, Debug)]
pub struct Size {
    pub name: String,
    /// The record each change moves.
    pub records: &'static [u8],
    /// Wake `n` is person `n`'s.
    pub wakes: u8,
    pub attempts: u8,
    pub crashes: u8,
    pub lapses: u8,
    /// 0: the grants stay. 1: person 0's is taken. 2: and given again.
    pub grants: u8,
    pub turns: u8,
    /// From this change on its record may not be read by person 0, or 0.
    pub hides: u8,
    /// A node that crashed starts again.
    pub returns: bool,
    /// Not SPEC's: the index's holder also gives word when it adopts a grant given.
    pub word_of_a_grant: bool,
    /// Not SPEC's: a wake turned on starts a round.
    pub round_when_turned_on: bool,
}

#[derive(Clone, Debug)]
pub struct Wakes {
    pub size: Size,
    pub without: Option<&'static str>,
}

const ENDS: &str = "every_readable_change_is_delivered_or_finally_failed";
const NO_SEND_AFTER: &str = "nothing_is_sent_after_an_answered_taking";

pub const RULES: &[Rule] = &[
    Rule {
        name: "a_wake_has_one_delivery_at_a_time",
        entry: "S-DOOR-14",
        says: "a change is queued only for a wake with no delivery in flight",
        breaks: &["at_most_one_delivery_is_in_flight_per_wake"],
        size: "one",
    },
    Rule {
        name: "the_cursor_moves_with_the_outcome",
        entry: "S-DOOR-14",
        says: "a cursor moves in the commit that journals a delivery's outcome; without it, in the one that queues the delivery",
        breaks: &["the_cursor_is_at_the_last_journaled_outcome"],
        size: "one",
    },
    Rule {
        name: "a_delivery_keeps_its_webhook_id",
        entry: "S-DOOR-14, S-WORK-07",
        says: "the webhook-id is stored with the delivery; without it, each attempt makes its own",
        breaks: &["each_change_goes_out_under_one_webhook_id"],
        size: "one",
    },
    Rule {
        name: "a_change_is_queued_after_the_logs_cursor",
        entry: "S-DOOR-14",
        says: "what a round queues comes after the cursor the log holds at that commit; without it, after the one the round began from",
        breaks: &["each_change_goes_out_under_one_webhook_id"],
        size: "one",
    },
    Rule {
        name: "changes_go_in_the_indexs_order",
        entry: "S-DOOR-14",
        says: "a wake's next delivery is the first change after its cursor; without it, the newest",
        breaks: &[ENDS],
        size: "one",
    },
    Rule {
        name: "an_attempt_is_decided_when_it_is_sent",
        entry: "S-DOOR-14, S-READ-06",
        says: "the read is decided just before the send; without it, only when the change is queued",
        breaks: &["nothing_is_sent_that_its_node_knows_may_not_be_read"],
        size: "taken",
    },
    Rule {
        name: "each_attempt_is_decided_again",
        entry: "S-DOOR-14, S-READ-06",
        says: "a retry is decided as the first attempt was; without it, a delivery once let through is sent again undecided",
        breaks: &["nothing_is_sent_that_its_node_knows_may_not_be_read"],
        size: "taken",
    },
    Rule {
        name: "the_sender_decides_under_what_it_adopted",
        entry: "S-DOOR-14",
        says: "the node that sends decides under the grants it has adopted; without it, the index's node decides under its own",
        breaks: &[NO_SEND_AFTER],
        size: "taken",
    },
    Rule {
        name: "a_decided_send_goes_before_its_node_adopts",
        entry: "S-CLUSTER-01",
        says: "a node acknowledges a change of the grants once nothing it decided under the older ones is still to be sent",
        breaks: &[NO_SEND_AFTER],
        size: "taken",
    },
    Rule {
        name: "a_taking_is_answered_once_no_node_decides_without_it",
        entry: "S-POLICY-04, S-CLUSTER-01",
        says: "a change of the grants is answered once each node has adopted it, or is down, or is past its lease on its own clock",
        breaks: &[NO_SEND_AFTER],
        size: "taken",
    },
    Rule {
        name: "a_node_past_its_lease_sends_nothing",
        entry: "S-CLUSTER-01, for reads",
        says: "a node decides an attempt, and then sends it, only while its own clock is within its lease",
        breaks: &[NO_SEND_AFTER],
        size: "stalled",
    },
    Rule {
        name: "the_read_is_of_the_row_the_index_holds",
        entry: "S-READ-04",
        says: "an attempt is decided on its record's newest row; without it, on the row at the delivery's own position",
        breaks: &["no_attempt_is_let_through_for_a_hidden_record"],
        size: "hidden",
    },
    Rule {
        name: "a_410_turns_the_wake_off",
        entry: "S-DOOR-14",
        says: "the commit that journals a 410 turns the wake off",
        breaks: &["no_attempt_begins_after_a_journaled_410"],
        size: "one",
    },
    Rule {
        name: "only_the_wake_actors_holder_runs_rounds",
        entry: "S-DOOR-14",
        says: "only the node that holds the wake actor runs rounds; without it, every running node does when word comes",
        breaks: &["no_two_nodes_run_rounds_at_once"],
        size: "one",
    },
    Rule {
        name: "an_attempt_is_journaled_in_the_wake_actor",
        entry: "S-DOOR-14",
        says: "a start goes in the wake actor's log alone; without it, the index actor's log takes a commit too",
        breaks: &["the_index_actor_writes_nothing_but_its_feeds"],
        size: "one",
    },
    Rule {
        name: "a_start_with_no_end_ends_unknown",
        entry: "S-WORK-07",
        says: "a new holder journals unknown a start it finds with no end",
        breaks: &[ENDS],
        size: "one",
    },
    Rule {
        name: "a_commit_of_the_index_gives_word",
        entry: "S-DOOR-14",
        says: "the index's holder tells the wake actor of each commit it confirms",
        breaks: &[ENDS],
        size: "one",
    },
    Rule {
        name: "word_is_given_again_until_the_holder_answers",
        entry: "not in S-DOOR-14",
        says: "the index's holder tells the wake actor again until its holder answers; without it, it tells it once",
        breaks: &[ENDS],
        size: "one",
    },
    Rule {
        name: "an_index_taken_up_gives_word",
        entry: "not in S-DOOR-14",
        says: "a node that takes up the index actor tells the wake actor, since the holder before may have told it nothing",
        breaks: &[ENDS],
        size: "one",
    },
    Rule {
        name: "a_wake_actor_taken_up_starts_a_round",
        entry: "not in S-DOOR-14",
        says: "a node that takes up the wake actor runs a round, since the holder before may have heard and not read",
        breaks: &[ENDS],
        size: "one",
    },
    Rule {
        name: "an_outcome_starts_a_round",
        entry: "not in S-DOOR-14",
        says: "a journaled outcome starts a round, since changes may have come while the delivery was in flight",
        breaks: &[ENDS],
        size: "one",
    },
    Rule {
        name: "word_during_a_round_starts_another",
        entry: "not in S-DOOR-14",
        says: "a round takes the reason for it away as it begins; without it, as it ends, with what came meanwhile",
        breaks: &[ENDS],
        size: "one",
    },
    Rule {
        name: "a_started_node_takes_up_the_index_and_the_wakes",
        entry: "not in S-DOOR-14 or S-CLUSTER-01",
        says: "a node that starts takes up its apps' index and wake actors that no node holds, with no request",
        breaks: &[ENDS],
        size: "restart",
    },
    Rule {
        name: "a_lost_nodes_index_and_wakes_are_taken_up",
        entry: "S-CLUSTER-05; S-CLUSTER-01 says only those with pending work",
        says: "a running node takes up a lost node's index and wake actors, though neither log holds pending work",
        breaks: &[ENDS],
        size: "lost",
    },
];

impl Wakes {
    pub fn has(&self, rule: &str) -> bool {
        self.without != Some(rule)
    }

    /// Whether the grants at this position of the control log let this person read.
    pub fn granted(person: usize, position: u8) -> bool {
        person != 0 || position != 1
    }

    /// Whether the row this change left may not be read by this person, whatever the grants say.
    pub fn hidden(&self, person: usize, change: u8) -> bool {
        person == 0 && self.size.hides != 0 && change == self.size.hides
    }

    /// The newest change of this one's record among the first `to`.
    pub fn newest(&self, change: u8, to: u8) -> u8 {
        let record = |c: u8| self.size.records[usize::from(c) - 1];
        (change..=to)
            .rev()
            .find(|later| record(*later) == record(change))
            .unwrap_or(change)
    }

    /// The index's rows once it has come to `to`: each record's newest change.
    pub fn rows(&self, to: u8) -> impl Iterator<Item = u8> + '_ {
        (1..=to).filter(move |change| self.newest(*change, to) == *change)
    }

    /// Steps no one has to take: what records, people, the network and faults may do.
    fn is_a_choice(step: Step) -> bool {
        matches!(
            step,
            Step::Commit
                | Step::LoseWord
                | Step::TakeGrant
                | Step::GiveGrant
                | Step::Crash(_)
                | Step::Lapse(_)
                | Step::TurnOff
                | Step::TurnOn
        )
    }

    /// Nothing is left that has to happen. Every other step is taken in the end if it stays open: that is the fairness here.
    pub fn at_rest(&self, s: &State) -> bool {
        let mut steps = vec![];
        self.actions(s, &mut steps);
        steps
            .into_iter()
            .filter(|step| !Self::is_a_choice(*step))
            .all(|step| self.next_state(s, step).is_none())
    }

    /// Each change this wake's person may read is a delivery that ended, or a newer change of its record is.
    pub fn caught_up(&self, s: &State, person: usize) -> bool {
        let wake = &s.wakes[person];
        self.rows(s.committed).all(|change| {
            let readable = Self::granted(person, s.grants) && !self.hidden(person, change);
            let ended = wake.ended[usize::from(change) - 1];
            // A grant given again doesn't bring back what was dropped while it was taken.
            let done = ended.is_some_and(|outcome| outcome != Outcome::Dropped || self.size.grants > 1);
            !readable || done
        })
    }

    fn index_up(&self, s: &State) -> bool {
        s.index_holder.is_some_and(|node| s.nodes[usize::from(node)].up)
    }

    fn holds_wakes(s: &State, node: u8, epoch: u8) -> bool {
        s.wake_holder == Some(node) && s.wake_epoch == epoch
    }

    /// A node this one can take an actor from: none, or one whose lease has run out.
    fn is_free(s: &State, holder: Option<u8>, node: u8) -> bool {
        holder.is_none_or(|held| held != node && s.nodes[usize::from(held)].lease != Lease::Held)
    }

    /// Something asks for the actor, and the runtime loads an actor on any request or due timer (S-CLUSTER-01).
    fn index_asked(s: &State) -> bool {
        s.fed < s.committed
            || s.nodes.iter().filter(|node| node.up).any(|node| {
                node.round.as_ref().is_some_and(|round| round.read.is_none())
                    || node
                        .attempts
                        .iter()
                        .flatten()
                        .any(|attempt| attempt.stage == Stage::Begun)
            })
    }

    fn wakes_asked(&self, s: &State) -> bool {
        s.wakes.iter().any(|wake| !wake.deliveries.is_empty()) || (s.owes_word && self.index_up(s))
    }

    /// What a node holds goes, with all it remembers.
    fn lose(&self, s: &mut State, node: u8) {
        let i = usize::from(node);
        let wakes = s.wakes.len();
        s.nodes[i].holds = 0;
        s.nodes[i].wants_a_round = false;
        s.nodes[i].round = None;
        s.nodes[i].attempts = vec![None; wakes];
        s.nodes[i].lease = Lease::Held;
        if s.index_holder == Some(node) {
            s.index_holder = None;
            s.owes_word = false;
            s.index_offered = false;
        }
        if s.wake_holder == Some(node) {
            s.wake_holder = None;
            s.wake_offered = false;
        }
        self.offer_to_those_left(s, i);
    }

    /// A node that still runs takes up what the lost one held. With none running, no one is left to.
    fn offer_to_those_left(&self, s: &mut State, lost: usize) {
        let left = s.nodes.iter().enumerate().any(|(i, node)| i != lost && node.up);
        let taken_up = left && self.has("a_lost_nodes_index_and_wakes_are_taken_up");
        let gone = |holder: Option<u8>| holder.is_none_or(|node| usize::from(node) == lost);
        if gone(s.index_holder) {
            s.index_offered = taken_up || (left && s.index_offered);
        }
        if gone(s.wake_holder) {
            s.wake_offered = taken_up || (left && s.wake_offered);
        }
    }

    fn start(&self, s: &mut State, node: u8) {
        let i = usize::from(node);
        s.nodes[i].up = true;
        // A start reads the control log before the node decides anything (S-POLICY-04).
        s.nodes[i].adopted = s.grants;
        if self.has("a_started_node_takes_up_the_index_and_the_wakes") {
            s.index_offered |= s.index_holder.is_none();
            s.wake_offered |= s.wake_holder.is_none();
        }
    }

    /// The commit that journals what a delivery came to: its wake's cursor moves in it, and the delivery is over.
    fn finish(&self, s: &mut State, node: u8, wake: usize, id: u8, outcome: Outcome) {
        let kept = &mut s.wakes[wake];
        let Some(at) = kept.deliveries.iter().position(|delivery| delivery.id == id) else {
            return;
        };
        let delivery = kept.deliveries.remove(at);
        kept.ended[usize::from(delivery.change) - 1] = Some(outcome);
        kept.cursor = delivery.change;
        if outcome == Outcome::Gone {
            kept.gone = true;
            kept.on = !self.has("a_410_turns_the_wake_off");
        }
        if self.has("an_outcome_starts_a_round") {
            s.nodes[usize::from(node)].wants_a_round = true;
        }
    }

    /// The commit that journals an attempt that may be made again: the delivery waits, or at its bound ends unknown.
    fn try_again(&self, s: &mut State, node: u8, wake: usize, at: usize) {
        s.wakes[wake].deliveries[at].open = 0;
        let delivery = s.wakes[wake].deliveries[at];
        if delivery.starts >= self.size.attempts {
            self.finish(s, node, wake, delivery.id, Outcome::Unknown);
        }
    }

    /// This attempt's delivery, if this node may still journal its end: it holds the wake actor in the epoch of its start.
    fn still_open(s: &State, node: u8, wake: usize, attempt: Attempt) -> Option<usize> {
        if !Self::holds_wakes(s, node, attempt.epoch) {
            return None;
        }
        s.wakes[wake]
            .deliveries
            .iter()
            .position(|delivery| delivery.change == attempt.change && delivery.open == attempt.epoch)
    }

    /// A gated ask that finds the node replaced: it learns that it holds the wake actor no more.
    fn refused(s: &mut State, node: usize) {
        if !Self::holds_wakes(s, node as u8, s.nodes[node].holds) {
            s.nodes[node].holds = 0;
            s.nodes[node].wants_a_round = false;
        }
    }

    fn feed(&self, s: &State, next: &mut State) -> Option<()> {
        if !self.index_up(s) || s.fed >= s.committed {
            return None;
        }
        next.fed += 1;
        next.index_commits += 1;
        next.owes_word |= self.has("a_commit_of_the_index_gives_word");
        Some(())
    }

    fn tell(&self, s: &State, next: &mut State, node: usize) -> Option<()> {
        if !s.owes_word || !self.index_up(s) || !s.nodes[node].up || s.nodes[node].holds == 0 {
            return None;
        }
        if Self::holds_wakes(s, node as u8, s.nodes[node].holds) {
            next.owes_word = false;
            next.nodes[node].wants_a_round = true;
            if !self.has("only_the_wake_actors_holder_runs_rounds") {
                next.nodes
                    .iter_mut()
                    .filter(|other| other.up)
                    .for_each(|other| other.wants_a_round = true);
            }
            return Some(());
        }
        // A replaced holder can't answer for the wake actor, so the index's holder tells it again and nothing has changed.
        if self.has("word_is_given_again_until_the_holder_answers") {
            return None;
        }
        next.owes_word = false;
        next.nodes[node].wants_a_round = true;
        Some(())
    }

    fn start_round(&self, s: &State, next: &mut State, node: usize) -> Option<()> {
        let here = &s.nodes[node];
        if !here.up || !here.wants_a_round || here.round.is_some() {
            return None;
        }
        if self.has("only_the_wake_actors_holder_runs_rounds") {
            if here.holds == 0 {
                return None;
            }
            if !Self::holds_wakes(s, node as u8, here.holds) {
                Self::refused(next, node);
                return Some(());
            }
        } else if s.wake_holder.is_none() {
            return None;
        }
        let from = if self.has("a_change_is_queued_after_the_logs_cursor") {
            vec![]
        } else {
            s.wakes.iter().map(|wake| wake.cursor).collect()
        };
        next.nodes[node].round = Some(Round {
            epoch: s.wake_epoch,
            read: None,
            from,
        });
        next.nodes[node].wants_a_round = !self.has("word_during_a_round_starts_another");
        Some(())
    }

    /// One read for every wake, decided for each person under what the index's node has adopted.
    fn read_index(&self, s: &State, next: &mut State, node: usize) -> Option<()> {
        let index = &s.nodes[usize::from(s.index_holder?)];
        let round = next.nodes[node].round.as_mut()?;
        if !s.nodes[node].up || round.read.is_some() || !index.up || index.lease == Lease::Over {
            return None;
        }
        round.read = Some(Read {
            to: s.fed,
            may: [0, 1].map(|person| Self::granted(person, index.adopted)),
        });
        Some(())
    }

    /// The round's one commit in the wake actor's log: each free wake's next change is queued.
    fn finish_round(&self, s: &State, next: &mut State, node: usize) -> Option<()> {
        let round = s.nodes[node].round.as_ref()?;
        let read = round.read?;
        let any_node = !self.has("only_the_wake_actors_holder_runs_rounds");
        if any_node && s.wake_holder.is_none() {
            return None;
        }
        next.nodes[node].round = None;
        if !self.has("word_during_a_round_starts_another") {
            next.nodes[node].wants_a_round = false;
        }
        if !any_node && !Self::holds_wakes(s, node as u8, round.epoch) {
            Self::refused(next, node);
            return Some(());
        }
        for (person, wake) in next.wakes.iter_mut().enumerate() {
            let room = if self.has("a_wake_has_one_delivery_at_a_time") {
                1
            } else {
                2
            };
            if !wake.on || wake.deliveries.len() >= room || !read.may[person] {
                continue;
            }
            let after = round.from.get(person).copied().unwrap_or(wake.cursor);
            let mut changes = self
                .rows(read.to)
                .filter(|change| *change > after && !self.hidden(person, *change));
            let first = if self.has("changes_go_in_the_indexs_order") {
                changes.next()
            } else {
                changes.last()
            };
            let Some(change) = first else { continue };
            wake.made += 1;
            wake.deliveries.push(Delivery {
                change,
                id: wake.made,
                starts: 0,
                open: 0,
                let_through: false,
            });
            if !self.has("the_cursor_moves_with_the_outcome") {
                wake.cursor = change;
            }
        }
        Some(())
    }

    fn begin(&self, s: &State, next: &mut State, node: usize, wake: usize) -> Option<()> {
        let here = &s.nodes[node];
        let at = s.wakes[wake]
            .deliveries
            .iter()
            .position(|delivery| delivery.open == 0)?;
        if !here.up || here.holds == 0 || here.attempts[wake].is_some() || !s.wakes[wake].on {
            return None;
        }
        if !Self::holds_wakes(s, node as u8, here.holds) {
            Self::refused(next, node);
            return Some(());
        }
        if !self.has("a_delivery_keeps_its_webhook_id") && s.wakes[wake].deliveries[at].starts > 0 {
            next.wakes[wake].made += 1;
            next.wakes[wake].deliveries[at].id = next.wakes[wake].made;
        }
        let delivery = &mut next.wakes[wake].deliveries[at];
        delivery.starts += 1;
        delivery.open = s.wake_epoch;
        let attempt = Attempt {
            change: delivery.change,
            id: delivery.id,
            epoch: s.wake_epoch,
            stage: Stage::Begun,
        };
        next.nodes[node].attempts[wake] = Some(attempt);
        next.begun_after_gone |= s.wakes[wake].gone;
        if !self.has("an_attempt_is_journaled_in_the_wake_actor") {
            next.index_commits += 1;
        }
        Some(())
    }

    fn may_send(&self, s: &State, node: usize) -> bool {
        s.nodes[node].up && (s.nodes[node].lease != Lease::Over || !self.has("a_node_past_its_lease_sends_nothing"))
    }

    /// The read of the delivery's record for its wake's person, minted just before the send.
    fn decide(&self, s: &State, next: &mut State, node: usize, wake: usize) -> Option<()> {
        let attempt = s.nodes[node].attempts[wake].filter(|attempt| attempt.stage == Stage::Begun)?;
        if !self.may_send(s, node) || !self.index_up(s) {
            return None;
        }
        let index = usize::from(s.index_holder?);
        let decider = if self.has("the_sender_decides_under_what_it_adopted") {
            node
        } else {
            index
        };
        let newest = self.newest(attempt.change, s.fed);
        let row = if self.has("the_read_is_of_the_row_the_index_holds") {
            newest
        } else {
            attempt.change
        };
        let mut may = Self::granted(wake, s.nodes[decider].adopted) && !self.hidden(wake, row);
        may |= !self.has("an_attempt_is_decided_when_it_is_sent");
        if !self.has("each_attempt_is_decided_again")
            && let Some(at) = Self::still_open(s, node as u8, wake, attempt)
        {
            may |= s.wakes[wake].deliveries[at].let_through;
            next.wakes[wake].deliveries[at].let_through = may;
        }
        next.let_through_a_hidden_record |= may && self.hidden(wake, newest);
        next.nodes[node].attempts[wake] = Some(Attempt {
            stage: Stage::Decided(may),
            ..attempt
        });
        Some(())
    }

    fn send(&self, s: &State, next: &mut State, node: usize, wake: usize) -> Option<()> {
        let attempt = s.nodes[node].attempts[wake].filter(|attempt| attempt.stage == Stage::Decided(true))?;
        if !self.may_send(s, node) {
            return None;
        }
        next.nodes[node].attempts[wake] = Some(Attempt {
            stage: Stage::Sent,
            ..attempt
        });
        next.sent_past_what_its_node_adopted |= !Self::granted(wake, s.nodes[node].adopted);
        next.sent_after_the_answer |= !Self::granted(wake, s.answered) && s.answered == s.grants;
        next.sent_after_gone |= s.wakes[wake].gone;
        next.sent_after_a_lost_gone |= s.wakes[wake].heard_gone && !s.wakes[wake].gone;
        next.sent_by_a_replaced_holder |= !Self::holds_wakes(s, node as u8, attempt.epoch);
        let sent_as = &mut next.wakes[wake].sent_as[usize::from(attempt.change) - 1];
        next.sent_again |= *sent_as == attempt.id;
        next.two_ids |= *sent_as != 0 && *sent_as != attempt.id;
        *sent_as = attempt.id;
        Some(())
    }

    /// A change its person may not read: journaled, not sent, and not asked again.
    fn drop_it(&self, s: &State, next: &mut State, node: usize, wake: usize) -> Option<()> {
        let attempt = s.nodes[node].attempts[wake].filter(|attempt| attempt.stage == Stage::Decided(false))?;
        next.nodes[node].attempts[wake] = None;
        match Self::still_open(s, node as u8, wake, attempt) {
            Some(at) => self.finish(
                next,
                node as u8,
                wake,
                s.wakes[wake].deliveries[at].id,
                Outcome::Dropped,
            ),
            None => Self::refused(next, node),
        }
        Some(())
    }

    fn end(&self, s: &State, next: &mut State, node: usize, wake: usize) -> Option<()> {
        let attempt = s.nodes[node].attempts[wake]?;
        let Stage::Heard(answer) = attempt.stage else {
            return None;
        };
        next.nodes[node].attempts[wake] = None;
        let Some(at) = Self::still_open(s, node as u8, wake, attempt) else {
            Self::refused(next, node);
            return Some(());
        };
        let id = s.wakes[wake].deliveries[at].id;
        match answer {
            Answer::Took => self.finish(next, node as u8, wake, id, Outcome::Delivered),
            Answer::Gone => self.finish(next, node as u8, wake, id, Outcome::Gone),
            Answer::Busy | Answer::TimedOut => self.try_again(next, node as u8, wake, at),
        }
        Some(())
    }

    fn answer_grant(&self, s: &State, next: &mut State) -> Option<()> {
        let adopted = |node: &Node| !node.up || node.lease == Lease::Over || node.adopted >= s.grants;
        let waits = self.has("a_taking_is_answered_once_no_node_decides_without_it");
        if s.answered >= s.grants || (waits && !s.nodes.iter().all(adopted)) {
            return None;
        }
        next.answered = s.grants;
        Some(())
    }

    fn adopt(&self, s: &State, next: &mut State, node: usize) -> Option<()> {
        let here = &s.nodes[node];
        if !here.up || here.lease != Lease::Held || here.adopted >= s.grants {
            return None;
        }
        let decided = here
            .attempts
            .iter()
            .flatten()
            .any(|attempt| attempt.stage == Stage::Decided(true));
        if decided && self.has("a_decided_send_goes_before_its_node_adopts") {
            return None;
        }
        next.nodes[node].adopted = s.grants;
        next.owes_word |= self.size.word_of_a_grant && s.index_holder == Some(node as u8) && s.grants == 2;
        Some(())
    }
}

impl Model for Wakes {
    type State = State;
    type Action = Step;

    /// Node 0 holds the index, and either node the wake actor.
    fn init_states(&self) -> Vec<State> {
        let changes = self.size.records.len();
        let wakes = usize::from(self.size.wakes);
        let wake = Wake {
            on: true,
            cursor: 0,
            made: 0,
            deliveries: vec![],
            ended: vec![None; changes],
            gone: false,
            heard_gone: false,
            sent_as: vec![0; changes],
        };
        let node = |holds| Node {
            up: true,
            lease: Lease::Held,
            adopted: 0,
            holds,
            wants_a_round: false,
            round: None,
            attempts: vec![None; wakes],
        };
        let start = |holder: u8| State {
            committed: 0,
            fed: 0,
            index_commits: 0,
            index_holder: Some(0),
            owes_word: false,
            index_offered: false,
            wake_holder: Some(holder),
            wake_epoch: 1,
            wake_offered: false,
            grants: 0,
            answered: 0,
            wakes: vec![wake.clone(); wakes],
            nodes: [node(1 - holder), node(holder)],
            crashes: 0,
            lapses: 0,
            turns: 0,
            sent_past_what_its_node_adopted: false,
            sent_after_the_answer: false,
            let_through_a_hidden_record: false,
            two_ids: false,
            begun_after_gone: false,
            sent_after_gone: false,
            sent_after_a_lost_gone: false,
            sent_again: false,
            sent_by_a_replaced_holder: false,
            settled: false,
            dark: false,
        };
        vec![start(0), start(1)]
    }

    fn actions(&self, s: &State, steps: &mut Vec<Step>) {
        steps.extend([Step::Commit, Step::Feed, Step::LoseWord]);
        steps.extend([
            Step::TakeGrant,
            Step::GiveGrant,
            Step::AnswerGrant,
            Step::TurnOff,
            Step::TurnOn,
        ]);
        for node in 0..NODES as u8 {
            steps.extend([Step::Tell(node), Step::TakeUpIndex(node), Step::TakeUpWakes(node)]);
            steps.extend([Step::StartRound(node), Step::ReadIndex(node), Step::FinishRound(node)]);
            steps.extend([Step::Adopt(node), Step::Crash(node), Step::Restart(node)]);
            steps.extend([Step::Lapse(node), Step::LapseHere(node), Step::Rejoin(node)]);
            for wake in 0..self.size.wakes {
                steps.push(Step::Settle(node, wake));
                let under_way = s.nodes[usize::from(node)].attempts[usize::from(wake)];
                match under_way.map(|attempt| attempt.stage) {
                    None => steps.push(Step::Begin(node, wake)),
                    Some(Stage::Begun) => steps.push(Step::Decide(node, wake)),
                    Some(Stage::Decided(true)) => steps.push(Step::Send(node, wake)),
                    Some(Stage::Decided(false)) => steps.push(Step::Drop(node, wake)),
                    Some(Stage::Sent) => {
                        let answers = [Answer::Took, Answer::Busy, Answer::TimedOut, Answer::Gone];
                        steps.extend(answers.map(|answer| Step::Hear(node, wake, answer)));
                    }
                    Some(Stage::Heard(_)) => steps.push(Step::End(node, wake)),
                }
            }
        }
    }

    fn next_state(&self, s: &State, step: Step) -> Option<State> {
        let mut next = s.clone();
        let is_up = |node: u8| s.nodes[usize::from(node)].up;
        match step {
            Step::Commit => {
                if usize::from(s.committed) >= self.size.records.len() {
                    return None;
                }
                next.committed += 1;
            }
            Step::Feed => self.feed(s, &mut next)?,
            Step::Tell(node) => self.tell(s, &mut next, usize::from(node))?,
            Step::LoseWord => {
                // With the rule it is told again, and nothing has changed.
                if !s.owes_word || self.has("word_is_given_again_until_the_holder_answers") {
                    return None;
                }
                next.owes_word = false;
            }
            Step::TakeUpIndex(node) => {
                let may = is_up(node) && s.nodes[usize::from(node)].lease == Lease::Held;
                if !may || !Self::is_free(s, s.index_holder, node) || !(s.index_offered || Self::index_asked(s)) {
                    return None;
                }
                next.index_holder = Some(node);
                next.index_offered = false;
                next.owes_word = self.has("an_index_taken_up_gives_word");
            }
            Step::TakeUpWakes(node) => {
                let may = is_up(node) && s.nodes[usize::from(node)].lease == Lease::Held;
                if !may || !Self::is_free(s, s.wake_holder, node) || !(s.wake_offered || self.wakes_asked(s)) {
                    return None;
                }
                next.wake_holder = Some(node);
                next.wake_offered = false;
                next.wake_epoch += 1;
                next.nodes[usize::from(node)].holds = next.wake_epoch;
                next.nodes[usize::from(node)].wants_a_round = self.has("a_wake_actor_taken_up_starts_a_round");
            }
            Step::StartRound(node) => self.start_round(s, &mut next, usize::from(node))?,
            Step::ReadIndex(node) => self.read_index(s, &mut next, usize::from(node))?,
            Step::FinishRound(node) => self.finish_round(s, &mut next, usize::from(node))?,
            Step::Settle(node, wake) => {
                let wake = usize::from(wake);
                let left = |delivery: &Delivery| delivery.open != 0 && delivery.open != s.wake_epoch;
                let at = s.wakes[wake].deliveries.iter().position(left)?;
                if s.wake_holder != Some(node) || !is_up(node) || !self.has("a_start_with_no_end_ends_unknown") {
                    return None;
                }
                next.settled = true;
                self.try_again(&mut next, node, wake, at);
            }
            Step::Begin(node, wake) => self.begin(s, &mut next, usize::from(node), usize::from(wake))?,
            Step::Decide(node, wake) => self.decide(s, &mut next, usize::from(node), usize::from(wake))?,
            Step::Send(node, wake) => self.send(s, &mut next, usize::from(node), usize::from(wake))?,
            Step::Drop(node, wake) => self.drop_it(s, &mut next, usize::from(node), usize::from(wake))?,
            Step::Hear(node, wake, answer) => {
                let (node, wake) = (usize::from(node), usize::from(wake));
                let attempt = s.nodes[node].attempts[wake].filter(|attempt| attempt.stage == Stage::Sent)?;
                next.nodes[node].attempts[wake] = Some(Attempt {
                    stage: Stage::Heard(answer),
                    ..attempt
                });
                next.wakes[wake].heard_gone |= answer == Answer::Gone;
            }
            Step::End(node, wake) => self.end(s, &mut next, usize::from(node), usize::from(wake))?,
            Step::TakeGrant => {
                if s.grants != 0 || self.size.grants == 0 {
                    return None;
                }
                next.grants = 1;
            }
            Step::GiveGrant => {
                if s.grants != 1 || s.answered != 1 || self.size.grants < 2 {
                    return None;
                }
                next.grants = 2;
            }
            Step::Adopt(node) => self.adopt(s, &mut next, usize::from(node))?,
            Step::AnswerGrant => self.answer_grant(s, &mut next)?,
            Step::Crash(node) => {
                if !is_up(node) || s.crashes >= self.size.crashes {
                    return None;
                }
                next.crashes += 1;
                next.nodes[usize::from(node)].up = false;
                self.lose(&mut next, node);
                let waits = |person: usize| {
                    let wake = &s.wakes[person];
                    let mut unread = self.rows(s.fed).filter(|change| *change > wake.cursor);
                    wake.on && wake.deliveries.is_empty() && unread.next().is_some()
                };
                next.dark |=
                    next.nodes.iter().all(|node| !node.up) && s.fed == s.committed && (0..s.wakes.len()).all(waits);
            }
            Step::Restart(node) => {
                if is_up(node) || !self.size.returns {
                    return None;
                }
                self.start(&mut next, node);
            }
            Step::Lapse(node) => {
                let here = &s.nodes[usize::from(node)];
                if !here.up || here.lease != Lease::Held || s.lapses >= self.size.lapses {
                    return None;
                }
                next.lapses += 1;
                next.nodes[usize::from(node)].lease = Lease::Cut;
                if self.has("a_lost_nodes_index_and_wakes_are_taken_up") && is_up(1 - node) {
                    next.index_offered |= s.index_holder == Some(node);
                    next.wake_offered |= s.wake_holder == Some(node);
                }
            }
            Step::LapseHere(node) => {
                if s.nodes[usize::from(node)].lease != Lease::Cut {
                    return None;
                }
                next.nodes[usize::from(node)].lease = Lease::Over;
            }
            Step::Rejoin(node) => {
                if s.nodes[usize::from(node)].lease != Lease::Over {
                    return None;
                }
                self.lose(&mut next, node);
                self.start(&mut next, node);
            }
            Step::TurnOff => {
                if !s.wakes[0].on || s.wake_holder.is_none() || s.turns >= self.size.turns {
                    return None;
                }
                next.turns += 1;
                next.wakes[0].on = false;
            }
            Step::TurnOn => {
                let holder = s.wake_holder?;
                if s.wakes[0].on || s.turns == 0 {
                    return None;
                }
                next.wakes[0].on = true;
                next.wakes[0].gone = false;
                next.wakes[0].heard_gone = false;
                next.nodes[usize::from(holder)].wants_a_round |= self.size.round_when_turned_on;
            }
        }
        Some(next)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        crate::props::all()
    }
}

impl Small for Wakes {
    fn title() -> &'static str {
        "wakes-model"
    }

    fn rules() -> &'static [Rule] {
        RULES
    }

    fn at(size: &str, sets: &[(String, u32)], without: Option<&'static str>) -> Option<Self> {
        let base = Size {
            name: size.into(),
            records: &CHANGES[..2],
            wakes: 1,
            attempts: 2,
            crashes: 1,
            lapses: 0,
            grants: 0,
            turns: 0,
            hides: 0,
            returns: true,
            word_of_a_grant: false,
            round_when_turned_on: false,
        };
        let mut chosen = match size {
            "default" => Size {
                records: &CHANGES[..1],
                wakes: 2,
                grants: 1,
                ..base
            },
            "one" => base,
            "rows" => Size {
                records: CHANGES,
                ..base
            },
            "taken" => Size { grants: 1, ..base },
            "hidden" => Size {
                records: &[0, 0],
                hides: 2,
                ..base
            },
            "stalled" => Size {
                crashes: 0,
                lapses: 1,
                grants: 1,
                ..base
            },
            "restart" => Size { crashes: 2, ..base },
            "lost" => Size { returns: false, ..base },
            "given" => Size {
                records: &CHANGES[..1],
                crashes: 0,
                grants: 2,
                ..base
            },
            "turned-on" => Size {
                records: &CHANGES[..1],
                crashes: 0,
                turns: 1,
                ..base
            },
            _ => return None,
        };
        for (name, number) in sets {
            let number = u8::try_from(*number).ok()?;
            match name.as_str() {
                "CHANGES" if (1..=3).contains(&number) => chosen.records = &CHANGES[..usize::from(number)],
                "ATTEMPTS" => chosen.attempts = number,
                "CRASHES" => chosen.crashes = number,
                "LAPSES" => chosen.lapses = number,
                "WAKES" if (1..=2).contains(&number) => chosen.wakes = number,
                "GRANTS" => chosen.grants = number,
                "WORD_OF_A_GRANT" => chosen.word_of_a_grant = number == 1,
                "ROUND_WHEN_TURNED_ON" => chosen.round_when_turned_on = number == 1,
                _ => return None,
            }
            chosen.name = format!("{} + {name}={number}", chosen.name);
        }
        Some(Self { size: chosen, without })
    }

    fn describe(&self) -> String {
        let c = &self.size;
        format!(
            "two nodes, size {} (changes of records {:?}, WAKES {}, ATTEMPTS {}, CRASHES {}, LAPSES {}, GRANTS {}, turns off {}, hides {}, nodes return {}, WORD_OF_A_GRANT {}, ROUND_WHEN_TURNED_ON {}){}",
            c.name,
            c.records,
            c.wakes,
            c.attempts,
            c.crashes,
            c.lapses,
            c.grants,
            c.turns,
            c.hides,
            c.returns,
            c.word_of_a_grant,
            c.round_when_turned_on,
            self.without.map_or(String::new(), |rule| format!(", without {rule}")),
        )
    }
}
