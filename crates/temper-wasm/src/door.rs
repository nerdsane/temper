//! The door's one call function as a calling module sees it (S-MODULE-01, S-MODULE-02, S-MODULE-11): one form for every
//! calling module, which the kernel gives it, with only its destinations taken from its contract. Admission generates it
//! for each calling module, and a component whose `door-call` is of any other form is refused when a node loads it, so the
//! host's function only ever reads what the module could say.

// The form, in the interface language rustc's linker reads:
//
//   variant door-destination { <each destination its contract declares, in order> }
//   variant door-method { get, head, post, put, patch, delete }
//   record door-request { destination: door-destination, method: door-method, path: string,
//                         headers: list<tuple<string, string>>, body: string, key: option<string> }
//   record door-answer { status: u64, body: string }
//   variant door-reply { answered(door-answer), failed(u64), refused, unknown }
//   import door-call: func(request: door-request) -> door-reply;

use temper_ir::kinds::module::ModuleForm;
use temper_ir::values::Name;
use temper_kernel::module_call::{DoorMethod, DoorReply, DoorRequest};
use wasmtime::Engine;
use wasmtime::component::types::{ComponentFunc, ComponentItem, List, OptionType, Record, Tuple, Type, Variant};
use wasmtime::component::{Component, Val};

use crate::imports::DOOR_CALL;
use crate::values::label_of;

const DESTINATION: &str = "destination";
const METHOD: &str = "method";
const PATH: &str = "path";
const HEADERS: &str = "headers";
const BODY: &str = "body";
/// The key a call goes with, by its handle, or none (decision 173).
const KEY: &str = "key";
const STATUS: &str = "status";
const ANSWERED: &str = "answered";
const FAILED: &str = "failed";
const REFUSED: &str = "refused";
const UNKNOWN: &str = "unknown";

/// The method's label, as the door's function's variant has it.
fn method_label(method: DoorMethod) -> String {
    method.word().to_ascii_lowercase()
}

