//! The door's one call function as a calling module sees it (S-MODULE-01, S-MODULE-02, S-MODULE-11): one form for every
//! calling module, which the kernel gives it, with only its destinations taken from its contract. Admission generates it
//! for each calling module, and a component whose `door-call` is of any other form is refused when a node loads it, so the
//! host's function only ever reads what the module could say.

// The form, in the interface language rustc's linker reads:
//
//   variant door-destination { <each destination its contract declares, in order> }
//   variant door-method { get, head, post, put, patch, delete }
//   variant door-encoding { raw, json-string, url, base64, hex }
//   record door-secret { handle: string, encoding: door-encoding }
//   variant door-leaf { text(string), secret(door-secret) }
//   record door-encoded { encoding: door-encoding, pieces: list<door-leaf> }
//   variant door-piece { text(string), secret(door-secret), encoded(door-encoded) }
//   record door-request { destination: door-destination, method: door-method, path: list<door-piece>,
//                         headers: list<tuple<string, list<door-piece>>>, body: list<door-piece> }
//   record door-answer { status: u64, body: string }
//   record door-too-large { status: u64, bytes: u64 }
//   variant door-reply { answered(door-answer), failed(u64), refused, unknown, too-large(door-too-large) }
//   import door-call: func(request: door-request) -> door-reply;
//
// A module built before `too-large` was a case has the four cases before it, and is handed a reply too large to hand over
// as `failed` under its status, as it was when it was admitted ([`ReplyForm`]).
//
// A module admitted under IR 18 or before has the form before pieces: `path: string`, `headers: list<tuple<string,
// string>>` and `body: string`, then `keys: list<string>`, or, older still, `key: option<string>`. A node runs a deployed
// module's stored wasm as it was admitted and never builds it again, so those forms stay loadable: each text is one text
// piece, and the keys it names, which say nothing of where they go, are kept aside, so a call that names any is refused
// with nothing sent ([`DoorRequest::old_form_keys`]). When no deployed module is of those forms, the reading goes (task
// t-v2-drop-old-key-abi).

use temper_ir::kinds::module::ModuleForm;
use temper_ir::values::Name;
use temper_kernel::module_call::{DoorMethod, DoorReply, DoorRequest, Encoding, Leaf, Piece, SecretPiece};
use wasmtime::Engine;
use wasmtime::component::types::{ComponentFunc, ComponentItem, List, Record, Tuple, Type, Variant};
use wasmtime::component::{Component, Val};

use crate::imports::DOOR_CALL;
use crate::values::label_of;

const DESTINATION: &str = "destination";
const METHOD: &str = "method";
const PATH: &str = "path";
const HEADERS: &str = "headers";
const BODY: &str = "body";
/// The keys a module of the form before pieces asks to go with, by their handles (task t-v2-drop-old-key-abi).
const KEYS: &str = "keys";
/// The one key, or none, of a module built before a call could ask for more (task t-v2-drop-old-key-abi).
const KEY: &str = "key";
const TEXT: &str = "text";
const SECRET: &str = "secret";
const ENCODED: &str = "encoded";
const HANDLE: &str = "handle";
const ENCODING: &str = "encoding";
const PIECES: &str = "pieces";
/// The labels of the closed set of encodings, in the order the form's variant lists them.
const ENCODINGS: [(&str, Encoding); 5] = [
    ("raw", Encoding::Raw),
    ("json-string", Encoding::JsonString),
    ("url", Encoding::Url),
    ("base64", Encoding::Base64),
    ("hex", Encoding::Hex),
];
const STATUS: &str = "status";
const ANSWERED: &str = "answered";
const FAILED: &str = "failed";
const REFUSED: &str = "refused";
const UNKNOWN: &str = "unknown";
const TOO_LARGE: &str = "too-large";
const BYTES: &str = "bytes";

/// Which form of the door's reply a calling module was built against. Both stay loadable, so a module admitted before
/// `too-large` was a case runs as it was admitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplyForm {
    /// Answered, failed, refused and unknown: a reply too large to hand over is `failed` under its status.
    FourCases,
    /// Those and `too-large`, with the reply's status and how many bytes its body was.
    WithTooLarge,
}

/// What a component imports of the door, as its form reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoorImport {
    /// No `door-call`, so it makes no door call.
    None,
    /// The kernel's form, with this form of the reply.
    Of(ReplyForm),
    /// A `door-call` of any other form, which a node refuses to load.
    NotOfTheForm,
}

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

/// Is this a list whose items are what `item` says?
fn is_list_of(ty: &Type, item: impl Fn(&Type) -> bool) -> bool {
    matches!(part_of(ty), Part::List(list) if item(&list.ty()))
}

