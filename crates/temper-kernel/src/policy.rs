//! The policy request and the authorizer that answers it (S-AUTH-05, S-AUTH-11).
//!
//! The kernel builds each request as one typed record. Principal, acting_for and cause are always there,
//! record data sits only under resource, action input only under its own key, and groups and roles come
//! only from identity records and grants, so nothing a caller or a record holds can reach an authority
//! value. What answers it sits outside the core, since a core crate holds no evaluator.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Debug;

use temper_ir::kinds::App;
use temper_ir::kinds::action::Action;
use temper_ir::kinds::policy::{ActionRef, AppChange, AppPart, Grantable};
use temper_ir::kinds::principal::{CallerKind, Cause, Principal};
use temper_ir::values::{Name, OpaqueId, Time, Value};
use temper_ir::verdict_record::VerdictRecord;
use temper_step::authorized::{Authorized, NotAuthorized, WriteAsked, WriteRecord};
use temper_step::{ActorRecords, Move, Moved};

use crate::commit::StatelessAuthorizer;
use crate::scope::{AppScope, ScopeHandle};

/// Who a move acts for, always there: a person, or a value that says there is none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActingFor {
    Person(OpaqueId),
    NoPerson,
}

/// One grant as the app's control actor's log holds it (S-POLICY-03).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeldGrant {
    pub holder: OpaqueId,
    pub gives: Grantable,
}

/// What a principal's groups and roles are read from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Authority {
    pub grants: Vec<HeldGrant>,
}

impl Authority {
    pub const fn of(grants: Vec<HeldGrant>) -> Self {
        Self { grants }
    }

    /// Whether this caller may act here at all: an anonymous caller never acts under an app's policy (S-AUTH-02,
    /// S-POLICY-11; share links act as ordinary verified principals with grants).
    pub fn lets_act(&self, who: &Principal) -> bool {
        !matches!(who.kind(), CallerKind::Anonymous)
    }

    /// What this caller may read of an app's policy sheet (S-POLICY-08), from the record of the verdict the app is
    /// served under: all of it, for whoever holds its approver's grants by the policy step's own rule
    /// ([`holds_the_grants_of`]), and otherwise what anyone holding its id may read, each action it publishes with its
    /// shape (S-TENANT-02). No statement can say more yet: `docs/NOT-WIRED.md`.
    /// A caller whose credential caps its roles (`only_roles`, S-AUTH-08) reads only that: the approver's grant is no
    /// role, so no cap names it, and a cap only narrows, so it fails closed.
    pub fn sheet_for<'a>(
        &self,
        who: &Principal,
        only_roles: Option<&[Name]>,
        record: &'a VerdictRecord,
    ) -> &'a [String] {
        if self.sees_whole_sheet(who, only_roles) {
            return &record.sheet;
        }
        &record.published
    }

    /// Whether this principal reads the app's whole sheet, which only an approver acting with all its roles does; anyone
    /// else reads what the app publishes (S-TENANT-02).
    pub fn sees_whole_sheet(&self, who: &Principal, only_roles: Option<&[Name]>) -> bool {
        let gives_all = |grant: &HeldGrant| matches!(grant.gives, Grantable::Approver);
        let holder = holds_the_grants_of(who);
        only_roles.is_none()
            && self
                .grants
                .iter()
                .any(|grant| Some(&grant.holder) == holder && gives_all(grant))
    }

    /// The principal as a request holds it: its groups and roles come from these grants and nothing else, and they are
    /// the grants of whoever [`holds_the_grants_of`] says.
    fn principal(&self, who: &Principal) -> RequestPrincipal {
        let mut groups = Vec::new();
        let mut roles = Vec::new();
        let holder = holds_the_grants_of(who);
        for grant in self.grants.iter().filter(|grant| Some(&grant.holder) == holder) {
            match &grant.gives {
                Grantable::Group(group) => groups.push(group.0.clone()),
                Grantable::Role(role) => roles.push(role.0.clone()),
                Grantable::Ownership
                | Grantable::ConsequenceClass(_)
                | Grantable::KeyUse { .. }
                | Grantable::Approver => {}
            }
        }
        RequestPrincipal {
            kind: who.kind(),
            id: who.id().clone(),
            agent_kind: who.agent_kind().cloned(),
            groups,
            roles,
            owner: false,
            only_roles: None,
        }
    }
}

