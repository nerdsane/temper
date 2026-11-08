//! What the explorer asks of a step function, and the two delivery rules it shares with the kernel.
//!
//! `ExploreStep` is all the search in `temper-check` knows about an app. The one step over values
//! implements it, and until that lands any small step function can, so the search and its renaming
//! shortcut are written and checked for every step function at once (S-VERIFY-04, C-12).
//!
//! Two functions here are promises in their own right, defined once for everything that reads them:
//!
//! - `may_go_next`: which pending follow-on may go next, for the actor machine and the explorer alike
//!   (S-WORK-12).
//! - `run_is_fair`: the one fairness predicate, for the explorer's liveness counterexamples and the
//!   small checker's liveness proofs (S-VERIFY-04).

use alloc::string::String;
use alloc::vec::Vec;

// ---- what an app says about itself ----

/*@ data { @*/

/// Whether a rule speaks of each state or of what must eventually happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleKind {
    Safety,
    Liveness,
}

/// What the search needs to know of one rule before it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleFacts {
    pub name: String,
    pub kind: RuleKind,
    /// The record types the rule mentions, as indexes into `AppFacts::record_types`.
    pub mentions: Vec<usize>,
    /// Those of them whose records the rule compares with each other.
    pub compares: Vec<usize>,
}

/// Where one input's values come from (S-VERIFY-04).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputKind<V> {
    /// An unbounded input, with the constants that guards and rules compare it with.
    Unbounded { constants: Vec<V> },
    /// A wide input, picked whole from a small set.
    Wide { small_set: Vec<V> },
    /// An id input or a stored reference: every id of the instance of this type, one absent id and,
    /// for a first move, one fresh id.
    Id { record_type: usize, first_move: bool },
}

/// One input of an action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputFacts<V> {
    pub name: String,
    pub kind: InputKind<V>,
}

/// An app as the search reads it. Everything the report prints by name comes from here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppFacts<V> {
    pub record_types: Vec<String>,
    /// Which types send messages to which, as `(from, to)` indexes into `record_types`. An intent is a
    /// message from a type to itself.
    pub messages: Vec<(usize, usize)>,
    pub actions: Vec<String>,
    /// Which inputs each action takes, as `(action, input)` indexes. An action not here takes none.
    pub action_inputs: Vec<(usize, usize)>,
    pub branches: Vec<String>,
    pub inputs: Vec<InputFacts<V>>,
    pub rules: Vec<RuleFacts>,
}

/*@ } @*/

/*@ verus! { @*/

/// A value the search can step around: the constant itself, one below it and one above it.
pub trait InputValue: Clone + Ord + core::fmt::Debug {
    /// What to try when no guard or rule compares the input with anything.
    fn first() -> Self;
    fn minus_one(&self) -> Option<Self>;
    fn plus_one(&self) -> Option<Self>;
    /// The id whose record is in this slot. Past the last slot, it is an id no record has.
    fn id(slot: usize) -> Self;
}

/*@ } @*/

impl InputValue for i64 {
    fn first() -> Self {
        0
    }

    fn minus_one(&self) -> Option<Self> {
        self.checked_sub(1)
    }

    fn plus_one(&self) -> Option<Self> {
        self.checked_add(1)
    }

    fn id(slot: usize) -> Self {
        i64::try_from(slot).unwrap_or(i64::MAX)
    }
}

// ---- one instance of an app ----

/*@ data { @*/

/// The record slots of one type: slots `first_slot` up to, not including, `first_slot + count`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordSlots {
    pub record_type: usize,
    pub first_slot: usize,
    pub count: usize,
}

/// The values the search tries for one input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputValues<V> {
    pub input: usize,
    pub values: Vec<V>,
}

/// How much of an app one search runs over: the records and the input values. These are its bounds,
/// which it prints and shares with the reference checkers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instance<V> {
    pub records: Vec<RecordSlots>,
    pub inputs: Vec<InputValues<V>>,
}

/*@ } @*/

impl<V> Instance<V> {
    /// How many record slots there are, of every type.
    pub fn slot_count(&self) -> usize {
        self.records
            .iter()
            .fold(0, |total, records| total.saturating_add(records.count))
    }

