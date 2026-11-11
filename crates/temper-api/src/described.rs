//! An app's generated description (S-READ-03): its `$metadata` and, through the OASIS mapping, its OpenAPI document. Each
//! comes from the admitted IR's typed lists and is never written by hand, so what a version declares is what it describes,
//! and it reads no record. The namespace is the app's id, and an action a request could never reach, which no statement
//! permits to one, is not described.

use temper_ir::json::{Json, field_keeping_text};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Sources};
use temper_ir::kinds::policy::{Decision, Policy, What, Who};
use temper_ir::kinds::record::{Field, Record, STAMP_NAMES};
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::schema::{InputKey, InputSource};
use temper_ir::values::{Int, Name, Type};

use crate::json::written;
use crate::kernel_routes::{KERNEL_ROUTES, RouteBody};
use crate::query;

/// The alias `$metadata` gives the app's namespace, and what a qualified name starts with under it, so a call the site
/// builds from one app's description reads the same on another's.
const NAMESPACE_ALIAS: &str = "App";
pub const UNDER_THE_ALIAS: &str = "App.";
/// The answer's header that names the bundle it was served under.
pub const BUNDLE_HEADER: &str = "x-temper-bundle";
/// The request's header that pins the bundle it was built for.
pub const PIN_HEADER: &str = "x-temper-pinned-version";
/// The header that names the position of a record's log a write saw.
pub const IF_MATCH_HEADER: &str = "if-match";
/// The header that names the position of a record's log a read must be at or past (S-LOG-03).
pub const MIN_POSITION_HEADER: &str = "x-temper-min-position";
/// The header a write's key comes in (S-COMMIT-03).
pub const IDEMPOTENCY_HEADER: &str = "idempotency-key";
/// The header that says how long a proposal's caller will wait for its gate.
pub const ASKED_MS_HEADER: &str = "x-temper-budget-ms";
/// The version a write of a vault key compares against: 0 if its writer read none (S-DOOR-03).
pub const VAULT_EXPECTED_HEADER: &str = "x-temper-vault-version";
/// The one user a vault key is scoped to, if it is scoped to one.
pub const VAULT_USER_HEADER: &str = "x-temper-vault-user";

const OPENAPI_VERSION: &str = "3.0.3";
/// The version of the kernel's own API, whose routes change only by adding.
const KERNEL_API_VERSION: &str = "1";
const JSON_TYPE: &str = "application/json";
const THE_ID: &str = "id";
/// What a number's digits look like, in a field that keeps its text form.
const DIGITS: &str = "^-?[0-9]+$";

/// May a request ever run this action? A statement that permits it to anyone but an app behind an import says so, and
/// with none it is internal: only the kernel's own follow-ons reach it.
pub fn is_internal(policy: &Policy, action: &Name) -> bool {
    !policy.statements.iter().any(|statement| {
        let permits = statement.decision == Decision::Permit && !matches!(statement.who, Who::ImportedApp(_));
        let names_it = match &statement.what {
            What::Moves { actions, .. } => actions.iter().any(|one| one.0 == *action),
            What::Reads { .. } | What::ReadsOfApp(_) => false,
        };
        permits && names_it
    })
}

