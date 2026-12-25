//! The egress adapter's one call function as a calling module sees it (S-MODULE-01, S-MODULE-02, S-MODULE-11): one form for every
//! calling module, which the kernel gives it, with only its destinations taken from its contract. Admission generates it
//! for each calling module, and a component whose `egress-call` is of any other form is refused when a node loads it, so the
//! host's function only ever reads what the module could say.

// The form, in the interface language rustc's linker reads:
//
//   variant egress-destination { <each destination its contract declares, in order> }
//   variant egress-method { get, head, post, put, patch, delete }
//   record egress-request { destination: egress-destination, method: egress-method, path: string,
//                         headers: list<tuple<string, string>>, body: list<u8> }
//   record egress-answer { status: u64, headers: list<tuple<string, string>>, body: list<u8> }
//   record egress-too-large { status: u64, bytes: u64 }
//   variant egress-reply { answered(egress-answer), failed(u64), refused, unknown, too-large(egress-too-large) }
//   import egress-call: func(request: egress-request) -> egress-reply;
//
// An answer is any status the far side sent, with its headers and its body as bytes. A module built before bodies were
// bytes (IR 18 and before) has a request whose body is a string and that ends with `keys: list<string>`, or before that
// `key: option<string>`, and an answer of a status and a string body, a 2xx alone: it is handed any other status as
// `failed`, and a body that is not text as `failed` too, as it was when it was admitted ([`ReplyForm`]), and a call of
// its that names a key is refused, since only a signing module is handed one now. A module built before `too-large` was
// a case has the four cases before it, and is handed a reply too large to hand over as `failed` under its status. Those
// forms stay loadable only because a node runs a deployed module's stored wasm as it was admitted and never builds it
// again (task t-v2-drop-old-key-abi).

use temper_ir::kinds::module::ModuleForm;
use temper_ir::values::Name;
use temper_kernel::effects::AttemptHeard;
use temper_kernel::module_call::{EgressMethod, EgressReply, EgressRequest};
use wasmtime::Engine;
use wasmtime::component::types::{ComponentFunc, ComponentItem, List, Record, Tuple, Type, Variant};
use wasmtime::component::{Component, Val};

use crate::imports::EGRESS_CALL;
use crate::values::label_of;

const DESTINATION: &str = "destination";
const METHOD: &str = "method";
const PATH: &str = "path";
const HEADERS: &str = "headers";
const BODY: &str = "body";
/// The keys a module built before bodies were bytes asked to go with (task t-v2-drop-old-key-abi).
const KEYS: &str = "keys";
/// The one key, or none, of a module built before a call could ask for more.
const KEY: &str = "key";
const STATUS: &str = "status";
const ANSWERED: &str = "answered";
const FAILED: &str = "failed";
const REFUSED: &str = "refused";
const UNKNOWN: &str = "unknown";
const TOO_LARGE: &str = "too-large";
const BYTES: &str = "bytes";

/// Which form of the egress adapter's reply a calling module was built against. Each stays loadable, so a module admitted before
/// a form changed runs as it was admitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplyForm {
    /// Answered (a 2xx with a text body), failed, refused and unknown: a reply too large to hand over is `failed` under
    /// its status.
    FourCases,
    /// Those and `too-large`, with the reply's status and how many bytes its body was.
    WithTooLarge,
    /// Answered with any status, its headers and its body as bytes, and the other four.
    Bytes,
}

/// What a component imports of the egress adapter, as its form reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EgressImport {
    /// No `egress-call`, so it makes no egress call.
    None,
    /// The kernel's form, with this form of the reply.
    Of(ReplyForm),
    /// An `egress-call` of any other form, which a node refuses to load.
    NotOfTheForm,
}

/// The method's label, as the egress adapter's function's variant has it.
fn method_label(method: EgressMethod) -> String {
    method.word().to_ascii_lowercase()
}