    /// The slots of one type, none if this instance has no record of it.
    pub fn slots_of(&self, record_type: usize) -> core::ops::Range<usize> {
        let found = self.records.iter().find(|records| records.record_type == record_type);
        found.map_or(0..0, |records| {
            records.first_slot..records.first_slot.saturating_add(records.count)
        })
    }

    /// The values to try for one input, none if this instance has none.
    pub fn values_of(&self, input: usize) -> &[V] {
        let found = self.inputs.iter().find(|values| values.input == input);
        found.map_or(&[], |values| values.values.as_slice())
    }
}

/*@ data { @*/

/// A renaming of record slots, each slot only ever to a slot of its own type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renaming {
    /// Where each slot goes.
    forward: Vec<usize>,
    /// What comes to each slot.
    back: Vec<usize>,
}

/*@ } @*/

impl Renaming {
    /// Leaves every slot where it is.
    pub fn identity(slots: usize) -> Self {
        let forward: Vec<usize> = (0..slots).collect();
        Self {
            back: forward.clone(),
            forward,
        }
    }

    /// The renaming that sends each slot `i` to `forward[i]`, if that is one.
    pub fn sending(forward: Vec<usize>) -> Option<Self> {
        let mut back: Vec<Option<usize>> = forward.iter().map(|_| None).collect();
        for (slot, target) in forward.iter().enumerate() {
            let place = back.get_mut(*target)?;
            if place.replace(slot).is_some() {
                return None;
            }
        }
        let back: Option<Vec<usize>> = back.into_iter().collect();
        Some(Self { forward, back: back? })
    }

    /// Where `slot` goes. A slot outside the renaming stays where it is.
    pub fn to(&self, slot: usize) -> usize {
        self.forward.get(slot).copied().unwrap_or(slot)
    }

    /// What comes to `slot`. A slot outside the renaming stays where it is.
    pub fn from(&self, slot: usize) -> usize {
        self.back.get(slot).copied().unwrap_or(slot)
    }

    /// This renaming, and `next` after it.
    pub fn then(&self, next: &Renaming) -> Renaming {
        let forward: Vec<usize> = self.forward.iter().map(|slot| next.to(*slot)).collect();
        let back: Vec<usize> = next.back.iter().map(|slot| self.from(*slot)).collect();
        Renaming { forward, back }
    }

    /// The renaming that undoes this one.
    pub fn inverse(&self) -> Renaming {
        Renaming {
            forward: self.back.clone(),
            back: self.forward.clone(),
        }
    }
}

/*@ data { @*/

/// What a move did besides giving a next state: the branches of the step it went down, by index into
/// `AppFacts::branches`, and whether a send's receiver refused it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Taken {
    marks: Vec<bool>,
    refused_send: bool,
}

/*@ } @*/

impl Taken {
    /// None taken yet, out of this many branches.
    pub fn none_of(branches: usize) -> Self {
        // With no memory for its marks, every branch reads as never taken, which errs the safe way.
        let mut marks = Vec::new();
        if marks.try_reserve_exact(branches).is_ok() {
            marks.resize(branches, false);
        }
        Self {
            marks,
            refused_send: false,
        }
    }

    /// Notes that a move went down this branch.
    pub fn mark(&mut self, branch: usize) {
        if let Some(mark) = self.marks.get_mut(branch) {
            *mark = true;
        }
    }

    pub fn was_taken(&self, branch: usize) -> bool {
        self.marks.get(branch).copied().unwrap_or(false)
    }

    /// Notes that this move delivered a send and its receiver refused it (S-WORK-12).
    pub fn refuse_send(&mut self) {
        self.refused_send = true;
    }

    /// Whether a send was refused since this was last asked.
    pub fn take_refused_send(&mut self) -> bool {
        core::mem::take(&mut self.refused_send)
    }
}

/*@ data { @*/

/// What a rule says of one state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleAt {
    /// Nothing to report: a safety rule holds here, or a liveness rule neither asks nor is answered.
    Holds,
    /// A safety rule is broken in this state.
    Broken,
    /// A liveness rule asks for something that this state has not given.
    Waiting,
    /// What a liveness rule asks for has happened in this state.
    Answered,
}

/*@ } @*/

