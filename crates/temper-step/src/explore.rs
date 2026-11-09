//! What the explorer asks of a step function, and the two delivery rules it shares with the kernel.
//!
//! `ExploreStep` is all the search in `temper-check` knows about an app. The one step over values
//! implements it (`temper_admission::explore_app`), and so can any small step function, so the search and its renaming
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
    /// How many records of each type it names the rule takes to break, past what naming and comparing them holds: a
    /// number it compares a count of them with. None says 0.
    pub at_least: usize,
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
    /*@
    /// What each of these gives, a function of what it reads, and `docs/TRUSTED-BASE.md` says why that is taken.
    closed spec fn first_value() -> Self {
        vstd::pervasive::arbitrary()
    }

    closed spec fn one_below(self) -> Option<Self> {
        vstd::pervasive::arbitrary()
    }

    closed spec fn one_above(self) -> Option<Self> {
        vstd::pervasive::arbitrary()
    }

    closed spec fn of_slot(slot: usize) -> Self {
        vstd::pervasive::arbitrary()
    }
    @*/

    /// What to try when no guard or rule compares the input with anything.
    fn first() -> Self /*@ named made @*/
    /*@ ensures made == Self::first_value(), @*/;
    fn minus_one(&self) -> Option<Self> /*@ named made @*/
    /*@ ensures made == (*self).one_below(), @*/;
    fn plus_one(&self) -> Option<Self> /*@ named made @*/
    /*@ ensures made == (*self).one_above(), @*/;
    /// The id whose record is in this slot. Past the last slot, it is an id no record has.
    fn id(slot: usize) -> Self /*@ named made @*/
    /*@ ensures made == Self::of_slot(slot), @*/;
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

/*@ verus! { @*/

/*@
/// The first of these of this type gives these slots, or none does and there are none.
pub open spec fn slots_are(records: Seq<RecordSlots>, record_type: usize, first: usize, past: usize) -> bool {
    ||| exists|at: int| {
        &&& 0 <= at < records.len()
        &&& (#[trigger] records[at]).record_type == record_type
        &&& forall|before: int| 0 <= before < at ==> (#[trigger] records[before]).record_type != record_type
        &&& first == records[at].first_slot
        &&& past as int == if records[at].first_slot + records[at].count > usize::MAX { usize::MAX as int } else { records[at].first_slot + records[at].count }
    }
    ||| first == 0 && past == 0 && forall|at: int| 0 <= at < records.len() ==> (#[trigger] records[at]).record_type != record_type
}
@*/

impl<V> Instance<V> {
    /// The slots of one type, none if this instance has no record of it.
    pub fn slots_of(&self, record_type: usize) -> core::ops::Range<usize> /*@ named slots @*/
    /*@ ensures slots_are(self.records@, record_type, slots.start, slots.end), @*/ {
        for records in /*@ it: @*/ self.records.iter()
        /*@
            invariant
                forall|before: int| 0 <= before < it.index@ ==> (#[trigger] self.records@[before]).record_type != record_type,
        @*/
        {
            /*@ proof { assert(self.records@[it.index@ as int] == *records); } @*/
            if records.record_type == record_type {
                let slots = records.first_slot..records.first_slot.saturating_add(records.count);
                /*@
                proof {
                    let at = it.index@ as int;
                    assert(self.records@[at].record_type == record_type);
                }
                @*/
                return slots;
            }
        }
        0..0
    }

    /// How many record slots there are, of every type.
    pub fn slot_count(&self) -> usize {
        let mut total = 0_usize;
        for records in self.records.iter() {
            total = total.saturating_add(records.count);
        }
        total
    }

    /// How many values to try for one input, none if this instance has none.
    pub fn how_many_values_of(&self, input: usize) -> usize {
        let mut found = None;
        for values in self.inputs.iter() {
            if found.is_none() && values.input == input {
                found = Some(values.values.len());
            }
        }
        found.unwrap_or(0)
    }
}

/*@ } @*/

impl<V> Instance<V> {
    /// The values to try for one input, none if this instance has none.
    pub fn values_of(&self, input: usize) -> &[V] {
        let found = self.inputs.iter().find(|values| values.input == input);
        found.map_or(&[], |values| values.values.as_slice())
    }
}

/*@ data { @*/

/// A renaming of record slots, each slot only ever to a slot of its own type.
#[derive(Debug, PartialEq, Eq)]
pub struct Renaming {
    /// Where each slot goes.
    forward: Vec<usize>,
    /// What comes to each slot.
    back: Vec<usize>,
}

/*@ } @*/

/*@ verus! { @*/

impl Renaming {
    /*@
    /// This renaming sends each of this many slots to itself: it renames nothing.
    pub closed spec fn renames_nothing(&self, slots: nat) -> bool {
        &&& self.forward@.len() == slots
        &&& self.back@.len() == slots
        &&& forall|slot: int| 0 <= slot < slots ==> self.forward@[slot] == slot && self.back@[slot] == slot
    }
    @*/

