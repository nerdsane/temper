use temper_ir::json::base64_of;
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
use crate::described::OCTETS;
use crate::json::{object, quoted, written_list, written_object};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Done,
    Accepted,
    NoContent,
    PartialContent,
    Elsewhere,
    Malformed,
    NotVerified,
    NotAllowed,
    NotFound,
    Conflict,
    Gone,
    MovedPast,
    BodyTooLong,
    RangeNotSatisfiable,
    Refused,
    HeadTooLong,
    Unavailable,
}

impl Status {
    /// The HTTP status this answers under.
    #[must_use]
    pub fn http_status(self) -> u16 {
        let word = match self {
            Self::Done => "200",
            Self::Accepted => "202",
            Self::NoContent => "204",
            Self::PartialContent => "206",
            Self::Elsewhere => "307",
            Self::Malformed => "400",
            Self::NotVerified => "401",
            Self::NotAllowed => "403",
            Self::NotFound => "404",
            Self::Conflict => "409",
            Self::Gone => "410",
            Self::MovedPast => "412",
            Self::BodyTooLong => "413",
            Self::RangeNotSatisfiable => "416",
            Self::Refused => "422",
            Self::HeadTooLong => "431",
            Self::Unavailable => "503",
        };
        word.parse().unwrap_or(u16::MAX)
    }
}

const JSON_TYPE: (&str, &str) = ("content-type", "application/json");
const CONTENT_TYPE: &str = "content-type";
const CONTENT_LENGTH: &str = "content-length";
const CONTENT_RANGE: &str = "content-range";
const ACCEPT_RANGES: &str = "accept-ranges";
const REPR_DIGEST: &str = "repr-digest";
const BYTES_UNIT: &str = "bytes";

/// RFC 9530 `Repr-Digest` structured byte sequence (`sha-256=:<base64>:`) naming the complete representation's SHA-256.
fn repr_digest(sha256: &[u8]) -> (String, String) {
    (REPR_DIGEST.to_owned(), format!("sha-256=:{}:", base64_of(sha256)))
}

pub fn answer(status: Status, fields: &[(&str, String)]) -> ApiAnswer {
    ApiAnswer {
        status: status.http_status(),
        headers: vec![(JSON_TYPE.0.to_owned(), JSON_TYPE.1.to_owned())],
        body: object(fields),
    }
}

/// What the simulation program answered whole (S-READ-10): its JSON body under its status, if that is a status an API
/// answer has.
pub fn written_answer(status: u16, body: Vec<u8>) -> Option<ApiAnswer> {
    let known = [
        Status::Done,
        Status::Malformed,
        Status::NotAllowed,
        Status::NotFound,
        Status::Gone,
        Status::BodyTooLong,
        Status::Unavailable,
    ];
    known.iter().any(|one| one.http_status() == status).then(|| ApiAnswer {
        status,
        headers: vec![(JSON_TYPE.0.to_owned(), JSON_TYPE.1.to_owned())],
        body,
    })
}

/// A record's file, as bytes of no type of their own, since what an upload said its type was is never kept (S-READ-08),
/// under the position of the read that let it through, which an upload's If-Match names.
pub fn file(bytes: Vec<u8>, position: u64, sha256: &[u8]) -> ApiAnswer {
    ApiAnswer {
        status: Status::Done.http_status(),
        headers: vec![
            (CONTENT_TYPE.to_owned(), OCTETS.to_owned()),
            (ACCEPT_RANGES.to_owned(), BYTES_UNIT.to_owned()),
            ("etag".to_owned(), format!("\"{position}\"")),
            repr_digest(sha256),
        ],
        body: bytes,
    }
}

/// Metadata-only `HEAD /$value` answer served directly from the record's committed blob header with zero store I/O
/// (S-READ-08, RFC 9110 section 9.3.2).
pub fn file_head(size: u64, position: u64, sha256: &[u8]) -> ApiAnswer {
    ApiAnswer {
        status: Status::Done.http_status(),
        headers: vec![
            (CONTENT_TYPE.to_owned(), OCTETS.to_owned()),
            (CONTENT_LENGTH.to_owned(), size.to_string()),
            (ACCEPT_RANGES.to_owned(), BYTES_UNIT.to_owned()),
            ("etag".to_owned(), format!("\"{position}\"")),
            repr_digest(sha256),
        ],
        body: Vec::new(),
    }
}

/// A partial `206 Partial Content` slice of a record's file (S-READ-08, RFC 9110 section 14.2).
/// `Repr-Digest` always names the complete representation's SHA-256 per RFC 9530 section 2.
pub fn file_partial(
    bytes: Vec<u8>,
    start: u64,
    end_inclusive: u64,
    total: u64,
    position: u64,
    sha256: &[u8],
) -> ApiAnswer {
    ApiAnswer {
        status: Status::PartialContent.http_status(),
        headers: vec![
            (CONTENT_TYPE.to_owned(), OCTETS.to_owned()),
            (
                CONTENT_RANGE.to_owned(),
                format!("bytes {start}-{end_inclusive}/{total}"),
            ),
            (ACCEPT_RANGES.to_owned(), BYTES_UNIT.to_owned()),
            ("etag".to_owned(), format!("\"{position}\"")),
            repr_digest(sha256),
        ],
        body: bytes,
    }
}

/// `416 Range Not Satisfiable` for an unsatisfiable `Range: bytes=...` on a permitted file read, with zero store I/O
/// (S-READ-08, RFC 9110 section 15.5.17).
pub fn file_range_unsatisfiable(total: u64, position: u64) -> ApiAnswer {
    ApiAnswer {
        status: Status::RangeNotSatisfiable.http_status(),
        headers: vec![
            (CONTENT_RANGE.to_owned(), format!("bytes */{total}")),
            (ACCEPT_RANGES.to_owned(), BYTES_UNIT.to_owned()),
            ("etag".to_owned(), format!("\"{position}\"")),
        ],
        body: Vec::new(),
    }
}