/// Is this a variant of these cases, in order, each with the payload `payload` says a case of its name has?
fn is_cases(ty: &Type, labels: &[&str], payload: impl Fn(&str, &Type) -> bool) -> bool {
    let Part::Variant(variant) = part_of(ty) else {
        return false;
    };
    let mut cases = variant.cases();
    let all = labels.iter().all(|label| {
        cases
            .next()
            .is_some_and(|case| case.name == *label && case.ty.as_ref().is_some_and(|ty| payload(label, ty)))
    });
    all && cases.next().is_none()
}

fn is_encoding(ty: &Type) -> bool {
    let labels: Vec<String> = ENCODINGS.iter().map(|(label, _)| (*label).to_owned()).collect();
    is_named_cases(ty, &labels)
}

fn is_secret(ty: &Type) -> bool {
    is_record(ty, &[HANDLE, ENCODING], |name, field| match name {
        HANDLE => is_text(field),
        _ => is_encoding(field),
    })
}

fn is_leaf(ty: &Type) -> bool {
    is_cases(ty, &[TEXT, SECRET], |label, payload| match label {
        TEXT => is_text(payload),
        _ => is_secret(payload),
    })
}

fn is_piece(ty: &Type) -> bool {
    is_cases(ty, &[TEXT, SECRET, ENCODED], |label, payload| match label {
        TEXT => is_text(payload),
        SECRET => is_secret(payload),
        _ => is_record(payload, &[ENCODING, PIECES], |name, field| match name {
            ENCODING => is_encoding(field),
            _ => is_list_of(field, is_leaf),
        }),
    })
}

fn is_pieces(ty: &Type) -> bool {
    is_list_of(ty, is_piece)
}

/// A list of pairs of a header's name and its value, as `value` says the value is written.
fn is_header_list(ty: &Type, value: impl Fn(&Type) -> bool) -> bool {
    is_list_of(ty, |item| {
        let Part::Tuple(pair) = part_of(item) else {
            return false;
        };
        let mut types = pair.types();
        let both = types.next().is_some_and(|one| is_text(&one)) && types.next().is_some_and(|other| value(&other));
        both && types.next().is_none()
    })
}

fn is_request(ty: &Type, destinations: &[String]) -> bool {
    let methods: Vec<String> = DoorMethod::ALL.into_iter().map(method_label).collect();
    let pieces = |name: &str, field: &Type| match name {
        DESTINATION => is_named_cases(field, destinations),
        METHOD => is_named_cases(field, &methods),
        HEADERS => is_header_list(field, is_pieces),
        _ => is_pieces(field),
    };
    let before_pieces = |name: &str, field: &Type| match name {
        DESTINATION => is_named_cases(field, destinations),
        METHOD => is_named_cases(field, &methods),
        HEADERS => is_header_list(field, is_text),
        KEYS => is_list_of(field, is_text),
        KEY => matches!(field, Type::Option(optional) if is_text(&optional.ty())),
        _ => is_text(field),
    };
    is_record(ty, &[DESTINATION, METHOD, PATH, HEADERS, BODY], pieces)
        || [KEYS, KEY]
            .into_iter()
            .any(|keys| is_record(ty, &[DESTINATION, METHOD, PATH, HEADERS, BODY, keys], before_pieces))
}

