//! Action: one row of the app's transition table (S-IR-04).
//!
//! Every effect reads the records as they were before the move, so the next state is one expression
//! the prover reads directly, and the guard and effects read only the records of the action's own
//! actor. An action reaches anything else by a follow-on, a later move or a call after the commit.

use alloc::boxed::Box;
use alloc::vec::Vec;

use crate::kinds::Sentence;
use crate::kinds::expr::Expr;
use crate::kinds::message::AppMessage;
use crate::kinds::policy::Grantable;
use crate::schema::InputSchema;
use crate::sorted::SortedMap;
use crate::values::Name;
//@ use vstd::prelude::*;

//@ verus! {

/*~ data { ~*/

/// One row of the transition table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub name: Name,
    /// The record type this action moves, which says which actor it runs in.
    pub record: Name,
    pub sources: Sources,
    /// Its closed input schema, apart from the record's fields (S-IR-06).
    pub input: InputSchema,
    /// A chain of conditions, each with its sentence.
    pub guard: Vec<Require>,
    pub effects: Vec<Effect>,
    pub follow_ons: Vec<FollowOn>,
    /// May another app message this action (S-TENANT-02)? Off unless the spec says so.
    pub published: bool,
    /// The one sentence an action may carry, kept in the IR and read by no rule.
    pub sentence: Option<Sentence>,
}

/// Where a move of this action may start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sources {
    /// An initial action: its move is on an absent record, and the record exists once it commits
    /// (S-COMMIT-04).
    Absent,
    /// A declared list of the record's statuses.
    Statuses(Vec<Name>),
    /// An action declared opening: on an absent id it runs from the type's blank record as a first move,
    /// on a present id as a normal move from these statuses (S-COMMIT-04).
    Opening(Vec<Name>),
    /// An initial action that brings a record in from another system (S-EVOLVE-05): like `Absent`, the record must not
    /// exist. It is the one action that may carry the record's first and last move times, and the time it entered its
    /// status, as its inputs `first_at`, `last_at` and `entered_at` (`import_times`). Its record is created at its first
    /// move and written at its last, and a timer on its status counts from its entry into it. The kernel refuses one
    /// whose times are out of order, or after the move bringing it in, before the step.
    Imported,
}

/// Which of an imported record's times (`Sources::Imported`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportedTime {
    First,
    Last,
    Entered,
}

/// One link of a guard: the library's `require(condition, sentence)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Require {
    pub condition: Expr,
    pub sentence: Sentence,
}

/// A change in the move's own commit. A field changes only through one of these, each naming its field,
/// so no key of an input reaches a field unless an effect reads it (S-IR-06).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// One field of one record of the move's actor.
    Set { on: Target, field: Name, value: Expr },
    /// A new child in the move's entity group, with its fields.
    Spawn {
        record: Name,
        id: Expr,
        fields: SortedMap<Name, Expr>,
    },
}

/// Which record of the move's actor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// The move's own record.
    This,
    /// A child of its entity group.
    Child { record: Name, id: Expr },
}

/// A move the kernel starts because of this one's commit, or a call it makes after the commit. Nothing
/// here runs in the move's own step (S-WORK-12).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FollowOn {
    /// A later move on the same actor (S-WORK-05).
    Intent {
        action: Name,
        on: Target,
        input: SortedMap<Name, Expr>,
    },
    /// A change to another actor of this app (S-WORK-05): a move of the record type it names, whose action it is, on the
    /// record of that type its id names.
    Message {
        /// The record type of the record it moves, whose action this is (S-IR-05).
        record: Name,
        action: Name,
        to: Expr,
        input: SortedMap<Name, Expr>,
        paths: OutcomePaths,
    },
    /// A message to another app (S-WORK-06).
    ToOtherApp(AppMessage),
    ArmTimer {
        timer: Name,
        input: SortedMap<Name, Expr>,
    },
    CancelTimer {
        timer: Name,
    },
    /// A call through the egress adapter to a declared destination, never an address (S-DOOR-07).
    OutsideCall {
        destination: Name,
        request: Expr,
        paths: OutcomePaths,
    },
    /// A call of a declared module (S-MODULE-08), each of whose outcomes names an ordered list of candidate moves
    /// (S-MODULE-06).
    ModuleCall {
        module: Name,
        input: Expr,
        paths: ModulePaths,
    },
    /// The only way an action gives or takes a grant (S-POLICY-03).
    Grant(Box<GrantChange>),
    /// A record of another type made by a message to the actor its type and its id name, the sender's own id or one the
    /// kernel mints at the sender's commit (decisions 174 and 191 (p)), which runs that type's initial action there. Made only if missing, a record that is there is left as it is, and the sender
    /// goes on by its applied path (S-COMMIT-04, S-WORK-05, decision 146).
    Make {
        /// The root record type it makes.
        record: Name,
        /// The new record's id: the maker's own id, `Expr::OwnId`, which the step reads as an id of the type it makes, or
        /// none, for the kernel to mint, and nothing else, so no text is parsed at run time (S-IR-05, decision 191 (p)).
        id: Option<Expr>,
        /// That type's initial action, with its input.
        action: Name,
        input: SortedMap<Name, Expr>,
        paths: OutcomePaths,
        if_missing: bool,
    },
    /// The follow-on after this one happens only when the move leaves its own record in one of these statuses, which
    /// the step works out from what the move leaves (S-WORK-01, S-IR-04, decision 146). It holds no condition, only
    /// the statuses, and is itself nothing to carry out, so whatever reads what an action may leave reads the next
    /// follow-on as one it may.
    WhenLeft {
        statuses: Vec<Name>,
    },
    /// The follow-on after this one happens only when this expression, read on the records before the move as that
    /// follow-on's own are, holds this variant: a message to the record an optional id names, sent only while it
    /// names one (S-WORK-01, S-IR-04, decision 146). Like `WhenLeft` it is itself nothing to carry out, so whatever
    /// reads what an action may leave reads the next follow-on as one it may.
    WhenHolds {
        of: Expr,
        variant: Name,
    },
}