/// The principal of a move, capped by the roles its credential claims (S-AUTH-08): whoever presented a cap, person or
/// agent, on a binding that requires one. A read builds its principal uncapped, reading as its subject in its one app;
/// capping reads too is building [`ReadRequest`]'s principal through this, which the authorizer already honours.
fn capped(mut principal: RequestPrincipal, only_roles: Option<&[Name]>) -> RequestPrincipal {
    principal.only_roles = only_roles.map(<[Name]>::to_vec);
    principal
}

/// Whose grants this principal holds at the authorizer. An agent acting for a person holds that person's roles and groups, and
/// none by its own id, so no agent borrows a grant whose holder shares its id (Sesh, decision 134: "I think
/// it gets the person's roles."). A policy still tells the two apart by kind, so it can reserve a move for a person
/// (S-AUTH-08), and a move keeps the agent as its principal and the person as who it acts for. Anyone else holds its own.
/// The app's control actor reads its maker by this too, so an agent for the maker brings its first bundle (B1). An
/// anonymous caller shares its id with every other, so a grant held by that id gives none of them anything: they hold
/// only what a link or everyone does (S-POLICY-11).
pub(crate) fn holds_the_grants_of(who: &Principal) -> Option<&OpaqueId> {
    match who.kind() {
        CallerKind::AgentForPerson => who.person(),
        CallerKind::Anonymous => None,
        CallerKind::Person | CallerKind::App | CallerKind::Platform | CallerKind::Hook => Some(who.id()),
    }
}

/// The person behind a move, as a guard and the library's `acting_for` read it: a person calling for themselves is who
/// they act for, though the authorizer stores no one for them to act for.
fn acting_for(who: &Principal) -> ActingFor {
    who.person()
        .map_or(ActingFor::NoPerson, |person| ActingFor::Person(person.clone()))
}

/// The principal as a request holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestPrincipal {
    pub kind: CallerKind,
    pub id: OpaqueId,
    /// The agent type apps read, from a verified claim its binding's list holds (S-AUTH-08). Nothing else gives one.
    pub agent_kind: Option<Name>,
    pub groups: Vec<Name>,
    pub roles: Vec<Name>,
    /// Whether this principal is among the app's owners, which the kernel never says any more (decision 191 (l)): a
    /// authorizer still reads it, for the frozen scenarios and fixtures that build a request by hand, and it goes with them
    /// (run/unit-notes/new-dst-design.md's deletion row).
    pub owner: bool,
    /// The roles a caller's credential claims (S-AUTH-08), which narrow what its permits count by: only one naming a
    /// role it holds and claims, or an agent's kind its binding lists; never one to a caller's kind, an imported app, a
    /// group or the owners. Forbids apply as always. None is no cap.
    pub only_roles: Option<Vec<Name>>,
}

/// The one place record data sits in a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestResource {
    pub record: Name,
    pub id: OpaqueId,
    pub fields: BTreeMap<Name, Value>,
}

/// One permission asked of the app's policy, built only by the kernel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PolicyRequest {
    pub principal: RequestPrincipal,
    pub acting_for: ActingFor,
    pub cause: Cause,
    pub now: Time,
    /// The record type whose action it is, which is the resource's unless the move writes a child of its record: an
    /// action is named by its record type and its name (S-IR-05).
    pub set: Name,
    pub action: ActionRef,
    pub resource: RequestResource,
    pub input: BTreeMap<Name, Value>,
}

impl PolicyRequest {
    /// The request for one write the step has computed. A first move's resource is the record it would make.
    pub fn for_write(asked: &WriteAsked<'_>, authority: &Authority) -> Self {
        Self::on_record(asked.one, (asked.record, asked.id), Some(asked.fields), authority)
    }

    /// The request for one move the step has computed. A first move's resource is the record it would make.
    pub fn for_move(one: &Move, action: &Action, before: &ActorRecords, moved: &Moved, authority: &Authority) -> Self {
        let fields = before
            .record(&action.record, &one.record)
            .or_else(|| moved.next_records().record(&action.record, &one.record));
        Self::on_fields(one, action, fields.as_ref(), authority)
    }