    /// Does it send each slot to itself?
    pub fn leaves_every_slot(&self) -> bool /*@ named same @*/
    /*@ ensures same ==> exists|slots: nat| self.renames_nothing(slots), @*/ {
        if self.forward.len() != self.back.len() {
            return false;
        }
        for slot in 0..self.forward.len()
        /*@
            invariant
                self.forward@.len() == self.back@.len(),
                forall|earlier: int| 0 <= earlier < slot ==> self.forward@[earlier] == earlier && self.back@[earlier] == earlier,
        @*/
        {
            if self.forward.get(slot).copied() != Some(slot) || self.back.get(slot).copied() != Some(slot) {
                return false;
            }
        }
        /*@ proof { assert(self.renames_nothing(self.forward@.len() as nat)); } @*/
        true
    }

    /// Leaves every slot where it is.
    pub fn identity(slots: usize) -> Self /*@ named same @*/
    /*@ ensures same.renames_nothing(slots as nat), @*/ {
        let mut forward = Vec::new();
        let mut back = Vec::new();
        for slot in 0..slots
        /*@
            invariant
                forward@.len() == slot,
                back@.len() == slot,
                forall|earlier: int| 0 <= earlier < slot ==> forward@[earlier] == earlier && back@[earlier] == earlier,
        @*/
        {
            forward.push(slot);
            back.push(slot);
        }
        Self { forward, back }
    }
}

/*@ } @*/

/*@ verus! { @*/

/*@
/// Each of these slots goes to one of them, and no two to one.
pub open spec fn are_a_renaming(forward: Seq<usize>) -> bool {
    &&& forall|slot: int| 0 <= slot < forward.len() ==> #[trigger] forward[slot] < forward.len()
    &&& forall|one: int, two: int| 0 <= one < two < forward.len() ==> forward[one] != forward[two]
}

/// Each of these slots goes to itself.
pub open spec fn are_their_own(forward: Seq<usize>) -> bool {
    forall|slot: int| 0 <= slot < forward.len() ==> #[trigger] forward[slot] == slot
}
@*/

impl Renaming {
    /*@
    /// Where each slot goes.
    pub closed spec fn sends(&self) -> Seq<usize> {
        self.forward@
    }
    @*/

    /// The renaming that sends each slot `i` to `forward[i]`, if that is one.
    pub fn sending(forward: Vec<usize>) -> Option<Self> /*@ named made @*/
    /*@
        ensures
            made matches Some(renaming) ==> renaming.sends() == forward@ && are_a_renaming(forward@),
            are_their_own(forward@) ==> (made matches Some(renaming) && renaming.renames_nothing(forward@.len() as nat)),
    @*/ {
        let length = forward.len();
        let mut comes: Vec<usize> = Vec::new();
        let mut target: usize = 0;
        while target < length
        /*@
            invariant
                length == forward@.len(),
                target <= length,
                comes@.len() == target,
                forall|one: int| 0 <= one < target ==> forward@[#[trigger] comes@[one] as int] == one && comes@[one] < length,
                forall|one: int, slot: int| 0 <= one < target && 0 <= slot < length && forward@[slot] == one ==> comes@[one] == slot,
                are_their_own(forward@) ==> forall|one: int| 0 <= one < target ==> #[trigger] comes@[one] == one,
            decreases length - target,
        @*/
        {
            /*@ let ghost held = comes@; @*/
            let slot = Self::the_one_sent_to(forward.as_slice(), target)?;
            comes.push(slot);
            /*@
            proof {
                assert forall|one: int| 0 <= one < target + 1 implies forward@[#[trigger] comes@[one] as int] == one && comes@[one] < length by {
                    if one < target {
                        assert(comes@[one] == held[one]);
                    }
                }
                assert forall|one: int, other: int| 0 <= one < target + 1 && 0 <= other < length && forward@[other] == one implies comes@[one] == other by {
                    if one < target {
                        assert(comes@[one] == held[one]);
                    }
                }
                if are_their_own(forward@) {
                    assert forall|one: int| 0 <= one < target + 1 implies #[trigger] comes@[one] == one by {
                        if one < target {
                            assert(comes@[one] == held[one]);
                        } else {
                            assert(forward@[comes@[one] as int] == one);
                            assert(forward@[comes@[one] as int] == comes@[one]);
                        }
                    }
                }
            }
            @*/
            target = target.saturating_add(1);
        }
        let mut slot: usize = 0;
        while slot < length
        /*@
            invariant
                length == forward@.len(),
                slot <= length,
                forall|one: int| 0 <= one < slot ==> #[trigger] forward@[one] < length,
                comes@.len() == length,
                forall|one: int, other: int| 0 <= one < length && 0 <= other < length && forward@[other] == one ==> comes@[one] == other,
            decreases length - slot,
        @*/
        {
            let place = match forward.get(slot) {
                Some(place) => *place,
                None => length,
            };
            /*@ proof { assert(forward@[slot as int] == place); } @*/
            if place >= length {
                /*@ proof { if are_their_own(forward@) { assert(forward@[slot as int] == slot); } } @*/
                return None;
            }
            slot = slot.saturating_add(1);
        }
        /*@
        proof {
            assert forall|one: int, two: int| 0 <= one < two < forward@.len() implies forward@[one] != forward@[two] by {
                if forward@[one] == forward@[two] {
                    let place = forward@[one] as int;
                    assert(forward@[one] < length);
                    assert(comes@[place] == one);
                    assert(comes@[place] == two);
                }
            }
        }
        @*/
        Some(Self { forward, back: comes })
    }