fn escaped(text: &str) -> String {
    let mut out = String::new();
    for letter in text.chars() {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
    out
}

/// The CSDL type of a value of this type, an unnamed shape being untyped there, with its form in the OpenAPI document.
fn csdl_type(ty: &Type, depth: DepthLeft) -> Option<String> {
    let below = depth.deeper().ok()?;
    Some(match ty {
        Type::Bool => "Edm.Boolean".to_owned(),
        Type::Int => "Edm.Decimal".to_owned(),
        Type::Text | Type::Id(_) | Type::ForeignId(_) | Type::User => "Edm.String".to_owned(),
        Type::Time | Type::Milliseconds => "Edm.Int64".to_owned(),
        Type::List(item) | Type::Set(item) => format!("Collection({})", csdl_type(item, below.child())?),
        Type::Sum(variants) if variants.values().all(Option::is_none) => "Edm.String".to_owned(),
        Type::Blob | Type::Record(_) | Type::Map(..) | Type::Sum(_) | Type::Principal => "Edm.Untyped".to_owned(),
    })
}

fn csdl_field(field: &Field) -> Option<String> {
    Some(format!(
        r#"<Property Name="{}" Type="{}"/>"#,
        escaped(field.name.as_str()),
        escaped(&csdl_type(&field.ty, DepthLeft::of(RECURSION))?)
    ))
}

/// A bound action, on one record or for a first move that names no id on its whole set.
fn csdl_action(action: &Action, bound_to: &str) -> Option<String> {
    let mut parts = vec![format!(
        r#"<Action Name="{}" IsBound="true"><Parameter Name="bindingParameter" Type="{}"/>"#,
        escaped(action.name.as_str()),
        escaped(bound_to)
    )];
    for key in action.input.keys.iter().filter(|key| is_callers(key)) {
        parts.push(format!(
            r#"<Parameter Name="{}" Type="{}"/>"#,
            escaped(key.name.as_str()),
            escaped(&csdl_type(&key.ty, DepthLeft::of(RECURSION))?)
        ));
    }
    parts.push("</Action>".to_owned());
    Some(parts.concat())
}

fn is_callers(key: &InputKey) -> bool {
    matches!(key.source, InputSource::Caller)
}

/// The app's `$metadata`, or `None` if a type goes deeper than a value may.
pub fn metadata(app: &App, id: &str) -> Option<String> {
    let mut schema = Vec::new();
    for record in &app.records {
        let mut fields = vec![format!(
            r#"<EntityType Name="{}"><Key><PropertyRef Name="{THE_ID}"/></Key><Property Name="{THE_ID}" Type="Edm.String" Nullable="false"/>"#,
            escaped(record.name.as_str())
        )];
        for field in &record.fields {
            fields.push(csdl_field(field)?);
        }
        fields.push("</EntityType>".to_owned());
        schema.push(fields.concat());
    }
    for action in requestable(app) {
        let record = format!("{UNDER_THE_ALIAS}{}", action.record.as_str());
        schema.push(csdl_action(action, &record)?);
        if matches!(action.sources, Sources::Absent | Sources::Opening(_)) {
            schema.push(csdl_action(action, &format!("Collection({record})"))?);
        }
    }
    let sets: Vec<String> = app
        .records
        .iter()
        .map(|record| {
            let name = escaped(record.name.as_str());
            format!(r#"<EntitySet Name="{name}" EntityType="{UNDER_THE_ALIAS}{name}"/>"#)
        })
        .collect();
    Some(format!(
        concat!(
            r#"<?xml version="1.0" encoding="utf-8"?>"#,
            r#"<edmx:Edmx Version="4.01" xmlns:edmx="http://docs.oasis-open.org/odata/ns/edmx"><edmx:DataServices>"#,
            r#"<Schema Namespace="{}" Alias="{}" xmlns="http://docs.oasis-open.org/odata/ns/edm">{}"#,
            r#"<EntityContainer Name="Container">{}</EntityContainer></Schema></edmx:DataServices></edmx:Edmx>"#
        ),
        escaped(id),
        NAMESPACE_ALIAS,
        schema.concat(),
        sets.concat()
    ))
}

/// The actions a request can reach.
pub fn requestable(app: &App) -> impl Iterator<Item = &Action> {
    app.actions
        .iter()
        .filter(|action| !is_internal(&app.policy, &action.name))
}

fn text(value: &str) -> Json {
    Json::Text(value.to_owned())
}

fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(key, value)| (key.to_owned(), value)).collect())
}

fn texts<'a>(values: impl Iterator<Item = &'a str>) -> Json {
    Json::Array(values.map(text).collect())
}

