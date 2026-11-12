//! What a caller hears when a request goes no further: a status and a typed code, and for a move's refusal what the
//! kernel's typed outcome says of it, as its fields (S-POLICY-06). Nothing here comes from a backend's text
//! (S-COMMIT-02).

use temper_ir::kinds::policy::Who;
use temper_ir::kinds::principal::CallerKind;
use temper_ir::limits::{Amount, Limit, Unit};
use temper_ir::values::Name;
use temper_kernel::caller::CallerRefusal;
use temper_kernel::commit::RefusedFor;
use temper_kernel::control::ControlRefusal;
use temper_kernel::outcome::FailureCode;
use temper_kernel::platform::PlatformRefusal;
use temper_kernel::refusal::{
    Asked, HowToAsk, InputProblem, LetThrough, LimitSetBy, RefusedBy, TypedRefusal, WouldLetThrough,
};

use crate::ApiAnswer;
use crate::json::{object, quoted, written_list, written_object};

/// HTTP's words for how an answer went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Done,
    /// It is under way, and its caller's wait is over.
    Accepted,
    /// The same request belongs at the path this names.
    Elsewhere,
    Malformed,
    NotVerified,
    NotAllowed,
    NotFound,
    Conflict,
    Gone,
    MovedPast,
    BodyTooLong,
    Refused,
    HeadTooLong,
    Unavailable,
}

impl Status {
    fn http_status(self) -> u16 {
        let word = match self {
            Self::Done => "200",
            Self::Accepted => "202",
            Self::Elsewhere => "307",
            Self::Malformed => "400",
            Self::NotVerified => "401",
            Self::NotAllowed => "403",
            Self::NotFound => "404",
            Self::Conflict => "409",
            Self::Gone => "410",
            Self::MovedPast => "412",
            Self::BodyTooLong => "413",
            Self::Refused => "422",
            Self::HeadTooLong => "431",
            Self::Unavailable => "503",
        };
        word.parse().unwrap_or(u16::MAX)
    }
}

const JSON_TYPE: (&str, &str) = ("content-type", "application/json");
/// What an answer's body is, as a header says it.
const CONTENT_TYPE: &str = "content-type";

/// An answer with these fields.
pub fn answer(status: Status, fields: &[(&str, String)]) -> ApiAnswer {
    ApiAnswer {
        status: status.http_status(),
        headers: vec![(JSON_TYPE.0.to_owned(), JSON_TYPE.1.to_owned())],
        body: object(fields),
    }
}

/// A generated document, which is no JSON object of ours, as this kind says.
pub fn document(kind: &str, body: String) -> ApiAnswer {
    ApiAnswer {
        status: Status::Done.http_status(),
        headers: vec![(CONTENT_TYPE.to_owned(), kind.to_owned())],
        body: body.into_bytes(),
    }
}

/// A refusal with this typed code.
pub fn refused(status: Status, code: &str) -> ApiAnswer {
    answer(status, &[("code", quoted(code))])
}

/// A refusal with this typed code, naming what it refused, which may be the caller's own text, shown back to that caller.
pub fn refused_naming(status: Status, code: &str, names: &str) -> ApiAnswer {
    answer(status, &[("code", quoted(code)), ("names", quoted(names))])
}

/// A refusal of a request past this limit, with this typed code, naming what went past it if the request named it, and
/// the limit in its own words as a refusal's fields (S-POLICY-06, C-04).
pub fn refused_past<A: Amount>(status: Status, code: &str, names: Option<&str>, limit: Limit<A>) -> ApiAnswer {
    let mut fields = vec![("code", quoted(code))];
    fields.extend(names.map(|names| ("names", quoted(names))));
    telling(status, fields, Some(&TypedRefusal::of_limit(limit)))
}

/// A refusal with this typed code and what the kernel said of it, in its own fixed words.
pub fn refused_for(status: Status, code: &str, why: &str) -> ApiAnswer {
    answer(status, &[("code", quoted(code)), ("why", quoted(why))])
}

/// That nothing can say yet, which is no verdict on what was asked (S-AUTH-02).
pub fn unavailable() -> ApiAnswer {
    refused(Status::Unavailable, "unavailable")
}

/// What a call failed on, in that code's one sentence and none of what failed: nothing of it committed, so it may be
/// asked again (S-COMMIT-02).
pub fn failed(code: FailureCode) -> ApiAnswer {
    answer(
        Status::Unavailable,
        &[
            ("code", quoted("unavailable")),
            ("failed", quoted(code.word())),
            ("words", quoted(code.sentence())),
        ],
    )
}

