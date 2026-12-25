use temper_ir::json::{Json, field_keeping_text, held_by_option};
use temper_ir::kinds::App;
use temper_ir::kinds::action::{Action, Sources};
use temper_ir::kinds::integration::Integration;
use temper_ir::kinds::policy::{Decision, Policy, What, Who};
use temper_ir::kinds::record::{Field, Record, STAMP_NAMES};
use temper_ir::limits::{DepthLeft, RECURSION};
use temper_ir::schema::{InputKey, InputSource};
use temper_ir::values::{Int, Name, Type};

use crate::file_field;
use crate::hooks::HOOK_KEYS;
use crate::json::written;
use crate::kernel_routes::{KERNEL_ROUTES, RouteBody};
use crate::query;
use crate::source::SOURCE_HEADER;

const NAMESPACE_ALIAS: &str = "App";
pub const UNDER_THE_ALIAS: &str = "App.";
/// What a file's bytes are served and taken as, since an upload's type is never kept (S-READ-08).
pub const OCTETS: &str = "application/octet-stream";
pub const BUNDLE_HEADER: &str = "x-temper-bundle";
pub const PIN_HEADER: &str = "x-temper-pinned-version";
pub const IF_MATCH_HEADER: &str = "if-match";
pub const MIN_POSITION_HEADER: &str = "x-temper-min-position";
pub const IDEMPOTENCY_HEADER: &str = "idempotency-key";
/// The action of a record type's that take stored bytes an upload runs, which it names when its type has more than one
/// (S-READ-08), and never in its input.
pub const ACTION_HEADER: &str = "x-temper-action";
/// An upload's move input, the JSON a move request's body would be, in base64url (S-READ-08): an import's times beside
/// the bytes it brings in.
pub const INPUT_HEADER: &str = "x-temper-input";
pub const ASKED_MS_HEADER: &str = "x-temper-budget-ms";
/// The W3C trace context a move's request came in, which its commit keeps (S-OBSERVE-04).
pub const TRACEPARENT_HEADER: &str = "traceparent";
pub const VAULT_EXPECTED_HEADER: &str = "x-temper-vault-version";
pub const VAULT_USER_HEADER: &str = "x-temper-vault-user";
/// The extension of an app's description that names each secret's vault handle and the integration that reads it.
pub const VAULT_EXTENSION: &str = "x-temper-vault";

const OPENAPI_VERSION: &str = "3.0.3";
const KERNEL_API_VERSION: &str = "1";
const JSON_TYPE: &str = "application/json";
const THE_ID: &str = "id";
const DIGITS: &str = "^-?[0-9]+$";