/// What the egress adapter's form reads of one of a component's types: the parts it is made of, and anything else as no part of it.
/// Each of the engine's cases is named, so one it gains is no part of the form until this names it.
enum Part<'a> {
    Text,
    Byte,
    Unsigned,
    List(&'a List),
    Record(&'a Record),
    Tuple(&'a Tuple),
    Variant(&'a Variant),
    NotOfTheForm,
}

fn part_of(ty: &Type) -> Part<'_> {
    match ty {
        Type::String => Part::Text,
        Type::U8 => Part::Byte,
        Type::U64 => Part::Unsigned,
        Type::List(list) => Part::List(list),
        Type::Record(record) => Part::Record(record),
        Type::Tuple(tuple) => Part::Tuple(tuple),
        Type::Variant(variant) => Part::Variant(variant),
        Type::Bool
        | Type::S8
        | Type::S16
        | Type::U16
        | Type::S32
        | Type::U32
        | Type::S64
        | Type::Float32
        | Type::Float64
        | Type::Char
        | Type::Enum(_)
        | Type::Option(_)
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

fn is_bytes(ty: &Type) -> bool {
    matches!(part_of(ty), Part::List(list) if matches!(part_of(&list.ty()), Part::Byte))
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

fn is_request(ty: &Type, destinations: &[String]) -> bool {
    let methods: Vec<String> = EgressMethod::ALL.into_iter().map(method_label).collect();
    let of = |bytes: bool| {
        let methods = &methods;
        move |name: &str, field: &Type| match name {
            DESTINATION => is_named_cases(field, destinations),
            METHOD => is_named_cases(field, methods),
            HEADERS => is_string_pairs(field),
            KEYS => matches!(part_of(field), Part::List(list) if is_text(&list.ty())),
            KEY => matches!(field, Type::Option(optional) if is_text(&optional.ty())),
            BODY if bytes => is_bytes(field),
            _ => is_text(field),
        }
    };
    is_record(ty, &[DESTINATION, METHOD, PATH, HEADERS, BODY], of(true))
        || [KEYS, KEY]
            .into_iter()
            .any(|keys| is_record(ty, &[DESTINATION, METHOD, PATH, HEADERS, BODY, keys], of(false)))
}

fn is_reply(ty: &Type) -> Option<ReplyForm> {
    let Part::Variant(variant) = part_of(ty) else {
        return None;
    };
    let mut cases = variant.cases();
    let mut next = || cases.next();
    let answered = next().and_then(|case| {
        let answer = case.ty.as_ref().filter(|_| case.name == ANSWERED)?;
        let bytes = is_record(answer, &[STATUS, HEADERS, BODY], |name, field| match name {
            STATUS => is_unsigned(field),
            HEADERS => is_string_pairs(field),
            _ => is_bytes(field),
        });
        let text = is_record(answer, &[STATUS, BODY], |name, field| match name {
            STATUS => is_unsigned(field),
            _ => is_text(field),
        });
        (bytes || text).then_some(bytes)
    });
    let failed = next().is_some_and(|case| case.name == FAILED && case.ty.as_ref().is_some_and(is_unsigned));
    let refused = next().is_some_and(|case| case.name == REFUSED && case.ty.is_none());
    let unknown = next().is_some_and(|case| case.name == UNKNOWN && case.ty.is_none());
    let bytes = answered.filter(|_| failed && refused && unknown)?;
    let Some(fifth) = next() else {
        return (!bytes).then_some(ReplyForm::FourCases);
    };
    let too_large = fifth.name == TOO_LARGE
        && fifth
            .ty
            .as_ref()
            .is_some_and(|payload| is_record(payload, &[STATUS, BYTES], |_, field| is_unsigned(field)));
    let form = if bytes {
        ReplyForm::Bytes
    } else {
        ReplyForm::WithTooLarge
    };
    (too_large && next().is_none()).then_some(form)
}

fn egress_import_for(function: &ComponentFunc, destinations: &[String]) -> EgressImport {
    let mut parameters = function.params();
    let takes = matches!(parameters.next(), Some((_, request)) if is_request(&request, destinations));
    let mut results = function.results();
    let gives = results.next().as_ref().and_then(is_reply);
    match gives {
        Some(form) if takes && parameters.next().is_none() && results.next().is_none() => EgressImport::Of(form),
        Some(_) | None => EgressImport::NotOfTheForm,
    }
}

/// The labels a calling module's egress-destination variant has: its contract's destinations, in order.
pub fn destination_labels(form: &ModuleForm) -> Vec<String> {
    match form {
        ModuleForm::Calling { destinations } => destinations.iter().map(label_of).collect(),
        ModuleForm::Pure | ModuleForm::Signing | ModuleForm::Verifying => Vec::new(),
    }
}

/// What this component imports of the egress adapter: none, the kernel's one form for a calling module of these destinations with
/// the form of reply it was built against, or an `egress-call` of another form. A pure module may import none, which
/// [`crate::imports::allowed`] has refused already.
pub fn egress_import(engine: &Engine, form: &ModuleForm, component: &Component) -> EgressImport {
    let destinations = destination_labels(form);
    let mut found = EgressImport::None;
    for (import, item) in component.component_type().imports(engine) {
        match item {
            // Admission builds a component with one call function, so one that imports it under both names is not its form.
            ComponentItem::ComponentFunc(function) if import == EGRESS_CALL => {
                found = match found {
                    EgressImport::None => egress_import_for(&function, &destinations),
                    EgressImport::Of(_) | EgressImport::NotOfTheForm => EgressImport::NotOfTheForm,
                }
            }
            ComponentItem::ComponentFunc(_)
            | ComponentItem::CoreFunc(_)
            | ComponentItem::Module(_)
            | ComponentItem::Component(_)
            | ComponentItem::ComponentInstance(_)
            | ComponentItem::Type(_)
            | ComponentItem::Resource(_) => {}
        }
    }
    found
}

fn text_of(value: &Val) -> Option<String> {
    let Val::String(text) = value else {
        return None;
    };
    Some(text.clone())
}

fn bytes_of(value: &Val) -> Option<Vec<u8>> {
    let Val::List(items) = value else {
        return None;
    };
    items
        .iter()
        .map(|item| if let Val::U8(byte) = item { Some(*byte) } else { None })
        .collect()
}

/// The request a module made, as the kernel takes it, its destination named by the contract's own name, and, from a
/// module of a form before bodies were bytes, the keys it asks by the handles it names. What the form checked at load
/// makes this always read but for a key's text that is no handle's name, and a value it does not read is no request,
/// which is refused with nothing sent.
pub fn request_of(value: &Val, destinations: &[Name]) -> Option<EgressRequest> {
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
    let method = EgressMethod::ALL
        .into_iter()
        .find(|one| method_label(*one) == *method)?;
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
    // An old form's key handles: a list of text names, or the one an option names, if it names one; text that is no
    // handle's name is no request. The form now names none, and its body is bytes.
    let (handles, body): (Vec<&Val>, Vec<u8>) = match (field(KEYS), field(KEY), field(BODY)?) {
        (None, None, body) => (Vec::new(), bytes_of(body)?),
        (Some(Val::List(keys)), None, body) => (keys.iter().collect(), text_of(body)?.into_bytes()),
        (None, Some(Val::Option(key)), body) => (key.as_deref().into_iter().collect(), text_of(body)?.into_bytes()),
        _ => return None,
    };
    let keys = handles
        .into_iter()
        .map(|key| Name::parse(&text_of(key)?).ok())
        .collect::<Option<Vec<_>>>()?;
    Some(EgressRequest {
        destination,
        method,
        path: text_of(field(PATH)?)?,
        headers,
        body,
        old_form_keys: keys,
    })
}

/// What the module is handed, as its variant says it: a reply too large to hand over is `too-large` to a module of that
/// form, and `failed` under its status to one built before the case was there.
pub fn reply_to_val(reply: &EgressReply, form: ReplyForm) -> Val {
    let case = |name: &str, payload: Option<Val>| Val::Variant(name.to_owned(), payload.map(Box::new));
    let failed = |status: &u16| case(FAILED, Some(Val::U64(u64::from(*status))));
    // A case whose payload is a record of the status and these fields after it.
    let of_status = |name: &str, status: &u16, rest: Vec<(&str, Val)>| {
        let fields = core::iter::once((STATUS, Val::U64(u64::from(*status)))).chain(rest);
        let fields: Vec<(String, Val)> = fields.map(|(field, val)| (field.to_owned(), val)).collect();
        case(name, Some(Val::Record(fields)))
    };
    let pairs = |headers: &[(String, String)]| {
        let pair =
            |(name, value): &(String, String)| Val::Tuple(vec![Val::String(name.clone()), Val::String(value.clone())]);
        Val::List(headers.iter().map(pair).collect())
    };
    match reply {
        EgressReply::Answered { status, headers, body } => match form {
            ReplyForm::Bytes => {
                let body = Val::List(body.iter().copied().map(Val::U8).collect());
                of_status(ANSWERED, status, vec![(HEADERS, pairs(headers)), (BODY, body)])
            }
            // A form before bodies were bytes was answered only a 2xx with a text body, was unknown where an attempt is
            // (AttemptHeard::of_status), and failed under its status else.
            ReplyForm::FourCases | ReplyForm::WithTooLarge => match AttemptHeard::of_status(*status, body.clone()) {
                AttemptHeard::Answered(body) => match String::from_utf8(body) {
                    Ok(text) => of_status(ANSWERED, status, vec![(BODY, Val::String(text))]),
                    Err(_) => failed(status),
                },
                AttemptHeard::Unknown => case(UNKNOWN, None),
                AttemptHeard::Transient | AttemptHeard::Failed | AttemptHeard::Refused(_) => failed(status),
            },
        },
        EgressReply::Failed { status } => failed(status),
        EgressReply::Refused | EgressReply::KeyWithoutMiddleware => case(REFUSED, None),
        EgressReply::Unknown => case(UNKNOWN, None),
        EgressReply::TooLarge { status, bytes } => match form {
            ReplyForm::WithTooLarge | ReplyForm::Bytes => of_status(TOO_LARGE, status, vec![(BYTES, Val::U64(*bytes))]),
            ReplyForm::FourCases => failed(status),
        },
    }
}