/*~ } ~*/

/*~ verus! { ~*/

/// The moves each outcome goes on to, each an action of the sender's own record type, since each moves the record the
/// sender moved: for a follow-on one path an outcome may name ([`OutcomePaths`]), for a module call an ordered list of
/// candidates ([`ModulePaths`]). One form, so the four outcomes are encoded once.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Paths<T> {
    /// It was applied, or answered.
    pub applied: T,
    pub failed: T,
    pub unknown: T,
    pub refused: T,
}

/// The moves a follow-on's typed outcome goes on to.
pub type OutcomePaths = Paths<Option<Name>>;

/// A copy of what may be a name.
fn copy_of_name(name: &Option<Name>) -> Option<Name> /*~ named copy ~*/
/*~ ensures copy == *name, ~*/
{
    let mut copy = None;
    if let Some(name) = name {
        copy = Some(name.clone());
    }
    copy
}

impl Clone for Paths<Option<Name>> {
    fn clone(&self) -> Self /*~ named copy ~*/
    /*~ ensures copy == *self, ~*/ {
        Self {
            applied: copy_of_name(&self.applied),
            failed: copy_of_name(&self.failed),
            unknown: copy_of_name(&self.unknown),
            refused: copy_of_name(&self.refused),
        }
    }
}

/*~ } ~*/
//@ } // verus!

/// The inputs an import action declares, each a Time (`Sources::Imported`): its record's first and last move times, and
/// the time it entered its status, in that order.
const IMPORT_TIMES: [&str; 3] = ["first_at", "last_at", "entered_at"];

/// [`IMPORT_TIMES`], as names.
pub fn import_times() -> impl Iterator<Item = Name> {
    IMPORT_TIMES.into_iter().map(Name::of_the_library)
}

impl ImportedTime {
    /// The input that carries this time.
    pub fn input(self) -> Name {
        let [first, last, entered] = IMPORT_TIMES.map(Name::of_the_library);
        match self {
            Self::First => first,
            Self::Last => last,
            Self::Entered => entered,
        }
    }
}

impl OutcomePaths {
    pub fn named(&self) -> impl Iterator<Item = &Name> {
        [&self.applied, &self.failed, &self.unknown, &self.refused]
            .into_iter()
            .flatten()
    }
}

//@ verus! {

/*~ verus! { ~*/

/// The moves a module call's outcome goes on to (S-MODULE-06, decision 191 (g)): for each outcome an ordered list of
/// candidate moves, and the first whose guard holds over the result is the one taken. An empty list moves nothing, and a
/// list of one reads as one path does.
pub type ModulePaths = Paths<Vec<Name>>;

/// A copy of a list of names, name by name.
fn copy_of_names(names: &[Name]) -> Vec<Name> /*~ named copy ~*/
/*~ ensures copy@ == names@, ~*/
{
    let mut copy = Vec::new();
    let mut at: usize = 0;
    while at < names.len()
    //@ invariant
    //@     at <= names@.len(),
    //@ decreases names@.len() - at,
    /*~
        invariant
            at <= names@.len(),
            copy@ == names@.take(at as int),
        decreases names@.len() - at,
    ~*/
    {
        if let Some(name) = names.get(at) {
            copy.push(name.clone());
        }
        /*~ proof { assert(copy@ =~= names@.take(at + 1)); } ~*/
        at = at.saturating_add(1);
    }
    /*~ proof { assert(names@.take(names@.len() as int) =~= names@); } ~*/
    copy
}

impl Clone for Paths<Vec<Name>> {
    fn clone(&self) -> Self /*~ named copy ~*/
    /*~
        ensures
            copy.applied@ == self.applied@,
            copy.failed@ == self.failed@,
            copy.unknown@ == self.unknown@,
            copy.refused@ == self.refused@,
    ~*/ {
        Self {
            applied: copy_of_names(self.applied.as_slice()),
            failed: copy_of_names(self.failed.as_slice()),
            unknown: copy_of_names(self.unknown.as_slice()),
            refused: copy_of_names(self.refused.as_slice()),
        }
    }
}

/*~ } ~*/
//@ } // verus!

impl ModulePaths {
    /// Each candidate of each outcome, in order.
    pub fn named(&self) -> impl Iterator<Item = &Name> {
        [&self.applied, &self.failed, &self.unknown, &self.refused]
            .into_iter()
            .flatten()
    }
}

//@ verus! {

/*~ data { ~*/

/// A message to the app's control actor naming holder, what it grants, scope, expiry and budget, which
/// ends in a typed outcome (S-IR-04).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantChange {
    pub gives: bool,
    pub holder: Expr,
    pub what: Grantable,
    pub scope: Option<Expr>,
    pub expiry: Option<Expr>,
    pub budget: Option<Expr>,
    pub paths: OutcomePaths,
}

/*~ } ~*/
//@ } // verus!