/// What a caller hears of a credential the door refused.
pub fn of_caller(refusal: CallerRefusal) -> ApiAnswer {
    let (status, code) = match refusal {
        CallerRefusal::BadSignature => (Status::NotVerified, "bad_signature"),
        CallerRefusal::Expired => (Status::NotVerified, "expired"),
        CallerRefusal::Revoked => (Status::NotVerified, "revoked"),
        CallerRefusal::UnknownIssuer => (Status::NotVerified, "unknown_issuer"),
        CallerRefusal::Malformed => (Status::NotVerified, "malformed"),
        CallerRefusal::NamesAnotherTenant => (Status::NotAllowed, "names_another_tenant"),
        CallerRefusal::TwoAuthorizations => (Status::Malformed, "two_authorizations"),
        CallerRefusal::TenantHeadersDisagree => (Status::Malformed, "tenant_headers_disagree"),
        CallerRefusal::BoundToAnotherApp => (Status::NotAllowed, "bound_to_another_app"),
        CallerRefusal::NoDeclaredRoute => (Status::NotVerified, "no_credential"),
        CallerRefusal::NoPermitForKind => (Status::NotAllowed, "not_allowed"),
    };
    refused(status, code)
}

/// What a caller hears of a platform log's refusal.
pub fn of_platform(reason: &PlatformRefusal) -> ApiAnswer {
    match reason {
        PlatformRefusal::NotAllowed => refused(Status::NotAllowed, "not_allowed"),
        PlatformRefusal::BadInput { why } => refused_for(Status::Malformed, "bad_input", why),
        PlatformRefusal::NameTaken => refused(Status::Conflict, "name_taken"),
        PlatformRefusal::AlreadyRecorded => refused(Status::Conflict, "already_recorded"),
        PlatformRefusal::PairClaimed => refused(Status::Conflict, "pair_claimed"),
        PlatformRefusal::NoSuch => refused(Status::NotFound, "no_such"),
        PlatformRefusal::Gone => refused(Status::Gone, "gone"),
        PlatformRefusal::KeyConflict => refused(Status::Conflict, "key_conflict"),
        PlatformRefusal::StaleVersion { .. } => refused(Status::Conflict, "stale_version"),
    }
}

/// A move's typed code, its status, and the spec's own words for it, if it has some. They hold no value.
fn code_of_move(reason: &RefusedFor) -> (Status, &'static str, Option<&str>) {
    match reason {
        RefusedFor::UndeclaredAction => (Status::NotFound, "undeclared_action", None),
        RefusedFor::InvalidId => (Status::Malformed, "invalid_id", None),
        RefusedFor::BadInput { why } => (Status::Malformed, "bad_input", Some(why)),
        RefusedFor::RecordExists => (Status::Conflict, "record_exists", None),
        RefusedFor::NoSuchRecord => (Status::NotFound, "no_such_record", None),
        RefusedFor::WrongStatus => (Status::Conflict, "wrong_status", None),
        RefusedFor::Guard { sentence } => (Status::Refused, "guard", Some(&sentence.0)),
        RefusedFor::NoSuchChild { record } => (Status::NotFound, "no_such_child", Some(record.as_str())),
        RefusedFor::ChildExists { record } => (Status::Conflict, "child_exists", Some(record.as_str())),
        RefusedFor::ChildOfAnother { record } => (Status::Conflict, "child_of_another", Some(record.as_str())),
        RefusedFor::RuleBroken { sentence, .. } => (Status::Refused, "rule_broken", Some(&sentence.0)),
        RefusedFor::RuleUnreadable { rule, .. } => (Status::Refused, "rule_unreadable", Some(rule.as_str())),
        RefusedFor::EffectCannotApply { effect } => (Status::Refused, "effect", Some(effect.as_str())),
        RefusedFor::CouldNotRun { .. } => (Status::Refused, "could_not_run", None),
        RefusedFor::NoKey => (Status::Malformed, "no_idempotency_key", None),
        RefusedFor::KeyConflict => (Status::Conflict, "key_conflict", None),
        RefusedFor::RecordMoved => (Status::MovedPast, "record_moved", None),
        RefusedFor::PolicyRefused => (Status::NotAllowed, NOT_ALLOWED, None),
        RefusedFor::EngineError { .. } => (Status::Unavailable, "unavailable", None),
        // A task hears this and goes on, so an answer that says it is a task that could not.
        RefusedFor::NeedsClaims { .. } => (Status::Unavailable, "unavailable", None),
        RefusedFor::DispatchTransient => (Status::Unavailable, "DispatchTransient", None),
        RefusedFor::KeyHeld { .. } => (Status::Conflict, "key_held", None),
    }
}

const NOT_ALLOWED: &str = "not_allowed";

/// Is this what the policy refused, which a caller hears whatever else stopped the step?
pub fn by_policy(told: Option<&TypedRefusal>) -> bool {
    told.is_some_and(|told| matches!(told.refused_by, RefusedBy::NoStatement | RefusedBy::Statement { .. }))
}