    /// The one slot that goes to this target, if just one does.
    fn the_one_sent_to(forward: &[usize], target: usize) -> Option<usize> /*@ named found @*/
    /*@
        ensures
            found matches Some(slot) ==> {
                &&& slot < forward@.len()
                &&& forward@[slot as int] == target
                &&& forall|other: int| 0 <= other < forward@.len() && forward@[other] == target ==> other == slot
            },
            are_their_own(forward@) && target < forward@.len() ==> found is Some,
    @*/ {
        let mut found: Option<usize> = None;
        let mut slot: usize = 0;
        while slot < forward.len()
        /*@
            invariant
                slot <= forward@.len(),
                match found {
                    Some(one) => one < slot && forward@[one as int] == target
                        && forall|other: int| 0 <= other < slot && forward@[other] == target ==> other == one,
                    None => forall|other: int| 0 <= other < slot ==> #[trigger] forward@[other] != target,
                },
            decreases forward@.len() - slot,
        @*/
        {
            if let Some(place) = forward.get(slot) {
                /*@ proof { assert(forward@[slot as int] == *place); } @*/
                if *place == target {
                    if found.is_some() {
                        /*@ proof { if are_their_own(forward@) { let one = found->0; assert(forward@[one as int] == one); assert(forward@[slot as int] == slot); } } @*/
                        return None;
                    }
                    found = Some(slot);
                }
            }
            slot = slot.saturating_add(1);
        }
        /*@
        proof {
            if are_their_own(forward@) && target < forward@.len() {
                assert(forward@[target as int] == target);
            }
        }
        @*/
        found
    }
}

/*@ } @*/

/*@ verus! { @*/

impl Clone for Renaming {
    fn clone(&self) -> Self {
        Renaming {
            forward: self.forward.clone(),
            back: self.back.clone(),
        }
    }
}

impl Renaming {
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
        let mut forward = Vec::new();
        for slot in /*@ it: @*/ self.forward.iter() {
            forward.push(next.to(*slot));
        }
        let mut back = Vec::new();
        for slot in /*@ it: @*/ next.back.iter() {
            back.push(self.from(*slot));
        }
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

/*@ } @*/

/*@ data { @*/

/// What a move did besides giving a next state: the branches of the step it went down, by index into
/// `AppFacts::branches`, whether a send's receiver refused it, and whether its next state only journals
/// that its action was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Taken {
    marks: Vec<bool>,
    refused_send: bool,
    refused_action: bool,
}

/*@ } @*/

impl Taken {
    /// Notes that a move went down this branch.
    pub fn mark(&mut self, branch: usize) {
        if let Some(mark) = self.marks.get_mut(branch) {
            *mark = true;
        }
    }

    /// Notes that this move delivered a send and its receiver refused it (S-WORK-12).
    pub fn refuse_send(&mut self) {
        self.refused_send = true;
    }
}

/*@ verus! { @*/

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
            refused_action: false,
        }
    }

    /// A copy of these marks.
    pub fn copied(&self) -> Self /*@ named copy @*/
    /*@ ensures copy.same_marks(*self), @*/ {
        let mut marks = Vec::new();
        for mark in /*@ it: @*/ self.marks.iter()
        /*@ invariant marks@ == self.marks@.take(it.index@ as int), @*/
        {
            /*@ proof { assert(self.marks@[it.index@ as int] == *mark); } @*/
            /*@ let ghost at = it.index@ as int; @*/
            marks.push(*mark);
            /*@ proof { assert(marks@ =~= self.marks@.take(at + 1)); } @*/
        }
        /*@ proof { assert(self.marks@.take(self.marks@.len() as int) =~= self.marks@); } @*/
        Self {
            marks,
            refused_send: self.refused_send,
            refused_action: self.refused_action,
        }
    }

    pub fn was_taken(&self, branch: usize) -> bool /*@ named taken @*/
    /*@ ensures taken == self.went_down(branch as int), @*/ {
        self.marks.get(branch).copied().unwrap_or(false)
    }

    /*@
    /// How many branches this has room to say of. With no memory for its marks it says of none.
    pub closed spec fn notes(&self) -> nat {
        self.marks@.len()
    }

    /// It says a move went down this branch.
    pub closed spec fn went_down(&self, branch: int) -> bool {
        0 <= branch < self.marks@.len() && self.marks@[branch]
    }

    /// It says of branches what that one says.
    pub open spec fn same_marks(&self, other: Taken) -> bool {
        &&& self.notes() == other.notes()
        &&& forall|branch: int| #[trigger] self.went_down(branch) ==> other.went_down(branch)
        &&& forall|branch: int| #[trigger] other.went_down(branch) ==> self.went_down(branch)
    }

    /// An action was refused since this was last asked.
    pub closed spec fn holds_a_refused_action(&self) -> bool {
        self.refused_action
    }
    @*/

    /// Whether a send was refused since this was last asked.
    pub fn take_refused_send(&mut self) -> bool
