//! What a caller hears when a request goes no further: a status and a typed code, and for a move's refusal what the
//! kernel's typed outcome says of it. Nothing here comes from a backend's text (S-COMMIT-02).

use temper_kernel::caller::CallerRefusal;
use temper_kernel::commit::RefusedFor;
use temper_kernel::platform::PlatformRefusal;

use crate::ApiAnswer;
use crate::json::{object, quoted};

/// HTTP's words for how an answer went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Done,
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

/// An answer with these fields.
pub fn answer(status: Status, fields: &[(&str, String)]) -> ApiAnswer {
    ApiAnswer {
        status: status.http_status(),
        headers: vec![(JSON_TYPE.0.to_owned(), JSON_TYPE.1.to_owned())],
        body: object(fields),
    }
}

/// A refusal with this typed code.
pub fn refused(status: Status, code: &str) -> ApiAnswer {
    answer(status, &[("code", quoted(code))])
}

/// A refusal with this typed code and what the kernel said of it, in its own fixed words.
pub fn refused_for(status: Status, code: &str, why: &str) -> ApiAnswer {
    answer(status, &[("code", quoted(code)), ("why", quoted(why))])
}

/// That nothing can say yet, which is no verdict on what was asked (S-AUTH-02).
pub fn unavailable() -> ApiAnswer {
    refused(Status::Unavailable, "unavailable")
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
    }
}

/// What a caller hears of a move the kernel refused, whose fields here are the spec's words and no value.
pub fn of_move(reason: &RefusedFor) -> ApiAnswer {
    match reason {
        RefusedFor::UndeclaredAction => refused(Status::NotFound, "undeclared_action"),
        RefusedFor::InvalidId => refused(Status::Malformed, "invalid_id"),
        RefusedFor::BadInput { why } => refused_for(Status::Malformed, "bad_input", why),
        RefusedFor::RecordExists => refused(Status::Conflict, "record_exists"),
        RefusedFor::NoSuchRecord => refused(Status::NotFound, "no_such_record"),
        RefusedFor::WrongStatus => refused(Status::Conflict, "wrong_status"),
        RefusedFor::Guard { sentence } => refused_for(Status::Refused, "guard", &sentence.0),
        RefusedFor::NoSuchChild { record } => refused_for(Status::NotFound, "no_such_child", record.as_str()),
        RefusedFor::ChildExists { record } => refused_for(Status::Conflict, "child_exists", record.as_str()),
        RefusedFor::RuleBroken { sentence, .. } => refused_for(Status::Refused, "rule_broken", &sentence.0),
        RefusedFor::RuleUnreadable { rule, .. } => refused_for(Status::Refused, "rule_unreadable", rule.as_str()),
        RefusedFor::EffectCannotApply { effect } => refused_for(Status::Refused, "effect", effect.as_str()),
        RefusedFor::CouldNotRun { .. } => refused(Status::Refused, "could_not_run"),
        RefusedFor::NoKey => refused(Status::Malformed, "no_idempotency_key"),
        RefusedFor::KeyConflict => refused(Status::Conflict, "key_conflict"),
        RefusedFor::RecordMoved => refused(Status::MovedPast, "record_moved"),
        RefusedFor::PolicyRefused => refused(Status::NotAllowed, "not_allowed"),
        RefusedFor::EngineError { .. } => refused(Status::Unavailable, "unavailable"),
        // A task hears this and goes on, so an answer that says it is a task that could not.
        RefusedFor::NeedsClaims { .. } => refused(Status::Unavailable, "unavailable"),
        RefusedFor::DispatchTransient => refused(Status::Unavailable, "DispatchTransient"),
        // The task read the holder under the caller's own door, so it names one only if the caller may read it.
        RefusedFor::KeyHeld { key, by } => {
            let mut fields = vec![("code", quoted("key_held")), ("key", quoted(key.as_str()))];
            if let Some(by) = by {
                fields.push(("by", quoted(by.as_str())));
            }
            answer(Status::Conflict, &fields)
        }
    }
}