// ---- which follow-on may go next ----

/*@ data { @*/

/// What kind of work a pending row is, and so how it is ordered against the other rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FollowOn {
    /// A timer's fire, which waits for nothing but its own time.
    Timer,
    /// An intent or a message, in the log order of the actor that sent it (S-WORK-05). An intent is a
    /// message from an actor to itself.
    Queued { from: u64, to: u64 },
    /// The answer to a module or an outside call, which comes when it comes.
    Answer,
}

/// One pending follow-on of a state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingRow<M> {
    pub follow_on: FollowOn,
    /// Where the row sits in the log of the actor that wrote it, a commit's rows counting in their order.
    pub position: u64,
    /// The row's record is quarantined, so the row waits until it is released (S-EVOLVE-15).
    pub held: bool,
    /// For a send marked journal-only, its sentence. A send with none claims its receiver never refuses
    /// it, and a run where the receiver does is returned as false (S-WORK-12).
    pub journal_only: Option<String>,
    /// The move that delivers this row, which is also what the row is known by. So a timer that arms
    /// itself again names its arming here: the next arming is a new row, not this one still pending.
    pub delivers: M,
}

/*@ } @*/

/// S-WORK-12: which pending follow-on may go next. This is the one statement of delivery order, called
/// by the actor machine and the explorer. Each of the rows it returns may go next, whichever other
/// allowed move lands first, and each goes as a move of its own.
///
/// A held row does not go. Intents and messages from one actor to one actor go in the sender's log
/// order, so a row waits for every older row of its lane, a held one included. Timers and answers wait
/// for no other row.
pub fn may_go_next<M>(rows: &[PendingRow<M>]) -> Vec<&PendingRow<M>> {
    let waits = |row: &PendingRow<M>| match row.follow_on {
        FollowOn::Timer | FollowOn::Answer => false,
        FollowOn::Queued { .. } => rows
            .iter()
            .any(|older| older.follow_on == row.follow_on && older.position < row.position),
    };
    rows.iter().filter(|row| !row.held && !waits(row)).collect()
}

/// The one fairness predicate (S-VERIFY-04). `cycle` holds the pending rows of each state a run keeps
/// coming back to, one entry for each, and a run that stops and stays in one state is a cycle of one.
///
/// The run is fair when no row that `may_go_next` allows in every one of those states stays pending
/// throughout. So a due timer fires or its give-up is journaled, a queued follow-on is delivered or ends
/// in a journaled outcome, and every outside call ends in an outcome, each of which takes its row away.
/// A held row is not owed, nor is a row behind one: a release is a person's move, and a liveness rule
/// may never assume that a person or an agent acts. The answer does not depend on where the cycle starts.
pub fn run_is_fair<M: PartialEq>(cycle: &[Vec<PendingRow<M>>]) -> bool {
    let Some((first, rest)) = cycle.split_first() else {
        return true;
    };
    let may_go_throughout = |row: &&PendingRow<M>| {
        rest.iter()
            .all(|rows| may_go_next(rows).iter().any(|other| other.delivers == row.delivers))
    };
    !may_go_next(first).iter().any(may_go_throughout)
}

// ---- the step ----

/*@ verus! { @*/

/*@
/// `step`, as a proof reads it: a step takes no input but its state and its move, so what it gave once
/// is what it gives.
pub uninterp spec fn gives<Step, State, Move>(step: Step, state: State, one_move: Move, next: State) -> bool;

/// `start`, as a proof reads it.
pub uninterp spec fn starts_at<Step, Value, State>(step: Step, instance: Instance<Value>) -> Seq<State>;

/// `rule_at`, as a proof reads it.
pub uninterp spec fn says_of<Step, State>(step: Step, rule: usize, state: State) -> RuleAt;

/// Is this move one that `offered_moves` gives for this state?
pub uninterp spec fn offers<Step, Value, State, Move>(
    step: Step,
    instance: Instance<Value>,
    state: State,
    one_move: Move,
) -> bool;
@*/