/*@ ensures final(self).same_marks(*old(self)), @*/ {
        let refused = self.refused_send;
        self.refused_send = false;
        refused
    }

    /// Whether an action was refused since this was last asked.
    pub fn take_refused_action(&mut self) -> bool /*@ named refused @*/
    /*@
        ensures
            refused == old(self).holds_a_refused_action(),
            !final(self).holds_a_refused_action(),
            final(self).same_marks(*old(self)),
    @*/ {
        let refused = self.refused_action;
        self.refused_action = false;
        refused
    }

    /// Notes that this move's action was refused, though its row goes and the next state is a state: a
    /// follow-on that commits its refusal. So this move does not show its action enabled (S-VERIFY-04).
    pub fn refuse_action(&mut self) {
        self.refused_action = true;
    }
}

/*@ } @*/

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

/*@ verus! { @*/

/*@
/// Is an older row of its lane still there? Timers and answers have no lane.
pub open spec fn waits_for_older<M>(rows: Seq<PendingRow<M>>, row: PendingRow<M>) -> bool {
    row.follow_on is Queued && exists|older: int| {
        &&& 0 <= older < rows.len()
        &&& #[trigger] rows[older].follow_on == row.follow_on
        &&& rows[older].position < row.position
    }
}

/// S-WORK-12's rule, as what follows states it.
pub open spec fn may_go<M>(rows: Seq<PendingRow<M>>, row: PendingRow<M>) -> bool {
    !row.held && !waits_for_older(rows, row)
}
@*/

fn waits<M>(rows: &[PendingRow<M>], row: &PendingRow<M>) -> bool /*@ named waits @*/
/*@ ensures waits == waits_for_older(rows@, *row), @*/
{
    match row.follow_on {
        FollowOn::Timer | FollowOn::Answer => false,
        FollowOn::Queued { from, to } => {
            let mut found = false;
            for older in /*@ it: @*/ rows.iter()
            /*@
                invariant
                    row.follow_on == (FollowOn::Queued { from, to }),
                    found == exists|at: int| {
                        &&& 0 <= at < it.index@
                        &&& #[trigger] rows@[at].follow_on == row.follow_on
                        &&& rows@[at].position < row.position
                    },
            @*/
            {
                let same_lane = match older.follow_on {
                    FollowOn::Queued {
                        from: its_from,
                        to: its_to,
                    } => its_from == from && its_to == to,
                    FollowOn::Timer | FollowOn::Answer => false,
                };
                /*@
                proof {
                    assert(rows@[it.index@ as int] == *older);
                    assert(same_lane == (older.follow_on == row.follow_on));
                }
                @*/
                if same_lane && older.position < row.position {
                    found = true;
                }
            }
            found
        }
    }
}

