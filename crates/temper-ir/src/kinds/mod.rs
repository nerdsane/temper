//! The IR's closed set of kinds, each with its stated proof method (S-IR-04).
//!
//! The kinds are closed after the corpus pass, so a new kind is a SPEC change, and
//! `checks/49-ir-vocabulary` holds this file to SPEC's list. A skin brings no kind of its own. A
//! statechart's nested states, regions, history and entry or exit behaviour are the Temper library's
//! shorthand, flattened by its written rules before they reach this: a superstate is a named set of
//! statuses, a region is a second payload-free field, history is an explicit field, entry or exit
//! behaviour is a helper the apply definitions call, and a delayed transition is the one timer kind.
//! Authors define and people see statecharts, and every tool verifies the flat machine here.
//!
//! Only `temper-step` and the obligation builder interpret these, computing a next record or an
//! obligation. Every other reader only reads the typed lists on `App`.

pub mod action;
pub mod converter;
pub mod expr;
pub mod integration;
pub mod message;
pub mod module;
pub mod policy;
pub mod principal;
pub mod record;
pub mod rule;
pub mod timer;

use alloc::vec::Vec;

use crate::limits::{Bytes, Count};
use crate::values::{Name, Text};
use action::{Action, Sources};
use converter::Converter;
use integration::{Integration, WireHint};
use message::Import;
use module::ModuleContract;
use policy::Policy;
use record::{Record, ShortLived};
use rule::Rule;
use timer::Timer;
//@ use vstd::prelude::*;

/*~ data { ~*/

/// The closed set of kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Record,
    Action,
    Rule,
    Timer,
    Message,
    Integration,
    ModuleContract,
    Converter,
    Policy,
    PrincipalAndCause,
}

/*~ } ~*/

/// Every kind, in the order the loader reads them: what an action names, a record's check has settled.
pub const KINDS: [Kind; 10] = [
    Kind::Record,
    Kind::Action,
    Kind::Rule,
    Kind::Timer,
    Kind::Message,
    Kind::Integration,
    Kind::ModuleContract,
    Kind::Converter,
    Kind::Policy,
    Kind::PrincipalAndCause,
];

/*~ data { ~*/

/// How a kind is proved, and what is checked of it at proof time. There is no method that passes a
/// kind unchecked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProofMethod {
    /// The loader's kind and mark checks.
    LoaderKindAndMarkChecks,
    /// The obligation builder runs the one step over solver terms for every rule, a vacuity witness is
    /// replayed through the step, and the action matches its template.
    StepObligationsVacuityWitnessAndTemplate,
    /// Exploring first and then a proof the small checker accepts (S-VERIFY-03). A rule whose reads stay
    /// inside one actor is also checked on every move (S-VERIFY-06), and a liveness rule goes by a
    /// leads-to outline over the one fairness predicate.
    ExploreThenCheckedProof,
    /// A separate later move of the obligations (S-WORK-12), a cron's next time being a pure function.
    SeparateLaterMove,
    /// A separate later move treated as an Integration: applied, refused and unknown are inputs of the
    /// obligations, with a stand-in for seeds, and an inbound message is any caller of kind app that
    /// policy permits.
    SeparateLaterMoveAsIntegration,
    /// The loader's mark checks, with every outcome (answered, failed, unknown, refused) an input of
    /// the obligations.
    LoaderMarkChecksWithOutcomesAsInputs,
    /// Verus against its generated specification (S-MODULE-08), its answer being any value the contract
    /// allows.
    VerusAgainstGeneratedSpecification,
    /// The obligation over the old and new IR, plus a run through the step on the touched records
    /// (S-EVOLVE-02).
    ObligationOverOldAndNewIrAndStepRun,
    /// The differential between the prover's encoding and Cedar (S-VERIFY-05) and the raising proof
    /// (S-POLICY-03).
    CedarDifferentialAndRaisingProof,
    /// The step's types, which only the kernel builds.
    StepTypesOnlyTheKernelBuilds,
}

/*~ } ~*/

impl Kind {
    pub const fn proof_method(self) -> ProofMethod {
        match self {
            Kind::Record => ProofMethod::LoaderKindAndMarkChecks,
            Kind::Action => ProofMethod::StepObligationsVacuityWitnessAndTemplate,
            Kind::Rule => ProofMethod::ExploreThenCheckedProof,
            Kind::Timer => ProofMethod::SeparateLaterMove,
            Kind::Message => ProofMethod::SeparateLaterMoveAsIntegration,
            Kind::Integration => ProofMethod::LoaderMarkChecksWithOutcomesAsInputs,
            Kind::ModuleContract => ProofMethod::VerusAgainstGeneratedSpecification,
            Kind::Converter => ProofMethod::ObligationOverOldAndNewIrAndStepRun,
            Kind::Policy => ProofMethod::CedarDifferentialAndRaisingProof,
            Kind::PrincipalAndCause => ProofMethod::StepTypesOnlyTheKernelBuilds,
        }
    }
}

//@ verus! {

/*~ verus! { ~*/

