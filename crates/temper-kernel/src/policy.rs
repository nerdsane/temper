//! The policy request and the door that answers it (S-AUTH-05, S-AUTH-11).
//!
//! The kernel builds each request as one typed record. Principal, acting_for and cause are always there,
//! record data sits only under resource, action input only under its own key, and groups and roles come
//! only from identity records and grants, so nothing a caller or a record holds can reach an authority
//! value. What answers it sits outside the core, since a core crate holds no evaluator.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Debug;

use temper_ir::kinds::action::Action;
use temper_ir::kinds::policy::{ActionRef, Grantable};
use temper_ir::kinds::principal::{CallerKind, Cause};
use temper_ir::values::{Name, OpaqueId, Value};
use temper_step::{ActorRecords, Move, Moved};

/// The keys of a policy request, and whatever else the evaluator's own form of a request names beside them.
/// A record's field or an input's key named like one of these changes nothing.
pub const REQUEST_KEYS: [&str; 6] = ["principal", "acting_for", "cause", "action", "resource", "input"];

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
}

/// The principal as a request holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestPrincipal {
    pub kind: CallerKind,
    pub id: OpaqueId,
    pub groups: Vec<Name>,
    pub roles: Vec<Name>,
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
    pub action: ActionRef,
    pub resource: RequestResource,
    pub input: BTreeMap<Name, Value>,
}

impl PolicyRequest {
    /// The request for one move the step has computed. A first move's resource is the record it would make.
    pub fn for_move(one: &Move, action: &Action, before: &ActorRecords, moved: &Moved, _authority: &Authority) -> Self {
        let fields = before
            .record(&action.record, &one.record)
            .or_else(|| moved.next_records().record(&action.record, &one.record));
        let input = one.input.keys().filter_map(|key| {
            let value = one.input.get(key)?;
            Some((key.clone(), value.clone()))
        });
        Self {
            principal: RequestPrincipal {
                kind: one.principal.kind(),
                id: one.principal.id().clone(),
                groups: Vec::new(),
                roles: Vec::new(),
            },
            acting_for: one
                .principal
                .acting_for()
                .map_or(ActingFor::NoPerson, |person| ActingFor::Person(person.clone())),
            cause: one.cause,
            action: ActionRef(one.action.clone()),
            resource: RequestResource {
                record: action.record.clone(),
                id: one.record.clone(),
                fields: fields.cloned().unwrap_or_default(),
            },
            input: input.collect(),
        }
    }
}

/// What the door says of one request.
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

/// What answers the kernel's policy requests.
pub trait PolicyDoor: Debug + Send {
    fn decide(&self, request: &PolicyRequest) -> PolicyAnswer;
}