/// S-WORK-12: which pending follow-on may go next. This is the one statement of delivery order, called
/// by the actor machine and the explorer. Each of the rows it returns may go next, whichever other
/// allowed move lands first, and each goes as a move of its own.
///
/// A held row does not go. Intents and messages from one actor to one actor go in the sender's log
/// order, so a row waits for every older row of its lane, a held one included. Timers and answers wait
/// for no other row.
pub fn may_go_next<M>(rows: &[PendingRow<M>]) -> Vec<&PendingRow<M>> /*@ named allowed @*/
/*@
    ensures
        forall|at: int| 0 <= at < allowed@.len() ==> {
            &&& rows@.contains(*#[trigger] allowed@[at])
            &&& may_go(rows@, *allowed@[at])
        },
        forall|at: int| 0 <= at < rows@.len() && may_go(rows@, #[trigger] rows@[at]) ==> allowed@.contains(&rows@[at]),
@*/
{
    let mut allowed: Vec<&PendingRow<M>> = Vec::new();
    for row in /*@ it: @*/ rows.iter()
    /*@
        invariant
            forall|at: int| 0 <= at < allowed@.len() ==> {
                &&& rows@.contains(*#[trigger] allowed@[at])
                &&& may_go(rows@, *allowed@[at])
            },
            forall|at: int| 0 <= at < it.index@ && may_go(rows@, #[trigger] rows@[at]) ==> allowed@.contains(&rows@[at]),
    @*/
    {
        /*@ let ghost so_far = allowed@; @*/
        /*@ proof { assert(rows@[it.index@ as int] == *row); } @*/
        if !row.held && !waits(rows, row) {
            allowed.push(row);
            /*@
            proof {
                assert(allowed@.last() == row);
                assert forall|at: int| 0 <= at < it.index@ + 1 && may_go(rows@, #[trigger] rows@[at])
                    implies allowed@.contains(&rows@[at]) by {
                    if at < it.index@ {
                        let place = choose|place: int| 0 <= place < so_far.len() && so_far[place] == &rows@[at];
                        assert(allowed@[place] == so_far[place]);
                    } else {
                        assert(allowed@[so_far.len() as int] == &rows@[at]);
                    }
                }
            }
            @*/
        }
    }
    allowed
}

/*@ } @*/

/*@ verus! { @*/

/*@
/// No row allowed among these delivers what this row does.
pub open spec fn delivered_by_none<M: PartialEq>(row: PendingRow<M>, rows: Vec<PendingRow<M>>) -> bool {
    forall|other: PendingRow<M>| #[trigger] rows@.contains(other) && may_go(rows@, other)
        ==> call_ensures(M::eq, (&other.delivers, &row.delivers), false)
}

/// This row stops being allowed, or is delivered by no allowed row, in some state of the cycle: it is not owed
/// throughout.
pub open spec fn stays_not_owed<M: PartialEq>(row: PendingRow<M>, cycle: Seq<Vec<PendingRow<M>>>) -> bool {
    exists|at: int| 1 <= at < cycle.len() && delivered_by_none(row, #[trigger] cycle[at])
}

/// No row allowed in every state of the cycle stays pending throughout.
pub open spec fn is_fair<M: PartialEq>(cycle: Seq<Vec<PendingRow<M>>>) -> bool {
    cycle.len() == 0 || forall|row: PendingRow<M>| #[trigger] cycle[0]@.contains(row) && may_go(cycle[0]@, row)
        ==> stays_not_owed(row, cycle)
}

/// What this row delivers is delivered by a row allowed among these.
pub open spec fn delivered_by_one<M: PartialEq>(row: PendingRow<M>, rows: Vec<PendingRow<M>>) -> bool {
    exists|other: PendingRow<M>| {
        &&& #[trigger] rows@.contains(other)
        &&& may_go(rows@, other)
        &&& call_ensures(M::eq, (&other.delivers, &row.delivers), true)
    }
}

/// This row is allowed in the first of these states, and what it delivers is still owed in each of the rest: what
/// makes a cycle unfair.
pub open spec fn stays_owed<M: PartialEq>(row: PendingRow<M>, cycle: Seq<Vec<PendingRow<M>>>) -> bool {
    &&& cycle.len() > 0
    &&& cycle[0]@.contains(row)
    &&& may_go(cycle[0]@, row)
    &&& forall|at: int| 1 <= at < cycle.len() ==> delivered_by_one(row, #[trigger] cycle[at])
}
@*/

/// The one fairness predicate (S-VERIFY-04). `cycle` holds the pending rows of each state a run keeps
/// coming back to, one entry for each, and a run that stops and stays in one state is a cycle of one.
///
/// The run is fair when no row that `may_go_next` allows in every one of those states stays pending
/// throughout. So a due timer fires or its give-up is journaled, a queued follow-on is delivered or ends
/// in a journaled outcome, and every outside call ends in an outcome, each of which takes its row away.
/// A held row is not owed, nor is a row behind one: a release is a person's move, and a liveness rule
/// may never assume that a person or an agent acts. The answer does not depend on where the cycle starts.
pub fn run_is_fair<M: PartialEq>(cycle: &[Vec<PendingRow<M>>]) -> bool /*@ named fair @*/
/*@
    ensures
        fair ==> is_fair(cycle@),
        !fair ==> exists|row: PendingRow<M>| stays_owed(row, cycle@),
@*/
{
    let Some(first) = cycle.first() else {
        return true;
    };
    let allowed = may_go_next(first.as_slice());
    for row in /*@ it: @*/ allowed.iter()
    /*@
        invariant
            cycle@.len() > 0,
            *first == cycle@[0],
            forall|row: PendingRow<M>| #[trigger] first@.contains(row) && may_go(first@, row) ==> allowed@.contains(&row),
            forall|at: int| 0 <= at < it.index@ ==> stays_not_owed(*allowed@[at], cycle@),
            forall|at: int| 0 <= at < allowed@.len() ==> {
                &&& first@.contains(*#[trigger] allowed@[at])
                &&& may_go(first@, *allowed@[at])
            },
    @*/
    {
        if goes_throughout(*row, cycle) {
            /*@
            proof {
                assert(*allowed@[it.index@ as int] == **row);
                assert(first@.contains(**row));
                assert(stays_owed(**row, cycle@));
            }
            @*/
            return false;
        }
        /*@ proof { assert(*allowed@[it.index@ as int] == **row); } @*/
    }
    /*@
    proof {
        assert forall|row: PendingRow<M>| #[trigger] first@.contains(row) && may_go(first@, row)
            implies stays_not_owed(row, cycle@) by {
            let at = choose|at: int| 0 <= at < allowed@.len() && allowed@[at] == &row;
            assert(*allowed@[at] == row);
        }
    }
    @*/
    true
}