    /// The request for one move before any of it runs, on the fields its record stands at, if it is there. This is what
    /// decides whether a caller hears more than the policy says (S-POLICY-06).
    pub fn before_its_step(
        one: &Move,
        action: &Action,
        fields: Option<&BTreeMap<Name, Value>>,
        authority: &Authority,
    ) -> Self {
        Self::on_fields(one, action, fields, authority)
    }

    /// The same request, asked by an agent hired for only these roles, if it is one (S-AUTH-08).
    #[must_use]
    pub fn capped(mut self, only_roles: Option<&[Name]>) -> Self {
        self.principal = capped(self.principal, only_roles);
        self
    }

    fn on_fields(one: &Move, action: &Action, fields: Option<&BTreeMap<Name, Value>>, authority: &Authority) -> Self {
        Self::on_record(one, (&action.record, &one.record), fields, authority)
    }

    fn on_record(
        one: &Move,
        (record, id): (&Name, &OpaqueId),
        fields: Option<&BTreeMap<Name, Value>>,
        authority: &Authority,
    ) -> Self {
        let input = one.input.keys().filter_map(|key| {
            let value = one.input.get(key)?;
            Some((key.clone(), value.clone()))
        });
        Self {
            principal: authority.principal(&one.principal),
            acting_for: acting_for(&one.principal),
            cause: one.cause,
            now: one.now.clone(),
            set: one.set.clone(),
            action: ActionRef(one.action.clone()),
            resource: RequestResource {
                record: record.clone(),
                id: id.clone(),
                fields: fields.cloned().unwrap_or_default(),
            },
            input: input.collect(),
        }
    }
}

/// One read of one record asked of the app's policy, built only by the kernel (S-POLICY-02). It names no field:
/// the answer says which of the record's fields this caller may have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadRequest {
    pub principal: RequestPrincipal,
    pub acting_for: ActingFor,
    pub cause: Cause,
    pub now: Time,
    pub resource: RequestResource,
}

impl ReadRequest {
    /// The request for this caller's read of this record, as it stands.
    pub fn for_record(
        who: &Principal,
        cause: Cause,
        now: Time,
        resource: RequestResource,
        authority: &Authority,
    ) -> Self {
        Self {
            principal: authority.principal(who),
            acting_for: acting_for(who),
            cause,
            now,
            resource,
        }
    }
}

/// One read of what the kernel keeps for an app, asked of the app's policy, built only by the kernel (S-POLICY-02).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartRequest {
    pub principal: RequestPrincipal,
    pub acting_for: ActingFor,
    pub cause: Cause,
    pub now: Time,
    pub part: AppPart,
}

impl PartRequest {
    /// The request for this caller's read of this part of the app.
    pub fn for_part(who: &Principal, cause: Cause, now: Time, part: AppPart, authority: &Authority) -> Self {
        Self {
            principal: authority.principal(who),
            acting_for: acting_for(who),
            cause,
            now,
            part,
        }
    }
}

/// One change to an app asked of the policy of the version it serves, built only by the kernel (S-POLICY-09). It names
/// no record: who may make the change is all a statement says of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeRequest {
    pub principal: RequestPrincipal,
    pub acting_for: ActingFor,
    pub cause: Cause,
    pub now: Time,
    pub change: AppChange,
    /// That this is a person's write of a per-user vault key whose user is themselves, which the library's built-ins
    /// permit unless the app's policy forbids it (S-POLICY-09).
    pub own_key: bool,
}

impl ChangeRequest {
    /// The request for this caller's change of the app.
    pub fn for_change(who: &Principal, cause: Cause, now: Time, change: AppChange, authority: &Authority) -> Self {
        Self {
            principal: authority.principal(who),
            acting_for: acting_for(who),
            cause,
            now,
            change,
            own_key: false,
        }
    }

    /// The same request, for a person's write of their own per-user vault key.
    #[must_use]
    pub const fn of_own_key(mut self) -> Self {
        self.own_key = true;
        self
    }
}

/// What the authorizer says of one read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadAnswer {
    /// The fields a statement lets this caller read. A field no statement names is withheld, and none at all
    /// means the read is refused.
    Fields(Vec<Name>),
    /// The policy could not decide, which withholds everything (S-AUTH-11).
    EngineError { why: String },
}