pub fn document(kind: &str, body: String) -> ApiAnswer {
    ApiAnswer {
        status: Status::Done.http_status(),
        headers: vec![(CONTENT_TYPE.to_owned(), kind.to_owned())],
        body: body.into_bytes(),
    }
}

pub fn refused(status: Status, code: &str) -> ApiAnswer {
    answer(status, &[("code", quoted(code))])
}

pub fn refused_naming(status: Status, code: &str, names: &str) -> ApiAnswer {
    answer(status, &[("code", quoted(code)), ("names", quoted(names))])
}

pub fn refused_past<A: Amount>(status: Status, code: &str, names: Option<&str>, limit: Limit<A>) -> ApiAnswer {
    let mut fields = vec![("code", quoted(code))];
    fields.extend(names.map(|names| ("names", quoted(names))));
    telling(status, fields, Some(&TypedRefusal::of_limit(limit)))
}

pub fn refused_for(status: Status, code: &str, why: &str) -> ApiAnswer {
    answer(status, &[("code", quoted(code)), ("why", quoted(why))])
}

pub fn unavailable() -> ApiAnswer {
    refused(Status::Unavailable, "unavailable")
}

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
        CallerRefusal::CapClaim => (Status::NotVerified, "cap_claim"),
    };
    refused(status, code)
}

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
        // The version the key holds, so a writer that compared against another writes again at it (S-DOOR-03).
        PlatformRefusal::StaleVersion { current } => answer(
            Status::Conflict,
            &[("code", quoted("stale_version")), ("current", current.to_string())],
        ),
    }
}

fn code_of_move(reason: &RefusedFor) -> (Status, &'static str, Option<&str>) {
    let (status, why) = match reason {
        RefusedFor::UndeclaredAction | RefusedFor::NoSuchRecord => (Status::NotFound, None),
        RefusedFor::InvalidId | RefusedFor::NoKey => (Status::Malformed, None),
        RefusedFor::BadInput { why } => (Status::Malformed, Some(why.as_str())),
        RefusedFor::RecordExists | RefusedFor::WrongStatus | RefusedFor::KeyConflict | RefusedFor::KeyHeld { .. } => {
            (Status::Conflict, None)
        }
        RefusedFor::Guard { sentence } | RefusedFor::RuleBroken { sentence, .. } => {
            (Status::Refused, Some(sentence.0.as_str()))
        }
        RefusedFor::NoSuchChild { record } => (Status::NotFound, Some(record.as_str())),
        RefusedFor::ChildExists { record } | RefusedFor::ChildOfAnother { record } => {
            (Status::Conflict, Some(record.as_str()))
        }
        RefusedFor::RuleUnreadable { rule, .. } => (Status::Refused, Some(rule.as_str())),
        RefusedFor::EffectCannotApply { effect } => (Status::Refused, Some(effect.as_str())),
        RefusedFor::CouldNotRun { .. } => (Status::Refused, None),
        RefusedFor::RecordMoved => (Status::MovedPast, None),
        RefusedFor::AppHeld => (Status::Conflict, None),
        RefusedFor::PolicyRefused => (Status::NotAllowed, None),
        RefusedFor::EngineError { .. } | RefusedFor::NeedsClaims { .. } | RefusedFor::DispatchTransient => {
            (Status::Unavailable, None)
        }
    };
    (status, reason.code(), why)
}

const NOT_ALLOWED: &str = "not_allowed";

pub fn by_policy(told: Option<&TypedRefusal>) -> bool {
    told.is_some_and(|told| matches!(told.refused_by, RefusedBy::NoStatement | RefusedBy::Statement { .. }))
}

pub fn of_move(reason: &RefusedFor, told: Option<&TypedRefusal>) -> ApiAnswer {
    let (status, code, why) = if by_policy(told) {
        (Status::NotAllowed, NOT_ALLOWED, None)
    } else {
        code_of_move(reason)
    };
    let mut fields = vec![("code", quoted(code))];
    fields.extend(why.map(|why| ("why", quoted(why))));
    let held = if let RefusedFor::KeyHeld { key, by } = reason {
        fields.push(("key", quoted(key.as_str())));
        fields.extend(by.as_ref().map(|by| ("by", quoted(by.as_str()))));
        told.is_none().then(|| TypedRefusal::of_key_held(key, by.as_ref()))
    } else {
        None
    };
    telling(status, fields, told.or(held.as_ref()))
}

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
        ControlRefusal::HasMaker => refused(Status::Refused, "has_maker"),
        ControlRefusal::Erased => refused(Status::Refused, "erased"),
        ControlRefusal::NoSuchGrant => refused(Status::NotFound, "no_such_grant"),
        ControlRefusal::BadGrant => refused(Status::Refused, "bad_grant"),
        ControlRefusal::NoChange => refused(Status::Refused, "no_change"),
        ControlRefusal::NotThatContent => refused(Status::Conflict, "not_that_content"),
        ControlRefusal::NoKey => refused(Status::Refused, "no_key"),
        ControlRefusal::NotABundle => refused(Status::Refused, "not_a_bundle"),
        ControlRefusal::NotASource => refused(Status::Malformed, crate::source::MALFORMED_SOURCE),
        ControlRefusal::CouldNotRun { .. } => unavailable(),
    }
}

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
        InputProblem::OutOfOrder => "out_of_order",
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
            Who::Caller(CallerKind::Hook) => ("caller", quoted("hook")),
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