fn is_reply(ty: &Type) -> Option<ReplyForm> {
    let Part::Variant(variant) = part_of(ty) else {
        return None;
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
    if !(answered && failed && refused && unknown) {
        return None;
    }
    let Some(fifth) = next() else {
        return Some(ReplyForm::FourCases);
    };
    let too_large = fifth.name == TOO_LARGE
        && fifth
            .ty
            .as_ref()
            .is_some_and(|payload| is_record(payload, &[STATUS, BYTES], |_, field| is_unsigned(field)));
    (too_large && next().is_none()).then_some(ReplyForm::WithTooLarge)
}

fn door_of(function: &ComponentFunc, destinations: &[String]) -> DoorImport {
    let mut parameters = function.params();
    let takes = matches!(parameters.next(), Some((_, request)) if is_request(&request, destinations));
    let mut results = function.results();
    let gives = results.next().as_ref().and_then(is_reply);
    match gives {
        Some(form) if takes && parameters.next().is_none() && results.next().is_none() => DoorImport::Of(form),
        Some(_) | None => DoorImport::NotOfTheForm,
    }
}

/// The labels a calling module's door-destination variant has: its contract's destinations, in order.
pub fn destination_labels(form: &ModuleForm) -> Vec<String> {
    match form {
        ModuleForm::Calling { destinations } => destinations.iter().map(label_of).collect(),
        ModuleForm::Pure => Vec::new(),
    }
}

/// What this component imports of the door: none, the kernel's one form for a calling module of these destinations with
/// the form of reply it was built against, or a `door-call` of another form. A pure module may import none, which
/// [`crate::imports::allowed`] has refused already.
pub fn door_import(engine: &Engine, form: &ModuleForm, component: &Component) -> DoorImport {
    let destinations = destination_labels(form);
    let mut found = DoorImport::None;
    for (import, item) in component.component_type().imports(engine) {
        match item {
            ComponentItem::ComponentFunc(function) if import == DOOR_CALL => found = door_of(&function, &destinations),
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

/// A key's handle and encoding, as the form's record holds them. Text that is no handle's name, or a label no encoding
/// has, is no piece.
fn secret_of(value: &Val) -> Option<SecretPiece> {
    let Val::Record(fields) = value else {
        return None;
    };
    let field = |name: &str| fields.iter().find(|(held, _)| held == name).map(|(_, value)| value);
    let handle = Name::parse(&text_of(field(HANDLE)?)?).ok()?;
    let Val::Variant(label, None) = field(ENCODING)? else {
        return None;
    };
    let encoding = ENCODINGS
        .iter()
        .find(|(one, _)| one == label)
        .map(|(_, encoding)| *encoding)?;
    Some(SecretPiece { handle, encoding })
}

fn leaf_of(value: &Val) -> Option<Leaf> {
    match value {
        Val::Variant(label, Some(payload)) if label == TEXT => Some(Leaf::Text(text_of(payload)?)),
        Val::Variant(label, Some(payload)) if label == SECRET => Some(Leaf::Secret(secret_of(payload)?)),
        _ => None,
    }
}

fn piece_of(value: &Val) -> Option<Piece> {
    let Val::Variant(label, Some(payload)) = value else {
        return None;
    };
    match label.as_str() {
        TEXT => Some(Piece::Text(text_of(payload)?)),
        SECRET => Some(Piece::Secret(secret_of(payload)?)),
        ENCODED => {
            let Val::Record(fields) = payload.as_ref() else {
                return None;
            };
            let field = |name: &str| fields.iter().find(|(held, _)| held == name).map(|(_, value)| value);
            let Val::Variant(encoding, None) = field(ENCODING)? else {
                return None;
            };
            let encoding = ENCODINGS.iter().find(|(one, _)| one == encoding).map(|(_, one)| *one)?;
            let Val::List(leaves) = field(PIECES)? else {
                return None;
            };
            let pieces = leaves.iter().map(leaf_of).collect::<Option<Vec<_>>>()?;
            Some(Piece::Encoded { encoding, pieces })
        }
        _ => None,
    }
}

/// A list of pieces in the form's, or, from a module of the form before pieces, its text as one text piece.
fn pieces_of(value: &Val) -> Option<Vec<Piece>> {
    match value {
        Val::List(pieces) => pieces.iter().map(piece_of).collect(),
        Val::String(text) => Some(vec![Piece::Text(text.clone())]),
        _ => None,
    }
}

/// The request a module made, as the kernel takes it, its destination named by the contract's own name, and each key by
/// the handle a piece names. What the form checked at load makes this always read but for a key's text that is no
/// handle's name, and a value it does not read is no request, which is refused with nothing sent.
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
        headers.push((text_of(name)?, pieces_of(value)?));
    }
    // A module of the form before pieces names its keys in a list of text, or in an option of one; text that is no
    // handle's name is no request.
    let handles: Vec<&Val> = match (field(KEYS), field(KEY)) {
        (None, None) => Vec::new(),
        (Some(Val::List(keys)), None) => keys.iter().collect(),
        (None, Some(Val::Option(key))) => key.as_deref().into_iter().collect(),
        _ => return None,
    };
    let old_form_keys = handles
        .into_iter()
        .map(|key| Name::parse(&text_of(key)?).ok())
        .collect::<Option<Vec<_>>>()?;
    Some(DoorRequest {
        destination,
        method,
        path: pieces_of(field(PATH)?)?,
        headers,
        body: pieces_of(field(BODY)?)?,
        old_form_keys,
    })
}

/// What the module is handed, as its variant says it: a reply too large to hand over is `too-large` to a module of that
/// form, and `failed` under its status to one built before the case was there.
pub fn reply_to_val(reply: &DoorReply, form: ReplyForm) -> Val {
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
        DoorReply::Refused | DoorReply::KeyWithoutPieces => case(REFUSED, None),
        DoorReply::Unknown => case(UNKNOWN, None),
        DoorReply::TooLarge { status, bytes } => match form {
            ReplyForm::WithTooLarge => case(
                TOO_LARGE,
                Some(Val::Record(vec![
                    (STATUS.to_owned(), Val::U64(u64::from(*status))),
                    (BYTES.to_owned(), Val::U64(*bytes)),
                ])),
            ),
            ReplyForm::FourCases => case(FAILED, Some(Val::U64(u64::from(*status)))),
        },
    }
}