/// The sentence a guard or a rule is written with, which the policy sheet shows (S-POLICY-08).
#[derive(Debug, PartialEq, Eq)]
pub struct Sentence(pub Text);

impl Clone for Sentence {
    fn clone(&self) -> Self /*~ named copy ~*/
    /*~ ensures copy.0@ == self.0@, ~*/ {
        Self(self.0.clone())
    }
}

//@ } // verus!

/*~ } ~*/

impl Sentence {
    pub fn is_blank(&self) -> bool {
        self.0.trim().is_empty()
    }
}

//@ verus! {

/*~ data { ~*/

/// One app's IR: a typed list per kind that has declarations, plus its own limits, which add no kind.
/// Principal and cause have no list, since no app declares one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub records: Vec<Record>,
    pub actions: Vec<Action>,
    pub rules: Vec<Rule>,
    pub timers: Vec<Timer>,
    /// Message to another app: the imports. Each send is a follow-on of its action.
    pub imports: Vec<Import>,
    pub integrations: Vec<Integration>,
    pub module_contracts: Vec<ModuleContract>,
    pub converters: Vec<Converter>,
    pub policy: Policy,
    pub limits: Vec<BundleLimit>,
}

/// The limits a bundle may declare, each under an operator ceiling (S-TENANT-03).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BundleLimit {
    ModuleFuel { module: Name, fuel: Count },
    ModuleMemory { module: Name, memory: Bytes },
    ModuleCalls { module: Name, calls: Count },
    ChainBound { follow_ons: Count },
    BlobSize { record: Name, field: Name, size: Bytes },
}

/*~ } ~*/
//@ } // verus!

/*~ verus! { ~*/

/*~
/// The first of these record types with this name.
pub open spec fn first_record(records: Seq<Record>, name: Name) -> Option<Record>
    decreases records.len(),
{
    if records.len() == 0 {
        None
    } else if first_record(records.drop_last(), name) is Some {
        first_record(records.drop_last(), name)
    } else if records.last().name@ == name@ {
        Some(records.last())
    } else {
        None
    }
}

/// The first of these timers with this name.
pub open spec fn first_timer(timers: Seq<Timer>, name: Name) -> Option<Timer>
    decreases timers.len(),
{
    if timers.len() == 0 {
        None
    } else if first_timer(timers.drop_last(), name) is Some {
        first_timer(timers.drop_last(), name)
    } else if timers.last().name@ == name@ {
        Some(timers.last())
    } else {
        None
    }
}

/// Where going up from this record type stands after this many parents, staying at a type that has none.
pub open spec fn gone_up(app: App, record: Name, steps: nat) -> Name
    decreases steps,
{
    if steps == 0 {
        record
    } else {
        match first_record(app.records@, gone_up(app, record, (steps - 1) as nat)) {
            Some(Record { parent: Some(parent), .. }) => parent,
            _ => gone_up(app, record, (steps - 1) as nat),
        }
    }
}

/// The type at the top of a record type's entity group.
pub open spec fn group_top(app: App, record: Name) -> Name {
    gone_up(app, record, app.records@.len())
}
~*/

impl App {
    pub fn record(&self, name: &Name) -> Option<&Record> /*~ named found ~*/
    /*~
        ensures
            found is Some == first_record(self.records@, *name) is Some,
            found matches Some(record) ==> *record == first_record(self.records@, *name).unwrap(),
    ~*/ {
        let mut found: Option<&Record> = None;
        for record in /*~ it: ~*/ self.records.iter()
        /*~
            invariant
                found is Some == first_record(self.records@.take(it.index@ as int), *name) is Some,
                found matches Some(record) ==> *record == first_record(self.records@.take(it.index@ as int), *name).unwrap(),
        ~*/
        {
            if found.is_none() && record.name.same(name) {
                found = Some(record);
            }
            /*~
            proof {
                let at = it.index@ as int;
                let upto = self.records@.take(at + 1);
                assert(upto.drop_last() =~= self.records@.take(at));
                assert(upto.last() == *record);
            }
            ~*/
        }
        /*~ proof { assert(self.records@.take(self.records@.len() as int) =~= self.records@); } ~*/
        found
    }

    pub fn timer(&self, name: &Name) -> Option<&Timer> /*~ named found ~*/
    /*~
        ensures
            found is Some == first_timer(self.timers@, *name) is Some,
            found matches Some(timer) ==> *timer == first_timer(self.timers@, *name).unwrap(),
    ~*/ {
        let mut found: Option<&Timer> = None;
        for timer in /*~ it: ~*/ self.timers.iter()
        /*~
            invariant
                found is Some == first_timer(self.timers@.take(it.index@ as int), *name) is Some,
                found matches Some(timer) ==> *timer == first_timer(self.timers@.take(it.index@ as int), *name).unwrap(),
        ~*/
        {
            if found.is_none() && timer.name.same(name) {
                found = Some(timer);
            }
            /*~
            proof {
                let at = it.index@ as int;
                let upto = self.timers@.take(at + 1);
                assert(upto.drop_last() =~= self.timers@.take(at));
                assert(upto.last() == *timer);
            }
            ~*/
        }
        /*~ proof { assert(self.timers@.take(self.timers@.len() as int) =~= self.timers@); } ~*/
        found
    }