/// Does this row stay allowed in every state of the cycle past the first?
fn goes_throughout<M: PartialEq>(row: &PendingRow<M>, cycle: &[Vec<PendingRow<M>>]) -> bool /*@ named goes @*/
/*@
    requires
        cycle@.len() > 0,
    ensures
        !goes ==> stays_not_owed(*row, cycle@),
        goes ==> forall|at: int| 1 <= at < cycle@.len() ==> delivered_by_one(*row, #[trigger] cycle@[at]),
@*/
{
    for at in 1..cycle.len()
    /*@
        invariant
            forall|before: int| 1 <= before < at ==> delivered_by_one(*row, #[trigger] cycle@[before]),
    @*/
    {
        let Some(rows) = cycle.get(at) else {
            return true;
        };
        /*@ proof { assert(cycle@[at as int] == *rows); } @*/
        if !one_of_them_delivers(row, rows.as_slice()) {
            /*@ proof { assert(cycle@[at as int] == *rows); assert(delivered_by_none(*row, cycle@[at as int])); } @*/
            return false;
        }
    }
    true
}

/// Is what this row delivers delivered by a row allowed among these?
fn one_of_them_delivers<M: PartialEq>(row: &PendingRow<M>, rows: &[PendingRow<M>]) -> bool /*@ named found @*/
/*@
    ensures
        !found ==> forall|other: PendingRow<M>| #[trigger] rows@.contains(other) && may_go(rows@, other)
            ==> call_ensures(M::eq, (&other.delivers, &row.delivers), false),
        found ==> exists|other: PendingRow<M>| {
            &&& #[trigger] rows@.contains(other)
            &&& may_go(rows@, other)
            &&& call_ensures(M::eq, (&other.delivers, &row.delivers), true)
        },
@*/
{
    let allowed = may_go_next(rows);
    for other in /*@ it: @*/ allowed.iter()
    /*@
        invariant
            forall|at: int| 0 <= at < it.index@ ==> call_ensures(M::eq, (&allowed@[at].delivers, &row.delivers), false),
            forall|at: int| 0 <= at < allowed@.len() ==> {
                &&& rows@.contains(*#[trigger] allowed@[at])
                &&& may_go(rows@, *allowed@[at])
            },
    @*/
    {
        /*@ proof { assert(allowed@[it.index@ as int] == *other); } @*/
        if other.delivers.eq(&row.delivers) {
            /*@ proof { assert(allowed@[it.index@ as int] == *other); assert(rows@.contains(**other)); } @*/
            return true;
        }
    }
    /*@
    proof {
        assert forall|other: PendingRow<M>| #[trigger] rows@.contains(other) && may_go(rows@, other)
            implies call_ensures(M::eq, (&other.delivers, &row.delivers), false) by {
            let place = choose|place: int| 0 <= place < rows@.len() && rows@[place] == other;
            assert(allowed@.contains(&rows@[place]));
            let at = choose|at: int| 0 <= at < allowed@.len() && allowed@[at] == &rows@[place];
            assert(allowed@[at].delivers == other.delivers);
        }
    }
    @*/
    false
}

/*@ } @*/

// ---- the step ----