/// What a caller hears of a move the kernel refused: a typed code, and what the machine says this caller may read of
/// it. A caller the policy would not let make the move hears that it may not, whatever else stopped the step, so its
/// code says no more of a record than its fields do.
pub fn of_move(reason: &RefusedFor, told: Option<&TypedRefusal>) -> ApiAnswer {
    let (status, code, why) = if by_policy(told) {
        (Status::NotAllowed, NOT_ALLOWED, None)
    } else {
        code_of_move(reason)
    };
    let mut fields = vec![("code", quoted(code))];
    fields.extend(why.map(|why| ("why", quoted(why))));
    // The task read the holder under the caller's own door, so it names one only if the caller may read it.
    let held = if let RefusedFor::KeyHeld { key, by } = reason {
        fields.push(("key", quoted(key.as_str())));
        fields.extend(by.as_ref().map(|by| ("by", quoted(by.as_str()))));
        told.is_none().then(|| TypedRefusal::of_key_held(key, by.as_ref()))
    } else {
        None
    };
    telling(status, fields, told.or(held.as_ref()))
}

/// What a caller hears of a control actor's refusal.
pub fn of_control(reason: &ControlRefusal) -> ApiAnswer {
    match reason {
        ControlRefusal::Caller | ControlRefusal::PolicyRefused => refused(Status::NotAllowed, NOT_ALLOWED),
        ControlRefusal::Undecided => unavailable(),
        ControlRefusal::NoSuchProposal => refused(Status::NotFound, "no_such_proposal"),
        ControlRefusal::NotAdmitted => refused(Status::Refused, "not_admitted"),
        ControlRefusal::NotCompiled => refused(Status::Refused, "not_compiled"),
        ControlRefusal::KeyConflict => refused(Status::Conflict, "key_conflict"),
        ControlRefusal::NotAnOwner => refused(Status::NotAllowed, "not_an_owner"),
        ControlRefusal::LastOwner => refused(Status::Refused, "last_owner"),
        ControlRefusal::HasOwners => refused(Status::Refused, "has_owners"),
        ControlRefusal::Erased => refused(Status::Refused, "erased"),
        ControlRefusal::NoSuchGrant => refused(Status::NotFound, "no_such_grant"),
        ControlRefusal::BadGrant => refused(Status::Refused, "bad_grant"),
        ControlRefusal::NotThatContent => refused(Status::Conflict, "not_that_content"),
        ControlRefusal::NoKey => refused(Status::Refused, "no_key"),
        ControlRefusal::NotABundle => refused(Status::Refused, "not_a_bundle"),
        ControlRefusal::CouldNotRun { .. } => unavailable(),
    }
}

/// An answer with these fields and what the machine says a refused caller may read.
pub fn telling(status: Status, mut fields: Vec<(&str, String)>, told: Option<&TypedRefusal>) -> ApiAnswer {
    if let Some(told) = told {
        fields.push(("refused_by", refused_by(&told.refused_by)));
        fields.push(("would_pass", would_pass(&told.would_pass)));
        fields.push(("how_to_ask", how_to_ask(&told.how_to_ask)));
        fields.push(("words", quoted(&told.words())));
    }
    answer(status, &fields)
}

const KIND: &str = "kind";

fn of_kind(kind: &str, rest: &[(&str, String)]) -> String {
    let mut fields = vec![(KIND, quoted(kind))];
    fields.extend(rest.iter().cloned());
    written_object(&fields)
}

fn named(name: &Name) -> String {
    quoted(name.as_str())
}

const fn input_problem(problem: &InputProblem) -> &'static str {
    match problem {
        InputProblem::Undeclared => "undeclared",
        InputProblem::ServerDerived => "server_derived",
        InputProblem::WrongType => "wrong_type",
        InputProblem::Missing => "missing",
        InputProblem::Repeated => "repeated",
        InputProblem::NoServerValue => "no_server_value",
        InputProblem::PastALimit { .. } => "past_a_limit",
    }
}