/// A step function, as the search and the reference checkers drive it.
///
/// The search stores states as the bytes `encode` gives and never looks inside them. Renaming the
/// records of a type must change nothing the step can tell: stepping a renamed state with the renamed
/// move gives the renamed result, and a rule reads the same in both. Every run the explorer reports is
/// replayed through `step`, so a step that breaks this fails as a checker defect and not as a false bug.
pub trait ExploreStep: Sized {
    type State: Clone;
    /// One move, an app's or a follow-on's. The step takes both.
    type Move: Clone + PartialEq + core::fmt::Debug;
    type Value: InputValue;

    /// The rules, actions, branches, inputs and record types of the app.
    fn facts(&self) -> AppFacts<Self::Value>;

    /// The states a run may start from.
    fn start(&self, instance: &Instance<Self::Value>) -> Vec<Self::State> /*@ named starts @*/
    /*@ ensures starts@ == starts_at(*self, *instance), @*/;

    /// Every move anyone but the kernel may try here, an app's actions with each input value in the
    /// instance. The step may refuse any of them.
    fn app_moves(&self, instance: &Instance<Self::Value>, state: &Self::State, moves: &mut Vec<Self::Move>);

    /// The state's pending follow-ons.
    fn pending(&self, state: &Self::State, rows: &mut Vec<PendingRow<Self::Move>>);

    /// One move and no more, or `None` if the step refuses it here. Every state a record passes through
    /// stays visible, so this never runs a follow-on on the way (S-WORK-12).
    ///
    /// A send whose receiver refuses it, for its guard, its status, an absent record or an id already held,
    /// still commits: this gives the state with the refusal journaled and the row gone, and calls
    /// `Taken::refuse_send`.
    fn step(&self, state: &Self::State, one_move: &Self::Move, taken: &mut Taken) -> Option<Self::State> /*@ named next @*/
    /*@ ensures next matches Some(next) ==> gives(*self, *state, *one_move, next), @*/;

    /// Which of `AppFacts::actions` this move belongs to.
    fn action_of(&self, one_move: &Self::Move) -> usize;

    /// What one of `AppFacts::rules` says of this state.
    fn rule_at(&self, rule: usize, state: &Self::State) -> RuleAt /*@ named says @*/
    /*@ ensures says == says_of(*self, rule, *state), @*/;

    /// Appends the state's full canonical bytes, as they would be with its record slots renamed.
    fn encode(&self, state: &Self::State, renaming: &Renaming, bytes: &mut Vec<u8>);

    /// The state whose bytes `encode` gave, or `None` if these are not such bytes.
    fn decode(&self, bytes: &[u8]) -> Option<Self::State>;

    /// The same move on the renamed records.
    fn rename_move(&self, one_move: &Self::Move, renaming: &Renaming) -> Self::Move;
}

/// What a state offers, for what reads the moves from `offered_moves` below.
pub trait Offers: ExploreStep {
    fn offered(&self, instance: &Instance<Self::Value>, state: &Self::State, moves: &mut Vec<Self::Move>)
    /*@
        ensures
            forall|at: int| 0 <= at < final(moves)@.len()
                ==> offers(*self, *instance, *state, #[trigger] final(moves)@[at]),
    @*/;
}

/*@ } @*/

impl<S: ExploreStep> Offers for S {
    fn offered(&self, instance: &Instance<S::Value>, state: &S::State, moves: &mut Vec<S::Move>) {
        offered_moves(self, instance, state, moves);
    }
}

/// Every move a state offers: the app's, then the follow-ons that `may_go_next` allows. Search and
/// replay both read the moves from here, and so does anything else that drives the step.
///
/// A timer's give-up is not one of them. It is the kernel's commit and not the step's move, it writes no
/// record of the app (S-WORK-03), and only a proof must hold on it, since a search gives no verdict
/// (S-VERIFY-03). So a rule false only on a give-up gets no run from here and is not proven either.
/// `proofs/lean/translation/Translation.lean` says what follows from that.
pub fn offered_moves<S: ExploreStep>(
    step: &S,
    instance: &Instance<S::Value>,
    state: &S::State,
    moves: &mut Vec<S::Move>,
) {
    moves.clear();
    step.app_moves(instance, state, moves);
    let mut rows = Vec::new();
    step.pending(state, &mut rows);
    moves.extend(may_go_next(&rows).into_iter().map(|row| row.delivers.clone()));
}