/*@ verus! { @*/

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

    /*@
    /// `step`, as a proof reads it: a step is a function of its state and its move, so what it gave once
    /// it gives again.
    spec fn gives(&self, state: Self::State, one_move: Self::Move, next: Self::State) -> bool;

    /// `start`, as a proof reads it.
    spec fn starts_at(&self, instance: Instance<Self::Value>) -> Seq<Self::State>;

    /// `app_moves`, as a proof reads it.
    spec fn app_moves_at(&self, instance: Instance<Self::Value>, state: Self::State) -> Seq<Self::Move>;

    /// `pending`, as a proof reads it.
    spec fn pending_at(&self, instance: Instance<Self::Value>, state: Self::State) -> Seq<PendingRow<Self::Move>>;

    /// `rule_at`, as a proof reads it.
    spec fn says_of(&self, rule: usize, state: Self::State) -> RuleAt;

    /// `action_of`, as a proof reads it.
    spec fn action_is(&self, one_move: Self::Move) -> usize;

    /// This move goes down this branch from this state, as `step` marks it.
    spec fn goes_down(&self, state: Self::State, one_move: Self::Move, branch: int) -> bool;

    /// The step takes this move only to journal that it refuses it, which `Taken::refuse_action` says.
    spec fn journals_a_refusal(&self, state: Self::State, one_move: Self::Move) -> bool;

    /// `encode`, as a proof reads it.
    spec fn encoded(&self, state: Self::State, renaming: Renaming) -> Seq<u8>;

    /// `decode`, as a proof reads it.
    spec fn decoded(&self, bytes: Seq<u8>) -> Option<Self::State>;
    @*/

    /// The rules, actions, branches, inputs and record types of the app.
    fn facts(&self) -> AppFacts<Self::Value>;

    /// The states a run may start from.
    fn start(&self, instance: &Instance<Self::Value>) -> Vec<Self::State> /*@ named starts @*/
    /*@ ensures starts@ == self.starts_at(*instance), @*/;

    /// Every move anyone but the kernel may try here, an app's actions with each input value in the
    /// instance. The step may refuse any of them.
    fn app_moves(&self, instance: &Instance<Self::Value>, state: &Self::State, moves: &mut Vec<Self::Move>)
    /*@ ensures final(moves)@ == old(moves)@ + self.app_moves_at(*instance, *state), @*/;

    /// The state's pending follow-ons. An answer the outside world gives is a row for each value this instance
    /// gives what its path takes, as a request is, so what a report prints is what runs.
    fn pending(&self, instance: &Instance<Self::Value>, state: &Self::State, rows: &mut Vec<PendingRow<Self::Move>>)
    /*@ ensures final(rows)@ == old(rows)@ + self.pending_at(*instance, *state), @*/;

    /// One move and no more, or `None` if the step refuses it here. Every state a record passes through
    /// stays visible, so this never runs a follow-on on the way (S-WORK-12).
    ///
    /// A send whose receiver refuses it, for its guard, its status, an absent record or an id already held,
    /// still commits: this gives the state with the refusal journaled and the row gone, and calls
    /// `Taken::refuse_send`.
    fn step(&self, state: &Self::State, one_move: &Self::Move, taken: &mut Taken) -> Option<Self::State> /*@ named next @*/
    /*@
        ensures
            next matches Some(next) ==> self.gives(*state, *one_move, next),
            next matches Some(next) ==> forall|other: Self::State| self.gives(*state, *one_move, other) ==> other == next,
            next is None ==> forall|other: Self::State| !self.gives(*state, *one_move, other),
            final(taken).holds_a_refused_action()
                == (old(taken).holds_a_refused_action() || self.journals_a_refusal(*state, *one_move)),
            final(taken).notes() == old(taken).notes(),
            forall|branch: int| #[trigger] final(taken).went_down(branch) ==> old(taken).went_down(branch) || self.goes_down(*state, *one_move, branch),
            forall|branch: int| #[trigger] old(taken).went_down(branch) ==> final(taken).went_down(branch),
            forall|branch: int| 0 <= branch < old(taken).notes() && #[trigger] self.goes_down(*state, *one_move, branch)
                ==> final(taken).went_down(branch),
    @*/;

    /// Can this action run at all in this instance? One on a type the instance holds none of has none of its
    /// assignments tried, so they count against no budget. `AppFacts` says only what an app takes as a whole.
    fn action_runs_in(&self, _action: usize, _instance: &Instance<Self::Value>) -> bool {
        true
    }

    /// Which of `AppFacts::actions` this move belongs to.
    fn action_of(&self, one_move: &Self::Move) -> usize /*@ named action @*/
    /*@ ensures action == self.action_is(*one_move), @*/;

    /// What one of `AppFacts::rules` says of this state.
    fn rule_at(&self, rule: usize, state: &Self::State) -> RuleAt /*@ named says @*/
    /*@ ensures says == self.says_of(rule, *state), @*/;

    /// Appends the state's full canonical bytes, as they would be with its record slots renamed.
    fn encode(&self, state: &Self::State, renaming: &Renaming, bytes: &mut Vec<u8>)
    /*@ ensures final(bytes)@ == old(bytes)@ + self.encoded(*state, *renaming), @*/;

    /// The state whose bytes `encode` gave, or `None` if these are not such bytes.
    fn decode(&self, bytes: &[u8]) -> Option<Self::State> /*@ named state @*/
    /*@ ensures state == self.decoded(bytes@), @*/;

    /// The same move on the renamed records.
    fn rename_move(&self, one_move: &Self::Move, renaming: &Renaming) -> Self::Move;
}