/// A value's form in JSON Schema, as `temper_ir::json`'s one table says it, or `None` if it goes deeper than a value may.
fn schema_of(ty: &Type, depth: DepthLeft) -> Option<Json> {
    let below = depth.deeper().ok()?;
    let plain = |word: &str| object(vec![("type", text(word))]);
    let array = |items: Json| vec![("type", text("array")), ("items", items)];
    Some(match ty {
        Type::Bool => plain("boolean"),
        Type::Int | Type::Time => plain("integer"),
        Type::Milliseconds => object(vec![
            ("type", text("integer")),
            ("minimum", Json::Number(Int::from_i128(0))),
        ]),
        Type::Text | Type::Id(_) | Type::ForeignId(_) | Type::User => plain("string"),
        Type::Blob => {
            let fields = [("hash", plain("string")), ("size", plain("integer"))];
            object(vec![
                ("type", text("object")),
                ("readOnly", Json::Bool(true)),
                ("properties", object(fields.into())),
            ])
        }
        Type::Principal => object(vec![("type", text("object")), ("readOnly", Json::Bool(true))]),
        Type::Record(fields) => {
            let mut properties = Vec::new();
            for (name, field) in fields {
                properties.push((name.as_str().to_owned(), keyed_schema(field, below.child())?));
            }
            let required = fields.iter().filter(|(_, field)| field.left_out_value().is_none());
            object(vec![
                ("type", text("object")),
                ("additionalProperties", Json::Bool(false)),
                ("required", texts(required.map(|(name, _)| name.as_str()))),
                ("properties", Json::Object(properties)),
            ])
        }
        Type::List(item) => object(array(schema_of(item, below.child())?)),
        Type::Set(item) => {
            let mut fields = array(schema_of(item, below.child())?);
            fields.push(("uniqueItems", Json::Bool(true)));
            object(fields)
        }
        Type::Map(key, value) => {
            let pair = vec![schema_of(key, below.child())?, schema_of(value, below.child())?];
            let size = Json::Number(Int::from_i128(i128::try_from(pair.len()).ok()?));
            object(array(object(vec![
                ("type", text("array")),
                ("items", object(vec![("oneOf", Json::Array(pair))])),
                ("minItems", size.clone()),
                ("maxItems", size),
            ])))
        }
        Type::Sum(variants) => {
            let free = variants.iter().filter(|(_, payload)| payload.is_none());
            let free: Vec<&str> = free.map(|(name, _)| name.as_str()).collect();
            let mut forms = Vec::new();
            if !free.is_empty() {
                forms.push(object(vec![
                    ("type", text("string")),
                    ("enum", texts(free.iter().copied())),
                ]));
            }
            for (name, payload) in variants {
                if let Some(payload) = payload {
                    let properties = vec![(name.as_str().to_owned(), schema_of(payload, below.child())?)];
                    forms.push(object(vec![
                        ("type", text("object")),
                        ("additionalProperties", Json::Bool(false)),
                        ("required", texts([name.as_str()].into_iter())),
                        ("properties", Json::Object(properties)),
                    ]));
                }
            }
            object(vec![("oneOf", Json::Array(forms))])
        }
    })
}

/// What a key holding a value of this type says in JSON Schema (S-IR-06): of an option, what it holds, since its `None` is
/// the key left out and so never required; of any other type, its schema.
fn keyed_schema(ty: &Type, depth: DepthLeft) -> Option<Json> {
    let below = depth.deeper().ok()?;
    let held = match ty {
        Type::Sum(variants) if ty.left_out_value().is_some() => variants
            .iter()
            .find(|(name, _)| name.as_str() == "Some")
            .and_then(|(_, held)| held.as_ref()),
        Type::Sum(_)
        | Type::Bool
        | Type::Int
        | Type::Text
        | Type::Time
        | Type::Milliseconds
        | Type::Blob
        | Type::Record(_)
        | Type::List(_)
        | Type::Set(_)
        | Type::Map(..)
        | Type::Id(_)
        | Type::ForeignId(_)
        | Type::User
        | Type::Principal => None,
    };
    schema_of(held.unwrap_or(ty), below.child())
}

/// A field that keeps a text form, in the form it keeps (`temper_ir::json`): its number's digits.
fn digits_schema() -> Json {
    object(vec![("type", text("string")), ("pattern", text(DIGITS))])
}

/// A record's row, as a read answers it.
fn row_schema(app: &App, record: &Record) -> Option<Json> {
    let mut properties = vec![(THE_ID.to_owned(), object(vec![("type", text("string"))]))];
    for stamp in STAMP_NAMES {
        properties.push((stamp.to_owned(), object(vec![("type", text("integer"))])));
    }
    for field in &record.fields {
        let schema = if app.keeps_text_form(&record.name, &field.name) {
            digits_schema()
        } else {
            keyed_schema(&field.ty, DepthLeft::of(RECURSION))?
        };
        properties.push((field.name.as_str().to_owned(), schema));
    }
    Some(object(vec![
        ("type", text("object")),
        ("properties", Json::Object(properties)),
    ]))
}