    /*~
    /// This is the action this app declares for this record type under this name: an action is named by its record type
    /// and its name, so two types may each declare one of a name (S-IR-05, decision 191 (o)).
    pub open spec fn declares(&self, record: Name, name: Name, action: Action) -> bool {
        &&& self.actions@.contains(action)
        &&& action.record@ == record@
        &&& action.name@ == name@
    }
    ~*/

    /// The action this record type declares under this name. An action is named by both, as the URL
    /// `<Set>('<id>')/App.<Action>` carries them, so two types may each declare one of a name (S-IR-05).
    pub fn action(&self, record: &Name, name: &Name) -> Option<&Action> /*~ named found ~*/
    /*~ ensures found matches Some(action) ==> self.declares(*record, *name, *action), ~*/ {
        let mut found: Option<&Action> = None;
        for action in /*~ it: ~*/ self.actions.iter()
        /*~ invariant found matches Some(action) ==> self.declares(*record, *name, *action), ~*/
        {
            if found.is_none() && action.record.same(record) && action.name.same(name) {
                found = Some(action);
                /*~ proof { assert(self.actions@[it.index@ as int] == *action); } ~*/
            }
        }
        found
    }

    /// The type at the top of a record type's entity group: its furthest owner, or itself. A list that
    /// names a cycle ends after one walk through every type, and the loader refuses it.
    pub fn group_root<'a>(&'a self, record: &'a Name) -> &'a Name /*~ named top ~*/
    /*~ ensures *top == group_top(*self, *record), ~*/ {
        let mut current = record;
        // A type with no parent stays the top however many more steps are taken, so none of them looks it up again.
        let mut at_the_top = false;
        for _ in /*~ it: ~*/ self.records.iter()
        /*~
            invariant
                *current == gone_up(*self, *record, it.index@ as nat),
                at_the_top ==> !(first_record(self.records@, *current) matches Some(Record { parent: Some(_), .. })),
        ~*/
        {
            if !at_the_top {
                if let Some(Record {
                    parent: Some(parent), ..
                }) = self.record(current)
                {
                    current = parent;
                } else {
                    at_the_top = true;
                }
            }
        }
        current
    }

    /// Do records of these two types live in one entity group, and so one actor?
    pub fn same_group(&self, one: &Name, other: &Name) -> bool /*~ named same ~*/
    /*~ ensures same == (group_top(*self, *one)@ == group_top(*self, *other)@), ~*/ {
        self.group_root(one).same(self.group_root(other))
    }
}

/*~ } ~*/

impl App {
    /// Does another record type declare a move of this action's name too? Such a move is named by its type as well
    /// wherever a report, a sheet or a solver says it by name, so each names one move (decision 191 (o), S-IR-05; DST
    /// findings 197).
    pub fn shares_move_name(&self, action: &Action) -> bool {
        self.actions
            .iter()
            .any(|other| other.name == action.name && other.record != action.record)
    }

    pub fn import(&self, alias: &Name) -> Option<&Import> {
        self.imports.iter().find(|import| import.alias == *alias)
    }

    pub fn integration(&self, name: &Name) -> Option<&Integration> {
        self.integrations
            .iter()
            .find(|integration| integration.name() == Some(name))
    }

    fn wire_hints(&self) -> impl Iterator<Item = &WireHint> {
        self.integrations.iter().filter_map(|integration| match integration {
            Integration::Mark(mark) => Some(mark),
            Integration::Route(_) | Integration::KeyHandle(_) | Integration::Destination(_) => None,
        })
    }

    /// Does this field keep a text form (`crate::json`)?
    pub fn keeps_text_form(&self, record: &Name, field: &Name) -> bool {
        self.wire_hints().any(|mark| match mark {
            WireHint::KeepsTextForm {
                record: marked_record,
                field: marked_field,
            } => marked_record == record && marked_field == field,
            WireHint::ShortLivedReply { .. } => false,
        })
    }

    /// What makes this destination's replies or this module's answers short-lived, if anything does.
    pub fn reply_short_lived(&self, of: &Name) -> Option<&ShortLived> {
        self.wire_hints().find_map(|wire_hint| match wire_hint {
            WireHint::ShortLivedReply { of: marked, mark } if marked == of => Some(mark),
            WireHint::ShortLivedReply { .. } | WireHint::KeepsTextForm { .. } => None,
        })
    }

    /// A record type's final statuses: those no action leaves (S-IR-04).
    pub fn final_statuses<'a>(&'a self, record: &'a Record) -> Vec<&'a Name> {
        let is_left = |status: &Name| {
            self.actions.iter().any(|action| {
                action.record == record.name
                    && matches!(&action.sources, Sources::Statuses(from) | Sources::Opening(from) if from.contains(status))
            })
        };
        let statuses = record.statuses().into_iter().flat_map(|statuses| statuses.keys());
        statuses.filter(|status| !is_left(status)).collect()
    }
}