/*@
/// Is this move one that `offered_moves` gives for this state: one of the app's, or a copy of what a
/// pending row delivers, of a row S-WORK-12 lets go?
pub open spec fn offers<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    state: S::State,
    one_move: S::Move,
) -> bool {
    ||| step.app_moves_at(instance, state).contains(one_move)
    ||| exists|row: PendingRow<S::Move>| {
        &&& step.pending_at(instance, state).contains(row)
        &&& may_go(step.pending_at(instance, state), row)
        &&& #[trigger] call_ensures(S::Move::clone, (&row.delivers,), one_move)
    }
}
@*/

/*@
/// These moves leave out no way on from this state: every move of the app's, and a copy of what every row
/// S-WORK-12 lets go delivers.
pub open spec fn offers_all<S: ExploreStep>(
    step: S,
    instance: Instance<S::Value>,
    state: S::State,
    moves: Seq<S::Move>,
) -> bool {
    &&& forall|one_move: S::Move| #[trigger] step.app_moves_at(instance, state).contains(one_move)
        ==> moves.contains(one_move)
    &&& forall|row: PendingRow<S::Move>|
        #[trigger] step.pending_at(instance, state).contains(row) && may_go(step.pending_at(instance, state), row)
        ==> exists|at: int| 0 <= at < moves.len()
            && #[trigger] call_ensures(S::Move::clone, (&row.delivers,), moves[at])
}
@*/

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
)
/*@
    ensures
        forall|at: int| 0 <= at < final(moves)@.len()
            ==> offers(*step, *instance, *state, #[trigger] final(moves)@[at]),
        // And no way on is left out: every move of the app's, and a copy of what every row that may go delivers.
        offers_all(*step, *instance, *state, final(moves)@),
@*/
{
    moves.clear();
    step.app_moves(instance, state, moves);
    /*@
    proof {
        assert forall|at: int| 0 <= at < moves@.len()
            implies offers(*step, *instance, *state, #[trigger] moves@[at]) by {
            assert(step.app_moves_at(*instance, *state)[at] == moves@[at]);
        }
    }
    @*/
    let mut rows = Vec::new();
    step.pending(instance, state, &mut rows);
    /*@ proof { assert(rows@ =~= step.pending_at(*instance, *state)); } @*/
    let allowed = may_go_next(rows.as_slice());
    /*@ let ghost from_the_app = moves@; @*/
    for row in /*@ it: @*/ allowed.iter()
    /*@
        invariant
            rows@ == step.pending_at(*instance, *state),
            forall|at: int| 0 <= at < allowed@.len() ==> {
                &&& rows@.contains(*#[trigger] allowed@[at])
                &&& may_go(rows@, *allowed@[at])
            },
            forall|at: int| 0 <= at < moves@.len()
                ==> offers(*step, *instance, *state, #[trigger] moves@[at]),
            from_the_app == step.app_moves_at(*instance, *state),
            moves@.len() == from_the_app.len() + it.index@,
            forall|at: int| 0 <= at < from_the_app.len() ==> moves@[at] == from_the_app[at],
            forall|at: int| 0 <= at < it.index@ ==> call_ensures(
                S::Move::clone, (&allowed@[at].delivers,), #[trigger] moves@[from_the_app.len() + at],
            ),
    @*/
    {
        let delivers = row.delivers.clone();
        /*@
        proof {
            let the_row = **row;
            assert(*allowed@[it.index@ as int] == the_row);
            assert(call_ensures(S::Move::clone, (&the_row.delivers,), delivers));
            assert(offers(*step, *instance, *state, delivers));
        }
        @*/
        moves.push(delivers);
    }
    /*@
    proof {
        assert forall|one_move: S::Move| #[trigger] step.app_moves_at(*instance, *state).contains(one_move)
            implies moves@.contains(one_move) by {
            let at = choose|at: int| 0 <= at < from_the_app.len() && from_the_app[at] == one_move;
            assert(moves@[at] == one_move);
        }
        assert forall|row: PendingRow<S::Move>|
            #[trigger] step.pending_at(*instance, *state).contains(row) && may_go(step.pending_at(*instance, *state), row)
            implies exists|at: int| 0 <= at < moves@.len()
                && #[trigger] call_ensures(S::Move::clone, (&row.delivers,), moves@[at]) by {
            let in_rows = choose|at: int| 0 <= at < rows@.len() && rows@[at] == row;
            assert(allowed@.contains(&rows@[in_rows]));
            let in_allowed = choose|at: int| 0 <= at < allowed@.len() && allowed@[at] == &rows@[in_rows];
            let place = from_the_app.len() + in_allowed;
            assert(call_ensures(S::Move::clone, (&allowed@[in_allowed].delivers,), moves@[place]));
            assert(call_ensures(S::Move::clone, (&row.delivers,), moves@[place]));
        }
    }
    @*/
}

/*@ } @*/