/// A closed input's schema: the keys a caller gives, each required unless it has a value when left out.
fn input_schema(app: &App, action: &Action) -> Option<Json> {
    let keys = action.input.keys.iter().filter(|key| is_callers(key));
    let mut properties = Vec::new();
    let mut required = Vec::new();
    for key in keys {
        let schema = if field_keeping_text(app, action, key).is_some() {
            digits_schema()
        } else {
            keyed_schema(&key.ty, DepthLeft::of(RECURSION))?
        };
        properties.push((key.name.as_str().to_owned(), schema));
        if key.ty.left_out_value().is_none() {
            required.push(text(key.name.as_str()));
        }
    }
    Some(object(vec![
        ("type", text("object")),
        ("additionalProperties", Json::Bool(false)),
        ("required", Json::Array(required)),
        ("properties", Json::Object(properties)),
    ]))
}

fn parameter(name: &str, place: &str, required: bool, schema: Json) -> Json {
    object(vec![
        ("name", text(name)),
        ("in", text(place)),
        ("required", Json::Bool(required)),
        ("schema", schema),
    ])
}

fn string_schema() -> Json {
    object(vec![("type", text("string"))])
}

fn integer_schema() -> Json {
    object(vec![("type", text("integer"))])
}

/// Each answer's shape: what goes right, and the typed refusal any route may answer with.
fn responses(right: Json) -> Json {
    let refusal = object(vec![
        ("type", text("object")),
        ("required", texts(["code"].into_iter())),
        (
            "properties",
            object(vec![
                ("code", string_schema()),
                ("names", string_schema()),
                ("why", string_schema()),
            ]),
        ),
    ]);
    let body = |schema: Json| object(vec![(JSON_TYPE, object(vec![("schema", schema)]))]);
    let answered = object(vec![("description", text("It went through")), ("content", body(right))]);
    let refused = object(vec![
        ("description", text("A typed refusal that names what it refused")),
        ("content", body(refusal)),
    ]);
    object(vec![("200", answered), ("default", refused)])
}

fn operation(id: &str, parameters: Vec<Json>, body: Option<Json>, right: Json) -> Json {
    let mut fields = vec![
        ("operationId", text(id)),
        ("parameters", Json::Array(parameters)),
        ("responses", responses(right)),
    ];
    if let Some(schema) = body {
        let content = object(vec![(JSON_TYPE, object(vec![("schema", schema)]))]);
        fields.push(("requestBody", object(vec![("content", content)])));
    }
    object(fields)
}

fn pin_parameter() -> Json {
    parameter(PIN_HEADER, "header", false, string_schema())
}

fn id_parameter() -> Json {
    parameter(THE_ID, "path", true, string_schema())
}

/// The options a list takes, each as the subset says it.
fn list_parameters() -> Vec<Json> {
    let options = query::LIST_OPTIONS.iter();
    let mut parameters: Vec<Json> = options
        .map(|option| {
            let schema = if *option == query::TOP || *option == query::COUNT {
                integer_schema()
            } else {
                string_schema()
            };
            parameter(option, "query", false, schema)
        })
        .collect();
    parameters.push(pin_parameter());
    parameters.push(parameter(MIN_POSITION_HEADER, "header", false, integer_schema()));
    parameters
}