/// What the door's form reads of one of a component's types: the parts it is made of, and anything else as no part of it.
/// Each of the engine's cases is named, so one it gains is no part of the form until this names it.
enum Part<'a> {
    Text,
    Unsigned,
    List(&'a List),
    Record(&'a Record),
    Tuple(&'a Tuple),
    Variant(&'a Variant),
    Optional(&'a OptionType),
    NotOfTheForm,
}

fn part_of(ty: &Type) -> Part<'_> {
    match ty {
        Type::String => Part::Text,
        Type::U64 => Part::Unsigned,
        Type::List(list) => Part::List(list),
        Type::Record(record) => Part::Record(record),
        Type::Tuple(tuple) => Part::Tuple(tuple),
        Type::Variant(variant) => Part::Variant(variant),
        Type::Option(optional) => Part::Optional(optional),
        Type::Bool
        | Type::S8
        | Type::U8
        | Type::S16
        | Type::U16
        | Type::S32
        | Type::U32
        | Type::S64
        | Type::Float32
        | Type::Float64
        | Type::Char
        | Type::Enum(_)
        | Type::Result(_)
        | Type::Flags(_)
        | Type::Own(_)
        | Type::Borrow(_)
        | Type::Future(_)
        | Type::Stream(_)
        | Type::ErrorContext => Part::NotOfTheForm,
    }
}

fn is_text(ty: &Type) -> bool {
    matches!(part_of(ty), Part::Text)
}

fn is_unsigned(ty: &Type) -> bool {
    matches!(part_of(ty), Part::Unsigned)
}

/// Is this variant's cases these labels, in order, none with a payload?
fn is_named_cases(ty: &Type, labels: &[String]) -> bool {
    let Part::Variant(variant) = part_of(ty) else {
        return false;
    };
    let mut cases = variant.cases();
    let all = labels.iter().all(|label| {
        cases
            .next()
            .is_some_and(|case| case.name == label.as_str() && case.ty.is_none())
    });
    all && cases.next().is_none()
}

/// Is this a record of these fields, in order, each of the type `of` says a field of its name is?
fn is_record(ty: &Type, fields: &[&str], of: impl Fn(&str, &Type) -> bool) -> bool {
    let Part::Record(record) = part_of(ty) else {
        return false;
    };
    let mut held = record.fields();
    let all = fields
        .iter()
        .all(|field| held.next().is_some_and(|one| one.name == *field && of(field, &one.ty)));
    all && held.next().is_none()
}

fn is_string_pairs(ty: &Type) -> bool {
    let Part::List(list) = part_of(ty) else {
        return false;
    };
    let item = list.ty();
    let Part::Tuple(pair) = part_of(&item) else {
        return false;
    };
    let mut types = pair.types();
    let both = types.next().is_some_and(|one| is_text(&one)) && types.next().is_some_and(|other| is_text(&other));
    both && types.next().is_none()
}

fn is_optional_text(ty: &Type) -> bool {
    let Part::Optional(optional) = part_of(ty) else {
        return false;
    };
    is_text(&optional.ty())
}

fn is_request(ty: &Type, destinations: &[String]) -> bool {
    let methods: Vec<String> = DoorMethod::ALL.into_iter().map(method_label).collect();
    is_record(
        ty,
        &[DESTINATION, METHOD, PATH, HEADERS, BODY, KEY],
        |name, field| match name {
            DESTINATION => is_named_cases(field, destinations),
            METHOD => is_named_cases(field, &methods),
            HEADERS => is_string_pairs(field),
            KEY => is_optional_text(field),
            _ => is_text(field),
        },
    )
}

fn is_reply(ty: &Type) -> bool {
    let Part::Variant(variant) = part_of(ty) else {
        return false;
    };
    let mut cases = variant.cases();
    let mut next = || cases.next();
    let answered = next().is_some_and(|case| {
        case.name == ANSWERED
            && case.ty.as_ref().is_some_and(|answer| {
                is_record(answer, &[STATUS, BODY], |name, field| match name {
                    STATUS => is_unsigned(field),
                    _ => is_text(field),
                })
            })
    });
    let failed = next().is_some_and(|case| case.name == FAILED && case.ty.as_ref().is_some_and(is_unsigned));
    let refused = next().is_some_and(|case| case.name == REFUSED && case.ty.is_none());
    let unknown = next().is_some_and(|case| case.name == UNKNOWN && case.ty.is_none());
    answered && failed && refused && unknown && next().is_none()
}

fn is_the_door(function: &ComponentFunc, destinations: &[String]) -> bool {
    let mut parameters = function.params();
    let takes = matches!(parameters.next(), Some((_, request)) if is_request(&request, destinations));
    let mut results = function.results();
    let gives = matches!(results.next(), Some(reply) if is_reply(&reply));
    takes && parameters.next().is_none() && gives && results.next().is_none()
}

/// The labels a calling module's door-destination variant has: its contract's destinations, in order.
pub fn destination_labels(form: &ModuleForm) -> Vec<String> {
    match form {
        ModuleForm::Calling { destinations } => destinations.iter().map(label_of).collect(),
        ModuleForm::Pure => Vec::new(),
    }
}

/// Whether this component's `door-call`, if it imports one, is of the kernel's one form for a calling module of these
/// destinations. A pure module may import none, which [`crate::imports::allowed`] has refused already.
pub fn is_of_the_door_form(engine: &Engine, form: &ModuleForm, component: &Component) -> bool {
    let destinations = destination_labels(form);
    component
        .component_type()
        .imports(engine)
        .all(|(import, item)| match item {
            ComponentItem::ComponentFunc(function) if import == DOOR_CALL => is_the_door(&function, &destinations),
            ComponentItem::ComponentFunc(_)
            | ComponentItem::CoreFunc(_)
            | ComponentItem::Module(_)
            | ComponentItem::Component(_)
            | ComponentItem::ComponentInstance(_)
            | ComponentItem::Type(_)
            | ComponentItem::Resource(_) => true,
        })
}

/// The key handle an option of text names: `Some(None)` for none, and `None` for text that is no handle's name.
fn handle_of(value: &Val) -> Option<Option<Name>> {
    let Val::Option(held) = value else {
        return None;
    };
    match held {
        None => Some(None),
        Some(held) => Name::parse(&text_of(held)?).ok().map(Some),
    }
}

fn text_of(value: &Val) -> Option<String> {
    let Val::String(text) = value else {
        return None;
    };
    Some(text.clone())
}

/// The request a module made, as the kernel takes it, its destination named by the contract's own name, and its key by
/// the handle it names, if it names one. What the form checked at load makes this always read but for a key's text that
/// is no handle's name, and a value it does not read is no request, which is refused with nothing sent.
pub fn request_of(value: &Val, destinations: &[Name]) -> Option<DoorRequest> {
    let Val::Record(fields) = value else {
        return None;
    };
    let field = |name: &str| fields.iter().find(|(held, _)| held == name).map(|(_, value)| value);
    let Val::Variant(destination, None) = field(DESTINATION)? else {
        return None;
    };
    let destination = destinations.iter().find(|one| label_of(one) == *destination)?.clone();
    let Val::Variant(method, None) = field(METHOD)? else {
        return None;
    };
    let method = DoorMethod::ALL.into_iter().find(|one| method_label(*one) == *method)?;
    let Val::List(pairs) = field(HEADERS)? else {
        return None;
    };
    let mut headers = Vec::new();
    for pair in pairs {
        let Val::Tuple(both) = pair else {
            return None;
        };
        let [name, value] = both.as_slice() else {
            return None;
        };
        headers.push((text_of(name)?, text_of(value)?));
    }
    Some(DoorRequest {
        destination,
        method,
        path: text_of(field(PATH)?)?,
        headers,
        body: text_of(field(BODY)?)?,
        key: handle_of(field(KEY)?)?,
    })
}

/// What the module is handed, as its variant says it.
pub fn reply_to_val(reply: &DoorReply) -> Val {
    let case = |name: &str, payload: Option<Val>| Val::Variant(name.to_owned(), payload.map(Box::new));
    match reply {
        DoorReply::Answered { status, body } => case(
            ANSWERED,
            Some(Val::Record(vec![
                (STATUS.to_owned(), Val::U64(u64::from(*status))),
                (BODY.to_owned(), Val::String(body.clone())),
            ])),
        ),
        DoorReply::Failed { status } => case(FAILED, Some(Val::U64(u64::from(*status)))),
        DoorReply::Refused => case(REFUSED, None),
        DoorReply::Unknown => case(UNKNOWN, None),
    }
}