fn refused_by(by: &RefusedBy) -> String {
    match by {
        RefusedBy::Guard {
            action,
            sentence,
            printed,
        } => of_kind(
            "guard",
            &[
                ("action", named(action)),
                ("sentence", quoted(&sentence.0)),
                ("printed", quoted(printed)),
            ],
        ),
        RefusedBy::Statement { name } => of_kind("statement", &[("name", quoted(name))]),
        RefusedBy::NoStatement => of_kind("no_statement", &[]),
        RefusedBy::Rule { rule, sentence } => {
            of_kind("rule", &[("rule", named(rule)), ("sentence", quoted(&sentence.0))])
        }
        RefusedBy::Sources { action } => of_kind("sources", &[("action", named(action))]),
        RefusedBy::Input { action, key, problem } => {
            let mut fields = vec![
                ("action", named(action)),
                ("key", quoted(key)),
                ("problem", quoted(input_problem(problem))),
            ];
            if let InputProblem::PastALimit { resource } = problem {
                fields.push(("resource", quoted(resource)));
            }
            of_kind("input", &fields)
        }
        RefusedBy::Effect { action, effect } => {
            of_kind("effect", &[("action", named(action)), ("effect", named(effect))])
        }
        RefusedBy::Undeclared { action } => of_kind("undeclared", &[("action", named(action))]),
        RefusedBy::KeyHeld { key, by } => {
            let mut fields = vec![("key", named(key))];
            fields.extend(by.as_ref().map(|by| ("by", quoted(by.as_str()))));
            of_kind("key_held", &fields)
        }
        RefusedBy::CouldNotRun { action } => of_kind("could_not_run", &[("action", named(action))]),
        RefusedBy::Request => of_kind("request", &[]),
        RefusedBy::Limit {
            resource,
            unit,
            most,
            set_by,
        } => {
            let (set_kind, words) = match set_by {
                LimitSetBy::Resource(words) => ("resource", words),
                LimitSetBy::Attack(words) => ("attack", words),
                LimitSetBy::Spec(words) => ("spec", words),
            };
            of_kind(
                "limit",
                &[
                    ("resource", quoted(resource)),
                    ("unit", quoted(unit_word(*unit))),
                    ("most", most.to_string()),
                    ("set_by", of_kind(set_kind, &[("words", quoted(words))])),
                ],
            )
        }
    }
}

const fn unit_word(unit: Unit) -> &'static str {
    match unit {
        Unit::Bytes => "bytes",
        Unit::Milliseconds => "milliseconds",
        Unit::Count => "count",
        Unit::Levels => "levels",
    }
}

fn would_pass(pass: &WouldLetThrough) -> String {
    let passes = |one: &LetThrough| {
        let (kind, name) = match &one.who {
            Who::Caller(CallerKind::Person) => ("caller", quoted("person")),
            Who::Caller(CallerKind::AgentForPerson) => ("caller", quoted("agent_for_person")),
            Who::Caller(CallerKind::App) => ("caller", quoted("app")),
            Who::Caller(CallerKind::Platform) => ("caller", quoted("platform")),
            Who::Caller(CallerKind::Anonymous) => ("caller", quoted("anonymous")),
            Who::AgentOfKind(kind) => ("agent_of_kind", named(kind)),
            Who::Group(group) => ("group", named(&group.0)),
            Who::Role(role) => ("role", named(&role.0)),
            Who::ImportedApp(alias) => ("imported_app", named(alias)),
            Who::Owners => ("owners", quoted("owners")),
        };
        of_kind(kind, &[("name", name), ("on_condition", one.on_condition.to_string())])
    };
    match pass {
        WouldLetThrough::Callers { who } => {
            let each: Vec<String> = who.iter().map(passes).collect();
            of_kind("callers", &[("who", written_list(&each))])
        }
        WouldLetThrough::Statuses { statuses } => {
            let each: Vec<String> = statuses.iter().map(named).collect();
            of_kind("earlier_state", &[("statuses", written_list(&each))])
        }
        WouldLetThrough::AnotherState => of_kind("another_state", &[]),
        WouldLetThrough::AnotherValueOfTheKey => of_kind("another_value_of_the_key", &[]),
        WouldLetThrough::ForbidNoLongerHolding => of_kind("forbid_no_longer_holding", &[]),
        WouldLetThrough::AnAbsentRecord => of_kind("an_absent_record", &[]),
        WouldLetThrough::ARecordThatExists => of_kind("a_record_that_exists", &[]),
        WouldLetThrough::InputItsSchemaTakes => of_kind("input_its_schema_takes", &[]),
        WouldLetThrough::AKey => of_kind("a_key", &[]),
        WouldLetThrough::AnotherKey => of_kind("another_key", &[]),
        WouldLetThrough::TheRecordAsItStands => of_kind("the_record_as_it_stands", &[]),
        WouldLetThrough::WithinTheLimit => of_kind("within_the_limit", &[]),
        WouldLetThrough::Nothing => of_kind("nothing", &[]),
    }
}

/// How to ask: what to post to the app's `decisions` route, as its body.
fn how_to_ask(how: &HowToAsk) -> String {
    match how {
        HowToAsk::FileDecision { asked, record } => {
            let what = match asked {
                Asked::Move { action } => ("action", named(action)),
                Asked::Read { record } => ("read", named(record)),
            };
            let body = written_object(&[what, ("record", quoted(record.as_str()))]);
            of_kind("file_decision", &[("post_to", quoted("decisions")), ("body", body)])
        }
        HowToAsk::NoDecisionHelps => of_kind("no_decision_helps", &[]),
    }
}