/// What the authorizer says of one request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PolicyAnswer {
    Permit,
    /// The policy decided, and it did not permit.
    Refuse,
    /// The policy could not decide: an evaluation error or an exhausted budget. It is never a permit, even
    /// when a permit matched, and an erroring statement is never skipped.
    EngineError {
        why: String,
    },
}

/// What decided one request, which is what its refusal names (S-POLICY-06).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecidedBy {
    Permit,
    /// A forbid refused it, by its stable name (S-POLICY-01). Where it has a condition, that can stop holding.
    Forbid {
        statement: String,
        on_condition: bool,
    },
    /// No statement permits it, or none may (`Authority::lets_act`), so there is none to name.
    NoStatement,
    /// The policy could not decide.
    Undecided,
}

/// What answers the kernel's policy requests.
pub trait Authorizer: Debug + Send {
    fn decide(&self, request: &PolicyRequest) -> PolicyAnswer;
    /// The decision on one write, as the one value a commit at this position can write it with (S-AUTH-04). Only
    /// the policy engine has such a value to give.
    fn authorize(&self, request: &PolicyRequest, position: u64) -> Result<Authorized<WriteRecord>, NotAuthorized>;
    /// What decided this move.
    fn decided_by(&self, request: &PolicyRequest) -> DecidedBy;
    fn readable(&self, request: &ReadRequest) -> ReadAnswer;
    /// What decided this read, of the record as a whole: a forbid only if forbids stopped every field.
    fn read_decided_by(&self, request: &ReadRequest) -> DecidedBy;
    fn part_readable(&self, request: &PartRequest) -> PolicyAnswer;
    /// Whether the policy, with the library's built-in statements under it, lets this caller make this change of the app
    /// (S-POLICY-09).
    fn change_permitted(&self, request: &ChangeRequest) -> PolicyAnswer;
    /// This policy as it is asked of a record that isn't there. A statement that reads the record has nothing to read
    /// and holds nothing, so it fails closed: a permit of that kind lets no one through and a forbid stops no one, and
    /// neither is an engine error, so its caller hears what a caller it doesn't hold of would. A read asks of each field
    /// the record's type declares. This authorizer can write nothing: a move's records go through the authorizer itself (S-AUTH-04).
    /// It comes as a machine holds its authorizer, in `commit.rs` (decision 99).
    fn of_nothing(&self) -> StatelessAuthorizer<'_>;
    /// An authorizer prepared for repeated reads of one record type by one caller at one time (S-POLICY-02, S-READ-02).
    /// Must return identical [`ReadAnswer`]s to [`Self::readable`] for every request, including missing-field
    /// intersections, budget limits, and engine errors. None keeps calling this authorizer directly. It has no default, so an
    /// authorizer that wraps another says whether it passes the inner authorizer's on: a wrapper without it lost the list
    /// authorizer in production and asked Cedar of every row (9 December 2026).
    fn for_list(&self, template: &ReadRequest) -> Option<alloc::boxed::Box<dyn Authorizer>>;
    /// An authorizer that authorizes only this bundle's declared conversions for `MoveMachine::conversions` (S-EVOLVE-02),
    /// typed separately from app moves so no action name collides with conversion authorization. No default, as with
    /// [`Self::for_list`].
    fn for_conversion(&self) -> Option<alloc::boxed::Box<dyn Authorizer>>;
}

/// What a host hands every machine it starts, so that each app's actors answer to that app's own policy and no
/// other's (S-POLICY-01). It sits outside the core, since a core crate holds no evaluator.
pub trait AuthorizerFactory {
    type Authorizer: Authorizer + 'static;
    fn authorizer_for(&self, app: &App, serving_in: &ScopeHandle<AppScope>) -> Self::Authorizer;
    /// An authorizer for `bundle` of `app`, allowing a host to reuse one compiled authorizer per `(app, bundle)` per life.
    fn authorizer_for_bundle(&self, _bundle: &str, app: &App, serving_in: &ScopeHandle<AppScope>) -> Self::Authorizer {
        self.authorizer_for(app, serving_in)
    }
}