/// A set's paths, and those of its actions, each named by its set so that two sets can't share one.
fn paths_of_set(app: &App, record: &Record) -> Option<Vec<(String, Json)>> {
    let set = record.name.as_str();
    let row = row_schema(app, record)?;
    let rows = object(vec![
        ("type", text("object")),
        (
            "properties",
            object(vec![(
                "value",
                object(vec![("type", text("array")), ("items", row.clone())]),
            )]),
        ),
    ]);
    let list = operation(&format!("{set}_list"), list_parameters(), None, rows);
    let get = operation(
        &format!("{set}_get"),
        vec![
            id_parameter(),
            pin_parameter(),
            parameter(query::SELECT, "query", false, string_schema()),
            parameter(MIN_POSITION_HEADER, "header", false, integer_schema()),
        ],
        None,
        row,
    );
    let mut paths = vec![
        (format!("/tdata/{set}"), object(vec![("get", list)])),
        (format!("/tdata/{set}('{{id}}')"), object(vec![("get", get)])),
    ];
    let receipt = object(vec![
        ("type", text("object")),
        (
            "properties",
            object(vec![
                ("actor", string_schema()),
                ("position", integer_schema()),
                ("bundle", string_schema()),
                ("mark", string_schema()),
                (THE_ID, string_schema()),
            ]),
        ),
    ]);
    for action in requestable(app).filter(|action| action.record == record.name) {
        let name = action.name.as_str();
        let moved = operation(
            &format!("{set}_{name}"),
            vec![
                id_parameter(),
                parameter(IDEMPOTENCY_HEADER, "header", true, string_schema()),
                parameter(IF_MATCH_HEADER, "header", false, integer_schema()),
                pin_parameter(),
            ],
            Some(input_schema(app, action)?),
            receipt.clone(),
        );
        let mut fields = vec![("post", moved)];
        if let Some(sentence) = &action.sentence {
            fields.push(("description", text(&sentence.0)));
        }
        let opening = matches!(action.sources, Sources::Absent | Sources::Opening(_));
        fields.push(("x-temper-first-move", Json::Bool(opening)));
        paths.push((
            format!("/tdata/{set}('{{id}}')/{UNDER_THE_ALIAS}{name}"),
            object(fields),
        ));
        if opening {
            let made = operation(
                &format!("{set}_{name}_no_id"),
                vec![
                    parameter(IDEMPOTENCY_HEADER, "header", true, string_schema()),
                    pin_parameter(),
                ],
                Some(input_schema(app, action)?),
                receipt.clone(),
            );
            paths.push((
                format!("/tdata/{set}/{UNDER_THE_ALIAS}{name}"),
                object(vec![("post", made), ("x-temper-first-move", Json::Bool(true))]),
            ));
        }
    }
    Some(paths)
}

fn document(title: &str, server: &str, version: &str, paths: Vec<(String, Json)>) -> Json {
    object(vec![
        ("openapi", text(OPENAPI_VERSION)),
        ("info", object(vec![("title", text(title)), ("version", text(version))])),
        ("servers", Json::Array(vec![object(vec![("url", text(server))])])),
        ("paths", Json::Object(paths)),
    ])
}

/// The app's OpenAPI document, by the OASIS mapping from what its `$metadata` says, under this bundle's hash, or `None`
/// if a type goes deeper than a value may.
pub fn openapi(app: &App, id: &str, bundle: &str) -> Option<Json> {
    let mut paths = Vec::new();
    for record in &app.records {
        paths.extend(paths_of_set(app, record)?);
    }
    Some(document(id, &format!("/apps/{id}"), bundle, paths))
}

/// The kernel's own API as an OpenAPI document, from its one list by route.
pub fn kernel_openapi() -> Json {
    let mut paths: Vec<(String, Vec<(&str, Json)>)> = Vec::new();
    for route in KERNEL_ROUTES {
        let mut parameters: Vec<Json> = route
            .path_parameters()
            .map(|name| parameter(name, "path", true, string_schema()))
            .collect();
        if route.takes_key {
            parameters.push(parameter(IDEMPOTENCY_HEADER, "header", true, string_schema()));
        }
        for option in route.options {
            parameters.push(parameter(option, "query", false, string_schema()));
        }
        for header in route.headers {
            parameters.push(parameter(header, "header", false, integer_schema()));
        }
        let body = match route.body {
            RouteBody::Nothing => None,
            RouteBody::Json => Some(object(vec![("type", text("object"))])),
            RouteBody::Bytes => Some(string_schema()),
        };
        let one = operation(
            route.operation,
            parameters,
            body,
            object(vec![("type", text("object"))]),
        );
        let method = route.method.to_ascii_lowercase();
        let fields = vec![(method_word(&method), one)];
        match paths.iter_mut().find(|(path, _)| path == route.path) {
            Some((_, held)) => held.extend(fields),
            None => paths.push((route.path.to_owned(), fields)),
        }
    }
    let paths = paths.into_iter().map(|(path, fields)| (path, object(fields))).collect();
    document("Temper", "", KERNEL_API_VERSION, paths)
}

/// One of HTTP's words for a method, as a document's key.
fn method_word(method: &str) -> &'static str {
    match method {
        "get" => "get",
        "put" => "put",
        _ => "post",
    }
}

/// A document as the text of its answer.
pub fn text_of(document: &Json) -> Option<String> {
    written(document, DepthLeft::of(RECURSION))
}