pub fn is_internal(policy: &Policy, (record, action): (&Name, &Name)) -> bool {
    !policy.statements.iter().any(|statement| {
        let permits = statement.decision == Decision::Permit && !matches!(statement.who, Who::ImportedApp(_));
        let names_it = match &statement.what {
            What::Moves { record: of, actions } => of.0 == *record && actions.iter().any(|one| one.0 == *action),
            What::Reads { .. } | What::ReadsOfApp(_) | What::ChangesOfApp(_) => false,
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

fn csdl_type(ty: &Type, depth: DepthLeft) -> Option<String> {
    let below = depth.deeper().ok()?;
    Some(match ty {
        Type::Bool => "Edm.Boolean".to_owned(),
        Type::Int => "Edm.Decimal".to_owned(),
        Type::Text | Type::Id(_) | Type::ForeignId(_) | Type::User => "Edm.String".to_owned(),
        Type::Time | Type::Milliseconds => "Edm.Int64".to_owned(),
        Type::Bytes => "Edm.Binary".to_owned(),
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
        if matches!(
            action.sources,
            Sources::Absent | Sources::Imported | Sources::Opening(_)
        ) {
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

pub fn requestable(app: &App) -> impl Iterator<Item = &Action> {
    app.actions
        .iter()
        .filter(|action| !is_internal(&app.policy, (&action.record, &action.name)))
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
        Type::Text | Type::Id(_) | Type::ForeignId(_) => plain("string"),
        // A person: the string their id reads as, and the one form a client tells from text by, to send them by
        // subject (S-READ-03; S-AUTH-01's default).
        Type::User => object(vec![("type", text("string")), ("format", text("user"))]),
        Type::Bytes => object(vec![("type", text("string")), ("contentEncoding", text("base64"))]),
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

fn keyed_schema(ty: &Type, depth: DepthLeft) -> Option<Json> {
    let below = depth.deeper().ok()?;
    schema_of(held_by_option(ty).unwrap_or(ty), below.child())
}

fn digits_schema() -> Json {
    object(vec![("type", text("string")), ("pattern", text(DIGITS))])
}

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

/// A write's Idempotency-Key: the caller's own, never one under the prefix the hook verifier keeps a hook's moves under
/// (`HOOK_KEYS`), which is refused `400 reserved_idempotency_key` (S-DOOR-05).
fn key_parameter() -> Json {
    let reserved = object(vec![("pattern", text(&format!("^{HOOK_KEYS}")))]);
    object(vec![
        ("name", text(IDEMPOTENCY_HEADER)),
        ("in", text("header")),
        ("required", Json::Bool(true)),
        ("schema", object(vec![("type", text("string")), ("not", reserved)])),
        (
            "description",
            text(&format!(
                "The caller's own key for this write; one that starts {HOOK_KEYS} is reserved for the hook verifier"
            )),
        ),
    ])
}

fn string_schema() -> Json {
    object(vec![("type", text("string"))])
}

fn integer_schema() -> Json {
    object(vec![("type", text("integer"))])
}

/// A body of this content type, of this schema.
fn content(kind: &str, schema: Json) -> Json {
    object(vec![(kind, object(vec![("schema", schema)]))])
}

/// A file's bytes, of no type of their own (S-READ-08).
fn octets() -> Json {
    content(
        OCTETS,
        object(vec![("type", text("string")), ("format", text("binary"))]),
    )
}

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
    let body = |schema: Json| content(JSON_TYPE, schema);
    let answered = object(vec![("description", text("It went through")), ("content", right)]);
    let refused = object(vec![
        ("description", text("A typed refusal that names what it refused")),
        ("content", body(refusal)),
    ]);
    object(vec![("200", answered), ("default", refused)])
}

fn operation(id: &str, parameters: Vec<Json>, body: Option<Json>, right: Json) -> Json {
    let body = body.map(|schema| content(JSON_TYPE, schema));
    operation_of(id, parameters, body, content(JSON_TYPE, right))
}

/// An operation whose request body and answer are these contents, of whatever type.
fn operation_of(id: &str, parameters: Vec<Json>, body: Option<Json>, right: Json) -> Json {
    let mut fields = vec![
        ("operationId", text(id)),
        ("parameters", Json::Array(parameters)),
        ("responses", responses(right)),
    ];
    if let Some(content) = body {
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
    parameters.push(object(vec![
        ("name", text(MIN_POSITION_HEADER)),
        ("in", text("header")),
        ("required", Json::Bool(false)),
        ("schema", string_schema()),
        (
            "description",
            text("Comma-separated <actor>@<position> pairs (bare actor id, full write-receipt actor, or index@<position>)"),
        ),
    ]));
    parameters
}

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
    if file_field(app, &record.name).is_some() {
        // Its one blob field's file (S-READ-08): GET answers the bytes under the read's position as their ETag, and PUT
        // stores bytes as the one move of the type that takes them, answering its receipt.
        let read = operation_of(
            &format!("{set}_value_get"),
            vec![
                id_parameter(),
                pin_parameter(),
                parameter(MIN_POSITION_HEADER, "header", false, integer_schema()),
            ],
            None,
            octets(),
        );
        let upload = operation_of(
            &format!("{set}_value_put"),
            vec![
                id_parameter(),
                key_parameter(),
                parameter(IF_MATCH_HEADER, "header", false, integer_schema()),
                pin_parameter(),
            ],
            Some(octets()),
            content(JSON_TYPE, receipt.clone()),
        );
        let grant = operation_of(
            &format!("{set}_value_post"),
            vec![id_parameter()],
            Some(content(JSON_TYPE, object(vec![("type", text("object"))]))),
            content(JSON_TYPE, object(vec![("type", text("object"))])),
        );
        paths.push((
            format!("/tdata/{set}('{{id}}')/$value"),
            object(vec![("get", read), ("put", upload), ("post", grant)]),
        ));
    }
    for action in requestable(app).filter(|action| action.record == record.name) {
        let name = action.name.as_str();
        let moved = operation(
            &format!("{set}_{name}"),
            vec![
                id_parameter(),
                key_parameter(),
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
        let opening = matches!(
            action.sources,
            Sources::Absent | Sources::Imported | Sources::Opening(_)
        );
        fields.push(("x-temper-first-move", Json::Bool(opening)));
        paths.push((
            format!("/tdata/{set}('{{id}}')/{UNDER_THE_ALIAS}{name}"),
            object(fields),
        ));
        if opening {
            let made = operation(
                &format!("{set}_{name}_no_id"),
                vec![key_parameter(), pin_parameter()],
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

pub fn openapi(app: &App, id: &str, bundle: &str) -> Option<Json> {
    let mut paths = Vec::new();
    for record in &app.records {
        paths.extend(paths_of_set(app, record)?);
    }
    let mut described = document(id, &format!("/apps/{id}"), bundle, paths);
    if let Json::Object(fields) = &mut described {
        fields.push((VAULT_EXTENSION.to_owned(), vault_handles(app)));
    }
    Some(described)
}

/// One entry of `x-temper-vault` before it is written: the handle, the name of the integration that reads it (none for a
/// handle no integration reads), and the fields that name that integration in the entry.
type VaultEntry<'app> = (&'app Name, Option<&'app Name>, Vec<(&'static str, Json)>);

/// Each key handle by each integration that reads it, sorted by handle and then by the integration's name: each route whose verifier
/// checks with it, by its name and its declared path as the IR holds it, and each destination whose signing module is
/// handed it, by its name; a handle no integration reads is named alone. A handle has an entry for every integration that reads it,
/// routes and destinations alike, so a reader that copies a secret to a handle must check all of that handle's entries:
/// the list alone does not keep a hook's secret from a destination. Every reader of the tenant reads this, so a key can
/// be shared to the app under the name it reads it by; never its value, which only the vault holds, nor whether one is
/// set, and the description is made from the app alone.
fn vault_handles(app: &App) -> Json {
    let mut entries: Vec<VaultEntry> = Vec::new();
    for integration in &app.integrations {
        let handle = match integration {
            Integration::KeyHandle(handle) => handle,
            Integration::Route(_) | Integration::Destination(_) | Integration::Mark(_) => continue,
        };
        let unread = entries.len();
        for integration in &app.integrations {
            match integration {
                Integration::Route(route) if route.verifier.keys.contains(&handle.name) => {
                    let fields = vec![
                        ("route", text(route.name.as_str())),
                        ("path", text(route.path.as_str())),
                    ];
                    entries.push((&handle.name, Some(&route.name), fields));
                }
                Integration::Destination(destination) if destination.keys.contains(&handle.name) => {
                    let fields = vec![("destination", text(destination.name.as_str()))];
                    entries.push((&handle.name, Some(&destination.name), fields));
                }
                Integration::Destination(_)
                | Integration::Route(_)
                | Integration::KeyHandle(_)
                | Integration::Mark(_) => {}
            }
        }
        if entries.len() == unread {
            entries.push((&handle.name, None, Vec::new()));
        }
    }
    entries.sort_by(|left, right| (left.0, left.1).cmp(&(right.0, right.1)));
    let entry = |(handle, _, integration): VaultEntry| {
        let mut fields = vec![("handle", text(handle.as_str()))];
        fields.extend(integration);
        object(fields)
    };
    Json::Array(entries.into_iter().map(entry).collect())
}

pub fn kernel_openapi() -> Json {
    let mut paths: Vec<(String, Vec<(&str, Json)>)> = Vec::new();
    for route in KERNEL_ROUTES {
        let mut parameters: Vec<Json> = route
            .path_parameters()
            .map(|name| parameter(name, "path", true, string_schema()))
            .collect();
        if route.takes_key {
            parameters.push(key_parameter());
        }
        for option in route.options {
            parameters.push(parameter(option, "query", false, string_schema()));
        }
        for header in route.headers {
            // A pinned ref (`kind locator path id`, decision 190) and a vault user scope id are text, not numbers.
            let schema = if *header == SOURCE_HEADER || *header == VAULT_USER_HEADER {
                string_schema()
            } else {
                integer_schema()
            };
            parameters.push(parameter(header, "header", false, schema));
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

fn method_word(method: &str) -> &'static str {
    match method {
        "get" => "get",
        "put" => "put",
        "delete" => "delete",
        _ => "post",
    }
}

pub fn text_of(document: &Json) -> Option<String> {
    written(document, DepthLeft::of(RECURSION))
}
